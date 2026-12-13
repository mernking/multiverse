//! Layer thumbnails: miniature canvas widgets that preview the geometry
//! content of a single layer, like the Photoshop/Concepts layers panel.
//!
//! Accuracy notes (fixed from the original stroke-only version):
//! - Filled paths render (variable-width brush outlines are fills with
//!   no stroke — they used to be invisible in thumbnails).
//! - Shapes render as their real shape (ellipse/polygon/line), not
//!   always rectangles; fills are honoured.
//! - Text renders as (scaled) text; group layers composite their
//!   descendant layers; effective opacity applies.
//! - The in-progress stroke previews on the layer being drawn to.

use iced::mouse;
use iced::widget::canvas::path::arc;
use iced::widget::canvas::{self, Canvas, Frame, Geometry, LineCap, Path, Stroke, Text};
use iced::{Element, Point, Radians, Rectangle, Renderer, Size, Vector};

use creative_domain::{LayerId, Point2, Rect};
use creative_geometry::{Geometry as EngineGeometry, PathSegment, ShapeType};

use crate::message::Message;
use crate::state::AppState;
use crate::theme;

/// Thumbnail canvas size (matches the row's thumb container).
const THUMB_WIDTH: f32 = 44.0;
const THUMB_HEIGHT: f32 = 28.0;
const THUMB_PADDING: f32 = 3.0;

/// A thumbnail preview of one layer's content
pub struct LayerThumb<'a> {
    state: &'a AppState,
    layer_id: LayerId,
}

impl<'a> LayerThumb<'a> {
    pub fn view(state: &'a AppState, layer_id: LayerId) -> Element<'a, Message> {
        Canvas::new(LayerThumb { state, layer_id })
            .width(THUMB_WIDTH)
            .height(THUMB_HEIGHT)
            .into()
    }
}

impl canvas::Program<Message> for LayerThumb<'_> {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        self.draw_layer(&mut frame, bounds);
        vec![frame.into_geometry()]
    }
}

