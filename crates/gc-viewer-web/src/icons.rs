//! Icons in the browser, downloaded on first use, with a signal when a download finishes.
//!
//! GPUI asks the app's `AssetSource` for an icon's SVG while it paints, and a browser cannot
//! answer that synchronously: the first request starts a download and paints nothing. The Kit's
//! wasm `Assets` works the same way but tells nobody when a download is done, so an icon appeared
//! only when something else redrew the window. This source sends one message per finished
//! download instead; the host's foreground task answers it with `App::refresh_windows`, which
//! repaints every window, cached views included, and so asks for the icon again.

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use gc_showcase::gpui_kit::{AssetSource, Result, SharedString};
use wasm_bindgen_futures::spawn_local;

enum Slot {
    Downloading,
    Ready(Arc<[u8]>),
    /// The download failed; logged once and not retried.
    Missing,
}

pub(crate) struct WebIcons {
    /// The page's directory URL, ending in `/`; icons are under `assets/icons/`.
    base: String,
    slots: Arc<Mutex<HashMap<String, Slot>>>,
    finished: async_channel::Sender<()>,
}

impl WebIcons {
    /// The source, and the receiver that gets `()` each time an icon becomes available.
    pub(crate) fn new(base: String) -> (Self, async_channel::Receiver<()>) {
        let (finished, receiver) = async_channel::unbounded();
        let icons = Self {
            base,
            slots: Arc::default(),
            finished,
        };
        (icons, receiver)
    }
}

impl AssetSource for WebIcons {
    /// While an icon downloads the answer is `Ok(None)`: GPUI caches nothing for it (its sprite
    /// atlas stores only rendered tiles) and asks again on the next paint, without the error log
    /// line per paint that an `Err` would produce.
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if !(path.starts_with("icons/") && path.ends_with(".svg")) {
            return Ok(None);
        }
        let mut slots = self.slots.lock().unwrap_or_else(PoisonError::into_inner);
        match slots.get(path) {
            // `load` returns `'static` bytes; GPUI calls it only when its atlas has no tile of
            // this icon at this size, so the copy is made once per size.
            Some(Slot::Ready(bytes)) => return Ok(Some(Cow::Owned(bytes.to_vec()))),
            Some(Slot::Downloading | Slot::Missing) => return Ok(None),
            None => {}
        }
        slots.insert(path.to_owned(), Slot::Downloading);
        drop(slots);

        let url = format!("{}assets/{path}", self.base);
        let path = path.to_owned();
        let (slots, finished) = (self.slots.clone(), self.finished.clone());
        spawn_local(async move {
            let slot = match download(&url).await {
                Ok(bytes) => Slot::Ready(bytes),
                Err(err) => {
                    log::warn!("icon {url} unavailable: {err}");
                    Slot::Missing
                }
            };
            let ready = matches!(slot, Slot::Ready(_));
            slots
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(path, slot);
            if ready {
                // Fails only when the app, and with it the receiver, is gone.
                finished.try_send(()).ok();
            }
        });
        Ok(None)
    }

    fn list(&self, _path: &str) -> Result<Vec<SharedString>> {
        Ok(Vec::new())
    }
}

async fn download(url: &str) -> std::result::Result<Arc<[u8]>, String> {
    let response = reqwest::get(url).await.map_err(|err| err.to_string())?;
    let status = response.status();
    if !status.is_success() {
        return Err(format!("HTTP {status}"));
    }
    let bytes = response.bytes().await.map_err(|err| err.to_string())?;
    Ok(Arc::from(bytes.as_ref()))
}
