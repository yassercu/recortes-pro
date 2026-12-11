//! Audio capture for recordings: WASAPI loopback (system) and the default input (mic).
//!
//! `cpal` cannot open a WASAPI loopback stream, so both sources go through the `wasapi`
//! crate: the system source initialises a *render* endpoint as a capture stream, which is
//! exactly how Windows implements loopback.
//!
//! Every source thread converts its packets to 48 kHz stereo `f32` and pushes them into a
//! [`AudioBus`]. The encoder thread drains the bus in sync with the video timeline and
//! serialises the result as interleaved 16-bit PCM, the format configured on the encoder.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};

use wasapi::{
    initialize_mta, AudioClient, DeviceEnumerator, Direction, SampleType, StreamMode, WaveFormat,
    WasapiError,
};

use crate::settings::AudioMode;

/// Sample rate expected by the encoder (also the bus clock).
pub const TARGET_RATE: u32 = 48_000;
/// Stereo output, as configured in the encoder audio settings.
pub const TARGET_CHANNELS: usize = 2;
/// Keep at most four seconds per lane; the recorder drains every frame.
const MAX_LANE_SAMPLES: usize = TARGET_RATE as usize * TARGET_CHANNELS * 4;
/// Event wait used by the capture loops before re-checking the stop flag.
const WAIT_TIMEOUT_MS: u32 = 200;

#[derive(Debug, thiserror::Error)]
pub enum AudioError {
    #[error("no se pudo inicializar COM: {0}")]
    Com(String),
    #[error("no hay ningún dispositivo de audio disponible: {0}")]
    Device(String),
    #[error("formato de audio no soportado: {0}")]
    Unsupported(String),
}

/// Sample layout of a device packet, detected from the negotiated format.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputFormat {
    /// 32-bit IEEE float (the usual WASAPI mix format).
    F32,
    /// 16-bit signed integer.
    I16,
}

impl InputFormat {
    #[must_use]
    pub const fn bytes_per_sample(self) -> usize {
        match self {
            Self::F32 => 4,
            Self::I16 => 2,
        }
    }
}

/// Decodes a device packet into interleaved stereo `f32`, down-mixing mono and
/// discarding extra channels (surround mixes).
#[must_use]
pub fn convert_to_stereo_f32(bytes: &[u8], format: InputFormat, channels: usize) -> Vec<f32> {
    let sample_size = format.bytes_per_sample();
    if channels == 0 {
        return Vec::new();
    }
    let frame_size = sample_size * channels;
    if frame_size == 0 || bytes.len() < frame_size {
        return Vec::new();
    }

    let frames = bytes.len() / frame_size;
    let mut output = Vec::with_capacity(frames * TARGET_CHANNELS);

    for frame in 0..frames {
        let base = frame * frame_size;
        let sample = |channel: usize| -> f32 {
            let offset = base + channel * sample_size;
            match format {
                InputFormat::F32 => f32::from_le_bytes([
                    bytes[offset],
                    bytes[offset + 1],
                    bytes[offset + 2],
                    bytes[offset + 3],
                ]),
                InputFormat::I16 => {
                    let raw = i16::from_le_bytes([bytes[offset], bytes[offset + 1]]);
                    f32::from(raw) / 32_768.0
                }
            }
        };

        let left = sample(0);
        let right = if channels == 1 { left } else { sample(1) };
        output.push(left);
        output.push(right);
    }

    output
}

/// Linear resampler for interleaved `f32` samples.
#[must_use]
pub fn resample(input: &[f32], channels: usize, from_rate: u32, to_rate: u32) -> Vec<f32> {
    if channels == 0 || from_rate == 0 || to_rate == 0 || input.is_empty() {
        return Vec::new();
    }
    if from_rate == to_rate {
        return input.to_vec();
    }

    let frames_in = input.len() / channels;
    if frames_in == 0 {
        return Vec::new();
    }
    let ratio = f64::from(to_rate) / f64::from(from_rate);
    let frames_out = ((frames_in as f64) * ratio).round().max(1.0) as usize;
    let mut output = Vec::with_capacity(frames_out * channels);

    for frame in 0..frames_out {
        let position = (frame as f64) / ratio;
        let index = position.floor() as usize;
        let fraction = (position - position.floor()) as f32;
        let current = index.min(frames_in - 1);
        let next = (current + 1).min(frames_in - 1);
        for channel in 0..channels {
            let a = input[current * channels + channel];
            let b = input[next * channels + channel];
            output.push(a + (b - a) * fraction);
        }
    }

    output
}

