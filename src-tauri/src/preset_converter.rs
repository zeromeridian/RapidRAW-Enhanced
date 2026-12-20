use uuid::Uuid;

use crate::file_management::Preset;

/// The Lightroom preset `xmp_content` as a ThisIsRAW preset. The translation is the one Import
/// Lightroom Edits uses (`lightroom_xmp`), so a preset and an imported edit with the same
/// settings render alike (Plan item 161).
pub fn convert_xmp_to_preset(xmp_content: &str) -> Result<Preset, String> {
    let (name, adjustments) = crate::lightroom_xmp::preset_adjustments(xmp_content)?;
    Ok(Preset {
        id: Uuid::new_v4().to_string(),
        name: name.unwrap_or_else(|| "Imported Preset".to_string()),
        adjustments,
        include_masks: Some(false),
        include_crop_transform: Some(false),
        preset_type: Some("style".to_string()),
    })
}
