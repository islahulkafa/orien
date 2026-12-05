use crate::AudioError;
use crate::crossfade::{CrossfadeMixer, should_crossfade};
use crate::decoder::SymphoniaDecoder;
use crate::dsp::{DspStage, ReplayGainStage};
use crate::eq::GraphicEqStage;
use crate::limiter::SoftLimiterStage;
use crate::output::{OutputStreamHandle, list_output_devices, open_output_stream};
use crate::resampler::ResamplerPipeline;
use crate::ring::{AtomicTelemetry, TrackBoundary};
use crossbeam_channel::{Receiver, Sender, TryRecvError};
use orien_core::{
    AudioDeviceInfo, CrossfadeConfig, EqConfig, LocalFileSource, MediaSource, OutputMode,
    PlaybackState, ReplayGainMode, SignalPath, Track, TrackId,
};
use rtrb::{Consumer, Producer, RingBuffer};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

const RING_DURATION_MS: usize = 350;
const MAX_PREALLOC_SAMPLES: usize = 192_000 * 8;

#[derive(Debug, Clone)]
pub enum AudioCommand {
    PlayTrack {
        track: Track,
    },
    LoadPaused {
        track: Track,
        position_ms: u64,
    },
    PreloadNext {
        track: Option<Track>,
    },
    Pause,
    Resume,
    Stop,
    SeekMs(u64),
    SetVolume(f32),
    SetMuted(bool),
    SetReplayGain {
        mode: ReplayGainMode,
        preamp_db: f32,
    },
    SetEq(EqConfig),
    SetOutputMode(OutputMode),
    SetCrossfade {
        config: CrossfadeConfig,
        shuffle_enabled: bool,
    },
    SetAbLoop(Option<(u64, u64)>),
    SelectDevice(Option<String>),
    RefreshDevices,
    Shutdown,
}

#[derive(Debug, Clone)]
pub enum EngineEvent {
    TrackStarted(TrackId),
    PlaybackFinished,
    DevicesUpdated(Vec<AudioDeviceInfo>),
    DeviceRecovered { device_name: String, paused: bool },
    Error(String),
}

pub struct AudioEngine {
    cmd_tx: Sender<AudioCommand>,
    event_rx: Receiver<EngineEvent>,
    telemetry: Arc<AtomicTelemetry>,
    signal_path: Arc<std::sync::RwLock<SignalPath>>,
    tap_rx: Arc<Mutex<Option<Consumer<f32>>>>,
    tap_sample_rate: Arc<AtomicU32>,
    worker: Option<JoinHandle<()>>,
}

impl AudioEngine {
    #[allow(clippy::too_many_arguments)]
    pub fn start(
        initial_volume: f32,
        initial_muted: bool,
        replay_gain_mode: ReplayGainMode,
        replay_gain_preamp_db: f32,
        preferred_device: Option<String>,
        eq_config: EqConfig,
        output_mode: OutputMode,
        crossfade_config: CrossfadeConfig,
        shuffle_enabled: bool,
    ) -> Result<Self, AudioError> {
        let (cmd_tx, cmd_rx) = crossbeam_channel::unbounded();
        let (event_tx, event_rx) = crossbeam_channel::unbounded();

        let telemetry = Arc::new(AtomicTelemetry::default());
        telemetry.set_volume(initial_volume);
        telemetry.set_muted(initial_muted);

        let signal_path = Arc::new(std::sync::RwLock::new(SignalPath {
            replay_gain_mode,
            eq_active: eq_config.enabled,
            eq_preset_name: eq_config.active_preset.clone(),
            eq_preamp_db: eq_config.preamp_db,
            crossfade_enabled: crossfade_config.enabled,
            crossfade_duration_secs: crossfade_config.duration_secs,
            ..Default::default()
        }));

        let telemetry_clone = Arc::clone(&telemetry);
        let signal_clone = Arc::clone(&signal_path);
        let tap_rx: Arc<Mutex<Option<Consumer<f32>>>> = Arc::new(Mutex::new(None));
        let tap_rx_clone = Arc::clone(&tap_rx);
        let tap_sample_rate = Arc::new(AtomicU32::new(44_100));
        let tap_sr_clone = Arc::clone(&tap_sample_rate);
        let source: Arc<dyn MediaSource> = Arc::new(LocalFileSource);
        let watcher_cmd_tx = cmd_tx.clone();

        let worker = thread::Builder::new()
            .name("orien-audio-decoder".to_string())
            .spawn(move || {
                run_audio_thread(
                    cmd_rx,
                    watcher_cmd_tx,
                    event_tx,
                    telemetry_clone,
                    signal_clone,
                    tap_rx_clone,
                    tap_sr_clone,
                    source,
                    replay_gain_mode,
                    replay_gain_preamp_db,
                    preferred_device,
                    eq_config,
                    output_mode,
                    crossfade_config,
                    shuffle_enabled,
                );
            })?;

        Ok(Self {
            cmd_tx,
            event_rx,
            telemetry,
            signal_path,
            tap_rx,
            tap_sample_rate,
            worker: Some(worker),
        })
    }

    pub fn send(&self, cmd: AudioCommand) {
        let _ = self.cmd_tx.send(cmd);
    }

    pub fn try_recv_event(&self) -> Option<EngineEvent> {
        self.event_rx.try_recv().ok()
    }

    pub fn telemetry(&self) -> &AtomicTelemetry {
        &self.telemetry
    }

    pub fn signal_path(&self) -> SignalPath {
        let mut sp = self
            .signal_path
            .read()
            .map(|g| g.clone())
            .unwrap_or_default();
        sp.buffer_fill_pct = self.telemetry.buffer_fill_pct();
        sp.underrun_count = self.telemetry.underrun_count.load(Ordering::Relaxed);
        let (engaged, red_db) = self.telemetry.limiter_state();
        sp.limiter_engaged = engaged;
        sp.limiter_reduction_db = red_db;
        sp
    }

    pub fn list_devices() -> Result<Vec<AudioDeviceInfo>, AudioError> {
        list_output_devices()
    }

    pub fn drain_audio_tap(&self, out: &mut Vec<f32>) -> u32 {
        out.clear();
        if let Ok(mut guard) = self.tap_rx.try_lock()
            && let Some(ref mut rx) = *guard
        {
            while let Ok(s) = rx.pop() {
                out.push(s);
            }
        }
        self.tap_sample_rate.load(Ordering::Acquire).max(8_000)
    }
}

