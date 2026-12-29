//! Media pipeline trait abstractions and lightweight Tier 1 implementation for OxideMix.
//!
//! Tier 1 builds stay zero-dependency (beyond `oxidemix-core`) with deterministic fallback
//! sources, Live Pause isolation, FTB scoping, clean-feed overlay masks, and bounded frame
//! pooling. Optional FFmpeg, `wgpu`, SRT, RTMP, and NDI backends remain strictly gated behind
//! feature flags.

use std::fmt;

use oxidemix_core::InputKind;

pub mod compositor;
pub mod recording;
pub mod sources;
pub mod tier2;

pub use compositor::{
    should_render_border_during_transition, transition_blend_factor, validate_layer_graph,
    BoundedFramePool, CompositedOutputSummary, CompositorPipeline, FtbScope, LayerGraphError,
    LayerVisualStyle, OutputOverlayMask, OutputTarget, OverlaySlotState, MAX_LAYER_DEPTH,
    OVERLAY_CHANNELS,
};
pub use recording::{
    default_field_order, validate_recording_config, CaptureMode, CaptureModeGuard, FieldOrder,
    RecordingConfig, RecordingFormat, RecordingValidation,
};
pub use sources::{BlankSource, ColorBarSource, FallbackSource, SolidColorSource};
pub use tier2::{
    capabilities, probe_ffmpeg_decoder, probe_ndi_output, probe_rtmp_output, probe_srt_transport,
    probe_wgpu_compositor, sync_compositor_from_state, validate_rtmp_config, validate_srt_config,
    FfmpegDecoderConfig, MediaCapabilities, NdiAlphaMode, NdiOutputConfig, RtmpDestination,
    RtmpStreamConfig, SrtAlphaMode, SrtConfig, SrtMode, StreamingAdapter,
};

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

/// In-memory counting sink useful for deterministic pipeline tests and headless operation.
#[derive(Debug, Clone)]
pub struct MemoryFrameSink {
    name: String,
    pushed: u64,
    flushed: u64,
    last_frame: Option<FrameHandle>,
}

impl MemoryFrameSink {
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            pushed: 0,
            flushed: 0,
            last_frame: None,
        }
    }

    #[must_use]
    pub fn pushed(&self) -> u64 {
        self.pushed
    }

    #[must_use]
    pub fn flushed(&self) -> u64 {
        self.flushed
    }

    #[must_use]
    pub fn last_frame(&self) -> Option<&FrameHandle> {
        self.last_frame.as_ref()
    }
}

impl FrameSink for MemoryFrameSink {
    fn name(&self) -> &str {
        &self.name
    }

    fn push_frame(&mut self, frame: &FrameHandle) -> Result<(), MediaError> {
        self.last_frame = Some(frame.clone());
        self.pushed = self.pushed.saturating_add(1);
        Ok(())
    }

    fn flush(&mut self) -> Result<(), MediaError> {
        self.flushed = self.flushed.saturating_add(1);
        Ok(())
    }
}

