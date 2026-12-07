use crate::AudioError;
use crate::dither::TpdfDitherer;
use crate::dsp::VolumeRamp;
use crate::ring::{AtomicTelemetry, TrackBoundary};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, Stream, StreamConfig};
use orien_core::{
    AudioDeviceInfo, BufferProfile, DacCapabilities, DitherMode, OutputMode, PlaybackState,
};
use rtrb::{Consumer, Producer};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

pub enum StreamBackend {
    Cpal(Stream),
    #[cfg(target_os = "windows")]
    WasapiExclusive(crate::wasapi_exclusive::WasapiExclusiveHandle),
}

pub struct OutputStreamHandle {
    _backend: StreamBackend,
    pub device_name: String,
    pub sample_rate: u32,
    pub channels: u16,
    pub is_exclusive: bool,
    pub exclusive_negotiated_from: Option<u32>,
    pub bit_depth: Option<u16>,
    pub buffer_ms: Option<f32>,
    pub fallback_reason: Option<String>,
}

pub fn probe_output_capabilities() -> HashMap<String, DacCapabilities> {
    #[cfg(target_os = "windows")]
    {
        crate::wasapi_exclusive::probe_all_device_capabilities()
    }
    #[cfg(not(target_os = "windows"))]
    {
        HashMap::new()
    }
}

pub fn list_output_devices() -> Result<Vec<AudioDeviceInfo>, AudioError> {
    let host = cpal::default_host();
    let default_name = host
        .default_output_device()
        .and_then(|d| d.description().ok().map(|desc| desc.name().to_string()));

    let devices = host
        .output_devices()
        .map_err(|e| AudioError::Device(e.to_string()))?;

    let mut out = Vec::new();
    for dev in devices {
        let Ok(desc) = dev.description() else {
            continue;
        };
        let name = desc.name().to_string();
        let Ok(cfg) = dev.default_output_config() else {
            continue;
        };
        let is_default = default_name.as_deref() == Some(name.as_str());
        out.push(AudioDeviceInfo {
            id: name.clone(),
            name,
            is_default,
            default_sample_rate: cfg.sample_rate(),
            max_channels: cfg.channels(),
        });
    }
    Ok(out)
}

