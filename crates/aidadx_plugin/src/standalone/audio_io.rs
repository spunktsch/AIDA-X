//! Cross-platform `cpal` audio device enumeration, lock-free SPSC input->output ring buffer,
//! and zero-allocation real-time `AudioGraph` streaming (`TICKET-010`).

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use aidadx_core::pipeline::{AudioGraph, ParamSnapshot, ParameterIndex, PARAMETERS};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{BufferSize, SampleFormat, Stream, StreamConfig, SupportedBufferSize};

/// Lock-free single-producer / single-consumer ring buffer of mono `f32` audio samples.
///
/// Pre-allocated once off the audio thread; `push_mono_frame` and `pop_into` perform zero
/// heap allocations and zero mutex operations.
pub struct SpscSampleRing {
    mask: usize,
    storage: Box<[AtomicU32]>,
    write_pos: AtomicUsize,
    read_pos: AtomicUsize,
}

impl SpscSampleRing {
    /// Creates a ring buffer whose capacity is rounded up to a power of two (`>= 2`).
    pub fn with_capacity_pow2(min_capacity: usize) -> Self {
        let cap = min_capacity.max(2).next_power_of_two();
        let storage: Vec<AtomicU32> = (0..cap).map(|_| AtomicU32::new(0)).collect();
        Self {
            mask: cap - 1,
            storage: storage.into_boxed_slice(),
            write_pos: AtomicUsize::new(0),
            read_pos: AtomicUsize::new(0),
        }
    }

    /// Pushes one mono sample if space is available; drops on overflow without blocking.
    #[inline]
    pub fn push_sample(&self, sample: f32) -> bool {
        let w = self.write_pos.load(Ordering::Relaxed);
        let r = self.read_pos.load(Ordering::Acquire);
        if w.wrapping_sub(r) > self.mask {
            return false;
        }
        self.storage[w & self.mask].store(sample.to_bits(), Ordering::Relaxed);
        self.write_pos.store(w.wrapping_add(1), Ordering::Release);
        true
    }

    /// Pops up to `dst.len()` samples into `dst`, zero-filling any trailing underrun frames.
    #[inline]
    pub fn pop_into(&self, dst: &mut [f32]) -> usize {
        let w = self.write_pos.load(Ordering::Acquire);
        let mut r = self.read_pos.load(Ordering::Relaxed);
        let avail = w.wrapping_sub(r);
        let count = avail.min(dst.len());
        for slot in dst.iter_mut().take(count) {
            let bits = self.storage[r & self.mask].load(Ordering::Relaxed);
            *slot = f32::from_bits(bits);
            r = r.wrapping_add(1);
        }
        if count > 0 {
            self.read_pos.store(r, Ordering::Release);
        }
        if count < dst.len() {
            dst[count..].fill(0.0);
        }
        count
    }

    /// Flushes any queued samples by advancing `read_pos` to `write_pos`.
    pub fn flush(&self) {
        let w = self.write_pos.load(Ordering::Acquire);
        self.read_pos.store(w, Ordering::Release);
    }
}

/// Wait-free UI -> audio thread bridge for all 21 controllable input parameters.
pub struct AtomicParamBridge {
    values: [AtomicU32; 21],
    generation: AtomicU64,
}

impl Default for AtomicParamBridge {
    fn default() -> Self {
        Self::from_snapshot(&ParamSnapshot::new())
    }
}

impl AtomicParamBridge {
    pub fn from_snapshot(snapshot: &ParamSnapshot) -> Self {
        let values = std::array::from_fn(|i| {
            let idx = ParameterIndex::ALL[i];
            let v = snapshot.get(idx).unwrap_or_else(|| PARAMETERS[i].default);
            AtomicU32::new(v.to_bits())
        });
        Self {
            values,
            generation: AtomicU64::new(1),
        }
    }

