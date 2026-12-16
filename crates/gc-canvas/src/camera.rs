use super::{SceneBounds, V};

/// The world position at the viewport center and the scale in pixels per world unit.
#[derive(Clone, Copy, Debug)]
pub struct Camera {
    pub center: V,
    pub zoom: f32,
}

impl Camera {
    pub fn fit(bounds: Option<SceneBounds>, size: V) -> Self {
        let Some(bounds) = bounds else {
            return Self {
                center: V::ZERO,
                zoom: 1.0,
            };
        };
        let extent = bounds.max - bounds.min;
        let zoom = ((size.x - 64.).max(1.) / extent.x)
            .min((size.y - 64.).max(1.) / extent.y)
            .min(1.);
        Self {
            center: (bounds.max + bounds.min) * 0.5,
            zoom,
        }
    }

    pub fn screen(self, world: V, size: V) -> V {
        (world - self.center) * self.zoom + size * 0.5
    }
    pub fn world(self, screen: V, size: V) -> V {
        (screen - size * 0.5) * self.zoom.recip() + self.center
    }
    pub fn zoom_at(&mut self, factor: f32, at: V, size: V) {
        let before = self.world(at, size);
        self.zoom = (self.zoom * factor).clamp(1e-8, 4.);
        self.center += before - self.world(at, size);
    }
}

/// World-aligned dots remain stationary relative to cards during a pan. Decimate
/// in powers of two so fitting a very large board never creates a dense mesh.
pub(super) fn grid(camera: Camera, size: V) -> (V, f32) {
    let mut step = 20. * camera.zoom.max(1e-8);
    while step < 12. {
        step *= 2.;
    }
    let zero = camera.screen(V::ZERO, size);
    (
        V::new(zero.x.rem_euclid(step), zero.y.rem_euclid(step)),
        step,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoom_is_anchored_at_the_cursor_and_fit_handles_negative_coordinates() {
        let viewport = V::new(640., 480.);
        let bounds = SceneBounds {
            min: V::new(-720., -290.),
            max: V::new(1300., 310.),
        };
        let mut camera = Camera::fit(Some(bounds), viewport);
        assert!(camera.screen(bounds.min, viewport).x >= 31.99);
        let cursor = V::new(180., 301.);
        let world = camera.world(cursor, viewport);
        camera.zoom_at(2., cursor, viewport);
        assert!((camera.screen(world, viewport) - cursor).length() < 0.001);
    }

    #[test]
    fn grid_tracks_a_panned_world_origin_and_stays_sparse_when_fitted() {
        let size = V::new(800., 600.);
        let mut camera = Camera {
            center: V::new(517., -12.),
            zoom: 1.,
        };
        let (first, step) = grid(camera, size);
        assert_eq!(first, V::new(3., 12.));
        assert_eq!(step, 20.);
        camera.zoom = 1e-8;
        let (first, step) = grid(camera, size);
        assert!((12.0..24.0).contains(&step));
        assert!((0.0..step).contains(&first.x));
    }
}
