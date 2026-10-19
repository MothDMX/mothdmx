//! Enttec Open DMX USB (and other "dumb" FTDI FT232R interfaces).
//!
//! These adapters have no microcontroller: the host must generate the DMX
//! signal itself – 250 kbaud, 8N2, a BREAK of at least 88 µs, then start code 0
//! and up to 512 slots, about 40 times a second.
//!
//! Interface entries "Enttec open DMX" / "Enttec ODE". It uses the FTDI D2XX calls `FT_Open FT_ResetDevice
//! FT_SetBaudRate FT_SetDataCharacteristics FT_SetFlowControl FT_ClrRts FT_Purge FT_SetBreakOn FT_SetBreakOff
//! FT_Write FT_Close`.
//!
//! On Windows this driver loads ftd2xx.dll (the FTDI D2XX driver, installed with FTDI's drivers). Elsewhere, or when the D2XX driver is
//! missing, it falls back to a serial port (FTDI VCP driver, e.g. /dev/ttyUSB0
//! or COM3) and generates the break with the port's break control.

use super::{DmxOutput, OutputStatus};
use std::time::{Duration, Instant};

/// Time one frame takes on the line: start code + 512 slots, 11 bits each (start bit, 8 data, 2 stop) at 250 kbaud.
const FRAME_TIME: Duration = Duration::from_micros(513 * 44);
/// Slack for USB latency before the adapter starts sending what was written.
const FRAME_MARGIN: Duration = Duration::from_millis(2);

enum Backend {
    #[cfg(windows)]
    D2xx(d2xx::Device),
    Serial(Box<dyn serialport::SerialPort>),
    None,
}

pub struct OpenDmxOutput {
    device: String,
    backend: Backend,
    sent: u64,
    last_error: Option<String>,
    /// When the device was last tried; a missing/busy device is retried every 2 s.
    last_try: Instant,
    /// When the last frame will have left the adapter. The next BREAK must not start before this: a break
    /// in the middle of a frame makes the fixtures read the rest of it as channel 1, 2, ... (flicker).
    /// The output thread can run late when MothDMX is in the background, so this can't rely on the refresh period.
    line_free_at: Instant,
}

impl OpenDmxOutput {
    /// `device`: "" or a number = FTDI device index via ftd2xx (Windows),
    /// anything else = serial port name.
    pub fn new(device: &str) -> Self {
        let mut s = Self { device: device.to_string(), backend: Backend::None, sent: 0, last_error: None, last_try: Instant::now(), line_free_at: Instant::now() };
        s.open();
        s
    }

    fn open(&mut self) {
        self.last_try = Instant::now();
        let dev = self.device.trim();
        #[cfg(windows)]
        if dev.is_empty() || dev.chars().all(|c| c.is_ascii_digit()) {
            let idx: i32 = dev.parse().unwrap_or(0);
            match d2xx::Device::open(idx) {
                Ok(d) => {
                    self.backend = Backend::D2xx(d);
                    self.last_error = None;
                    return;
                }
                Err(e) => {
                    self.last_error = Some(e);
                    return;
                }
            }
        }
        if dev.is_empty() {
            self.last_error = Some("no serial port selected".into());
            return;
        }
        match serialport::new(dev, 250_000)
            .data_bits(serialport::DataBits::Eight)
            .stop_bits(serialport::StopBits::Two)
            .parity(serialport::Parity::None)
            .flow_control(serialport::FlowControl::None)
            .timeout(Duration::from_millis(50))
            .open()
        {
            Ok(p) => {
                self.backend = Backend::Serial(p);
                self.last_error = None;
            }
            Err(e) => self.last_error = Some(format!("{dev}: {e}")),
        }
    }
}

fn frame(universe: &[u8; 512]) -> Vec<u8> {
    let mut f = Vec::with_capacity(513);
    f.push(0);
    f.extend_from_slice(universe);
    f
}

impl DmxOutput for OpenDmxOutput {
    fn name(&self) -> String {
        match &self.backend {
            #[cfg(windows)]
            Backend::D2xx(_) => format!("Enttec Open DMX (FTDI #{})", if self.device.is_empty() { "0" } else { &self.device }),
            Backend::Serial(_) => format!("Enttec Open DMX @ {}", self.device),
            Backend::None => "Enttec Open DMX (not connected)".into(),
        }
    }

    fn send(&mut self, universes: &[[u8; 512]]) {
        let data = frame(&universes[0]);
        if !matches!(self.backend, Backend::None) {
            let wait = self.line_free_at.saturating_duration_since(Instant::now());
            if !wait.is_zero() {
                std::thread::sleep(wait);
            }
        }
        let res: Result<(), String> = match &mut self.backend {
            #[cfg(windows)]
            Backend::D2xx(d) => d.send(&data),
            Backend::Serial(p) => (|| {
                p.set_break().map_err(|e| e.to_string())?;
                std::thread::sleep(Duration::from_micros(150));
                p.clear_break().map_err(|e| e.to_string())?;
                std::thread::sleep(Duration::from_micros(20));
                p.write_all(&data).map_err(|e| e.to_string())
            })(),
            Backend::None => {
                // device unplugged or held by another program: keep trying
                if self.last_try.elapsed() >= Duration::from_secs(2) {
                    self.open();
                }
                return;
            }
        };
        match res {
            Ok(()) => {
                self.sent += 1;
                self.line_free_at = Instant::now() + FRAME_TIME + FRAME_MARGIN;
            }
            Err(e) => {
                self.last_error = Some(e);
                self.backend = Backend::None;
            }
        }
    }

