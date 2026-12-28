//! Pure deterministic runtime guard helpers for OxideMix Phase 3+.
//!
//! None of these structs are embedded into [`crate::SwitcherState`] so JSON Schema
//! v1.0.0 stays strictly frozen without accidental contract drift.

/// Maximum permitted trigger delay in milliseconds (vMix PDF p. 100).
pub const MAX_TRIGGER_DELAY_MS: f64 = 30_000.0;

/// Maximum permitted MultiView / Mix layer nesting depth (vMix PDF p. 93).
pub const MAX_LAYER_DEPTH: usize = 2;

/// Edge case #16 (PDF p. 99): transition effects inside `OnTransitionIn` or
/// `OnTransitionOut` triggers are forbidden to prevent infinite transition loops.
#[must_use]
pub fn is_transition_allowed_in_trigger(event_name: &str) -> bool {
    let normalized = event_name.trim();
    !normalized.eq_ignore_ascii_case("OnTransitionIn")
        && !normalized.eq_ignore_ascii_case("OnTransitionOut")
}

/// Edge case #10 (PDF p. 80): Mix input re-entrancy rule.
///
/// Using a lower-numbered Mix inside a higher-numbered Mix is zero-delay (`0`).
/// Feeding a higher-numbered Mix back into a lower-numbered Mix introduces a
/// mandatory 1-frame delay (`1`) to avoid feedback deadlocks.
#[must_use]
pub const fn mix_reentrancy_delay_frames(src_mix: u8, dst_mix: u8) -> u8 {
    if src_mix > dst_mix {
        1
    } else {
        0
    }
}

/// Actions regulated by the operator safety Padlock (vMix PDF p. 227).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PadlockAction {
    CloseApplication,
    CloseInput,
    OpenPreset,
    LoadLastPreset,
    StopRecording,
    StopStreaming,
    StopExternalOutput,
    StopMultiCorder,
    FadeToBlack,
    SwitchOrOverlay,
    AdjustAudio,
}

/// Returns `true` when `action` is permitted under the current Padlock state.
///
/// When locked (amber padlock), destructive stop/close/preset actions are blocked
/// while routine live switching and audio fader adjustments remain allowed.
#[must_use]
pub const fn padlock_allows_action(locked: bool, action: PadlockAction) -> bool {
    if !locked {
        return true;
    }
    matches!(
        action,
        PadlockAction::SwitchOrOverlay | PadlockAction::AdjustAudio
    )
}

/// Operator alert categories displayed strictly in the UI / MultiView (PDF p. 52–53).
///
/// Ordered from highest priority to lowest priority: only one alert renders at a time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AlertKind {
    FadeToBlack = 0,
    NoRecording = 1,
    LowVolume = 2,
}

impl AlertKind {
    /// Short banner label matching the PDF p. 52 alert bar.
    #[must_use]
    pub const fn banner_text(self) -> &'static str {
        match self {
            Self::FadeToBlack => "FADE TO BLACK",
            Self::NoRecording => "NO RECORDING",
            Self::LowVolume => "LOW VOLUME",
        }
    }
}

/// Tracks active operator alerts and always exposes at most one highest-priority alert.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AlertQueue {
    fade_to_black: bool,
    no_recording: bool,
    low_volume: bool,
}

impl AlertQueue {
    /// Updates the state of a specific alert flag.
    pub fn set(&mut self, kind: AlertKind, active: bool) {
        match kind {
            AlertKind::FadeToBlack => self.fade_to_black = active,
            AlertKind::NoRecording => self.no_recording = active,
            AlertKind::LowVolume => self.low_volume = active,
        }
    }

    /// Returns the single highest-priority active alert, if any (PDF p. 53).
    #[must_use]
    pub const fn active_alert(&self) -> Option<AlertKind> {
        if self.fade_to_black {
            Some(AlertKind::FadeToBlack)
        } else if self.no_recording {
            Some(AlertKind::NoRecording)
        } else if self.low_volume {
            Some(AlertKind::LowVolume)
        } else {
            None
        }
    }
}

/// Computes master clock compensation in milliseconds per PDF p. 44–45.
///
/// - Only `source_dropped > 0` (with `renderer_dropped == 0 && resync == 0`) yields
///   `-(source_dropped * (1000.0 / fps))`.
/// - Only `resync > 0` (with `source_dropped == 0 && renderer_dropped == 0`) yields
///   `+(resync * (1000.0 / fps))`.
/// - Mixed drops or non-positive/non-finite FPS return `None` (not a pure clock drift).
#[must_use]
pub fn compute_clock_adjustment_ms(
    source_dropped: u32,
    renderer_dropped: u32,
    resync: u32,
    fps: f64,
) -> Option<f64> {
    if !fps.is_finite() || fps <= 0.0 || renderer_dropped != 0 {
        return None;
    }
    let frame_ms = 1_000.0 / fps;
    if source_dropped > 0 && resync == 0 {
        Some(-(f64::from(source_dropped) * frame_ms))
    } else if resync > 0 && source_dropped == 0 {
        Some(f64::from(resync) * frame_ms)
    } else {
        None
    }
}

/// Mutual-exclusion state guard between MultiCorder and Instant Replay (PDF p. 172, 218).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CaptureExclusion {
    #[default]
    Idle,
    MultiCorder,
    InstantReplay,
}

impl CaptureExclusion {
    /// Attempts to enter `target` mode, failing if the opposite mode is currently active.
    pub fn try_enter(&mut self, target: Self) -> Result<(), &'static str> {
        if target == Self::Idle {
            *self = Self::Idle;
            return Ok(());
        }
        if *self == Self::Idle || *self == target {
            *self = target;
            Ok(())
        } else {
            Err("MultiCorder and InstantReplay cannot run simultaneously")
        }
    }
}
