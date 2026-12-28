//! Lightweight, allocation-free DSP building blocks for OxideMix.
//!
//! All modules operate strictly on caller-provided or pre-allocated `f32` stereo
//! buffers at the broadcast default of 48 kHz with zero external dependencies.

/// Default broadcast master sample rate (PDF p. 121).
pub const DEFAULT_SAMPLE_RATE_HZ: u32 = 48_000;

/// Total independent stereo buses: Master (`M`) plus aux `A..=G` (PDF p. 104, 117).
pub const BUS_COUNT: usize = 8;

/// Meter floor in dBFS.
pub const METER_FLOOR_DBFS: f32 = -60.0;

/// Peak hold window (~2 seconds per PDF p. 117).
pub const PEAK_HOLD_SECONDS: f32 = 2.0;

/// Canonical bus identifier matching vMix `M, A, B, C, D, E, F, G`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BusId {
    M = 0,
    A = 1,
    B = 2,
    C = 3,
    D = 4,
    E = 5,
    F = 6,
    G = 7,
}

impl BusId {
    /// Ordered list of all 8 broadcast buses.
    pub const ALL: [Self; BUS_COUNT] = [
        Self::M,
        Self::A,
        Self::B,
        Self::C,
        Self::D,
        Self::E,
        Self::F,
        Self::G,
    ];

    /// Numeric index into `[T; BUS_COUNT]`.
    #[must_use]
    pub const fn index(self) -> usize {
        self as usize
    }

    /// Short display label matching the mixer button (`"M"`, `"A"`, ...).
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::M => "M",
            Self::A => "A",
            Self::B => "B",
            Self::C => "C",
            Self::D => "D",
            Self::E => "E",
            Self::F => "F",
            Self::G => "G",
        }
    }
}

/// 5-band dBFS visual classification matching PDF p. 116–117.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeterBand {
    /// Below -36 dBFS (green when active, blue when muted).
    Low,
    /// -36 dBFS up to -18 dBFS.
    NominalLow,
    /// -18 dBFS up to -6 dBFS.
    Nominal,
    /// -6 dBFS up to -1 dBFS (amber warning band).
    Hot,
    /// Above -1 dBFS (red / peak clip zone).
    Clip,
}

/// Visual meter colour family distinguishing active vs muted strips (PDF p. 116).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeterTone {
    ActiveGreen,
    MutedBlue,
    WarningAmber,
    ClipRed,
}

/// Converts a linear amplitude (`>= 0.0`) to dBFS clamped to `[METER_FLOOR_DBFS, 12.0]`.
#[must_use]
pub fn linear_to_dbfs(amplitude: f32) -> f32 {
    if !amplitude.is_finite() || amplitude <= 1.0e-6_f32 {
        return METER_FLOOR_DBFS;
    }
    (20.0_f32 * amplitude.log10()).clamp(METER_FLOOR_DBFS, 12.0_f32)
}

/// Converts gain in decibels to a linear scalar multiplier.
#[must_use]
pub fn db_to_linear(db: f32) -> f32 {
    if !db.is_finite() || db <= METER_FLOOR_DBFS {
        return 0.0_f32;
    }
    10.0_f32.powf(db.clamp(METER_FLOOR_DBFS, 24.0_f32) / 20.0_f32)
}

/// Classifies a dBFS reading into the 5 vMix meter bands (PDF p. 117).
#[must_use]
pub fn classify_meter_band(db: f32) -> MeterBand {
    if db > -1.0_f32 {
        MeterBand::Clip
    } else if db >= -6.0_f32 {
        MeterBand::Hot
    } else if db >= -18.0_f32 {
        MeterBand::Nominal
    } else if db >= -36.0_f32 {
        MeterBand::NominalLow
    } else {
        MeterBand::Low
    }
}

/// Resolves meter bar tone taking mute state into account (PDF p. 116–117).
#[must_use]
pub fn classify_meter_tone(db: f32, muted: bool) -> MeterTone {
    match classify_meter_band(db) {
        MeterBand::Clip => MeterTone::ClipRed,
        MeterBand::Hot if !muted => MeterTone::WarningAmber,
        _ if muted => MeterTone::MutedBlue,
        _ => MeterTone::ActiveGreen,
    }
}

/// Clamps and quantizes an `f32` sample (`-1.0..=1.0`) to signed PCM 16-bit.
#[must_use]
pub fn f32_to_pcm16_clamped(sample: f32) -> i16 {
    if !sample.is_finite() {
        return 0;
    }
    let clamped = sample.clamp(-1.0_f32, 1.0_f32);
    (clamped * f32::from(i16::MAX)).round() as i16
}

