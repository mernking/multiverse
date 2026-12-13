//! Canvas widget: bridges Iced pointer events into the engine's input
//! pipeline and draws the document through the camera transform.

use iced::mouse;
use iced::widget::canvas::path::arc;
use iced::widget::canvas::{self, Canvas, Event, Frame, Geometry, Path, Stroke};
use iced::widget::sensor;
use iced::{Color, Element, Point, Radians, Rectangle, Renderer, Size};

use creative_canvas::{ShapeTool, ToolState, Viewport as CanvasViewport};
use creative_domain::Point2;
use creative_geometry::{
    Geometry as EngineGeometry, PathSegment, ShapeType as GeometryShapeType, StrokeFinish,
};

use crate::message::{GizmoMsg, Message, PointerMsg};
use crate::state::AppState;
use crate::theme;

/// The canvas rendering surface, bound to the application state
pub struct CanvasView<'a> {
    state: &'a AppState,
}

impl<'a> CanvasView<'a> {
    /// Build the canvas element for the workspace.
    ///
    /// A `sensor` wrapper reports the real layout size of the canvas so the
    /// engine's renderer viewport (and camera math) stay in sync.
    pub fn view(state: &'a AppState) -> Element<'a, Message> {
        sensor(
            Canvas::new(CanvasView { state })
                .width(iced::Fill)
                .height(iced::Fill),
        )
        .on_show(|size| Message::ViewportResized {
            width: size.width,
            height: size.height,
        })
        .on_resize(|size| Message::ViewportResized {
            width: size.width,
            height: size.height,
        })
        .into()
    }
}

impl canvas::Program<Message> for CanvasView<'_> {
    type State = ();

