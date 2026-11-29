use std::fs;
use std::io;
use std::os::unix::fs::{DirBuilderExt as _, PermissionsExt as _};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use gc_contract::{DriveRequest, ErrorCode, GpcError};
use gc_drive::gpui_kit::{App, Task};

use crate::Serving;
use crate::unix::{
    ANSWER_TIMEOUT, REQUEST_LIMIT, REQUEST_TIMEOUT, owned_directory, read_line, valid_app_id,
    write_line,
};

const TICK: Duration = Duration::from_millis(10);

struct Pending {
    request: DriveRequest,
    reply: mpsc::SyncSender<String>,
    wake: thread::Thread,
}

pub(crate) struct Worker {
    stopping: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    // Cancel the foreground receiver with Serving, including any in-flight bridge call.
    _task: Task<()>,
}

impl Worker {
    pub(crate) fn stop(&mut self) {
        self.stopping.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            thread.thread().unpark();
            let _ = thread.join();
        }
    }
}

pub(crate) fn serve_in(
    directory: &Path,
    bridge: gc_drive::Bridge,
    cx: &mut App,
) -> Result<Serving, GpcError> {
    let path = socket_path(directory, bridge.app_id(), std::process::id())?;
    let listener = bind(directory, &path)?;
    let (send, receive) = async_channel::bounded::<Pending>(1);
    let stopping = Arc::new(AtomicBool::new(false));
    let stop = stopping.clone();
    let thread = match thread::Builder::new()
        .name("gpc-drive-socket".to_owned())
        .spawn(move || {
            while !stop.load(Ordering::Acquire) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        if stream.set_nonblocking(true).is_ok() {
                            handle_connection(&mut stream, &send, &stop);
                        }
                    }
                    Err(err) if err.kind() == io::ErrorKind::WouldBlock => {
                        thread::park_timeout(TICK)
                    }
                    Err(err) if err.kind() == io::ErrorKind::Interrupted => {}
                    Err(_) => break,
                }
            }
        }) {
        Ok(thread) => thread,
        Err(err) => {
            let _ = fs::remove_file(&path);
            return Err(failed(&path, err));
        }
    };
    let task = cx.spawn(async move |cx| {
        // Serial requests cannot detach another request's in-process accessibility client.
        while let Ok(pending) = receive.recv().await {
            let result = bridge.handle(pending.request, cx).await;
            let _ = pending.reply.try_send(gc_drive::answer_line(result));
            pending.wake.unpark();
        }
    });
    Ok(Serving {
        path,
        worker: Worker {
            stopping,
            thread: Some(thread),
            _task: task,
        },
    })
}

fn socket_path(directory: &Path, app: &str, pid: u32) -> Result<PathBuf, GpcError> {
    if !valid_app_id(app) {
        return Err(GpcError::new(
            ErrorCode::InvalidArgument,
            "app id must contain only lowercase letters, digits and '-' and must not be empty",
        ));
    }
    Ok(directory.join(format!("{app}.{pid}.sock")))
}

fn bind(directory: &Path, path: &Path) -> Result<UnixListener, GpcError> {
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(directory)
        .map_err(|err| failed(directory, err))?;
    // Not a link someone substituted, and ours: only then is restricting it meaningful.
    owned_directory(directory).map_err(|err| failed(directory, err))?;
    fs::set_permissions(directory, fs::Permissions::from_mode(0o700))
        .map_err(|err| failed(directory, err))?;
    // Never unlink an existing listener: calling serve twice must not orphan the first one.
    let listener = UnixListener::bind(path).map_err(|err| failed(path, err))?;
    let configured = fs::set_permissions(path, fs::Permissions::from_mode(0o600))
        .and_then(|()| listener.set_nonblocking(true));
    if let Err(err) = configured {
        let _ = fs::remove_file(path);
        return Err(failed(path, err));
    }
    Ok(listener)
}

fn failed(path: &Path, err: impl std::fmt::Display) -> GpcError {
    GpcError::new(
        ErrorCode::UnknownSurface,
        format!("cannot serve {}: {err}", path.display()),
    )
}

fn parse_line(line: &str) -> Result<DriveRequest, GpcError> {
    serde_json::from_str(line).map_err(|err| {
        GpcError::new(
            ErrorCode::InvalidArgument,
            format!("invalid Drive request: {err}"),
        )
    })
}