/// Per-strip stereo meter state with ~2-second peak hold (PDF p. 117).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MeterState {
    pub left_db: f32,
    pub right_db: f32,
    pub peak_hold_left_db: f32,
    pub peak_hold_right_db: f32,
    pub clipping: bool,
    hold_frames_left: u32,
    hold_frames_right: u32,
    hold_limit_frames: u32,
}

impl Default for MeterState {
    fn default() -> Self {
        Self::new(DEFAULT_SAMPLE_RATE_HZ)
    }
}

impl MeterState {
    /// Creates a meter calibrated for the given sample rate.
    #[must_use]
    pub fn new(sample_rate_hz: u32) -> Self {
        let rate = sample_rate_hz.max(1);
        let hold_limit_frames = (rate as f32 * PEAK_HOLD_SECONDS).round() as u32;
        Self {
            left_db: METER_FLOOR_DBFS,
            right_db: METER_FLOOR_DBFS,
            peak_hold_left_db: METER_FLOOR_DBFS,
            peak_hold_right_db: METER_FLOOR_DBFS,
            clipping: false,
            hold_frames_left: 0,
            hold_frames_right: 0,
            hold_limit_frames: hold_limit_frames.max(1),
        }
    }

    /// Updates instantaneous and peak-hold levels from an interleaved stereo block.
    pub fn observe_stereo_interleaved(&mut self, samples: &[f32]) {
        let mut peak_l = 0.0_f32;
        let mut peak_r = 0.0_f32;
        let frames = samples.len() / 2;

        for frame in samples.chunks_exact(2) {
            let l = frame[0].abs();
            let r = frame[1].abs();
            if l > peak_l {
                peak_l = l;
            }
            if r > peak_r {
                peak_r = r;
            }
        }

        self.left_db = linear_to_dbfs(peak_l);
        self.right_db = linear_to_dbfs(peak_r);
        self.clipping = self.left_db > -1.0_f32 || self.right_db > -1.0_f32;

        let advance = frames as u32;
        if self.left_db >= self.peak_hold_left_db || self.hold_frames_left >= self.hold_limit_frames
        {
            self.peak_hold_left_db = self.left_db;
            self.hold_frames_left = 0;
        } else {
            self.hold_frames_left = self.hold_frames_left.saturating_add(advance);
        }

        if self.right_db >= self.peak_hold_right_db
            || self.hold_frames_right >= self.hold_limit_frames
        {
            self.peak_hold_right_db = self.right_db;
            self.hold_frames_right = 0;
        } else {
            self.hold_frames_right = self.hold_frames_right.saturating_add(advance);
        }
    }

    /// Resets meter readings to silence.
    pub fn reset(&mut self) {
        self.left_db = METER_FLOOR_DBFS;
        self.right_db = METER_FLOOR_DBFS;
        self.peak_hold_left_db = METER_FLOOR_DBFS;
        self.peak_hold_right_db = METER_FLOOR_DBFS;
        self.clipping = false;
        self.hold_frames_left = 0;
        self.hold_frames_right = 0;
    }
}

/// Lightweight first-order low/high-shelf tilt + mid presence EQ (no allocations).
#[derive(Debug, Clone, Copy)]
pub struct ThreeBandEq {
    low_state_l: f32,
    low_state_r: f32,
    high_state_l: f32,
    high_state_r: f32,
    low_alpha: f32,
    high_alpha: f32,
}

impl Default for ThreeBandEq {
    fn default() -> Self {
        Self::new(DEFAULT_SAMPLE_RATE_HZ)
    }
}

impl ThreeBandEq {
    /// Creates a 3-band EQ tuned for broadcast speech/music separation.
    #[must_use]
    pub fn new(sample_rate_hz: u32) -> Self {
        let sr = sample_rate_hz.max(8_000) as f32;
        let two_pi = std::f32::consts::TAU;
        let low_alpha = (two_pi * 220.0_f32 / sr).clamp(0.001_f32, 0.5_f32);
        let high_alpha = (two_pi * 3_500.0_f32 / sr).clamp(0.01_f32, 0.9_f32);
        Self {
            low_state_l: 0.0,
            low_state_r: 0.0,
            high_state_l: 0.0,
            high_state_r: 0.0,
            low_alpha,
            high_alpha,
        }
    }

