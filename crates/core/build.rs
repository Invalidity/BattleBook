//! Embeds every class file in `data/classes/` so the app needs no data folder.
//!
//! Writes `bundled_classes.rs` to `OUT_DIR`: a list of `(file name, text)`
//! pairs, sorted by file name. Only `.json` files count; the folder's README
//! is left out.

use std::path::PathBuf;
use std::{env, fs};

fn main() {
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let dir = manifest.join("../../data/classes");
    // A directory makes Cargo rerun this script when any file in it changes,
    // or when a file is added or removed.
    println!("cargo::rerun-if-changed={}", dir.display());

    let mut files: Vec<(String, PathBuf)> = fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("could not read {}: {e}", dir.display()))
        .filter_map(|entry| {
            let path = entry.ok()?.path();
            let is_json = path.extension().is_some_and(|ext| ext == "json");
            let name = path.file_name()?.to_str()?.to_string();
            is_json.then_some((name, path))
        })
        .collect();
    files.sort();

    let mut out = String::from(
        "/// Every `data/classes/*.json` file as `(file name, text)`, by file name.\n\
         pub const BUNDLED_CLASS_FILES: &[(&str, &str)] = &[\n",
    );
    for (name, path) in &files {
        let path = path.to_str().expect("class file path is not UTF-8");
        out.push_str(&format!("    ({name:?}, include_str!({path:?})),\n"));
    }
    out.push_str("];\n");

    let target = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR")).join("bundled_classes.rs");
    fs::write(&target, out).unwrap_or_else(|e| panic!("could not write {}: {e}", target.display()));
}
