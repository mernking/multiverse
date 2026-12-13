//! Nested radial tool wheel (MorningDAW-style right-click wheel).
//!
//! - Root level has eight category slots. All top-bar commands live here
//!   now — there is no separate toolbar.
//! - A category with sub-options *flips* the wheel into a submenu level
//!   (hub shows the level name and "Back to Multiverse").
//! - A category without sub-options (Colour, Brush) *spreads* a leaf
//!   panel beside the wheel instead of flipping.
//! - Submenu slots end with a Back slot returning to root; deeper
//!   nesting would flip again the same way.
//!
//! Slot tables live here so the view (rendering) and the update logic
//! (hover → leaf panel) can never disagree about what a slot is.

use creative_canvas::{ShapeTool, Tool};
use creative_domain::LayerId;

use crate::message::{Message, WheelLeaf, WheelLevel};

/// What a wheel slot does when clicked.
#[derive(Debug, Clone)]
pub enum SlotAction {
    /// Switch the active tool (closes the wheel)
    Tool(Tool),
    /// Flip the wheel into a submenu level
    Navigate(WheelLevel),
    /// Spread a leaf panel beside the wheel
    Leaf(WheelLeaf),
    /// Activate a named brush preset (closes the wheel)
    Preset(&'static str),
    /// A plain application message; `None` = needs a selected layer
    Msg(Option<Message>),
}

/// One wheel slot: icon, label, action.
#[derive(Debug, Clone)]
pub struct Slot {
    pub icon: &'static str,
    pub label: &'static str,
    pub action: SlotAction,
}

fn back_slot() -> Slot {
    Slot {
        icon: "arrow-left",
        label: "Back",
        action: SlotAction::Navigate(WheelLevel::Root),
    }
}

/// The slots for a wheel level. `active_layer` enables the layer actions;
/// `brush_size` backs the Edit level's brush +/- slots.
pub fn slots(level: WheelLevel, active_layer: Option<LayerId>, brush_size: f32) -> Vec<Slot> {
    use SlotAction::*;
    match level {
        WheelLevel::Root => vec![
            Slot {
                icon: "pen-tool",
                label: "Pen",
                action: Navigate(WheelLevel::Pen),
            },
            Slot {
                icon: "shapes",
                label: "Shapes",
                action: Navigate(WheelLevel::Shapes),
            },
            Slot {
                icon: "mouse-pointer",
                label: "Select",
                action: Navigate(WheelLevel::Select),
            },
            Slot {
                icon: "palette",
                label: "Colour",
                action: Leaf(WheelLeaf::Color),
            },
            Slot {
                icon: "layers",
                label: "Layers",
                action: Navigate(WheelLevel::Layers),
            },
            Slot {
                icon: "zoom-in",
                label: "View",
                action: Navigate(WheelLevel::View),
            },
            Slot {
                icon: "undo",
                label: "Edit",
                action: Navigate(WheelLevel::Edit),
            },
            Slot {
                icon: "sliders-horizontal",
                label: "Brush",
                action: Leaf(WheelLeaf::Brush),
            },
            Slot {
                icon: "image-plus",
                label: "Import",
                action: Msg(Some(Message::ImportMedia)),
            },
        ],
        WheelLevel::Pen => vec![
            Slot {
                icon: "pen-tool",
                label: "Pressure",
                action: Preset("Pressure Pen"),
            },
            Slot {
                icon: "pen-line",
                label: "Fountain",
                action: Preset("Fountain Pen"),
            },
            Slot {
                icon: "drafting-compass",
                label: "Technical",
                action: Preset("Technical Pen"),
            },
            Slot {
                icon: "ruler",
                label: "Fixed",
                action: Preset("Fixed Width"),
            },
            Slot {
                icon: "pencil",
                label: "Pencil",
                action: Preset("Pencil"),
            },
            Slot {
                icon: "highlighter",
                label: "Marker",
                action: Preset("Marker"),
            },
            Slot {
                icon: "spray-can",
                label: "Airbrush",
                action: Preset("Airbrush"),
            },
            back_slot(),
        ],
        WheelLevel::Shapes => vec![
            Slot {
                icon: "square",
                label: "Rectangle",
                action: SlotAction::Tool(creative_canvas::Tool::Shape(ShapeTool::Rectangle)),
            },
            Slot {
                icon: "circle",
                label: "Ellipse",
                action: SlotAction::Tool(creative_canvas::Tool::Shape(ShapeTool::Ellipse)),
            },
            Slot {
                icon: "slash",
                label: "Line",
                action: SlotAction::Tool(creative_canvas::Tool::Shape(ShapeTool::Line)),
            },
            Slot {
                icon: "triangle",
                label: "Polygon",
                action: SlotAction::Tool(creative_canvas::Tool::Shape(ShapeTool::Polygon)),
            },
            Slot {
                icon: "type",
                label: "Text",
                action: SlotAction::Tool(creative_canvas::Tool::Text),
            },
            Slot {
                icon: "ruler",
                label: "Measure",
                action: SlotAction::Tool(creative_canvas::Tool::Measure),
            },
            back_slot(),
        ],
        WheelLevel::Select => vec![
            Slot {
                icon: "mouse-pointer",
                label: "Select",
                action: SlotAction::Tool(creative_canvas::Tool::Select),
            },
            Slot {
                icon: "hand",
                label: "Pan",
                action: SlotAction::Tool(creative_canvas::Tool::Pan),
            },
            Slot {
                icon: "zoom-in",
                label: "Zoom",
                action: SlotAction::Tool(creative_canvas::Tool::Zoom),
            },
            Slot {
                icon: "rotate-ccw",
                label: "Rotate",
                action: SlotAction::Tool(creative_canvas::Tool::Rotate),
            },
            Slot {
                icon: "pipette",
                label: "Eyedropper",
                action: SlotAction::Tool(creative_canvas::Tool::Eyedropper),
            },
            Slot {
                icon: "eraser",
                label: "Eraser",
                action: SlotAction::Tool(creative_canvas::Tool::Eraser),
            },
            back_slot(),
        ],
        WheelLevel::Layers => vec![
            Slot {
                icon: "layers",
                label: "Panel",
                action: Msg(Some(Message::ToggleLayersPanel)),
            },
            Slot {
                icon: "layers-plus",
                label: "New",
                action: Msg(Some(Message::AddLayer)),
            },
            Slot {
                icon: "copy",
                label: "Duplicate",
                action: Msg(active_layer.map(Message::DuplicateLayer)),
            },
            Slot {
                icon: "merge",
                label: "Merge",
                action: Msg(active_layer.map(Message::MergeLayerDown)),
            },
            Slot {
                icon: "trash",
                label: "Delete",
                action: Msg(active_layer.map(Message::DeleteLayer)),
            },
            Slot {
                icon: "folder-plus",
                label: "Group",
                action: Msg(Some(Message::AddLayerGroup)),
            },
            back_slot(),
        ],
        WheelLevel::View => vec![
            Slot {
                icon: "plus",
                label: "Zoom in",
                action: Msg(Some(Message::ZoomIn)),
            },
            Slot {
                icon: "minus",
                label: "Zoom out",
                action: Msg(Some(Message::ZoomOut)),
            },
            Slot {
                icon: "maximize",
                label: "Fit all",
                action: Msg(Some(Message::FitAll)),
            },
            Slot {
                icon: "rotate-ccw",
                label: "Reset view",
                action: Msg(Some(Message::ResetView)),
            },
            Slot {
                icon: "grid-3x3",
                label: "Grid",
                action: Navigate(WheelLevel::Grids),
            },
            Slot {
                icon: "layers",
                label: "Panel",
                action: Msg(Some(Message::ToggleLayersPanel)),
            },
            back_slot(),
        ],
        WheelLevel::Grids => vec![
            Slot {
                icon: "layout-grid",
                label: "Square",
                action: Msg(Some(Message::SetGridType(
                    creative_canvas::GridType::Square,
                ))),
            },
            Slot {
                icon: "dot",
                label: "Dot",
                action: Msg(Some(Message::SetGridType(creative_canvas::GridType::Dot))),
            },
            Slot {
                icon: "rows-3",
                label: "Lined",
                action: Msg(Some(Message::SetGridType(creative_canvas::GridType::Lined))),
            },
            Slot {
                icon: "triangle",
                label: "Isometric",
                action: Msg(Some(Message::SetGridType(
                    creative_canvas::GridType::Isometric,
                ))),
            },
            Slot {
                icon: "circle-dot",
                label: "1-Point",
                action: Msg(Some(Message::SetGridType(
                    creative_canvas::GridType::OnePoint,
                ))),
            },
            Slot {
                icon: "circle-dashed",
                label: "2-Point",
                action: Msg(Some(Message::SetGridType(
                    creative_canvas::GridType::TwoPoint,
                ))),
            },
            Slot {
                icon: "x",
                label: "Off",
                action: Msg(Some(Message::ToggleGrid)),
            },
            back_slot(),
        ],
        WheelLevel::Edit => vec![
            Slot {
                icon: "undo",
                label: "Undo",
                action: Msg(Some(Message::Undo)),
            },
            Slot {
                icon: "redo",
                label: "Redo",
                action: Msg(Some(Message::Redo)),
            },
            Slot {
                icon: "save",
                label: "Save",
                action: Msg(Some(Message::Save)),
            },
            Slot {
                icon: "plus",
                label: "Bigger",
                action: Msg(Some(Message::BrushSize(
                    (brush_size * 1.3).clamp(1.0, 64.0),
                ))),
            },
            Slot {
                icon: "minus",
                label: "Smaller",
                action: Msg(Some(Message::BrushSize(
                    (brush_size / 1.3).clamp(1.0, 64.0),
                ))),
            },
            back_slot(),
        ],
    }
}

/// Hub title for a level (MorningDAW shows the level name in the centre).
pub fn level_title(level: WheelLevel) -> &'static str {
    match level {
        WheelLevel::Root => "MULTIVERSE",
        WheelLevel::Pen => "PEN & BRUSH",
        WheelLevel::Shapes => "SHAPES",
        WheelLevel::Select => "SELECT",
        WheelLevel::Layers => "LAYERS",
        WheelLevel::View => "VIEW",
        WheelLevel::Edit => "EDIT",
        WheelLevel::Grids => "GRIDS",
    }
}

