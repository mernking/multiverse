//! Tests for the desktop tool flow: eyedropper, shapes with the active
//! brush, and the text tool.

use creative_application::{AppConfig, Application};
use creative_canvas::Tool;
use creative_domain::{Color, Point2};
use creative_geometry::Geometry;
use creative_input::{
    InputDeviceType, Key as InputKey, KeyState, Modifiers, PointerButton, PointerEvent,
    PointerEventType, RawKeyEvent,
};

fn pointer(event_type: PointerEventType, x: f64, y: f64, buttons: u32) -> PointerEvent {
    PointerEvent {
        event_type,
        device_type: InputDeviceType::Mouse,
        device_id: 0,
        pointer_id: 0,
        position: Point2::new(x, y),
        pressure: if event_type == PointerEventType::Down {
            1.0
        } else {
            0.5
        },
        tangential_pressure: 0.0,
        tilt_x: 0.0,
        tilt_y: 0.0,
        twist: 0.0,
        altitude_angle: 0.0,
        azimuth_angle: 0.0,
        contact_size: Point2::new(1.0, 1.0),
        button: match event_type {
            PointerEventType::Down | PointerEventType::Up => Some(PointerButton::Left),
            _ => None,
        },
        buttons,
        modifiers: Modifiers::default(),
        timestamp: 0,
        is_primary: true,
        is_coalesced: false,
        predicted_points: Vec::new(),
    }
}

fn key(key: InputKey, state: KeyState) -> RawKeyEvent {
    RawKeyEvent {
        key,
        physical_key: None,
        state,
        modifiers: Modifiers::default(),
        repeat: false,
    }
}

#[test]
fn shape_uses_active_brush_size_and_color() {
    let mut app = Application::new(AppConfig::default()).unwrap();
    let doc = app.create_document("test", None).unwrap();
    app.resize(doc, 1280, 800, 1.0).unwrap();

    let brush_color = Color::new(0.9, 0.2, 0.1, 1.0);
    app.set_brush_size(doc, 12.0).unwrap();
    app.set_brush_color(doc, brush_color).unwrap();
    app.set_tool(doc, Tool::Shape(creative_canvas::ShapeTool::Rectangle))
        .unwrap();

    let _ = app.handle_pointer_event(doc, pointer(PointerEventType::Down, 500.0, 300.0, 1));
    let _ = app.handle_pointer_event(doc, pointer(PointerEventType::Move, 700.0, 420.0, 1));
    let _ = app.handle_pointer_event(doc, pointer(PointerEventType::Up, 700.0, 420.0, 0));

    let state = app.document(doc).unwrap();
    let shapes: Vec<_> = state
        .canvas
        .geometries()
        .values()
        .filter_map(|g| match g {
            Geometry::Shape(shape) => Some(shape),
            _ => None,
        })
        .collect();

    assert_eq!(shapes.len(), 1, "shape was not committed");
    let stroke = shapes[0]
        .stroke
        .as_ref()
        .expect("shape must carry a stroke");
    assert!(
        (stroke.width - 12.0).abs() < 1e-3,
        "shape width {} must match brush size 12",
        stroke.width
    );
    assert_eq!(
        stroke.color, brush_color,
        "shape colour must match brush colour"
    );
}

#[test]
fn text_tool_types_and_commits_text_object() {
    let mut app = Application::new(AppConfig::default()).unwrap();
    let doc = app.create_document("test", None).unwrap();
    app.resize(doc, 1280, 800, 1.0).unwrap();

    let brush_color = Color::new(0.85, 0.45, 0.1, 1.0);
    app.set_brush_color(doc, brush_color).unwrap();

    app.set_tool(doc, Tool::Text).unwrap();
    // Click starts the draft at that point
    let _ = app.handle_pointer_event(doc, pointer(PointerEventType::Down, 400.0, 300.0, 1));
    let _ = app.handle_pointer_event(doc, pointer(PointerEventType::Up, 400.0, 300.0, 0));

    for k in [
        InputKey::Character('h'),
        InputKey::Character('i'),
        InputKey::Space,
        InputKey::Character('!'),
    ] {
        app.handle_key_event(doc, key(k, KeyState::Pressed))
            .unwrap();
    }
    app.handle_key_event(doc, key(InputKey::Enter, KeyState::Pressed))
        .unwrap();

    let state = app.document(doc).unwrap();
    let texts: Vec<_> = state
        .canvas
        .geometries()
        .values()
        .filter_map(|g| match g {
            Geometry::Text(text) => Some(text),
            _ => None,
        })
        .collect();

    assert_eq!(texts.len(), 1, "text was not committed");
    assert_eq!(texts[0].content, "hi !", "typed content must match");
    assert_eq!(
        texts[0].fill,
        Some(brush_color),
        "text must use the brush colour"
    );

    // The click point is screen space; the engine stores world coordinates
    let vp = creative_canvas::Viewport {
        width: 1280,
        height: 800,
        scale_factor: 1.0,
    };
    let expected = state.canvas.screen_to_world(Point2::new(400.0, 300.0), vp);
    assert!(
        (texts[0].position.x - expected.x).abs() < 1e-3
            && (texts[0].position.y - expected.y).abs() < 1e-3,
        "text must be placed at the click point"
    );
}

