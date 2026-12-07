use crate::AudioError;
use crate::dither::TpdfDitherer;
use crate::dsp::VolumeRamp;
use crate::output::{fill_f32_buffer, fill_i16_buffer, fill_i24_packed_buffer, fill_i32_buffer};
use crate::ring::{AtomicTelemetry, TrackBoundary};
use orien_core::{BufferProfile, DacCapabilities};
use rtrb::{Consumer, Producer};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use wasapi::{DeviceEnumerator, Direction, SampleType, StreamMode, WaveFormat, initialize_mta};

pub struct WasapiExclusiveHandle {
    stop_flag: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl Drop for WasapiExclusiveHandle {
    fn drop(&mut self) {
        self.stop_flag.store(true, Ordering::Release);
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

#[derive(Clone, Copy)]
enum ExclusiveSampleFmt {
    F32,
    I32(u16),
    I24Packed,
    I16,
}

const STANDARD_AUDIOPHILE_RATES: [u32; 8] = [
    44_100, 48_000, 88_200, 96_000, 176_400, 192_000, 352_800, 384_000,
];

const EXCLUSIVE_FORMAT_CANDIDATES: [(usize, usize, SampleType, ExclusiveSampleFmt); 4] = [
    (32, 32, SampleType::Float, ExclusiveSampleFmt::F32),
    (32, 24, SampleType::Int, ExclusiveSampleFmt::I32(24)),
    (24, 24, SampleType::Int, ExclusiveSampleFmt::I24Packed),
    (16, 16, SampleType::Int, ExclusiveSampleFmt::I16),
];

pub fn select_best_exclusive_rate(target_sr: u32, supported_rates: &[u32]) -> Option<u32> {
    if supported_rates.is_empty() || target_sr == 0 {
        return None;
    }
    if supported_rates.contains(&target_sr) {
        return Some(target_sr);
    }
    if let Some(&up) = supported_rates
        .iter()
        .filter(|&&r| r > target_sr && r.is_multiple_of(target_sr))
        .min()
    {
        return Some(up);
    }
    if let Some(&down) = supported_rates
        .iter()
        .filter(|&&r| r > 0 && r < target_sr && target_sr.is_multiple_of(r))
        .max()
    {
        return Some(down);
    }
    supported_rates
        .iter()
        .copied()
        .min_by_key(|&r| (r.abs_diff(target_sr), r < target_sr, r))
}

fn negotiate_exclusive_format(
    audio_client: &wasapi::AudioClient,
    sample_rate: u32,
    channels: u16,
) -> Option<(WaveFormat, ExclusiveSampleFmt, u16)> {
    for &(store_bits, valid_bits, stype, kind) in &EXCLUSIVE_FORMAT_CANDIDATES {
        let desired = WaveFormat::new(
            store_bits,
            valid_bits,
            stype,
            sample_rate as usize,
            channels as usize,
            None,
        );
        if let Ok(supported) = audio_client.is_supported_exclusive_with_quirks(&desired) {
            return Some((supported, kind, valid_bits as u16));
        }
    }
    None
}

fn probe_exclusive_rates(
    audio_client: &wasapi::AudioClient,
    channels: u16,
) -> (Vec<u32>, Option<u16>) {
    let mut rates = Vec::new();
    let mut max_bits: Option<u16> = None;
    let ch = channels.clamp(1, 8);
    for &rate in &STANDARD_AUDIOPHILE_RATES {
        if let Some((_, _, bits)) = negotiate_exclusive_format(audio_client, rate, ch) {
            rates.push(rate);
            max_bits = Some(max_bits.map_or(bits, |cur| cur.max(bits)));
        }
    }
    (rates, max_bits)
}

pub fn probe_all_device_capabilities() -> HashMap<String, DacCapabilities> {
    let _ = initialize_mta();
    let mut out = HashMap::new();
    let Ok(enumerator) = DeviceEnumerator::new() else {
        return out;
    };
    let Ok(collection) = enumerator.get_device_collection(Direction::Render) else {
        return out;
    };
    let Ok(count) = collection.get_nbr_devices() else {
        return out;
    };
    for i in 0..count {
        let Ok(dev) = collection.get_device_at_index(i) else {
            continue;
        };
        let Ok(name) = dev.get_friendlyname() else {
            continue;
        };
        let Ok(client) = dev.get_iaudioclient() else {
            continue;
        };
        let mix = client.get_mixformat().ok();
        let shared_sample_rate = mix.as_ref().map(|m| m.get_samplespersec());
        let shared_bit_depth = mix
            .as_ref()
            .map(|m| m.get_validbitspersample().max(m.get_bitspersample()));
        let probe_ch = mix.as_ref().map(|m| m.get_nchannels().max(2)).unwrap_or(2);
        let (exclusive_sample_rates, exclusive_max_bit_depth) =
            probe_exclusive_rates(&client, probe_ch);
        let exclusive_available = !exclusive_sample_rates.is_empty();
        out.insert(
            name,
            DacCapabilities {
                shared_sample_rate,
                shared_bit_depth,
                exclusive_sample_rates,
                exclusive_max_bit_depth,
                exclusive_available,
            },
        );
    }
    out
}

type OpenErr = Box<(
    AudioError,
    Consumer<f32>,
    Consumer<TrackBoundary>,
    Producer<[f32; 2]>,
)>;
type InitResult = Result<(String, u32, u16, u16, f32, Option<u32>), OpenErr>;
type OpenResult = Result<
    (
        WasapiExclusiveHandle,
        String,
        u32,
        u16,
        u16,
        f32,
        Option<u32>,
    ),
    OpenErr,
>;

#[allow(clippy::too_many_arguments)]
pub fn open_exclusive_stream(
    preferred_device: Option<&str>,
    target_sample_rate: u32,
    target_channels: u16,
    buffer_profile: BufferProfile,
    pcm_rx: Consumer<f32>,
    boundary_rx: Consumer<TrackBoundary>,
    tap_tx: Producer<[f32; 2]>,
    telemetry: Arc<AtomicTelemetry>,
    ring_capacity_samples: usize,
    stream_broken: Arc<AtomicBool>,
) -> OpenResult {
    let stop_flag = Arc::new(AtomicBool::new(false));
    let stop_clone = Arc::clone(&stop_flag);
    let pref = preferred_device.map(str::to_string);

    let (init_tx, init_rx) = crossbeam_channel::bounded::<InitResult>(1);

    let spawn_res = thread::Builder::new()
        .name("orien-wasapi-exclusive".to_string())
        .spawn(move || {
            run_exclusive_thread(
                pref,
                target_sample_rate.max(8_000),
                target_channels.max(1),
                buffer_profile,
                pcm_rx,
                boundary_rx,
                tap_tx,
                telemetry,
                ring_capacity_samples,
                stop_clone,
                stream_broken,
                init_tx,
            );
        });

    let worker = match spawn_res {
        Ok(h) => h,
        Err(e) => {
            return Err(Box::new((
                AudioError::Device(format!("failed to spawn WASAPI exclusive thread: {e}")),
                todo_unreachable(),
                todo_unreachable_bnd(),
                todo_unreachable_tap(),
            )));
        }
    };

    match init_rx.recv() {
        Ok(Ok((device_name, sample_rate, channels, bit_depth, buffer_ms, negotiated_from))) => {
            Ok((
                WasapiExclusiveHandle {
                    stop_flag,
                    worker: Some(worker),
                },
                device_name,
                sample_rate,
                channels,
                bit_depth,
                buffer_ms,
                negotiated_from,
            ))
        }
        Ok(Err(boxed)) => {
            let _ = worker.join();
            Err(boxed)
        }
        Err(_) => {
            let _ = worker.join();
            Err(Box::new((
                AudioError::Device("WASAPI exclusive thread exited during init".to_string()),
                todo_unreachable(),
                todo_unreachable_bnd(),
                todo_unreachable_tap(),
            )))
        }
    }
}

fn todo_unreachable() -> Consumer<f32> {
    let (_tx, rx) = rtrb::RingBuffer::<f32>::new(1);
    rx
}

fn todo_unreachable_bnd() -> Consumer<TrackBoundary> {
    let (_tx, rx) = rtrb::RingBuffer::<TrackBoundary>::new(1);
    rx
}

fn todo_unreachable_tap() -> Producer<[f32; 2]> {
    let (tx, _rx) = rtrb::RingBuffer::<[f32; 2]>::new(1);
    tx
}

#[allow(clippy::too_many_arguments)]
fn run_exclusive_thread(
    preferred_device: Option<String>,
    target_sample_rate: u32,
    target_channels: u16,
    buffer_profile: BufferProfile,
    mut pcm_rx: Consumer<f32>,
    mut boundary_rx: Consumer<TrackBoundary>,
    mut tap_tx: Producer<[f32; 2]>,
    telemetry: Arc<AtomicTelemetry>,
    ring_capacity_samples: usize,
    stop_flag: Arc<AtomicBool>,
    stream_broken: Arc<AtomicBool>,
    init_tx: crossbeam_channel::Sender<InitResult>,
) {
    let _ = initialize_mta();

    let setup = (|| -> Result<_, AudioError> {
        let enumerator = DeviceEnumerator::new().map_err(|e| AudioError::Device(e.to_string()))?;
        let device = if let Some(ref target) = preferred_device {
            let collection = enumerator
                .get_device_collection(Direction::Render)
                .map_err(|e| AudioError::Device(e.to_string()))?;
            let count = collection
                .get_nbr_devices()
                .map_err(|e| AudioError::Device(e.to_string()))?;
            let mut matched = None;
            for i in 0..count {
                if let Ok(dev) = collection.get_device_at_index(i)
                    && let Ok(name) = dev.get_friendlyname()
                    && name == *target
                {
                    matched = Some(dev);
                    break;
                }
            }
            match matched {
                Some(d) => d,
                None => enumerator
                    .get_default_device(Direction::Render)
                    .map_err(|e| AudioError::Device(e.to_string()))?,
            }
        } else {
            enumerator
                .get_default_device(Direction::Render)
                .map_err(|e| AudioError::Device(e.to_string()))?
        };

        let device_name = device
            .get_friendlyname()
            .unwrap_or_else(|_| "WASAPI Exclusive".to_string());
        let mut audio_client = device
            .get_iaudioclient()
            .map_err(|e| AudioError::Device(e.to_string()))?;

        let mut negotiated_from: Option<u32> = None;
        let negotiated = if let Some(fmt) =
            negotiate_exclusive_format(&audio_client, target_sample_rate, target_channels)
        {
            Some(fmt)
        } else {
            let (supported_rates, _) = probe_exclusive_rates(&audio_client, target_channels);
            if let Some(best_rate) =
                select_best_exclusive_rate(target_sample_rate, &supported_rates)
            {
                negotiated_from = Some(target_sample_rate);
                negotiate_exclusive_format(&audio_client, best_rate, target_channels)
            } else {
                None
            }
        };

        let (wave_fmt, sample_fmt, bit_depth) = negotiated.ok_or_else(|| {
            AudioError::Device(format!(
                "device rejected exclusive {target_sample_rate}Hz/{target_channels}ch"
            ))
        })?;

        let (def_period, min_period) = audio_client
            .get_device_period()
            .map_err(|e| AudioError::Device(e.to_string()))?;
        let period_hns = match buffer_profile {
            BufferProfile::LowLatency => min_period.max(30_000),
            BufferProfile::Balanced => {
                if def_period > 0 {
                    def_period
                } else {
                    min_period.max(100_000)
                }
            }
            BufferProfile::HighStability => {
                let target =
                    buffer_profile.exclusive_period_target_ms().unwrap_or(40) as i64 * 10_000;
                target.max(def_period).max(min_period)
            }
        };

        let mode = StreamMode::EventsExclusive { period_hns };
        if let Err(err) = audio_client.initialize_client(&wave_fmt, Direction::Render, mode, None) {
            // AUDCLNT_E_BUFFER_SIZE_NOT_ALIGNED (0x88890019): query aligned frame count,
            // release IAudioClient, re-activate a fresh client, and retry with aligned period.
            if err.to_string().contains("0x88890019") {
                let aligned_frames = audio_client
                    .get_buffer_size()
                    .map_err(|e| AudioError::Device(e.to_string()))?;
                let sr = wave_fmt.get_samplespersec().max(1) as u64;
                let aligned_hns = ((aligned_frames as u64 * 10_000_000 + sr / 2) / sr) as i64;
                drop(audio_client);
                audio_client = device
                    .get_iaudioclient()
                    .map_err(|e| AudioError::Device(e.to_string()))?;
                audio_client
                    .initialize_client(
                        &wave_fmt,
                        Direction::Render,
                        StreamMode::EventsExclusive {
                            period_hns: aligned_hns,
                        },
                        None,
                    )
                    .map_err(|e| AudioError::Device(e.to_string()))?;
            } else {
                return Err(AudioError::Device(err.to_string()));
            }
        }

        let event_handle = audio_client
            .set_get_eventhandle()
            .map_err(|e| AudioError::Device(e.to_string()))?;
        let render_client = audio_client
            .get_audiorenderclient()
            .map_err(|e| AudioError::Device(e.to_string()))?;
        let buffer_frames = audio_client
            .get_buffer_size()
            .map_err(|e| AudioError::Device(e.to_string()))?;

        let out_sr = wave_fmt.get_samplespersec();
        let out_ch = wave_fmt.get_nchannels();
        let block_align = wave_fmt.get_blockalign() as usize;

        let silence = vec![0_u8; buffer_frames as usize * block_align.max(1)];
        let _ = render_client.write_to_device(&silence, None);

        audio_client
            .start_stream()
            .map_err(|e| AudioError::Device(e.to_string()))?;

        Ok((
            audio_client,
            render_client,
            event_handle,
            buffer_frames as usize,
            block_align,
            sample_fmt,
            device_name,
            out_sr,
            out_ch,
            bit_depth,
            negotiated_from,
        ))
    })();

    let (
        audio_client,
        render_client,
        event_handle,
        buffer_frames,
        block_align,
        sample_fmt,
        device_name,
        out_sr,
        out_ch,
        bit_depth,
        negotiated_from,
    ) = match setup {
        Ok(ok) => ok,
        Err(e) => {
            let _ = init_tx.send(Err(Box::new((e, pcm_rx, boundary_rx, tap_tx))));
            return;
        }
    };

    let buffer_ms = (buffer_frames as f32 * 1_000.0) / out_sr.max(1) as f32;
    let _ = init_tx.send(Ok((
        device_name,
        out_sr,
        out_ch,
        bit_depth,
        buffer_ms,
        negotiated_from,
    )));

    let mut ramp = VolumeRamp::new(telemetry.volume(), out_sr);
    let mut dither = TpdfDitherer::default();
    let mut pending_boundary: Option<TrackBoundary> = None;
    let mut consumed_stream_frames: u64 = 0;
    let mut byte_buf = vec![0_u8; buffer_frames * block_align.max(1)];

    while !stop_flag.load(Ordering::Acquire) {
        if event_handle.wait_for_event(50).is_err() {
            continue;
        }
        if stop_flag.load(Ordering::Acquire) {
            break;
        }

        let frames_to_write = buffer_frames;
        let bytes_needed = frames_to_write * block_align;
        if byte_buf.len() < bytes_needed {
            byte_buf.resize(bytes_needed, 0);
        }
        let slice = &mut byte_buf[..bytes_needed];

        match sample_fmt {
            ExclusiveSampleFmt::F32 => {
                let f32_slice = unsafe {
                    std::slice::from_raw_parts_mut(slice.as_mut_ptr() as *mut f32, bytes_needed / 4)
                };
                fill_f32_buffer(
                    f32_slice,
                    out_ch as usize,
                    &mut pcm_rx,
                    &mut boundary_rx,
                    &mut tap_tx,
                    &mut pending_boundary,
                    &mut consumed_stream_frames,
                    &telemetry,
                    &mut ramp,
                    ring_capacity_samples,
                );
            }
            ExclusiveSampleFmt::I32(valid_bits) => {
                let i32_slice = unsafe {
                    std::slice::from_raw_parts_mut(slice.as_mut_ptr() as *mut i32, bytes_needed / 4)
                };
                fill_i32_buffer(
                    i32_slice,
                    out_ch as usize,
                    valid_bits,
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
            }
            ExclusiveSampleFmt::I24Packed => {
                fill_i24_packed_buffer(
                    slice,
                    out_ch as usize,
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
            }
            ExclusiveSampleFmt::I16 => {
                let i16_slice = unsafe {
                    std::slice::from_raw_parts_mut(slice.as_mut_ptr() as *mut i16, bytes_needed / 2)
                };
                fill_i16_buffer(
                    i16_slice,
                    out_ch as usize,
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
            }
        }

        if render_client.write_to_device(slice, None).is_err() {
            if !stop_flag.load(Ordering::Acquire) {
                stream_broken.store(true, Ordering::Release);
            }
            break;
        }
    }

    let _ = audio_client.stop_stream();
}

#[cfg(test)]
mod tests {
    use super::select_best_exclusive_rate;

    #[test]
    fn exclusive_rate_negotiation_prefers_clock_family_then_nearest() {
        assert_eq!(
            select_best_exclusive_rate(44_100, &[44_100, 48_000, 96_000]),
            Some(44_100)
        );
        assert_eq!(
            select_best_exclusive_rate(44_100, &[48_000, 88_200, 176_400]),
            Some(88_200)
        );
        assert_eq!(
            select_best_exclusive_rate(88_200, &[44_100, 48_000, 96_000]),
            Some(44_100)
        );
        assert_eq!(
            select_best_exclusive_rate(192_000, &[44_100, 48_000, 96_000]),
            Some(96_000)
        );
        assert_eq!(
            select_best_exclusive_rate(44_100, &[48_000, 96_000, 192_000]),
            Some(48_000)
        );
        assert_eq!(select_best_exclusive_rate(44_100, &[]), None);
    }
}
