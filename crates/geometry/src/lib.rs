//! Geometry crate for Creative Engine
//!
//! Provides core geometric types: paths, shapes, bounding boxes, and spatial operations.

use creative_domain::Point2;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Unique identifier for a geometry
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct GeometryId(pub uuid::Uuid);

impl GeometryId {
    pub fn new() -> Self {
        Self(uuid::Uuid::now_v7())
    }
}

impl Default for GeometryId {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Display for GeometryId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Bounding box for spatial queries
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BoundingBox {
    pub min: Point2,
    pub max: Point2,
}

impl BoundingBox {
    pub fn new(min: Point2, max: Point2) -> Self {
        Self {
            min: Point2::new(min.x.min(max.x), min.y.min(max.y)),
            max: Point2::new(min.x.max(max.x), min.y.max(max.y)),
        }
    }

    pub fn from_points(points: &[Point2]) -> Option<Self> {
        if points.is_empty() {
            return None;
        }
        let mut min = points[0];
        let mut max = points[0];
        for p in points {
            min.x = min.x.min(p.x);
            min.y = min.y.min(p.y);
            max.x = max.x.max(p.x);
            max.y = max.y.max(p.y);
        }
        Some(Self::new(min, max))
    }

    pub fn width(&self) -> f64 {
        self.max.x - self.min.x
    }
    pub fn height(&self) -> f64 {
        self.max.y - self.min.y
    }
    pub fn center(&self) -> Point2 {
        Point2::new(
            (self.min.x + self.max.x) * 0.5,
            (self.min.y + self.max.y) * 0.5,
        )
    }
    pub fn contains(&self, point: Point2) -> bool {
        point.x >= self.min.x
            && point.x <= self.max.x
            && point.y >= self.min.y
            && point.y <= self.max.y
    }
    pub fn intersects(&self, other: BoundingBox) -> bool {
        self.min.x <= other.max.x
            && self.max.x >= other.min.x
            && self.min.y <= other.max.y
            && self.max.y >= other.min.y
    }
    pub fn union(&self, other: BoundingBox) -> BoundingBox {
        BoundingBox::new(
            Point2::new(self.min.x.min(other.min.x), self.min.y.min(other.min.y)),
            Point2::new(self.max.x.max(other.max.x), self.max.y.max(other.max.y)),
        )
    }
    pub fn expand(&self, margin: f64) -> BoundingBox {
        BoundingBox::new(
            Point2::new(self.min.x - margin, self.min.y - margin),
            Point2::new(self.max.x + margin, self.max.y + margin),
        )
    }
}

/// Path segment types
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum PathSegment {
    MoveTo(Point2),
    LineTo(Point2),
    CubicTo(Point2, Point2, Point2),
    ClosePath,
}

/// Fill rule for paths
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FillRule {
    NonZero,
    EvenOdd,
}

/// Stroke style
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StrokeStyle {
    pub width: f32,
    pub color: creative_domain::Color,
    pub cap: StrokeCap,
    pub join: StrokeJoin,
    pub dash_pattern: Vec<f32>,
    pub dash_offset: f32,
    /// How the stroke is rendered (pen line, grainy pencil, soft brush)
    #[serde(default)]
    pub finish: StrokeFinish,
}

impl Default for StrokeStyle {
    fn default() -> Self {
        Self {
            width: 1.0,
            color: creative_domain::Color::BLACK,
            cap: StrokeCap::Round,
            join: StrokeJoin::Round,
            dash_pattern: Vec::new(),
            dash_offset: 0.0,
            finish: StrokeFinish::default(),
        }
    }
}

/// Rendering finish of a stroke, mirroring the tool that drew it
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum StrokeFinish {
    /// Crisp uniform line (pen tool)
    #[default]
    Pen,
    /// Grainy, slightly translucent graphite look (pencil tool)
    Pencil,
    /// Wide, soft-edged paint stroke (brush tool)
    Brush,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StrokeCap {
    Butt,
    Round,
    Square,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StrokeJoin {
    Miter,
    Round,
    Bevel,
}

/// Geometry types
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Geometry {
    Path(PathGeometry),
    Shape(ShapeGeometry),
    Text(TextGeometry),
    Image(ImageGeometry),
    Group(GroupGeometry),
}

impl Geometry {
    pub fn id(&self) -> GeometryId {
        match self {
            Geometry::Path(g) => g.id,
            Geometry::Shape(g) => g.id,
            Geometry::Text(g) => g.id,
            Geometry::Image(g) => g.id,
            Geometry::Group(g) => g.id,
        }
    }

    pub fn bounding_box(&self) -> creative_domain::Rect {
        match self {
            Geometry::Path(g) => g.bounding_box(),
            Geometry::Shape(g) => g.bounding_box(),
            Geometry::Text(g) => g.bounding_box(),
            Geometry::Image(g) => g.bounding_box(),
            Geometry::Group(g) => g.bounding_box(),
        }
    }

    /// Get the transform of the geometry (read-only)
    pub fn transform(&self) -> creative_domain::Transform2D {
        match self {
            Geometry::Path(g) => g.transform,
            Geometry::Shape(g) => g.transform,
            Geometry::Text(g) => g.transform,
            Geometry::Image(g) => g.transform,
            Geometry::Group(g) => g.transform,
        }
    }

    /// Set the transform of the geometry
    pub fn set_transform(&mut self, transform: creative_domain::Transform2D) {
        match self {
            Geometry::Path(g) => g.transform = transform,
            Geometry::Shape(g) => g.transform = transform,
            Geometry::Text(g) => g.transform = transform,
            Geometry::Image(g) => g.transform = transform,
            Geometry::Group(g) => g.transform = transform,
        }
    }

    /// Bake a world-space transform into the geometry's data (path points,
    /// shape rects, text positions, image rects), leaving the `transform`
    /// field identity so bounding boxes and hit testing stay accurate.
    pub fn bake_transform(&mut self, t: &creative_domain::Transform2D) {
        match self {
            Geometry::Path(g) => {
                g.segments = std::mem::take(&mut g.segments)
                    .into_iter()
                    .map(|segment| match segment {
                        PathSegment::MoveTo(p) => PathSegment::MoveTo(t.transform_point(p)),
                        PathSegment::LineTo(p) => PathSegment::LineTo(t.transform_point(p)),
                        PathSegment::CubicTo(c1, c2, p) => PathSegment::CubicTo(
                            t.transform_point(c1),
                            t.transform_point(c2),
                            t.transform_point(p),
                        ),
                        other => other,
                    })
                    .collect();
                // Reset transform to identity after baking
                g.transform = creative_domain::Transform2D::IDENTITY;
            }
            Geometry::Shape(g) => {
                if t.is_axis_aligned() {
                    // Translate/scale (also supports flips via normalization)
                    let a = t.transform_point(g.rect.min);
                    let b = t.transform_point(g.rect.max);
                    g.rect = creative_domain::Rect::new(
                        creative_domain::Point2::new(a.x.min(b.x), a.y.min(b.y)),
                        creative_domain::Point2::new(a.x.max(b.x), a.y.max(b.y)),
                    );
                } else {
                    // Rotations don't fit an axis-aligned rect: convert the
                    // shape outline into a path carrying the same style
                    let points = outline_points(g.shape_type, g.rect);
                    let mut path = PathGeometry::new();
                    path.stroke = g.stroke.take();
                    path.fill = g.fill.take();
                    let mut mapped = points.into_iter().map(|p| t.transform_point(p));
                    if let Some(first) = mapped.next() {
                        path.segments.push(PathSegment::MoveTo(first));
                    }
                    path.segments.extend(mapped.map(PathSegment::LineTo));
                    path.segments.push(PathSegment::ClosePath);
                    *self = Geometry::Path(path);
                }
                // Reset transform to identity after baking (for Shape case too, when converted to Path)
            }
            Geometry::Text(g) => {
                g.position = t.transform_point(g.position);
                let scale = t.average_scale();
                g.font_size *= scale as f32;
                g.transform = creative_domain::Transform2D::IDENTITY;
            }
            Geometry::Image(g) => {
                let a = t.transform_point(g.rect.min);
                let b = t.transform_point(g.rect.max);
                g.rect = creative_domain::Rect::new(
                    creative_domain::Point2::new(a.x.min(b.x), a.y.min(b.y)),
                    creative_domain::Point2::new(a.x.max(b.x), a.y.max(b.y)),
                );
                g.transform = creative_domain::Transform2D::IDENTITY;
            }
            Geometry::Group(_) => {
                // Groups reference children by id; nothing to bake here
            }
        }
    }
}

/// Outline corner points of a shape (used when baking non-axis-aligned
/// transforms, which convert shapes into paths)
fn outline_points(
    shape_type: ShapeType,
    rect: creative_domain::Rect,
) -> Vec<creative_domain::Point2> {
    use std::f64::consts::TAU;
    let min = rect.min;
    let max = rect.max;
    match shape_type {
        ShapeType::Rectangle => vec![
            min,
            creative_domain::Point2::new(max.x, min.y),
            max,
            creative_domain::Point2::new(min.x, max.y),
        ],
        ShapeType::Ellipse => {
            let cx = (min.x + max.x) * 0.5;
            let cy = (min.y + max.y) * 0.5;
            let rx = (max.x - min.x) * 0.5;
            let ry = (max.y - min.y) * 0.5;
            (0..24)
                .map(|i| {
                    let angle = TAU * i as f64 / 24.0;
                    creative_domain::Point2::new(cx + rx * angle.cos(), cy + ry * angle.sin())
                })
                .collect()
        }
        ShapeType::Line => vec![min, max],
        ShapeType::Polygon { sides } | ShapeType::Star { points: sides, .. } => {
            let cx = (min.x + max.x) * 0.5;
            let cy = (min.y + max.y) * 0.5;
            let radius = ((max.x - min.x).abs().min((max.y - min.y).abs())) * 0.5;
            let sides = sides.max(3);
            (0..sides as usize)
                .map(|i| {
                    let angle = -std::f64::consts::FRAC_PI_2 + TAU * i as f64 / sides as f64;
                    creative_domain::Point2::new(
                        cx + radius * angle.cos(),
                        cy + radius * angle.sin(),
                    )
                })
                .collect()
        }
        ShapeType::RoundedRectangle { .. } => vec![
            min,
            creative_domain::Point2::new(max.x, min.y),
            max,
            creative_domain::Point2::new(min.x, max.y),
        ],
    }
}

/// Path geometry (vector paths)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PathGeometry {
    pub id: GeometryId,
    pub segments: Vec<PathSegment>,
    pub fill: Option<creative_domain::Color>,
    pub stroke: Option<StrokeStyle>,
    pub fill_rule: FillRule,
    pub transform: creative_domain::Transform2D,
}

/// Build smooth path segments from a polyline of points.
///
/// Fits a uniform Catmull-Rom spline through the input points, converted
/// to cubic bezier segments (CubicTo). The curve passes through every
/// input point with continuous tangent direction, which is the classic
/// pen-tool stroke fit; the first/last points are extended naturally.
/// This turns jagged pointer samples into smooth bezier curves.
pub fn smooth_segments(points: &[Point2]) -> Vec<PathSegment> {
    if points.len() < 2 {
        return Vec::new();
    }

    let mut segments = vec![PathSegment::MoveTo(points[0])];

    if points.len() == 2 {
        segments.push(PathSegment::LineTo(points[1]));
        return segments;
    }

    // Catmull-Rom: for each segment (p1 -> p2) the tangent at p1 is
    // (p2 - p0) / 2 and at p2 is (p3 - p1) / 2; converting to bezier
    // control points multiplies tangents by 1/3.
    let mut index = 0;
    while index + 1 < points.len() {
        let p0 = if index == 0 {
            points[0]
        } else {
            points[index - 1]
        };
        let p1 = points[index];
        let p2 = points[index + 1];
        let p3 = if index + 2 < points.len() {
            points[index + 2]
        } else {
            p2
        };

        let c1 = Point2::new(p1.x + (p2.x - p0.x) / 6.0, p1.y + (p2.y - p0.y) / 6.0);
        let c2 = Point2::new(p2.x - (p3.x - p1.x) / 6.0, p2.y - (p3.y - p1.y) / 6.0);
        segments.push(PathSegment::CubicTo(c1, c2, p2));
        index += 1;
    }

    segments
}

/// Deterministic pseudo-noise in `[-1, 1]` for hand-drawn wobble.
///
/// Seeded by point index and quantized position, so the same stroke always
/// wobbles the same way: the live preview and the committed stroke agree,
/// and re-rendering never makes a line crawl.
fn wobble_noise(index: usize, point: Point2) -> f64 {
    let mut h = (index as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    h ^= ((point.x * 4.0).round() as i64 as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    h ^= ((point.y * 4.0).round() as i64 as u64).wrapping_mul(0x1656_667B_19E3_7799);
    // SplitMix64 finalizer
    h ^= h >> 30;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 27;
    h = h.wrapping_mul(0x94D0_49BB_1331_11EB);
    h ^= h >> 31;
    (h as f64 / u64::MAX as f64) * 2.0 - 1.0
}

/// Offset the interior points of a polyline with a small, deterministic
/// perpendicular wobble so it reads as drawn by hand instead of ruled.
///
/// Endpoints stay exact (a hand-drawn line still starts and ends where the
/// user put it down). Long segments are subdivided first, so even a
/// two-point straight drag gains a gentle human unevenness.
/// `amount` is `0.0` (perfectly straight/smooth) to `1.0` (very loose sketch).
pub fn hand_drawn_points(points: &[Point2], amount: f32) -> Vec<Point2> {
    let amount = amount.clamp(0.0, 1.0) as f64;
    if amount <= 0.0 || points.len() < 2 {
        return points.to_vec();
    }

    // Subdivide long segments so wobble has somewhere to act.
    let mut dense: Vec<Point2> = Vec::with_capacity(points.len() * 2);
    dense.push(points[0]);
    for pair in points.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let len = a.distance_to(b);
        let steps = (len / 24.0).floor() as usize;
        for s in 1..=steps {
            let t = s as f64 / (steps + 1) as f64;
            dense.push(Point2::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t));
        }
        dense.push(b);
    }

    let mut out = Vec::with_capacity(dense.len());
    for (i, p) in dense.iter().enumerate() {
        if i == 0 || i + 1 == dense.len() {
            out.push(*p);
            continue;
        }
        let prev = dense[i - 1];
        let next = dense[i + 1];
        let dir = Point2::new(next.x - prev.x, next.y - prev.y);
        let len = dir.x.hypot(dir.y).max(1.0e-6);
        let normal = Point2::new(-dir.y / len, dir.x / len);
        let seg = prev.distance_to(*p).min(p.distance_to(next));
        let magnitude = amount * (seg * 0.22).min(3.0);
        let offset = wobble_noise(i, *p) * magnitude;
        out.push(Point2::new(
            p.x + normal.x * offset,
            p.y + normal.y * offset,
        ));
    }
    out
}

/// Smooth path segments with an optional hand-drawn wobble applied first.
/// `amount = 0` is exactly [`smooth_segments`].
pub fn hand_drawn_segments(points: &[Point2], amount: f32) -> Vec<PathSegment> {
    if amount <= 0.0 || points.len() < 2 {
        return smooth_segments(points);
    }
    smooth_segments(&hand_drawn_points(points, amount))
}

/// Filled outline segments for a variable-width stroke.
///
/// Builds the left edge forward and the right edge backward around the
/// centreline, closed with simple round caps — the outline a real
/// pressure/velocity-responsive brush paints. `widths` aligns with
/// `points`; extra points reuse the last width.
pub fn stroke_outline_segments(points: &[Point2], widths: &[f32]) -> Vec<PathSegment> {
    if points.len() < 2 || widths.is_empty() {
        return Vec::new();
    }
    let width_at = |i: usize| widths[i.min(widths.len() - 1)].max(0.1) as f64;

    let mut left: Vec<Point2> = Vec::with_capacity(points.len());
    let mut right: Vec<Point2> = Vec::with_capacity(points.len());
    for (i, p) in points.iter().enumerate() {
        let prev = if i == 0 { points[0] } else { points[i - 1] };
        let next = if i + 1 == points.len() {
            points[i]
        } else {
            points[i + 1]
        };
        let dir = Point2::new(next.x - prev.x, next.y - prev.y);
        let len = dir.x.hypot(dir.y).max(1.0e-6);
        let normal = Point2::new(-dir.y / len, dir.x / len);
        let half = width_at(i) * 0.5;
        left.push(Point2::new(p.x + normal.x * half, p.y + normal.y * half));
        right.push(Point2::new(p.x - normal.x * half, p.y - normal.y * half));
    }

    // Round cap points sweeping from `from` direction to `to` direction
    // around `centre` (used at both stroke ends).
    let cap_points = |centre: Point2, from: Point2, to: Point2, r: f64| -> Vec<Point2> {
        let mut pts = Vec::new();
        for k in 1..4 {
            let theta = std::f64::consts::PI * k as f64 / 4.0;
            let (sin, cos) = theta.sin_cos();
            pts.push(Point2::new(
                centre.x + (from.x * cos + to.x * sin) * r,
                centre.y + (from.y * cos + to.y * sin) * r,
            ));
        }
        pts
    };
    let edge_dir = |at_start: bool| -> (Point2, Point2) {
        let (a, b) = if at_start {
            (points[0], points[1])
        } else {
            (points[points.len() - 2], points[points.len() - 1])
        };
        let dir = Point2::new(b.x - a.x, b.y - a.y);
        let len = dir.x.hypot(dir.y).max(1.0e-6);
        let d = Point2::new(dir.x / len, dir.y / len);
        (d, Point2::new(-d.y, d.x))
    };

    let mut segments = vec![PathSegment::MoveTo(left[0])];
    segments.extend(left[1..].iter().map(|p| PathSegment::LineTo(*p)));
    // Round cap at the tip (sweeping through the direction of travel),
    // then the right edge back to the start.
    let (tip_dir, tip_normal) = edge_dir(false);
    let tip_r = width_at(points.len() - 1) * 0.5;
    for p in cap_points(*points.last().unwrap(), tip_normal, tip_dir, tip_r) {
        segments.push(PathSegment::LineTo(p));
    }
    segments.extend(right.iter().rev().map(|p| PathSegment::LineTo(*p)));
    // Round cap back at the start.
    let (start_dir, start_normal) = edge_dir(true);
    let neg_start = Point2::new(-start_normal.x, -start_normal.y);
    let back = Point2::new(-start_dir.x, -start_dir.y);
    for p in cap_points(points[0], neg_start, back, width_at(0) * 0.5) {
        segments.push(PathSegment::LineTo(p));
    }
    segments.push(PathSegment::ClosePath);
    segments
}

impl PathGeometry {
    pub fn new() -> Self {
        Self {
            id: GeometryId::new(),
            segments: Vec::new(),
            fill: None,
            stroke: Some(StrokeStyle::default()),
            fill_rule: FillRule::NonZero,
            transform: creative_domain::Transform2D::IDENTITY,
        }
    }

    pub fn bounding_box(&self) -> creative_domain::Rect {
        let mut points = Vec::new();
        for seg in &self.segments {
            match seg {
                PathSegment::MoveTo(p) | PathSegment::LineTo(p) => points.push(*p),
                PathSegment::CubicTo(_, _, p) => points.push(*p),
                PathSegment::ClosePath => {}
            }
        }
        BoundingBox::from_points(&points)
            .map(|bb| creative_domain::Rect::new(bb.min, bb.max))
            .unwrap_or(creative_domain::Rect::new(
                creative_domain::Point2::new(0.0, 0.0),
                creative_domain::Point2::new(0.0, 0.0),
            ))
    }

    pub fn transform(&mut self, transform: creative_domain::Transform2D) {
        self.transform = transform * self.transform;
        for seg in &mut self.segments {
            match seg {
                PathSegment::MoveTo(p) | PathSegment::LineTo(p) => {
                    *p = transform.transform_point(*p)
                }
                PathSegment::CubicTo(c1, c2, p) => {
                    *c1 = transform.transform_point(*c1);
                    *c2 = transform.transform_point(*c2);
                    *p = transform.transform_point(*p);
                }
                PathSegment::ClosePath => {}
            }
        }
    }
}

impl Default for PathGeometry {
    fn default() -> Self {
        Self::new()
    }
}

/// Shape geometry (primitive shapes)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShapeGeometry {
    pub id: GeometryId,
    pub shape_type: ShapeType,
    pub rect: creative_domain::Rect,
    pub fill: Option<creative_domain::Color>,
    pub stroke: Option<StrokeStyle>,
    pub transform: creative_domain::Transform2D,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShapeType {
    Rectangle,
    Ellipse,
    Line,
    RoundedRectangle { radius: u32 },
    Polygon { sides: u32 },
    Star { points: u32, inner_radius: u32 },
}

impl ShapeGeometry {
    pub fn new(shape_type: ShapeType, rect: creative_domain::Rect) -> Self {
        Self {
            id: GeometryId::new(),
            shape_type,
            rect,
            fill: None,
            stroke: Some(StrokeStyle::default()),
            transform: creative_domain::Transform2D::IDENTITY,
        }
    }

    pub fn bounding_box(&self) -> creative_domain::Rect {
        self.rect
    }

    pub fn transform(&mut self, transform: creative_domain::Transform2D) {
        self.transform = transform * self.transform;
        let center = self.rect.center();
        let new_center = transform.transform_point(center);
        let half_w = self.rect.width() * 0.5;
        let half_h = self.rect.height() * 0.5;
        self.rect = creative_domain::Rect::new(
            creative_domain::Point2::new(new_center.x - half_w, new_center.y - half_h),
            creative_domain::Point2::new(new_center.x + half_w, new_center.y + half_h),
        );
    }
}

/// Text geometry
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TextGeometry {
    pub id: GeometryId,
    pub content: String,
    pub font_family: String,
    pub font_size: f32,
    pub position: creative_domain::Point2,
    pub fill: Option<creative_domain::Color>,
    pub stroke: Option<StrokeStyle>,
    pub transform: creative_domain::Transform2D,
}

impl TextGeometry {
    pub fn new(content: String, position: creative_domain::Point2) -> Self {
        Self {
            id: GeometryId::new(),
            content,
            font_family: "sans-serif".to_string(),
            font_size: 16.0,
            position,
            fill: Some(creative_domain::Color::BLACK),
            stroke: None,
            transform: creative_domain::Transform2D::IDENTITY,
        }
    }

    pub fn bounding_box(&self) -> creative_domain::Rect {
        let width = self.content.len() as f64 * self.font_size as f64 * 0.6;
        let height = self.font_size as f64 * 1.2;
        creative_domain::Rect::new(
            self.position,
            creative_domain::Point2::new(self.position.x + width, self.position.y + height),
        )
    }

    pub fn transform(&mut self, transform: creative_domain::Transform2D) {
        self.transform = transform * self.transform;
        self.position = transform.transform_point(self.position);
    }
}

/// Image geometry
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImageGeometry {
    pub id: GeometryId,
    pub image_id: uuid::Uuid,
    pub rect: creative_domain::Rect,
    pub opacity: f32,
    pub transform: creative_domain::Transform2D,
    /// Decoded RGBA8 pixels (`pixel_width * pixel_height * 4` bytes).
    /// Carried with the geometry so imported images persist in the
    /// document, survive save/reload, and can be colour-picked at any
    /// point. Empty for legacy documents (rendering then relies on a
    /// caller-side texture cache keyed by `image_id`).
    #[serde(default)]
    pub pixels: Vec<u8>,
    #[serde(default)]
    pub pixel_width: u32,
    #[serde(default)]
    pub pixel_height: u32,
}

impl ImageGeometry {
    pub fn new(image_id: uuid::Uuid, rect: creative_domain::Rect) -> Self {
        Self {
            id: GeometryId::new(),
            image_id,
            rect,
            opacity: 1.0,
            transform: creative_domain::Transform2D::IDENTITY,
            pixels: Vec::new(),
            pixel_width: 0,
            pixel_height: 0,
        }
    }

    /// Create with decoded RGBA8 pixels attached.
    pub fn with_pixels(
        image_id: uuid::Uuid,
        rect: creative_domain::Rect,
        rgba: Vec<u8>,
        pixel_width: u32,
        pixel_height: u32,
    ) -> Self {
        Self {
            pixels: rgba,
            pixel_width,
            pixel_height,
            ..Self::new(image_id, rect)
        }
    }

    /// Sample the RGBA colour at a world point inside the image rect.
    /// Returns `None` outside the rect or when no pixels are stored.
    pub fn color_at(&self, world: Point2) -> Option<creative_domain::Color> {
        if self.pixels.is_empty() || self.pixel_width == 0 || self.pixel_height == 0 {
            return None;
        }
        let w = self.rect.width();
        let h = self.rect.height();
        if w <= 0.0 || h <= 0.0 {
            return None;
        }
        let u = (world.x - self.rect.min.x) / w;
        let v = (world.y - self.rect.min.y) / h;
        if !(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v) {
            return None;
        }
        let x = ((u * self.pixel_width as f64) as u32).min(self.pixel_width - 1);
        let y = ((v * self.pixel_height as f64) as u32).min(self.pixel_height - 1);
        let i = ((y * self.pixel_width + x) * 4) as usize;
        let px = self.pixels.get(i..i + 4)?;
        Some(creative_domain::Color::new(
            px[0] as f32 / 255.0,
            px[1] as f32 / 255.0,
            px[2] as f32 / 255.0,
            px[3] as f32 / 255.0,
        ))
    }

    pub fn bounding_box(&self) -> creative_domain::Rect {
        self.rect
    }

    pub fn transform(&mut self, transform: creative_domain::Transform2D) {
        self.transform = transform * self.transform;
        let center = self.rect.center();
        let new_center = transform.transform_point(center);
        let half_w = self.rect.width() * 0.5;
        let half_h = self.rect.height() * 0.5;
        self.rect = creative_domain::Rect::new(
            creative_domain::Point2::new(new_center.x - half_w, new_center.y - half_h),
            creative_domain::Point2::new(new_center.x + half_w, new_center.y + half_h),
        );
    }
}

/// Group geometry (container for other geometries)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GroupGeometry {
    pub id: GeometryId,
    pub children: Vec<GeometryId>,
    pub transform: creative_domain::Transform2D,
}

impl GroupGeometry {
    pub fn new(children: Vec<GeometryId>) -> Self {
        Self {
            id: GeometryId::new(),
            children,
            transform: creative_domain::Transform2D::IDENTITY,
        }
    }

