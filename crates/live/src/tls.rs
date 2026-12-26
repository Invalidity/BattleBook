//! Reads the server's host name from the first message of a TLS connection
//! (the ClientHello's server name extension). Browsers and game launchers
//! send it before encryption starts, so it is readable in a capture.
//!
//! Only parses bytes that were already captured; nothing here sends or
//! changes traffic.

/// Bytes kept while waiting for a whole ClientHello. Real ones are a few
/// KiB at most, even with post-quantum key shares.
pub const HELLO_LIMIT: usize = 16 * 1024;

const RECORD_HANDSHAKE: u8 = 0x16;
const HANDSHAKE_CLIENT_HELLO: u8 = 0x01;
const EXTENSION_SERVER_NAME: u16 = 0x0000;
const NAME_TYPE_HOST: u8 = 0x00;

/// What the start of a connection says about its host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Hello {
    /// The ClientHello isn't complete yet.
    NeedMore,
    /// The connection doesn't start with a TLS handshake.
    NotTls,
    /// A complete ClientHello with no usable server name.
    NoHost,
    /// The server name, in lower case.
    Host(String),
}

/// Reads the bytes a client sent first on a connection.
pub fn server_name(bytes: &[u8]) -> Hello {
    let Some(&kind) = bytes.first() else {
        return Hello::NeedMore;
    };
    if kind != RECORD_HANDSHAKE {
        return Hello::NotTls;
    }
    let Some(header) = bytes.get(..5) else {
        return Hello::NeedMore;
    };
    let record_len = usize::from(u16::from_be_bytes([header[3], header[4]]));
    let Some(record) = bytes.get(5..5 + record_len) else {
        return Hello::NeedMore;
    };
    match host_in_record(record) {
        Some(host) => Hello::Host(host),
        None => Hello::NoHost,
    }
}

fn host_in_record(record: &[u8]) -> Option<String> {
    let mut r = Reader(record);
    if r.u8()? != HANDSHAKE_CLIENT_HELLO {
        return None;
    }
    let body_len = r.u24()?;
    let mut body = Reader(r.take(body_len)?);
    body.take(2 + 32)?; // version and random
    let session_id = usize::from(body.u8()?);
    body.take(session_id)?;
    let ciphers = usize::from(body.u16()?);
    body.take(ciphers)?;
    let compression = usize::from(body.u8()?);
    body.take(compression)?;
    let extensions_len = usize::from(body.u16()?);
    let mut extensions = Reader(body.take(extensions_len)?);
    while let Some(kind) = extensions.u16() {
        let len = usize::from(extensions.u16()?);
        let data = extensions.take(len)?;
        if kind == EXTENSION_SERVER_NAME {
            return host_in_server_name(data);
        }
    }
    None
}

fn host_in_server_name(data: &[u8]) -> Option<String> {
    let mut r = Reader(data);
    let list_len = usize::from(r.u16()?);
    let mut list = Reader(r.take(list_len)?);
    while let Some(name_type) = list.u8() {
        let len = usize::from(list.u16()?);
        let name = list.take(len)?;
        if name_type == NAME_TYPE_HOST
            && !name.is_empty()
            && name
                .iter()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.'))
        {
            return Some(String::from_utf8_lossy(name).to_ascii_lowercase());
        }
    }
    None
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        if n > self.0.len() {
            return None;
        }
        let (head, rest) = self.0.split_at(n);
        self.0 = rest;
        Some(head)
    }

    fn u8(&mut self) -> Option<u8> {
        Some(self.take(1)?[0])
    }

    fn u16(&mut self) -> Option<u16> {
        let b = self.take(2)?;
        Some(u16::from_be_bytes([b[0], b[1]]))
    }

    fn u24(&mut self) -> Option<usize> {
        let b = self.take(3)?;
        Some(usize::from(b[0]) << 16 | usize::from(b[1]) << 8 | usize::from(b[2]))
    }
}