#[test]
fn selection_transform_moves_and_undo_restores() {
    let mut app = Application::new(AppConfig::default()).unwrap();
    let doc = app.create_document("test", None).unwrap();
    app.resize(doc, 1280, 800, 1.0).unwrap();
    app.set_tool(doc, Tool::Pen).unwrap();

    let _ = app.handle_pointer_event(doc, pointer(PointerEventType::Down, 600.0, 300.0, 1));
    let _ = app.handle_pointer_event(doc, pointer(PointerEventType::Move, 640.0, 300.0, 1));
    let _ = app.handle_pointer_event(doc, pointer(PointerEventType::Up, 640.0, 300.0, 0));

    // Select the stroke
    app.set_tool(doc, Tool::Select).unwrap();
    let _ = app.handle_pointer_event(doc, pointer(PointerEventType::Down, 620.0, 300.0, 1));
    let _ = app.handle_pointer_event(doc, pointer(PointerEventType::Up, 620.0, 300.0, 0));

    let state = app.document(doc).unwrap();
    assert!(
        !state.canvas.selected_objects().is_empty(),
        "stroke must be selected"
    );
    let before_bbox = state.canvas.selection_bounds().unwrap();

    // Gizmo gesture: move by (+30, +10) in world space
    app.begin_selection_transform(doc).unwrap();
    app.apply_selection_transform(doc, creative_domain::Transform2D::translate(30.0, 10.0))
        .unwrap();
    app.end_selection_transform(doc).unwrap();

    let state = app.document(doc).unwrap();
    let after_bbox = state.canvas.selection_bounds().unwrap();
    assert!(
        (after_bbox.min.x - before_bbox.min.x - 30.0).abs() < 1e-3
            && (after_bbox.min.y - before_bbox.min.y - 10.0).abs() < 1e-3,
        "selection must move by the drag delta"
    );

    // Undo restores the original position
    app.undo(doc).unwrap();
    let state = app.document(doc).unwrap();
    let restored_bbox = state.canvas.selection_bounds().unwrap();
    assert!(
        (restored_bbox.min.x - before_bbox.min.x).abs() < 1e-3
            && (restored_bbox.min.y - before_bbox.min.y).abs() < 1e-3,
        "undo must restore the pre-transform geometry"
    );
}

#[test]
fn eyedropper_picks_stroke_color_of_object() {
    let mut app = Application::new(AppConfig::default()).unwrap();
    let doc = app.create_document("test", None).unwrap();
    app.resize(doc, 1280, 800, 1.0).unwrap();

    // Draw a blue stroke to sample from
    let drawn = Color::new(0.1, 0.3, 0.9, 1.0);
    app.set_brush_color(doc, drawn).unwrap();
    app.set_tool(doc, Tool::Pen).unwrap();
    let _ = app.handle_pointer_event(doc, pointer(PointerEventType::Down, 600.0, 300.0, 1));
    let _ = app.handle_pointer_event(doc, pointer(PointerEventType::Move, 640.0, 300.0, 1));
    let _ = app.handle_pointer_event(doc, pointer(PointerEventType::Up, 640.0, 300.0, 0));

    // Switch to black and sample the blue stroke with the eyedropper
    app.set_brush_color(doc, Color::BLACK).unwrap();
    app.set_tool(doc, Tool::Eyedropper).unwrap();
    let _ = app.handle_pointer_event(doc, pointer(PointerEventType::Down, 615.0, 300.0, 1));
    let _ = app.handle_pointer_event(doc, pointer(PointerEventType::Up, 615.0, 300.0, 0));

    let state = app.document(doc).unwrap();
    let brush_id = state.active_brush.expect("active brush must exist");
    let preset = state.brush_engine.get_preset(brush_id).unwrap();
    assert_eq!(
        preset.color, drawn,
        "eyedropper must set the brush colour to the sampled stroke colour"
    );
}

