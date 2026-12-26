//! Follows every TCP connection in a capture, finds the game connection and
//! keeps its messages. Nothing here sends or changes traffic.

use crate::packet::{self, Segment, TCP_SYN};
use crate::stream::{Chunk, HalfStream};
use crate::tls::{self, Hello};
use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, SocketAddr};

/// Payload starts that mark SmartFoxServer messages (unconfirmed for AQW).
const GAME_MARKERS: [&[u8]; 3] = [b"%xt%", b"{\"t\":\"xt\"", b"<msg t="];

/// Packets with payload a connection needs before it's judged.
pub const JUDGE_AFTER: u64 = 20;
/// Share of readable bytes at or above which a connection counts as text.
pub const TEXT_SHARE: f64 = 0.85;

/// Artix's own domains. Host names on any other domain are dropped as soon
/// as they're read, so the log can't list the sites someone visited.
const ARTIX_DOMAINS: [&str; 4] = ["aq.com", "artix.com", "aqworlds.com", "battleon.com"];

fn on_artix_domain(host: &str) -> bool {
    ARTIX_DOMAINS.iter().any(|domain| {
        host == *domain
            || host
                .strip_suffix(domain)
                .is_some_and(|rest| rest.ends_with('.'))
    })
}

/// AQW game servers reached over WebSocket, as the Ruffle-based Artix Games
/// Launcher does: ws2.aq.com, wse.aq.com, ws8.aq.com and so on.
fn game_websocket_host(host: &str) -> bool {
    host.strip_suffix(".aq.com")
        .is_some_and(|label| label.starts_with("ws") && !label.contains('.'))
}

/// Which way a message went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// From this PC to the server.
    Out,
    /// From the server to this PC.
    In,
}

/// A game message kept for the log, before cleaning.
#[derive(Debug, Clone, PartialEq)]
pub struct Message {
    /// Seconds since the probe started.
    pub at: f64,
    pub direction: Direction,
    pub text: String,
    pub terminated: bool,
}

/// A moment marked with the "Mark event" button.
#[derive(Debug, Clone, PartialEq)]
pub struct Mark {
    pub at: f64,
    pub number: u32,
}

/// Counts for one TCP connection, keyed by the server's side.
#[derive(Debug, Default)]
pub struct Connection {
    pub server_port: u16,
    pub packets: u64,
    pub payload_packets: u64,
    pub bytes: u64,
    pub readable_bytes: u64,
    pub game: bool,
    out: HalfStream,
    inbound: HalfStream,
    /// The server's host name, kept only on an Artix domain.
    host: Option<String>,
    /// The client's first bytes, kept until the TLS server name is read.
    hello: Vec<u8>,
    hello_next_seq: Option<u32>,
    hello_done: bool,
}

impl Connection {
    /// The server's host name, if TLS named one on an Artix domain.
    pub fn host(&self) -> Option<&str> {
        self.host.as_deref()
    }

    fn read_hello(&mut self, seq: u32, payload: &[u8]) {
        // Out-of-order bytes would garble the hello, so give up on a gap.
        if self.hello_next_seq.is_some_and(|next| next != seq) {
            self.finish_hello();
            return;
        }
        self.hello_next_seq = Some(seq.wrapping_add(payload.len() as u32));
        self.hello.extend_from_slice(payload);
        match tls::server_name(&self.hello) {
            Hello::NeedMore if self.hello.len() < tls::HELLO_LIMIT => return,
            Hello::Host(host) if on_artix_domain(&host) => self.host = Some(host),
            _ => {}
        }
        self.finish_hello();
    }

    fn finish_hello(&mut self) {
        self.hello_done = true;
        self.hello = Vec::new();
    }

    pub fn readable_share(&self) -> f64 {
        if self.bytes == 0 {
            0.0
        } else {
            self.readable_bytes as f64 / self.bytes as f64
        }
    }

    pub fn gaps(&self) -> u32 {
        self.out.gaps + self.inbound.gaps
    }
}

/// What the probe has worked out so far.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// No busy connection yet.
    Waiting,
    /// Game messages were found and can be read.
    PlainText { port: u16 },
    /// No readable game messages, but TLS named an AQW WebSocket game
    /// server, so the game traffic is encrypted.
    EncryptedGame { host: String, port: u16 },
    /// A busy connection (not HTTPS) that doesn't read as text.
    LooksEncrypted { port: u16 },
}

impl Verdict {
    pub fn describe(&self) -> String {
        match self {
            Verdict::Waiting => "No game connection seen yet. Join a room or move around in game. If AQW was already on a server when you pressed Start, switch servers once so BattleBook sees the game connection open.".into(),
            Verdict::PlainText { port } => {
                format!("Plain text: game messages are readable (server port {port}).")
            }
            Verdict::EncryptedGame { host, port } => format!(
                "Encrypted: AQW's game connection goes to {host} over TLS (server port {port}), so its messages can't be read. The Ruffle-based Artix Games Launcher connects this way; a run with the Flash-based Artix Game Launcher may differ."
            ),
            Verdict::LooksEncrypted { port } => format!(
                "No readable game messages. The busiest connection (server port {port}) doesn't look like plain text, so it may be encrypted."
            ),
        }
    }
}

