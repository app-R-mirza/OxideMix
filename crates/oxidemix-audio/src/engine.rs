//! Real-time audio mixer engine implementing vMix PDF p. 121 signal flow.
//!
//! All scratch buffers are pre-allocated on construction so `mix_block` stays
//! allocation-free during steady-state processing.

use std::collections::HashMap;

use crate::dsp::{
    db_to_linear, AudioBusConfig, BusId, Compressor, DelayLine, InputStripConfig, MeterState,
    NoiseGate, ThreeBandEq, BUS_COUNT, DEFAULT_SAMPLE_RATE_HZ,
};
use crate::{AudioBusSink, AudioError, AudioFormat, AudioMeterLevel, AudioMeterTap, GapHandling};

/// Default maximum per-input audio delay buffer in milliseconds.
pub const DEFAULT_MAX_DELAY_MS: f32 = 500.0;

/// Maximum frames processed per internal scratch buffer slice.
const DEFAULT_MAX_FRAMES: usize = 2048;

/// Pre-allocated DSP state for a single registered input strip.
#[derive(Debug)]
struct StripRuntime {
    config: InputStripConfig,
    delay: DelayLine,
    eq: ThreeBandEq,
    gate: NoiseGate,
    compressor: Compressor,
    pre_meter: MeterState,
    post_meter: MeterState,
}

impl StripRuntime {
    fn new(config: InputStripConfig, sample_rate_hz: u32, max_delay_ms: f32) -> Self {
        Self {
            config,
            delay: DelayLine::new(sample_rate_hz, max_delay_ms),
            eq: ThreeBandEq::new(sample_rate_hz),
            gate: NoiseGate::default(),
            compressor: Compressor::default(),
            pre_meter: MeterState::new(sample_rate_hz),
            post_meter: MeterState::new(sample_rate_hz),
        }
    }
}

/// Result of resolving a single `GapHandling` clock-drift adjustment step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GapStats {
    pub dropped_samples: u64,
    pub resampled_samples: u64,
}

/// Adjusts an incoming interleaved stereo slice to match `target_frames` frames.
///
/// - [`GapHandling::Drop`] copies available frames and pads missing frames with silence.
/// - [`GapHandling::Resample`] linearly interpolates available frames across `target_frames`.
pub fn process_gap_handling(
    input_interleaved: &[f32],
    out_interleaved: &mut [f32],
    target_frames: usize,
    mode: GapHandling,
    stats: &mut GapStats,
) -> Result<(), AudioError> {
    let required = target_frames * 2;
    if out_interleaved.len() < required {
        return Err(AudioError::BufferSizeMismatch {
            expected: required,
            actual: out_interleaved.len(),
        });
    }

    let in_frames = input_interleaved.len() / 2;
    let out_slice = &mut out_interleaved[..required];

    match mode {
        GapHandling::Drop => {
            let copy_frames = in_frames.min(target_frames);
            let copy_samples = copy_frames * 2;
            out_slice[..copy_samples].copy_from_slice(&input_interleaved[..copy_samples]);
            if copy_samples < required {
                out_slice[copy_samples..required].fill(0.0_f32);
                stats.dropped_samples = stats
                    .dropped_samples
                    .saturating_add((required - copy_samples) as u64);
            }
        }
        GapHandling::Resample => {
            if in_frames == 0 {
                out_slice.fill(0.0_f32);
                stats.dropped_samples = stats.dropped_samples.saturating_add(required as u64);
                return Ok(());
            }
            if in_frames == target_frames {
                out_slice.copy_from_slice(&input_interleaved[..required]);
                return Ok(());
            }
            let max_src = (in_frames - 1) as f32;
            let denom = (target_frames.saturating_sub(1)).max(1) as f32;
            for i in 0..target_frames {
                let pos = (i as f32 / denom) * max_src;
                let idx0 = pos.floor() as usize;
                let idx1 = (idx0 + 1).min(in_frames - 1);
                let frac = pos - idx0 as f32;

                let l0 = input_interleaved[idx0 * 2];
                let r0 = input_interleaved[idx0 * 2 + 1];
                let l1 = input_interleaved[idx1 * 2];
                let r1 = input_interleaved[idx1 * 2 + 1];

                out_slice[i * 2] = l0 + (l1 - l0) * frac;
                out_slice[i * 2 + 1] = r0 + (r1 - r0) * frac;
            }
            stats.resampled_samples = stats.resampled_samples.saturating_add(required as u64);
        }
    }

    Ok(())
}