    /// Processes an interleaved stereo slice in place using `[low_db, mid_db, high_db]`.
    pub fn process_in_place(&mut self, samples: &mut [f32], gains_db: [f32; 3]) {
        let g_low = db_to_linear(gains_db[0].clamp(-12.0_f32, 12.0_f32)) - 1.0_f32;
        let g_mid = db_to_linear(gains_db[1].clamp(-12.0_f32, 12.0_f32)) - 1.0_f32;
        let g_high = db_to_linear(gains_db[2].clamp(-12.0_f32, 12.0_f32)) - 1.0_f32;

        if g_low.abs() < 1.0e-4_f32 && g_mid.abs() < 1.0e-4_f32 && g_high.abs() < 1.0e-4_f32 {
            return;
        }

        for frame in samples.chunks_exact_mut(2) {
            let l = frame[0];
            let r = frame[1];

            self.low_state_l += self.low_alpha * (l - self.low_state_l);
            self.low_state_r += self.low_alpha * (r - self.low_state_r);

            self.high_state_l += self.high_alpha * (l - self.high_state_l);
            self.high_state_r += self.high_alpha * (r - self.high_state_r);

            let high_l = l - self.high_state_l;
            let high_r = r - self.high_state_r;
            let mid_l = self.high_state_l - self.low_state_l;
            let mid_r = self.high_state_r - self.low_state_r;

            frame[0] = l + g_low * self.low_state_l + g_mid * mid_l + g_high * high_l;
            frame[1] = r + g_low * self.low_state_r + g_mid * mid_r + g_high * high_r;
        }
    }
}

/// Smooth envelope-following noise gate (PDF p. 107).
#[derive(Debug, Clone, Copy)]
pub struct NoiseGate {
    envelope: f32,
    gain: f32,
}

impl Default for NoiseGate {
    fn default() -> Self {
        Self {
            envelope: 0.0,
            gain: 1.0,
        }
    }
}

impl NoiseGate {
    /// Processes interleaved stereo audio in place. Threshold `-100 dB` acts as bypass.
    pub fn process_in_place(&mut self, samples: &mut [f32], threshold_db: f32) {
        if threshold_db <= -99.0_f32 {
            self.gain = 1.0;
            return;
        }
        let threshold = db_to_linear(threshold_db);
        for frame in samples.chunks_exact_mut(2) {
            let level = frame[0].abs().max(frame[1].abs());
            let env_coeff = if level > self.envelope {
                0.2_f32
            } else {
                0.005_f32
            };
            self.envelope += env_coeff * (level - self.envelope);
            let target_gain = if self.envelope >= threshold {
                1.0_f32
            } else {
                0.0_f32
            };
            let gain_coeff = if target_gain > self.gain {
                0.05_f32
            } else {
                0.002_f32
            };
            self.gain += gain_coeff * (target_gain - self.gain);
            frame[0] *= self.gain;
            frame[1] *= self.gain;
        }
    }
}

/// Lightweight dynamic range compressor (PDF p. 107).
#[derive(Debug, Clone, Copy)]
pub struct Compressor {
    envelope: f32,
}

impl Default for Compressor {
    fn default() -> Self {
        Self { envelope: 0.0 }
    }
}

impl Compressor {
    /// Processes interleaved stereo audio in place. Ratio `<= 1.01` bypasses compression.
    pub fn process_in_place(&mut self, samples: &mut [f32], threshold_db: f32, ratio: f32) {
        let ratio = ratio.clamp(1.0_f32, 20.0_f32);
        if ratio <= 1.01_f32 {
            return;
        }
        let slope = 1.0_f32 - (1.0_f32 / ratio);
        for frame in samples.chunks_exact_mut(2) {
            let level = frame[0].abs().max(frame[1].abs());
            let coeff = if level > self.envelope {
                0.15_f32
            } else {
                0.004_f32
            };
            self.envelope += coeff * (level - self.envelope);
            let env_db = linear_to_dbfs(self.envelope);
            let gain = if env_db > threshold_db {
                let reduction_db = (env_db - threshold_db) * slope;
                db_to_linear(-reduction_db)
            } else {
                1.0_f32
            };
            frame[0] *= gain;
            frame[1] *= gain;
        }
    }
}

/// Pre-allocated stereo delay ring buffer supporting up to `max_delay_ms`.
#[derive(Debug, Clone)]
pub struct DelayLine {
    buffer: Vec<f32>,
    write_pos: usize,
    max_frames: usize,
    sample_rate_hz: u32,
}

impl DelayLine {
    /// Allocates a stereo delay line once up front.
    #[must_use]
    pub fn new(sample_rate_hz: u32, max_delay_ms: f32) -> Self {
        let rate = sample_rate_hz.max(1);
        let max_frames = ((rate as f32) * (max_delay_ms.clamp(0.0_f32, 2_000.0_f32) / 1_000.0_f32))
            .ceil() as usize;
        let max_frames = max_frames.max(1);
        Self {
            buffer: vec![0.0_f32; (max_frames + 1) * 2],
            write_pos: 0,
            max_frames,
            sample_rate_hz: rate,
        }
    }