/// Pointer event with an explicit timestamp (for velocity-sensitive brushes).
fn timed_pointer(event_type: PointerEventType, x: f64, y: f64, timestamp: u64) -> PointerEvent {
    PointerEvent {
        pressure: 0.5,
        timestamp,
        ..pointer(event_type, x, y, 1)
    }
}

fn draw_line(
    app: &mut Application,
    doc: creative_domain::DocumentId,
    step: f64,
    dt_ms: u64,
) -> Geometry {
    let before: std::collections::HashSet<_> = app
        .document(doc)
        .unwrap()
        .canvas
        .geometries()
        .keys()
        .copied()
        .collect();
    let _ = app.handle_pointer_event(
        doc,
        timed_pointer(PointerEventType::Down, 200.0, 300.0, 1000),
    );
    for i in 1..=10 {
        let _ = app.handle_pointer_event(
            doc,
            timed_pointer(
                PointerEventType::Move,
                200.0 + step * i as f64,
                300.0,
                1000 + dt_ms * i as u64,
            ),
        );
    }
    let _ = app.handle_pointer_event(
        doc,
        timed_pointer(
            PointerEventType::Up,
            200.0 + step * 10.0,
            300.0,
            1000 + dt_ms * 11,
        ),
    );
    app.document(doc)
        .unwrap()
        .canvas
        .geometries()
        .iter()
        .find(|(id, g)| !before.contains(id) && matches!(g, Geometry::Path(_)))
        .map(|(_, g)| g.clone())
        .expect("a path stroke was committed")
}

fn select_brush_by_name(app: &mut Application, doc: creative_domain::DocumentId, name: &str) {
    let id = app
        .list_brushes(doc)
        .unwrap()
        .into_iter()
        .find(|p| p.name == name)
        .unwrap_or_else(|| panic!("brush {name} exists"))
        .id;
    app.set_brush(doc, id).unwrap();
}

#[test]
fn pressure_pen_fast_stroke_is_thinner_than_slow_stroke() {
    let mut app = Application::new(AppConfig::default()).unwrap();
    let doc = app.create_document("test", None).unwrap();
    app.resize(doc, 1280, 800, 1.0).unwrap();
    select_brush_by_name(&mut app, doc, "Pressure Pen");
    app.set_tool(doc, Tool::Pen).unwrap();

    let slow = draw_line(&mut app, doc, 5.0, 100);
    let fast = draw_line(&mut app, doc, 60.0, 16);

    // Variable-width Pen strokes are filled outlines, not centrelines.
    let (slow_h, fast_h) = match (&slow, &fast) {
        (Geometry::Path(s), Geometry::Path(f)) => {
            assert!(
                s.stroke.is_none() && s.fill.is_some(),
                "slow stroke is an outline"
            );
            assert!(
                f.stroke.is_none() && f.fill.is_some(),
                "fast stroke is an outline"
            );
            (s.bounding_box().height(), f.bounding_box().height())
        }
        _ => panic!("expected path strokes"),
    };
    assert!(
        slow_h > fast_h,
        "slow pen stroke ({slow_h}) must be thicker than fast ({fast_h})"
    );
}

#[test]
fn hand_drawn_setting_wobbles_committed_stroke() {
    let mut app = Application::new(AppConfig::default()).unwrap();
    let doc = app.create_document("test", None).unwrap();
    app.resize(doc, 1280, 800, 1.0).unwrap();
    select_brush_by_name(&mut app, doc, "Technical Pen");
    app.set_tool(doc, Tool::Pen).unwrap();

    app.set_brush_hand_drawn(doc, 0.0).unwrap();
    let ruled = draw_line(&mut app, doc, 30.0, 16);
    let ruled_segs = match &ruled {
        Geometry::Path(p) => p.segments.clone(),
        _ => panic!("expected path"),
    };

    // A fresh document for the wobbly pass (same input, only the setting changes)
    let doc2 = app.create_document("test2", None).unwrap();
    app.resize(doc2, 1280, 800, 1.0).unwrap();
    select_brush_by_name(&mut app, doc2, "Technical Pen");
    app.set_tool(doc2, Tool::Pen).unwrap();
    app.set_brush_hand_drawn(doc2, 0.9).unwrap();
    let loose = draw_line(&mut app, doc2, 30.0, 16);
    let loose_segs = match &loose {
        Geometry::Path(p) => p.segments.clone(),
        _ => panic!("expected path"),
    };

    assert_ne!(
        ruled_segs, loose_segs,
        "hand-drawn amount must change the committed stroke"
    );
    // Endpoints still land where the user drew.
    assert_eq!(ruled_segs.first(), loose_segs.first());
}