/// Computes the effective bus mask for a remote caller's Mix-Minus return feed (PDF p. 104).
///
/// Any aux bus with `send_to_master == true` is excluded so caller audio cannot loop
/// back through Master/Headphones.
#[must_use]
pub fn compute_mix_minus_mask(
    requested_mask: u8,
    buses: &[AudioBusConfig; BUS_COUNT],
    exclude_caller_bus: Option<BusId>,
) -> u8 {
    let mut mask = requested_mask;
    for bus in buses {
        if bus.id != BusId::M && bus.send_to_master {
            mask &= !(1u8 << bus.id.index());
        }
    }
    if let Some(caller_bus) = exclude_caller_bus {
        mask &= !(1u8 << caller_bus.index());
    }
    mask
}

/// Edge case #13 (PDF p. 50): when Master and Headphones share the same device ID,
/// Headphones takes priority so the operator always hears Solo monitoring.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DevicePriorityWinner {
    Independent,
    HeadphonesTakesPriority,
}

#[must_use]
pub fn resolve_master_headphones_priority(
    master_device_id: &str,
    headphones_device_id: &str,
) -> DevicePriorityWinner {
    if !master_device_id.is_empty() && master_device_id == headphones_device_id {
        DevicePriorityWinner::HeadphonesTakesPriority
    } else {
        DevicePriorityWinner::Independent
    }
}

/// Edge case #12 (PDF p. 110): VST3 audio plugins are forbidden on `List` inputs.
#[must_use]
pub const fn check_vst3_allowed(is_list_input: bool) -> bool {
    !is_list_input
}

/// In-memory ring-buffer [`AudioBusSink`] for tests and non-hardware fallback output.
#[derive(Debug, Clone)]
pub struct RingBufferAudioSink {
    label: String,
    format: AudioFormat,
    ring: Vec<f32>,
    write_pos: usize,
    written_samples: usize,
}

impl RingBufferAudioSink {
    /// Allocates a bounded stereo sink buffer.
    #[must_use]
    pub fn new(label: impl Into<String>, format: AudioFormat, capacity_frames: usize) -> Self {
        let len = capacity_frames.max(1) * usize::from(format.channels.max(1));
        Self {
            label: label.into(),
            format,
            ring: vec![0.0_f32; len],
            write_pos: 0,
            written_samples: 0,
        }
    }

    /// Returns a slice of the internal ring backing store (read-only inspection).
    #[must_use]
    pub fn samples(&self) -> &[f32] {
        &self.ring
    }

    /// Total number of samples written since creation.
    #[must_use]
    pub const fn total_written_samples(&self) -> usize {
        self.written_samples
    }
}

impl AudioBusSink for RingBufferAudioSink {
    fn bus_label(&self) -> &str {
        &self.label
    }

    fn format(&self) -> AudioFormat {
        self.format
    }

    fn write_interleaved(&mut self, samples: &[f32]) -> Result<(), AudioError> {
        let ring_len = self.ring.len();
        if ring_len == 0 {
            return Ok(());
        }
        for &s in samples {
            self.ring[self.write_pos] = s;
            self.write_pos = (self.write_pos + 1) % ring_len;
        }
        self.written_samples = self.written_samples.saturating_add(samples.len());
        Ok(())
    }
}

/// Deterministic stereo audio mixer implementing the vMix PDF p. 121 flow graph.
#[derive(Debug)]
pub struct AudioMixerEngine {
    pub format: AudioFormat,
    pub gap_handling: GapHandling,
    pub gap_stats: GapStats,
    /// When `true` (`0.0` gain), buses with `ftb_fade_audio` are faded out.
    pub ftb_gain: f32,
    pub headphones_fader: f32,
    pub buses: [AudioBusConfig; BUS_COUNT],
    bus_meters: [MeterState; BUS_COUNT],
    headphones_meter: MeterState,
    strips: Vec<StripRuntime>,
    strip_index: HashMap<String, usize>,
    // Pre-allocated scratch buffers (zero heap allocation inside `mix_block`).
    bus_buffers: [Vec<f32>; BUS_COUNT],
    headphones_buffer: Vec<f32>,
    strip_scratch: Vec<f32>,
    fader_scratch: Vec<f32>,
}