    /// Publishes a single plain parameter value from the UI thread without locking.
    pub fn store_parameter(&self, index: ParameterIndex, plain: f32) {
        let slot = index as usize;
        if slot < self.values.len() {
            self.values[slot].store(plain.to_bits(), Ordering::Relaxed);
            self.generation.fetch_add(1, Ordering::Release);
        }
    }

    /// Publishes an entire [`ParamSnapshot`] (e.g. on Reset All Controls).
    pub fn store_snapshot(&self, snapshot: &ParamSnapshot) {
        for (i, slot) in self.values.iter().enumerate() {
            let idx = ParameterIndex::ALL[i];
            if let Some(v) = snapshot.get(idx) {
                slot.store(v.to_bits(), Ordering::Relaxed);
            }
        }
        self.generation.fetch_add(1, Ordering::Release);
    }

    /// Reads any newly published parameters into `target` on the audio thread.
    /// Returns `true` when at least one parameter changed since `last_seen_gen`.
    #[inline]
    pub fn poll_into(&self, last_seen_gen: &mut u64, target: &mut ParamSnapshot) -> bool {
        let gen = self.generation.load(Ordering::Acquire);
        if gen == *last_seen_gen {
            return false;
        }
        for (i, slot) in self.values.iter().enumerate() {
            let idx = ParameterIndex::ALL[i];
            let v = f32::from_bits(slot.load(Ordering::Relaxed));
            let _ = target.set(idx, v);
        }
        *last_seen_gen = gen;
        true
    }
}

/// Snapshot of host audio input & output devices discovered by an [`AudioBackend`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EnumeratedDevices {
    pub input_devices: Vec<String>,
    pub default_input: usize,
    pub output_devices: Vec<String>,
    pub default_output: usize,
}

/// Requested stream parameters when starting or restarting the standalone audio engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioStreamRequest {
    pub input_device_name: Option<String>,
    pub output_device_name: Option<String>,
    pub input_channel: usize,
    pub buffer_size_samples: u32,
    pub input_enabled: bool,
}

/// Negotiated stream properties returned when a stream becomes active.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiveStreamInfo {
    pub sample_rate_hz: u32,
    pub buffer_size_samples: u32,
    pub input_active: bool,
    pub status_message: String,
}

/// Boxed error payload returning `(AudioGraph, error_message)` when stream creation fails.
pub type StreamStartError = Box<(AudioGraph, String)>;

/// Host audio backend trait (`CpalAudioBackend` in production, `MockAudioBackend` in tests).
///
/// Intentionally not `: Send` because `cpal::Stream` is `!Send` across platforms and always
/// resides on the UI/main thread inside `StandaloneController`.
pub trait AudioBackend {
    /// Enumerates available audio input & output devices.
    fn enumerate_devices(&self) -> EnumeratedDevices;

    /// Prepares `graph` and starts real-time output (and optional input) streaming.
    ///
    /// On error, MUST return `Box<(graph, error_message)>` so the caller never loses `AudioGraph`!
    fn start_streams(
        &mut self,
        request: &AudioStreamRequest,
        graph: AudioGraph,
        param_bridge: Arc<AtomicParamBridge>,
        cpu_load_bits: Arc<AtomicU32>,
    ) -> Result<ActiveStreamInfo, StreamStartError>;

    /// Stops active audio streams and reclaims exclusive ownership of the [`AudioGraph`].
    fn stop_and_reclaim_graph(&mut self) -> Option<AudioGraph>;
}

/// RAII guard owned by the `cpal` output callback closure: during real-time callbacks it
/// gives lock-free `&mut AudioGraph` access; when the stream is dropped and joined, `Drop`
/// deposits the `AudioGraph` back into `return_slot`.
struct GraphReturnGuard {
    graph: Option<AudioGraph>,
    return_slot: Arc<Mutex<Option<AudioGraph>>>,
}

impl Drop for GraphReturnGuard {
    fn drop(&mut self) {
        if let Some(graph) = self.graph.take() {
            if let Ok(mut slot) = self.return_slot.lock() {
                *slot = Some(graph);
            }
        }
    }
}

