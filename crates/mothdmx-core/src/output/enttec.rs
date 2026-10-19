//! Enttec DMX USB Pro (and compatible: DMXking, Eurolite Pro, ...) serial driver.
//!
//! Interface entries "Enttec PRO", "Enttec PRO MKII", "DMXking USB DMX512-A", "EUROLITE USB-DMX512-Pro";
//! the widget is a serial (COM) port.
//!
//! Widget API frame: 0x7E, label, len LSB, len MSB, payload, 0xE7.
//! Label 6 = "Output Only Send DMX Packet Request", payload = start code + slots.

use super::{DmxOutput, OutputStatus};
use std::io::Write;
use std::time::Duration;

pub const LABEL_SEND_DMX: u8 = 6;

pub fn build_frame(label: u8, data: &[u8]) -> Vec<u8> {
    let len = data.len() + 1;
    let mut f = Vec::with_capacity(len + 5);
    f.push(0x7e);
    f.push(label);
    f.push((len & 0xff) as u8);
    f.push((len >> 8) as u8);
    f.push(0x00); // start code
    f.extend_from_slice(data);
    f.push(0xe7);
    f
}

pub struct EnttecProOutput {
    port_name: String,
    port: Option<Box<dyn serialport::SerialPort>>,
    sent: u64,
    last_error: Option<String>,
}

impl EnttecProOutput {
    pub fn new(port_name: &str) -> Self {
        let mut s = Self { port_name: port_name.to_string(), port: None, sent: 0, last_error: None };
        s.open();
        s
    }

    fn open(&mut self) {
        match serialport::new(&self.port_name, 57_600).timeout(Duration::from_millis(50)).open() {
            Ok(p) => {
                self.port = Some(p);
                self.last_error = None;
            }
            Err(e) => self.last_error = Some(format!("{}: {e}", self.port_name)),
        }
    }
}

impl DmxOutput for EnttecProOutput {
    fn name(&self) -> String {
        format!("Enttec DMX USB Pro @ {}", self.port_name)
    }

    fn send(&mut self, universes: &[[u8; 512]]) {
        if self.port.is_none() {
            return;
        }
        let frame = build_frame(LABEL_SEND_DMX, &universes[0]);
        if let Some(p) = self.port.as_mut() {
            match p.write_all(&frame) {
                Ok(()) => self.sent += 1,
                Err(e) => {
                    self.last_error = Some(e.to_string());
                    self.port = None;
                }
            }
        }
    }

    fn status(&self) -> OutputStatus {
        OutputStatus { frames_sent: self.sent, last_error: self.last_error.clone() }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn frame_layout() {
        let f = super::build_frame(6, &[1, 2, 3]);
        assert_eq!(f, vec![0x7e, 6, 4, 0, 0, 1, 2, 3, 0xe7]);
    }
}
