//! Recording container safety rules and MultiCorder/Replay mutual exclusion.
//!
//! Matches vMix User Guide constraints:
//! - Fault-tolerant recording defaults (MKV, TS, MXF, fragmented MP4) (p.126–127).
//! - Non-AVI/non-WAV containers cap recording audio at 2 channels (p.118).
//! - NTSC 480i interlaced recording uses Lower Field First; others Upper Field First (p.54, p.222).
//! - MultiCorder and Instant Replay cannot run simultaneously (p.172, p.218).

/// Supported recording container profiles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordingFormat {
    Mkv,
    Ts,
    Mxf,
    FragmentedMp4,
    Mp4,
    Avi,
    MovIndexed,
    Mp4Indexed,
    Wav,
}

impl RecordingFormat {
    /// Returns `true` when partial files remain recoverable after sudden power loss.
    #[must_use]
    pub const fn is_fault_tolerant(self) -> bool {
        matches!(
            self,
            Self::Mkv | Self::Ts | Self::Mxf | Self::FragmentedMp4 | Self::Wav
        )
    }

    /// Maximum embedded audio channels supported by the container (vMix User Guide p.118).
    #[must_use]
    pub const fn max_audio_channels(self) -> u16 {
        match self {
            Self::Avi | Self::Wav => 16,
            Self::Mkv | Self::Ts | Self::Mxf | Self::FragmentedMp4 | Self::Mp4 => 2,
            Self::MovIndexed | Self::Mp4Indexed => 2,
        }
    }

    /// Returns `true` if the container supports interlaced output recording.
    #[must_use]
    pub const fn supports_interlaced(self) -> bool {
        matches!(self, Self::Avi | Self::Ts | Self::Mxf | Self::MovIndexed)
    }
}

/// Field dominance order for interlaced broadcast video.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldOrder {
    Progressive,
    UpperFieldFirst,
    LowerFieldFirst,
}

/// Returns the broadcast field order for a given frame height and interlaced flag.
///
/// NTSC 480i is strictly Lower Field First; all other interlaced formats are Upper Field First
/// (vMix User Guide p.54, p.222).
#[must_use]
pub const fn default_field_order(height: u32, interlaced: bool) -> FieldOrder {
    if !interlaced {
        FieldOrder::Progressive
    } else if height == 480 {
        FieldOrder::LowerFieldFirst
    } else {
        FieldOrder::UpperFieldFirst
    }
}

/// Validated recording configuration descriptor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordingConfig {
    pub format: RecordingFormat,
    pub height: u32,
    pub interlaced: bool,
    pub requested_audio_channels: u16,
}

/// Validation result containing effective clamped channel count, field order, and warnings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordingValidation {
    pub effective_audio_channels: u16,
    pub field_order: FieldOrder,
    pub fault_tolerant: bool,
    pub warnings: Vec<&'static str>,
}

/// Validates a [`RecordingConfig`] against container fault-tolerance, channel, and field rules.
#[must_use]
pub fn validate_recording_config(cfg: &RecordingConfig) -> RecordingValidation {
    let mut warnings = Vec::new();
    let max_ch = cfg.format.max_audio_channels();
    let effective_audio_channels = if cfg.requested_audio_channels > max_ch {
        warnings.push("container limits audio to 2 channels; excess channels will be dropped");
        max_ch
    } else {
        cfg.requested_audio_channels
    };

    if !cfg.format.is_fault_tolerant() {
        warnings.push(
            "selected container is not fault-tolerant; prefer MKV, TS, MXF, or fragmented MP4",
        );
    }

    let field_order = if cfg.interlaced && !cfg.format.supports_interlaced() {
        warnings.push("container supports progressive recording only; forcing progressive");
        FieldOrder::Progressive
    } else {
        default_field_order(cfg.height, cfg.interlaced)
    };

    RecordingValidation {
        effective_audio_channels,
        field_order,
        fault_tolerant: cfg.format.is_fault_tolerant(),
        warnings,
    }
}

/// Enforces mutual exclusion between MultiCorder and Instant Replay (vMix User Guide p.172, p.218).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CaptureMode {
    #[default]
    None,
    MultiCorder,
    InstantReplay,
}

/// Guard preventing concurrent activation of MultiCorder and Instant Replay.
#[derive(Debug, Clone, Default)]
pub struct CaptureModeGuard {
    active: CaptureMode,
}

impl CaptureModeGuard {
    #[must_use]
    pub fn active(&self) -> CaptureMode {
        self.active
    }

    pub fn try_activate(&mut self, next: CaptureMode) -> Result<(), &'static str> {
        if next == CaptureMode::None || self.active == CaptureMode::None || self.active == next {
            self.active = next;
            Ok(())
        } else {
            Err("MultiCorder and Instant Replay cannot be active at the same time")
        }
    }

    pub fn stop(&mut self) {
        self.active = CaptureMode::None;
    }
}
