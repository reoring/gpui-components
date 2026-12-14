//! The `document-workspace` example at an inner width of 639 px: the page alone, the notes and
//! the related column tucked away. The header's Notes and Related actions bring either back over
//! the page, one at a time; opening a note puts it away again. The workspace itself is
//! `document_workspace.rs`; only the window is narrower.

use gc_showcase::{Showcase, Subject};

use super::document_workspace::{COMPACT_SIZE, build};

pub fn showcase() -> Showcase {
    Showcase {
        id: "document-workspace-compact",
        title: "Document workspace, compact",
        subject: Subject::Template("document-page"),
        size: COMPACT_SIZE,
        source: include_str!("document_workspace_compact.rs"),
        build,
    }
}
