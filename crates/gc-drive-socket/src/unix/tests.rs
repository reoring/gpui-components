use super::*;
use std::io::{BufRead as _, BufReader};
use std::os::unix::fs::DirBuilderExt as _;
use std::os::unix::net::UnixListener;
use std::path::PathBuf;
use std::sync::atomic::AtomicU64;

static NEXT_DIRECTORY: AtomicU64 = AtomicU64::new(0);
const ANSWER: &str =
    "{\"apiVersion\":1,\"type\":\"surface.list\",\"data\":{\"app\":\"notes\",\"surfaces\":[]}}";

// Inject the XDG runtime directory's gpc child rather than mutating the process environment.
pub(crate) struct Runtime(pub(crate) PathBuf);

impl Runtime {
    pub(crate) fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "gpc-socket-test-{}-{}",
            std::process::id(),
            NEXT_DIRECTORY.fetch_add(1, Ordering::Relaxed),
        ));
        fs::DirBuilder::new().mode(0o700).create(&path).unwrap();
        Self(path)
    }
}

impl Drop for Runtime {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn fake_server(directory: &Runtime, name: &str) -> thread::JoinHandle<Option<DriveRequest>> {
    let listener = UnixListener::bind(directory.0.join(format!("{name}.sock"))).unwrap();
    thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let mut request = String::new();
        BufReader::new(&mut stream).read_line(&mut request).unwrap();
        // Discovery keeps the chosen connection, and closes unused ambiguous connections.
        if request.is_empty() {
            return None;
        }
        let request = serde_json::from_str(&request).unwrap();
        writeln!(stream, "{ANSWER}").unwrap();
        Some(request)
    })
}

#[test]
fn one_process_receives_the_request_and_returns_its_answer_line() {
    let directory = Runtime::new();
    let server = fake_server(&directory, "notes.42");
    assert_eq!(
        request_in(&directory.0, "notes", &DriveRequest::Surfaces).unwrap(),
        ANSWER
    );
    assert_eq!(server.join().unwrap(), Some(DriveRequest::Surfaces));
}

#[test]
fn no_process_is_an_unknown_surface_even_before_the_directory_exists() {
    let directory = Runtime::new();
    for path in [&directory.0, &directory.0.join("missing")] {
        let err = request_in(path, "notes", &DriveRequest::Surfaces).unwrap_err();
        assert_eq!(err.code, ErrorCode::UnknownSurface);
        assert!(err.suggestions.is_empty());
    }
}

#[test]
fn several_processes_suggest_their_explicit_names_without_sending_a_request() {
    let directory = Runtime::new();
    let first = fake_server(&directory, "notes.42");
    let second = fake_server(&directory, "notes.43");
    let error = request_in(&directory.0, "notes", &DriveRequest::Surfaces).unwrap_err();
    assert_eq!(error.code, ErrorCode::UnknownSurface);
    assert_eq!(
        error
            .suggestions
            .iter()
            .map(|suggestion| suggestion.name.as_str())
            .collect::<Vec<_>>(),
        ["notes.42", "notes.43"]
    );
    assert_eq!(first.join().unwrap(), None);
    assert_eq!(second.join().unwrap(), None);
}

#[test]
fn a_dead_socket_is_removed_without_removing_the_live_socket() {
    let directory = Runtime::new();
    let dead = directory.0.join("notes.41.sock");
    drop(UnixListener::bind(&dead).unwrap());
    let server = fake_server(&directory, "notes.42");
    assert_eq!(
        request_in(&directory.0, "notes", &DriveRequest::Surfaces).unwrap(),
        ANSWER
    );
    assert!(!dead.exists());
    assert!(directory.0.join("notes.42.sock").exists());
    server.join().unwrap();
}

#[test]
fn an_explicit_process_does_not_connect_to_another_process() {
    let directory = Runtime::new();
    let other = UnixListener::bind(directory.0.join("notes.41.sock")).unwrap();
    other.set_nonblocking(true).unwrap();
    let server = fake_server(&directory, "notes.42");
    assert_eq!(
        request_in(&directory.0, "notes.42", &DriveRequest::Surfaces).unwrap(),
        ANSWER
    );
    assert_eq!(
        other.accept().unwrap_err().kind(),
        io::ErrorKind::WouldBlock
    );
    assert_eq!(server.join().unwrap(), Some(DriveRequest::Surfaces));
}