#[allow(clippy::too_many_arguments)]
pub fn open_output_stream(
    preferred_device: Option<&str>,
    mode: OutputMode,
    buffer_profile: BufferProfile,
    target_sample_rate: Option<u32>,
    target_channels: Option<u16>,
    mut pcm_rx: Consumer<f32>,
    mut boundary_rx: Consumer<TrackBoundary>,
    mut tap_tx: Producer<[f32; 2]>,
    telemetry: Arc<AtomicTelemetry>,
    ring_capacity_samples: usize,
    stream_broken: Arc<AtomicBool>,
) -> Result<OutputStreamHandle, AudioError> {
    let mut fallback_reason: Option<String> = None;

    #[cfg(target_os = "windows")]
    if mode == OutputMode::Exclusive {
        match crate::wasapi_exclusive::open_exclusive_stream(
            preferred_device,
            target_sample_rate.unwrap_or(44_100),
            target_channels.unwrap_or(2),
            buffer_profile,
            pcm_rx,
            boundary_rx,
            tap_tx,
            Arc::clone(&telemetry),
            ring_capacity_samples,
            Arc::clone(&stream_broken),
        ) {
            Ok((
                handle,
                device_name,
                sample_rate,
                channels,
                bit_depth,
                buffer_ms,
                exclusive_negotiated_from,
            )) => {
                return Ok(OutputStreamHandle {
                    _backend: StreamBackend::WasapiExclusive(handle),
                    device_name,
                    sample_rate,
                    channels,
                    is_exclusive: true,
                    exclusive_negotiated_from,
                    bit_depth: Some(bit_depth),
                    buffer_ms: Some(buffer_ms),
                    fallback_reason: None,
                });
            }
            Err(boxed) => {
                let (err, ret_pcm, ret_bnd, ret_tap) = *boxed;
                tracing::warn!("WASAPI Exclusive unavailable ({err}); falling back to Shared Mode");
                fallback_reason = Some(err.to_string());
                pcm_rx = ret_pcm;
                boundary_rx = ret_bnd;
                tap_tx = ret_tap;
            }
        }
    }

    #[cfg(not(target_os = "windows"))]
    let _ = (mode, buffer_profile, target_sample_rate, target_channels);

    let host = cpal::default_host();
    let device = if let Some(target) = preferred_device {
        host.output_devices()
            .map_err(|e| AudioError::Device(e.to_string()))?
            .find(|d| {
                d.description()
                    .ok()
                    .map(|desc| desc.name() == target)
                    .unwrap_or(false)
            })
            .or_else(|| host.default_output_device())
    } else {
        host.default_output_device()
    }
    .ok_or_else(|| AudioError::Device("no output audio device available".to_string()))?;

    let device_name = device
        .description()
        .map(|d| d.name().to_string())
        .unwrap_or_else(|_| "Default Output".to_string());
    let supported = device
        .default_output_config()
        .map_err(|e| AudioError::Device(e.to_string()))?;

    let sample_rate = supported.sample_rate();
    let channels = supported.channels().max(1);
    let sample_format = supported.sample_format();
    let config: StreamConfig = supported.into();

    let mut ramp = VolumeRamp::new(telemetry.volume(), sample_rate);
    let mut tap_tx = tap_tx;
    let mut pending_boundary: Option<TrackBoundary> = None;
    let mut consumed_stream_frames: u64 = 0;

    let err_fn = move |err| {
        tracing::error!("audio output stream error: {err}");
        stream_broken.store(true, Ordering::Release);
    };

    let stream = match sample_format {
        SampleFormat::F32 => device.build_output_stream(
            config,
            move |data: &mut [f32], _| {
                fill_f32_buffer(
                    data,
                    channels as usize,
                    &mut pcm_rx,
                    &mut boundary_rx,
                    &mut tap_tx,
                    &mut pending_boundary,
                    &mut consumed_stream_frames,
                    &telemetry,
                    &mut ramp,
                    ring_capacity_samples,
                );
            },
            err_fn,
            None,
        ),
        SampleFormat::I16 => {
            let mut dither = TpdfDitherer::default();
            device.build_output_stream(
                config,
                move |data: &mut [i16], _| {
                    fill_i16_buffer(
                        data,
                        channels as usize,
                        &mut pcm_rx,
                        &mut boundary_rx,
                        &mut tap_tx,
                        &mut pending_boundary,
                        &mut consumed_stream_frames,
                        &telemetry,
                        &mut ramp,
                        &mut dither,
                        ring_capacity_samples,
                    );
                },
                err_fn,
                None,
            )
        }
        other => {
            return Err(AudioError::Device(format!(
                "unsupported sample format: {other:?}"
            )));
        }
    }
    .map_err(|e| AudioError::Device(e.to_string()))?;

    stream
        .play()
        .map_err(|e| AudioError::Device(e.to_string()))?;

    Ok(OutputStreamHandle {
        _backend: StreamBackend::Cpal(stream),
        device_name,
        sample_rate,
        channels,
        is_exclusive: false,
        exclusive_negotiated_from: None,
        bit_depth: None,
        buffer_ms: None,
        fallback_reason,
    })
}

