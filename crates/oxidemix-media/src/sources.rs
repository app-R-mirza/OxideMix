//! Lightweight Tier 1 media sources with Live Pause isolation.
//!
//! Live Pause freezes the presentation feed (`next_frame`) while keeping the
//! raw capture sequence (`next_raw_frame`) advancing so MultiCorder, Replay,
//! and Video Delay consumers continue receiving live frames (vMix User Guide p.82).

use oxidemix_core::InputKind;

use crate::{FrameHandle, MediaError, MediaSource, SourceStatus, VideoFormat};

/// Shared deterministic state for lightweight generated or fallback sources.
#[derive(Debug, Clone)]
struct SourceClock {
    id: String,
    kind: InputKind,
    format: VideoFormat,
    status: SourceStatus,
    live_paused: bool,
    sequence: u64,
    frozen_frame: Option<FrameHandle>,
}

impl SourceClock {
    fn new(id: impl Into<String>, kind: InputKind, format: VideoFormat) -> Self {
        Self {
            id: id.into(),
            kind,
            format,
            status: SourceStatus::Ready,
            live_paused: false,
            sequence: 0,
            frozen_frame: None,
        }
    }

    fn frame_duration_us(&self) -> u64 {
        let num = u64::from(self.format.fps_num.max(1));
        let den = u64::from(self.format.fps_den.max(1));
        1_000_000_u64.saturating_mul(den) / num
    }

    fn advance_raw(&mut self) -> FrameHandle {
        let pts_us = self.sequence.saturating_mul(self.frame_duration_us());
        let frame = FrameHandle {
            source_id: self.id.clone(),
            sequence: self.sequence,
            pts_us,
            format: self.format,
        };
        self.sequence = self.sequence.saturating_add(1);
        frame
    }

    fn next_presentation(&mut self) -> Result<Option<FrameHandle>, MediaError> {
        if self.status == SourceStatus::Offline {
            return Err(MediaError::SourceOffline(self.id.clone()));
        }
        if self.status == SourceStatus::Paused {
            return Ok(None);
        }
        let raw = self.advance_raw();
        if self.live_paused {
            let held = self.frozen_frame.get_or_insert_with(|| raw.clone()).clone();
            return Ok(Some(held));
        }
        self.status = SourceStatus::Playing;
        self.frozen_frame = Some(raw.clone());
        Ok(Some(raw))
    }

    fn set_live_paused(&mut self, paused: bool) {
        self.live_paused = paused;
        if !paused {
            self.frozen_frame = None;
        }
    }
}

/// SMPTE color bars test generator (zero external dependencies).
#[derive(Debug, Clone)]
pub struct ColorBarSource {
    clock: SourceClock,
    include_audio_tone: bool,
}

impl ColorBarSource {
    #[must_use]
    pub fn new(id: impl Into<String>, format: VideoFormat, include_audio_tone: bool) -> Self {
        Self {
            clock: SourceClock::new(id, InputKind::ColorBlank, format),
            include_audio_tone,
        }
    }

    #[must_use]
    pub fn include_audio_tone(&self) -> bool {
        self.include_audio_tone
    }

    /// Toggles Live Pause without interrupting the raw capture sequence.
    pub fn set_live_paused(&mut self, paused: bool) {
        self.clock.set_live_paused(paused);
    }

    #[must_use]
    pub fn is_live_paused(&self) -> bool {
        self.clock.live_paused
    }

    /// Advances and returns the live raw frame even when Live Pause is active.
    pub fn next_raw_frame(&mut self) -> Result<FrameHandle, MediaError> {
        if self.clock.status == SourceStatus::Offline {
            return Err(MediaError::SourceOffline(self.clock.id.clone()));
        }
        Ok(self.clock.advance_raw())
    }
}

impl MediaSource for ColorBarSource {
    fn id(&self) -> &str {
        &self.clock.id
    }

    fn kind(&self) -> InputKind {
        self.clock.kind
    }

    fn format(&self) -> VideoFormat {
        self.clock.format
    }

    fn status(&self) -> SourceStatus {
        self.clock.status
    }

    fn next_frame(&mut self) -> Result<Option<FrameHandle>, MediaError> {
        self.clock.next_presentation()
    }

    fn set_paused(&mut self, paused: bool) -> Result<(), MediaError> {
        self.clock.status = if paused {
            SourceStatus::Paused
        } else {
            SourceStatus::Playing
        };
        Ok(())
    }
}

/// Solid RGBA color background generator for MultiView and keyer backdrops.
#[derive(Debug, Clone)]
pub struct SolidColorSource {
    clock: SourceClock,
    rgba: [u8; 4],
}