    fn update(
        &self,
        _state: &mut Self::State,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        let position = cursor.position_in(bounds)?;
        let world = Point2::new(position.x as f64, position.y as f64);

        match event {
            // Right-click on an object opens its context menu there;
            // right-click on empty canvas summons the radial wheel.
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) => {
                let hit = self.state.document.and_then(|doc| {
                    let doc_state = self.state.engine.document(doc)?;
                    let viewport = CanvasViewport {
                        width: bounds.width as u32,
                        height: bounds.height as u32,
                        scale_factor: 1.0,
                    };
                    doc_state
                        .canvas
                        .hit_test(Point2::new(position.x as f64, position.y as f64), viewport)
                });
                match hit {
                    Some(object_id) => Some(
                        publish_message(Message::ObjectContextAt(
                            object_id, position.x, position.y,
                        ))
                        .and_capture(),
                    ),
                    None => Some(
                        publish_message(Message::WheelOpenAt(position.x, position.y)).and_capture(),
                    ),
                }
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                // A press on the transform gizmo (move/scale/rotate) takes
                // priority over the engine's Select tool
                if let Some(gizmo) = self.gizmo_press(bounds, position) {
                    return Some(gizmo.and_capture());
                }
                Some(publish(PointerMsg::Down(world)).and_capture())
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                if self.state.gizmo_drag.is_some() {
                    return Some(
                        publish_message(Message::Gizmo(GizmoMsg::Drag(world))).and_capture(),
                    );
                }
                Some(publish(PointerMsg::Move(world)))
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                if self.state.gizmo_drag.is_some() {
                    return Some(publish_message(Message::Gizmo(GizmoMsg::Release)).and_capture());
                }
                Some(publish(PointerMsg::Up(world)).and_capture())
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        self.draw_document(&mut frame, bounds, cursor);
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(
        &self,
        _state: &Self::State,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if cursor.is_over(bounds) {
            // Gizmo parts show what they do when hovered
            if self.state.active_tool == creative_canvas::Tool::Select {
                if let Some(position) = cursor.position_in(bounds) {
                    if let Some(hit) = self.gizmo_hover(bounds, position) {
                        return hit;
                    }
                }
            }
            match self.state.active_tool {
                creative_canvas::Tool::Pan => mouse::Interaction::Grabbing,
                _ => mouse::Interaction::Crosshair,
            }
        } else {
            mouse::Interaction::default()
        }
    }
}

fn publish(msg: PointerMsg) -> canvas::Action<Message> {
    canvas::Action::publish(Message::Pointer(msg))
}

fn publish_message(msg: Message) -> canvas::Action<Message> {
    canvas::Action::publish(msg)
}

/// Screen-space layout of the transform gizmo for the current selection
#[derive(Debug, Clone, Copy)]
struct GizmoScreen {
    /// Bounding box corners in screen space: TL, TR, BR, BL
    corners: [Point; 4],
    /// Rotation control point (above the top edge)
    rotation: Point,
}

impl GizmoScreen {
    const HANDLE: f32 = 7.0;
    const HIT_RADIUS: f32 = 12.0;
    const ROTATION_STEM: f32 = 22.0;

    /// Which gizmo part is under a screen position, if any
    fn hit(&self, position: Point) -> Option<crate::state::GizmoMode> {
        use crate::state::GizmoMode;
        // Rotation control first (it sits on the stem above the box)
        let d = (position.x - self.rotation.x, position.y - self.rotation.y);
        if d.0.hypot(d.1) <= Self::HIT_RADIUS {
            return Some(GizmoMode::Rotate);
        }
        for corner in self.corners {
            let d = (position.x - corner.x, position.y - corner.y);
            if d.0.hypot(d.1) <= Self::HIT_RADIUS {
                return Some(GizmoMode::Scale);
            }
        }
        let min_x = self
            .corners
            .iter()
            .map(|p| p.x)
            .fold(f32::INFINITY, f32::min);
        let max_x = self
            .corners
            .iter()
            .map(|p| p.x)
            .fold(f32::NEG_INFINITY, f32::max);
        let min_y = self
            .corners
            .iter()
            .map(|p| p.y)
            .fold(f32::INFINITY, f32::min);
        let max_y = self
            .corners
            .iter()
            .map(|p| p.y)
            .fold(f32::NEG_INFINITY, f32::max);
        if position.x >= min_x && position.x <= max_x && position.y >= min_y && position.y <= max_y
        {
            return Some(GizmoMode::Move);
        }
        None
    }

    /// Cursor shown when hovering a gizmo part
    fn cursor_for(&self, position: Point) -> Option<mouse::Interaction> {
        match self.hit(position)? {
            crate::state::GizmoMode::Move => Some(mouse::Interaction::Move),
            crate::state::GizmoMode::Scale => Some(mouse::Interaction::ResizingDiagonallyUp),
            crate::state::GizmoMode::Rotate => Some(mouse::Interaction::Pointer),
        }
    }
}

impl CanvasView<'_> {
    fn draw_document(&self, frame: &mut Frame, bounds: Rectangle, cursor: mouse::Cursor) {
        let Some(document) = self.state.document else {
            return;
        };
        let Some(doc_state) = self.state.engine.document(document) else {
            return;
        };

        let viewport = CanvasViewport {
            width: bounds.width as u32,
            height: bounds.height as u32,
            scale_factor: 1.0,
        };
        let canvas = &doc_state.canvas;

        // Background
        let [r, g, b, a] = canvas.background_color();
        frame.fill_rectangle(Point::ORIGIN, bounds.size(), iced::Color { r, g, b, a });

        self.draw_grid(frame, canvas, viewport, bounds);

        // Draw objects in painter's order: render_layers is documented
        // bottom→top, so paint in that order — bottom layer first, top
        // layer last (on top), Photoshop-style. (This was reversed:
        // the bottom layer used to paint over everything else.)
        for render_layer in doc_state.layer_tree.render_layers().iter() {
            if !render_layer.visible {
                continue;
            }
            let layer_opacity = render_layer.opacity;

            for object_id in &render_layer.object_ids {
                let Some(geometry) = canvas.geometries().get(object_id) else {
                    continue;
                };
                let selected = doc_state.selection.is_selected(*object_id);
                self.draw_geometry(frame, canvas, viewport, geometry, layer_opacity, selected);
            }
        }

        self.draw_preview(frame, canvas, viewport);
        self.draw_brush_hover(frame, bounds, cursor);

        // Transform gizmo when something is selected with the Select tool
        if let Some(gizmo) = self.gizmo_screen(bounds) {
            self.draw_gizmo(frame, gizmo);
        }
    }

    /// Draw the active grid flavour, if enabled and readable.
    ///
    /// Square/Dot/Lined/Isometric are drafting grids in world space;
    /// OnePoint/TwoPoint are perspective grids: rays converging on
    /// vanishing point(s) sitting on the horizon through the view centre.
    fn draw_grid(
        &self,
        frame: &mut Frame,
        canvas: &creative_canvas::Canvas,
        viewport: CanvasViewport,
        bounds: Rectangle,
    ) {
        if !canvas.show_grid() {
            return;
        }

        let spacing = canvas.grid_spacing();
        let zoom = canvas.camera().zoom;
        let screen_spacing = spacing * zoom;
        if screen_spacing < 6.0 {
            return;
        }

        let [r, g, b, a] = canvas.grid_color();
        let color = iced::Color { r, g, b, a };
        let stroke = Stroke::default().with_width(1.0).with_color(color);

        let top_left = canvas.screen_to_world(Point2::new(0.0, 0.0), viewport);
        let bottom_right = canvas.screen_to_world(
            Point2::new(bounds.width as f64, bounds.height as f64),
            viewport,
        );
        let min_x = top_left.x.min(bottom_right.x);
        let max_x = top_left.x.max(bottom_right.x);
        let min_y = top_left.y.min(bottom_right.y);
        let max_y = top_left.y.max(bottom_right.y);
        let to_screen = |p: Point2| to_screen(canvas, viewport, p);
        let line = |frame: &mut Frame, a: Point2, b: Point2| {
            frame.stroke(&Path::line(to_screen(a), to_screen(b)), stroke);
        };

        use creative_canvas::GridType;
        match canvas.grid_type() {
            GridType::Square => {
                let mut x = (min_x / spacing).floor() * spacing;
                while x <= max_x {
                    line(frame, Point2::new(x, min_y), Point2::new(x, max_y));
                    x += spacing;
                }
                let mut y = (min_y / spacing).floor() * spacing;
                while y <= max_y {
                    line(frame, Point2::new(min_x, y), Point2::new(max_x, y));
                    y += spacing;
                }
            }
            GridType::Dot => {
                if screen_spacing < 9.0 {
                    return;
                }
                let mut y = (min_y / spacing).floor() * spacing;
                while y <= max_y {
                    let mut x = (min_x / spacing).floor() * spacing;
                    while x <= max_x {
                        frame.fill(&Path::circle(to_screen(Point2::new(x, y)), 1.6), color);
                        x += spacing;
                    }
                    y += spacing;
                }
            }
            GridType::Lined => {
                let mut y = (min_y / spacing).floor() * spacing;
                while y <= max_y {
                    line(frame, Point2::new(min_x, y), Point2::new(max_x, y));
                    y += spacing;
                }
            }
            GridType::Isometric => {
                // Three line families 60° apart, clipped by extending
                // each line well past the visible rectangle.
                let diag = ((max_x - min_x).powi(2) + (max_y - min_y).powi(2)).sqrt();
                for dir in [(0.0, 1.0), (0.5, 0.866_025_4), (-0.5, 0.866_025_4)] {
                    let n = (-dir.1, dir.0);
                    let corners = [
                        (min_x, min_y),
                        (min_x, max_y),
                        (max_x, min_y),
                        (max_x, max_y),
                    ];
                    let mut lo = f64::INFINITY;
                    let mut hi = f64::NEG_INFINITY;
                    for (cx, cy) in corners {
                        let v = n.0 * cx + n.1 * cy;
                        lo = lo.min(v);
                        hi = hi.max(v);
                    }
                    let mut k = (lo / spacing).floor() * spacing;
                    while k <= hi {
                        let base = Point2::new(n.0 * k, n.1 * k);
                        let a = Point2::new(base.x - dir.0 * diag, base.y - dir.1 * diag);
                        let b = Point2::new(base.x + dir.0 * diag, base.y + dir.1 * diag);
                        line(frame, a, b);
                        k += spacing;
                    }
                }
            }
            GridType::OnePoint | GridType::TwoPoint => {
                let centre = canvas.screen_to_world(
                    Point2::new(bounds.width as f64 / 2.0, bounds.height as f64 / 2.0),
                    viewport,
                );
                let horizon_y = centre.y;
                let width = (max_x - min_x).abs().max(1.0);
                let diag = ((max_x - min_x).powi(2) + (max_y - min_y).powi(2)).sqrt() * 1.2;
                // Horizon line
                line(
                    frame,
                    Point2::new(min_x, horizon_y),
                    Point2::new(max_x, horizon_y),
                );
                let fan = |frame: &mut Frame, vp: Point2, a0: f64, a1: f64, steps: usize| {
                    for i in 0..=steps {
                        let ang = a0 + (a1 - a0) * i as f64 / steps as f64;
                        let end = Point2::new(vp.x + diag * ang.cos(), vp.y + diag * ang.sin());
                        line(frame, vp, end);
                    }
                };
                match canvas.grid_type() {
                    GridType::OnePoint => {
                        fan(frame, centre, 0.0, std::f64::consts::TAU, 40);
                    }
                    _ => {
                        let left_vp = Point2::new(min_x - width * 0.4, horizon_y);
                        let right_vp = Point2::new(max_x + width * 0.4, horizon_y);
                        // Rays fanning inward from each vanishing point
                        fan(
                            frame,
                            left_vp,
                            -std::f64::consts::FRAC_PI_3,
                            std::f64::consts::FRAC_PI_3,
                            26,
                        );
                        fan(
                            frame,
                            right_vp,
                            std::f64::consts::PI - std::f64::consts::FRAC_PI_3,
                            std::f64::consts::PI + std::f64::consts::FRAC_PI_3,
                            26,
                        );
                    }
                }
            }
        }
    }

    /// Draw a single geometry object
    fn draw_geometry(
        &self,
        frame: &mut Frame,
        canvas: &creative_canvas::Canvas,
        viewport: CanvasViewport,
        geometry: &EngineGeometry,
        layer_opacity: f32,
        selected: bool,
    ) {
        let zoom = canvas.camera().zoom as f32;

        let stroke_of = |style: &creative_geometry::StrokeStyle| {
            let mut color = theme::to_iced(style.color);
            color.a *= layer_opacity;
            Stroke::default()
                .with_width(style.width * zoom)
                .with_color(color)
        };

        match geometry {
            EngineGeometry::Path(path) => {
                if let Some(fill) = path.fill {
                    let iced_path = path_to_iced(canvas, viewport, &path.segments);
                    let mut color = theme::to_iced(fill);
                    color.a *= layer_opacity;
                    frame.fill(&iced_path, color);
                }
                if let Some(style) = &path.stroke {
                    stroke_with_finish(
                        frame,
                        canvas,
                        viewport,
                        &path.segments,
                        style,
                        zoom,
                        layer_opacity,
                    );
                }
            }
            EngineGeometry::Shape(shape) => {
                let iced_path = shape_to_iced(canvas, viewport, shape.shape_type, shape.rect);
                if let Some(fill) = shape.fill {
                    let mut color = theme::to_iced(fill);
                    color.a *= layer_opacity;
                    frame.fill(&iced_path, color);
                }
                if let Some(style) = &shape.stroke {
                    frame.stroke(&iced_path, stroke_of(style));
                }
            }
            EngineGeometry::Text(text) => {
                let origin = to_screen(canvas, viewport, text.position);
                let mut color = text.fill.map(theme::to_iced).unwrap_or(iced::Color::BLACK);
                color.a *= layer_opacity;
                frame.fill_text(canvas::Text {
                    content: text.content.clone(),
                    position: origin,
                    // Text scales with the camera like everything else
                    size: iced::Pixels(text.font_size * zoom),
                    color,
                    ..canvas::Text::default()
                });
            }
            EngineGeometry::Image(image) => {
                // Imported images are decoded on the desktop side and
                // cached by their engine image id
                if let Some(entry) = self.state.image_handles.get(&image.image_id) {
                    let min = to_screen(canvas, viewport, image.rect.min);
                    let max = to_screen(canvas, viewport, image.rect.max);
                    let origin = Point::new(min.x.min(max.x), min.y.min(max.y));
                    let size = iced::Size::new((max.x - min.x).abs(), (max.y - min.y).abs());
                    frame.draw_image(
                        Rectangle {
                            x: origin.x,
                            y: origin.y,
                            width: size.width,
                            height: size.height,
                        },
                        &entry.handle,
                    );
                }
            }
            _ => {}
        }

        // Selection highlight: outline the object's world bounding box
        if selected {
            let bbox = geometry.bounding_box();
            let p1 = to_screen(canvas, viewport, bbox.min);
            let p2 = to_screen(canvas, viewport, bbox.max);
            let origin = Point::new(p1.x.min(p2.x) - 4.0, p1.y.min(p2.y) - 4.0);
            let size = iced::Size::new((p2.x - p1.x).abs() + 8.0, (p2.y - p1.y).abs() + 8.0);
            frame.stroke(
                &Path::rectangle(origin, size),
                Stroke::default().with_width(1.5).with_color(theme::ACCENT),
            );
        }
    }

    /// Draw the in-progress tool state (stroke preview, shape preview,
    /// selection rectangle, measurement line)
    fn draw_preview(
        &self,
        frame: &mut Frame,
        canvas: &creative_canvas::Canvas,
        viewport: CanvasViewport,
    ) {
        let zoom = canvas.camera().zoom as f32;
        let accent = Stroke::default().with_width(1.5).with_color(theme::ACCENT);

        match &canvas.state().tool_state {
            ToolState::Drawing { points, .. } => {
                if points.len() < 2 {
                    return;
                }

                // Mirror the engine's tool → finish/width mapping so the
                // preview looks exactly like the committed stroke
                let (finish, width) = match canvas.active_tool() {
                    creative_canvas::Tool::Pencil => {
                        (StrokeFinish::Pencil, self.state.brush_size * 0.7)
                    }
                    creative_canvas::Tool::Brush => {
                        (StrokeFinish::Brush, self.state.brush_size * 2.0)
                    }
                    _ => (StrokeFinish::Pen, self.state.brush_size),
                };
                let style = creative_geometry::StrokeStyle {
                    width,
                    color: self.state.brush_color,
                    finish,
                    ..creative_geometry::StrokeStyle::default()
                };
                // Same curve the commit path paints (hand-drawn wobble included)
                let segments =
                    creative_geometry::hand_drawn_segments(points, self.state.hand_drawn);
                stroke_with_finish(frame, canvas, viewport, &segments, &style, zoom, 1.0);
            }
            ToolState::CreatingShape {
                start,
                current,
                shape_type,
            } => {
                let rect = creative_domain::Rect::new(*start, *current);
                // For lines, use actual start/current points for preview direction
                let path = if *shape_type == ShapeTool::Line {
                    let p1 = to_screen(canvas, viewport, *start);
                    let p2 = to_screen(canvas, viewport, *current);
                    Path::line(p1, p2)
                } else {
                    shape_tool_to_iced(canvas, viewport, *shape_type, rect)
                };
                frame.stroke(&path, accent);
            }
            ToolState::Selecting { start, current } => {
                let p1 = to_screen(canvas, viewport, *start);
                let p2 = to_screen(canvas, viewport, *current);
                let origin = Point::new(p1.x.min(p2.x), p1.y.min(p2.y));
                let size = iced::Size::new((p2.x - p1.x).abs(), (p2.y - p1.y).abs());
                frame.stroke(&Path::rectangle(origin, size), accent);
            }
            ToolState::CreatingText { position, buffer } => {
                // Mirror commit_text's size mapping so the preview matches
                // the committed text object
                let size = (self.state.brush_size * 3.0).max(16.0);
                let shown = if buffer.is_empty() {
                    String::from("|")
                } else {
                    format!("{buffer}|")
                };
                frame.fill_text(canvas::Text {
                    content: shown,
                    position: to_screen(canvas, viewport, *position),
                    size: iced::Pixels(size * zoom),
                    color: theme::to_iced(self.state.brush_color),
                    ..canvas::Text::default()
                });
            }
            ToolState::Measuring { start, current } => {
                let a = to_screen(canvas, viewport, *start);
                let b = to_screen(canvas, viewport, *current);
                frame.stroke(&Path::line(a, b), accent);
            }
            _ => {}
        }
    }

    /// Hover brush preview: ring at the cursor sized to the active brush
    /// (diameter matches the committed stroke width on screen).
    fn draw_brush_hover(&self, frame: &mut Frame, bounds: Rectangle, cursor: mouse::Cursor) {
        use creative_canvas::Tool;
        let diameter_world = match self.state.active_tool {
            Tool::Pen | Tool::Eraser => self.state.brush_size,
            Tool::Pencil => self.state.brush_size * 0.7,
            Tool::Brush => self.state.brush_size * 2.0,
            _ => return,
        };
        let Some(position) = cursor.position_in(bounds) else {
            return;
        };
        let Some(document) = self.state.document else {
            return;
        };
        let Some(doc_state) = self.state.engine.document(document) else {
            return;
        };
        let zoom = doc_state.canvas.camera().zoom as f32;
        let radius = (diameter_world * zoom / 2.0).max(1.5);
        let mut ring = theme::ACCENT;
        ring.a = 0.85;
        frame.stroke(
            &Path::circle(position, radius),
            Stroke::default().with_width(1.0).with_color(ring),
        );
        frame.fill(&Path::circle(position, 1.5), ring);
    }

    /// Draw the transform gizmo over the current selection
    fn draw_gizmo(&self, frame: &mut Frame, gizmo: GizmoScreen) {
        let accent = Stroke::default().with_width(1.5).with_color(theme::ACCENT);

        // Selection boundary
        let [tl, tr, br, bl] = gizmo.corners;
        let boundary = Path::new(|path| {
            path.move_to(tl);
            path.line_to(tr);
            path.line_to(br);
            path.line_to(bl);
            path.close();
        });
        frame.stroke(&boundary, accent);

        // Rotation control: stem up from the top edge with a knob
        let top_center = Point::new((tl.x + tr.x) * 0.5, tl.y);
        frame.stroke(&Path::line(top_center, gizmo.rotation), accent);
        frame.fill(&Path::circle(gizmo.rotation, 4.0), theme::ACCENT);

        // Corner handles: resize/scale
        let size = GizmoScreen::HANDLE;
        for corner in gizmo.corners {
            let origin = Point::new(corner.x - size, corner.y - size);
            let handle_size = Size::new(size * 2.0, size * 2.0);
            frame.fill_rectangle(origin, handle_size, Color::WHITE);
            frame.stroke(&Path::rectangle(origin, handle_size), accent);
        }
    }

    /// Gizmo layout for the current selection in screen space, when the
    /// Select tool is active and something is selected.
    /// The gizmo rotates with the selected object(s).
    fn gizmo_screen(&self, bounds: Rectangle) -> Option<GizmoScreen> {
        if self.state.active_tool != creative_canvas::Tool::Select {
            return None;
        }
        let document = self.state.document?;
        let canvas = &self.state.engine.document(document)?.canvas;
        let world_bounds = canvas.selection_bounds()?;
        let viewport = CanvasViewport {
            width: bounds.width as u32,
            height: bounds.height as u32,
            scale_factor: 1.0,
        };

        // Get the selection transform (from first selected object) for rotation
        let selection_transform = canvas
            .selection_transform()
            .unwrap_or(creative_domain::Transform2D::IDENTITY);

        // World-space corners of the axis-aligned bounds
        let world_corners = [
            world_bounds.min,
            creative_domain::Point2::new(world_bounds.max.x, world_bounds.min.y),
            world_bounds.max,
            creative_domain::Point2::new(world_bounds.min.x, world_bounds.max.y),
        ];

        // Center of the bounds in world space
        let center = world_bounds.center();

        // Apply the selection transform to each corner
        let transformed_corners: Vec<creative_domain::Point2> = world_corners
            .iter()
            .map(|c| {
                let rel = creative_domain::Point2::new(c.x - center.x, c.y - center.y);
                let rotated = selection_transform.transform_point(rel);
                creative_domain::Point2::new(center.x + rotated.x, center.y + rotated.y)
            })
            .collect();

        // Convert to screen space
        let screen_corners: Vec<Point> = transformed_corners
            .iter()
            .map(|c| to_screen(canvas, viewport, *c))
            .collect();

        let corners = [
            screen_corners[0],
            screen_corners[1],
            screen_corners[2],
            screen_corners[3],
        ];

        // Rotation handle: above the top edge of the transformed bounds
        // Find the top-most corner (minimum y in screen space)
        let top_center = Point::new(
            (corners[0].x + corners[1].x) * 0.5,
            corners[0].y.min(corners[1].y),
        );
        let rotation = Point::new(top_center.x, top_center.y - GizmoScreen::ROTATION_STEM);

        Some(GizmoScreen { corners, rotation })
    }

    /// Turn a press on the gizmo into a Gizmo message
    fn gizmo_press(&self, bounds: Rectangle, position: Point) -> Option<canvas::Action<Message>> {
        let gizmo = self.gizmo_screen(bounds)?;
        let mode = gizmo.hit(position)?;
        Some(publish_message(Message::Gizmo(GizmoMsg::Press {
            mode,
            position: Point2::new(position.x as f64, position.y as f64),
        })))
    }

    /// Cursor shown when hovering a gizmo part
    fn gizmo_hover(&self, bounds: Rectangle, position: Point) -> Option<mouse::Interaction> {
        let gizmo = self.gizmo_screen(bounds)?;
        gizmo.cursor_for(position)
    }
}

/// Build a full-circle elliptical path from an origin (top-left) and size
fn ellipse_path(origin: Point, size: Size) -> Path {
    let center = Point::new(origin.x + size.width / 2.0, origin.y + size.height / 2.0);
    Path::new(|builder| {
        builder.ellipse(arc::Elliptical {
            center,
            radii: iced::Vector::new(size.width / 2.0, size.height / 2.0),
            rotation: Radians(0.0),
            start_angle: Radians(0.0),
            end_angle: Radians(std::f32::consts::TAU),
        });
    })
}

/// World -> screen conversion for a canvas
fn to_screen(canvas: &creative_canvas::Canvas, viewport: CanvasViewport, world: Point2) -> Point {
    let screen = canvas.world_to_screen(world, viewport);
    Point::new(screen.x as f32, screen.y as f32)
}

/// Convert engine path segments into an iced path, offset by (dx, dy)
/// screen pixels. Used by the finish renderers for pencil grain jitter.
fn path_to_iced_offset(
    canvas: &creative_canvas::Canvas,
    viewport: CanvasViewport,
    segments: &[PathSegment],
    dx: f32,
    dy: f32,
) -> Path {
    Path::new(|builder| {
        for segment in segments {
            match segment {
                PathSegment::MoveTo(point) => {
                    let p = to_screen(canvas, viewport, *point);
                    builder.move_to(Point::new(p.x + dx, p.y + dy));
                }
                PathSegment::LineTo(point) => {
                    let p = to_screen(canvas, viewport, *point);
                    builder.line_to(Point::new(p.x + dx, p.y + dy));
                }
                PathSegment::CubicTo(c1, c2, end) => {
                    let s1 = to_screen(canvas, viewport, *c1);
                    let s2 = to_screen(canvas, viewport, *c2);
                    let se = to_screen(canvas, viewport, *end);
                    builder.bezier_curve_to(
                        Point::new(s1.x + dx, s1.y + dy),
                        Point::new(s2.x + dx, s2.y + dy),
                        Point::new(se.x + dx, se.y + dy),
                    );
                }
                PathSegment::ClosePath => builder.close(),
            }
        }
    })
}

/// Render a stroke honouring its finish, like real drawing tools:
///
/// - **Pen**: a single crisp pass — a clean ink line.
/// - **Pencil**: three slightly offset, translucent passes of reduced
///   width, which reads as grainy graphite on paper.
/// - **Brush**: a wide, soft translucent underlay plus a narrower main
///   pass, giving a soft-edged paint look.
///
/// `alpha` is the extra transparency multiplier (layer opacity).
fn stroke_with_finish(
    frame: &mut Frame,
    canvas: &creative_canvas::Canvas,
    viewport: CanvasViewport,
    segments: &[PathSegment],
    style: &creative_geometry::StrokeStyle,
    zoom: f32,
    alpha: f32,
) {
    let base = theme::to_iced(style.color);
    let width = (style.width * zoom).max(0.5);

    match style.finish {
        StrokeFinish::Pencil => {
            let passes: [(f32, f32, f32, f32); 3] = [
                (0.0, 0.0, 1.0, 0.55),
                (0.7, -0.6, 0.85, 0.35),
                (-0.6, 0.7, 0.7, 0.3),
            ];
            for (dx, dy, width_scale, pass_alpha) in passes {
                let mut color = base;
                color.a *= pass_alpha * alpha;
                let path = path_to_iced_offset(canvas, viewport, segments, dx, dy);
                frame.stroke(
                    &path,
                    Stroke::default()
                        .with_width(width * width_scale)
                        .with_color(color),
                );
            }
        }
        StrokeFinish::Brush => {
            // Soft wide underlay
            let mut under = base;
            under.a *= 0.25 * alpha;
            let path = path_to_iced_offset(canvas, viewport, segments, 0.0, 0.0);
            frame.stroke(
                &path,
                Stroke::default().with_width(width * 1.35).with_color(under),
            );
            // Main pass
            let mut main = base;
            main.a *= 0.8 * alpha;
            frame.stroke(&path, Stroke::default().with_width(width).with_color(main));
        }
        StrokeFinish::Pen => {
            let mut color = base;
            color.a *= alpha;
            let path = path_to_iced_offset(canvas, viewport, segments, 0.0, 0.0);
            frame.stroke(&path, Stroke::default().with_width(width).with_color(color));
        }
    }
}

/// Convert engine path segments into an iced path
fn path_to_iced(
    canvas: &creative_canvas::Canvas,
    viewport: CanvasViewport,
    segments: &[PathSegment],
) -> Path {
    Path::new(|builder| {
        for segment in segments {
            match segment {
                PathSegment::MoveTo(point) => builder.move_to(to_screen(canvas, viewport, *point)),
                PathSegment::LineTo(point) => builder.line_to(to_screen(canvas, viewport, *point)),
                PathSegment::CubicTo(c1, c2, end) => {
                    let screen_c1 = to_screen(canvas, viewport, *c1);
                    let screen_c2 = to_screen(canvas, viewport, *c2);
                    let screen_end = to_screen(canvas, viewport, *end);
                    builder.bezier_curve_to(screen_c1, screen_c2, screen_end);
                }
                PathSegment::ClosePath => builder.close(),
            }
        }
    })
}

/// Convert a shape geometry into an iced path
fn shape_to_iced(
    canvas: &creative_canvas::Canvas,
    viewport: CanvasViewport,
    shape_type: GeometryShapeType,
    rect: creative_domain::Rect,
) -> Path {
    let p1 = to_screen(canvas, viewport, rect.min);
    let p2 = to_screen(canvas, viewport, rect.max);
    let origin = Point::new(p1.x.min(p2.x), p1.y.min(p2.y));
    let size = iced::Size::new((p2.x - p1.x).abs(), (p2.y - p1.y).abs());

    match shape_type {
        GeometryShapeType::Ellipse => ellipse_path(origin, size),
        GeometryShapeType::Line => Path::line(p1, p2),
        GeometryShapeType::Polygon { sides } | GeometryShapeType::Star { points: sides, .. } => {
            polygon_path(origin, size, sides.max(3))
        }
        _ => Path::rectangle(origin, size),
    }
}

/// Regular polygon centred in a rect (Polygon tool + previews).
fn polygon_path(origin: Point, size: Size, sides: u32) -> Path {
    let center = Point::new(origin.x + size.width / 2.0, origin.y + size.height / 2.0);
    let radius = size.width.min(size.height) / 2.0;
    Path::new(|builder| {
        for i in 0..sides {
            let a = -std::f32::consts::FRAC_PI_2 + std::f32::consts::TAU * i as f32 / sides as f32;
            let p = Point::new(center.x + radius * a.cos(), center.y + radius * a.sin());
            if i == 0 {
                builder.move_to(p);
            } else {
                builder.line_to(p);
            }
        }
        builder.close();
    })
}

/// Convert a shape tool preview into an iced path
fn shape_tool_to_iced(
    canvas: &creative_canvas::Canvas,
    viewport: CanvasViewport,
    shape_type: ShapeTool,
    rect: creative_domain::Rect,
) -> Path {
    let p1 = to_screen(canvas, viewport, rect.min);
    let p2 = to_screen(canvas, viewport, rect.max);

    match shape_type {
        ShapeTool::Line => Path::line(p1, p2),
        ShapeTool::Ellipse => {
            let origin = Point::new(p1.x.min(p2.x), p1.y.min(p2.y));
            let size = Size::new((p2.x - p1.x).abs(), (p2.y - p1.y).abs());
            ellipse_path(origin, size)
        }
        _ => {
            let origin = Point::new(p1.x.min(p2.x), p1.y.min(p2.y));
            let size = iced::Size::new((p2.x - p1.x).abs(), (p2.y - p1.y).abs());
            Path::rectangle(origin, size)
        }
    }
}
