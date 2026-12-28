//! Feature-gated Tier 2 and Tier 3 media adapters.
//!
//! These modules keep optional external SDKs (FFmpeg, wgpu shaders, SRT, RTMP, NDI)
//! out of the default minimal OxideMix build while verifying feature flags compile cleanly.

use crate::MediaError;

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
