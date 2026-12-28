//! Deterministic CPU-lightweight compositor pipeline and frame pool contracts.
//!
//! Enforces OxideMix edge-case safeguards from the vMix User Guide:
//! - Merge border flicker suppression when source and target border/crop differ (p.98).
//! - Clean-feed per-output overlay masking across Outputs 1–4 / Fullscreen 1–2 (p.39).
//! - FTB scope: darkens Recording, External, and Fullscreen outputs, NOT operator monitor (p.23).
//! - MultiView max 2-level layer depth and cycle detection (p.93).
//! - Bounded frame pool to prevent unbounded memory growth.

use std::collections::{HashMap, HashSet};

use oxidemix_core::TransitionType;

use crate::{CompositorNode, FrameHandle, MediaError, VideoFormat};

/// Maximum supported recursive MultiView layer nesting depth (root -> layer -> sub-layer).
pub const MAX_LAYER_DEPTH: usize = 2;

/// Number of overlay slots compiled in this build (4 default, 8 with `overlay_8ch`).
#[cfg(feature = "overlay_8ch")]
pub const OVERLAY_CHANNELS: usize = 8;
#[cfg(not(feature = "overlay_8ch"))]
pub const OVERLAY_CHANNELS: usize = 4;

/// Output targets governed by Fade To Black (FTB) scope rules (vMix User Guide p.23).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputTarget {
    OperatorMonitor,
    Fullscreen1,
    Fullscreen2,
    Recording,
    External1,
    External2,
    External3,
    External4,
}

/// Fade To Black scope: darkens air/recording/external/fullscreen feeds, never operator monitor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FtbScope {
    pub active: bool,
    pub affect_recording: bool,
    pub affect_external: bool,
    pub affect_fullscreen: bool,
    pub affect_operator_monitor: bool,
}

impl Default for FtbScope {
    fn default() -> Self {
        Self {
            active: false,
            affect_recording: true,
            affect_external: true,
            affect_fullscreen: true,
            affect_operator_monitor: false,
        }
    }
}

impl FtbScope {
    /// Returns `true` if the specified output target should be faded to black.
    #[must_use]
    pub fn should_blackout(&self, target: OutputTarget) -> bool {
        if !self.active {
            return false;
        }
        match target {
            OutputTarget::OperatorMonitor => self.affect_operator_monitor,
            OutputTarget::Fullscreen1 | OutputTarget::Fullscreen2 => self.affect_fullscreen,
            OutputTarget::Recording => self.affect_recording,
            OutputTarget::External1
            | OutputTarget::External2
            | OutputTarget::External3
            | OutputTarget::External4 => self.affect_external,
        }
    }
}

/// Per-output overlay visibility bitmask enabling clean-feed recording (vMix User Guide p.39).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OutputOverlayMask(u8);

impl OutputOverlayMask {
    /// All compiled overlay channels enabled for this output.
    #[must_use]
    pub const fn all() -> Self {
        #[cfg(feature = "overlay_8ch")]
        {
            Self(0xFF)
        }
        #[cfg(not(feature = "overlay_8ch"))]
        {
            Self(0x0F)
        }
    }

    /// Clean feed with all overlay channels disabled.
    #[must_use]
    pub const fn clean_feed() -> Self {
        Self(0x00)
    }

    /// Sets visibility for a 1-based overlay channel (`1..=OVERLAY_CHANNELS`).
    pub fn set_channel(&mut self, channel: u8, visible: bool) {
        if channel == 0 || usize::from(channel) > OVERLAY_CHANNELS {
            return;
        }
        let bit = 1_u8 << (channel - 1);
        if visible {
            self.0 |= bit;
        } else {
            self.0 &= !bit;
        }
    }

    /// Returns `true` if a 1-based overlay channel is visible on this output.
    #[must_use]
    pub fn is_channel_visible(self, channel: u8) -> bool {
        if channel == 0 || usize::from(channel) > OVERLAY_CHANNELS {
            return false;
        }
        let bit = 1_u8 << (channel - 1);
        (self.0 & bit) != 0
    }

    #[must_use]
    pub const fn raw_bits(self) -> u8 {
        self.0
    }
}

/// Simplified layer border and crop descriptor for Merge flicker prevention.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LayerVisualStyle {
    pub border_width: f32,
    pub border_radius: f32,
    pub crop_x1: f32,
    pub crop_y1: f32,
    pub crop_x2: f32,
    pub crop_y2: f32,
}

impl Default for LayerVisualStyle {
    fn default() -> Self {
        Self {
            border_width: 0.0,
            border_radius: 0.0,
            crop_x1: 0.0,
            crop_y1: 0.0,
            crop_x2: 1.0,
            crop_y2: 1.0,
        }
    }
}

