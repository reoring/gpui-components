//! Markdown reading views for GPUI Kit. Keep one [`Markdown`] per page theme and give
//! each leaf a stable ID, or pass a retained Kit text state to [`Markdown::view`] for
//! virtual scrolling. The returned text view accepts the usual link, task, image and
//! extension handlers. The host owns parsing of non-Markdown blocks and their actions.
//!
//! ```
//! use gc_markdown::{Markdown, blocks};
//! use gpui_kit::{AnyElement, component::Theme, prelude::*};
//!
//! fn notice(theme: &Theme, markdown: &Markdown) -> AnyElement {
//!     let text = markdown.render("notice-body", "**Heads up**: `cargo build`", None);
//!     blocks::callout(theme, None, Some(theme.blue), blocks::stack([text.into_any_element()]))
//! }
//! ```

#![forbid(unsafe_code)]

pub mod blocks;
pub mod properties;
mod text;

pub use text::{Markdown, sync_code_block_size};