impl Default for AudioMixerEngine {
    fn default() -> Self {
        Self::new(AudioFormat::default())
    }
}

impl AudioMixerEngine {
    /// Creates an engine with pre-allocated scratch buffers for `format`.
    #[must_use]
    pub fn new(format: AudioFormat) -> Self {
        let max_samples = (format.frames_per_buffer as usize)
            .max(DEFAULT_MAX_FRAMES)
            .saturating_mul(2);
        let rate = format.sample_rate_hz.max(1);
        let buses = [
            AudioBusConfig::new(BusId::M),
            AudioBusConfig::new(BusId::A),
            AudioBusConfig::new(BusId::B),
            AudioBusConfig::new(BusId::C),
            AudioBusConfig::new(BusId::D),
            AudioBusConfig::new(BusId::E),
            AudioBusConfig::new(BusId::F),
            AudioBusConfig::new(BusId::G),
        ];
        let bus_meters = [MeterState::new(rate); BUS_COUNT];
        let bus_buffers = std::array::from_fn(|_| vec![0.0_f32; max_samples]);
        Self {
            format: AudioFormat {
                sample_rate_hz: rate,
                channels: 2,
                frames_per_buffer: format.frames_per_buffer.max(1),
            },
            gap_handling: GapHandling::Drop,
            gap_stats: GapStats {
                dropped_samples: 0,
                resampled_samples: 0,
            },
            ftb_gain: 1.0_f32,
            headphones_fader: 1.0_f32,
            buses,
            bus_meters,
            headphones_meter: MeterState::new(rate),
            strips: Vec::new(),
            strip_index: HashMap::new(),
            bus_buffers,
            headphones_buffer: vec![0.0_f32; max_samples],
            strip_scratch: vec![0.0_f32; max_samples],
            fader_scratch: vec![0.0_f32; max_samples],
        }
    }

    /// Registers or replaces an input strip configuration.
    pub fn upsert_strip(&mut self, config: InputStripConfig) {
        if let Some(&idx) = self.strip_index.get(&config.id) {
            self.strips[idx].config = config;
        } else {
            let id = config.id.clone();
            let idx = self.strips.len();
            self.strips.push(StripRuntime::new(
                config,
                self.format.sample_rate_hz.max(DEFAULT_SAMPLE_RATE_HZ),
                DEFAULT_MAX_DELAY_MS,
            ));
            self.strip_index.insert(id, idx);
        }
    }

    /// Returns a mutable reference to an input strip's configuration.
    pub fn strip_config_mut(&mut self, id: &str) -> Option<&mut InputStripConfig> {
        let &idx = self.strip_index.get(id)?;
        Some(&mut self.strips[idx].config)
    }

    /// Returns the pre-effects meter snapshot for an input strip.
    #[must_use]
    pub fn strip_pre_meter(&self, id: &str) -> Option<MeterState> {
        let &idx = self.strip_index.get(id)?;
        Some(self.strips[idx].pre_meter)
    }

    /// Returns the post-effects/post-fader meter snapshot for an input strip.
    #[must_use]
    pub fn strip_post_meter(&self, id: &str) -> Option<MeterState> {
        let &idx = self.strip_index.get(id)?;
        Some(self.strips[idx].post_meter)
    }

    /// Returns the meter snapshot for one of the 8 buses (`M, A..=G`).
    #[must_use]
    pub fn bus_meter(&self, bus: BusId) -> MeterState {
        self.bus_meters[bus.index()]
    }

    /// Returns the Headphones monitoring meter snapshot.
    #[must_use]
    pub const fn headphones_meter(&self) -> MeterState {
        self.headphones_meter
    }

    /// Returns an immutable slice of mixed interleaved stereo samples for `bus`.
    #[must_use]
    pub fn bus_buffer(&self, bus: BusId, frames: usize) -> &[f32] {
        let len = (frames * 2).min(self.bus_buffers[bus.index()].len());
        &self.bus_buffers[bus.index()][..len]
    }

    /// Returns an immutable slice of interleaved stereo samples for Headphones.
    #[must_use]
    pub fn headphones_buffer(&self, frames: usize) -> &[f32] {
        let len = (frames * 2).min(self.headphones_buffer.len());
        &self.headphones_buffer[..len]
    }

