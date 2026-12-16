use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Rectangle,
    Diamond,
    Ellipse,
    Line,
    Arrow,
    Freedraw,
    Text,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Rectangle => "rectangle",
            Self::Diamond => "diamond",
            Self::Ellipse => "ellipse",
            Self::Line => "line",
            Self::Arrow => "arrow",
            Self::Freedraw => "freedraw",
            Self::Text => "text",
        }
    }

    pub fn is_path(self) -> bool {
        matches!(self, Self::Line | Self::Arrow | Self::Freedraw)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FillStyle {
    Solid,
    Hachure,
    CrossHatch,
}

impl FillStyle {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Solid => "solid",
            Self::Hachure => "hachure",
            Self::CrossHatch => "cross-hatch",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub min: Point,
    pub max: Point,
}

impl Rect {
    pub fn new(a: Point, b: Point) -> Self {
        Self {
            min: Point::new(a.x.min(b.x), a.y.min(b.y)),
            max: Point::new(a.x.max(b.x), a.y.max(b.y)),
        }
    }

    pub fn include(&mut self, point: Point) {
        self.min = Self::new(self.min, point).min;
        self.max = Self::new(self.max, point).max;
    }

    pub fn size(self) -> Point {
        self.max - self.min
    }

    pub fn center(self) -> Point {
        (self.min + self.max) * 0.5
    }

    pub fn expand(self, amount: f32) -> Self {
        let inset = Point::new(amount, amount);
        Self::new(self.min - inset, self.max + inset)
    }

    pub fn corners(self) -> [Point; 4] {
        [
            self.min,
            Point::new(self.max.x, self.min.y),
            self.max,
            Point::new(self.min.x, self.max.y),
        ]
    }
}

fn rotate(p: Point, angle: f32) -> Point {
    if angle == 0. {
        return p;
    }
    let (s, c) = angle.sin_cos();
    Point::new(p.x * c - p.y * s, p.y * c + p.x * s)
}

/// Paths store offsets from the first point, *not* from the top left of the
/// bounding box. In particular, a leftward arrow has negative local x values.
#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
    pub kind: Kind,
    pub origin: Point,
    pub angle: f32,
    pub stroke: u32,
    pub fill: u32,
    pub width: f32,
    pub dash: Option<[f32; 2]>,
    pub opacity: f32,
    pub rounded: bool,
    /// Adaptive corner radius cap. None means proportional corners when rounded.
    pub radius: Option<f32>,
    pub seed: u32,
    pub roughness: f32,
    pub fill_style: FillStyle,
    pub pressures: Vec<f32>,
    pub simulate_pressure: bool,
    pub constant_width: bool,
    pub streamline: f32,
    pub font_family: u32,
    pub locked: bool,
    pub text: String,
    pub font_size: f32,
    pub line_height: f32,
    pub alignment: f32,
    pub vertical_alignment: f32,
    pub heads: [bool; 2],
    pub(super) local: Rect,
    pub(super) points: Vec<Point>,
}

impl Shape {
    pub fn new(kind: Kind, origin: Point) -> Self {
        // Excalidraw file defaults, not application chrome colours.
        Self {
            kind,
            origin,
            angle: 0.,
            stroke: 0x1e1e1eff,
            fill: 0,
            width: 2.,
            dash: None,
            opacity: 1.,
            rounded: matches!(kind, Kind::Rectangle | Kind::Diamond | Kind::Arrow),
            radius: (kind == Kind::Rectangle).then_some(32.),
            seed: 0,
            roughness: 1.,
            fill_style: FillStyle::Solid,
            pressures: Vec::new(),
            simulate_pressure: true,
            constant_width: false,
            streamline: 0.5,
            font_family: 5,
            locked: false,
            text: String::new(),
            font_size: 20.,
            line_height: 1.25,
            alignment: 0.,
            vertical_alignment: 0.,
            heads: [false, kind == Kind::Arrow],
            local: Rect::new(Point::ZERO, Point::ZERO),
            points: if kind.is_path() {
                vec![Point::ZERO]
            } else {
                Vec::new()
            },
        }
    }

    pub fn points(&self) -> &[Point] {
        &self.points
    }

    /// An open path can carry the last palette selection in `backgroundColor`.
    /// Only closed loops have an interior. Arrows never have one.
    pub fn has_interior(&self) -> bool {
        match self.kind {
            Kind::Rectangle | Kind::Ellipse | Kind::Diamond => true,
            Kind::Arrow | Kind::Text => false,
            Kind::Line | Kind::Freedraw => {
                self.points.len() >= 3
                    && (self.points[0] - self.points[self.points.len() - 1]).length() <= 8.
            }
        }
    }

    pub fn curved(&self) -> bool {
        self.rounded && matches!(self.kind, Kind::Line | Kind::Arrow) && self.points.len() > 2
    }

