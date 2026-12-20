//! USB DMX adapters, each in its own thread:
//!
//! - **Enttec DMX USB Pro** and compatibles (DMXking ultraDMX, …): serial port, the adapter
//!   generates DMX itself → send a frame when something changes (plus once per second)
//! - **Enttec Open DMX** / plain FTDI adapters: serial port at 250 kBaud 8N2, the computer
//!   generates the break and sends ~30 frames per second
//! - **uDMX** (Anyma): USB control transfers via libusb
//! - **Peperoni** (Rodin, X-Switch, USBDMX21): USB control transfers via libusb
//! - **Velleman K8062**: Windows only, through Velleman's own K8062D.dll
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
    /// any USB serial device (not a built-in or Bluetooth port)
    pub usb: bool,
    /// product string hints at an Enttec Pro compatible device
    pub pro: bool,
}

impl PortInfo {
    /// "COM5 · FTDI · DMX USB PRO" for lists
    pub fn label(&self) -> String {
        let kind = if self.ftdi {
            "FTDI"
        } else if self.usb {
            "USB"
        } else {
            t("kein USB-Gerät", "not a USB device")
        };
        if self.description.is_empty() {
            format!("{} · {kind}", self.name)
        } else {
            format!("{} · {kind} · {}", self.name, self.description)
        }
    }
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
                    usb: true,
                    pro: low.contains("pro") || low.contains("dmxking") || low.contains("ultradmx"),
                    name: p.port_name,
                }
            }
            _ => PortInfo {
                name: p.port_name,
                description: String::new(),
                ftdi: false,
                usb: false,
                pro: false,
            },
        })
        .collect();
    v.sort_by_key(|p| (!p.ftdi, !p.usb, p.name.clone()));
    v
}

fn port_info(name: &str) -> Option<PortInfo> {
    list_ports()
        .into_iter()
        .find(|p| p.name.eq_ignore_ascii_case(name))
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
    /// Ok(info): the device answered / was identified; Err(warning): port open, but unverified
    fn check(&self) -> Result<String, String>;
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
    /// firmware version from the "get widget parameters" answer; None = no answer
    firmware: Option<(u8, u8)>,
}

impl EnttecPro {
    fn open_port(name: &str) -> Result<Self, String> {
        let mut p = serialport::new(name, 57_600)
            .timeout(Duration::from_millis(200))
            .open()
            .map_err(|e| format!("{name}: {e}"))?;
        let firmware = probe_pro(&mut *p);
        Ok(Self {
            port: p,
            name: name.to_string(),
            buf: Vec::with_capacity(DMX_SIZE + 6),
            firmware,
        })
    }

