//! Markdown reading views for GPUI Kit. Keep one [`Markdown`] per page theme and give
//! each leaf a stable ID, or pass a retained Kit text state to [`Markdown::view`] for
//! virtual scrolling. The returned text view accepts the usual link, task, image and
//! extension handlers. The `syntax` feature highlights code in `Markdown` views. The
//! `diagrams` feature adds a standalone rendering path and a cache for resolved sources.
//! The `extensions` feature provides block layouts, coloured marks and a properties
//! renderer; hosts parse their own block dialect and YAML.
//!
//! ```
//! # #[cfg(feature = "extensions")]
//! # {
//! use gc_markdown::{Markdown, blocks};
//! use gpui_kit::{AnyElement, component::Theme, prelude::*};
//!
//! fn notice(theme: &Theme, markdown: &Markdown) -> AnyElement {
//!     let text = markdown.render("notice-body", "**Heads up**: `cargo build`", None);
//!     blocks::callout(theme, None, Some(theme.blue), blocks::stack([text.into_any_element()]))
//! }
//! # }
//! ```

#![forbid(unsafe_code)]

#[cfg(all(test, feature = "diagrams"))]
extern crate gpui_kit as gpui;

#[cfg(feature = "extensions")]
pub mod blocks;
pub mod chat;
#[cfg(feature = "diagrams")]
pub mod diagrams;
#[cfg(feature = "extensions")]
pub mod marks;
#[cfg(feature = "extensions")]
pub mod properties;
mod text;

pub use text::{Markdown, sync_code_block_size};

/// Selectable Markdown using the active Kit surface's inherited colours and defaults.
/// Suitable for messages and plugin panels; the caller decides how to handle links.
pub fn prose(
    id: impl Into<gpui_kit::ElementId>,
    source: impl Into<gpui_kit::SharedString>,
) -> gpui_kit::component::text::TextView {
    gpui_kit::component::text::TextView::markdown(id, source).selectable(true)
}