#[test]
fn brush_smoothing_syncs_to_canvas() {
    let mut app = Application::new(AppConfig::default()).unwrap();
    let doc = app.create_document("test", None).unwrap();
    app.set_brush_smoothing(doc, 0.9).unwrap();
    let state = app.document(doc).unwrap();
    assert!((state.canvas.stroke_smoothing() - 0.9).abs() < 1.0e-6);
    let brush_id = state.active_brush.unwrap();
    assert!((state.brush_engine.get_preset(brush_id).unwrap().smoothing - 0.9).abs() < 1.0e-6);
}

#[test]
fn eyedropper_samples_image_pixels() {
    let mut app = Application::new(AppConfig::default()).unwrap();
    let doc = app.create_document("test", None).unwrap();
    app.resize(doc, 1280, 800, 1.0).unwrap();

    // 2x2 image: red, green / blue, yellow (RGBA8)
    let pixels = vec![
        255, 0, 0, 255, 0, 255, 0, 255, //
        0, 0, 255, 255, 255, 255, 0, 255,
    ];
    let vp = creative_canvas::Viewport {
        width: 1280,
        height: 800,
        scale_factor: 1.0,
    };
    let centre = app
        .document(doc)
        .unwrap()
        .canvas
        .screen_to_world(Point2::new(640.0, 400.0), vp);
    let rect = creative_domain::Rect::new(
        Point2::new(centre.x - 500.0, centre.y - 400.0),
        Point2::new(centre.x + 500.0, centre.y + 400.0),
    );
    app.add_image_object_with_pixels(doc, uuid::Uuid::new_v4(), rect, pixels, 2, 2)
        .unwrap();

    // Sample at centre + (-250, -200) = top-left quadrant = red.
    let sample_world = Point2::new(centre.x - 250.0, centre.y - 200.0);
    let sample_screen = app
        .document(doc)
        .unwrap()
        .canvas
        .world_to_screen(sample_world, vp);
    app.set_brush_color(doc, Color::BLACK).unwrap();
    app.set_tool(doc, Tool::Eyedropper).unwrap();
    let _ = app.handle_pointer_event(
        doc,
        pointer(PointerEventType::Down, sample_screen.x, sample_screen.y, 1),
    );
    let _ = app.handle_pointer_event(
        doc,
        pointer(PointerEventType::Up, sample_screen.x, sample_screen.y, 0),
    );

    let state = app.document(doc).unwrap();
    let preset = state
        .brush_engine
        .get_preset(state.active_brush.expect("active brush"))
        .unwrap();
    assert_eq!(
        preset.color,
        Color::new(1.0, 0.0, 0.0, 1.0),
        "eyedropper must sample the actual image pixel, not just drawn strokes"
    );
}

#[test]
fn move_recolor_and_delete_object() {
    let mut app = Application::new(AppConfig::default()).unwrap();
    let doc = app.create_document("test", None).unwrap();
    app.resize(doc, 1280, 800, 1.0).unwrap();

    app.set_tool(doc, Tool::Pen).unwrap();
    let _ = app.handle_pointer_event(doc, pointer(PointerEventType::Down, 600.0, 300.0, 1));
    let _ = app.handle_pointer_event(doc, pointer(PointerEventType::Move, 640.0, 300.0, 1));
    let _ = app.handle_pointer_event(doc, pointer(PointerEventType::Up, 640.0, 300.0, 0));

    let object_id = *app
        .document(doc)
        .unwrap()
        .canvas
        .geometries()
        .keys()
        .next()
        .expect("one stroke");
    let first_layer = app
        .object_layer(doc, object_id)
        .unwrap()
        .expect("on a layer");

    let second_layer = {
        let state = app.document_mut(doc).unwrap();
        let root = state.layer_tree.root_id();
        state.layer_tree.add_layer(root, "Layer 2").unwrap()
    };
    app.move_object_to_layer(doc, object_id, second_layer)
        .unwrap();
    assert_eq!(
        app.object_layer(doc, object_id).unwrap(),
        Some(second_layer)
    );
    assert_ne!(app.object_layer(doc, object_id).unwrap(), Some(first_layer));

    let red = Color::new(1.0, 0.0, 0.0, 1.0);
    app.set_object_color(doc, object_id, red).unwrap();
    let geom = app
        .document(doc)
        .unwrap()
        .canvas
        .geometries()
        .get(&object_id)
        .unwrap();
    match geom {
        Geometry::Path(path) => {
            let c = path.stroke.as_ref().map(|s| s.color).or(path.fill);
            assert_eq!(c, Some(red), "recolour applies to the stroke");
        }
        _ => panic!("expected path stroke"),
    }

    app.delete_object(doc, object_id).unwrap();
    assert!(!app
        .document(doc)
        .unwrap()
        .canvas
        .geometries()
        .contains_key(&object_id));
    assert_eq!(app.object_layer(doc, object_id).unwrap(), None);
}

