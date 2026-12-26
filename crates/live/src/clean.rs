//! Cleans game messages before anything is written to disk: drops login,
//! system and chat messages, hides account details, tokens and addresses,
//! and swaps player names for player1, player2 and so on.
//!
//! Game data stays, so a log can be mapped: item, character and entity IDs,
//! guild names and file names are not secrets anyone can use against a
//! player.
//!
//! The message formats are unconfirmed for AQW, so the rules are broad. The
//! saved file still needs a read before it's shared.

use crate::encoded;
use crate::session::Message;
use serde_json::Value;
use std::collections::BTreeMap;

/// Words that drop a whole message, matched without case. Each pairs with
/// the reason counted in the log.
const DROP: [(&str, &str); 13] = [
    ("login", "login"),
    ("logout", "login"),
    ("password", "login"),
    ("token", "login"),
    ("session", "login"),
    ("<msg t=", "system"),
    ("cross-domain-policy", "system"),
    ("chatm", "chat"),
    ("whisper", "chat"),
    ("%xt%message%", "chat"),
    ("%xt%zm%message%", "chat"),
    ("\"cmd\":\"chat", "chat"),
    ("email", "account"),
];

/// JSON keys whose values are hidden: any key containing one of these...
const HIDDEN_KEY_PARTS: [&str; 4] = ["email", "password", "token", "session"];
/// ...or exactly one of these (matched without case).
const HIDDEN_KEYS: [&str; 5] = ["ip", "pass", "pwd", "acct", "acctid"];

/// JSON keys that hold a player name. Their values are learned as names
/// (unconfirmed key names for AQW).
const NAME_KEYS: [&str; 4] = ["unm", "uoname", "username", "strusername"];

/// `%xt%` commands that carry a player name, with the name's field when the
/// message is split on `%` (unconfirmed beyond the Dec 15 capture).
const XT_NAME_FIELDS: [(&str, usize); 2] = [("uotls", 4), ("exitarea", 5)];

/// JSON keys holding game file and link names, kept whole. Long item file
/// names such as "items/pets/AkumiDrone2018Quest" otherwise read as tokens.
const FILE_KEYS: [&str; 3] = ["sfile", "slink", "strhairfilename"];

/// The cleaned messages and what was taken out.
#[derive(Debug, Default)]
pub struct Cleaned {
    pub messages: Vec<Message>,
    pub dropped: BTreeMap<&'static str, u32>,
    /// How many different names were swapped.
    pub names: usize,
    /// How many messages came base64-encoded (most likely compressed) and
    /// were opened before cleaning. See [`crate::encoded`].
    pub decoded: u32,
    /// How many opened each way, such as `zlib, first character dropped`.
    pub decoded_how: BTreeMap<String, u32>,
}

/// Cleans `messages`. `names` are names typed by the user (their own
/// character and party); names found in name fields are added to them.
pub fn clean(messages: &[Message], names: &[String]) -> Cleaned {
    // Large messages arrive compressed as one base64 run. Open them first so
    // they're cleaned like any other message, names learned from them too.
    let mut decoded = 0;
    let mut decoded_how: BTreeMap<String, u32> = BTreeMap::new();
    let messages: Vec<Message> = messages
        .iter()
        .map(|m| match encoded::open(&m.text) {
            Some(opened) => {
                decoded += 1;
                *decoded_how.entry(opened.how).or_default() += 1;
                Message {
                    text: opened.text,
                    ..m.clone()
                }
            }
            None => m.clone(),
        })
        .collect();
    let messages = messages.as_slice();
    let mut swaps = NameSwaps::default();
    for name in names {
        swaps.learn(name);
    }
    // Learn names from every message first, including ones about to be
    // dropped, so a name is swapped wherever else it turns up.
    for m in messages {
        if let Ok(json) = serde_json::from_str::<Value>(&m.text) {
            learn_names(&json, &mut swaps);
        } else {
            learn_xt_name(&m.text, &mut swaps);
        }
    }
    let mut kept = Vec::new();
    let mut dropped: BTreeMap<&'static str, u32> = BTreeMap::new();
    for m in messages {
        let json = serde_json::from_str::<Value>(&m.text).ok();
        if let Some(reason) = drop_reason(&m.text, json.as_ref()) {
            *dropped.entry(reason).or_default() += 1;
            continue;
        }
        // JSON gets tokens hidden value by value, so file names can be kept.
        let text = if let Some(mut json) = json {
            hide_json(&mut json, &mut swaps);
            json.to_string()
        } else if is_token(&m.text) {
            describe_hidden(&m.text)
        } else {
            hide_tokens(&m.text)
        };
        kept.push(Message { text, ..m.clone() });
    }
    for m in &mut kept {
        m.text = hide_emails(&hide_ips(&swaps.apply(&m.text)));
    }
    Cleaned {
        names: swaps.order.len(),
        messages: kept,
        dropped,
        decoded,
        decoded_how,
    }
}

