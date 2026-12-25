//! Art-Net monitor: listens on UDP 6454 and records every ArtDmx packet per sender and universe.
//!
//! Runs only while the monitor tab is open (plus a few seconds). The port is opened with
//! SO_REUSEADDR so that other Art-Net software on this computer can keep using it. What the
//! computer sees: broadcast packets and packets addressed to this computer – unicast between
//! other devices does not reach it.

use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use crate::config::DMX_SIZE;
use crate::i18n::t;
use crate::tf;

/// One sender on one universe
#[derive(Clone)]
pub struct Source {
    pub ip: Ipv4Addr,
    /// UDP port it sends from: two programs on one PC share the IP, not the port
    pub port: u16,
    /// 15-bit Art-Net port address (net · subnet · universe)
    pub universe: u16,
    pub data: [u8; DMX_SIZE],
    pub len: usize,
    /// memory: channel was above 0 at least once since the list / memory was cleared
    pub seen: [bool; DMX_SIZE],
    pub packets: u64,
    pub last: Instant,
    /// packets per second, updated once a second
    pub rate: f32,
    win_start: Instant,
    win_count: u32,
}

impl Source {
    /// sent something in the last two seconds
    pub fn active(&self) -> bool {
        self.last.elapsed() < Duration::from_secs(2)
    }
}

/// The bridge's own output appears as a source with this address
pub const INTERNAL_IP: Ipv4Addr = Ipv4Addr::UNSPECIFIED;

/// memory for the internal source (per universe)
fn internal_seen() -> &'static Mutex<std::collections::HashMap<u16, [bool; DMX_SIZE]>> {
    static S: OnceLock<Mutex<std::collections::HashMap<u16, [bool; DMX_SIZE]>>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(std::collections::HashMap::new()))
}

/// What this bridge sends on a universe, as a monitor source (works for unicast and USB too)
pub fn internal_source(universe: u16, data: [u8; DMX_SIZE]) -> Source {
    let now = Instant::now();
    let mut seen = [false; DMX_SIZE];
    if let Ok(mut m) = internal_seen().lock() {
        let e = m.entry(universe).or_insert([false; DMX_SIZE]);
        for (i, v) in data.iter().enumerate() {
            if *v > 0 {
                e[i] = true;
            }
        }
        seen = *e;
    }
    Source {
        ip: INTERNAL_IP,
        port: 0,
        universe,
        data,
        len: DMX_SIZE,
        seen,
        packets: 0,
        last: now,
        rate: 0.0,
        win_start: now,
        win_count: 0,
    }
}

#[derive(Default)]
pub struct Monitor {
    pub sources: Mutex<Vec<Source>>,
    pub error: Mutex<Option<String>>,
    pub local_ips: Mutex<Vec<Ipv4Addr>>,
    running: AtomicBool,
    last_view_ms: AtomicU64,
    /// diagnostics: all UDP packets on 6454 / of them ArtDmx
    pub rx_packets: AtomicU64,
    pub rx_dmx: AtomicU64,
}

fn now_ms() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64
}

fn global() -> &'static Arc<Monitor> {
    static M: OnceLock<Arc<Monitor>> = OnceLock::new();
    M.get_or_init(|| Arc::new(Monitor::default()))
}

/// "Run in background": keep listening and remembering (MEMORY) while the monitor is not shown.
/// Off by default – a stage laptop should not spend anything on it.
static BACKGROUND: AtomicBool = AtomicBool::new(false);

pub fn set_background(on: bool) {
    BACKGROUND.store(on, Relaxed);
}

pub fn background() -> bool {
    BACKGROUND.load(Relaxed)
}

/// Called by the sender with every frame it computes, only in background mode: remembers which
/// of the bridge's own channels were above 0 (a yes/no per channel, nothing else)
pub fn note_internal(universe: u16, data: &[u8; DMX_SIZE]) {
    if let Ok(mut m) = internal_seen().lock() {
        let e = m.entry(universe).or_insert([false; DMX_SIZE]);
        for (s, v) in e.iter_mut().zip(data.iter()) {
            *s |= *v > 0;
        }
    }
}