    /// Catmull–Rom interpolation with clamped ends. Painting, selection and
    /// arrowhead tangents must all follow the same path, including overshoot.
    pub fn cubic(&self, i: usize) -> [Point; 4] {
        let p = &self.points;
        let (a, b) = (p[i], p[i + 1]);
        let prev = p[i.saturating_sub(1)];
        let next = p[(i + 2).min(p.len() - 1)];
        [a, a + (b - prev) * (1. / 6.), b - (next - a) * (1. / 6.), b]
    }

    fn stroke_segments(&self) -> impl Iterator<Item = [Point; 2]> + '_ {
        let curved = self.curved();
        self.points
            .windows(2)
            .enumerate()
            .flat_map(move |(i, pair)| {
                let mut previous = pair[0];
                let curve = curved.then(|| self.cubic(i));
                let steps = if curved { 16 } else { 1 };
                (1..=steps).map(move |step| {
                    let next = if step == steps {
                        pair[1]
                    } else {
                        on_curve(
                            curve.expect("multiple samples on curves only"),
                            step as f32 / steps as f32,
                        )
                    };
                    let segment = [previous, next];
                    previous = next;
                    segment
                })
            })
    }

    /// Unrotated world rectangle. Rotation is about its centre, including for paths.
    pub fn rect(&self) -> Rect {
        Rect::new(self.origin + self.local.min, self.origin + self.local.max)
    }

    pub fn rotated(&self, point: Point) -> Point {
        let center = self.rect().center();
        center + rotate(point - center, self.angle)
    }

    pub fn dashed_length(&self) -> f32 {
        if self.dash.is_none() {
            return 0.;
        }
        if self.kind.is_path() {
            self.stroke_segments().map(|[a, b]| (b - a).length()).sum()
        } else {
            let size = self.local.size();
            (size.x + size.y) * 2.
        }
    }

    pub fn bounds(&self) -> Rect {
        let mut bounds = self.rect();
        if self.angle != 0. {
            let center = bounds.center();
            let outer = rotate(bounds.max - center, self.angle);
            let other = rotate(Point::new(bounds.max.x, bounds.min.y) - center, self.angle);
            let radius = Point::new(
                outer.x.abs().max(other.x.abs()),
                outer.y.abs().max(other.y.abs()),
            );
            bounds = Rect::new(center - radius, center + radius);
        }
        if self.curved() {
            for [_, p] in self.stroke_segments() {
                bounds.include(self.rotated(self.origin + p));
            }
        }
        for head in self.arrowheads() {
            for p in head {
                bounds.include(self.rotated(p));
            }
        }
        bounds.expand(self.stroke_radius())
    }

    fn stroke_radius(&self) -> f32 {
        if self.kind == Kind::Freedraw {
            if self.constant_width {
                self.width * 1.4
            } else {
                self.width * 4.25 + 3.
            }
        } else {
            self.width / 2.
        }
    }

    /// A straight or freehand stroke samples the pointer relative to its start.
    pub fn draw_to(&mut self, start: Point, end: Point) -> Result<(), String> {
        let offset = end - start;
        match self.kind {
            Kind::Freedraw => {
                if self.points.last() != Some(&offset) {
                    if self.points.len() >= MAX_POINTS {
                        return Err("This drawing has too many points".into());
                    }
                    self.points.push(offset);
                    self.local.include(offset);
                }
            }
            Kind::Line | Kind::Arrow => {
                self.points.truncate(1);
                self.points.push(offset);
                self.local = Rect::new(Point::ZERO, offset);
            }
            _ => {
                let rect = Rect::new(start, end);
                self.origin = rect.min;
                self.local = Rect::new(Point::ZERO, rect.size());
            }
        }
        Ok(())
    }

    pub fn set_text(&mut self, text: String) {
        let font_size = self.font_size;
        self.set_text_measured(text, |line| {
            line.chars()
                .map(|c| if c.is_ascii() { 0.6 } else { 1. })
                .sum::<f32>()
                * font_size
        });
    }

    /// Store the editor's measured width when authoring text. On import the
    /// serialized extent remains authoritative, even if the font is missing.
    pub fn set_text_measured(&mut self, text: String, measure: impl Fn(&str) -> f32) {
        self.text = text;
        let mut lines = 0;
        let mut longest = 1.0_f32;
        for line in self.text.split('\n') {
            lines += 1;
            longest = longest.max(measure(line));
        }
        self.local.max = Point::new(longest, lines as f32 * self.font_size * self.line_height);
    }

    /// Reshaping a centered label must not displace it inside its container.
    pub fn keep_text_anchor(&mut self, previous: &Self) {
        let delta = previous.rect().size() - self.rect().size();
        let shift = Point::new(
            delta.x * (self.alignment - 0.5),
            delta.y * (self.vertical_alignment - 0.5),
        );
        self.origin = previous.origin + delta * 0.5 + rotate(shift, self.angle);
    }

    /// The resize grip for a two-point line is its endpoint, so horizontal and
    /// vertical lines can be dragged across the start without losing direction.
    pub fn grip(&self) -> Point {
        self.rotated(if self.points.len() == 2 {
            self.origin + self.points[1]
        } else {
            self.rect().max
        })
    }

    /// Apply a displacement from the original press, keeping the opposite corner
    /// stationary even on a rotated shape. Reuse the draft's point storage.
    pub fn resize_from(&mut self, source: &Self, delta: Point) {
        let delta = rotate(delta, -source.angle);
        let size = source.local.size();
        let mut target = Point::new((size.x + delta.x).max(1.), (size.y + delta.y).max(1.));
        let old_anchor = if self.points.len() == 2 {
            self.points[1] = source.points[1] + delta;
            self.local = Rect::new(self.points[0], self.points[1]);
            source.points[0]
        } else {
            if self.kind == Kind::Text {
                let factor = (target.x * size.x + target.y * size.y)
                    / (size.x * size.x + size.y * size.y).max(1.);
                self.font_size = (source.font_size * factor).clamp(1., MAX_FONT);
                target = size * (self.font_size / source.font_size);
            }
            if self.points.is_empty() {
                self.local.max = target;
            } else {
                let scale = |p: Point| {
                    Point::new(
                        if size.x > 0. {
                            p.x * target.x / size.x
                        } else {
                            p.x
                        },
                        if size.y > 0. {
                            p.y * target.y / size.y
                        } else {
                            p.y
                        },
                    )
                };
                for (p, &from) in self.points.iter_mut().zip(&source.points) {
                    *p = scale(from);
                }
                self.local = Rect::new(scale(source.local.min), scale(source.local.max));
            }
            source.local.min
        };
        let new_anchor = if self.points.len() == 2 {
            self.points[0]
        } else {
            self.local.min
        };
        let center = self.local.center();
        self.origin = source.rotated(source.origin + old_anchor)
            - center
            - rotate(new_anchor - center, self.angle);
    }

    pub fn arrowheads(&self) -> impl Iterator<Item = [Point; 3]> + '_ {
        self.heads
            .into_iter()
            .enumerate()
            .filter_map(move |(end, enabled)| {
                if !enabled || self.points.len() < 2 {
                    return None;
                }
                let n = self.points.len();
                let (tip, from) = if end == 0 {
                    (self.points[0], self.points[1])
                } else {
                    (self.points[n - 1], self.points[n - 2])
                };
                let size = ((from - tip).length() * 0.5).min(25.);
                let inner = if self.curved() {
                    if end == 0 {
                        on_curve(self.cubic(0), 0.3)
                    } else {
                        on_curve(self.cubic(n - 2), 0.7)
                    }
                } else {
                    from
                };
                let direction = inner - tip;
                let length = direction.length();
                if size == 0. || length == 0. {
                    return None;
                }
                let leg = direction * (size / length);
                let angle = (20. + 10. * ((25. - size) / 15.).clamp(0., 1.)).to_radians();
                let tip = self.origin + tip;
                Some([tip + rotate(leg, -angle), tip, tip + rotate(leg, angle)])
            })
    }

    pub fn hit(&self, world: Point, slop: f32) -> bool {
        let radius = slop + self.stroke_radius();
        let center = self.rect().center();
        let local = rotate(world - center, -self.angle);
        let half = self.local.size() * 0.5 + Point::new(radius, radius);
        let x = local.x.abs() / half.x.max(f32::EPSILON);
        let y = local.y.abs() / half.y.max(f32::EPSILON);
        if !self.curved() && (x > 1. || y > 1.) {
            return false;
        }
        match self.kind {
            Kind::Ellipse => x * x + y * y <= 1.,
            Kind::Diamond => x + y <= 1.,
            Kind::Line | Kind::Arrow | Kind::Freedraw => {
                let p = local + self.local.center();
                if self.points.len() == 1 {
                    return (p - self.points[0]).length() <= radius;
                }
                self.stroke_segments().any(|[start, end]| {
                    let a = p - start;
                    let b = end - start;
                    let t = (a.x * b.x + a.y * b.y) / (b.x * b.x + b.y * b.y).max(f32::EPSILON);
                    (a - b * t.clamp(0., 1.)).length() <= radius
                })
            }
            _ => true,
        }
    }
}

fn on_curve([a, b, c, d]: [Point; 4], t: f32) -> Point {
    let s = 1. - t;
    a * (s * s * s) + b * (3. * s * s * t) + c * (3. * s * t * t) + d * (t * t * t)
}