    fn status(&self) -> OutputStatus {
        OutputStatus { frames_sent: self.sent, last_error: self.last_error.clone() }
    }
}

use std::io::Write;

#[cfg(windows)]
mod d2xx {
    //! Minimal dynamic binding to FTDI's D2XX driver (ftd2xx.dll).
    use libloading::{Library, Symbol};
    use std::ffi::c_void;

    type Handle = *mut c_void;
    type Status = u32;

    pub struct Device {
        lib: Library,
        h: Handle,
    }

    // The handle is only used from the output thread.
    unsafe impl Send for Device {}

    macro_rules! call {
        ($lib:expr, $name:literal, $t:ty $(, $arg:expr)*) => {{
            let f: Symbol<$t> = unsafe { $lib.get($name) }.map_err(|e| format!("ftd2xx.dll: {e}"))?;
            let st: Status = unsafe { f($($arg),*) };
            if st != 0 {
                return Err(format!("{} failed (FT_STATUS {})", String::from_utf8_lossy(&$name[..$name.len() - 1]), st));
            }
        }};
    }

    impl Device {
        pub fn open(index: i32) -> Result<Self, String> {
            let lib = unsafe { Library::new("ftd2xx.dll") }.map_err(|e| format!("ftd2xx.dll not available: {e}"))?;
            let mut h: Handle = std::ptr::null_mut();
            call!(lib, b"FT_Open\0", unsafe extern "system" fn(i32, *mut Handle) -> Status, index, &mut h);
            let d = Device { lib, h };
            d.setup()?;
            Ok(d)
        }

        fn setup(&self) -> Result<(), String> {
            let (lib, h) = (&self.lib, self.h);
            call!(lib, b"FT_ResetDevice\0", unsafe extern "system" fn(Handle) -> Status, h);
            call!(lib, b"FT_SetBaudRate\0", unsafe extern "system" fn(Handle, u32) -> Status, h, 250_000);
            // 8 data bits, 2 stop bits, no parity
            call!(lib, b"FT_SetDataCharacteristics\0", unsafe extern "system" fn(Handle, u8, u8, u8) -> Status, h, 8, 2, 0);
            call!(lib, b"FT_SetFlowControl\0", unsafe extern "system" fn(Handle, u16, u8, u8) -> Status, h, 0, 0, 0);
            call!(lib, b"FT_ClrRts\0", unsafe extern "system" fn(Handle) -> Status, h);
            call!(lib, b"FT_Purge\0", unsafe extern "system" fn(Handle, u32) -> Status, h, 3);
            Ok(())
        }

        /// Waits until the driver has handed every queued byte to the adapter (the caller has already waited for
        /// the frame's time on the line; this catches USB delays). If bytes were still queued, the adapter's
        /// 256-byte buffer may still be sending, so wait for that too.
        fn wait_tx_empty(&self) {
            let Ok(f) = (unsafe {
                self.lib.get::<unsafe extern "system" fn(Handle, *mut u32, *mut u32, *mut u32) -> Status>(b"FT_GetStatus\0")
            }) else {
                return;
            };
            let start = std::time::Instant::now();
            let mut waited = false;
            while start.elapsed() < std::time::Duration::from_millis(50) {
                let (mut rx, mut tx, mut ev) = (0u32, 0u32, 0u32);
                if unsafe { f(self.h, &mut rx, &mut tx, &mut ev) } != 0 || tx == 0 {
                    break;
                }
                waited = true;
                std::thread::sleep(std::time::Duration::from_micros(500));
            }
            if waited {
                std::thread::sleep(std::time::Duration::from_micros(256 * 44));
            }
        }

        pub fn send(&mut self, data: &[u8]) -> Result<(), String> {
            self.wait_tx_empty();
            let (lib, h) = (&self.lib, self.h);
            call!(lib, b"FT_SetBreakOn\0", unsafe extern "system" fn(Handle) -> Status, h);
            std::thread::sleep(std::time::Duration::from_micros(150));
            call!(lib, b"FT_SetBreakOff\0", unsafe extern "system" fn(Handle) -> Status, h);
            let mut written: u32 = 0;
            call!(
                lib,
                b"FT_Write\0",
                unsafe extern "system" fn(Handle, *const u8, u32, *mut u32) -> Status,
                h,
                data.as_ptr(),
                data.len() as u32,
                &mut written
            );
            Ok(())
        }
    }

    impl Drop for Device {
        fn drop(&mut self) {
            if let Ok(f) = unsafe { self.lib.get::<unsafe extern "system" fn(Handle) -> Status>(b"FT_Close\0") } {
                unsafe { f(self.h) };
            }
        }
    }
}