/// Adds `source` into `target` sample by sample, clipping to the valid `f32` range.
pub fn mix_add(target: &mut Vec<f32>, source: &[f32]) {
    if target.len() < source.len() {
        target.resize(source.len(), 0.0);
    }
    for (slot, value) in target.iter_mut().zip(source.iter()) {
        *slot = (*slot + *value).clamp(-1.0, 1.0);
    }
}

/// Clips and serialises `f32` samples as interleaved little-endian 16-bit PCM.
#[must_use]
pub fn to_pcm16(samples: &[f32]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(samples.len() * 2);
    for sample in samples {
        let value = (sample.clamp(-1.0, 1.0) * 32_767.0).round() as i16;
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes
}

/// Shared ring of audio lanes: one per source, mixed when the recorder drains it.
pub struct AudioBus {
    lanes: Mutex<Vec<VecDeque<f32>>>,
    paused: AtomicBool,
}

impl AudioBus {
    #[must_use]
    pub fn new(lanes: usize) -> Self {
        Self {
            lanes: Mutex::new((0..lanes.max(1)).map(|_| VecDeque::new()).collect()),
            paused: AtomicBool::new(false),
        }
    }

    /// Pushes one source packet into its lane, dropping it while paused.
    pub fn push(&self, lane: usize, samples: &[f32]) {
        if self.paused.load(Ordering::Relaxed) || samples.is_empty() {
            return;
        }
        let Ok(mut lanes) = self.lanes.lock() else {
            return;
        };
        let Some(buffer) = lanes.get_mut(lane) else {
            return;
        };
        buffer.extend(samples.iter().copied());
        let overflow = buffer.len().saturating_sub(MAX_LANE_SAMPLES);
        if overflow > 0 {
            buffer.drain(..overflow);
        }
    }

    /// Mixes `frames` stereo frames out of every lane, padding with silence.
    ///
    /// Drained samples are the audio clock: the caller keeps `frames` in step with the
    /// video timeline, so no timestamp bookkeeping is needed downstream.
    #[must_use]
    pub fn take(&self, frames: usize) -> Vec<u8> {
        let wanted = frames * TARGET_CHANNELS;
        if wanted == 0 {
            return Vec::new();
        }
        let Ok(mut lanes) = self.lanes.lock() else {
            return to_pcm16(&vec![0.0; wanted]);
        };
        let mut mixed: Vec<f32> = Vec::with_capacity(wanted);
        for buffer in lanes.iter_mut() {
            let count = buffer.len().min(wanted);
            let taken: Vec<f32> = buffer.drain(..count).collect();
            mix_add(&mut mixed, &taken);
        }
        mixed.resize(wanted, 0.0);
        to_pcm16(&mixed)
    }

    pub fn set_paused(&self, paused: bool) {
        self.paused.store(paused, Ordering::Relaxed);
        if let Ok(mut lanes) = self.lanes.lock() {
            for buffer in lanes.iter_mut() {
                buffer.clear();
            }
        }
    }
}

/// Running capture threads for the requested sources.
pub struct AudioSession {
    pub bus: Arc<AudioBus>,
    /// True when at least one source opened its device successfully.
    pub active: bool,
    stop: Arc<AtomicBool>,
    threads: Vec<JoinHandle<()>>,
}

impl AudioSession {
    /// Opens every requested source; individual failures are reported so the caller can
    /// keep recording silently instead of aborting.
    ///
    /// Each thread reports whether its device opened before the call returns, so a
    /// missing device surfaces as a warning instead of a silent track.
    pub fn start(mode: AudioMode) -> (Self, Vec<String>) {
        let lanes = match mode {
            AudioMode::Both => 2,
            AudioMode::None => 1,
            AudioMode::System | AudioMode::Microphone => 1,
        };
        let bus = Arc::new(AudioBus::new(lanes));
        let stop = Arc::new(AtomicBool::new(false));
        let mut threads = Vec::new();
        let mut warnings = Vec::new();
        let mut active = false;

        let plan: &[(bool, usize)] = match mode {
            AudioMode::None => &[],
            AudioMode::System => &[(true, 0)],
            AudioMode::Microphone => &[(false, 0)],
            AudioMode::Both => &[(true, 0), (false, 1)],
        };

        let mut pending = Vec::new();
        for &(loopback, lane) in plan {
            let worker_bus = Arc::clone(&bus);
            let worker_stop = Arc::clone(&stop);
            let label = if loopback { "sistema" } else { "micrófono" };
            let (ready_tx, ready_rx) = std::sync::mpsc::sync_channel::<Result<(), String>>(1);
            match thread::Builder::new()
                .name(format!("rec-audio-{label}"))
                .spawn(move || {
                    if let Err(err) = capture_loop(loopback, lane, &worker_bus, &worker_stop, &ready_tx) {
                        eprintln!("[record] audio {label}: {err}");
                    }
                }) {
                Ok(handle) => {
                    threads.push(handle);
                    pending.push((label, ready_rx));
                }
                Err(err) => warnings.push(format!("no se pudo iniciar el audio {label}: {err}")),
            }
        }

        for (label, ready) in pending {
            match ready.recv_timeout(std::time::Duration::from_secs(3)) {
                Ok(Ok(())) => active = true,
                Ok(Err(err)) => warnings.push(format!("audio {label}: {err}")),
                Err(_) => warnings.push(format!("audio {label}: el dispositivo no respondió")),
            }
        }

        (Self { bus, active, stop, threads }, warnings)
    }

    pub fn set_paused(&self, paused: bool) {
        self.bus.set_paused(paused);
    }
}

impl Drop for AudioSession {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        for handle in self.threads.drain(..) {
            let _ = handle.join();
        }
    }
}

