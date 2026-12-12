//! Message handling (update) for the Creative Engine desktop shell.

use creative_domain::Point2;
use creative_input::{
    InputDeviceType, Modifiers, PointerButton, PointerEvent, PointerEventType, RawKeyEvent,
    KeyState,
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
        return open_media_dialog();
    }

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
        Message::ImportMedia => {
            // Handled above (dialog task); keep the arm exhaustive
        }
        Message::MediaReady(payload) => handle_media_ready(state, document, payload),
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
        Message::BrushOpacity(opacity) => {
            state.brush_opacity = opacity.clamp(0.0, 1.0);
            let _ = state.engine.set_brush_opacity(document, state.brush_opacity);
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
                        return iced::Task::none();
                    }
                };
                let (dx, dy) = (x - sx, y - sy);
                if !drag.moved && dx.hypot(dy) < 6.0 {
                    return iced::Task::none();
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
        Message::ColorPress => {
            state.color_drag = Some(crate::state::ColorDrag {
                start: None,
                origin: state.color_pos,
                moved: false,
            });
        }
        Message::PickColor => {
            // Open native OS color picker
            if let Some(color) = pick_native_color() {
                state.brush_color = color;
                let _ = state.engine.set_brush_color(document, color);
            }
        }
        Message::ColorDrag(x, y) => {
            if let Some(drag) = &mut state.color_drag {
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
                // Keep the color swatch clear of the top bar
                const MIN_CX: f32 = 16.0;
                const MIN_CY: f32 = 96.0;
                let cx = (drag.origin.0 + dx).max(MIN_CX);
                let cy = (drag.origin.1 + dy).max(MIN_CY);
                // Also keep it from going off-screen
                let max_cx = state.canvas_size.0 - 56.0;
                let max_cy = state.canvas_size.1 - 56.0;
                let cx = cx.min(max_cx);
                let cy = cy.min(max_cy);
                // Update color_pos directly (like wheel_pos) instead of drag.origin
                // to avoid compounding/acceleration
                state.color_pos = (cx, cy);
            }
        }
        Message::ColorRelease => {
            if let Some(drag) = state.color_drag.take() {
                if !drag.moved {
                    // A plain click on the swatch toggles the palette
                    state.palette_open = !state.palette_open;
                } else {
                    // Save the final drag position as the new persistent position
                    state.color_pos = drag.origin;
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
        Message::SetLayerOpacity(layer_id, opacity) => {
            if let Some(doc_state) = state.engine.document_mut(document) {
                let _ = doc_state.layer_tree.set_opacity(layer_id, opacity.clamp(0.0, 1.0));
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

/// Open a native media file dialog in the background, decode the file and
/// deliver it back through `Message::MediaReady`
fn open_media_dialog() -> iced::Task<Message> {
    iced::Task::perform(
        async move {
            let picked = rfd::AsyncFileDialog::new()
                .add_filter(
                    "Images & videos",
                    &[
                        "png", "jpg", "jpeg", "webp", "gif", "bmp", "tiff",
                        "mp4", "mov", "avi", "mkv", "webm", "wmv", "m4v",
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
        let frame_path = std::env::temp_dir().join(format!(
            "creative-frame-{}.png",
            uuid::Uuid::new_v4()
        ));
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

    match state.engine.add_image_object(document, image_id, rect) {
        Ok(_) => {
            let handle = iced::widget::image::Handle::from_rgba(
                payload.width,
                payload.height,
                payload.rgba.to_vec(),
            );
            state.image_handles.insert(
                image_id,
                ImageEntry {
                    handle,
                    width: payload.width,
                    height: payload.height,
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
        let output = Command::new("kdialog")
            .args(["--getcolor"])
            .output()
            .ok()?;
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
        let nums: Vec<f32> = s[4..s.len()-1].split(',').filter_map(|n| n.trim().parse().ok()).collect();
        if nums.len() == 3 {
            return Some(creative_domain::Color::new(nums[0]/255.0, nums[1]/255.0, nums[2]/255.0, 1.0));
        }
    }
    if s.starts_with("#") && s.len() == 7 {
        let r = u8::from_str_radix(&s[1..3], 16).ok()?;
        let g = u8::from_str_radix(&s[3..5], 16).ok()?;
        let b = u8::from_str_radix(&s[5..7], 16).ok()?;
        return Some(creative_domain::Color::new(r as f32/255.0, g as f32/255.0, b as f32/255.0, 1.0));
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
        return Some(creative_domain::Color::new(r as f32/255.0, g as f32/255.0, b as f32/255.0, 1.0));
    }
    None
}

/// Parse macOS color output (format: "r g b" where each is 0-65535)
fn parse_macos_color(s: &str) -> Option<creative_domain::Color> {
    let parts: Vec<f32> = s.split_whitespace().filter_map(|n| n.parse().ok()).collect();
    if parts.len() == 3 {
        return Some(creative_domain::Color::new(
            parts[0]/65535.0, parts[1]/65535.0, parts[2]/65535.0, 1.0
        ));
    }
    None
}

/// Parse Windows PowerShell color output (format: "r,g,b" where each is 0-255)
fn parse_windows_color(s: &str) -> Option<creative_domain::Color> {
    let parts: Vec<f32> = s.split(',').filter_map(|n| n.trim().parse().ok()).collect();
    if parts.len() == 3 {
        return Some(creative_domain::Color::new(parts[0]/255.0, parts[1]/255.0, parts[2]/255.0, 1.0));
    }
    None
}
