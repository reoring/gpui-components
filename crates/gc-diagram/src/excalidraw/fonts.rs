//! Excalidraw text faces, for native painting and for the SVG preview.
//!
//! Bundled, SIL OFL 1.1 without a Reserved Font Name (licences beside the files in
//! `assets/fonts`):
//! - `excalifont-400.ttf`: Excalifont, the official file linked from
//!   <https://plus.excalidraw.com/excalifont> (`Excalifont-Regular.woff2`, sha256
//!   `ee41ec4c06bfa0728665499de6f4b4019e7953119ab20b5aeb5917f1609c3b2a`), decompressed to TrueType
//!   unchanged otherwise.
//! - `xiaolai-jp-400.ttf`: Xiaolai 3.126 (<https://github.com/lxgw/kose-font>), the hand-drawn CJK
//!   fallback Excalidraw pairs with Excalifont, subset to kana, CJK punctuation, fullwidth forms and
//!   the JIS X 0208 level-1 kanji plus ASCII. GPUI rejects a face without a Latin `m` glyph.
//!
//! Virgil (`fontFamily` 1) is not bundled: its distributed file is marked "freeware for personal
//! use" and its repository licence reserves the name, so Excalifont, drawn from it, stands in.
//! Cascadia (3) and Comic Shanns (8) use IBM Plex Mono (SIL OFL 1.1 with Reserved Font Name
//! "Plex"); the other families come from the system.
//!
//! Per character, a bundled family draws with the first bundled face that has the glyph (as
//! Excalidraw's `font-family` list does), then with the system fonts.

use std::borrow::Cow;
use std::fmt::Write as _;
use std::ops::Range;
use std::sync::LazyLock;

use gc_diagram_model::excalidraw::Shape;
use gpui_kit::{App, Font, FontFallbacks, FontFeatures, FontStyle, FontWeight};
use rustybuzz::ttf_parser::{GlyphId, OutlineBuilder};
use rustybuzz::{Face, GlyphBuffer, UnicodeBuffer};

const EXCALIFONT: &[u8] = include_bytes!("../../assets/fonts/excalifont-400.ttf");
const XIAOLAI: &[u8] = include_bytes!("../../assets/fonts/xiaolai-jp-400.ttf");
/// The same bundled face supplies native text and SVG outlines.
const PLEX_MONO: &[u8] = include_bytes!("../../assets/fonts/ibm-plex-mono-400.ttf");

/// Output one line may add to an SVG before it is abandoned; the caller bounds the whole document.
const MAX_LINE_BYTES: usize = 512 * 1024;

macro_rules! japanese {
    () => {
        "Hiragino Sans, Hiragino Kaku Gothic ProN, Yu Gothic UI, Yu Gothic, Meiryo, \
         Noto Sans CJK JP, Noto Sans JP"
    };
}
macro_rules! emoji {
    () => {
        "Apple Color Emoji, Segoe UI Emoji, Noto Color Emoji"
    };
}

/// Japanese system faces, for the native fallback cascade.
const JAPANESE: [&str; 7] = [
    "Hiragino Sans",
    "Hiragino Kaku Gothic ProN",
    "Yu Gothic UI",
    "Yu Gothic",
    "Meiryo",
    "Noto Sans CJK JP",
    "Noto Sans JP",
];

#[cfg(target_os = "macos")]
const SANS: &str = "Helvetica";
#[cfg(target_os = "windows")]
const SANS: &str = "Arial";
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
const SANS: &str = "Liberation Sans";

static HAND_FALLBACKS: LazyLock<FontFallbacks> = LazyLock::new(|| {
    FontFallbacks::from_fonts(
        std::iter::once("Xiaolai")
            .chain(JAPANESE)
            .map(String::from)
            .collect(),
    )
});
static SYSTEM_FALLBACKS: LazyLock<FontFallbacks> =
    LazyLock::new(|| FontFallbacks::from_fonts(JAPANESE.map(String::from).into()));

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Bundled {
    Excalifont,
    Xiaolai,
    PlexMono,
}

