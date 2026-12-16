//! USB DMX adapters, each in its own thread:
//!
//! - **Enttec DMX USB Pro** and compatibles (DMXking ultraDMX, …): serial port, the adapter
//!   generates DMX itself → send a frame when something changes (plus once per second)
//! - **Enttec Open DMX** / plain FTDI adapters: serial port at 250 kBaud 8N2, the computer
//!   generates the break and sends ~30 frames per second
//! - **uDMX** (Anyma): USB control transfers via libusb
//!
//! A lost device is reopened every two seconds. The sender thread only hands over the latest
//! frame (no blocking I/O in the sender).

use std::collections::HashMap;
use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::config::{OutKind, DMX_SIZE};
use crate::i18n::t;
use crate::tf;

const FTDI_VID: u16 = 0x0403;
const UDMX_VID: u16 = 0x16C0;
const UDMX_PID: u16 = 0x05DC;

/// A serial port as offered in the UI
#[derive(Clone, Debug, PartialEq)]
pub struct PortInfo {
    pub name: String,
    /// e.g. "DMX USB PRO (FTDI)"
    pub description: String,
    pub ftdi: bool,
    /// product string hints at an Enttec Pro compatible device
    pub pro: bool,
}

/// Serial ports, USB ones first (macOS: only /dev/cu.*)
pub fn list_ports() -> Vec<PortInfo> {
    let mut v: Vec<PortInfo> = serialport::available_ports()
        .unwrap_or_default()
        .into_iter()
        .filter(|p| !p.port_name.starts_with("/dev/tty.")) // macOS: cu.* is the one to use
        .map(|p| match p.port_type {
            serialport::SerialPortType::UsbPort(u) => {
                let product = u.product.clone().unwrap_or_default();
                let maker = u.manufacturer.clone().unwrap_or_default();
                let low = format!("{product} {maker}").to_lowercase();
                PortInfo {
                    description: format!("{product} {maker}").trim().to_string(),
                    ftdi: u.vid == FTDI_VID,
                    pro: low.contains("pro") || low.contains("dmxking") || low.contains("ultradmx"),
                    name: p.port_name,
                }
            }
            _ => PortInfo {
                name: p.port_name,
                description: String::new(),
                ftdi: false,
                pro: false,
            },
        })
        .collect();
    v.sort_by_key(|p| (!p.ftdi, p.name.clone()));
    v
}

fn find_port(want_pro: bool) -> Result<String, String> {
    let ports = list_ports();
    ports
        .iter()
        .find(|p| p.ftdi && p.pro == want_pro)
        .or_else(|| ports.iter().find(|p| p.ftdi))
        .map(|p| p.name.clone())
        .ok_or_else(|| {
            t(
                "Kein USB-DMX-Adapter (FTDI) gefunden – angesteckt? Treiber installiert?",
                "No USB DMX adapter (FTDI) found – plugged in? Driver installed?",
            )
            .to_string()
        })
}

trait Device: Send {
    fn send(&mut self, frame: &[u8; DMX_SIZE]) -> Result<(), String>;
    fn name(&self) -> String;
    /// true: the computer must send continuously (no own DMX generator in the adapter)
    fn continuous(&self) -> bool {
        false
    }
}

// ---------------------------------------------------------------------------
// Enttec DMX USB Pro
// ---------------------------------------------------------------------------

struct EnttecPro {
    port: Box<dyn serialport::SerialPort>,
    name: String,
    buf: Vec<u8>,
}

impl EnttecPro {
    fn open(port: &str) -> Result<Self, String> {
        let name = if port.is_empty() { find_port(true)? } else { port.to_string() };
        let p = serialport::new(&name, 57_600)
            .timeout(Duration::from_millis(500))
            .open()
            .map_err(|e| format!("{name}: {e}"))?;
        Ok(Self {
            port: p,
            name,
            buf: Vec::with_capacity(DMX_SIZE + 6),
        })
    }
}

impl Device for EnttecPro {
    fn send(&mut self, frame: &[u8; DMX_SIZE]) -> Result<(), String> {
        // label 6 = "Output Only Send DMX Packet": start code + 512 slots
        let len = DMX_SIZE + 1;
        self.buf.clear();
        self.buf
            .extend_from_slice(&[0x7E, 6, (len & 0xFF) as u8, (len >> 8) as u8, 0x00]);
        self.buf.extend_from_slice(frame);
        self.buf.push(0xE7);
        self.port.write_all(&self.buf).map_err(|e| e.to_string())?;
        self.port.flush().map_err(|e| e.to_string())
    }

    fn name(&self) -> String {
        format!("Enttec Pro {}", self.name)
    }
}

// ---------------------------------------------------------------------------
// Enttec Open DMX / FTDI: the computer makes the DMX signal
// ---------------------------------------------------------------------------

