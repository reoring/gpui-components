//! Box-drawing and block characters drawn as rectangles that fill their cell, so the lines
//! of a table join across cells and rows whatever the font's glyphs and the line height are.
//! Characters this module does not draw (dashed and diagonal lines) are left to the font.

/// A filled rectangle in a cell's coordinates (origin at its top left), `alpha` of the text
/// colour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub alpha: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stroke {
    None,
    Light,
    Heavy,
    Double,
}

/// The arms of U+2500 to U+257F, as left, right, up and down: `L` light, `H` heavy, `D`
/// double, `N` none. Dashed and diagonal lines are all `N`: the font draws them.
const ARMS: [&str; 128] = [
    "LLNN", "HHNN", "NNLL", "NNHH", "NNNN", "NNNN", "NNNN", "NNNN", // 2500
    "NNNN", "NNNN", "NNNN", "NNNN", "NLNL", "NHNL", "NLNH", "NHNH", // 2508
    "LNNL", "HNNL", "LNNH", "HNNH", "NLLN", "NHLN", "NLHN", "NHHN", // 2510
    "LNLN", "HNLN", "LNHN", "HNHN", "NLLL", "NHLL", "NLHL", "NLLH", // 2518
    "NLHH", "NHHL", "NHLH", "NHHH", "LNLL", "HNLL", "LNHL", "LNLH", // 2520
    "LNHH", "HNHL", "HNLH", "HNHH", "LLNL", "HLNL", "LHNL", "HHNL", // 2528
    "LLNH", "HLNH", "LHNH", "HHNH", "LLLN", "HLLN", "LHLN", "HHLN", // 2530
    "LLHN", "HLHN", "LHHN", "HHHN", "LLLL", "HLLL", "LHLL", "HHLL", // 2538
    "LLHL", "LLLH", "LLHH", "HLHL", "LHHL", "HLLH", "LHLH", "HHHL", // 2540
    "HHLH", "HLHH", "LHHH", "HHHH", "NNNN", "NNNN", "NNNN", "NNNN", // 2548
    "DDNN", "NNDD", "NDNL", "NLND", "NDND", "DNNL", "LNND", "DNND", // 2550
    "NDLN", "NLDN", "NDDN", "DNLN", "LNDN", "DNDN", "NDLL", "NLDD", // 2558
    "NDDD", "DNLL", "LNDD", "DNDD", "DDNL", "LLND", "DDND", "DDLN", // 2560
    "LLDN", "DDDN", "DDLL", "LLDD", "DDDD", "NLNL", "LNNL", "LNLN", // 2568
    "NLLN", "NNNN", "NNNN", "NNNN", "LNNN", "NNLN", "NLNN", "NNNL", // 2570
    "HNNN", "NNHN", "NHNN", "NNNH", "LHNN", "NNLH", "HLNN", "NNHL", // 2578
];

fn arms(c: char) -> Option<[Stroke; 4]> {
    let index = (c as u32).checked_sub(0x2500)?;
    let code = ARMS.get(usize::try_from(index).ok()?)?;
    let mut arms = [Stroke::None; 4];
    for (arm, byte) in arms.iter_mut().zip(code.bytes()) {
        *arm = match byte {
            b'L' => Stroke::Light,
            b'H' => Stroke::Heavy,
            b'D' => Stroke::Double,
            _ => Stroke::None,
        };
    }
    arms.iter().any(|arm| *arm != Stroke::None).then_some(arms)
}

/// Draws `c` in a cell `width` × `height` through `fill`; whether it is a character this
/// module draws.
pub fn draw(c: char, width: f32, height: f32, fill: &mut impl FnMut(Rect)) -> bool {
    if let Some(arms) = arms(c) {
        lines(arms, width, height, fill);
        return true;
    }
    block(c, width, height, fill)
}

/// The width of a light line in a cell `width` wide: one pixel at text sizes, more for a
/// large font.
fn light(width: f32) -> f32 {
    (width / 8.).round().max(1.)
}

