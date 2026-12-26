//! Puts one direction of a TCP connection back in order and splits it into
//! messages at null bytes (the SmartFoxServer message end, unconfirmed for
//! AQW).

/// Bytes kept while waiting for a message end. Past this, the buffer is
/// handed out as one unterminated chunk.
pub const MAX_PENDING: usize = 64 * 1024;

/// A message or chunk taken from the stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chunk {
    pub bytes: Vec<u8>,
    /// False when the chunk was cut at `MAX_PENDING` with no null byte.
    pub terminated: bool,
}

/// One direction of a TCP connection.
#[derive(Debug, Default)]
pub struct HalfStream {
    next_seq: Option<u32>,
    pending: Vec<u8>,
    /// Segments that arrived ahead of a missing one. The bytes in between are
    /// lost to this probe, and the message they were part of is dropped.
    pub gaps: u32,
}

impl HalfStream {
    /// Notes a SYN, which takes up one sequence number.
    pub fn syn(&mut self, seq: u32) {
        self.next_seq = Some(seq.wrapping_add(1));
    }

    /// Adds a segment's payload and returns any complete messages.
    pub fn push(&mut self, seq: u32, payload: &[u8]) -> Vec<Chunk> {
        if payload.is_empty() {
            return Vec::new();
        }
        let expected = *self.next_seq.get_or_insert(seq);
        let offset = seq.wrapping_sub(expected) as i32;
        let fresh = if offset < 0 {
            // A retransmit or an overlap: keep only the bytes we haven't had.
            let skip = offset.unsigned_abs() as usize;
            if skip >= payload.len() {
                return Vec::new();
            }
            &payload[skip..]
        } else {
            if offset > 0 {
                self.gaps += 1;
                self.pending.clear();
            }
            payload
        };
        self.next_seq = Some(seq.wrapping_add(payload.len() as u32));
        self.pending.extend_from_slice(fresh);
        self.split()
    }

    fn split(&mut self) -> Vec<Chunk> {
        let mut out = Vec::new();
        while let Some(end) = self.pending.iter().position(|&b| b == 0) {
            let rest = self.pending.split_off(end + 1);
            let mut message = std::mem::replace(&mut self.pending, rest);
            message.pop();
            if !message.is_empty() {
                out.push(Chunk {
                    bytes: message,
                    terminated: true,
                });
            }
        }
        if self.pending.len() > MAX_PENDING {
            out.push(Chunk {
                bytes: std::mem::take(&mut self.pending),
                terminated: false,
            });
        }
        out
    }
}