impl Bundled {
    const ALL: [Self; 3] = [Self::Excalifont, Self::Xiaolai, Self::PlexMono];

    fn data(self) -> &'static [u8] {
        match self {
            Self::Excalifont => EXCALIFONT,
            Self::Xiaolai => XIAOLAI,
            Self::PlexMono => PLEX_MONO,
        }
    }

    fn family(self) -> &'static str {
        match self {
            Self::Excalifont => "Excalifont",
            Self::Xiaolai => "Xiaolai",
            Self::PlexMono => "IBM Plex Mono",
        }
    }
}

/// Parsed once per thread that lays out Excalidraw text.
struct Faces([Option<Face<'static>>; 3]);

impl Faces {
    fn get(&self, face: Bundled) -> Option<&Face<'static>> {
        self.0[face as usize].as_ref()
    }
}

thread_local! {
    static FACES: Faces = Faces(Bundled::ALL.map(|face| Face::from_slice(face.data(), 0)));
}

/// The bundled faces drawing `family`, in fallback order; empty for a system family.
fn chain(family: u32) -> &'static [Bundled] {
    match family {
        1 | 5 => &[Bundled::Excalifont, Bundled::Xiaolai],
        3 | 8 => &[Bundled::PlexMono],
        _ => &[],
    }
}

/// The CSS `font-family` list a system-drawn run of `family` names in the SVG preview.
fn system_families(family: u32) -> &'static str {
    match family {
        2 | 9 => concat!(
            "Helvetica, Liberation Sans, Arial, ",
            japanese!(),
            ", ",
            emoji!(),
            ", sans-serif"
        ),
        3 | 8 => concat!(
            "Cascadia Code, IBM Plex Mono, Menlo, Consolas, ",
            japanese!(),
            ", ",
            emoji!(),
            ", monospace"
        ),
        6 => concat!("Nunito, ", japanese!(), ", ", emoji!(), ", sans-serif"),
        7 => concat!("Lilita One, ", japanese!(), ", ", emoji!(), ", sans-serif"),
        10 => concat!("Assistant, ", japanese!(), ", ", emoji!(), ", sans-serif"),
        _ => concat!(japanese!(), ", ", emoji!(), ", sans-serif"),
    }
}

/// Register the three bundled faces for native text once at startup.
/// SVG rendering uses the embedded outlines and does not require registration.
pub fn register(cx: &mut App) {
    if let Err(err) = cx.text_system().add_fonts(vec![
        Cow::Borrowed(EXCALIFONT),
        Cow::Borrowed(XIAOLAI),
        Cow::Borrowed(PLEX_MONO),
    ]) {
        log::error!("could not load the Excalidraw fonts: {err}");
    }
}

/// The native font for Excalidraw `fontFamily` `id`; `fallback` for a family with no counterpart
/// here (Nunito, Lilita One, Assistant, custom).
fn font(id: u32, fallback: Font) -> Font {
    let (family, fallbacks) = match id {
        1 | 5 => (Bundled::Excalifont.family(), &HAND_FALLBACKS),
        2 | 9 => (SANS, &SYSTEM_FALLBACKS),
        3 | 8 => (Bundled::PlexMono.family(), &SYSTEM_FALLBACKS),
        _ => return fallback,
    };
    plain(family, fallbacks)
}

fn plain(family: &'static str, fallbacks: &FontFallbacks) -> Font {
    Font {
        family: family.into(),
        features: FontFeatures::default(),
        fallbacks: Some(fallbacks.clone()),
        weight: FontWeight::NORMAL,
        style: FontStyle::Normal,
    }
}