    /// Mixes one block of interleaved stereo frames following PDF p. 121 signal flow.
    ///
    /// `inputs` supplies `(input_id, interleaved_stereo_samples)`.
    pub fn mix_block(
        &mut self,
        inputs: &[(&str, &[f32])],
        frames: usize,
    ) -> Result<(), AudioError> {
        let sample_count = frames * 2;
        if sample_count > self.strip_scratch.len() {
            return Err(AudioError::BufferSizeMismatch {
                expected: self.strip_scratch.len(),
                actual: sample_count,
            });
        }

        for buf in &mut self.bus_buffers {
            buf[..sample_count].fill(0.0_f32);
        }
        self.headphones_buffer[..sample_count].fill(0.0_f32);

        let any_solo_input = self.strips.iter().any(|s| s.config.solo);
        let any_solo_bus = self.buses.iter().any(|b| b.solo);
        let any_solo = any_solo_input || any_solo_bus;

        for (input_id, raw_samples) in inputs {
            let Some(&strip_idx) = self.strip_index.get(*input_id) else {
                continue;
            };
            let strip = &mut self.strips[strip_idx];

            // 1. SRC/Gap handling into pre-allocated scratch buffer.
            process_gap_handling(
                raw_samples,
                &mut self.strip_scratch[..sample_count],
                frames,
                self.gap_handling,
                &mut self.gap_stats,
            )?;

            let buf = &mut self.strip_scratch[..sample_count];

            // 2. Delay -> [Pre Meter Tap].
            strip.delay.process_in_place(buf, strip.config.delay_ms);
            strip.pre_meter.observe_stereo_interleaved(buf);

            // 3. Effects (EQ, Noise Gate, Compressor).
            if strip.config.eq_enabled {
                strip.eq.process_in_place(buf, strip.config.eq_gains_db);
            }
            strip
                .gate
                .process_in_place(buf, strip.config.gate_threshold_db);
            strip.compressor.process_in_place(
                buf,
                strip.config.comp_threshold_db,
                strip.config.comp_ratio,
            );

            // 4. Gain (0..=24 dB makeup).
            let gain = db_to_linear(strip.config.gain_db.clamp(0.0_f32, 24.0_f32));
            if (gain - 1.0_f32).abs() > 1.0e-5_f32 {
                for s in buf.iter_mut() {
                    *s *= gain;
                }
            }

            // 5. Channel Matrix / Separate Mono.
            let [m_ll, m_rl, m_lr, m_rr] = strip.config.channel_matrix_gain;
            for frame in buf.chunks_exact_mut(2) {
                let l = frame[0];
                let r = frame[1];
                let out_l = l * m_ll + r * m_rl;
                let out_r = l * m_lr + r * m_rr;
                if strip.config.separate_mono {
                    let mono = (out_l + out_r) * 0.5_f32;
                    frame[0] = mono;
                    frame[1] = mono;
                } else {
                    frame[0] = out_l;
                    frame[1] = out_r;
                }
            }

            // 6. [Solo PFL Tap -> Headphones] (strictly non-destructive!).
            if strip.config.solo && strip.config.solo_mode == crate::SoloMode::Pfl {
                for (hp_s, &src_s) in self.headphones_buffer[..sample_count]
                    .iter_mut()
                    .zip(buf.iter())
                {
                    *hp_s += src_s;
                }
            }

            // 7. Fader / Balance into post-fader scratch.
            let fader = strip.config.fader.clamp(0.0_f32, 1.0_f32);
            let balance = strip.config.balance.clamp(-1.0_f32, 1.0_f32);
            let bal_l = if balance > 0.0_f32 {
                1.0_f32 - balance
            } else {
                1.0_f32
            };
            let bal_r = if balance < 0.0_f32 {
                1.0_f32 + balance
            } else {
                1.0_f32
            };
            let gain_l = fader * bal_l;
            let gain_r = fader * bal_r;

            let post = &mut self.fader_scratch[..sample_count];
            for (dst, src) in post.chunks_exact_mut(2).zip(buf.chunks_exact(2)) {
                dst[0] = src[0] * gain_l;
                dst[1] = src[1] * gain_r;
            }

            // 8. [Solo AFL Tap -> Headphones] (audible even when muted, PDF p. 103).
            if strip.config.solo && strip.config.solo_mode == crate::SoloMode::Afl {
                for (hp_s, &src_s) in self.headphones_buffer[..sample_count]
                    .iter_mut()
                    .zip(post.iter())
                {
                    *hp_s += src_s;
                }
            }

            // 9. [Post Meter Tap].
            strip.post_meter.observe_stereo_interleaved(post);

            // 10. AFV / Mute (PDF p. 104: Mute silences ALL routed buses!).
            let afv_blocked = strip.config.afv_enabled && !strip.config.is_live_on_program;
            if strip.config.muted || afv_blocked {
                continue;
            }

            // 11. Bus Mixer -> sum into routed buses `M, A..=G`.
            for bus in BusId::ALL {
                if !strip.config.is_routed_to(bus) {
                    continue;
                }
                let send = strip.config.bus_send_levels[bus.index()].clamp(0.0_f32, 1.0_f32);
                if send <= 0.0_f32 {
                    continue;
                }
                let target = &mut self.bus_buffers[bus.index()][..sample_count];
                for (dst, &src) in target.iter_mut().zip(post.iter()) {
                    *dst += src * send;
                }
            }
        }

        // Bus / Master chain: Fader / Mute -> Gain -> Send To Master (A..=G).
        for bus_id in [
            BusId::A,
            BusId::B,
            BusId::C,
            BusId::D,
            BusId::E,
            BusId::F,
            BusId::G,
        ] {
            let cfg = self.buses[bus_id.index()];
            let ftb = if cfg.ftb_fade_audio {
                self.ftb_gain.clamp(0.0_f32, 1.0_f32)
            } else {
                1.0_f32
            };
            let bus_gain = if cfg.muted {
                0.0_f32
            } else {
                cfg.fader.clamp(0.0_f32, 1.0_f32)
                    * db_to_linear(cfg.gain_db.clamp(0.0_f32, 24.0_f32))
                    * ftb
            };

            let (master_slice, aux_slice) = {
                let (left, right) = self.bus_buffers.split_at_mut(bus_id.index());
                (
                    &mut left[BusId::M.index()][..sample_count],
                    &mut right[0][..sample_count],
                )
            };
            for ((aux_s, master_s), hp_s) in aux_slice
                .iter_mut()
                .zip(master_slice.iter_mut())
                .zip(self.headphones_buffer[..sample_count].iter_mut())
            {
                *aux_s *= bus_gain;
                if cfg.send_to_master {
                    *master_s += *aux_s;
                }
                if cfg.solo {
                    *hp_s += *aux_s;
                }
            }
            self.bus_meters[bus_id.index()].observe_stereo_interleaved(aux_slice);
        }

        // Finalize Master bus (`M`).
        {
            let cfg = self.buses[BusId::M.index()];
            let ftb = if cfg.ftb_fade_audio {
                self.ftb_gain.clamp(0.0_f32, 1.0_f32)
            } else {
                1.0_f32
            };
            let master_gain = if cfg.muted {
                0.0_f32
            } else {
                cfg.fader.clamp(0.0_f32, 1.0_f32)
                    * db_to_linear(cfg.gain_db.clamp(0.0_f32, 24.0_f32))
                    * ftb
            };
            let master = &mut self.bus_buffers[BusId::M.index()][..sample_count];
            for sample in master.iter_mut() {
                *sample *= master_gain;
            }
            self.bus_meters[BusId::M.index()].observe_stereo_interleaved(master);

            // When no Solo is active, Headphones mirrors Master (PDF p. 50).
            if !any_solo || cfg.solo {
                for (hp_s, &m_s) in self.headphones_buffer[..sample_count]
                    .iter_mut()
                    .zip(master.iter())
                {
                    *hp_s += m_s;
                }
            }
        }

        // Apply Headphones monitoring fader.
        let hp_gain = self.headphones_fader.clamp(0.0_f32, 1.0_f32);
        let hp = &mut self.headphones_buffer[..sample_count];
        for sample in hp.iter_mut() {
            *sample *= hp_gain;
        }
        self.headphones_meter.observe_stereo_interleaved(hp);

        Ok(())
    }