/// Production cross-platform `cpal` audio I/O backend (WASAPI on Windows, CoreAudio on macOS,
/// ALSA on Linux).
pub struct CpalAudioBackend {
    input_stream: Option<Stream>,
    output_stream: Option<Stream>,
    return_slot: Arc<Mutex<Option<AudioGraph>>>,
    input_gate: Arc<AtomicBool>,
}

impl Default for CpalAudioBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl CpalAudioBackend {
    pub fn new() -> Self {
        Self {
            input_stream: None,
            output_stream: None,
            return_slot: Arc::new(Mutex::new(None)),
            input_gate: Arc::new(AtomicBool::new(false)),
        }
    }
}

impl AudioBackend for CpalAudioBackend {
    fn enumerate_devices(&self) -> EnumeratedDevices {
        let host = cpal::default_host();
        let default_in_name = host.default_input_device().and_then(|d| d.name().ok());
        let default_out_name = host.default_output_device().and_then(|d| d.name().ok());

        let mut input_devices = Vec::new();
        let mut default_input = 0usize;
        if let Ok(devs) = host.input_devices() {
            for dev in devs {
                if let Ok(name) = dev.name() {
                    if default_in_name.as_deref() == Some(name.as_str()) {
                        default_input = input_devices.len();
                    }
                    input_devices.push(name);
                }
            }
        }
        if input_devices.is_empty() {
            if let Some(def) = default_in_name {
                input_devices.push(def);
            }
        }

        let mut output_devices = Vec::new();
        let mut default_output = 0usize;
        if let Ok(devs) = host.output_devices() {
            for dev in devs {
                if let Ok(name) = dev.name() {
                    if default_out_name.as_deref() == Some(name.as_str()) {
                        default_output = output_devices.len();
                    }
                    output_devices.push(name);
                }
            }
        }
        if output_devices.is_empty() {
            if let Some(def) = default_out_name {
                output_devices.push(def);
            }
        }

        EnumeratedDevices {
            input_devices,
            default_input,
            output_devices,
            default_output,
        }
    }

