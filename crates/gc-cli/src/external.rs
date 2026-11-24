use gc_contract::{
    API_VERSION, CommandManifest, Envelope, ErrorCode, GpcError, KIT_VERSION, RenderListData,
    ResponseType, ShowcaseMeta,
};
use serde::de::DeserializeOwned;
use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    process::Command,
};

pub(crate) fn directory() -> Result<PathBuf, GpcError> {
    let executable = std::env::current_exe().map_err(|error| failure("gpc", error))?;
    executable
        .parent()
        .map(Path::to_owned)
        .ok_or_else(|| failure("gpc", "Executable has no parent directory"))
}

fn executable(path: &Path) -> bool {
    let Ok(metadata) = path.metadata() else {
        return false;
    };
    if !metadata.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        metadata.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

pub(crate) fn sibling(directory: &Path, name: &str) -> Option<PathBuf> {
    if name.is_empty()
        || !name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
    {
        return None;
    }
    let path = directory.join(format!("gpc-{name}"));
    executable(&path).then_some(path)
}

pub(crate) fn siblings(directory: &Path) -> Result<Vec<(String, PathBuf)>, GpcError> {
    let entries = std::fs::read_dir(directory)
        .map_err(|error| failure(&directory.display().to_string(), error))?;
    let mut siblings = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|error| failure(&directory.display().to_string(), error))?;
        if let Some(name) = entry
            .file_name()
            .to_str()
            .and_then(|name| name.strip_prefix("gpc-"))
        {
            if let Some(path) = sibling(directory, name) {
                siblings.push((name.to_owned(), path));
            }
        }
    }
    siblings.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(siblings)
}

pub(crate) fn dispatch(path: &Path, args: &[OsString]) -> Result<i32, GpcError> {
    let status = Command::new(path)
        .args(args)
        .status()
        .map_err(|error| failure(&path.display().to_string(), error))?;
    if let Some(code) = status.code() {
        return Ok(code);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(signal) = status.signal() {
            return Ok(128 + signal);
        }
    }
    Err(failure(
        &path.display().to_string(),
        "Terminated without an exit code",
    ))
}

fn answer<T: DeserializeOwned>(path: &Path, args: &[&str]) -> Result<T, GpcError> {
    let output = Command::new(path)
        .args(args)
        .output()
        .map_err(|error| failure(&path.display().to_string(), error))?;
    if !output.status.success() {
        return Err(failure(
            &path.display().to_string(),
            format!(
                "{}: {}",
                output.status,
                String::from_utf8_lossy(&output.stderr).trim()
            ),
        ));
    }
    serde_json::from_slice(&output.stdout).map_err(|error| {
        failure(
            &path.display().to_string(),
            format!("Invalid JSON response: {error}"),
        )
    })
}

pub(crate) fn describe(name: &str, path: &Path) -> Result<CommandManifest, GpcError> {
    let manifest: CommandManifest = answer(path, &["describe"])?;
    if manifest.name != name || !manifest.external {
        return Err(failure(
            &path.display().to_string(),
            "describe must name the sibling command and set external: true",
        ));
    }
    Ok(manifest)
}

pub(crate) fn showcases(directory: &Path) -> Result<Vec<ShowcaseMeta>, GpcError> {
    let Some(path) = sibling(directory, "render") else {
        return Ok(Vec::new());
    };
    let envelope: Envelope<RenderListData> = answer(&path, &["--list", "--json"])?;
    if envelope.api_version != API_VERSION
        || envelope.kind != ResponseType::RenderList
        || envelope.meta.answered_by.kit != KIT_VERSION
    {
        return Err(failure(
            &path.display().to_string(),
            "Expected a compatible render.list envelope",
        ));
    }
    Ok(envelope.data.showcases)
}

fn failure(name: &str, message: impl std::fmt::Display) -> GpcError {
    GpcError::new(
        ErrorCode::ExternalCommand,
        format!("External command {name}: {message}"),
    )
}
