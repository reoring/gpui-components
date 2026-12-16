//! Geometry and document data shared by offline renderers and interactive editors.
//! Neither parsing nor editing a document requires GPUI or a native renderer.

#![forbid(unsafe_code)]

use std::ops::{Add, AddAssign, Mul, Sub, SubAssign};

#[cfg(feature = "scenes")]
pub mod canvas;
#[cfg(feature = "scenes")]
pub mod excalidraw;
#[cfg(feature = "markdown")]
pub mod markdown;
#[cfg(feature = "markdown")]
pub use markdown::{DiagramBlock, DiagramKind};

/// A point or displacement in layout units.
#[derive(Debug, Clone, Copy, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Vec2 {
    pub x: f32,
    pub y: f32,
}

impl Vec2 {
    pub const ZERO: Vec2 = Vec2 { x: 0.0, y: 0.0 };

    pub const fn new(x: f32, y: f32) -> Vec2 {
        Vec2 { x, y }
    }

    pub fn length(self) -> f32 {
        self.x.hypot(self.y)
    }

    /// Point at `radius` from the origin in direction `angle` (radians).
    pub fn polar(angle: f32, radius: f32) -> Vec2 {
        let (sin, cos) = angle.sin_cos();
        Vec2::new(cos * radius, sin * radius)
    }
}

impl Add for Vec2 {
    type Output = Vec2;
    fn add(self, rhs: Vec2) -> Vec2 {
        Vec2::new(self.x + rhs.x, self.y + rhs.y)
    }
}

impl Sub for Vec2 {
    type Output = Vec2;
    fn sub(self, rhs: Vec2) -> Vec2 {
        Vec2::new(self.x - rhs.x, self.y - rhs.y)
    }
}

impl Mul<f32> for Vec2 {
    type Output = Vec2;
    fn mul(self, rhs: f32) -> Vec2 {
        Vec2::new(self.x * rhs, self.y * rhs)
    }
}

impl AddAssign for Vec2 {
    fn add_assign(&mut self, rhs: Vec2) {
        *self = *self + rhs;
    }
}

impl SubAssign for Vec2 {
    fn sub_assign(&mut self, rhs: Vec2) {
        *self = *self - rhs;
    }
}
