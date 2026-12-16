//! Transcript presentation only. The host owns the conversation, message IDs, status,
//! scrolling and actions. Keep a segment's ID stable as its text grows.

use gpui_kit::component::{Theme, text::TextView};
use gpui_kit::{Div, ElementId, SharedString, div, prelude::*};

/// Selectable prose in the surrounding surface's colours. Use `streaming` only while
/// appending to the same reply; turning it off resets the Kit's fade for reused IDs.
pub fn message(
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    streaming: bool,
) -> TextView {
    super::prose(id, text).stream_fade(streaming).text_sm()
}

/// A sent message, inset from the leading edge. The host can attach its own identity,
/// accessible name and actions to the returned container.
pub fn sent(theme: &Theme, id: impl Into<ElementId>, text: impl Into<SharedString>) -> Div {
    div()
        .ml_6()
        .p_2()
        .rounded(theme.radius)
        .bg(theme.muted)
        .child(message(id, text, false))
}
