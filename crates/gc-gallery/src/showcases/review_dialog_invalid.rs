//! Usage example of the `review-dialog` template with an input that is wrong: the page's Scale
//! (the one of `review-dialog-scale`) opens with 20000 replicas, above the deployment's limit of
//! 10000. The problem stands under the field in the danger colour, there are no lines (nothing is
//! asked of the cluster), and Scale is disabled: Enter does nothing. Typing a number in range
//! answers with its line and enables Scale; Escape, Cancel and the close button still answer.

use gc_showcase::gpui_kit::{AnyView, App, Window};
use gc_showcase::{Showcase, Subject};

use super::review_dialog_scale::build_from;

fn build(window: &mut Window, cx: &mut App) -> AnyView {
    build_from("20000", window, cx)
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "review-dialog-invalid",
        title: "Review dialog, a value that is wrong",
        subject: Subject::Template("review-dialog"),
        size: (900, 440),
        source: include_str!("review_dialog_invalid.rs"),
        build,
    }
}