    pub fn bounding_box(&self) -> creative_domain::Rect {
        creative_domain::Rect::new(
            creative_domain::Point2::new(0.0, 0.0),
            creative_domain::Point2::new(0.0, 0.0),
        )
    }

    pub fn transform(&mut self, transform: creative_domain::Transform2D) {
        self.transform = transform * self.transform;
    }
}

/// Geometry registry for managing geometry objects
#[derive(Debug, Default)]
pub struct GeometryRegistry {
    geometries: HashMap<GeometryId, Geometry>,
}

impl GeometryRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&mut self, geometry: Geometry) -> GeometryId {
        let id = geometry.id();
        self.geometries.insert(id, geometry);
        id
    }

    pub fn get(&self, id: GeometryId) -> Option<&Geometry> {
        self.geometries.get(&id)
    }

    pub fn get_mut(&mut self, id: GeometryId) -> Option<&mut Geometry> {
        self.geometries.get_mut(&id)
    }

    pub fn remove(&mut self, id: GeometryId) -> Option<Geometry> {
        self.geometries.remove(&id)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&GeometryId, &Geometry)> {
        self.geometries.iter()
    }

    pub fn len(&self) -> usize {
        self.geometries.len()
    }
    pub fn is_empty(&self) -> bool {
        self.geometries.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use creative_domain::{Point2, Rect};

    #[test]
    fn test_geometry_id() {
        let id1 = GeometryId::new();
        let id2 = GeometryId::new();
        assert_ne!(id1, id2);
    }

    #[test]
    fn test_bounding_box() {
        let bb = BoundingBox::new(Point2::new(0.0, 0.0), Point2::new(100.0, 100.0));
        assert_eq!(bb.width(), 100.0);
        assert_eq!(bb.height(), 100.0);
        assert_eq!(bb.center(), Point2::new(50.0, 50.0));
        assert!(bb.contains(Point2::new(50.0, 50.0)));
        assert!(!bb.contains(Point2::new(150.0, 50.0)));
    }

    #[test]
    fn test_path_geometry() {
        let mut path = PathGeometry::new();
        path.segments
            .push(PathSegment::MoveTo(Point2::new(0.0, 0.0)));
        path.segments
            .push(PathSegment::LineTo(Point2::new(100.0, 100.0)));
        let bbox = path.bounding_box();
        assert!(bbox.width() > 0.0);
        assert!(bbox.height() > 0.0);
    }

    #[test]
    fn test_shape_geometry() {
        let rect = Rect::new(Point2::new(0.0, 0.0), Point2::new(100.0, 50.0));
        let shape = ShapeGeometry::new(ShapeType::Rectangle, rect);
        assert_eq!(shape.rect, rect);
        assert_eq!(shape.shape_type, ShapeType::Rectangle);
    }

    #[test]
    fn hand_drawn_zero_amount_is_exact_and_endpoints_fixed() {
        let pts = vec![Point2::new(0.0, 0.0), Point2::new(100.0, 0.0)];
        assert_eq!(hand_drawn_points(&pts, 0.0), pts);
        let wobbled = hand_drawn_points(&pts, 1.0);
        assert_eq!(wobbled.first(), pts.first());
        assert_eq!(wobbled.last(), pts.last());
        // A long straight drag gains interior points that actually deviate.
        assert!(wobbled.len() > 2);
        assert!(wobbled.iter().any(|p| p.y.abs() > 0.01));
    }

    #[test]
    fn hand_drawn_is_deterministic() {
        let pts: Vec<Point2> = (0..10).map(|i| Point2::new(i as f64 * 20.0, 0.0)).collect();
        assert_eq!(hand_drawn_points(&pts, 0.6), hand_drawn_points(&pts, 0.6));
        assert_ne!(hand_drawn_points(&pts, 0.0), hand_drawn_points(&pts, 0.6));
    }

    #[test]
    fn stroke_outline_wraps_centreline_with_width() {
        let pts = vec![Point2::new(0.0, 0.0), Point2::new(100.0, 0.0)];
        let segs = stroke_outline_segments(&pts, &[10.0, 10.0]);
        assert!(matches!(segs.first(), Some(PathSegment::MoveTo(_))));
        assert!(matches!(segs.last(), Some(PathSegment::ClosePath)));
        // Vertical extent of the outline is the stroke width (± caps).
        let mut ys: Vec<f64> = segs
            .iter()
            .filter_map(|s| match s {
                PathSegment::MoveTo(p) | PathSegment::LineTo(p) => Some(p.y),
                _ => None,
            })
            .collect();
        ys.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let height = ys.last().unwrap() - ys.first().unwrap();
        assert!(
            (height - 10.0).abs() < 0.01,
            "outline height {height} != width 10"
        );
    }
}