/// Native text runs for one line of `family`: byte length and font of each run, covering `line`.
/// A character Excalifont lacks but the bundled Xiaolai has gets its own Xiaolai run, so Japanese
/// draws hand-drawn without relying on the platform resolving an in-memory fallback by name.
pub fn runs(line: &str, family: u32, fallback: &Font) -> Vec<(usize, Font)> {
    let primary = font(family, fallback.clone());
    let chain = chain(family);
    if chain.len() < 2 || line.is_ascii() {
        return vec![(line.len(), primary)];
    }
    FACES.with(|faces| {
        let mut runs: Vec<(usize, Font)> = Vec::new();
        for (range, face) in itemize(faces, chain, line) {
            let font = match face {
                Some(face) if face != chain[0] => plain(face.family(), &SYSTEM_FALLBACKS),
                _ => primary.clone(),
            };
            match runs.last_mut() {
                Some((len, last)) if *last == font => *len += range.len(),
                _ => runs.push((range.len(), font)),
            }
        }
        runs
    })
}

/// Distance from the top of a line box to its baseline, as Excalidraw places it
/// (`getVerticalOffset`, with the metrics Excalidraw records per family); `line_height` is the
/// element's `lineHeight` multiplier.
pub fn baseline(family: u32, size: f32, line_height: f32) -> f32 {
    let (em, ascender, descender) = match family {
        2 => (2048., 1577., -471.),
        3 => (2048., 1900., -480.),
        6 => (1000., 1011., -353.),
        7 => (1000., 923., -220.),
        8 => (1000., 750., -250.),
        9 => (2048., 1854., -434.),
        10 => (2048., 1021., -287.),
        _ => (1000., 886., -374.),
    };
    let scale = size / em;
    let gap = (size * line_height - scale * ascender + scale * descender) / 2.;
    scale * ascender + gap
}

/// Advance width of `line` at `size` when `family` has a bundled face, `None` for a system family.
/// Characters no bundled face covers count 1 em when wide (CJK, fullwidth, emoji), 0 for marks and
/// joiners, 0.55 em otherwise.
pub fn line_width(line: &str, family: u32, size: f32) -> Option<f32> {
    let chain = chain(family);
    if chain.is_empty() {
        return None;
    }
    Some(FACES.with(|faces| {
        itemize(faces, chain, line)
            .into_iter()
            .map(|(range, face)| {
                let text = &line[range];
                match face.and_then(|face| faces.get(face)) {
                    Some(face) => {
                        advance(&shape_run(face, text)) * size / face.units_per_em() as f32
                    }
                    None => estimate(text, size),
                }
            })
            .sum()
    }))
}

