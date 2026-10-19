//! Art-Net 4 ArtDmx sender.
//!
//! Sends to the target IP (unicast or broadcast) on UDP port 6454 (0x1936).

use super::{DmxOutput, OutputStatus};
use std::net::{Ipv4Addr, SocketAddrV4, UdpSocket};

pub const ARTNET_PORT: u16 = 6454;
const OP_DMX: u16 = 0x5000;
const PROTOCOL_VERSION: u16 = 14;

/// Port-Address = Net(7 bits) : SubNet(4 bits) : Universe(4 bits).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PortAddress {
    pub net: u8,
    pub subnet: u8,
    pub universe: u8,
}

impl PortAddress {
    pub fn from_index(index: u16) -> Self {
        Self {
            net: ((index >> 8) & 0x7f) as u8,
            subnet: ((index >> 4) & 0x0f) as u8,
            universe: (index & 0x0f) as u8,
        }
    }

    pub fn offset(self, n: u16) -> Self {
        Self::from_index(self.index() + n)
    }

    pub fn index(self) -> u16 {
        ((self.net as u16 & 0x7f) << 8) | ((self.subnet as u16 & 0x0f) << 4) | (self.universe as u16 & 0x0f)
    }
}

/// Build one ArtDmx packet (header + up to 512 slots, even length).
pub fn build_artdmx(sequence: u8, physical: u8, port: PortAddress, data: &[u8]) -> Vec<u8> {
    let mut len = data.len().min(512);
    if len % 2 == 1 {
        len += 1;
    }
    let len = len.max(2);
    let mut p = Vec::with_capacity(18 + len);
    p.extend_from_slice(b"Art-Net\0");
    p.extend_from_slice(&OP_DMX.to_le_bytes());
    p.extend_from_slice(&PROTOCOL_VERSION.to_be_bytes());
    p.push(sequence);
    p.push(physical);
    p.push((port.subnet << 4) | (port.universe & 0x0f));
    p.push(port.net & 0x7f);
    p.extend_from_slice(&(len as u16).to_be_bytes());
    p.extend_from_slice(&data[..data.len().min(len)]);
    p.resize(18 + len, 0);
    p
}

pub struct ArtNetOutput {
    socket: UdpSocket,
    target: SocketAddrV4,
    first_port: PortAddress,
    sequence: u8,
    sent: u64,
    last_error: Option<String>,
}

impl ArtNetOutput {
    /// `target` may be a unicast node address or a broadcast address
    /// (the usual default is `x.255.255.255`, i.e. 2.255.255.255 / 10.255.255.255).
    pub fn new(target: Ipv4Addr, first_port: PortAddress) -> std::io::Result<Self> {
        let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?;
        socket.set_broadcast(true)?;
        Ok(Self {
            socket,
            target: SocketAddrV4::new(target, ARTNET_PORT),
            first_port,
            sequence: 0,
            sent: 0,
            last_error: None,
        })
    }
}

impl DmxOutput for ArtNetOutput {
    fn name(&self) -> String {
        format!("Art-Net → {} (port-address {})", self.target, self.first_port.index())
    }

    fn send(&mut self, universes: &[[u8; 512]]) {
        self.sequence = self.sequence.wrapping_add(1).max(1);
        for (i, u) in universes.iter().enumerate() {
            let pkt = build_artdmx(self.sequence, i as u8, self.first_port.offset(i as u16), u);
            match self.socket.send_to(&pkt, self.target) {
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
    fn artdmx_layout() {
        let mut data = [0u8; 512];
        data[0] = 255;
        data[511] = 7;
        let p = build_artdmx(3, 0, PortAddress { net: 1, subnet: 2, universe: 3 }, &data);
        assert_eq!(&p[0..8], b"Art-Net\0");
        assert_eq!(&p[8..10], &[0x00, 0x50]); // OpDmx, little endian
        assert_eq!(&p[10..12], &[0, 14]); // protocol 14, big endian
        assert_eq!(p[12], 3);
        assert_eq!(p[14], 0x23); // SubUni
        assert_eq!(p[15], 1); // Net
        assert_eq!(&p[16..18], &[0x02, 0x00]); // 512, big endian
        assert_eq!(p[18], 255);
        assert_eq!(p.len(), 18 + 512);
        assert_eq!(p[18 + 511], 7);
    }

    #[test]
    fn port_address_roundtrip() {
        for i in [0u16, 1, 15, 16, 255, 256, 0x7fff] {
            assert_eq!(PortAddress::from_index(i).index(), i);
        }
    }
}
