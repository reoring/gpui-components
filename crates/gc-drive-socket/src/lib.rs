//! The first Drive transport: a Unix socket per running application.
//!
//! A running application that lets agents in listens on
//! `<runtime dir>/gpc/<app-id>.<pid>.sock` (mode 0600; the runtime directory is
//! `$XDG_RUNTIME_DIR`, else the user's temporary directory). A request is one
//! [`gc_contract::DriveRequest`] as a line of JSON; the answer is one line: the `Envelope` or
//! the `ErrorEnvelope` the command would print (`gc_drive::answer_line`). One request per
//! connection.
//!
//! Contract of slice D3 (`docs/DESIGN.md` §19.5–§19.7); the bodies are that slice's. On a
//! platform without Unix sockets both halves answer `ERR_UNKNOWN_SURFACE`.

use std::path::PathBuf;

use gc_contract::{DriveRequest, GpcError};

/// The directory the sockets of every application live in.
pub fn socket_dir() -> PathBuf {
    unimplemented!("slice D3")
}

/// Sends one request to a running application and returns the answer's line.
///
/// `app` is `<app-id>`, or `<app-id>.<pid>` to name one of several processes.
/// `ERR_UNKNOWN_SURFACE` when no process answers for the id (a socket nobody listens on is
/// removed), and when several do and no pid was given: the suggestions then name each as
/// `<app-id>.<pid>`.
pub fn request(app: &str, request: &DriveRequest) -> Result<String, GpcError> {
    let _ = (app, request);
    unimplemented!("slice D3")
}

/// Keeps an application's socket open; dropping it stops listening and removes the socket.
#[cfg(feature = "server")]
pub struct Serving {
    path: PathBuf,
}

#[cfg(feature = "server")]
impl Serving {
    /// The socket's path.
    pub fn path(&self) -> &std::path::Path {
        &self.path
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
    let _ = (bridge, cx);
    unimplemented!("slice D3")
}