#[test]
fn a_dead_explicit_process_is_removed_and_reported_as_unknown() {
    let directory = Runtime::new();
    let dead = directory.0.join("notes.42.sock");
    drop(UnixListener::bind(&dead).unwrap());
    assert_eq!(
        request_in(&directory.0, "notes.42", &DriveRequest::Surfaces)
            .unwrap_err()
            .code,
        ErrorCode::UnknownSurface
    );
    assert!(!dead.exists());
}

#[test]
fn discovery_ignores_other_apps_and_non_socket_files() {
    let directory = Runtime::new();
    let other = UnixListener::bind(directory.0.join("notes-extra.42.sock")).unwrap();
    other.set_nonblocking(true).unwrap();
    fs::write(directory.0.join("notes.43.sock"), "not a socket").unwrap();
    assert_eq!(
        request_in(&directory.0, "notes", &DriveRequest::Surfaces)
            .unwrap_err()
            .code,
        ErrorCode::UnknownSurface
    );
    assert_eq!(
        other.accept().unwrap_err().kind(),
        io::ErrorKind::WouldBlock
    );
    assert!(directory.0.join("notes.43.sock").exists());
}

#[test]
fn app_names_cannot_escape_the_runtime_directory() {
    let directory = Runtime::new();
    for name in [
        "",
        "../notes",
        "notes/42",
        "Notes",
        "notes.pid",
        "notes.0",
        "notes.1.2",
    ] {
        assert_eq!(
            request_in(&directory.0, name, &DriveRequest::Surfaces)
                .unwrap_err()
                .code,
            ErrorCode::InvalidArgument
        );
    }
}

#[test]
fn lines_are_bounded_and_must_end_with_a_newline() {
    for (bytes, kind) in [
        (b"123456789\n".as_slice(), io::ErrorKind::InvalidData),
        (b"untermin".as_slice(), io::ErrorKind::UnexpectedEof),
        (b"\xff\n".as_slice(), io::ErrorKind::InvalidData),
    ] {
        let (mut writer, mut reader) = UnixStream::pair().unwrap();
        reader.set_nonblocking(true).unwrap();
        writer.write_all(bytes).unwrap();
        drop(writer);
        assert_eq!(
            read_line(
                &mut reader,
                8,
                Instant::now() + REQUEST_TIMEOUT,
                &AtomicBool::new(false)
            )
            .unwrap_err()
            .kind(),
            kind
        );
    }
}

#[test]
fn a_silent_client_has_a_finite_deadline_and_a_stop_interrupts_io() {
    let (_writer, mut reader) = UnixStream::pair().unwrap();
    reader.set_nonblocking(true).unwrap();
    assert_eq!(
        read_line(
            &mut reader,
            8,
            Instant::now() + Duration::from_millis(20),
            &AtomicBool::new(false)
        )
        .unwrap_err()
        .kind(),
        io::ErrorKind::TimedOut
    );
    assert_eq!(
        read_line(
            &mut reader,
            8,
            Instant::now() + REQUEST_TIMEOUT,
            &AtomicBool::new(true)
        )
        .unwrap_err()
        .kind(),
        io::ErrorKind::Interrupted
    );
}

#[test]
fn a_directory_others_can_enter_is_not_trusted() {
    use std::os::unix::fs::PermissionsExt as _;
    let directory = Runtime::new();
    let server = UnixListener::bind(directory.0.join("notes.42.sock")).unwrap();
    server.set_nonblocking(true).unwrap();
    fs::set_permissions(&directory.0, fs::Permissions::from_mode(0o755)).unwrap();
    let error = request_in(&directory.0, "notes", &DriveRequest::Surfaces).unwrap_err();
    assert_eq!(error.code, ErrorCode::UnknownSurface);
    assert!(
        error.message.contains("accessible to other users"),
        "{}",
        error.message
    );
    // Nothing was sent to the socket found there.
    assert_eq!(
        server.accept().unwrap_err().kind(),
        io::ErrorKind::WouldBlock
    );

    let link = directory.0.with_extension("link");
    fs::set_permissions(&directory.0, fs::Permissions::from_mode(0o700)).unwrap();
    std::os::unix::fs::symlink(&directory.0, &link).unwrap();
    let error = request_in(&link, "notes", &DriveRequest::Surfaces).unwrap_err();
    let _ = fs::remove_file(&link);
    assert!(
        error.message.contains("not a directory"),
        "{}",
        error.message
    );
}
