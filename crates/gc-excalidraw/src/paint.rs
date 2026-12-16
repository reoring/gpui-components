use super::{Action, Camera, Colors, Drawing, DrawingEvent, Host, Kind, Scene, Shape, Tool, Vec2};
use gc_diagram::excalidraw::{
    fonts, rotated_text,
    sketch::{self, Layer, Op},
};
use gc_diagram_model::excalidraw::MAX_DASHED_LENGTH;
use gpui_kit::{component::ActiveTheme as _, prelude::*, *};

fn vec(p: Point<Pixels>) -> Vec2 {
    Vec2::new(f32::from(p.x), f32::from(p.y))
}

pub(super) fn surface<T: Host>(view: Entity<T>, colors: Colors) -> impl IntoElement {
    canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |bounds, hitbox, window, cx| {
            view.update(cx, |view, cx| {
                let Some(editor) = view.drawing_mut() else {
                    return;
                };
                editor.camera.screen = vec(bounds.center());
                editor.camera.size = Vec2::new(bounds.size.width.into(), bounds.size.height.into());
                if editor.camera.zoom == 0.
                    && editor.camera.size.x > 0.
                    && editor.camera.size.y > 0.
                {
                    editor.camera.fit(&editor.scene);
                }
                let cursor = match editor.tool {
                    Tool::Pan if editor.drag.is_some() => CursorStyle::ClosedHand,
                    Tool::Pan => CursorStyle::OpenHand,
                    Tool::Select => CursorStyle::Arrow,
                    Tool::Draw(Kind::Text) => CursorStyle::IBeam,
                    Tool::Draw(_) => CursorStyle::Crosshair,
                };
                window.set_cursor_style(cursor, &hitbox);
                window.with_content_mask(Some(ContentMask { bounds }), |window| {
                    paint(editor, bounds, colors, window, cx)
                });
            });
            listeners(view, hitbox, window);
        },
    )
    .size_full()
}

fn listeners<T: Host>(view: Entity<T>, hitbox: Hitbox, window: &mut Window) {
    let down = view.clone();
    let target = hitbox.clone();
    window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble
            || event.button != MouseButton::Left
            || !target.is_hovered(window)
        {
            return;
        }
        down.update(cx, |view, cx| {
            let Some(editor) = view.drawing_mut() else {
                return;
            };
            window.focus(&editor.focus, cx);
            if let Some(request) = editor.press(vec(event.position), event.click_count == 2) {
                view.on_drawing_event(request, window, cx);
            } else {
                window.capture_pointer(target.id);
            }
            cx.notify();
        });
        cx.stop_propagation();
    });
    let motion = view.clone();
    let target = hitbox.clone();
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble {
            return;
        }
        let held = event.pressed_button == Some(MouseButton::Left);
        if !held && window.captured_hitbox() == Some(target.id) {
            window.release_pointer();
        }
        // A release outside the window might not be delivered. Finish at the
        // last sampled point, not where the cursor re-entered.
        drag(
            &motion,
            held.then(|| vec(event.position)),
            !held,
            window,
            cx,
        );
    });
    let up = view.clone();
    window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble || event.button != MouseButton::Left {
            return;
        }
        if drag(&up, Some(vec(event.position)), true, window, cx) {
            cx.stop_propagation();
        }
    });
    window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
        if phase != DispatchPhase::Bubble || !hitbox.should_handle_scroll(window) {
            return;
        }
        let lines = match event.delta {
            ScrollDelta::Lines(delta) => delta.y,
            ScrollDelta::Pixels(delta) => {
                const WHEEL_PIXELS_PER_LINE: f32 = 50.;
                f32::from(delta.y) / WHEEL_PIXELS_PER_LINE
            }
        };
        view.update(cx, |view, cx| {
            if let Some(editor) = view.drawing_mut()
                && editor.drag.is_none()
                && lines != 0.
            {
                editor
                    .camera
                    .zoom_at(vec(event.position), 1.15_f32.powf(lines));
                cx.notify();
            }
        });
        cx.stop_propagation();
    });
}

fn drag<T: Host>(
    view: &Entity<T>,
    position: Option<Vec2>,
    release: bool,
    window: &mut Window,
    cx: &mut App,
) -> bool {
    if !view.read(cx).drawing().is_some_and(|d| d.drag.is_some()) {
        return false;
    }
    view.update(cx, |view, cx| {
        let drawing = view.drawing_mut().expect("active drawing");
        if let Some(position) = position
            && let Err(error) = drawing.motion(position)
        {
            drawing.drag = None;
            view.on_drawing_event(DrawingEvent::Error(error), window, cx);
        } else if release && let Some(edit) = drawing.finish() {
            view.on_drawing_event(DrawingEvent::Edit(edit), window, cx);
        }
        cx.notify();
    });
    true
}