struct OpenDmx {
    port: Box<dyn serialport::SerialPort>,
    name: String,
    buf: [u8; DMX_SIZE + 1],
}

impl OpenDmx {
    fn open(port: &str) -> Result<Self, String> {
        let name = if port.is_empty() { find_port(false)? } else { port.to_string() };
        let p = serialport::new(&name, 250_000)
            .data_bits(serialport::DataBits::Eight)
            .stop_bits(serialport::StopBits::Two)
            .parity(serialport::Parity::None)
            .flow_control(serialport::FlowControl::None)
            .timeout(Duration::from_millis(500))
            .open()
            .map_err(|e| format!("{name}: {e}"))?;
        Ok(Self {
            port: p,
            name,
            buf: [0; DMX_SIZE + 1],
        })
    }
}

impl Device for OpenDmx {
    fn send(&mut self, frame: &[u8; DMX_SIZE]) -> Result<(), String> {
        // Break (≥ 88 µs) + mark after break (≥ 8 µs); longer is allowed and harmless
        self.port.set_break().map_err(|e| e.to_string())?;
        spin_sleep(Duration::from_micros(150));
        self.port.clear_break().map_err(|e| e.to_string())?;
        spin_sleep(Duration::from_micros(20));
        self.buf[0] = 0; // start code
        self.buf[1..].copy_from_slice(frame);
        self.port.write_all(&self.buf).map_err(|e| e.to_string())?;
        // wait until the frame has left the adapter before the next break
        self.port.flush().map_err(|e| e.to_string())
    }

    fn name(&self) -> String {
        format!("Open DMX {}", self.name)
    }

    fn continuous(&self) -> bool {
        true
    }
}

/// Short, precise waits (thread::sleep is ~1 ms or worse on Windows)
fn spin_sleep(d: Duration) {
    let end = Instant::now() + d;
    while Instant::now() < end {
        std::hint::spin_loop();
    }
}

// ---------------------------------------------------------------------------
// uDMX (Anyma), via libusb
// ---------------------------------------------------------------------------

struct Udmx {
    handle: rusb::DeviceHandle<rusb::GlobalContext>,
}

impl Udmx {
    fn open() -> Result<Self, String> {
        let devices = rusb::devices().map_err(|e| e.to_string())?;
        for dev in devices.iter() {
            let Ok(desc) = dev.device_descriptor() else { continue };
            if desc.vendor_id() != UDMX_VID || desc.product_id() != UDMX_PID {
                continue;
            }
            let handle = dev.open().map_err(|e| {
                tf!(
                    "uDMX gefunden, aber nicht zu öffnen: {e} (Windows: WinUSB-Treiber mit Zadig installieren)",
                    "uDMX found but cannot be opened: {e} (Windows: install the WinUSB driver with Zadig)"
                )
            })?;
            // the VID/PID pair is shared by several V-USB devices – check the product name
            if let Ok(p) = handle.read_product_string_ascii(&desc) {
                if !p.to_lowercase().contains("udmx") {
                    continue;
                }
            }
            return Ok(Self { handle });
        }
        Err(t("Kein uDMX gefunden – angesteckt?", "No uDMX found – plugged in?").into())
    }
}

impl Device for Udmx {
    fn send(&mut self, frame: &[u8; DMX_SIZE]) -> Result<(), String> {
        // vendor request 2 = "set channel range": value = count, index = first channel
        let rt = rusb::request_type(rusb::Direction::Out, rusb::RequestType::Vendor, rusb::Recipient::Device);
        self.handle
            .write_control(rt, 2, DMX_SIZE as u16, 0, frame, Duration::from_millis(500))
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    fn name(&self) -> String {
        "uDMX".into()
    }
}

fn open(kind: &OutKind) -> Result<Box<dyn Device>, String> {
    Ok(match kind {
        OutKind::EnttecPro(p) => Box::new(EnttecPro::open(p)?),
        OutKind::OpenDmx(p) => Box::new(OpenDmx::open(p)?),
        OutKind::Udmx => Box::new(Udmx::open()?),
        _ => return Err("not a USB output".into()),
    })
}

// ---------------------------------------------------------------------------
// Worker threads
// ---------------------------------------------------------------------------

struct Slot {
    frame: Mutex<[u8; DMX_SIZE]>,
    changed: AtomicBool,
    stop: AtomicBool,
    paused: AtomicBool,
    ok: AtomicBool,
    status: Mutex<String>,
}

/// Status line of a USB output for the UI
#[derive(Clone, Debug)]
pub struct UsbStatus {
    pub kind: OutKind,
    pub ok: bool,
    pub text: String,
}

#[derive(Default)]
pub struct UsbManager {
    workers: HashMap<OutKind, (Arc<Slot>, Option<JoinHandle<()>>)>,
}

impl UsbManager {
    /// Start the wanted outputs, stop the ones no longer configured
    pub fn reconcile(&mut self, wanted: &[OutKind]) {
        let gone: Vec<OutKind> = self
            .workers
            .keys()
            .filter(|k| !wanted.contains(k))
            .cloned()
            .collect();
        for k in gone {
            if let Some((slot, h)) = self.workers.remove(&k) {
                slot.stop.store(true, Relaxed);
                if let Some(h) = h {
                    let _ = h.join();
                }
            }
        }
        for k in wanted.iter().filter(|k| k.is_usb()) {
            if self.workers.contains_key(k) {
                continue;
            }
            let slot = Arc::new(Slot {
                frame: Mutex::new([0; DMX_SIZE]),
                changed: AtomicBool::new(true),
                stop: AtomicBool::new(false),
                paused: AtomicBool::new(false),
                ok: AtomicBool::new(false),
                status: Mutex::new(t("verbinde …", "connecting …").into()),
            });
            let (s2, k2) = (slot.clone(), k.clone());
            let h = thread::Builder::new()
                .name("dmx-bridge-usb".into())
                .spawn(move || worker(k2, s2))
                .ok();
            self.workers.insert(k.clone(), (slot, h));
        }
    }

