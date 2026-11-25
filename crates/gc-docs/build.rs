//! Registers every `docs/guide/NN-<id>.md` of the repository as an entry of `DOCS`, in file-name
//! order, so adding a guide page is adding a file.

use std::fmt::Write as _;
use std::path::PathBuf;

fn main() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let guide = manifest.join("../../docs/guide");
    let mut pages: Vec<PathBuf> = std::fs::read_dir(&guide)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", guide.display()))
        .map(|entry| entry.expect("directory entry").path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "md"))
        .collect();
    pages.sort();

    let mut source = String::from("pub static DOCS: &[Doc] = &[\n");
    for path in pages {
        let stem = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .expect("UTF-8 file name");
        let id = stem
            .split_once('-')
            .filter(|(order, id)| order.bytes().all(|byte| byte.is_ascii_digit()) && !id.is_empty())
            .map(|(_, id)| id)
            .unwrap_or_else(|| panic!("{stem}.md: guide pages are named NN-<id>.md"));
        let path = path.canonicalize().expect("canonical path");
        writeln!(
            source,
            "    Doc {{ id: {id:?}, source: include_str!({path:?}) }},"
        )
        .unwrap();
    }
    source.push_str("];\n");

    let out = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    std::fs::write(out.join("docs.rs"), source).expect("write docs.rs");
    println!("cargo:rerun-if-changed={}", guide.display());
}
