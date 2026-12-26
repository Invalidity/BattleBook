//! The live crate may only read. This checks its source for the pcap
//! functions that send or inject packets, so they can't be added by
//! accident.

use std::path::Path;

fn sources(dir: &Path, out: &mut Vec<(String, String)>) {
    for entry in std::fs::read_dir(dir).expect("src is readable") {
        let path = entry.expect("dir entry").path();
        if path.is_dir() {
            sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            let text = std::fs::read_to_string(&path).expect("source is UTF-8");
            out.push((path.display().to_string(), text));
        }
    }
}

#[test]
fn no_sending_functions() {
    // Spelled in parts so this file doesn't match itself.
    let banned = [
        ["pcap", "_sendpacket"].concat(),
        ["pcap", "_inject"].concat(),
        ["pcap", "_sendqueue"].concat(),
        ["Win", "Divert"].concat(),
        ["Write", "ProcessMemory"].concat(),
        ["Create", "RemoteThread"].concat(),
        ["Send", "Input"].concat(),
    ];
    let mut files = Vec::new();
    sources(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut files,
    );
    assert!(files.len() >= 7, "expected the probe's source files");
    for (path, text) in files {
        for word in &banned {
            assert!(!text.contains(word.as_str()), "{path} mentions {word}");
        }
    }
}

#[test]
fn adapters_open_without_promiscuous_mode() {
    let capture = include_str!("../src/capture.rs");
    assert!(
        capture.contains("SNAPLEN, 0, TIMEOUT_MS"),
        "open_live must pass promisc = 0"
    );
}
