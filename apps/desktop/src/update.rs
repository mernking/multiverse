//! Message handling (update) for the Creative Engine desktop shell.

use creative_domain::Point2;
use creative_input::{
    InputDeviceType, Modifiers, PointerButton, PointerEvent, PointerEventType, RawKeyEvent,
    KeyState,
};

use crate::message::{GizmoMsg, Message, PointerMsg};
use crate::state::{AppState, GizmoDrag, GizmoMode};

/// Update the application state in response to a message
pub fn update(state: &mut AppState, message: Message) {
    let Some(document) = state.document else {
        return;
    };

    match message {
        Message::Pointer(pointer) => {
            sync_viewport(state, document);

            let event = pointer_event(pointer);
            if let Err(e) = state.engine.handle_pointer_event(document, event) {
                state.status = format!("Error: {e}");
            }
            // The eyedropper can change the active brush colour; keep the
            // UI mirror in sync with the engine
            sync_brush(state, document);
        }
        Message::ViewportResized { width, height } => {
            state.canvas_size = (width, height);
            let _ = state.engine.resize(document, width as u32, height as u32, 1.0);
        }
        Message::Gizmo(gizmo) => handle_gizmo(state, document, gizmo),
        Message::Tool(tool) => {
            state.active_tool = tool;
            // Concepts closes the wheel after picking a tool
            state.wheel_open = false;
            let _ = state.engine.set_tool(document, tool);
        }
        Message::Color(color) => {
            state.brush_color = color;
            let _ = state.engine.set_brush_color(document, color);
        }
        Message::BrushSize(size) => {
            state.brush_size = size;
            let _ = state.engine.set_brush_size(document, size);
        }
        Message::Undo => {
            if let Err(e) = state.engine.undo(document) {
                state.status = format!("Undo: {e}");
            }
        }
        Message::Redo => {
            if let Err(e) = state.engine.redo(document) {
                state.status = format!("Redo: {e}");
            }
        }
        Message::Save => match state.engine.save_document(document) {
            Ok(()) => state.status = String::from("Saved"),
            Err(e) => state.status = format!("Save failed: {e}"),
        },
        Message::ZoomIn => zoom(state, document, 1.25),
        Message::ZoomOut => zoom(state, document, 0.8),
        Message::ResetView => {
            if let Some(doc_state) = state.engine.document_mut(document) {
                doc_state.canvas.reset_view();
            }
        }
        Message::FitAll => {
            let vp = viewport(state);
            if let Some(doc_state) = state.engine.document_mut(document) {
                doc_state.canvas.fit_all(vp);
            }
        }
        Message::ToggleLayersPanel => {
            state.layers_panel_open = !state.layers_panel_open;
        }
        Message::SelectLayer(layer_id) => {
            state.active_layer = Some(layer_id);
            if let Some(doc_state) = state.engine.document_mut(document) {
                doc_state.active_layer = Some(layer_id);
            }
        }
        Message::ToggleGrid => {
            if let Some(doc_state) = state.engine.document_mut(document) {
                let show = doc_state.canvas.show_grid();
                doc_state.canvas.set_show_grid(!show);
            }
        }
        Message::TogglePalette => {
            state.palette_open = !state.palette_open;
        }
        Message::WheelPage(page) => {
            state.wheel_page = page;
        }
        Message::WheelPress => {
            state.wheel_drag = Some(crate::state::WheelDrag {
                start: None,
                origin: state.wheel_pos,
                moved: false,
            });
        }
        Message::WheelDrag(x, y) => {
            if let Some(drag) = &mut state.wheel_drag {
                let (sx, sy) = match drag.start {
                    Some(start) => start,
                    None => {
                        drag.start = Some((x, y));
                        return;
                    }
                };
                let (dx, dy) = (x - sx, y - sy);
                if !drag.moved && dx.hypot(dy) < 6.0 {
                    return;
                }
                drag.moved = true;
                // Keep the wheel (and its slots) clear of the top bar
                const MIN_CX: f32 = 70.0;
                const MIN_CY: f32 = 96.0;
                let cx = (drag.origin.0 + dx).max(MIN_CX);
                let cy = (drag.origin.1 + dy).max(MIN_CY);
                state.wheel_pos = (cx, cy);
            }
        }
        Message::WheelRelease => {
            if let Some(drag) = state.wheel_drag.take() {
                if !drag.moved {
                    // A plain click on the hub toggles the wheel
                    state.wheel_open = !state.wheel_open;
                }
            }
        }
        Message::ToggleLayerVisible(layer_id) => {
            if let Some(doc_state) = state.engine.document_mut(document) {
                let visible = doc_state
                    .layer_tree
                    .get_layer(layer_id)
                    .map(|layer| layer.visible)
                    .unwrap_or(true);
                let _ = doc_state
                    .layer_tree
                    .set_visibility(layer_id, !visible);
            }
        }
        Message::AddLayer => {
            if let Some(doc_state) = state.engine.document_mut(document) {
                let root = doc_state.layer_tree.root_id();

                // Number every new layer sequentially: find the highest
                // "Layer N" already in use and add one, then keep bumping
                // until the name is genuinely free (no duplicate errors).
                let mut next = doc_state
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
                let mut name = format!("Layer {}", next);
                while doc_state.layer_tree.all_layers().iter().any(|l| l.name == name) {
                    next += 1;
                    name = format!("Layer {}", next);
                }

                match doc_state.layer_tree.add_layer(root, name) {
                    Ok(layer_id) => {
                        doc_state.active_layer = Some(layer_id);
                        state.active_layer = Some(layer_id);
                    }
                    Err(e) => state.status = format!("Add layer failed: {e}"),
                }
            }
        }
        Message::Key {
            key,
            pressed,
            ctrl,
            shift,
            alt,
            meta,
        } => {
            let raw = RawKeyEvent {
                key,
                physical_key: None,
                state: if pressed {
                    KeyState::Pressed
                } else {
                    KeyState::Released
                },
                modifiers: Modifiers {
                    shift,
                    ctrl,
                    alt,
                    meta,
                    super_key: false,
                },
                repeat: false,
            };

            if let Err(e) = state.engine.handle_key_event(document, raw) {
                state.status = format!("Key: {e}");
            }
        }
    }
}

