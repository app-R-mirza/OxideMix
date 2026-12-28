//! Media pipeline trait abstractions for OxideMix.
//!
//! Phase 2 defines pure, dependency-free contracts so `oxidemix-core` and
//! `oxidemix-ui` remain decoupled from FFmpeg, `wgpu` shaders, NDI, or SRT
//! implementations scheduled behind feature flags in Phases 3–4.

use std::fmt;

use oxidemix_core::InputKind;

/// Pixel format descriptor for decoded or composited video frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PixelFormat {
    Rgba8,
    Nv12,
    Uyvy422,
}

/// Video timing and geometry format negotiated by a source or sink.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VideoFormat {
    pub width: u32,
    pub height: u32,
    pub fps_num: u32,
    pub fps_den: u32,
    pub interlaced: bool,
    pub pixel_format: PixelFormat,
}

impl Default for VideoFormat {
    fn default() -> Self {
        Self {
            width: 1920,
            height: 1080,
            fps_num: 60,
            fps_den: 1,
            interlaced: false,
            pixel_format: PixelFormat::Rgba8,
        }
    }
}

/// Runtime lifecycle state of a [`MediaSource`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceStatus {
    Idle,
    Ready,
    Playing,
    Paused,
    Offline,
}

/// Lightweight handle referencing a video frame without copying pixel buffers across traits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrameHandle {
    pub source_id: String,
    pub sequence: u64,
    pub pts_us: u64,
    pub format: VideoFormat,
}

/// Structured error returned by media sources, compositor nodes, and output sinks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MediaError {
    NotImplemented(&'static str),
    SourceOffline(String),
    FormatMismatch(String),
    Io(String),
}

impl fmt::Display for MediaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotImplemented(feature) => write!(f, "media feature not enabled: {feature}"),
            Self::SourceOffline(id) => write!(f, "media source offline: {id}"),
            Self::FormatMismatch(msg) => write!(f, "video format mismatch: {msg}"),
            Self::Io(msg) => write!(f, "media I/O error: {msg}"),
        }
    }
}

impl std::error::Error for MediaError {}

/// Contract implemented by every input decoder or capture device (FFmpeg, camera, NDI, SRT, blank).
pub trait MediaSource: fmt::Debug + Send {
    fn id(&self) -> &str;
    fn kind(&self) -> InputKind;
    fn format(&self) -> VideoFormat;
    fn status(&self) -> SourceStatus;
    fn next_frame(&mut self) -> Result<Option<FrameHandle>, MediaError>;
    fn set_paused(&mut self, paused: bool) -> Result<(), MediaError>;
}

/// Contract implemented by GPU/CPU compositor stages (keyer, color adjust, MultiView, transition).
pub trait CompositorNode: fmt::Debug + Send {
    fn name(&self) -> &str;
    fn process(
        &mut self,
        inputs: &[FrameHandle],
        output_format: VideoFormat,
    ) -> Result<FrameHandle, MediaError>;
}

/// Contract implemented by display, recording, RTMP/SRT streaming, and external/NDI outputs.
pub trait FrameSink: fmt::Debug + Send {
    fn name(&self) -> &str;
    fn push_frame(&mut self, frame: &FrameHandle) -> Result<(), MediaError>;
    fn flush(&mut self) -> Result<(), MediaError>;
}

/// Minimal stub source used in Phase 2 tests and headless validation.
#[derive(Debug, Clone)]
pub struct StubMediaSource {
    id: String,
    kind: InputKind,
    format: VideoFormat,
    status: SourceStatus,
    sequence: u64,
}

impl StubMediaSource {
    #[must_use]
    pub fn new(id: impl Into<String>, kind: InputKind, format: VideoFormat) -> Self {
        Self {
            id: id.into(),
            kind,
            format,
            status: SourceStatus::Ready,
            sequence: 0,
        }
    }
}

impl MediaSource for StubMediaSource {
    fn id(&self) -> &str {
        &self.id
    }

    fn kind(&self) -> InputKind {
        self.kind
    }

    fn format(&self) -> VideoFormat {
        self.format
    }

    fn status(&self) -> SourceStatus {
        self.status
    }

    fn next_frame(&mut self) -> Result<Option<FrameHandle>, MediaError> {
        if self.status == SourceStatus::Paused {
            return Ok(None);
        }
        self.status = SourceStatus::Playing;
        let frame = FrameHandle {
            source_id: self.id.clone(),
            sequence: self.sequence,
            pts_us: self.sequence.saturating_mul(16_667),
            format: self.format,
        };
        self.sequence = self.sequence.saturating_add(1);
        Ok(Some(frame))
    }

    fn set_paused(&mut self, paused: bool) -> Result<(), MediaError> {
        self.status = if paused {
            SourceStatus::Paused
        } else {
            SourceStatus::Playing
        };
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stub_source_emits_monotonic_frames_and_pauses() {
        let mut src = StubMediaSource::new("cam-1", InputKind::Camera, VideoFormat::default());
        assert_eq!(src.status(), SourceStatus::Ready);

        let f0 = src.next_frame();
        assert!(matches!(f0, Ok(Some(FrameHandle { sequence: 0, .. }))));

        assert!(src.set_paused(true).is_ok());
        assert!(matches!(src.next_frame(), Ok(None)));
    }
}
