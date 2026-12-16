//! Wry's native X11 constructor only accepts an Xlib handle. GPUI supplies
//! an XCB XID. Reparent a GTK window to that XID before it is mapped; GPUI
//! isn't a GtkSocket, so no XEmbed negotiation or implicit focus is assumed.
use std::time::Duration;

use gdkx11::{X11Display, X11Window};
use gpui_kit::{App, Task, Window};
use gtk::prelude::*;
use webkit2gtk::WebViewExt as _;
use wry::{
    WebViewBuilderExtUnix as _, WebViewExtUnix as _,
    raw_window_handle::{HasWindowHandle, RawWindowHandle},
};

use super::{Frame, Status};

pub(super) struct Host {
    parent: X11Window,
    container: gtk::Window,
    child_window: gtk::gdk::Window,
    _events: Task<()>,
}

impl Host {
    pub(super) fn mount(
        builder: wry::WebViewBuilder<'_>,
        window: &Window,
        cx: &App,
        tx: async_channel::Sender<Status>,
    ) -> Result<(wry::WebView, Self), String> {
        let handle = HasWindowHandle::window_handle(window).map_err(|error| error.to_string())?;
        let xid = match handle.as_raw() {
            RawWindowHandle::Xcb(handle) => handle.window.get().into(),
            RawWindowHandle::Xlib(handle) => handle.window,
            _ => return Err("WebKitGTK embedding requires an X11 window".into()),
        };
        gtk::init().map_err(|error| error.to_string())?;
        let display = gtk::gdk::Display::default()
            .and_then(|d| d.downcast::<X11Display>().ok())
            .ok_or("WebKitGTK requires the X11 display backend")?;
        let parent = X11Window::foreign_new_for_display(&display, xid);
        let container = gtk::Window::new(gtk::WindowType::Popup);
        container.set_focus_on_map(false);
        container.realize();
        let child_window = container.window().ok_or("Cannot create GTK child window")?;
        child_window.reparent(&parent, 0, 0);
        let child = builder
            .build_gtk(&container)
            .map_err(|error| error.to_string())?;
        let widget = child.webview();
        widget.connect_button_press_event({
            let window = child_window.clone();
            move |widget, event| {
                window.focus(event.time());
                widget.grab_focus();
                gtk::glib::Propagation::Proceed
            }
        });
        widget.connect_load_failed({
            let tx = tx.clone();
            move |_, _, uri, _| {
                if uri == "gcwebview://localhost/" {
                    let _ = tx.try_send(Status::Failed(
                        "WebKit could not load the HTML document".into(),
                    ));
                }
                true
            }
        });
        widget.connect_web_process_terminated(move |_, _| {
            let _ = tx.try_send(Status::Failed("The web content process stopped".into()));
        });
        // Keep GLib on the UI thread. Limit dispatch per tick so the GPUI
        // event loop remains responsive during a continuous stream of events.
        let events = cx.spawn(async move |cx| {
            loop {
                for _ in 0..32 {
                    if !gtk::events_pending() {
                        break;
                    }
                    gtk::main_iteration_do(false);
                }
                cx.background_executor()
                    .timer(Duration::from_millis(16))
                    .await;
            }
        });
        Ok((
            child,
            Self {
                parent,
                container,
                child_window,
                _events: events,
            },
        ))
    }

    pub(super) fn scale(&self) -> f32 {
        self.child_window.scale_factor() as f32
    }

    pub(super) fn place(&self, frame: Frame) {
        self.container.show_all();
        self.child_window
            .move_resize(frame.x, frame.y, frame.width, frame.height);
        self.container
            .size_allocate(&gtk::Allocation::new(0, 0, frame.width, frame.height));
    }

    pub(super) fn focus_parent(&self) {
        self.parent.focus(gtk::gdk::ffi::GDK_CURRENT_TIME as u32);
    }

    pub(super) fn hide(&self) {
        self.container.hide();
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        self.container.close();
    }
}
