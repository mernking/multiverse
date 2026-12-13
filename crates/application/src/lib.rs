//! Creative Engine Application - Core application logic
//!
//! This crate provides the main application state, command dispatch,
//! and integration between all engine subsystems.

use creative_brushes::{BrushEngine, BrushPreset, Stroke, StrokeConfig};
use creative_canvas::{Canvas, CanvasConfig, Tool, ToolState, Viewport as CanvasViewport};
use creative_commands::{BoxedCommand, CommandError, CommandResult};
use creative_domain::DocumentSettings;
use creative_domain::{
    BlendMode, BrushId, Camera, Color, DocumentId, LayerId, ObjectId, Point2, Rect, Transform2D,
};
use creative_geometry::{
    smooth_segments, BoundingBox, Geometry, ImageGeometry, PathGeometry, PathSegment,
    ShapeGeometry, ShapeType, StrokeStyle, TextGeometry,
};
use creative_history::{History, HistoryError};
use creative_input::{InputConfig, InputProcessor, PointerEvent, RawKeyEvent, RawPointerEvent};
use creative_layers::LayerTree;
use creative_renderer::{
    RenderConfig, RenderItem, RenderLayer as RenderLayerType, Renderer, Viewport,
};
use creative_renderer_software::SoftwareBackend;
use creative_selection::SelectionManager;
use creative_storage::SelectionState as StorageSelectionState;
use creative_storage::{
    Document as StorageDocument, DocumentObject as StorageObject, DocumentStorage, StorageError,
};