/// Geometry is relative to each element. Do not resample a brush or regenerate
/// hachures on every frame of panning, zooming or moving an element.
pub(super) struct DrawingCache {
    ink: Vec<Vec<Layer>>,
    entries: std::collections::HashMap<usize, Label>,
    palette: Option<Colors>,
    max_tile: f32,
}

struct Label {
    lines: Box<[(SharedString, Vec<TextRun>)]>,
    mask: Option<SharedString>,
    tile_scale: f32,
    extent: Vec2,
}

impl DrawingCache {
    pub(super) fn new(scene: &Scene) -> Self {
        let count = scene
            .shapes()
            .iter()
            .filter(|s| s.kind == Kind::Text && s.angle != 0.)
            .count();
        let mut budget = sketch::HATCH_BUDGET;
        let ink = scene
            .shapes()
            .iter()
            .map(|s| sketch::layers(s, &mut budget))
            .collect();
        Self {
            ink,
            entries: Default::default(),
            palette: None,
            max_tile: (1_000_000. / count.max(1) as f32).sqrt().min(384.),
        }
    }

    fn label(&mut self, i: usize, shape: &Shape, color: Hsla, window: &Window) -> &Label {
        self.entries.entry(i).or_insert_with(|| {
            let mask = if shape.angle != 0. {
                rotated_text(shape, self.palette.expect("palette set before drawing"))
                    .map(SharedString::from)
            } else {
                None
            };
            let extent = shape.bounds().size();
            let fallback = window.text_style().font();
            Label {
                lines: shape
                    .text
                    .split('\n')
                    .map(|line| {
                        let runs = fonts::runs(line, shape.font_family, &fallback)
                            .into_iter()
                            .map(|(len, font)| TextRun {
                                len,
                                font,
                                color,
                                background_color: None,
                                underline: None,
                                strikethrough: None,
                            })
                            .collect();
                        (SharedString::from(line.to_owned()), runs)
                    })
                    .collect(),
                mask,
                tile_scale: (self.max_tile / extent.x.max(extent.y).max(1.)).min(1.),
                extent,
            }
        })
    }
}

fn paint(
    editor: &mut Drawing,
    bounds: Bounds<Pixels>,
    colors: Colors,
    window: &mut Window,
    cx: &mut App,
) {
    let camera = editor.camera;
    if camera.zoom == 0. {
        return;
    }
    if editor.cache.palette != Some(colors) {
        editor.cache.entries.clear();
        editor.cache.palette = Some(colors);
    }
    window.paint_quad(fill(bounds, rgba(editor.scene.background)));
    let draft = editor.drag.as_ref().and_then(|d| d.draft.as_ref());
    for (i, shape) in editor.scene.shapes().iter().enumerate() {
        let shape = if editor.selected == Some(i) {
            draft.unwrap_or(shape)
        } else {
            shape
        };
        let changing = editor.selected == Some(i)
            && matches!(
                editor.drag.as_ref().map(|d| d.action),
                Some(Action::Resize(_))
            );
        draw_shape(
            shape,
            camera,
            bounds,
            (&mut editor.cache, i, changing),
            window,
            cx,
        );
    }
    if editor.selected.is_none()
        && let Some(shape) = draft
    {
        draw_shape(
            shape,
            camera,
            bounds,
            (&mut editor.cache, editor.scene.shapes().len(), true),
            window,
            cx,
        );
    }
    if let Some(i) = editor.selected {
        let shape = draft.unwrap_or(&editor.scene.shapes()[i]);
        let accent = cx.theme().primary;
        let mut frame = PathBuilder::stroke(px(1.5));
        let [a, b, c, d] = shape
            .rect()
            .corners()
            .map(|p| camera.point(shape.rotated(p)));
        frame.move_to(a);
        for point in [b, c, d] {
            frame.line_to(point);
        }
        frame.close();
        if let Ok(path) = frame.build() {
            window.paint_path(path, accent);
        }
        let center = camera.point(shape.grip());
        let grip = Bounds::new(center - point(px(5.), px(5.)), size(px(10.), px(10.)));
        window.paint_quad(quad(
            grip,
            Corners::all(px(2.)),
            cx.theme().background,
            px(2.),
            accent,
            Default::default(),
        ));
    }
}

