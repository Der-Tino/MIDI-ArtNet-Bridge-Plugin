//! REAPER integration (CLAP only): find the track the plugin sits on and switch on
//! "Prevent anticipative FX" there, and detect whether the plugin is processed live.
//!
//! Background: REAPER renders tracks ahead of time (anticipative FX, 200 ms by default).
//! For audio that is invisible, but this plugin sends Art-Net the moment it is processed,
//! so the light would come early. REAPER's API lets a plugin set the track's performance
//! flags itself (`I_PERFFLAGS`, &2 = no anticipative FX).

use std::ffi::{c_char, c_int, c_void, CStr};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering::Relaxed};

use nih_plug::prelude::ReaperApi;

/// Track performance flag: no anticipative FX
const PERF_NO_ANTICIPATIVE: i32 = 2;

type GetContextFn = unsafe extern "C" fn(host: *const c_void, sel: c_int) -> *mut c_void;
type GetTrackValueFn = unsafe extern "C" fn(track: *mut c_void, parm: *const c_char) -> f64;
type SetTrackValueFn = unsafe extern "C" fn(track: *mut c_void, parm: *const c_char, val: f64) -> bool;
type IsRealtimeFn = unsafe extern "C" fn() -> c_int;

/// Live state as seen by the audio thread
pub const LIVE_UNKNOWN: u8 = 0;
pub const LIVE_YES: u8 = 1;
pub const LIVE_AHEAD: u8 = 2;

pub struct Reaper {
    api: ReaperApi,
    get_context: Option<GetContextFn>,
    get_value: Option<GetTrackValueFn>,
    set_value: Option<SetTrackValueFn>,
    is_realtime: Option<IsRealtimeFn>,
    /// last result of the audio-thread check while playing (LIVE_*)
    pub live: AtomicU8,
    /// the flag was switched on by the plugin at least once
    pub applied: AtomicBool,
}

// SAFETY: only function pointers and REAPER's host pointer, valid for the plugin's lifetime
unsafe impl Send for Reaper {}
unsafe impl Sync for Reaper {}

impl Reaper {
    pub fn new(api: ReaperApi) -> Self {
        // SAFETY: GetFunc returns either null or a function with the documented signature
        unsafe {
            Self {
                get_context: func(&api, c"clap_get_reaper_context"),
                get_value: func(&api, c"GetMediaTrackInfo_Value"),
                set_value: func(&api, c"SetMediaTrackInfo_Value"),
                is_realtime: func(&api, c"IsInRealTimeAudio"),
                api,
                live: AtomicU8::new(LIVE_UNKNOWN),
                applied: AtomicBool::new(false),
            }
        }
    }

    /// The track this instance sits on (null for item FX, monitoring FX or when unknown)
    fn track(&self) -> Option<*mut c_void> {
        let f = self.get_context?;
        // SAFETY: documented REAPER API (v6.80+), sel 1 = parent track
        let tr = unsafe { f(self.api.clap_host, 1) };
        (!tr.is_null()).then_some(tr)
    }

    /// Is "Prevent anticipative FX" on for our track? `None` if that can't be determined.
    /// Main thread only.
    pub fn prevents_anticipative(&self) -> Option<bool> {
        let tr = self.track()?;
        let get = self.get_value?;
        // SAFETY: valid track pointer from REAPER, NUL-terminated parameter name
        let flags = unsafe { get(tr, c"I_PERFFLAGS".as_ptr()) } as i32;
        Some(flags & PERF_NO_ANTICIPATIVE != 0)
    }

    /// Switch on "Prevent anticipative FX" for our track. Returns Ok(true) if it was changed,
    /// Ok(false) if it was already on. Main thread only.
    pub fn prevent_anticipative(&self) -> Result<bool, &'static str> {
        let tr = self.track().ok_or("no track")?;
        let (get, set) = (self.get_value.ok_or("no API")?, self.set_value.ok_or("no API")?);
        // SAFETY: valid track pointer from REAPER, NUL-terminated parameter name
        unsafe {
            let flags = get(tr, c"I_PERFFLAGS".as_ptr()) as i32;
            if flags & PERF_NO_ANTICIPATIVE != 0 {
                self.applied.store(true, Relaxed);
                return Ok(false);
            }
            if set(tr, c"I_PERFFLAGS".as_ptr(), (flags | PERF_NO_ANTICIPATIVE) as f64) {
                self.applied.store(true, Relaxed);
                Ok(true)
            } else {
                Err("REAPER refused")
            }
        }
    }

    /// Audio thread: remember whether this block is processed live (not rendered ahead).
    #[inline]
    pub fn check_live(&self) {
        if let Some(f) = self.is_realtime {
            // SAFETY: REAPER documents IsInRealTimeAudio for exactly this use
            let rt = unsafe { f() } != 0;
            self.live.store(if rt { LIVE_YES } else { LIVE_AHEAD }, Relaxed);
        }
    }
}

unsafe fn func<T: Copy>(api: &ReaperApi, name: &CStr) -> Option<T> {
    let p = (api.get_func)(name.as_ptr());
    if p.is_null() {
        None
    } else {
        debug_assert_eq!(std::mem::size_of::<T>(), std::mem::size_of::<*mut c_void>());
        Some(std::mem::transmute_copy::<*mut c_void, T>(&p))
    }
}