    fn open(port: &str) -> Result<Self, String> {
        if !port.is_empty() {
            return Self::open_port(port);
        }
        // automatic: the first FTDI port that answers like an Enttec Pro
        let ports = list_ports();
        let mut cands: Vec<&PortInfo> = ports.iter().filter(|p| p.ftdi || p.pro).collect();
        cands.sort_by_key(|p| !p.pro);
        if cands.is_empty() {
            return Err(find_port(true).unwrap_err());
        }
        for p in &cands {
            if let Ok(d) = Self::open_port(&p.name) {
                if d.firmware.is_some() {
                    return Ok(d);
                }
            }
        }
        Err(tf!(
            "Kein Enttec Pro gefunden – {} geprüft, keiner antwortet. Ist es ein Open-DMX-Adapter?",
            "No Enttec Pro found – checked {}, none answers. Is it an Open DMX adapter?",
            cands
                .iter()
                .map(|p| p.name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ))
    }
}

/// Ask an Enttec Pro for its widget parameters (label 3). Answer: 0x7E 3 len … 0xE7,
/// data starts with the firmware version (LSB, MSB). None = no valid answer.
fn probe_pro(port: &mut dyn serialport::SerialPort) -> Option<(u8, u8)> {
    let _ = port.clear(serialport::ClearBuffer::Input);
    port.write_all(&[0x7E, 3, 2, 0, 0, 0, 0xE7]).ok()?;
    port.flush().ok()?;
    let end = Instant::now() + Duration::from_millis(700);
    let mut got: Vec<u8> = Vec::new();
    let mut b = [0u8; 64];
    while Instant::now() < end {
        match port.read(&mut b) {
            Ok(0) => {}
            Ok(n) => got.extend_from_slice(&b[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::TimedOut => {}
            Err(_) => return None,
        }
        // look for a complete label-3 message
        let mut i = 0;
        while i + 4 <= got.len() {
            if got[i] == 0x7E && got[i + 1] == 3 {
                let len = got[i + 2] as usize | (got[i + 3] as usize) << 8;
                let endi = i + 4 + len;
                if len >= 2 && endi < got.len() && got[endi] == 0xE7 {
                    return Some((got[i + 5], got[i + 4]));
                }
            }
            i += 1;
        }
    }
    None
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

    fn check(&self) -> Result<String, String> {
        match self.firmware {
            Some((hi, lo)) => Ok(tf!(
                "Enttec Pro an {} – antwortet (Firmware {hi}.{lo:02})",
                "Enttec Pro on {} – answers (firmware {hi}.{lo:02})",
                self.name
            )),
            None => Err(tf!(
                "{} ist offen, aber es antwortet kein Enttec Pro – falscher Port oder ein Open-DMX-Adapter?",
                "{} is open, but no Enttec Pro answers – wrong port, or an Open DMX adapter?",
                self.name
            )),
        }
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
        let name = if port.is_empty() {
            find_port(false)?
        } else {
            port.to_string()
        };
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

    fn check(&self) -> Result<String, String> {
        // an Open DMX has no way to answer – the most we can see is the USB chip
        match port_info(&self.name) {
            Some(p) if p.ftdi => Err(tf!(
                "sendet an {} (FTDI-Chip erkannt) – Open DMX meldet nichts zurück, ob Licht ankommt",
                "sending to {} (FTDI chip found) – an Open DMX cannot report whether light arrives",
                p.label()
            )),
            Some(p) if p.usb => Err(tf!(
                "{} ist kein FTDI-Chip – vermutlich kein Open-DMX-Adapter",
                "{} is not an FTDI chip – probably not an Open DMX adapter",
                p.label()
            )),
            _ => Err(tf!(
                "{} ist kein USB-Gerät – das ist kein DMX-Adapter",
                "{} is not a USB device – this is not a DMX adapter",
                self.name
            )),
        }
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
            let Ok(desc) = dev.device_descriptor() else {
                continue;
            };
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
        Err(t(
            "Kein uDMX gefunden – angesteckt?",
            "No uDMX found – plugged in?",
        )
        .into())
    }
}

impl Device for Udmx {
    fn send(&mut self, frame: &[u8; DMX_SIZE]) -> Result<(), String> {
        // vendor request 2 = "set channel range": value = count, index = first channel
        let rt = rusb::request_type(
            rusb::Direction::Out,
            rusb::RequestType::Vendor,
            rusb::Recipient::Device,
        );
        self.handle
            .write_control(rt, 2, DMX_SIZE as u16, 0, frame, Duration::from_millis(500))
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    fn name(&self) -> String {
        "uDMX".into()
    }

    fn check(&self) -> Result<String, String> {
        Ok(t("uDMX – über USB erkannt", "uDMX – found on USB").into())
    }
}

// ---------------------------------------------------------------------------
// Peperoni (Rodin 1/2/T, X-Switch, USBDMX21), via libusb – as in QLC+'s Peperoni plugin
// ---------------------------------------------------------------------------

const PEPERONI_VID: u16 = 0x0CE1;
const PEPERONI_PIDS: [(u16, &str); 6] = [
    (0x0001, "X-Switch"),
    (0x0002, "Rodin 1"),
    (0x0013, "Rodin 1 MK3"),
    (0x0003, "Rodin 2"),
    (0x0008, "Rodin T"),
    (0x0004, "USBDMX21"),
];
/// vendor requests: transmitter memory / start code
const PEPERONI_TX_MEM: u8 = 2 << 2;
const PEPERONI_TX_STARTCODE: u8 = (2 << 2) | 1;

struct Peperoni {
    handle: rusb::DeviceHandle<rusb::GlobalContext>,
    model: &'static str,
    firmware: u16,
}

impl Peperoni {
    fn open() -> Result<Self, String> {
        let devices = rusb::devices().map_err(|e| e.to_string())?;
        for dev in devices.iter() {
            let Ok(desc) = dev.device_descriptor() else { continue };
            if desc.vendor_id() != PEPERONI_VID {
                continue;
            }
            let Some(&(pid, model)) = PEPERONI_PIDS.iter().find(|(p, _)| *p == desc.product_id()) else { continue };
            let mut handle = dev.open().map_err(|e| {
                tf!(
                    "Peperoni {model} gefunden, aber nicht zu öffnen: {e} (Windows: WinUSB-Treiber mit Zadig oder Firmware ≥ 0x1000)",
                    "Peperoni {model} found but cannot be opened: {e} (Windows: WinUSB driver with Zadig, or firmware ≥ 0x1000)"
                )
            })?;
            // X-Switch: configuration 2 (TX/RX), the others 1 (TX only) – only change it if needed
            let want = if pid == 0x0001 { 2 } else { 1 };
            if handle.active_configuration().map_or(true, |c| c != want) {
                let _ = handle.set_active_configuration(want);
            }
            let _ = handle.claim_interface(0);
            let rt = rusb::request_type(rusb::Direction::Out, rusb::RequestType::Vendor, rusb::Recipient::Interface);
            // DMX start code 0
            let _ = handle.write_control(rt, PEPERONI_TX_STARTCODE, 0, 0, &[], Duration::from_millis(50));
            let v = desc.device_version();
            let firmware = ((v.major() as u16) << 8) | ((v.minor() as u16) << 4) | v.sub_minor() as u16;
            return Ok(Self { handle, model, firmware });
        }
        Err(t("Kein Peperoni-Interface gefunden – angesteckt?", "No Peperoni interface found – plugged in?").into())
    }
}

impl Device for Peperoni {
    fn send(&mut self, frame: &[u8; DMX_SIZE]) -> Result<(), String> {
        // the control transfer works with every firmware (the faster bulk modes need certain ones)
        let rt = rusb::request_type(rusb::Direction::Out, rusb::RequestType::Vendor, rusb::Recipient::Interface);
        self.handle
            .write_control(rt, PEPERONI_TX_MEM, 0, 0, frame, Duration::from_millis(50))
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    fn name(&self) -> String {
        format!("Peperoni {}", self.model)
    }

    fn check(&self) -> Result<String, String> {
        Ok(tf!(
            "Peperoni {} – über USB erkannt (Firmware {:x})",
            "Peperoni {} – found on USB (firmware {:x})",
            self.model,
            self.firmware
        ))
    }
}

// ---------------------------------------------------------------------------
// Velleman K8062 – only with Velleman's own K8062D.dll (Windows), as in QLC+
// ---------------------------------------------------------------------------

#[cfg(windows)]
struct Velleman {
    _lib: libloading::Library,
    stop: unsafe extern "system" fn(),
    count: unsafe extern "system" fn(i32),
    set: unsafe extern "system" fn(i32, i32),
}

#[cfg(windows)]
impl Velleman {
    fn open() -> Result<Self, String> {
        // next to REAPER, in the PATH or in the config folder
        let mut tried = vec![std::path::PathBuf::from("K8062D.dll")];
        tried.push(crate::config::default_config_dir().join("K8062D.dll"));
        let mut last = String::new();
        for p in tried {
            // SAFETY: loading Velleman's driver DLL and looking up its documented functions
            match unsafe { libloading::Library::new(&p) } {
                Ok(lib) => unsafe {
                    let start = *lib.get::<unsafe extern "system" fn()>(b"StartDevice\0").map_err(|e| e.to_string())?;
                    let stop = *lib.get::<unsafe extern "system" fn()>(b"StopDevice\0").map_err(|e| e.to_string())?;
                    let count = *lib.get::<unsafe extern "system" fn(i32)>(b"SetChannelCount\0").map_err(|e| e.to_string())?;
                    let set = *lib.get::<unsafe extern "system" fn(i32, i32)>(b"SetData\0").map_err(|e| e.to_string())?;
                    start();
                    count(DMX_SIZE as i32);
                    return Ok(Self { _lib: lib, stop, count, set });
                },
                Err(e) => last = e.to_string(),
            }
        }
        Err(tf!(
            "K8062D.dll von Velleman nicht gefunden ({last}) – in den Konfig-Ordner oder neben REAPER legen",
            "Velleman's K8062D.dll not found ({last}) – put it into the config folder or next to REAPER"
        ))
    }
}

#[cfg(windows)]
impl Drop for Velleman {
    fn drop(&mut self) {
        // SAFETY: the library is still loaded (it is dropped after this)
        unsafe { (self.stop)() }
    }
}

#[cfg(windows)]
impl Device for Velleman {
    fn send(&mut self, frame: &[u8; DMX_SIZE]) -> Result<(), String> {
        // SAFETY: functions of the loaded DLL; channels count from 1
        unsafe {
            (self.count)(DMX_SIZE as i32);
            for (i, v) in frame.iter().enumerate() {
                (self.set)(i as i32 + 1, *v as i32);
            }
        }
        Ok(())
    }

    fn name(&self) -> String {
        "Velleman K8062".into()
    }

    fn check(&self) -> Result<String, String> {
        // the DLL can't tell whether the interface is plugged in
        Err(t("Velleman-DLL geladen – ob das Interface steckt, meldet sie nicht", "Velleman DLL loaded – it doesn't report whether the interface is plugged in").into())
    }
}

fn open(kind: &OutKind) -> Result<Box<dyn Device>, String> {
    Ok(match kind {
        OutKind::EnttecPro(p) => Box::new(EnttecPro::open(p)?),
        OutKind::OpenDmx(p) => Box::new(OpenDmx::open(p)?),
        OutKind::Udmx => Box::new(Udmx::open()?),
        OutKind::Peperoni => Box::new(Peperoni::open()?),
        #[cfg(windows)]
        OutKind::Velleman => Box::new(Velleman::open()?),
        #[cfg(not(windows))]
        OutKind::Velleman => {
            return Err(t("Velleman K8062 geht nur unter Windows (mit Vellemans K8062D.dll)", "Velleman K8062 only works on Windows (with Velleman's K8062D.dll)").into())
        }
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
    level: std::sync::atomic::AtomicU8,
    status: Mutex<String>,
}

/// How sure we are that the adapter works
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UsbLevel {
    /// device answered / identified
    Ok,
    /// port open, frames go out, but the device cannot be confirmed
    Warn,
    /// not open
    Error,
}

/// Status line of a USB output for the UI
#[derive(Clone, Debug)]
pub struct UsbStatus {
    pub kind: OutKind,
    pub level: UsbLevel,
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
                level: std::sync::atomic::AtomicU8::new(2),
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
                level: match slot.level.load(Relaxed) {
                    0 => UsbLevel::Ok,
                    1 => UsbLevel::Warn,
                    _ => UsbLevel::Error,
                },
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

fn set_status(slot: &Slot, level: UsbLevel, text: String) {
    slot.level.store(level as u8, Relaxed);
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
                    match d.check() {
                        Ok(info) => set_status(&slot, UsbLevel::Ok, info),
                        Err(warn) => set_status(&slot, UsbLevel::Warn, warn),
                    }
                    slot.changed.store(true, Relaxed);
                    dev = Some(d);
                }
                Err(e) => {
                    set_status(&slot, UsbLevel::Error, e);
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
                    set_status(
                        &slot,
                        UsbLevel::Error,
                        tf!("getrennt: {e}", "disconnected: {e}"),
                    );
                    dev = None;
                    retry = now + Duration::from_secs(1);
                    continue;
                }
            }
        }
        thread::sleep(Duration::from_millis(if d_continuous(&dev) {
            2
        } else {
            5
        }));
    }
}

fn d_continuous(dev: &Option<Box<dyn Device>>) -> bool {
    dev.as_ref().map_or(false, |d| d.continuous())
}