impl LayerThumb<'_> {
    fn draw_layer(&self, frame: &mut Frame, bounds: Rectangle) {
        let Some(document) = self.state.document else {
            return;
        };
        let Some(doc_state) = self.state.engine.document(document) else {
            return;
        };
        let Some(layer) = doc_state.layer_tree.get_layer(self.layer_id) else {
            return;
        };

        // Effective visibility/opacity (hierarchy-aware), like the canvas.
        let render_layer = doc_state
            .layer_tree
            .render_layers()
            .into_iter()
            .find(|l| l.id == self.layer_id);
        let is_visible = render_layer
            .as_ref()
            .map(|l| l.visible)
            .unwrap_or_else(|| doc_state.layer_tree.is_layer_visible(self.layer_id));
        let effective_opacity = render_layer
            .as_ref()
            .map(|l| l.opacity)
            .unwrap_or(layer.opacity);
        let opacity = if is_visible {
            effective_opacity
        } else {
            effective_opacity * 0.35
        };

        // This layer's objects plus, for groups, all descendant layers'.
        let mut object_ids: Vec<creative_domain::ObjectId> = layer.object_ids.clone();
        for descendant in doc_state.layer_tree.descendants(self.layer_id) {
            if let Some(child) = doc_state.layer_tree.get_layer(descendant) {
                object_ids.extend(child.object_ids.iter().copied());
            }
        }
        let geometries: Vec<&EngineGeometry> = object_ids
            .iter()
            .filter_map(|id| doc_state.canvas.get_geometry(*id))
            .collect();

        // Live preview stroke (only on the layer actually being drawn to)
        let preview_points: Vec<Point2> = match &doc_state.canvas.state().tool_state {
            creative_canvas::ToolState::Drawing { points, .. }
                if doc_state.active_layer == Some(self.layer_id) =>
            {
                points.clone()
            }
            _ => Vec::new(),
        };

        if geometries.is_empty() && preview_points.len() < 2 {
            return;
        }

        // World-space bounding box of everything (incl. live preview)
        let mut bbox: Option<Rect> = None;
        let mut extend = |rect: Rect| {
            bbox = Some(match bbox {
                None => rect,
                Some(acc) => Rect {
                    min: Point2::new(acc.min.x.min(rect.min.x), acc.min.y.min(rect.min.y)),
                    max: Point2::new(acc.max.x.max(rect.max.x), acc.max.y.max(rect.max.y)),
                },
            });
        };
        for geometry in &geometries {
            extend(geometry.bounding_box());
        }
        for in_pair in preview_points.windows(2) {
            extend(Rect::new(in_pair[0], in_pair[1]));
        }
        let Some(bbox) = bbox else { return };

        let world_w = (bbox.max.x - bbox.min.x).max(1.0) as f32;
        let world_h = (bbox.max.y - bbox.min.y).max(1.0) as f32;
        let available_w = (bounds.width - 2.0 * THUMB_PADDING).max(1.0);
        let available_h = (bounds.height - 2.0 * THUMB_PADDING).max(1.0);
        let scale = ((available_w / world_w).min(available_h / world_h)).min(8.0);

        let offset_x = THUMB_PADDING + (available_w - world_w * scale) / 2.0;
        let offset_y = THUMB_PADDING + (available_h - world_h * scale) / 2.0;
        let to_thumb = move |point: Point2| -> Point {
            Point::new(
                offset_x + ((point.x - bbox.min.x) as f32) * scale,
                offset_y + ((point.y - bbox.min.y) as f32) * scale,
            )
        };

        for geometry in &geometries {
            match geometry {
                EngineGeometry::Path(path) => {
                    let iced_path = path_to_thumb(&path.segments, to_thumb);
                    if let Some(fill) = path.fill {
                        let mut color = theme::to_iced(fill);
                        color.a *= opacity;
                        frame.fill(&iced_path, color);
                    }
                    if let Some(stroke) = &path.stroke {
                        let mut color = theme::to_iced(stroke.color);
                        color.a *= opacity;
                        frame.stroke(
                            &iced_path,
                            Stroke::default()
                                .with_color(color)
                                .with_width((stroke.width * scale).clamp(0.8, 5.0))
                                .with_line_cap(match stroke.cap {
                                    creative_geometry::StrokeCap::Round => LineCap::Round,
                                    creative_geometry::StrokeCap::Square => LineCap::Square,
                                    creative_geometry::StrokeCap::Butt => LineCap::Butt,
                                }),
                        );
                    }
                }
                EngineGeometry::Shape(shape) => {
                    let min = to_thumb(shape.rect.min);
                    let max = to_thumb(shape.rect.max);
                    let path = shape_path(shape.shape_type, min, max);
                    if let Some(fill) = shape.fill {
                        let mut color = theme::to_iced(fill);
                        color.a *= opacity;
                        frame.fill(&path, color);
                    }
                    if let Some(stroke) = &shape.stroke {
                        let mut color = theme::to_iced(stroke.color);
                        color.a *= opacity;
                        frame.stroke(
                            &path,
                            Stroke::default()
                                .with_color(color)
                                .with_width((stroke.width * scale).clamp(0.8, 5.0)),
                        );
                    }
                }
                EngineGeometry::Text(text) => {
                    let mut color = text.fill.map(theme::to_iced).unwrap_or(iced::Color::BLACK);
                    color.a *= opacity;
                    frame.fill_text(Text {
                        content: text.content.clone(),
                        position: to_thumb(text.position),
                        size: iced::Pixels((text.font_size * scale).clamp(3.0, 28.0)),
                        color,
                        ..Text::default()
                    });
                }
                EngineGeometry::Image(image) => {
                    let min = to_thumb(image.rect.min);
                    let max = to_thumb(image.rect.max);
                    let rect = Rectangle::new(
                        Point::new(min.x.min(max.x), min.y.min(max.y)),
                        Size::new((max.x - min.x).abs(), (max.y - min.y).abs()),
                    );
                    if let Some(entry) = self.state.image_handles.get(&image.image_id) {
                        frame.draw_image(rect, &entry.handle);
                        if !is_visible {
                            frame.fill_rectangle(
                                Point::new(rect.x, rect.y),
                                Size::new(rect.width, rect.height),
                                iced::Color {
                                    r: 1.0,
                                    g: 1.0,
                                    b: 1.0,
                                    a: 0.6,
                                },
                            );
                        }
                    } else if !image.pixels.is_empty() {
                        // Pixels stored but no texture cached yet (e.g.
                        // just reloaded): show a placeholder block rather
                        // than a blank slot. The cache fills in on the
                        // next pointer press (ensure_image_handles).
                        frame.fill_rectangle(
                            Point::new(rect.x, rect.y),
                            Size::new(rect.width, rect.height),
                            iced::Color::from_rgba(0.5, 0.5, 0.55, 0.5 * opacity),
                        );
                    }
                }
                EngineGeometry::Group(_) => {}
            }
        }

        // Live stroke preview polyline
        if preview_points.len() > 1 {
            let path = Path::new(|b| {
                for (i, p) in preview_points.iter().enumerate() {
                    let tp = to_thumb(*p);
                    if i == 0 {
                        b.move_to(tp);
                    } else {
                        b.line_to(tp);
                    }
                }
            });
            let mut color = theme::to_iced(self.state.brush_color);
            color.a *= opacity;
            frame.stroke(
                &path,
                Stroke::default()
                    .with_color(color)
                    .with_width((self.state.brush_size * scale).clamp(0.8, 5.0))
                    .with_line_cap(LineCap::Round),
            );
        }
    }
}

