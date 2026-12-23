//! 2D geometry primitives and distance calculation algorithms for DRC.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Point2D {
    pub x: f64,
    pub y: f64,
}

impl Point2D {
    pub const ZERO: Self = Self { x: 0.0, y: 0.0 };

    pub fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    pub fn distance_to(&self, other: Point2D) -> f64 {
        let dx = self.x - other.x;
        let dy = self.y - other.y;
        (dx * dx + dy * dy).sqrt()
    }

    pub fn distance_squared(&self, other: Point2D) -> f64 {
        let dx = self.x - other.x;
        let dy = self.y - other.y;
        dx * dx + dy * dy
    }

    pub fn rotate_around(&self, center: Point2D, angle_rad: f64) -> Point2D {
        let cos_a = angle_rad.cos();
        let sin_a = angle_rad.sin();
        let dx = self.x - center.x;
        let dy = self.y - center.y;
        Point2D {
            x: center.x + dx * cos_a - dy * sin_a,
            y: center.y + dx * sin_a + dy * cos_a,
        }
    }

    /// Rotate around `center` using KiCad's stored footprint-angle convention.
    ///
    /// KiCad stores footprint orientation as a counter-clockwise angle in its
    /// Y-up coordinate system. Board coordinates in this crate are Y-down, so
    /// the equivalent physical transform is a rotation by `-angle_deg` with the
    /// standard matrix. Keeping the conversion in one place prevents pad
    /// positions, canvas outlines, and Gerber flashes from disagreeing with KiCad.
    pub fn rotate_around_kicad(&self, center: Point2D, angle_deg: f64) -> Point2D {
        self.rotate_around(center, -angle_deg.to_radians())
    }
}

impl From<(f64, f64)> for Point2D {
    fn from((x, y): (f64, f64)) -> Self {
        Point2D { x, y }
    }
}

impl From<Point2D> for (f64, f64) {
    fn from(p: Point2D) -> Self {
        (p.x, p.y)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Segment2D {
    pub start: Point2D,
    pub end: Point2D,
}

impl Segment2D {
    pub fn new(start: Point2D, end: Point2D) -> Self {
        Self { start, end }
    }

    pub fn length(&self) -> f64 {
        self.start.distance_to(self.end)
    }

    /// Shortest distance from a point to this line segment
    pub fn distance_to_point(&self, point: Point2D) -> f64 {
        let l2 = self.start.distance_squared(self.end);
        if l2 < 1e-12 {
            return self.start.distance_to(point);
        }
        // Project point onto segment: t = [(p - a) . (b - a)] / |b - a|^2
        let t = ((point.x - self.start.x) * (self.end.x - self.start.x)
            + (point.y - self.start.y) * (self.end.y - self.start.y))
            / l2;
        let t_clamped = t.clamp(0.0, 1.0);
        let projection = Point2D {
            x: self.start.x + t_clamped * (self.end.x - self.start.x),
            y: self.start.y + t_clamped * (self.end.y - self.start.y),
        };
        point.distance_to(projection)
    }

    /// Shortest distance between two line segments in 2D
    pub fn distance_to_segment(&self, other: &Segment2D) -> f64 {
        if self.intersects(other) {
            return 0.0;
        }
        let d1 = self.distance_to_point(other.start);
        let d2 = self.distance_to_point(other.end);
        let d3 = other.distance_to_point(self.start);
        let d4 = other.distance_to_point(self.end);
        d1.min(d2).min(d3).min(d4)
    }

    /// Checks if two segments intersect
    pub fn intersects(&self, other: &Segment2D) -> bool {
        fn ccw(a: Point2D, b: Point2D, c: Point2D) -> bool {
            (c.y - a.y) * (b.x - a.x) > (b.y - a.y) * (c.x - a.x)
        }
        let a = self.start;
        let b = self.end;
        let c = other.start;
        let d = other.end;
        (ccw(a, c, d) != ccw(b, c, d)) && (ccw(a, b, c) != ccw(a, b, d))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Rect2D {
    pub min_x: f64,
    pub min_y: f64,
    pub max_x: f64,
    pub max_y: f64,
}

impl Rect2D {
    pub fn new(min_x: f64, min_y: f64, max_x: f64, max_y: f64) -> Self {
        Self {
            min_x,
            min_y,
            max_x,
            max_y,
        }
    }

    pub fn width(&self) -> f64 {
        (self.max_x - self.min_x).max(0.0)
    }

    pub fn height(&self) -> f64 {
        (self.max_y - self.min_y).max(0.0)
    }

    pub fn from_center_size(center: Point2D, width: f64, height: f64) -> Self {
        let half_w = width / 2.0;
        let half_h = height / 2.0;
        Self {
            min_x: center.x - half_w,
            min_y: center.y - half_h,
            max_x: center.x + half_w,
            max_y: center.y + half_h,
        }
    }

    pub fn contains_point(&self, p: Point2D) -> bool {
        p.x >= self.min_x && p.x <= self.max_x && p.y >= self.min_y && p.y <= self.max_y
    }

    pub fn distance_to_point(&self, p: Point2D) -> f64 {
        let dx = (self.min_x - p.x).max(0.0).max(p.x - self.max_x);
        let dy = (self.min_y - p.y).max(0.0).max(p.y - self.max_y);
        (dx * dx + dy * dy).sqrt()
    }

    /// Approximate distance from rect boundary to segment
    pub fn distance_to_segment(&self, seg: &Segment2D) -> f64 {
        // If either endpoint is inside, distance is 0
        if self.contains_point(seg.start) || self.contains_point(seg.end) {
            return 0.0;
        }
        let top_left = Point2D::new(self.min_x, self.min_y);
        let top_right = Point2D::new(self.max_x, self.min_y);
        let bot_right = Point2D::new(self.max_x, self.max_y);
        let bot_left = Point2D::new(self.min_x, self.max_y);

        let edges = [
            Segment2D::new(top_left, top_right),
            Segment2D::new(top_right, bot_right),
            Segment2D::new(bot_right, bot_left),
            Segment2D::new(bot_left, top_left),
        ];

        let mut min_d = f64::MAX;
        for edge in &edges {
            let d = seg.distance_to_segment(edge);
            if d < min_d {
                min_d = d;
            }
        }
        min_d
    }

    /// Distance between two rects
    pub fn distance_to_rect(&self, other: &Rect2D) -> f64 {
        let dx = (self.min_x - other.max_x)
            .max(0.0)
            .max(other.min_x - self.max_x);
        let dy = (self.min_y - other.max_y)
            .max(0.0)
            .max(other.min_y - self.max_y);
        (dx * dx + dy * dy).sqrt()
    }
}
