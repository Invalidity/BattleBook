//! Writes a recording's text logs. Only cleaned game messages, marks and
//! connection counts go in; no packets, addresses or raw bytes.

use crate::clean::Cleaned;
use crate::fight::{FightConfig, Parser};
use crate::session::{Direction, Message, Session};
use std::collections::BTreeMap;
use std::fmt::Write as _;

/// Examples kept per unread command.
const UNREAD_EXAMPLES: usize = 3;

/// Builds the log text. `saved_at` is a human-readable time for the header.
pub fn render(session: &Session, cleaned: &Cleaned, saved_at: &str) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "BattleBook session log");
    let _ = writeln!(out, "Saved: {saved_at}");
    let _ = writeln!(out, "Result: {}", session.verdict().describe());
    let _ = writeln!(
        out,
        "Read-only: BattleBook never sent, changed or blocked any traffic."
    );
    let _ = writeln!(
        out,
        "Login, system and chat messages were removed and names were swapped for player1, player2 and so on. Read the file before you share it."
    );
    let _ = writeln!(out);

    let _ = writeln!(out, "Cleaning");
    let _ = writeln!(out, "  Game messages kept: {}", cleaned.messages.len());
    if cleaned.dropped.is_empty() {
        let _ = writeln!(out, "  Messages removed: none");
    }
    for (reason, count) in &cleaned.dropped {
        let _ = writeln!(out, "  Messages removed ({reason}): {count}");
    }
    let _ = writeln!(out, "  Names swapped: {}", cleaned.names);
    let _ = writeln!(out, "  Compressed messages opened: {}", cleaned.decoded);
    for (how, count) in &cleaned.decoded_how {
        let _ = writeln!(out, "    {how}: {count}");
    }
    let _ = writeln!(out);

    let _ = writeln!(
        out,
        "Connections (busiest first, top 8; host names shown for Artix sites only)"
    );
    for c in session.connections().into_iter().take(8) {
        let _ = writeln!(
            out,
            "  server port {:>5}  {:>6} packets  {:>3}% readable  {}{}{}",
            c.server_port,
            c.packets,
            (c.readable_share() * 100.0).round() as u32,
            if c.game { "game" } else { "-" },
            c.host().map(|h| format!("  {h}")).unwrap_or_default(),
            if c.gaps() > 0 {
                format!("  ({} gaps)", c.gaps())
            } else {
                String::new()
            },
        );
    }
    let _ = writeln!(out);

    let _ = writeln!(out, "Marks");
    if session.marks.is_empty() {
        let _ = writeln!(out, "  none");
    }
    for m in &session.marks {
        let _ = writeln!(out, "  {:>9.3}s  mark {}", m.at, m.number);
    }
    let _ = writeln!(out);

    let _ = writeln!(
        out,
        "Messages (seconds since Start; out = to the server, in = from it)"
    );
    let mut marks = session.marks.iter().peekable();
    for m in &cleaned.messages {
        while let Some(mark) = marks.next_if(|mark| mark.at <= m.at) {
            let _ = writeln!(out, "{:>9.3}s  ---- mark {} ----", mark.at, mark.number);
        }
        let direction = match m.direction {
            Direction::Out => "out",
            Direction::In => "in ",
        };
        let cut = if m.terminated {
            ""
        } else {
            "  [no message end]"
        };
        let _ = writeln!(out, "{:>9.3}s  {direction}  {}{cut}", m.at, m.text);
    }
    for mark in marks {
        let _ = writeln!(out, "{:>9.3}s  ---- mark {} ----", mark.at, mark.number);
    }
    out
}

/// Lists the commands the fight parser doesn't read, with how often each
/// came and the first few examples. It reads `cleaned`, so the examples are
/// scrubbed the same way as the main log, with the same swapped names.
pub fn render_unread(cleaned: &Cleaned, saved_at: &str) -> String {
    let mut parser = Parser::new(FightConfig::default());
    let mut examples: BTreeMap<String, Vec<&Message>> = BTreeMap::new();
    for m in &cleaned.messages {
        parser.feed(m.at, m.direction, &m.text);
        if let Some(cmd) = parser.last_unread() {
            let list = examples.entry(cmd.to_string()).or_default();
            if list.len() < UNREAD_EXAMPLES {
                list.push(m);
            }
        }
    }
    let counts = &parser.state().unread;

    let mut out = String::new();
    let _ = writeln!(out, "BattleBook unread commands");
    let _ = writeln!(out, "Saved: {saved_at}");
    let _ = writeln!(
        out,
        "Commands the fight parser doesn't read yet, from the session log saved with this file. Read the file before you share it."
    );
    let _ = writeln!(out);
    if counts.is_empty() {
        let _ = writeln!(out, "None.");
        return out;
    }
    let mut by_count: Vec<(&String, &u32)> = counts.iter().collect();
    by_count.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
    for (cmd, count) in &by_count {
        let _ = writeln!(out, "  {cmd}: {count}");
    }
    for (cmd, _) in by_count {
        let _ = writeln!(out);
        let _ = writeln!(out, "{cmd}");
        for m in examples.get(cmd).into_iter().flatten() {
            let direction = match m.direction {
                Direction::Out => "out",
                Direction::In => "in ",
            };
            let _ = writeln!(out, "{:>9.3}s  {direction}  {}", m.at, m.text);
        }
    }
    out
}