/// Call every frame while the monitor is visible: starts the listener if needed
pub fn touch() -> Arc<Monitor> {
    let m = global().clone();
    m.last_view_ms.store(now_ms(), Relaxed);
    if !crate::bg::stopping() && !m.running.swap(true, Relaxed) {
        let m2 = m.clone();
        if !crate::bg::spawn("dmx-bridge-monitor", move || listen(m2)) {
            m.running.store(false, Relaxed);
        }
    }
    m
}

/// Forget which channels were used (memory)
pub fn clear_memory() {
    if let Ok(mut m) = internal_seen().lock() {
        m.clear();
    }
    if let Ok(mut s) = global().sources.lock() {
        for x in s.iter_mut() {
            x.seen = [false; DMX_SIZE];
        }
    }
}

pub fn clear() {
    if let Ok(mut s) = global().sources.lock() {
        s.clear();
    }
}

fn bind() -> Result<UdpSocket, String> {
    use socket2::{Domain, Protocol, Socket, Type};
    let s = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP)).map_err(|e| e.to_string())?;
    let _ = s.set_reuse_address(true);
    let _ = s.set_broadcast(true);
    let addr: SocketAddr = SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 6454).into();
    s.bind(&addr.into()).map_err(|e| {
        tf!(
            "Port 6454 lässt sich nicht öffnen ({e}) – blockiert ein anderes Programm ihn exklusiv?",
            "Cannot open port 6454 ({e}) – does another program hold it exclusively?"
        )
    })?;
    let u: UdpSocket = s.into();
    u.set_read_timeout(Some(Duration::from_millis(250))).map_err(|e| e.to_string())?;
    Ok(u)
}

fn listen(m: Arc<Monitor>) {
    let sock = match bind() {
        Ok(s) => {
            if let Ok(mut e) = m.error.lock() {
                *e = None;
            }
            s
        }
        Err(e) => {
            if let Ok(mut g) = m.error.lock() {
                *g = Some(e);
            }
            // try again on the next touch after a pause
            crate::bg::sleep(Duration::from_secs(2));
            m.running.store(false, Relaxed);
            return;
        }
    };
    // own addresses, to mark packets from this computer
    let mut own: Vec<Ipv4Addr> = vec![Ipv4Addr::LOCALHOST];
    if let Some(ip) = crate::artnet::local_ip_for(Ipv4Addr::BROADCAST) {
        own.push(ip);
    }
    if let Ok(mut g) = m.local_ips.lock() {
        *g = own;
    }

    let mut buf = [0u8; 1024];
    loop {
        // without "run in background" the listener stops 10 s after the monitor was last shown
        if crate::bg::stopping() || (!background() && now_ms().saturating_sub(m.last_view_ms.load(Relaxed)) > 10_000) {
            break;
        }
        let (n, from) = match sock.recv_from(&mut buf) {
            Ok(x) => x,
            Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {
                tick_rates(&m);
                continue;
            }
            Err(_) => {
                thread::sleep(Duration::from_millis(50));
                continue;
            }
        };
        let SocketAddr::V4(from) = from else { continue };
        m.rx_packets.fetch_add(1, Relaxed);
        if let Some((universe, data)) = parse_dmx(&buf[..n]) {
            m.rx_dmx.fetch_add(1, Relaxed);
            record(&m, *from.ip(), from.port(), universe, data);
        }
        tick_rates(&m);
    }
    m.running.store(false, Relaxed);
}

/// ArtDmx (OpCode 0x5000): returns (port address, DMX data)
fn parse_dmx(p: &[u8]) -> Option<(u16, &[u8])> {
    if p.len() < 18 || &p[..8] != b"Art-Net\0" || p[8] != 0x00 || p[9] != 0x50 {
        return None;
    }
    let universe = (p[14] as u16) | ((p[15] as u16 & 0x7F) << 8);
    let len = ((p[16] as usize) << 8 | p[17] as usize).min(DMX_SIZE);
    let end = (18 + len).min(p.len());
    Some((universe, &p[18..end]))
}