/// Opens one WASAPI stream and pushes packets into `bus` until `stop` is set.
fn capture_loop(
    loopback: bool,
    lane: usize,
    bus: &AudioBus,
    stop: &AtomicBool,
    ready: &std::sync::mpsc::SyncSender<Result<(), String>>,
) -> Result<(), AudioError> {
    if initialize_mta().ok().is_err() {
        let message = "no se pudo inicializar MTA".to_string();
        let _ = ready.send(Err(message.clone()));
        return Err(AudioError::Com(message));
    }

    let (client, input, channels, device_rate) = match open_client(loopback) {
        Ok(opened) => opened,
        Err(err) => {
            let _ = ready.send(Err(err.to_string()));
            return Err(err);
        }
    };
    let _ = ready.send(Ok(()));
    let bytes_per_frame = input.bytes_per_sample() * channels;
    let event = client.set_get_eventhandle().map_err(device_error)?;
    let capture = client.get_audiocaptureclient().map_err(device_error)?;
    client.start_stream().map_err(device_error)?;

    let mut packet = Vec::new();
    while !stop.load(Ordering::Relaxed) {
        match event.wait_for_event(WAIT_TIMEOUT_MS) {
            Ok(()) => {}
            Err(WasapiError::EventTimeout) => continue,
            Err(err) => {
                let _ = client.stop_stream();
                return Err(AudioError::Device(err.to_string()));
            }
        }

        loop {
            match capture.get_next_packet_size() {
                Ok(Some(frames)) if frames > 0 => {
                    packet.resize(frames as usize * bytes_per_frame, 0);
                    match capture.read_from_device(&mut packet) {
                        Ok((read, _)) if read > 0 => {
                            let used = read as usize * bytes_per_frame;
                            let mut samples =
                                convert_to_stereo_f32(&packet[..used], input, channels);
                            if device_rate != TARGET_RATE {
                                samples = resample(
                                    &samples,
                                    TARGET_CHANNELS,
                                    device_rate,
                                    TARGET_RATE,
                                );
                            }
                            bus.push(lane, &samples);
                        }
                        Ok(_) => {}
                        Err(err) => eprintln!("[record] lectura de audio: {err}"),
                    }
                }
                Ok(_) => break,
                Err(err) => {
                    eprintln!("[record] paquete de audio: {err}");
                    break;
                }
            }
        }
    }

    let _ = client.stop_stream();
    Ok(())
}

