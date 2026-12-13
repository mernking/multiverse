//! Application state for the Creative Engine desktop shell.

use std::sync::Arc;

use creative_application::{AppConfig, Application};
use creative_canvas::Tool;
use creative_domain::{Color, DocumentId, LayerId, ObjectId};

use crate::theme;

/// The bundled application icon (`resources/icon.png`), decoded once and
/// reused for the rotating splash intro.
pub fn app_icon_handle() -> iced::widget::image::Handle {
    static HANDLE: std::sync::OnceLock<iced::widget::image::Handle> = std::sync::OnceLock::new();
    HANDLE
        .get_or_init(|| {
            let bytes = include_bytes!("../../../resources/icon.png");
            match image::load_from_memory(bytes) {
                Ok(img) => {
                    let rgba = img.to_rgba8();
                    let (w, h) = (rgba.width(), rgba.height());
                    iced::widget::image::Handle::from_rgba(w, h, rgba.into_raw())
                }
                Err(_) => iced::widget::image::Handle::from_rgba(1, 1, vec![0, 0, 0, 0]),
            }
        })
        .clone()
}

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
    /// Current radial wheel level (root or a flipped-in submenu)
    pub wheel_level: crate::message::WheelLevel,
    /// Wheel spread animation progress (0.0 = just flipped/opened → 1.0 settled;
    /// spring-integrated, may overshoot slightly past 1.0)
    pub wheel_anim: f32,
    /// Wheel animation spring velocity (Apple-style spring, integrated per tick)
    pub wheel_anim_vel: f32,
    /// Hovered wheel slot index (`usize::MAX` while over a leaf panel)
    pub wheel_hover: Option<usize>,
    /// Leaf panel currently spread beside the wheel, if any
    pub wheel_leaf: Option<crate::message::WheelLeaf>,
    /// Hand-drawn wobble mirror of the active preset (0.0 ruled → 1.0 sketch)
    pub hand_drawn: f32,
    /// Stroke-smoothing mirror of the active preset (0.0 raw → 1.0 straight)
    pub brush_smoothing: f32,
    /// Screen position of the floating Copic palette panel
    pub palette_pos: (f32, f32),
    /// In-progress Copic palette drag
    pub palette_drag: Option<ColorDrag>,
    /// In-progress layers-panel resize: (pointer x at press, panel width at press)
    pub panel_resize: Option<(f32, f32)>,
    /// Screen position of the tool wheel centre
    pub wheel_pos: (f32, f32),
    /// In-progress wheel drag (press → move → release)
    pub wheel_drag: Option<WheelDrag>,
    /// In-progress transform-gizmo drag (move/scale/rotate)
    pub gizmo_drag: Option<GizmoDrag>,
    /// Imported images decoded for rendering, keyed by engine image id
    pub image_handles: std::collections::HashMap<uuid::Uuid, ImageEntry>,
    /// Layer the user selected in the layers panel (primary selection)
    pub active_layer: Option<LayerId>,
    /// Multiple selected layers (for batch operations)
    pub selected_layers: std::collections::HashSet<LayerId>,
    /// Layer search filter text
    pub layer_search_filter: String,
    /// Layer visibility filter
    pub layer_visibility_filter: crate::message::LayerVisibilityFilter,
    /// Layer panel width (for resizing), clamped to 240..=420 when rendered
    pub layer_panel_width: f32,
    /// Splash intro progress (Some(0.0..1.0) while the rotating-icon
    /// frameless window is up; None once the main window has opened)
    pub splash: Option<f32>,
    /// The main window id, captured when the splash hands over
    pub window_id: Option<iced::window::Id>,
    /// Size of the canvas area in logical pixels
    pub canvas_size: (f32, f32),
    /// In-progress layer-row drag (grip icon before the eye)
    pub layer_drag: Option<LayerDrag>,
    /// Right-click object context menu: (object, screen position)
    pub context_menu: Option<(ObjectId, (f32, f32))>,
    /// Per-image colour-grading adjustments, keyed by object id
    pub image_adjustments: std::collections::HashMap<ObjectId, ImageAdjustment>,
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

/// Simple colour grading for an imported image (context menu sliders).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ImageAdjustment {
    /// Saturation multiplier: 0 = greyscale, 1 = original, 2 = vivid
    pub saturation: f32,
    /// Brightness offset -1.0..=1.0
    pub brightness: f32,
    /// Per-channel tint offsets -0.5..=0.5 (added to R/G/B)
    pub tint_r: f32,
    pub tint_g: f32,
    pub tint_b: f32,
}

impl Default for ImageAdjustment {
    fn default() -> Self {
        Self {
            saturation: 1.0,
            brightness: 0.0,
            tint_r: 0.0,
            tint_g: 0.0,
            tint_b: 0.0,
        }
    }
}

/// A cached imported image, keyed by its engine image id
#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct ImageEntry {
    /// Decoded pixels for iced's image renderer
    pub handle: iced::widget::image::Handle,
    /// Original (unadjusted) RGBA8 pixels, for grading + cache rebuilds
    pub rgba: std::sync::Arc<[u8]>,
    pub width: u32,
    pub height: u32,
}

/// Drag state for reordering a layer row by its grip icon.
#[derive(Debug, Clone, Copy)]
pub struct LayerDrag {
    pub layer_id: LayerId,
    /// First move point after the press (None until the mouse moves)
    pub start_y: Option<f32>,
    /// Latest pointer y during the drag
    pub last_y: f32,
    /// Sibling index/count at press time (bottom→top)
    pub sibling_index: usize,
    pub sibling_count: usize,
    pub moved: bool,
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
        let hand_drawn = doc_state
            .active_brush
            .and_then(|id| doc_state.brush_engine.get_preset(id))
            .map(|preset| preset.hand_drawn)
            .unwrap_or(0.3);
        let brush_smoothing = doc_state
            .active_brush
            .and_then(|id| doc_state.brush_engine.get_preset(id))
            .map(|preset| preset.smoothing)
            .unwrap_or(0.5);
        // Start with the topmost layer selected so the panel opens on a
        // real selection instead of "No layer selected".
        let active_layer = doc_state
            .layer_tree
            .all_layers()
            .into_iter()
            .rfind(|layer| layer.id != doc_state.layer_tree.root_id())
            .map(|layer| layer.id);
        if let Some(layer_id) = active_layer {
            if let Some(doc_state) = engine.document_mut(document) {
                doc_state.active_layer = Some(layer_id);
            }
        }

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
            wheel_level: crate::message::WheelLevel::Root,
            wheel_anim: 1.0,
            wheel_anim_vel: 0.0,
            wheel_hover: None,
            wheel_leaf: None,
            hand_drawn,
            brush_smoothing,
            palette_pos: (88.0, 120.0),
            palette_drag: None,
            panel_resize: None,
            wheel_pos: (158.0, 224.0),
            wheel_drag: None,
            gizmo_drag: None,
            image_handles: std::collections::HashMap::new(),
            active_layer,
            selected_layers: std::collections::HashSet::new(),
            layer_search_filter: String::new(),
            layer_visibility_filter: crate::message::LayerVisibilityFilter::All,
            layer_panel_width: 300.0,
            splash: Some(0.0),
            window_id: None,
            canvas_size: (1280.0, 800.0),
            layer_drag: None,
            context_menu: None,
            image_adjustments: std::collections::HashMap::new(),
            status: String::from("Ready"),
        }
    }
}
