//! Generates the registries from the directory contents, so adding a theme or a font is adding a
//! file: `themes/<id>.json` becomes an entry of `THEMES`, `fonts/*.ttf` an entry of `FONT_FILES`.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

fn files(dir: &Path, extension: &str) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", dir.display()))
        .map(|entry| entry.expect("directory entry").path())
        .filter(|path| path.extension().is_some_and(|found| found == extension))
        .collect();
    files.sort();
    files
}

fn main() {
    let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let out = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));

    let mut themes = String::from("pub static THEMES: &[Theme] = &[\n");
    for path in files(&root.join("themes"), "json") {
        let id = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .expect("UTF-8 file name");
        writeln!(
            themes,
            "    Theme {{ id: {id:?}, source: include_str!({path:?}) }},"
        )
        .unwrap();
    }
    themes.push_str("];\n");
    std::fs::write(out.join("themes.rs"), themes).expect("write themes.rs");

    let mut fonts = String::from("pub static FONT_FILES: &[&[u8]] = &[\n");
    for path in files(&root.join("fonts"), "ttf") {
        writeln!(fonts, "    include_bytes!({path:?}),").unwrap();
    }
    fonts.push_str("];\n");
    std::fs::write(out.join("fonts.rs"), fonts).expect("write fonts.rs");

    println!("cargo:rerun-if-changed=themes");
    println!("cargo:rerun-if-changed=fonts");
}