impl SolidColorSource {
    #[must_use]
    pub fn new(id: impl Into<String>, format: VideoFormat, rgba: [u8; 4]) -> Self {
        Self {
            clock: SourceClock::new(id, InputKind::ColorBlank, format),
            rgba,
        }
    }

    #[must_use]
    pub fn rgba(&self) -> [u8; 4] {
        self.rgba
    }

    pub fn set_rgba(&mut self, rgba: [u8; 4]) {
        self.rgba = rgba;
    }

    /// Toggles Live Pause without interrupting the raw sequence clock.
    pub fn set_live_paused(&mut self, paused: bool) {
        self.clock.set_live_paused(paused);
    }

    #[must_use]
    pub fn is_live_paused(&self) -> bool {
        self.clock.live_paused
    }
}

impl MediaSource for SolidColorSource {
    fn id(&self) -> &str {
        &self.clock.id
    }

    fn kind(&self) -> InputKind {
        self.clock.kind
    }

    fn format(&self) -> VideoFormat {
        self.clock.format
    }

    fn status(&self) -> SourceStatus {
        self.clock.status
    }

    fn next_frame(&mut self) -> Result<Option<FrameHandle>, MediaError> {
        self.clock.next_presentation()
    }

    fn set_paused(&mut self, paused: bool) -> Result<(), MediaError> {
        self.clock.status = if paused {
            SourceStatus::Paused
        } else {
            SourceStatus::Playing
        };
        Ok(())
    }
}

/// Lightweight black frame source used for safe blank slots and FTB fallback.
#[derive(Debug, Clone)]
pub struct BlankSource {
    inner: SolidColorSource,
}

impl BlankSource {
    #[must_use]
    pub fn new(id: impl Into<String>, format: VideoFormat) -> Self {
        Self {
            inner: SolidColorSource::new(id, format, [0, 0, 0, 255]),
        }
    }
}

impl MediaSource for BlankSource {
    fn id(&self) -> &str {
        self.inner.id()
    }

    fn kind(&self) -> InputKind {
        self.inner.kind()
    }

    fn format(&self) -> VideoFormat {
        self.inner.format()
    }

    fn status(&self) -> SourceStatus {
        self.inner.status()
    }

    fn next_frame(&mut self) -> Result<Option<FrameHandle>, MediaError> {
        self.inner.next_frame()
    }

    fn set_paused(&mut self, paused: bool) -> Result<(), MediaError> {
        self.inner.set_paused(paused)
    }
}

/// Fallback source substituted when an external asset, camera, or FFmpeg decoder is unavailable.
#[derive(Debug, Clone)]
pub struct FallbackSource {
    clock: SourceClock,
    reason: String,
    offline: bool,
}

impl FallbackSource {
    #[must_use]
    pub fn new(
        id: impl Into<String>,
        kind: InputKind,
        format: VideoFormat,
        reason: impl Into<String>,
    ) -> Self {
        Self {
            clock: SourceClock::new(id, kind, format),
            reason: reason.into(),
            offline: false,
        }
    }

    #[must_use]
    pub fn reason(&self) -> &str {
        &self.reason
    }

    pub fn set_offline(&mut self, offline: bool) {
        self.offline = offline;
        self.clock.status = if offline {
            SourceStatus::Offline
        } else {
            SourceStatus::Ready
        };
    }

    /// Toggles Live Pause on the presentation output while keeping raw capture sequence alive.
    pub fn set_live_paused(&mut self, paused: bool) {
        self.clock.set_live_paused(paused);
    }

    #[must_use]
    pub fn is_live_paused(&self) -> bool {
        self.clock.live_paused
    }

    /// Reads the next raw capture frame even while presentation output is live-paused.
    pub fn next_raw_frame(&mut self) -> Result<FrameHandle, MediaError> {
        if self.offline {
            return Err(MediaError::SourceOffline(self.clock.id.clone()));
        }
        Ok(self.clock.advance_raw())
    }
}

impl MediaSource for FallbackSource {
    fn id(&self) -> &str {
        &self.clock.id
    }

    fn kind(&self) -> InputKind {
        self.clock.kind
    }

    fn format(&self) -> VideoFormat {
        self.clock.format
    }

    fn status(&self) -> SourceStatus {
        self.clock.status
    }

    fn next_frame(&mut self) -> Result<Option<FrameHandle>, MediaError> {
        self.clock.next_presentation()
    }

    fn set_paused(&mut self, paused: bool) -> Result<(), MediaError> {
        if self.offline {
            return Err(MediaError::SourceOffline(self.clock.id.clone()));
        }
        self.clock.status = if paused {
            SourceStatus::Paused
        } else {
            SourceStatus::Playing
        };
        Ok(())
    }
}