/// Why a message is dropped whole, if it is.
///
/// For JSON only the values are searched, not the keys: a player load
/// carries its gear next to keys such as `strEmail`, and keys like that
/// already get their values hidden by [`hide_json`]. A login reply is still
/// dropped by its `cmd`.
fn drop_reason(text: &str, json: Option<&Value>) -> Option<&'static str> {
    let haystack = match json {
        Some(json) => {
            let mut values = String::new();
            collect_strings(json, &mut values);
            values
        }
        None => text.to_lowercase(),
    };
    let chat_cmd = json
        .and_then(|j| find_cmd(j))
        .is_some_and(|cmd| cmd.to_lowercase().starts_with("chat"));
    if chat_cmd {
        return Some("chat");
    }
    DROP.iter()
        .find(|(word, _)| haystack.contains(word))
        .map(|(_, reason)| *reason)
}

/// Every string value in `value`, lowercased, one per line.
fn collect_strings(value: &Value, out: &mut String) {
    match value {
        Value::String(s) => {
            out.push_str(&s.to_lowercase());
            out.push('\n');
        }
        Value::Object(map) => map.values().for_each(|v| collect_strings(v, out)),
        Value::Array(items) => items.iter().for_each(|v| collect_strings(v, out)),
        _ => {}
    }
}

/// The first `cmd` value found in a message.
fn find_cmd(value: &Value) -> Option<&str> {
    match value {
        Value::Object(map) => map
            .get("cmd")
            .and_then(Value::as_str)
            .or_else(|| map.values().find_map(find_cmd)),
        Value::Array(items) => items.iter().find_map(find_cmd),
        _ => None,
    }
}

fn learn_names(value: &Value, swaps: &mut NameSwaps) {
    match value {
        Value::Object(map) => {
            for (key, v) in map {
                if let Value::String(name) = v
                    && NAME_KEYS.contains(&key.to_lowercase().as_str())
                {
                    swaps.learn(name);
                }
                // Combat updates (`ct`, `cb`) key each player's HP and MP by
                // name under `p`, and players who were already in the room
                // or never seen joining turn up nowhere else.
                if key == "p"
                    && map.contains_key("cmd")
                    && let Value::Object(players) = v
                    && players.values().all(Value::is_object)
                {
                    for name in players.keys() {
                        swaps.learn(name);
                    }
                }
                // A monster's `targets` in a combat update are player names.
                if key == "targets"
                    && let Value::Array(targets) = v
                {
                    for name in targets.iter().filter_map(Value::as_str) {
                        swaps.learn(name);
                    }
                }
                // The "who" list names players in sName, a key that also
                // holds quest and item names elsewhere.
                if key == "users"
                    && let Value::Object(users) = v
                {
                    for name in users.values().filter_map(|u| u.get("sName")?.as_str()) {
                        swaps.learn(name);
                    }
                }
                learn_names(v, swaps);
            }
        }
        Value::Array(items) => items.iter().for_each(|v| learn_names(v, swaps)),
        _ => {}
    }
}

