//! Message handling (update) for the Creative Engine desktop shell.

use creative_domain::Point2;
use creative_input::{
    InputDeviceType, KeyState, Modifiers, PointerButton, PointerEvent, PointerEventType,
    RawKeyEvent,
};

use crate::message::{GizmoMsg, Message, PointerMsg};
use crate::state::{AppState, GizmoDrag, GizmoMode, ImageEntry, MediaPayload};

use std::sync::Arc;

/// Update the application state in response to a message
pub fn update(state: &mut AppState, message: Message) -> iced::Task<Message> {
    let Some(document) = state.document else {
        return iced::Task::none();
    };

    // Media import opens a native file dialog in the background
    if let Message::ImportMedia = message {
        state.wheel_open = false;
        state.wheel_level = crate::message::WheelLevel::Root;
        state.wheel_leaf = None;
        state.wheel_hover = None;
        return open_media_dialog();
    }

    match message {
        Message::Pointer(pointer) => {
            // Pressing on the canvas dismisses the radial wheel (its job is
            // done); right-click reopens it at the cursor.
            if matches!(pointer, PointerMsg::Down(_)) {
                state.context_menu = None;
                ensure_image_handles(state, document);
                state.wheel_open = false;
                state.wheel_level = crate::message::WheelLevel::Root;
                state.wheel_leaf = None;
                state.wheel_hover = None;
            }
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
            let _ = state
                .engine
                .resize(document, width as u32, height as u32, 1.0);
        }
        Message::Gizmo(gizmo) => handle_gizmo(state, document, gizmo),
        Message::ImportMedia => {
            // Handled above (dialog task); keep the arm exhaustive
        }
        Message::MediaReady(payload) => handle_media_ready(state, document, payload),
        Message::Tool(tool) => {
            state.active_tool = tool;
            // Concepts closes the wheel after picking a tool
            state.wheel_open = false;
            state.wheel_level = crate::message::WheelLevel::Root;
            state.wheel_leaf = None;
            state.wheel_hover = None;
            let _ = state.engine.set_tool(document, tool);
        }
        Message::BrushPreset(name) => {
            // Find the preset by name and activate it with its natural tool
            let found = state
                .engine
                .list_brushes(document)
                .ok()
                .and_then(|presets| {
                    presets
                        .into_iter()
                        .find(|p| p.name == name)
                        .map(|p| (p.id, p.family))
                });
            if let Some((brush_id, family)) = found {
                let _ = state.engine.set_brush(document, brush_id);
                let tool = match family {
                    creative_brushes::BrushFamily::Pencil => creative_canvas::Tool::Pencil,
                    creative_brushes::BrushFamily::Marker
                    | creative_brushes::BrushFamily::Airbrush => creative_canvas::Tool::Brush,
                    creative_brushes::BrushFamily::Eraser => creative_canvas::Tool::Eraser,
                    _ => creative_canvas::Tool::Pen,
                };
                state.active_tool = tool;
                let _ = state.engine.set_tool(document, tool);
                sync_brush(state, document);
                state.status = format!("Brush: {name}");
            }
            state.wheel_open = false;
            state.wheel_level = crate::message::WheelLevel::Root;
            state.wheel_leaf = None;
            state.wheel_hover = None;
        }
        Message::BrushHandDrawn(amount) => {
            state.hand_drawn = amount.clamp(0.0, 1.0);
            let _ = state
                .engine
                .set_brush_hand_drawn(document, state.hand_drawn);
        }
        Message::BrushSmoothing(smoothing) => {
            state.brush_smoothing = smoothing.clamp(0.0, 1.0);
            let _ = state
                .engine
                .set_brush_smoothing(document, state.brush_smoothing);
        }
        Message::Color(color) => {
            state.brush_color = color;
            let _ = state.engine.set_brush_color(document, color);
        }
        Message::BrushSize(size) => {
            state.brush_size = size;
            let _ = state.engine.set_brush_size(document, size);
        }
        Message::BrushOpacity(opacity) => {
            state.brush_opacity = opacity.clamp(0.0, 1.0);
            let _ = state
                .engine
                .set_brush_opacity(document, state.brush_opacity);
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
        Message::SplashTick => {
            if let Some(progress) = state.splash {
                let next = progress + 0.018;
                if next >= 1.0 {
                    // Intro finished: hand the frameless splash window over
                    // to the main window (resize + decorations + centre).
                    state.splash = None;
                    return iced::window::oldest().map(Message::SplashWindow);
                }
                state.splash = Some(next);
            }
        }
        Message::SplashWindow(window_id) => {
            state.window_id = window_id;
            if let Some(id) = window_id {
                return iced::Task::batch([
                    iced::window::resize::<Message>(id, iced::Size::new(1280.0, 800.0)).discard(),
                    iced::window::toggle_decorations::<Message>(id).discard(),
                    iced::window::monitor_size(id).map(Message::SplashMonitor),
                ]);
            }
        }
        Message::SplashMonitor(monitor) => {
            if let (Some(id), Some(monitor)) = (state.window_id, monitor) {
                let x = ((monitor.width - 1280.0) / 2.0).max(0.0);
                let y = ((monitor.height - 800.0) / 2.0).max(0.0);
                return iced::window::move_to::<Message>(id, iced::Point::new(x, y)).discard();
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
            if state.palette_open {
                // Colour lives in the radial now (no standalone swatch):
                // anchor the palette beside the wheel, clamped on screen.
                let (wx, wy) = state.wheel_pos;
                state.palette_pos = crate::radial::clamp_floating_pos(
                    wx + 120.0,
                    wy - 120.0,
                    210.0,
                    340.0,
                    state.canvas_size.0,
                    state.canvas_size.1,
                );
            }
        }
        Message::WheelOpenAt(x, y) => {
            // Right-click radial: open at the cursor, back at root level.
            state.wheel_open = true;
            state.wheel_level = crate::message::WheelLevel::Root;
            state.wheel_anim = 0.0;
            state.wheel_anim_vel = 0.0;
            state.wheel_hover = None;
            state.wheel_leaf = None;
            state.wheel_pos = clamp_wheel_pos(state, x, y);
        }
        Message::WheelNavigate(level) => {
            // Flip the wheel into the submenu (replay the spread animation).
            state.wheel_level = level;
            state.wheel_anim = 0.0;
            state.wheel_anim_vel = 0.0;
            state.wheel_hover = None;
            state.wheel_leaf = None;
        }
        Message::WheelHover(hover) => {
            state.wheel_hover = hover;
            if let Some(index) = hover {
                if index != usize::MAX {
                    let slots = crate::radial::slots(
                        state.wheel_level,
                        state.active_layer,
                        state.brush_size,
                    );
                    match slots.get(index).map(|s| &s.action) {
                        Some(crate::radial::SlotAction::Leaf(leaf)) => {
                            state.wheel_leaf = Some(*leaf)
                        }
                        Some(crate::radial::SlotAction::Navigate(level)) => {
                            // Hover flips into sub-options automatically
                            // (no click needed). Keep the flip snappy: start
                            // the bloom part-way so sweeping across slots
                            // does not restart a full animation each time.
                            // Returning the pointer to the hub flips back
                            // (WheelHome).
                            let level = *level;
                            state.wheel_level = level;
                            state.wheel_anim = 0.0;
                            state.wheel_anim_vel = 0.0;
                            state.wheel_leaf = None;
                            state.wheel_hover = None;
                        }
                        _ => state.wheel_leaf = None,
                    }
                }
                // usize::MAX = pointer is over the leaf panel: keep it shown.
            }
            // Leaving a slot keeps the leaf up briefly (the pointer may be
            // heading for the panel); WheelLeafClear dismisses it.
        }
        Message::WheelHome => {
            // Pointer is back at the wheel centre: return to root and
            // dismiss any leaf panel, no click required.
            if state.wheel_level != crate::message::WheelLevel::Root {
                state.wheel_level = crate::message::WheelLevel::Root;
                state.wheel_anim = 0.0;
                state.wheel_anim_vel = 0.0;
            }
            state.wheel_leaf = None;
            state.wheel_hover = None;
        }
        Message::WheelLeafClear => {
            state.wheel_hover = None;
            state.wheel_leaf = None;
        }
        Message::WheelLeafShow(leaf) => {
            state.wheel_leaf = Some(leaf);
        }
        Message::WheelTick => {
            if state.wheel_open {
                // Apple-style spring: semi-implicit integration at 120 Hz
                // (subscription ticks every 8ms while animating). ζ≈0.73
                // gives a quick rise with one soft overshoot, ~0.45s settle.
                let dt = 0.008_f32;
                let stiffness = 320.0_f32;
                let damping = 26.0_f32;
                let acc = -stiffness * (state.wheel_anim - 1.0) - damping * state.wheel_anim_vel;
                state.wheel_anim_vel += acc * dt;
                state.wheel_anim += state.wheel_anim_vel * dt;
                if (state.wheel_anim - 1.0).abs() < 0.001 && state.wheel_anim_vel.abs() < 0.01 {
                    state.wheel_anim = 1.0;
                    state.wheel_anim_vel = 0.0;
                }
            }
        }
        Message::PalettePress => {
            state.palette_drag = Some(crate::state::ColorDrag {
                start: None,
                origin: state.palette_pos,
                moved: false,
            });
        }
        Message::PaletteDrag(x, y) => {
            apply_floating_drag(
                &mut state.palette_drag,
                &mut state.palette_pos,
                x,
                y,
                210.0,
                340.0,
                state.canvas_size,
            );
        }
        Message::PaletteRelease => {
            // Keep the dropped position (no snap-back).
            let _ = state.palette_drag.take();
        }
        Message::PanelResizePress => {
            state.panel_resize = Some((f32::NAN, state.layer_panel_width));
        }
        Message::PanelResizeDrag(x) => {
            if let Some((start_x, start_width)) = state.panel_resize {
                if start_x.is_nan() {
                    state.panel_resize = Some((x, start_width));
                } else {
                    state.layer_panel_width = (start_width + (start_x - x)).clamp(240.0, 420.0);
                }
            }
        }
        Message::PanelResizeRelease => {
            let _ = state.panel_resize.take();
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
                        return iced::Task::none();
                    }
                };
                let (dx, dy) = (x - sx, y - sy);
                if !drag.moved && dx.hypot(dy) < 6.0 {
                    return iced::Task::none();
                }
                drag.moved = true;
                let target = (drag.origin.0 + dx, drag.origin.1 + dy);
                let (w, h) = state.canvas_size;
                let max_x = if w > 300.0 { w - 140.0 } else { target.0 };
                let max_y = if h > 300.0 { h - 140.0 } else { target.1 };
                state.wheel_pos = (
                    target.0.clamp(100.0, max_x.max(100.0)),
                    target.1.clamp(95.0, max_y.max(95.0)),
                );
            }
        }
        Message::WheelRelease => {
            if let Some(drag) = state.wheel_drag.take() {
                if !drag.moved {
                    if state.wheel_open && state.wheel_level != crate::message::WheelLevel::Root {
                        // Hub click in a submenu flips back to root
                        // (MorningDAW: "Back to TRACK").
                        state.wheel_level = crate::message::WheelLevel::Root;
                        state.wheel_anim = 0.0;
                        state.wheel_anim_vel = 0.0;
                        state.wheel_leaf = None;
                        state.wheel_hover = None;
                    } else if state.wheel_open {
                        // Concepts signature: tapping the hub centre at root
                        // toggles the Colour leaf (centre = active colour).
                        state.wheel_leaf =
                            if state.wheel_leaf == Some(crate::message::WheelLeaf::Color) {
                                None
                            } else {
                                Some(crate::message::WheelLeaf::Color)
                            };
                    } else {
                        // A plain click on the hub opens the wheel (spring bloom).
                        state.wheel_open = true;
                        state.wheel_level = crate::message::WheelLevel::Root;
                        state.wheel_anim = 0.0;
                        state.wheel_anim_vel = 0.0;
                    }
                }
            }
        }
        Message::PickColor => {
            // Open native OS color picker
            if let Some(color) = pick_native_color() {
                state.brush_color = color;
                let _ = state.engine.set_brush_color(document, color);
            }
        }
        Message::ObjectContextAt(object_id, x, y) => {
            state.context_menu = Some((object_id, (x, y)));
            state.wheel_open = false;
            state.wheel_leaf = None;
        }
        Message::ContextClose => {
            state.context_menu = None;
        }
        Message::ObjectMoveToLayer(object_id, layer_id) => {
            let _ = state
                .engine
                .move_object_to_layer(document, object_id, layer_id);
            state.context_menu = None;
            state.status = String::from("Moved to layer");
        }
        Message::ObjectSetColor(object_id, color) => {
            let _ = state.engine.set_object_color(document, object_id, color);
            state.context_menu = None;
        }
        Message::ObjectPickColor(object_id) => {
            if let Some(color) = pick_native_color() {
                let _ = state.engine.set_object_color(document, object_id, color);
            }
            state.context_menu = None;
        }
        Message::ObjectDelete(object_id) => {
            // Drop the cached texture if this was an image
            if let Some(doc_state) = state.engine.document(document) {
                if let Some(creative_geometry::Geometry::Image(image)) =
                    doc_state.canvas.geometries().get(&object_id)
                {
                    state.image_handles.remove(&image.image_id);
                }
            }
            let _ = state.engine.delete_object(document, object_id);
            state.image_adjustments.remove(&object_id);
            state.context_menu = None;
            state.status = String::from("Deleted");
        }
        Message::ImageAdjust(object_id, adjustment) => {
            state.image_adjustments.insert(object_id, adjustment);
            rebuild_image_handle(state, document, object_id);
        }
        Message::SetGridType(grid_type) => {
            if let Some(doc_state) = state.engine.document_mut(document) {
                doc_state.canvas.set_grid_type(grid_type);
            }
        }
        Message::LayerGripPress(layer_id) => {
            let siblings = state.engine.document(document).and_then(|doc_state| {
                doc_state
                    .layer_tree
                    .get_layer(layer_id)
                    .and_then(|l| l.parent)
                    .map(|parent| {
                        let children = doc_state.layer_tree.children(parent);
                        let index = children.iter().position(|id| *id == layer_id).unwrap_or(0);
                        (index, children.len())
                    })
            });
            if let Some((sibling_index, sibling_count)) = siblings {
                state.layer_drag = Some(crate::state::LayerDrag {
                    layer_id,
                    start_y: None,
                    last_y: 0.0,
                    sibling_index,
                    sibling_count,
                    moved: false,
                });
            }
        }
        Message::LayerGripDrag(y) => {
            if let Some(drag) = &mut state.layer_drag {
                drag.last_y = y;
                let start_y = match drag.start_y {
                    Some(v) => v,
                    None => {
                        drag.start_y = Some(y);
                        return iced::Task::none();
                    }
                };
                if !drag.moved && (y - start_y).abs() < 6.0 {
                    return iced::Task::none();
                }
                drag.moved = true;
            }
        }
        Message::LayerGripRelease => {
            if let Some(drag) = state.layer_drag.take() {
                if drag.moved {
                    if let Some(start_y) = drag.start_y {
                        let target = layer_drag_target(
                            drag.sibling_index,
                            drag.sibling_count,
                            start_y,
                            drag.last_y,
                        );
                        if target != drag.sibling_index {
                            if let Some(doc_state) = state.engine.document_mut(document) {
                                let _ = doc_state.layer_tree.reorder_layer(drag.layer_id, target);
                            }
                            state.status = format!("Layer moved to position {}", target + 1);
                        }
                    }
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
                let _ = doc_state.layer_tree.set_visibility(layer_id, !visible);
            }
        }
        Message::SetLayerOpacity(layer_id, opacity) => {
            if let Some(doc_state) = state.engine.document_mut(document) {
                let _ = doc_state
                    .layer_tree
                    .set_opacity(layer_id, opacity.clamp(0.0, 1.0));
            }
        }
        Message::SetLayerLocked(layer_id) => {
            if let Some(doc_state) = state.engine.document_mut(document) {
                let current_locked = doc_state
                    .layer_tree
                    .get_layer(layer_id)
                    .map(|layer| layer.locked)
                    .unwrap_or(false);
                let _ = doc_state.layer_tree.set_locked(layer_id, !current_locked);
            }
        }
        Message::SetLayerBlendMode(layer_id, blend_mode) => {
            if let Some(doc_state) = state.engine.document_mut(document) {
                let _ = doc_state.layer_tree.set_blend_mode(layer_id, blend_mode);
            }
        }
        Message::RenameLayer(layer_id, new_name) => {
            if let Some(doc_state) = state.engine.document_mut(document) {
                let _ = doc_state.layer_tree.rename_layer(layer_id, new_name);
            }
        }
        Message::DeleteLayer(layer_id) => {
            if let Some(doc_state) = state.engine.document_mut(document) {
                let _ = doc_state.layer_tree.delete_layer(layer_id);
            }
            prune_active_layer(state, document);
        }
        Message::DuplicateLayer(layer_id) => {
            if let Some(doc_state) = state.engine.document_mut(document) {
                let _ = doc_state.layer_tree.duplicate_layer(layer_id);
            }
        }
        Message::MergeLayerDown(layer_id) => {
            if let Some(doc_state) = state.engine.document_mut(document) {
                let _ = doc_state.layer_tree.merge_down(layer_id);
            }
            prune_active_layer(state, document);
        }
        Message::FlattenVisibleLayers => {
            if let Some(doc_state) = state.engine.document_mut(document) {
                let _ = doc_state.layer_tree.flatten_visible("Flattened");
            }
        }
        Message::AddLayerGroup => {
            if let Some(doc_state) = state.engine.document_mut(document) {
                let root = doc_state.layer_tree.root_id();
                let _ = doc_state.layer_tree.create_group(root, "New Group", None);
            }
        }
        Message::MoveLayer(layer_id, new_parent) => {
            if let Some(doc_state) = state.engine.document_mut(document) {
                let _ = doc_state.layer_tree.move_layer(layer_id, new_parent);
            }
        }
        Message::ReorderLayer(layer_id, new_index) => {
            if let Some(doc_state) = state.engine.document_mut(document) {
                let _ = doc_state.layer_tree.reorder_layer(layer_id, new_index);
            }
        }
        Message::SetGroupExpanded(layer_id, expanded) => {
            if let Some(doc_state) = state.engine.document_mut(document) {
                let _ = doc_state.layer_tree.set_group_expanded(layer_id, expanded);
            }
        }
        Message::SetLayerSearchFilter(filter) => {
            state.layer_search_filter = filter;
        }
        Message::SetLayerVisibilityFilter(filter) => {
            state.layer_visibility_filter = filter;
        }
        Message::ToggleLayerSelection(layer_id) => {
            if state.selected_layers.contains(&layer_id) {
                state.selected_layers.remove(&layer_id);
            } else {
                state.selected_layers.insert(layer_id);
            }
        }
        Message::ClearLayerSelection => {
            state.selected_layers.clear();
        }
        Message::SelectAllLayers => {
            if let Some(doc_state) = state.engine.document(document) {
                for layer in doc_state.layer_tree.all_layers() {
                    if layer.id != doc_state.layer_tree.root_id() {
                        state.selected_layers.insert(layer.id);
                    }
                }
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
                while doc_state
                    .layer_tree
                    .all_layers()
                    .iter()
                    .any(|l| l.name == name)
                {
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
            // Escape first dismisses floating UI (wheel / palette); a second
            // press reaches the engine (e.g. cancelling a text draft).
            if pressed
                && key == creative_input::Key::Escape
                && (state.wheel_open || state.palette_open || state.context_menu.is_some())
            {
                state.wheel_open = false;
                state.wheel_leaf = None;
                state.wheel_hover = None;
                state.palette_open = false;
                state.context_menu = None;
                return iced::Task::none();
            }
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

    iced::Task::none()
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
                    let delta =
                        Transform2D::translate(world.x - drag.last.x, world.y - drag.last.y);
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
                    let angle =
                        (world.y - drag.pivot.y).atan2(world.x - drag.pivot.x) - drag.start_angle;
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

/// Mirror the engine's active brush colour/size/opacity into the UI state (the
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
    state.brush_opacity = preset.opacity;
    state.hand_drawn = preset.hand_drawn;
    state.brush_smoothing = preset.smoothing;
}

/// Clamp a wheel centre so the hub and slots stay reachable on screen.
fn clamp_wheel_pos(state: &AppState, x: f32, y: f32) -> (f32, f32) {
    let (w, h) = state.canvas_size;
    let max_x = if w > 300.0 { w - 140.0 } else { x };
    let max_y = if h > 300.0 { h - 140.0 } else { y };
    (
        x.clamp(100.0, max_x.max(100.0)),
        y.clamp(95.0, max_y.max(95.0)),
    )
}

/// Shared press → move → release dragging for floating panels (the Copic
/// palette), mirroring the wheel/swatch pattern: movement is measured from
/// the first move point against the position at press, and the drop
/// position sticks (no compounding, no snap-back).
fn apply_floating_drag(
    drag: &mut Option<crate::state::ColorDrag>,
    pos: &mut (f32, f32),
    x: f32,
    y: f32,
    panel_w: f32,
    panel_h: f32,
    canvas_size: (f32, f32),
) {
    let Some(d) = drag.as_mut() else { return };
    let (sx, sy) = match d.start {
        Some(start) => start,
        None => {
            d.start = Some((x, y));
            return;
        }
    };
    let (dx, dy) = (x - sx, y - sy);
    if !d.moved && dx.hypot(dy) < 6.0 {
        return;
    }
    d.moved = true;
    *pos = crate::radial::clamp_floating_pos(
        d.origin.0 + dx,
        d.origin.1 + dy,
        panel_w,
        panel_h,
        canvas_size.0,
        canvas_size.1,
    );
}

/// Target sibling index for a layer grip drag: rows are 38px + 1px spacing,
/// the list is top-first while sibling indices are bottom→top, so dragging
/// UP raises the layer (index grows).
pub fn layer_drag_target(
    sibling_index: usize,
    sibling_count: usize,
    start_y: f32,
    last_y: f32,
) -> usize {
    if sibling_count == 0 {
        return 0;
    }
    let steps = ((start_y - last_y) / 39.0).round() as i32;
    (sibling_index as i32 + steps).clamp(0, sibling_count.saturating_sub(1) as i32) as usize
}

/// Keep `active_layer` pointing at a real layer after deletions/merges:
/// deleting the selected layer used to leave it dangling, which collapsed
/// the properties section and hid panel features. Falls back to the
/// topmost remaining layer (Photoshop-like).
fn prune_active_layer(state: &mut AppState, document: creative_domain::DocumentId) {
    let replacement = {
        let Some(doc_state) = state.engine.document(document) else {
            return;
        };
        let root = doc_state.layer_tree.root_id();
        // Drop multi-selections pointing at layers that no longer exist.
        let tree = &doc_state.layer_tree;
        state
            .selected_layers
            .retain(|id| tree.get_layer(*id).is_some());
        let still_valid = state
            .active_layer
            .map(|id| tree.get_layer(id).is_some())
            .unwrap_or(false);
        if still_valid {
            return;
        }
        tree.render_layers()
            .into_iter()
            .rev()
            .find(|l| l.id != root)
            .map(|l| l.id)
    };
    state.active_layer = replacement;
    if let Some(doc_state) = state.engine.document_mut(document) {
        doc_state.active_layer = replacement;
    }
}

/// Build texture-cache entries for any image geometry that carries pixels
/// but has no cache entry yet (e.g. after a document reload).
fn ensure_image_handles(state: &mut AppState, document: creative_domain::DocumentId) {
    let missing: Vec<(uuid::Uuid, Vec<u8>, u32, u32)> = {
        let Some(doc_state) = state.engine.document(document) else {
            return;
        };
        doc_state
            .canvas
            .geometries()
            .values()
            .filter_map(|g| match g {
                creative_geometry::Geometry::Image(image)
                    if !image.pixels.is_empty()
                        && image.pixel_width > 0
                        && !state.image_handles.contains_key(&image.image_id) =>
                {
                    Some((
                        image.image_id,
                        image.pixels.clone(),
                        image.pixel_width,
                        image.pixel_height,
                    ))
                }
                _ => None,
            })
            .collect()
    };
    for (image_id, rgba, w, h) in missing {
        let handle = iced::widget::image::Handle::from_rgba(w, h, rgba.clone());
        state.image_handles.insert(
            image_id,
            ImageEntry {
                handle,
                rgba: Arc::from(rgba.as_slice()),
                width: w,
                height: h,
            },
        );
    }
}

/// Rebuild an image's cached texture from its original pixels with the
/// current colour-grading adjustment applied.
fn rebuild_image_handle(
    state: &mut AppState,
    document: creative_domain::DocumentId,
    object_id: creative_domain::ObjectId,
) {
    let image_id = {
        let Some(doc_state) = state.engine.document(document) else {
            return;
        };
        match doc_state.canvas.geometries().get(&object_id) {
            Some(creative_geometry::Geometry::Image(image)) => image.image_id,
            _ => return,
        }
    };
    let adjustment = state
        .image_adjustments
        .get(&object_id)
        .copied()
        .unwrap_or_default();
    let Some((rgba, w, h)) = state
        .image_handles
        .get(&image_id)
        .map(|e| (e.rgba.clone(), e.width, e.height))
    else {
        return;
    };
    let adjusted = apply_adjustment(&rgba, &adjustment);
    let handle = iced::widget::image::Handle::from_rgba(w, h, adjusted);
    if let Some(slot) = state.image_handles.get_mut(&image_id) {
        slot.handle = handle;
    }
}

/// Apply saturation/brightness/tint grading to RGBA8 pixels.
pub fn apply_adjustment(rgba: &[u8], adj: &crate::state::ImageAdjustment) -> Vec<u8> {
    let mut out = Vec::with_capacity(rgba.len());
    for px in rgba.chunks_exact(4) {
        let (r, g, b) = (
            px[0] as f32 / 255.0,
            px[1] as f32 / 255.0,
            px[2] as f32 / 255.0,
        );
        let lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        let sat = adj.saturation.clamp(0.0, 2.0);
        let bright = adj.brightness.clamp(-1.0, 1.0);
        let apply = |c: f32, tint: f32| {
            let graded = lum + (c - lum) * sat + bright + tint;
            (graded.clamp(0.0, 1.0) * 255.0).round() as u8
        };
        out.push(apply(r, adj.tint_r.clamp(-0.5, 0.5)));
        out.push(apply(g, adj.tint_g.clamp(-0.5, 0.5)));
        out.push(apply(b, adj.tint_b.clamp(-0.5, 0.5)));
        out.push(px[3]);
    }
    out
}

/// Downscale RGBA pixels so the longest side fits `max_dim` (stored image
/// payloads stay a sane size in the JSON document format).
fn downscale_rgba(rgba: &[u8], width: u32, height: u32, max_dim: u32) -> (Vec<u8>, u32, u32) {
    if width.max(height) <= max_dim || width == 0 || height == 0 {
        return (rgba.to_vec(), width, height);
    }
    let Some(buffer) = image::RgbaImage::from_raw(width, height, rgba.to_vec()) else {
        return (rgba.to_vec(), width, height);
    };
    let img = image::DynamicImage::ImageRgba8(buffer);
    let resized = img.resize(max_dim, max_dim, image::imageops::FilterType::Lanczos3);
    let (w, h) = (resized.width(), resized.height());
    (resized.to_rgba8().into_raw(), w, h)
}

/// Keep the engine renderer viewport in sync with the canvas widget size
fn sync_viewport(state: &mut AppState, document: creative_domain::DocumentId) {
    let config_size = state.engine.document(document).map(|doc_state| {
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

/// Open a native media file dialog in the background, decode the file and
/// deliver it back through `Message::MediaReady`
fn open_media_dialog() -> iced::Task<Message> {
    iced::Task::perform(
        async move {
            let picked = rfd::AsyncFileDialog::new()
                .add_filter(
                    "Images & videos",
                    &[
                        "png", "jpg", "jpeg", "webp", "gif", "bmp", "tiff", "mp4", "mov", "avi",
                        "mkv", "webm", "wmv", "m4v",
                    ],
                )
                .pick_file()
                .await;
            let Some(file) = picked else {
                return None;
            };
            let path = file.path().to_path_buf();
            let bytes = file.read().await;
            process_media(path, bytes).await
        },
        Message::MediaReady,
    )
}

/// Decode an image or extract a video's first frame into RGBA pixels
async fn process_media(path: std::path::PathBuf, bytes: Vec<u8>) -> Option<Arc<MediaPayload>> {
    let extension = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default();

    let video_extensions = ["mp4", "mov", "avi", "mkv", "webm", "wmv", "m4v", "flv"];
    let is_video = video_extensions.contains(&extension.as_str());

    let (width, height, rgba) = if is_video {
        // Videos are imported as their first frame (ffmpeg binary is
        // fetched on demand by the sidecar)
        let frame_path =
            std::env::temp_dir().join(format!("creative-frame-{}.png", uuid::Uuid::new_v4()));
        let _ = ffmpeg_sidecar::download::auto_download();
        let extracted = (|| -> Option<(u32, u32, Vec<u8>)> {
            let mut command = ffmpeg_sidecar::command::FfmpegCommand::new();
            command
                .input(&path)
                .frames(1)
                .output(&frame_path)
                .spawn()
                .ok()?
                .wait()
                .ok()?;
            let frame = std::fs::read(&frame_path).ok()?;
            let image = image::load_from_memory(&frame).ok()?;
            let rgba = image.to_rgba8();
            std::fs::remove_file(&frame_path).ok();
            Some((rgba.width(), rgba.height(), rgba.into_raw()))
        })();
        let Some(result) = extracted else {
            eprintln!("failed to extract a frame from {path:?}");
            return None;
        };
        result
    } else {
        let image = image::load_from_memory(&bytes).ok()?;
        let rgba = image.to_rgba8();
        (rgba.width(), rgba.height(), rgba.into_raw())
    };

    Some(Arc::new(MediaPayload {
        path: path.to_string_lossy().into_owned().into(),
        rgba: rgba.into(),
        width,
        height,
        is_video,
    }))
}

/// Place imported media on the canvas at the centre of the current view
fn handle_media_ready(
    state: &mut AppState,
    document: creative_domain::DocumentId,
    payload: Option<Arc<MediaPayload>>,
) {
    let Some(payload) = payload else {
        state.status = String::from("Import cancelled");
        return;
    };

    let image_id = uuid::Uuid::new_v4();

    // Fit the media to ~640 px on the longer side (world units)
    let scale = (640.0 / payload.width.max(payload.height) as f64).min(1.0);
    let width = payload.width as f64 * scale;
    let height = payload.height as f64 * scale;

    // Place at the centre of the current view
    let vp = viewport(state);
    let rect = {
        let Some(doc_state) = state.engine.document(document) else {
            return;
        };
        let centre_screen = Point2::new(vp.width as f64 / 2.0, vp.height as f64 / 2.0);
        let centre_world = doc_state.canvas.screen_to_world(centre_screen, vp);
        creative_domain::Rect::new(
            Point2::new(centre_world.x - width / 2.0, centre_world.y - height / 2.0),
            Point2::new(centre_world.x + width / 2.0, centre_world.y + height / 2.0),
        )
    };

    // Store pixels with the geometry (capped at 1024px) so the image
    // persists in the document and the eyedropper can sample it.
    let (stored_rgba, stored_w, stored_h) =
        downscale_rgba(&payload.rgba, payload.width, payload.height, 1024);
    match state.engine.add_image_object_with_pixels(
        document,
        image_id,
        rect,
        stored_rgba.clone(),
        stored_w,
        stored_h,
    ) {
        Ok(_) => {
            let handle =
                iced::widget::image::Handle::from_rgba(stored_w, stored_h, stored_rgba.clone());
            state.image_handles.insert(
                image_id,
                ImageEntry {
                    handle,
                    rgba: Arc::from(stored_rgba.as_slice()),
                    width: stored_w,
                    height: stored_h,
                },
            );
            state.status = if payload.is_video {
                String::from("Video imported (first frame)")
            } else {
                String::from("Image imported")
            };
        }
        Err(e) => state.status = format!("Import failed: {e}"),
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

#[cfg(test)]
mod tests {
    use super::apply_floating_drag;
    use crate::state::ColorDrag;

    #[test]
    fn floating_drag_sticks_where_dropped_without_snap_back() {
        let mut drag = Some(ColorDrag {
            start: None,
            origin: (100.0, 100.0),
            moved: false,
        });
        let mut pos = (100.0, 100.0);
        // First move only records the start point.
        apply_floating_drag(
            &mut drag,
            &mut pos,
            110.0,
            120.0,
            200.0,
            300.0,
            (1280.0, 800.0),
        );
        assert_eq!(pos, (100.0, 100.0));
        // Dragging moves from the press origin by the pointer delta.
        apply_floating_drag(
            &mut drag,
            &mut pos,
            160.0,
            170.0,
            200.0,
            300.0,
            (1280.0, 800.0),
        );
        assert_eq!(pos, (150.0, 150.0));
        // Further moves keep measuring from the same origin (no compounding).
        apply_floating_drag(
            &mut drag,
            &mut pos,
            210.0,
            220.0,
            200.0,
            300.0,
            (1280.0, 800.0),
        );
        assert_eq!(pos, (200.0, 200.0));
    }

    #[test]
    fn layer_drag_target_directions_and_clamps() {
        use super::layer_drag_target;
        // Drag up 39px (one row) raises by one (bottom→top index grows).
        assert_eq!(layer_drag_target(1, 4, 200.0, 161.0), 2);
        // Drag down one row lowers by one.
        assert_eq!(layer_drag_target(1, 4, 200.0, 239.0), 0);
        // Small wobble (< half a row) keeps position.
        assert_eq!(layer_drag_target(1, 4, 200.0, 190.0), 1);
        // Clamped at both ends; single layer never moves.
        assert_eq!(layer_drag_target(3, 4, 200.0, -500.0), 3);
        assert_eq!(layer_drag_target(0, 4, 200.0, 900.0), 0);
        assert_eq!(layer_drag_target(0, 1, 200.0, -500.0), 0);
    }

    #[test]
    fn adjustment_identity_saturation_and_tint() {
        use super::apply_adjustment;
        use crate::state::ImageAdjustment;
        let px = [200u8, 100, 50, 255];
        // Identity keeps pixels untouched.
        assert_eq!(
            apply_adjustment(&px, &ImageAdjustment::default()),
            px.to_vec()
        );
        // Zero saturation -> luminance grey on every channel.
        let grey = apply_adjustment(
            &px,
            &ImageAdjustment {
                saturation: 0.0,
                ..Default::default()
            },
        );
        assert_eq!(grey[0], grey[1]);
        assert_eq!(grey[1], grey[2]);
        assert!(
            grey[0] > 100 && grey[0] < 140,
            "luminance of (200,100,50) ~118, got {}",
            grey[0]
        );
        // Positive red tint pushes R up (clamped), others unchanged-ish.
        let tinted = apply_adjustment(
            &px,
            &ImageAdjustment {
                tint_r: 0.2,
                ..Default::default()
            },
        );
        assert_eq!(tinted[0], 251);
        assert_eq!(tinted[1], 100);
        // Alpha preserved.
        assert_eq!(tinted[3], 255);
    }

    #[test]
    fn floating_drag_clamps_to_screen() {
        let mut drag = Some(ColorDrag {
            start: Some((100.0, 100.0)),
            origin: (100.0, 100.0),
            moved: true,
        });
        let mut pos = (100.0, 100.0);
        apply_floating_drag(
            &mut drag,
            &mut pos,
            5000.0,
            5000.0,
            200.0,
            300.0,
            (1280.0, 800.0),
        );
        assert_eq!(pos, (1072.0, 492.0));
        apply_floating_drag(
            &mut drag,
            &mut pos,
            -5000.0,
            -5000.0,
            200.0,
            300.0,
            (1280.0, 800.0),
        );
        assert_eq!(pos, (8.0, 8.0));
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
        // Mouse/stylus moves reach us while the button is held (drawing);
        // treat them as a full press so pressure brushes paint at a steady
        // width instead of surging between Down (1.0) and Move (0.5).
        PointerMsg::Move(position) => (PointerEventType::Move, position, None, 1.0),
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

/// Open native OS color picker and return selected color
/// Uses zenity on Linux, osascript on macOS, and PowerShell on Windows
fn pick_native_color() -> Option<creative_domain::Color> {
    #[cfg(target_os = "linux")]
    {
        use std::process::Command;
        // Try zenity first (GNOME)
        let output = Command::new("zenity")
            .args(["--color-selection", "--show-palette"])
            .output()
            .ok()?;
        if output.status.success() {
            let color_str = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if let Some(color) = parse_zenity_color(&color_str) {
                return Some(color);
            }
        }
        // Try kdialog (KDE)
        let output = Command::new("kdialog").args(["--getcolor"]).output().ok()?;
        if output.status.success() {
            let color_str = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if let Some(color) = parse_kdialog_color(&color_str) {
                return Some(color);
            }
        }
    }
    #[cfg(target_os = "macos")]
    {
        use std::process::Command;
        // Use osascript to open macOS color picker
        let script = r#"
            tell application "System Events"
                set chosenColor to choose color
                if chosenColor is not false then
                    return chosenColor as string
                end if
            end tell
        "#;
        let output = Command::new("osascript")
            .args(["-e", script])
            .output()
            .ok()?;
        if output.status.success() {
            let color_str = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if let Some(color) = parse_macos_color(&color_str) {
                return Some(color);
            }
        }
    }
    #[cfg(target_os = "windows")]
    {
        use std::process::Command;
        // Use PowerShell to open Windows color picker
        let script = r#"
            Add-Type -AssemblyName System.Windows.Forms
            $dialog = New-Object System.Windows.Forms.ColorDialog
            $dialog.FullOpen = $true
            $dialog.AnyColor = $true
            if ($dialog.ShowDialog() -eq 'OK') {
                Write-Output "$($dialog.Color.R),$($dialog.Color.G),$($dialog.Color.B)"
            }
        "#;
        let output = Command::new("powershell")
            .args(["-Command", script])
            .output()
            .ok()?;
        if output.status.success() {
            let color_str = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if let Some(color) = parse_windows_color(&color_str) {
                return Some(color);
            }
        }
    }
    None
}

/// Parse zenity color output (format: "rgb(r,g,b)" or "#rrggbb")
fn parse_zenity_color(s: &str) -> Option<creative_domain::Color> {
    let s = s.trim();
    if s.starts_with("rgb(") && s.ends_with(")") {
        let nums: Vec<f32> = s[4..s.len() - 1]
            .split(',')
            .filter_map(|n| n.trim().parse().ok())
            .collect();
        if nums.len() == 3 {
            return Some(creative_domain::Color::new(
                nums[0] / 255.0,
                nums[1] / 255.0,
                nums[2] / 255.0,
                1.0,
            ));
        }
    }
    if s.starts_with("#") && s.len() == 7 {
        let r = u8::from_str_radix(&s[1..3], 16).ok()?;
        let g = u8::from_str_radix(&s[3..5], 16).ok()?;
        let b = u8::from_str_radix(&s[5..7], 16).ok()?;
        return Some(creative_domain::Color::new(
            r as f32 / 255.0,
            g as f32 / 255.0,
            b as f32 / 255.0,
            1.0,
        ));
    }
    None
}

/// Parse kdialog color output (format: "#rrggbb")
fn parse_kdialog_color(s: &str) -> Option<creative_domain::Color> {
    let s = s.trim();
    if s.starts_with("#") && s.len() == 7 {
        let r = u8::from_str_radix(&s[1..3], 16).ok()?;
        let g = u8::from_str_radix(&s[3..5], 16).ok()?;
        let b = u8::from_str_radix(&s[5..7], 16).ok()?;
        return Some(creative_domain::Color::new(
            r as f32 / 255.0,
            g as f32 / 255.0,
            b as f32 / 255.0,
            1.0,
        ));
    }
    None
}

/// Parse macOS color output (format: "r g b" where each is 0-65535)
fn parse_macos_color(s: &str) -> Option<creative_domain::Color> {
    let parts: Vec<f32> = s
        .split_whitespace()
        .filter_map(|n| n.parse().ok())
        .collect();
    if parts.len() == 3 {
        return Some(creative_domain::Color::new(
            parts[0] / 65535.0,
            parts[1] / 65535.0,
            parts[2] / 65535.0,
            1.0,
        ));
    }
    None
}

/// Parse Windows PowerShell color output (format: "r,g,b" where each is 0-255)
fn parse_windows_color(s: &str) -> Option<creative_domain::Color> {
    let parts: Vec<f32> = s.split(',').filter_map(|n| n.trim().parse().ok()).collect();
    if parts.len() == 3 {
        return Some(creative_domain::Color::new(
            parts[0] / 255.0,
            parts[1] / 255.0,
            parts[2] / 255.0,
            1.0,
        ));
    }
    None
}