impl LayerVisualStyle {
    #[must_use]
    pub fn matches_for_merge(&self, other: &Self) -> bool {
        const EPS: f32 = 0.001;
        (self.border_width - other.border_width).abs() <= EPS
            && (self.border_radius - other.border_radius).abs() <= EPS
            && (self.crop_x1 - other.crop_x1).abs() <= EPS
            && (self.crop_y1 - other.crop_y1).abs() <= EPS
            && (self.crop_x2 - other.crop_x2).abs() <= EPS
            && (self.crop_y2 - other.crop_y2).abs() <= EPS
    }
}

/// Evaluates whether a layer border should be rendered during a transition.
///
/// During a `Merge` transition, borders are hidden whenever source and target
/// border thickness/radius or crop differ, avoiding flicker (vMix User Guide p.98).
#[must_use]
pub fn should_render_border_during_transition(
    transition_type: TransitionType,
    in_flight: bool,
    from_style: &LayerVisualStyle,
    to_style: &LayerVisualStyle,
) -> bool {
    if in_flight && transition_type == TransitionType::Merge {
        return from_style.matches_for_merge(to_style);
    }
    true
}

/// Evaluates the interpolated transition blend ratio clamped cleanly to `0.0..=1.0`.
#[must_use]
pub fn transition_blend_factor(transition_type: TransitionType, progress: f32) -> f32 {
    let clamped = progress.clamp(0.0, 1.0);
    if transition_type == TransitionType::Cut {
        if clamped >= 0.5 {
            1.0
        } else {
            0.0
        }
    } else {
        clamped
    }
}

/// Minimal overlay slot descriptor stored by the compositor pipeline.
#[derive(Debug, Clone, PartialEq)]
pub struct OverlaySlotState {
    pub channel: u8,
    pub input_id: Option<String>,
    pub fullscreen: bool,
    pub alpha: f32,
    pub border_width: f32,
    pub border_radius: f32,
    pub active: bool,
}

/// Bounded pool tracking allocated frame slots to prevent runaway memory usage.
#[derive(Debug, Clone)]
pub struct BoundedFramePool {
    capacity: usize,
    in_use: usize,
    peak_in_use: usize,
    dropped_allocations: u64,
}

impl BoundedFramePool {
    #[must_use]
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(1),
            in_use: 0,
            peak_in_use: 0,
            dropped_allocations: 0,
        }
    }

    pub fn acquire(&mut self) -> Result<(), MediaError> {
        if self.in_use >= self.capacity {
            self.dropped_allocations = self.dropped_allocations.saturating_add(1);
            return Err(MediaError::Io(format!(
                "frame pool exhausted (capacity {})",
                self.capacity
            )));
        }
        self.in_use += 1;
        if self.in_use > self.peak_in_use {
            self.peak_in_use = self.in_use;
        }
        Ok(())
    }

    pub fn release(&mut self) {
        self.in_use = self.in_use.saturating_sub(1);
    }

    #[must_use]
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    #[must_use]
    pub fn in_use(&self) -> usize {
        self.in_use
    }

    #[must_use]
    pub fn peak_in_use(&self) -> usize {
        self.peak_in_use
    }

    #[must_use]
    pub fn dropped_allocations(&self) -> u64 {
        self.dropped_allocations
    }
}

/// Result of checking a MultiView/layer dependency graph.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LayerGraphError {
    CycleDetected { input_id: String },
    DepthExceeded { input_id: String, depth: usize },
}

/// Checks a directed input -> child-layer map for cycles or depth > [`MAX_LAYER_DEPTH`].
pub fn validate_layer_graph(
    adjacency: &HashMap<String, Vec<String>>,
) -> Result<(), LayerGraphError> {
    for root in adjacency.keys() {
        let mut stack: Vec<(&str, usize, HashSet<&str>)> = Vec::new();
        let mut root_path = HashSet::new();
        root_path.insert(root.as_str());
        stack.push((root.as_str(), 0, root_path));

        while let Some((node, depth, path)) = stack.pop() {
            if let Some(children) = adjacency.get(node) {
                for child in children {
                    if path.contains(child.as_str()) {
                        return Err(LayerGraphError::CycleDetected {
                            input_id: child.clone(),
                        });
                    }
                    let next_depth = depth + 1;
                    if next_depth > MAX_LAYER_DEPTH {
                        return Err(LayerGraphError::DepthExceeded {
                            input_id: child.clone(),
                            depth: next_depth,
                        });
                    }
                    let mut next_path = path.clone();
                    next_path.insert(child.as_str());
                    stack.push((child.as_str(), next_depth, next_path));
                }
            }
        }
    }
    Ok(())
}

/// Summary of the most recently composited frame produced by [`CompositorPipeline`].
#[derive(Debug, Clone, PartialEq)]
pub struct CompositedOutputSummary {
    pub blend_factor: f32,
    pub borders_visible: bool,
    pub active_overlays: Vec<u8>,
    pub blacked_out: bool,
}

