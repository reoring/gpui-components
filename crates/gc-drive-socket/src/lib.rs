//! The first Drive transport: a Unix socket per running application.
//!
//! A running application that lets agents in listens on `<socket dir>/<app-id>.<pid>.sock`
//! (mode 0600). The socket directory is `$XDG_RUNTIME_DIR/gpc`, else `gpc-<uid>` in the
//! temporary directory; it is the user's alone (mode 0700), and neither half uses one that
//! belongs to someone else or that others can enter. A request is one
//! [`gc_contract::DriveRequest`] as a line of JSON; the answer is one line: the `Envelope` or
//! the `ErrorEnvelope` the command would print (`gc_drive::answer_line`). One request per
//! connection.
//!
//! On a platform without Unix sockets both halves answer `ERR_UNKNOWN_SURFACE`.
//! Requests are limited to 1 MiB and must arrive within five seconds; answers have a
//! two-minute deadline and a 16 MiB limit. Disconnected clients never block the UI thread.

use std::path::PathBuf;

use gc_contract::{DriveRequest, GpcError};

#[cfg(all(unix, feature = "server"))]
mod server;
#[cfg(unix)]
mod unix;

/// The directory the sockets of every application of this user live in.
pub fn socket_dir() -> PathBuf {
    if let Some(runtime) = std::env::var_os("XDG_RUNTIME_DIR").filter(|value| !value.is_empty()) {
        return PathBuf::from(runtime).join("gpc");
    }
    // The temporary directory can be shared (`/tmp`): one directory per user.
    #[cfg(unix)]
    let name = format!("gpc-{}", rustix::process::geteuid().as_raw());
    #[cfg(not(unix))]
    let name = "gpc";
    std::env::temp_dir().join(name)
}

/// Sends one request to a running application and returns the answer's line.
///
/// `app` is `<app-id>`, or `<app-id>.<pid>` to name one of several processes.
/// `ERR_UNKNOWN_SURFACE` when no process answers for the id (a socket nobody listens on is
/// removed), and when several do and no pid was given: the suggestions then name each as
/// `<app-id>.<pid>`.
pub fn request(app: &str, request: &DriveRequest) -> Result<String, GpcError> {
    #[cfg(unix)]
    {
        unix::request_in(&socket_dir(), app, request)
    }
    #[cfg(not(unix))]
    {
        let _ = (app, request);
        Err(no_transport())
    }
}

/// Keeps an application's socket open; dropping it stops listening and removes the socket.
#[cfg(feature = "server")]
pub struct Serving {
    path: PathBuf,
    #[cfg(unix)]
    worker: server::Worker,
}

#[cfg(feature = "server")]
impl Serving {
    /// The socket's path.
    pub fn path(&self) -> &std::path::Path {
        &self.path
    }
}

#[cfg(all(unix, feature = "server"))]
impl Drop for Serving {
    fn drop(&mut self) {
        self.worker.stop();
        let _ = std::fs::remove_file(&self.path);
    }
}

/// Starts listening for this process and answers every request with `bridge`, on the
/// application's foreground thread. Call it once, only when the person or the test harness
/// asked for the application to be driven; keep the returned value for as long as it should
/// listen.
#[cfg(feature = "server")]
pub fn serve(
    bridge: gc_drive::Bridge,
    cx: &mut gc_drive::gpui_kit::App,
) -> Result<Serving, GpcError> {
    #[cfg(unix)]
    {
        server::serve_in(&socket_dir(), bridge, cx)
    }
    #[cfg(not(unix))]
    {
        let _ = (bridge, cx);
        Err(no_transport())
    }
}

#[cfg(not(unix))]
fn no_transport() -> GpcError {
    GpcError::new(
        gc_contract::ErrorCode::UnknownSurface,
        "this platform has no Drive transport yet",
    )
}