    fn start_streams(
        &mut self,
        request: &AudioStreamRequest,
        mut graph: AudioGraph,
        param_bridge: Arc<AtomicParamBridge>,
        cpu_load_bits: Arc<AtomicU32>,
    ) -> Result<ActiveStreamInfo, StreamStartError> {
        let _ = self.stop_and_reclaim_graph();
        let host = cpal::default_host();

        let out_device = find_output_device(&host, request.output_device_name.as_deref())
            .or_else(|| host.default_output_device());
        let Some(out_device) = out_device else {
            return Err(Box::new((
                graph,
                "No audio output device available — offline UI mode".to_owned(),
            )));
        };

        let out_supported = match out_device.default_output_config() {
            Ok(cfg) => cfg,
            Err(e) => {
                return Err(Box::new((
                    graph,
                    format!("Output device config error: {e}"),
                )));
            }
        };

        let sample_rate_hz = out_supported.sample_rate().0;
        let out_channels = (out_supported.channels() as usize).max(1);
        let out_sample_format = out_supported.sample_format();
        let max_subblock = (request.buffer_size_samples as usize).max(16);

        let out_buffer_size =
            negotiate_buffer_size(out_supported.buffer_size(), request.buffer_size_samples);
        let out_config = StreamConfig {
            channels: out_supported.channels(),
            sample_rate: out_supported.sample_rate(),
            buffer_size: out_buffer_size,
        };

        // Prepare scratch buffers & cabinet IR resampling off the real-time audio thread.
        graph.prepare(sample_rate_hz as f64, max_subblock);

        let ring = Arc::new(SpscSampleRing::with_capacity_pow2(
            (max_subblock * 16).max(16_384),
        ));
        self.input_gate
            .store(request.input_enabled, Ordering::Release);

        // Optional input stream — ONLY opened when `request.input_enabled` is `true` so
        // macOS TCC microphone prompts never fire until the user clicks "Enable Audio Input".
        let mut input_active = false;
        let mut input_note = String::new();
        if request.input_enabled {
            let in_device = find_input_device(&host, request.input_device_name.as_deref())
                .or_else(|| host.default_input_device());
            if let Some(in_dev) = in_device {
                match build_cpal_input_stream(
                    &in_dev,
                    sample_rate_hz,
                    request.buffer_size_samples,
                    request.input_channel,
                    Arc::clone(&ring),
                    Arc::clone(&self.input_gate),
                ) {
                    Ok(stream) => {
                        if let Err(e) = stream.play() {
                            input_note = format!(" (input play failed: {e})");
                        } else {
                            self.input_stream = Some(stream);
                            input_active = true;
                        }
                    }
                    Err(e) => {
                        input_note = format!(" (input unavailable: {e})");
                    }
                }
            } else {
                input_note = " (no input device found)".to_owned();
            }
        }

        let return_slot = Arc::new(Mutex::new(None));
        self.return_slot = Arc::clone(&return_slot);
        let guard = GraphReturnGuard {
            graph: Some(graph),
            return_slot: Arc::clone(&return_slot),
        };

        let out_stream_res = build_cpal_output_stream(
            &out_device,
            &out_config,
            out_sample_format,
            out_channels,
            max_subblock,
            sample_rate_hz,
            guard,
            ring,
            Arc::clone(&self.input_gate),
            param_bridge,
            cpu_load_bits,
        );

        let out_stream = match out_stream_res {
            Ok(s) => s,
            Err(e) => {
                self.input_stream = None;
                let reclaimed = self
                    .return_slot
                    .lock()
                    .ok()
                    .and_then(|mut s| s.take())
                    .unwrap_or_default();
                return Err(Box::new((
                    reclaimed,
                    format!("Failed to open output stream: {e}"),
                )));
            }
        };

        if let Err(e) = out_stream.play() {
            drop(out_stream);
            self.input_stream = None;
            let reclaimed = self
                .return_slot
                .lock()
                .ok()
                .and_then(|mut s| s.take())
                .unwrap_or_default();
            return Err(Box::new((
                reclaimed,
                format!("Failed to start output stream: {e}"),
            )));
        }

        self.output_stream = Some(out_stream);

        let status_message = if input_active {
            format!(
                "Streaming {:.1} kHz / {} spl (Input Armed)",
                sample_rate_hz as f64 / 1000.0,
                request.buffer_size_samples
            )
        } else if request.input_enabled {
            format!(
                "Output {:.1} kHz / {} spl{input_note}",
                sample_rate_hz as f64 / 1000.0,
                request.buffer_size_samples
            )
        } else {
            format!(
                "Output {:.1} kHz / {} spl (Input Muted — click Enable Audio Input)",
                sample_rate_hz as f64 / 1000.0,
                request.buffer_size_samples
            )
        };

        Ok(ActiveStreamInfo {
            sample_rate_hz,
            buffer_size_samples: request.buffer_size_samples,
            input_active,
            status_message,
        })
    }

    fn stop_and_reclaim_graph(&mut self) -> Option<AudioGraph> {
        self.input_gate.store(false, Ordering::Release);
        self.input_stream = None;
        self.output_stream = None;
        self.return_slot
            .lock()
            .ok()
            .and_then(|mut slot| slot.take())
    }
}

fn find_input_device(host: &cpal::Host, name: Option<&str>) -> Option<cpal::Device> {
    let target = name?;
    host.input_devices()
        .ok()?
        .find(|d| d.name().ok().as_deref() == Some(target))
}

fn find_output_device(host: &cpal::Host, name: Option<&str>) -> Option<cpal::Device> {
    let target = name?;
    host.output_devices()
        .ok()?
        .find(|d| d.name().ok().as_deref() == Some(target))
}

fn negotiate_buffer_size(supported: &SupportedBufferSize, desired: u32) -> BufferSize {
    match supported {
        SupportedBufferSize::Range { min, max } => BufferSize::Fixed(desired.clamp(*min, *max)),
        SupportedBufferSize::Unknown => BufferSize::Default,
    }
}

