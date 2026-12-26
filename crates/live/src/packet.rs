//! Reads Ethernet, loopback and raw IP frames down to a TCP segment.
//!
//! Only parses bytes that were already captured; nothing here sends or
//! changes traffic.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

/// Link types this probe understands (the pcap `DLT_*` numbers).
pub mod linktype {
    pub const NULL: u32 = 0;
    pub const ETHERNET: u32 = 1;
    pub const RAW: u32 = 101;
    pub const LOOP: u32 = 108;
    pub const LINUX_SLL: u32 = 113;
    pub const LINUX_SLL2: u32 = 276;
}

pub const TCP_SYN: u8 = 0x02;
pub const TCP_FIN: u8 = 0x01;
pub const TCP_RST: u8 = 0x04;

/// One TCP segment taken from a captured frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Segment<'a> {
    pub src: SocketAddr,
    pub dst: SocketAddr,
    pub seq: u32,
    pub flags: u8,
    pub payload: &'a [u8],
}

/// Reads a captured frame. Returns `None` for anything that isn't a
/// complete, unfragmented TCP segment.
pub fn parse(linktype: u32, frame: &[u8]) -> Option<Segment<'_>> {
    let ip = match linktype {
        linktype::ETHERNET => {
            let mut ethertype = u16::from_be_bytes([*frame.get(12)?, *frame.get(13)?]);
            let mut offset = 14;
            // 802.1Q and 802.1ad VLAN tags.
            while ethertype == 0x8100 || ethertype == 0x88a8 {
                ethertype = u16::from_be_bytes([*frame.get(offset + 2)?, *frame.get(offset + 3)?]);
                offset += 4;
            }
            match ethertype {
                0x0800 | 0x86dd => frame.get(offset..)?,
                _ => return None,
            }
        }
        linktype::NULL | linktype::LOOP => frame.get(4..)?,
        linktype::RAW => frame,
        linktype::LINUX_SLL => frame.get(16..)?,
        linktype::LINUX_SLL2 => frame.get(20..)?,
        _ => return None,
    };
    match ip.first()? >> 4 {
        4 => parse_ipv4(ip),
        6 => parse_ipv6(ip),
        _ => None,
    }
}

fn parse_ipv4(ip: &[u8]) -> Option<Segment<'_>> {
    let header_len = usize::from(ip.first()? & 0x0f) * 4;
    let total_len = usize::from(u16::from_be_bytes([*ip.get(2)?, *ip.get(3)?]));
    let fragment = u16::from_be_bytes([*ip.get(6)?, *ip.get(7)?]);
    // More-fragments flag or a fragment offset: skip fragments.
    if fragment & 0x3fff != 0 || *ip.get(9)? != 6 || header_len < 20 {
        return None;
    }
    let src = IpAddr::V4(Ipv4Addr::new(ip[12], ip[13], ip[14], ip[15]));
    let dst = IpAddr::V4(Ipv4Addr::new(ip[16], ip[17], ip[18], ip[19]));
    // Ethernet pads short frames, so trust the IP length, not the frame's.
    // A total length of 0 happens with TCP segmentation offload; use the frame.
    let end = if total_len == 0 {
        ip.len()
    } else {
        total_len.min(ip.len())
    };
    parse_tcp(src, dst, ip.get(header_len..end)?)
}

fn parse_ipv6(ip: &[u8]) -> Option<Segment<'_>> {
    // Extension headers aren't followed; game traffic doesn't use them.
    if *ip.get(6)? != 6 {
        return None;
    }
    let payload_len = usize::from(u16::from_be_bytes([*ip.get(4)?, *ip.get(5)?]));
    let addr = |at: usize| -> Option<IpAddr> {
        let bytes: [u8; 16] = ip.get(at..at + 16)?.try_into().ok()?;
        Some(IpAddr::V6(Ipv6Addr::from(bytes)))
    };
    let end = if payload_len == 0 {
        ip.len()
    } else {
        (40 + payload_len).min(ip.len())
    };
    parse_tcp(addr(8)?, addr(24)?, ip.get(40..end)?)
}

fn parse_tcp(src: IpAddr, dst: IpAddr, tcp: &[u8]) -> Option<Segment<'_>> {
    let src_port = u16::from_be_bytes([*tcp.first()?, *tcp.get(1)?]);
    let dst_port = u16::from_be_bytes([*tcp.get(2)?, *tcp.get(3)?]);
    let seq = u32::from_be_bytes(tcp.get(4..8)?.try_into().ok()?);
    let data_offset = usize::from(tcp.get(12)? >> 4) * 4;
    if data_offset < 20 {
        return None;
    }
    Some(Segment {
        src: SocketAddr::new(src, src_port),
        dst: SocketAddr::new(dst, dst_port),
        seq,
        flags: *tcp.get(13)?,
        payload: tcp.get(data_offset..)?,
    })
}

/// Builds an Ethernet/IPv4/TCP frame. For tests and examples only.
pub fn build_ipv4_frame(
    src: SocketAddr,
    dst: SocketAddr,
    seq: u32,
    flags: u8,
    payload: &[u8],
) -> Vec<u8> {
    let (IpAddr::V4(s), IpAddr::V4(d)) = (src.ip(), dst.ip()) else {
        panic!("build_ipv4_frame takes IPv4 addresses");
    };
    let mut frame = vec![0u8; 12];
    frame.extend_from_slice(&[0x08, 0x00]);
    let total = (20 + 20 + payload.len()) as u16;
    frame.extend_from_slice(&[
        0x45,
        0,
        (total >> 8) as u8,
        total as u8,
        0,
        0,
        0x40,
        0,
        64,
        6,
        0,
        0,
    ]);
    frame.extend_from_slice(&s.octets());
    frame.extend_from_slice(&d.octets());
    frame.extend_from_slice(&src.port().to_be_bytes());
    frame.extend_from_slice(&dst.port().to_be_bytes());
    frame.extend_from_slice(&seq.to_be_bytes());
    frame.extend_from_slice(&[0, 0, 0, 0, 0x50, flags | 0x10, 0xff, 0xff, 0, 0, 0, 0]);
    frame.extend_from_slice(payload);
    frame
}
