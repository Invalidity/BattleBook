//! Reads classic `.pcap` files (not `.pcapng`), so a capture saved from
//! Wireshark can go through the same steps as a live one.

/// One record from a capture file.
#[derive(Debug, Clone, PartialEq)]
pub struct Record {
    /// Wall-clock time in seconds.
    pub at: f64,
    pub frame: Vec<u8>,
}

/// A capture file's link type and records.
#[derive(Debug, Clone, PartialEq)]
pub struct CaptureFile {
    pub linktype: u32,
    pub records: Vec<Record>,
}

/// Reads a classic pcap file from memory.
pub fn read(bytes: &[u8]) -> Result<CaptureFile, String> {
    let magic = bytes
        .get(0..4)
        .ok_or("The file is too short to be a capture.")?;
    let (little, nanos) = match magic {
        [0xd4, 0xc3, 0xb2, 0xa1] => (true, false),
        [0xa1, 0xb2, 0xc3, 0xd4] => (false, false),
        [0x4d, 0x3c, 0xb2, 0xa1] => (true, true),
        [0xa1, 0xb2, 0x3c, 0x4d] => (false, true),
        [0x0a, 0x0d, 0x0d, 0x0a] => {
            return Err("This is a .pcapng file. In Wireshark, use File > Save As and pick \"Wireshark/tcpdump/... - pcap\".".into());
        }
        _ => return Err("This isn't a pcap capture file.".into()),
    };
    let u32_at = |at: usize| -> Option<u32> {
        let b: [u8; 4] = bytes.get(at..at + 4)?.try_into().ok()?;
        Some(if little {
            u32::from_le_bytes(b)
        } else {
            u32::from_be_bytes(b)
        })
    };
    let linktype = u32_at(20).ok_or("The capture header is cut short.")? & 0x0fff_ffff;
    let mut records = Vec::new();
    let mut at = 24;
    while at + 16 <= bytes.len() {
        let (Some(secs), Some(frac), Some(len)) = (u32_at(at), u32_at(at + 4), u32_at(at + 8))
        else {
            break;
        };
        let start = at + 16;
        let end = start + len as usize;
        let Some(frame) = bytes.get(start..end) else {
            break;
        };
        let frac = if nanos {
            f64::from(frac) / 1e9
        } else {
            f64::from(frac) / 1e6
        };
        records.push(Record {
            at: f64::from(secs) + frac,
            frame: frame.to_vec(),
        });
        at = end;
    }
    Ok(CaptureFile { linktype, records })
}

/// Writes a classic little-endian pcap file. For tests.
pub fn write(linktype: u32, records: &[Record]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&0xa1b2_c3d4u32.to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&4u16.to_le_bytes());
    out.extend_from_slice(&[0; 8]);
    out.extend_from_slice(&65535u32.to_le_bytes());
    out.extend_from_slice(&linktype.to_le_bytes());
    for r in records {
        let secs = r.at.trunc() as u32;
        let micros = ((r.at.fract()) * 1e6).round() as u32;
        out.extend_from_slice(&secs.to_le_bytes());
        out.extend_from_slice(&micros.to_le_bytes());
        out.extend_from_slice(&(r.frame.len() as u32).to_le_bytes());
        out.extend_from_slice(&(r.frame.len() as u32).to_le_bytes());
        out.extend_from_slice(&r.frame);
    }
    out
}
