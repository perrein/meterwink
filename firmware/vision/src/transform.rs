//! Rotations and shifts of the plane.

/// A rotation followed by a shift. Positions are in pixels, y pointing down; the centre of
/// the first pixel is at (0.5, 0.5).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transform {
    pub(crate) cos: f32,
    pub(crate) sin: f32,
    shift: (f32, f32),
}

impl Transform {
    pub const IDENTITY: Self = Self { cos: 1.0, sin: 0.0, shift: (0.0, 0.0) };

    /// From the straightened picture to the photo, when the photo of the given size must be
    /// turned clockwise by `degrees` to be straight. The picture always lies, even when the photo stands.
    pub fn straighten(degrees: f32, width: usize, height: usize) -> Self {
        if degrees == 0.0 && width >= height {
            return Self::IDENTITY;
        }
        let (sin, cos) = libm::sincosf(-degrees.to_radians());
        // Around this pixel: the settings of existing devices depend on it.
        let centre = |width, height| ((width / 2) as f32 + 0.5, (height / 2) as f32 + 0.5);
        let picture = centre(width.max(height), width.min(height));
        Self::moving(cos, sin, picture, centre(width, height))
    }

    /// The transform that turns by the given angle and moves `from` to `to`.
    fn moving(cos: f32, sin: f32, from: (f32, f32), to: (f32, f32)) -> Self {
        let turned = Self { cos, sin, shift: (0.0, 0.0) }.apply(from);
        Self { cos, sin, shift: (to.0 - turned.0, to.1 - turned.1) }
    }

    /// The transform that best moves two points to two others, which are about as far from
    /// each other. Returns `None` if the points of a pair are the same.
    pub fn between(from: [(f32, f32); 2], to: [(f32, f32); 2]) -> Option<Self> {
        let vector = |[a, b]: [(f32, f32); 2]| (b.0 - a.0, b.1 - a.1);
        let middle = |[a, b]: [(f32, f32); 2]| ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
        let (u, v) = (vector(from), vector(to));
        let dot = u.0 * v.0 + u.1 * v.1;
        let cross = u.0 * v.1 - u.1 * v.0;
        let length = libm::hypotf(dot, cross);
        (length > 0.0).then(|| Self::moving(dot / length, cross / length, middle(from), middle(to)))
    }

    pub fn apply(&self, (x, y): (f32, f32)) -> (f32, f32) {
        (self.cos * x - self.sin * y + self.shift.0, self.sin * x + self.cos * y + self.shift.1)
    }

    /// This transform, then `next`.
    pub fn then(&self, next: &Self) -> Self {
        Self {
            cos: next.cos * self.cos - next.sin * self.sin,
            sin: next.sin * self.cos + next.cos * self.sin,
            shift: next.apply(self.shift),
        }
    }

    pub fn degrees(&self) -> f32 {
        libm::atan2f(self.sin, self.cos).to_degrees()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[track_caller]
    fn near(a: (f32, f32), b: (f32, f32)) {
        assert!((a.0 - b.0).abs() < 0.01 && (a.1 - b.1).abs() < 0.01, "{a:?} {b:?}");
    }

    #[test]
    fn straightens_like_the_original() {
        // Turning clockwise by 90 degrees brings the left of the photo to the top.
        let t = Transform::straighten(90.0, 100, 100);
        near(t.apply((50.5, 10.5)), (10.5, 50.5));
        assert_eq!(Transform::straighten(0.0, 640, 480), Transform::IDENTITY);
        // A standing photo fills the picture.
        let t = Transform::straighten(90.0, 480, 640);
        near(t.apply((1.5, 1.5)), (1.5, 639.5));
        near(t.apply((639.5, 479.5)), (479.5, 1.5));
    }

    #[test]
    fn follows_two_points() {
        let truth = Transform::straighten(3.0, 640, 480);
        let from = [(100.0, 80.0), (500.0, 300.0)];
        let found = Transform::between(from, from.map(|p| truth.apply(p))).unwrap();
        near(found.apply((320.0, 400.0)), truth.apply((320.0, 400.0)));
        assert!((found.degrees() + 3.0).abs() < 0.01);
        assert_eq!(Transform::between([(1.0, 1.0); 2], from), None);
    }

    #[test]
    fn chains() {
        let a = Transform::straighten(20.0, 640, 480);
        let b = Transform::between([(0.0, 0.0), (10.0, 0.0)], [(5.0, 5.0), (5.0, 15.0)]).unwrap();
        near(a.then(&b).apply((12.0, 34.0)), b.apply(a.apply((12.0, 34.0))));
    }
}