#[test]
fn slice_eraser_cuts_stroke_in_two_and_undo_restores() {
    let mut app = Application::new(AppConfig::default()).unwrap();
    let doc = app.create_document("test", None).unwrap();
    app.resize(doc, 1280, 800, 1.0).unwrap();

    // Horizontal pencil stroke (centreline stroke → sliceable)
    app.set_tool(doc, Tool::Pencil).unwrap();
    app.set_brush_size(doc, 2.0).unwrap();
    let _ = app.handle_pointer_event(doc, pointer(PointerEventType::Down, 600.0, 300.0, 1));
    for x in 610..=700 {
        let _ = app.handle_pointer_event(doc, pointer(PointerEventType::Move, x as f64, 300.0, 1));
    }
    let _ = app.handle_pointer_event(doc, pointer(PointerEventType::Up, 700.0, 300.0, 0));
    assert_eq!(app.document(doc).unwrap().canvas.geometries().len(), 1);

    // Eraser: vertical pass across the middle at x=650
    app.set_tool(doc, Tool::Eraser).unwrap();
    app.set_brush_size(doc, 12.0).unwrap();
    let _ = app.handle_pointer_event(doc, pointer(PointerEventType::Down, 650.0, 280.0, 1));
    for y in 285..=320 {
        let _ = app.handle_pointer_event(doc, pointer(PointerEventType::Move, 650.0, y as f64, 1));
    }
    let _ = app.handle_pointer_event(doc, pointer(PointerEventType::Up, 650.0, 320.0, 0));

    // Stroke is now two separate runs side by side (bbox gap at the cut)
    let geoms: Vec<Geometry> = app
        .document(doc)
        .unwrap()
        .canvas
        .geometries()
        .values()
        .cloned()
        .collect();
    assert_eq!(geoms.len(), 2, "slice must keep both runs as geometry");
    let mut boxes: Vec<(f64, f64)> = geoms
        .iter()
        .map(|g| {
            let b = g.bounding_box();
            (b.min.x, b.max.x)
        })
        .collect();
    boxes.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    assert!(
        boxes[0].1 < boxes[1].0 + 20.0,
        "runs should be separated at the cut: {boxes:?}"
    );

    // Undo steps back over the slice records (extra run, then transform)
    let _ = app.undo(doc);
    let _ = app.undo(doc);
    assert_eq!(
        app.document(doc).unwrap().canvas.geometries().len(),
        1,
        "undoing the slice restores the single original stroke"
    );
}

#[test]
fn new_content_defaults_to_topmost_layer() {
    let mut app = Application::new(AppConfig::default()).unwrap();
    let doc = app.create_document("test", None).unwrap();
    app.resize(doc, 1280, 800, 1.0).unwrap();

    // Add a second layer; topmost in render order (bottom→top) is last.
    let top = {
        let state = app.document_mut(doc).unwrap();
        let root = state.layer_tree.root_id();
        state.layer_tree.add_layer(root, "Layer 2").unwrap()
    };

    // Draw with NO layer selected in the engine: must land on topmost.
    app.document_mut(doc).unwrap().active_layer = None;
    app.set_tool(doc, Tool::Pen).unwrap();
    let _ = app.handle_pointer_event(doc, pointer(PointerEventType::Down, 600.0, 300.0, 1));
    let _ = app.handle_pointer_event(doc, pointer(PointerEventType::Move, 640.0, 310.0, 1));
    let _ = app.handle_pointer_event(doc, pointer(PointerEventType::Up, 640.0, 310.0, 0));

    let object_id = *app
        .document(doc)
        .unwrap()
        .canvas
        .geometries()
        .keys()
        .next()
        .unwrap();
    assert_eq!(app.object_layer(doc, object_id).unwrap(), Some(top));

    // Render order is bottom→top: topmost layer is last.
    let order = app
        .document(doc)
        .unwrap()
        .layer_tree
        .render_order()
        .to_vec();
    assert_eq!(*order.last().unwrap(), top);
}