    pub fn set_frame(&self, kind: &OutKind, frame: &[u8; DMX_SIZE]) {
        if let Some((slot, _)) = self.workers.get(kind) {
            if let Ok(mut f) = slot.frame.lock() {
                if *f != *frame {
                    *f = *frame;
                    slot.changed.store(true, Relaxed);
                }
            }
        }
    }

    /// Output switched off in the plugin: adapters stop sending
    pub fn set_paused(&self, paused: bool) {
        for (slot, _) in self.workers.values() {
            slot.paused.store(paused, Relaxed);
        }
    }

    pub fn statuses(&self) -> Vec<UsbStatus> {
        let mut v: Vec<UsbStatus> = self
            .workers
            .iter()
            .map(|(k, (slot, _))| UsbStatus {
                kind: k.clone(),
                ok: slot.ok.load(Relaxed),
                text: slot.status.lock().map(|s| s.clone()).unwrap_or_default(),
            })
            .collect();
        v.sort_by_key(|s| s.kind.label());
        v
    }
}

impl Drop for UsbManager {
    fn drop(&mut self) {
        self.reconcile(&[]);
    }
}

fn set_status(slot: &Slot, ok: bool, text: String) {
    slot.ok.store(ok, Relaxed);
    if let Ok(mut s) = slot.status.lock() {
        *s = text;
    }
}

fn worker(kind: OutKind, slot: Arc<Slot>) {
    let mut dev: Option<Box<dyn Device>> = None;
    let mut retry = Instant::now();
    let mut last_sent: Option<Instant> = None;
    // Open DMX: ~30 frames/s; adapters with their own generator: on change + 1/s
    let frame_time = Duration::from_millis(33);

    while !slot.stop.load(Relaxed) {
        let now = Instant::now();
        if slot.paused.load(Relaxed) {
            thread::sleep(Duration::from_millis(20));
            continue;
        }
        if dev.is_none() && now >= retry {
            match open(&kind) {
                Ok(d) => {
                    set_status(&slot, true, tf!("verbunden: {}", "connected: {}", d.name()));
                    slot.changed.store(true, Relaxed);
                    dev = Some(d);
                }
                Err(e) => {
                    set_status(&slot, false, e);
                    retry = now + Duration::from_secs(2);
                }
            }
        }
        let Some(d) = dev.as_mut() else {
            thread::sleep(Duration::from_millis(50));
            continue;
        };

        let changed = slot.changed.load(Relaxed);
        let need = if d.continuous() {
            last_sent.map_or(true, |t| now.duration_since(t) >= frame_time)
        } else {
            changed || last_sent.map_or(true, |t| now.duration_since(t) >= Duration::from_secs(1))
        };
        if need {
            slot.changed.store(false, Relaxed);
            let frame = slot.frame.lock().map(|f| *f).unwrap_or([0; DMX_SIZE]);
            match d.send(&frame) {
                Ok(()) => last_sent = Some(now),
                Err(e) => {
                    set_status(&slot, false, tf!("getrennt: {e}", "disconnected: {e}"));
                    dev = None;
                    retry = now + Duration::from_secs(1);
                    continue;
                }
            }
        }
        thread::sleep(Duration::from_millis(if d_continuous(&dev) { 2 } else { 5 }));
    }
}

fn d_continuous(dev: &Option<Box<dyn Device>>) -> bool {
    dev.as_ref().map_or(false, |d| d.continuous())
}