fn lines(arms: [Stroke; 4], width: f32, height: f32, fill: &mut impl FnMut(Rect)) {
    let [left, right, up, down] = arms;
    let t = light(width);
    let thickness = |stroke: Stroke| match stroke {
        Stroke::None => 0.,
        Stroke::Light => t,
        Stroke::Heavy => 2. * t,
        Stroke::Double => 3. * t,
    };
    let (cx, cy) = ((width / 2.).floor(), (height / 2.).floor());
    // How far past the centre a straight arm reaches, so that it covers the crossing arms.
    let past_vertical = thickness(up).max(thickness(down)) / 2.;
    let past_horizontal = thickness(left).max(thickness(right)) / 2.;
    let horizontal = |x0: f32, x1: f32, y: f32, h: f32| Rect {
        x: x0.min(x1),
        y,
        width: (x1 - x0).abs(),
        height: h,
        alpha: 1.,
    };
    let vertical = |y0: f32, y1: f32, x: f32, w: f32| Rect {
        x,
        y: y0.min(y1),
        width: w,
        height: (y1 - y0).abs(),
        alpha: 1.,
    };
    // Where a stroke of a double arm stops near the centre: short of it on the side that a
    // crossing arm leaves (an inner corner), past it on the other side (the outer corner),
    // at it when no arm crosses.
    let inner = |same_side: Stroke, other_side: Stroke| {
        if same_side != Stroke::None {
            -t / 2.
        } else if other_side != Stroke::None {
            1.5 * t
        } else {
            0.
        }
    };
    for (stroke, edge, sign) in [(left, 0., -1.), (right, width, 1.)] {
        match stroke {
            Stroke::None => {}
            Stroke::Double => {
                // Upper stroke meets `up` on its side; lower stroke meets `down`.
                let upper_end = cx - sign * inner(up, down);
                let lower_end = cx - sign * inner(down, up);
                fill(horizontal(upper_end, edge, cy - 1.5 * t, t));
                fill(horizontal(lower_end, edge, cy + 0.5 * t, t));
            }
            _ => {
                let h = thickness(stroke);
                fill(horizontal(cx - sign * past_vertical, edge, cy - h / 2., h));
            }
        }
    }
    for (stroke, edge, sign) in [(up, 0., -1.), (down, height, 1.)] {
        match stroke {
            Stroke::None => {}
            Stroke::Double => {
                let left_end = cy - sign * inner(left, right);
                let right_end = cy - sign * inner(right, left);
                fill(vertical(left_end, edge, cx - 1.5 * t, t));
                fill(vertical(right_end, edge, cx + 0.5 * t, t));
            }
            _ => {
                let w = thickness(stroke);
                fill(vertical(cy - sign * past_horizontal, edge, cx - w / 2., w));
            }
        }
    }
}

/// Block elements U+2580 to U+259F: halves, eighths, shades and quadrants.
fn block(c: char, width: f32, height: f32, fill: &mut impl FnMut(Rect)) -> bool {
    let rect = |x: f32, y: f32, w: f32, h: f32| Rect {
        x,
        y,
        width: w,
        height: h,
        alpha: 1.,
    };
    let code = c as u32;
    match code {
        0x2580 => fill(rect(0., 0., width, height / 2.)),
        0x2581..=0x2588 => {
            let part = height * (code - 0x2580) as f32 / 8.;
            fill(rect(0., height - part, width, part));
        }
        0x2589..=0x258f => fill(rect(0., 0., width * (0x2590 - code) as f32 / 8., height)),
        0x2590 => fill(rect(width / 2., 0., width / 2., height)),
        0x2591..=0x2593 => fill(Rect {
            alpha: (code - 0x2590) as f32 / 4.,
            ..rect(0., 0., width, height)
        }),
        0x2594 => fill(rect(0., 0., width, height / 8.)),
        0x2595 => fill(rect(width * 7. / 8., 0., width / 8., height)),
        0x2596..=0x259f => {
            // Upper left 1, upper right 2, lower left 4, lower right 8.
            const QUADRANTS: [u8; 10] = [4, 8, 1, 13, 9, 7, 11, 2, 6, 14];
            let bits = QUADRANTS[(code - 0x2596) as usize];
            let (half_width, half_height) = (width / 2., height / 2.);
            for (bit, x, y) in [
                (1, 0., 0.),
                (2, half_width, 0.),
                (4, 0., half_height),
                (8, half_width, half_height),
            ] {
                if bits & bit != 0 {
                    fill(rect(x, y, half_width, half_height));
                }
            }
        }
        _ => return false,
    }
    true
}

