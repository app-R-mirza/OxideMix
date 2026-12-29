//! Real-time audio mixer engine and trait abstractions for OxideMix.
//!
//! Default Tier-1 build uses zero external dependencies and pre-allocated
//! scratch buffers following the vMix PDF p. 121 signal flow diagram.

use std::fmt;

pub mod dsp;
pub mod engine;

pub use dsp::{
    classify_meter_band, classify_meter_tone, db_to_linear, f32_to_pcm16_clamped, linear_to_dbfs,
    AudioBusConfig, BusId, Compressor, DelayLine, InputStripConfig, MeterBand, MeterState,
    MeterTone, NoiseGate, ThreeBandEq, BUS_COUNT, DEFAULT_SAMPLE_RATE_HZ, METER_FLOOR_DBFS,
};
pub use engine::{
    check_vst3_allowed, compute_mix_minus_mask, map_switcher_gain_db, process_gap_handling,
    resolve_master_headphones_priority, AudioMixerEngine, BusAudioSync, DevicePriorityWinner,
    GapStats, InputAudioSync, RingBufferAudioSink, SwitcherAudioSync, DEFAULT_MAX_DELAY_MS,
};

/// Negotiated audio stream format.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AudioFormat {
    pub sample_rate_hz: u32,
    pub channels: u16,
    pub frames_per_buffer: u32,
}

impl Default for AudioFormat {
    fn default() -> Self {
        Self {
            sample_rate_hz: DEFAULT_SAMPLE_RATE_HZ,
            channels: 2,
            frames_per_buffer: 256,
        }
    }
}

/// Strategy for handling clock drift between external audio sources and master clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GapHandling {
    Drop,
    Resample,
}

/// Solo monitoring tap mode matching vMix AFL/PFL workflow.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SoloMode {
    Afl,
    Pfl,
}

/// Instantaneous stereo peak level snapshot in dBFS.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AudioMeterLevel {
    pub left_db: f32,
    pub right_db: f32,
    pub clipping: bool,
}

impl Default for AudioMeterLevel {
    fn default() -> Self {
        Self {
            left_db: METER_FLOOR_DBFS,
            right_db: METER_FLOOR_DBFS,
            clipping: false,
        }
    }
}

/// Structured error returned by audio nodes and bus sinks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AudioError {
    NotImplemented(&'static str),
    DeviceUnavailable(String),
    BufferSizeMismatch { expected: usize, actual: usize },
}

impl fmt::Display for AudioError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotImplemented(feature) => write!(f, "audio feature not enabled: {feature}"),
            Self::DeviceUnavailable(name) => write!(f, "audio device unavailable: {name}"),
            Self::BufferSizeMismatch { expected, actual } => {
                write!(
                    f,
                    "audio buffer mismatch: expected {expected}, got {actual}"
                )
            }
        }
    }
}

impl std::error::Error for AudioError {}

/// Contract for audio capture or decoded media audio streams feeding mixer buses.
pub trait AudioSourceNode: fmt::Debug + Send {
    fn id(&self) -> &str;
    fn format(&self) -> AudioFormat;
    fn read_interleaved(&mut self, out: &mut [f32]) -> Result<usize, AudioError>;
}

/// Contract for physical audio outputs, headphones solo bus, or virtual mix-minus feeds.
pub trait AudioBusSink: fmt::Debug + Send {
    fn bus_label(&self) -> &str;
    fn format(&self) -> AudioFormat;
    fn write_interleaved(&mut self, samples: &[f32]) -> Result<(), AudioError>;
}

/// Read-only metering tap supplying UI peak indicators without blocking the audio callback.
pub trait AudioMeterTap: fmt::Debug + Send + Sync {
    fn meter_level(&self, target_id: &str) -> AudioMeterLevel;
}

/// Minimal stub audio engine retained for compatibility with Phase 2 callers.
#[derive(Debug, Clone)]
pub struct StubAudioEngine {
    pub format: AudioFormat,
    pub gap_handling: GapHandling,
    pub solo_mode: SoloMode,
}

impl Default for StubAudioEngine {
    fn default() -> Self {
        Self {
            format: AudioFormat::default(),
            gap_handling: GapHandling::Drop,
            solo_mode: SoloMode::Afl,
        }
    }
}

