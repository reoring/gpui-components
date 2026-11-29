use std::fs;
use std::io::{self, Read, Write};
use std::os::unix::fs::{FileTypeExt as _, MetadataExt as _};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use gc_contract::{DriveRequest, ErrorCode, GpcError, Suggestion};

pub(crate) const REQUEST_LIMIT: usize = 1024 * 1024;
pub(crate) const ANSWER_LIMIT: usize = 16 * 1024 * 1024;
pub(crate) const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);
pub(crate) const ANSWER_TIMEOUT: Duration = Duration::from_secs(120);
const IO_TICK: Duration = Duration::from_millis(10);

pub(crate) fn valid_app_id(app: &str) -> bool {
    !app.is_empty()
        && app
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

fn process_name(name: &str) -> Option<(&str, u32)> {
    let (app, pid) = name.rsplit_once('.')?;
    if !valid_app_id(app) || pid.is_empty() || !pid.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let pid = pid.parse().ok()?;
    (pid != 0).then_some((app, pid))
}

pub(crate) fn request_in(
    directory: &Path,
    app: &str,
    request: &DriveRequest,
) -> Result<String, GpcError> {
    let (id, pid) = if valid_app_id(app) {
        (app, None)
    } else if let Some((id, pid)) = process_name(app) {
        (id, Some(pid))
    } else {
        return Err(GpcError::new(
            ErrorCode::InvalidArgument,
            "app must be <app-id> or <app-id>.<pid> (lowercase letters, digits and '-' in the id)",
        ));
    };
    // A socket in a directory someone else can write to may be someone else's: its answers
    // would reach an agent as if the application had given them.
    match private_directory(directory) {
        Ok(()) => {}
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            return Err(unknown(format!("no running application `{app}`")));
        }
        Err(err) => {
            return Err(unknown(format!(
                "cannot use {}: {err}",
                directory.display()
            )));
        }
    }
    let entries = fs::read_dir(directory)
        .map_err(|err| unknown(format!("cannot read {}: {err}", directory.display())))?;
    let mut live = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|err| unknown(err.to_string()))?;
        let name = entry.file_name();
        let Some(name) = name.to_str().and_then(|name| name.strip_suffix(".sock")) else {
            continue;
        };
        let Some((candidate, candidate_pid)) = process_name(name) else {
            continue;
        };
        if candidate != id || pid.is_some_and(|pid| pid != candidate_pid) {
            continue;
        }
        if !entry
            .file_type()
            .map_err(|err| unknown(err.to_string()))?
            .is_socket()
        {
            continue;
        }
        match UnixStream::connect(entry.path()) {
            Ok(stream) => live.push((name.to_owned(), stream)),
            Err(err) if err.kind() == io::ErrorKind::ConnectionRefused => {
                // Only a refused connection proves the socket is stale, not a permissions error.
                let _ = fs::remove_file(entry.path());
            }
            Err(err) if err.kind() == io::ErrorKind::NotFound => {}
            Err(err) => return Err(unknown(format!("cannot connect to `{name}`: {err}"))),
        }
    }
    live.sort_by(|a, b| a.0.cmp(&b.0));
    if live.len() != 1 {
        return Err(unknown(if live.is_empty() {
            format!("no running application `{app}`")
        } else {
            format!("several processes answer for `{app}`; name a process")
        })
        .with_suggestions(
            live.into_iter()
                .map(|(name, _)| Suggestion {
                    name,
                    reason: "running process".to_owned(),
                })
                .collect(),
        ));
    }
    let (_, mut stream) = live.pop().expect("one live process");
    stream
        .set_nonblocking(true)
        .map_err(|err| unknown(err.to_string()))?;
    let line = serde_json::to_string(request)
        .map_err(|err| GpcError::new(ErrorCode::InvalidArgument, err.to_string()))?;
    if line.len() > REQUEST_LIMIT {
        return Err(GpcError::new(
            ErrorCode::InvalidArgument,
            "Drive request exceeds 1 MiB",
        ));
    }
    let stopping = AtomicBool::new(false);
    write_line(
        &mut stream,
        &line,
        Instant::now() + REQUEST_TIMEOUT,
        &stopping,
    )
    .map_err(|err| unknown(format!("cannot send request to `{app}`: {err}")))?;
    read_line(
        &mut stream,
        ANSWER_LIMIT,
        Instant::now() + ANSWER_TIMEOUT,
        &stopping,
    )
    .map_err(|err| unknown(format!("cannot read answer from `{app}`: {err}")))
}

