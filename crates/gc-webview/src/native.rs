use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::{
    AnyWindowHandle, App, Bounds, ElementId, IntoElement, MouseDownEvent, Pixels, Styled, Task,
    Window, canvas,
};
use wry::raw_window_handle::RawWindowHandle;

use crate::{Permissions, Status, document};

#[cfg(any(target_os = "linux", target_os = "freebsd"))]
mod x11;

/// A single document, owned by one window. Do not clone it across tabs. The native
/// child is destroyed on drop, including when a document is reloaded or revoked.
pub struct WebView {
    surface: Rc<Surface>,
    _events: Task<()>,
    _timeout: Task<()>,
}

struct Surface {
    window: AnyWindowHandle,
    child: wry::WebView,
    load: Rc<document::Load>,
    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    host: x11::Host,
    status: RefCell<Status>,
    frame: Cell<Option<Frame>>,
    placement: Cell<u64>,
}

impl WebView {
    /// Whether this build can host the current window system. A missing runtime
    /// (for instance WebView2) can still cause construction to fail.
    pub fn supported(window: &Window) -> bool {
        let Ok(handle) = wry::raw_window_handle::HasWindowHandle::window_handle(window) else {
            return false;
        };
        match handle.as_raw() {
            #[cfg(target_os = "macos")]
            RawWindowHandle::AppKit(_) => objc2::available!(macos = 11.0),
            #[cfg(target_os = "windows")]
            RawWindowHandle::Win32(_) => true,
            #[cfg(any(target_os = "linux", target_os = "freebsd"))]
            RawWindowHandle::Xcb(_) | RawWindowHandle::Xlib(_) => true,
            _ => false,
        }
    }

