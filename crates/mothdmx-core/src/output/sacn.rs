//! ANSI E1.31 (sACN) sender.
//!
//! Interface list entry "sACN E1.31": universe, destination and priority; default destinations
//! "239.255.0.1" / "239.255.0.2".

use super::{DmxOutput, OutputStatus};
use std::net::{Ipv4Addr, SocketAddrV4, UdpSocket};

pub const SACN_PORT: u16 = 5568;

/// Multicast group for a universe: 239.255.{hi}.{lo}.
pub fn multicast_addr(universe: u16) -> Ipv4Addr {
    Ipv4Addr::new(239, 255, (universe >> 8) as u8, universe as u8)
}

fn flags_len(len: usize) -> [u8; 2] {
    (0x7000u16 | (len as u16 & 0x0fff)).to_be_bytes()
}

/// Build one E1.31 data packet carrying 512 slots (638 bytes total).
pub fn build_packet(cid: &[u8; 16], source: &str, priority: u8, sequence: u8, universe: u16, data: &[u8]) -> Vec<u8> {
    let slots = 512usize;
    let mut p = Vec::with_capacity(638);
    // Root layer
    p.extend_from_slice(&0x0010u16.to_be_bytes()); // preamble size
    p.extend_from_slice(&0x0000u16.to_be_bytes()); // postamble size
    p.extend_from_slice(b"ASC-E1.17\0\0\0");
    p.extend_from_slice(&flags_len(638 - 16));
    p.extend_from_slice(&0x0000_0004u32.to_be_bytes()); // VECTOR_ROOT_E131_DATA
    p.extend_from_slice(cid);
    // Framing layer
    p.extend_from_slice(&flags_len(638 - 38));
    p.extend_from_slice(&0x0000_0002u32.to_be_bytes()); // VECTOR_E131_DATA_PACKET
    let mut name = [0u8; 64];
    let b = source.as_bytes();
    name[..b.len().min(63)].copy_from_slice(&b[..b.len().min(63)]);
    p.extend_from_slice(&name);
    p.push(priority.min(200));
    p.extend_from_slice(&0u16.to_be_bytes()); // sync address
    p.push(sequence);
    p.push(0); // options
    p.extend_from_slice(&universe.to_be_bytes());
    // DMP layer
    p.extend_from_slice(&flags_len(638 - 115));
    p.push(0x02); // VECTOR_DMP_SET_PROPERTY
    p.push(0xa1); // address & data type
    p.extend_from_slice(&0u16.to_be_bytes()); // first property address
    p.extend_from_slice(&1u16.to_be_bytes()); // address increment
    p.extend_from_slice(&((slots + 1) as u16).to_be_bytes());
    p.push(0); // DMX start code
    let n = data.len().min(slots);
    p.extend_from_slice(&data[..n]);
    p.resize(638, 0);
    p
}

pub struct SacnOutput {
    socket: UdpSocket,
    first_universe: u16,
    unicast: Option<Ipv4Addr>,
    priority: u8,
    cid: [u8; 16],
    sequence: u8,
    sent: u64,
    last_error: Option<String>,
}

impl SacnOutput {
    pub fn new(first_universe: u16, unicast: Option<Ipv4Addr>, priority: u8) -> std::io::Result<Self> {
        let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?;
        socket.set_multicast_ttl_v4(8)?;
        let mut cid = *b"mothdmx-sacn-000";
        let pid = std::process::id().to_be_bytes();
        cid[12..16].copy_from_slice(&pid);
        Ok(Self { socket, first_universe: first_universe.max(1), unicast, priority, cid, sequence: 0, sent: 0, last_error: None })
    }
}

impl DmxOutput for SacnOutput {
    fn name(&self) -> String {
        match self.unicast {
            Some(ip) => format!("sACN E1.31 → {ip} (universe {})", self.first_universe),
            None => format!("sACN E1.31 multicast (universe {})", self.first_universe),
        }
    }

    fn send(&mut self, universes: &[[u8; 512]]) {
        self.sequence = self.sequence.wrapping_add(1);
        for (i, u) in universes.iter().enumerate() {
            let uni = self.first_universe + i as u16;
            let pkt = build_packet(&self.cid, "MothDMX", self.priority, self.sequence, uni, u);
            let dst = SocketAddrV4::new(self.unicast.unwrap_or_else(|| multicast_addr(uni)), SACN_PORT);
            match self.socket.send_to(&pkt, dst) {
                Ok(_) => self.sent += 1,
                Err(e) => self.last_error = Some(e.to_string()),
            }
        }
    }

    fn status(&self) -> OutputStatus {
        OutputStatus { frames_sent: self.sent, last_error: self.last_error.clone() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packet_layout() {
        let mut d = [0u8; 512];
        d[0] = 10;
        d[511] = 20;
        let p = build_packet(&[1; 16], "x", 100, 9, 0x0102, &d);
        assert_eq!(p.len(), 638);
        assert_eq!(&p[4..16], b"ASC-E1.17\0\0\0");
        assert_eq!(&p[16..18], &[0x72, 0x6e]); // 0x7000 | 622
        assert_eq!(p[108], 100); // priority
        assert_eq!(p[111], 9); // sequence
        assert_eq!(&p[113..115], &[1, 2]); // universe
        assert_eq!(p[125], 0); // start code
        assert_eq!(p[126], 10);
        assert_eq!(p[637], 20);
        assert_eq!(multicast_addr(1), Ipv4Addr::new(239, 255, 0, 1));
    }
}
