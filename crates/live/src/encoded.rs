//! Large server messages that arrive as one base64 run.
//!
//! In a daily run saved with launcher 2.2.0 (Dec 15), every plain message
//! from the server was about 512 characters or shorter, and 1,952 more came
//! as a single run of base64 letters, 265 to 4,841 characters long. They
//! came right after the commands that get large answers (joining a room,
//! loading a player, `getQuests`) and after skill uses in busy fights,
//! while those answers (`moveToArea`, `initUserDatas`, `getQuests`, big
//! `ct` updates) never showed up as plain text. So the server most likely
//! compresses any message over about 512 bytes and sends it as base64. That
//! is inferred, not confirmed: the log only kept the lengths.
//!
//! In two probe logs from Dec 17, none of the 4,490 hidden runs opened.
//! All but one were one character longer than base64 allows (length mod 4
//! = 1), so a character at one end most likely isn't part of the base64.
//! Which end is still unknown, so [`open`] tries the whole run, then the run
//! without its first character, then without its last.
//!
//! [`unwrap`] tries the usual compressed formats and only accepts a result
//! that reads as a game message, so a real token or key never decodes into
//! anything and stays hidden by the scrubber.

use base64::Engine as _;
use base64::alphabet;
use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};
use flate2::bufread::{DeflateDecoder, GzDecoder, ZlibDecoder};
use std::io::Read;

/// Shortest run treated as encoded, the same floor the scrubber uses for
/// tokens.
const MIN_LEN: usize = 24;

/// Most bytes a message may inflate to, so a crafted message can't fill
/// memory. The largest seen (4,841 base64 characters) is about 3.6 KB
/// compressed.
const MAX_INFLATED: u64 = 4 * 1024 * 1024;

/// Standard base64, with or without the trailing `=`.
const BASE64: GeneralPurpose = GeneralPurpose::new(
    &alphabet::STANDARD,
    GeneralPurposeConfig::new()
        .with_decode_padding_mode(DecodePaddingMode::Indifferent)
        .with_decode_allow_trailing_bits(true),
);

/// Whether `text` is one run of base64 letters, long enough to be encoded
/// data rather than a word.
pub fn looks_encoded(text: &str) -> bool {
    let body = text.trim_end_matches('=');
    text.len() >= MIN_LEN
        && text.len() - body.len() <= 2
        && body
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'/')
}

/// A game message opened from an encoded run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Opened {
    pub text: String,
    /// How it opened, such as `zlib` or `zlib, first character dropped`, so
    /// a log can say which format the game uses.
    pub how: String,
}

/// The game message inside an encoded run: base64 of zlib, gzip or raw
/// deflate data, or base64 of plain text. `None` when `text` isn't one
/// base64 run or what's inside doesn't read as a game message.
pub fn unwrap(text: &str) -> Option<String> {
    open(text).map(|o| o.text)
}

/// Like [`unwrap`], and says how the run opened.
pub fn open(text: &str) -> Option<Opened> {
    bodies(text).into_iter().find_map(|(trim, body)| {
        let bytes = BASE64.decode(body).ok()?;
        let formats = [
            (
                "zlib",
                inflate(ZlibDecoder::new(bytes.as_slice()), ZlibDecoder::into_inner),
            ),
            (
                "gzip",
                inflate(GzDecoder::new(bytes.as_slice()), GzDecoder::into_inner),
            ),
            (
                "raw deflate",
                inflate(
                    DeflateDecoder::new(bytes.as_slice()),
                    DeflateDecoder::into_inner,
                ),
            ),
            ("plain text", Some(bytes)),
        ];
        formats.into_iter().find_map(|(format, bytes)| {
            let text = game_text(bytes?)?;
            let how = match trim {
                Some(trim) => format!("{format}, {trim}"),
                None => format.to_string(),
            };
            Some(Opened { text, how })
        })
    })
}

/// The first two bytes inside an encoded run, as hex (such as `78 9c` for
/// zlib), so a log can show its format without showing its content. When
/// the whole run isn't valid base64, the bytes are given with each end
/// dropped, such as `78 9c (first character dropped)`, since one of them is
/// likely the real start.
pub fn header(text: &str) -> Option<String> {
    let mut heads = Vec::new();
    for (trim, body) in bodies(text) {
        let Ok(bytes) = BASE64.decode(body) else {
            continue;
        };
        let head: Vec<String> = bytes.iter().take(2).map(|b| format!("{b:02x}")).collect();
        let head = head.join(" ");
        match trim {
            Some(trim) => heads.push(format!("{head} ({trim})")),
            None => return Some(head),
        }
    }
    (!heads.is_empty()).then(|| heads.join(", "))
}

/// The parts of `text` that may be the base64: all of it, then without its
/// first character, then without its last. Only parts that look like one
/// base64 run are kept.
fn bodies(text: &str) -> Vec<(Option<&'static str>, &str)> {
    let mut out = vec![(None, text)];
    if text.is_ascii() && text.len() > MIN_LEN {
        out.push((Some("first character dropped"), &text[1..]));
        out.push((Some("last character dropped"), &text[..text.len() - 1]));
    }
    out.retain(|(_, body)| looks_encoded(body));
    out
}

/// Inflates with `decoder`. Input left over after the compressed stream
/// ends is refused: a real message is the stream and nothing more, while
/// a key that happens to start like one has bytes after it.
fn inflate<'a, D: Read>(mut decoder: D, input: fn(D) -> &'a [u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    (&mut decoder)
        .take(MAX_INFLATED + 1)
        .read_to_end(&mut out)
        .ok()?;
    let whole = input(decoder).is_empty();
    (whole && out.len() as u64 <= MAX_INFLATED && !out.is_empty()).then_some(out)
}

/// `bytes` as text, if it starts like a SmartFoxServer message.
fn game_text(bytes: Vec<u8>) -> Option<String> {
    let text = String::from_utf8(bytes).ok()?;
    let text = text.trim_end_matches('\0');
    let start = text.trim_start();
    let game = start.starts_with("%xt%")
        || start.starts_with("<msg")
        || (start.starts_with('{') && serde_json::from_str::<serde_json::Value>(start).is_ok());
    game.then(|| text.to_string())
}