fn unknown(message: impl Into<String>) -> GpcError {
    GpcError::new(ErrorCode::UnknownSurface, message)
}

/// Whether `directory` is this user's alone: a real directory, owned by the effective user,
/// with no access for anyone else.
pub(crate) fn private_directory(directory: &Path) -> io::Result<()> {
    owned_directory(directory)?;
    if fs::symlink_metadata(directory)?.mode() & 0o077 != 0 {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "the directory is accessible to other users",
        ));
    }
    Ok(())
}

/// Whether `directory` is a real directory (not a link to one) owned by the effective user.
pub(crate) fn owned_directory(directory: &Path) -> io::Result<()> {
    let metadata = fs::symlink_metadata(directory)?;
    if !metadata.is_dir() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "not a directory",
        ));
    }
    if metadata.uid() != rustix::process::geteuid().as_raw() {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "the directory belongs to another user",
        ));
    }
    Ok(())
}

fn check_deadline(deadline: Instant, stopping: &AtomicBool) -> io::Result<()> {
    if stopping.load(Ordering::Acquire) {
        return Err(io::Error::new(
            io::ErrorKind::Interrupted,
            "Drive listener stopped",
        ));
    }
    if Instant::now() >= deadline {
        return Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "Drive transport timed out",
        ));
    }
    Ok(())
}

pub(crate) fn read_line(
    stream: &mut UnixStream,
    limit: usize,
    deadline: Instant,
    stopping: &AtomicBool,
) -> io::Result<String> {
    let mut line = Vec::new();
    let mut buffer = [0; 4096];
    loop {
        check_deadline(deadline, stopping)?;
        match stream.read(&mut buffer) {
            Ok(0) => {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "connection ended before a newline",
                ));
            }
            Ok(read) => {
                let newline = buffer[..read].iter().position(|byte| *byte == b'\n');
                let length = newline.unwrap_or(read);
                if length > limit.saturating_sub(line.len()) {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "Drive line exceeds size limit",
                    ));
                }
                line.extend_from_slice(&buffer[..length]);
                if newline.is_some() {
                    return String::from_utf8(line)
                        .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err));
                }
            }
            Err(err) if err.kind() == io::ErrorKind::Interrupted => {}
            Err(err) if err.kind() == io::ErrorKind::WouldBlock => {
                thread::park_timeout(
                    IO_TICK.min(deadline.saturating_duration_since(Instant::now())),
                );
            }
            Err(err) => return Err(err),
        }
    }
}

pub(crate) fn write_line(
    stream: &mut UnixStream,
    line: &str,
    deadline: Instant,
    stopping: &AtomicBool,
) -> io::Result<()> {
    for mut bytes in [line.as_bytes(), b"\n".as_slice()] {
        while !bytes.is_empty() {
            check_deadline(deadline, stopping)?;
            match stream.write(bytes) {
                Ok(0) => {
                    return Err(io::Error::new(
                        io::ErrorKind::WriteZero,
                        "connection stopped accepting data",
                    ));
                }
                Ok(written) => bytes = &bytes[written..],
                Err(err) if err.kind() == io::ErrorKind::Interrupted => {}
                Err(err) if err.kind() == io::ErrorKind::WouldBlock => {
                    thread::park_timeout(
                        IO_TICK.min(deadline.saturating_duration_since(Instant::now())),
                    );
                }
                Err(err) => return Err(err),
            }
        }
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests;
