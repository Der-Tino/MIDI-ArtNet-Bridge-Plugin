//! More network outputs besides Art-Net, all from the sender thread:
//!
//! - **E1.31 / sACN** (ANSI E1.31-2016): UDP port 5568, multicast 239.255.x.y or unicast.
//!   sACN universes start at 1 – our universe 0 is sACN universe 1.
//! - **OSC**: one message per changed channel, `/<universe>/dmx/<channel>` with a float 0–1
//!   (the same paths as QLC+'s OSC plugin: universe and channel counted from 0).
//! - **OLA** (Open Lighting Architecture): the daemon's web API on 127.0.0.1:9090
//!   (`POST /set_dmx`), from its own thread so a missing daemon never slows the sender.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddrV4, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::config::DMX_SIZE;

pub const SACN_PORT: u16 = 5568;
pub const SACN_LEN: usize = 126 + DMX_SIZE;
pub const OSC_DEFAULT_PORT: u16 = 9000;
pub const OLA_PORT: u16 = 9090;

/// sACN universe for one of ours (sACN counts from 1)
pub fn sacn_universe(uni: u16) -> u16 {
    uni.saturating_add(1).min(63999)
}

/// Multicast group of an sACN universe
pub fn sacn_multicast(sacn_uni: u16) -> Ipv4Addr {
    Ipv4Addr::new(239, 255, (sacn_uni >> 8) as u8, (sacn_uni & 0xFF) as u8)
}

/// A component ID for this plugin instance – random enough, the same for its lifetime
pub fn new_cid() -> [u8; 16] {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};
    let mut cid = [0u8; 16];
    for (i, chunk) in cid.chunks_mut(8).enumerate() {
        let mut h = DefaultHasher::new();
        std::time::SystemTime::now().hash(&mut h);
        std::process::id().hash(&mut h);
        (chunk.as_ptr() as usize).hash(&mut h);
        i.hash(&mut h);
        chunk.copy_from_slice(&h.finish().to_be_bytes());
    }
    // RFC 4122 version 4 / variant bits
    cid[6] = (cid[6] & 0x0F) | 0x40;
    cid[8] = (cid[8] & 0x3F) | 0x80;
    cid
}

/// The fixed part of an sACN data packet (everything but sequence, universe and data)
pub fn sacn_header(cid: &[u8; 16]) -> [u8; SACN_LEN] {
    let mut p = [0u8; SACN_LEN];
    let fl = |len: usize| (0x7000u16 | len as u16).to_be_bytes();
    // root layer
    p[0..2].copy_from_slice(&0x0010u16.to_be_bytes()); // preamble size
    p[4..16].copy_from_slice(b"ASC-E1.17\0\0\0");
    p[16..18].copy_from_slice(&fl(SACN_LEN - 16));
    p[18..22].copy_from_slice(&4u32.to_be_bytes()); // VECTOR_ROOT_E131_DATA
    p[22..38].copy_from_slice(cid);
    // framing layer
    p[38..40].copy_from_slice(&fl(SACN_LEN - 38));
    p[40..44].copy_from_slice(&2u32.to_be_bytes()); // VECTOR_E131_DATA_PACKET
    let name = b"MIDI ArtNet Bridge";
    p[44..44 + name.len()].copy_from_slice(name);
    p[108] = 100; // priority
    // DMP layer
    p[115..117].copy_from_slice(&fl(SACN_LEN - 115));
    p[117] = 0x02; // VECTOR_DMP_SET_PROPERTY
    p[118] = 0xA1; // address and data type
    p[121..123].copy_from_slice(&1u16.to_be_bytes()); // address increment
    p[123..125].copy_from_slice(&((DMX_SIZE + 1) as u16).to_be_bytes()); // values incl. start code
    p
}

/// Fill sequence, universe and the 512 values into a packet made by [`sacn_header`]
pub fn sacn_fill(p: &mut [u8; SACN_LEN], seq: u8, sacn_uni: u16, frame: &[u8; DMX_SIZE]) {
    p[111] = seq;
    p[113..115].copy_from_slice(&sacn_uni.to_be_bytes());
    p[125] = 0; // start code
    p[126..].copy_from_slice(frame);
}

/// One OSC message: `/<uni>/dmx/<ch>` with a float 0–1 (as QLC+ sends it)
pub fn osc_dmx(uni: u16, ch: usize, value: u8) -> Vec<u8> {
    let path = format!("/{uni}/dmx/{ch}");
    let mut m = path.into_bytes();
    // a string ends with at least one 0 and is padded to a multiple of 4
    let pad = 4 - m.len() % 4;
    m.extend(std::iter::repeat(0).take(pad));
    m.extend_from_slice(b",f\0\0");
    m.extend_from_slice(&(value as f32 / 255.0).to_be_bytes());
    m
}

// ---------------------------------------------------------------------------
// OLA
// ---------------------------------------------------------------------------

struct OlaShared {
    frames: Mutex<HashMap<u16, [u8; DMX_SIZE]>>,
    changed: AtomicBool,
    stop: AtomicBool,
    paused: AtomicBool,
    status: Mutex<(bool, String)>,
}

/// Sends to the OLA daemon from its own thread; the sender only hands over frames
pub struct Ola {
    sh: Arc<OlaShared>,
    handle: Option<JoinHandle<()>>,
}