/// Append one line of `shape`'s text to an SVG: glyph outlines from the bundled faces, XML-escaped
/// `<text>` in system fonts for the rest. `x` is the left of the shape and `baseline` the line's
/// baseline, in the parent's coordinates; the parent sets the fill and the transform.
/// `None` when the line's output grows past its bound.
pub(super) fn svg_line(
    out: &mut String,
    shape: &Shape,
    line: &str,
    x: f32,
    baseline: f32,
) -> Option<()> {
    if line.is_empty() {
        return Some(());
    }
    let start = out.len();
    let family = shape.font_family;
    let size = shape.font_size;
    let box_width = shape.rect().size().x;
    let chain = chain(family);
    if chain.is_empty() {
        let anchor = if shape.alignment <= 0. {
            "start"
        } else if shape.alignment >= 1. {
            "end"
        } else {
            "middle"
        };
        system_text(
            out,
            family,
            line,
            x + shape.alignment * box_width,
            baseline,
            size,
            anchor,
        );
        return (out.len() - start <= MAX_LINE_BYTES).then_some(());
    }
    FACES.with(|faces| {
        let runs: Vec<_> = itemize(faces, chain, line)
            .into_iter()
            .map(|(range, face)| {
                let text = &line[range];
                match face.and_then(|face| faces.get(face)) {
                    Some(face) => {
                        let glyphs = shape_run(face, text);
                        let scale = size / face.units_per_em() as f32;
                        let width = advance(&glyphs) * scale;
                        (text, width, Some((face, glyphs, scale)))
                    }
                    None => (text, estimate(text, size), None),
                }
            })
            .collect();
        let total: f32 = runs.iter().map(|(_, width, _)| width).sum();
        let mut pen = x + shape.alignment * (box_width - total);
        for (text, width, glyphs) in runs {
            match glyphs {
                Some((face, glyphs, scale)) => {
                    let open = out.len();
                    out.push_str(r#"<path d=""#);
                    let path = out.len();
                    let mut glyph_pen = pen;
                    for (info, pos) in glyphs.glyph_infos().iter().zip(glyphs.glyph_positions()) {
                        let mut outline = Outline {
                            out: &mut *out,
                            x: glyph_pen + pos.x_offset as f32 * scale,
                            y: baseline - pos.y_offset as f32 * scale,
                            scale,
                        };
                        // A glyph id is at most u16::MAX (rustybuzz guarantees it).
                        face.outline_glyph(GlyphId(info.glyph_id as u16), &mut outline);
                        glyph_pen += pos.x_advance as f32 * scale;
                        if out.len() - start > MAX_LINE_BYTES {
                            return None;
                        }
                    }
                    if out.len() == path {
                        out.truncate(open);
                    } else {
                        out.push_str(r#""/>"#);
                    }
                }
                None => system_text(out, family, text, pen, baseline, size, "start"),
            }
            pen += width;
        }
        (out.len() - start <= MAX_LINE_BYTES).then_some(())
    })
}

/// Split `line` into runs, each drawn by the first face of `chain` that has all its characters
/// (`None`: the system fonts). Marks, joiners and selectors stay with the character before them.
fn itemize(faces: &Faces, chain: &[Bundled], line: &str) -> Vec<(Range<usize>, Option<Bundled>)> {
    let first = chain
        .first()
        .copied()
        .filter(|face| faces.get(*face).is_some());
    let mut items: Vec<(Range<usize>, Option<Bundled>)> = Vec::new();
    for (i, c) in line.char_indices() {
        let end = i + c.len_utf8();
        let face = match items.last() {
            Some((_, last)) if is_attached(c) => *last,
            // Every bundled primary face covers printable ASCII.
            _ if c.is_ascii() => first,
            _ => chain.iter().copied().find(|face| {
                faces
                    .get(*face)
                    .is_some_and(|face| face.glyph_index(c).is_some())
            }),
        };
        match items.last_mut() {
            Some((range, last)) if *last == face => range.end = end,
            _ => items.push((i..end, face)),
        }
    }
    items
}

fn shape_run(face: &Face, text: &str) -> GlyphBuffer {
    let mut buffer = UnicodeBuffer::new();
    buffer.push_str(text);
    buffer.guess_segment_properties();
    rustybuzz::shape(face, &[], buffer)
}

/// Advance of shaped glyphs, in font units.
fn advance(glyphs: &GlyphBuffer) -> f32 {
    glyphs
        .glyph_positions()
        .iter()
        .map(|pos| pos.x_advance as f32)
        .sum()
}

fn estimate(text: &str, size: f32) -> f32 {
    text.chars()
        .map(|c| {
            if is_attached(c) {
                0.
            } else if is_wide(c) {
                1.
            } else {
                0.55
            }
        })
        .sum::<f32>()
        * size
}

/// Characters that never start a run of their own.
fn is_attached(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{0300}'..='\u{036F}'
                | '\u{1AB0}'..='\u{1AFF}'
                | '\u{1DC0}'..='\u{1DFF}'
                | '\u{200C}'..='\u{200D}'
                | '\u{20D0}'..='\u{20FF}'
                | '\u{3099}'..='\u{309A}'
                | '\u{FE00}'..='\u{FE0F}'
                | '\u{FE20}'..='\u{FE2F}'
                | '\u{1F3FB}'..='\u{1F3FF}'
                | '\u{E0020}'..='\u{E007F}'
                | '\u{E0100}'..='\u{E01EF}'
        )
}

/// East Asian wide and fullwidth characters, and emoji.
fn is_wide(c: char) -> bool {
    matches!(
        c,
        '\u{1100}'..='\u{115F}'
            | '\u{2E80}'..='\u{303E}'
            | '\u{3041}'..='\u{A4CF}'
            | '\u{AC00}'..='\u{D7A3}'
            | '\u{F900}'..='\u{FAFF}'
            | '\u{FE30}'..='\u{FE4F}'
            | '\u{FF00}'..='\u{FF60}'
            | '\u{FFE0}'..='\u{FFE6}'
            | '\u{1F300}'..='\u{1FAFF}'
            | '\u{20000}'..='\u{3FFFD}'
    )
}

fn system_text(
    out: &mut String,
    family: u32,
    text: &str,
    x: f32,
    baseline: f32,
    size: f32,
    anchor: &str,
) {
    let _ = write!(
        out,
        r#"<text x="{}" y="{}" font-family="{}" font-size="{size}" text-anchor="{anchor}" xml:space="preserve">"#,
        round(x),
        round(baseline),
        system_families(family),
    );
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            // Not representable in XML 1.0.
            c if c.is_control() && !matches!(c, '\t' | '\n' | '\r') => {}
            c => out.push(c),
        }
    }
    out.push_str("</text>");
}