fn draw_shape(
    shape: &Shape,
    camera: Camera,
    bounds: Bounds<Pixels>,
    (cache, index, changing): (&mut DrawingCache, usize, bool),
    window: &mut Window,
    cx: &mut App,
) {
    let outer = shape.bounds().expand(shape.roughness * 3.);
    let extent = outer.size() * camera.zoom;
    let screen = Bounds::new(camera.point(outer.min), size(px(extent.x), px(extent.y)));
    if shape.opacity == 0. || !bounds.intersects(&screen) {
        return;
    }
    let color = Hsla::from(rgba(shape.stroke)).opacity(shape.opacity);
    if shape.kind == Kind::Text {
        label(
            shape,
            cache.label(index, shape, color, window),
            camera,
            color,
            bounds,
            window,
            cx,
        );
        return;
    }
    let live;
    let layers = if changing {
        let mut budget = sketch::HATCH_BUDGET;
        live = sketch::layers(shape, &mut budget);
        &live
    } else {
        &cache.ink[index]
    };
    let pos = |p| {
        let world = shape.origin + p;
        camera.point(if shape.angle == 0. {
            world
        } else {
            shape.rotated(world)
        })
    };
    for layer in layers {
        let mut path = if layer.width == 0. {
            PathBuilder::default().with_style(PathStyle::Fill(FillOptions {
                fill_rule: FillRule::NonZero,
            }))
        } else {
            PathBuilder::default().with_style(PathStyle::Stroke(StrokeOptions {
                line_width: layer.width * camera.zoom,
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..Default::default()
            }))
        };
        if let Some(dash) = layer.dash
            && (!changing || shape.dashed_length() <= MAX_DASHED_LENGTH)
        {
            path = path.dash_array(&dash.map(|n| px(n * camera.zoom)));
        }
        for &op in &layer.ops {
            match op {
                Op::Move(p) => path.move_to(pos(p)),
                Op::Line(p) => path.line_to(pos(p)),
                Op::Cubic(a, b, p) => path.cubic_bezier_to(pos(p), pos(a), pos(b)),
                Op::Close => path.close(),
            }
        }
        if let Ok(path) = path.build() {
            window.paint_path(path, rgba(layer.color).opacity(shape.opacity));
        }
    }
}

fn label(
    shape: &Shape,
    label: &Label,
    camera: Camera,
    color: Hsla,
    bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    if let Some(mask) = &label.mask {
        // A bounded, zoom-independent glyph tile. Enlarging it is a GPU transform,
        // not an allocation proportional to an untrusted scene rectangle.
        let extent = label.extent;
        let scale = label.tile_scale;
        let center = camera.point(shape.rect().center());
        let tile = size(
            px((extent.x * scale).max(1.)),
            px((extent.y * scale).max(1.)),
        );
        let current = shape.bounds().size();
        let factor =
            camera.zoom / scale * current.x.max(current.y).max(1.) / extent.x.max(extent.y).max(1.);
        let tile_bounds = Bounds::new(center - point(tile.width / 2., tile.height / 2.), tile);
        let matrix = TransformationMatrix::unit()
            .translate(center.scale(window.scale_factor()))
            .scale(size(factor, factor))
            .translate(center.scale(-window.scale_factor()));
        if window
            .paint_svg(
                tile_bounds,
                mask.clone(),
                Some(mask.as_bytes()),
                matrix,
                color,
                cx,
            )
            .is_ok()
        {
            return;
        }
    }
    let size = px((shape.font_size * camera.zoom).clamp(1., 512.));
    let height = px(shape.font_size * camera.zoom * shape.line_height);
    let origin = camera.point(shape.origin);
    for (n, (line, runs)) in label.lines.iter().enumerate() {
        let y = origin.y + height * n as f32;
        if y > bounds.bottom() {
            break;
        }
        if line.is_empty() || y + height < bounds.origin.y {
            continue;
        }
        let line = window
            .text_system()
            .shape_line(line.clone(), size, runs, None);
        let x = origin.x + (px(shape.rect().size().x * camera.zoom) - line.width) * shape.alignment;
        if let Err(e) = line.paint(point(x, y), height, TextAlign::Left, None, window, cx) {
            log::warn!("Could not paint drawing text: {e}");
        }
    }
}
