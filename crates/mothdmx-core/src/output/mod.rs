//! DMX interface drivers.
//!
//! MothDMX drives Art-Net, sACN E1.31, Enttec Open DMX style FTDI cables, the
//! Enttec DMX USB Pro widget protocol (also spoken by DMXking, Eurolite Pro, ...)
//! and a virtual interface.

pub mod artnet;
pub mod enttec;
pub mod opendmx;
pub mod sacn;

use serde::{Deserialize, Serialize};
use std::net::Ipv4Addr;

#[derive(Debug, Clone, Default)]
pub struct OutputStatus {
    pub frames_sent: u64,
    pub last_error: Option<String>,
}

pub trait DmxOutput: Send {
    fn name(&self) -> String;
    /// Called once per refresh with every universe (512 slots each).
    fn send(&mut self, universes: &[[u8; 512]]);
    fn status(&self) -> OutputStatus;
}

/// "Virtual Interface": computes everything, sends nothing.
pub struct VirtualOutput {
    frames: u64,
}

impl DmxOutput for VirtualOutput {
    fn name(&self) -> String {
        "Virtual interface".into()
    }
    fn send(&mut self, _universes: &[[u8; 512]]) {
        self.frames += 1;
    }
    fn status(&self) -> OutputStatus {
        OutputStatus { frames_sent: self.frames, last_error: None }
    }
}

/// Serializable interface selection (persisted in the show/settings file).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum InterfaceConfig {
    Virtual,
    ArtNet { target: Ipv4Addr, net: u8, subnet: u8, universe: u8 },
    Sacn { universe: u16, unicast: Option<Ipv4Addr>, priority: u8 },
    EnttecPro { port: String },
    /// Enttec Open DMX USB / FT232R: "" or index = FTDI D2XX device, otherwise a serial port.
    OpenDmx { device: String },
}

impl Default for InterfaceConfig {
    fn default() -> Self {
        InterfaceConfig::Virtual
    }
}

impl InterfaceConfig {
    pub fn open(&self) -> anyhow::Result<Box<dyn DmxOutput>> {
        Ok(match self {
            InterfaceConfig::Virtual => Box::new(VirtualOutput { frames: 0 }),
            InterfaceConfig::ArtNet { target, net, subnet, universe } => Box::new(artnet::ArtNetOutput::new(
                *target,
                artnet::PortAddress { net: *net, subnet: *subnet, universe: *universe },
            )?),
            InterfaceConfig::Sacn { universe, unicast, priority } => {
                Box::new(sacn::SacnOutput::new(*universe, *unicast, *priority)?)
            }
            InterfaceConfig::EnttecPro { port } => Box::new(enttec::EnttecProOutput::new(port)),
            InterfaceConfig::OpenDmx { device } => Box::new(opendmx::OpenDmxOutput::new(device)),
        })
    }

    pub fn label(&self) -> &'static str {
        match self {
            InterfaceConfig::Virtual => "Virtual interface",
            InterfaceConfig::ArtNet { .. } => "Art-Net",
            InterfaceConfig::Sacn { .. } => "sACN E1.31",
            InterfaceConfig::EnttecPro { .. } => "Enttec DMX USB Pro (compatible)",
            InterfaceConfig::OpenDmx { .. } => "Enttec open DMX",
        }
    }
}

/// Lists serial ports for the Enttec selector.
pub fn serial_ports() -> Vec<String> {
    serialport::available_ports().map(|v| v.into_iter().map(|p| p.port_name).collect()).unwrap_or_default()
}