#[allow(clippy::too_many_arguments)]
fn next_frame_gain(
    pcm_rx: &mut Consumer<f32>,
    boundary_rx: &mut Consumer<TrackBoundary>,
    tap_tx: &mut Producer<[f32; 2]>,
    pending_boundary: &mut Option<TrackBoundary>,
    consumed_stream_frames: &mut u64,
    telemetry: &AtomicTelemetry,
    ramp: &mut VolumeRamp,
    channels: usize,
) -> Option<[f32; 8]> {
    if pending_boundary.is_none()
        && let Ok(b) = boundary_rx.pop()
    {
        *pending_boundary = Some(b);
    }

    if let Some(b) = *pending_boundary
        && *consumed_stream_frames >= b.start_frame_in_stream
    {
        telemetry
            .current_track_id
            .store(b.track_id.0 as u64, Ordering::Release);
        telemetry
            .track_sample_rate
            .store(b.sample_rate, Ordering::Release);
        let start_frames = (b.start_position_ms * b.sample_rate.max(1) as u64) / 1_000;
        telemetry
            .played_frames
            .store(start_frames, Ordering::Release);
        *pending_boundary = None;
    }

    if pcm_rx.slots() < channels {
        return None;
    }

    let mut frame = [0.0_f32; 8];
    let ch_count = channels.min(8);
    for ch in frame.iter_mut().take(ch_count) {
        *ch = pcm_rx.pop().unwrap_or(0.0);
    }
    for _ in ch_count..channels {
        let _ = pcm_rx.pop();
    }

    let tap_sample = if !telemetry.is_muted() && telemetry.volume() > 0.001 {
        let left = frame[0];
        let right = if ch_count >= 2 { frame[1] } else { frame[0] };
        [left, right]
    } else {
        [0.0, 0.0]
    };

    let gain = ramp.next_gain();
    for s in frame.iter_mut().take(ch_count) {
        *s *= gain;
    }

    let _ = tap_tx.push(tap_sample);

    *consumed_stream_frames += 1;
    telemetry.played_frames.fetch_add(1, Ordering::Relaxed);
    telemetry
        .stream_frames
        .store(*consumed_stream_frames, Ordering::Release);
    Some(frame)
}

#[allow(clippy::too_many_arguments)]
fn flush_if_requested(
    pcm_rx: &mut Consumer<f32>,
    boundary_rx: &mut Consumer<TrackBoundary>,
    pending_boundary: &mut Option<TrackBoundary>,
    consumed_stream_frames: &mut u64,
    telemetry: &AtomicTelemetry,
    ramp: &mut VolumeRamp,
) {
    if telemetry.flush_ring.load(Ordering::Acquire) {
        while pcm_rx.pop().is_ok() {}
        while boundary_rx.pop().is_ok() {}
        *pending_boundary = None;
        *consumed_stream_frames = telemetry.stream_frames.load(Ordering::Acquire);
        ramp.snap(0.0);
        telemetry.flush_ring.store(false, Ordering::Release);
    }
}