    /// Processes an interleaved stereo block in place with `delay_ms`.
    pub fn process_in_place(&mut self, samples: &mut [f32], delay_ms: f32) {
        let delay_frames = ((self.sample_rate_hz as f32)
            * (delay_ms.clamp(0.0_f32, 2_000.0_f32) / 1_000.0_f32))
            .round() as usize;
        let delay_frames = delay_frames.min(self.max_frames);
        if delay_frames == 0 {
            return;
        }

        let ring_len = self.max_frames + 1;
        for frame in samples.chunks_exact_mut(2) {
            let in_l = frame[0];
            let in_r = frame[1];

            let w_idx = self.write_pos * 2;
            self.buffer[w_idx] = in_l;
            self.buffer[w_idx + 1] = in_r;

            let read_pos = (self.write_pos + ring_len - delay_frames) % ring_len;
            let r_idx = read_pos * 2;
            frame[0] = self.buffer[r_idx];
            frame[1] = self.buffer[r_idx + 1];

            self.write_pos = (self.write_pos + 1) % ring_len;
        }
    }

    /// Clears buffered samples to silence.
    pub fn clear(&mut self) {
        for sample in &mut self.buffer {
            *sample = 0.0_f32;
        }
        self.write_pos = 0;
    }
}

/// Configuration for a single input strip matching PDF p. 103–110 & 121.
#[derive(Debug, Clone, PartialEq)]
pub struct InputStripConfig {
    pub id: String,
    pub delay_ms: f32,
    pub eq_enabled: bool,
    pub eq_gains_db: [f32; 3],
    pub gate_threshold_db: f32,
    pub comp_threshold_db: f32,
    pub comp_ratio: f32,
    /// Post-effects makeup gain in dB (`0.0..=24.0`, PDF p. 106, 121).
    pub gain_db: f32,
    /// When true, mono left/right channels are summed to dual-mono.
    pub separate_mono: bool,
    /// 2x2 stereo channel matrix gains `[l_to_l, r_to_l, l_to_r, r_to_r]`.
    pub channel_matrix_gain: [f32; 4],
    /// Per-bus send level multiplier (`0.0..=1.0`) for `M, A..=G`.
    pub bus_send_levels: [f32; BUS_COUNT],
    /// Bitmask enabling routing to buses (`bit 0 = M`, `bit 1 = A`, ... `bit 7 = G`).
    pub bus_routing_mask: u8,
    /// Main strip fader (`0.0..=1.0`).
    pub fader: f32,
    /// Stereo balance (`-1.0` left, `0.0` center, `+1.0` right).
    pub balance: f32,
    /// When true, mutes ALL routed buses (PDF p. 104).
    pub muted: bool,
    /// When true, routes to Headphones without affecting M/A–G (PDF p. 103).
    pub solo: bool,
    /// Selects AFL (post-fader) vs PFL (pre-fader) solo tap.
    pub solo_mode: crate::SoloMode,
    /// Audio-Follows-Video gating flag (PDF p. 103, 121).
    pub afv_enabled: bool,
    /// Whether this strip is currently live on Program (used when `afv_enabled`).
    pub is_live_on_program: bool,
}

impl InputStripConfig {
    /// Creates a default stereo input strip routed to Master (`M`) only.
    #[must_use]
    pub fn new(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            delay_ms: 0.0,
            eq_enabled: false,
            eq_gains_db: [0.0, 0.0, 0.0],
            gate_threshold_db: -100.0,
            comp_threshold_db: -18.0,
            comp_ratio: 1.0,
            gain_db: 0.0,
            separate_mono: false,
            channel_matrix_gain: [1.0, 0.0, 0.0, 1.0],
            bus_send_levels: [1.0; BUS_COUNT],
            bus_routing_mask: 1, // Master only by default.
            fader: 1.0,
            balance: 0.0,
            muted: false,
            solo: false,
            solo_mode: crate::SoloMode::Afl,
            afv_enabled: false,
            is_live_on_program: true,
        }
    }

    /// Returns whether this strip is routed to the given bus.
    #[must_use]
    pub const fn is_routed_to(&self, bus: BusId) -> bool {
        (self.bus_routing_mask & (1u8 << bus.index())) != 0
    }
}

/// Configuration for one of the 8 output buses (`M, A..=G`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AudioBusConfig {
    pub id: BusId,
    pub fader: f32,
    pub gain_db: f32,
    pub muted: bool,
    pub solo: bool,
    /// Aux buses (`A..=G`) can be summed into Master & Headphones (PDF p. 104).
    pub send_to_master: bool,
    /// Applies Fade-To-Black attenuation to this bus when FTB is active (PDF p. 48–49).
    pub ftb_fade_audio: bool,
}

impl AudioBusConfig {
    /// Creates default unity-gain settings for `id`.
    #[must_use]
    pub const fn new(id: BusId) -> Self {
        Self {
            id,
            fader: 1.0,
            gain_db: 0.0,
            muted: false,
            solo: false,
            send_to_master: false,
            ftb_fade_audio: matches!(id, BusId::M),
        }
    }
}
