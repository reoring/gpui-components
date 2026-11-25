//! Toolkit-free theme documentation and byte-for-byte copying.

use gc_contract::{ErrorCode, GpcError, ThemeDoc, ThemeListData, ThemeSummary, ThemeWriteData};
use gc_themes::{THEMES, Theme};
use std::{
    fs::{self, OpenOptions},
    io::Write as _,
    path::Path,
};

pub(crate) fn docs() -> Result<Vec<ThemeDoc>, GpcError> {
    let docs = gc_themes::docs();
    // The viewer may omit broken files; a command must never silently hide one.
    if docs.len() != THEMES.len() {
        for theme in THEMES {
            theme.doc()?;
        }
    }
    Ok(docs)
}

pub(crate) fn list() -> Result<ThemeListData, GpcError> {
    Ok(ThemeListData {
        themes: docs()?
            .into_iter()
            .map(|doc| ThemeSummary {
                id: doc.id,
                title: doc.title,
                summary: doc.summary,
                default: doc.default,
            })
            .collect(),
    })
}

pub(crate) fn lookup(id: &str) -> Result<&'static Theme, GpcError> {
    THEMES.iter().find(|theme| theme.id == id).ok_or_else(|| {
        GpcError::new(ErrorCode::UnknownTheme, format!("Unknown theme: {id}")).with_suggestions(
            gc_catalog::nearest_names(id, THEMES.iter().map(|theme| theme.id)),
        )
    })
}

pub(crate) fn write(
    theme: &Theme,
    directory: &Path,
    force: bool,
) -> Result<ThemeWriteData, GpcError> {
    theme.doc()?;
    let failure = |error: std::io::Error| {
        GpcError::new(
            ErrorCode::WriteFailed,
            format!(
                "Cannot write theme {} in {}: {error}",
                theme.id,
                directory.display()
            ),
        )
    };
    fs::create_dir_all(directory).map_err(failure)?;
    let path = directory
        .canonicalize()
        .map_err(failure)?
        .join(format!("{}.json", theme.id));
    let path_text = path
        .to_str()
        .ok_or_else(|| GpcError::new(ErrorCode::WriteFailed, "Theme output path is not UTF-8"))?;
    // As with templates, create_new is the refusal: no exists/open race.
    let mut file = OpenOptions::new()
        .write(true)
        .create(force)
        .truncate(force)
        .create_new(!force)
        .open(&path)
        .map_err(|error| {
            if !force && error.kind() == std::io::ErrorKind::AlreadyExists {
                GpcError::new(
                    ErrorCode::FileExists,
                    format!(
                        "File already exists: {} (use --force to overwrite)",
                        path.display()
                    ),
                )
            } else {
                failure(error)
            }
        })?;
    file.write_all(theme.source.as_bytes()).map_err(failure)?;
    Ok(ThemeWriteData {
        id: theme.id.into(),
        path: path_text.into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_preserves_registry_display_order_and_source() {
        let expected = gc_themes::docs();
        let actual = list().unwrap();
        assert_eq!(
            actual
                .themes
                .iter()
                .map(|theme| &theme.id)
                .collect::<Vec<_>>(),
            expected.iter().map(|theme| &theme.id).collect::<Vec<_>>()
        );
        for doc in docs().unwrap() {
            assert_eq!(doc.source, lookup(&doc.id).unwrap().source);
        }
        let error = lookup("neutrl").err().unwrap();
        assert_eq!(error.code, ErrorCode::UnknownTheme);
        assert!(
            error
                .suggestions
                .iter()
                .any(|suggestion| suggestion.name == "neutral")
        );
    }

    #[test]
    fn copying_preserves_bytes_refuses_overwrite_and_force_truncates() {
        let directory = std::env::temp_dir().join(format!("gpc-theme-copy-{}", std::process::id()));
        fs::create_dir(&directory).unwrap();
        let theme = lookup("neutral").unwrap();
        let written = write(theme, &directory, false).unwrap();
        assert_eq!(fs::read(&written.path).unwrap(), theme.source.as_bytes());
        fs::write(&written.path, "user-owned content").unwrap();
        assert_eq!(
            write(theme, &directory, false).unwrap_err().code,
            ErrorCode::FileExists
        );
        assert_eq!(
            fs::read_to_string(&written.path).unwrap(),
            "user-owned content"
        );
        write(theme, &directory, true).unwrap();
        assert_eq!(fs::read(&written.path).unwrap(), theme.source.as_bytes());
        fs::remove_dir_all(directory).unwrap();
    }
}
