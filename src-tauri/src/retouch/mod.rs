//! Filling a painted area with new content: the fast fill (LaMa) and AI Object Removal
//! (OSOR-SDXL), after upstream's `retouch/` (`RETOUCH_PLAN.md`), and live Clone and Heal.
//! `inpainting.rs` holds the commands.

pub mod area;
pub mod cleanup;
pub mod lama;
mod membrane;
mod noise;
pub mod object_removal;
pub mod removal_models;
pub mod source_search;

use image::{GrayImage, RgbaImage};

/// New content for part of a photo.
pub struct GeneratedPatch {
    pub patch: RgbaImage,
    /// Where `patch` lies in the photo.
    pub offset: (u32, u32),
    /// How much of the patch shows, at the photo's size.
    pub blend_mask: GrayImage,
}
