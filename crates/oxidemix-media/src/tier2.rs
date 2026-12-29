//! Feature-gated Tier 2 and Tier 3 media adapters.
//!
//! These modules keep optional external SDKs (FFmpeg, wgpu shaders, SRT, RTMP, NDI)
//! out of the default minimal OxideMix build while verifying feature flags compile cleanly.

use oxidemix_core::{OverlayMode, SwitcherState};

use crate::{CompositorPipeline, MediaError, OverlaySlotState};

/// Capability report reflecting compiled feature flags in `oxidemix-media`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MediaCapabilities {
    pub ffmpeg: bool,
    pub wgpu_compositor: bool,
    pub stinger_gpu: bool,
    pub color_fx: bool,
    pub scopes: bool,
    pub dual_recorder: bool,
    pub overlay_8ch: bool,
    pub srt_transport: bool,
    pub streaming_rtmp: bool,
    pub ndi_output: bool,
}

/// Returns compile-time feature availability for diagnostics and runtime fallback decisions.
#[must_use]
pub const fn capabilities() -> MediaCapabilities {
    MediaCapabilities {
        ffmpeg: cfg!(feature = "ffmpeg"),
        wgpu_compositor: cfg!(feature = "wgpu_compositor"),
        stinger_gpu: cfg!(feature = "stinger_gpu"),
        color_fx: cfg!(feature = "color_fx"),
        scopes: cfg!(feature = "scopes"),
        dual_recorder: cfg!(feature = "dual_recorder"),
        overlay_8ch: cfg!(feature = "overlay_8ch"),
        srt_transport: cfg!(feature = "srt_transport"),
        streaming_rtmp: cfg!(feature = "streaming_rtmp"),
        ndi_output: cfg!(feature = "ndi_output"),
    }
}

/// Placeholder adapter invoked when probing an FFmpeg decoder backend.
pub fn probe_ffmpeg_decoder(source_uri: &str) -> Result<(), MediaError> {
    #[cfg(feature = "ffmpeg")]
    {
        let _ = source_uri;
        Err(MediaError::NotImplemented(
            "ffmpeg dynamic libav adapter deferred until Phase 4 SDK linking",
        ))
    }
    #[cfg(not(feature = "ffmpeg"))]
    {
        let _ = source_uri;
        Err(MediaError::NotImplemented("ffmpeg"))
    }
}

/// Placeholder adapter invoked when probing the hardware `wgpu` compositor pipeline.
pub fn probe_wgpu_compositor() -> Result<(), MediaError> {
    #[cfg(feature = "wgpu_compositor")]
    {
        Err(MediaError::NotImplemented(
            "wgpu shader compositor backend deferred until Phase 4 GPU pipeline",
        ))
    }
    #[cfg(not(feature = "wgpu_compositor"))]
    {
        Err(MediaError::NotImplemented("wgpu_compositor"))
    }
}

/// Placeholder adapter invoked when probing SRT Caller/Listener/Rendezvous transport.
pub fn probe_srt_transport() -> Result<(), MediaError> {
    #[cfg(feature = "srt_transport")]
    {
        Err(MediaError::NotImplemented(
            "srt_transport libsrt backend deferred until Phase 4",
        ))
    }
    #[cfg(not(feature = "srt_transport"))]
    {
        Err(MediaError::NotImplemented("srt_transport"))
    }
}

/// Placeholder adapter invoked when probing RTMP streaming output.
pub fn probe_rtmp_output() -> Result<(), MediaError> {
    #[cfg(feature = "streaming_rtmp")]
    {
        Err(MediaError::NotImplemented(
            "streaming_rtmp encoder backend deferred until Phase 4",
        ))
    }
    #[cfg(not(feature = "streaming_rtmp"))]
    {
        Err(MediaError::NotImplemented("streaming_rtmp"))
    }
}

/// Placeholder adapter invoked when probing NDI output.
pub fn probe_ndi_output() -> Result<(), MediaError> {
    #[cfg(feature = "ndi_output")]
    {
        Err(MediaError::NotImplemented(
            "ndi_output runtime loader deferred until Phase 4",
        ))
    }
    #[cfg(not(feature = "ndi_output"))]
    {
        Err(MediaError::NotImplemented("ndi_output"))
    }
}

/// Configuration for optional minimal FFmpeg media decoding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FfmpegDecoderConfig {
    pub uri: String,
    pub hardware_decode: bool,
    pub audio_channels: u16,
    pub buffer_ms: u32,
}

/// Connection role for SRT transport (PDF p. 68, 194).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SrtMode {
    Caller,
    Listener,
    Rendezvous,
}

/// SRT alpha channel policy; SRT codecs do not support alpha (PDF p. 196).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SrtAlphaMode {
    None,
}

/// Configuration for SRT transport streams (PDF p. 68–69, 193–196).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SrtConfig {
    pub mode: SrtMode,
    pub host: String,
    pub port: u16,
    pub latency_ms: u32,
    pub key_length: u8,
    pub passphrase: String,
    pub stream_id: String,
    pub alpha_mode: SrtAlphaMode,
    pub hardware_decode: bool,
}