    /// Create an initially hidden child. Native callbacks post to the owning
    /// window's foreground executor, never re-entering GPUI during layout.
    pub fn new(
        source: Arc<String>,
        permissions: Permissions,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<Self, String> {
        if !Self::supported(window) {
            return Err("This window cannot embed a native web view".into());
        }
        let (tx, rx) = async_channel::unbounded();
        let load = Rc::new(document::Load::default());
        // WebView2 still needs a writable browser-data directory in InPrivate
        // mode. Its default, next to the executable, may be read-only.
        #[cfg(target_os = "windows")]
        let mut context = {
            let app = std::env::current_exe().map_err(|e| e.to_string())?;
            let local = std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA is unavailable")?;
            let directory = std::path::PathBuf::from(local)
                .join(app.file_stem().ok_or("Missing application name")?)
                .join("WebView2");
            wry::WebContext::new(Some(directory))
        };
        let builder = document::builder(
            source,
            permissions,
            load.clone(),
            #[cfg(target_os = "windows")]
            &mut context,
        )
        .with_visible(false)
        .with_focused(false)
        .with_on_page_load_handler({
            let tx = tx.clone();
            let load = load.clone();
            move |event, url| {
                if let Some(status) = load.page_event(event, &url) {
                    let _ = tx.try_send(status);
                }
            }
        });
        #[cfg(target_os = "macos")]
        let builder = {
            use wry::WebViewBuilderExtDarwin as _;
            builder.with_on_web_content_process_terminate_handler(move || {
                let _ = tx.try_send(Status::Failed("The web content process stopped".into()));
            })
        };
        #[cfg(any(target_os = "macos", target_os = "windows"))]
        let child = builder
            .build_as_child(window)
            .map_err(|err| err.to_string())?;
        #[cfg(any(target_os = "linux", target_os = "freebsd"))]
        let (child, host) = x11::Host::mount(builder, window, cx, tx)?;

        let surface = Rc::new(Surface {
            window: window.window_handle(),
            child,
            load,
            #[cfg(any(target_os = "linux", target_os = "freebsd"))]
            host,
            status: RefCell::new(Status::Loading),
            frame: Cell::new(None),
            placement: Cell::new(0),
        });
        let weak = Rc::downgrade(&surface);
        let events = window.spawn(cx, async move |cx| {
            while let Ok(status) = rx.recv().await {
                let Some(surface) = weak.upgrade() else { break };
                if matches!(*surface.status.borrow(), Status::Failed(_)) {
                    break;
                }
                if *surface.status.borrow() == status {
                    continue;
                }
                if matches!(status, Status::Failed(_)) {
                    surface.hide();
                }
                surface.status.replace(status);
                if cx.update(|window, _| window.refresh()).is_err() {
                    break;
                }
            }
        });
        let weak = Rc::downgrade(&surface);
        let timeout = window.spawn(cx, async move |cx| {
            cx.background_executor()
                .timer(Duration::from_secs(30))
                .await;
            if let Some(surface) = weak.upgrade()
                && *surface.status.borrow() == Status::Loading
            {
                surface
                    .status
                    .replace(Status::Failed("Timed out loading the HTML document".into()));
                surface.hide();
                let _ = cx.update(|window, _| window.refresh());
            }
        });
        Ok(Self {
            surface,
            _events: events,
            _timeout: timeout,
        })
    }

    pub fn status(&self) -> Status {
        self.surface.status.borrow().clone()
    }

    /// Temporarily remove the child from the native hit-test order without
    /// losing the page's selection, JavaScript state or scroll position.
    pub fn suspend(&self) {
        self.surface.hide();
    }

    /// Fill a GPUI slot. The element borrows neither the document nor the view;
    /// a previously painted frame cannot keep a dismissed page alive.
    pub fn element(&self) -> impl IntoElement + use<> {
        let weak = Rc::downgrade(&self.surface);
        canvas(
            |_, _, _| (),
            move |bounds, _, window, cx| {
                let Some(surface) = weak.upgrade() else {
                    return;
                };
                if surface.window != window.window_handle() {
                    return;
                }
                let visible = bounds.intersect(&window.content_mask().bounds);
                #[cfg(target_os = "macos")]
                let scale = 1.;
                #[cfg(target_os = "windows")]
                let scale = window.scale_factor();
                #[cfg(any(target_os = "linux", target_os = "freebsd"))]
                let scale = window.scale_factor() / surface.host.scale();
                let Some(frame) = Frame::inside(visible, scale) else {
                    surface.hide();
                    return;
                };
                // An OS child can still own keyboard input after GPUI's logical
                // focus changes, even when the child stays on screen.
                let keyboard = weak.clone();
                window.on_mouse_event::<MouseDownEvent>(move |event, phase, _, _| {
                    if phase.capture()
                        && !visible.contains(&event.position)
                        && let Some(surface) = keyboard.upgrade()
                    {
                        surface.focus_parent();
                    }
                });
                // If the parent stops painting us (another tab, collapsed panel),
                // GPUI releases the lease. Moving within the tree can briefly leave
                // two leases, so only the newest one can hide the native child.
                let key = ElementId::named_usize("gc-webview", weak.as_ptr() as usize);
                window.with_global_id(key, |id, window| {
                    window.with_element_state(id, |previous: Option<Lease>, _| {
                        let placement = surface.placement.get().wrapping_add(1);
                        surface.placement.set(placement);
                        let mut lease = previous.unwrap_or(Lease {
                            surface: weak,
                            placement,
                        });
                        lease.placement = placement;
                        ((), lease)
                    });
                });
                if let Err(error) = surface.place(frame) {
                    surface.hide();
                    surface.status.replace(Status::Failed(error.to_string()));
                    window.defer(cx, |window, _| window.refresh());
                }
            },
        )
        .size_full()
    }
}

struct Lease {
    surface: Weak<Surface>,
    placement: u64,
}

impl Drop for Lease {
    fn drop(&mut self) {
        if let Some(surface) = self.surface.upgrade()
            && surface.placement.get() == self.placement
        {
            surface.hide();
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Frame {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
}

impl Frame {
    // Round inwards: a native child one point too wide steals divider drags.
    fn inside(bounds: Bounds<Pixels>, scale: f32) -> Option<Self> {
        let x = (bounds.origin.x.as_f32() * scale).ceil() as i32;
        let y = (bounds.origin.y.as_f32() * scale).ceil() as i32;
        let width = (bounds.right().as_f32() * scale).floor() as i32 - x;
        let height = (bounds.bottom().as_f32() * scale).floor() as i32 - y;
        (width > 0 && height > 0).then_some(Self {
            x,
            y,
            width,
            height,
        })
    }
}

impl Surface {
    fn place(&self, frame: Frame) -> wry::Result<()> {
        let old = self.frame.get();
        if old == Some(frame) || matches!(*self.status.borrow(), Status::Failed(_)) {
            return Ok(());
        }
        #[cfg(target_os = "windows")]
        self.child.set_bounds(wry::Rect {
            position: wry::dpi::PhysicalPosition::new(frame.x, frame.y).into(),
            size: wry::dpi::PhysicalSize::new(frame.width as u32, frame.height as u32).into(),
        })?;
        #[cfg(target_os = "macos")]
        self.child.set_bounds(wry::Rect {
            position: wry::dpi::LogicalPosition::new(frame.x, frame.y).into(),
            size: wry::dpi::LogicalSize::new(frame.width, frame.height).into(),
        })?;
        #[cfg(any(target_os = "linux", target_os = "freebsd"))]
        self.host.place(frame);
        if old.is_none() {
            self.child.set_visible(true)?;
        }
        self.frame.set(Some(frame));
        Ok(())
    }

    fn focus_parent(&self) {
        #[cfg(any(target_os = "macos", target_os = "windows"))]
        let _ = self.child.focus_parent();
        #[cfg(any(target_os = "linux", target_os = "freebsd"))]
        self.host.focus_parent();
    }

    fn hide(&self) {
        if self.frame.take().is_some() {
            self.focus_parent();
            let _ = self.child.set_visible(false);
            #[cfg(any(target_os = "linux", target_os = "freebsd"))]
            self.host.hide();
        }
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        self.hide();
        // Retiring a native view must also stop the previous page's timers.
        self.load.retired.set(true);
        let _ = self.child.load_url("about:blank");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::{point, px, size};

    #[test]
    fn placement_changes_with_dpi_even_if_the_logical_slot_is_unchanged() {
        let slot = Bounds::new(point(px(0.5), px(0.)), size(px(100.), px(50.)));
        let a = Frame::inside(slot, 1.).unwrap();
        let b = Frame::inside(slot, 2.).unwrap();
        assert_eq!((a.x, a.width), (1, 99));
        assert_eq!((b.x, b.width), (1, 200));
    }

    #[test]
    fn a_clipped_webview_never_covers_a_neighbouring_divider() {
        let slot = Bounds::new(point(px(0.), px(2.2)), size(px(90.5), px(40.)));
        let clip = Bounds::new(point(px(10.1), px(0.)), size(px(140.), px(35.)));
        assert_eq!(
            Frame::inside(slot.intersect(&clip), 1.),
            Some(Frame {
                x: 11,
                y: 3,
                width: 79,
                height: 32
            })
        );
        assert_eq!(
            Frame::inside(
                Bounds::new(point(px(0.4), px(0.)), size(px(0.7), px(1.))),
                1.
            ),
            None
        );
    }
}