fn learn_xt_name(text: &str, swaps: &mut NameSwaps) {
    let fields: Vec<&str> = text.split('%').collect();
    if fields.get(1) != Some(&"xt") {
        return;
    }
    let command = fields.get(2).map(|c| c.to_lowercase());
    for (name, at) in XT_NAME_FIELDS {
        if command.as_deref() == Some(name)
            && let Some(player) = fields.get(at)
        {
            swaps.learn(player);
        }
    }
}

fn hide_json(value: &mut Value, swaps: &mut NameSwaps) {
    match value {
        Value::Object(map) => {
            for (key, v) in map.iter_mut() {
                let key = key.to_lowercase();
                if NAME_KEYS.iter().any(|k| key == *k) {
                    if let Value::String(name) = v {
                        swaps.learn(name);
                    }
                } else if (HIDDEN_KEY_PARTS.iter().any(|k| key.contains(k))
                    || HIDDEN_KEYS.contains(&key.as_str()))
                    && !v.is_object()
                    && !v.is_array()
                {
                    *v = Value::String("[hidden]".into());
                    continue;
                } else if FILE_KEYS.contains(&key.as_str()) && v.is_string() {
                    continue;
                }
                hide_json(v, swaps);
            }
        }
        Value::Array(items) => items.iter_mut().for_each(|v| hide_json(v, swaps)),
        Value::String(text) => *text = hide_tokens(text),
        _ => {}
    }
}

/// Names to replace, in the order they were learned.
#[derive(Debug, Default)]
struct NameSwaps {
    order: Vec<String>,
}

impl NameSwaps {
    fn learn(&mut self, name: &str) {
        let name = name.trim();
        // Very short names would replace parts of ordinary words.
        if name.chars().count() < 3 || self.order.iter().any(|n| n.eq_ignore_ascii_case(name)) {
            return;
        }
        self.order.push(name.to_string());
    }

    fn apply(&self, text: &str) -> String {
        // Longest first, so "Ally" doesn't break up "Test-Ally".
        let mut by_length: Vec<(usize, &String)> = self.order.iter().enumerate().collect();
        by_length.sort_by_key(|(_, n)| std::cmp::Reverse(n.len()));
        let mut out = text.to_string();
        for (i, name) in by_length {
            out = replace_ignore_case(&out, name, &format!("player{}", i + 1));
        }
        out
    }
}

fn replace_ignore_case(text: &str, from: &str, to: &str) -> String {
    let lower_text = text.to_lowercase();
    let lower_from = from.to_lowercase();
    // Lowercasing can change byte lengths outside ASCII; fall back to exact.
    if lower_text.len() != text.len() || lower_from.len() != from.len() {
        return text.replace(from, to);
    }
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    for (start, _) in lower_text.match_indices(&lower_from) {
        out.push_str(&text[last..start]);
        out.push_str(to);
        last = start + from.len();
    }
    out.push_str(&text[last..]);
    out
}

/// Replaces dotted IPv4 addresses with `[ip hidden]`.
fn hide_ips(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < bytes.len() {
        let starts_word = i == 0 || !(bytes[i - 1].is_ascii_digit() || bytes[i - 1] == b'.');
        if starts_word && bytes[i].is_ascii_digit() {
            let end = text[i..]
                .find(|c: char| !(c.is_ascii_digit() || c == '.'))
                .map_or(text.len(), |n| i + n);
            let candidate = text[i..end].trim_end_matches('.');
            if candidate.parse::<std::net::Ipv4Addr>().is_ok() {
                out.push_str("[ip hidden]");
                i += candidate.len();
                continue;
            }
            out.push_str(&text[i..end]);
            i = end;
            continue;
        }
        let ch = text[i..].chars().next().unwrap_or_default();
        out.push(ch);
        i += ch.len_utf8().max(1);
    }
    out
}