/// Handle a transform-gizmo gesture (press → drag → release)
fn handle_gizmo(state: &mut AppState, document: creative_domain::DocumentId, gizmo: GizmoMsg) {
    match gizmo {
        GizmoMsg::Press { mode, position } => {
            let Some(doc_state) = state.engine.document(document) else {
                return;
            };
            let Some(bounds) = doc_state.canvas.selection_bounds() else {
                return;
            };
            let vp = viewport(state);
            let world = doc_state.canvas.screen_to_world(position, vp);
            let pivot = bounds.center();
            let angle = (world.y - pivot.y).atan2(world.x - pivot.x);
            let drag = GizmoDrag {
                mode,
                last: world,
                pivot,
                // Scale reference: distance to the grabbed corner at press
                start_dist: world.distance_to(pivot).max(1.0e-3),
                start_angle: angle,
            };
            state.gizmo_drag = Some(drag);
            let _ = state.engine.begin_selection_transform(document);
        }
        GizmoMsg::Drag(position) => {
            let Some(mut drag) = state.gizmo_drag else {
                return;
            };
            let vp = viewport(state);
            let Some(doc_state) = state.engine.document(document) else {
                return;
            };
            let world = doc_state.canvas.screen_to_world(position, vp);
            use creative_domain::Transform2D;
            match drag.mode {
                GizmoMode::Move => {
                    // Drag inside the boundary: translate by the world delta
                    let delta = Transform2D::translate(world.x - drag.last.x, world.y - drag.last.y);
                    let _ = state.engine.apply_selection_transform(document, delta);
                    drag.last = world;
                }
                GizmoMode::Scale => {
                    // Corner handles: uniform scale about the selection centre
                    let dist = world.distance_to(drag.pivot);
                    let factor = (dist / drag.start_dist).clamp(0.05, 100.0);
                    let pivot = drag.pivot;
                    let t = Transform2D::translate(pivot.x, pivot.y)
                        * Transform2D::uniform_scale(factor)
                        * Transform2D::translate(-pivot.x, -pivot.y);
                    let _ = state.engine.apply_selection_transform(document, t);
                    // Re-anchor so the next drag step scales from here
                    drag.start_dist = dist.max(1.0e-3);
                }
                GizmoMode::Rotate => {
                    // Rotation control: rotate about the selection centre
                    let angle = (world.y - drag.pivot.y).atan2(world.x - drag.pivot.x) - drag.start_angle;
                    let pivot = drag.pivot;
                    let t = Transform2D::translate(pivot.x, pivot.y)
                        * Transform2D::rotate(angle)
                        * Transform2D::translate(-pivot.x, -pivot.y);
                    let _ = state.engine.apply_selection_transform(document, t);
                    drag.start_angle = (world.y - drag.pivot.y).atan2(world.x - drag.pivot.x);
                }
            }
            state.gizmo_drag = Some(drag);
        }
        GizmoMsg::Release => {
            state.gizmo_drag = None;
            let _ = state.engine.end_selection_transform(document);
        }
    }
}