fn build_cpal_input_stream(
    device: &cpal::Device,
    preferred_rate_hz: u32,
    desired_buffer: u32,
    input_channel: usize,
    ring: Arc<SpscSampleRing>,
    gate: Arc<AtomicBool>,
) -> Result<Stream, String> {
    let default_cfg = device
        .default_input_config()
        .map_err(|e| format!("default_input_config: {e}"))?;

    // Prefer matching the output device's sample rate if supported by the input device.
    let mut chosen_format = default_cfg.sample_format();
    let mut chosen_channels = default_cfg.channels();
    let mut chosen_rate = default_cfg.sample_rate();
    let mut chosen_buf = negotiate_buffer_size(default_cfg.buffer_size(), desired_buffer);

    if chosen_rate.0 != preferred_rate_hz {
        if let Ok(configs) = device.supported_input_configs() {
            for range in configs {
                if range.min_sample_rate().0 <= preferred_rate_hz
                    && preferred_rate_hz <= range.max_sample_rate().0
                {
                    let matched = range.with_sample_rate(cpal::SampleRate(preferred_rate_hz));
                    chosen_format = matched.sample_format();
                    chosen_channels = matched.channels();
                    chosen_rate = matched.sample_rate();
                    chosen_buf = negotiate_buffer_size(matched.buffer_size(), desired_buffer);
                    break;
                }
            }
        }
    }

    let config = StreamConfig {
        channels: chosen_channels,
        sample_rate: chosen_rate,
        buffer_size: chosen_buf,
    };
    let res = open_input_stream_with_config(
        device,
        &config,
        chosen_format,
        input_channel,
        Arc::clone(&ring),
        Arc::clone(&gate),
    );
    if res.is_ok() || matches!(chosen_buf, BufferSize::Default) {
        return res;
    }

    // CoreAudio USB interfaces sometimes reject Fixed buffer sizes that differ from the hardware frame size.
    let fallback_config = StreamConfig {
        channels: chosen_channels,
        sample_rate: chosen_rate,
        buffer_size: BufferSize::Default,
    };
    open_input_stream_with_config(
        device,
        &fallback_config,
        chosen_format,
        input_channel,
        ring,
        gate,
    )
}

fn open_input_stream_with_config(
    device: &cpal::Device,
    config: &StreamConfig,
    sample_format: SampleFormat,
    input_channel: usize,
    ring: Arc<SpscSampleRing>,
    gate: Arc<AtomicBool>,
) -> Result<Stream, String> {
    let channels = (config.channels as usize).max(1);
    let ch = input_channel.min(channels - 1);
    let err_fn = |err| eprintln!("AIDA-X standalone input stream error: {err}");

    match sample_format {
        SampleFormat::F32 => device
            .build_input_stream(
                config,
                move |data: &[f32], _| {
                    if !gate.load(Ordering::Relaxed) {
                        return;
                    }
                    for frame in data.chunks(channels) {
                        if let Some(&s) = frame.get(ch) {
                            let _ = ring.push_sample(s);
                        }
                    }
                },
                err_fn,
                None,
            )
            .map_err(|e| e.to_string()),
        SampleFormat::I32 => device
            .build_input_stream(
                config,
                move |data: &[i32], _| {
                    if !gate.load(Ordering::Relaxed) {
                        return;
                    }
                    for frame in data.chunks(channels) {
                        if let Some(&raw) = frame.get(ch) {
                            let s = (raw as f64 / 2_147_483_648.0) as f32;
                            let _ = ring.push_sample(s);
                        }
                    }
                },
                err_fn,
                None,
            )
            .map_err(|e| e.to_string()),
        SampleFormat::I16 => device
            .build_input_stream(
                config,
                move |data: &[i16], _| {
                    if !gate.load(Ordering::Relaxed) {
                        return;
                    }
                    for frame in data.chunks(channels) {
                        if let Some(&raw) = frame.get(ch) {
                            let s = (raw as f32) / 32_768.0;
                            let _ = ring.push_sample(s);
                        }
                    }
                },
                err_fn,
                None,
            )
            .map_err(|e| e.to_string()),
        SampleFormat::U16 => device
            .build_input_stream(
                config,
                move |data: &[u16], _| {
                    if !gate.load(Ordering::Relaxed) {
                        return;
                    }
                    for frame in data.chunks(channels) {
                        if let Some(&raw) = frame.get(ch) {
                            let s = ((raw as f32) - 32_768.0) / 32_768.0;
                            let _ = ring.push_sample(s);
                        }
                    }
                },
                err_fn,
                None,
            )
            .map_err(|e| e.to_string()),
        other => Err(format!("Unsupported input sample format: {other:?}")),
    }
}