/// Lightweight deterministic compositor pipeline implementing [`CompositorNode`].
#[derive(Debug, Clone)]
pub struct CompositorPipeline {
    name: String,
    transition_type: TransitionType,
    progress: f32,
    in_flight: bool,
    from_style: LayerVisualStyle,
    to_style: LayerVisualStyle,
    ftb: FtbScope,
    overlays: Vec<OverlaySlotState>,
    target: OutputTarget,
    overlay_mask: OutputOverlayMask,
    frame_pool: BoundedFramePool,
    output_sequence: u64,
    last_summary: Option<CompositedOutputSummary>,
}

impl CompositorPipeline {
    #[must_use]
    pub fn new(name: impl Into<String>, pool_capacity: usize) -> Self {
        let overlays = (1..=OVERLAY_CHANNELS)
            .map(|idx| OverlaySlotState {
                channel: u8::try_from(idx).unwrap_or(1),
                input_id: None,
                fullscreen: true,
                alpha: 1.0,
                border_width: 0.0,
                border_radius: 0.0,
                active: false,
            })
            .collect();

        Self {
            name: name.into(),
            transition_type: TransitionType::Fade,
            progress: 0.0,
            in_flight: false,
            from_style: LayerVisualStyle::default(),
            to_style: LayerVisualStyle::default(),
            ftb: FtbScope::default(),
            overlays,
            target: OutputTarget::External1,
            overlay_mask: OutputOverlayMask::all(),
            frame_pool: BoundedFramePool::new(pool_capacity),
            output_sequence: 0,
            last_summary: None,
        }
    }

    pub fn set_transition(
        &mut self,
        transition_type: TransitionType,
        progress: f32,
        in_flight: bool,
    ) {
        self.transition_type = transition_type;
        self.progress = progress.clamp(0.0, 1.0);
        self.in_flight = in_flight;
    }

    pub fn set_merge_styles(&mut self, from: LayerVisualStyle, to: LayerVisualStyle) {
        self.from_style = from;
        self.to_style = to;
    }

    pub fn set_ftb(&mut self, active: bool) {
        self.ftb.active = active;
    }

    pub fn set_target_and_mask(&mut self, target: OutputTarget, mask: OutputOverlayMask) {
        self.target = target;
        self.overlay_mask = mask;
    }

    pub fn set_overlay(&mut self, slot: OverlaySlotState) -> Result<(), MediaError> {
        let Some(existing) = self.overlays.iter_mut().find(|o| o.channel == slot.channel) else {
            return Err(MediaError::FormatMismatch(format!(
                "overlay channel {} exceeds slot limit {}",
                slot.channel, OVERLAY_CHANNELS
            )));
        };
        *existing = slot;
        Ok(())
    }

    #[must_use]
    pub fn last_summary(&self) -> Option<&CompositedOutputSummary> {
        self.last_summary.as_ref()
    }

    #[must_use]
    pub fn frame_pool(&self) -> &BoundedFramePool {
        &self.frame_pool
    }

    /// Evaluates overlay channels visible on a specific output target and mask.
    #[must_use]
    pub fn visible_overlays_for(&self, target: OutputTarget, mask: OutputOverlayMask) -> Vec<u8> {
        if self.ftb.should_blackout(target) {
            return Vec::new();
        }
        self.overlays
            .iter()
            .filter(|ov| ov.active && mask.is_channel_visible(ov.channel))
            .map(|ov| ov.channel)
            .collect()
    }
}

impl CompositorNode for CompositorPipeline {
    fn name(&self) -> &str {
        &self.name
    }

    fn process(
        &mut self,
        inputs: &[FrameHandle],
        output_format: VideoFormat,
    ) -> Result<FrameHandle, MediaError> {
        self.frame_pool.acquire()?;
        let blacked_out = self.ftb.should_blackout(self.target);
        let blend_factor = transition_blend_factor(self.transition_type, self.progress);
        let borders_visible = should_render_border_during_transition(
            self.transition_type,
            self.in_flight,
            &self.from_style,
            &self.to_style,
        );
        let active_overlays = self.visible_overlays_for(self.target, self.overlay_mask);
        let pts_us = inputs
            .first()
            .map_or(self.output_sequence.saturating_mul(16_667), |f| f.pts_us);

        let frame = FrameHandle {
            source_id: if blacked_out {
                format!("{}:ftb-black", self.name)
            } else {
                self.name.clone()
            },
            sequence: self.output_sequence,
            pts_us,
            format: output_format,
        };
        self.output_sequence = self.output_sequence.saturating_add(1);
        self.last_summary = Some(CompositedOutputSummary {
            blend_factor,
            borders_visible,
            active_overlays,
            blacked_out,
        });
        self.frame_pool.release();
        Ok(frame)
    }
}
