//! Real-time audio mixer trait abstractions for OxideMix.
//!
//! Phase 2 defines allocation-free trait boundaries without pulling `cpal` or
//! VST3 dependencies into the default build.

use std::fmt;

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
            sample_rate_hz: 48_000,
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
            left_db: -60.0,
            right_db: -60.0,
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

/// Minimal stub audio engine used in Phase 2 workspace checks.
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

    #[test]
    fn stub_engine_defaults_match_broadcast_contract() {
        let engine = StubAudioEngine::default();
        assert_eq!(engine.format.sample_rate_hz, 48_000);
        assert_eq!(engine.gap_handling, GapHandling::Drop);
        assert_eq!(engine.solo_mode, SoloMode::Afl);
        assert!(!engine.meter_level("M").clipping);
    }
}