/// Minimal stub source preserved for Phase 2 compatibility and headless validation.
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
    use std::collections::HashMap;

    use oxidemix_core::TransitionType;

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

    #[test]
    fn live_pause_freezes_presentation_but_advances_raw_tap() {
        let mut bars = ColorBarSource::new("bars", VideoFormat::default(), true);
        let first = bars.next_frame();
        assert!(matches!(first, Ok(Some(FrameHandle { sequence: 0, .. }))));

        bars.set_live_paused(true);
        assert!(bars.is_live_paused());
        let held = bars.next_frame();
        assert!(matches!(held, Ok(Some(FrameHandle { sequence: 0, .. }))));

        let raw = bars.next_raw_frame();
        assert!(matches!(raw, Ok(FrameHandle { sequence: 2, .. })));

        bars.set_live_paused(false);
        let resumed = bars.next_frame();
        assert!(matches!(resumed, Ok(Some(FrameHandle { sequence: 3, .. }))));
    }

    #[test]
    fn ftb_blacks_air_outputs_not_operator_monitor() {
        let ftb = FtbScope {
            active: true,
            ..FtbScope::default()
        };
        assert!(!ftb.should_blackout(OutputTarget::OperatorMonitor));
        assert!(ftb.should_blackout(OutputTarget::Recording));
        assert!(ftb.should_blackout(OutputTarget::External1));
        assert!(ftb.should_blackout(OutputTarget::Fullscreen1));
    }

    #[test]
    fn merge_border_is_hidden_only_when_styles_differ() {
        let a = LayerVisualStyle {
            border_width: 2.0,
            ..LayerVisualStyle::default()
        };
        let b = LayerVisualStyle {
            border_width: 4.0,
            ..LayerVisualStyle::default()
        };
        assert!(!should_render_border_during_transition(
            TransitionType::Merge,
            true,
            &a,
            &b
        ));
        assert!(should_render_border_during_transition(
            TransitionType::Merge,
            true,
            &a,
            &a
        ));
        assert!(should_render_border_during_transition(
            TransitionType::Fade,
            true,
            &a,
            &b
        ));
    }

    #[test]
    fn compositor_respects_clean_feed_mask_and_pool() {
        let mut comp = CompositorPipeline::new("main", 2);
        let ov_ok = comp.set_overlay(OverlaySlotState {
            channel: 1,
            input_id: Some("title-1".to_owned()),
            fullscreen: true,
            alpha: 1.0,
            border_width: 0.0,
            border_radius: 0.0,
            active: true,
        });
        assert!(ov_ok.is_ok());

        let mut sink = MemoryFrameSink::new("rec-clean");
        comp.set_target_and_mask(OutputTarget::Recording, OutputOverlayMask::clean_feed());
        let out = comp.process(&[], VideoFormat::default());
        assert!(out.is_ok());
        if let Ok(frame) = out {
            assert!(sink.push_frame(&frame).is_ok());
        }
        assert_eq!(sink.pushed(), 1);
        assert!(sink.flush().is_ok());
        assert_eq!(sink.flushed(), 1);
        assert_eq!(comp.frame_pool().in_use(), 0);
        assert_eq!(
            comp.last_summary().map(|s| s.active_overlays.len()),
            Some(0)
        );

        let mut mask_only_1 = OutputOverlayMask::clean_feed();
        mask_only_1.set_channel(1, true);
        assert_eq!(
            comp.visible_overlays_for(OutputTarget::External1, mask_only_1),
            vec![1]
        );
    }

    #[test]
    fn layer_graph_rejects_cycles_and_depth_over_two() {
        let mut valid: HashMap<String, Vec<String>> = HashMap::new();
        valid.insert("root".to_owned(), vec!["mid".to_owned()]);
        valid.insert("mid".to_owned(), vec!["leaf".to_owned()]);
        assert!(validate_layer_graph(&valid).is_ok());

        let mut too_deep = valid.clone();
        too_deep.insert("leaf".to_owned(), vec!["too-deep".to_owned()]);
        assert!(matches!(
            validate_layer_graph(&too_deep),
            Err(LayerGraphError::DepthExceeded { .. })
        ));

        let mut cyclic = HashMap::new();
        cyclic.insert("a".to_owned(), vec!["b".to_owned()]);
        cyclic.insert("b".to_owned(), vec!["a".to_owned()]);
        assert!(matches!(
            validate_layer_graph(&cyclic),
            Err(LayerGraphError::CycleDetected { .. })
        ));
    }

    #[test]
    fn recording_rules_and_capture_exclusion() {
        let mp4_cfg = RecordingConfig {
            format: RecordingFormat::Mp4,
            height: 1080,
            interlaced: false,
            requested_audio_channels: 6,
        };
        let v = validate_recording_config(&mp4_cfg);
        assert!(!v.fault_tolerant);
        assert_eq!(v.effective_audio_channels, 2);
        assert_eq!(v.warnings.len(), 2);

        let ntsc_cfg = RecordingConfig {
            format: RecordingFormat::Ts,
            height: 480,
            interlaced: true,
            requested_audio_channels: 2,
        };
        let v_ntsc = validate_recording_config(&ntsc_cfg);
        assert!(v_ntsc.fault_tolerant);
        assert_eq!(v_ntsc.field_order, FieldOrder::LowerFieldFirst);
        assert_eq!(default_field_order(1080, true), FieldOrder::UpperFieldFirst);

        let mut guard = CaptureModeGuard::default();
        assert!(guard.try_activate(CaptureMode::MultiCorder).is_ok());
        assert!(guard.try_activate(CaptureMode::InstantReplay).is_err());
        guard.stop();
        assert!(guard.try_activate(CaptureMode::InstantReplay).is_ok());
    }

    #[test]
    fn bounded_frame_pool_reports_exhaustion() {
        let mut pool = BoundedFramePool::new(1);
        assert!(pool.acquire().is_ok());
        assert!(pool.acquire().is_err());
        assert_eq!(pool.dropped_allocations(), 1);
        pool.release();
        assert!(pool.acquire().is_ok());
    }

    #[test]
    fn fallback_source_handles_offline_state() {
        let mut src = FallbackSource::new(
            "cam-fb",
            InputKind::Camera,
            VideoFormat::default(),
            "missing",
        );
        src.set_offline(true);
        assert_eq!(src.status(), SourceStatus::Offline);
        assert!(matches!(
            src.next_frame(),
            Err(MediaError::SourceOffline(_))
        ));
        src.set_offline(false);
        assert!(matches!(src.next_frame(), Ok(Some(_))));
    }

    #[test]
    fn srt_config_validation_enforces_transport_rules() {
        let valid = SrtConfig {
            mode: SrtMode::Caller,
            host: "127.0.0.1".to_owned(),
            port: 9000,
            latency_ms: 120,
            key_length: 32,
            passphrase: "studio-secret-passphrase".to_owned(),
            stream_id: "live-main".to_owned(),
            alpha_mode: SrtAlphaMode::None,
            hardware_decode: false,
        };
        assert!(validate_srt_config(&valid).is_ok());

        let mut no_host = valid.clone();
        no_host.host = "   ".to_owned();
        assert!(validate_srt_config(&no_host).is_err());

        let mut short_pass = valid.clone();
        short_pass.passphrase = "short".to_owned();
        assert!(validate_srt_config(&short_pass).is_err());

        let mut bad_key = valid.clone();
        bad_key.key_length = 20;
        assert!(validate_srt_config(&bad_key).is_err());

        let mut missing_pass = valid;
        missing_pass.passphrase.clear();
        assert!(validate_srt_config(&missing_pass).is_err());
    }

    #[test]
    fn rtmp_config_validation_enforces_caps_and_schemes() {
        let dest = |url: &str, enabled: bool| RtmpDestination {
            url: url.to_owned(),
            stream_key: "key-123".to_owned(),
            enabled,
        };
        let valid = RtmpStreamConfig {
            destinations: vec![
                dest("rtmps://a.example/live", true),
                dest("rtmp://b.example/live", true),
                dest("rtmp://c.example/live", true),
                dest("rtmp://d.example/live", false),
            ],
            video_bitrate_kbps: 4500,
            audio_bitrate_kbps: 128,
            keyframe_interval_sec: 2,
        };
        assert!(validate_rtmp_config(&valid).is_ok());

        let mut four_active = valid.clone();
        four_active.destinations[3].enabled = true;
        assert!(validate_rtmp_config(&four_active).is_err());

        let mut bad_scheme = valid.clone();
        bad_scheme.destinations[0].url = "http://invalid.example".to_owned();
        assert!(validate_rtmp_config(&bad_scheme).is_err());

        let mut six_total = valid;
        six_total.destinations.push(dest("rtmp://e.example", false));
        six_total.destinations.push(dest("rtmp://f.example", false));
        assert!(validate_rtmp_config(&six_total).is_err());
    }

    #[test]
    fn sync_compositor_applies_switcher_state_and_ftb() {
        let mut state = oxidemix_core::SwitcherState::default_minimal();
        state.active_transition.progress = 0.5;
        state.active_transition.in_flight = true;
        state.overlays[0].active = true;
        state.overlays[0].input_id = Some("inp-3".to_owned());

        let mut pipeline = CompositorPipeline::new("main", 4);
        pipeline.set_target_and_mask(OutputTarget::External1, OutputOverlayMask::all());
        assert!(sync_compositor_from_state(&mut pipeline, &state, false).is_ok());
        assert_eq!(
            pipeline.visible_overlays_for(OutputTarget::External1, OutputOverlayMask::all()),
            vec![1]
        );

        assert!(sync_compositor_from_state(&mut pipeline, &state, true).is_ok());
        assert!(pipeline
            .visible_overlays_for(OutputTarget::External1, OutputOverlayMask::all())
            .is_empty());
    }
}
