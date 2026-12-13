//! Messages for the Creative Engine desktop application.

use creative_canvas::Tool;
use creative_domain::{Color, LayerId, ObjectId, Point2};

use std::sync::Arc;

/// Layer visibility filter for the layer panel
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LayerVisibilityFilter {
    #[default]
    All,
    Visible,
    Hidden,
    Locked,
    Unlocked,
    Groups,
    Drawing,
    Image,
    Text,
}

/// One level of the nested radial tool wheel (MorningDAW-style):
/// the root wheel flips into a submenu level; the hub returns to root.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WheelLevel {
    #[default]
    Root,
    Pen,
    Shapes,
    Select,
    Layers,
    View,
    Edit,
    Grids,
}

/// Leaf panels that spread out beside the wheel instead of flipping it
/// (options with no sub-menu: colour fan, brush settings).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WheelLeaf {
    Color,
    Brush,
}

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
    Press {
        mode: crate::state::GizmoMode,
        position: Point2,
    },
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
    /// Change the active brush opacity (0.0 to 1.0)
    BrushOpacity(f32),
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
    /// Set layer opacity (0.0 to 1.0)
    SetLayerOpacity(LayerId, f32),
    /// Toggle layer lock state
    SetLayerLocked(LayerId),
    /// Set layer blend mode
    SetLayerBlendMode(LayerId, creative_domain::BlendMode),
    /// Rename layer
    RenameLayer(LayerId, String),
    /// Delete layer
    DeleteLayer(LayerId),
    /// Duplicate layer
    DuplicateLayer(LayerId),
    /// Merge layer down
    MergeLayerDown(LayerId),
    /// Flatten visible layers
    FlattenVisibleLayers,
    /// Add layer group
    AddLayerGroup,
    /// Move layer to new parent (for drag-drop hierarchy)
    MoveLayer(LayerId, LayerId),
    /// Reorder layer within parent (change z-index)
    ReorderLayer(LayerId, usize),
    /// Set group expanded state
    SetGroupExpanded(LayerId, bool),
    /// Set layer search filter
    SetLayerSearchFilter(String),
    /// Set layer visibility filter
    SetLayerVisibilityFilter(LayerVisibilityFilter),
    /// Select multiple layers
    ToggleLayerSelection(LayerId),
    ClearLayerSelection,
    /// Select all layers
    SelectAllLayers,
    /// Show or hide the canvas grid
    ToggleGrid,
    /// Open or close the Copic colour palette panel
    TogglePalette,
    /// Open OS native color picker
    PickColor,
    /// Open the radial wheel at a screen position (right-click on canvas)
    WheelOpenAt(f32, f32),
    /// Flip the wheel into a submenu level (or back to root from the hub)
    WheelNavigate(WheelLevel),
    /// Hover entered/left a wheel slot (`usize::MAX` = over a leaf panel).
    /// Hovering a slot with sub-options flips the wheel into them.
    WheelHover(Option<usize>),
    /// Pointer returned to the wheel centre (hub): flip back to root
    /// and dismiss any leaf panel — no click needed.
    WheelHome,
    /// Pointer left a leaf panel: dismiss it
    WheelLeafClear,
    /// Show a leaf panel beside the wheel (colour fan / brush settings)
    WheelLeafShow(WheelLeaf),
    /// Animation tick while the wheel is spreading into place
    WheelTick,
    /// Pick a brush preset by name (Pen submenu)
    BrushPreset(String),
    /// Change the hand-drawn wobble amount (0.0 ruled → 1.0 loose sketch)
    BrushHandDrawn(f32),
    /// Change brush stroke smoothing (0.0 raw → 1.0 straightened)
    BrushSmoothing(f32),
    /// Press on the Copic palette grip (may start a drag)
    PalettePress,
    /// Drag the Copic palette to a new screen position
    PaletteDrag(f32, f32),
    /// Release the Copic palette drag
    PaletteRelease,
    /// Press on the layers-panel resize edge (start x is captured on the
    /// first drag move, like the wheel hub drag)
    PanelResizePress,
    /// Drag the layers-panel resize edge
    PanelResizeDrag(f32),
    /// Release the layers-panel resize edge
    PanelResizeRelease,
    /// Press on the tool wheel hub (may start a drag or toggle)
    WheelPress,
    /// Drag the tool wheel to a new screen position
    WheelDrag(f32, f32),
    /// Release the tool wheel drag (click = toggle, drag = move)
    WheelRelease,
    /// Splash intro tick (icon rotation progress)
    SplashTick,
    /// The main window's id arrived (splash → main window transition)
    SplashWindow(Option<iced::window::Id>),
    /// Monitor size arrived (to centre the main window)
    SplashMonitor(Option<iced::Size>),
    /// Right-click on a canvas object: open its context menu there
    ObjectContextAt(ObjectId, f32, f32),
    /// Dismiss the object context menu
    ContextClose,
    /// Move an object to another layer (context menu)
    ObjectMoveToLayer(ObjectId, LayerId),
    /// Recolour a vector object (context menu)
    ObjectSetColor(ObjectId, Color),
    /// Recolour an object picked with the native colour dialog
    ObjectPickColor(ObjectId),
    /// Delete an object (context menu)
    ObjectDelete(ObjectId),
    /// Apply colour grading to an imported image (context menu sliders)
    ImageAdjust(ObjectId, crate::state::ImageAdjustment),
    /// Set the drawing grid type (square/dot/lined/isometric/perspective)
    SetGridType(creative_canvas::GridType),
    /// Press on a layer row's drag grip (before the eye icon)
    LayerGripPress(LayerId),
    /// Drag the layer grip vertically to a new screen y
    LayerGripDrag(f32),
    /// Release the layer grip drag (commits the reorder)
    LayerGripRelease,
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
