//! Messages for the Creative Engine desktop application.

use creative_canvas::Tool;
use creative_domain::{Color, LayerId, Point2};

use std::sync::Arc;

/// Pointer interaction forwarded from the canvas widget
#[derive(Debug, Clone, Copy)]
pub enum PointerMsg {
    Down(Point2),
    Move(Point2),
    Up(Point2),
}

/// Transform gizmo interaction on the canvas
#[derive(Debug, Clone, Copy)]
pub enum GizmoMsg {
    /// Press on a gizmo part at a screen position
    Press { mode: crate::state::GizmoMode, position: Point2 },
    /// Drag the grabbed gizmo part to a screen position
    Drag(Point2),
    /// Release the gizmo drag (commits, records undo)
    Release,
}

/// Application message
#[derive(Debug, Clone)]
pub enum Message {
    Pointer(PointerMsg),
    /// Transform gizmo gesture
    Gizmo(GizmoMsg),
    ViewportResized {
        width: f32,
        height: f32,
    },
    /// Select a tool
    Tool(Tool),
    /// Pick a drawing colour
    Color(Color),
    /// Change the active brush size
    BrushSize(f32),
    Undo,
    Redo,
    Save,
    ZoomIn,
    ZoomOut,
    ResetView,
    FitAll,
    ToggleLayersPanel,
    ToggleLayerVisible(LayerId),
    /// Select the layer new content is added to
    SelectLayer(LayerId),
    AddLayer,
    /// Show or hide the canvas grid
    ToggleGrid,
    /// Open or close the Copic colour palette panel
    TogglePalette,
    /// Switch the tool wheel page (0 = drawing tools, 1 = shape/nav tools)
    WheelPage(usize),
    /// Press on the tool wheel hub (may start a drag or toggle)
    WheelPress,
    /// Drag the tool wheel to a new screen position
    WheelDrag(f32, f32),
    /// Release the tool wheel drag (click = toggle, drag = move)
    WheelRelease,
    /// Press on the color swatch (may start a drag or toggle palette)
    ColorPress,
    /// Drag the color swatch to a new screen position
    ColorDrag(f32, f32),
    /// Release the color swatch drag (click = toggle palette, drag = move)
    ColorRelease,
    /// Open the media import dialog (images and videos)
    ImportMedia,
    /// Processed media ready to place on the canvas
    MediaReady(Option<Arc<crate::state::MediaPayload>>),
    /// A normalized keyboard event forwarded to the engine
    Key {
        key: creative_input::Key,
        pressed: bool,
        ctrl: bool,
        shift: bool,
        alt: bool,
        meta: bool,
    },
}