use serde::{Deserialize, Serialize};
use serde_json;
use std::collections::HashMap;
use std::sync::Mutex;
use thiserror::Error;
use tokio::sync::mpsc;
use tracing::warn;
/// Application errors
#[derive(Debug, Error)]
pub enum AppError {
    #[error("Document not found: {0}")]
    DocumentNotFound(DocumentId),
    #[error("Layer not found: {0}")]
    LayerNotFound(LayerId),
    #[error("Object not found: {0}")]
    ObjectNotFound(ObjectId),
    #[error("Brush not found: {0}")]
    BrushNotFound(BrushId),
    #[error("Command error: {0}")]
    CommandError(#[from] CommandError),
    #[error("Storage error: {0}")]
    StorageError(#[from] StorageError),
    #[error("Renderer error: {0}")]
    RendererError(#[from] creative_renderer::RenderError),
    #[error("Input error: {0}")]
    InputError(#[from] creative_input::InputError),
    #[error("Canvas error: {0}")]
    CanvasError(#[from] creative_canvas::CanvasError),
    #[error("Brush error: {0}")]
    BrushError(#[from] creative_brushes::BrushError),
    #[error("Layer error: {0}")]
    LayerError(#[from] creative_layers::LayerError),
    #[error("History error: {0}")]
    HistoryError(#[from] HistoryError),
    #[error("IO error: {0}")]
    IoError(#[from] std::io::Error),
    #[error("Serialization error: {0}")]
    SerializationError(#[from] serde_json::Error),
}

/// Application configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub render_config: RenderConfig,
    pub canvas_config: CanvasConfig,
    pub input_config: InputConfig,
    pub history_max_size: usize,
    pub autosave_interval_secs: u64,
    pub show_debug_overlay: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            render_config: RenderConfig::default(),
            canvas_config: CanvasConfig::default(),
            input_config: InputConfig::default(),
            history_max_size: 100,
            autosave_interval_secs: 30,
            show_debug_overlay: false,
        }
    }
}

/// Active document state
pub struct DocumentState {
    pub document: StorageDocument,
    pub canvas: Canvas,
    pub layer_tree: LayerTree,
    pub history: History,
    pub selection: SelectionManager,
    pub brush_engine: BrushEngine,
    pub renderer: Renderer,
    pub input_processor: InputProcessor,
    pub active_stroke: Option<Stroke>,
    pub active_brush: Option<BrushId>,
    pub modified: bool,
    pub last_autosave: std::time::Instant,
    /// Explicitly selected layer (falls back to the first layer)
    pub active_layer: Option<LayerId>,
    /// Geometry captured when a transform gesture started (gizmo)
    pending_transform: Option<Vec<(ObjectId, Geometry)>>,
    /// Reversible edits (newest last); popped on undo
    undo_stack: Vec<EditAction>,
    /// Undone edits waiting to be redone (newest last)
    redo_stack: Vec<EditAction>,
}

/// A reversible document edit recorded for undo/redo.
///
/// The geometry payload is stored inline so undo and redo can both
/// reconstruct the exact document state without re-serialising through
/// the command layer.
#[derive(Debug, Clone)]
enum EditAction {
    /// An object was created (undo = remove, redo = re-add)
    AddObject {
        object_id: ObjectId,
        layer_id: LayerId,
        geometry: Geometry,
    },
    /// Objects were erased (undo = restore, redo = delete again)
    EraseObjects {
        objects: Vec<(ObjectId, Option<LayerId>, Geometry)>,
    },
    /// Objects were transformed (undo/redo swap before/after geometries)
    TransformObjects {
        before: Vec<(ObjectId, Geometry)>,
        after: Vec<(ObjectId, Geometry)>,
    },
}

/// Main application state
pub struct Application {
    config: AppConfig,
    documents: HashMap<DocumentId, DocumentState>,
    active_document: Option<DocumentId>,
    storage: DocumentStorage,
    event_tx: mpsc::UnboundedSender<AppEvent>,
    event_rx: Mutex<Option<mpsc::UnboundedReceiver<AppEvent>>>,
    /// Reserved for custom brush-id generation (not yet wired up)
    #[allow(dead_code)]
    next_brush_id: u64,
}

/// Application events for async handling
#[derive(Debug, Clone)]
pub enum AppEvent {
    /// Document events
    DocumentCreated(DocumentId),
    DocumentOpened(DocumentId),
    DocumentClosed(DocumentId),
    DocumentModified(DocumentId),
    DocumentSaved(DocumentId),

    /// Layer events
    LayerAdded(DocumentId, LayerId),
    LayerRemoved(DocumentId, LayerId),
    LayerModified(DocumentId, LayerId),

    /// Object events
    ObjectCreated(DocumentId, ObjectId),
    ObjectModified(DocumentId, ObjectId),
    ObjectDeleted(DocumentId, ObjectId),

    /// Stroke events
    StrokeStarted(DocumentId, ObjectId),
    StrokePointAdded(DocumentId, ObjectId, Point2),
    StrokeEnded(DocumentId, ObjectId),
    StrokeCancelled(DocumentId, ObjectId),

    /// Selection events
    SelectionChanged(DocumentId),

    /// Viewport events
    ViewportChanged(DocumentId),

    /// Tool events
    ToolChanged(DocumentId, Tool),
    /// The active brush colour changed (eyedropper pick)
    BrushColorChanged(DocumentId, Color),

    /// Autosave
    AutosaveTriggered,

    /// Error
    Error(String),
}

/// Result of command execution with app-level context
#[derive(Debug)]
pub struct AppCommandResult {
    pub command_result: CommandResult,
    pub document_id: DocumentId,
    pub events: Vec<AppEvent>,
}

impl Application {
    /// Create a new application instance
    pub fn new(config: AppConfig) -> Result<Self, AppError> {
        let autosave_dir = std::env::temp_dir().join("creative-engine-autosave");
        let storage = DocumentStorage::new(autosave_dir, config.autosave_interval_secs * 1000);

        let (event_tx, event_rx) = mpsc::unbounded_channel();

        Ok(Self {
            config,
            documents: HashMap::new(),
            active_document: None,
            storage,
            event_tx,
            event_rx: Mutex::new(Some(event_rx)),
            next_brush_id: 1,
        })
    }

    /// Get the event receiver for the UI to poll
    pub fn take_event_receiver(&self) -> Option<mpsc::UnboundedReceiver<AppEvent>> {
        self.event_rx.lock().unwrap().take()
    }

    /// Get event sender for external components
    pub fn event_sender(&self) -> mpsc::UnboundedSender<AppEvent> {
        self.event_tx.clone()
    }

    /// Get application configuration
    pub fn config(&self) -> &AppConfig {
        &self.config
    }

    /// Get mutable application configuration
    pub fn config_mut(&mut self) -> &mut AppConfig {
        &mut self.config
    }

    /// Get all document IDs
    pub fn document_ids(&self) -> Vec<DocumentId> {
        self.documents.keys().copied().collect()
    }

    /// Get a document state by ID
    pub fn document(&self, id: DocumentId) -> Option<&DocumentState> {
        self.documents.get(&id)
    }

    /// Get mutable document state by ID
    pub fn document_mut(&mut self, id: DocumentId) -> Option<&mut DocumentState> {
        self.documents.get_mut(&id)
    }

    /// Get active document ID
    pub fn active_document(&self) -> Option<DocumentId> {
        self.active_document
    }

    /// Set active document
    pub fn set_active_document(&mut self, id: DocumentId) -> Result<(), AppError> {
        if self.documents.contains_key(&id) {
            self.active_document = Some(id);
            Ok(())
        } else {
            Err(AppError::DocumentNotFound(id))
        }
    }

    /// Create a new document
    pub fn create_document(
        &mut self,
        name: impl Into<String>,
        settings: Option<DocumentSettings>,
    ) -> Result<DocumentId, AppError> {
        let doc_id = DocumentId::new();
        let mut document = StorageDocument {
            meta: creative_domain::DocumentMeta {
                id: doc_id,
                name: name.into(),
                created: std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_millis() as u64,
                modified: std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_millis() as u64,
                version: 1,
                app_version: env!("CARGO_PKG_VERSION").to_string(),
            },
            settings: settings.unwrap_or_default(),
            camera: Camera::new(),
            layers: Vec::new(),
            objects: HashMap::new(),
            artboards: Vec::new(),
            geometries: HashMap::new(),
            selection: StorageSelectionState::default(),
        };

        // Add root layer
        let root_layer = creative_domain::Layer::new("Root");
        document.layers.push(root_layer.clone());

        // Add a default layer
        let mut default_layer = creative_domain::Layer::new("Layer 1");
        default_layer.parent = Some(root_layer.id);
        document.layers.push(default_layer.clone());

        // Update root layer children
        if let Some(root) = document.layers.iter_mut().find(|l| l.id == root_layer.id) {
            root.children.push(default_layer.id);
        }

        let mut canvas = Canvas::new(doc_id, self.config.canvas_config.clone());
        canvas.set_tool(Tool::Pen);

        let journal_path =
            std::env::temp_dir().join(format!("creative-engine-history-{}.journal", doc_id.0));
        let history = History::new(doc_id, journal_path, self.config.history_max_size);

        let layer_tree = LayerTree::from_layers(document.layers.clone())?;

        let selection = SelectionManager::new(doc_id);

        let mut brush_engine = BrushEngine::new(StrokeConfig::default());
        // Built-in brushes are registered in BrushEngine::new()

        // Activate the first registered brush by default
        let first_brush = brush_engine.list_presets().first().map(|preset| preset.id);
        if let Some(brush_id) = first_brush {
            let _ = brush_engine.set_brush(brush_id);
        }

        let mut renderer = Renderer::with_backend(Box::new(SoftwareBackend::new()?));
        renderer.initialize(self.config.render_config.clone())?;

        let input_processor = InputProcessor::new(self.config.input_config.clone());

        let doc_state = DocumentState {
            document,
            canvas,
            layer_tree,
            history,
            selection,
            brush_engine,
            renderer,
            input_processor,
            active_stroke: None,
            active_brush: first_brush,
            modified: false,
            last_autosave: std::time::Instant::now(),
            active_layer: None,
            pending_transform: None,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        };

        self.documents.insert(doc_id, doc_state);
        self.active_document = Some(doc_id);

        self.emit_event(AppEvent::DocumentCreated(doc_id));

        Ok(doc_id)
    }

    /// Open an existing document
    pub fn open_document(&mut self, path: &std::path::Path) -> Result<DocumentId, AppError> {
        let document = self.storage.load(path)?;
        let doc_id = document.meta.id;

        let canvas = Canvas::new(doc_id, self.config.canvas_config.clone());

        // Restore geometry content saved with the document
        let mut canvas = canvas;
        for (object_id, object) in &document.objects {
            if let Some(geometry) = document.geometries.get(&object.geometry_id) {
                canvas.add_geometry_simple(*object_id, geometry.clone());
            }
        }

        let journal_path =
            std::env::temp_dir().join(format!("creative-engine-history-{}.journal", doc_id.0));
        let history = History::new(doc_id, journal_path, self.config.history_max_size);

        let layer_tree = LayerTree::from_layers(document.layers.clone())?;

        let selection = SelectionManager::new(doc_id);

        let brush_engine = BrushEngine::new(StrokeConfig::default());

        let mut renderer = Renderer::with_backend(Box::new(SoftwareBackend::new()?));
        renderer.initialize(self.config.render_config.clone())?;

        let input_processor = InputProcessor::new(self.config.input_config.clone());

        let doc_state = DocumentState {
            document,
            canvas,
            layer_tree,
            history,
            selection,
            brush_engine,
            renderer,
            input_processor,
            active_stroke: None,
            active_brush: None,
            modified: false,
            last_autosave: std::time::Instant::now(),
            active_layer: None,
            pending_transform: None,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        };

        self.documents.insert(doc_id, doc_state);
        self.active_document = Some(doc_id);

        self.emit_event(AppEvent::DocumentOpened(doc_id));

        Ok(doc_id)
    }

    /// Sync the serialisable document model from the live canvas and layer
    /// tree, so saved files contain the actual content.
    fn sync_document_model(doc_state: &mut DocumentState) {
        doc_state.document.layers = doc_state
            .layer_tree
            .all_layers()
            .into_iter()
            .cloned()
            .collect();

        let geometries: Vec<(ObjectId, Geometry)> = doc_state
            .canvas
            .geometries()
            .iter()
            .map(|(id, geometry)| (*id, geometry.clone()))
            .collect();

        doc_state.document.objects.clear();
        doc_state.document.geometries.clear();
        for (object_id, geometry) in geometries {
            let geometry_id = geometry.id();
            let layer_id = doc_state
                .layer_tree
                .all_layers()
                .iter()
                .find(|layer| layer.object_ids.contains(&object_id))
                .map(|layer| layer.id);
            let (stroke, fill, stroke_width) = match &geometry {
                Geometry::Path(path) => (
                    path.stroke.as_ref().map(|s| s.color),
                    path.fill,
                    path.stroke.as_ref().map(|s| s.width).unwrap_or(0.0),
                ),
                Geometry::Shape(shape) => (
                    shape.stroke.as_ref().map(|s| s.color),
                    shape.fill,
                    shape.stroke.as_ref().map(|s| s.width).unwrap_or(0.0),
                ),
                _ => (None, None, 0.0),
            };
            let object_type = match &geometry {
                Geometry::Path(_) => creative_storage::ObjectType::Stroke,
                Geometry::Shape(_) => creative_storage::ObjectType::Shape,
                Geometry::Text(_) => creative_storage::ObjectType::Text,
                Geometry::Image(_) => creative_storage::ObjectType::Image,
                Geometry::Group(_) => creative_storage::ObjectType::Group,
            };

            doc_state.document.geometries.insert(geometry_id, geometry);
            doc_state.document.objects.insert(
                object_id,
                StorageObject {
                    id: object_id,
                    layer_id: layer_id.unwrap_or_else(|| doc_state.layer_tree.root_id()),
                    object_type,
                    transform: Transform2D::IDENTITY,
                    style: creative_storage::ObjectStyle {
                        fill,
                        stroke,
                        stroke_width,
                        opacity: 1.0,
                        blend_mode: BlendMode::Normal,
                    },
                    geometry_id,
                    z_index: 0,
                    visible: true,
                    locked: false,
                },
            );
        }
    }

    /// Save a document
    pub fn save_document(&mut self, document_id: DocumentId) -> Result<(), AppError> {
        let doc_state = self
            .documents
            .get_mut(&document_id)
            .ok_or(AppError::DocumentNotFound(document_id))?;

        Self::sync_document_model(doc_state);

        // Save to default location
        let path = std::env::temp_dir().join(format!("{}.ceng", doc_state.document.meta.name));
        self.storage.save(&path, &doc_state.document)?;

        doc_state.modified = false;

        self.emit_event(AppEvent::DocumentSaved(document_id));

        Ok(())
    }

    /// Save document to specific path
    pub fn save_document_as(
        &mut self,
        document_id: DocumentId,
        path: &std::path::Path,
    ) -> Result<(), AppError> {
        let doc_state = self
            .documents
            .get_mut(&document_id)
            .ok_or(AppError::DocumentNotFound(document_id))?;

        Self::sync_document_model(doc_state);

        self.storage.save(path, &doc_state.document)?;

        doc_state.modified = false;

        self.emit_event(AppEvent::DocumentSaved(document_id));

        Ok(())
    }

    /// Close a document
    pub fn close_document(&mut self, document_id: DocumentId) -> Result<(), AppError> {
        if self.active_document == Some(document_id) {
            self.active_document = None;
        }
        self.documents.remove(&document_id);

        self.emit_event(AppEvent::DocumentClosed(document_id));

        Ok(())
    }

    /// Execute a command on a document
    pub fn execute_command(
        &mut self,
        document_id: DocumentId,
        command: BoxedCommand,
    ) -> Result<AppCommandResult, AppError> {
        let doc_state = self
            .documents
            .get_mut(&document_id)
            .ok_or(AppError::DocumentNotFound(document_id))?;

        // Execute command through history
        let result = doc_state.history.execute(command)?;

        if result.success {
            doc_state.modified = true;
            self.emit_event(AppEvent::DocumentModified(document_id));
        }

        Ok(AppCommandResult {
            command_result: result,
            document_id,
            events: Vec::new(),
        })
    }

    /// Undo the last edit
    pub fn undo(&mut self, document_id: DocumentId) -> Result<(), AppError> {
        let doc_state = self
            .documents
            .get_mut(&document_id)
            .ok_or(AppError::DocumentNotFound(document_id))?;

        Self::undo_edit(doc_state)?;
        self.emit_event(AppEvent::DocumentModified(document_id));
        Ok(())
    }

    /// Redo the last undone edit
    pub fn redo(&mut self, document_id: DocumentId) -> Result<(), AppError> {
        let doc_state = self
            .documents
            .get_mut(&document_id)
            .ok_or(AppError::DocumentNotFound(document_id))?;

        Self::redo_edit(doc_state)?;
        self.emit_event(AppEvent::DocumentModified(document_id));
        Ok(())
    }

    /// Record a reversible edit and invalidate the redo stack
    fn record_edit(doc_state: &mut DocumentState, action: EditAction) {
        const MAX_UNDO: usize = 256;
        doc_state.undo_stack.push(action);
        doc_state.redo_stack.clear();
        if doc_state.undo_stack.len() > MAX_UNDO {
            doc_state.undo_stack.remove(0);
        }
    }

    /// Apply the inverse of the newest edit (undo)
    fn undo_edit(doc_state: &mut DocumentState) -> Result<(), AppError> {
        let action = doc_state
            .undo_stack
            .pop()
            .ok_or(HistoryError::NothingToUndo)?;

        match &action {
            EditAction::AddObject {
                object_id,
                layer_id,
                ..
            } => {
                let _ = doc_state.layer_tree.remove_object(*layer_id, *object_id);
                let _ = doc_state.canvas.remove_geometry(*object_id);
            }
            EditAction::EraseObjects { objects } => {
                for (object_id, layer_id, geometry) in objects {
                    doc_state
                        .canvas
                        .add_geometry(*object_id, geometry.clone(), *layer_id);
                    if let Some(layer_id) = layer_id {
                        let _ = doc_state.layer_tree.add_object(*layer_id, *object_id);
                    }
                }
            }
            EditAction::TransformObjects { before, .. } => {
                for (object_id, geometry) in before {
                    doc_state
                        .canvas
                        .update_geometry(*object_id, geometry.clone());
                }
            }
        }

        doc_state.redo_stack.push(action);
        doc_state.modified = true;
        Ok(())
    }

    /// Re-apply the newest undone edit (redo)
    fn redo_edit(doc_state: &mut DocumentState) -> Result<(), AppError> {
        let action = doc_state
            .redo_stack
            .pop()
            .ok_or(HistoryError::NothingToRedo)?;

        match &action {
            EditAction::AddObject {
                object_id,
                layer_id,
                geometry,
            } => {
                doc_state
                    .canvas
                    .add_geometry(*object_id, geometry.clone(), Some(*layer_id));
                let _ = doc_state.layer_tree.add_object(*layer_id, *object_id);
            }
            EditAction::EraseObjects { objects } => {
                for (object_id, layer_id, _) in objects {
                    if let Some(layer_id) = layer_id {
                        let _ = doc_state.layer_tree.remove_object(*layer_id, *object_id);
                    }
                    let _ = doc_state.canvas.remove_geometry(*object_id);
                }
            }
            EditAction::TransformObjects { after, .. } => {
                for (object_id, geometry) in after {
                    doc_state
                        .canvas
                        .update_geometry(*object_id, geometry.clone());
                }
            }
        }

        doc_state.undo_stack.push(action);
        doc_state.modified = true;
        Ok(())
    }

    /// Handle pointer event
    pub fn handle_pointer_event(
        &mut self,
        document_id: DocumentId,
        event: PointerEvent,
    ) -> Result<(), AppError> {
        let (input_events, _viewport) = {
            let doc_state = self
                .documents
                .get_mut(&document_id)
                .ok_or(AppError::DocumentNotFound(document_id))?;

            // Convert to raw pointer event for input processor
            let raw_event = RawPointerEvent {
                event_type: event.event_type,
                device_type: event.device_type,
                device_id: event.device_id,
                pointer_id: event.pointer_id,
                position: event.position,
                pressure: event.pressure,
                tangential_pressure: event.tangential_pressure,
                tilt_x: event.tilt_x,
                tilt_y: event.tilt_y,
                twist: event.twist,
                altitude_angle: event.altitude_angle,
                azimuth_angle: event.azimuth_angle,
                contact_size: event.contact_size,
                button: event.button,
                buttons: event.buttons,
                modifiers: event.modifiers,
                is_primary: event.is_primary,
            };

            // The raw-event conversion drops the timestamp and the input
            // processor re-stamps wall-clock time. Restore the caller's
            // timestamp so brush velocity dynamics see real (or test) timing:
            // one raw event goes in, so its normalized events share it.
            let source_timestamp = event.timestamp;
            let events: Vec<_> = doc_state
                .input_processor
                .process_pointer_event(raw_event)
                .into_iter()
                .map(|mut e| {
                    if let creative_input::InputEvent::Pointer(p) = &mut e {
                        p.timestamp = source_timestamp;
                    }
                    e
                })
                .collect();

            let viewport = CanvasViewport {
                width: doc_state.renderer.config().width,
                height: doc_state.renderer.config().height,
                scale_factor: doc_state.renderer.config().scale_factor,
            };

            (events, viewport)
        };

        self.process_input_events(document_id, input_events)
    }

    /// Handle a keyboard event through the input pipeline
    pub fn handle_key_event(
        &mut self,
        document_id: DocumentId,
        raw_event: RawKeyEvent,
    ) -> Result<(), AppError> {
        let input_events = {
            let doc_state = self
                .documents
                .get_mut(&document_id)
                .ok_or(AppError::DocumentNotFound(document_id))?;

            doc_state.input_processor.process_key_event(raw_event)
        };

        self.process_input_events(document_id, input_events)
    }

    /// Process normalized input events with scoped document borrows
    fn process_input_events(
        &mut self,
        document_id: DocumentId,
        input_events: Vec<creative_input::InputEvent>,
    ) -> Result<(), AppError> {
        // Process each input event with its own scoped document borrow
        let mut pending_events: Vec<AppEvent> = Vec::new();
        let mut pending_save = false;

        for input_event in input_events {
            let mut doc_state = self
                .documents
                .get_mut(&document_id)
                .ok_or(AppError::DocumentNotFound(document_id))?;

            // Viewport from the renderer configuration
            let viewport = CanvasViewport {
                width: doc_state.renderer.config().width,
                height: doc_state.renderer.config().height,
                scale_factor: doc_state.renderer.config().scale_factor,
            };

            match input_event {
                creative_input::InputEvent::Pointer(ptr_event) => {
                    pending_events.extend(Self::handle_pointer_input(
                        &mut doc_state,
                        ptr_event,
                        viewport,
                    )?);
                }
                creative_input::InputEvent::Gesture(gesture) => {
                    pending_events.extend(Self::handle_gesture(&mut doc_state, gesture, viewport)?);
                }
                creative_input::InputEvent::Key(key_event) => {
                    let (events, save) = Self::handle_key(&mut doc_state, key_event)?;
                    pending_events.extend(events);
                    pending_save |= save;
                }
                creative_input::InputEvent::Text(text) => {
                    Self::handle_text(&mut doc_state, text)?;
                }
                creative_input::InputEvent::Focus(_focused) => {
                    // Handle focus change
                }
            }
        }

        // Perform actions that require the full application state
        if pending_save {
            self.save_document(document_id)?;
        }

        // Emit events after all document borrows are released
        for app_event in pending_events {
            self.emit_event(app_event);
        }

        Ok(())
    }

    /// Sync canvas layer visibility cache from layer tree
    fn sync_layer_visibility(doc_state: &mut DocumentState) {
        let visibility: HashMap<LayerId, bool> = doc_state
            .layer_tree
            .render_layers()
            .iter()
            .map(|layer| (layer.id, layer.visible))
            .collect();
        doc_state.canvas.update_layer_visibility(&visibility);
    }

    /// Handle a normalized pointer input event against the active tool
    fn handle_pointer_input(
        doc_state: &mut DocumentState,
        event: creative_input::PointerEvent,
        viewport: CanvasViewport,
    ) -> Result<Vec<AppEvent>, AppError> {
        let document_id = doc_state.document.meta.id;
        let mut events = Vec::new();

        // Ensure canvas has up-to-date layer visibility for hit-testing
        Self::sync_layer_visibility(doc_state);

        match event.event_type {
            creative_input::PointerEventType::Down => {
                doc_state.canvas.tool_mouse_down(
                    event.position,
                    viewport,
                    event.pressure,
                    event.timestamp,
                );
            }
            creative_input::PointerEventType::Move => {
                doc_state.canvas.tool_mouse_move(
                    event.position,
                    viewport,
                    event.pressure,
                    event.timestamp,
                );
            }
            creative_input::PointerEventType::Up => {
                if let Some(action) = doc_state.canvas.tool_mouse_up(event.position, viewport) {
                    match action {
                        creative_canvas::ToolAction::None
                        | creative_canvas::ToolAction::Pan
                        | creative_canvas::ToolAction::Zoom
                        | creative_canvas::ToolAction::Rotate => {}

                        creative_canvas::ToolAction::SelectSingle => {
                            // The canvas selection was applied during tool_mouse_down;
                            // sync it into the selection manager
                            let ids = doc_state.canvas.selected_objects().to_vec();
                            doc_state.selection.select_objects(ids, false);
                            events.push(AppEvent::SelectionChanged(document_id));
                        }

                        creative_canvas::ToolAction::SelectRect(rect) => {
                            let ids = doc_state.canvas.query_rect(rect);
                            doc_state.canvas.deselect_all();
                            for id in &ids {
                                doc_state.canvas.select_object(*id, true);
                            }
                            doc_state.selection.select_objects(ids, false);
                            events.push(AppEvent::SelectionChanged(document_id));
                        }

                        creative_canvas::ToolAction::DrawStroke {
                            points,
                            pressures,
                            timestamps,
                        } => {
                            // The eraser removes content instead of drawing
                            if matches!(
                                doc_state.canvas.active_tool(),
                                creative_canvas::Tool::Eraser
                            ) {
                                events.extend(Self::slice_at_points(doc_state, &points)?);
                            } else {
                                // Use the active brush preset when available; it
                                // decides width dynamics (pressure/velocity),
                                // hand-drawn wobble, opacity and smoothing.
                                let tool = doc_state.canvas.active_tool();
                                let preset = doc_state
                                    .active_brush
                                    .and_then(|id| doc_state.brush_engine.get_preset(id))
                                    .cloned();
                                let (width, mut color, opacity, hand_drawn) = match &preset {
                                    Some(p) => (p.base_size, p.color, p.opacity, p.hand_drawn),
                                    None => (2.0, Color::BLACK, 1.0, 0.0),
                                };
                                color.a *= opacity.clamp(0.0, 1.0);

                                let mut path = PathGeometry::new();
                                // Real-brush variable width applies to the Pen
                                // finish; Pencil/Brush keep their centreline
                                // finishes (grain / soft underlay) but still get
                                // the hand-drawn wobble.
                                let variable = tool == Tool::Pen
                                    && preset
                                        .as_ref()
                                        .map(|p| p.has_variable_width())
                                        .unwrap_or(false);
                                if variable {
                                    let preset = preset.as_ref().expect("variable implies preset");
                                    let velocities =
                                        Self::normalized_velocities(&points, &timestamps);
                                    let widths = creative_brushes::stroke_widths(
                                        preset,
                                        &pressures,
                                        &velocities,
                                    );
                                    let wobbled =
                                        creative_geometry::hand_drawn_points(&points, hand_drawn);
                                    path.segments = creative_geometry::stroke_outline_segments(
                                        &wobbled, &widths,
                                    );
                                    path.fill = Some(color);
                                    path.stroke = None;
                                } else {
                                    // Fit the raw input points into smooth cubic
                                    // curves, loosened by the hand-drawn setting
                                    path.segments =
                                        creative_geometry::hand_drawn_segments(&points, hand_drawn);
                                    let (finish, width) = match tool {
                                        Tool::Pencil => {
                                            (creative_geometry::StrokeFinish::Pencil, width * 0.7)
                                        }
                                        Tool::Brush => {
                                            (creative_geometry::StrokeFinish::Brush, width * 2.0)
                                        }
                                        _ => (creative_geometry::StrokeFinish::Pen, width),
                                    };
                                    path.stroke = Some(StrokeStyle {
                                        width,
                                        color,
                                        finish,
                                        ..StrokeStyle::default()
                                    });
                                }

                                let (layer_id, layer_events) = Self::get_active_layer(doc_state)?;
                                events.extend(layer_events);

                                let object_id = ObjectId::new();
                                let geometry = Geometry::Path(path);
                                doc_state.canvas.add_geometry(
                                    object_id,
                                    geometry.clone(),
                                    Some(layer_id),
                                );
                                doc_state.layer_tree.add_object(layer_id, object_id)?;
                                Self::record_edit(
                                    doc_state,
                                    EditAction::AddObject {
                                        object_id,
                                        layer_id,
                                        geometry,
                                    },
                                );
                                doc_state.modified = true;

                                events.push(AppEvent::ObjectCreated(document_id, object_id));
                                events.push(AppEvent::DocumentModified(document_id));
                            }
                        }

                        creative_canvas::ToolAction::CreateShape {
                            shape_type,
                            rect,
                            start,
                            end,
                        } => {
                            let mut geometry =
                                Self::create_shape_geometry(shape_type, rect, start, end);

                            // Shapes respond to the active brush: same colour
                            // and width as the pen/pencil/brush would use
                            let (width, color) = doc_state
                                .active_brush
                                .and_then(|id| doc_state.brush_engine.get_preset(id))
                                .map(|preset| (preset.base_size, preset.color))
                                .unwrap_or((2.0, Color::BLACK));
                            let style = StrokeStyle {
                                width,
                                color,
                                ..StrokeStyle::default()
                            };
                            match &mut geometry {
                                Geometry::Shape(shape) => shape.stroke = Some(style),
                                Geometry::Path(path) => path.stroke = Some(style),
                                _ => {}
                            }

                            let (layer_id, layer_events) = Self::get_active_layer(doc_state)?;
                            events.extend(layer_events);

                            let object_id = ObjectId::new();
                            doc_state.canvas.add_geometry(
                                object_id,
                                geometry.clone(),
                                Some(layer_id),
                            );
                            doc_state.layer_tree.add_object(layer_id, object_id)?;
                            Self::record_edit(
                                doc_state,
                                EditAction::AddObject {
                                    object_id,
                                    layer_id,
                                    geometry,
                                },
                            );
                            doc_state.modified = true;

                            events.push(AppEvent::ObjectCreated(document_id, object_id));
                            events.push(AppEvent::DocumentModified(document_id));
                        }

                        creative_canvas::ToolAction::CreateMeasurement { start: _, end: _ } => {
                            // Measurement creation is handled by the precision subsystem
                        }

                        creative_canvas::ToolAction::PickColor(color) => {
                            // Eyedropper: apply the sampled colour to the
                            // active brush so the next strokes use it
                            if let Some(color) = color {
                                // Colour identity only: alpha comes from the
                                // brush's own opacity setting, so picking a
                                // translucent stroke and repainting does not
                                // compound-fade the colour every cycle.
                                let color = Color::new(color.r, color.g, color.b, 1.0);
                                if let Some(brush_id) = doc_state.active_brush {
                                    if let Some(preset) =
                                        doc_state.brush_engine.get_preset_mut(brush_id)
                                    {
                                        preset.color = color;
                                    }
                                }
                                events.push(AppEvent::BrushColorChanged(document_id, color));
                            }
                        }
                    }
                }
            }
            creative_input::PointerEventType::Enter
            | creative_input::PointerEventType::Leave
            | creative_input::PointerEventType::Cancel => {}
        }

        Ok(events)
    }

    /// Handle gesture input
    fn handle_gesture(
        doc_state: &mut DocumentState,
        gesture: creative_input::GestureEvent,
        viewport: CanvasViewport,
    ) -> Result<Vec<AppEvent>, AppError> {
        let document_id = doc_state.document.meta.id;
        match gesture {
            creative_input::GestureEvent::Pan { delta, velocity: _ } => {
                // A single-pointer drag must not pan when a tool operation is
                // in progress (e.g. a pen stroke would have every recorded
                // point collapse onto the same world position, because the
                // camera keeps the cursor over the same point; the Pan tool
                // also pans through its own pointer path and would double up).
                // Pan gestures therefore only apply while no drag is active.
                let drag_in_progress = !matches!(
                    doc_state.canvas.state().tool_state,
                    creative_canvas::ToolState::Idle
                );

                if !drag_in_progress {
                    doc_state.canvas.pan(delta, viewport);
                }
            }
            creative_input::GestureEvent::Zoom { factor, center } => {
                doc_state.canvas.zoom_at(factor, center, viewport);
            }
            creative_input::GestureEvent::Rotate { angle, center } => {
                doc_state.canvas.rotate_at(angle, center, viewport);
            }
            creative_input::GestureEvent::Tap {
                count: _,
                position: _,
            } => {
                // Tap handled by pointer events
            }
            creative_input::GestureEvent::LongPress { position: _ } => {
                // Long press handled by pointer events
            }
            creative_input::GestureEvent::Swipe {
                velocity: _,
                direction: _,
            } => {
                // Could implement swipe navigation
            }
        }
        Ok(vec![AppEvent::ViewportChanged(document_id)])
    }

    /// Handle key input
    fn handle_key(
        doc_state: &mut DocumentState,
        event: creative_input::KeyEvent,
    ) -> Result<(Vec<AppEvent>, bool), AppError> {
        let document_id = doc_state.document.meta.id;
        let mut events = Vec::new();
        let mut save = false;

        if event.state != creative_input::KeyState::Pressed {
            return Ok((events, save));
        }

        // Text tool: while a draft is being typed, keys feed the draft
        // instead of triggering shortcuts
        let editing_text = matches!(
            doc_state.canvas.state().tool_state,
            creative_canvas::ToolState::CreatingText { .. }
        );
        if editing_text {
            if let Some(input) = Self::translate_text_key(&event) {
                if let Some(commit) = doc_state.canvas.text_input(input) {
                    events.extend(Self::commit_text(doc_state, commit)?);
                    events.push(AppEvent::DocumentModified(document_id));
                }
            }
            return Ok((events, save));
        }

        // Handle keyboard shortcuts
        match event.key {
            creative_input::Key::Character('z')
                if event.modifiers.ctrl && !event.modifiers.shift =>
            {
                Self::undo_edit(doc_state)?;
                events.push(AppEvent::DocumentModified(document_id));
            }
            creative_input::Key::Character('z')
                if event.modifiers.ctrl && event.modifiers.shift =>
            {
                Self::redo_edit(doc_state)?;
                events.push(AppEvent::DocumentModified(document_id));
            }
            creative_input::Key::Character('s') if event.modifiers.ctrl => {
                save = true;
            }
            creative_input::Key::Character('a') if event.modifiers.ctrl => {
                let geometries: HashMap<ObjectId, (BoundingBox, Transform2D)> = doc_state
                    .canvas
                    .geometries()
                    .iter()
                    .map(|(id, geom)| {
                        let bbox = geom.bounding_box();
                        let geometry_bbox = BoundingBox::new(bbox.min, bbox.max);
                        (*id, (geometry_bbox, geom.transform()))
                    })
                    .collect();
                doc_state.selection.select_all(&geometries);
                for id in doc_state.selection.selected_ids() {
                    doc_state.canvas.select_object(id, true);
                }
                events.push(AppEvent::SelectionChanged(document_id));
            }
            creative_input::Key::Escape => {
                doc_state.canvas.deselect_all();
                doc_state.selection.deselect_all();
                events.push(AppEvent::SelectionChanged(document_id));
            }
            creative_input::Key::Delete => {
                // Delete selected objects
                let selected = doc_state.selection.selected_ids();
                for obj_id in selected {
                    doc_state.canvas.remove_geometry(obj_id);
                    doc_state.canvas.remove_object_layer(obj_id);
                    // Remove from layer tree
                    for layer_id in doc_state.layer_tree.render_order() {
                        if let Some(layer) = doc_state.layer_tree.get_layer(*layer_id) {
                            if layer.object_ids.contains(&obj_id) {
                                doc_state.layer_tree.remove_object(*layer_id, obj_id)?;
                                break;
                            }
                        }
                    }
                    doc_state.modified = true;
                    events.push(AppEvent::ObjectDeleted(document_id, obj_id));
                }
                events.push(AppEvent::DocumentModified(document_id));
            }
            _ => {}
        }
        Ok((events, save))
    }

    /// Start a transform gesture on the current selection: capture the
    /// selected geometries so ending the gesture can record an undo
    pub fn begin_selection_transform(&mut self, document_id: DocumentId) -> Result<(), AppError> {
        let doc_state = self
            .documents
            .get_mut(&document_id)
            .ok_or(AppError::DocumentNotFound(document_id))?;

        let before = doc_state
            .canvas
            .selected_objects()
            .iter()
            .filter_map(|id| doc_state.canvas.get_geometry(*id).map(|g| (*id, g.clone())))
            .collect();
        doc_state.pending_transform = Some(before);
        Ok(())
    }

    /// Apply a world-space transform to the current selection (bakes into
    /// the geometry data; call within a begin/end pair for undo support)
    pub fn apply_selection_transform(
        &mut self,
        document_id: DocumentId,
        transform: Transform2D,
    ) -> Result<(), AppError> {
        let doc_state = self
            .documents
            .get_mut(&document_id)
            .ok_or(AppError::DocumentNotFound(document_id))?;

        doc_state.canvas.transform_selected(&transform);
        doc_state.modified = true;
        Ok(())
    }

    /// Finish a transform gesture: record an undo action when the
    /// geometries actually changed
    pub fn end_selection_transform(&mut self, document_id: DocumentId) -> Result<(), AppError> {
        let doc_state = self
            .documents
            .get_mut(&document_id)
            .ok_or(AppError::DocumentNotFound(document_id))?;

        let Some(before) = doc_state.pending_transform.take() else {
            return Ok(());
        };
        let after: Vec<(ObjectId, Geometry)> = before
            .iter()
            .filter_map(|(id, _)| doc_state.canvas.get_geometry(*id).map(|g| (*id, g.clone())))
            .collect();
        let changed = before.len() != after.len()
            || before
                .iter()
                .zip(after.iter())
                .any(|((_, b), (_, a))| b.bounding_box() != a.bounding_box());
        if changed {
            Self::record_edit(doc_state, EditAction::TransformObjects { before, after });
        }
        Ok(())
    }

    /// Union bounding box of the current selection (world space)
    pub fn selection_bounds(&self, document_id: DocumentId) -> Result<Option<Rect>, AppError> {
        let doc_state = self
            .documents
            .get(&document_id)
            .ok_or(AppError::DocumentNotFound(document_id))?;
        Ok(doc_state.canvas.selection_bounds())
    }

    /// Import an image: create an ImageGeometry object on the active layer
    ///
    /// The pixel data stays with the caller (desktop side); the engine
    /// only tracks which image (by id) covers which rectangle.
    pub fn add_image_object(
        &mut self,
        document_id: DocumentId,
        image_id: uuid::Uuid,
        rect: Rect,
    ) -> Result<ObjectId, AppError> {
        self.add_image_object_with_pixels(document_id, image_id, rect, Vec::new(), 0, 0)
    }

    /// Import an image with its decoded RGBA8 pixels attached, so it
    /// persists in the document, can be colour-picked for the eyedropper,
    /// and renders after a save/reload without a caller-side cache.
    pub fn add_image_object_with_pixels(
        &mut self,
        document_id: DocumentId,
        image_id: uuid::Uuid,
        rect: Rect,
        rgba: Vec<u8>,
        pixel_width: u32,
        pixel_height: u32,
    ) -> Result<ObjectId, AppError> {
        let doc_state = self
            .documents
            .get_mut(&document_id)
            .ok_or(AppError::DocumentNotFound(document_id))?;

        let (layer_id, layer_events) = Self::get_active_layer(doc_state)?;

        let object_id = ObjectId::new();
        let geometry = Geometry::Image(ImageGeometry::with_pixels(
            image_id,
            rect,
            rgba,
            pixel_width,
            pixel_height,
        ));
        doc_state
            .canvas
            .add_geometry(object_id, geometry.clone(), Some(layer_id));
        doc_state.layer_tree.add_object(layer_id, object_id)?;
        Self::record_edit(
            doc_state,
            EditAction::AddObject {
                object_id,
                layer_id,
                geometry,
            },
        );
        doc_state.modified = true;

        let mut events = layer_events;
        events.push(AppEvent::ObjectCreated(document_id, object_id));
        events.push(AppEvent::DocumentModified(document_id));
        for event in events {
            self.emit_event(event);
        }
        Ok(object_id)
    }

    /// Layer currently holding an object, if known.
    pub fn object_layer(
        &self,
        document_id: DocumentId,
        object_id: ObjectId,
    ) -> Result<Option<LayerId>, AppError> {
        let doc_state = self
            .documents
            .get(&document_id)
            .ok_or(AppError::DocumentNotFound(document_id))?;
        Ok(Self::find_object_layer(doc_state, object_id))
    }

    fn find_object_layer(doc_state: &DocumentState, object_id: ObjectId) -> Option<LayerId> {
        doc_state
            .layer_tree
            .all_layers()
            .iter()
            .find(|layer| layer.object_ids.contains(&object_id))
            .map(|layer| layer.id)
    }

    /// Move an object to another layer (context-menu "Move to layer").
    pub fn move_object_to_layer(
        &mut self,
        document_id: DocumentId,
        object_id: ObjectId,
        new_layer_id: LayerId,
    ) -> Result<(), AppError> {
        let doc_state = self
            .documents
            .get_mut(&document_id)
            .ok_or(AppError::DocumentNotFound(document_id))?;

        if doc_state.layer_tree.get_layer(new_layer_id).is_none() {
            return Err(AppError::DocumentNotFound(document_id));
        }
        let Some(old_layer_id) = Self::find_object_layer(doc_state, object_id) else {
            return Ok(());
        };
        if old_layer_id == new_layer_id {
            return Ok(());
        }
        let _ = doc_state.layer_tree.remove_object(old_layer_id, object_id);
        doc_state.layer_tree.add_object(new_layer_id, object_id)?;
        doc_state.canvas.set_object_layer(object_id, new_layer_id);
        doc_state.modified = true;
        drop(doc_state);
        self.emit_event(AppEvent::DocumentModified(document_id));
        Ok(())
    }

    /// Recolour a vector object (context-menu colour grading). Recorded
    /// as a transform so undo/redo swap the before/after geometry.
    /// Images have no single colour and are left unchanged.
    pub fn set_object_color(
        &mut self,
        document_id: DocumentId,
        object_id: ObjectId,
        color: Color,
    ) -> Result<(), AppError> {
        let doc_state = self
            .documents
            .get_mut(&document_id)
            .ok_or(AppError::DocumentNotFound(document_id))?;

        let Some(before) = doc_state.canvas.geometries().get(&object_id).cloned() else {
            return Ok(());
        };
        let mut after = before.clone();
        let changed = match &mut after {
            Geometry::Path(path) => {
                if path.stroke.is_none() && path.fill.is_none() {
                    false
                } else {
                    if let Some(stroke) = &mut path.stroke {
                        stroke.color = color;
                    }
                    if path.fill.is_some() {
                        path.fill = Some(color);
                    }
                    true
                }
            }
            Geometry::Shape(shape) => {
                if let Some(stroke) = &mut shape.stroke {
                    stroke.color = color;
                }
                if shape.fill.is_some() {
                    shape.fill = Some(color);
                }
                shape.stroke.is_some() || shape.fill.is_some()
            }
            Geometry::Text(text) => {
                text.fill = Some(color);
                true
            }
            _ => false,
        };
        if !changed {
            return Ok(());
        }
        doc_state
            .canvas
            .add_geometry(object_id, after.clone(), None);
        Self::record_edit(
            doc_state,
            EditAction::TransformObjects {
                before: vec![(object_id, before)],
                after: vec![(object_id, after)],
            },
        );
        doc_state.modified = true;
        drop(doc_state);
        self.emit_event(AppEvent::DocumentModified(document_id));
        Ok(())
    }

    /// Delete an object (context-menu Delete), undoable via EraseObjects.
    pub fn delete_object(
        &mut self,
        document_id: DocumentId,
        object_id: ObjectId,
    ) -> Result<(), AppError> {
        let doc_state = self
            .documents
            .get_mut(&document_id)
            .ok_or(AppError::DocumentNotFound(document_id))?;

        let layer_id = Self::find_object_layer(doc_state, object_id);
        if let Some(geometry) = doc_state.canvas.remove_geometry(object_id) {
            doc_state.canvas.remove_object_layer(object_id);
            doc_state.canvas.deselect_object(object_id);
            if let Some(layer_id) = layer_id {
                let _ = doc_state.layer_tree.remove_object(layer_id, object_id);
            }
            Self::record_edit(
                doc_state,
                EditAction::EraseObjects {
                    objects: vec![(object_id, layer_id, geometry)],
                },
            );
            doc_state.modified = true;
            drop(doc_state);
            self.emit_event(AppEvent::ObjectDeleted(document_id, object_id));
            self.emit_event(AppEvent::DocumentModified(document_id));
        }
        Ok(())
    }

    /// Translate a key event into input for the text tool's draft
    fn translate_text_key(event: &creative_input::KeyEvent) -> Option<creative_canvas::TextInput> {
        match event.key {
            creative_input::Key::Enter => Some(creative_canvas::TextInput::Enter),
            creative_input::Key::Backspace => Some(creative_canvas::TextInput::Backspace),
            creative_input::Key::Escape => Some(creative_canvas::TextInput::Escape),
            creative_input::Key::Space => Some(creative_canvas::TextInput::Char(' ')),
            creative_input::Key::Character(c) if !event.modifiers.ctrl => {
                Some(creative_canvas::TextInput::Char(c))
            }
            _ => None,
        }
    }

    /// Create a text object from a committed text draft
    fn commit_text(
        doc_state: &mut DocumentState,
        commit: creative_canvas::TextCommit,
    ) -> Result<Vec<AppEvent>, AppError> {
        let document_id = doc_state.document.meta.id;
        let mut events = Vec::new();

        // Text takes the active brush colour; its size scales with the
        // brush width (clamped so tiny brushes still give readable text)
        let (width, color) = doc_state
            .active_brush
            .and_then(|id| doc_state.brush_engine.get_preset(id))
            .map(|preset| (preset.base_size, preset.color))
            .unwrap_or((2.0, Color::BLACK));

        let mut text = TextGeometry::new(commit.content, commit.position);
        text.fill = Some(color);
        text.font_size = (width * 3.0).max(16.0);

        let (layer_id, layer_events) = Self::get_active_layer(doc_state)?;
        events.extend(layer_events);

        let object_id = ObjectId::new();
        let geometry = Geometry::Text(text);
        doc_state
            .canvas
            .add_geometry(object_id, geometry.clone(), Some(layer_id));
        doc_state.layer_tree.add_object(layer_id, object_id)?;
        Self::record_edit(
            doc_state,
            EditAction::AddObject {
                object_id,
                layer_id,
                geometry,
            },
        );
        doc_state.modified = true;

        events.push(AppEvent::ObjectCreated(document_id, object_id));
        Ok(events)
    }

    /// Handle text input
    fn handle_text(_doc_state: &mut DocumentState, _text: String) -> Result<(), AppError> {
        // Text input for text tool
        Ok(())
    }

    /// Create shape geometry
    fn create_shape_geometry(
        shape_type: creative_canvas::ShapeTool,
        rect: Rect,
        start: Option<Point2>,
        end: Option<Point2>,
    ) -> Geometry {
        match shape_type {
            creative_canvas::ShapeTool::Rectangle => {
                let shape = ShapeGeometry::new(ShapeType::Rectangle, rect);
                Geometry::Shape(shape)
            }
            creative_canvas::ShapeTool::Ellipse => {
                let shape = ShapeGeometry::new(ShapeType::Ellipse, rect);
                Geometry::Shape(shape)
            }
            creative_canvas::ShapeTool::Line => {
                // For lines, use the actual drag endpoints if provided to preserve direction
                let p1 = start.unwrap_or(rect.min);
                let p2 = end.unwrap_or(rect.max);
                let mut path = PathGeometry::new();
                path.segments.push(PathSegment::MoveTo(p1));
                path.segments.push(PathSegment::LineTo(p2));
                Geometry::Path(path)
            }
            creative_canvas::ShapeTool::Polygon => {
                let shape = ShapeGeometry::new(ShapeType::Polygon { sides: 6 }, rect);
                Geometry::Shape(shape)
            }
            creative_canvas::ShapeTool::Path => {
                let mut path = PathGeometry::new();
                path.segments.push(PathSegment::MoveTo(rect.min));
                path.segments
                    .push(PathSegment::LineTo(Point2::new(rect.max.x, rect.min.y)));
                path.segments.push(PathSegment::LineTo(rect.max));
                path.segments
                    .push(PathSegment::LineTo(Point2::new(rect.min.x, rect.max.y)));
                path.segments.push(PathSegment::ClosePath);
                Geometry::Path(path)
            }
        }
    }

    /// Get active layer ID (create one if none exists)
    fn get_active_layer(
        doc_state: &mut DocumentState,
    ) -> Result<(LayerId, Vec<AppEvent>), AppError> {
        let document_id = doc_state.document.meta.id;

        // Prefer the layer the user selected in the layers panel
        if let Some(layer_id) = doc_state.active_layer {
            if doc_state.layer_tree.get_layer(layer_id).is_some() {
                return Ok((layer_id, Vec::new()));
            }
            doc_state.active_layer = None;
        }

        let root = doc_state.layer_tree.root_id();
        let children = doc_state.layer_tree.children(root);

        // Photoshop-like default: unselected new content lands on the
        // TOPMOST layer (children are bottom→top), and that choice sticks.
        if let Some(layer_id) = children.last() {
            let layer_id = *layer_id;
            doc_state.active_layer = Some(layer_id);
            Ok((layer_id, Vec::new()))
        } else {
            // Create a default layer with a unique sequential name
            let layer_id = doc_state
                .layer_tree
                .add_layer(root, Self::unique_layer_name(doc_state))?;
            doc_state.active_layer = Some(layer_id);
            Ok((layer_id, vec![AppEvent::LayerAdded(document_id, layer_id)]))
        }
    }

    /// Next free "Layer N" name for the document
    fn unique_layer_name(doc_state: &DocumentState) -> String {
        let next = doc_state
            .layer_tree
            .all_layers()
            .iter()
            .filter_map(|layer| {
                layer
                    .name
                    .strip_prefix("Layer ")
                    .and_then(|n| n.parse::<u32>().ok())
            })
            .max()
            .unwrap_or(0)
            + 1;
        format!("Layer {}", next)
    }

    /// Set the layer new content is added to
    pub fn set_active_layer(
        &mut self,
        document_id: DocumentId,
        layer_id: LayerId,
    ) -> Result<(), AppError> {
        let doc_state = self
            .documents
            .get_mut(&document_id)
            .ok_or(AppError::DocumentNotFound(document_id))?;
        doc_state
            .layer_tree
            .get_layer(layer_id)
            .ok_or(AppError::LayerError(creative_layers::LayerError::NotFound(
                layer_id,
            )))?;
        doc_state.active_layer = Some(layer_id);
        Ok(())
    }

    /// Erase objects touched by an eraser drag path.
    ///
    /// Samples along the polyline and deletes every object hit. Objects are
    /// removed from the canvas and from their layer (whole-object erase;
    /// partial vector slicing is a later feature).
    /// Per-point speed normalized to `0.0..=1.0` (still → fast), from the
    /// stroke samples' world positions and timestamps. 1200 world
    /// units/second counts as full speed — fast enough that ordinary
    /// flicks register, slow enough that deliberate lines stay calm.
    fn normalized_velocities(points: &[Point2], timestamps: &[u64]) -> Vec<f32> {
        (0..points.len())
            .map(|i| {
                if i == 0 || i >= timestamps.len() {
                    return 0.0;
                }
                let dt_ms = timestamps[i].saturating_sub(timestamps[i - 1]);
                if dt_ms == 0 {
                    return 0.0;
                }
                let dist = points[i].distance_to(points[i - 1]);
                ((dist / dt_ms as f64) * 1000.0 / 1200.0).clamp(0.0, 1.0) as f32
            })
            .collect()
    }

    /// Slice eraser (Concepts "Slice"): cuts centreline strokes where the
    /// eraser path crosses them, keeping the remaining runs as edited
    /// geometry. Filled-outline strokes, shapes, text and images still
    /// erase whole-object (documented v1 limitation).
    fn slice_at_points(
        doc_state: &mut DocumentState,
        points: &[Point2],
    ) -> Result<Vec<AppEvent>, AppError> {
        let document_id = doc_state.document.meta.id;
        let radius = doc_state
            .active_brush
            .and_then(|id| doc_state.brush_engine.get_preset(id))
            .map(|preset| (preset.base_size as f64 / 2.0).max(2.0))
            .unwrap_or(2.0);
        let tolerance = (radius * 2.0).max(5.0);

        let mut hit: Vec<ObjectId> = Vec::new();
        for point in points {
            for id in doc_state.canvas.query_point(*point, tolerance) {
                if !hit.contains(&id) {
                    hit.push(id);
                }
            }
        }

        let mut events = Vec::new();
        let mut erased: Vec<(ObjectId, Option<LayerId>, Geometry)> = Vec::new();

        for object_id in hit {
            let Some(geometry) = doc_state.canvas.geometries().get(&object_id).cloned() else {
                continue;
            };
            let layer_id = Self::find_object_layer(doc_state, object_id);

            let sliceable = match &geometry {
                Geometry::Path(path) => path.stroke.is_some(),
                _ => false,
            };
            if !sliceable {
                erased.push((object_id, layer_id, geometry));
                continue;
            }

            let Geometry::Path(path) = &geometry else {
                unreachable!()
            };
            let flat = flatten_segments(&path.segments);
            let runs = slice_polyline(&flat, points, radius);
            if runs.len() == 1 && runs[0].len() == flat.len() {
                continue; // eraser never touched this stroke
            }
            if runs.is_empty() {
                erased.push((object_id, layer_id, geometry));
                continue;
            }

            // First run reuses the object id (one undoable transform);
            // extra runs become new objects.
            let mut runs_iter = runs.into_iter();
            let first_run = runs_iter.next().expect("non-empty runs");
            let mut first_path = path.clone();
            first_path.segments = smooth_segments(&first_run);
            let first_geometry = Geometry::Path(first_path);
            doc_state
                .canvas
                .add_geometry(object_id, first_geometry.clone(), None);
            Self::record_edit(
                doc_state,
                EditAction::TransformObjects {
                    before: vec![(object_id, geometry.clone())],
                    after: vec![(object_id, first_geometry)],
                },
            );
            for run in runs_iter {
                let mut extra = path.clone();
                extra.segments = smooth_segments(&run);
                let extra_geometry = Geometry::Path(extra);
                let new_id = ObjectId::new();
                doc_state
                    .canvas
                    .add_geometry(new_id, extra_geometry.clone(), layer_id);
                if let Some(layer_id) = layer_id {
                    let _ = doc_state.layer_tree.add_object(layer_id, new_id);
                }
                Self::record_edit(
                    doc_state,
                    EditAction::AddObject {
                        object_id: new_id,
                        layer_id: layer_id.unwrap_or(doc_state.layer_tree.root_id()),
                        geometry: extra_geometry,
                    },
                );
                events.push(AppEvent::ObjectCreated(document_id, new_id));
            }
            doc_state.modified = true;
        }

        for (object_id, layer_id, geometry) in &erased {
            doc_state.canvas.remove_geometry(*object_id);
            doc_state.canvas.remove_object_layer(*object_id);
            doc_state.canvas.deselect_object(*object_id);
            if let Some(layer_id) = layer_id {
                let _ = doc_state.layer_tree.remove_object(*layer_id, *object_id);
            }
            events.push(AppEvent::ObjectDeleted(document_id, *object_id));
        }
        if !erased.is_empty() {
            Self::record_edit(doc_state, EditAction::EraseObjects { objects: erased });
            doc_state.modified = true;
        }
        if !events.is_empty() {
            events.push(AppEvent::DocumentModified(document_id));
        }
        Ok(events)
    }

    fn erase_at_points(
        doc_state: &mut DocumentState,
        points: &[Point2],
    ) -> Result<Vec<AppEvent>, AppError> {
        let document_id = doc_state.document.meta.id;
        let radius = doc_state
            .active_brush
            .and_then(|id| doc_state.brush_engine.get_preset(id))
            .map(|preset| preset.base_size as f64 / 2.0)
            .unwrap_or(2.0);
        let tolerance = (radius * 2.0).max(5.0);

        let mut hit: Vec<ObjectId> = Vec::new();
        for point in points {
            for id in doc_state.canvas.query_point(*point, tolerance) {
                if !hit.contains(&id) {
                    hit.push(id);
                }
            }
        }

        let mut events = Vec::new();
        let mut erased: Vec<(ObjectId, Option<LayerId>, Geometry)> = Vec::new();
        for object_id in hit {
            // Find the layer that holds the object
            let layer_ids: Vec<LayerId> = doc_state
                .layer_tree
                .all_layers()
                .iter()
                .map(|l| l.id)
                .collect();
            let mut holding_layer = None;
            for layer_id in layer_ids {
                if let Some(layer) = doc_state.layer_tree.get_layer(layer_id) {
                    if layer.object_ids.contains(&object_id) {
                        holding_layer = Some(layer_id);
                        break;
                    }
                }
            }
            if let Some(geometry) = doc_state.canvas.remove_geometry(object_id) {
                doc_state.canvas.remove_object_layer(object_id);
                if let Some(layer_id) = holding_layer {
                    let _ = doc_state.layer_tree.remove_object(layer_id, object_id);
                }
                doc_state.modified = true;
                events.push(AppEvent::ObjectDeleted(document_id, object_id));
                erased.push((object_id, holding_layer, geometry));
            }
        }
        if !erased.is_empty() {
            Self::record_edit(doc_state, EditAction::EraseObjects { objects: erased });
            events.push(AppEvent::DocumentModified(document_id));
        }
        Ok(events)
    }

    /// Check and trigger autosave
    pub fn check_autosave(&mut self, document_id: DocumentId) -> Result<(), AppError> {
        let should_autosave = {
            let doc_state = self
                .documents
                .get(&document_id)
                .ok_or(AppError::DocumentNotFound(document_id))?;

            doc_state.modified
                && doc_state.last_autosave.elapsed().as_secs() >= self.config.autosave_interval_secs
        };

        if should_autosave {
            // Trigger autosave in background
            self.emit_event(AppEvent::AutosaveTriggered);

            if let Some(doc_state) = self.documents.get_mut(&document_id) {
                doc_state.last_autosave = std::time::Instant::now();
            }
        }

        Ok(())
    }

    /// Render a document
    pub fn render(
        &mut self,
        document_id: DocumentId,
    ) -> Result<creative_renderer::RenderStats, AppError> {
        let doc_state = self
            .documents
            .get_mut(&document_id)
            .ok_or(AppError::DocumentNotFound(document_id))?;

        // Build render items from canvas geometries
        let mut render_items = Vec::new();

        // Get layer render info with effective properties
        let render_layers = doc_state.layer_tree.render_layers();

        // Build a map from object_id to layer info for quick lookup
        let mut object_to_layer = HashMap::new();
        for layer in &render_layers {
            for obj_id in &layer.object_ids {
                object_to_layer.insert(
                    *obj_id,
                    (
                        layer.visible,
                        layer.opacity,
                        layer.blend_mode,
                        layer.world_transform,
                        layer.locked,
                    ),
                );
            }
        }

        for (object_id, geometry) in doc_state.canvas.geometries() {
            // Check if object is on a visible layer
            let (visible, opacity, blend_mode, world_transform, _locked) = object_to_layer
                .get(object_id)
                .copied()
                .unwrap_or((true, 1.0, BlendMode::Normal, Transform2D::IDENTITY, false));

            if !visible {
                continue;
            }

            // Determine render layer
            let render_layer = RenderLayerType::DocumentContent;

            // Get fill and stroke from geometry if available
            let (fill, stroke) = match geometry {
                creative_geometry::Geometry::Shape(s) => (s.fill, s.stroke.clone()),
                creative_geometry::Geometry::Path(p) => (p.fill, p.stroke.clone()),
                _ => (None, None),
            };

            // Convert BoundingBox from creative_geometry
            let bbox = geometry.bounding_box();
            let geometry_bbox = BoundingBox::new(bbox.min, bbox.max);

            // Create render item
            let item = RenderItem {
                object_id: *object_id,
                geometry_id: geometry.id(),
                layer: render_layer,
                z_index: 0,
                bounding_box: geometry_bbox,
                transform: world_transform,
                fill,
                stroke,
                opacity,
                blend_mode,
                clip_rect: None,
                is_selected: doc_state.selection.is_selected(*object_id),
                is_hovered: doc_state.canvas.state().hovered_object == Some(*object_id),
            };

            render_items.push(item);
        }

        // Create viewport for renderer
        let viewport = Viewport::new(
            doc_state.renderer.config().width,
            doc_state.renderer.config().height,
            doc_state.renderer.config().scale_factor,
            doc_state.canvas.camera().clone(),
        );

        // Render using the renderer
        let stats = doc_state.renderer.render(&viewport, &render_items, None)?;

        Ok(stats)
    }

    /// Resize renderer viewport
    pub fn resize(
        &mut self,
        document_id: DocumentId,
        width: u32,
        height: u32,
        scale_factor: f32,
    ) -> Result<(), AppError> {
        let doc_state = self
            .documents
            .get_mut(&document_id)
            .ok_or(AppError::DocumentNotFound(document_id))?;

        doc_state.renderer.resize(width, height, scale_factor)?;

        self.emit_event(AppEvent::ViewportChanged(document_id));
        Ok(())
    }

    /// Set active tool
    pub fn set_tool(&mut self, document_id: DocumentId, tool: Tool) -> Result<(), AppError> {
        let doc_state = self
            .documents
            .get_mut(&document_id)
            .ok_or(AppError::DocumentNotFound(document_id))?;

        doc_state.canvas.state_mut().active_tool = tool;
        doc_state.canvas.state_mut().tool_state = ToolState::Idle;

        self.emit_event(AppEvent::ToolChanged(document_id, tool));
        Ok(())
    }

    /// Set active brush
    pub fn set_brush(
        &mut self,
        document_id: DocumentId,
        brush_id: BrushId,
    ) -> Result<(), AppError> {
        let doc_state = self
            .documents
            .get_mut(&document_id)
            .ok_or(AppError::DocumentNotFound(document_id))?;

        doc_state.brush_engine.set_brush(brush_id)?;
        doc_state.active_brush = Some(brush_id);
        // The preset's smoothing drives the canvas live stroke filter, so
        // switching brushes changes how the next stroke feels.
        if let Some(preset) = doc_state.brush_engine.get_preset(brush_id) {
            let smoothing = preset.smoothing;
            doc_state.canvas.set_stroke_smoothing(smoothing);
        }
        Ok(())
    }

    /// Update the hand-drawn wobble of the active brush (0.0 ruled → 1.0 loose sketch)
    pub fn set_brush_hand_drawn(
        &mut self,
        document_id: DocumentId,
        amount: f32,
    ) -> Result<(), AppError> {
        let doc_state = self
            .documents
            .get_mut(&document_id)
            .ok_or(AppError::DocumentNotFound(document_id))?;

        if let Some(brush_id) = doc_state.active_brush {
            if let Some(preset) = doc_state.brush_engine.get_preset_mut(brush_id) {
                preset.hand_drawn = amount.clamp(0.0, 1.0);
            }
        }
        Ok(())
    }

    /// Update stroke smoothing of the active brush (0.0 raw → 1.0 very straight)
    pub fn set_brush_smoothing(
        &mut self,
        document_id: DocumentId,
        smoothing: f32,
    ) -> Result<(), AppError> {
        let doc_state = self
            .documents
            .get_mut(&document_id)
            .ok_or(AppError::DocumentNotFound(document_id))?;

        let smoothing = smoothing.clamp(0.0, 1.0);
        if let Some(brush_id) = doc_state.active_brush {
            if let Some(preset) = doc_state.brush_engine.get_preset_mut(brush_id) {
                preset.smoothing = smoothing;
            }
        }
        doc_state.canvas.set_stroke_smoothing(smoothing);
        Ok(())
    }

    /// Update the size of the active brush
    pub fn set_brush_size(&mut self, document_id: DocumentId, size: f32) -> Result<(), AppError> {
        let doc_state = self
            .documents
            .get_mut(&document_id)
            .ok_or(AppError::DocumentNotFound(document_id))?;

        if let Some(brush_id) = doc_state.active_brush {
            if let Some(preset) = doc_state.brush_engine.get_preset_mut(brush_id) {
                preset.base_size = size;
            }
        }
        Ok(())
    }

    /// Update the colour of the active brush
    pub fn set_brush_color(
        &mut self,
        document_id: DocumentId,
        color: Color,
    ) -> Result<(), AppError> {
        let doc_state = self
            .documents
            .get_mut(&document_id)
            .ok_or(AppError::DocumentNotFound(document_id))?;

        if let Some(brush_id) = doc_state.active_brush {
            if let Some(preset) = doc_state.brush_engine.get_preset_mut(brush_id) {
                preset.color = color;
            }
        }
        Ok(())
    }

    /// Update the opacity of the active brush
    pub fn set_brush_opacity(
        &mut self,
        document_id: DocumentId,
        opacity: f32,
    ) -> Result<(), AppError> {
        let doc_state = self
            .documents
            .get_mut(&document_id)
            .ok_or(AppError::DocumentNotFound(document_id))?;

        if let Some(brush_id) = doc_state.active_brush {
            if let Some(preset) = doc_state.brush_engine.get_preset_mut(brush_id) {
                preset.opacity = opacity.clamp(0.0, 1.0);
            }
        }
        Ok(())
    }

    /// Get list of available brushes
    pub fn list_brushes(&self, document_id: DocumentId) -> Result<Vec<&BrushPreset>, AppError> {
        let doc_state = self
            .documents
            .get(&document_id)
            .ok_or(AppError::DocumentNotFound(document_id))?;

        Ok(doc_state.brush_engine.list_presets())
    }

    /// Update application (call regularly for autosave, etc.)
    pub fn update(&mut self) -> Result<(), AppError> {
        // Check autosave for all modified documents
        let doc_ids: Vec<_> = self.documents.keys().copied().collect();
        for doc_id in doc_ids {
            if let Some(doc_state) = self.documents.get(&doc_id) {
                if doc_state.modified
                    && doc_state.last_autosave.elapsed().as_secs()
                        >= self.config.autosave_interval_secs
                {
                    // Try to autosave
                    if let Err(e) = self.save_document(doc_id) {
                        warn!("Autosave failed for document {}: {}", doc_id, e);
                        self.emit_event(AppEvent::Error(format!("Autosave failed: {}", e)));
                    }
                }
            }
        }

        Ok(())
    }

    /// Emit an application event
    fn emit_event(&self, event: AppEvent) {
        let _ = self.event_tx.send(event);
    }
}

impl Default for Application {
    fn default() -> Self {
        Self::new(AppConfig::default()).expect("Failed to create default application")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_application_creation() {
        let app = Application::new(AppConfig::default());
        assert!(app.is_ok());
    }

    #[test]
    fn test_create_document() {
        let mut app = Application::new(AppConfig::default()).unwrap();
        let doc_id = app.create_document("Test Document", None).unwrap();

        assert!(app.document(doc_id).is_some());
        assert_eq!(app.active_document(), Some(doc_id));
    }

    #[test]
    fn test_multiple_documents() {
        let mut app = Application::new(AppConfig::default()).unwrap();
        let doc1 = app.create_document("Doc 1", None).unwrap();
        let doc2 = app.create_document("Doc 2", None).unwrap();

        assert_eq!(app.document_ids().len(), 2);
        assert!(app.document(doc1).is_some());
        assert!(app.document(doc2).is_some());
    }

    #[test]
    fn test_switch_active_document() {
        let mut app = Application::new(AppConfig::default()).unwrap();
        let _doc1 = app.create_document("Doc 1", None).unwrap();
        let doc2 = app.create_document("Doc 2", None).unwrap();

        app.set_active_document(doc2).unwrap();
        assert_eq!(app.active_document(), Some(doc2));
    }
}

/// Sample path segments into a flat polyline (cubics sampled at 10 steps).
fn flatten_segments(segments: &[PathSegment]) -> Vec<Point2> {
    let mut out: Vec<Point2> = Vec::new();
    let mut current = Point2::new(0.0, 0.0);
    for segment in segments {
        match segment {
            PathSegment::MoveTo(p) => {
                out.push(*p);
                current = *p;
            }
            PathSegment::LineTo(p) => {
                out.push(*p);
                current = *p;
            }
            PathSegment::CubicTo(c1, c2, end) => {
                let start = current;
                for i in 1..=10 {
                    let t = i as f64 / 10.0;
                    let u = 1.0 - t;
                    let x = u * u * u * start.x
                        + 3.0 * u * u * t * c1.x
                        + 3.0 * u * t * t * c2.x
                        + t * t * t * end.x;
                    let y = u * u * u * start.y
                        + 3.0 * u * u * t * c1.y
                        + 3.0 * u * t * t * c2.y
                        + t * t * t * end.y;
                    out.push(Point2::new(x, y));
                }
                current = *end;
            }
            PathSegment::ClosePath => {
                if let Some(first) = out.first().copied() {
                    out.push(first);
                }
            }
        }
    }
    out
}

/// Split a polyline into the runs that survive an eraser path: points
/// within `radius` of any eraser segment are cut out.
fn slice_polyline(polyline: &[Point2], eraser: &[Point2], radius: f64) -> Vec<Vec<Point2>> {
    let mut runs: Vec<Vec<Point2>> = Vec::new();
    let mut current_run: Vec<Point2> = Vec::new();
    for point in polyline {
        if distance_to_polyline(*point, eraser) > radius {
            current_run.push(*point);
        } else if current_run.len() >= 2 {
            runs.push(std::mem::take(&mut current_run));
        } else {
            current_run.clear();
        }
    }
    if current_run.len() >= 2 {
        runs.push(current_run);
    }
    runs
}

fn distance_to_polyline(point: Point2, polyline: &[Point2]) -> f64 {
    if polyline.is_empty() {
        return f64::INFINITY;
    }
    if polyline.len() == 1 {
        return point.distance_to(polyline[0]);
    }
    polyline
        .windows(2)
        .map(|seg| distance_to_segment(point, seg[0], seg[1]))
        .fold(f64::INFINITY, f64::min)
}

fn distance_to_segment(point: Point2, a: Point2, b: Point2) -> f64 {
    let ab = (b.x - a.x, b.y - a.y);
    let len2 = ab.0 * ab.0 + ab.1 * ab.1;
    let t = if len2 <= f64::EPSILON {
        0.0
    } else {
        (((point.x - a.x) * ab.0 + (point.y - a.y) * ab.1) / len2).clamp(0.0, 1.0)
    };
    let proj = Point2::new(a.x + ab.0 * t, a.y + ab.1 * t);
    point.distance_to(proj)
}