/// Opens the default device for `loopback` and negotiates 48 kHz stereo.
///
/// The requested format is accepted by almost every device through `AUTOCONVERTPCM`.
/// When a driver refuses it, the device mix format is used and its layout reported back.
fn open_client(loopback: bool) -> Result<(AudioClient, InputFormat, usize, u32), AudioError> {
    let enumerator = DeviceEnumerator::new().map_err(device_error)?;
    let direction = if loopback { Direction::Render } else { Direction::Capture };
    let device = enumerator.get_default_device(direction).map_err(device_error)?;
    let mut client = device.get_iaudioclient().map_err(device_error)?;

    let (default_period, _min_period) = client.get_device_period().map_err(device_error)?;
    let mode = StreamMode::EventsShared {
        autoconvert: true,
        buffer_duration_hns: default_period,
    };
    let desired = WaveFormat::new(32, 32, SampleType::Float, TARGET_RATE as usize, 2, None);

    if client
        .initialize_client(&desired, Direction::Capture, mode, None)
        .is_ok()
    {
        return Ok((client, InputFormat::F32, TARGET_CHANNELS, TARGET_RATE));
    }

    // Autoconversion refused (some loopback drivers): fall back to the mix format.
    let mix = client.get_mixformat().map_err(device_error)?;
    let channels = usize::from(mix.get_nchannels());
    let rate = mix.get_samplespersec();
    let bits = mix.get_bitspersample();
    let subformat = mix.get_subformat().map_err(device_error)?;
    let input = match (subformat, bits) {
        (SampleType::Float, 32) => InputFormat::F32,
        (SampleType::Int, 16) => InputFormat::I16,
        _ => {
            return Err(AudioError::Unsupported(format!(
                "{bits} bits, {} canales",
                mix.get_nchannels()
            )))
        }
    };
    client
        .initialize_client(&mix, Direction::Capture, mode, None)
        .map_err(device_error)?;
    Ok((client, input, channels, rate))
}