fn round(v: f32) -> f32 {
    (v * 100.).round() / 100.
}

/// Writes glyph outlines as SVG path data, font units scaled and flipped onto the baseline.
struct Outline<'a> {
    out: &'a mut String,
    x: f32,
    y: f32,
    scale: f32,
}

impl Outline<'_> {
    fn point(&mut self, x: f32, y: f32) {
        let _ = write!(
            self.out,
            "{} {}",
            round(self.x + x * self.scale),
            round(self.y - y * self.scale)
        );
    }
}

impl OutlineBuilder for Outline<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.out.push('M');
        self.point(x, y);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.out.push('L');
        self.point(x, y);
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.out.push('Q');
        self.point(x1, y1);
        self.out.push(' ');
        self.point(x, y);
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.out.push('C');
        self.point(x1, y1);
        self.out.push(' ');
        self.point(x2, y2);
        self.out.push(' ');
        self.point(x, y);
    }

    fn close(&mut self) {
        self.out.push('Z');
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gc_diagram_model::{Vec2, excalidraw::Kind};

    fn text(family: u32, alignment: f32, line: &str) -> Shape {
        let mut shape = Shape::new(Kind::Text, Vec2::ZERO);
        shape.font_family = family;
        shape.alignment = alignment;
        shape.set_text_measured(line.into(), |_| 300.);
        shape
    }

    fn svg(shape: &Shape) -> String {
        let mut out = String::new();
        svg_line(&mut out, shape, &shape.text, 0., 20.).unwrap();
        out
    }

    /// Compare the leftmost ink, not a glyph's arbitrary first contour vertex.
    fn left_ink(out: &str) -> f32 {
        let path = roxmltree::Document::parse(out).unwrap();
        let d = path.root_element().attribute("d").unwrap();
        svgtypes::PathParser::from(d)
            .filter_map(|segment| match segment.unwrap() {
                svgtypes::PathSegment::MoveTo { x, .. }
                | svgtypes::PathSegment::LineTo { x, .. }
                | svgtypes::PathSegment::Quadratic { x, .. }
                | svgtypes::PathSegment::CurveTo { x, .. } => Some(x as f32),
                _ => None,
            })
            .fold(f32::INFINITY, f32::min)
    }

    #[test]
    fn bundled_families_measure_and_scale() {
        assert_eq!(line_width("", 5, 20.), Some(0.));
        let small = line_width("Knowledge Loop", 5, 20.).unwrap();
        let large = line_width("Knowledge Loop", 5, 40.).unwrap();
        assert!(small > 100. && small < 300., "{small}");
        assert!((large - 2. * small).abs() < 0.01);
        // Virgil is drawn with Excalifont.
        assert_eq!(line_width("Log", 1, 20.), line_width("Log", 5, 20.));
        assert!(line_width("Log", 3, 20.).is_some());
        assert_eq!(line_width("Log", 2, 20.), None);
        assert_eq!(line_width("Log", 6, 20.), None);
    }

    #[test]
    fn cjk_uses_xiaolai_and_uncovered_characters_count_one_em() {
        let face = Face::from_slice(XIAOLAI, 0).unwrap();
        assert!(
            face.glyph_index('m').is_some(),
            "CoreText backend requires a measurement glyph"
        );
        // Xiaolai's kanji advance a full em.
        let kanji = line_width("公開", 5, 20.).unwrap();
        assert!((kanji - 40.).abs() < 1., "{kanji}");
        // No bundled face has the emoji: estimated, never `None`.
        assert_eq!(line_width("😀", 5, 20.), Some(20.));
    }

    #[test]
    fn runs_split_japanese_into_the_bundled_cjk_face() {
        let ui = gpui_kit::font("Inter");
        let runs = runs("記録 / Log", 5, &ui);
        assert!((line_width("記録 / Log", 5, 20.).unwrap() - 101.18).abs() < 0.1);
        let shape: Vec<_> = runs
            .iter()
            .map(|(len, font)| (*len, font.family.as_ref()))
            .collect();
        assert_eq!(shape, [(6, "Xiaolai"), (6, "Excalifont")]);
        assert_eq!(
            runs.iter().map(|(len, _)| len).sum::<usize>(),
            "記録 / Log".len()
        );
        let ascii = super::runs("Log", 5, &ui);
        assert_eq!(ascii.len(), 1);
        assert_eq!(ascii[0].1.family.as_ref(), "Excalifont");
        assert_eq!(super::runs("記録", 6, &ui), [(6, ui.clone())]);
    }

    #[test]
    fn bundled_text_becomes_outlines() {
        let out = svg(&text(5, 0., "記録 / Log"));
        assert_eq!(out.matches("<path d=\"M").count(), 2, "{out}");
        assert!(!out.contains("<text"));
    }

    #[test]
    fn alignment_uses_measured_width() {
        let left = left_ink(&svg(&text(5, 0., "Log")));
        let center = left_ink(&svg(&text(5, 0.5, "Log")));
        let right = left_ink(&svg(&text(5, 1., "Log")));
        let width = line_width("Log", 5, 20.).unwrap();
        assert!((0.0..5.0).contains(&left), "{left}");
        assert!((center - left - (300. - width) / 2.).abs() < 0.05);
        assert!(
            (right - left - (300. - width)).abs() < 0.05,
            "{left} {right}"
        );
    }

    #[test]
    fn system_text_is_escaped() {
        let out = svg(&text(2, 0.5, "<image/> & \"x\""));
        assert!(out.contains("&lt;image/&gt; &amp; &quot;x&quot;"), "{out}");
        assert!(out.contains(r#"x="150""#) && out.contains(r#"text-anchor="middle""#));
        let doc = format!(r#"<svg xmlns="http://www.w3.org/2000/svg">{out}</svg>"#);
        let doc = roxmltree::Document::parse(&doc).unwrap();
        assert!(!doc.descendants().any(|n| n.has_tag_name("image")));
        // A character no bundled face covers is system text between the outlines.
        let out = svg(&text(5, 0., "a😀b"));
        assert!(out.contains(r#"xml:space="preserve">😀</text>"#), "{out}");
        assert_eq!(out.matches("<path d=\"M").count(), 2, "{out}");
    }

    #[test]
    fn baseline_matches_excalidraw_vertical_offset() {
        // Excalifont, 20 px, lineHeight 1.25: 886/1000 em ascender, (25 - 25.2) / 2 gap.
        assert!((baseline(5, 20., 1.25) - 17.62).abs() < 0.001);
    }
}
