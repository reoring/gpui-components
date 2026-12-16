//! A single in-memory HTML document rendered by the OS web engine. No directory,
//! local file URI, IPC handler or navigation to another page is provided.
//!
//! Construct a [`WebView`] once per document in its owning GPUI window. Place its
//! element in a sized container. Child windows sit above GPUI painting: suspend
//! the surface and omit the element when showing a menu, dialog or drawer over it.
//! Replace the whole view rather than reusing permissions on changed input.
//!
//! ```no_run
//! use gc_webview::{Permissions, WebView};
//! use gpui_kit::{App, Window};
//! use std::sync::Arc;
//!
//! fn preview(window: &mut Window, cx: &mut App) -> Result<WebView, String> {
//!     let html = Arc::new("<!doctype html><h1>Local report</h1>".to_owned());
//!     WebView::new(html, Permissions::default(), window, cx)
//! }
//! ```

#![forbid(unsafe_code)]

mod document;
pub use document::Permissions;

#[cfg(gc_native_webview)]
mod native;
#[cfg(gc_native_webview)]
pub use native::WebView;

/// Main document load state. `Ready` does not imply that every external asset loaded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    Loading,
    Ready,
    Failed(String),
}

/// No native child implementation in this build. Hosts can still provide a reader.
#[cfg(not(gc_native_webview))]
pub enum WebView {}

#[cfg(not(gc_native_webview))]
impl WebView {
    pub fn supported(_: &gpui_kit::Window) -> bool {
        false
    }

    pub fn new(
        _: std::sync::Arc<String>,
        _: Permissions,
        _: &mut gpui_kit::Window,
        _: &mut gpui_kit::App,
    ) -> Result<Self, String> {
        Err("This build does not include a native web engine".into())
    }

    pub fn status(&self) -> Status {
        match *self {}
    }

    pub fn suspend(&self) {
        match *self {}
    }

    pub fn element(&self) -> gpui_kit::Div {
        match *self {}
    }
}