    /// Writes the most recently mixed block for `bus` into `sink`.
    pub fn flush_bus_to_sink<S: AudioBusSink>(
        &self,
        bus: BusId,
        frames: usize,
        sink: &mut S,
    ) -> Result<(), AudioError> {
        sink.write_interleaved(self.bus_buffer(bus, frames))
    }
}

impl AudioMeterTap for AudioMixerEngine {
    fn meter_level(&self, target_id: &str) -> AudioMeterLevel {
        if target_id.eq_ignore_ascii_case("HP") || target_id.eq_ignore_ascii_case("HEADPHONES") {
            return AudioMeterLevel {
                left_db: self.headphones_meter.left_db,
                right_db: self.headphones_meter.right_db,
                clipping: self.headphones_meter.clipping,
            };
        }
        for bus in BusId::ALL {
            if target_id == bus.label() {
                let m = self.bus_meters[bus.index()];
                return AudioMeterLevel {
                    left_db: m.left_db,
                    right_db: m.right_db,
                    clipping: m.clipping,
                };
            }
        }
        if let Some(&idx) = self.strip_index.get(target_id) {
            let m = self.strips[idx].post_meter;
            return AudioMeterLevel {
                left_db: m.left_db,
                right_db: m.right_db,
                clipping: m.clipping,
            };
        }
        AudioMeterLevel::default()
    }
}