/// Hub subtitle: where the hub click goes.
/// Hub icon for a submenu level (the hub shows icons, not names).
pub fn level_icon(level: WheelLevel) -> &'static str {
    match level {
        WheelLevel::Root => "mouse-pointer",
        WheelLevel::Pen => "pen-tool",
        WheelLevel::Shapes => "shapes",
        WheelLevel::Select => "mouse-pointer",
        WheelLevel::Layers => "layers",
        WheelLevel::View => "zoom-in",
        WheelLevel::Edit => "undo",
        WheelLevel::Grids => "grid-3x3",
    }
}

pub fn level_subtitle(level: WheelLevel) -> &'static str {
    match level {
        WheelLevel::Root => "Right-click anywhere",
        _ => "Back to Multiverse",
    }
}

/// Ease-out cubic: fast start, soft landing.
pub fn ease_out_cubic(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

/// Ease-out-back: gentle ~4% overshoot past 1.0 before settling — the
/// subtle "springy" settle Apple-style UI motion uses (c1=1.3 is far
/// gentler than the classic 1.70158).
pub fn ease_out_back(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let c1 = 1.3_f32;
    let c3 = c1 + 1.0;
    1.0 + c3 * (t - 1.0).powi(3) + c1 * (t - 1.0).powi(2)
}

/// Staggered per-slot spread progress for a slot in a wheel of `count`
/// slots at global animation progress `anim` (0.0 just flipped → 1.0 done).
/// Each slot flies out in sequence, so the wheel blooms rather than pops.
pub fn slot_progress(anim: f32, index: usize, count: usize) -> f32 {
    let stagger = 0.45; // fraction of the animation spent on staggering
    let span = 1.0 - stagger;
    let start = if count <= 1 {
        0.0
    } else {
        stagger * index as f32 / (count - 1) as f32
    };
    ease_out_back((anim - start) / span)
}

/// Clamp a floating panel position so the whole panel stays on screen.
pub fn clamp_floating_pos(
    x: f32,
    y: f32,
    panel_w: f32,
    panel_h: f32,
    canvas_w: f32,
    canvas_h: f32,
) -> (f32, f32) {
    let max_x = (canvas_w - panel_w - 8.0).max(8.0);
    let max_y = (canvas_h - panel_h - 8.0).max(8.0);
    (x.clamp(8.0, max_x), y.clamp(8.0, max_y))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn root_has_nine_slots_including_two_leaves_and_import() {
        let slots = slots(WheelLevel::Root, None, 4.0);
        assert_eq!(slots.len(), 9);
        let leaves = slots
            .iter()
            .filter(|s| matches!(s.action, SlotAction::Leaf(_)))
            .count();
        assert_eq!(leaves, 2, "Colour and Brush spread instead of flipping");
        // Import is a top-level root tool.
        let import = slots
            .iter()
            .find(|s| s.label == "Import")
            .expect("root Import slot");
        assert!(matches!(
            import.action,
            SlotAction::Msg(Some(Message::ImportMedia))
        ));
    }

    #[test]
    fn submenus_end_with_back_to_root() {
        for level in [
            WheelLevel::Pen,
            WheelLevel::Shapes,
            WheelLevel::Select,
            WheelLevel::Layers,
            WheelLevel::View,
            WheelLevel::Edit,
            WheelLevel::Grids,
        ] {
            let slots = slots(level, None, 4.0);
            assert!(slots.len() <= 8, "{level:?} fits one wheel");
            assert!(
                matches!(
                    slots.last().unwrap().action,
                    SlotAction::Navigate(WheelLevel::Root)
                ),
                "{level:?} ends with Back"
            );
        }
    }

    #[test]
    fn layer_actions_disabled_without_active_layer() {
        let slots = slots(WheelLevel::Layers, None, 4.0);
        let duplicate = slots.iter().find(|s| s.label == "Duplicate").unwrap();
        assert!(matches!(duplicate.action, SlotAction::Msg(None)));
    }

    #[test]
    fn animation_staggers_and_settles() {
        assert_eq!(slot_progress(0.0, 0, 8), 0.0);
        assert_eq!(slot_progress(1.0, 7, 8), 1.0);
        // Earlier slots lead later ones.
        assert!(slot_progress(0.5, 0, 8) > slot_progress(0.5, 7, 8));
        assert_eq!(ease_out_cubic(0.0), 0.0);
        assert_eq!(ease_out_cubic(1.0), 1.0);
        assert_eq!(ease_out_cubic(2.0), 1.0);
        // Back easing overshoots slightly near the end, then settles at 1.
        assert!(ease_out_back(0.8) > 1.0, "gentle overshoot expected");
        assert_eq!(ease_out_back(1.0), 1.0);
        assert_eq!(ease_out_back(0.0), 0.0);
    }

    #[test]
    fn floating_panel_clamps_on_screen() {
        assert_eq!(
            clamp_floating_pos(-50.0, -50.0, 200.0, 300.0, 1280.0, 800.0),
            (8.0, 8.0)
        );
        assert_eq!(
            clamp_floating_pos(5000.0, 5000.0, 200.0, 300.0, 1280.0, 800.0),
            (1072.0, 492.0)
        );
    }
}