impl Drop for AudioEngine {
    fn drop(&mut self) {
        let _ = self.cmd_tx.send(AudioCommand::Shutdown);
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

struct ActiveStream {
    track: Track,
    decoder: SymphoniaDecoder,
    decoded_source_frames: u64,
}

struct CrossfadeIncoming {
    stream: ActiveStream,
    rg_stage: ReplayGainStage,
    resampler: Option<ResamplerPipeline>,
    pcm_queue: Vec<f32>,
    pcm_offset: usize,
}

#[allow(clippy::too_many_arguments)]
fn run_audio_thread(
    cmd_rx: Receiver<AudioCommand>,
    watcher_cmd_tx: Sender<AudioCommand>,
    event_tx: Sender<EngineEvent>,
    telemetry: Arc<AtomicTelemetry>,
    signal_path: Arc<std::sync::RwLock<SignalPath>>,
    tap_rx_slot: Arc<Mutex<Option<Consumer<f32>>>>,
    tap_sample_rate: Arc<AtomicU32>,
    source: Arc<dyn MediaSource>,
    mut rg_mode: ReplayGainMode,
    mut rg_preamp: f32,
    mut preferred_device: Option<String>,
    mut eq_config: EqConfig,
    mut output_mode: OutputMode,
    mut crossfade_config: CrossfadeConfig,
    mut shuffle_enabled: bool,
) {
    let mut output_opt: Option<(
        OutputStreamHandle,
        Producer<f32>,
        Producer<TrackBoundary>,
        usize,
    )> = None;

    let stream_broken = Arc::new(AtomicBool::new(false));

    struct WatcherGuard(Arc<AtomicBool>);
    impl Drop for WatcherGuard {
        fn drop(&mut self) {
            self.0.store(true, Ordering::Release);
        }
    }
    let watcher_stop = Arc::new(AtomicBool::new(false));
    let _watcher_guard = WatcherGuard(Arc::clone(&watcher_stop));
    {
        let watcher_stop_clone = Arc::clone(&watcher_stop);
        let watcher_event_tx = event_tx.clone();
        let _ = thread::Builder::new()
            .name("orien-audio-hotplug".to_string())
            .spawn(move || {
                let mut last_sig: Vec<(String, bool)> = list_output_devices()
                    .unwrap_or_default()
                    .into_iter()
                    .map(|d| (d.name, d.is_default))
                    .collect();
                while !watcher_stop_clone.load(Ordering::Acquire) {
                    for _ in 0..6 {
                        if watcher_stop_clone.load(Ordering::Acquire) {
                            return;
                        }
                        thread::sleep(Duration::from_millis(200));
                    }
                    if let Ok(devs) = list_output_devices() {
                        let sig: Vec<(String, bool)> = devs
                            .iter()
                            .map(|d| (d.name.clone(), d.is_default))
                            .collect();
                        if sig != last_sig {
                            last_sig = sig;
                            let _ = watcher_event_tx.send(EngineEvent::DevicesUpdated(devs));
                            let _ = watcher_cmd_tx.send(AudioCommand::RefreshDevices);
                        }
                    }
                }
            });
    }

    let open_device = |pref: Option<&str>,
                       mode: OutputMode,
                       target_sr: Option<u32>,
                       target_ch: Option<u16>|
     -> Result<
        (
            OutputStreamHandle,
            Producer<f32>,
            Producer<TrackBoundary>,
            usize,
        ),
        AudioError,
    > {
        stream_broken.store(false, Ordering::Release);
        // Initial ring capacity sized up to 192kHz stereo * 350ms, capped cleanly.
        let cap = ((192_000 * 2 * RING_DURATION_MS) / 1_000).min(MAX_PREALLOC_SAMPLES);
        let (pcm_tx, pcm_rx) = RingBuffer::<f32>::new(cap);
        let (bnd_tx, bnd_rx) = RingBuffer::<TrackBoundary>::new(64);
        let (tap_tx, tap_rx) = RingBuffer::<f32>::new(4096);
        let handle = open_output_stream(
            pref,
            mode,
            target_sr,
            target_ch,
            pcm_rx,
            bnd_rx,
            tap_tx,
            Arc::clone(&telemetry),
            cap,
            Arc::clone(&stream_broken),
        )?;
        tap_sample_rate.store(handle.sample_rate, Ordering::Release);
        if let Ok(mut guard) = tap_rx_slot.lock() {
            *guard = Some(tap_rx);
        }
        Ok((handle, pcm_tx, bnd_tx, cap))
    };

    match open_device(preferred_device.as_deref(), output_mode, None, None) {
        Ok(opened) => output_opt = Some(opened),
        Err(e) => {
            let _ = event_tx.send(EngineEvent::Error(e.to_string()));
        }
    }

    let mut current: Option<ActiveStream> = None;
    let mut next_preloaded: Option<ActiveStream> = None;
    let mut pending_next_track: Option<Track> = None;
    let mut rg_stage = ReplayGainStage::default();
    let mut eq_stage = GraphicEqStage::from_config(&eq_config);
    let mut limiter_stage = SoftLimiterStage::default();
    let mut xfade_mixer = CrossfadeMixer::default();
    let mut xfade_incoming: Option<CrossfadeIncoming> = None;
    let mut resampler: Option<ResamplerPipeline> = None;

    let mut decode_buf: Vec<f32> = Vec::with_capacity(16_384);
    let mut channel_buf: Vec<f32> = Vec::with_capacity(16_384);
    let mut resampled_buf: Vec<f32> = Vec::with_capacity(32_768);
    let mut in_decode_buf: Vec<f32> = Vec::with_capacity(16_384);
    let mut in_channel_buf: Vec<f32> = Vec::with_capacity(16_384);
    let mut in_resampled_buf: Vec<f32> = Vec::with_capacity(32_768);
    let mut mixed_buf: Vec<f32> = Vec::with_capacity(32_768);
    let mut pending_out: Vec<f32> = Vec::with_capacity(32_768);
    let mut pending_offset: usize = 0;

    let mut pending_cmds: VecDeque<AudioCommand> = VecDeque::new();
    let mut written_stream_frames: u64 = 0;
    let mut last_reported_track_id: u64 = 0;
    let mut ab_loop: Option<(u64, u64)> = None;

    loop {
        if stream_broken.swap(false, Ordering::AcqRel) {
            let was_playing = telemetry.playback_state() == PlaybackState::Playing;
            let pos_ms = telemetry.position_ms();
            if current.is_some() {
                telemetry.set_playback_state(PlaybackState::Paused);
            } else {
                telemetry.set_playback_state(PlaybackState::Stopped);
            }
            output_opt = None;
            xfade_incoming = None;
            xfade_mixer.reset();
            pending_out.clear();
            pending_offset = 0;

            let target_sr = current.as_ref().map(|c| c.decoder.info().sample_rate);
            let target_ch = current.as_ref().map(|c| c.decoder.info().channels);
            match open_device(None, output_mode, target_sr, target_ch) {
                Ok(opened) => {
                    let recovered_name = opened.0.device_name.clone();
                    if let Some(ref mut cur) = current {
                        let _ = cur.decoder.seek_ms(pos_ms);
                        cur.decoded_source_frames =
                            (pos_ms * cur.decoder.info().sample_rate as u64) / 1_000;
                        written_stream_frames = telemetry.stream_frames.load(Ordering::Acquire);
                        telemetry.set_position_ms(pos_ms, opened.0.sample_rate);
                        resampler = configure_resampler(
                            cur.decoder.info().sample_rate,
                            opened.0.sample_rate,
                            opened.0.channels,
                        );
                        eq_stage.configure(opened.0.sample_rate, opened.0.channels);
                        limiter_stage.configure(opened.0.sample_rate, opened.0.channels);
                        update_signal_path(
                            &signal_path,
                            &cur.track,
                            &cur.decoder,
                            Some(&opened.0),
                            &rg_stage,
                            &eq_config,
                            &crossfade_config,
                            resampler.is_some(),
                        );
                    }
                    output_opt = Some(opened);
                    let _ = event_tx.send(EngineEvent::DeviceRecovered {
                        device_name: recovered_name,
                        paused: was_playing,
                    });
                }
                Err(e) => {
                    let _ = event_tx.send(EngineEvent::Error(e.to_string()));
                }
            }
        }

        // Check if RT callback crossed a gapless boundary
        let rt_track_id = telemetry.current_track_id.load(Ordering::Acquire);
        if rt_track_id != 0 && rt_track_id != last_reported_track_id {
            last_reported_track_id = rt_track_id;
            let _ = event_tx.send(EngineEvent::TrackStarted(TrackId(rt_track_id as i64)));
        }

        // Process all pending commands
        loop {
            let cmd = if let Some(c) = pending_cmds.pop_front() {
                c
            } else if current.is_some() && telemetry.playback_state() == PlaybackState::Playing {
                match cmd_rx.try_recv() {
                    Ok(c) => c,
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => return,
                }
            } else {
                match cmd_rx.recv_timeout(Duration::from_millis(25)) {
                    Ok(c) => c,
                    Err(crossbeam_channel::RecvTimeoutError::Timeout) => break,
                    Err(crossbeam_channel::RecvTimeoutError::Disconnected) => return,
                }
            };

            match cmd {
                AudioCommand::Shutdown => return,
                AudioCommand::Pause => {
                    if telemetry.playback_state() == PlaybackState::Playing {
                        telemetry.set_playback_state(PlaybackState::Paused);
                    }
                }
                AudioCommand::Resume => {
                    if current.is_some() {
                        telemetry.set_playback_state(PlaybackState::Playing);
                    }
                }
                AudioCommand::Stop => {
                    current = None;
                    next_preloaded = None;
                    pending_next_track = None;
                    ab_loop = None;
                    xfade_incoming = None;
                    xfade_mixer.reset();
                    pending_out.clear();
                    pending_offset = 0;
                    telemetry.set_playback_state(PlaybackState::Stopped);
                    telemetry.played_frames.store(0, Ordering::Release);
                    telemetry.set_limiter_state(false, 0.0);
                }
                AudioCommand::SetVolume(v) => telemetry.set_volume(v),
                AudioCommand::SetMuted(m) => telemetry.set_muted(m),
                AudioCommand::SetEq(cfg) => {
                    eq_config = cfg;
                    eq_stage.update_config(&eq_config);
                    if !eq_config.enabled {
                        telemetry.set_limiter_state(false, 0.0);
                    }
                    if let Some(ref cur) = current {
                        update_signal_path(
                            &signal_path,
                            &cur.track,
                            &cur.decoder,
                            output_opt.as_ref().map(|o| &o.0),
                            &rg_stage,
                            &eq_config,
                            &crossfade_config,
                            resampler.is_some(),
                        );
                    }
                }
                AudioCommand::SetCrossfade {
                    config,
                    shuffle_enabled: shuf,
                } => {
                    crossfade_config = config;
                    shuffle_enabled = shuf;
                    if let Some(ref cur) = current {
                        update_signal_path(
                            &signal_path,
                            &cur.track,
                            &cur.decoder,
                            output_opt.as_ref().map(|o| &o.0),
                            &rg_stage,
                            &eq_config,
                            &crossfade_config,
                            resampler.is_some(),
                        );
                    }
                }
                AudioCommand::SetOutputMode(mode) => {
                    if output_mode != mode {
                        output_mode = mode;
                        pending_cmds
                            .push_back(AudioCommand::SelectDevice(preferred_device.clone()));
                    }
                }
                AudioCommand::SetAbLoop(bounds) => {
                    ab_loop = bounds.filter(|(a, b)| b > a);
                }
                AudioCommand::SetReplayGain { mode, preamp_db } => {
                    rg_mode = mode;
                    rg_preamp = preamp_db;
                    if let Some(ref cur) = current {
                        rg_stage.set_track_gain(
                            rg_mode,
                            rg_preamp,
                            cur.track.replay_gain_track_db,
                            cur.track.replay_gain_album_db,
                            cur.track.replay_gain_peak,
                        );
                        update_signal_path(
                            &signal_path,
                            &cur.track,
                            &cur.decoder,
                            output_opt.as_ref().map(|o| &o.0),
                            &rg_stage,
                            &eq_config,
                            &crossfade_config,
                            resampler.is_some(),
                        );
                    }
                }
                AudioCommand::PreloadNext { track } => {
                    pending_next_track = track.clone();
                    next_preloaded = None;
                    if let Some(t) = track
                        && let Ok(dec) = SymphoniaDecoder::open(&t.path.to_string_lossy(), &source)
                    {
                        next_preloaded = Some(ActiveStream {
                            track: t,
                            decoder: dec,
                            decoded_source_frames: 0,
                        });
                    }
                }
                AudioCommand::RefreshDevices => {
                    if let Ok(devs) = list_output_devices() {
                        let should_switch = if let Some(ref pref) = preferred_device {
                            let pref_available = devs.iter().any(|d| d.name == *pref);
                            let on_pref = output_opt
                                .as_ref()
                                .is_some_and(|o| o.0.device_name == *pref);
                            pref_available && !on_pref
                        } else {
                            let default_name =
                                devs.iter().find(|d| d.is_default).map(|d| d.name.as_str());
                            let current_name =
                                output_opt.as_ref().map(|o| o.0.device_name.as_str());
                            output_opt.is_none()
                                || (default_name.is_some() && default_name != current_name)
                        };

                        if should_switch {
                            let was_playing = telemetry.playback_state() == PlaybackState::Playing;
                            let pos_ms = telemetry.position_ms();
                            telemetry.set_playback_state(PlaybackState::Stopped);
                            output_opt = None;
                            xfade_incoming = None;
                            xfade_mixer.reset();
                            pending_out.clear();
                            pending_offset = 0;

                            let target_sr = current.as_ref().map(|c| c.decoder.info().sample_rate);
                            let target_ch = current.as_ref().map(|c| c.decoder.info().channels);
                            match open_device(
                                preferred_device.as_deref(),
                                output_mode,
                                target_sr,
                                target_ch,
                            ) {
                                Ok(opened) => {
                                    let recovered_name = opened.0.device_name.clone();
                                    if let Some(ref mut cur) = current {
                                        let _ = cur.decoder.seek_ms(pos_ms);
                                        cur.decoded_source_frames = (pos_ms
                                            * cur.decoder.info().sample_rate as u64)
                                            / 1_000;
                                        written_stream_frames =
                                            telemetry.stream_frames.load(Ordering::Acquire);
                                        telemetry.set_position_ms(pos_ms, opened.0.sample_rate);
                                        resampler = configure_resampler(
                                            cur.decoder.info().sample_rate,
                                            opened.0.sample_rate,
                                            opened.0.channels,
                                        );
                                        eq_stage.configure(opened.0.sample_rate, opened.0.channels);
                                        limiter_stage
                                            .configure(opened.0.sample_rate, opened.0.channels);
                                        update_signal_path(
                                            &signal_path,
                                            &cur.track,
                                            &cur.decoder,
                                            Some(&opened.0),
                                            &rg_stage,
                                            &eq_config,
                                            &crossfade_config,
                                            resampler.is_some(),
                                        );
                                        telemetry.set_playback_state(if was_playing {
                                            PlaybackState::Playing
                                        } else {
                                            PlaybackState::Paused
                                        });
                                    }
                                    output_opt = Some(opened);
                                    let _ = event_tx.send(EngineEvent::DeviceRecovered {
                                        device_name: recovered_name,
                                        paused: false,
                                    });
                                }
                                Err(e) => {
                                    let _ = event_tx.send(EngineEvent::Error(e.to_string()));
                                }
                            }
                        }
                    }
                }
                AudioCommand::SelectDevice(dev) => {
                    preferred_device = dev;
                    let was_playing = telemetry.playback_state() == PlaybackState::Playing;
                    let pos_ms = telemetry.position_ms();
                    telemetry.set_playback_state(PlaybackState::Stopped);
                    output_opt = None;
                    xfade_incoming = None;
                    xfade_mixer.reset();
                    pending_out.clear();
                    pending_offset = 0;

                    let target_sr = current.as_ref().map(|c| c.decoder.info().sample_rate);
                    let target_ch = current.as_ref().map(|c| c.decoder.info().channels);

                    match open_device(
                        preferred_device.as_deref(),
                        output_mode,
                        target_sr,
                        target_ch,
                    ) {
                        Ok(opened) => {
                            if let Some(ref mut cur) = current {
                                let _ = cur.decoder.seek_ms(pos_ms);
                                cur.decoded_source_frames =
                                    (pos_ms * cur.decoder.info().sample_rate as u64) / 1_000;
                                written_stream_frames =
                                    telemetry.stream_frames.load(Ordering::Acquire);
                                telemetry.set_position_ms(pos_ms, opened.0.sample_rate);
                                resampler = configure_resampler(
                                    cur.decoder.info().sample_rate,
                                    opened.0.sample_rate,
                                    opened.0.channels,
                                );
                                eq_stage.configure(opened.0.sample_rate, opened.0.channels);
                                limiter_stage.configure(opened.0.sample_rate, opened.0.channels);
                                update_signal_path(
                                    &signal_path,
                                    &cur.track,
                                    &cur.decoder,
                                    Some(&opened.0),
                                    &rg_stage,
                                    &eq_config,
                                    &crossfade_config,
                                    resampler.is_some(),
                                );
                            }
                            output_opt = Some(opened);
                            if was_playing && current.is_some() {
                                telemetry.set_playback_state(PlaybackState::Playing);
                            }
                        }
                        Err(e) => {
                            let _ = event_tx.send(EngineEvent::Error(e.to_string()));
                        }
                    }
                }
                AudioCommand::SeekMs(mut ms) => {
                    // Coalesce any queued SeekMs commands so rapid stepping/scrubbing jumps once.
                    while let Ok(next_cmd) = cmd_rx.try_recv() {
                        match next_cmd {
                            AudioCommand::SeekMs(newer_ms) => ms = newer_ms,
                            other => pending_cmds.push_back(other),
                        }
                    }
                    if let Some(ref mut cur) = current {
                        telemetry.flush_ring.store(true, Ordering::Release);
                        match cur.decoder.seek_ms(ms) {
                            Ok(_) => {
                                cur.decoded_source_frames =
                                    (ms * cur.decoder.info().sample_rate as u64) / 1_000;
                                xfade_incoming = None;
                                xfade_mixer.reset();
                                pending_out.clear();
                                pending_offset = 0;
                                if let Some(ref mut r) = resampler {
                                    r.reset();
                                }
                                eq_stage.reset();
                                limiter_stage.reset();
                                let wait_start = std::time::Instant::now();
                                while telemetry.flush_ring.load(Ordering::Acquire)
                                    && wait_start.elapsed() < Duration::from_millis(30)
                                {
                                    thread::sleep(Duration::from_millis(1));
                                }
                                written_stream_frames =
                                    telemetry.stream_frames.load(Ordering::Acquire);
                                let out_sr = output_opt
                                    .as_ref()
                                    .map(|o| o.0.sample_rate)
                                    .unwrap_or_else(|| cur.decoder.info().sample_rate);
                                telemetry.set_position_ms(ms, out_sr);
                            }
                            Err(e) => {
                                telemetry.flush_ring.store(false, Ordering::Release);
                                let _ = event_tx.send(EngineEvent::Error(e.to_string()));
                            }
                        }
                    }
                }
                AudioCommand::PlayTrack { mut track } => {
                    // Coalesce rapid track switches so only the latest selection is opened.
                    while let Ok(next_cmd) = cmd_rx.try_recv() {
                        match next_cmd {
                            AudioCommand::PlayTrack { track: newer } => track = newer,
                            other => pending_cmds.push_back(other),
                        }
                    }

                    // Flush any stale audio from the previous track immediately.
                    telemetry.flush_ring.store(true, Ordering::Release);
                    let wait_start = std::time::Instant::now();
                    while telemetry.flush_ring.load(Ordering::Acquire)
                        && wait_start.elapsed() < Duration::from_millis(30)
                    {
                        thread::sleep(Duration::from_millis(1));
                    }
                    written_stream_frames = telemetry.stream_frames.load(Ordering::Acquire);

                    let uri = track.path.to_string_lossy().to_string();
                    match SymphoniaDecoder::open(&uri, &source) {
                        Ok(dec) => {
                            pending_out.clear();
                            pending_offset = 0;
                            next_preloaded = None;
                            pending_next_track = None;
                            ab_loop = None;
                            xfade_incoming = None;
                            xfade_mixer.reset();

                            let dec_sr = dec.info().sample_rate;
                            let dec_ch = dec.info().channels;

                            let needs_exclusive_reopen = output_mode == OutputMode::Exclusive
                                && output_opt
                                    .as_ref()
                                    .map(|(h, _, _, _)| !h.is_exclusive || h.sample_rate != dec_sr)
                                    .unwrap_or(true);

                            if needs_exclusive_reopen {
                                telemetry.set_playback_state(PlaybackState::Stopped);
                                output_opt = None;
                                written_stream_frames = 0;
                                telemetry.stream_frames.store(0, Ordering::Release);
                            }

                            if output_opt.is_none()
                                && let Ok(opened) = open_device(
                                    preferred_device.as_deref(),
                                    output_mode,
                                    Some(dec_sr),
                                    Some(dec_ch),
                                )
                            {
                                output_opt = Some(opened);
                            }

                            if let Some((ref handle, _, ref mut bnd_tx, _)) = output_opt {
                                rg_stage.set_track_gain(
                                    rg_mode,
                                    rg_preamp,
                                    track.replay_gain_track_db,
                                    track.replay_gain_album_db,
                                    track.replay_gain_peak,
                                );
                                resampler = configure_resampler(
                                    dec_sr,
                                    handle.sample_rate,
                                    handle.channels,
                                );
                                eq_stage.configure(handle.sample_rate, handle.channels);
                                limiter_stage.configure(handle.sample_rate, handle.channels);
                                eq_stage.reset();
                                limiter_stage.reset();
                                let _ = bnd_tx.push(TrackBoundary {
                                    track_id: track.id,
                                    sample_rate: handle.sample_rate,
                                    start_frame_in_stream: written_stream_frames,
                                    start_position_ms: 0,
                                });
                                telemetry
                                    .current_track_id
                                    .store(track.id.0 as u64, Ordering::Release);
                                telemetry
                                    .track_sample_rate
                                    .store(handle.sample_rate, Ordering::Release);
                                telemetry.played_frames.store(0, Ordering::Release);
                                telemetry.set_limiter_state(false, 0.0);
                                last_reported_track_id = track.id.0 as u64;
                                update_signal_path(
                                    &signal_path,
                                    &track,
                                    &dec,
                                    Some(handle),
                                    &rg_stage,
                                    &eq_config,
                                    &crossfade_config,
                                    resampler.is_some(),
                                );
                                telemetry.set_playback_state(PlaybackState::Playing);
                                let _ = event_tx.send(EngineEvent::TrackStarted(track.id));
                            }

                            current = Some(ActiveStream {
                                track,
                                decoder: dec,
                                decoded_source_frames: 0,
                            });
                        }
                        Err(e) => {
                            let _ = event_tx.send(EngineEvent::Error(e.to_string()));
                        }
                    }
                }
                AudioCommand::LoadPaused { track, position_ms } => {
                    telemetry.flush_ring.store(true, Ordering::Release);
                    let uri = track.path.to_string_lossy().to_string();
                    match SymphoniaDecoder::open(&uri, &source) {
                        Ok(mut dec) => {
                            pending_out.clear();
                            pending_offset = 0;
                            next_preloaded = None;
                            pending_next_track = None;
                            ab_loop = None;
                            xfade_incoming = None;
                            xfade_mixer.reset();
                            if position_ms > 0 {
                                let _ = dec.seek_ms(position_ms);
                            }

                            let dec_sr = dec.info().sample_rate;
                            let dec_ch = dec.info().channels;

                            if output_opt.is_none()
                                && let Ok(opened) = open_device(
                                    preferred_device.as_deref(),
                                    output_mode,
                                    Some(dec_sr),
                                    Some(dec_ch),
                                )
                            {
                                output_opt = Some(opened);
                            }

                            if let Some((ref handle, _, _, _)) = output_opt {
                                rg_stage.set_track_gain(
                                    rg_mode,
                                    rg_preamp,
                                    track.replay_gain_track_db,
                                    track.replay_gain_album_db,
                                    track.replay_gain_peak,
                                );
                                resampler = configure_resampler(
                                    dec_sr,
                                    handle.sample_rate,
                                    handle.channels,
                                );
                                eq_stage.configure(handle.sample_rate, handle.channels);
                                limiter_stage.configure(handle.sample_rate, handle.channels);
                                telemetry
                                    .current_track_id
                                    .store(track.id.0 as u64, Ordering::Release);
                                telemetry.set_position_ms(position_ms, handle.sample_rate);
                                last_reported_track_id = track.id.0 as u64;
                                update_signal_path(
                                    &signal_path,
                                    &track,
                                    &dec,
                                    Some(handle),
                                    &rg_stage,
                                    &eq_config,
                                    &crossfade_config,
                                    resampler.is_some(),
                                );
                                telemetry.set_playback_state(PlaybackState::Paused);
                            }

                            let start_frames = (position_ms * dec_sr as u64) / 1_000;
                            current = Some(ActiveStream {
                                track,
                                decoder: dec,
                                decoded_source_frames: start_frames,
                            });
                        }
                        Err(e) => {
                            let _ = event_tx.send(EngineEvent::Error(e.to_string()));
                        }
                    }
                }
            }
        }

        // Fill ring buffer if playing
        if telemetry.playback_state() != PlaybackState::Playing {
            continue;
        }

        let mut exclusive_rate_switch: Option<ActiveStream> = None;

        {
            let Some((ref handle, ref mut pcm_tx, ref mut bnd_tx, _cap)) = output_opt else {
                continue;
            };

            let out_channels = handle.channels as usize;
            let out_sr = handle.sample_rate;
            let out_ch_u16 = handle.channels;
            let is_exclusive = handle.is_exclusive;

            // Push any leftover pending samples first
            if pending_offset < pending_out.len() {
                let avail_slots = pcm_tx.slots();
                let remaining = pending_out.len() - pending_offset;
                let to_write = avail_slots.min(remaining);
                let aligned = (to_write / out_channels) * out_channels;
                if aligned > 0 {
                    for &s in &pending_out[pending_offset..pending_offset + aligned] {
                        let _ = pcm_tx.push(s);
                    }
                    pending_offset += aligned;
                    written_stream_frames += (aligned / out_channels) as u64;
                }
                if pending_offset < pending_out.len() {
                    thread::sleep(Duration::from_millis(4));
                    continue;
                }
                pending_out.clear();
                pending_offset = 0;
            }

            // Decode next packet if ring has room
            if pcm_tx.slots() < out_channels * 1024 {
                thread::sleep(Duration::from_millis(4));
                continue;
            }

            let Some(ref mut cur) = current else {
                continue;
            };

            // Check if smart crossfade should start before current track ends
            if !xfade_mixer.is_active() && crossfade_config.enabled && cur.track.duration_ms > 0 {
                let cur_sr = cur.decoder.info().sample_rate.max(1) as u64;
                let decoded_ms = (cur.decoded_source_frames * 1_000) / cur_sr;
                let max_fade_ms = (cur.track.duration_ms as f32 * 0.25) as u64;
                let fade_ms = ((crossfade_config.duration_secs * 1_000.0) as u64).min(max_fade_ms);
                let remaining_ms = cur.track.duration_ms.saturating_sub(decoded_ms);

                if fade_ms >= 200
                    && remaining_ms <= fade_ms
                    && let Some(next_candidate) = next_preloaded
                        .as_ref()
                        .map(|s| &s.track)
                        .or(pending_next_track.as_ref())
                    && should_crossfade(
                        &cur.track,
                        next_candidate,
                        &crossfade_config,
                        shuffle_enabled,
                    )
                {
                    let next_stream = next_preloaded.take().or_else(|| {
                        pending_next_track.take().and_then(|t| {
                            SymphoniaDecoder::open(&t.path.to_string_lossy(), &source)
                                .ok()
                                .map(|decoder| ActiveStream {
                                    track: t,
                                    decoder,
                                    decoded_source_frames: 0,
                                })
                        })
                    });

                    if let Some(next) = next_stream {
                        let mut next_rg = ReplayGainStage::default();
                        next_rg.set_track_gain(
                            rg_mode,
                            rg_preamp,
                            next.track.replay_gain_track_db,
                            next.track.replay_gain_album_db,
                            next.track.replay_gain_peak,
                        );
                        let next_resampler = configure_resampler(
                            next.decoder.info().sample_rate,
                            out_sr,
                            out_ch_u16,
                        );
                        xfade_mixer.start(
                            crossfade_config.duration_secs,
                            out_sr,
                            out_ch_u16,
                            cur.track.duration_ms,
                        );
                        let _ = bnd_tx.push(TrackBoundary {
                            track_id: next.track.id,
                            sample_rate: out_sr,
                            start_frame_in_stream: written_stream_frames,
                            start_position_ms: 0,
                        });
                        update_signal_path(
                            &signal_path,
                            &next.track,
                            &next.decoder,
                            Some(handle),
                            &next_rg,
                            &eq_config,
                            &crossfade_config,
                            next_resampler.is_some(),
                        );
                        xfade_incoming = Some(CrossfadeIncoming {
                            stream: next,
                            rg_stage: next_rg,
                            resampler: next_resampler,
                            pcm_queue: Vec::with_capacity(32_768),
                            pcm_offset: 0,
                        });
                    }
                }
            }

            match cur.decoder.next_pcm_packet(&mut decode_buf) {
                Ok(true) => {
                    let in_channels = cur.decoder.info().channels as usize;
                    cur.decoded_source_frames += (decode_buf.len() / in_channels.max(1)) as u64;
                    remap_channels(&decode_buf, in_channels, &mut channel_buf, out_channels);
                    rg_stage.process(&mut channel_buf);

                    if let Some(ref mut r) = resampler {
                        resampled_buf.clear();
                        if let Err(e) = r.process_interleaved(&channel_buf, &mut resampled_buf) {
                            let _ = event_tx.send(EngineEvent::Error(e.to_string()));
                            continue;
                        }
                        pending_out.extend_from_slice(&resampled_buf);
                    } else {
                        pending_out.extend_from_slice(&channel_buf);
                    }

                    if let Some((a_ms, b_ms)) = ab_loop {
                        let cur_sr = cur.decoder.info().sample_rate.max(1) as u64;
                        let decoded_ms = (cur.decoded_source_frames * 1_000) / cur_sr;
                        if decoded_ms >= b_ms && cur.decoder.seek_ms(a_ms).is_ok() {
                            cur.decoded_source_frames = (a_ms * cur_sr) / 1_000;
                            if let Some(ref mut r) = resampler {
                                r.reset();
                            }
                            let _ = bnd_tx.push(TrackBoundary {
                                track_id: cur.track.id,
                                sample_rate: out_sr,
                                start_frame_in_stream: written_stream_frames
                                    + (pending_out.len() / out_channels) as u64,
                                start_position_ms: a_ms,
                            });
                        }
                    }

                    if xfade_mixer.is_active()
                        && let Some(ref mut inc) = xfade_incoming
                    {
                        let out_frames = pending_out.len() / out_channels;
                        while (inc.pcm_queue.len() - inc.pcm_offset) < pending_out.len() {
                            match inc.stream.decoder.next_pcm_packet(&mut in_decode_buf) {
                                Ok(true) => {
                                    let inc_ch = inc.stream.decoder.info().channels as usize;
                                    inc.stream.decoded_source_frames +=
                                        (in_decode_buf.len() / inc_ch.max(1)) as u64;
                                    remap_channels(
                                        &in_decode_buf,
                                        inc_ch,
                                        &mut in_channel_buf,
                                        out_channels,
                                    );
                                    inc.rg_stage.process(&mut in_channel_buf);
                                    if let Some(ref mut ir) = inc.resampler {
                                        in_resampled_buf.clear();
                                        let _ = ir.process_interleaved(
                                            &in_channel_buf,
                                            &mut in_resampled_buf,
                                        );
                                        inc.pcm_queue.extend_from_slice(&in_resampled_buf);
                                    } else {
                                        inc.pcm_queue.extend_from_slice(&in_channel_buf);
                                    }
                                }
                                Ok(false) | Err(_) => break,
                            }
                        }
                        let avail_in = inc.pcm_queue.len() - inc.pcm_offset;
                        let in_slice = if avail_in >= pending_out.len() {
                            &inc.pcm_queue[inc.pcm_offset..inc.pcm_offset + pending_out.len()]
                        } else {
                            &inc.pcm_queue[inc.pcm_offset..]
                        };
                        let done = xfade_mixer.mix_frames(
                            &pending_out,
                            in_slice,
                            out_frames,
                            &mut mixed_buf,
                        );
                        inc.pcm_offset =
                            (inc.pcm_offset + pending_out.len()).min(inc.pcm_queue.len());
                        pending_out.clear();
                        pending_out.extend_from_slice(&mixed_buf);

                        if done && let Some(mut finished_inc) = xfade_incoming.take() {
                            rg_stage = finished_inc.rg_stage;
                            resampler = finished_inc.resampler;
                            if finished_inc.pcm_offset < finished_inc.pcm_queue.len() {
                                pending_out.extend_from_slice(
                                    &finished_inc.pcm_queue[finished_inc.pcm_offset..],
                                );
                            }
                            finished_inc.pcm_queue.clear();
                            ab_loop = None;
                            current = Some(finished_inc.stream);
                        }
                    }

                    eq_stage.process(&mut pending_out);
                    if eq_stage.is_enabled() {
                        limiter_stage.process(&mut pending_out);
                        telemetry.set_limiter_state(
                            limiter_stage.is_engaged(),
                            limiter_stage.gain_reduction_db(),
                        );
                    } else {
                        telemetry.set_limiter_state(false, 0.0);
                    }
                    pending_offset = 0;
                }
                Ok(false) => {
                    if let Some((a_ms, _)) = ab_loop
                        && cur.decoder.seek_ms(a_ms).is_ok()
                    {
                        let cur_sr = cur.decoder.info().sample_rate.max(1) as u64;
                        cur.decoded_source_frames = (a_ms * cur_sr) / 1_000;
                        if let Some(ref mut r) = resampler {
                            r.reset();
                        }
                        let _ = bnd_tx.push(TrackBoundary {
                            track_id: cur.track.id,
                            sample_rate: out_sr,
                            start_frame_in_stream: written_stream_frames,
                            start_position_ms: a_ms,
                        });
                        continue;
                    }
                    if let Some(finished_inc) = xfade_incoming.take() {
                        xfade_mixer.reset();
                        rg_stage = finished_inc.rg_stage;
                        resampler = finished_inc.resampler;
                        if finished_inc.pcm_offset < finished_inc.pcm_queue.len() {
                            pending_out.extend_from_slice(
                                &finished_inc.pcm_queue[finished_inc.pcm_offset..],
                            );
                            eq_stage.process(&mut pending_out);
                            if eq_stage.is_enabled() {
                                limiter_stage.process(&mut pending_out);
                                telemetry.set_limiter_state(
                                    limiter_stage.is_engaged(),
                                    limiter_stage.gain_reduction_db(),
                                );
                            }
                            pending_offset = 0;
                        }
                        current = Some(finished_inc.stream);
                        continue;
                    }

                    // Gapless splice to preloaded next track if available
                    let next_stream = next_preloaded.take().or_else(|| {
                        pending_next_track.take().and_then(|t| {
                            SymphoniaDecoder::open(&t.path.to_string_lossy(), &source)
                                .ok()
                                .map(|decoder| ActiveStream {
                                    track: t,
                                    decoder,
                                    decoded_source_frames: 0,
                                })
                        })
                    });

                    if let Some(next) = next_stream {
                        if output_mode == OutputMode::Exclusive
                            && (!is_exclusive || next.decoder.info().sample_rate != out_sr)
                        {
                            exclusive_rate_switch = Some(next);
                        } else {
                            rg_stage.set_track_gain(
                                rg_mode,
                                rg_preamp,
                                next.track.replay_gain_track_db,
                                next.track.replay_gain_album_db,
                                next.track.replay_gain_peak,
                            );
                            resampler = configure_resampler(
                                next.decoder.info().sample_rate,
                                out_sr,
                                out_ch_u16,
                            );
                            let _ = bnd_tx.push(TrackBoundary {
                                track_id: next.track.id,
                                sample_rate: out_sr,
                                start_frame_in_stream: written_stream_frames,
                                start_position_ms: 0,
                            });
                            update_signal_path(
                                &signal_path,
                                &next.track,
                                &next.decoder,
                                Some(handle),
                                &rg_stage,
                                &eq_config,
                                &crossfade_config,
                                resampler.is_some(),
                            );
                            current = Some(next);
                        }
                    } else {
                        // Wait for ring to drain, then signal PlaybackFinished
                        if telemetry.stream_frames.load(Ordering::Acquire) >= written_stream_frames
                        {
                            current = None;
                            ab_loop = None;
                            telemetry.set_playback_state(PlaybackState::Stopped);
                            telemetry.set_limiter_state(false, 0.0);
                            let _ = event_tx.send(EngineEvent::PlaybackFinished);
                        } else {
                            thread::sleep(Duration::from_millis(8));
                        }
                    }
                }
                Err(e) => {
                    let _ = event_tx.send(EngineEvent::Error(e.to_string()));
                    current = None;
                    xfade_incoming = None;
                    xfade_mixer.reset();
                    telemetry.set_playback_state(PlaybackState::Stopped);
                    telemetry.set_limiter_state(false, 0.0);
                }
            }
        }

        if let Some(next) = exclusive_rate_switch {
            // Drain remaining ring buffer before switching DAC sample rate
            while telemetry.stream_frames.load(Ordering::Acquire) < written_stream_frames {
                thread::sleep(Duration::from_millis(5));
            }
            let next_sr = next.decoder.info().sample_rate;
            let next_ch = next.decoder.info().channels;
            telemetry.set_playback_state(PlaybackState::Stopped);
            output_opt = None;
            written_stream_frames = 0;
            telemetry.stream_frames.store(0, Ordering::Release);

            match open_device(
                preferred_device.as_deref(),
                output_mode,
                Some(next_sr),
                Some(next_ch),
            ) {
                Ok(mut opened) => {
                    rg_stage.set_track_gain(
                        rg_mode,
                        rg_preamp,
                        next.track.replay_gain_track_db,
                        next.track.replay_gain_album_db,
                        next.track.replay_gain_peak,
                    );
                    resampler =
                        configure_resampler(next_sr, opened.0.sample_rate, opened.0.channels);
                    eq_stage.configure(opened.0.sample_rate, opened.0.channels);
                    limiter_stage.configure(opened.0.sample_rate, opened.0.channels);
                    eq_stage.reset();
                    limiter_stage.reset();
                    let _ = opened.2.push(TrackBoundary {
                        track_id: next.track.id,
                        sample_rate: opened.0.sample_rate,
                        start_frame_in_stream: 0,
                        start_position_ms: 0,
                    });
                    telemetry
                        .current_track_id
                        .store(next.track.id.0 as u64, Ordering::Release);
                    telemetry
                        .track_sample_rate
                        .store(opened.0.sample_rate, Ordering::Release);
                    telemetry.played_frames.store(0, Ordering::Release);
                    last_reported_track_id = next.track.id.0 as u64;
                    update_signal_path(
                        &signal_path,
                        &next.track,
                        &next.decoder,
                        Some(&opened.0),
                        &rg_stage,
                        &eq_config,
                        &crossfade_config,
                        resampler.is_some(),
                    );
                    output_opt = Some(opened);
                    telemetry.set_playback_state(PlaybackState::Playing);
                    let _ = event_tx.send(EngineEvent::TrackStarted(next.track.id));
                    current = Some(next);
                }
                Err(e) => {
                    let _ = event_tx.send(EngineEvent::Error(e.to_string()));
                    current = None;
                }
            }
        }
    }
}

fn configure_resampler(src_sr: u32, dst_sr: u32, channels: u16) -> Option<ResamplerPipeline> {
    if src_sr == dst_sr || src_sr == 0 || dst_sr == 0 {
        None
    } else {
        ResamplerPipeline::new(src_sr as usize, dst_sr as usize, channels as usize).ok()
    }
}

fn remap_channels(input: &[f32], in_ch: usize, output: &mut Vec<f32>, out_ch: usize) {
    output.clear();
    if in_ch == out_ch {
        output.extend_from_slice(input);
        return;
    }
    let frames = input.len() / in_ch.max(1);
    output.reserve(frames * out_ch);
    for f in 0..frames {
        let base = f * in_ch;
        if in_ch == 1 && out_ch >= 2 {
            let mono = input[base];
            output.push(mono);
            output.push(mono);
            for _ in 2..out_ch {
                output.push(0.0);
            }
        } else {
            for ch in 0..out_ch {
                output.push(if ch < in_ch { input[base + ch] } else { 0.0 });
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn update_signal_path(
    signal_path: &Arc<std::sync::RwLock<SignalPath>>,
    track: &Track,
    decoder: &SymphoniaDecoder,
    handle: Option<&OutputStreamHandle>,
    rg_stage: &ReplayGainStage,
    eq_config: &EqConfig,
    crossfade_config: &CrossfadeConfig,
    resampler_active: bool,
) {
    if let Ok(mut sp) = signal_path.write() {
        let info = decoder.info();
        sp.codec = track.codec.clone();
        sp.source_sample_rate = info.sample_rate;
        sp.source_bit_depth = track.bit_depth.or(info.bit_depth);
        sp.source_channels = info.channels;
        sp.bitrate_kbps = track.bitrate_kbps;
        if let Some(h) = handle {
            sp.device_name = h.device_name.clone();
            sp.device_sample_rate = h.sample_rate;
            sp.exclusive_active = h.is_exclusive;
            sp.device_bit_depth = h.bit_depth;
            sp.exclusive_fallback_reason = h.fallback_reason.clone();
        }
        sp.resampler_active = resampler_active;
        sp.replay_gain_applied_db = rg_stage.applied_db();
        sp.peak_headroom_db = track
            .replay_gain_peak
            .filter(|&p| p > 0.0)
            .map(|p| -20.0 * p.log10());
        sp.eq_active = eq_config.enabled;
        sp.eq_preset_name = eq_config.active_preset.clone();
        sp.eq_preamp_db = eq_config.preamp_db;
        sp.crossfade_enabled = crossfade_config.enabled;
        sp.crossfade_duration_secs = crossfade_config.duration_secs;
    }
}