/// Validates an [`SrtConfig`] against protocol and vMix User Guide constraints.
pub fn validate_srt_config(cfg: &SrtConfig) -> Result<(), MediaError> {
    if matches!(cfg.mode, SrtMode::Caller | SrtMode::Rendezvous) && cfg.host.trim().is_empty() {
        return Err(MediaError::FormatMismatch(
            "SRT Caller and Rendezvous modes require a hostname".to_owned(),
        ));
    }
    if cfg.port == 0 {
        return Err(MediaError::FormatMismatch(
            "SRT port must be greater than 0".to_owned(),
        ));
    }
    if cfg.latency_ms < 20 {
        return Err(MediaError::FormatMismatch(
            "SRT latency must be at least 20 ms".to_owned(),
        ));
    }
    if !matches!(cfg.key_length, 0 | 16 | 24 | 32) {
        return Err(MediaError::FormatMismatch(
            "SRT key length must be 0, 16, 24, or 32 bytes".to_owned(),
        ));
    }
    if !cfg.passphrase.is_empty() && !(10..=79).contains(&cfg.passphrase.len()) {
        return Err(MediaError::FormatMismatch(
            "SRT passphrase length must be 10..=79 characters".to_owned(),
        ));
    }
    if cfg.key_length > 0 && cfg.passphrase.is_empty() {
        return Err(MediaError::FormatMismatch(
            "SRT encryption key length requires a non-empty passphrase".to_owned(),
        ));
    }
    if cfg.alpha_mode != SrtAlphaMode::None {
        return Err(MediaError::FormatMismatch(
            "SRT transport does not support alpha channels".to_owned(),
        ));
    }
    Ok(())
}

/// Single RTMP/RTMPS publishing destination entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RtmpDestination {
    pub url: String,
    pub stream_key: String,
    pub enabled: bool,
}

/// Multi-destination RTMP streaming configuration (max 5 total, 3 active; PDF p. 132, 138–139).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RtmpStreamConfig {
    pub destinations: Vec<RtmpDestination>,
    pub video_bitrate_kbps: u32,
    pub audio_bitrate_kbps: u32,
    pub keyframe_interval_sec: u8,
}

/// Validates an [`RtmpStreamConfig`] for destination caps, schemes, and bitrate ranges.
pub fn validate_rtmp_config(cfg: &RtmpStreamConfig) -> Result<(), MediaError> {
    if cfg.destinations.len() > 5 {
        return Err(MediaError::FormatMismatch(
            "RTMP configuration supports at most 5 destinations".to_owned(),
        ));
    }
    let enabled_count = cfg.destinations.iter().filter(|d| d.enabled).count();
    if enabled_count > 3 {
        return Err(MediaError::FormatMismatch(
            "RTMP streaming supports at most 3 active destinations simultaneously".to_owned(),
        ));
    }
    for dest in cfg.destinations.iter().filter(|d| d.enabled) {
        let url = dest.url.trim().to_ascii_lowercase();
        if !url.starts_with("rtmp://") && !url.starts_with("rtmps://") {
            return Err(MediaError::FormatMismatch(
                "RTMP destination URL must start with rtmp:// or rtmps://".to_owned(),
            ));
        }
        if dest.stream_key.trim().is_empty() {
            return Err(MediaError::FormatMismatch(
                "enabled RTMP destination requires a non-empty stream key".to_owned(),
            ));
        }
    }
    if !(200..=50_000).contains(&cfg.video_bitrate_kbps) {
        return Err(MediaError::FormatMismatch(
            "RTMP video bitrate must be within 200..=50000 kbps".to_owned(),
        ));
    }
    if !(64..=512).contains(&cfg.audio_bitrate_kbps) {
        return Err(MediaError::FormatMismatch(
            "RTMP audio bitrate must be within 64..=512 kbps".to_owned(),
        ));
    }
    if !(1..=10).contains(&cfg.keyframe_interval_sec) {
        return Err(MediaError::FormatMismatch(
            "RTMP keyframe interval must be within 1..=10 seconds".to_owned(),
        ));
    }
    Ok(())
}

/// Alpha channel encoding mode for NDI output (PDF p. 192).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NdiAlphaMode {
    None,
    Straight,
    Premultiplied,
}

/// Configuration for optional NDI network output (PDF p. 191–192).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NdiOutputConfig {
    pub source_name: String,
    pub alpha_mode: NdiAlphaMode,
    pub audio_boost_20db: bool,
}

/// Runtime lifecycle trait for Tier-2 streaming and output adapters.
pub trait StreamingAdapter: std::fmt::Debug + Send {
    fn name(&self) -> &str;
    fn start(&mut self) -> Result<(), MediaError>;
    fn stop(&mut self) -> Result<(), MediaError>;
    fn is_running(&self) -> bool;
}

/// Synchronizes a [`CompositorPipeline`] with a frozen v1.0.0 [`SwitcherState`] snapshot.
pub fn sync_compositor_from_state(
    pipeline: &mut CompositorPipeline,
    state: &SwitcherState,
    ftb_active: bool,
) -> Result<(), MediaError> {
    pipeline.set_transition(
        state.active_transition.transition_type,
        state.active_transition.progress as f32,
        state.active_transition.in_flight,
    );
    pipeline.set_ftb(ftb_active);
    for ov in &state.overlays {
        pipeline.set_overlay(OverlaySlotState {
            channel: ov.channel,
            input_id: ov.input_id.clone(),
            fullscreen: ov.mode == OverlayMode::Fullscreen,
            alpha: ov.alpha as f32,
            border_width: ov.border.width as f32,
            border_radius: ov.border.radius as f32,
            active: ov.active,
        })?;
    }
    Ok(())
}
