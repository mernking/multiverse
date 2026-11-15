//! Messages for the Creative Engine desktop application.

use creative_canvas::Tool;
use creative_domain::{Color, LayerId, Point2};

/// Pointer interaction forwarded from the canvas widget
#[derive(Debug, Clone, Copy)]
pub enum PointerMsg {
    Down(Point2),
    Move(Point2),
    Up(Point2),
}

/// Application message
#[derive(Debug, Clone, Copy)]
pub enum Message {
    Pointer(PointerMsg),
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
