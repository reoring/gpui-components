//! The `document-workspace` example at an inner width of 820 px: the notes stay beside the page
//! and the related column is tucked away. The header's Related action brings the local graph and
//! the backlinks back as a drawer over the page; Escape or the action again puts them away. The
//! workspace itself is `document_workspace.rs`; only the window is narrower.

use gc_showcase::{Showcase, Subject};

use super::document_workspace::{NARROW_SIZE, build};

pub fn showcase() -> Showcase {
    Showcase {
        id: "document-workspace-narrow",
        title: "Document workspace, narrow",
        subject: Subject::Template("document-page"),
        size: NARROW_SIZE,
        source: include_str!("document_workspace_narrow.rs"),
        build,
    }
}
