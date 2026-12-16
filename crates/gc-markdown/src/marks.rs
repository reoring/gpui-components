//! Colour the highlight markers emitted by a host Markdown dialect. Parsing stays with
//! the host, so code fences, escapes and HTML keep that dialect's own rules.

use std::borrow::Cow;

use gpui_kit::{Hsla, Rgba};

/// Cache the Kit `<mark>` colour attribute across leaves and frames.
#[derive(Default)]
pub struct MarkTag {
    color: Hsla,
    tag: String,
}

impl MarkTag {
    pub fn update(&mut self, color: Hsla) {
        if self.tag.is_empty() || self.color != color {
            let rgba = Rgba::from(color);
            let byte = |c: f32| (c.clamp(0., 1.) * 255.).round() as u8;
            self.color = color;
            self.tag = format!(
                r##"<mark color="#{:02x}{:02x}{:02x}{:02x}">"##,
                byte(rgba.r),
                byte(rgba.g),
                byte(rgba.b),
                byte(rgba.a)
            );
        }
    }

    pub fn color(&self) -> Hsla {
        self.color
    }

    pub fn as_str(&self) -> &str {
        &self.tag
    }
}

/// Only replace the exact generated opening marker, never all user-authored `<mark>` tags.
/// Unmarked leaves are borrowed.
pub fn with_marks<'a>(markdown: &'a str, marker: &str, tag: &str) -> Cow<'a, str> {
    if !marker.is_empty() && markdown.contains(marker) {
        Cow::Owned(markdown.replace(marker, tag))
    } else {
        Cow::Borrowed(markdown)
    }
}
