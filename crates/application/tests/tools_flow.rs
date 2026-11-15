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
        pressure: if event_type == PointerEventType::Down { 1.0 } else { 0.5 },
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
    app.set_tool(doc, Tool::Shape(creative_canvas::ShapeTool::Rectangle)).unwrap();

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
    let stroke = shapes[0].stroke.as_ref().expect("shape must carry a stroke");
    assert!((stroke.width - 12.0).abs() < 1e-3, "shape width {} must match brush size 12", stroke.width);
    assert_eq!(stroke.color, brush_color, "shape colour must match brush colour");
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
        app.handle_key_event(doc, key(k, KeyState::Pressed)).unwrap();
    }
    app.handle_key_event(doc, key(InputKey::Enter, KeyState::Pressed)).unwrap();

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
    assert_eq!(texts[0].fill, Some(brush_color), "text must use the brush colour");

    // The click point is screen space; the engine stores world coordinates
    let vp = creative_canvas::Viewport { width: 1280, height: 800, scale_factor: 1.0 };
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
    assert!(!state.canvas.selected_objects().is_empty(), "stroke must be selected");
    let before_bbox = state.canvas.selection_bounds().unwrap();

    // Gizmo gesture: move by (+30, +10) in world space
    app.begin_selection_transform(doc).unwrap();
    app.apply_selection_transform(
        doc,
        creative_domain::Transform2D::translate(30.0, 10.0),
    ).unwrap();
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
    assert_eq!(preset.color, drawn, "eyedropper must set the brush colour to the sampled stroke colour");
}