fn resolve_dither_mode(telemetry: &AtomicTelemetry, target_vol: f32) -> DitherMode {
    let effective = match telemetry.dither_mode() {
        DitherMode::Off => DitherMode::Off,
        DitherMode::Tpdf => DitherMode::Tpdf,
        DitherMode::HighPassTpdf => DitherMode::HighPassTpdf,
        DitherMode::Auto => {
            if telemetry.signal_modified() || target_vol < 0.9999 {
                DitherMode::Tpdf
            } else {
                DitherMode::Off
            }
        }
    };
    telemetry.set_dither_active(effective != DitherMode::Off);
    effective
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn fill_f32_buffer(
    data: &mut [f32],
    channels: usize,
    pcm_rx: &mut Consumer<f32>,
    boundary_rx: &mut Consumer<TrackBoundary>,
    tap_tx: &mut Producer<[f32; 2]>,
    pending_boundary: &mut Option<TrackBoundary>,
    consumed_stream_frames: &mut u64,
    telemetry: &AtomicTelemetry,
    ramp: &mut VolumeRamp,
    ring_capacity_samples: usize,
) {
    flush_if_requested(
        pcm_rx,
        boundary_rx,
        pending_boundary,
        consumed_stream_frames,
        telemetry,
        ramp,
    );
    let state = telemetry.playback_state();
    let target_vol = if state == PlaybackState::Playing && !telemetry.is_muted() {
        telemetry.volume() * telemetry.fade_scale()
    } else {
        0.0
    };
    ramp.set_target(target_vol);
    telemetry.set_dither_active(false);

    if state != PlaybackState::Playing {
        data.fill(0.0);
        return;
    }

    let mut underrun = false;
    for chunk in data.chunks_mut(channels) {
        if let Some(frame) = next_frame_gain(
            pcm_rx,
            boundary_rx,
            tap_tx,
            pending_boundary,
            consumed_stream_frames,
            telemetry,
            ramp,
            channels,
        ) {
            for (i, sample) in chunk.iter_mut().enumerate() {
                *sample = if i < 8 { frame[i] } else { 0.0 };
            }
        } else {
            chunk.fill(0.0);
            underrun = true;
        }
    }

    if underrun {
        telemetry.underrun_count.fetch_add(1, Ordering::Relaxed);
    }
    let fill = (pcm_rx.slots() as f32 / ring_capacity_samples.max(1) as f32) * 100.0;
    telemetry.set_buffer_fill_pct(fill);
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn fill_i16_buffer(
    data: &mut [i16],
    channels: usize,
    pcm_rx: &mut Consumer<f32>,
    boundary_rx: &mut Consumer<TrackBoundary>,
    tap_tx: &mut Producer<[f32; 2]>,
    pending_boundary: &mut Option<TrackBoundary>,
    consumed_stream_frames: &mut u64,
    telemetry: &AtomicTelemetry,
    ramp: &mut VolumeRamp,
    dither: &mut TpdfDitherer,
    ring_capacity_samples: usize,
) {
    flush_if_requested(
        pcm_rx,
        boundary_rx,
        pending_boundary,
        consumed_stream_frames,
        telemetry,
        ramp,
    );
    let state = telemetry.playback_state();
    let target_vol = if state == PlaybackState::Playing && !telemetry.is_muted() {
        telemetry.volume() * telemetry.fade_scale()
    } else {
        0.0
    };
    ramp.set_target(target_vol);

    if state != PlaybackState::Playing {
        telemetry.set_dither_active(false);
        data.fill(0);
        return;
    }

    let dither_mode = resolve_dither_mode(telemetry, target_vol);
    let mut underrun = false;
    for chunk in data.chunks_mut(channels) {
        if let Some(frame) = next_frame_gain(
            pcm_rx,
            boundary_rx,
            tap_tx,
            pending_boundary,
            consumed_stream_frames,
            telemetry,
            ramp,
            channels,
        ) {
            for (i, sample) in chunk.iter_mut().enumerate() {
                let s = if i < 8 { frame[i] } else { 0.0 };
                *sample = dither.quantize_i16(s, i, dither_mode);
            }
        } else {
            chunk.fill(0);
            underrun = true;
        }
    }

    if underrun {
        telemetry.underrun_count.fetch_add(1, Ordering::Relaxed);
    }
    let fill = (pcm_rx.slots() as f32 / ring_capacity_samples.max(1) as f32) * 100.0;
    telemetry.set_buffer_fill_pct(fill);
}

#[cfg(target_os = "windows")]
#[allow(clippy::too_many_arguments)]
pub(crate) fn fill_i32_buffer(
    data: &mut [i32],
    channels: usize,
    valid_bits: u16,
    pcm_rx: &mut Consumer<f32>,
    boundary_rx: &mut Consumer<TrackBoundary>,
    tap_tx: &mut Producer<[f32; 2]>,
    pending_boundary: &mut Option<TrackBoundary>,
    consumed_stream_frames: &mut u64,
    telemetry: &AtomicTelemetry,
    ramp: &mut VolumeRamp,
    dither: &mut TpdfDitherer,
    ring_capacity_samples: usize,
) {
    flush_if_requested(
        pcm_rx,
        boundary_rx,
        pending_boundary,
        consumed_stream_frames,
        telemetry,
        ramp,
    );
    let state = telemetry.playback_state();
    let target_vol = if state == PlaybackState::Playing && !telemetry.is_muted() {
        telemetry.volume() * telemetry.fade_scale()
    } else {
        0.0
    };
    ramp.set_target(target_vol);

    if state != PlaybackState::Playing {
        telemetry.set_dither_active(false);
        data.fill(0);
        return;
    }

    let dither_mode = resolve_dither_mode(telemetry, target_vol);
    let mut underrun = false;

    for chunk in data.chunks_mut(channels) {
        if let Some(frame) = next_frame_gain(
            pcm_rx,
            boundary_rx,
            tap_tx,
            pending_boundary,
            consumed_stream_frames,
            telemetry,
            ramp,
            channels,
        ) {
            for (i, sample) in chunk.iter_mut().enumerate() {
                let s = if i < 8 { frame[i] } else { 0.0 };
                *sample = dither.quantize_i32_valid(s, valid_bits, i, dither_mode);
            }
        } else {
            chunk.fill(0);
            underrun = true;
        }
    }

    if underrun {
        telemetry.underrun_count.fetch_add(1, Ordering::Relaxed);
    }
    let fill = (pcm_rx.slots() as f32 / ring_capacity_samples.max(1) as f32) * 100.0;
    telemetry.set_buffer_fill_pct(fill);
}

#[cfg(target_os = "windows")]
#[allow(clippy::too_many_arguments)]
pub(crate) fn fill_i24_packed_buffer(
    data: &mut [u8],
    channels: usize,
    pcm_rx: &mut Consumer<f32>,
    boundary_rx: &mut Consumer<TrackBoundary>,
    tap_tx: &mut Producer<[f32; 2]>,
    pending_boundary: &mut Option<TrackBoundary>,
    consumed_stream_frames: &mut u64,
    telemetry: &AtomicTelemetry,
    ramp: &mut VolumeRamp,
    dither: &mut TpdfDitherer,
    ring_capacity_samples: usize,
) {
    flush_if_requested(
        pcm_rx,
        boundary_rx,
        pending_boundary,
        consumed_stream_frames,
        telemetry,
        ramp,
    );
    let state = telemetry.playback_state();
    let target_vol = if state == PlaybackState::Playing && !telemetry.is_muted() {
        telemetry.volume() * telemetry.fade_scale()
    } else {
        0.0
    };
    ramp.set_target(target_vol);

    if state != PlaybackState::Playing {
        telemetry.set_dither_active(false);
        data.fill(0);
        return;
    }

    let dither_mode = resolve_dither_mode(telemetry, target_vol);
    let frame_bytes = channels * 3;
    let mut underrun = false;

    for chunk in data.chunks_mut(frame_bytes) {
        if let Some(frame) = next_frame_gain(
            pcm_rx,
            boundary_rx,
            tap_tx,
            pending_boundary,
            consumed_stream_frames,
            telemetry,
            ramp,
            channels,
        ) {
            for (i, dst) in chunk.as_chunks_mut::<3>().0.iter_mut().enumerate() {
                let s = if i < 8 { frame[i] } else { 0.0 };
                let q = dither.quantize_i24(s, i, dither_mode);
                let bytes = q.to_le_bytes();
                dst[0] = bytes[0];
                dst[1] = bytes[1];
                dst[2] = bytes[2];
            }
        } else {
            chunk.fill(0);
            underrun = true;
        }
    }

    if underrun {
        telemetry.underrun_count.fetch_add(1, Ordering::Relaxed);
    }
    let fill = (pcm_rx.slots() as f32 / ring_capacity_samples.max(1) as f32) * 100.0;
    telemetry.set_buffer_fill_pct(fill);
}