/// Shape outline in thumbnail coordinates, honouring the shape type.
fn shape_path(shape_type: ShapeType, min: Point, max: Point) -> Path {
    let origin = Point::new(min.x.min(max.x), min.y.min(max.y));
    let size = Size::new((max.x - min.x).abs(), (max.y - min.y).abs());
    match shape_type {
        ShapeType::Ellipse => {
            let center = Point::new(origin.x + size.width / 2.0, origin.y + size.height / 2.0);
            Path::new(|builder| {
                builder.ellipse(arc::Elliptical {
                    center,
                    radii: Vector::new(size.width / 2.0, size.height / 2.0),
                    rotation: Radians(0.0),
                    start_angle: Radians(0.0),
                    end_angle: Radians(std::f32::consts::TAU),
                });
            })
        }
        ShapeType::Line => Path::line(min, max),
        ShapeType::Polygon { sides } | ShapeType::Star { points: sides, .. } => {
            let sides = sides.max(3);
            let center = Point::new(origin.x + size.width / 2.0, origin.y + size.height / 2.0);
            let radius = size.width.min(size.height) / 2.0;
            Path::new(|builder| {
                for i in 0..sides {
                    let a = -std::f32::consts::FRAC_PI_2
                        + std::f32::consts::TAU * i as f32 / sides as f32;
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
        _ => Path::rectangle(origin, size),
    }
}

/// Thumb-space path built from engine segments
fn path_to_thumb(segments: &[PathSegment], to_thumb: impl Fn(Point2) -> Point + Copy) -> Path {
    Path::new(|builder| {
        for segment in segments {
            match segment {
                PathSegment::MoveTo(point) => builder.move_to(to_thumb(*point)),
                PathSegment::LineTo(point) => builder.line_to(to_thumb(*point)),
                PathSegment::CubicTo(c1, c2, end) => {
                    builder.bezier_curve_to(to_thumb(*c1), to_thumb(*c2), to_thumb(*end))
                }
                PathSegment::ClosePath => builder.close(),
            }
        }
    })
}
