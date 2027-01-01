//! One icon set for the desktop UI: Material Rounded glyphs authored as
//! polylines on a 24 x 24 grid, uploaded once into the UI glyph atlas and drawn
//! as mode-0 textured quads. The same shapes back the Material Rounded vectors
//! used on Android.

mod icons_data;

/// The icon set (mirrors the Material Rounded glyphs used on Android).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Play,
    Tune,
    Refresh,
    Plus,
    Minus,
    Undo,
    Quit,
    Check,
    /// Wheel mode: the fading "vinette" pointer (a soft downward dart).
    PointerFade,
    /// Wheel mode: the solid cone pointer.
    PointerCone,
    /// Wheel option editor: delete row.
    Delete,
    /// Wheel / numbers mode switch: a tiny wheel.
    Wheel,
    /// Numbers mode switch: a tiny grid.
    Grid,
}

/// Rasterise an icon into a 24 x 24 coverage bitmap (row-major).
pub fn icon_bitmap(icon: Icon, stroke: f32) -> [f32; 24 * 24] {
    icons_data::icon_bitmap(icon, stroke)
}

/// Every icon in the set, in a fixed order.
pub const ALL_ICONS: [Icon; 13] = [
    Icon::Play,
    Icon::Tune,
    Icon::Refresh,
    Icon::Plus,
    Icon::Minus,
    Icon::Undo,
    Icon::Quit,
    Icon::Check,
    Icon::PointerFade,
    Icon::PointerCone,
    Icon::Delete,
    Icon::Wheel,
    Icon::Grid,
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_has_visible_ink_in_its_viewport() {
        for icon in ALL_ICONS {
            let bm = icon_bitmap(icon, 2.0);
            let ink: f32 = bm.iter().sum();
            assert!(ink > 12.0, "{icon:?} bitmap has too little ink: {ink}");
            assert!(bm.iter().all(|v| (0.0..=1.0).contains(v)));
        }
    }
}
