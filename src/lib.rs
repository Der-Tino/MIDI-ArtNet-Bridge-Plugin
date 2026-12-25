//! Tino MIDI2DMX (formerly MIDI ArtNet Bridge) – MIDI-Noten in Reaper direkt als DMX über Art-Net.
//!
//! MIDI-Kanal → Universum + Block (je 128 Slots, wie die X32-Input-Blocks)
//! Note n      → Slot n im Block
//! Velocity    → DMX-Wert (1–127 → 2–255), Note-Off → Ruhewert
//! CC n        → Slot n, Wert dauerhaft (für Fades per CC-Lane)
//! Poly-AT     → Wert einer gehaltenen Note ändern

use nih_plug::prelude::*;
use nih_plug_egui::EguiState;
use std::num::NonZeroU32;
use std::sync::{Arc, RwLock};

mod artnet;
mod bg;
mod config;
mod editor;
pub mod i18n;
mod reaper;
mod usb;
mod update;
mod qlc_import;
mod inflate;
mod library;
mod monitor;
mod netout;
mod pdf;
mod preview;
mod qxf;
mod shared;
mod skin;

use shared::Shared;

pub struct DmxBridge {
    params: Arc<BridgeParams>,
    shared: Arc<Shared>,
    sender: Option<artnet::Sender>,
    /// parameter values last passed on to `shared` (output, blackout, master)
    seen: (bool, bool, f32),
}

#[derive(Params)]
pub struct BridgeParams {
    #[persist = "editor-state"]
    pub editor_state: Arc<EguiState>,

    /// leer = Standardordner (Dokumente/Der-Tino/MIDI2DMX)
    #[persist = "config-dir"]
    pub config_dir: RwLock<String>,

    /// aktiver Patch dieser Instanz ("" = patch.txt, sonst patches/<name>.txt)
    #[persist = "patch-name"]
    pub patch_name: RwLock<String>,

    /// wirkt auf alle Dimmer-/Farbkanäle, automatisierbar
    #[id = "master"]
    pub master: FloatParam,

    #[id = "blackout"]
    pub blackout: BoolParam,

    /// aus = gar nichts senden (z. B. wenn ein Lichtpult übernimmt)
    #[id = "output"]
    pub output_enabled: BoolParam,

    /// the host's bypass: while on, nothing is sent (like Output off)
    #[id = "bypass"]
    pub bypass: BoolParam,
}

impl Default for BridgeParams {
    fn default() -> Self {
        Self {
            editor_state: {
                let (w, h) = editor::window_size(1.0, config::DEFAULT_WINDOW);
                EguiState::from_size(w, h)
            },
            config_dir: RwLock::new(String::new()),
            patch_name: RwLock::new(String::new()),
            master: FloatParam::new("Master", 1.0, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_unit("%")
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage()),
            blackout: BoolParam::new("Blackout", false),
            output_enabled: BoolParam::new("Art-Net Ausgabe", true),
            bypass: BoolParam::new("Bypass", false).make_bypass(),
        }
    }
}

impl Default for DmxBridge {
    fn default() -> Self {
        bg::instance_created();
        Self {
            params: Arc::new(BridgeParams::default()),
            shared: Arc::new(Shared::default()),
            sender: None,
            seen: (true, false, 1.0),
        }
    }
}

impl Drop for DmxBridge {
    fn drop(&mut self) {
        // own sender thread first (joined by its Drop), then the shared background threads
        self.sender = None;
        bg::instance_dropped();
    }
}

impl Plugin for DmxBridge {
    // shown in the host; CLAP_ID / VST3_CLASS_ID below stay the same so old projects keep loading
    const NAME: &'static str = "MIDI2DMX";
    const VENDOR: &'static str = "Der-Tino";
    const URL: &'static str = "";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    // Audio wird unverändert durchgereicht; das Plugin sitzt auf einer MIDI-Spur.
    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[AudioIOLayout {
        main_input_channels: NonZeroU32::new(2),
        main_output_channels: NonZeroU32::new(2),
        ..AudioIOLayout::const_default()
    }];