fn handle_connection(
    stream: &mut UnixStream,
    send: &async_channel::Sender<Pending>,
    stopping: &AtomicBool,
) {
    let request = read_line(
        stream,
        REQUEST_LIMIT,
        Instant::now() + REQUEST_TIMEOUT,
        stopping,
    )
    .map_err(|err| {
        GpcError::new(
            ErrorCode::InvalidArgument,
            format!("invalid Drive request: {err}"),
        )
    })
    .and_then(|line| parse_line(&line));
    let answer = match request {
        Err(err) => gc_drive::answer_line(Err(err)),
        Ok(request) => {
            let (reply, receive) = mpsc::sync_channel(1);
            match send.try_send(Pending {
                request,
                reply,
                wake: thread::current(),
            }) {
                Ok(()) => await_answer(receive, stopping),
                Err(_) => gc_drive::answer_line(Err(GpcError::new(
                    ErrorCode::UnknownSurface,
                    "Drive application is busy or stopped",
                ))),
            }
        }
    };
    let _ = write_line(stream, &answer, Instant::now() + REQUEST_TIMEOUT, stopping);
}

fn await_answer(receive: mpsc::Receiver<String>, stopping: &AtomicBool) -> String {
    let deadline = Instant::now() + ANSWER_TIMEOUT;
    loop {
        match receive.try_recv() {
            Ok(answer) => return answer,
            Err(mpsc::TryRecvError::Disconnected) => break,
            Err(mpsc::TryRecvError::Empty) => {}
        }
        if stopping.load(Ordering::Acquire) || Instant::now() >= deadline {
            break;
        }
        thread::park_timeout(TICK);
    }
    gc_drive::answer_line(Err(GpcError::new(
        ErrorCode::UnknownSurface,
        "Drive application stopped or did not answer within 120 seconds",
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_socket_name_identifies_the_app_and_process() {
        assert_eq!(
            socket_path(Path::new("/runtime/gpc"), "notes", 42).unwrap(),
            Path::new("/runtime/gpc/notes.42.sock")
        );
        for app in ["", "../notes", "notes.42", "Notes", "notes/name"] {
            assert_eq!(
                socket_path(Path::new("/runtime/gpc"), app, 42)
                    .unwrap_err()
                    .code,
                ErrorCode::InvalidArgument
            );
        }
    }

    #[test]
    fn a_line_must_be_one_drive_request() {
        assert_eq!(
            parse_line("{\"op\":\"surfaces\"}\r").unwrap(),
            DriveRequest::Surfaces
        );
        for line in [
            "",
            "not json",
            "{}",
            "{\"op\":\"unknown\"}",
            "{\"op\":\"act\"}",
            "{} {}",
        ] {
            let error = parse_line(line).unwrap_err();
            assert_eq!(error.code, ErrorCode::InvalidArgument);
            assert!(error.message.starts_with("invalid Drive request:"));
        }
    }

    #[test]
    fn invalid_requests_get_an_error_without_reaching_the_foreground() {
        use std::io::{BufRead as _, BufReader, Write as _};
        let (mut client, mut server) = UnixStream::pair().unwrap();
        server.set_nonblocking(true).unwrap();
        let (send, receive) = async_channel::bounded(1);
        client.write_all(b"{\"op\":\"unknown\"}\n").unwrap();
        handle_connection(&mut server, &send, &AtomicBool::new(false));
        let mut answer = String::new();
        BufReader::new(client).read_line(&mut answer).unwrap();
        let answer: serde_json::Value = serde_json::from_str(&answer).unwrap();
        assert_eq!(answer["code"], "ERR_INVALID_ARGUMENT");
        assert!(receive.is_empty());
    }

    #[test]
    fn a_client_that_disconnects_does_not_panic_the_listener() {
        let (client, mut server) = UnixStream::pair().unwrap();
        server.set_nonblocking(true).unwrap();
        drop(client);
        let (send, _) = async_channel::bounded(1);
        handle_connection(&mut server, &send, &AtomicBool::new(false));
    }

    #[test]
    fn the_directory_and_socket_are_private_and_a_second_listener_is_refused() {
        let directory = crate::unix::tests::Runtime::new();
        let path = socket_path(&directory.0, "notes", 42).unwrap();
        let _listener = bind(&directory.0, &path).unwrap();
        assert_eq!(
            fs::metadata(&directory.0).unwrap().permissions().mode() & 0o777,
            0o700
        );
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert!(bind(&directory.0, &path).is_err());
        assert!(UnixStream::connect(path).is_ok());
    }
}