/// Everything the probe saw since Start.
#[derive(Debug, Default)]
pub struct Session {
    started: f64,
    local: HashSet<IpAddr>,
    connections: HashMap<(SocketAddr, SocketAddr), Connection>,
    pub messages: Vec<Message>,
    pub marks: Vec<Mark>,
    pub packets: u64,
}

impl Session {
    /// `started` is the wall-clock time in seconds; `local` holds this PC's
    /// own addresses, used to tell which way a packet went.
    pub fn new(started: f64, local: HashSet<IpAddr>) -> Self {
        Self {
            started,
            local,
            ..Default::default()
        }
    }

    /// The wall-clock time in seconds that message times count from.
    pub fn started(&self) -> f64 {
        self.started
    }

    /// Adds a captured frame. `at` is its wall-clock time in seconds.
    pub fn add_frame(&mut self, at: f64, linktype: u32, frame: &[u8]) {
        if let Some(segment) = packet::parse(linktype, frame) {
            self.add_segment(at, &segment);
        }
    }

    /// Adds a TCP segment.
    pub fn add_segment(&mut self, at: f64, s: &Segment<'_>) {
        self.packets += 1;
        let direction = self.direction(s);
        let (client, server) = match direction {
            Direction::Out => (s.src, s.dst),
            Direction::In => (s.dst, s.src),
        };
        let conn = self
            .connections
            .entry((client, server))
            .or_insert_with(|| Connection {
                server_port: server.port(),
                ..Default::default()
            });
        conn.packets += 1;
        if direction == Direction::Out && !conn.hello_done && !s.payload.is_empty() {
            conn.read_hello(s.seq, s.payload);
        }
        let half = match direction {
            Direction::Out => &mut conn.out,
            Direction::In => &mut conn.inbound,
        };
        if s.flags & TCP_SYN != 0 {
            half.syn(s.seq);
        }
        if s.payload.is_empty() {
            return;
        }
        conn.payload_packets += 1;
        conn.bytes += s.payload.len() as u64;
        conn.readable_bytes += s.payload.iter().filter(|&&b| readable(b)).count() as u64;
        if !conn.game && GAME_MARKERS.iter().any(|m| contains(s.payload, m)) {
            conn.game = true;
        }
        let chunks = half.push(s.seq, s.payload);
        if conn.game {
            let at = at - self.started;
            self.messages
                .extend(chunks.into_iter().map(|c| to_message(at, direction, c)));
        }
    }

    /// Records a "Mark event" press at wall-clock time `at`.
    pub fn mark(&mut self, at: f64) -> u32 {
        let number = self.marks.len() as u32 + 1;
        self.marks.push(Mark {
            at: at - self.started,
            number,
        });
        number
    }

    fn direction(&self, s: &Segment<'_>) -> Direction {
        let src_local = self.local.contains(&s.src.ip());
        let dst_local = self.local.contains(&s.dst.ip());
        match (src_local, dst_local) {
            (true, false) => Direction::Out,
            (false, true) => Direction::In,
            // Can't tell from addresses: the client usually has the higher port.
            _ if s.src.port() >= s.dst.port() => Direction::Out,
            _ => Direction::In,
        }
    }

    /// Connections, busiest first.
    pub fn connections(&self) -> Vec<&Connection> {
        let mut list: Vec<&Connection> = self.connections.values().collect();
        list.sort_by_key(|c| std::cmp::Reverse(c.payload_packets));
        list
    }

    pub fn verdict(&self) -> Verdict {
        let list = self.connections();
        if let Some(game) = list.iter().find(|c| c.game) {
            return Verdict::PlainText {
                port: game.server_port,
            };
        }
        if let Some((c, host)) = list
            .iter()
            .find_map(|c| c.host().filter(|h| game_websocket_host(h)).map(|h| (c, h)))
        {
            return Verdict::EncryptedGame {
                host: host.to_string(),
                port: c.server_port,
            };
        }
        // HTTPS is encrypted by design and isn't the game socket.
        match list
            .iter()
            .find(|c| c.server_port != 443 && c.payload_packets >= JUDGE_AFTER)
        {
            Some(c) if c.readable_share() < TEXT_SHARE => Verdict::LooksEncrypted {
                port: c.server_port,
            },
            _ => Verdict::Waiting,
        }
    }
}

fn to_message(at: f64, direction: Direction, chunk: Chunk) -> Message {
    Message {
        at,
        direction,
        text: String::from_utf8_lossy(&chunk.bytes).into_owned(),
        terminated: chunk.terminated,
    }
}

fn readable(b: u8) -> bool {
    matches!(b, 0x20..=0x7e | b'\t' | b'\n' | b'\r' | 0)
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle)
}
