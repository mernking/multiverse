//! Application state for the Creative Engine desktop shell.

use std::sync::Arc;

use creative_application::{AppConfig, Application};
use creative_canvas::Tool;
use creative_domain::{Color, DocumentId, LayerId};

use crate::theme;

/// The desktop application state.
///
/// Wraps the shared engine (`creative_application::Application`) together
/// with the workspace UI state (active tool, brush, panels).
pub struct AppState {
    /// The engine: document model, canvas, tools, history, renderer
    pub engine: Application,
    /// The document being edited (one at a time in the workspace)
    pub document: Option<DocumentId>,
    /// Currently active tool (mirrors the canvas state for highlighting)
    pub active_tool: Tool,
    /// Active brush size (world units)
    pub brush_size: f32,
    /// Active brush colour
    pub brush_color: Color,
    /// Active brush opacity (0.0 to 1.0)
    pub brush_opacity: f32,
    /// Whether the layers panel is open
    pub layers_panel_open: bool,
    /// Whether the Copic palette panel is open
    pub palette_open: bool,
    /// Whether the radial tool wheel is expanded
    pub wheel_open: bool,
    /// Screen position of the tool wheel centre
    pub wheel_pos: (f32, f32),
    /// Screen position of the color swatch
    pub color_pos: (f32, f32),
    /// In-progress wheel drag (press → move → release)
    pub wheel_drag: Option<WheelDrag>,
    /// In-progress transform-gizmo drag (move/scale/rotate)
    pub gizmo_drag: Option<GizmoDrag>,
    /// In-progress color swatch drag
    pub color_drag: Option<ColorDrag>,
    /// Imported images decoded for rendering, keyed by engine image id
    pub image_handles: std::collections::HashMap<uuid::Uuid, ImageEntry>,
    /// Current tool wheel page (0 = drawing, 1 = shapes/navigation)
    pub wheel_page: usize,
    /// Layer the user selected in the layers panel (primary selection)
    pub active_layer: Option<LayerId>,
    /// Multiple selected layers (for batch operations)
    pub selected_layers: std::collections::HashSet<LayerId>,
    /// Layer search filter text
    pub layer_search_filter: String,
    /// Layer visibility filter
    pub layer_visibility_filter: crate::message::LayerVisibilityFilter,
    /// Layer panel width (for resizing)
    pub layer_panel_width: f32,
    /// Whether layer panel is collapsed
    pub layer_panel_collapsed: bool,
    /// Size of the canvas area in logical pixels
    pub canvas_size: (f32, f32),
    /// Last status message shown in the title bar
    pub status: String,
}

/// Imported media, ready to place on the canvas (decoded RGBA pixels)
#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct MediaPayload {
    /// Where the media came from (displayed in the status bar)
    pub path: Arc<str>,
    /// Decoded RGBA8 pixels
    pub rgba: Arc<[u8]>,
    pub width: u32,
    pub height: u32,
    /// True when the media came from a video (a first frame was extracted)
    pub is_video: bool,
}

/// A cached imported image, keyed by its engine image id
#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct ImageEntry {
    /// Decoded pixels for iced's image renderer
    pub handle: iced::widget::image::Handle,
    pub width: u32,
    pub height: u32,
}

/// Drag state for moving the tool wheel around the workspace
#[derive(Debug, Clone, Copy)]
pub struct WheelDrag {
    /// First movement point after the press (None until the mouse moves)
    pub start: Option<(f32, f32)>,
    /// Wheel position when the drag began
    pub origin: (f32, f32),
    /// Whether the pointer has moved far enough to count as a drag
    pub moved: bool,
}

/// What a transform-gizmo drag is doing
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GizmoMode {
    /// Drag inside the selection: translate
    Move,
    /// Drag a corner handle: uniform scale about the selection centre
    Scale,
    /// Drag the rotation control: rotate about the selection centre
    Rotate,
}

/// In-progress transform-gizmo drag state
#[derive(Debug, Clone, Copy)]
pub struct GizmoDrag {
    /// Which gizmo part was grabbed
    pub mode: GizmoMode,
    /// Last pointer position in world coordinates
    pub last: creative_domain::Point2,
    /// Selection centre (world) at grab time: scale/rotate pivot
    pub pivot: creative_domain::Point2,
    /// Distance pivot → grabbed corner at press (scale reference)
    pub start_dist: f64,
    /// Pointer angle around the pivot at press (rotate reference)
    pub start_angle: f64,
}

/// Drag state for moving the color swatch around the workspace
#[derive(Debug, Clone, Copy)]
pub struct ColorDrag {
    /// First movement point after the press (None until the mouse moves)
    pub start: Option<(f32, f32)>,
    /// Swatch position when the drag began
    pub origin: (f32, f32),
    /// Whether the pointer has moved far enough to count as a drag
    pub moved: bool,
}

impl AppState {
    /// Create the initial application state
    pub fn new() -> Self {
        let mut engine = Application::new(AppConfig::default())
            .expect("failed to initialize the creative engine");

        let document = engine
            .create_document("Untitled", None)
            .expect("failed to create the initial document");

        // Match the default window size declared in main.rs
        let _ = engine.resize(document, 1280, 800, 1.0);

        // Paper-toned canvas, like the Concepts workspace
        let doc_state = engine
            .document_mut(document)
            .expect("document just created");
        doc_state.canvas.set_background_color([
            theme::PAPER.r,
            theme::PAPER.g,
            theme::PAPER.b,
            1.0,
        ]);
        doc_state.canvas.set_grid_color([
            theme::PAPER_GRID.r,
            theme::PAPER_GRID.g,
            theme::PAPER_GRID.b,
            theme::PAPER_GRID.a,
        ]);

        let doc_state = engine.document(document).expect("document just created");

        let active_tool = doc_state.canvas.active_tool();
        let brush_size = doc_state
            .active_brush
            .and_then(|id| doc_state.brush_engine.get_preset(id))
            .map(|preset| preset.base_size)
            .unwrap_or(2.0);
        let brush_color = doc_state
            .active_brush
            .and_then(|id| doc_state.brush_engine.get_preset(id))
            .map(|preset| preset.color)
            .unwrap_or(Color::BLACK);
        let brush_opacity = doc_state
            .active_brush
            .and_then(|id| doc_state.brush_engine.get_preset(id))
            .map(|preset| preset.opacity)
            .unwrap_or(1.0);

        Self {
            engine,
            document: Some(document),
            active_tool,
            brush_size,
            brush_color,
            brush_opacity,
            layers_panel_open: true,
            palette_open: false,
            wheel_open: false,
            wheel_pos: (64.0, 150.0),
            color_pos: (16.0, 100.0),
            wheel_drag: None,
            gizmo_drag: None,
            color_drag: None,
            image_handles: std::collections::HashMap::new(),
            wheel_page: 0,
            active_layer: None,
            selected_layers: std::collections::HashSet::new(),
            layer_search_filter: String::new(),
            layer_visibility_filter: crate::message::LayerVisibilityFilter::All,
            layer_panel_width: 300.0,
            layer_panel_collapsed: false,
            canvas_size: (1280.0, 800.0),
            status: String::from("Ready"),
        }
    }
}