/// Snapshot of a single input strip's switcher-controlled audio fields.
#[derive(Debug, Clone, PartialEq)]
pub struct InputAudioSync {
    pub id: String,
    pub gain_db: f32,
    pub muted: bool,
    pub solo: bool,
    pub follow_video: bool,
    pub is_live_on_program: bool,
    pub bus_routing_mask: u8,
}

/// Snapshot of a single output bus's switcher-controlled audio fields.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BusAudioSync {
    pub id: BusId,
    pub gain_db: f32,
    pub muted: bool,
    pub solo: bool,
}

/// Complete switcher-to-audio synchronization batch applied without resetting DSP settings.
#[derive(Debug, Clone, PartialEq)]
pub struct SwitcherAudioSync {
    pub ftb_active: bool,
    pub ftb_includes_audio: bool,
    pub buses: [BusAudioSync; BUS_COUNT],
    pub inputs: Vec<InputAudioSync>,
}

/// Splits a switcher gain in dB (`-60..=+12`) into `(fader_linear, makeup_gain_db)`.
#[must_use]
pub fn map_switcher_gain_db(db: f32) -> (f32, f32) {
    if !db.is_finite() || db <= -60.0_f32 {
        (0.0_f32, 0.0_f32)
    } else if db <= 0.0_f32 {
        (db_to_linear(db).clamp(0.0_f32, 1.0_f32), 0.0_f32)
    } else {
        (1.0_f32, db.clamp(0.0_f32, 12.0_f32))
    }
}

impl AudioMixerEngine {
    /// Applies switcher fader, mute, solo, AFV, routing, and FTB-audio state while preserving
    /// operator-configured DSP settings (EQ, gate, compressor, delay, matrix, and solo mode).
    pub fn apply_switcher_sync(&mut self, sync: &SwitcherAudioSync) {
        self.ftb_gain = if sync.ftb_active && sync.ftb_includes_audio {
            0.0_f32
        } else {
            1.0_f32
        };

        for bus_sync in &sync.buses {
            let (fader, gain_db) = map_switcher_gain_db(bus_sync.gain_db);
            let target = &mut self.buses[bus_sync.id.index()];
            target.fader = fader;
            target.gain_db = gain_db;
            target.muted = bus_sync.muted;
            target.solo = bus_sync.solo;
        }

        for inp in &sync.inputs {
            let (fader, gain_db) = map_switcher_gain_db(inp.gain_db);
            if let Some(cfg) = self.strip_config_mut(&inp.id) {
                cfg.fader = fader;
                cfg.gain_db = gain_db;
                cfg.muted = inp.muted;
                cfg.solo = inp.solo;
                cfg.afv_enabled = inp.follow_video;
                cfg.is_live_on_program = inp.is_live_on_program;
                cfg.bus_routing_mask = inp.bus_routing_mask;
            } else {
                let mut cfg = InputStripConfig::new(inp.id.clone());
                cfg.fader = fader;
                cfg.gain_db = gain_db;
                cfg.muted = inp.muted;
                cfg.solo = inp.solo;
                cfg.afv_enabled = inp.follow_video;
                cfg.is_live_on_program = inp.is_live_on_program;
                cfg.bus_routing_mask = inp.bus_routing_mask;
                self.upsert_strip(cfg);
            }
        }
    }
}