impl Ola {
    pub fn start() -> Self {
        let sh = Arc::new(OlaShared {
            frames: Mutex::new(HashMap::new()),
            changed: AtomicBool::new(false),
            stop: AtomicBool::new(false),
            paused: AtomicBool::new(false),
            status: Mutex::new((false, crate::i18n::t("verbinde …", "connecting …").into())),
        });
        let s2 = sh.clone();
        let handle = thread::Builder::new().name("dmx-bridge-ola".into()).spawn(move || ola_worker(s2)).ok();
        Self { sh, handle }
    }

    pub fn set_frame(&self, uni: u16, frame: &[u8; DMX_SIZE]) {
        if let Ok(mut f) = self.sh.frames.lock() {
            if f.get(&uni) != Some(frame) {
                f.insert(uni, *frame);
                self.sh.changed.store(true, Relaxed);
            }
        }
    }

    pub fn set_paused(&self, paused: bool) {
        self.sh.paused.store(paused, Relaxed);
    }

    /// (works, text) for the status column
    pub fn status(&self) -> (bool, String) {
        self.sh.status.lock().map(|s| s.clone()).unwrap_or_default()
    }
}

impl Drop for Ola {
    fn drop(&mut self) {
        self.sh.stop.store(true, Relaxed);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn ola_post(uni: u16, frame: &[u8; DMX_SIZE]) -> Result<(), String> {
    let addr = SocketAddrV4::new(Ipv4Addr::LOCALHOST, OLA_PORT);
    let mut s = TcpStream::connect_timeout(&addr.into(), Duration::from_millis(200)).map_err(|e| e.to_string())?;
    s.set_write_timeout(Some(Duration::from_millis(300))).ok();
    s.set_read_timeout(Some(Duration::from_millis(300))).ok();
    let vals: Vec<String> = frame.iter().map(|v| v.to_string()).collect();
    let body = format!("u={uni}&d={}", vals.join(","));
    let req = format!(
        "POST /set_dmx HTTP/1.1\r\nHost: localhost:{OLA_PORT}\r\nContent-Type: application/x-www-form-urlencoded\r\n\
         Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    s.write_all(req.as_bytes()).map_err(|e| e.to_string())?;
    let mut head = [0u8; 64];
    let n = s.read(&mut head).map_err(|e| e.to_string())?;
    let line = String::from_utf8_lossy(&head[..n]);
    if line.starts_with("HTTP/1.1 200") || line.starts_with("HTTP/1.0 200") {
        Ok(())
    } else {
        Err(line.lines().next().unwrap_or("?").to_string())
    }
}

fn ola_worker(sh: Arc<OlaShared>) {
    let mut last: HashMap<u16, Instant> = HashMap::new();
    let mut retry = Instant::now();
    while !sh.stop.load(Relaxed) {
        let now = Instant::now();
        if sh.paused.load(Relaxed) || now < retry {
            thread::sleep(Duration::from_millis(20));
            continue;
        }
        let changed = sh.changed.swap(false, Relaxed);
        let frames: Vec<(u16, [u8; DMX_SIZE])> =
            sh.frames.lock().map(|f| f.iter().map(|(u, d)| (*u, *d)).collect()).unwrap_or_default();
        for (uni, frame) in frames {
            // on change, plus once a second
            let due = changed || last.get(&uni).map_or(true, |t| now.duration_since(*t) >= Duration::from_secs(1));
            if !due {
                continue;
            }
            match ola_post(uni, &frame) {
                Ok(()) => {
                    last.insert(uni, now);
                    if let Ok(mut s) = sh.status.lock() {
                        *s = (true, crate::i18n::t("OLA antwortet", "OLA answers").into());
                    }
                }
                Err(e) => {
                    if let Ok(mut s) = sh.status.lock() {
                        *s = (
                            false,
                            crate::tf!(
                                "OLA nicht erreichbar ({e}) – läuft olad auf diesem Rechner?",
                                "OLA not reachable ({e}) – is olad running on this computer?"
                            ),
                        );
                    }
                    retry = now + Duration::from_secs(2);
                    sh.changed.store(true, Relaxed);
                    break;
                }
            }
        }
        thread::sleep(Duration::from_millis(23));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sacn_layout() {
        let cid = [7u8; 16];
        let mut p = sacn_header(&cid);
        let mut frame = [0u8; DMX_SIZE];
        frame[0] = 255;
        sacn_fill(&mut p, 9, sacn_universe(0), &frame);
        assert_eq!(p.len(), 638);
        assert_eq!(&p[16..18], &[0x72, 0x6e]);
        assert_eq!(&p[38..40], &[0x72, 0x58]);
        assert_eq!(&p[115..117], &[0x72, 0x0b]);
        assert_eq!(&p[113..115], &[0, 1]);
        assert_eq!(p[126], 255);
        assert_eq!(sacn_multicast(1), Ipv4Addr::new(239, 255, 0, 1));
    }

    #[test]
    fn osc_message() {
        let m = osc_dmx(0, 1, 255);
        assert_eq!(&m[..12], b"/0/dmx/1\0\0\0\0");
        assert_eq!(m.len() % 4, 0);
        assert_eq!(&m[m.len() - 4..], &1.0f32.to_be_bytes());
    }
}