#[allow(clippy::too_many_arguments)]
fn build_cpal_output_stream(
    device: &cpal::Device,
    config: &StreamConfig,
    sample_format: SampleFormat,
    channels: usize,
    max_subblock: usize,
    sample_rate_hz: u32,
    mut guard: GraphReturnGuard,
    ring: Arc<SpscSampleRing>,
    input_gate: Arc<AtomicBool>,
    param_bridge: Arc<AtomicParamBridge>,
    cpu_load_bits: Arc<AtomicU32>,
) -> Result<Stream, String> {
    let mut mono_scratch = vec![0.0_f32; max_subblock];
    let mut param_cache = guard
        .graph
        .as_ref()
        .map(AudioGraph::params)
        .unwrap_or_default();
    let mut last_param_gen = 0_u64;
    let inv_sr = 1.0_f64 / (sample_rate_hz.max(1) as f64);

    // Real-time DSP block driver shared across F32 / I16 / U16 output sample formats.
    let mut process_frames = move |total_frames: usize, write_out: &mut dyn FnMut(usize, f32)| {
        let t0 = Instant::now();
        let Some(graph) = guard.graph.as_mut() else {
            return;
        };
        if param_bridge.poll_into(&mut last_param_gen, &mut param_cache) {
            graph.set_params(&param_cache);
        }

        let armed = input_gate.load(Ordering::Relaxed);
        let mut offset = 0usize;
        while offset < total_frames {
            let chunk = (total_frames - offset).min(max_subblock);
            let buf = &mut mono_scratch[..chunk];
            if armed {
                ring.pop_into(buf);
            } else {
                buf.fill(0.0);
            }
            graph.process(buf);
            for (i, &sample) in buf.iter().enumerate() {
                write_out(offset + i, sample);
            }
            offset += chunk;
        }

        if total_frames > 0 {
            let budget_secs = (total_frames as f64) * inv_sr;
            let load = (t0.elapsed().as_secs_f64() / budget_secs).clamp(0.0, 1.0) as f32;
            let prev = f32::from_bits(cpu_load_bits.load(Ordering::Relaxed));
            let smoothed = prev * 0.85 + load * 0.15;
            cpu_load_bits.store(smoothed.to_bits(), Ordering::Relaxed);
        }
    };

    let err_fn = |err| eprintln!("AIDA-X standalone output stream error: {err}");

    match sample_format {
        SampleFormat::F32 => device
            .build_output_stream(
                config,
                move |data: &mut [f32], _| {
                    let frames = data.len() / channels;
                    process_frames(frames, &mut |frame_idx, sample| {
                        let base = frame_idx * channels;
                        for ch in 0..channels {
                            data[base + ch] = sample;
                        }
                    });
                },
                err_fn,
                None,
            )
            .map_err(|e| e.to_string()),
        SampleFormat::I16 => device
            .build_output_stream(
                config,
                move |data: &mut [i16], _| {
                    let frames = data.len() / channels;
                    process_frames(frames, &mut |frame_idx, sample| {
                        let q = (sample.clamp(-1.0, 1.0) * 32_767.0) as i16;
                        let base = frame_idx * channels;
                        for ch in 0..channels {
                            data[base + ch] = q;
                        }
                    });
                },
                err_fn,
                None,
            )
            .map_err(|e| e.to_string()),
        SampleFormat::U16 => device
            .build_output_stream(
                config,
                move |data: &mut [u16], _| {
                    let frames = data.len() / channels;
                    process_frames(frames, &mut |frame_idx, sample| {
                        let q = ((sample.clamp(-1.0, 1.0) * 32_767.0) + 32_768.0) as u16;
                        let base = frame_idx * channels;
                        for ch in 0..channels {
                            data[base + ch] = q;
                        }
                    });
                },
                err_fn,
                None,
            )
            .map_err(|e| e.to_string()),
        other => Err(format!("Unsupported output sample format: {other:?}")),
    }
}