fn record(m: &Monitor, ip: Ipv4Addr, port: u16, universe: u16, data: &[u8]) {
    let Ok(mut v) = m.sources.lock() else { return };
    let now = Instant::now();
    let s = match v.iter_mut().position(|s| s.ip == ip && s.port == port && s.universe == universe) {
        Some(i) => &mut v[i],
        None => {
            v.push(Source {
                ip,
                port,
                universe,
                data: [0; DMX_SIZE],
                len: 0,
                seen: [false; DMX_SIZE],
                packets: 0,
                last: now,
                rate: 0.0,
                win_start: now,
                win_count: 0,
            });
            v.sort_by_key(|s| (s.universe, s.ip, s.port));
            let i = v.iter().position(|s| s.ip == ip && s.port == port && s.universe == universe).unwrap_or(0);
            &mut v[i]
        }
    };
    s.data = [0; DMX_SIZE];
    s.data[..data.len()].copy_from_slice(data);
    for (i, v) in data.iter().enumerate() {
        if *v > 0 {
            s.seen[i] = true;
        }
    }
    s.len = data.len();
    s.packets += 1;
    s.last = now;
    s.win_count += 1;
}

fn tick_rates(m: &Monitor) {
    let Ok(mut v) = m.sources.lock() else { return };
    let now = Instant::now();
    for s in v.iter_mut() {
        let el = now.duration_since(s.win_start).as_secs_f32();
        if el >= 1.0 {
            s.rate = s.win_count as f32 / el;
            s.win_count = 0;
            s.win_start = now;
        }
    }
    // forget senders that went quiet a minute ago – in background mode they stay, with their memory
    if !background() {
        v.retain(|s| s.last.elapsed() < Duration::from_secs(60));
    }
}

fn own_ports() -> &'static Mutex<Vec<u16>> {
    static P: OnceLock<Mutex<Vec<u16>>> = OnceLock::new();
    P.get_or_init(|| Mutex::new(Vec::new()))
}

/// A send socket of this plugin (any instance in this host)
pub fn add_own_port(port: u16) {
    if let Ok(mut v) = own_ports().lock() {
        if !v.contains(&port) {
            v.push(port);
        }
    }
}

/// Sent by this plugin (not by another program on the same PC)
pub fn is_own_port(port: u16) -> bool {
    own_ports().lock().map(|v| v.contains(&port)).unwrap_or(false)
}

/// "dieser PC" marker
pub fn is_own(m: &Monitor, ip: Ipv4Addr) -> bool {
    m.local_ips.lock().map(|g| g.contains(&ip)).unwrap_or(false)
}

/// Universe as Net:Sub:Uni plus the plain number
pub fn universe_label(u: u16) -> String {
    u.to_string()
}

/// Net / sub-net / universe of an Art-Net port address – for the tooltip only
pub fn universe_detail(u: u16) -> String {
    tf!(
        "Art-Net-Adresse: Net {} · Sub-Net {} · Universum {} (Port-Adresse {u})",
        "Art-Net address: net {} · sub-net {} · universe {} (port address {u})",
        u >> 8,
        (u >> 4) & 0x0F,
        u & 0x0F
    )
}

/// Status line: packets per second on port 6454. Anything that is not ArtDmx (ArtPoll,
/// ArtPollReply, ArtSync …) is counted apart so it is clear why the numbers can differ.
pub fn listening_text(m: &Monitor, rate: f32, dmx_rate: f32) -> String {
    match m.error.lock().ok().and_then(|g| g.clone()) {
        Some(e) => e,
        None => {
            let other = (rate - dmx_rate).max(0.0);
            let mut t = tf!(
                "lauscht auf UDP-Port 6454 · {:.0} DMX-Pakete/s",
                "listening on UDP port 6454 · {:.0} DMX packets/s",
                dmx_rate
            );
            if other >= 0.5 {
                t.push_str(&tf!(
                    " (+{:.0}/s andere, z. B. ArtPoll)",
                    " (+{:.0}/s other, e.g. ArtPoll)",
                    other
                ));
            }
            t
        }
    }
}