/// Replaces email addresses (`name@host.tld`) with `[email hidden]`,
/// wherever they turn up.
fn hide_emails(text: &str) -> String {
    let is_part = |c: char| c.is_ascii_alphanumeric() || "._%+-@".contains(c);
    let mut out = String::with_capacity(text.len());
    let mut run = String::new();
    let flush = |run: &mut String, out: &mut String| {
        out.push_str(if is_email(run) {
            "[email hidden]"
        } else {
            run.as_str()
        });
        run.clear();
    };
    for c in text.chars() {
        if is_part(c) {
            run.push(c);
        } else {
            flush(&mut run, &mut out);
            out.push(c);
        }
    }
    flush(&mut run, &mut out);
    out
}

fn is_email(run: &str) -> bool {
    let Some((local, host)) = run.split_once('@') else {
        return false;
    };
    let host = host.trim_end_matches('.');
    let Some((_, tld)) = host.rsplit_once('.') else {
        return false;
    };
    !local.is_empty()
        && !host.contains('@')
        && !host.starts_with('.')
        && tld.len() >= 2
        && tld.chars().all(|c| c.is_ascii_alphabetic())
}

fn is_token_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || "+/=_-".contains(c)
}

/// A run of letters and digits (24 or more, with both) that looks like a
/// token or key.
fn is_token(run: &str) -> bool {
    run.len() >= 24
        && run.chars().all(is_token_char)
        && run.chars().any(|c| c.is_ascii_digit())
        && run.chars().any(|c| c.is_ascii_alphabetic())
}

/// Shortest hidden run whose ends are shown. Every hidden run in the Dec 17
/// logs was 257 characters or longer.
const FINGERPRINT_MIN: usize = 256;

/// Characters shown from each end of a long hidden run.
const FINGERPRINT_CHARS: usize = 6;

/// Stands in for a message that is one token-like run, giving its length
/// and the kinds of characters in it, so a reader can tell encoded game
/// data from a key without seeing either. When the run is base64 that
/// didn't open as a game message, its first two bytes are shown too, which
/// name a format (`78 9c` is zlib) but give away nothing of a key.
///
/// Runs of [`FINGERPRINT_MIN`] characters or more also show their first and
/// last few characters, so a log shows what sits at each end of a run that
/// doesn't open. Keys and session tokens are far shorter.
fn describe_hidden(text: &str) -> String {
    let kinds = [
        ("A-Z", text.chars().any(|c| c.is_ascii_uppercase())),
        ("a-z", text.chars().any(|c| c.is_ascii_lowercase())),
        ("0-9", text.chars().any(|c| c.is_ascii_digit())),
    ];
    let mut set: Vec<String> = kinds
        .iter()
        .filter(|(_, present)| *present)
        .map(|(name, _)| name.to_string())
        .collect();
    set.extend(
        "+/=_-"
            .chars()
            .filter(|c| text.contains(*c))
            .map(String::from),
    );
    let header = encoded::header(text)
        .map(|h| format!("; starts {h} as base64"))
        .unwrap_or_default();
    let ends = if text.len() >= FINGERPRINT_MIN && text.is_ascii() {
        let end = FINGERPRINT_CHARS;
        format!(
            "; begins {}, ends {}",
            &text[..end],
            &text[text.len() - end..]
        )
    } else {
        String::new()
    };
    format!(
        "[hidden message: {} chars of {}{header}{ends}]",
        text.len(),
        set.join(" ")
    )
}

/// Replaces token-like runs inside a message with `[hidden]`.
fn hide_tokens(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut run = String::new();
    let flush = |run: &mut String, out: &mut String| {
        out.push_str(if is_token(run) {
            "[hidden]"
        } else {
            run.as_str()
        });
        run.clear();
    };
    for c in text.chars() {
        if is_token_char(c) {
            run.push(c);
        } else {
            flush(&mut run, &mut out);
            out.push(c);
        }
    }
    flush(&mut run, &mut out);
    out
}