fn device_error(err: wasapi::WasapiError) -> AudioError {
    AudioError::Device(err.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_mono_f32_to_duplicated_stereo() {
        let mut bytes = Vec::new();
        for sample in [0.25_f32, -0.5] {
            bytes.extend_from_slice(&sample.to_le_bytes());
        }
        let converted = convert_to_stereo_f32(&bytes, InputFormat::F32, 1);
        assert_eq!(converted.len(), 4);
        assert!((converted[0] - 0.25).abs() < 1e-6);
        assert!((converted[1] - 0.25).abs() < 1e-6);
        assert!((converted[3] + 0.5).abs() < 1e-6);
    }

    #[test]
    fn converts_i16_and_drops_extra_channels() {
        let samples: [i16; 4] = [16_384, 0, 8_192, -8_192];
        let bytes: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
        let converted = convert_to_stereo_f32(&bytes, InputFormat::I16, 4);
        assert_eq!(converted.len(), 2);
        assert!((converted[1]).abs() < 1e-6);
    }

    #[test]
    fn resample_switches_rate_preserving_endpoints() {
        let input: Vec<f32> = (0..10).map(|i| i as f32).collect();
        let output = resample(&input, 1, 10, 20);
        assert_eq!(output.len(), 20);
        assert!((output[0] - 0.0).abs() < 1e-6);
        assert!((output[10] - 5.0).abs() < 1e-6);
        assert_eq!(resample(&input, 1, 48_000, 48_000), input);
    }

    #[test]
    fn mix_clips_and_pads_the_shorter_buffer() {
        let mut target = vec![0.8_f32, -0.8];
        mix_add(&mut target, &[0.8, -0.8, 0.5]);
        assert_eq!(target.len(), 3);
        assert!((target[0] - 1.0).abs() < 1e-6);
        assert!((target[1] + 1.0).abs() < 1e-6);
        assert!((target[2] - 0.5).abs() < 1e-6);
    }

    #[test]
    fn pcm16_clamps_and_is_little_endian() {
        let bytes = to_pcm16(&[0.0, 1.0, -1.0, 2.0]);
        assert_eq!(bytes.len(), 8);
        assert_eq!(&bytes[0..2], &0_i16.to_le_bytes());
        assert_eq!(&bytes[2..4], &32_767_i16.to_le_bytes());
        assert_eq!(&bytes[4..6], &(-32_767_i16).to_le_bytes());
        assert_eq!(&bytes[6..8], &32_767_i16.to_le_bytes());
    }

    #[test]
    fn bus_mixes_lanes_and_pads_silence() {
        let bus = AudioBus::new(2);
        bus.push(0, &[0.5, 0.5, 0.25, 0.25]);
        bus.push(1, &[0.5, -0.5]);
        let bytes = bus.take(4);
        assert_eq!(bytes.len(), 4 * TARGET_CHANNELS * 2);
        let first = i16::from_le_bytes([bytes[0], bytes[1]]);
        assert_eq!(first, 32_767);
        let silence = i16::from_le_bytes([bytes[14], bytes[15]]);
        assert_eq!(silence, 0);
    }

    #[test]
    fn paused_bus_drops_packets() {
        let bus = AudioBus::new(1);
        bus.set_paused(true);
        bus.push(0, &[1.0, 1.0]);
        let bytes = bus.take(1);
        assert_eq!(bytes, vec![0_u8; 4]);
    }

    #[test]
    fn resample_44100_to_48000_keeps_the_expected_length() {
        let input = vec![0.25_f32; 44_100 * TARGET_CHANNELS];
        let output = resample(&input, TARGET_CHANNELS, 44_100, 48_000);
        assert_eq!(output.len(), 48_000 * TARGET_CHANNELS);
        // Constant signal: linear interpolation must reproduce it exactly.
        for sample in &output {
            assert!((sample - 0.25).abs() < 1e-6);
        }
    }

    #[test]
    fn resample_keeps_interleaved_channels_aligned() {
        // Left channel constant +1, right channel constant -1.
        let mut input = Vec::with_capacity(200);
        for _ in 0..100 {
            input.push(1.0_f32);
            input.push(-1.0_f32);
        }
        let output = resample(&input, 2, 100, 250);
        assert_eq!(output.len(), 250 * 2);
        let (pairs, _rest) = output.as_chunks::<2>();
        for pair in pairs {
            assert!((pair[0] - 1.0).abs() < 1e-6, "left drifted: {pair:?}");
            assert!((pair[1] + 1.0).abs() < 1e-6, "right drifted: {pair:?}");
        }
    }

    #[test]
    fn resample_guards_degenerate_inputs() {
        assert!(resample(&[], 2, 44_100, 48_000).is_empty());
        assert!(resample(&[0.0], 2, 44_100, 48_000).is_empty());
        assert!(resample(&[0.0; 4], 0, 44_100, 48_000).is_empty());
        assert!(resample(&[0.0; 4], 2, 0, 48_000).is_empty());
        assert!(resample(&[0.0; 4], 2, 48_000, 0).is_empty());
    }

    #[test]
    fn converts_mono_i16_to_duplicated_stereo() {
        let samples: [i16; 2] = [32_767, -32_768];
        let bytes: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
        let converted = convert_to_stereo_f32(&bytes, InputFormat::I16, 1);
        assert_eq!(converted.len(), 4);
        assert!((converted[0] - converted[1]).abs() < 1e-6);
        assert!((converted[0] - 32_767.0 / 32_768.0).abs() < 1e-6);
        assert!((converted[2] - converted[3]).abs() < 1e-6);
        assert!((converted[2] + 1.0).abs() < 1e-6);
    }

    #[test]
    fn convert_rejects_empty_channel_layouts_and_short_packets() {
        assert!(convert_to_stereo_f32(&[0_u8; 16], InputFormat::F32, 0).is_empty());
        // A packet smaller than one full frame yields nothing instead of panicking.
        assert!(convert_to_stereo_f32(&[0_u8; 4], InputFormat::F32, 2).is_empty());
        assert!(convert_to_stereo_f32(&[], InputFormat::I16, 2).is_empty());
    }

    #[test]
    fn mix_keeps_the_tail_of_a_longer_target() {
        let mut target = vec![0.5_f32, 0.5, 0.5];
        mix_add(&mut target, &[0.5]);
        assert_eq!(target, vec![1.0, 0.5, 0.5]);
    }

    #[test]
    fn take_of_zero_frames_returns_nothing() {
        let bus = AudioBus::new(1);
        bus.push(0, &[1.0, 1.0]);
        assert!(bus.take(0).is_empty());
    }
}