#[cfg(test)]
mod tests {
    use super::{Rect, draw};

    const W: f32 = 8.;
    const H: f32 = 16.;

    fn rects(c: char) -> Vec<Rect> {
        let mut out = Vec::new();
        assert!(draw(c, W, H, &mut |rect| out.push(rect)), "{c} is drawn");
        out
    }

    /// Whether the union of `rects` covers the point.
    fn covered(rects: &[Rect], x: f32, y: f32) -> bool {
        rects
            .iter()
            .any(|r| x >= r.x && x < r.x + r.width && y >= r.y && y < r.y + r.height)
    }

    #[test]
    fn straight_lines_run_from_edge_to_edge() {
        let horizontal = rects('─');
        assert!(covered(&horizontal, 0., 8.) && covered(&horizontal, W - 0.5, 8.));
        assert!(!covered(&horizontal, 4., 0.));
        let vertical = rects('│');
        assert!(covered(&vertical, 4., 0.) && covered(&vertical, 4., H - 0.5));
        assert!(!covered(&vertical, 0., 8.));
        let heavy = rects('━');
        assert_eq!(
            heavy.iter().map(|r| r.height).sum::<f32>(),
            4.,
            "two halves of 2 px"
        );
    }

    #[test]
    fn a_corner_reaches_the_two_edges_it_joins() {
        let corner = rects('┌');
        assert!(covered(&corner, W - 0.5, 8.), "right edge");
        assert!(covered(&corner, 4., H - 0.5), "bottom edge");
        assert!(!covered(&corner, 0., 8.) && !covered(&corner, 4., 0.));
        assert!(covered(&corner, 4., 8.), "the corner itself is filled");
    }

    #[test]
    fn a_cross_reaches_all_four_edges() {
        let cross = rects('┼');
        for (x, y) in [(0., 8.), (W - 0.5, 8.), (4., 0.), (4., H - 0.5)] {
            assert!(covered(&cross, x, y), "({x}, {y})");
        }
    }

    #[test]
    fn a_double_corner_has_an_open_inside() {
        // ╔: strokes at y 6.5 and 8.5 (one pixel each) and x 2.5 and 4.5.
        let corner = rects('╔');
        assert!(covered(&corner, 2.5, 6.5), "outer corner");
        assert!(covered(&corner, W - 0.5, 6.5) && covered(&corner, W - 0.5, 8.5));
        assert!(covered(&corner, 2.5, H - 0.5) && covered(&corner, 4.5, H - 0.5));
        assert!(
            !covered(&corner, 3.5, 8.5),
            "nothing crosses inside the corner"
        );
        assert!(!covered(&corner, 1., 1.));
    }

    #[test]
    fn blocks_fill_their_part_of_the_cell() {
        assert_eq!(
            rects('█'),
            vec![Rect {
                x: 0.,
                y: 0.,
                width: W,
                height: H,
                alpha: 1.
            }]
        );
        assert_eq!(rects('▀')[0].height, H / 2.);
        assert_eq!(rects('▄')[0].y, H / 2.);
        assert_eq!(rects('▌')[0].width, W / 2.);
        assert_eq!(rects('▒')[0].alpha, 0.5);
        assert_eq!(rects('▚').len(), 2);
    }

    #[test]
    fn other_characters_are_left_to_the_font() {
        let mut none = |_: Rect| panic!("not drawn");
        for c in ['a', '╱', '┄', '日', ' '] {
            assert!(!draw(c, W, H, &mut none), "{c}");
        }
    }
}
