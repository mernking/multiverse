//! Layer thumbnails: miniature canvas widgets that preview the geometry
//! content of a single layer, like the Concepts layers panel.

use iced::mouse;
use iced::widget::canvas::{self, Canvas, Frame, Geometry, LineCap, Path, Stroke};
use iced::{Element, Rectangle, Renderer};

use creative_domain::{LayerId, Point2};
use creative_geometry::{Geometry as EngineGeometry, PathSegment};

use crate::message::Message;
use crate::state::AppState;
use crate::theme;

/// The size of the thumbnail content box (world units are fitted inside)
const THUMB_WIDTH: f32 = 64.0;
const THUMB_HEIGHT: f32 = 48.0;
const THUMB_PADDING: f32 = 4.0;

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

        // Check effective visibility (considers parent hierarchy)
        let is_visible = doc_state.layer_tree.is_layer_visible(self.layer_id);
        let opacity = if is_visible { 1.0 } else { 0.4 };

        let geometries: Vec<&EngineGeometry> = layer
            .object_ids
            .iter()
            .filter_map(|id| doc_state.canvas.get_geometry(*id))
            .collect();

        if geometries.is_empty() {
            return;
        }

        // World-space bounding box of everything on the layer
        let mut bbox: Option<creative_domain::Rect> = None;
        for geometry in &geometries {
            let rect = geometry.bounding_box();
            bbox = Some(match bbox {
                None => rect,
                Some(acc) => creative_domain::Rect {
                    min: Point2::new(acc.min.x.min(rect.min.x), acc.min.y.min(rect.min.y)),
                    max: Point2::new(acc.max.x.max(rect.max.x), acc.max.y.max(rect.max.y)),
                },
            });
        }
        let Some(bbox) = bbox else { return };

        let world_w = (bbox.max.x - bbox.min.x).max(1.0) as f32;
        let world_h = (bbox.max.y - bbox.min.y).max(1.0) as f32;
        let available_w = (bounds.width - 2.0 * THUMB_PADDING).max(1.0);
        let available_h = (bounds.height - 2.0 * THUMB_PADDING).max(1.0);
        let scale = ((available_w / world_w).min(available_h / world_h)).min(8.0);

        // Centre the content in the thumbnail
        let offset_x = THUMB_PADDING + (available_w - world_w * scale) / 2.0;
        let offset_y = THUMB_PADDING + (available_h - world_h * scale) / 2.0;
        let to_thumb = move |point: Point2| -> iced::Point {
            iced::Point::new(
                offset_x + ((point.x - bbox.min.x) as f32) * scale,
                offset_y + ((point.y - bbox.min.y) as f32) * scale,
            )
        };

        for geometry in geometries {
            match geometry {
                EngineGeometry::Path(path) => {
                    let iced_path = path_to_thumb(&path.segments, to_thumb);
                    if let Some(stroke) = &path.stroke {
                        let mut color = theme::to_iced(stroke.color);
                        color.a *= opacity;
                        frame.stroke(
                            &iced_path,
                            Stroke::default()
                                .with_color(color)
                                .with_width((stroke.width * scale).clamp(1.0, 6.0))
                                .with_line_cap(LineCap::Round),
                        );
                    }
                }
                EngineGeometry::Shape(shape) => {
                    // Shapes preview as their outline
                    let rect_min = to_thumb(Point2::new(shape.rect.min.x, shape.rect.min.y));
                    let rect_max = to_thumb(Point2::new(shape.rect.max.x, shape.rect.max.y));
                    let rect = iced::Rectangle::new(
                        iced::Point::new(rect_min.x.min(rect_max.x), rect_min.y.min(rect_max.y)),
                        iced::Size::new((rect_max.x - rect_min.x).abs(), (rect_max.y - rect_min.y).abs()),
                    );
                    let color = shape
                        .stroke
                        .as_ref()
                        .map(|s| theme::to_iced(s.color))
                        .unwrap_or_else(|| theme::to_iced(shape.fill.unwrap_or(
                            creative_domain::Color { r: 0.3, g: 0.3, b: 0.3, a: 1.0 },
                        )));
                    let mut color = color;
                    color.a *= opacity;
                    frame.stroke(
                        &Path::rectangle(
                            iced::Point::new(rect.x, rect.y),
                            iced::Size::new(rect.width, rect.height),
                        ),
                        Stroke::default().with_color(color).with_width(1.5),
                    );
                }
                EngineGeometry::Image(image) => {
                    // Draw imported image thumbnail - note: draw_image doesn't support opacity directly
                    // For now we draw it anyway; could overlay a semi-transparent rect for dimming
                    if let Some(entry) = self.state.image_handles.get(&image.image_id) {
                        let rect_min = to_thumb(Point2::new(image.rect.min.x, image.rect.min.y));
                        let rect_max = to_thumb(Point2::new(image.rect.max.x, image.rect.max.y));
                        let rect = iced::Rectangle::new(
                            iced::Point::new(rect_min.x.min(rect_max.x), rect_min.y.min(rect_max.y)),
                            iced::Size::new((rect_max.x - rect_min.x).abs(), (rect_max.y - rect_min.y).abs()),
                        );
                        frame.draw_image(rect, &entry.handle);
                        // Overlay dimming if layer is hidden
                        if !is_visible {
                            frame.fill_rectangle(
                                iced::Point::new(rect.x, rect.y),
                                iced::Size::new(rect.width, rect.height),
                                iced::Color { r: 1.0, g: 1.0, b: 1.0, a: 0.6 },
                            );
                        }
                    }
                }
                _ => {}
            }
        }
    }
}

/// Thumb-space path built from engine segments
fn path_to_thumb(
    segments: &[PathSegment],
    to_thumb: impl Fn(Point2) -> iced::Point + Copy,
) -> Path {
    Path::new(|builder| {
        for segment in segments {
            match segment {
                PathSegment::MoveTo(point) => builder.move_to(to_thumb(*point)),
                PathSegment::LineTo(point) => builder.line_to(to_thumb(*point)),
                PathSegment::CubicTo(c1, c2, end) => builder.bezier_curve_to(
                    to_thumb(*c1),
                    to_thumb(*c2),
                    to_thumb(*end),
                ),
                PathSegment::ClosePath => builder.close(),
            }
        }
    })
}
