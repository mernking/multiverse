//! Bundled Lucide icon registry.
//!
//! Icons are embedded at compile time from `crates/assets/icons` so the
//! application never needs to resolve SVG files at runtime.

use iced::widget::svg;
use std::collections::HashMap;
use std::sync::OnceLock;

/// Embed an icon SVG at compile time
macro_rules! icons {
    ($($name:literal),* $(,)?) => {
        fn load_all() -> HashMap<&'static str, svg::Handle> {
            let mut map = HashMap::new();
            $(
                map.insert(
                    $name,
                    svg::Handle::from_memory(
                        include_bytes!(concat!(
                            "../../../crates/assets/icons/",
                            $name,
                            ".svg"
                        ))
                        .as_slice()
                        .to_vec(),
                    ),
                );
            )*
            map
        }
    };
}

icons! {
    "mouse-pointer", "hand", "pen-tool", "pencil", "brush", "eraser",
    "square", "circle", "slash", "ruler", "type", "pipette",
    "zoom-in", "zoom-out", "rotate-ccw", "maximize", "save",
    "undo", "redo", "plus", "minus", "layers", "eye", "eye-off",
    "grid-3x3", "chevron-left", "chevron-right", "trash", "x", "list-plus",
    "image-plus", "folder-plus", "menu", "search", "copy", "merge",
    "ellipsis-vertical", "lock", "lock-open", "chevron-down",
    // Radial wheel levels, leaf panels and layer panel
    "palette", "sliders-horizontal", "shapes", "triangle", "undo-2", "redo-2",
    "pen-line", "drafting-compass", "highlighter", "spray-can",
    "arrow-left", "chevron-up", "grip-vertical", "layers-plus", "move", "lasso",
    "dot", "rows-3", "circle-dot", "circle-dashed", "locate-fixed", "layout-grid",
}

/// Registry cache
fn registry() -> &'static HashMap<&'static str, svg::Handle> {
    static REGISTRY: OnceLock<HashMap<&'static str, svg::Handle>> = OnceLock::new();
    REGISTRY.get_or_init(load_all)
}

/// Get the handle for a bundled icon by its Lucide name
pub fn icon(name: &str) -> svg::Handle {
    registry()
        .get(name)
        .cloned()
        .unwrap_or_else(|| svg::Handle::from_memory(Vec::new()))
}