    const MIDI_INPUT: MidiConfig = MidiConfig::MidiCCs;
    const MIDI_OUTPUT: MidiConfig = MidiConfig::None;
    const SAMPLE_ACCURATE_AUTOMATION: bool = false;

    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Box<dyn Editor>> {
        // Größe (Zoom) aus oberflaeche.txt schon vor dem ersten Öffnen setzen,
        // damit das Fenster direkt in der richtigen Größe aufgeht.
        let prefs = config::read_ui_prefs(&artnet::effective_dir(&self.params));
        i18n::set_english(prefs.english);
        nih_plug_egui::set_ui_zoom(editor::zoom_for(prefs.scale));
        self.params
            .editor_state
            .set_size(editor::window_size(prefs.scale, prefs.window));
        editor::allow_host_resize(&self.params, prefs.scale);
        editor::create(self.params.clone(), self.shared.clone())
    }

    fn initialize(
        &mut self,
        _audio_io_layout: &AudioIOLayout,
        _buffer_config: &BufferConfig,
        context: &mut impl InitContext<Self>,
    ) -> bool {
        // REAPER (CLAP): switch on "Prevent anticipative FX" for our track, so the light
        // isn't sent up to 200 ms early (can be turned off under Settings → REAPER)
        if let Some(api) = context.reaper_api() {
            let _ = self.shared.reaper.set(reaper::Reaper::new(api));
        }
        if let Some(r) = self.shared.reaper.get() {
            if config::read_ui_prefs(&artnet::effective_dir(&self.params)).reaper_prevent_anticipative {
                let _ = r.prevent_anticipative();
            }
        }
        // the project's saved switch positions are loaded now: take them over
        self.seen = (self.params.output_enabled.value(), self.params.blackout.value(), self.params.master.value());
        self.shared.out_on.store(self.seen.0, std::sync::atomic::Ordering::Relaxed);
        self.shared.blackout_on.store(self.seen.1, std::sync::atomic::Ordering::Relaxed);
        self.shared.set_master(self.seen.2);
        self.shared.bypassed.store(self.params.bypass.value(), std::sync::atomic::Ordering::Relaxed);
        // Projekt-State (Konfig-Ordner) ist jetzt geladen → neu einlesen
        self.shared
            .reload_request
            .store(true, std::sync::atomic::Ordering::Relaxed);
        if self.sender.is_none() {
            self.sender = Some(artnet::Sender::start(
                self.shared.clone(),
                self.params.clone(),
            ));
        }
        true
    }

    fn process(
        &mut self,
        _buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        // host automation / parameter changes → the live switches (only when they really change,
        // so a click in the window isn't undone by a stale parameter)
        {
            use std::sync::atomic::Ordering::Relaxed;
            let now = (self.params.output_enabled.value(), self.params.blackout.value(), self.params.master.value());
            if now.0 != self.seen.0 {
                self.shared.out_on.store(now.0, Relaxed);
            }
            if now.1 != self.seen.1 {
                self.shared.blackout_on.store(now.1, Relaxed);
            }
            if now.2 != self.seen.2 {
                self.shared.set_master(now.2);
            }
            self.seen = now;
            // bypass straight from the host: nothing goes out while it is on
            self.shared.bypassed.store(self.params.bypass.value(), Relaxed);
        }
        if context.transport().playing {
            if let Some(r) = self.shared.reaper.get() {
                r.check_live();
            }
        }
        while let Some(event) = context.next_event() {
            match event {
                NoteEvent::NoteOn {
                    channel,
                    note,
                    velocity,
                    ..
                } => self.shared.note_on(channel, note, velocity),
                NoteEvent::NoteOff { channel, note, .. } => self.shared.note_off(channel, note),
                NoteEvent::PolyPressure {
                    channel,
                    note,
                    pressure,
                    ..
                } => self.shared.pressure(channel, note, pressure),
                NoteEvent::MidiCC {
                    channel, cc, value, ..
                } => self.shared.cc(channel, cc, value),
                _ => {}
            }
        }
        ProcessStatus::KeepAlive
    }
}

impl ClapPlugin for DmxBridge {
    const CLAP_ID: &'static str = "de.dmx-node.dmx-bridge";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("MIDI-Noten als DMX über Art-Net, Fixtures per Textdatei");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[ClapFeature::AudioEffect, ClapFeature::Utility];
}

impl Vst3Plugin for DmxBridge {
    const VST3_CLASS_ID: [u8; 16] = *b"DmxBridgeArtNet2";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Tools];
}

nih_export_clap!(DmxBridge);
nih_export_vst3!(DmxBridge);