/// Mirror the engine's active brush colour/size into the UI state (the
/// eyedropper changes them inside the engine)
fn sync_brush(state: &mut AppState, document: creative_domain::DocumentId) {
    let Some(doc_state) = state.engine.document(document) else {
        return;
    };
    let Some(brush_id) = doc_state.active_brush else {
        return;
    };
    let Some(preset) = doc_state.brush_engine.get_preset(brush_id) else {
        return;
    };
    state.brush_color = preset.color;
    state.brush_size = preset.base_size;
}

/// Keep the engine renderer viewport in sync with the canvas widget size
fn sync_viewport(state: &mut AppState, document: creative_domain::DocumentId) {
    let config_size = state
        .engine
        .document(document)
        .map(|doc_state| {
            let config = doc_state.renderer.config();
            (config.width, config.height)
        });

    if let Some((width, height)) = config_size {
        let (target_w, target_h) = (state.canvas_size.0 as u32, state.canvas_size.1 as u32);
        if width != target_w || height != target_h {
            let _ = state.engine.resize(document, target_w, target_h, 1.0);
        }
    }
}

/// The canvas viewport used for camera math
pub fn viewport(state: &AppState) -> creative_canvas::Viewport {
    creative_canvas::Viewport {
        width: state.canvas_size.0 as u32,
        height: state.canvas_size.1 as u32,
        scale_factor: 1.0,
    }
}

/// Zoom around the centre of the canvas
fn zoom(state: &mut AppState, document: creative_domain::DocumentId, factor: f64) {
    let vp = viewport(state);
    if let Some(doc_state) = state.engine.document_mut(document) {
        let center = Point2::new(vp.width as f64 / 2.0, vp.height as f64 / 2.0);
        doc_state.canvas.zoom_at(factor, center, vp);
    }
}

/// Translate a pointer message from the canvas widget into an engine event
fn pointer_event(msg: PointerMsg) -> PointerEvent {
    let (event_type, position, button, pressure) = match msg {
        PointerMsg::Down(position) => (
            PointerEventType::Down,
            position,
            Some(PointerButton::Left),
            1.0,
        ),
        PointerMsg::Move(position) => (PointerEventType::Move, position, None, 0.5),
        PointerMsg::Up(position) => (
            PointerEventType::Up,
            position,
            Some(PointerButton::Left),
            0.0,
        ),
    };

    PointerEvent {
        event_type,
        device_type: InputDeviceType::Mouse,
        device_id: 0,
        pointer_id: 0,
        position: Point2::new(position.x as f64, position.y as f64),
        pressure,
        tangential_pressure: 0.0,
        tilt_x: 0.0,
        tilt_y: 0.0,
        twist: 0.0,
        altitude_angle: 0.0,
        azimuth_angle: 0.0,
        contact_size: Point2::new(1.0, 1.0),
        button,
        buttons: 0,
        modifiers: Modifiers::default(),
        timestamp: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0),
        is_primary: true,
        is_coalesced: false,
        predicted_points: Vec::new(),
    }
}