/// Deterministic mock [`AudioBackend`] for headless unit testing of device selection,
/// buffer-size reconfiguration (`64..=1024`), input arming, and real `AudioGraph` callbacks.
pub struct MockAudioBackend {
    pub devices: EnumeratedDevices,
    pub sample_rate_hz: u32,
    pub active_request: Option<AudioStreamRequest>,
    held_graph: Option<AudioGraph>,
    param_bridge: Option<Arc<AtomicParamBridge>>,
    last_gen: u64,
}

impl MockAudioBackend {
    pub fn new(input_devices: Vec<&str>, output_devices: Vec<&str>, sample_rate_hz: u32) -> Self {
        Self {
            devices: EnumeratedDevices {
                input_devices: input_devices.into_iter().map(str::to_owned).collect(),
                default_input: 0,
                output_devices: output_devices.into_iter().map(str::to_owned).collect(),
                default_output: 0,
            },
            sample_rate_hz,
            active_request: None,
            held_graph: None,
            param_bridge: None,
            last_gen: 0,
        }
    }

    /// Simulates one real-time hardware callback block on the active [`AudioGraph`].
    pub fn pump_simulated_block(&mut self, buffer: &mut [f32]) {
        let Some(graph) = self.held_graph.as_mut() else {
            return;
        };
        if let Some(bridge) = &self.param_bridge {
            let mut snap = graph.params();
            if bridge.poll_into(&mut self.last_gen, &mut snap) {
                graph.set_params(&snap);
            }
        }
        let armed = self
            .active_request
            .as_ref()
            .is_some_and(|r| r.input_enabled);
        if !armed {
            buffer.fill(0.0);
        }
        graph.process(buffer);
    }
}

impl AudioBackend for MockAudioBackend {
    fn enumerate_devices(&self) -> EnumeratedDevices {
        self.devices.clone()
    }

    fn start_streams(
        &mut self,
        request: &AudioStreamRequest,
        mut graph: AudioGraph,
        param_bridge: Arc<AtomicParamBridge>,
        _cpu_load_bits: Arc<AtomicU32>,
    ) -> Result<ActiveStreamInfo, StreamStartError> {
        if self.devices.output_devices.is_empty() {
            return Err(Box::new((graph, "No mock output devices".to_owned())));
        }
        graph.prepare(
            self.sample_rate_hz as f64,
            (request.buffer_size_samples as usize).max(16),
        );
        self.active_request = Some(request.clone());
        self.held_graph = Some(graph);
        self.param_bridge = Some(param_bridge);
        self.last_gen = 0;

        Ok(ActiveStreamInfo {
            sample_rate_hz: self.sample_rate_hz,
            buffer_size_samples: request.buffer_size_samples,
            input_active: request.input_enabled && !self.devices.input_devices.is_empty(),
            status_message: format!(
                "Mock {} Hz / {} spl (input={})",
                self.sample_rate_hz, request.buffer_size_samples, request.input_enabled
            ),
        })
    }

    fn stop_and_reclaim_graph(&mut self) -> Option<AudioGraph> {
        self.active_request = None;
        self.held_graph.take()
    }
}