impl AudioMeterTap for StubAudioEngine {
    fn meter_level(&self, _target_id: &str) -> AudioMeterLevel {
        AudioMeterLevel::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stereo_const(frames: usize, value: f32) -> Vec<f32> {
        vec![value; frames * 2]
    }

    #[test]
    fn stub_engine_defaults_match_broadcast_contract() {
        let engine = StubAudioEngine::default();
        assert_eq!(engine.format.sample_rate_hz, 48_000);
        assert_eq!(engine.gap_handling, GapHandling::Drop);
        assert_eq!(engine.solo_mode, SoloMode::Afl);
        assert!(!engine.meter_level("M").clipping);
    }

    #[test]
    fn solo_afl_and_pfl_are_non_destructive_to_master_and_aux_buses() {
        let mut engine = AudioMixerEngine::default();
        let mut strip = InputStripConfig::new("mic-1");
        strip.fader = 0.5;
        strip.solo = true;
        strip.solo_mode = SoloMode::Afl;
        strip.muted = true; // AFL Solo stays audible in Headphones even when muted (PDF p. 103).
        strip.bus_routing_mask = 0b0000_0011; // M + A
        engine.upsert_strip(strip);

        let src = stereo_const(16, 0.8_f32);
        assert!(engine.mix_block(&[("mic-1", &src)], 16).is_ok());

        // Muted strip must NOT leak to M or A.
        assert!(engine.bus_buffer(BusId::M, 16).iter().all(|&s| s == 0.0));
        assert!(engine.bus_buffer(BusId::A, 16).iter().all(|&s| s == 0.0));
        // AFL Headphones receives post-fader signal (~0.4).
        let hp = engine.headphones_buffer(16);
        assert!((hp[0] - 0.4_f32).abs() < 1.0e-4_f32);

        // Switch to PFL: Headphones receives pre-fader signal (~0.8).
        if let Some(cfg) = engine.strip_config_mut("mic-1") {
            cfg.solo_mode = SoloMode::Pfl;
        }
        assert!(engine.mix_block(&[("mic-1", &src)], 16).is_ok());
        assert!((engine.headphones_buffer(16)[0] - 0.8_f32).abs() < 1.0e-4_f32);
        assert!(engine.bus_buffer(BusId::M, 16).iter().all(|&s| s == 0.0));
    }

    #[test]
    fn mute_silences_all_routed_buses_while_keeping_meters_valid() {
        let mut engine = AudioMixerEngine::default();
        let mut strip = InputStripConfig::new("cam-1");
        strip.bus_routing_mask = 0xFF; // Route to ALL 8 buses M, A..=G.
        strip.muted = true;
        engine.upsert_strip(strip);

        let src = stereo_const(8, 0.5_f32);
        assert!(engine.mix_block(&[("cam-1", &src)], 8).is_ok());

        for bus in BusId::ALL {
            assert!(engine.bus_buffer(bus, 8).iter().all(|&s| s == 0.0));
        }
        // Meter tap remains valid and can be classified as muted blue.
        let post = engine.meter_level("cam-1");
        assert!(post.left_db > -10.0_f32);
        assert_eq!(
            classify_meter_tone(post.left_db, true),
            MeterTone::MutedBlue
        );
    }

    #[test]
    fn aux_send_to_master_and_mix_minus_exclusion() {
        let mut engine = AudioMixerEngine::default();
        let mut strip = InputStripConfig::new("guest-1");
        strip.bus_routing_mask = 1u8 << BusId::A.index(); // Bus A only.
        engine.upsert_strip(strip);
        engine.buses[BusId::A.index()].send_to_master = true;

        let src = stereo_const(8, 0.5_f32);
        assert!(engine.mix_block(&[("guest-1", &src)], 8).is_ok());
        assert!((engine.bus_buffer(BusId::A, 8)[0] - 0.5_f32).abs() < 1.0e-4_f32);
        assert!((engine.bus_buffer(BusId::M, 8)[0] - 0.5_f32).abs() < 1.0e-4_f32);

        let mask = compute_mix_minus_mask(0b0000_0111, &engine.buses, Some(BusId::B));
        // Bus A (send_to_master=true) and Bus B (caller) are both excluded; M stays on.
        assert_eq!(mask, 0b0000_0001);
    }

    #[test]
    fn gap_handling_drop_inserts_silence_and_resample_interpolates() {
        let src = [0.0_f32, 0.0, 1.0, 1.0]; // 2 stereo frames.
        let mut out = [0.0_f32; 8]; // 4 stereo frames.
        let mut stats = GapStats {
            dropped_samples: 0,
            resampled_samples: 0,
        };

        assert!(process_gap_handling(&src, &mut out, 4, GapHandling::Drop, &mut stats).is_ok());
        assert_eq!(out[2], 1.0_f32);
        assert_eq!(out[4], 0.0_f32);
        assert_eq!(stats.dropped_samples, 4);

        assert!(process_gap_handling(&src, &mut out, 4, GapHandling::Resample, &mut stats).is_ok());
        assert!(out[2] > 0.0_f32 && out[2] < 1.0_f32);
        assert!((out[6] - 1.0_f32).abs() < 1.0e-4_f32);
        assert_eq!(stats.resampled_samples, 8);
    }

    #[test]
    fn clipping_meter_bands_ftb_delay_priority_and_vst3_rules() {
        let mut engine = AudioMixerEngine::default();
        let strip = InputStripConfig::new("hot");
        engine.upsert_strip(strip);

        let hot = stereo_const(8, 1.0_f32);
        assert!(engine.mix_block(&[("hot", &hot)], 8).is_ok());
        let level = engine.meter_level("M");
        assert!(level.clipping);
        assert_eq!(classify_meter_band(level.left_db), MeterBand::Clip);
        assert_eq!(
            classify_meter_tone(level.left_db, false),
            MeterTone::ClipRed
        );

        // Fade To Black attenuates Master when ftb_fade_audio is enabled.
        engine.ftb_gain = 0.0_f32;
        assert!(engine.mix_block(&[("hot", &hot)], 8).is_ok());
        assert!(engine.bus_buffer(BusId::M, 8).iter().all(|&s| s == 0.0));

        // Delay buffer shifts impulse forward.
        let mut delay = DelayLine::new(1000, 20.0);
        let mut samples = vec![1.0_f32, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
        delay.process_in_place(&mut samples, 2.0);
        assert_eq!(samples[0], 0.0_f32);
        assert_eq!(samples[4], 1.0_f32);

        // Headphones wins when sharing device ID with Master (PDF p. 50).
        assert_eq!(
            resolve_master_headphones_priority("dev-1", "dev-1"),
            DevicePriorityWinner::HeadphonesTakesPriority
        );
        assert_eq!(
            resolve_master_headphones_priority("dev-1", "dev-2"),
            DevicePriorityWinner::Independent
        );

        // VST3 plugins blocked on List inputs (PDF p. 110).
        assert!(!check_vst3_allowed(true));
        assert!(check_vst3_allowed(false));

        // PCM16 clamp protects against overflow.
        assert_eq!(f32_to_pcm16_clamped(2.0_f32), i16::MAX);
        assert_eq!(f32_to_pcm16_clamped(-2.0_f32), -i16::MAX);
    }

    #[test]
    fn ring_buffer_sink_receives_mixed_master() {
        let mut engine = AudioMixerEngine::default();
        engine.upsert_strip(InputStripConfig::new("a"));
        let src = stereo_const(4, 0.25_f32);
        assert!(engine.mix_block(&[("a", &src)], 4).is_ok());

        let mut sink = RingBufferAudioSink::new("M", AudioFormat::default(), 8);
        assert!(engine.flush_bus_to_sink(BusId::M, 4, &mut sink).is_ok());
        assert_eq!(sink.total_written_samples(), 8);
        assert!((sink.samples()[0] - 0.25_f32).abs() < 1.0e-5_f32);
    }

    #[test]
    fn switcher_gain_mapping_splits_fader_and_makeup_gain() {
        assert_eq!(map_switcher_gain_db(-60.0_f32), (0.0_f32, 0.0_f32));
        assert_eq!(map_switcher_gain_db(f32::NAN), (0.0_f32, 0.0_f32));
        let (fader_neg6, boost_neg6) = map_switcher_gain_db(-6.0_f32);
        assert!(fader_neg6 > 0.49_f32 && fader_neg6 < 0.52_f32);
        assert_eq!(boost_neg6, 0.0_f32);
        assert_eq!(map_switcher_gain_db(6.0_f32), (1.0_f32, 6.0_f32));
        assert_eq!(map_switcher_gain_db(20.0_f32), (1.0_f32, 12.0_f32));
    }

    #[test]
    fn apply_switcher_sync_updates_routing_and_preserves_dsp() {
        let mut engine = AudioMixerEngine::default();
        let mut existing = InputStripConfig::new("cam-1");
        existing.delay_ms = 42.0_f32;
        existing.solo_mode = SoloMode::Pfl;
        engine.upsert_strip(existing);

        let buses = BusId::ALL.map(|id| BusAudioSync {
            id,
            gain_db: if id == BusId::M { -6.0_f32 } else { 0.0_f32 },
            muted: id == BusId::A,
            solo: false,
        });

        let sync = SwitcherAudioSync {
            ftb_active: true,
            ftb_includes_audio: true,
            buses,
            inputs: vec![
                InputAudioSync {
                    id: "cam-1".to_owned(),
                    gain_db: 3.0_f32,
                    muted: false,
                    solo: true,
                    follow_video: true,
                    is_live_on_program: true,
                    bus_routing_mask: 0b0000_0011,
                },
                InputAudioSync {
                    id: "mic-1".to_owned(),
                    gain_db: 0.0_f32,
                    muted: true,
                    solo: false,
                    follow_video: false,
                    is_live_on_program: false,
                    bus_routing_mask: 0b0000_0001,
                },
            ],
        };

        engine.apply_switcher_sync(&sync);
        assert_eq!(engine.ftb_gain, 0.0_f32);
        assert!(engine.buses[BusId::A.index()].muted);
        assert!(engine.buses[BusId::M.index()].fader < 0.6_f32);

        if let Some(cfg) = engine.strip_config_mut("cam-1") {
            assert_eq!(cfg.delay_ms, 42.0_f32);
            assert_eq!(cfg.solo_mode, SoloMode::Pfl);
            assert_eq!(cfg.fader, 1.0_f32);
            assert_eq!(cfg.gain_db, 3.0_f32);
            assert!(cfg.solo);
            assert!(cfg.afv_enabled);
            assert_eq!(cfg.bus_routing_mask, 0b0000_0011);
        } else {
            panic!("cam-1 strip must exist");
        }

        assert!(engine.strip_config_mut("mic-1").is_some_and(|c| c.muted));

        let mut no_ftb_audio = sync;
        no_ftb_audio.ftb_includes_audio = false;
        engine.apply_switcher_sync(&no_ftb_audio);
        assert_eq!(engine.ftb_gain, 1.0_f32);
    }
}
