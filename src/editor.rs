//! GUI: live preview, patch editor, fixture editor, QLC+ library, settings.
//! All texts are bilingual (German/English) via `t()` / `tf!`.

use std::path::Path;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::Arc;

use nih_plug::prelude::*;
use nih_plug_egui::egui::{self, Color32, RichText};
use nih_plug_egui::create_egui_editor;

use crate::artnet;
use crate::config::{
    self, Capability, ChanKind, Effect, FixtureChannel, FixtureType, Level, MidiTarget, NoteFmt,
    OutKind, OutputCfg, PatchEntry, PatchedFixture, Settings, Show, TileInfo, TypeInfo, UiPrefs, BLOCK_SIZE,
    UI_SCALES,
};
use crate::i18n::{self, t};
use crate::library;
use crate::preview;
use crate::qxf;
use crate::shared::{self, Shared, MAX_BUFS};
use crate::skin;
use crate::tf;
use crate::BridgeParams;

/// egui is small by default – "100 %" corresponds to zoom 1.25
pub const ZOOM_BASE: f32 = 1.25;

/// Zoom for a size preset (0.5 … 2.0)
pub fn zoom_for(scale: f32) -> f32 {
    scale * ZOOM_BASE
}

/// Window size (logical pixels) for a size preset and a layout size in points
pub fn window_size(scale: f32, points: (f32, f32)) -> (u32, u32) {
    let z = zoom_for(scale);
    ((points.0 * z).round() as u32, (points.1 * z).round() as u32)
}

/// Let the host resize the window too (Reaper: drag the FX window's edge)
pub fn allow_host_resize(params: &BridgeParams, scale: f32) {
    params
        .editor_state
        .set_host_resizable(true, window_size(scale, config::MIN_WINDOW));
}

const RED: Color32 = Color32::from_rgb(235, 90, 80);
const YELLOW: Color32 = Color32::from_rgb(235, 195, 70);
const GREEN: Color32 = Color32::from_rgb(100, 205, 120);
/// Plain information (DMX range, MIDI notes) – yellow stays for changes and overrides
/// info colour (addresses, notes, "My Fixtures"): warm sand – no blue next to the amber look
const INFO: Color32 = Color32::from_rgb(0xE3, 0xC9, 0x8F);
/// slightly lighter background for the stage
const STAGE_BG: Color32 = Color32::from_rgb(44, 44, 48);

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Tab {
    #[default]
    Live,
    Patch,
    Fixtures,
    Library,
    Monitor,
    Settings,
}

/// Working copy of a text fixture in the editor
#[derive(Clone)]
struct FxEdit {
    id: String,
    name: String,
    channels: Vec<FixtureChannel>,
    open_caps: Vec<bool>,
    /// state when loaded/saved – to detect unsaved changes
    base: Option<(String, Vec<FixtureChannel>)>,
}

impl FxEdit {
    fn dirty(&self) -> bool {
        match &self.base {
            Some((n, c)) => *n != self.name || *c != self.channels,
            None => true,
        }
    }
}

/// What the test button is held for
#[derive(Clone, Copy, PartialEq, Eq)]
enum TestTarget {
    All,
    /// index into show.fixtures
    Fixture(usize),
}

#[derive(Default)]
struct UiState {
    tab: Tab,
    /// test buttons are live only while armed
    test_armed: bool,
    /// "Test hold": test buttons latch instead of acting only while held
    test_hold: bool,
    /// latched test targets (hold mode)
    test_latched: Vec<TestTarget>,
    /// test-only fader values per (fixture index, channel): set with the fader, 0 or Max while
    /// test mode is on; they go away with it (the normal overrides stay untouched underneath)
    test_set: std::collections::HashMap<(usize, usize), u8>,
    /// per (fixture name, channel index): goes to 255 in the test; missing = by channel type
    test_sel: std::collections::HashMap<(String, usize), bool>,
    /// config folder test.txt was read from
    test_sel_dir: Option<std::path::PathBuf>,
    /// Art-Net monitor: selected (sender, universe)
    mon_sel: Option<(std::net::Ipv4Addr, u16)>,
    /// fixture editor works on an own copy made from patch line .0 (fixture .1); once saved
    /// as .2 the line uses the copy
    fx_retarget: Option<(usize, String, String)>,
    /// patch lines (by name) whose note matrix is in „custom notes“ mode
    notes_edit: std::collections::HashSet<String>,
    /// last removed patch line (patch name, index, line) – for “Undo”
    patch_removed: Option<(String, usize, PatchEntry)>,
    /// since when (ui time) the monitor has been listening without any packet from the network
    mon_quiet_since: f64,
    /// monitor: highlight channels that were used (memory)
    /// memory is on unless switched off (MEMORY button latched by default)
    mon_memory_off: bool,
    /// scope: channel selected with the big knob (0-based) and the knob's drag remainder
    mon_ch: usize,
    mon_knob_acc: f32,
    mon_src_acc: f32,
    /// a scope knob is under the mouse: the page must not scroll with the wheel
    wheel_lock: bool,
    /// monitor receive rate (packets per second, all / ArtDmx)
    mon_rx: (u64, u64, f64, f32, f32),
    /// scope power fade 0..1 (tube warms up / goes dark)
    mon_power_lvl: f32,
    /// TRACE: CH/DIV zoom step (0 = all 512 … 5 = 16 channels), POSITION block, drag remainders
    mon_zoom: usize,
    mon_block: usize,
    mon_zoom_acc: f32,
    mon_pos_acc: f32,
    /// TRACE afterglow: each channel's previous level and how bright its fading line still is,
    /// for the source in `mon_trace_key`
    mon_trace_prev: Vec<u8>,
    mon_trace_ghost: Vec<(u8, f32)>,
    mon_trace_key: (u32, u16),
    /// Patch tab windows: add a custom device, add from the library, address plan
    add_win: bool,
    /// the add window picks a fixture for this patch line instead of adding a device
    replace_fx: Option<usize>,
    /// the library is drawn inside the add window right now
    lib_in_win: bool,
    add_query: String,
    plan_open: bool,
    /// search in the Custom Fixtures picker
    fx_query: String,
    /// QLC+ import window open
    qlc_win: bool,
    /// add-device window: 0 mine, 1 templates, 2 library
    add_tab: u8,
    /// folder field for the selected own fixture
    fx_folder: String,
    /// phosphor afterglow per (sender, universe)
    mon_glow: std::collections::HashMap<(std::net::Ipv4Addr, u16), Vec<f32>>,
    initialized: bool,
    info: Option<(bool, String)>,
    dir_edit: String,

    rate_t: f64,
    rate_pkts: u64,
    rate: f32,
    /// unsaved patch changes survive closing the plugin: drafts/<patch>.dmxpatch
    draft_checked: Option<String>,
    /// group manager window, and groups that have no device yet (name, stage place)
    groups_win: bool,
    extra_groups: Vec<(String, u8)>,
    draft_last: Option<Vec<PatchEntry>>,
    draft_t: f64,
    draft_restored: bool,
    /// skin whose colours are set in egui right now
    skin_applied: bool,
    /// MIDI lamp: event count seen last frame, and when the last new event came
    midi_seen: u32,
    midi_flash: f64,

    show_ptr: usize,
    prefs: UiPrefs,
    /// prefs changed somewhere without access to params → save after the frame
    prefs_dirty: bool,
    /// window size (points) currently being dragged with the grip
    dragging: Option<(f32, f32)>,
    /// time when the window size last changed (saved once it is stable)
    size_changed_at: Option<f64>,
    /// strobe calculator: (device, channel) → wanted frequency in Hz
    strobe_target: std::collections::HashMap<(usize, usize), f32>,

    patch: Vec<PatchEntry>,
    patch_base: Vec<PatchEntry>,

    settings: Option<Settings>,
    settings_base: Option<Settings>,
    ip_text: String,

    fx_sel: Option<String>,
    /// custom fixture whose deletion awaits confirmation (file name)
    fx_confirm_delete: Option<String>,
    /// fixture chosen for "+ Add device" in the patch tab
    add_fx: Option<String>,

    patch_list: Vec<String>,
    patch_list_t: f64,
    patch_new_name: String,
    patch_confirm_delete: bool,

    // groups of the active patch (edited together with the patch)
    groups: Vec<config::Group>,
    groups_base: Vec<config::Group>,
    /// patch line whose channel dialog is open
    /// patch lines (by name) whose channel list is expanded
    patch_open: std::collections::HashSet<String>,

    // QLC+ import
    qlc_path: String,
    qlc_found: Vec<std::path::PathBuf>,
    qlc_scanned: bool,
    qlc_report: Vec<String>,

    // outputs
    usb_ports: Vec<crate::usb::PortInfo>,
    usb_ports_t: f64,
    out_ip: std::collections::HashMap<u16, String>,
    fx_edit: Option<FxEdit>,
    new_fx_name: String,
    qxf_copy_mode: usize,

    lib_query: String,
    lib_last_query: Option<String>,
    lib_hits: Vec<(usize, Vec<usize>)>,
    lib_sel: Option<usize>,
    lib_parsed: Option<(usize, Result<FixtureType, String>)>,
    lib_mode: usize,
    lib_name: String,
    lib_universe: u16,
    lib_address: u16,
    lib_count: usize,
}

pub fn create(params: Arc<BridgeParams>, shared: Arc<Shared>) -> Option<Box<dyn Editor>> {
    let egui_state = params.editor_state.clone();
    create_egui_editor(
        egui_state,
        UiState::default(),
        |ctx: &egui::Context, _st: &mut UiState| {
            // Ubuntu-Light (default) lacks e.g. arrows → Hack as fallback font
            let mut fonts = egui::FontDefinitions::default();
            if let Some(list) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
                list.push("Hack".to_owned());
            }
            // Space Grotesk Bold (SIL OFL 1.1) for the wordmark only
            fonts.font_data.insert(
                "SpaceGrotesk".to_owned(),
                Arc::new(egui::FontData::from_static(include_bytes!(
                    "../assets/fonts/SpaceGrotesk-Bold.ttf"
                ))),
            );
            fonts.families.insert(
                egui::FontFamily::Name(BRAND_FONT.into()),
                vec!["SpaceGrotesk".to_owned(), "Hack".to_owned()],
            );
            // Share Tech Mono (SIL OFL 1.1): what the beam writes on the scope screen
            fonts.font_data.insert(
                "ShareTechMono".to_owned(),
                Arc::new(egui::FontData::from_static(include_bytes!("../assets/fonts/ShareTechMono-Regular.ttf"))),
            );
            fonts.families.insert(
                egui::FontFamily::Name(SCOPE_FONT.into()),
                vec!["ShareTechMono".to_owned(), "Hack".to_owned()],
            );
            // Fira Sans SemiBold (SIL OFL 1.1, Latin subset): the labels on the keys
            fonts.font_data.insert(
                "FiraSemiBold".to_owned(),
                Arc::new(egui::FontData::from_static(include_bytes!("../assets/fonts/FiraSans-SemiBold.ttf"))),
            );
            // the symbols (▲ ♥ ✏ …) come from the usual fonts behind it
            let mut keys = vec!["FiraSemiBold".to_owned()];
            keys.extend(fonts.families.get(&egui::FontFamily::Proportional).cloned().unwrap_or_default());
            fonts.families.insert(egui::FontFamily::Name(skin::KEY_FONT.into()), keys);
            ctx.set_fonts(fonts);
        },
        move |ctx: &egui::Context, setter: &ParamSetter, st: &mut UiState| {
            // live values change all the time, but 30 frames a second are plenty: the window
            // never runs the GPU flat out next to the DAW (input still repaints at once)
            ctx.request_repaint_after(std::time::Duration::from_millis(33));
            let now = ctx.input(|i| i.time);

            if !st.initialized {
                st.prefs = config::read_ui_prefs(&artnet::effective_dir(&params));
                i18n::set_english(st.prefs.english);
                request_window(&params, &st.prefs);
                st.dir_edit = artnet::effective_dir(&params).display().to_string();
                st.rate_t = now;
                st.rate_pkts = shared.packets_sent.load(Relaxed);
                st.lib_count = 1;
                st.initialized = true;
                // the scope starts at 4 channels per division: you see at once what the trace does
                st.mon_zoom = 4;
            }
            // colours and edges of the chosen skin (readable on a dark stage in every skin)
            if !st.skin_applied {
                skin::apply(ctx);
                st.skin_applied = true;
            }

            // packet rate instead of a counter
            if now - st.rate_t >= 1.0 {
                let p = shared.packets_sent.load(Relaxed);
                st.rate = (p.saturating_sub(st.rate_pkts)) as f32 / (now - st.rate_t) as f32;
                st.rate_pkts = p;
                st.rate_t = now;
            }

            let show: Option<Arc<Show>> = shared.show.lock().ok().and_then(|g| g.clone());
            if let Some(s) = &show {
                sync_with_show(st, s);
                draft_tick(st, s, now);
            }
            let master = master_value(&shared);

            HELP.store(st.prefs.help, Relaxed);
            crate::monitor::set_background(st.prefs.monitor_background);
            egui::CentralPanel::default().show(ctx, |ui| {
                if st.prefs.header_full {
                    {
                        // the header sits on a faceplate, the 70s stripes run below it
                        let behind = ui.painter().add(egui::Shape::Noop);
                        let top = ui.cursor().top();
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            ui.add_space(14.0);
                            ui.vertical(|ui| {
                                ui.set_width(ui.available_width() - 14.0);
                                header(ui, &params, &shared, setter, show.as_deref(), st);
                            });
                        });
                        ui.add_space(8.0);
                        let full = ui.max_rect();
                        let plate = egui::Rect::from_min_max(
                            egui::pos2(full.left() - 8.0, top - 8.0),
                            egui::pos2(full.right() + 8.0, ui.cursor().top()),
                        );
                        let mut sh = skin::Shapes::new();
                        skin::faceplate(&mut sh, plate);
                        let stripe = egui::Rect::from_min_size(plate.left_bottom(), egui::vec2(plate.width(), 10.0));
                        skin::stripes(&mut sh, stripe);
                        ui.painter().set(behind, egui::Shape::Vec(sh));
                        // the fold handle sits right on the stripes – no extra line for it
                        fold_handle(ui, &params, st, stripe.center());
                        ui.add_space(6.0);
                    }
                    tab_bar(ui, &shared, st);
                } else {
                    // folded: the bar sits close under the window top, with air above the stripes
                    ui.add_space(-4.0);
                    compact_bar(ui, &params, &shared, show.as_deref(), st);
                    // a thin run of the stripes with the handle on it
                    ui.add_space(7.0);
                    let y = ui.cursor().top() + 4.0;
                    let full = ui.max_rect();
                    let stripe = egui::Rect::from_min_max(egui::pos2(full.left() - 8.0, y - 4.0), egui::pos2(full.right() + 8.0, y + 4.0));
                    let mut sh = skin::Shapes::new();
                    skin::stripes(&mut sh, stripe);
                    ui.painter().extend(sh);
                    fold_handle(ui, &params, st, stripe.center());
                    ui.add_space(6.0);
                }
                header_background(&shared, show.as_deref(), st);
                ui.add_space(6.0);

                let Some(show) = show.as_deref() else {
                    ui.label(t("Lade Konfiguration …", "Loading configuration …"));
                    return;
                };
                if st.tab == Tab::Library {
                    // own scroll areas (manufacturer list and details)
                    library_tab(ui, show, &shared, st);
                    return;
                }
                // while the mouse is over a scope knob the wheel turns the knob, not the page
                let wheel_lock = std::mem::take(&mut st.wheel_lock);
                egui::ScrollArea::vertical()
                    .id_salt("main-scroll")
                    .auto_shrink([false, false])
                    .enable_scrolling(!wheel_lock)
                    .show(ui, |ui| match st.tab {
                        Tab::Live => live_tab(ui, show, &shared, master, shared.sending(), st),
                        Tab::Monitor => monitor_tab(ui, show, &shared, master, shared.sending(), st),
                        Tab::Patch => patch_tab(ui, show, &params, &shared, st),
                        Tab::Fixtures => fixtures_tab(ui, show, &shared, st),
                        Tab::Library => {}
                        Tab::Settings => settings_tab(ui, show, &params, &shared, st),
                    });
            });

            resize_grip(ctx, &params, st);
            track_window_size(ctx, st, now);

            if st.prefs_dirty {
                st.prefs_dirty = false;
                save_prefs(&params, st);
            }
        },
    )
}

// ---------------------------------------------------------------------------
// General helpers
// ---------------------------------------------------------------------------

/// Framed block with a title – visually separates logical groups
/// Help mode (the "?" top right): hovering things explains them, hint lines are shown
static HELP: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn help_on() -> bool {
    HELP.load(Relaxed)
}

/// Explains `r` on hover – only in help mode, so the normal view stays clean
fn helped(r: egui::Response, de: &'static str, en: &'static str) -> egui::Response {
    if help_on() {
        r.on_hover_text(t(de, en))
    } else {
        r
    }
}

/// A small grey explanation line – only shown in help mode
fn hint(ui: &mut egui::Ui, text: &str) {
    if help_on() {
        ui.label(RichText::new(text).weak().small());
    }
}

/// What each section is for, shown on hover in help mode (German title, English title, text)
const SECTION_HELP: &[(&str, &str, &str, &str)] = &[
    ("Bühne", "Stage", "Jedes Gerät als Kachel: so sieht man auf einen Blick, was gerade leuchtet.", "Every device as a tile: what is lit right now, at a glance."),
    ("Art-Net im Netz", "Art-Net on the network",
     "Alle Art-Net-Sender, die dieser Rechner sieht (Broadcasts und Pakete an diesen PC), plus die eigene Ausgabe dieser Bridge. Unicast zwischen anderen Geräten kommt hier nicht an. Die markierte Zeile zeigt das Scope unten; ein Klick wechselt. Rot: zwei Sender auf einem Universum. Hinweis (Windows): Solange der Monitor zuhört, kann ein anderes Art-Net-Programm auf diesem PC (z. B. QLC+, Visualisierung) Unicast-Pakete verpassen – Monitor schließen bzw. „Im Hintergrund laufen“ ausschalten, wenn es die braucht.",
     "Every Art-Net sender this computer sees (broadcasts and packets to this PC), plus this bridge's own output. Unicast between other devices does not arrive here. The marked row is what the scope below shows; click to switch. Red: two senders on one universe. Note (Windows): while the monitor listens, another Art-Net program on this PC (e.g. QLC+, a visualiser) may miss unicast packets – close the monitor or switch “Run in background” off if that program needs them."),
    ("Patches", "Patches", "Ein Patch ist eine gespeicherte Geräteliste. Jede Plugin-Instanz merkt sich ihren aktiven Patch im DAW-Projekt.", "A patch is a saved list of devices. Each plugin instance remembers its active patch in the DAW project."),
    ("Geräte", "Devices", "Welche Geräte wo hängen: Fixture, Universum, Startadresse und Anzahl. Daraus ergibt sich, welche MIDI-Note welchen DMX-Kanal steuert.", "Which devices hang where: fixture, universe, start address and amount. This decides which MIDI note drives which DMX channel."),
    ("Gruppen", "Groups", "Profi-Funktion: eine Note steuert mehrere Kanäle gleichzeitig (z. B. alle Dimmer), gespielt auf einem eigenen MIDI-Kanal.", "Pro feature: one note drives several channels at once (e.g. all dimmers), played on its own MIDI channel."),
    ("Ausgänge je Universum", "Outputs per universe", "Wohin jedes Universum geht: Art-Net (an eine IP oder Broadcast), ein USB-DMX-Adapter oder aus.", "Where each universe goes: Art-Net (to an IP or broadcast), a USB DMX adapter, or off."),
    ("MIDI-Kanal → Universum / Block", "MIDI channel → universe / block", "Welcher MIDI-Kanal welches Universum steuert. Ein Kanal hat 128 Noten = 128 DMX-Kanäle = ein Block; ein Universum hat 4 Blöcke.", "Which MIDI channel drives which universe. A channel has 128 notes = 128 DMX channels = one block; a universe has 4 blocks."),
    ("Fixture wählen oder anlegen", "Choose or create a fixture", "Deine eigenen Gerätetypen – sortierbar in Ordner (z. B. pro Band). Neu: leer oder aus einer Vorlage (Generic Dimmer, PAR …); die Kopie gehört dir, die Vorlage bleibt eingebaut.", "Your own fixture types – sortable into folders (e.g. per band). New: empty or from a template (generic dimmer, PAR …); the copy is yours, the template stays built in."),
    ("Kanäle", "Channels", "Die Kanäle des Geräts in DMX-Reihenfolge, mit Ruhewert (ohne MIDI) und Bedeutung der Werte.", "The device's channels in DMX order, with resting value (without MIDI) and what the values mean."),
    ("REAPER", "REAPER", "Hilfen speziell für REAPER, z. B. damit das Licht nicht zu früh kommt.", "Helpers for REAPER, e.g. so the light does not come early."),
    ("Fixture bearbeiten", "Edit fixture", "Name, Speichern, Änderungen verwerfen und Export als QLC+-Datei für die gewählte Fixture.", "Name, save, discard changes and export as a QLC+ file for the selected fixture."),
    ("Hinweise zur Konfiguration", "Configuration notes", "Was beim Laden der Dateien aufgefallen ist: Fehler (rot), Warnungen (gelb), Infos.", "What came up while loading the files: errors (red), warnings (yellow), info."),
    ("Stand der gespeicherten Datei", "Saved file status", "Was gerade gespeichert ist und gilt – ungespeicherte Änderungen oben noch nicht.", "What is saved and in effect right now – unsaved changes above not yet."),
    ("Über", "About", "Version, Lizenz und Links.", "Version, licence and links."),
    ("Schnellstart", "Quick start", "Die drei Schritte bis zum ersten Licht. Verschwindet, sobald alles eingerichtet ist.", "The three steps to the first light. Goes away once everything is set up."),
];

fn section_help_text(title: &str) -> Option<&'static str> {
    SECTION_HELP
        .iter()
        .find(|(de, en, _, _)| *de == title || *en == title)
        .map(|(_, _, hde, hen)| t(hde, hen))
}

/// Like `section`, with buttons right after the heading
fn section_with<R>(
    ui: &mut egui::Ui,
    title: &str,
    extras: impl FnOnce(&mut egui::Ui),
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    egui::Frame::group(ui.style())
        .fill(ui.visuals().faint_bg_color)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let head = ui.label(section_title(title));
                if let (true, Some(h)) = (help_on(), section_help_text(title)) {
                    head.on_hover_text(h);
                }
                ui.add_space(12.0);
                extras(ui);
            });
            ui.separator();
            add(ui)
        })
        .inner
}

/// Heading of a framed block. Rack '02: amber capitals with wide spacing, like a legend
/// printed on a faceplate
fn section_title(title: &str) -> RichText {
    RichText::new(title.to_uppercase()).strong().size(14.0).extra_letter_spacing(1.5).color(skin::AMBER)
}

fn section<R>(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let r = egui::Frame::group(ui.style())
        .fill(ui.visuals().faint_bg_color)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let head = ui.label(section_title(title));
            if let (true, Some(h)) = (help_on(), section_help_text(title)) {
                head.on_hover_text(h);
            }
            ui.separator();
            add(ui)
        });
    r.inner
}

/// A framed block that folds: click its heading (▾ / ▸) to hide the content and win room
fn fold_section(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui)) {
    let id = egui::Id::new(("fold-section", title.to_string()));
    let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, true);
    let open = state.is_open();
    egui::Frame::group(ui.style()).fill(ui.visuals().faint_bg_color).show(ui, |ui| {
        ui.set_width(ui.available_width());
        let head = ui
            .add(egui::Label::new(section_title(&format!("{} {title}", if open { "▾" } else { "▸" }))).sense(egui::Sense::click()))
            .on_hover_text(if open { t("Einklappen", "Fold") } else { t("Ausklappen", "Unfold") });
        if head.clicked() {
            state.toggle(ui);
        }
        state.show_body_unindented(ui, |ui| {
            ui.separator();
            add(ui);
        });
    });
}

/// New configuration loaded → refresh working copies without unsaved changes.
fn sync_with_show(st: &mut UiState, show: &Arc<Show>) {
    let ptr = Arc::as_ptr(show) as usize;
    if ptr == st.show_ptr {
        return;
    }
    st.show_ptr = ptr;

    if st.patch == st.patch_base && st.groups == st.groups_base {
        st.patch = show.patch.clone();
        st.groups = show.groups.clone();
    }
    st.patch_base = show.patch.clone();
    st.groups_base = show.groups.clone();

    let new_settings = show.settings();
    if st.settings == st.settings_base {
        st.settings = Some(new_settings.clone());
        st.ip_text = new_settings.artnet_ip.to_string();
    }
    st.settings_base = Some(new_settings);

    if let Some(fx) = &mut st.fx_edit {
        if let Some(ti) = show.type_info(&fx.id).filter(|ti| !ti.is_qxf) {
            let loaded = (ti.ft.name.clone(), ti.ft.modes[0].channels.clone());
            if !fx.dirty() {
                fx.name = loaded.0.clone();
                fx.channels = loaded.1.clone();
                fx.open_caps.resize(fx.channels.len(), false);
            }
            fx.base = Some(loaded);
        }
    }
}

/// Unsaved patch changes are written to drafts/ every few seconds and come back after the
/// plugin (or REAPER) was closed; saving or discarding removes the draft.
fn draft_tick(st: &mut UiState, show: &Show, now: f64) {
    if st.draft_checked.as_deref() != Some(show.patch_name.as_str()) {
        st.draft_checked = Some(show.patch_name.clone());
        st.draft_last = None;
        st.draft_t = now;
        if st.patch == st.patch_base {
            match config::read_draft(&show.dir, &show.patch_name) {
                Some(d) if d != show.patch && !d.is_empty() => {
                    st.patch = d.clone();
                    st.draft_last = Some(d);
                    st.draft_restored = true;
                }
                Some(_) => config::remove_draft(&show.dir, &show.patch_name),
                None => {}
            }
        }
        return;
    }
    if now - st.draft_t < 2.0 {
        return;
    }
    st.draft_t = now;
    if st.patch != st.patch_base {
        if st.draft_last.as_ref() != Some(&st.patch) && config::write_draft(&show.dir, &show.patch_name, &st.patch).is_ok() {
            st.draft_last = Some(st.patch.clone());
        }
    } else if st.draft_last.take().is_some() {
        config::remove_draft(&show.dir, &show.patch_name);
    }
}

/// REAPER API calls that change or read the project must run on the main thread. On Windows
/// and macOS the editor runs there; on Linux (X11) the editor has its own thread, so there the
/// plugin only applies the setting when it is loaded.
const GUI_ON_MAIN_THREAD: bool = !cfg!(target_os = "linux");

/// If the track wasn't known yet when the plugin was loaded: apply the setting once from the GUI
fn reaper_auto_apply(r: &crate::reaper::Reaper, st: &UiState) {
    if GUI_ON_MAIN_THREAD && st.prefs.reaper_prevent_anticipative && !r.applied.load(Relaxed) {
        let _ = r.prevent_anticipative();
    }
}

fn reaper_section(ui: &mut egui::Ui, params: &BridgeParams, shared: &Arc<Shared>, st: &mut UiState) {
    section(ui, "REAPER", |ui| {
        let Some(r) = shared.reaper.get() else {
            ui.label(
                RichText::new(t(
                    "Nur in REAPER mit der CLAP-Version verfügbar. Sonst: Rechtsklick auf die Spur → Track performance options → Prevent anticipative FX.",
                    "Only available in REAPER with the CLAP version. Otherwise: right-click the track → Track performance options → Prevent anticipative FX.",
                ))
                .weak(),
            );
            return;
        };
        let mut on = st.prefs.reaper_prevent_anticipative;
        if ui
            .checkbox(
                &mut on,
                t(
                    "„Prevent anticipative FX“ für die Plugin-Spur automatisch einschalten (empfohlen)",
                    "Switch on “Prevent anticipative FX” for the plugin's track automatically (recommended)",
                ),
            )
            .on_hover_text(t(
                "Reaper rechnet Spuren sonst bis zu 200 ms im Voraus – für Audio egal, aber das Licht käme zu früh.",
                "Otherwise Reaper renders tracks up to 200 ms ahead – fine for audio, but the light would come early.",
            ))
            .changed()
        {
            st.prefs.reaper_prevent_anticipative = on;
            save_prefs(params, st);
            if on {
                r.applied.store(false, Relaxed);
            }
        }

        if GUI_ON_MAIN_THREAD {
            ui.horizontal_wrapped(|ui| match r.prevents_anticipative() {
                Some(true) => {
                    ui.colored_label(GREEN, t("✔ Spur wird live gerechnet.", "✔ Track is processed live."));
                }
                Some(false) => {
                    ui.colored_label(
                        YELLOW,
                        t(
                            "Prevent anticipative FX ist aus – das Licht kann bis zu 200 ms zu früh kommen.",
                            "Prevent anticipative FX is off – the light may come up to 200 ms early.",
                        ),
                    );
                    if ui.add(skin::Key::new(t("Jetzt einschalten", "Switch on now"))).clicked() {
                        let _ = r.prevent_anticipative();
                    }
                }
                None => {
                    ui.label(
                        RichText::new(t(
                            "Spur nicht gefunden (z. B. als Item- oder Monitoring-FX).",
                            "Track not found (e.g. used as item or monitoring FX).",
                        ))
                        .weak(),
                    );
                }
            });
        }
        match r.live.load(Relaxed) {
            crate::reaper::LIVE_YES => {
                ui.label(
                    RichText::new(t(
                        "Beim letzten Abspielen lief das Plugin live.",
                        "During the last playback the plugin ran live.",
                    ))
                    .weak(),
                );
            }
            crate::reaper::LIVE_AHEAD => {
                ui.colored_label(
                    YELLOW,
                    t(
                        "Beim letzten Abspielen hat Reaper diese Spur vorausgerechnet.",
                        "During the last playback Reaper rendered this track ahead.",
                    ),
                );
            }
            _ => {}
        }
    });
}

fn save_prefs(params: &BridgeParams, st: &UiState) {
    let _ = config::write_ui_prefs(&artnet::effective_dir(params), &st.prefs);
}

fn freq_text(hz: f32, bpm: bool) -> String {
    if bpm {
        format!("{:.0} BPM", hz * 60.0)
    } else if hz < 10.0 {
        format!("{hz:.1} Hz")
    } else {
        format!("{hz:.0} Hz")
    }
}

fn describe_cap(cap: &Capability, v: u8, bpm: bool) -> String {
    match cap.strobe_hz(v) {
        Some(hz) => format!("{} · {}", cap.label, freq_text(hz, bpm)),
        None => cap.label.clone(),
    }
}

/// Velocity that gives exactly this DMX value on note-on
fn velocity_for(dmx: u8) -> u8 {
    ((dmx as f32 * 127.0 / 255.0).round() as u8).clamp(1, 127)
}

/// Frequency input in the chosen unit; stored in Hz
fn freq_drag(ui: &mut egui::Ui, hz: &mut f32, bpm: bool) -> egui::Response {
    if bpm {
        let mut v = *hz * 60.0;
        let r = ui.add(egui::DragValue::new(&mut v).range(6.0..=6000.0).speed(1.0).suffix(" BPM"));
        if r.changed() {
            *hz = v / 60.0;
        }
        r
    } else {
        ui.add(egui::DragValue::new(hz).range(0.1..=100.0).speed(0.1).suffix(" Hz"))
    }
}

/// Black or white text, whichever is readable on this background
fn text_on(bg: Color32) -> Color32 {
    let lum = 0.2126 * bg.r() as f32 + 0.7152 * bg.g() as f32 + 0.0722 * bg.b() as f32;
    if lum > 150.0 {
        Color32::BLACK
    } else {
        Color32::from_rgb(240, 240, 240)
    }
}

/// Colour the widgets in this scope (slider fill and rail, value box, ticked checkbox) –
/// used for the master (yellow/red) and the blackout switch (red)
fn tint_widgets(ui: &mut egui::Ui, c: Color32) {
    let v = ui.visuals_mut();
    v.selection.bg_fill = c;
    // also the text colour of a ticked checkbox's label – keep it readable
    v.selection.stroke = egui::Stroke::new(1.5, Color32::WHITE);
    for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active] {
        w.bg_fill = c.gamma_multiply(0.55);
        w.weak_bg_fill = c.gamma_multiply(0.55);
        w.fg_stroke.color = Color32::WHITE;
    }
}

fn master_value(shared: &Shared) -> f32 {
    shared.effective_master()
}

/// A switch that acts at once through `shared` and also sets the host parameter (for saving
/// and automation) – works even while the host isn't applying parameter changes
fn live_toggle(ui: &mut egui::Ui, setter: &ParamSetter, p: &BoolParam, live: &std::sync::atomic::AtomicBool, label: &str) {
    let mut v = live.load(Relaxed);
    if ui.checkbox(&mut v, label).changed() {
        live.store(v, Relaxed);
        setter.begin_set_parameter(p);
        setter.set_parameter(p, v);
        setter.end_set_parameter(p);
    }
}

fn info_line(ui: &mut egui::Ui, st: &UiState) {
    if let Some((ok, txt)) = &st.info {
        ui.colored_label(if *ok { GREEN } else { RED }, txt.as_str());
    }
}

fn report(st: &mut UiState, shared: &Shared, r: Result<String, String>) {
    match r {
        Ok(msg) => {
            st.info = Some((true, msg));
            shared.reload_request.store(true, Relaxed);
        }
        Err(e) => st.info = Some((false, tf!("Fehler: {e}", "Error: {e}"))),
    }
}

fn open_path(p: &Path) {
    #[cfg(target_os = "windows")]
    let cmd = "explorer";
    #[cfg(target_os = "macos")]
    let cmd = "open";
    #[cfg(all(unix, not(target_os = "macos")))]
    let cmd = "xdg-open";
    let _ = std::process::Command::new(cmd).arg(p).spawn();
}

fn request_window(params: &BridgeParams, prefs: &UiPrefs) {
    request_window_points(params, prefs.scale, prefs.window);
}

fn request_window_points(params: &BridgeParams, scale: f32, points: (f32, f32)) {
    nih_plug_egui::set_ui_zoom(zoom_for(scale));
    allow_host_resize(params, scale);
    let want = window_size(scale, points);
    if params.editor_state.size() != want {
        params.editor_state.set_requested_size(want);
    }
}

/// FabFilter-style grip in the bottom-right corner: drag to resize the window,
/// the zoom (size preset) stays the same.
fn resize_grip(ctx: &egui::Context, params: &BridgeParams, st: &mut UiState) {
    let size = 16.0;
    egui::Area::new(egui::Id::new("resize-grip"))
        .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(0.0, 0.0))
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            let (rect, resp) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::drag());
            let col = if resp.hovered() || resp.dragged() {
                ui.visuals().strong_text_color()
            } else {
                ui.visuals().weak_text_color()
            };
            let stroke = egui::Stroke::new(1.5, col);
            for i in 1..=3 {
                let o = i as f32 * 4.0;
                ui.painter().line_segment(
                    [
                        egui::pos2(rect.right() - o, rect.bottom() - 1.0),
                        egui::pos2(rect.right() - 1.0, rect.bottom() - o),
                    ],
                    stroke,
                );
            }
            let resp = resp
                .on_hover_cursor(egui::CursorIcon::ResizeNwSe)
                .on_hover_text(t(
                    "Ziehen, um das Fenster zu vergrößern/verkleinern (Doppelklick: Standardgröße)",
                    "Drag to resize the window (double-click: default size)",
                ));
            if resp.double_clicked() {
                st.prefs.window = config::DEFAULT_WINDOW;
                st.prefs_dirty = true;
                request_window(params, &st.prefs);
                st.dragging = None;
                return;
            }
            if resp.dragged() {
                if let Some(p) = resp.interact_pointer_pos() {
                    // pointer position in points = new layout size (plus half the grip)
                    let w = (p.x + size / 2.0).max(config::MIN_WINDOW.0);
                    let h = (p.y + size / 2.0).max(config::MIN_WINDOW.1);
                    st.dragging = Some((w, h));
                    request_window_points(params, st.prefs.scale, (w, h));
                }
            } else if let Some(sz) = st.dragging.take() {
                st.prefs.window = sz;
                st.prefs_dirty = true;
            }
        });
}

/// The host can resize the window as well – remember the size once it is stable.
fn track_window_size(ctx: &egui::Context, st: &mut UiState, now: f64) {
    if st.dragging.is_some() {
        return;
    }
    let r = ctx.screen_rect().size();
    let cur = (r.x.round(), r.y.round());
    let differs = (cur.0 - st.prefs.window.0).abs() > 2.0 || (cur.1 - st.prefs.window.1).abs() > 2.0;
    if !differs || cur.0 < config::MIN_WINDOW.0 - 2.0 || cur.1 < config::MIN_WINDOW.1 - 2.0 {
        st.size_changed_at = None;
        return;
    }
    match st.size_changed_at {
        None => st.size_changed_at = Some(now),
        Some(t0) if now - t0 > 0.8 => {
            st.prefs.window = cur;
            st.prefs_dirty = true;
            st.size_changed_at = None;
        }
        _ => {}
    }
}

fn note_range(fmt: NoteFmt, n1: u8, n2: u8) -> String {
    if n1 == n2 {
        return config::note_text(n1, fmt);
    }
    match fmt {
        NoteFmt::Number => format!("{n1}–{n2}"),
        NoteFmt::Name => format!("{}–{}", config::note_name(n1), config::note_name(n2)),
        NoteFmt::Both => format!(
            "{n1}–{n2} ({}–{})",
            config::note_name(n1),
            config::note_name(n2)
        ),
    }
}

fn midi_range_text(show: &Show, f: &PatchedFixture, fmt: NoteFmt) -> String {
    let last = f.channels.len() - 1;
    let own = (0..f.channels.len()).filter(|&c| show.slot_note.contains_key(&(f.universe, f.slot(c)))).count();
    let base = match (
        show.default_midi_for(f.universe, f.slot(0)),
        show.default_midi_for(f.universe, f.slot(last)),
    ) {
        (Some((c1, n1)), Some((c2, n2))) if c1 == c2 && n1 == n2 => {
            tf!("MIDI {} · Note {}", "MIDI {} · note {}", c1 + 1, note_range(fmt, n1, n2))
        }
        (Some((c1, n1)), Some((c2, n2))) if c1 == c2 => {
            tf!("MIDI {} · Noten {}", "MIDI {} · notes {}", c1 + 1, note_range(fmt, n1, n2))
        }
        (Some((c1, n1)), Some((c2, n2))) => tf!(
            "MIDI {}/{} … MIDI {}/{} (über Blockgrenze)",
            "MIDI {}/{} … MIDI {}/{} (across blocks)",
            c1 + 1,
            config::note_text(n1, fmt),
            c2 + 1,
            config::note_text(n2, fmt)
        ),
        _ => t("MIDI: teilweise/keine Zuordnung", "MIDI: partly/not mapped").into(),
    };
    if own > 0 {
        tf!("{base} (+{own} eigene)", "{base} (+{own} custom)")
    } else {
        base
    }
}

// ---------------------------------------------------------------------------
// Header and tabs
// ---------------------------------------------------------------------------

/// Header: wordmark on the left over all status rows, controls and status to the right
fn header(
    ui: &mut egui::Ui,
    params: &BridgeParams,
    shared: &Shared,
    setter: &ParamSetter,
    show: Option<&Show>,
    st: &mut UiState,
) {
    let glow = midi_glow(ui, shared, st);
    // a narrow window moves whole controls to the next line; words never break letter by letter
    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
    ui.horizontal_top(|ui| {
        brand(ui, glow);
        ui.add_space(12.0);
        ui.vertical(|ui| header_rows(ui, params, shared, setter, show, st));
    });
}

const BRAND_FONT: &str = "brand";
const SCOPE_FONT: &str = "scope";
const BRAND_TEXT: Color32 = Color32::from_rgb(0xF1, 0xF4, 0xF7);

/// Height of the logo in the header, in points
const LOGO_H: f32 = 46.0;

/// The logo (assets/midi2dmx.png: MIDI socket, „Tino“, „MIDI₂DMX“), with what it speaks and
/// the version below. The socket's five contacts glow up with incoming MIDI.
fn brand(ui: &mut egui::Ui, glow: f32) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 1.0;
        let tex = png_texture(ui.ctx(), "midi2dmx_logo", include_bytes!("../assets/midi2dmx.png"), LOGO_H);
        let size = tex.size_vec2() / ui.ctx().pixels_per_point();
        let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::hover());
        ui.painter().image(tex.id(), rect, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
        // the contacts sit on a circle in the socket (the picture is 360 px tall, socket centre 180/180)
        if glow > 0.02 {
            let k = rect.height() / 360.0;
            let c = rect.min + egui::vec2(180.0, 180.0) * k;
            for i in 0..5 {
                let a = std::f32::consts::PI * i as f32 / 4.0;
                let p = c + egui::vec2(a.cos(), a.sin()) * (74.8 * k);
                ui.painter().circle_filled(p, 26.0 * k, skin::AMBER.gamma_multiply(0.22 * glow));
                ui.painter().circle_filled(p, 12.0 * k, skin::AMBER.gamma_multiply(0.9 * glow));
            }
        }
        let _ = resp.on_hover_text(concat!("Tino MIDI2DMX v", env!("CARGO_PKG_VERSION"), " – formerly MIDI ArtNet Bridge"));
        // tagline under the wordmark (which starts at 400 of 360 px height)
        ui.horizontal(|ui| {
            ui.add_space(400.0 * size.y / 360.0);
            let mut job = egui::text::LayoutJob::default();
            job.append(
                "ART-NET · sACN · USB-DMX",
                0.0,
                egui::TextFormat {
                    font_id: egui::FontId::proportional(11.0),
                    color: Color32::from_rgb(0x9A, 0xA5, 0xB3),
                    extra_letter_spacing: 1.2,
                    ..Default::default()
                },
            );
            job.append(
                concat!("v", env!("CARGO_PKG_VERSION")),
                8.0,
                egui::TextFormat {
                    font_id: egui::FontId::monospace(11.0),
                    color: Color32::from_rgb(0x9A, 0xA5, 0xB3),
                    ..Default::default()
                },
            );
            ui.add(egui::Label::new(job).extend());
        });
    });
}

fn header_rows(
    ui: &mut egui::Ui,
    params: &BridgeParams,
    shared: &Shared,
    setter: &ParamSetter,
    show: Option<&Show>,
    st: &mut UiState,
) {
    // size and language like in Waves plugins: top right. The block's width is measured (last
    // frame), the master row gets exactly the rest and wraps inside it – nothing overlaps and
    // nothing runs past the window edge
    let edge = ui.clip_rect().right().min(ui.ctx().screen_rect().right()) - 6.0;
    let ctrl_id = egui::Id::new("top_ctrl_w");
    let ctrl_w = ui.ctx().data(|d| d.get_temp::<f32>(ctrl_id)).unwrap_or(300.0);
    let avail = (edge - ui.cursor().left()).max(240.0);
    // master, blackout and output in one line; the controls go next to it when there is room,
    // otherwise on their own line above (measured last frame – no guessing, no overlap)
    let master_id = egui::Id::new("master_row_w");
    let master_w = ui.ctx().data(|d| d.get_temp::<f32>(master_id)).unwrap_or(520.0);
    // the fader gives way first (180 → 90 pt), so master and the controls share one line as long
    // as possible – no extra row, no empty space above the master
    let fader_id = egui::Id::new("master_fader_w");
    let fader_w_old = ui.ctx().data(|d| d.get_temp::<f32>(fader_id)).unwrap_or(180.0);
    let rest = (master_w - fader_w_old).max(0.0);
    let room = avail - ctrl_w - 24.0 - rest;
    let one_line = room >= 90.0;
    let fader_w = if one_line { room.min(180.0) } else { 180.0 };
    if (fader_w - fader_w_old).abs() > 0.5 {
        ui.ctx().data_mut(|d| d.insert_temp(fader_id, fader_w));
    }
    if !one_line {
        ui.horizontal(|ui| right_block(ui, edge, ctrl_id, |ui| top_right_controls(ui, params, shared, st)));
    }
    ui.horizontal(|ui| {
        let row = ui.allocate_ui_with_layout(
            egui::vec2(if one_line { avail - ctrl_w - 24.0 } else { avail }, 0.0),
            egui::Layout::left_to_right(egui::Align::Center).with_main_wrap(true),
            |ui| {
            // the switches act at once (shared); the host parameter follows for saving/automation
            let mut m = shared.master();
            // not at 100 %: yellow, at 0 %: red – a dimmed show must stand out
            let tint = if m <= 0.001 {
                Some(RED)
            } else if m < 0.999 {
                Some(YELLOW)
            } else {
                None
            };
            let lbl = match tint {
                Some(c) => ui.label(RichText::new("Master").strong().color(c)),
                None => ui.label("Master"),
            };
            helped(lbl, "Gesamthelligkeit aller Dimmer-Kanäle. Gelb: nicht 100 %, rot: 0 %.", "Overall level of all dimmer channels. Yellow: not 100 %, red: 0 %.");
            let changed = master_fader(ui, &mut m, tint, fader_w);
            if changed {
                shared.set_master(m);
                setter.begin_set_parameter(&params.master);
                setter.set_parameter(&params.master, m);
                setter.end_set_parameter(&params.master);
            }
            ui.scope(|ui| {
                if shared.blackout_on.load(Relaxed) {
                    tint_widgets(ui, RED);
                }
                live_toggle(ui, setter, &params.blackout, &shared.blackout_on, "Blackout");
            });
            live_toggle(ui, setter, &params.output_enabled, &shared.out_on, t("Ausgabe", "Output"));
            // short notice right next to the switch – no extra header line
            if shared.bypassed.load(Relaxed) {
                ui.colored_label(RED, t("✖ BYPASS – Licht aus, nichts wird gesendet", "✖ BYPASS – light off, nothing is sent"));
            } else if !shared.out_on.load(Relaxed) {
                ui.colored_label(YELLOW, t("⚠ aus – nichts wird gesendet", "⚠ off – nothing is sent"));
            } else if shared.blackout_on.load(Relaxed) {
                ui.colored_label(RED, t("✖ BLACKOUT aktiv", "✖ BLACKOUT active"));
            }
            },
        );
        let w = row.response.rect.width();
        if (w - master_w).abs() > 0.5 {
            ui.ctx().data_mut(|d| d.insert_temp(master_id, w));
            ui.ctx().request_repaint();
        }
        if one_line {
            right_block(ui, edge, ctrl_id, |ui| top_right_controls(ui, params, shared, st));
        }
    });

    let target = show
        .map(|s| format!("{}:{}", s.artnet_ip, s.artnet_port))
        .unwrap_or_else(|| "–".into());
    let unis: Vec<String> = (0..MAX_BUFS)
        .filter(|&b| shared.buf_active[b].load(Relaxed))
        .map(|b| shared.buf_universe[b].load(Relaxed).to_string())
        .collect();
    let errors = shared.send_errors.load(Relaxed);
    output_status_line(ui, show, shared, st, &target);
    ui.horizontal_wrapped(|ui| {
        if let Some(s) = show {
            patch_label(ui, &s.patch_name);
            ui.label("·");
        }
        ui.label(tf!("Universen aktiv [{}]", "Active universes [{}]", unis.join(", ")));
        ui.label("·");
        midi_lamp(ui, shared, st);
        ui.label(RichText::new(last_midi_text(shared, show, st.prefs.notes)).monospace().small());
        if errors > 0 {
            ui.label("·");
            ui.colored_label(RED, tf!("{errors} Sendefehler", "{errors} send errors"));
        }
        if let Some(s) = show {
            let n = s.error_count();
            if n > 0 {
                ui.label("·");
                ui.colored_label(RED, tf!("{n} Konfig-Fehler (siehe Live)", "{n} config errors (see Live)"));
            }
        }
        live_alerts(ui, shared);
        if let Some(e) = shared.net_error.lock().ok().and_then(|g| g.clone()) {
            ui.label("·");
            ui.colored_label(RED, tf!("Netzwerk: {e}", "Network: {e}"));
        }
        let newer = crate::update::state()
            .latest
            .lock()
            .ok()
            .and_then(|g| g.as_ref().and_then(|l| l.available(st.prefs.updates).cloned()));
        if let Some(r) = newer {
            ui.label("·");
            if ui
                .link(RichText::new(tf!("Update verfügbar: {}", "Update available: {}", r.tag)).color(GREEN))
                .on_hover_text(r.url.as_str())
                .clicked()
            {
                open_url(&r.url);
            }
        }
        if let Some(r) = shared.reaper.get() {
            if r.live.load(Relaxed) == crate::reaper::LIVE_AHEAD {
                ui.label("·");
                ui.colored_label(YELLOW, t("Reaper rechnet voraus – Licht zu früh", "Reaper renders ahead – light early"))
                    .on_hover_text(t(
                        "Reaper rechnet diese Spur voraus – das Licht kommt zu früh (Einstellungen → REAPER).",
                        "Reaper renders this track ahead – the light comes early (Settings → REAPER).",
                    ));
            }
        }
    });

}

/// Work the header used to do on the side – runs whether the header is shown or not
fn header_background(shared: &Shared, show: Option<&Show>, st: &mut UiState) {
    // daily update check (background)
    if let Some(show) = show {
        crate::update::auto_check(&show.dir, st.prefs.updates);
    }
    if let Some(r) = shared.reaper.get() {
        reaper_auto_apply(r, st);
    }
}

/// Size, language, donate, help mode and header toggle – top right, in both header styles.
/// Call inside a right-to-left layout.
fn top_right_controls(ui: &mut egui::Ui, params: &BridgeParams, shared: &Shared, st: &mut UiState) {
    // left to right: help, support, language, then "Size 125 %" (label before its value)
    // help mode: while on, hovering things explains them
    let help_btn = skin::Key::new(RichText::new(" ? ").strong())
        .selected(st.prefs.help)
        .corner_radius(ui.visuals().widgets.inactive.corner_radius);
    if ui
        .add(help_btn)
        .on_hover_text(if st.prefs.help {
            t("Hilfe an: Maus über etwas halten erklärt es. Klick schaltet aus.", "Help on: hover over anything to have it explained. Click to switch off.")
        } else {
            t("Hilfe einschalten: dann erklärt sich alles, worüber die Maus fährt.", "Switch help on: then everything explains itself when you hover over it.")
        })
        .clicked()
    {
        st.prefs.help = !st.prefs.help;
        HELP.store(st.prefs.help, Relaxed);
        save_prefs(params, st);
    }

    ui.add_space(8.0);
    ui.menu_button(RichText::new("♥").color(YELLOW), |ui| {
        donate_buttons(ui);
    })
    .response
    .on_hover_text(t("Projekt unterstützen", "Support the project"));

    ui.add_space(8.0);
    let mut english = st.prefs.english;
    egui::ComboBox::from_id_salt("lang")
        .selected_text(if english { "EN" } else { "DE" })
        .width(50.0)
        .show_ui(ui, |ui| {
            ui.selectable_value(&mut english, true, "English");
            ui.selectable_value(&mut english, false, "Deutsch");
        });
    if english != st.prefs.english {
        st.prefs.english = english;
        i18n::set_english(english);
        save_prefs(params, st);
        // reload so that config messages appear in the new language
        shared.reload_request.store(true, Relaxed);
    }

    ui.add_space(8.0);
    ui.label(t("Größe", "Size"));
    let mut scale = st.prefs.scale;
    egui::ComboBox::from_id_salt("scale")
        .selected_text(format!("{:.0} %", scale * 100.0))
        .width(70.0)
        .show_ui(ui, |ui| {
            for s in UI_SCALES {
                ui.selectable_value(&mut scale, s, format!("{:.0} %", s * 100.0));
            }
        });
    if scale != st.prefs.scale {
        st.prefs.scale = scale;
        save_prefs(params, st);
        request_window(params, &st.prefs);
    }
}

/// Put a block flush against the right edge: its width is remembered from the last frame, the
/// gap before it fills the rest of the line
fn right_block(ui: &mut egui::Ui, edge: f32, id: egui::Id, add: impl FnOnce(&mut egui::Ui)) {
    let w = ui.ctx().data(|d| d.get_temp::<f32>(id)).unwrap_or(300.0);
    let gap = edge - ui.cursor().left() - w;
    if gap > 0.0 {
        ui.add_space(gap);
    }
    let r = ui.horizontal(|ui| add(ui)).response.rect;
    if (r.width() - w).abs() > 0.5 {
        ui.ctx().data_mut(|d| d.insert_temp(id, r.width()));
        ui.ctx().request_repaint();
    }
}

/// The master fader: a groove with a glowing orange run (yellow/red when dimmed, like before)
/// and a chrome cap, the value in a little amber display. Double-click = 100 %.
fn master_fader(ui: &mut egui::Ui, m: &mut f32, tint: Option<Color32>, width: f32) -> bool {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 24.0), egui::Sense::click_and_drag());
    let old = *m;
    let cap_w = 18.0;
    let x0 = rect.left() + cap_w / 2.0;
    let x1 = rect.right() - cap_w / 2.0;
    if let Some(p) = resp.interact_pointer_pos() {
        if resp.dragged() || resp.clicked() {
            *m = ((p.x - x0) / (x1 - x0)).clamp(0.0, 1.0);
        }
    }
    if resp.double_clicked() {
        *m = 1.0;
    }
    let p = ui.painter();
    let groove = egui::Rect::from_center_size(rect.center(), egui::vec2(rect.width(), 9.0));
    p.rect_filled(groove, 4.5, skin::LCD);
    skin::inset(p, groove);
    let xm = x0 + (x1 - x0) * *m;
    if *m > 0.0 {
        let run = egui::Rect::from_min_max(groove.min, egui::pos2(xm, groove.max.y)).shrink2(egui::vec2(0.0, 1.5));
        let (a, b) = match tint {
            Some(c) => (c.gamma_multiply(0.55), c),
            None => (Color32::from_rgb(0x7A, 0x3F, 0x1B), skin::AMBER),
        };
        let mut sh = skin::Shapes::new();
        skin::hgradient(&mut sh, run, a, b);
        p.extend(sh);
        // gloss on the upper half
        p.rect_filled(egui::Rect::from_min_max(run.min, egui::pos2(run.max.x, run.center().y)), 0.0, Color32::from_white_alpha(40));
    }
    let cap = egui::Rect::from_center_size(egui::pos2(xm, rect.center().y), egui::vec2(cap_w, rect.height()));
    skin::key_face(p, cap, 3.0, Color32::from_rgb(0xC4, 0xCB, 0xD3), false, Color32::from_rgb(0x2B, 0x31, 0x38));
    // a horizontal fader: the grip ridges and the orange mark run across the travel (vertical)
    for dx in [-4.0f32, 4.0] {
        p.vline(cap.center().x + dx, cap.y_range().shrink(5.0), egui::Stroke::new(1.0_f32, Color32::from_black_alpha(90)));
    }
    p.vline(cap.center().x, cap.y_range().shrink(3.0), egui::Stroke::new(2.0_f32, skin::ORANGE));
    // value in a small display
    let txt = format!("{:>3.0} %", *m * 100.0);
    // the value: white at 100 %, yellow as soon as it is moved, red at 0
    let col = tint.unwrap_or(Color32::from_rgb(0xF6, 0xF7, 0xF9));
    egui::Frame::NONE
        .fill(skin::LCD)
        .corner_radius(3.0)
        .inner_margin(egui::Margin::symmetric(6, 2))
        .show(ui, |ui| ui.label(RichText::new(txt).monospace().color(col)));
    let _ = resp.on_hover_text(t("Ziehen oder klicken · Doppelklick = 100 %", "Drag or click · double-click = 100 %"));
    (*m - old).abs() > f32::EPSILON
}

/// Fold the header away (more room, e.g. for the monitor) or bring it back: a drawer handle
/// in the middle under the header, with words on it, so it is clear what it does
fn fold_handle(ui: &mut egui::Ui, params: &BridgeParams, st: &mut UiState, at: egui::Pos2) {
    let (label, tip) = if st.prefs.header_full {
        (
            t("▲ Kopf", "▲ Header"),
            t("Kopfbereich einklappen – mehr Platz, nur noch eine Zeile mit den Tabs", "Fold the header away – more room, just one line with the tabs"),
        )
    } else {
        (
            t("▼ Kopf", "▼ Header"),
            t("Kopfbereich zeigen: Master, Blackout, Ausgabe, Ausgänge, MIDI", "Show the header: master, blackout, output, outputs, MIDI"),
        )
    };
    // a small drawer handle: short word, the tooltip says what it does
    let size = egui::vec2(96.0, 18.0);
    let rect = egui::Rect::from_center_size(egui::pos2(ui.max_rect().center().x, at.y), size);
    let clicked = ui
        .put(rect, skin::Key::new(RichText::new(label).size(11.5)).small().min_size(size))
        .on_hover_text(tip)
        .clicked();
    if clicked {
        st.prefs.header_full = !st.prefs.header_full;
        save_prefs(params, st);
    }
}

/// For newcomers: until devices are patched and a MIDI channel is mapped, the Live tab shows
/// the three steps with buttons that lead there
/// Is the active patch still the example that comes with the plugin (2 PARs + 1 wash)?
fn is_example_patch(show: &Show) -> bool {
    show.patch.len() == 2
        && show.patch[0].fixture == "generic_par_rgb"
        && show.patch[0].count == 2
        && show.patch[1].fixture == "generic_wall_washer_rgbw"
}

fn quick_start(ui: &mut egui::Ui, show: &Show, st: &mut UiState) {
    let has_devices = !show.patch.is_empty();
    let has_midi = show.midi.iter().any(|m| m.is_some());
    if has_devices && has_midi {
        if is_example_patch(show) && !st.prefs.example_hint_closed {
            example_card(ui, show, st);
        }
        return;
    }
    // Art-Net to broadcast is the default, so an output is always there – say where it goes
    let out = if show.outputs.is_empty() {
        tf!("Art-Net an {}", "Art-Net to {}", show.artnet_ip)
    } else {
        tf!("{} Ausgang/Ausgänge eingerichtet", "{} output(s) set up", show.outputs.len())
    };
    section(ui, t("Schnellstart", "Quick start"), |ui| {
        let step = |ui: &mut egui::Ui, done: bool, n: u8, text: &str| {
            let mark = if done { "✔" } else { "○" };
            let col = if done { GREEN } else { YELLOW };
            ui.label(RichText::new(format!("{mark} {n}.")).strong().color(col));
            ui.label(text);
        };
        egui::Grid::new("quickstart").num_columns(3).spacing([10.0, 8.0]).show(ui, |ui| {
            step(ui, true, 1, &tf!("Ausgang: {out} – ändern unter Einstellungen", "Output: {out} – change it in Settings"));
            if ui.add(skin::Key::new(t("Einstellungen …", "Settings …"))).clicked() {
                st.tab = Tab::Settings;
            }
            ui.end_row();
            step(ui, has_devices, 2, t("Geräte hinzufügen: welche Geräte wo hängen", "Add devices: which devices hang where"));
            if ui.add(skin::Key::new(t("+ Gerät hinzufügen …", "+ Add device …"))).clicked() {
                st.tab = Tab::Patch;
                st.add_win = true;
            }
            ui.end_row();
            step(ui, has_midi, 3, t("MIDI-Kanal einem Universum zuordnen: dann spielen Noten das Licht", "Map a MIDI channel to a universe: then notes play the light"));
            if ui.add(skin::Key::new(t("MIDI-Zuordnung …", "MIDI mapping …"))).clicked() {
                st.tab = Tab::Settings;
            }
            ui.end_row();
        });
        hint(ui, t("Verschwindet von selbst, sobald Geräte und MIDI eingerichtet sind.", "Goes away by itself once devices and MIDI are set up."));
    });
    ui.add_space(6.0);
}

/// First start: the shipped example patch is loaded – say what it is and how to replace it
fn example_card(ui: &mut egui::Ui, show: &Show, st: &mut UiState) {
    let notes = show
        .fixtures
        .iter()
        .flat_map(|f| (0..f.channels.len()).filter_map(move |c| show.midi_for(f.universe, f.slot(c))))
        .collect::<Vec<_>>();
    let range = match (notes.iter().map(|x| x.1).min(), notes.iter().map(|x| x.1).max(), notes.first()) {
        (Some(a), Some(b), Some((mc, _))) => tf!("MIDI-Kanal {} · Noten {}–{}", "MIDI channel {} · notes {}–{}", mc + 1, a, b),
        _ => String::new(),
    };
    section(ui, t("Beispiel-Patch", "Example patch"), |ui| {
        ui.label(t(
            "Zum Ausprobieren ist ein Beispiel geladen: 2 RGB-PARs in der Gruppe „Stage Front“ und ein RGBW-Wash in „Stage Rear“.",
            "An example is loaded to try things out: 2 RGB PARs in the group “Stage Front” and an RGBW wash in “Stage Rear”.",
        ));
        if !range.is_empty() {
            ui.label(tf!(
                "Spiel in Reaper {range} – die Velocity ist der Wert. Unten siehst du Bühne und Fader.",
                "Play {range} in Reaper – the velocity is the value. Stage and faders are below.",
            ));
        }
        ui.horizontal(|ui| {
            if ui.add(skin::Key::new(t("Zum Patch …", "Go to patch …"))).on_hover_text(t("Geräte ändern, löschen oder eigene hinzufügen", "Change or remove devices, or add your own")).clicked() {
                st.tab = Tab::Patch;
            }
            if ui.add(skin::Key::new(t("Ausblenden", "Hide"))).clicked() {
                st.prefs.example_hint_closed = true;
                st.prefs_dirty = true;
            }
        });
    });
    ui.add_space(6.0);
}

/// Things that must be seen during a show: config not readable (old show keeps running),
/// sender restarted after a crash
fn live_alerts(ui: &mut egui::Ui, shared: &Shared) {
    if shared.stale_config.load(Relaxed) {
        ui.colored_label(RED, t("Konfig nicht lesbar – letzte Show läuft weiter", "Config not readable – last show keeps running"))
            .on_hover_text(t(
                "Der Konfig-Ordner oder die Patch-Datei ist gerade nicht erreichbar (USB-Stick, Netz- oder Cloud-Ordner). \
                 Die Ausgabe läuft mit der zuletzt geladenen Show weiter und übernimmt Änderungen, sobald die Dateien wieder da sind.",
                "The config folder or the patch file can't be reached right now (USB stick, network or cloud folder). \
                 Output keeps running with the last loaded show and picks up changes as soon as the files are back.",
            ));
    }
    let rs = shared.sender_restarts.load(Relaxed);
    if rs > 0 {
        ui.colored_label(RED, tf!("Ausgabe {rs}× neu gestartet", "Output restarted {rs}×")).on_hover_text(t(
            "Die Ausgabe ist abgestürzt und hat sich selbst neu gestartet. Bitte melden (GitHub Issue), \
             am besten mit dem, was gerade passiert ist.",
            "The output crashed and restarted itself. Please report it (GitHub issue), ideally with what was \
             happening at the time.",
        ));
    }
}

/// Folded header: the tabs, and on the right what must always be visible – is anything going
/// out (packets/s), blackout / output off – plus the usual controls
fn compact_bar(ui: &mut egui::Ui, params: &BridgeParams, shared: &Shared, show: Option<&Show>, st: &mut UiState) {
    // one flowing row: when the window is narrow the rest moves to the next line – nothing
    // lies on top of anything
    ui.horizontal_wrapped(|ui| {
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
        tab_buttons(ui, shared, st);
        ui.add_space(12.0);
        // the patch name only in the full header: folded, the bar stays short
        live_alerts(ui, shared);
        if show.is_some_and(|s| s.error_count() > 0) {
            ui.colored_label(RED, "⚠");
        }
        let m = shared.master();
        if m < 0.999 {
            ui.colored_label(if m <= 0.001 { RED } else { YELLOW }, format!("Master {:.0} %", m * 100.0));
        }
        // what goes out
        let out_on = shared.out_on.load(Relaxed);
        let usb = shared.usb_status.lock().map(|g| g.clone()).unwrap_or_default();
        let usb_ok = usb.iter().any(|x| x.level == crate::usb::UsbLevel::Ok);
        if shared.bypassed.load(Relaxed) {
            ui.colored_label(RED, "✖ BYPASS");
        } else if !out_on {
            ui.colored_label(YELLOW, t("⚠ Ausgabe aus", "⚠ Output off"));
        } else {
            let col = if st.rate > 0.5 { GREEN } else { YELLOW };
            ui.colored_label(col, tf!("● {:.0} Pakete/s", "● {:.0} packets/s", st.rate)).on_hover_text(t(
                "Art-Net-Pakete, die diese Bridge gerade sendet",
                "Art-Net packets this bridge is sending right now",
            ));
            if usb_ok {
                ui.colored_label(GREEN, "USB ✔");
            }
            if shared.blackout_on.load(Relaxed) {
                ui.colored_label(RED, "✖ BLACKOUT");
            }
        }
        midi_lamp(ui, shared, st);
        // the usual controls as one block on the right edge (wraps to the next line if no room)
        let edge = ui.clip_rect().right().min(ui.ctx().screen_rect().right()) - 6.0;
        right_block(ui, edge, egui::Id::new("top_ctrl_w_compact"), |ui| top_right_controls(ui, params, shared, st));
    });
}

fn usb_color(l: crate::usb::UsbLevel) -> Color32 {
    match l {
        crate::usb::UsbLevel::Ok => GREEN,
        crate::usb::UsbLevel::Warn => YELLOW,
        crate::usb::UsbLevel::Error => RED,
    }
}

/// Top status: every output with its universes – Art-Net target, USB adapter, port and state
fn output_status_line(
    ui: &mut egui::Ui,
    show: Option<&Show>,
    shared: &Shared,
    st: &mut UiState,
    target: &str,
) {
    let Some(show) = show else { return };
    let statuses = shared
        .usb_status
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default();
    // universes that are actually sent (mapped to a MIDI channel)
    let mut unis: Vec<u16> = show.midi.iter().flatten().map(|m| m.universe).collect();
    unis.sort_unstable();
    unis.dedup();
    // group universes per output
    let mut outs: Vec<(OutKind, Vec<u16>)> = Vec::new();
    for &u in &unis {
        for k in config::outputs_for(&show.outputs, u) {
            match outs.iter_mut().find(|(o, _)| *o == k) {
                Some((_, v)) => v.push(u),
                None => outs.push((k, vec![u])),
            }
        }
    }
    // every output as one detail line (shown on hover) with its state
    let mut lines: Vec<(Color32, String)> = Vec::new();
    for (k, us) in &outs {
        let ulist = us.iter().map(|u| u.to_string()).collect::<Vec<_>>().join(", ");
        let pre = format!("Uni. {ulist} →");
        let rate_col = if st.rate > 0.5 { GREEN } else { YELLOW };
        match k {
            OutKind::ArtNet(ip) => {
                let dest = ip.map(|i| i.to_string()).unwrap_or_else(|| target.to_string());
                lines.push((rate_col, tf!("{pre} Art-Net {dest} ({:.0} Pakete/s)", "{pre} Art-Net {dest} ({:.0} packets/s)", st.rate)));
            }
            OutKind::Off => lines.push((Color32::from_gray(150), tf!("{pre} aus", "{pre} off"))),
            OutKind::Sacn(_) => lines.push((rate_col, tf!("{pre} {} ({:.0} Pakete/s)", "{pre} {} ({:.0} packets/s)", k.label(), st.rate))),
            OutKind::Osc(_) => lines.push((rate_col, format!("{pre} {}", k.label()))),
            _ => match statuses.iter().find(|x| x.kind == *k) {
                Some(x) => {
                    let short = match x.level {
                        crate::usb::UsbLevel::Ok => t("✔ verbunden", "✔ connected"),
                        crate::usb::UsbLevel::Warn => t("⚠ nicht bestätigt", "⚠ not confirmed"),
                        crate::usb::UsbLevel::Error => t("✖ nicht verbunden", "✖ not connected"),
                    };
                    lines.push((usb_color(x.level), format!("{pre} {} {short} – {}", k.label(), x.text)));
                }
                None => lines.push((YELLOW, tf!("{pre} {} startet …", "{pre} {} starting …", k.label()))),
            },
        }
    }
    // one pill: green ✔ all good, yellow ⚠ look at it, red ✖ the light doesn't get out
    let worst_usb = statuses
        .iter()
        .filter(|x| outs.iter().any(|(k, _)| *k == x.kind))
        .map(|x| x.level)
        .max_by_key(|l| match l {
            crate::usb::UsbLevel::Ok => 0,
            crate::usb::UsbLevel::Warn => 1,
            crate::usb::UsbLevel::Error => 2,
        });
    let net = outs.iter().any(|(k, _)| matches!(k, OutKind::ArtNet(_) | OutKind::Sacn(_)));
    let (col, text) = if shared.bypassed.load(Relaxed) {
        (RED, t("✖ Bypass – nichts wird gesendet", "✖ Bypass – nothing is sent").to_string())
    } else if !shared.out_on.load(Relaxed) {
        (YELLOW, t("⚠ Ausgabe aus", "⚠ Output off").to_string())
    } else if outs.is_empty() {
        (YELLOW, t("⚠ Kein MIDI-Kanal zugeordnet", "⚠ No MIDI channel mapped").to_string())
    } else if worst_usb == Some(crate::usb::UsbLevel::Error) {
        (RED, t("✖ USB-DMX nicht verbunden", "✖ USB DMX not connected").to_string())
    } else if worst_usb == Some(crate::usb::UsbLevel::Warn) || (net && st.rate <= 0.5) {
        (YELLOW, t("⚠ Ausgabe prüfen", "⚠ Check the output").to_string())
    } else if net {
        (GREEN, tf!("✔ Sendet · {:.0}/s", "✔ Sending · {:.0}/s", st.rate))
    } else {
        (GREEN, t("✔ Sendet", "✔ Sending").to_string())
    };
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(t("Ausgabe:", "Output:")).strong());
        // a little LCD window: the state colour lights the digits (green = sending)
        let pill = skin::Key::new(RichText::new(text).monospace()).lcd(col);
        let r = ui.add(pill).on_hover_ui(|ui| {
            ui.label(RichText::new(t("Ausgänge", "Outputs")).strong());
            if lines.is_empty() {
                ui.label(t("keine – kein MIDI-Kanal zugeordnet", "none – no MIDI channel mapped"));
            }
            for (c, l) in &lines {
                ui.colored_label(*c, l.as_str());
            }
            ui.add_space(4.0);
            ui.label(RichText::new(t("Klick: Ausgänge einstellen", "Click: set up outputs")).weak());
        });
        if r.clicked() {
            st.tab = Tab::Settings;
        }
        // short summary next to it: where it goes
        let summary: Vec<String> = outs
            .iter()
            .filter(|(k, _)| !matches!(k, OutKind::Off))
            .map(|(k, _)| match k {
                OutKind::ArtNet(ip) => format!("Art-Net {}", ip.map(|i| i.to_string()).unwrap_or_else(|| target.to_string())),
                _ => k.label(),
            })
            .collect();
        if !summary.is_empty() {
            ui.label(RichText::new(summary.join(" · ")).color(INFO));
        }
    });
}

/// 0..1: how much the MIDI socket in the logo glows (flash on a message, then fade)
fn midi_glow(ui: &egui::Ui, shared: &Shared, st: &UiState) -> f32 {
    let now = ui.input(|i| i.time);
    if shared.event_count.load(Relaxed) == 0 {
        return 0.0;
    }
    (1.0 - (now - st.midi_flash) as f32 / 0.35).clamp(0.0, 1.0)
}

/// MIDI lamp: lights up with every incoming MIDI message and fades out
fn midi_lamp(ui: &mut egui::Ui, shared: &Shared, st: &mut UiState) {
    let now = ui.input(|i| i.time);
    let n = shared.event_count.load(Relaxed);
    if n != st.midi_seen {
        st.midi_seen = n;
        st.midi_flash = now;
    }
    let age = (now - st.midi_flash) as f32;
    let glow = if n == 0 { 0.0 } else { (1.0 - age / 0.35).clamp(0.0, 1.0) };
    let (r, resp) = ui.allocate_exact_size(egui::vec2(12.0, 12.0), egui::Sense::hover());
    let off = Color32::from_gray(55);
    let c = if glow > 0.0 { off.lerp_to_gamma(GREEN, 0.35 + 0.65 * glow) } else if n > 0 { Color32::from_rgb(40, 80, 50) } else { off };
    ui.painter().circle_filled(r.center(), 5.0, c);
    ui.painter().circle_stroke(r.center(), 5.0, egui::Stroke::new(1.0_f32, Color32::from_gray(25)));
    resp.on_hover_text(if n == 0 {
        t("MIDI: noch nichts empfangen. Läuft die Spur in Reaper, und geht ihr MIDI in dieses Plugin?", "MIDI: nothing received yet. Is the track playing in Reaper, and does its MIDI go into this plugin?")
    } else {
        t("MIDI: leuchtet bei jeder Nachricht auf", "MIDI: lights up with every message")
    });
    ui.label(RichText::new("MIDI").small().strong());
    // (the frame clock above already repaints at 30 fps while the lamp fades)
    let _ = glow;
}

fn last_midi_text(shared: &Shared, show: Option<&Show>, fmt: NoteFmt) -> String {
    if shared.event_count.load(Relaxed) == 0 {
        return t("Noch kein MIDI empfangen.", "No MIDI received yet.").into();
    }
    let ev = shared.last_event.load(Relaxed);
    let kind = ev >> 24;
    let ch = ((ev >> 16) & 0x0F) as u8;
    let n = ((ev >> 8) & 0xFF) as u8;
    let v = (ev & 0xFF) as u8;
    let kind_s = match kind {
        shared::EV_NOTE_ON => "Note On",
        shared::EV_NOTE_OFF => "Note Off",
        shared::EV_PRESSURE => "Poly-AT",
        shared::EV_CC => "CC",
        shared::EV_RELEASE => "All Notes Off",
        _ => "?",
    };
    if kind == shared::EV_RELEASE {
        return tf!("Letztes MIDI: {kind_s} · Kanal {}", "Last MIDI: {kind_s} · channel {}", ch + 1);
    }
    let dest = show
        .and_then(|s| {
            // an own note from the patch goes elsewhere than the mapping says
            let (universe, slot) = match s.note_slot.get(&(ch, n)) {
                Some(&x) => x,
                None => {
                    let m = s.midi[ch as usize]?;
                    (m.universe, m.first_slot() + n as usize)
                }
            };
            Some(match s.lookup(universe, slot) {
                Some((f, c)) => format!("Uni. {} · DMX {} = {}: {}", universe, slot + 1, f.name, c.label),
                None => tf!(
                    "Uni. {} · DMX {} (nicht gepatcht)",
                    "Uni. {} · DMX {} (not patched)",
                    universe,
                    slot + 1
                ),
            })
        })
        .unwrap_or_else(|| t("MIDI-Kanal nicht zugeordnet", "MIDI channel not mapped").into());
    let what = if kind == shared::EV_CC {
        format!("CC {n}")
    } else {
        format!("{} {}", t("Note", "note"), config::note_text(n, fmt))
    };
    tf!(
        "Letztes MIDI: {kind_s} · Kanal {} · {what} → {v}  ·  {dest}",
        "Last MIDI: {kind_s} · channel {} · {what} → {v}  ·  {dest}",
        ch + 1
    )
}

fn tab_bar(ui: &mut egui::Ui, shared: &Shared, st: &mut UiState) {
    ui.horizontal_wrapped(|ui| tab_buttons(ui, shared, st));
}

fn tab_buttons(ui: &mut egui::Ui, shared: &Shared, st: &mut UiState) {
    let patch_dirty = st.patch != st.patch_base || st.groups != st.groups_base;
    let settings_dirty = st.settings != st.settings_base;
    let fx_dirty = st.fx_edit.as_ref().is_some_and(|f| f.dirty());
    let live_ovr = shared.override_state().0;
    let tabs = [
        (Tab::Live, "Live", false),
        (Tab::Patch, "Patch", patch_dirty),
        (Tab::Fixtures, t("Meine Fixtures", "My Fixtures"), fx_dirty),
        (Tab::Library, t("Fixture-Bibliothek", "Fixture Library"), false),
        (Tab::Monitor, t("Art-Net-Monitor", "Art-Net Monitor"), false),
        (Tab::Settings, t("Einstellungen", "Settings"), settings_dirty),
    ];
    for (tab, label, dirty) in tabs {
            let text = if dirty { format!("{label} •") } else { label.to_string() };
            // real buttons: the inactive ones keep their grey frame; selected ones keep the
            // rounded corners (egui would square them)
            // big glossy keys, easy to hit; the open tab is lit amber
            // big keys under the full header; folded, the bar stays one slim line
            let mut b = if st.prefs.header_full {
                skin::Key::new(RichText::new(text).strong().size(14.0)).selected(st.tab == tab).chunky()
            } else {
                skin::Key::new(RichText::new(text).strong()).selected(st.tab == tab)
            };
            // Live shows the state of the fader area: red = test, yellow = fader overrides
            if tab == Tab::Live {
                if st.test_armed {
                    b = b.fill(RED.gamma_multiply(if st.tab == tab { 0.9 } else { 0.55 }));
                } else if live_ovr {
                    b = b.fill(YELLOW.gamma_multiply(if st.tab == tab { 0.75 } else { 0.4 }));
                }
            }
            let tip = match tab {
                Tab::Live => t("Live: was gerade rausgeht, Fader zum Übersteuern, Gerätetest.", "Live: what goes out right now, faders to override, fixture test."),
                Tab::Patch => t("Patch: welche Geräte wo hängen – und welche Note was steuert.", "Patch: which fixtures hang where – and which note drives what."),
                Tab::Fixtures => t("Meine Fixtures: eigene Gerätetypen anlegen, aus Vorlagen ableiten, in Ordner sortieren.", "My Fixtures: create your own fixture types, derive them from templates, sort them into folders."),
                Tab::Library => t("Fixture-Bibliothek: fertige Gerätetypen suchen und übernehmen.", "Fixture Library: find ready-made fixture types and take them over."),
                Tab::Monitor => t("Art-Net-Monitor: was im Netz gesendet wird, als Oszilloskop.", "Art-Net Monitor: what is sent on the network, as an oscilloscope."),
                Tab::Settings => t("Einstellungen: Ausgänge, MIDI-Kanäle, Sprache, Updates.", "Settings: outputs, MIDI channels, language, updates."),
            };
            let r = ui.add(b);
            if helped(r, tip, tip).clicked()
            {
                st.tab = tab;
                st.info = None;
            }
    }
}

// ---------------------------------------------------------------------------
// Live
// ---------------------------------------------------------------------------

fn live_tab(ui: &mut egui::Ui, show: &Show, shared: &Shared, master: f32, output_on: bool, st: &mut UiState) {
    let bpm = st.prefs.bpm;
    let fmt = st.prefs.notes;

    quick_start(ui, show, st);

    let problems: Vec<_> = show.messages.iter().filter(|m| m.level != Level::Info).collect();
    if !problems.is_empty() {
        section(ui, t("Hinweise zur Konfiguration", "Configuration notes"), |ui| {
            for m in problems {
                match m.level {
                    Level::Error => ui.colored_label(RED, tf!("Fehler: {}", "Error: {}", m.text)),
                    _ => ui.colored_label(YELLOW, tf!("Hinweis: {}", "Note: {}", m.text)),
                };
            }
        });
        ui.add_space(6.0);
    }

    if show.fixtures.is_empty() {
        ui.label(t(
            "Keine Geräte gepatcht – im Tab „Patch“ oder „Fixture-Bibliothek“ hinzufügen.",
            "No devices patched – add some in the “Patch” or “Fixture Library” tab.",
        ));
        return;
    }
    let time = ui.input(|i| i.time);

    let all_vals: Vec<Vec<u8>> = show
        .fixtures
        .iter()
        .map(|f| {
            let buf = shared.buffer_for_universe(f.universe);
            (0..f.channels.len())
                .map(|c| buf.map_or(0, |b| shared.output_value(b, f.slot(c), master)))
                .collect()
        })
        .collect();

    // ---- stage ----
    let mut tile = st.prefs.tile;
    let mut stage_view = st.prefs.stage_view;
    fold_section(ui, t("Bühne", "Stage"), |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new(t("Ansicht:", "View:")).small());
            // either/or: two keys in one frame, one lit
            skin::switch(ui, &mut stage_view, &[(false, t("Liste", "List")), (true, t("Bühne", "Stage"))]);
            ui.add_space(10.0);
            ui.label(RichText::new(t("Info unter den Kacheln:", "Info below tiles:")).small());
            egui::ComboBox::from_id_salt("tileinfo")
                .selected_text(tile_info_label(tile))
                .width(110.0)
                .show_ui(ui, |ui| {
                    for ti in [TileInfo::Nothing, TileInfo::Address, TileInfo::Dimmer, TileInfo::Midi] {
                        ui.selectable_value(&mut tile, ti, tile_info_label(ti));
                    }
                });
        });
        ui.add_space(4.0);
        egui::Frame::NONE.fill(STAGE_BG).corner_radius(6.0).inner_margin(8.0).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let any_group = show.fixtures.iter().any(|f| !f.group.trim().is_empty());
            if stage_view {
                stage_layout(ui, show, &all_vals, time, bpm, fmt, tile);
            } else if !any_group {
                ui.horizontal_wrapped(|ui| {
                    for (f, vals) in show.fixtures.iter().zip(&all_vals) {
                        stage_tile(ui, show, f, vals, time, bpm, fmt, tile);
                    }
                });
            } else {
                // groups side by side, e.g. Stage Left | Center | Stage Right – each with its name
                let mut runs: Vec<(String, Vec<usize>)> = Vec::new();
                for (i, f) in show.fixtures.iter().enumerate() {
                    let g = f.group.trim().to_string();
                    match runs.last_mut() {
                        Some((lg, v)) if *lg == g => v.push(i),
                        _ => runs.push((g, vec![i])),
                    }
                }
                ui.horizontal_wrapped(|ui| {
                    for (g, idx) in &runs {
                        // the same look as the groups in the tables: orange frame, amber capitals
                        egui::Frame::NONE
                            .stroke(egui::Stroke::new(1.0_f32, skin::ORANGE.gamma_multiply(0.45)))
                            .corner_radius(4.0)
                            .inner_margin(6.0)
                            .show(ui, |ui| {
                                ui.vertical(|ui| {
                                    let label = if g.is_empty() { t("Ohne Gruppe", "No group").to_string() } else { g.clone() };
                                    ui.label(group_text(&label, g.is_empty()));
                                    ui.horizontal(|ui| {
                                        for &i in idx {
                                            stage_tile(ui, show, &show.fixtures[i], &all_vals[i], time, bpm, fmt, tile);
                                        }
                                    });
                                });
                            });
                    }
                });
            }
        });
    });
    if tile != st.prefs.tile || stage_view != st.prefs.stage_view {
        st.prefs.tile = tile;
        st.prefs.stage_view = stage_view;
        st.prefs_dirty = true;
    }

    ui.add_space(8.0);

    // ---- faders ----
    if st.test_sel_dir.as_deref() != Some(show.dir.as_path()) {
        st.test_sel = load_test_sel(&show.dir);
        st.test_sel_dir = Some(show.dir.clone());
    }
    let (any_ovr, any_lock) = shared.override_state();
    let mut held: Option<TestTarget> = None;
    let mut sel_changed = false;

    // red = test armed, yellow = overrides active
    let (stroke, fill) = if st.test_armed {
        (RED, RED.gamma_multiply(0.10))
    } else if any_ovr {
        (YELLOW, YELLOW.gamma_multiply(0.07))
    } else {
        (ui.visuals().widgets.noninteractive.bg_stroke.color, ui.visuals().faint_bg_color)
    };
    // the stroke keeps its width in every state, so the content never shifts
    egui::Frame::group(ui.style())
        .fill(fill)
        .stroke(egui::Stroke::new(2.0_f32, stroke))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Fader").strong());
                ui.add_space(8.0);
                // how the values are shown
                let mut fmt = st.prefs.value_fmt;
                if skin::segmented(ui, &mut fmt, &[(0u8, "DEC"), (1, "%"), (2, "HEX")], true) {
                    st.prefs.value_fmt = fmt;
                    st.prefs_dirty = true;
                }
                ui.separator();
                if ui
                    .add_enabled(any_ovr, skin::Key::new(t("Fader zurücksetzen", "Reset faders")))
                    .on_hover_text(t(
                        "Alle Fader-Overrides aufheben (gesperrte bleiben) – MIDI hat wieder das Sagen",
                        "Clear all fader overrides (locked ones stay) – MIDI is in charge again",
                    ))
                    .clicked()
                {
                    shared.reset_overrides(false);
                }
                if ui
                    .add_enabled(any_lock, skin::Key::new(t("Fader + Sperren zurücksetzen", "Reset faders + locks")))
                    .on_hover_text(t("Alle Overrides und alle Sperren aufheben", "Clear all overrides and all locks"))
                    .clicked()
                {
                    shared.reset_overrides(true);
                }
                ui.separator();
                let (txt, col) = if st.test_armed {
                    (t("TEST AKTIV", "TEST ACTIVE"), RED)
                } else {
                    (t("Test", "Test"), Color32::from_gray(60))
                };
                if ui
                    .add(
                        skin::Key::new(RichText::new(txt).strong().color(Color32::WHITE))
                            .fill(col)
                            .corner_radius(4.0),
                    )
                    .on_hover_text(t(
                        "Testmodus an/aus. Im Testmodus schicken die Test-Taster Licht, ohne die Show zu stören.",
                        "Test mode on/off. In test mode the test buttons send light without touching the show.",
                    ))
                    .clicked()
                {
                    st.test_armed = !st.test_armed;
                    st.test_latched.clear();
                    // leaving test mode drops the test values; overrides underneath come back as they were
                    st.test_set.clear();
                }
                if st.test_armed {
                    test_button(ui, st, &mut held, TestTarget::All, t("Alle testen", "Test all"));
                    let hold_txt = RichText::new(t("Test halten", "Test hold")).strong();
                    if ui
                        .add(skin::Key::new(hold_txt).selected(st.test_hold).corner_radius(4.0))
                        .on_hover_text(t(
                            "An: Test-Taster rasten ein (Klick an, Klick aus) – zum Hinlaufen und Prüfen.\nAus: an nur solange gedrückt.",
                            "On: test buttons latch (click on, click off) – to walk over and check.\nOff: on only while held.",
                        ))
                        .clicked()
                    {
                        st.test_hold = !st.test_hold;
                        st.test_latched.clear();
                    }
                    if !output_on {
                        ui.colored_label(YELLOW, t("Ausgabe ist aus – der Test sendet nichts.", "Output is off – the test sends nothing."));
                    }
                }
            });
            let hint = if st.test_armed {
                t(
                    "Taster: an solange gedrückt („Test halten“: rastet ein). Aufgeklappt legt das Häkchen „Test“ fest, welche \
                     Kanäle auf 255 gehen; alle anderen gehen auf ihren Ruhewert. Fader, 0 und Max setzen reine Testwerte (rot) – \
                     sie gelten, solange der Testmodus an ist, und verschwinden mit ihm; deine Overrides bleiben unberührt. \
                     Der Test überschreibt MIDI, Master und Blackout.",
                    "Buttons: on while held (“Test hold”: they latch). Expanded, the “Test” tick sets which channels go to 255; \
                     all others go to their rest value. Faders, 0 and Max set test-only values (red) – they hold while test mode \
                     is on and vanish with it; your overrides stay untouched. The test overrides MIDI, master and blackout.",
                )
            } else {
                t(
                    "Ein bewegter Fader ist ein Override (gelb): er gilt, bis MIDI auf dem Kanal kommt. Mit dem Schloss \
                     bleibt er auch gegen MIDI stehen.",
                    "A moved fader is an override (yellow): it holds until MIDI arrives on the channel. With the lock it \
                     stays even against MIDI.",
                )
            };
            ui.label(RichText::new(hint).weak().small());
            ui.separator();
            if !show.fixtures.is_empty() {
                let grouped = show.fixtures.iter().any(|f| !f.group.trim().is_empty());
                table_head(ui, |ui| {
                    if grouped {
                        ui.add_space(GUTTER);
                    }
                    fixed_cell(ui, ARROW_W, |_| {});
                    for (h, w) in [
                        t("Name", "Name"),
                        t("Hersteller", "Maker"),
                        t("Modus", "Ch. mode"),
                        t("Uni.", "Uni."),
                        "DMX",
                        "MIDI",
                    ]
                    .into_iter()
                    .zip(LIVE_COLS)
                    {
                        fixed_cell(ui, w, |ui| {
                            ui.label(RichText::new(h).strong().color(head_text()));
                        });
                    }
                });
            }
            let any_group = show.fixtures.iter().any(|f| !f.group.trim().is_empty());
            let mut spans: Vec<(f32, f32)> = Vec::new();
            let mut open_top: Option<f32> = None;
            for (i, (f, vals)) in show.fixtures.iter().zip(&all_vals).enumerate() {
                // a heading where a new group starts
                let g = f.group.trim();
                if any_group && (i == 0 || show.fixtures[i - 1].group.trim() != g) {
                    if let Some(t0) = open_top.take() {
                        spans.push((t0, ui.cursor().top()));
                    }
                    ui.add_space(if i == 0 { 6.0 } else { 12.0 });
                    open_top = Some(ui.cursor().top());
                    let label = if g.is_empty() { t("Ohne Gruppe", "No group").to_string() } else { g.to_string() };
                    let n = show.fixtures.iter().filter(|x| x.group.trim() == g).count();
                    group_band(ui, GUTTER + ARROW_W + LIVE_COLS.iter().sum::<f32>(), |ui| {
                        ui.label(group_text(&label, g.is_empty()));
                        ui.label(RichText::new(if n == 1 { t("1 Gerät", "1 device").to_string() } else { tf!("{n} Geräte", "{n} devices") }).weak());
                    });
                    ui.add_space(3.0);
                }
                fader_block(ui, show, shared, st, i, f, vals, bpm, fmt, &mut held, &mut sel_changed);
            }
            if let Some(t0) = open_top {
                spans.push((t0, ui.cursor().top()));
            }
            let right = ui.max_rect().left() + GUTTER + ARROW_W + LIVE_COLS.iter().sum::<f32>();
            group_frames(ui, &spans, right);
        });

    if sel_changed {
        save_test_sel(&show.dir, &st.test_sel);
    }
    run_test(show, shared, st, held);
}

/// Who sends: IP and port, and whether it is this plugin or another program on this PC
fn source_name(m: &crate::monitor::Monitor, s: &crate::monitor::Source) -> String {
    let base = if s.port > 0 { format!("{}:{}", s.ip, s.port) } else { s.ip.to_string() };
    if crate::monitor::is_own(m, s.ip) {
        if crate::monitor::is_own_port(s.port) {
            format!("{base}  {}", t("(dieses Plugin)", "(this plugin)"))
        } else {
            format!("{base}  {}", t("(anderes Programm auf diesem PC)", "(other program on this PC)"))
        }
    } else {
        base
    }
}

/// Test button: momentary (on while held), or latching in "Test hold" mode
fn test_button(ui: &mut egui::Ui, st: &mut UiState, held: &mut Option<TestTarget>, target: TestTarget, label: &str) {
    let latched = st.test_latched.contains(&target);
    let r = ui.add(
        skin::Key::new(RichText::new(label).strong())
            .fill(if latched { YELLOW.gamma_multiply(0.75) } else { RED.gamma_multiply(0.45) })
            .corner_radius(4.0),
    );
    if st.test_hold {
        if r.clicked() {
            if latched {
                st.test_latched.retain(|x| *x != target);
            } else {
                st.test_latched.push(target);
            }
        }
    } else if r.is_pointer_button_down_on() {
        *held = Some(target);
        // light the pressed button
        ui.painter().rect_stroke(r.rect, 4.0, egui::Stroke::new(2.0_f32, YELLOW), egui::StrokeKind::Outside);
    }
}

/// Does this channel go to 255 in the test?
fn test_on(st: &UiState, f: &PatchedFixture, c: usize) -> bool {
    st.test_sel
        .get(&(f.name.clone(), c))
        .copied()
        .unwrap_or_else(|| f.channels.get(c).is_some_and(|ch| st.prefs.test_kinds.contains(&ch.kind)))
}

/// test.txt: "Device name = 1, 3, 4" (channels that go to 255) / "Device name = -" (none)
fn load_test_sel(dir: &Path) -> std::collections::HashMap<(String, usize), bool> {
    let mut m = std::collections::HashMap::new();
    let Ok(text) = std::fs::read_to_string(dir.join("test.txt")) else { return m };
    let mut per: std::collections::HashMap<String, Vec<usize>> = std::collections::HashMap::new();
    for line in text.lines() {
        let l = line.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        let Some((name, list)) = l.rsplit_once('=') else { continue };
        let v: Vec<usize> = list
            .split(',')
            .filter_map(|x| x.trim().parse::<usize>().ok())
            .filter(|x| *x >= 1)
            .collect();
        per.insert(name.trim().to_string(), v);
    }
    // a listed device: every channel is decided by the file
    for (name, on) in per {
        for c in 0..config::DMX_SIZE {
            m.insert((name.clone(), c), on.contains(&(c + 1)));
        }
    }
    m
}

fn save_test_sel(dir: &Path, sel: &std::collections::HashMap<(String, usize), bool>) {
    let mut names: Vec<&String> = sel.keys().map(|(n, _)| n).collect();
    names.sort();
    names.dedup();
    let mut out = String::from(
        "# Lampentest / fixture test: channels (1-based) that go to 255, \"-\" = none\n\
         # devices not listed: by channel type (ui.txt, test =)\n",
    );
    for n in names {
        let mut on: Vec<usize> = sel.iter().filter(|((k, _), v)| k == n && **v).map(|((_, c), _)| c + 1).collect();
        on.sort_unstable();
        let list = if on.is_empty() {
            "-".to_string()
        } else {
            on.iter().map(|c| c.to_string()).collect::<Vec<_>>().join(", ")
        };
        out.push_str(&format!("{n} = {list}\n"));
    }
    let _ = std::fs::write(dir.join("test.txt"), out);
}

/// Send (or stop) the test for the pressed / latched buttons
fn run_test(show: &Show, shared: &Shared, st: &mut UiState, held: Option<TestTarget>) {
    if !st.test_armed {
        shared.clear_test();
        return;
    }
    let mut targets = st.test_latched.clone();
    if let Some(h) = held {
        targets.push(h);
    }
    if targets.is_empty() && st.test_set.is_empty() {
        shared.clear_test();
        return;
    }
    let mut idx: Vec<usize> = Vec::new();
    for tg in targets {
        match tg {
            TestTarget::All => idx.extend(0..show.fixtures.len()),
            TestTarget::Fixture(i) => idx.push(i),
        }
    }
    idx.sort_unstable();
    idx.dedup();
    let mut slots: Vec<(usize, usize, u8)> = Vec::new();
    // devices under test: ticked channels to 255, the rest to their resting value – a test value
    // set on a channel wins
    for &i in &idx {
        let Some(f) = show.fixtures.get(i) else { continue };
        let Some(b) = shared.buffer_for_universe(f.universe) else { continue };
        for (c, ch) in f.channels.iter().enumerate() {
            let v = st
                .test_set
                .get(&(i, c))
                .copied()
                .unwrap_or(if test_on(st, f, c) { 255 } else { ch.rest });
            slots.push((b, f.slot(c), v));
        }
    }
    // test values on other devices hold on their own, the rest of those devices plays on
    for (&(i, c), &v) in &st.test_set {
        if idx.binary_search(&i).is_ok() {
            continue;
        }
        let Some(f) = show.fixtures.get(i) else { continue };
        if c >= f.channels.len() {
            continue;
        }
        let Some(b) = shared.buffer_for_universe(f.universe) else { continue };
        slots.push((b, f.slot(c), v));
    }
    shared.set_test(&slots);
}

fn tile_info_label(ti: TileInfo) -> &'static str {
    match ti {
        TileInfo::Nothing => t("Nichts", "Nothing"),
        TileInfo::Address => t("DMX-Adresse", "DMX address"),
        TileInfo::Dimmer => "Dimmer %",
        TileInfo::Midi => t("MIDI-Noten", "MIDI notes"),
    }
}

#[allow(clippy::too_many_arguments)]
/// Stage view: a 3 × 3 grid seen from the audience (rear row on top, front row at the bottom).
/// Every device sits at the place of its group; devices without a place wait in a row below.
#[allow(clippy::too_many_arguments)]
fn stage_layout(ui: &mut egui::Ui, show: &Show, all_vals: &[Vec<u8>], time: f64, bpm: bool, fmt: NoteFmt, tile: TileInfo) {
    let mut cells: Vec<Vec<usize>> = vec![Vec::new(); 9];
    let mut loose: Vec<usize> = Vec::new();
    for (i, f) in show.fixtures.iter().enumerate() {
        match f.stage {
            1..=9 => cells[f.stage as usize - 1].push(i),
            _ => loose.push(i),
        }
    }
    let gap = 6.0;
    let w = ((ui.available_width() - 2.0 * gap) / 3.0).max(90.0);
    let mid_used = cells[3..6].iter().any(|c| !c.is_empty());
    let line = Color32::from_gray(70);
    for row in 0..3 {
        if row == 1 && !mid_used {
            continue;
        }
        let top = ui.cursor().min;
        let mut row_h: f32 = 0.0;
        for col in 0..3 {
            let place = row * 3 + col;
            let idx = &cells[place];
            let min = egui::pos2(top.x + col as f32 * (w + gap), top.y);
            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(egui::Rect::from_min_size(min, egui::vec2(w, 2000.0)))
                    .layout(egui::Layout::top_down(egui::Align::Min)),
            );
            let resp = egui::Frame::NONE
                .stroke(egui::Stroke::new(1.0_f32, if idx.is_empty() { Color32::from_gray(45) } else { line }))
                .corner_radius(6.0)
                .inner_margin(6.0)
                .show(&mut child, |ui| {
                    ui.set_width(w - 14.0);
                    ui.set_min_height(64.0);
                    // names of the groups at this place
                    let mut names: Vec<String> = Vec::new();
                    for &i in idx {
                        let g = show.fixtures[i].group.trim().to_string();
                        if !g.is_empty() && !names.contains(&g) {
                            names.push(g);
                        }
                    }
                    let head = if names.is_empty() { config::stage_label(place as u8 + 1).to_string() } else { names.join(" · ") };
                    ui.vertical_centered(|ui| {
                        ui.label(if idx.is_empty() { RichText::new(head).small().color(Color32::from_gray(90)) } else { group_text(&head, false) });
                    });
                    // the tiles centred in their place (width of the tile row from the last frame)
                    let wid = egui::Id::new(("stage_row_w", place));
                    let row_w = ui.ctx().data(|d| d.get_temp::<f32>(wid)).unwrap_or(0.0);
                    let avail = ui.available_width();
                    let r = ui.horizontal_wrapped(|ui| {
                        if row_w > 0.0 && row_w < avail {
                            ui.add_space((avail - row_w) / 2.0);
                        }
                        let x0 = ui.cursor().left();
                        for &i in idx {
                            stage_tile(ui, show, &show.fixtures[i], &all_vals[i], time, bpm, fmt, tile);
                        }
                        ui.min_rect().right() - x0
                    });
                    if (r.inner - row_w).abs() > 0.5 {
                        ui.ctx().data_mut(|d| d.insert_temp(wid, r.inner));
                        ui.ctx().request_repaint();
                    }
                })
                .response;
            row_h = row_h.max(resp.rect.height());
        }
        // reserve the row: as high as its highest cell
        ui.allocate_exact_size(egui::vec2(3.0 * w + 2.0 * gap, row_h), egui::Sense::hover());
        ui.add_space(gap);
    }
    // audience edge
    let (r, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 14.0), egui::Sense::hover());
    ui.painter().hline(r.x_range(), r.top() + 1.0, egui::Stroke::new(2.0_f32, Color32::from_gray(90)));
    ui.painter().text(
        r.center_bottom(),
        egui::Align2::CENTER_BOTTOM,
        t("▼ Publikum ▼", "▼ Audience ▼"),
        egui::FontId::proportional(10.0),
        Color32::from_gray(120),
    );
    if !loose.is_empty() {
        ui.add_space(8.0);
        ui.label(
            RichText::new(if show.fixtures.iter().any(|f| !f.group.trim().is_empty()) {
                t(
                    "Ohne Platz – Bühnenplatz der Gruppe wählen: Patch → Gruppen …",
                    "No place yet – choose the group's stage place: Patch → Groups …",
                )
            } else {
                t(
                    "Ohne Platz – im Patch Geräte einer Gruppe zuordnen (Spalte „Gruppe“) und ihr unter „Gruppen …“ einen Bühnenplatz geben:",
                    "No place yet – in the patch put devices into a group (column “Group”) and give it a stage place under “Groups …”:",
                )
            })
            .small()
            .color(INFO),
        );
        ui.horizontal_wrapped(|ui| {
            for &i in &loose {
                stage_tile(ui, show, &show.fixtures[i], &all_vals[i], time, bpm, fmt, tile);
            }
        });
    }
}

fn stage_tile(
    ui: &mut egui::Ui,
    show: &Show,
    f: &PatchedFixture,
    vals: &[u8],
    time: f64,
    bpm: bool,
    fmt: NoteFmt,
    tile: TileInfo,
) {
    let p = preview::compute(f, vals, time);
    ui.vertical(|ui| {
        ui.set_max_width(80.0);
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(72.0, 44.0), egui::Sense::hover());
        let fill = if p.lit {
            Color32::from_rgb(p.rgb[0], p.rgb[1], p.rgb[2])
        } else {
            Color32::from_rgb(18, 18, 18)
        };
        ui.painter().rect_filled(rect, 4.0, fill);
        if let preview::Shutter::Blink { hz, .. } = p.shutter {
            // high contrast: black on bright, white on dark – also while flashing white
            ui.painter().text(
                rect.right_bottom() - egui::vec2(3.0, 2.0),
                egui::Align2::RIGHT_BOTTOM,
                freq_text(hz, bpm),
                egui::FontId::proportional(11.0),
                text_on(fill),
            );
        }
        resp.on_hover_text(format!(
            "{}\n{} · {}\nU{} · DMX {}\n{}",
            f.name,
            f.type_name,
            f.mode_name,
            f.universe,
            f.address,
            midi_range_text(show, f, fmt)
        ));
        ui.label(RichText::new(device_display_name(&f.name, show.type_info(&f.type_id))).small());
        let extra = match tile {
            TileInfo::Nothing => None,
            TileInfo::Address => Some(format!("U{} · {}", f.universe, f.address)),
            TileInfo::Dimmer => f
                .channels
                .iter()
                .position(|c| c.kind == ChanKind::Dimmer)
                .map(|c| format!("{:.0} %", vals[c] as f32 / 2.55)),
            TileInfo::Midi => show.midi_for(f.universe, f.slot(0)).map(|(mc, n1)| {
                let n2 = show
                    .midi_for(f.universe, f.slot(f.channels.len() - 1))
                    .map_or(n1, |(_, n)| n);
                format!("M{} · {}", mc + 1, note_range(fmt, n1, n2))
            }),
        };
        if let Some(x) = extra {
            ui.label(RichText::new(x).small().weak());
        }
    });
}

#[allow(clippy::too_many_arguments)]
/// Art-Net monitor: who sends what on the network
fn monitor_tab(ui: &mut egui::Ui, show: &Show, shared: &Shared, master: f32, output_on: bool, st: &mut UiState) {
    let out_rate = st.rate;
    let m = crate::monitor::touch();
    let sources: Vec<crate::monitor::Source> = m.sources.lock().map(|g| g.clone()).unwrap_or_default();
    // this bridge's own output, per universe – visible even when it goes out by unicast or USB
    let mut own_unis: Vec<u16> = show.midi.iter().flatten().map(|x| x.universe).collect();
    own_unis.sort_unstable();
    own_unis.dedup();
    if own_unis.is_empty() {
        own_unis.push(0);
    }
    let internal: Vec<crate::monitor::Source> = own_unis
        .iter()
        .map(|&u| {
            // what really leaves the plugin: nothing while the output is switched off
            let mut d = [0u8; config::DMX_SIZE];
            if output_on {
                if let Some(b) = shared.buffer_for_universe(u) {
                    for (a, x) in d.iter_mut().enumerate() {
                        *x = shared.output_value(b, a, master);
                    }
                }
            }
            crate::monitor::internal_source(u, d)
        })
        .collect();
    // is the own output of a universe actually going out? Art-Net: packets are being sent;
    // USB: the adapter answered
    let usb = shared.usb_status.lock().map(|g| g.clone()).unwrap_or_default();
    let own_live = |u: u16| -> bool {
        output_on
            && config::outputs_for(&show.outputs, u).iter().any(|k| match k {
                OutKind::ArtNet(_) | OutKind::Sacn(_) => out_rate > 0.5,
                OutKind::Osc(_) => true,
                OutKind::Off => false,
                _ => usb.iter().any(|x| x.kind == *k && x.level == crate::usb::UsbLevel::Ok),
            })
    };
    let err = m.error.lock().ok().and_then(|g| g.clone());
    // what the scope below shows: the picked row if it still exists, else this bridge's first
    // universe – the list always marks that row, so no extra heading is needed above the scope
    // input (what arrives from the network) and output (this instance) stand side by side;
    // the channel view below shows the row picked in either list
    let all: Vec<&crate::monitor::Source> = sources.iter().chain(internal.iter()).collect();
    let shown_key = st
        .mon_sel
        .filter(|&(ip, u)| all.iter().any(|x| x.ip == ip && x.universe == u))
        .or_else(|| sources.first().or(internal.first()).map(|x| (x.ip, x.universe)));
    let shown_internal = shown_key.is_some_and(|(ip, _)| ip == crate::monitor::INTERNAL_IP);
    let view: &[crate::monitor::Source] = if shown_internal { &internal } else { &sources };

    // this bridge's send rate per Art-Net universe (it sends every universe each cycle)
    let art_unis = own_unis
        .iter()
        .filter(|&&u| config::outputs_for(&show.outputs, u).iter().any(|k| matches!(k, OutKind::ArtNet(_))))
        .count()
        .max(1);
    let mut bg = st.prefs.monitor_background;
    section_with(
        ui,
        t("Art-Net im Netz", "Art-Net on the network"),
        |ui| {
            ui.checkbox(&mut bg, t("Im Hintergrund laufen", "Run in background")).on_hover_text(t(
                "An: der Monitor hört weiter zu und merkt sich (MEMORY), welche Kanäle benutzt wurden – auch wenn dieser Tab \
                 oder das Plugin-Fenster zu ist. Zum Programmieren.\nAus: kostet nichts, wenn der Monitor nicht zu sehen ist – \
                 richtig für den Bühnen-Laptop.\nWindows: Solange er zuhört, kann ein anderes Art-Net-Programm auf diesem PC Unicast-Pakete verpassen.",
                "On: the monitor keeps listening and remembers (MEMORY) which channels were used – even with this tab or the \
                 plugin window closed. For programming.\nOff: costs nothing while the monitor is not shown – right for the \
                 stage laptop.\nWindows: while listening, another Art-Net program on this PC may miss unicast packets.",
            ));
        },
        |ui| {
        ui.horizontal_wrapped(|ui| {
            let col = if err.is_some() { RED } else { GREEN };
            let now = ui.input(|i| i.time);
            let (pk, dm) = (m.rx_packets.load(Relaxed), m.rx_dmx.load(Relaxed));
            let (lp, ld, lt, _, _) = st.mon_rx;
            if now - lt >= 1.0 {
                let dt = (now - lt).max(0.001) as f32;
                st.mon_rx = (pk, dm, now, pk.saturating_sub(lp) as f32 / dt, dm.saturating_sub(ld) as f32 / dt);
                if lt == 0.0 {
                    st.mon_rx.3 = 0.0;
                    st.mon_rx.4 = 0.0;
                }
            }
            ui.colored_label(col, crate::monitor::listening_text(&m, st.mon_rx.3, st.mon_rx.4));
            ui.label("·");
            ui.label(tf!("{} Sender", "{} senders", sources.iter().filter(|s| s.active()).count()));
            if ui.add(skin::Key::new(t("Liste leeren", "Clear list")).small()).clicked() {
                crate::monitor::clear();
                st.mon_sel = None;
            }
        });

        // nothing at all from the network for a while: say what usually causes it
        let now = ui.input(|i| i.time);
        if m.rx_packets.load(Relaxed) > 0 || err.is_some() {
            st.mon_quiet_since = 0.0;
        } else if st.mon_quiet_since == 0.0 {
            st.mon_quiet_since = now;
        }
        if sources.is_empty() && st.mon_quiet_since > 0.0 && now - st.mon_quiet_since > 15.0 {
            egui::Frame::group(ui.style()).fill(YELLOW.gamma_multiply(0.12)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.colored_label(YELLOW, t("Seit 15 Sekunden kommt kein einziges Paket aus dem Netz an.", "Not a single packet has arrived from the network for 15 seconds."));
                ui.label(t(
                    "• Windows-Firewall: REAPER muss eingehende Verbindungen annehmen dürfen. Windows-Sicherheit → Firewall → \
                     „Zugriff von App durch Firewall zulassen“ → REAPER (Privat). Hat Windows früher gefragt und es wurde abgelehnt, \
                     steht unter „Erweiterte Einstellungen → Eingehende Regeln“ eine rote Block-Regel für REAPER – die löschen und \
                     REAPER neu starten. Läuft das Plugin in einer Bridge (reaper_host64.exe), gilt das für diese.\n\
                     • Netzwerk als „Öffentlich“ eingestuft? Auf „Privat“ stellen.\n\
                     • Der Sender schickt gezielt an ein anderes Gerät (z. B. den Node)? Dann kommt hier nichts an – auf Broadcast \
                     oder die IP dieses PCs stellen.\n\
                     • Gast-WLAN / Client-Isolation am Router trennt die Geräte voneinander.",
                    "• Windows firewall: REAPER must be allowed to accept incoming connections. Windows Security → Firewall → \
                     “Allow an app through firewall” → REAPER (Private). If Windows asked once and it was declined, “Advanced \
                     settings → Inbound rules” holds a red block rule for REAPER – delete it and restart REAPER. If the plugin runs \
                     in a bridge (reaper_host64.exe), the same goes for that.\n\
                     • Network set to “Public”? Switch it to “Private”.\n\
                     • The sender aims at another device (e.g. the node)? Then nothing arrives here – use broadcast or this PC's IP.\n\
                     • Guest Wi-Fi / client isolation on the router keeps devices apart.",
                ));
            });
        }

        // conflicts: one universe, several active senders
        let mut unis: Vec<u16> = sources.iter().filter(|s| s.active()).map(|s| s.universe).collect();
        unis.sort_unstable();
        unis.dedup();
        for u in unis {
            let who: Vec<String> = sources
                .iter()
                .filter(|s| s.active() && s.universe == u)
                .map(|s| source_name(&m, s))
                .collect();
            if who.len() > 1 {
                ui.colored_label(
                    RED,
                    tf!(
                        "Universum {u}: {} Sender gleichzeitig ({}) – die Lampen springen zwischen beiden hin und her.",
                        "Universe {u}: {} senders at once ({}) – the fixtures jump back and forth between them.",
                        who.len(),
                        who.join(", ")
                    ),
                );
            }
        }
        let mine: Vec<u16> = show.midi.iter().flatten().map(|x| x.universe).collect();

        ui.add_space(4.0);
        // input and output next to each other, each as wide as its table (no gap in the middle)
        ui.horizontal_top(|row| {
            row.vertical(|col| {
            // left: what arrives from the network
            egui::CollapsingHeader::new(RichText::new(t("Eingang · aus dem Netz", "Input · from the network")).strong())
                .id_salt("mon-in")
                .default_open(true)
                .show(col, |ui| {
                    egui::Grid::new("mongrid-in").striped(true).num_columns(6).show(ui, |ui| {
                        for h in [
                            t("Universum", "Universe"),
                            t("Sender", "Sender"),
                            t("Pakete/s", "Packets/s"),
                            t("zuletzt", "last"),
                            t("Kanäle > 0", "Channels > 0"),
                            "",
                        ] {
                            ui.label(RichText::new(h).strong());
                        }
                        ui.end_row();
                        if sources.is_empty() {
                            ui.label(RichText::new(t("– noch nichts empfangen –", "– nothing received yet –")).weak());
                            ui.end_row();
                        }
                        for s in &sources {
                            let sel = shown_key == Some((s.ip, s.universe));
                            let col = if s.active() { ui.visuals().text_color() } else { Color32::from_gray(110) };
                            if ui
                                .selectable_label(sel, RichText::new(crate::monitor::universe_label(s.universe)).color(col))
                                .on_hover_text(crate::monitor::universe_detail(s.universe))
                                .clicked()
                            {
                                st.mon_sel = Some((s.ip, s.universe));
                            }
                            ui.colored_label(col, source_name(&m, s));
                            ui.colored_label(col, format!("{:.0}", s.rate));
                            let ago = s.last.elapsed().as_secs_f32();
                            ui.colored_label(col, if ago < 1.0 { t("jetzt", "now").to_string() } else { format!("{ago:.0} s") });
                            ui.colored_label(col, s.data[..s.len].iter().filter(|v| **v > 0).count().to_string());
                            let ours = crate::monitor::is_own(&m, s.ip) && crate::monitor::is_own_port(s.port);
                            if mine.contains(&s.universe) && !ours && s.active() {
                                ui.colored_label(YELLOW, t("nutzt auch diese Bridge", "also used by this bridge"));
                            } else {
                                ui.label("");
                            }
                            ui.end_row();
                        }
                    });
                });
            });
            row.add_space(32.0);
            row.vertical(|col| {
            // right: what this instance sends
            egui::CollapsingHeader::new(RichText::new(t("Ausgang · diese Instanz", "Output · this instance")).strong())
                .id_salt("mon-out")
                .default_open(true)
                .show(col, |ui| {
                    egui::Grid::new("mongrid-out").striped(true).num_columns(4).show(ui, |ui| {
                        for h in [
                            t("Universum", "Universe"),
                            t("Pakete/s", "Packets/s"),
                            t("Status", "Status"),
                            t("Kanäle > 0", "Channels > 0"),
                        ] {
                            ui.label(RichText::new(h).strong());
                        }
                        ui.end_row();
                        for s in &internal {
                            let sel = shown_key == Some((s.ip, s.universe));
                            if ui
                                .selectable_label(sel, crate::monitor::universe_label(s.universe))
                                .on_hover_text(crate::monitor::universe_detail(s.universe))
                                .clicked()
                            {
                                st.mon_sel = Some((s.ip, s.universe));
                            }
                            let art = config::outputs_for(&show.outputs, s.universe).iter().any(|k| matches!(k, OutKind::ArtNet(_)));
                            if art && own_live(s.universe) {
                                ui.label(format!("{:.0}", out_rate / art_unis as f32));
                            } else {
                                ui.label("–");
                            }
                            if own_live(s.universe) {
                                ui.colored_label(GREEN, t("sendet", "sending"));
                            } else if !output_on {
                                ui.colored_label(YELLOW, t("Ausgabe aus", "output off"));
                            } else {
                                ui.colored_label(RED, t("kein Ausgang", "no output"));
                            }
                            ui.label(s.data.iter().filter(|v| **v > 0).count().to_string());
                            ui.end_row();
                        }
                    });
                });
            });
        });
        },
    );
    if bg != st.prefs.monitor_background {
        st.prefs.monitor_background = bg;
        st.prefs_dirty = true;
        crate::monitor::set_background(bg);
    }

    // channel view of the selected sender
    let sel = shown_key.and_then(|(ip, u)| view.iter().find(|s| s.ip == ip && s.universe == u));
    let Some(s) = sel else { return };
    let phosphor = st.prefs.phosphor;
    // afterglow: shown value = max(now, previous · decay) – about a second to fade out
    let dt = ui.input(|i| i.stable_dt).clamp(0.0, 0.1);
    let glow = st.mon_glow.entry((s.ip, s.universe)).or_insert_with(|| vec![0.0; config::DMX_SIZE]);
    let decay = (-dt / 0.35).exp();
    for i in 0..config::DMX_SIZE {
        let v = if i < s.len { s.data[i] as f32 / 255.0 } else { 0.0 };
        glow[i] = if phosphor { v.max(glow[i] * decay) } else { v };
    }
    let glow = glow.clone();

    ui.add_space(6.0);
    ui.scope(|ui| {
        if phosphor {
            // the scope's SOURCE button steps through these; LINK lights when the source is alive
            // the sender is picked in the list above; the SOURCE knob steps through its universes
            let keys: Vec<(std::net::Ipv4Addr, u16)> = view
                .iter()
                .filter(|x| x.ip == s.ip)
                .map(|x| (x.ip, x.universe))
                .collect();
            let internal_src = s.ip == crate::monitor::INTERNAL_IP;
            let linked = if internal_src { own_live(s.universe) } else { s.active() };
            let label = format!("U{}", s.universe);
            monitor_scope(ui, s, &glow, st, &keys, linked, &label);
        } else {
            ui.horizontal_wrapped(|ui| {
                let mut mem_on = !st.mon_memory_off;
                let r = ui.checkbox(&mut mem_on, t("Memory", "Memory"));
                st.mon_memory_off = !mem_on;
                r.on_hover_text(t(
                    "Markiert jeden Kanal, der seit dem Löschen schon einmal über 0 war – zum Finden von Noten, \
                     die auf dem falschen Kanal landen.",
                    "Marks every channel that was above 0 since the last clear – to find notes that land on the \
                     wrong channel.",
                ));
                if ui.add(skin::Key::new(t("Memory löschen", "Clear memory")).small()).clicked() {
                    crate::monitor::clear_memory();
                }
            });
            ui.add_space(4.0);
            monitor_flat(ui, s, !st.mon_memory_off);
        }
    });
    let _ = shared;
}

/// Plain 512-channel grid with hover readout
fn monitor_flat(ui: &mut egui::Ui, s: &crate::monitor::Source, memory: bool) {
    let n = config::DMX_SIZE;
    let w = ui.available_width();
    let label_w = 34.0;
    let cols: usize = if w >= 32.0 * 21.0 + label_w { 32 } else { 16 };
    let cw = ((w - label_w) / cols as f32).clamp(19.0, 24.0);
    let ch = 16.0;
    let rows = n.div_ceil(cols);
    let top = 18.0;
    let (rect, resp) =
        ui.allocate_exact_size(egui::vec2(label_w + cw * cols as f32, top + ch * rows as f32), egui::Sense::hover());
    let p = ui.painter_at(rect);
    let gx = rect.min.x + label_w;
    let gy = rect.min.y + top;
    let cell = |i: usize| {
        egui::Rect::from_min_size(egui::pos2(gx + (i % cols) as f32 * cw, gy + (i / cols) as f32 * ch), egui::vec2(cw, ch))
    };
    let val = |i: usize| if i < s.len { s.data[i] } else { 0 };
    // an LCD panel: dark glass, amber segments – every cell sits inside its own grid square,
    // nothing reaches over the lines
    p.rect_filled(
        egui::Rect::from_min_size(egui::pos2(gx, gy), egui::vec2(cw * cols as f32, ch * rows as f32)),
        0.0,
        Color32::from_rgb(0x10, 0x17, 0x13),
    );
    for i in 0..n {
        let v = val(i);
        let r = cell(i).shrink(1.5);
        if v > 0 {
            let k = v as f32 / 255.0;
            p.rect_filled(
                r,
                0.0,
                Color32::from_rgb((70.0 + 182.0 * k) as u8, (42.0 + 140.0 * k) as u8, (10.0 + 50.0 * k) as u8),
            );
        } else if memory && s.seen[i] {
            // was on before: a faint amber glow, the same colour family
            p.rect_filled(r, 0.0, Color32::from_rgb(0x3A, 0x2A, 0x10));
        }
    }
    let thin = egui::Stroke::new(1.0_f32, Color32::from_rgb(0x26, 0x30, 0x2A));
    let thick = egui::Stroke::new(2.0_f32, Color32::from_rgb(0x4A, 0x58, 0x50));
    for c in 0..=cols {
        let x = gx + c as f32 * cw;
        p.line_segment([egui::pos2(x, gy), egui::pos2(x, gy + ch * rows as f32)], if c % 4 == 0 { thick } else { thin });
    }
    for r in 0..=rows {
        let y = gy + r as f32 * ch;
        p.line_segment([egui::pos2(gx, y), egui::pos2(gx + cw * cols as f32, y)], thin);
    }
    for r in 0..rows {
        p.text(
            egui::pos2(gx - 4.0, gy + r as f32 * ch + ch / 2.0),
            egui::Align2::RIGHT_CENTER,
            (r * cols + 1).to_string(),
            egui::FontId::monospace(10.0),
            Color32::from_gray(170),
        );
    }
    for i in 0..n {
        let v = val(i);
        if v > 0 {
            p.text(
                cell(i).center(),
                egui::Align2::CENTER_CENTER,
                v.to_string(),
                egui::FontId::monospace(9.5),
                if v > 127 { Color32::from_rgb(0x2B, 0x16, 0x06) } else { Color32::from_rgb(0xFF, 0xE3, 0xA3) },
            );
        }
    }
    let hover = resp.hover_pos().and_then(|pos| {
        let c = ((pos.x - gx) / cw).floor();
        let r = ((pos.y - gy) / ch).floor();
        (c >= 0.0 && (c as usize) < cols && r >= 0.0).then(|| r as usize * cols + c as usize).filter(|i| *i < n)
    });
    let info = match hover {
        Some(i) => {
            p.rect_stroke(cell(i).shrink(1.0), 0.0, egui::Stroke::new(1.5_f32, Color32::WHITE), egui::StrokeKind::Inside);
            let v = val(i);
            let mut txt = tf!("DMX-Kanal {}  =  {v}  ({:.0} %)", "DMX channel {}  =  {v}  ({:.0} %)", i + 1, v as f32 / 2.55);
            if memory && s.seen[i] && v == 0 {
                txt.push_str(t("  · war schon an", "  · was on before"));
            }
            txt
        }
        None => t("Maus über ein Feld: Kanal und Wert", "Hover a cell: channel and value").into(),
    };
    p.text(
        egui::pos2(gx, rect.min.y + top / 2.0 - 1.0),
        egui::Align2::LEFT_CENTER,
        info,
        egui::FontId::proportional(13.0),
        if hover.is_some() { YELLOW } else { Color32::from_gray(150) },
    );
}

/// A picture that repeats (lacquer grain, brushed metal, wear): decoded once, kept, drawn tiled.
/// Baked pictures instead of hundreds of little strokes every frame – looks used, costs nothing.
fn tile_texture(ctx: &egui::Context, name: &'static str, bytes: &'static [u8]) -> egui::TextureHandle {
    let id = egui::Id::new(name);
    if let Some(tex) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)) {
        return tex;
    }
    let img = decode_png(bytes).unwrap_or_else(|| egui::ColorImage::new([1, 1], Color32::TRANSPARENT));
    let opts = egui::TextureOptions { wrap_mode: egui::TextureWrapMode::Repeat, ..egui::TextureOptions::LINEAR };
    let tex = ctx.load_texture(name, img, opts);
    ctx.data_mut(|d| d.insert_temp(id, tex.clone()));
    tex
}

/// Surface pictures of the Tinotronix
#[derive(Clone, Copy)]
enum Surface {
    /// fine grain of stove-enamelled lacquer
    Grain,
    /// brushed aluminium, streaks running sideways
    Brushed,
    /// scratches and specks of years on the road
    Wear,
}

/// Lay a surface picture over a rounded rectangle (one texel per screen pixel, tiled).
/// `seed` shifts the pattern so two buttons never look copied; `strength` 0..1 fades it.
fn surface(p: &egui::Painter, r: egui::Rect, rad: f32, kind: Surface, seed: u32, strength: f32) {
    let ctx = p.ctx();
    let tex = match kind {
        Surface::Grain => tile_texture(ctx, "tx_grain", include_bytes!("../assets/tx_grain.png")),
        Surface::Brushed => tile_texture(ctx, "tx_brushed", include_bytes!("../assets/tx_brushed.png")),
        Surface::Wear => tile_texture(ctx, "tx_wear", include_bytes!("../assets/tx_wear.png")),
    };
    let tile = tex.size_vec2() / ctx.pixels_per_point();
    let off = egui::vec2((seed % 997) as f32 / 997.0, (seed / 997 % 991) as f32 / 991.0);
    let uv = |q: egui::Pos2| egui::pos2((q.x - r.left()) / tile.x + off.x, (q.y - r.top()) / tile.y + off.y);
    let tint = Color32::from_white_alpha((strength.clamp(0.0, 1.0) * 255.0) as u8);
    let mut m = egui::Mesh::with_texture(tex.id());
    let c = r.center();
    m.vertices.push(egui::epaint::Vertex { pos: c, uv: uv(c), color: tint });
    let pts = rounded_poly(r, rad);
    for q in &pts {
        m.vertices.push(egui::epaint::Vertex { pos: *q, uv: uv(*q), color: tint });
    }
    let n = pts.len() as u32;
    for i in 0..n {
        m.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    p.add(egui::Shape::mesh(m));
}


/// Black knurled knob as on the scope, white index line; `cap` = red centre cap (big knobs)
/// Knurled ring between two radii, ribs lit from the top left; turns with `angle`
fn knurl(p: &egui::Painter, c: egui::Pos2, r_in: f32, r_out: f32, base: Color32, light: [u8; 3], angle: f32) {
    p.circle_filled(c, r_out, base);
    let ridges = (r_out * 2.4) as usize;
    for n in 0..ridges {
        let ra = n as f32 / ridges as f32 * std::f32::consts::TAU + angle;
        let d = egui::vec2(ra.cos(), ra.sin());
        let lit = (0.5 - 0.5 * (ra + 2.2).cos()).clamp(0.0, 1.0);
        p.line_segment(
            [c + d * r_in, c + d * (r_out - 0.6)],
            egui::Stroke::new(1.2_f32, Color32::from_rgba_unmultiplied(light[0], light[1], light[2], (30.0 + 110.0 * lit) as u8)),
        );
        let sa = ra + 0.5 / ridges as f32 * std::f32::consts::TAU;
        let sd = egui::vec2(sa.cos(), sa.sin());
        p.line_segment(
            [c + sd * (r_in + 0.3), c + sd * (r_out - 0.8)],
            egui::Stroke::new(0.9_f32, Color32::from_rgba_unmultiplied(16, 16, 12, (50.0 + 70.0 * (1.0 - lit)) as u8)),
        );
    }
    p.circle_stroke(c, r_out - 0.4, egui::Stroke::new(0.8_f32, Color32::from_rgba_unmultiplied(0, 0, 0, 110)));
}

/// Knobs after the 475:
/// kind 0 – INTENSITY / FOCUS / SCALE ILLUM: dark olive-grey knurled skirt, plain black centre,
///          a short white mark where black meets olive
/// kind 1 – SOURCE / CHANNEL: grey knurled skirt with a short mark, a thin black spacer ring,
///          a red knurled knob on top with a short white bar
/// kind 2 – POSITION: olive-grey knurled skirt, knurled tan cap with a white line
fn scope_knob(p: &egui::Painter, c: egui::Pos2, r: f32, angle_deg: f32, kind: u8, seed: u32) {
    let white = Color32::from_rgb(244, 240, 230);
    let a = angle_deg.to_radians();
    let dir = egui::vec2(a.cos(), a.sin());
    shadow_disc(p, c + egui::vec2(0.8, 2.4), r, 4.0, 90);
    match kind {
        0 => {
            knurl(p, c, r * 0.66, r, Color32::from_rgb(78, 80, 64), [168, 170, 146], a);
            let cr = r * 0.64;
            shaded_disc(p, c, cr, Color32::from_gray(40), Color32::from_gray(10));
            p.circle_stroke(c, cr, egui::Stroke::new(0.8_f32, Color32::from_gray(4)));
            p.line_segment([c + dir * (cr - 2.5), c + dir * (cr + 2.5)], egui::Stroke::new(1.5_f32, white));
        }
        1 => {
            knurl(p, c, r * 0.78, r, Color32::from_rgb(126, 126, 122), [226, 226, 220], a);
            p.line_segment([c + dir * (r * 0.8), c + dir * (r - 1.2)], egui::Stroke::new(1.6_f32, white));
            // black spacer ring, then the red knob
            p.circle_filled(c, r * 0.76, Color32::from_gray(14));
            p.circle_stroke(c, r * 0.76, egui::Stroke::new(0.8_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 30)));
            let cr = r * 0.48;
            p.circle_filled(c + egui::vec2(0.4, 1.2), cr + 0.6, Color32::from_rgba_unmultiplied(0, 0, 0, 120));
            knurl(p, c, cr * 0.82, cr, Color32::from_rgb(168, 34, 26), [255, 150, 136], a);
            shaded_disc(p, c, cr * 0.82, Color32::from_rgb(222, 68, 56), Color32::from_rgb(130, 20, 14));
            p.line_segment([c + dir * (cr * 0.35), c + dir * (cr * 0.78)], egui::Stroke::new(1.6_f32, white));
        }
        _ => {
            knurl(p, c, r * 0.74, r, Color32::from_rgb(78, 80, 64), [168, 170, 146], a);
            let cr = r * 0.72;
            p.circle_filled(c + egui::vec2(0.4, 1.0), cr + 0.6, Color32::from_rgba_unmultiplied(0, 0, 0, 110));
            knurl(p, c, cr * 0.74, cr, Color32::from_rgb(170, 146, 98), [236, 220, 180], a);
            shaded_disc(p, c, cr * 0.74, Color32::from_rgb(212, 190, 140), Color32::from_rgb(160, 136, 90));
            p.line_segment([c + dir * (cr * 0.2), c + dir * (cr - 1.0)], egui::Stroke::new(1.5_f32, white));
        }
    }
    let _ = seed;
}

/// CH/DIV dial after the 475's TIME/DIV: values and a black scale ring (with breaks between the
/// marks) are printed on the panel and lie under a clear plastic skirt that turns over them; two
/// black lines on the skirt frame the chosen value, which is lit from behind. In the middle the
/// knob: grey knurled, a black disc with white ring lettering, a red knurled trim (blank).
fn timediv_dial(p: &egui::Painter, c: egui::Pos2, r: f32, step: usize, lit: f32, ink: Color32) {
    const LABELS: [&str; 6] = ["64", "32", "16", "8", "4", "2"];
    let ang = |i: f32| (-160.0 + i * 28.0_f32).to_radians(); // the scale runs over the top
    let dir = |a: f32| egui::vec2(a.cos(), a.sin());
    let kr = r * 0.54; // grey knurled knob
    let num_r = r - 9.0;
    let line_r = kr + 4.0; // the printed scale line runs between the knob and the values
    // under the skirt: one continuous black line, a mark from it towards every value,
    // bent end stops at both ends (like the bracket lines on the 475)
    let (s0, s1) = (ang(-0.45), ang(5.45));
    let arc: Vec<egui::Pos2> = (0..=40).map(|k| c + dir(s0 + (s1 - s0) * k as f32 / 40.0) * line_r).collect();
    p.add(egui::Shape::line(arc, egui::Stroke::new(1.5_f32, ink)));
    for i in 0..LABELS.len() {
        let d = dir(ang(i as f32));
        p.line_segment([c + d * line_r, c + d * (line_r + 3.0)], egui::Stroke::new(1.0_f32, ink));
    }
    for e in [s0, s1] {
        p.line_segment([c + dir(e) * line_r, c + dir(e) * (r - 2.0)], egui::Stroke::new(1.3_f32, ink));
    }
    // the chosen value is lit from behind (a small liberty: the real one is not lit)
    let sel = c + dir(ang(step as f32)) * num_r;
    if lit > 0.02 {
        glow_disc(p, sel, 9.0, Color32::from_rgba_unmultiplied(255, 214, 150, (170.0 * lit) as u8));
    }
    for (i, l) in LABELS.iter().enumerate() {
        p.text(c + dir(ang(i as f32)) * num_r, egui::Align2::CENTER_CENTER, *l, egui::FontId::monospace(8.5), ink);
    }
    // clear skirt over all of it: a faint shadow, a darker edge where the plastic is thick,
    // an inner bevel and a bright highlight along the top left
    shadow_disc(p, c + egui::vec2(0.5, 1.4), r, 2.5, 30);
    p.circle_filled(c, r, Color32::from_rgba_unmultiplied(240, 244, 236, 16));
    p.circle_stroke(c, r - 0.5, egui::Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(40, 44, 40, 110)));
    p.circle_stroke(c, r - 1.8, egui::Stroke::new(0.7_f32, Color32::from_rgba_unmultiplied(40, 44, 40, 35)));
    let hl: Vec<egui::Pos2> = (0..=16).map(|k| c + dir((-165.0 + 90.0 * k as f32 / 16.0_f32).to_radians()) * (r - 1.2)).collect();
    p.add(egui::Shape::line(hl, egui::Stroke::new(1.3_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 130))));
    // the window: two black lines on the skirt either side of the value
    let a0 = ang(step as f32);
    for s in [-1.0_f32, 1.0] {
        let a = a0 + s * 10.0_f32.to_radians();
        p.line_segment([c + dir(a) * (kr + 1.5), c + dir(a) * (r - 1.0)], egui::Stroke::new(1.3_f32, ink));
    }
    // the knob, turning with the skirt
    shadow_disc(p, c + egui::vec2(0.8, 2.0), kr, 3.0, 90);
    knurl(p, c, kr * 0.84, kr, Color32::from_rgb(126, 126, 122), [226, 226, 220], a0);
    let br = kr * 0.84; // black disc – the knurled band around it stays narrow
    p.circle_filled(c, br, Color32::from_gray(16));
    shaded_disc(p, c, br - 0.8, Color32::from_gray(40), Color32::from_gray(14));
    // white ring lettering on the black disc: "CH/DIV" over the top, "ZOOM" below
    let ring = br - 4.2;
    let letters = |txt: &str, centre_deg: f32, below: bool| {
        let font = egui::FontId::monospace(5.2);
        let step_deg = 15.0;
        let nch = txt.chars().count() as f32;
        for (k, ch) in txt.chars().enumerate() {
            let off = (k as f32 - (nch - 1.0) / 2.0) * step_deg * if below { -1.0 } else { 1.0 };
            let a = (centre_deg + off).to_radians() + a0 + std::f32::consts::FRAC_PI_2;
            let g = p.layout_no_wrap(ch.to_string(), font.clone(), Color32::from_rgb(232, 230, 222));
            let rot = a + if below { -std::f32::consts::FRAC_PI_2 } else { std::f32::consts::FRAC_PI_2 };
            let half = g.size() / 2.0;
            let (sn, cs) = rot.sin_cos();
            let rh = egui::vec2(half.x * cs - half.y * sn, half.x * sn + half.y * cs);
            let pos = c + dir(a) * ring - rh;
            p.add(egui::epaint::TextShape::new(pos, g, Color32::from_rgb(232, 230, 222)).with_angle(rot));
        }
    };
    letters("CH/DIV", -90.0, false);
    letters("ZOOM", 90.0, true);
    // red knurled trim (VAR), blank, a short white bar
    let tr = br * 0.48;
    p.circle_filled(c + egui::vec2(0.4, 1.0), tr + 0.8, Color32::from_rgba_unmultiplied(0, 0, 0, 110));
    // it turns with the knob: the white bar points at the chosen value
    knurl(p, c, tr * 0.78, tr, Color32::from_rgb(168, 34, 26), [255, 150, 136], a0);
    shaded_disc(p, c, tr * 0.78, Color32::from_rgb(222, 68, 56), Color32::from_rgb(130, 20, 14));
    let up = dir(a0);
    p.line_segment([c + up * (tr * 0.3), c + up * (tr * 0.72)], egui::Stroke::new(1.4_f32, Color32::from_rgb(245, 236, 226)));
}

/// Pistachio anodised plate (shiny, brushed) that carries bakelite buttons
fn pistachio_plate(p: &egui::Painter, r: egui::Rect) {
    for (g, a) in [(2.0, 18u8), (1.0, 34)] {
        p.rect_filled(r.translate(egui::vec2(0.0, 1.2)).expand(g), 3.0 + g, Color32::from_rgba_unmultiplied(0, 0, 0, a));
    }
    grad_rounded(p, r, 3.0, Color32::from_rgb(196, 214, 176), Color32::from_rgb(140, 162, 124));
    surface(p, r, 3.0, Surface::Brushed, 0x7F4A_7C15, 0.7);
    // anodised sheen: a soft lighter band over the upper half, a hint of metal
    let band = egui::Rect::from_min_max(r.min + egui::vec2(2.0, 2.0), egui::pos2(r.right() - 2.0, r.center().y));
    grad_rounded(p, band, 2.0, Color32::from_rgba_premultiplied(34, 36, 30, 34), Color32::TRANSPARENT);
    p.rect_stroke(r, 3.0, egui::Stroke::new(0.8_f32, Color32::from_rgba_unmultiplied(0, 0, 0, 90)), egui::StrokeKind::Inside);
}

/// Yellowed bakelite push button; `down` = pressed / latched
fn bakelite_button(p: &egui::Painter, r: egui::Rect, label: &str, down: bool, seed: u32) {
    let r = if down { r.translate(egui::vec2(0.0, 1.2)) } else { r };
    if !down {
        p.rect_filled(r.translate(egui::vec2(0.0, 1.8)), 2.5, Color32::from_rgba_unmultiplied(0, 0, 0, 70));
    }
    let (top, bot) = if down {
        (Color32::from_rgb(206, 192, 142), Color32::from_rgb(222, 210, 164))
    } else {
        (Color32::from_rgb(240, 230, 186), Color32::from_rgb(208, 194, 144))
    };
    grad_rounded(p, r, 2.5, top, bot);
    p.rect_stroke(r, 2.5, egui::Stroke::new(0.8_f32, Color32::from_rgba_unmultiplied(70, 56, 24, 110)), egui::StrokeKind::Inside);
    if !down {
        p.line_segment(
            [r.left_top() + egui::vec2(3.0, 1.0), r.right_top() + egui::vec2(-3.0, 1.0)],
            egui::Stroke::new(0.8_f32, Color32::from_rgba_unmultiplied(255, 255, 240, 110)),
        );
    }
    surface(p, r, 2.5, Surface::Grain, seed, 1.0);
    surface(p, r, 2.5, Surface::Wear, seed ^ 0x5555, 0.8);
    p.text(r.center(), egui::Align2::CENTER_CENTER, label, egui::FontId::monospace(8.5), Color32::from_rgb(52, 46, 34));
}

/// Height of the maker's emblem on the scope's front panel, in points.
const EMBLEM_H: f32 = 50.0;

/// The Tinotronix emblem as a texture, `height` points tall.
///
/// The PNG is decoded and scaled once and then kept; it is only made again when the
/// interface scale changes, so it stays sharp without being drawn anew every frame.
fn emblem_texture(ctx: &egui::Context, height: f32) -> egui::TextureHandle {
    png_texture(ctx, "tinotronix_emblem", include_bytes!("../assets/tinotronix.png"), height)
}

/// A bundled PNG as a texture, `height` points tall (scaled once per UI scale, then kept)
fn png_texture(ctx: &egui::Context, name: &'static str, bytes: &'static [u8], height: f32) -> egui::TextureHandle {
    let px = (height * ctx.pixels_per_point()).round().max(1.0) as usize;
    let id = egui::Id::new(name);
    if let Some((h, tex)) = ctx.data(|d| d.get_temp::<(usize, egui::TextureHandle)>(id)) {
        if h == px {
            return tex;
        }
    }
    let img = decode_png(bytes)
        .map(|full| shrink(&full, px))
        // a broken file must never take the plugin down: show nothing instead
        .unwrap_or_else(|| egui::ColorImage::new([1, 1], Color32::TRANSPARENT));
    let tex = ctx.load_texture(name, img, egui::TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(id, (px, tex.clone())));
    tex
}

/// Any PNG (palette, grey, 16 bit, with or without alpha) as an egui image.
pub(crate) fn decode_png(bytes: &[u8]) -> Option<egui::ColorImage> {
    let mut dec = png::Decoder::new(bytes);
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).ok()?;
    let data = &buf[..info.buffer_size()];
    let ch = info.color_type.samples();
    let pixels = data
        .chunks_exact(ch)
        .map(|c| match ch {
            1 => Color32::from_gray(c[0]),
            2 => Color32::from_rgba_unmultiplied(c[0], c[0], c[0], c[1]),
            3 => Color32::from_rgb(c[0], c[1], c[2]),
            _ => Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3]),
        })
        .collect::<Vec<_>>();
    let size = [info.width as usize, info.height as usize];
    (pixels.len() == size[0] * size[1]).then_some(egui::ColorImage { size, pixels })
}

/// Scales an image down to `height` pixels by averaging, so thin lines do not break up.
/// Images that are already smaller stay as they are.
fn shrink(src: &egui::ColorImage, height: usize) -> egui::ColorImage {
    let [sw, sh] = src.size;
    if sh <= height || sw == 0 {
        return src.clone();
    }
    let k = sh as f32 / height as f32;
    let width = ((sw as f32 / k).round() as usize).max(1);
    let kx = sw as f32 / width as f32;
    let mut out = egui::ColorImage::new([width, height], Color32::TRANSPARENT);
    for y in 0..height {
        let (y0, y1) = (y as f32 * k, (y + 1) as f32 * k);
        for x in 0..width {
            let (x0, x1) = (x as f32 * kx, (x + 1) as f32 * kx);
            let (mut sum, mut area) = ([0.0f32; 4], 0.0f32);
            for sy in y0 as usize..(y1.ceil() as usize).min(sh) {
                let wy = y1.min(sy as f32 + 1.0) - y0.max(sy as f32);
                for sx in x0 as usize..(x1.ceil() as usize).min(sw) {
                    let w = wy * (x1.min(sx as f32 + 1.0) - x0.max(sx as f32));
                    // premultiplied values: transparent pixels do not bleed into the edge
                    for (s, v) in sum.iter_mut().zip(src.pixels[sy * sw + sx].to_array()) {
                        *s += v as f32 * w;
                    }
                    area += w;
                }
            }
            let [r, g, b, a] = sum.map(|s| (s / area.max(1e-6)).round() as u8);
            out.pixels[y * width + x] = Color32::from_rgba_premultiplied(r, g, b, a);
        }
    }
    out
}

#[cfg(test)]
mod emblem_tests {
    use super::*;

    #[test]
    fn emblem_file_is_readable_and_keeps_its_shape() {
        let full = decode_png(include_bytes!("../assets/tinotronix.png")).expect("assets/tinotronix.png");
        assert!(full.size[1] >= 200, "export the emblem at least 200 px tall");
        let small = shrink(&full, 50);
        assert_eq!(small.size[1], 50);
        let (a, b) = (full.size[0] as f32 / full.size[1] as f32, small.size[0] as f32 / 50.0);
        assert!((a - b).abs() < 0.03);
    }

    #[test]
    fn broken_emblem_file_is_no_panic() {
        assert!(decode_png(b"not a png").is_none());
        assert!(decode_png(&include_bytes!("../assets/tinotronix.png")[..400]).is_none());
    }

    #[test]
    fn shrink_averages_colours() {
        let mut img = egui::ColorImage::new([4, 4], Color32::BLACK);
        for i in 0..8 {
            img.pixels[i] = Color32::WHITE;
        }
        let s = shrink(&img, 2);
        assert_eq!(s.pixels[0], Color32::WHITE);
        assert_eq!(s.pixels[3], Color32::BLACK);
        assert_eq!(shrink(&img, 1).pixels[0], Color32::from_gray(128));
    }
}

/// The phosphor view: an instrument front with a CRT, knobs, a button strip and a channel knob
fn monitor_scope(
    ui: &mut egui::Ui,
    s: &crate::monitor::Source,
    glow: &[f32],
    st: &mut UiState,
    keys: &[(std::net::Ipv4Addr, u16)],
    linked: bool,
    src_label: &str,
) {
    let n = config::DMX_SIZE;
    let cols = 32usize;
    let rows = n / cols;
    let label_w = 32.0;
    let alu = 10.0; // the aluminium frame around the front panel
    let side = alu + 22.0 + 26.0; // frame + panel margin + bezel
    let top_m = alu + 56.0 + 26.0;
    let foot = 148.0;
    let avail = ui.available_width();
    let cw = ((avail - 2.0 * side - label_w - 12.0) / cols as f32).clamp(16.0, 24.0);
    let ch = 16.0;
    let inner = egui::vec2(label_w + cw * cols as f32 + 6.0, ch * rows as f32 + 8.0);
    let total = egui::vec2(inner.x + 2.0 * side, top_m + inner.y + 26.0 + foot);
    let (outer, _) = ui.allocate_exact_size(total, egui::Sense::hover());
    let rect = egui::Rect::from_min_size(outer.min + egui::vec2(side, top_m), inner);
    let screen = rect.expand(6.0);
    let bezel = screen.expand(20.0);
    let gx = rect.min.x + label_w;
    let gy = rect.min.y + 4.0;
    let grid = egui::Rect::from_min_size(egui::pos2(gx, gy), egui::vec2(cw * cols as f32, ch * rows as f32));
    let cell = |i: usize| {
        egui::Rect::from_min_size(egui::pos2(gx + (i % cols) as f32 * cw, gy + (i / cols) as f32 * ch), egui::vec2(cw, ch))
    };
    let val = |i: usize| if i < s.len { s.data[i] } else { 0 };

    // ---- controls (interaction first, painted below) ----
    let id = ui.id().with("scope");
    let cy = bezel.bottom() + 24.0 + 30.0;
    let mut intensity = st.prefs.phosphor_intensity;
    let mut focus = st.prefs.phosphor_focus;
    let mut illum = st.prefs.phosphor_illum;
    let small_r = 12.0;
    let knobs = [
        (egui::pos2(bezel.left() + 36.0, cy), "INTENSITY", 1usize),
        (egui::pos2(bezel.left() + 112.0, cy), "FOCUS", 0usize),
        (egui::pos2(bezel.left() + 188.0, cy), "SCALE ILLUM", 2usize),
    ];
    // mouse wheel over a knob: one notch = one step; swallow it so the page does not scroll
    let wheel = |ui: &egui::Ui, r: &egui::Response| -> i32 {
        if !r.hovered() {
            return 0;
        }
        let dy = ui.input(|i| i.raw_scroll_delta.y + i.raw_scroll_delta.x);
        if dy == 0.0 {
            return 0;
        }
        ui.ctx().input_mut(|i| {
            i.raw_scroll_delta = egui::Vec2::ZERO;
            i.smooth_scroll_delta = egui::Vec2::ZERO;
        });
        if dy > 0.0 {
            1
        } else {
            -1
        }
    };
    for (c, _, which) in knobs {
        let r = egui::Rect::from_center_size(c, egui::vec2(2.0 * small_r + 14.0, 2.0 * small_r + 14.0));
        let kr = ui.interact(r, id.with(("knob", which)), egui::Sense::click_and_drag());
        let kr = match which {
            1 => helped(kr, "INTENSITY: Helligkeit des Strahls. Weit aufgedreht überstrahlt alles weiß. Doppelklick = Standard.", "INTENSITY: beam brightness. Turned up high, everything blooms white. Double-click = default."),
            0 => helped(kr, "FOCUS: Schärfe des Strahls, in der Mitte am schärfsten. Doppelklick = Standard.", "FOCUS: beam sharpness, sharpest in the middle. Double-click = default."),
            _ => helped(kr, "SCALE ILLUM: Beleuchtung des Rasters (wie eine Glühbirne hinter der Scheibe). Doppelklick = Standard.", "SCALE ILLUM: lights the graticule (like a bulb behind the glass). Double-click = default."),
        };
        let notch = wheel(ui, &kr);
        st.wheel_lock |= kr.hovered();
        let (v, lo, hi, def) = match which {
            0 => (&mut focus, 0.0, 1.0, 0.5),
            1 => (&mut intensity, 0.0, 3.0, 1.0),
            _ => (&mut illum, 0.0, 1.0, 0.5),
        };
        if kr.dragged() {
            let d = -kr.drag_delta().y + kr.drag_delta().x;
            *v = (*v + d * (hi - lo) / 180.0).clamp(lo, hi);
        }
        if notch != 0 {
            *v = (*v + notch as f32 * (hi - lo) / 40.0).clamp(lo, hi);
            st.prefs_dirty = true;
        }
        if kr.double_clicked() {
            *v = def;
        }
        if kr.drag_stopped() || kr.double_clicked() {
            st.prefs_dirty = true;
        }
    }
    st.prefs.phosphor_intensity = intensity;
    st.prefs.phosphor_focus = focus;
    st.prefs.phosphor_illum = illum;

    // pistachio button strip with MEMORY (latching) and CLEAR – in the top bar, left of DISPLAY
    let plate_y0 = outer.top() + alu + (top_m - 26.0 - alu) / 2.0;
    let strip = egui::Rect::from_center_size(egui::pos2(bezel.right() - 251.0 - 72.0 - 72.0, plate_y0), egui::vec2(144.0, 36.0));
    let mem_r = egui::Rect::from_center_size(strip.center() - egui::vec2(34.0, 0.0), egui::vec2(60.0, 22.0));
    let clr_r = egui::Rect::from_center_size(strip.center() + egui::vec2(34.0, 0.0), egui::vec2(60.0, 22.0));
    let mem_resp = helped(
        ui.interact(mem_r, id.with("mem"), egui::Sense::click()),
        "MEMORY: markiert jeden Kanal, der seit CLEAR schon einmal über 0 war – findet Noten auf dem falschen Kanal.",
        "MEMORY: marks every channel that was above 0 since CLEAR – finds notes that land on the wrong channel.",
    );
    if mem_resp.clicked() {
        st.mon_memory_off = !st.mon_memory_off;
    }
    let clr_resp = helped(ui.interact(clr_r, id.with("clr"), egui::Sense::click()), "CLEAR: Memory löschen.", "CLEAR: clear the memory.");
    if clr_resp.clicked() {
        crate::monitor::clear_memory();
    }
    let clr_down = clr_resp.is_pointer_button_down_on();
    let memory = !st.mon_memory_off;

    // SOURCE and CHANNEL knobs side by side, their windows to the right
    let big_r = 24.0;
    let x0 = bezel.right() - 218.0; // left edge of the CH / VALUE windows
    let kc = egui::pos2(x0 - 46.0, cy);
    let ks = egui::pos2(x0 - 140.0, cy + 8.0); // SOURCE section: window above, LINK lamp left
    let src_idx = keys.iter().position(|k| *k == (s.ip, s.universe)).unwrap_or(0);
    let sr = helped(
        ui.interact(
            egui::Rect::from_center_size(ks, egui::vec2(2.0 * big_r + 12.0, 2.0 * big_r + 12.0)),
            id.with("srcknob"),
            egui::Sense::click_and_drag(),
        ),
        "SOURCE: blättert durch die Universen des gewählten Senders. LINK leuchtet, solange Daten kommen.",
        "SOURCE: steps through the selected sender's universes. LINK is lit while data arrives.",
    );
    if sr.dragged() {
        st.mon_src_acc += sr.drag_delta().x - sr.drag_delta().y;
    }
    st.mon_src_acc += wheel(ui, &sr) as f32 * 22.0;
    st.wheel_lock |= sr.hovered();
    let mut new_idx = src_idx as i32;
    while st.mon_src_acc >= 22.0 {
        st.mon_src_acc -= 22.0;
        new_idx += 1;
    }
    while st.mon_src_acc <= -22.0 {
        st.mon_src_acc += 22.0;
        new_idx -= 1;
    }
    if !keys.is_empty() {
        let ni = new_idx.clamp(0, keys.len() as i32 - 1) as usize;
        if ni != src_idx {
            st.mon_sel = Some(keys[ni]);
        }
    }
    let kr = helped(
        ui.interact(
            egui::Rect::from_center_size(kc, egui::vec2(2.0 * big_r + 12.0, 2.0 * big_r + 12.0)),
            id.with("chknob"),
            egui::Sense::click_and_drag(),
        ),
        "CHANNEL: wählt den Kanal für CH / VALUE. Auch per Klick auf eine Zelle; Maus drüber zeigt einen Kanal vorab.",
        "CHANNEL: picks the channel for CH / VALUE. Clicking a cell works too; hovering previews a channel.",
    );
    let ch_before = st.mon_ch;
    if kr.dragged() {
        st.mon_knob_acc += kr.drag_delta().x - kr.drag_delta().y;
    }
    const DETENT: f32 = 9.0;
    st.mon_knob_acc += wheel(ui, &kr) as f32 * DETENT;
    st.wheel_lock |= kr.hovered();
    while st.mon_knob_acc >= DETENT {
        st.mon_knob_acc -= DETENT;
        st.mon_ch = (st.mon_ch + 1).min(n - 1);
    }
    while st.mon_knob_acc <= -DETENT {
        st.mon_knob_acc += DETENT;
        st.mon_ch = st.mon_ch.saturating_sub(1);
    }
    if st.mon_ch != ch_before {
        // turning CHANNEL past the edge of the block takes POSITION along
        st.mon_block = st.mon_ch / (n >> st.mon_zoom);
    }
    // mouse over the screen still works; a click sets the knob there
    let gr = ui.interact(grid, id.with("grid"), egui::Sense::click());
    // the pointer position straight from the input: a widget's hover state drops out while the
    // button is held (the page treats the press as a possible drag), which made the selection
    // jump back to the old channel for a moment
    let ptr = ui.input(|i| i.pointer.hover_pos()).filter(|p| grid.contains(*p) && ui.is_rect_visible(grid));
    let hovered = ptr.and_then(|pos| {
        if st.prefs.scope_display >= 3 {
            let vis = n >> st.mon_zoom;
            let i = ((pos.x - gx) / (cw * cols as f32) * vis as f32).floor();
            return (i >= 0.0).then(|| (st.mon_block * vis + i as usize).min(n - 1));
        }
        let c = ((pos.x - gx) / cw).floor();
        let r = ((pos.y - gy) / ch).floor();
        (c >= 0.0 && (c as usize) < cols && r >= 0.0).then(|| r as usize * cols + c as usize).filter(|i| *i < n)
    });
    // select on press, not on release – the knob and the windows follow at once
    if gr.clicked() || (ptr.is_some() && ui.input(|i| i.pointer.primary_pressed())) {
        if let Some(i) = hovered {
            st.mon_ch = i;
        }
    }
    let shown = hovered.unwrap_or(st.mon_ch);

    // POWER: pull knob (out = on), lamp above it; switching fades like a real tube
    let pw_c = egui::pos2(bezel.right() - 26.0, cy + 10.0);
    let lamp = egui::pos2(pw_c.x, cy - 22.0);
    let pr = helped(
        ui.interact(egui::Rect::from_center_size(pw_c, egui::vec2(30.0, 30.0)), id.with("power"), egui::Sense::click()),
        "POWER: Schirm an/aus.",
        "POWER: screen on/off.",
    );
    if pr.clicked() {
        st.prefs.phosphor_power = !st.prefs.phosphor_power;
        st.prefs_dirty = true;
    }
    let power_on = st.prefs.phosphor_power;
    let dtp = ui.input(|i| i.stable_dt).clamp(0.0, 0.1);
    let target = if power_on { 1.0 } else { 0.0 };
    st.mon_power_lvl += (target - st.mon_power_lvl) * (1.0 - (-dtp / if power_on { 0.6 } else { 0.18 }).exp());
    let pwr = st.mon_power_lvl.clamp(0.0, 1.0);
    // DISPLAY: four interlocking bakelite buttons on their own pistachio plate, top right –
    // values as DEC / % / HEX, or TRACE: all 512 channels drawn as one beam curve
    let (fbw, fgap) = (54.0, 5.0);
    let fplate = egui::Rect::from_min_size(
        egui::pos2(bezel.right() - (4.0 * fbw + 3.0 * fgap + 20.0), plate_y0 - 18.0),
        egui::vec2(4.0 * fbw + 3.0 * fgap + 20.0, 36.0),
    );
    let fbtn = |i: usize| {
        egui::Rect::from_min_size(
            egui::pos2(fplate.left() + 10.0 + i as f32 * (fbw + fgap), plate_y0 - 11.0),
            egui::vec2(fbw, 22.0),
        )
    };
    for i in 0..4 {
        let dr = helped(
            ui.interact(fbtn(i), id.with(("display", i)), egui::Sense::click()),
            "DISPLAY: Werte als DEC (0–255), % oder HEX – oder TRACE: alle Kanäle als eine Kurve.",
            "DISPLAY: values as DEC (0–255), % or HEX – or TRACE: all channels as one curve.",
        );
        if dr.clicked() && st.prefs.scope_display != i as u8 {
            st.prefs.scope_display = i as u8;
            st.prefs_dirty = true;
        }
    }
    // CH/DIV (big knob with a clear dial skirt, like the 475's TIME/DIV) zooms the TRACE;
    // POSITION picks which block of channels is on screen. Only TRACE uses them.
    const ZOOMS: usize = 6; // 512, 256, 128, 64, 32, 16 channels across the screen
    let td_c = egui::pos2(bezel.left() + 274.0, bezel.bottom() + 72.0);
    let td_r = 46.0;
    let pos_c = egui::pos2(bezel.left() + 376.0, cy + 8.0);
    let tdr = helped(
        ui.interact(egui::Rect::from_center_size(td_c, egui::vec2(2.0 * td_r + 20.0, 2.0 * td_r + 20.0)), id.with("timediv"), egui::Sense::click_and_drag()),
        "CH / DIV (nur TRACE): Zoom – wie viele Kanäle pro Hauptteilung, von 64 (alle 512) bis 2 (16 Kanäle). Doppelklick = alle.",
        "CH / DIV (TRACE only): zoom – channels per major division, from 64 (all 512) to 2 (16 channels). Double-click = all.",
    );
    if tdr.dragged() {
        st.mon_zoom_acc += tdr.drag_delta().x - tdr.drag_delta().y;
    }
    st.mon_zoom_acc += wheel(ui, &tdr) as f32 * 26.0;
    st.wheel_lock |= tdr.hovered();
    let old_zoom = st.mon_zoom;
    while st.mon_zoom_acc >= 26.0 {
        st.mon_zoom_acc -= 26.0;
        st.mon_zoom = (st.mon_zoom + 1).min(ZOOMS - 1);
    }
    while st.mon_zoom_acc <= -26.0 {
        st.mon_zoom_acc += 26.0;
        st.mon_zoom = st.mon_zoom.saturating_sub(1);
    }
    if tdr.double_clicked() {
        st.mon_zoom = 0;
    }
    let vis = n >> st.mon_zoom; // channels on screen
    let blocks = n / vis;
    if st.mon_zoom != old_zoom {
        // zooming keeps the selected channel on screen
        st.mon_block = st.mon_ch / vis;
    }
    let pr_ = helped(
        ui.interact(egui::Rect::from_center_size(pos_c, egui::vec2(40.0, 40.0)), id.with("position"), egui::Sense::click_and_drag()),
        "POSITION (nur TRACE): welcher Kanalblock zu sehen ist. Nimmt den Kanal mit.",
        "POSITION (TRACE only): which block of channels is shown. Takes the channel along.",
    );
    if pr_.dragged() {
        st.mon_pos_acc += pr_.drag_delta().x - pr_.drag_delta().y;
    }
    let block_before = st.mon_block;
    st.mon_pos_acc += wheel(ui, &pr_) as f32 * 16.0;
    st.wheel_lock |= pr_.hovered();
    while st.mon_pos_acc >= 16.0 {
        st.mon_pos_acc -= 16.0;
        st.mon_block += 1;
    }
    while st.mon_pos_acc <= -16.0 {
        st.mon_pos_acc += 16.0;
        st.mon_block = st.mon_block.saturating_sub(1);
    }
    st.mon_block = st.mon_block.min(blocks - 1);
    if st.mon_block != block_before {
        // turning POSITION takes the channel along to the start of the new block
        st.mon_ch = st.mon_block * vis;
    }
    let first = st.mon_block * vis; // first channel on screen (0-based)
    // TRACE afterglow: when a level changes, the old line stays where it was and fades out
    // (phosphor decay) – it does not slide down to the new level
    let ghosts: Vec<(u8, f32)> = {
        let key = (u32::from(s.ip), s.universe);
        let fade = (-ui.input(|i| i.stable_dt).min(0.1) / 0.2).exp();
        if st.mon_trace_prev.len() != n || st.mon_trace_key != key {
            st.mon_trace_prev = (0..n).map(val).collect();
            st.mon_trace_ghost = vec![(0, 0.0); n];
            st.mon_trace_key = key;
        }
        for i in 0..n {
            let v = val(i);
            let g = &mut st.mon_trace_ghost[i];
            g.1 *= fade;
            if v != st.mon_trace_prev[i] {
                *g = (st.mon_trace_prev[i], 1.0);
                st.mon_trace_prev[i] = v;
            }
        }
        st.mon_trace_ghost.clone()
    };
    let mode = st.prefs.scope_display.min(3) as usize;
    let trace = mode == 3;
    let fmt = move |v: u8| match mode {
        1 => ((v as u32 * 100 + 127) / 255).to_string(),
        2 => format!("{v:02X}"),
        _ => v.to_string(),
    };
    let (knob_int, knob_illum) = (intensity, illum);
    let intensity = intensity * pwr;
    let illum = illum * pwr;

    let p = ui.painter_at(outer);

    // ---- colours ----
    // focus has its sweet spot in the middle; either way off makes it soft
    let blur = ((focus - 0.5).abs() * 2.0).clamp(0.0, 1.0) * 2.0; // 0 … 2
    // beam: dim blue-green → cyan → (overdriven) white
    let beam = |b: f32| {
        let b = b.max(0.0);
        let lo = [8.0, 30.0, 40.0];
        let mid = [92.0, 214.0, 238.0];
        let hi = [246.0, 255.0, 255.0];
        let (a, z, k) = if b <= 1.0 { (lo, mid, b) } else { (mid, hi, ((b - 1.0) / 1.2).min(1.0)) };
        Color32::from_rgb(
            (a[0] + (z[0] - a[0]) * k) as u8,
            (a[1] + (z[1] - a[1]) * k) as u8,
            (a[2] + (z[2] - a[2]) * k) as u8,
        )
    };
    let warm = |k: f32, dark: [f32; 3]| {
        let k = k.clamp(0.0, 1.0);
        let w = [255.0, 206.0, 140.0];
        Color32::from_rgb(
            (dark[0] + (w[0] - dark[0]) * k) as u8,
            (dark[1] + (w[1] - dark[1]) * k) as u8,
            (dark[2] + (w[2] - dark[2]) * k) as u8,
        )
    };
    let ink = Color32::from_rgb(44, 42, 38);

    // ---- front panel ----
    // sturdy aluminium frame: lit from above, dark at the bottom, bevelled inner edge
    let frame = outer.shrink(0.5);
    grad_rounded(&p, frame, 8.0, Color32::from_rgb(222, 222, 218), Color32::from_rgb(132, 132, 128));
    surface(&p, frame, 8.0, Surface::Brushed, 0x2545_F491, 1.0);
    p.rect_stroke(frame, 8.0, egui::Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(0, 0, 0, 110)), egui::StrokeKind::Inside);
    let panel = outer.shrink(alu);
    p.rect_filled(panel.expand(1.5), 4.5, Color32::from_rgba_unmultiplied(0, 0, 0, 90));
    grad_rounded(&p, panel, 3.0, Color32::from_rgb(199, 194, 182), Color32::from_rgb(166, 161, 148));
    p.line_segment(
        [panel.left_bottom() + egui::vec2(3.0, 0.5), panel.right_bottom() + egui::vec2(-3.0, 0.5)],
        egui::Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 70)),
    );
    surface(&p, panel, 3.0, Surface::Grain, 0x1D2F_A531, 1.0);
    surface(&p, panel, 3.0, Surface::Wear, 0x9E37_79B9, 1.0);
    // nameplate + incandescent pilot lamp, top right
    let plate_y = panel.top() + (bezel.top() - panel.top()) / 2.0;
    // maker's emblem, top left: a picture file, see assets/tinotronix.png. Any size and shape works, it is fitted into the plate.
    {
        let mono = |sz: f32| egui::FontId::monospace(sz);
        let emblem = emblem_texture(ui.ctx(), EMBLEM_H);
        let size = emblem.size_vec2() / ui.ctx().pixels_per_point();
        let er = egui::Rect::from_min_size(egui::pos2(bezel.left() + 4.0, plate_y - size.y / 2.0), size);
        p.image(
            emblem.id(),
            er,
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            Color32::WHITE,
        );
        // model lines, like “475A / OSCILLOSCOPE”
        let mx = er.right() + 14.0;
        for dx in [0.0, 0.5] {
            p.text(egui::pos2(mx + dx, plate_y - 7.0), egui::Align2::LEFT_CENTER, "DMX512", mono(17.0), ink);
            p.text(egui::pos2(mx + dx * 0.6, plate_y + 10.0), egui::Align2::LEFT_CENTER, "ART-NET MONITOR", mono(10.0), ink);
        }
    }

    // ---- bezel and tube ----
    for (g, a) in [(4.0, 14u8), (2.5, 22), (1.2, 30)] {
        p.rect_filled(bezel.translate(egui::vec2(0.0, 1.5)).expand(g), 5.0 + g, Color32::from_rgba_unmultiplied(0, 0, 0, a));
    }
    grad_rounded(&p, bezel, 5.0, Color32::from_rgb(230, 227, 217), Color32::from_rgb(198, 194, 182));
    surface(&p, bezel, 5.0, Surface::Grain, 0x6A09_E667, 0.9);
    surface(&p, bezel, 5.0, Surface::Wear, 0x3C6E_F372, 0.7);
    grad_rounded(&p, screen.expand(7.0), 6.0, Color32::from_rgb(112, 108, 98), Color32::from_rgb(184, 180, 168));
    grad_rounded(&p, screen.expand(3.0), 7.0, Color32::from_rgb(8, 8, 8), Color32::from_rgb(32, 31, 28));
    radial_rounded(&p, screen, 7.0, screen.center(), Color32::from_rgb(12, 42, 50), Color32::from_rgb(3, 12, 15));
    let sp = ui.painter_at(screen);
    // the curved tube is darker towards its edge – only the empty glass, never the trace
    rim_fade(&sp, screen, 7.0, Color32::from_rgba_unmultiplied(0, 0, 0, 120));

    // graticule (lit only by SCALE ILLUM; the phosphor is drawn over it)
    // SCALE ILLUM also lights the faceplate from its edge: a warm glow creeping in, under the trace
    // additive (alpha 0 in premultiplied colour = light is added), a narrow band at the edge only
    if illum > 0.02 {
        let k = illum * 0.32;
        rim_band(
            &sp,
            screen,
            7.0,
            egui::vec2(14.0, 12.0),
            Color32::from_rgba_premultiplied((255.0 * k) as u8, (140.0 * k) as u8, (50.0 * k) as u8, 0),
        );
    }
    // the graticule is lit by a bulb, not evenly: brightest in the middle, falling off to the edges.
    // Only the lit part fades – unlit, the lines stay as dark as before.
    let base = [3.0, 10.0, 13.0];
    let (g_c, g_h) = (grid.center(), grid.size() / 2.0);
    let bulb = |q: egui::Pos2| {
        let d = (q - g_c) / g_h;
        1.0 - 0.45 * (d.x * d.x * 0.85 + d.y * d.y).min(1.0)
    };
    let thin_at = |q: egui::Pos2| warm(illum * 0.42 * bulb(q), base);
    let thick_at = |q: egui::Pos2| warm(illum * 0.7 * bulb(q), base);
    // lines are drawn in short pieces so each piece can take its own brightness
    let seg = |a: egui::Pos2, b: egui::Pos2, w: f32, col: &dyn Fn(egui::Pos2) -> Color32, alpha: f32| {
        let m = egui::pos2((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
        sp.line_segment([a, b], egui::Stroke::new(w, col(m).gamma_multiply(alpha)));
    };
    for c in 0..=cols {
        let x = gx + c as f32 * cw;
        let major = c % 4 == 0;
        for r in 0..rows {
            let (a, b) = (egui::pos2(x, gy + r as f32 * ch), egui::pos2(x, gy + (r + 1) as f32 * ch));
            if illum > 0.05 {
                seg(a, b, 3.5, &thin_at, 0.3);
            }
            if major {
                seg(a, b, 1.0, &thick_at, 1.0);
            } else {
                seg(a, b, 1.0, &thin_at, 1.0);
            }
        }
        // every 4th line carries tick marks (5 per row, the middle one longer), like a scope graticule
        if major && c > 0 && c < cols {
            let mut k = 0;
            let mut ty = gy;
            while ty <= grid.bottom() + 0.1 {
                let half = if k % 5 == 0 { 0.0 } else if k % 5 == 2 { 3.0 } else { 2.0 };
                if half > 0.0 {
                    seg(egui::pos2(x - half, ty), egui::pos2(x + half, ty), 1.0, &thick_at, 1.0);
                }
                ty += ch / 5.0;
                k += 1;
            }
        }
    }
    for r in 0..=rows {
        let y = gy + r as f32 * ch;
        for c in 0..cols {
            seg(egui::pos2(gx + c as f32 * cw, y), egui::pos2(gx + (c + 1) as f32 * cw, y), 1.0, &thin_at, 1.0);
        }
    }

    // ---- phosphor ----
    // everything here is drawn by the beam: it fades to nothing with INTENSITY 0 or POWER off.
    // The knob is not linear: gentle at the bottom, quickly into wash-out at the top.
    let eff = intensity.powf(1.6);
    // filled areas get far less beam than lines and characters (a scope writes vectors)
    // analogue imperfection: every spot of phosphor ages a little differently, the trace
    // breathes a tiny bit, and focus gets softer towards the edge of the tube
    let time = ui.input(|i| i.time) as f32;
    let var = |i: usize| 0.88 + 0.24 * ((((i as u32).wrapping_mul(2_654_435_761) >> 13) % 1000) as f32 / 1000.0);
    let flick = |i: usize| 1.0 + 0.025 * (time * 9.1 + i as f32 * 1.73).sin();
    let sc = screen.center();
    let half = screen.size() / 2.0;
    let edge = |p: egui::Pos2| {
        let d = (p - sc) / half;
        (d.x * d.x * 0.8 + d.y * d.y).min(1.5)
    };
    let lvl = |i: usize| glow[i] * eff * 0.22 * var(i) * flick(i);
    let beam_t = |b: f32| beam(b).gamma_multiply((b / 0.35).clamp(0.0, 1.0));
    let round = 4.5; // analogue hardware draws no razor-sharp corners
    let step = 0.45 + blur * 1.3 + (eff - 1.0).max(0.0) * 0.35;
    // glow around an area (outwards, the area itself is lit)
    let bloom = |r: egui::Rect, k: f32| {
        if k < 0.02 {
            return;
        }
        let bc = beam(k.min(2.2));
        // 14 thin rings, gaussian-like falloff: reads as a blur, not as steps
        let rings = 14;
        let reach = step * 8.0;
        for l in (1..=rings).rev() {
            let t = l as f32 / rings as f32;
            let grow = reach * t;
            let fall = (-t * t * 3.2).exp();
            let alpha = (k.min(2.5) * 9.0 * fall).min(36.0) as u8;
            let rad = (r.height().min(r.width()) / 2.0).min(round + grow) + grow * 0.6;
            sp.rect_filled(r.expand(grow), rad, Color32::from_rgba_unmultiplied(bc.r(), bc.g(), bc.b(), alpha));
        }
    };
    // glow centred on a drawn line: spreads inwards and outwards alike
    let line_glow = |r: egui::Rect, k: f32| {
        if k < 0.02 {
            return;
        }
        let bc = beam(k.min(2.2));
        // rings at growing distance on both sides of the line, each with a matching corner radius
        let half_in = (r.width().min(r.height()) / 2.0 - 0.5).max(0.0);
        let rings = 12;
        let reach = step * 5.0;
        for l in (1..=rings).rev() {
            let t = l as f32 / rings as f32;
            let d = reach * t;
            let fall = (-t * t * 3.0).exp();
            let alpha = (k.min(2.0) * 14.0 * fall).min(44.0) as u8;
            let col = Color32::from_rgba_unmultiplied(bc.r(), bc.g(), bc.b(), alpha);
            let w = reach / rings as f32 + 0.8;
            sp.rect_stroke(r.expand(d), round + d, egui::Stroke::new(w, col), egui::StrokeKind::Middle);
            if d < half_in {
                sp.rect_stroke(r.shrink(d), (round - d).max(1.0), egui::Stroke::new(w, col), egui::StrokeKind::Middle);
            }
        }
    };
    // the beam writes no boxes – only characters and short strokes.
    // Memory: a channel that was on before (and is at 0 now) gets a short glowing dash.
    if memory && !trace {
        let mb = 0.75 * eff;
        for i in (0..n).filter(|i| s.seen[*i] && val(*i) == 0) {
            let c = cell(i).center();
            let half = cw * 0.11;
            let a = c - egui::vec2(half, 0.0);
            let b = c + egui::vec2(half, 0.0);
            let soft = blur + (0.12 + 0.5 * blur) * edge(c);
            if mb > 0.02 {
                // a capsule (rounded ends) with a soft halo of thin capsules around it
                let gc = beam(mb.min(2.0));
                let core = egui::Rect::from_two_pos(a, b).expand2(egui::vec2(0.7, 0.7));
                let rings = 10;
                let reach = 3.0 + 3.0 * soft;
                for l in (1..=rings).rev() {
                    let t = l as f32 / rings as f32;
                    let g = reach * t;
                    let fall = (-t * t * 3.0).exp();
                    let al = (mb.min(1.5) * 16.0 * fall) as u8;
                    sp.rect_filled(core.expand(g), 0.7 + g, Color32::from_rgba_unmultiplied(gc.r(), gc.g(), gc.b(), al));
                }
                sp.rect_filled(core, 0.7, beam_t(mb * 1.3));
                // driven hard, the dash blooms like the characters
                if mb > 0.9 {
                    bloom(egui::Rect::from_two_pos(a, b).expand2(egui::vec2(0.0, 0.7)), (mb - 0.9) * 0.75);
                }
            }
        }
    }
    let _ = (lvl(0), round);
    // characters: they turn white first, only then the bloom follows into wash-out
    let text = |pos: egui::Pos2, align: egui::Align2, txt: String, size: f32, b: f32| {
        if b < 0.02 {
            return;
        }
        let col = beam_t(b * 1.6);
        let font = egui::FontId::new(size * 0.89 + 0.5, egui::FontFamily::Name(SCOPE_FONT.into()));
        let put = |off: egui::Vec2, c: Color32| sp.text(pos + off, align, txt.clone(), font.clone(), c);
        if b > 0.9 {
            // the bloom announces itself a little before the characters are fully white
            let w = txt.chars().count() as f32 * size * 0.5;
            let r = align.anchor_size(pos, egui::vec2(w, size));
            bloom(r.shrink2(egui::vec2(1.0, 2.0)), (b - 0.9) * 0.75);
        }
        // a real tube focuses worse towards its edge; the beam smears a little sideways
        // sweet spot: crisp; away from it: ghosting, a sideways smear and more blur at the edge
        let ghost = blur * 2.0 + (0.15 + blur) * edge(pos) * 0.8;
        let smear = 1.0 + 0.3 * blur.min(1.0);
        // a faint halo is always there (phosphor spreads a little), stronger out of focus
        let rings: &[(f32, f32)] = if ghost > 0.15 { &[(1.0, 0.13), (0.55, 0.16)] } else { &[(1.0, 0.0), (0.0, 0.0)] };
        let halo = 0.7;
        // in focus 4 directions are enough; out of focus 8 for a smooth blur
        let dirs = if ghost > 0.15 { 8 } else { 4 };
        for k in 0..dirs {
            let a = k as f32 / dirs as f32 * std::f32::consts::TAU;
            let dir = egui::vec2(a.cos() * smear, a.sin());
            put(dir * halo, col.gamma_multiply(0.06));
            for &(f, al) in rings {
                if al > 0.0 {
                    put(dir * (ghost * f), col.gamma_multiply(al));
                }
            }
        }
        put(egui::Vec2::ZERO, col);
    };
    if trace {
        // ---- TRACE: one sweep across the screen, 0 at the bottom ----
        // CH/DIV sets how many channels fit (512 … 16), POSITION which block is shown.
        // The grid is 256 px tall: one pixel per DMX step.
        let w = grid.width() / vis as f32;
        let x_of = |i: usize| gx + (i - first) as f32 * w;
        let y_of = |v: f32| grid.bottom() - v / 255.0 * grid.height();
        let tb = 1.15 * eff;
        let range = first..first + vis;
        // scale: values on every 4th line
        for r in (0..=rows).step_by(4) {
            let v = 255 * (rows - r) / rows;
            text(egui::pos2(gx - 4.0, gy + r as f32 * ch), egui::Align2::RIGHT_CENTER, v.to_string(), 10.0, eff);
        }
        if tb > 0.02 {
            let gcol = beam(tb.min(2.0));
            // every stroke is a capsule (rounded ends), so runs and jumps fade out softly
            // instead of ending square
            let capsule = |a: egui::Pos2, b: egui::Pos2, wd: f32, col: Color32| {
                sp.rect_filled(egui::Rect::from_two_pos(a, b).expand(wd / 2.0), wd / 2.0, col);
            };
            // overdrive: turned up past normal, slow (bright) parts bloom into a white smear
            // while the fast jumps catch up and turn white themselves
            let od = (tb - 1.0).max(0.0);
            // halo: tight when in focus, spreading only when FOCUS is turned away – and with overdrive
            let halo = |a: egui::Pos2, b: egui::Pos2, k: f32| {
                let o = od * k;
                for (wd, al) in [
                    (14.0 + 10.0 * blur + 10.0 * o, 7.0 * o.min(3.0)),
                    (4.6 + 6.0 * blur + 5.0 * o, 8.0 + 8.0 * o),
                    (2.8 + 3.0 * blur + 2.0 * o, 18.0 + 12.0 * o),
                ] {
                    let al = (al * tb.min(1.6) * k).min(90.0) as u8;
                    if al > 0 {
                        capsule(a, b, wd, Color32::from_rgba_unmultiplied(gcol.r(), gcol.g(), gcol.b(), al));
                    }
                }
            };
            // light adds up: dim strokes go on additively, so they can never darken a bright one
            let add = |c: Color32| Color32::from_rgba_premultiplied(c.r(), c.g(), c.b(), 0);
            // afterglow: the old line where it was, fading in place like phosphor – a quick drop
            // right after the beam leaves, then a dim tail (energy decays exponentially, the
            // light we see goes with its square). How long it stays visible depends on how
            // bright it was: turned up, the tail lasts longer.
            for i in range.clone() {
                let (lv, b) = ghosts[i];
                let gb = tb * 0.6 * b * b;
                if gb > 0.015 && lv != val(i) {
                    let y = y_of(lv as f32);
                    let (a, e) = (egui::pos2(x_of(i), y), egui::pos2(x_of(i) + w, y));
                    capsule(a, e, 3.0 + 2.0 * blur, add(beam(gb).gamma_multiply(0.25)));
                    capsule(a, e, 1.3, add(beam_t(gb)));
                }
            }
            // flat runs: neighbouring channels at the same level (and the same memory state) are
            // one line – bright, with the full halo. With MEMORY, channels that were never on stay
            // a little darker on the base line.
            let dim = |i: usize| memory && val(i) == 0 && !s.seen[i];
            // the runs: neighbouring channels at the same level (and memory state) are one line
            let mut runs: Vec<(usize, usize)> = Vec::new();
            let mut i = first;
            while i < range.end {
                let mut j = i + 1;
                while j < range.end && val(j) == val(i) && dim(j) == dim(i) {
                    j += 1;
                }
                runs.push((i, j));
                i = j;
            }
            // pass 1: the jumps between runs – the beam races across them, so they stay faint
            // (until overdrive). Drawn first and additively, under the runs.
            for win in runs.windows(2) {
                let (i, j) = (win[0].0, win[1].0);
                if val(j) == val(i) {
                    continue;
                }
                let (y, y2) = (y_of(val(i) as f32), y_of(val(j) as f32));
                let x = x_of(j);
                let k = (5.0 / (y2 - y).abs()).clamp(0.12, 1.0);
                let jb = tb * k + od * 0.8;
                halo(egui::pos2(x, y), egui::pos2(x, y2), (k * 0.6 + od * 0.25).min(1.0));
                capsule(egui::pos2(x, y), egui::pos2(x, y2), 1.1, add(beam_t(jb)));
            }
            // pass 2: the flat runs on top – bright, with the full halo. With MEMORY, channels
            // that were never on stay a little darker on the base line.
            for &(i, j) in &runs {
                let y = y_of(val(i) as f32);
                let (a, b) = (egui::pos2(x_of(i), y), egui::pos2(x_of(j - 1) + w, y));
                let flat = if dim(i) { 0.55 } else { 1.0 };
                halo(a, b, flat);
            }
            for &(i, j) in &runs {
                let y = y_of(val(i) as f32);
                let (a, b) = (egui::pos2(x_of(i), y), egui::pos2(x_of(j - 1) + w, y));
                let flat = if dim(i) { 0.55 } else { 1.0 };
                capsule(a, b, 1.5 + 1.2 * od.min(2.0), beam_t(tb * flat));
            }
            // cursor on the selected channel: a faint, hastily traced vertical line – long uneven
            // dashes, soft and washed out – and a bright spot where it meets the trace
            if range.contains(&shown) {
                let cx = x_of(shown) + w / 2.0;
                let mut y = grid.top() + 2.0;
                let mut k = 0u32;
                while y < grid.bottom() - 2.0 {
                    let h = |m: u32| ((k.wrapping_mul(2_654_435_761).wrapping_add(m) >> 11) % 1000) as f32 / 1000.0;
                    let len = 10.0 + 8.0 * h(1);
                    let y2 = (y + len).min(grid.bottom() - 2.0);
                    let jx = (h(2) - 0.5) * 0.8;
                    let b = tb * (0.16 + 0.14 * h(3));
                    let (p0, p1) = (egui::pos2(cx + jx, y), egui::pos2(cx + jx, y2));
                    capsule(p0, p1, 3.4 + 2.0 * blur, beam(b).gamma_multiply(0.10));
                    capsule(p0, p1, 1.0, beam_t(b));
                    y = y2 + 6.0 + 6.0 * h(4);
                    k += 1;
                }
                let dot = egui::pos2(cx, y_of(val(shown) as f32));
                for (r, a) in [(6.0, 0.12), (3.5, 0.3)] {
                    sp.circle_filled(dot, r, beam_t(tb).gamma_multiply(a));
                }
                sp.circle_filled(dot, 2.0, beam_t(tb * 1.6));
            }
        }
    } else {
        // scale numbers and the digits in the cells: same brightness, always above the cells
        for r in 0..rows {
            text(
                egui::pos2(gx - 4.0, gy + r as f32 * ch + ch / 2.0),
                egui::Align2::RIGHT_CENTER,
                (r * cols + 1).to_string(),
                10.0,
                eff,
            );
        }
        for i in 0..n {
            let v = val(i);
            if v > 0 {
                text(cell(i).center(), egui::Align2::CENTER_CENTER, fmt(v), 9.5, eff);
            }
        }
    }
    // selected / hovered channel: a beam-drawn frame, its glow spreads both ways
    if eff > 0.01 && !trace {
        let fb = 1.2 * eff;
        line_glow(cell(shown), fb - 0.8);
        sp.rect_stroke(cell(shown), round, egui::Stroke::new(1.6_f32, beam_t(fb * 1.3)), egui::StrokeKind::Middle);
    }

    // ---- glass: dust and fine scratches (no scanlines – a scope draws vectors) ----
    surface(&sp, screen, 7.0, Surface::Wear, 0xBB67_AE85, 0.35);

    // screws
    for c in [bezel.left_top(), bezel.right_top(), bezel.left_bottom(), bezel.right_bottom()] {
        let ctr = c + egui::vec2(
            if c.x < bezel.center().x { 7.0 } else { -7.0 },
            if c.y < bezel.center().y { 7.0 } else { -7.0 },
        );
        p.circle_filled(ctr + egui::vec2(0.4, 0.8), 4.4, Color32::from_rgba_unmultiplied(0, 0, 0, 50));
        shaded_disc(&p, ctr, 4.0, Color32::from_rgb(214, 212, 204), Color32::from_rgb(128, 126, 118));
        let d = egui::vec2(2.7, -2.4);
        p.line_segment([ctr - d, ctr + d], egui::Stroke::new(1.0_f32, Color32::from_rgb(64, 62, 56)));
    }

    // ---- knob row ----
    for (c, name, which) in knobs {
        let v = match which {
            0 => focus,
            1 => knob_int / 3.0,
            _ => knob_illum,
        };
        scope_knob(&p, c, small_r, 135.0 + 270.0 * v.clamp(0.0, 1.0), 0, 0x5EED_0100 + which as u32);
        p.text(egui::pos2(c.x, c.y + small_r + 13.0), egui::Align2::CENTER_CENTER, name, egui::FontId::monospace(8.5), ink);
    }
    // CH/DIV: clear dial skirt around a grey knob with a red trim in the middle (after the 475's
    // TIME/DIV); the value sits backlit in a window between two printed lines at the top
    timediv_dial(&p, td_c, td_r, st.mon_zoom, pwr, ink);
    p.text(egui::pos2(td_c.x, td_c.y + td_r + 10.0), egui::Align2::CENTER_CENTER, "CH / DIV", egui::FontId::monospace(8.5), ink);
    // POSITION: which block of channels the trace shows, read out in a window above
    scope_knob(&p, pos_c, 17.0, -90.0 + (first / vis) as f32 * 22.0, 2, 0x5EED_0500);
    p.text(egui::pos2(pos_c.x, pos_c.y + 17.0 + 12.0), egui::Align2::CENTER_CENTER, "POSITION", egui::FontId::monospace(8.5), ink);
    {
        // a thin, very pointed double arrow under the caption
        let y = pos_c.y + 17.0 + 22.0;
        let (l, r) = (pos_c.x - 18.0, pos_c.x + 18.0);
        p.line_segment([egui::pos2(l + 4.0, y), egui::pos2(r - 4.0, y)], egui::Stroke::new(1.0_f32, ink));
        for (tip, back) in [(l, l + 9.0), (r, r - 9.0)] {
            p.add(egui::Shape::convex_polygon(
                vec![egui::pos2(tip, y), egui::pos2(back, y - 2.0), egui::pos2(back, y + 2.0)],
                ink,
                egui::Stroke::NONE,
            ));
        }
    }
    {
        let r = egui::Rect::from_center_size(egui::pos2(pos_c.x, bezel.bottom() + 22.0), egui::vec2(80.0, 20.0));
        p.rect_filled(r.expand(1.5), 3.0, Color32::from_rgb(120, 116, 106));
        grad_rounded(&p, r, 2.0, Color32::from_rgb(4, 4, 4), Color32::from_rgb(24, 23, 21));
        let txt = format!("{:03}-{:03}", first + 1, first + vis);
        let col = if trace { Color32::from_rgb(236, 230, 214) } else { Color32::from_rgb(90, 88, 82) };
        p.text(r.center(), egui::Align2::CENTER_CENTER, txt, egui::FontId::monospace(13.0), col);
    }
    // pistachio anodised strip (shiny, brushed) with bakelite buttons
    pistachio_plate(&p, strip);
    bakelite_button(&p, mem_r, "MEMORY", memory, 0x3C6E_F372);
    bakelite_button(&p, clr_r, "CLEAR", clr_down, 0xA54F_F53A);
    // DISPLAY plate, top right: one button stays in, like the band buttons of an old radio
    pistachio_plate(&p, fplate);
    p.text(egui::pos2(fplate.left() - 8.0, plate_y0), egui::Align2::RIGHT_CENTER, "DISPLAY", egui::FontId::monospace(8.5), ink);
    for (i, name) in ["DEC", "%", "HEX", "TRACE"].iter().enumerate() {
        bakelite_button(&p, fbtn(i), name, i == mode, 0x7F4A_7C15 ^ (i as u32 * 0x9E37));
    }

    // SOURCE and CHANNEL knobs with red trim; windows: source on top, channel and value below
    scope_knob(&p, ks, big_r, -90.0 + (src_idx % 12) as f32 * 30.0, 1, 0x5EED_0401);
    p.text(egui::pos2(ks.x, ks.y + big_r + 12.0), egui::Align2::CENTER_CENTER, "SOURCE", egui::FontId::monospace(8.5), ink);
    scope_knob(&p, kc, big_r, -90.0 + (st.mon_ch % 24) as f32 * 15.0, 1, 0x5EED_0400);
    p.text(egui::pos2(kc.x, kc.y + big_r + 12.0), egui::Align2::CENTER_CENTER, "CHANNEL", egui::FontId::monospace(8.5), ink);
    // SOURCE section: window right above the knob, LINK lamp to its left;
    // a printed black line sets it apart from the CHANNEL section
    let sec_x = (ks.x + kc.x) / 2.0 + 4.0;
    p.line_segment([egui::pos2(sec_x, bezel.bottom() + 16.0), egui::pos2(sec_x, cy + 44.0)], egui::Stroke::new(1.6_f32, ink));
    let link = egui::pos2(ks.x - 44.0, ks.y - 4.0);
    shadow_disc(&p, link + egui::vec2(0.3, 0.9), 4.8, 2.5, 70);
    soft_disc(&p, link, 4.8, Color32::from_rgb(166, 162, 152), 0.7);
    let on = if linked { pwr } else { 0.0 };
    let mixc = |a: [f32; 3], b: [f32; 3]| {
        Color32::from_rgb((a[0] + (b[0] - a[0]) * on) as u8, (a[1] + (b[1] - a[1]) * on) as u8, (a[2] + (b[2] - a[2]) * on) as u8)
    };
    radial_disc(&p, link, 3.3, mixc([132.0, 124.0, 110.0], [255.0, 246.0, 222.0]), mixc([88.0, 82.0, 72.0], [255.0, 172.0, 86.0]));
    if on > 0.02 {
        glow_disc(&p, link, 10.0, Color32::from_rgba_unmultiplied(255, 196, 120, (60.0 * on) as u8));
    }
    p.text(egui::pos2(link.x, link.y + 13.0), egui::Align2::CENTER_CENTER, "LINK", egui::FontId::monospace(8.0), ink);
    let win = |r: egui::Rect, txt: String, caption: &str| {
        p.rect_filled(r.expand(1.5), 3.0, Color32::from_rgb(120, 116, 106));
        grad_rounded(&p, r, 2.0, Color32::from_rgb(4, 4, 4), Color32::from_rgb(24, 23, 21));
        p.line_segment([r.left_top() + egui::vec2(2.0, 1.0), r.right_top() + egui::vec2(-2.0, 1.0)], egui::Stroke::new(1.5_f32, Color32::from_rgba_unmultiplied(0, 0, 0, 160)));
        p.text(r.center(), egui::Align2::CENTER_CENTER, txt, egui::FontId::monospace(15.0), Color32::from_rgb(236, 230, 214));
        p.text(egui::pos2(r.center().x, r.bottom() + 11.0), egui::Align2::CENTER_CENTER, caption, egui::FontId::monospace(8.5), ink);
    };
    // universe window directly above the SOURCE knob
    let swin = egui::Rect::from_center_size(egui::pos2(ks.x, bezel.bottom() + 22.0), egui::vec2(54.0, 20.0));
    p.rect_filled(swin.expand(1.5), 3.0, Color32::from_rgb(120, 116, 106));
    grad_rounded(&p, swin, 2.0, Color32::from_rgb(4, 4, 4), Color32::from_rgb(24, 23, 21));
    p.text(swin.center(), egui::Align2::CENTER_CENTER, src_label, egui::FontId::monospace(13.0), Color32::from_rgb(236, 230, 214));
    win(egui::Rect::from_min_size(egui::pos2(x0, cy - 14.0), egui::vec2(68.0, 24.0)), format!("{:03}", shown + 1), "CH");
    win(egui::Rect::from_min_size(egui::pos2(x0 + 82.0, cy - 14.0), egui::vec2(68.0, 24.0)), match mode {
            1 => format!("{}%", fmt(val(shown))),
            2 => format!("{} h", fmt(val(shown))),
            _ => format!("{:03}", val(shown)),
        },
        "VALUE",
    );

    // pilot lamp: incandescent, glows with the power level (smooth falloff, no rings)
    shadow_disc(&p, lamp + egui::vec2(0.4, 1.0), 6.5, 3.0, 75);
    soft_disc(&p, lamp, 6.5, Color32::from_rgb(168, 164, 154), 0.8); // chrome bezel ring
    let lit = |a: [f32; 3], b: [f32; 3]| {
        Color32::from_rgb(
            (a[0] + (b[0] - a[0]) * pwr) as u8,
            (a[1] + (b[1] - a[1]) * pwr) as u8,
            (a[2] + (b[2] - a[2]) * pwr) as u8,
        )
    };
    radial_disc(&p, lamp, 4.4, lit([140.0, 132.0, 118.0], [255.0, 248.0, 230.0]), lit([92.0, 86.0, 76.0], [255.0, 178.0, 92.0]));
    if pwr > 0.02 {
        glow_disc(&p, lamp, 13.0, Color32::from_rgba_unmultiplied(255, 200, 130, (70.0 * pwr) as u8));
    }
    // pull switch: olive mushroom cap; pulled out = bigger, stem and longer shadow visible
    let out = if power_on { 1.0 } else { 0.0 };
    let cap_r = 10.0 + 1.5 * out;
    shadow_disc(&p, pw_c + egui::vec2(1.0 + 2.0 * out, 2.0 + 3.0 * out), cap_r, 3.0 + 3.0 * out, 80);
    p.circle_filled(pw_c, 6.5, Color32::from_gray(150)); // collar
    if power_on {
        p.rect_filled(
            egui::Rect::from_center_size(pw_c + egui::vec2(0.0, 3.0), egui::vec2(6.0, 6.0)),
            1.0,
            Color32::from_gray(170),
        ); // chrome stem
    }
    shaded_disc(&p, pw_c, cap_r, Color32::from_rgb(132, 136, 96), Color32::from_rgb(62, 66, 40));
    shaded_disc(&p, pw_c, cap_r - 3.0, Color32::from_rgb(118, 122, 84), Color32::from_rgb(80, 84, 54));
    p.text(egui::pos2(pw_c.x, pw_c.y + 24.0), egui::Align2::CENTER_CENTER, "POWER", egui::FontId::monospace(8.5), ink);
    p.text(egui::pos2(pw_c.x, pw_c.y + 34.0), egui::Align2::CENTER_CENTER, "PULL ON", egui::FontId::monospace(7.0), Color32::from_rgb(96, 92, 82));
}

// ---------------------------------------------------------------------------
// Shading helpers (vertex-coloured meshes = smooth gradients)
// ---------------------------------------------------------------------------

/// Outline of a rounded rectangle as points (clockwise)
fn rounded_poly(r: egui::Rect, rad: f32) -> Vec<egui::Pos2> {
    let rad = rad.min(r.width() / 2.0).min(r.height() / 2.0);
    let mut v = Vec::with_capacity(40);
    let corners = [
        (egui::pos2(r.right() - rad, r.top() + rad), -90.0_f32),
        (egui::pos2(r.right() - rad, r.bottom() - rad), 0.0),
        (egui::pos2(r.left() + rad, r.bottom() - rad), 90.0),
        (egui::pos2(r.left() + rad, r.top() + rad), 180.0),
    ];
    for (c, start) in corners {
        for k in 0..=14 {
            let a = (start + 90.0 * k as f32 / 14.0).to_radians();
            v.push(c + egui::vec2(a.cos(), a.sin()) * rad);
        }
    }
    v
}

/// Vertical gradient in a rounded rectangle
fn grad_rounded(p: &egui::Painter, r: egui::Rect, rad: f32, top: Color32, bottom: Color32) {
    let pts = rounded_poly(r, rad);
    let lerp = |y: f32| {
        let k = ((y - r.top()) / r.height().max(1.0)).clamp(0.0, 1.0);
        let m = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * k) as u8;
        // Color32 stores premultiplied values – interpolate them as they are
        Color32::from_rgba_premultiplied(m(top.r(), bottom.r()), m(top.g(), bottom.g()), m(top.b(), bottom.b()), m(top.a(), bottom.a()))
    };
    let mut m = egui::Mesh::default();
    m.colored_vertex(r.center(), lerp(r.center().y));
    for q in &pts {
        m.colored_vertex(*q, lerp(q.y));
    }
    let n = pts.len() as u32;
    for i in 0..n {
        m.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    p.add(egui::Shape::mesh(m));
    // meshes are not anti-aliased – a hairline in the edge colour smooths the outline
    aa_edge(p, &pts, top, bottom, r);
}

/// Anti-aliased outline along a gradient edge (segment colours follow the gradient)
fn aa_edge(p: &egui::Painter, pts: &[egui::Pos2], top: Color32, bottom: Color32, r: egui::Rect) {
    let lerp = |y: f32| {
        let k = ((y - r.top()) / r.height().max(1.0)).clamp(0.0, 1.0);
        let m = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * k) as u8;
        Color32::from_rgba_premultiplied(m(top.r(), bottom.r()), m(top.g(), bottom.g()), m(top.b(), bottom.b()), m(top.a(), bottom.a()))
    };
    for i in 0..pts.len() {
        let a = pts[i];
        let b = pts[(i + 1) % pts.len()];
        p.line_segment([a, b], egui::Stroke::new(1.0_f32, lerp((a.y + b.y) / 2.0)));
    }
}

/// Radial gradient (centre → edge) in a rounded rectangle, centre can be offset
fn radial_rounded(p: &egui::Painter, r: egui::Rect, rad: f32, centre: egui::Pos2, inner: Color32, outer: Color32) {
    let pts = rounded_poly(r, rad);
    let mut m = egui::Mesh::default();
    m.colored_vertex(centre, inner);
    for q in &pts {
        m.colored_vertex(*q, outer);
    }
    let n = pts.len() as u32;
    for i in 0..n {
        m.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    p.add(egui::Shape::mesh(m));
    p.add(egui::Shape::closed_line(pts, egui::Stroke::new(1.0_f32, outer)));
}

/// Dark falloff from an inner rounded rect (clear) out to the edge (colour) – curved glass
fn rim_fade(p: &egui::Painter, r: egui::Rect, rad: f32, edge: Color32) {
    let big = r.width().min(r.height()) * 0.4;
    let rings = [
        (rounded_poly(r.shrink2(egui::vec2(r.width() * 0.2, r.height() * 0.24)), big), Color32::TRANSPARENT),
        (rounded_poly(r.shrink2(egui::vec2(r.width() * 0.08, r.height() * 0.1)), big * 0.6), edge.gamma_multiply(0.3)),
        (rounded_poly(r, rad), edge),
    ];
    let mut m = egui::Mesh::default();
    for (pts, col) in &rings {
        for q in pts {
            m.colored_vertex(*q, *col);
        }
    }
    let n = rings[0].0.len() as u32;
    for ring in 0..2u32 {
        let (a0, b0) = (ring * n, (ring + 1) * n);
        for i in 0..n {
            let j = (i + 1) % n;
            m.add_triangle(a0 + i, a0 + j, b0 + i);
            m.add_triangle(a0 + j, b0 + j, b0 + i);
        }
    }
    p.add(egui::Shape::mesh(m));
}

/// Filled disc with a feathered (anti-aliased, soft) edge
fn soft_disc(p: &egui::Painter, c: egui::Pos2, r: f32, col: Color32, feather: f32) {
    let n = 64u32;
    let mut m = egui::Mesh::default();
    m.colored_vertex(c, col);
    for i in 0..n {
        let a = i as f32 / n as f32 * std::f32::consts::TAU;
        m.colored_vertex(c + egui::vec2(a.cos(), a.sin()) * r, col);
    }
    for i in 0..n {
        let a = i as f32 / n as f32 * std::f32::consts::TAU;
        m.colored_vertex(c + egui::vec2(a.cos(), a.sin()) * (r + feather), Color32::TRANSPARENT);
    }
    for i in 0..n {
        let j = (i + 1) % n;
        m.add_triangle(0, 1 + i, 1 + j);
        m.add_triangle(1 + i, 1 + j, 1 + n + i);
        m.add_triangle(1 + j, 1 + n + j, 1 + n + i);
    }
    p.add(egui::Shape::mesh(m));
}

/// Centre-lit disc (light in the middle, darker rim) with a soft edge – a bulb behind glass
fn radial_disc(p: &egui::Painter, c: egui::Pos2, r: f32, centre: Color32, rim: Color32) {
    let n = 64u32;
    let mut m = egui::Mesh::default();
    m.colored_vertex(c, centre);
    for i in 0..n {
        let a = i as f32 / n as f32 * std::f32::consts::TAU;
        m.colored_vertex(c + egui::vec2(a.cos(), a.sin()) * r, rim);
    }
    for i in 0..n {
        let a = i as f32 / n as f32 * std::f32::consts::TAU;
        m.colored_vertex(c + egui::vec2(a.cos(), a.sin()) * (r + 0.8), Color32::TRANSPARENT);
    }
    for i in 0..n {
        let j = (i + 1) % n;
        m.add_triangle(0, 1 + i, 1 + j);
        m.add_triangle(1 + i, 1 + j, 1 + n + i);
        m.add_triangle(1 + j, 1 + n + j, 1 + n + i);
    }
    p.add(egui::Shape::mesh(m));
}

/// Light glow: colour in the middle fading smoothly to nothing at `r`
fn glow_disc(p: &egui::Painter, c: egui::Pos2, r: f32, col: Color32) {
    // several rings with a quadratic falloff – no visible steps
    let n = 64u32;
    let rings = 8u32;
    let mut m = egui::Mesh::default();
    m.colored_vertex(c, col);
    for k in 1..=rings {
        let t = k as f32 / rings as f32;
        let f = (1.0 - t) * (1.0 - t);
        for i in 0..n {
            let a = i as f32 / n as f32 * std::f32::consts::TAU;
            m.colored_vertex(c + egui::vec2(a.cos(), a.sin()) * (r * t), col.gamma_multiply(f));
        }
    }
    for i in 0..n {
        let j = (i + 1) % n;
        m.add_triangle(0, 1 + i, 1 + j);
    }
    for k in 0..rings - 1 {
        let (a0, b0) = (1 + k * n, 1 + (k + 1) * n);
        for i in 0..n {
            let j = (i + 1) % n;
            m.add_triangle(a0 + i, a0 + j, b0 + i);
            m.add_triangle(a0 + j, b0 + j, b0 + i);
        }
    }
    p.add(egui::Shape::mesh(m));
}

/// Soft drop shadow: dark under the object, fading out smoothly over `spread`
fn shadow_disc(p: &egui::Painter, c: egui::Pos2, r: f32, spread: f32, alpha: u8) {
    let n = 64u32;
    let rings = 6u32;
    let mut m = egui::Mesh::default();
    let base = Color32::from_rgba_unmultiplied(0, 0, 0, alpha);
    m.colored_vertex(c, base);
    for i in 0..n {
        let a = i as f32 / n as f32 * std::f32::consts::TAU;
        m.colored_vertex(c + egui::vec2(a.cos(), a.sin()) * (r - 1.0).max(0.0), base);
    }
    for k in 1..=rings {
        let t = k as f32 / rings as f32;
        let f = (1.0 - t) * (1.0 - t);
        for i in 0..n {
            let a = i as f32 / n as f32 * std::f32::consts::TAU;
            m.colored_vertex(c + egui::vec2(a.cos(), a.sin()) * (r - 1.0 + (spread + 1.0) * t), base.gamma_multiply(f));
        }
    }
    for i in 0..n {
        m.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    for k in 0..rings {
        let (a0, b0) = (1 + k * n, 1 + (k + 1) * n);
        for i in 0..n {
            let j = (i + 1) % n;
            m.add_triangle(a0 + i, a0 + j, b0 + i);
            m.add_triangle(a0 + j, b0 + j, b0 + i);
        }
    }
    p.add(egui::Shape::mesh(m));
}

/// Narrow band along the inside edge: `edge` colour at the rim fading to nothing `inset` inwards
fn rim_band(p: &egui::Painter, r: egui::Rect, rad: f32, inset: egui::Vec2, edge: Color32) {
    let inner = rounded_poly(r.shrink2(inset), (rad + inset.x).min(rad * 3.0));
    let outer = rounded_poly(r, rad);
    let mut m = egui::Mesh::default();
    for q in &inner {
        m.colored_vertex(*q, Color32::TRANSPARENT);
    }
    for q in &outer {
        m.colored_vertex(*q, edge);
    }
    let n = inner.len() as u32;
    for i in 0..n {
        let j = (i + 1) % n;
        m.add_triangle(i, j, n + i);
        m.add_triangle(j, n + j, n + i);
    }
    p.add(egui::Shape::mesh(m));
}

/// Radial gradient disc, highlight centre offset (light from top left)
fn shaded_disc(p: &egui::Painter, c: egui::Pos2, r: f32, light: Color32, dark: Color32) {
    let mut m = egui::Mesh::default();
    m.colored_vertex(c + egui::vec2(-r * 0.35, -r * 0.4), light);
    let n = 64u32;
    for i in 0..n {
        let a = (i as f32 / n as f32) * std::f32::consts::TAU;
        m.colored_vertex(c + egui::vec2(a.cos(), a.sin()) * r, dark);
    }
    for i in 0..n {
        m.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    p.add(egui::Shape::mesh(m));
    p.circle_stroke(c, r - 0.3, egui::Stroke::new(0.9_f32, dark));
}

/// Live tab: column widths of the device lines – same names as in the patch
/// (name | maker | channel mode | universe | DMX | MIDI)
const LIVE_COLS: [f32; 6] = [170.0, 130.0, 110.0, 50.0, 80.0, 180.0];
/// width of the ▸ column in front of a table row (Live and Patch)
const ARROW_W: f32 = 22.0;

/// Fixed-width cells, header and rows: the lists in Patch and Live as a real table
/// (header strip, a line between the columns, a line under every row)
fn fixed_cell(ui: &mut egui::Ui, w: f32, add: impl FnOnce(&mut egui::Ui)) {
    let mut add = Some(add);
    table_cell(ui, w, &mut |ui| {
        if let Some(f) = add.take() {
            f(ui)
        }
    });
}

/// Text colour of table headings
/// A group heading above table rows. Rack '02: a warm band fading out to the right, amber
/// capitals – like the section strip on a rack unit
fn group_band<R>(ui: &mut egui::Ui, width: f32, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let behind = ui.painter().add(egui::Shape::Noop);
    let r = ui.horizontal(|ui| {
        ui.add_space(8.0);
        add(ui)
    });
    // only as wide as the table it belongs to
    let rect = egui::Rect::from_min_max(r.response.rect.min, egui::pos2(ui.max_rect().left() + width, r.response.rect.max.y)).expand2(egui::vec2(0.0, 3.0));
    let mut sh = skin::Shapes::new();
    skin::hgradient(&mut sh, rect, Color32::from_rgb(0x4A, 0x2A, 0x14), Color32::from_rgba_unmultiplied(0x1D, 0x22, 0x28, 0));
    ui.painter().set(behind, egui::Shape::Vec(sh));
    r.inner
}

/// Width of the gutter in front of the rows of a group: the group's bar runs down there
const GUTTER: f32 = 12.0;

/// Frame around each group: its heading band and its rows sit inside one outline, the orange
/// bar of the heading runs down the left edge – so you see what belongs to the group
fn group_frames(ui: &egui::Ui, spans: &[(f32, f32)], right: f32) {
    let left = ui.max_rect().left();
    for &(top, bottom) in spans {
        let r = egui::Rect::from_min_max(egui::pos2(left, top - 3.0), egui::pos2(right, bottom + 2.0));
        ui.painter().rect_stroke(r, 4.0, egui::Stroke::new(1.0_f32, skin::ORANGE.gamma_multiply(0.45)), egui::StrokeKind::Inside);
        let bar = egui::Rect::from_min_max(r.min, egui::pos2(r.left() + 3.0, r.bottom()));
        ui.painter().rect_filled(bar, egui::CornerRadius { nw: 4, sw: 4, ne: 0, se: 0 }, skin::ORANGE);
    }
}

/// Name of a group in its heading
fn group_text(name: &str, empty: bool) -> RichText {
    let r = RichText::new(name.to_uppercase()).strong().extra_letter_spacing(1.2);
    if empty {
        r.color(Color32::from_gray(150))
    } else {
        r.color(skin::AMBER)
    }
}

/// Text colour of table headings: cream like a printed legend in Rack '02
fn head_text() -> Color32 {
    skin::CREAM
}
/// Lines between table cells and rows: clearly visible, not grey mush
fn table_line() -> Color32 {
    Color32::from_rgb(0x2C, 0x33, 0x3C)
}

/// Background and frame of an opened table row (faders in Live, ▸ part in Patch):
/// you see where it starts and ends
fn expanded_frame<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Frame::NONE
        .fill(Color32::from_rgb(30, 34, 40))
        .stroke(egui::Stroke::new(1.0_f32, Color32::from_rgb(0x4A, 0x40, 0x34)))
        .corner_radius(4.0)
        .inner_margin(egui::Margin { left: 10, right: 8, top: 8, bottom: 8 })
        .outer_margin(egui::Margin { left: ARROW_W as i8 - 6, right: 0, top: 4, bottom: 6 })
        .show(ui, add)
        .inner
}

/// "53–60", or just "53" for one channel
fn addr_range(a: usize, b: usize) -> String {
    if a == b {
        a.to_string()
    } else {
        format!("{a}–{b}")
    }
}

/// One cell of exactly this width: what doesn't fit is cut off, the next cell starts where it should
fn table_cell(ui: &mut egui::Ui, w: f32, add: &mut dyn FnMut(&mut egui::Ui)) {
    let h = ui.spacing().interact_size.y + 6.0;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(w, h), egui::Sense::hover());
    // a child that doesn't move the parent's cursor back to the end of its content
    let inner = rect.shrink2(egui::vec2(5.0, 0.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::left_to_right(egui::Align::Center)));
    // a bit of room around, so a focused text field's highlight isn't cut off
    child.set_clip_rect(inner.expand2(egui::vec2(4.0, 2.0)).intersect(ui.clip_rect()));
    add(&mut child);
    ui.painter().vline(rect.right(), rect.y_range(), egui::Stroke::new(1.0_f32, table_line()));
}

/// A table row: cells side by side without gaps, a line underneath
fn table_row<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let r = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        add(ui)
    });
    ui.painter().hline(r.response.rect.x_range(), r.response.rect.bottom() + 0.5, egui::Stroke::new(1.0_f32, table_line()));
    r.inner
}

/// The header row of a table: a calm blue-grey strip with bold names and a clear line below
fn table_head(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    // metal strip with a burnt-orange edge, like the heading of a rack unit
    let behind = ui.painter().add(egui::Shape::Noop);
    let r = ui.scope(|ui| table_row(ui, add));
    let rect = r.response.rect;
    let mut sh = skin::Shapes::new();
    skin::gradient(&mut sh, rect, Color32::from_rgb(0x55, 0x60, 0x6E), Color32::from_rgb(0x38, 0x40, 0x4B));
    ui.painter().set(behind, egui::Shape::Vec(sh));
    ui.painter().hline(rect.x_range(), rect.bottom() + 0.5, egui::Stroke::new(2.0_f32, skin::ORANGE));
}

/// The maker cell: a manufacturer in plain text; „Meine Fixtures“, „Vorlage“ … in italic blue,
/// so nobody takes them for a company
fn maker_label(ui: &mut egui::Ui, ti: &TypeInfo) -> egui::Response {
    let (b, _) = brand_model(ti);
    if ti.ft.maker.is_empty() {
        ui.label(RichText::new(b).italics().color(INFO))
    } else {
        ui.label(b)
    }
}

/// Name for a list: the own name, or – while it is still the fixture's full name – only the
/// model (the maker has its own column)
fn device_display_name(name: &str, ti: Option<&TypeInfo>) -> String {
    match ti {
        Some(ti) if !ti.ft.maker.is_empty() && name.trim() == ti.ft.name.trim() => brand_model(ti).1,
        _ => name.to_string(),
    }
}

/// Maker and model for tables: the manufacturer, or where an own fixture comes from
fn brand_model(ti: &TypeInfo) -> (String, String) {
    let name = ti.ft.name.trim();
    if !ti.ft.maker.is_empty() {
        let model = name.strip_prefix(ti.ft.maker.as_str()).map(str::trim).filter(|m| !m.is_empty()).unwrap_or(name);
        return (ti.ft.maker.clone(), model.to_string());
    }
    let src = if ti.template {
        t("Vorlage", "Template")
    } else if ti.embedded {
        t("Kopie im Patch", "Copy in patch")
    } else {
        t("Meine Fixtures", "My Fixtures")
    };
    (src.to_string(), name.to_string())
}

/// Fader value as DEC (0–255), % or HEX
fn value_text(v: u8, fmt: u8) -> String {
    match fmt {
        1 => format!("{:.0} %", v as f32 / 2.55),
        2 => format!("{v:02X}"),
        _ => v.to_string(),
    }
}

fn value_parse(s: &str, fmt: u8) -> Option<f64> {
    let s = s.trim();
    match fmt {
        1 => s.trim_end_matches('%').trim().parse::<f64>().ok().map(|p| (p.clamp(0.0, 100.0) * 2.55).round()),
        2 => u8::from_str_radix(s.trim_start_matches("0x").trim_start_matches('$'), 16).ok().map(f64::from),
        _ => s.parse::<f64>().ok(),
    }
}

fn fader_block(
    ui: &mut egui::Ui,
    show: &Show,
    shared: &Shared,
    st: &mut UiState,
    i: usize,
    f: &PatchedFixture,
    vals: &[u8],
    bpm: bool,
    fmt: NoteFmt,
    held: &mut Option<TestTarget>,
    sel_changed: &mut bool,
) {
    let buf = shared.buffer_for_universe(f.universe);
    let dev_ovr = buf.is_some_and(|b| (0..f.channels.len()).any(|c| shared.has_override(b, f.slot(c))));
    // the same columns as the heading above the list: name | fixture · mode | DMX | MIDI
    let ti = show.type_info(&f.type_id);
    let maker_txt = ti.map_or_else(String::new, |ti| brand_model(ti).0);
    let own_maker = ti.is_some_and(|ti| ti.ft.maker.is_empty());
    let mode_txt = if ti.is_some_and(|ti| ti.ft.modes.len() > 1) {
        f.mode_name.clone()
    } else {
        tf!("{} K.", "{} ch", f.channels.len())
    };
    let cols: [String; 6] = [
        device_display_name(&f.name, ti),
        maker_txt,
        mode_txt,
        f.universe.to_string(),
        addr_range(f.address as usize, f.address as usize + f.channels.len() - 1),
        midi_range_text(show, f, fmt),
    ];
    ui.push_id(i, |ui| {
        let id = ui.make_persistent_id("fxblock");
        let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, show.fixtures.len() <= 2);
        let open = state.is_open();
        let mut toggle = false;
        // every second line a shade lighter, like the patch
        let behind = ui.painter().add(egui::Shape::Noop);
        let row_top = ui.cursor().top();
        table_row(ui, |ui| {
            let dev_test = st.test_armed && st.test_set.keys().any(|(fi, _)| *fi == i);
            if show.fixtures.iter().any(|f| !f.group.trim().is_empty()) {
                ui.add_space(GUTTER);
            }
            fixed_cell(ui, ARROW_W, |ui| {
                if ui
                    .add(skin::Key::new(if open { "▾" } else { "▸" }).frame(false))
                    .on_hover_text(t("Fader des Geräts zeigen", "Show the device's faders"))
                    .clicked()
                {
                    toggle = true;
                }
            });
            for (k, (txt, w)) in cols.iter().zip(LIVE_COLS).enumerate() {
                let mut rt = RichText::new(txt.as_str());
                rt = if dev_test {
                    rt.color(RED)
                } else if dev_ovr {
                    rt.color(YELLOW)
                } else if k == 1 && own_maker {
                    rt.italics().color(INFO)
                } else if k >= 3 {
                    rt.color(INFO)
                } else if k == 0 {
                    rt.strong()
                } else {
                    rt
                };
                fixed_cell(ui, w, |ui| {
                    // universe and DMX address in amber digits – read-only, so no box around them
                    let lcd = (k == 3 || k == 4) && !dev_test && !dev_ovr;
                    let lbl = if lcd { RichText::new(txt.as_str()).strong().color(skin::AMBER) } else { rt };
                    let resp = ui.add(egui::Label::new(lbl).sense(egui::Sense::click()));
                    if resp.on_hover_text(txt.as_str()).clicked() {
                        toggle = true;
                    }
                });
            }
            if st.test_armed {
                // the device's test button sits at the right end of its line
                ui.add_space(8.0);
                test_button(ui, st, held, TestTarget::Fixture(i), t("Test", "Test"));
            }
        });
        if i % 2 == 1 {
            let gut = if show.fixtures.iter().any(|f| !f.group.trim().is_empty()) { GUTTER } else { 0.0 };
            let w: f32 = gut + ARROW_W + LIVE_COLS.iter().sum::<f32>();
            let r = egui::Rect::from_min_max(egui::pos2(ui.max_rect().left(), row_top), egui::pos2(ui.max_rect().left() + w, ui.cursor().top()));
            let mut sh = skin::Shapes::new();
            skin::gradient(&mut sh, r, Color32::from_rgb(0x2A, 0x30, 0x38), Color32::from_rgb(0x21, 0x26, 0x2D));
            ui.painter().set(behind, egui::Shape::Vec(sh));
        }
        if toggle {
            state.toggle(ui);
        }
        state
            .show_body_unindented(ui, |ui| expanded_frame(ui, |ui| {
                if buf.is_none() {
                    ui.colored_label(
                        YELLOW,
                        t(
                            "Universum ist keinem MIDI-Kanal zugeordnet – wird nicht gesendet.",
                            "Universe is not mapped to a MIDI channel – not sent.",
                        ),
                    );
                }
                let vfmt = st.prefs.value_fmt;
                egui::Grid::new("chans").striped(true).show(ui, |ui| {
                    let mut heads = vec![
                        "DMX",
                        t("Name", "Name"),
                        t("Typ", "Type"),
                        t("Fader · Wert · Sperre", "Fader · value · lock"),
                        t("Aktiver Bereich", "Active range"),
                        t("MIDI-Note", "MIDI note"),
                    ];
                    if st.test_armed {
                        heads.extend(["", "", "Test"]);
                    }
                    for h in heads {
                        ui.label(RichText::new(h).small().strong());
                    }
                    ui.end_row();
                    for (c, ch) in f.channels.iter().enumerate() {
                        let slot = f.slot(c);
                        ui.label(RichText::new(format!("{}", slot + 1)).monospace());
                        ui.label(ch.label.as_str());
                        // the type only when the name doesn't already say it
                        let kind = ch.kind.label();
                        if ch.label.trim().eq_ignore_ascii_case(kind) {
                            ui.label("");
                        } else {
                            ui.label(RichText::new(kind).weak());
                        }
                        match buf {
                            Some(b) => {
                                let ovr = shared.has_override(b, slot);
                                let locked = shared.is_locked(b, slot);
                                ui.horizontal(|ui| {
                                    // in test mode the fader writes a test-only value (red); otherwise an override (yellow)
                                    let test_v = if st.test_armed { st.test_set.get(&(i, c)).copied() } else { None };
                                    let mut v = test_v.unwrap_or_else(|| shared.raw_value(b, slot));
                                    let tint = if test_v.is_some() {
                                        Some(RED)
                                    } else if ovr || locked {
                                        Some(YELLOW)
                                    } else {
                                        None
                                    };
                                    if let Some(col) = tint {
                                        // the whole fader takes the colour: filled part, rail, knob and value box
                                        let vis = &mut ui.style_mut().visuals;
                                        vis.selection.bg_fill = col.gamma_multiply(0.85);
                                        vis.widgets.inactive.bg_fill = col.gamma_multiply(0.45);
                                        vis.widgets.inactive.weak_bg_fill = col.gamma_multiply(0.45);
                                        vis.widgets.hovered.bg_fill = col.gamma_multiply(0.6);
                                        vis.widgets.active.bg_fill = col.gamma_multiply(0.75);
                                        vis.widgets.inactive.fg_stroke.color = Color32::WHITE;
                                    }
                                    // every value box as wide as the widest value ("100 %", "255", "FF")
                                    let widest = match vfmt {
                                        1 => "100 %",
                                        2 => "FF",
                                        _ => "255",
                                    };
                                    let tw = ui.fonts(|f| {
                                        f.layout_no_wrap(widest.into(), egui::TextStyle::Body.resolve(ui.style()), Color32::WHITE).size().x
                                    });
                                    ui.spacing_mut().interact_size.x = tw + 2.0 * ui.spacing().button_padding.x + 4.0;
                                    let slider = egui::Slider::new(&mut v, 0..=255u8)
                                        .trailing_fill(true)
                                        .custom_formatter(move |x, _| value_text(x as u8, vfmt))
                                        .custom_parser(move |txt| value_parse(txt, vfmt));
                                    if ui.add(slider).changed() {
                                        if st.test_armed {
                                            st.test_set.insert((i, c), v);
                                        } else {
                                            shared.set_manual(b, slot, v);
                                        }
                                    }
                                    let lock = RichText::new(if locked { "🔒" } else { "🔓" })
                                        .color(if locked { YELLOW } else { Color32::from_gray(110) });
                                    if ui
                                        .add(skin::Key::new(lock).frame(false))
                                        .on_hover_text(if locked {
                                            t("Gesperrt: bleibt auch gegen MIDI stehen. Klick = entsperren.", "Locked: holds even against MIDI. Click = unlock.")
                                        } else {
                                            t("Sperren: der Wert bleibt auch gegen MIDI stehen", "Lock: the value holds even against MIDI")
                                        })
                                        .clicked()
                                    {
                                        shared.set_lock(b, slot, !locked);
                                    }
                                });
                            }
                            None => {
                                ui.label("–");
                            }
                        }
                        let out = vals[c];
                        // only channels with real ranges have an „active range“ (one 0–255 capability isn't one)
                        if ch.caps.len() > 1 {
                            ui.label(ch.cap_at(out).map(|cap| describe_cap(cap, out, bpm)).unwrap_or_default());
                        } else {
                            ui.label(RichText::new("–").weak());
                        }
                        let own_note = show.slot_note.contains_key(&(f.universe, slot));
                        let midi = RichText::new(match show.midi_for(f.universe, slot) {
                            Some((mc, n)) => format!("MIDI {} · {}", mc + 1, config::note_text(n, fmt)),
                            None => t("keine", "none").into(),
                        });
                        ui.label(if own_note { midi.color(YELLOW) } else { midi.weak() })
                            .on_hover_text(if own_note {
                                t("Eigene Note (im Patch festgelegt)", "Custom note (set in the patch)")
                            } else {
                                t("MIDI-Kanal · Note", "MIDI channel · note")
                            });
                        if st.test_armed {
                            // test columns at the right: 0, Max, and the tick for the device's test button
                            for (lbl, val) in [("0", 0u8), ("Max", 255u8)] {
                                let on = st.test_set.get(&(i, c)) == Some(&val);
                                let b = skin::Key::new(RichText::new(lbl).strong())
                                    .selected(on)
                                    .corner_radius(4.0);
                                if ui
                                    .add(b)
                                    .on_hover_text(t(
                                        "Testwert setzen (nur im Testmodus). Nochmal klicken = Testwert weg.",
                                        "Set a test value (test mode only). Click again = test value gone.",
                                    ))
                                    .clicked()
                                {
                                    if on {
                                        st.test_set.remove(&(i, c));
                                    } else {
                                        st.test_set.insert((i, c), val);
                                    }
                                }
                            }
                            ui.horizontal(|ui| {
                                let mut on = test_on(st, f, c);
                                let tcol = if on { RED } else { Color32::from_gray(140) };
                                if ui
                                    .checkbox(&mut on, RichText::new("Test").color(tcol))
                                    .on_hover_text(t(
                                        "Mit dem Test-Taster des Geräts auf 255 (sonst Ruhewert)",
                                        "255 with the device's test button (else rest value)",
                                    ))
                                    .changed()
                                {
                                    // the whole device goes into test.txt, so pin all its channels
                                    let cur: Vec<bool> = (0..f.channels.len()).map(|cc| test_on(st, f, cc)).collect();
                                    for (cc, v) in cur.into_iter().enumerate() {
                                        st.test_sel.insert((f.name.clone(), cc), v);
                                    }
                                    st.test_sel.insert((f.name.clone(), c), on);
                                    *sel_changed = true;
                                }
                                if st.test_set.contains_key(&(i, c))
                                    && ui
                                        .add(skin::Key::new(RichText::new("×").size(19.0)).small())
                                        .on_hover_text(t("Testwert entfernen", "Remove the test value"))
                                        .clicked()
                                {
                                    st.test_set.remove(&(i, c));
                                }
                            });
                        }
                        ui.end_row();

                        // strobe calculator: wanted frequency → DMX value / velocity
                        let strobe_caps: Vec<&Capability> = ch
                            .caps
                            .iter()
                            .filter(|k| matches!(k.effect, Effect::Strobe { .. }))
                            .collect();
                        if !strobe_caps.is_empty() {
                            let target = st.strobe_target.entry((i, c)).or_insert(8.0);
                            ui.label("");
                            ui.label(RichText::new(t("Wunschfrequenz", "Target frequency")).weak());
                            ui.horizontal(|ui| {
                                freq_drag(ui, target, bpm);
                                ui.label(RichText::new(format!("= {}", freq_text(*target, !bpm))).weak());
                            });
                            let hit = strobe_caps.iter().find_map(|k| k.value_for_hz(*target));
                            match hit {
                                Some(dmx) => {
                                    let vel = velocity_for(dmx);
                                    // velocity has only 128 steps → show the real frequency
                                    let dmx_from_vel = shared::to_dmx(vel as f32 / 127.0);
                                    let real = strobe_caps
                                        .iter()
                                        .find_map(|k| {
                                            k.strobe_hz(dmx_from_vel).filter(|_| k.cap_contains(dmx_from_vel))
                                        })
                                        .map(|hz| format!(" (≈ {})", freq_text(hz, bpm)))
                                        .unwrap_or_default();
                                    ui.label(format!("→ DMX {dmx}"));
                                    ui.label(RichText::new(format!("Velocity {vel}{real}")).strong());
                                    if let Some(b) = buf {
                                        if ui.add(skin::Key::new(t("setzen", "set"))).clicked() {
                                            if st.test_armed {
                                                st.test_set.insert((i, c), dmx);
                                            } else {
                                                shared.set_manual(b, slot, dmx);
                                            }
                                        }
                                    } else {
                                        ui.label("");
                                    }
                                }
                                None => {
                                    let (lo, hi) = strobe_caps.iter().fold((f32::MAX, 0f32), |(lo, hi), k| {
                                        match k.effect {
                                            Effect::Strobe { from, to, .. } => {
                                                (lo.min(from.min(to)), hi.max(from.max(to)))
                                            }
                                            _ => (lo, hi),
                                        }
                                    });
                                    ui.colored_label(
                                        YELLOW,
                                        tf!(
                                            "außerhalb ({}–{})",
                                            "out of range ({}–{})",
                                            freq_text(lo, bpm),
                                            freq_text(hi, bpm)
                                        ),
                                    );
                                    ui.label("");
                                    ui.label("");
                                }
                            }
                            ui.end_row();
                        }
                    }
                });
            }));
    });
}

// ---------------------------------------------------------------------------
// Patch
// ---------------------------------------------------------------------------

enum RowAction {
    Up(usize),
    Down(usize),
    Remove(usize),
}

/// Groups in the order they first appear; devices without a group last
fn group_order(patch: &[PatchEntry]) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    for e in patch {
        let g = e.group.trim().to_string();
        if !g.is_empty() && !v.contains(&g) {
            v.push(g);
        }
    }
    v.push(String::new());
    v
}

/// Lines of one group stand together, groups in the given order (stable inside a group)
fn sort_by_groups(patch: &mut [PatchEntry], order: &[String]) {
    patch.sort_by_key(|e| order.iter().position(|g| *g == e.group.trim()).unwrap_or(usize::MAX));
}

/// All groups in order: groups that have devices (patch order), then empty ones (group manager)
fn all_groups(patch: &[PatchEntry], extra: &[(String, u8)]) -> Vec<(String, u8)> {
    let mut v: Vec<(String, u8)> = Vec::new();
    for e in patch {
        let g = e.group.trim();
        if !g.is_empty() && !v.iter().any(|(x, _)| x == g) {
            v.push((g.to_string(), e.stage));
        }
    }
    for (g, p) in extra {
        if !v.iter().any(|(x, _)| x == g) {
            v.push((g.clone(), *p));
        }
    }
    v
}

/// A new group: named after the first free stage place and standing there („Vorne Mitte“ …),
/// so you see where it is; only when all places are taken „Neue Gruppe 2“ …
fn new_group(groups: &[(String, u8)]) -> (String, u8) {
    // front first, then rear, then middle; centre before the sides
    for p in [8u8, 7, 9, 2, 1, 3, 5, 4, 6] {
        let name = config::stage_label(p).to_string();
        if !groups.iter().any(|(g, q)| *q == p || *g == name) {
            return (name, p);
        }
    }
    let base = t("Neue Gruppe", "New group");
    let name = (1..)
        .map(|k| if k == 1 { base.to_string() } else { format!("{base} {k}") })
        .find(|n| !groups.iter().any(|(g, _)| g == n))
        .unwrap_or_default();
    (name, 0)
}

/// Is this group name just the label of a stage place (so it may follow the place)?
fn is_place_name(name: &str) -> bool {
    (1..=9u8).any(|p| config::STAGE_POS[p as usize - 1].1 == name || config::STAGE_POS[p as usize - 1].2 == name)
}

/// Put a patch line into a group: it takes the group's stage place, lines get sorted by group
fn set_line_group(st: &mut UiState, i: usize, g: &str) {
    let all = all_groups(&st.patch, &st.extra_groups);
    let place = all.iter().find(|(x, _)| x == g).map_or(0, |(_, p)| *p);
    if let Some(e) = st.patch.get_mut(i) {
        e.group = g.to_string();
        e.stage = place;
    }
    // a group that has a device now is no longer an „empty“ one
    st.extra_groups.retain(|(x, _)| st.patch.iter().all(|e| e.group.trim() != x));
    let order: Vec<String> = all.iter().map(|(x, _)| x.clone()).chain([String::new()]).collect();
    sort_by_groups(&mut st.patch, &order);
}

/// Group manager: create, rename, sort, delete groups and pick their stage place
fn groups_window(ctx: &egui::Context, st: &mut UiState) {
    if !st.groups_win {
        return;
    }
    let mut open = !ctx.input(|i| i.key_pressed(egui::Key::Escape));
    let all = all_groups(&st.patch, &st.extra_groups);
    let mut rename: Option<(String, String)> = None;
    let mut place: Option<(String, u8)> = None;
    let mut mv: Option<(usize, i32)> = None;
    let mut delete: Option<String> = None;
    let mut add = false;
    egui::Window::new(t("Gruppen", "Groups"))
        .id(egui::Id::new("groupswin"))
        .open(&mut open)
        .default_width(560.0)
        .collapsible(false)
        .show(ctx, |ui| {
            ui.label(
                RichText::new(t(
                    "Gruppen ordnen Patch, Live und Bühnenansicht. Ein Gerät kommt über die Spalte „Gruppe“ im Patch hinein.",
                    "Groups order the patch, Live and the stage view. A device goes in via the “Group” column in the patch.",
                ))
                .weak(),
            );
            ui.add_space(6.0);
            if all.is_empty() {
                ui.label(t("Noch keine Gruppen.", "No groups yet."));
            }
            egui::Grid::new("groupsgrid").num_columns(5).spacing([10.0, 6.0]).striped(true).show(ui, |ui| {
                if !all.is_empty() {
                    for h in [t("Name", "Name"), t("Bühnenplatz", "Stage place"), t("Geräte", "Devices"), t("Reihenf.", "Order"), ""] {
                        ui.label(RichText::new(h).strong().color(head_text()));
                    }
                    ui.end_row();
                }
                for (k, (g, p)) in all.iter().enumerate() {
                    let mut name = g.clone();
                    let r = ui
                        .add_sized([200.0, 22.0], egui::TextEdit::singleline(&mut name).id(egui::Id::new(("grpmgr", k))))
                        .on_hover_text(t("Eigener Name – sonst heißt die Gruppe wie ihr Bühnenplatz", "Your own name – otherwise the group is named after its stage place"));
                    // rename when typing is done (the name is the key of the group)
                    if r.lost_focus() && name.trim() != g && !name.trim().is_empty() {
                        rename = Some((g.clone(), name.trim().to_string()));
                    }
                    let mut sel = *p;
                    egui::ComboBox::from_id_salt(("grpmgrstage", k))
                        .selected_text(if sel == 0 { "–".to_string() } else { config::stage_label(sel).to_string() })
                        .width(130.0)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut sel, 0, "–");
                            for q in 1..=9u8 {
                                ui.selectable_value(&mut sel, q, config::stage_label(q));
                            }
                        });
                    if sel != *p {
                        place = Some((g.clone(), sel));
                        // a group still named after its place follows the new place
                        let new_name = config::stage_label(sel).to_string();
                        if sel > 0 && is_place_name(g) && !all.iter().any(|(x, _)| *x == new_name) {
                            rename = Some((g.clone(), new_name));
                        }
                    }
                    let count = st.patch.iter().filter(|e| e.group.trim() == g).map(|e| e.count.max(1)).sum::<usize>();
                    ui.label(if count == 0 { RichText::new(t("leer", "empty")).weak() } else { RichText::new(count.to_string()) });
                    ui.horizontal(|ui| {
                        if ui.add_enabled(k > 0, skin::Key::new("⏶")).clicked() {
                            mv = Some((k, -1));
                        }
                        if ui.add_enabled(k + 1 < all.len(), skin::Key::new("⏷")).clicked() {
                            mv = Some((k, 1));
                        }
                    });
                    if ui
                        .add(skin::Key::new(t("Löschen", "Delete")))
                        .on_hover_text(t("Die Gruppe verschwindet, ihre Geräte bleiben (ohne Gruppe)", "The group goes, its devices stay (without a group)"))
                        .clicked()
                    {
                        delete = Some(g.clone());
                    }
                    ui.end_row();
                }
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                add = ui.add(skin::Key::new(t("+ Neue Gruppe", "+ New group"))).clicked();
                if !st.extra_groups.is_empty() {
                    ui.label(
                        RichText::new(t(
                            "Leere Gruppen werden erst gespeichert, wenn ein Gerät darin ist.",
                            "Empty groups are saved once a device is in them.",
                        ))
                        .small()
                        .color(INFO),
                    );
                }
            });
        });
    if add {
        st.extra_groups.push(new_group(&all));
    }
    if let Some((g, q)) = place {
        for e in st.patch.iter_mut().filter(|e| e.group.trim() == g) {
            e.stage = q;
        }
        for x in st.extra_groups.iter_mut().filter(|(x, _)| *x == g) {
            x.1 = q;
        }
    }
    if let Some((old, new)) = rename {
        // a name that already exists: the two groups become one
        for e in st.patch.iter_mut().filter(|e| e.group.trim() == old) {
            e.group = new.clone();
        }
        for x in st.extra_groups.iter_mut().filter(|(x, _)| *x == old) {
            x.0 = new.clone();
        }
        st.extra_groups.retain(|(x, _)| st.patch.iter().all(|e| e.group.trim() != x));
        st.extra_groups.dedup_by(|a, b| a.0 == b.0);
    }
    if let Some((k, dir)) = mv {
        let mut order: Vec<String> = all.iter().map(|(x, _)| x.clone()).collect();
        let q = k as i32 + dir;
        if q >= 0 && (q as usize) < order.len() {
            order.swap(k, q as usize);
        }
        st.extra_groups.sort_by_key(|(x, _)| order.iter().position(|o| o == x).unwrap_or(usize::MAX));
        order.push(String::new());
        sort_by_groups(&mut st.patch, &order);
    }
    if let Some(g) = delete {
        for e in st.patch.iter_mut().filter(|e| e.group.trim() == g) {
            e.group.clear();
            e.stage = 0;
        }
        st.extra_groups.retain(|(x, _)| *x != g);
        let order = group_order(&st.patch);
        sort_by_groups(&mut st.patch, &order);
    }
    if !open {
        st.groups_win = false;
    }
}

/// Short source tag for a fixture type in lists
fn type_src(ti: &TypeInfo) -> &'static str {
    if ti.embedded {
        t("Kopie im Patch", "copy in patch")
    } else if ti.from_library {
        t("Bibliothek", "Library")
    } else if ti.template {
        t("Vorlage", "Template")
    } else if ti.is_qxf {
        "QLC+"
    } else {
        t("eigene", "yours")
    }
}

fn patch_display_name(name: &str) -> String {
    if name.is_empty() {
        t("Standard", "Default").to_string()
    } else {
        name.to_string()
    }
}

/// "Patch: name" for the header – just the name, no file ending. A name that carries another
/// ending (an old .txt …) shows in yellow with a hint: it is not a .dmxpatch yet.
fn patch_label(ui: &mut egui::Ui, name: &str) {
    let ext = std::path::Path::new(name).extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase());
    // only real file endings count – a name like "Tour.v2" is just a name
    let odd = ext.as_deref().is_some_and(|e| ["txt", "patch", "qxw", "csv", "json", "xml", "ini", "cfg"].contains(&e));
    let shown = if odd { std::path::Path::new(name).file_stem().and_then(|s| s.to_str()).unwrap_or(name).to_string() } else { patch_display_name(name) };
    let r = ui.label(RichText::new(tf!("Patch: {}", "Patch: {}", shown)).strong().color(if odd { YELLOW } else { ui.visuals().strong_text_color() }));
    if odd {
        r.on_hover_text(tf!(
            "Achtung: „{}“ ist noch kein .{} – im Patch-Tab neu speichern, dann passt es.",
            "Careful: “{}” is not a .{} yet – save it again in the Patch tab and it fits.",
            name,
            config::PATCH_EXT
        ));
    }
}

/// Make another patch the active one of this plugin instance
fn switch_patch(params: &BridgeParams, shared: &Shared, name: &str) {
    if let Ok(mut g) = params.patch_name.write() {
        *g = name.to_string();
    }
    shared.reload_request.store(true, Relaxed);
}

/// Patch files: choose, create, save as, rename, delete
fn patch_files(ui: &mut egui::Ui, show: &Show, params: &BridgeParams, shared: &Shared, st: &mut UiState) {
    let dirty = st.patch != st.patch_base || st.groups != st.groups_base;
    let now = ui.input(|i| i.time);
    if st.patch_list_t == 0.0 || now - st.patch_list_t > 2.0 {
        st.patch_list = config::list_patches(&show.dir);
        st.patch_list_t = now.max(0.001);
    }
    let active = show.patch_name.clone();
    let mut result: Option<Result<String, String>> = None;

    egui::Frame::group(ui.style()).fill(ui.visuals().faint_bg_color).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(t("Patch:", "Patch:")).strong());
            let mut pick: Option<String> = None;
            let r = ui.add_enabled_ui(!dirty, |ui| {
                egui::ComboBox::from_id_salt("patchsel")
                    .selected_text(patch_display_name(&active))
                    .width(240.0)
                    .show_ui(ui, |ui| {
                        if ui.selectable_label(active.is_empty(), patch_display_name("")).clicked() {
                            pick = Some(String::new());
                        }
                        for n in &st.patch_list {
                            if ui.selectable_label(*n == active, n.as_str()).clicked() {
                                pick = Some(n.clone());
                            }
                        }
                    });
            });
            if dirty {
                let _ = r.response.on_hover_text(t(
                    "Erst die Änderungen speichern oder verwerfen.",
                    "Save or discard your changes first.",
                ));
            }
            if let Some(n) = pick {
                if n != active {
                    switch_patch(params, shared, &n);
                    st.patch_confirm_delete = false;
                }
            }
            ui.label(RichText::new(show.patch_file.as_str()).weak().monospace());
            // saving belongs right next to the active patch
            ui.separator();
            // unsaved changes make the save button stand out
            let save_btn = if dirty {
                skin::Key::new(RichText::new(t("Speichern", "Save")).strong().color(Color32::BLACK)).fill(YELLOW)
            } else {
                skin::Key::new(t("Speichern", "Save"))
            };
            // Ctrl+S (Cmd+S on a Mac) saves too
            let ctrl_s = dirty && ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::S));
            if ui.add_enabled(dirty, save_btn).on_hover_text(t("Strg+S", "Ctrl+S")).clicked() || ctrl_s {
                let file = show.patch_file.clone();
                let r = config::write_patch(&show.dir, &config::patch_path(&show.dir, &show.patch_name), &st.patch, &st.groups)
                    .map(|_| tf!("{file} gespeichert", "{file} saved"));
                if r.is_ok() {
                    st.patch_base = st.patch.clone();
                    st.groups_base = st.groups.clone();
                }
                result = Some(r);
            }
            if ui
                .add_enabled(dirty, skin::Key::new(t("Änderungen verwerfen", "Discard changes")))
                .clicked()
            {
                st.patch = show.patch.clone();
                st.patch_base = show.patch.clone();
                st.groups = show.groups.clone();
                st.groups_base = show.groups.clone();
            }
            if dirty {
                ui.colored_label(YELLOW, t("⚠ ungespeicherte Änderungen", "⚠ unsaved changes"));
                if st.draft_restored {
                    ui.colored_label(INFO, t("(vom letzten Mal wiederhergestellt)", "(restored from last time)")).on_hover_text(t(
                        "Das Plugin wurde mit ungespeicherten Änderungen geschlossen. Sie sind wieder da – speichern oder verwerfen.",
                        "The plugin was closed with unsaved changes. They are back – save or discard them.",
                    ));
                }
            } else {
                st.draft_restored = false;
            }
            // everything else about the patch file sits behind ⋯
            ui.menu_button(t("⋯ Patch-Datei", "⋯ Patch file"), |ui| {
                ui.set_min_width(240.0);
            ui.add(
                egui::TextEdit::singleline(&mut st.patch_new_name)
                    .hint_text(t("Name, z. B. „Tour 2027“", "name, e.g. “Tour 2027”"))
                    .desired_width(180.0),
            );
            let has_name = !config::sanitize_patch_name(&st.patch_new_name).is_empty();
            if ui
                .add_enabled(has_name && !dirty, skin::Key::new(t("Neu (leer)", "New (empty)")))
                .on_hover_text(t("Legt einen leeren Patch an und aktiviert ihn.", "Creates an empty patch and makes it active."))
                .clicked()
            {
                result = Some(config::create_patch(&show.dir, &st.patch_new_name, &[], &[]).map(|n| {
                    switch_patch(params, shared, &n);
                    tf!("Patch „{n}“ angelegt", "Patch “{n}” created")
                }));
            }
            if ui
                .add_enabled(has_name, skin::Key::new(t("Speichern unter …", "Save as …")))
                .on_hover_text(t(
                    "Speichert die aktuelle Liste (auch ungespeicherte Änderungen) als neuen Patch und aktiviert ihn.",
                    "Saves the current list (including unsaved changes) as a new patch and makes it active.",
                ))
                .on_disabled_hover_text(t(
                    "Erst links einen Namen für den neuen Patch eingeben.",
                    "Type a name for the new patch in the field on the left first.",
                ))
                .clicked()
            {
                let entries = st.patch.clone();
                let groups = st.groups.clone();
                result = Some(config::create_patch(&show.dir, &st.patch_new_name, &entries, &groups).map(|n| {
                    st.patch_base = entries.clone();
                    st.groups_base = groups.clone();
                    switch_patch(params, shared, &n);
                    tf!("Gespeichert als „{n}“", "Saved as “{n}”")
                }));
            }
            if ui
                .add_enabled(
                    has_name && !active.is_empty() && !dirty,
                    skin::Key::new(t("Umbenennen", "Rename")),
                )
                .on_hover_text(t("Benennt den aktiven Patch um.", "Renames the active patch."))
                .on_disabled_hover_text(if dirty {
                    t("Erst speichern oder verwerfen.", "Save or discard first.")
                } else {
                    t("Erst links den neuen Namen eingeben.", "Type the new name in the field on the left first.")
                })
                .clicked()
            {
                result = Some(config::rename_patch(&show.dir, &active, &st.patch_new_name).map(|n| {
                    switch_patch(params, shared, &n);
                    tf!("Umbenannt in „{n}“", "Renamed to “{n}”")
                }));
            }

            if !active.is_empty() {
                ui.separator();
                if !st.patch_confirm_delete {
                    if ui.add(skin::Key::new(t("Löschen …", "Delete …"))).clicked() {
                        st.patch_confirm_delete = true;
                    }
                } else {
                    ui.colored_label(RED, tf!("„{active}“ wirklich löschen?", "Really delete “{active}”?"));
                    if ui.add(skin::Key::new(t("Ja, löschen", "Yes, delete"))).clicked() {
                        st.patch_confirm_delete = false;
                        result = Some(config::delete_patch(&show.dir, &active).map(|_| {
                            st.patch = Vec::new();
                            st.patch_base = Vec::new();
                            st.groups = Vec::new();
                            st.groups_base = Vec::new();
                            switch_patch(params, shared, "");
                            tf!("Patch „{active}“ gelöscht", "Patch “{active}” deleted")
                        }));
                    }
                    if ui.add(skin::Key::new(t("Abbrechen", "Cancel"))).clicked() {
                        st.patch_confirm_delete = false;
                    }
                }
            }
            ui.separator();
            if ui
                .add(skin::Key::new(t("Ordner öffnen", "Open folder")))
                .on_hover_text(t("Zeigt den Ordner mit den Patch-Dateien.", "Shows the folder with the patch files."))
                .clicked()
            {
                let d = show.dir.join(config::PATCH_DIR);
                let _ = std::fs::create_dir_all(&d);
                open_path(&d);
            }
                if result.is_some() {
                    ui.close_menu();
                }
                ui.separator();
                if ui
                    .add(skin::Key::new(t("Aus QLC+ importieren …", "Import from QLC+ …")))
                    .on_hover_text(t(
                        "Liest ein QLC+-Projekt (.qxw) und legt daraus einen neuen eigenen Patch an. Die .qxw bleibt unverändert.",
                        "Reads a QLC+ project (.qxw) and makes a new patch of your own from it. The .qxw stays untouched.",
                    ))
                    .clicked()
                {
                    st.qlc_win = true;
                    ui.close_menu();
                }
            });
        });
        hint(ui, t("Welcher Patch aktiv ist, speichert jede Plugin-Instanz im DAW-Projekt.", "Each plugin instance remembers its active patch in the DAW project."));
    });
    if st.qlc_win {
        let mut open = true;
        egui::Window::new(t("Aus QLC+ importieren – als neuer eigener Patch", "Import from QLC+ – as a new patch of your own"))
            .id(egui::Id::new("qlcwin"))
            .open(&mut open)
            .default_size([640.0, 420.0])
            .collapsible(false)
            .show(ui.ctx(), |ui| {
                qlc_import_ui(ui, show, params, shared, st, dirty, &mut result);
            });
        st.qlc_win = open;
    }

    if let Some(r) = result {
        if r.is_ok() {
            st.patch_new_name.clear();
        }
        st.patch_list_t = 0.0;
        report(st, shared, r);
    }
}

/// Channel names of a patch line (in the chosen mode)
fn line_channels(show: &Show, e: &PatchEntry) -> Vec<String> {
    show.type_info(&e.fixture)
        .and_then(|ti| config::pick_mode(&ti.ft, e.mode.as_deref()))
        .map(|m| {
            m.channels
                .iter()
                .map(|c| {
                    if c.label.trim().is_empty() {
                        c.kind.label().to_string()
                    } else {
                        c.label.clone()
                    }
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Devices of one patch line (amount > 1): each with its own name (e.g. Stage Left) and,
/// if wanted, its own start address – kept in the patch
fn instance_editor(ui: &mut egui::Ui, show: &Show, e: &mut PatchEntry, id: usize) {
    let n = e.count.max(1);
    let len = show.entry_channels(e).max(1);
    // only grow the lists when something is actually set, so opening a row does not mark the
    // patch as changed
    let label_of = |e: &PatchEntry, k: usize| e.labels.get(k).cloned().unwrap_or_default();
    let addr_of = |e: &PatchEntry, k: usize| e.addresses.get(k).copied().flatten();
    ui.label(RichText::new(t("Geräte dieser Zeile – Name und Adresse je Gerät", "Devices of this line – name and address of each")).strong());
    egui::Grid::new(("instgrid", id)).striped(true).num_columns(4).show(ui, |ui| {
        ui.label(RichText::new("#").strong());
        ui.label(RichText::new(t("Name", "Name")).strong());
        ui.label(RichText::new(t("Eigene Adresse", "Own address")).strong());
        ui.label(RichText::new("DMX").strong());
        ui.end_row();
        for k in 0..n {
            ui.label((k + 1).to_string());
            let default = format!("{} {}", e.name, k + 1);
            let mut label = label_of(e, k);
            if ui.add(egui::TextEdit::singleline(&mut label).hint_text(default).desired_width(180.0)).changed() {
                if e.labels.len() <= k {
                    e.labels.resize(k + 1, String::new());
                }
                e.labels[k] = label;
            }
            ui.horizontal(|ui| {
                let auto_addr = {
                    let step = e.spacing.unwrap_or(len);
                    // where it would sit without an own address
                    let prev = (0..k).rev().find_map(|j| addr_of(e, j).map(|a| (j, a as usize)));
                    match prev {
                        Some((j, a)) => a + (k - j) * step,
                        None => e.address as usize + k * step,
                    }
                };
                let mut own = addr_of(e, k).is_some();
                if ui
                    .checkbox(&mut own, "")
                    .on_hover_text(t(
                        "An: dieses Gerät hat eine eigene Startadresse. Aus: es sitzt direkt hinter dem vorigen.",
                        "On: this device has its own start address. Off: it sits right after the previous one.",
                    ))
                    .changed()
                {
                    if e.addresses.len() <= k {
                        e.addresses.resize(k + 1, None);
                    }
                    e.addresses[k] = own.then(|| auto_addr.clamp(1, config::DMX_SIZE) as u16);
                }
                match addr_of(e, k) {
                    Some(mut a) => {
                        if ui.add(egui::DragValue::new(&mut a).range(1..=config::DMX_SIZE as u16)).changed() {
                            e.addresses[k] = Some(a);
                        }
                    }
                    None => {
                        ui.label(RichText::new(auto_addr.to_string()).weak());
                    }
                }
            });
            let (start, _) = show.instance_start(e, k);
            let end = start + len;
            let txt = format!("{}–{}", start + 1, end);
            if end > config::DMX_SIZE {
                ui.colored_label(RED, txt);
            } else {
                ui.label(RichText::new(txt).weak());
            }
            ui.end_row();
        }
    });
}

/// Channels of one patch line as a matrix (rows = channels, columns = devices) with the note
/// that drives each of them – shown when a device row is expanded. With „Eigene Belegung“ each
/// note can be set by hand; own notes are yellow.
fn channel_matrix(ui: &mut egui::Ui, show: &Show, e: &mut PatchEntry, fmt: NoteFmt, id: usize, editing: &mut bool) {
    let names = line_channels(show, e);
    if names.is_empty() {
        ui.label(RichText::new(t("Keine Kanäle (Fixture fehlt?)", "No channels (fixture missing?)")).weak());
        return;
    }
    let n = e.count.max(1);
    const MAX_COLS: usize = 16;
    let cols = n.min(MAX_COLS);
    let note_txt = |nn: u8| match fmt {
        NoteFmt::Number => nn.to_string(),
        NoteFmt::Name => config::note_name(nn),
        NoteFmt::Both => format!("{nn} {}", config::note_name(nn)),
    };
    // the note that follows from the address and the MIDI mapping
    let default_of = |e: &PatchEntry, k: usize, ci: usize| show.default_midi_for(e.universe, show.instance_start(e, k).0 + ci);
    let midi_of = |e: &PatchEntry, k: usize, ci: usize| e.note_override(k, ci).or_else(|| default_of(e, k, ci));
    let mut chans: Vec<u8> = Vec::new();
    let mut unmapped = false;
    for k in 0..cols {
        for ci in 0..names.len() {
            match midi_of(e, k, ci) {
                Some((c, _)) if !chans.contains(&c) => chans.push(c),
                Some(_) => {}
                None => unmapped = true,
            }
        }
    }
    let one = chans.len() == 1;
    ui.horizontal_wrapped(|ui| {
        if one {
            ui.label(RichText::new(tf!("MIDI-Kanal {}", "MIDI channel {}", chans[0] + 1)).strong().color(INFO));
            ui.label(RichText::new(t("– MIDI-Note je Kanal und Gerät", "– MIDI note per channel and device")).weak());
        } else if !chans.is_empty() {
            ui.label(RichText::new(t("Mehrere MIDI-Kanäle: „MIDI 2·40“ = MIDI-Kanal 2, Note 40", "Several MIDI channels: “MIDI 2·40” = MIDI channel 2, note 40")).weak());
        }
        if unmapped {
            ui.colored_label(YELLOW, t("„–“ = keinem MIDI-Kanal zugeordnet (Einstellungen)", "“–” = not mapped to a MIDI channel (Settings)"));
        }
        ui.separator();
        let b = skin::Key::new(t("Eigene Belegung", "Custom notes")).selected(*editing);
        if helped(
            ui.add(b),
            "Noten einzelner Kanäle selbst festlegen. Eine Note, die du hier vergibst, steuert nur noch diesen Kanal.",
            "Set the notes of single channels yourself. A note you give out here drives only this channel from then on.",
        )
        .clicked()
        {
            *editing = !*editing;
        }
        if !e.notes.is_empty() {
            ui.colored_label(YELLOW, tf!("{} eigene Noten", "{} custom notes", e.notes.len()));
            if ui.add(skin::Key::new(t("alle zurücksetzen", "reset all")).small()).clicked() {
                e.notes.clear();
            }
        }
    });
    let mut set: Option<(usize, usize, Option<(u8, u8)>)> = None;
    egui::ScrollArea::horizontal().id_salt(("chm", id)).show(ui, |ui| {
        egui::Grid::new(("chgrid", id)).striped(true).num_columns(2 + 2 * cols).min_col_width(26.0).show(ui, |ui| {
            // several devices: their names above their two columns
            if n > 1 {
                ui.label("");
                ui.label("");
                for k in 0..cols {
                    ui.label(RichText::new(e.instance_name(k)).strong().color(head_text()));
                    ui.label("");
                }
                ui.end_row();
            }
            ui.label(RichText::new("#").strong().color(head_text()));
            ui.label(RichText::new(t("Funktion", "Function")).strong().color(head_text()));
            for _ in 0..cols {
                ui.label(RichText::new(t("MIDI-Kanal", "MIDI channel")).strong().color(head_text()));
                ui.label(RichText::new(t("MIDI-Note", "MIDI note")).strong().color(head_text()));
            }
            ui.end_row();
            for (ci, name) in names.iter().enumerate() {
                ui.label((ci + 1).to_string());
                ui.label(name.as_str());
                for k in 0..cols {
                    let own = e.note_override(k, ci);
                    let def = default_of(e, k, ci);
                    if *editing {
                        let (c, mut nn) = own.or(def).unwrap_or((0, 0));
                        let mut c1 = c + 1;
                        let a = ui
                            .scope(|ui| {
                                if own.is_some() {
                                    tint_widgets(ui, YELLOW);
                                }
                                ui.add(egui::DragValue::new(&mut c1).range(1..=16).prefix("MIDI ")).on_hover_text(t("MIDI-Kanal", "MIDI channel")).changed()
                            })
                            .inner;
                        let b2 = ui
                            .scope(|ui| {
                                if own.is_some() {
                                    tint_widgets(ui, YELLOW);
                                }
                                ui.add(egui::DragValue::new(&mut nn).range(0..=127)).on_hover_text(t("Note", "Note")).changed()
                            })
                            .inner;
                        if a || b2 {
                            let c = c1 - 1;
                            set = Some((k, ci, if Some((c, nn)) == def { None } else { Some((c, nn)) }));
                        }
                    } else {
                        let m = own.or(def);
                        let col = |txt: String| {
                            let r = RichText::new(txt).monospace();
                            if own.is_some() {
                                r.color(YELLOW).strong()
                            } else {
                                r
                            }
                        };
                        let r1 = ui.label(col(m.map_or("–".into(), |(c, _)| format!("MIDI {}", c + 1))));
                        let r2 = ui.label(col(m.map_or("–".into(), |(_, nn)| note_txt(nn))));
                        if own.is_some() {
                            let tip = match def {
                                Some((dc, dn)) => tf!("Eigene Note – sonst wäre es MIDI {}·{}", "Custom note – otherwise MIDI {}·{}", dc + 1, dn),
                                None => t("Eigene Note", "Custom note").to_string(),
                            };
                            r1.on_hover_text(tip.clone());
                            r2.on_hover_text(tip);
                        }
                    }
                }
                ui.end_row();
            }
        });
    });
    if let Some((k, ci, v)) = set {
        e.notes.retain(|o| !(o.device as usize == k && o.channel as usize == ci));
        if let Some((c, nn)) = v {
            e.notes.push(config::NoteOverride { device: k as u16, channel: ci as u16, midi_ch: c, note: nn });
            e.notes.sort_by_key(|o| (o.device, o.channel));
        }
    }
    if n > MAX_COLS {
        ui.label(RichText::new(tf!("… und {} weitere Geräte (gleiches Muster)", "… and {} more devices (same pattern)", n - MAX_COLS)).weak());
    }
}

/// One row of the address plan
struct PlanRow {
    name: String,
    universe: u16,
    output: String,
    address: u16,
    len: usize,
    midi: String,
    problem: bool,
}

fn plan_rows(show: &Show) -> Vec<PlanRow> {
    let mut used: std::collections::HashMap<(u16, usize), usize> = std::collections::HashMap::new();
    for f in &show.fixtures {
        for c in 0..f.channels.len() {
            *used.entry((f.universe, f.slot(c))).or_default() += 1;
        }
    }
    show.fixtures
        .iter()
        .map(|f| {
            let len = f.channels.len();
            let first = f.address as usize - 1;
            let overlap = (0..len).any(|c| used.get(&(f.universe, f.slot(c))).copied().unwrap_or(0) > 1);
            let midi = match (show.midi_for(f.universe, first), show.midi_for(f.universe, first + len.max(1) - 1)) {
                (Some((ch, n)), Some((ch2, n2))) if ch == ch2 => format!("MIDI {} · N{n}–{n2}", ch + 1),
                (Some((ch, n)), _) => tf!("MIDI {} · ab N{n} …", "MIDI {} · from N{n} …", ch + 1),
                _ => t("kein MIDI-Kanal", "no MIDI channel").into(),
            };
            PlanRow {
                name: f.name.clone(),
                universe: f.universe,
                output: config::outputs_for(&show.outputs, f.universe)
                    .iter()
                    .map(|k| k.label())
                    .collect::<Vec<_>>()
                    .join(", "),
                address: f.address,
                len,
                midi,
                problem: overlap || first + len > 512,
            }
        })
        .collect()
}

/// DIP switches 1–9 like on the fixture: lever up = ON (yellow), switch number on the lever
fn dip_switches(ui: &mut egui::Ui, a: u16) {
    let w = 17.0;
    let h = 26.0;
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(9.0 * w + 2.0, h), egui::Sense::hover());
    let p = ui.painter();
    let body_col = Color32::from_rgb(0x2B, 0x35, 0x42);
    for b in 0..9 {
        let on = (a >> b) & 1 == 1;
        let x = rect.min.x + 1.0 + b as f32 * w;
        let body = egui::Rect::from_min_size(egui::pos2(x, rect.min.y), egui::vec2(w - 3.0, h));
        p.rect_filled(body, 2.0, body_col);
        let lever_h = h / 2.0 - 1.0;
        let lever = if on {
            egui::Rect::from_min_size(body.min + egui::vec2(1.0, 1.0), egui::vec2(w - 5.0, lever_h))
        } else {
            egui::Rect::from_min_size(body.min + egui::vec2(1.0, h / 2.0), egui::vec2(w - 5.0, lever_h))
        };
        p.rect_filled(lever, 1.5, if on { YELLOW } else { Color32::from_gray(95) });
        p.text(
            lever.center(),
            egui::Align2::CENTER_CENTER,
            (b + 1).to_string(),
            egui::FontId::monospace(10.0),
            if on { Color32::BLACK } else { Color32::from_gray(225) },
        );
    }
    let _ = resp.on_hover_text(tf!(
        "Adresse {a}: Schalter {} auf ON (Hebel oben), alle anderen aus.",
        "Address {a}: switches {} ON (lever up), all others off.",
        dip_list(a)
    ));
}

/// "1, 4" – switches that are on
fn dip_list(a: u16) -> String {
    let v: Vec<String> = (0..9).filter(|b| (a >> b) & 1 == 1).map(|b| (b + 1).to_string()).collect();
    if v.is_empty() {
        "–".into()
    } else {
        v.join(", ")
    }
}

/// The same as SVG for the printed plan (SVG prints even without "background graphics")
fn dip_svg(a: u16) -> String {
    let mut s = String::from(
        "<svg class=\"dip\" viewBox=\"0 0 150 38\" width=\"150\" height=\"38\" xmlns=\"http://www.w3.org/2000/svg\">\
         <text x=\"0\" y=\"7\" font-size=\"7\" font-weight=\"bold\" font-family=\"Arial\">ON</text>",
    );
    for b in 0..9u16 {
        let on = (a >> b) & 1 == 1;
        let x = 14 + b * 15;
        let ly = if on { 1 } else { 18 };
        s.push_str(&format!(
            "<rect x=\"{x}\" y=\"0.5\" width=\"14\" height=\"35\" rx=\"1.5\" fill=\"#fff\" stroke=\"#000\" stroke-width=\"1\"/>\
             <rect x=\"{}\" y=\"{}\" width=\"11\" height=\"16\" rx=\"1\" fill=\"{}\" stroke=\"#000\" stroke-width=\"0.8\"/>\
             <text x=\"{}\" y=\"{}\" font-size=\"9\" font-family=\"Arial\" font-weight=\"bold\" text-anchor=\"middle\" fill=\"{}\">{}</text>",
            f32::from(x) + 1.5,
            ly as f32 + 0.5,
            if on { "#000" } else { "#fff" },
            x + 7,
            ly + 12,
            if on { "#fff" } else { "#000" },
            b + 1
        ));
    }
    s.push_str("</svg>");
    s
}

fn plan_text(rows: &[PlanRow]) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "{}\t{}\t{}\t{}\t{}\n",
        t("Gerät", "Device"),
        "Uni.",
        t("Startadresse (DMX-Kanäle)", "Start address (DMX channels)"),
        t("DIP an", "DIP on"),
        "MIDI"
    ));
    for r in rows {
        out.push_str(&format!(
            "{}\t{} ({})\t{} ({}–{})\t{}\t{}\n",
            r.name,
            r.universe,
            r.output,
            r.address,
            r.address,
            r.address as usize + r.len.max(1) - 1,
            dip_list(r.address),
            r.midi
        ));
    }
    out
}

fn plan_html(rows: &[PlanRow], patch: &str) -> String {
    let esc = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let mut body = String::new();
    for r in rows {
        body.push_str(&format!(
            "<tr{}><td>{}</td><td>{} · {}</td><td><span class=\"big\">{}</span><span class=\"rest\">–{}</span></td>\
             <td>{}<div class=\"on\">ON: <b>{}</b></div></td><td>{}</td></tr>\n",
            if r.problem { " class=\"bad\"" } else { "" },
            esc(&r.name),
            r.universe,
            esc(&r.output),
            r.address,
            r.address as usize + r.len.max(1) - 1,
            dip_svg(r.address),
            dip_list(r.address),
            esc(&r.midi)
        ));
    }
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>{title}</title><style>\
         @page{{size:A4 portrait;margin:12mm}}\
         *{{box-sizing:border-box;-webkit-print-color-adjust:exact;print-color-adjust:exact}}\
         body{{font-family:Arial,Helvetica,sans-serif;font-size:10.5pt;margin:0 auto;max-width:186mm;padding:8mm 0}}\
         @media print{{body{{padding:0;max-width:none}}}}\
         h1{{font-size:18pt;margin:0 0 2mm}}p{{margin:0 0 4mm}}\
         table{{border-collapse:collapse;width:100%;table-layout:fixed}}\
         th,td{{border:1px solid #888;padding:4px 5px;text-align:left;vertical-align:middle;overflow-wrap:anywhere}}\
         th{{background:#eee}}tr{{page-break-inside:avoid}}thead{{display:table-header-group}}\
         col.c1{{width:24%}}col.c2{{width:16%}}col.c3{{width:14%}}col.c4{{width:30%}}col.c5{{width:16%}}\
         .big{{font-size:16pt;font-weight:bold}}.rest{{color:#555}}.dip{{display:block}}.on{{font-size:9pt;margin-top:1mm}}\
         .legend{{font-size:9.5pt;border:1px solid #888;padding:2mm 3mm}}.bad td{{color:#c00}}</style></head><body>\
         <h1>{title}</h1><p>{patch}</p><p class=\"legend\">{legend}</p>\
         <table><colgroup><col class=\"c1\"><col class=\"c2\"><col class=\"c3\"><col class=\"c4\"><col class=\"c5\"></colgroup>\
         <thead><tr><th>{h1}</th><th>{h2}</th><th>{h3}</th><th>{h4}</th><th>MIDI</th></tr></thead><tbody>\n{body}</tbody></table>\
         <script>window.onload=function(){{window.print()}}</script></body></html>",
        title = t("Adress-Plan", "Address plan"),
        patch = esc(patch),
        legend = t(
            "<b>Große Zahl</b> = Startadresse, die du am Display der Lampe einstellst. \
             Lampen mit DIP-Schaltern: <b>schwarzer Hebel oben = ON</b>, Schalter 1 links; Schalter 10 (falls vorhanden) bleibt aus, \
             außer die Anleitung sagt etwas anderes.",
            "<b>Big number</b> = start address to set on the fixture's display. \
             Fixtures with DIP switches: <b>black lever up = ON</b>, switch 1 on the left; switch 10 (if present) stays off \
             unless the manual says otherwise.",
        ),
        h1 = t("Gerät", "Device"),
        h2 = t("Uni. · Ausgang", "Uni. · output"),
        h3 = t("Adresse", "Address"),
        h4 = t("DIP-Schalter", "DIP switches"),
    )
}

/// Address plan: what to set on each fixture – display address and DIP switches side by side
fn address_plan(ui: &mut egui::Ui, show: &Show, _params: &BridgeParams, st: &mut UiState) {
    if !st.plan_open {
        return;
    }
    let mut open = !ui.input(|i| i.key_pressed(egui::Key::Escape));
    egui::Window::new(t(
        "Adress-Plan – was an jeder Lampe einzustellen ist",
        "Address plan – what to set on each device",
    ))
    .id(egui::Id::new("addrplan"))
    .open(&mut open)
    .default_size([780.0, 560.0])
    .vscroll(true)
    .collapsible(false)
    .show(ui.ctx(), |ui| {
        let rows = plan_rows(show);
        ui.horizontal_wrapped(|ui| {
            if helped(ui.add(skin::Key::new(t("Als Text kopieren", "Copy as text"))), "Kopiert den Adress-Plan als Text in die Zwischenablage.", "Copies the address plan as text to the clipboard.").clicked() {
                ui.ctx().copy_text(plan_text(&rows));
            }
            if ui
                .add(skin::Key::new(t("Als PDF speichern", "Save as PDF")))
                .on_hover_text(t(
                    "Legt den Plan als PDF (A4) im Ordner export/ ab und zeigt den Ordner – zum Weiterschicken, ohne Druckfenster.",
                    "Puts the plan as a PDF (A4) into the export/ folder and shows the folder – to pass on, no print dialog.",
                ))
                .clicked()
            {
                let lines: Vec<crate::pdf::PlanLine> = rows
                    .iter()
                    .map(|r| crate::pdf::PlanLine {
                        name: r.name.clone(),
                        uni_out: format!("{} · {}", r.universe, r.output),
                        address: r.address,
                        len: r.len,
                        midi: r.midi.clone(),
                        problem: r.problem,
                    })
                    .collect();
                let bytes = crate::pdf::address_plan(
                    t("Adress-Plan", "Address plan"),
                    &tf!("Patch: {} ({})", "Patch: {} ({})", patch_display_name(&show.patch_name), show.patch_file),
                    t(
                        "Große Zahl = Startadresse, die du am Display der Lampe einstellst. Lampen mit DIP-Schaltern: \
                         schwarzer Hebel oben = ON, Schalter 1 links; Schalter 10 (falls vorhanden) bleibt aus, außer die Anleitung sagt etwas anderes.",
                        "Big number = start address to set on the fixture's display. Fixtures with DIP switches: black lever up = ON, \
                         switch 1 on the left; switch 10 (if present) stays off unless the manual says otherwise.",
                    ),
                    [t("Gerät", "Device"), t("Uni. · Ausgang", "Uni. · output"), t("Adresse", "Address"), t("DIP-Schalter", "DIP switches"), "MIDI"],
                    &lines,
                    concat!("Tino MIDI2DMX v", env!("CARGO_PKG_VERSION")),
                );
                let d = show.dir.join("export");
                let label = if show.patch_name.is_empty() { "patch".to_string() } else { config::file_slug(&show.patch_name) };
                let file = format!("{}-{label}.pdf", t("Adress-Plan", "Address-plan"));
                let r = std::fs::create_dir_all(&d)
                    .and_then(|_| std::fs::write(d.join(&file), bytes))
                    .map(|_| {
                        open_path(&d);
                        tf!("export/{file} gespeichert", "export/{file} saved")
                    })
                    .map_err(|e| e.to_string());
                st.info = Some(match r {
                    Ok(m) => (true, m),
                    Err(e) => (false, tf!("Fehler: {e}", "Error: {e}")),
                });
            }
            if ui
                .add(skin::Key::new(t("Drucken …", "Print …")))
                .on_hover_text(t("Öffnet den Plan im Browser mit dem Druckfenster (A4)", "Opens the plan in the browser with the print dialog (A4)"))
                .clicked()
            {
                let path = show.dir.join("adress-plan.html");
                if std::fs::write(&path, plan_html(&rows, &show.patch_file)).is_ok() {
                    open_path(&path);
                }
            }
            if st.patch != st.patch_base {
                ui.colored_label(YELLOW, t("zeigt den gespeicherten Stand", "shows the saved state"));
            }
        });
        info_line(ui, st);
        if rows.is_empty() {
            ui.label(RichText::new(t("Noch keine Geräte gepatcht.", "No devices patched yet.")).weak());
            return;
        }
        egui::Grid::new("addrgrid").striped(true).num_columns(5).show(ui, |ui| {
            for h in [
                t("Gerät", "Device"),
                t("Uni. · Ausgang", "Uni. · output"),
                t("Adresse (Display)", "Address (display)"),
                t("oder DIP-Schalter", "or DIP switches"),
                "MIDI",
            ] {
                ui.label(RichText::new(h).strong());
            }
            ui.end_row();
            for r in &rows {
                let col = if r.problem { RED } else { ui.visuals().text_color() };
                ui.colored_label(col, r.name.as_str());
                ui.label(RichText::new(format!("{} · {}", r.universe, r.output)).weak());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.label(
                        RichText::new(r.address.to_string())
                            .monospace()
                            .strong()
                            .size(15.0)
                            .color(if r.problem { RED } else { INFO }),
                    )
                    .on_hover_text(t("Diese Startadresse an der Lampe einstellen", "Set this start address on the device"));
                    ui.label(
                        RichText::new(format!("–{}", r.address as usize + r.len.max(1) - 1))
                            .monospace()
                            .weak(),
                    );
                });
                dip_switches(ui, r.address);
                ui.label(RichText::new(r.midi.as_str()).monospace().small());
                ui.end_row();
            }
        });
        if rows.iter().any(|r| r.problem) {
            ui.colored_label(RED, t(
                "Rot: Überschneidung mit einem anderen Gerät oder Ende nach Kanal 512.",
                "Red: overlaps another device or ends after channel 512.",
            ));
        }
    });
    st.plan_open = open;
}

/// QLC+ workspace (.qxw) → new patch, outputs, MIDI channels; own QLC+ fixtures → fixtures/
fn qlc_import_ui(
    ui: &mut egui::Ui,
    show: &Show,
    params: &BridgeParams,
    shared: &Shared,
    st: &mut UiState,
    dirty: bool,
    result: &mut Option<Result<String, String>>,
) {
    if !st.qlc_scanned {
        st.qlc_found = crate::qlc_import::find_workspaces();
        st.qlc_scanned = true;
        if st.qlc_path.is_empty() {
            if let Some(p) = st.qlc_found.first() {
                st.qlc_path = p.display().to_string();
            }
        }
    }
    hint(ui, t("Übernimmt Geräte (als neuen Patch), Ausgänge je Universum und deine eigenen QLC+-Fixtures. \
             Szenen und Chaser gibt es hier nicht – die Show liegt als MIDI in der DAW.", "Takes over devices (as a new patch), outputs per universe and your own QLC+ fixtures. \
             Scenes and chasers don't exist here – the show lives as MIDI in the DAW."));
    ui.horizontal_wrapped(|ui| {
        ui.label(t("QLC+-Projekt (.qxw):", "QLC+ project (.qxw):"));
        egui::ComboBox::from_id_salt("qlcfound")
            .selected_text(
                std::path::Path::new(&st.qlc_path)
                    .file_name()
                    .map(|f| f.to_string_lossy().into_owned())
                    .unwrap_or_else(|| t("– wählen –", "– choose –").into()),
            )
            .width(220.0)
            .show_ui(ui, |ui| {
                if st.qlc_found.is_empty() {
                    ui.label(RichText::new(t("keine gefunden", "none found")).weak());
                }
                for p in &st.qlc_found {
                    let txt = p.display().to_string();
                    if ui.selectable_label(st.qlc_path == txt, txt.as_str()).clicked() {
                        st.qlc_path = txt;
                    }
                }
            });
        if ui.add(skin::Key::new(t("Neu suchen", "Search again"))).clicked() {
            st.qlc_scanned = false;
        }
    });
    ui.horizontal_wrapped(|ui| {
        ui.add(
            egui::TextEdit::singleline(&mut st.qlc_path)
                .hint_text(t("oder vollen Pfad einfügen", "or paste the full path"))
                .desired_width(420.0),
        );
    });
    ui.horizontal_wrapped(|ui| {
        let path = std::path::PathBuf::from(st.qlc_path.trim().trim_matches('"'));
        let ok = path.is_file();
        if ui
            .add_enabled(ok && !dirty, skin::Key::new(t("Projekt importieren", "Import project")))
            .on_hover_text(if dirty {
                t("Erst die Patch-Änderungen speichern oder verwerfen.", "Save or discard your patch changes first.")
            } else {
                t(
                    "Legt einen neuen Patch an und aktiviert ihn; Ausgänge und MIDI-Kanäle landen in config.txt.",
                    "Creates and activates a new patch; outputs and MIDI channels go into config.txt.",
                )
            })
            .clicked()
        {
            match crate::qlc_import::import_workspace(&show.dir, &path, &show.settings()) {
                Ok(rep) => {
                    switch_patch(params, shared, &rep.patch_name);
                    st.qlc_report = rep.lines.clone();
                    *result = Some(Ok(tf!(
                        "{} Gerät(e) als Patch „{}“ importiert",
                        "{} device(s) imported as patch “{}”",
                        rep.devices,
                        rep.patch_name
                    )));
                }
                Err(e) => *result = Some(Err(e)),
            }
        }
        if ui
            .add(skin::Key::new(t("Nur eigene QLC+-Fixtures übernehmen", "Only take over own QLC+ fixtures")))
            .clicked()
        {
            let dirs = crate::qlc_import::user_fixture_dirs();
            *result = Some(if dirs.is_empty() {
                Err(t(
                    "QLC+-Benutzerordner für Fixtures nicht gefunden (z. B. Benutzerordner\\QLC+\\Fixtures).",
                    "QLC+ user fixture folder not found (e.g. user folder\\QLC+\\Fixtures).",
                )
                .into())
            } else {
                crate::qlc_import::import_user_fixtures(&show.dir).map(|(new, total, _)| {
                    tf!(
                        "{total} eigene QLC+-Fixture(s) gefunden, {new} neu übernommen",
                        "{total} own QLC+ fixture(s) found, {new} newly added"
                    )
                })
            });
        }
    });
    for l in &st.qlc_report {
        ui.label(RichText::new(format!("• {l}")).weak().small());
    }
}

fn patch_tab(ui: &mut egui::Ui, show: &Show, params: &BridgeParams, shared: &Shared, st: &mut UiState) {
    patch_files(ui, show, params, shared, st);
    ui.add_space(6.0);

    info_line(ui, st);
    ui.add_space(4.0);

    let (mut open_add, mut open_plan, mut open_groups) = (false, false, false);
    section_with(
        ui,
        t("Geräte", "Devices"),
        |ui| {
            open_add = helped(
                ui.add(skin::Key::new(RichText::new(t("+ Gerät hinzufügen …", "+ Add device …")).strong())),
                "Ein Fenster mit Suche: deine Fixtures und die große Bibliothek.",
                "One window with search: your fixtures and the big library.",
            )
            .clicked();
            ui.separator();
            if helped(
                ui.add(
                    skin::Key::new(RichText::new(t("Gruppen …", "Groups …")).color(skin::AMBER).strong())
                        .fill(Color32::from_rgb(0x5A, 0x33, 0x18))
                        .stroke(egui::Stroke::new(1.0_f32, skin::ORANGE)),
                ),
                "Gruppen anlegen, umbenennen, sortieren, löschen und ihren Platz auf der Bühne wählen.",
                "Create, rename, sort and delete groups, and choose their place on the stage.",
            )
            .clicked()
            {
                open_groups = true;
            }
            ui.separator();
            open_plan = helped(
                ui.add(skin::Key::new(t("Adress-Plan …", "Address plan …"))),
                "Was an jeder Lampe einzustellen ist: Startadresse und DIP-Schalter – zum Kopieren oder Drucken.",
                "What to set on each device: start address and DIP switches – to copy or print.",
            )
            .clicked();
        },
        |ui| {
        if st.patch.is_empty() {
            ui.label(t("Noch keine Geräte gepatcht.", "No devices patched yet."));
        }

        let mut action: Option<RowAction> = None;
        let mut edit_line: Option<usize> = None;
        let mut adopt_msg: Option<Result<String, String>> = None;
        let fmt = st.prefs.notes;
        // undo the last „Remove“ (button or Ctrl+Z while no text field has the focus)
        if let Some((_, idx, e)) = st.patch_removed.clone().filter(|(p, _, _)| *p == show.patch_name) {
            let ctrl_z = ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Z)) && ui.memory(|m| m.focused().is_none());
            let mut undo = ctrl_z;
            ui.horizontal(|ui| {
                ui.label(tf!("„{}“ entfernt.", "“{}” removed.", e.name));
                undo |= ui.add(skin::Key::new(t("Rückgängig", "Undo"))).on_hover_text(t("Strg+Z", "Ctrl+Z")).clicked();
                if ui.add(skin::Key::new(RichText::new("×").size(19.0)).small()).clicked() {
                    st.patch_removed = None;
                }
            });
            if undo {
                let at = idx.min(st.patch.len());
                st.patch.insert(at, e);
                st.patch_removed = None;
            }
        }
        let n = st.patch.len();
        // fixed column widths: header and rows line up without a grid, so a row can open below
        const W: [f32; 10] = [ARROW_W, 150.0, 130.0, 120.0, 90.0, 56.0, 86.0, 56.0, 84.0, 170.0];
        const ORDER_W: f32 = 64.0;
        // which lines overlap which (same universe, DMX ranges intersect) – shown red in the row
        let ranges: Vec<Vec<(u16, usize, usize)>> = st
            .patch
            .iter()
            .map(|e| {
                let len = show.entry_channels(e).max(1);
                (0..e.count.max(1))
                    .map(|k| {
                        let (start, _) = show.instance_start(e, k);
                        (e.universe, start, start + len)
                    })
                    .collect()
            })
            .collect();
        let overlaps: Vec<Vec<String>> = (0..st.patch.len())
            .map(|i| {
                let mut v: Vec<String> = Vec::new();
                for j in 0..st.patch.len() {
                    if i == j {
                        continue;
                    }
                    let hit = ranges[i].iter().any(|&(u, a0, a1)| {
                        ranges[j].iter().any(|&(u2, b0, b1)| u == u2 && a0 < b1 && b0 < a1)
                    });
                    if hit && !v.contains(&st.patch[j].name) {
                        v.push(st.patch[j].name.clone());
                    }
                }
                // devices of the same line overlapping each other (spacing too small)
                let r = &ranges[i];
                if r.iter().enumerate().any(|(k, &(_, a0, a1))| r.iter().skip(k + 1).any(|&(_, b0, b1)| a0 < b1 && b0 < a1)) {
                    v.push(t("(Geräte dieser Zeile untereinander)", "(devices of this line with each other)").into());
                }
                v
            })
            .collect();
        // a line that overlaps or runs past 512: where it would fit (the other lines stay)
        let free_for: Vec<Option<u16>> = (0..n)
            .map(|i| {
                let e = &st.patch[i];
                let len = show.entry_channels(e).max(1);
                let total = (e.count.max(1) - 1) * e.spacing.unwrap_or(len) + len;
                let last = e.address as usize + total - 1;
                if overlaps[i].is_empty() && last <= 512 {
                    return None;
                }
                let others: Vec<PatchEntry> = st.patch.iter().enumerate().filter(|(k, _)| *k != i).map(|(_, x)| x.clone()).collect();
                show.next_free_address(&others, e.universe, total)
            })
            .collect();
        let cell = |ui: &mut egui::Ui, w: f32, add: &mut dyn FnMut(&mut egui::Ui)| table_cell(ui, w, add);
        table_head(ui, |ui| {
            let heads = [
                "",
                t("Name", "Name"),
                t("Gruppe", "Group"),
                t("Hersteller", "Maker"),
                t("Modus", "Ch. mode"),
                t("Uni.", "Uni."),
                t("Startadr.", "Start addr."),
                t("Anz.", "Qty."),
                "DMX",
                "MIDI",
            ];
            if st.patch.iter().any(|e| !e.group.trim().is_empty()) {
                ui.add_space(GUTTER);
            }
            for (w, hd) in W.iter().zip(heads) {
                cell(ui, *w, &mut |ui| {
                    ui.label(RichText::new(hd).strong().color(head_text()));
                });
            }
            cell(ui, ORDER_W, &mut |ui| {
                ui.label(RichText::new(t("Reihenf.", "Order")).strong().color(head_text()))
                    .on_hover_text(t("Zeile innerhalb ihrer Gruppe verschieben", "Move the line within its group"));
            });
        });
        // groups for sorting (Stage Left, Blinder …): a heading above each group
        let any_group = st.patch.iter().any(|e| !e.group.trim().is_empty());
        // all groups in order: those with devices, then the empty ones from the group manager
        let groups_all = all_groups(&st.patch, &st.extra_groups);
        let mut group_pick: Option<(usize, String)> = None;
        let mut group_new_for: Option<usize> = None;
        let mut spans: Vec<(f32, f32)> = Vec::new();
        let mut open_top: Option<f32> = None;
        for i in 0..n {
            let g = st.patch[i].group.trim().to_string();
            if any_group && (i == 0 || st.patch[i - 1].group.trim() != g) {
                if let Some(t0) = open_top.take() {
                    spans.push((t0, ui.cursor().top()));
                }
                ui.add_space(if i == 0 { 6.0 } else { 12.0 });
                open_top = Some(ui.cursor().top());
                group_band(ui, GUTTER + W.iter().sum::<f32>() + ORDER_W, |ui| {
                    let count = st.patch.iter().filter(|e| e.group.trim() == g).map(|e| e.count.max(1)).sum::<usize>();
                    if g.is_empty() {
                        ui.label(group_text(t("Ohne Gruppe", "No group"), true));
                    } else {
                        ui.label(group_text(&g, false));
                    }
                    ui.label(RichText::new(if count == 1 { t("1 Gerät", "1 device").to_string() } else { tf!("{count} Geräte", "{count} devices") }).weak());
                    let place = st.patch.iter().find(|e| e.group.trim() == g).map_or(0, |e| e.stage);
                    if place > 0 {
                        ui.label(RichText::new(format!("· {}", config::stage_label(place))).color(INFO))
                            .on_hover_text(t("Platz in der Bühnenansicht", "Place in the stage view"));
                    }
                    if !g.is_empty() && ui.add(skin::Key::new("✏").small()).on_hover_text(t("Gruppen bearbeiten …", "Edit groups …")).clicked() {
                        st.groups_win = true;
                    }
                });
            }
            let up_ok = i > 0 && st.patch[i - 1].group.trim() == g;
            let down_ok = i + 1 < n && st.patch[i + 1].group.trim() == g;
            let open = st.patch_open.contains(&st.patch[i].name);
            let mut toggle = false;
            let mut pick = false;
            let frame_fill = if i % 2 == 1 { ui.visuals().faint_bg_color } else { Color32::TRANSPARENT };
            egui::Frame::NONE.fill(frame_fill).show(ui, |ui| {
                table_row(ui, |ui| {
                    let e = &mut st.patch[i];
                    if any_group {
                        ui.add_space(GUTTER);
                    }
                    cell(ui, W[0], &mut |ui| {
                        if ui
                            .add(skin::Key::new(if open { "▾" } else { "▸" }).frame(false))
                            .on_hover_text(t("Kanäle und MIDI-Noten anzeigen", "Show channels and MIDI notes"))
                            .clicked()
                        {
                            toggle = true;
                        }
                    });
                    cell(ui, W[1], &mut |ui| {
                        ui.add(egui::TextEdit::singleline(&mut e.name).desired_width(W[1] - 8.0))
                            .on_hover_text(e.name.clone());
                    });
                    // group: pick one of the groups, or make a new one in the group manager
                    cell(ui, W[2], &mut |ui| {
                        let cur = e.group.trim().to_string();
                        egui::ComboBox::from_id_salt(("grpsel", i))
                            .selected_text(if cur.is_empty() { RichText::new("–").weak() } else { RichText::new(cur.as_str()) })
                            .width(W[2] - 10.0)
                            .show_ui(ui, |ui| {
                                if ui.selectable_label(cur.is_empty(), t("– keine –", "– none –")).clicked() {
                                    group_pick = Some((i, String::new()));
                                }
                                for (g, _) in &groups_all {
                                    if ui.selectable_label(cur == *g, g.as_str()).clicked() {
                                        group_pick = Some((i, g.clone()));
                                    }
                                }
                                ui.separator();
                                if ui.selectable_label(false, t("+ Neue Gruppe …", "+ New group …")).clicked() {
                                    group_new_for = Some(i);
                                }
                            })
                            .response
                            .on_hover_text(t("Gruppe zum Sortieren und für die Bühnenansicht", "Group for sorting and the stage view"));
                    });
                    let tinfo = show.type_info(&e.fixture);
                    // maker – or where an own fixture comes from (italic blue: not a company)
                    cell(ui, W[3], &mut |ui| match tinfo {
                        Some(ti) => {
                            maker_label(ui, ti);
                        }
                        None => {
                            // the fixture file is gone: say so, and one click opens the line to pick another
                            if ui
                                .add(skin::Key::new(RichText::new(t("⚠ Fixture fehlt", "⚠ Fixture missing")).color(RED)).frame(false))
                                .on_hover_text(tf!(
                                    "„{}“ gibt es nicht (mehr). Klick: andere Fixture wählen.",
                                    "“{}” doesn't exist (any more). Click: choose another fixture.",
                                    e.fixture
                                ))
                                .clicked()
                            {
                                pick = true;
                            }
                        }
                    });
                    cell(ui, W[4], &mut |ui| match tinfo.filter(|ti| ti.ft.modes.len() > 1) {
                        Some(ti) => {
                            let cur_mode = config::pick_mode(&ti.ft, e.mode.as_deref());
                            let cur = cur_mode.map(|m| m.name.clone()).unwrap_or_else(|| "?".into());
                            let cur_label = cur_mode
                                .map(|m| tf!("{} K.", "{} ch", m.channels.len()))
                                .unwrap_or_else(|| "?".into());
                            egui::ComboBox::from_id_salt(("mode", i))
                                .selected_text(cur_label)
                                .width(W[4] - 8.0)
                                .show_ui(ui, |ui| {
                                    for m in &ti.ft.modes {
                                        if ui
                                            .selectable_label(
                                                cur == m.name,
                                                tf!("{} ({} Kan.)", "{} ({} ch.)", m.name, m.channels.len()),
                                            )
                                            .clicked()
                                        {
                                            e.mode = Some(m.name.clone());
                                        }
                                    }
                                });
                        }
                        None => {
                            let n = show.entry_channels(e);
                            ui.label(if n > 0 { tf!("{n} K.", "{n} ch") } else { "–".into() })
                                .on_hover_text(t(
                                    "Diese Fixture hat nur einen Modus.",
                                    "This fixture has only one mode.",
                                ));
                        }
                    });
                    cell(ui, W[5], &mut |ui| {
                        ui.add_sized([W[5] - 14.0, ui.spacing().interact_size.y], egui::DragValue::new(&mut e.universe).range(0..=config::MAX_UNIVERSE))
                            .on_hover_text(t("Universum", "Universe"));
                    });
                    cell(ui, W[6], &mut |ui| {
                        ui.add_sized([W[6] - 14.0, ui.spacing().interact_size.y], egui::DragValue::new(&mut e.address).range(1..=512))
                            .on_hover_text(t("Startadresse des ersten Geräts", "Start address of the first device"));
                    });
                    cell(ui, W[7], &mut |ui| {
                        ui.add_sized([W[7] - 14.0, ui.spacing().interact_size.y], egui::DragValue::new(&mut e.count).range(1..=512))
                            .on_hover_text(t("Wie viele gleiche Geräte hintereinander", "How many identical devices in a row"));
                    });
                    let len = show.entry_channels(e);
                    cell(ui, W[8], &mut |ui| {
                        // start address (yellow, like the address plan) – end of the last device
                        let cnt = e.count.max(1);
                        let step = e.spacing.unwrap_or(len.max(1));
                        let last = e.address as usize + (cnt - 1) * step + len.max(1) - 1;
                        let over = &overlaps[i];
                        let bad = last > 512 || !over.is_empty();
                        ui.spacing_mut().item_spacing.x = 0.0;
                        ui.label(
                            RichText::new(e.address.to_string())
                                .monospace()
                                .strong()
                                .size(15.0)
                                .color(if bad { RED } else { INFO }),
                        );
                        let end_col = if bad { RED } else { ui.visuals().weak_text_color() };
                        // not only red: a sign too (colour-blind, bad light on stage)
                        let r = ui.label(RichText::new(format!("–{last}{}", if bad { " ⚠" } else { "" })).monospace().color(end_col));
                        let tip = if cnt > 1 {
                            tf!("{cnt} Geräte × {len} Kanäle", "{cnt} devices × {len} channels")
                        } else {
                            tf!("{len} Kanäle", "{len} channels")
                        };
                        let fix = if !over.is_empty() {
                            tf!("{tip} – überschneidet sich mit: {}", "{tip} – overlaps with: {}", over.join(", "))
                        } else if bad {
                            tf!("{tip} – endet nach Kanal 512", "{tip} – ends after channel 512")
                        } else {
                            tip
                        };
                        match free_for[i] {
                            // click the ⚠: the line moves to the next free address
                            Some(a) if bad => {
                                if r.interact(egui::Sense::click())
                                    .on_hover_text(tf!("{fix}\nKlick: auf die nächste freie Adresse {a} setzen", "{fix}\nClick: move to the next free address {a}"))
                                    .clicked()
                                {
                                    e.address = a;
                                    e.addresses.clear();
                                }
                            }
                            _ => {
                                r.on_hover_text(fix);
                            }
                        }
                    });
                    // which notes play this line – the key question while programming
                    cell(ui, W[9], &mut |ui| {
                        let last_slot = ranges[i].iter().map(|r| r.2).max().unwrap_or(1).saturating_sub(1);
                        let first_slot = ranges[i].iter().map(|r| r.1).min().unwrap_or(0);
                        if !e.notes.is_empty() {
                            ui.label(RichText::new(format!("✎{}", e.notes.len())).color(YELLOW).strong())
                                .on_hover_text(tf!("{} Kanäle mit eigener MIDI-Note (▸ aufklappen)", "{} channels with a custom MIDI note (▸ expand)", e.notes.len()));
                        }
                        match (show.default_midi_for(e.universe, first_slot), show.default_midi_for(e.universe, last_slot)) {
                            (Some((c0, n0)), Some((c1, n1))) if c0 == c1 && n0 == n1 => {
                                ui.label(RichText::new(tf!("MIDI {} · Note {n0}", "MIDI {} · note {n0}", c0 + 1)).color(INFO))
                                    .on_hover_text(tf!("MIDI-Kanal {}, Note {n0}", "MIDI channel {}, note {n0}", c0 + 1));
                            }
                            (Some((c0, n0)), Some((c1, n1))) if c0 == c1 => {
                                ui.label(RichText::new(tf!("MIDI {} · Noten {n0}–{n1}", "MIDI {} · notes {n0}–{n1}", c0 + 1)).color(INFO))
                                    .on_hover_text(tf!("MIDI-Kanal {}, Noten {n0} bis {n1}", "MIDI channel {}, notes {n0} to {n1}", c0 + 1));
                            }
                            (Some((c0, n0)), Some((c1, n1))) => {
                                ui.label(RichText::new(format!("MIDI {}·{n0} – MIDI {}·{n1}", c0 + 1, c1 + 1)).color(INFO))
                                    .on_hover_text(t("Die Zeile geht über zwei MIDI-Kanäle.", "This line spans two MIDI channels."));
                            }
                            _ => {
                                ui.label(RichText::new(t("kein MIDI", "no MIDI")).weak()).on_hover_text(t(
                                    "Dieser Bereich ist keinem MIDI-Kanal zugeordnet – Einstellungen → MIDI-Kanal → Universum / Block.",
                                    "This range is not mapped to a MIDI channel – Settings → MIDI channel → universe / block.",
                                ));
                            }
                        }
                    });
                    // moving stays inside the group (the group itself moves at its heading)
                    cell(ui, ORDER_W, &mut |ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        if ui.add_enabled(up_ok, skin::Key::new("⏶")).on_hover_text(t("Nach oben", "Up")).clicked() {
                            action = Some(RowAction::Up(i));
                        }
                        if ui.add_enabled(down_ok, skin::Key::new("⏷")).on_hover_text(t("Nach unten", "Down")).clicked() {
                            action = Some(RowAction::Down(i));
                        }
                    });
                    ui.spacing_mut().item_spacing.x = 6.0;
                    ui.add_space(6.0);
                    let own = tinfo.is_some_and(|ti| !ti.template && !ti.from_library && !ti.is_qxf && !ti.embedded);
                    if ui
                        .add_enabled(tinfo.is_some(), skin::Key::new(t("Bearbeiten", "Edit")))
                        .on_hover_text(if own {
                            t("Öffnet die Fixture in „Meine Fixtures“.", "Opens the fixture in “My Fixtures”.")
                        } else {
                            t(
                                "Legt in „Meine Fixtures“ eine eigene Kopie an. Sobald die gespeichert ist, nutzt diese Zeile die Kopie.",
                                "Makes an own copy in “My Fixtures”. Once it is saved, this line uses the copy.",
                            )
                        })
                        .clicked()
                    {
                        edit_line = Some(i);
                    }
                    if ui.add(skin::Key::new(t("Entfernen", "Remove"))).clicked() {
                        action = Some(RowAction::Remove(i));
                    }
                });
                if open {
                    if let Some(ti) = show.type_info(&st.patch[i].fixture).filter(|ti| ti.embedded) {
                        ui.horizontal_wrapped(|ui| {
                            ui.colored_label(
                                INFO,
                                tf!(
                                    "„{}“ fehlt in „Meine Fixtures“ – benutzt wird die Kopie, die im Patch gespeichert ist.",
                                    "“{}” is missing from “My Fixtures” – the copy stored in the patch is used.",
                                    ti.ft.name
                                ),
                            );
                            if ui.add(skin::Key::new(t("In „Meine Fixtures“ übernehmen", "Add to “My Fixtures”"))).clicked() {
                                let r = config::adopt_embedded(&show.dir, &show.patch_name, &ti.ft.id)
                                    .map(|f| tf!("fixtures/{f} angelegt", "fixtures/{f} created"));
                                adopt_msg = Some(r);
                            }
                        });
                    }
                    expanded_frame(ui, |ui| {
                        // only when the fixture file is missing: pick another one for this line
                        if show.type_info(&st.patch[i].fixture).is_none() {
                            ui.horizontal(|ui| {
                                ui.colored_label(RED, tf!("⚠ Fixture „{}“ fehlt –", "⚠ Fixture “{}” is missing –", st.patch[i].fixture));
                                // the full picker, like "Add device": own fixtures and the whole library
                                if ui.add(skin::Key::new(t("Fixture wählen …", "Choose fixture …"))).clicked() {
                                    st.replace_fx = Some(i);
                                    st.add_win = true;
                                }
                            });
                            ui.add_space(4.0);
                        }
                        if st.patch[i].count > 1 {
                            instance_editor(ui, show, &mut st.patch[i], i);
                            ui.add_space(4.0);
                        }
                        let mut editing = st.notes_edit.contains(&st.patch[i].name);
                        channel_matrix(ui, show, &mut st.patch[i], fmt, i, &mut editing);
                        let name = st.patch[i].name.clone();
                        if editing {
                            st.notes_edit.insert(name);
                        } else {
                            st.notes_edit.remove(&name);
                        }
                    });
                    ui.add_space(4.0);
                }
            });
            if pick {
                st.replace_fx = Some(i);
                st.add_win = true;
            }
            if toggle {
                let name = st.patch[i].name.clone();
                if !st.patch_open.remove(&name) {
                    st.patch_open.insert(name);
                }
            }
        }

        match action {
            Some(RowAction::Up(i)) => st.patch.swap(i, i - 1),
            Some(RowAction::Down(i)) => st.patch.swap(i, i + 1),
            Some(RowAction::Remove(i)) => {
                let e = st.patch.remove(i);
                st.patch_removed = Some((show.patch_name.clone(), i, e));
            }
            None => {}
        }
        if let Some(t0) = open_top {
            spans.push((t0, ui.cursor().top()));
        }
        let right = ui.max_rect().left() + GUTTER + W.iter().sum::<f32>() + ORDER_W;
        group_frames(ui, &spans, right);
        if let Some(i) = group_new_for {
            let (name, place) = new_group(&groups_all);
            st.extra_groups.push((name.clone(), place));
            group_pick = Some((i, name));
            st.groups_win = true;
        }
        if let Some((i, g)) = group_pick {
            set_line_group(st, i, &g);
        }
        if let Some(i) = edit_line {
            edit_line_fixture(show, st, i);
        }
        if let Some(r) = adopt_msg {
            report(st, shared, r);
        }
    },
    );
    st.add_win |= open_add;
    st.plan_open |= open_plan;
    st.groups_win |= open_groups;



    add_device_window(ui.ctx(), show, shared, st);
    groups_window(ui.ctx(), st);
    address_plan(ui, show, params, st);

    let msgs: Vec<_> = show
        .messages
        .iter()
        .filter(|m| {
            m.level != Level::Info
                && (m.text.starts_with(show.patch_file.as_str())
                    || m.text.contains("Überschneidung")
                    || m.text.contains("Overlap")
                    || m.text.contains("MIDI"))
        })
        .collect();
    if !msgs.is_empty() {
        ui.add_space(6.0);
        section(ui, t("Stand der gespeicherten Datei", "Saved file status"), |ui| {
            for m in msgs {
                let col = if m.level == Level::Error { RED } else { YELLOW };
                ui.colored_label(col, m.text.as_str());
            }
        });
    }
}

/// „Bearbeiten“ of a patch line: open its fixture in My Fixtures. An own fixture opens as it
/// is; a template, library or QLC+ fixture becomes an own copy, and the line switches to the
/// copy once it is saved. A copy that only lives in the patch keeps its ID.
fn edit_line_fixture(show: &Show, st: &mut UiState, line: usize) {
    let Some(e) = st.patch.get(line) else { return };
    let Some(ti) = show.type_info(&e.fixture) else { return };
    st.tab = Tab::Fixtures;
    if st.fx_edit.as_ref().is_some_and(|f| f.dirty()) {
        st.info = Some((false, t("Erst die Änderungen an der offenen Fixture speichern oder verwerfen.", "Save or discard the changes to the open fixture first.").into()));
        return;
    }
    st.fx_confirm_delete = None;
    st.qxf_copy_mode = 0;
    st.info = None;
    if !ti.template && !ti.from_library && !ti.is_qxf && !ti.embedded {
        st.fx_edit = load_fx_edit(show, &ti.ft.id);
        st.fx_sel = Some(ti.ft.id.clone());
        st.add_fx = Some(ti.ft.id.clone());
        st.fx_folder = ti.folder.clone();
        st.fx_retarget = None;
        return;
    }
    let Some(m) = config::pick_mode(&ti.ft, e.mode.as_deref()) else { return };
    let name = if ti.ft.modes.len() > 1 { format!("{} ({})", ti.ft.name, m.name) } else { ti.ft.name.clone() };
    let (id, retarget) = if ti.embedded && !ti.is_qxf {
        (ti.ft.id.clone(), None)
    } else {
        let id = config::unique_fixture_id(&show.dir, &name);
        (id.clone(), Some((line, e.fixture.clone(), id)))
    };
    st.fx_edit = Some(FxEdit {
        id: id.clone(),
        name,
        open_caps: vec![false; m.channels.len()],
        channels: m.channels.clone(),
        base: None,
    });
    st.fx_sel = Some(id);
    st.fx_folder.clear();
    st.fx_retarget = retarget;
    st.info = Some((
        true,
        t(
            "Eigene Kopie angelegt – nach dem Speichern nutzt die Patch-Zeile diese Kopie (dann den Patch speichern).",
            "Own copy made – once saved, the patch line uses it (then save the patch).",
        )
        .into(),
    ));
}

/// "+ Custom device …": pick one of your own fixtures or a template (searchable) – each click
/// adds one device to the patch at the next free address; the window stays open for more
fn add_device_window(ctx: &egui::Context, show: &Show, shared: &Shared, st: &mut UiState) {
    if !st.add_win {
        return;
    }
    let mut open = !ctx.input(|i| i.key_pressed(egui::Key::Escape));
    let mut added: Option<String> = None;
    // picking a fixture for an existing line (its fixture is missing) instead of adding one
    let replace = st.replace_fx.filter(|&i| i < st.patch.len());
    let title = match replace {
        Some(i) => tf!("Fixture für „{}“ wählen", "Choose fixture for “{}”", st.patch[i].name),
        None => t("Gerät hinzufügen", "Add device").to_string(),
    };
    egui::Window::new(title)
        .id(egui::Id::new("addwin"))
        .open(&mut open)
        .default_size([760.0, 560.0])
        .collapsible(false)
        .show(ctx, |ui| {
            // where it comes from: yours, a template, or the library
            ui.horizontal(|ui| {
                // templates are no devices of their own – they are starting points in My Fixtures
                if st.add_tab == 1 {
                    st.add_tab = 0;
                }
                for (k, lbl) in [(0u8, t("Meine Fixtures", "My Fixtures")), (2, t("Fixture-Bibliothek", "Fixture Library"))] {
                    let b = skin::Key::new(lbl).selected(st.add_tab == k).corner_radius(4.0);
                    if ui.add(b).clicked() {
                        st.add_tab = k;
                    }
                }
            });
            ui.separator();
            if st.add_tab == 2 {
                st.lib_in_win = true;
                library_tab(ui, show, shared, st);
                st.lib_in_win = false;
                return;
            }
            ui.horizontal(|ui| {
                ui.label(t("Suche:", "Search:"));
                let r = ui.add(
                    egui::TextEdit::singleline(&mut st.add_query)
                        .hint_text(t("Name oder Typ", "name or type"))
                        .desired_width(260.0),
                );
                if !ui.memory(|m| m.has_focus(r.id)) && st.add_query.is_empty() {
                    r.request_focus();
                }
            });
            ui.label(
                RichText::new(if replace.is_some() {
                    t(
                        "Klick setzt diese Fixture für das Gerät ein – Adresse und Name bleiben.",
                        "A click puts this fixture on the device – address and name stay.",
                    )
                } else {
                    t(
                        "Klick fügt ein Gerät an der nächsten freien Adresse ein (Universum 0) – das Fenster bleibt offen für mehr.",
                        "A click adds a device at the next free address (universe 0) – the window stays open for more.",
                    )
                })
                .weak()
                .small(),
            );
            ui.separator();
            let q = st.add_query.trim().to_lowercase();
            egui::ScrollArea::vertical().auto_shrink([false, false]).max_height(340.0).show(ui, |ui| {
                let mut any = false;
                // yours (by folder) or the templates
                let mut list: Vec<&TypeInfo> = show.types.iter().filter(|ti| !ti.from_library && !ti.template).collect();
                list.sort_by_key(|ti| (ti.template, ti.folder.to_lowercase(), ti.ft.name.to_lowercase()));
                for ti in list {
                    let label = if ti.folder.is_empty() {
                        format!("{}  ({})", ti.ft.name, type_src(ti))
                    } else {
                        format!("{} / {}  ({})", ti.folder, ti.ft.name, type_src(ti))
                    };
                    if !q.is_empty() && !label.to_lowercase().contains(&q) && !ti.ft.id.to_lowercase().contains(&q) {
                        continue;
                    }
                    any = true;
                    let chans = ti.ft.modes.first().map_or(0, |m| m.channels.len());
                    if ui
                        .selectable_label(false, format!("{label}  ·  {}", tf!("{chans} Kanäle", "{chans} channels")))
                        .clicked()
                    {
                        if let Some(i) = replace {
                            st.patch[i].fixture = ti.ft.id.clone();
                            st.patch[i].mode = None;
                            added = Some(tf!("„{}“ eingesetzt – Speichern nicht vergessen", "“{}” set – don't forget to save", ti.ft.name));
                            st.add_win = false;
                            continue;
                        }
                        let len = chans.max(1);
                        let address = show.next_free_address(&st.patch, 0, len).unwrap_or(1);
                        st.patch.push(PatchEntry {
                            name: brand_model(ti).1,
                            fixture: ti.ft.id.clone(),
                            universe: 0,
                            address,
                            mode: None,
                            count: 1,
                            spacing: None,
                            shared: Vec::new(),
                            labels: Vec::new(),
                            addresses: Vec::new(),
                            notes: Vec::new(),
                            group: String::new(),
                            stage: 0,
                        });
                        added = Some(tf!("„{}“ ab Adresse {address} hinzugefügt – Speichern nicht vergessen", "“{}” added at address {address} – don't forget to save", ti.ft.name));
                    }
                }
                if !any {
                    ui.label(RichText::new(if !q.is_empty() {
                        t("Nichts gefunden.", "Nothing found.")
                    } else {
                        t("Noch keine eigenen Fixtures – nimm die Fixture-Bibliothek, oder lege unter „Meine Fixtures“ eine an (auch aus einer Vorlage).", "No fixtures of your own yet – use the Fixture Library, or create one under “My Fixtures” (also from a template).")
                    })
                    .weak());
                }
            });
        });
    st.add_win &= open;
    if !st.add_win {
        st.replace_fx = None;
    }
    if let Some(m) = added {
        st.info = Some((true, m));
    }
}

// ---------------------------------------------------------------------------
// Fixtures
// ---------------------------------------------------------------------------

fn load_fx_edit(show: &Show, id: &str) -> Option<FxEdit> {
    let ti = show.type_info(id).filter(|ti| !ti.is_qxf)?;
    let channels = ti.ft.modes[0].channels.clone();
    Some(FxEdit {
        id: id.to_string(),
        name: ti.ft.name.clone(),
        open_caps: vec![false; channels.len()],
        base: Some((ti.ft.name.clone(), channels.clone())),
        channels,
    })
}

fn fixtures_tab(ui: &mut egui::Ui, show: &Show, shared: &Shared, st: &mut UiState) {
    let bpm = st.prefs.bpm;
    // unsaved changes: no switching to another fixture until saved or discarded
    let fx_dirty = st.fx_edit.as_ref().is_some_and(|f| f.dirty());
    let busy_tip = t(
        "Die offene Fixture hat ungespeicherte Änderungen – erst speichern oder verwerfen.",
        "The open fixture has unsaved changes – save or discard them first.",
    );
    section(ui, t("Fixture wählen oder anlegen", "Choose or create a fixture"), |ui| {
        // own fixtures only – templates and the library are separate
        let mut own: Vec<&TypeInfo> = show.types.iter().filter(|ti| !ti.from_library && !ti.template).collect();
        own.sort_by_key(|ti| (ti.folder.to_lowercase(), ti.ft.name.to_lowercase()));
        ui.horizontal_wrapped(|ui| {
            ui.label(t("Eigene:", "Yours:"));
            let sel_label = st
                .fx_sel
                .as_ref()
                .and_then(|id| {
                    show.type_info(id)
                        .map(|ti| ti.ft.name.clone())
                        .or_else(|| Some(tf!("{id} (neu)", "{id} (new)")))
                })
                .unwrap_or_else(|| {
                    if own.is_empty() {
                        t("– noch keine –", "– none yet –").into()
                    } else {
                        t("– auswählen –", "– select –").into()
                    }
                });
            let mut picked: Option<String> = None;
            let q = st.fx_query.trim().to_lowercase();
            let r = ui.add_enabled_ui(!fx_dirty, |ui| {
            egui::ComboBox::from_id_salt("fxsel")
                .selected_text(sel_label)
                .width(300.0)
                .height(420.0)
                .show_ui(ui, |ui| {
                    // search field at the top of the list
                    ui.add(
                        egui::TextEdit::singleline(&mut st.fx_query)
                            .hint_text(t("Suchen …", "Search …"))
                            .desired_width(280.0),
                    );
                    ui.separator();
                    // grouped by folder: top level first, then each folder under its name
                    let mut last_folder: Option<&str> = None;
                    for ti in own.iter().filter(|ti| {
                        q.is_empty()
                            || ti.ft.name.to_lowercase().contains(&q)
                            || ti.ft.id.to_lowercase().contains(&q)
                            || ti.folder.to_lowercase().contains(&q)
                    }) {
                        if last_folder != Some(ti.folder.as_str()) {
                            last_folder = Some(ti.folder.as_str());
                            if !ti.folder.is_empty() {
                                ui.label(RichText::new(format!("📁 {}", ti.folder)).strong());
                            }
                        }
                        let indent = if ti.folder.is_empty() { "" } else { "    " };
                        let src = if ti.is_qxf { "  (QLC+)" } else { "" };
                        if ui
                            .selectable_label(st.fx_sel.as_deref() == Some(ti.ft.id.as_str()), format!("{indent}{}{src}", ti.ft.name))
                            .clicked()
                        {
                            picked = Some(ti.ft.id.clone());
                        }
                    }
                });
            });
            if fx_dirty {
                r.response.on_hover_text(busy_tip);
            }
            if let Some(id) = picked {
                st.fx_edit = load_fx_edit(show, &id);
                st.add_fx = Some(id.clone());
                st.fx_confirm_delete = None;
                st.fx_sel = Some(id);
                st.qxf_copy_mode = 0;
                st.info = None;
                st.fx_folder = show.type_info(st.fx_sel.as_deref().unwrap_or("")).map(|ti| ti.folder.clone()).unwrap_or_default();
            }

            // delete the selected own fixture
            let selected_own = st
                .fx_sel
                .as_deref()
                .and_then(|id| show.type_info(id))
                .filter(|ti| !ti.from_library && !ti.template && !ti.file.is_empty());
            if let Some(ti) = selected_own {
                if st.fx_confirm_delete.as_deref() != Some(ti.file.as_str()) {
                    if ui
                        .add(skin::Key::new(t("Fixture löschen …", "Delete fixture …")))
                        .on_hover_text(tf!("Löscht fixtures/{}", "Deletes fixtures/{}", ti.file))
                        .clicked()
                    {
                        st.fx_confirm_delete = Some(ti.file.clone());
                    }
                } else {
                    let used = show.patch.iter().filter(|e| e.fixture == ti.ft.id).count();
                    let q = if used > 0 {
                        tf!(
                            "„{}“ wirklich löschen? Wird im aktiven Patch {used}× benutzt!",
                            "Really delete “{}”? Used {used}× in the active patch!",
                            ti.ft.name
                        )
                    } else {
                        tf!("„{}“ wirklich löschen?", "Really delete “{}”?", ti.ft.name)
                    };
                    ui.colored_label(RED, q);
                    if ui.add(skin::Key::new(t("Ja, löschen", "Yes, delete"))).clicked() {
                        let file = ti.file.clone();
                        let r = config::delete_fixture(&show.dir, &file)
                            .map(|_| tf!("fixtures/{file} gelöscht", "fixtures/{file} deleted"));
                        if r.is_ok() {
                            st.fx_sel = None;
                            st.fx_edit = None;
                        }
                        st.fx_confirm_delete = None;
                        report(st, shared, r);
                    }
                    if ui.add(skin::Key::new(t("Abbrechen", "Cancel"))).clicked() {
                        st.fx_confirm_delete = None;
                    }
                }

                // folder: sort own fixtures, e.g. per band
                ui.separator();
                ui.label(t("Ordner:", "Folder:"));
                let folders: Vec<String> = {
                    let mut f: Vec<String> = own.iter().map(|x| x.folder.clone()).filter(|f| !f.is_empty()).collect();
                    f.sort_by_key(|x| x.to_lowercase());
                    f.dedup();
                    f
                };
                let r = ui.add(
                    egui::TextEdit::singleline(&mut st.fx_folder)
                        .hint_text(t("z. B. „Band XY“ (leer = oberste Ebene)", "e.g. “Band XY” (empty = top level)"))
                        .desired_width(170.0),
                );
                if !folders.is_empty() {
                    egui::ComboBox::from_id_salt("fxfolders").selected_text("▾").width(24.0).show_ui(ui, |ui| {
                        for f in &folders {
                            if ui.selectable_label(false, f.as_str()).clicked() {
                                st.fx_folder = f.clone();
                            }
                        }
                    });
                }
                let target = config::sanitize_folder(&st.fx_folder);
                let changed = target != ti.folder;
                if ui
                    .add_enabled(changed, skin::Key::new(t("Verschieben", "Move")))
                    .on_hover_text(t(
                        "Legt die Fixture in diesen Ordner (wird angelegt, falls neu). Der Patch merkt nichts davon.",
                        "Puts the fixture into this folder (created if new). The patch is not affected.",
                    ))
                    .clicked()
                    || (changed && r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                {
                    let file = ti.file.clone();
                    let r = config::move_fixture(&show.dir, &file, &target).map(|to| {
                        if target.is_empty() {
                            tf!("Nach oben verschoben: fixtures/{to}", "Moved to the top level: fixtures/{to}")
                        } else {
                            tf!("Verschoben nach fixtures/{to}", "Moved to fixtures/{to}")
                        }
                    });
                    shared.reload_request.store(true, Relaxed);
                    report(st, shared, r);
                }
            }
        });

        ui.horizontal_wrapped(|ui| {
            ui.label(t("Neu:", "New:"));
            ui.add(
                egui::TextEdit::singleline(&mut st.new_fx_name)
                    .hint_text(t("Name für neues Fixture", "Name for a new fixture"))
                    .desired_width(200.0),
            );
            if ui
                .add_enabled(!fx_dirty && !st.new_fx_name.trim().is_empty(), skin::Key::new(t("Leer anlegen", "Create empty")))
                .on_disabled_hover_text(if fx_dirty { busy_tip } else { t("Erst links einen Namen eingeben.", "Type a name on the left first.") })
                .clicked()
            {
                let name = st.new_fx_name.trim().to_string();
                let id = config::unique_fixture_id(&show.dir, &name);
                st.fx_edit = Some(FxEdit {
                    id: id.clone(),
                    name,
                    channels: vec![FixtureChannel {
                        kind: ChanKind::Dimmer,
                        label: "Dimmer".into(),
                        rest: 0,
                        caps: Vec::new(),
                    }],
                    open_caps: vec![false],
                    base: None,
                });
                st.fx_sel = Some(id);
                st.new_fx_name.clear();
            }
            // create from a shipped template: the copy is yours, the template stays built in
            let mut from_tpl: Option<&TypeInfo> = None;
            let r = ui.add_enabled_ui(!fx_dirty, |ui| {
            egui::ComboBox::from_id_salt("fxtpl")
                .selected_text(t("Aus Vorlage …", "From template …"))
                .width(200.0)
                .show_ui(ui, |ui| {
                    // the names already say how many channels
                    for ti in show.types.iter().filter(|ti| ti.template) {
                        if ui.selectable_label(false, ti.ft.name.as_str()).clicked()
                        {
                            from_tpl = Some(ti);
                        }
                    }
                });
            });
            if fx_dirty {
                r.response.on_hover_text(busy_tip);
            }
            if let Some(ti) = from_tpl {
                if let Some(m) = ti.ft.modes.first() {
                    let name = if st.new_fx_name.trim().is_empty() { ti.ft.name.clone() } else { st.new_fx_name.trim().to_string() };
                    let id = config::unique_fixture_id(&show.dir, &name);
                    st.fx_edit = Some(FxEdit {
                        id: id.clone(),
                        name,
                        open_caps: vec![false; m.channels.len()],
                        channels: m.channels.clone(),
                        base: None,
                    });
                    st.fx_sel = Some(id);
                    st.new_fx_name.clear();
                    st.fx_folder.clear();
                }
            }
        });
        info_line(ui, st);
    });
    ui.add_space(6.0);

    // QLC+ fixture: view only, editable as a text copy
    if st.fx_edit.is_none() {
        if let Some(ti) = st.fx_sel.as_deref().and_then(|id| show.type_info(id)) {
            if ti.is_qxf {
                section(ui, ti.ft.name.as_str(), |ui| {
                    ui.label(tf!(
                        "QLC+-Definition (fixtures/{}). Zum Bearbeiten eine Textkopie eines Modus anlegen:",
                        "QLC+ definition (fixtures/{}). To edit it, create a text copy of one mode:",
                        ti.file
                    ));
                    ui.horizontal_wrapped(|ui| {
                        egui::ComboBox::from_id_salt("qxfmode")
                            .selected_text(
                                ti.ft.modes
                                    .get(st.qxf_copy_mode)
                                    .map(|m| m.name.clone())
                                    .unwrap_or_default(),
                            )
                            .show_ui(ui, |ui| {
                                for (i, m) in ti.ft.modes.iter().enumerate() {
                                    ui.selectable_value(
                                        &mut st.qxf_copy_mode,
                                        i,
                                        tf!("{} ({} Kan.)", "{} ({} ch.)", m.name, m.channels.len()),
                                    );
                                }
                            });
                        if ui
                            .add(skin::Key::new(t("Als bearbeitbare Textdatei kopieren", "Copy as editable text file")))
                            .clicked()
                        {
                            if let Some(m) = ti.ft.modes.get(st.qxf_copy_mode) {
                                let id = config::unique_fixture_id(&show.dir, &format!("{}_custom", ti.ft.id));
                                st.fx_edit = Some(FxEdit {
                                    id: id.clone(),
                                    name: format!("{} ({})", ti.ft.name, m.name),
                                    open_caps: vec![false; m.channels.len()],
                                    channels: m.channels.clone(),
                                    base: None,
                                });
                                st.fx_sel = Some(id);
                            }
                        }
                    });
                    if let Some(m) = ti.ft.modes.get(st.qxf_copy_mode) {
                        ui.add_space(4.0);
                        channel_overview(ui, &m.channels);
                    }
                });
                return;
            }
        }
        ui.label(t(
            "Wähle oben ein Fixture aus oder lege ein neues an.",
            "Choose a fixture above or create a new one.",
        ));
        return;
    }

    let Some(fx) = st.fx_edit.as_mut() else { return };
    let dirty = fx.dirty();
    let mut save = false;
    let mut discard = false;

    let generic = config::is_generic_template(&fx.id);
    let mut export_msg: Option<Result<String, String>> = None;
    section(ui, t("Fixture bearbeiten", "Edit fixture"), |ui| {
        if generic {
            hint(ui, t("Mitgelieferte Vorlage – wird bei Updates automatisch erneuert. Änderungen werden als Kopie gespeichert.", "Shipped template – updated automatically with new versions. Changes are saved as a copy."));
        }
        ui.horizontal_wrapped(|ui| {
            ui.label(t("Name:", "Name:"));
            ui.add(egui::TextEdit::singleline(&mut fx.name).desired_width(260.0));
            let file = show
                .type_info(&fx.id)
                .filter(|ti| !ti.file.is_empty())
                .map(|ti| ti.file.clone())
                .unwrap_or_else(|| format!("{}.{}", fx.id, config::FIXTURE_EXT));
            ui.label(RichText::new(tf!("Datei: fixtures/{file}", "File: fixtures/{file}")).weak());
        });
        ui.horizontal_wrapped(|ui| {
            let save_label = if generic {
                t("Als Kopie speichern", "Save as copy")
            } else {
                t("Speichern", "Save")
            };
            let ctrl_s = dirty && ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::S));
            save = ui.add_enabled(dirty, skin::Key::new(save_label)).on_hover_text(t("Strg+S", "Ctrl+S")).clicked() || ctrl_s;
            discard = ui
                .add_enabled(dirty && fx.base.is_some(), skin::Key::new(t("Änderungen verwerfen", "Discard changes")))
                .clicked();
            if dirty {
                ui.colored_label(YELLOW, t("ungespeicherte Änderungen", "unsaved changes"));
            }
            ui.separator();
            if ui
                .add(skin::Key::new(t("Als QLC+-Datei exportieren …", "Export as QLC+ file …")))
                .on_hover_text(t(
                    "Schreibt export/<name>.qxf (QLC+-Fixture) in den Konfig-Ordner und öffnet ihn – für QLC+ oder andere Programme. \
                     Ruhewerte und Bereiche kommen mit.",
                    "Writes export/<name>.qxf (QLC+ fixture) into the config folder and opens it – for QLC+ or other programs. \
                     Resting values and ranges come along.",
                ))
                .clicked()
            {
                let d = show.dir.join("export");
                let path = d.join(format!("{}.qxf", fx.id));
                let r = std::fs::create_dir_all(&d)
                    .and_then(|_| std::fs::write(&path, crate::qxf::to_qxf("Custom", &fx.name, &fx.channels)))
                    .map_err(|e| e.to_string())
                    .map(|_| {
                        open_path(&d);
                        tf!("export/{}.qxf geschrieben", "export/{}.qxf written", fx.id)
                    });
                export_msg = Some(r);
            }
        });
    });

    ui.add_space(6.0);

    fx.open_caps.resize(fx.channels.len(), false);
    let mut action: Option<RowAction> = None;
    let n = fx.channels.len();
    let all_open = !fx.open_caps.is_empty() && fx.open_caps.iter().all(|o| *o);
    let toggle_all = std::cell::Cell::new(false);
    section_with(
        ui,
        t("Kanäle", "Channels"),
        |ui| {
            toggle_all.set(
                ui.add(skin::Key::new(if all_open {
                    t("⏶ Alle Bereiche zuklappen", "⏶ Collapse all ranges")
                } else {
                    t("⏷ Alle Bereiche aufklappen", "⏷ Expand all ranges")
                }))
                .on_hover_text(t(
                    "Zeigt bei jedem Kanal die Wertebereiche (z. B. Farbrad: 0–9 weiß, 10–19 rot …).",
                    "Shows the value ranges of every channel (e.g. colour wheel: 0–9 white, 10–19 red …).",
                ))
                .clicked(),
            );
        },
        |ui| {
        if toggle_all.get() {
            for o in fx.open_caps.iter_mut() {
                *o = !all_open;
            }
        }
        for c in 0..n {
            ui.push_id(("ch", c), |ui| {
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let ch = &mut fx.channels[c];
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(format!("{:>3}", c + 1)).monospace().strong());
                        egui::ComboBox::from_id_salt("kind")
                            .selected_text(ch.kind.label())
                            .width(150.0)
                            .show_ui(ui, |ui| {
                                for k in ChanKind::all() {
                                    ui.selectable_value(&mut ch.kind, k, k.label());
                                }
                            });
                        ui.add(egui::TextEdit::singleline(&mut ch.label).desired_width(170.0));
                        ui.label(t("Ruhewert", "Rest value"));
                        ui.add(egui::DragValue::new(&mut ch.rest).range(0..=255));
                        let caps_btn = format!(
                            "{} {} ({})",
                            if fx.open_caps[c] { "⏷" } else { "⏵" },
                            t("Bereiche", "Ranges"),
                            ch.caps.len()
                        );
                        if ui.add(skin::Key::new(caps_btn)).clicked() {
                            fx.open_caps[c] = !fx.open_caps[c];
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.add_enabled(n > 1, skin::Key::new(t("Entfernen", "Remove"))).clicked() {
                                action = Some(RowAction::Remove(c));
                            }
                            if ui.add_enabled(c + 1 < n, skin::Key::new("⏷")).clicked() {
                                action = Some(RowAction::Down(c));
                            }
                            if ui.add_enabled(c > 0, skin::Key::new("⏶")).clicked() {
                                action = Some(RowAction::Up(c));
                            }
                        });
                    });
                    if fx.open_caps[c] {
                        ui.separator();
                        ui.indent("caps", |ui| caps_editor(ui, &mut fx.channels[c], bpm));
                    }
                });
            });
        }
        if helped(ui.add(skin::Key::new(t("+ Kanal", "+ Channel"))), "Hängt einen Kanal hinten an.", "Adds a channel at the end.").clicked() {
            fx.channels.push(FixtureChannel {
                kind: ChanKind::Other,
                label: tf!("Kanal {}", "Channel {}", fx.channels.len() + 1),
                rest: 0,
                caps: Vec::new(),
            });
            fx.open_caps.push(false);
        }
    },
    );

    match action {
        Some(RowAction::Up(i)) => {
            fx.channels.swap(i, i - 1);
            fx.open_caps.swap(i, i - 1);
        }
        Some(RowAction::Down(i)) => {
            fx.channels.swap(i, i + 1);
            fx.open_caps.swap(i, i + 1);
        }
        Some(RowAction::Remove(i)) => {
            fx.channels.remove(i);
            fx.open_caps.remove(i);
        }
        None => {}
    }

    if discard {
        if let Some((name, channels)) = fx.base.clone() {
            fx.name = name;
            fx.open_caps = vec![false; channels.len()];
            fx.channels = channels;
        }
    }
    if save {
        if generic {
            // never overwrite a shipped template – it would be replaced again anyway
            fx.id = config::unique_fixture_id(&show.dir, &format!("{}_copy", fx.id));
            if fx.base.as_ref().map_or(false, |(n, _)| *n == fx.name) {
                fx.name = tf!("{} (Kopie)", "{} (copy)", fx.name);
            }
            fx.base = None;
            st.fx_sel = Some(fx.id.clone());
        }
        let r = config::write_fixture_txt(&show.dir, &fx.id, &fx.name, &fx.channels, None);
        if r.is_ok() {
            fx.base = Some((fx.name.clone(), fx.channels.clone()));
        }
        let id = fx.id.clone();
        // a copy made from a patch line: the line uses it from now on
        if r.is_ok() {
            if let Some((line, old, new)) = st.fx_retarget.take() {
                if new == id {
                    if let Some(e) = st.patch.get_mut(line).filter(|e| e.fixture == old) {
                        e.fixture = new;
                        e.mode = None;
                    }
                }
            }
        }
        report(st, shared, r.map(|_| tf!("„{id}“ gespeichert", "“{id}” saved")));
    }
    if let Some(r) = export_msg {
        report(st, shared, r);
    }
}

fn channel_overview(ui: &mut egui::Ui, channels: &[FixtureChannel]) {
    egui::Grid::new("chov").striped(true).show(ui, |ui| {
        for (i, ch) in channels.iter().enumerate() {
            ui.label(format!("{}", i + 1));
            ui.label(ch.label.as_str());
            ui.label(RichText::new(ch.kind.label()).weak());
            let caps: Vec<String> = ch
                .caps
                .iter()
                .take(4)
                .map(|c| format!("{}-{} {}", c.min, c.max, c.label))
                .collect();
            let more = if ch.caps.len() > 4 {
                format!(" … (+{})", ch.caps.len() - 4)
            } else {
                String::new()
            };
            ui.label(RichText::new(format!("{}{more}", caps.join(" · "))).small());
            ui.end_row();
        }
    });
}

fn effect_names() -> [&'static str; 7] {
    [
        t("Aus", "Off"),
        t("Offen", "Open"),
        t("Zu", "Closed"),
        "Strobe",
        t("Zufalls-Strobe", "Random strobe"),
        t("Farbe", "Colour"),
        t("Eigene Beschriftung", "Custom label"),
    ]
}

/// What each kind of range does – shown on hover in the list
fn effect_help(i: usize) -> &'static str {
    match i {
        0 => t("Der Kanal tut in diesem Bereich nichts (z. B. „kein Prisma“).", "The channel does nothing in this range (e.g. “no prism”)."),
        1 => t("Licht an – z. B. Shutter offen.", "Light on – e.g. shutter open."),
        2 => t("Licht aus – z. B. Shutter zu.", "Light off – e.g. shutter closed."),
        3 => t("Blitzt, von langsam bis schnell über den Bereich.", "Flashes, from slow to fast across the range."),
        4 => t("Blitzt unregelmäßig.", "Flashes at random."),
        5 => t("Das Licht hat diese Farbe – z. B. ein Farbrad. Die Vorschau im Live-Tab zeigt sie.", "The light has this colour – e.g. a colour wheel. The preview in the Live tab shows it."),
        _ => t("Nur ein Name für den Bereich, z. B. „Gobo 3“ – steht im Live-Tab neben dem Fader.", "Just a name for the range, e.g. “Gobo 3” – shown next to the fader in the Live tab."),
    }
}

fn effect_index(e: &Effect) -> usize {
    match e {
        Effect::Nothing => 0,
        Effect::Open => 1,
        Effect::Closed => 2,
        Effect::Strobe { random: false, .. } => 3,
        Effect::Strobe { random: true, .. } => 4,
        Effect::Color(..) => 5,
        Effect::Text => 6,
    }
}

fn effect_from_index(i: usize, old: &Effect) -> Effect {
    let (from, to) = match old {
        Effect::Strobe { from, to, .. } => (*from, *to),
        _ => config::DEFAULT_STROBE,
    };
    match i {
        0 => Effect::Nothing,
        1 => Effect::Open,
        2 => Effect::Closed,
        3 => Effect::Strobe { from, to, random: false },
        4 => Effect::Strobe { from, to, random: true },
        5 => Effect::Color([255, 0, 0], None),
        _ => Effect::Text,
    }
}

fn caps_editor(ui: &mut egui::Ui, ch: &mut FixtureChannel, bpm: bool) {
    let names = effect_names();
    let mut remove: Option<usize> = None;
    ui.label(
        RichText::new(t(
            "Bereiche geben Werten dieses Kanals eine Bedeutung, z. B. 0–9 = weiß, 10–19 = rot. Der Live-Tab zeigt dann neben \
             dem Fader, was gerade aktiv ist; Farbe, Offen, Zu und Strobe nutzt auch die Vorschau.",
            "Ranges give values of this channel a meaning, e.g. 0–9 = white, 10–19 = red. The Live tab then shows next to the \
             fader what is active right now; colour, open, closed and strobe are also used by the preview.",
        ))
        .weak()
        .small(),
    );
    egui::Grid::new("capsgrid").striped(true).show(ui, |ui| {
        if !ch.caps.is_empty() {
            for h in [t("Von – bis", "From – to"), t("Wirkung", "Effect"), "", t("Beschriftung", "Label"), ""] {
                ui.label(RichText::new(h).strong().small());
            }
            ui.end_row();
        }
        for (k, cap) in ch.caps.iter_mut().enumerate() {
            ui.push_id(("cap", k), |ui| {
                ui.horizontal(|ui| {
                    ui.add(egui::DragValue::new(&mut cap.min).range(0..=255));
                    ui.label("–");
                    ui.add(egui::DragValue::new(&mut cap.max).range(0..=255));
                });
            });
            let mut idx = effect_index(&cap.effect);
            egui::ComboBox::from_id_salt(("eff", k))
                .selected_text(names[idx])
                .show_ui(ui, |ui| {
                    for (i, name) in names.iter().enumerate() {
                        ui.selectable_value(&mut idx, i, *name).on_hover_text(effect_help(i));
                    }
                })
                .response
                .on_hover_text(effect_help(idx));
            if idx != effect_index(&cap.effect) {
                cap.effect = effect_from_index(idx, &cap.effect);
            }
            ui.push_id(("par", k), |ui| {
                ui.horizontal(|ui| match &mut cap.effect {
                    Effect::Strobe { from, to, .. } => {
                        freq_drag(ui, from, bpm);
                        ui.label("→");
                        freq_drag(ui, to, bpm);
                    }
                    Effect::Color(a, b) => {
                        ui.color_edit_button_srgb(a);
                        let mut two = b.is_some();
                        if ui.checkbox(&mut two, t("2. Farbe", "2nd colour")).changed() {
                            *b = if two { Some([0, 0, 255]) } else { None };
                        }
                        if let Some(bb) = b {
                            ui.color_edit_button_srgb(bb);
                        }
                    }
                    _ => {}
                });
            });
            ui.add(
                egui::TextEdit::singleline(&mut cap.label)
                    .hint_text(t("Bezeichnung", "Label"))
                    .desired_width(170.0),
            );
            if ui.add(skin::Key::new(t("Entfernen", "Remove"))).clicked() {
                remove = Some(k);
            }
            ui.end_row();
        }
    });
    if let Some(k) = remove {
        ch.caps.remove(k);
    }
    if helped(ui.add(skin::Key::new(t("+ Bereich", "+ Range"))), "Ein Wertebereich mit Bedeutung, z. B. 0–9 = weiß, 10–19 = rot.", "A value range with a meaning, e.g. 0–9 = white, 10–19 = red.").clicked() {
        let start = ch.caps.iter().map(|c| c.max as u16 + 1).max().unwrap_or(0).min(255) as u8;
        ch.caps.push(Capability {
            min: start,
            max: 255,
            effect: Effect::Text,
            label: String::new(),
        });
    }
    if ch.caps.iter().any(|c| c.min > c.max) {
        ui.colored_label(RED, t("„von“ ist größer als „bis“", "“from” is greater than “to”"));
    }
}

// ---------------------------------------------------------------------------
// QLC+ library
// ---------------------------------------------------------------------------

fn library_tab(ui: &mut egui::Ui, show: &Show, shared: &Shared, st: &mut UiState) {
    let lib = match library::get() {
        Ok(l) => l,
        Err(e) => {
            ui.colored_label(
                RED,
                tf!("Bibliothek konnte nicht geladen werden: {e}", "Library could not be loaded: {e}"),
            );
            return;
        }
    };

    ui.horizontal_wrapped(|ui| {
        ui.label(t("Suche:", "Search:"));
        ui.add(
            egui::TextEdit::singleline(&mut st.lib_query)
                .hint_text(t(
                    "Hersteller, Modell oder Typ – z. B. „eurolite par“",
                    "manufacturer, model or type – e.g. “eurolite par”",
                ))
                .desired_width(320.0),
        );
        if !st.lib_query.is_empty() && ui.add(skin::Key::new(t("Leeren", "Clear"))).clicked() {
            st.lib_query.clear();
        }
    });
    let query = st.lib_query.trim().to_string();
    if st.lib_last_query.as_deref() != Some(query.as_str()) {
        st.lib_hits = if query.is_empty() {
            Vec::new()
        } else {
            lib.search_grouped(&query)
        };
        st.lib_last_query = Some(query.clone());
    }
    let searching = !query.is_empty();
    let total: usize = if searching {
        st.lib_hits.iter().map(|(_, h)| h.len()).sum()
    } else {
        lib.entries.len()
    };
    ui.label(
        RichText::new(if searching {
            tf!(
                "{total} Treffer bei {} Herstellern",
                "{total} results from {} manufacturers",
                st.lib_hits.len()
            )
        } else {
            tf!(
                "{} Hersteller · {} Fixtures",
                "{} manufacturers · {} fixtures",
                lib.groups.len(),
                lib.entries.len()
            )
        })
        .weak(),
    );
    ui.separator();

    let avail = ui.available_size();
    let height = avail.y;
    // narrow list on the left (manufacturer + model names), more room for details
    let left_w = (avail.x * 0.30).clamp(180.0, 320.0);
    let mut clicked: Option<usize> = None;
    ui.horizontal_top(|ui| {
        // ---- left: manufacturer folders ----
        ui.allocate_ui_with_layout(
            egui::vec2(left_w, height),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
        egui::ScrollArea::both()
            .id_salt("lib-tree")
            .max_height(height)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                // long names: scroll sideways instead of wrapping
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                let force_open = searching && total <= 150;
                let groups: Vec<(usize, &[usize])> = if searching {
                    st.lib_hits.iter().map(|(g, h)| (*g, h.as_slice())).collect()
                } else {
                    lib.groups.iter().enumerate().map(|(g, (_, h))| (g, h.as_slice())).collect()
                };
                if searching && groups.is_empty() {
                    ui.label(t("Nichts gefunden.", "Nothing found."));
                }
                for (gi, hits) in groups {
                    let name = &lib.groups[gi].0;
                    ui.push_id(("manu", gi), |ui| {
                        egui::CollapsingHeader::new(format!("{name}  ({})", hits.len()))
                            .open(if force_open { Some(true) } else { None })
                            .show(ui, |ui| {
                                for &i in hits {
                                    let e = &lib.entries[i];
                                    let label = if e.kind.is_empty() {
                                        e.model.clone()
                                    } else {
                                        format!("{}   ({})", e.model, e.kind)
                                    };
                                    if ui.selectable_label(st.lib_sel == Some(i), label).clicked() {
                                        clicked = Some(i);
                                    }
                                }
                            });
                    });
                }
            });

            },
        );
        ui.separator();

        // ---- right: details + patching ----
        let right_w = ui.available_width();
        ui.allocate_ui_with_layout(
            egui::vec2(right_w, height),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                egui::ScrollArea::both()
                    .id_salt("lib-detail")
                    .max_height(height)
                    .auto_shrink([false, false])
                    .show(ui, |ui| library_detail(ui, lib, show, shared, st));
            },
        );
    });
    if let Some(i) = clicked {
        st.lib_sel = Some(i);
        st.info = None;
    }
}

fn library_detail(
    ui: &mut egui::Ui,
    lib: &'static library::Library,
    show: &Show,
    shared: &Shared,
    st: &mut UiState,
) {
    let Some(i) = st.lib_sel else {
        ui.label(t(
            "Links einen Hersteller aufklappen und ein Fixture wählen.",
            "Expand a manufacturer on the left and pick a fixture.",
        ));
        attribution(ui);
        return;
    };
    let e = &lib.entries[i];
    if st.lib_parsed.as_ref().map(|(j, _)| *j) != Some(i) {
        let parsed = qxf::parse_qxf(&library::slug(&e.manufacturer, &e.model), &lib.text(e)).map(|(ft, _)| ft);
        st.lib_parsed = Some((i, parsed));
        st.lib_mode = 0;
        st.lib_name = e.model.clone();
        st.lib_count = 1;
        st.lib_address = 0;
    }
    let ft = match &st.lib_parsed {
        Some((_, Ok(ft))) => ft.clone(),
        Some((_, Err(err))) => {
            ui.colored_label(RED, tf!("Fixture nicht lesbar: {err}", "Fixture not readable: {err}"));
            return;
        }
        None => return,
    };

    ui.label(RichText::new(format!("{} {}", e.manufacturer.replace('_', " "), e.model)).heading());
    ui.label(RichText::new(tf!("{} · {} Modi", "{} · {} modes", e.kind, ft.modes.len())).weak());
    ui.label(
        RichText::new(if e.custom {
            t("Quelle: eigene Definition (Tino MIDI2DMX)", "Source: own definition (Tino MIDI2DMX)")
        } else {
            t("Quelle: QLC+ Fixture-Bibliothek", "Source: QLC+ fixture library")
        })
        .small()
        .weak(),
    );
    ui.add_space(4.0);
    ui.label(t("Modus:", "Mode:"));
    for (mi, m) in ft.modes.iter().enumerate() {
        if ui
            .selectable_label(
                st.lib_mode == mi,
                tf!("{} ({} Kanäle)", "{} ({} channels)", m.name, m.channels.len()),
            )
            .clicked()
        {
            st.lib_mode = mi;
            st.lib_address = 0;
        }
    }
    let mode = &ft.modes[st.lib_mode.min(ft.modes.len() - 1)];
    let len = mode.channels.len() * st.lib_count.max(1);
    if st.lib_address == 0 {
        st.lib_address = show.next_free_address(&st.patch, st.lib_universe, len).unwrap_or(1);
    }

    egui::CollapsingHeader::new(tf!("Kanäle im Modus „{}“", "Channels in mode “{}”", mode.name))
        .default_open(false)
        .show(ui, |ui| {
            // capability lists can be long: scroll sideways instead of overflowing
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
            channel_overview(ui, &mode.channels)
        });

    ui.add_space(4.0);
    egui::Grid::new("libpatch").num_columns(2).show(ui, |ui| {
        ui.label(t("Name im Patch", "Name in patch"));
        ui.add(egui::TextEdit::singleline(&mut st.lib_name).desired_width(220.0));
        ui.end_row();
        ui.label("Uni.");
        if ui
            .add(egui::DragValue::new(&mut st.lib_universe).range(0..=config::MAX_UNIVERSE))
            .changed()
        {
            st.lib_address = 0;
        }
        ui.end_row();
        ui.label(t("Startadresse", "Start address"));
        ui.horizontal(|ui| {
            ui.add(egui::DragValue::new(&mut st.lib_address).range(1..=512));
            if helped(ui.add(skin::Key::new(t("nächste freie", "next free"))), "Setzt die erste freie Adresse im Universum, an der das Gerät Platz hat.", "Sets the first free address in the universe where the device fits.").clicked() {
                st.lib_address = show.next_free_address(&st.patch, st.lib_universe, len).unwrap_or(1);
            }
        });
        ui.end_row();
        ui.label(t("Anzahl", "Amount"));
        ui.add(egui::DragValue::new(&mut st.lib_count).range(1..=512));
        ui.end_row();
    });

    let install = |st: &mut UiState| -> Result<String, String> {
        config::install_qxf(&show.dir, &library::slug(&e.manufacturer, &e.model), &lib.text(e)).map_err(
            |err| {
                st.info = Some((false, err.clone()));
                err
            },
        )
    };

    ui.add_space(4.0);
    // opened from a line whose fixture is missing: put this one on that line
    if let Some(i) = st.replace_fx.filter(|&i| st.lib_in_win && i < st.patch.len()) {
        if ui
            .add(skin::Key::new(tf!("Für „{}“ einsetzen", "Use for “{}”", st.patch[i].name)).fill(skin::KEY_LIT))
            .on_hover_text(t("Adresse, Name und Gruppe des Geräts bleiben.", "The device keeps its address, name and group."))
            .clicked()
        {
            st.patch[i].fixture = format!("{}{}", config::LIB_PREFIX, library::slug(&e.manufacturer, &e.model));
            st.patch[i].mode = (ft.modes.len() > 1).then(|| mode.name.clone());
            st.info = Some((true, tf!("„{}“ eingesetzt – Speichern nicht vergessen", "“{}” set – don't forget to save", e.model)));
            st.add_win = false;
            st.replace_fx = None;
        }
        return;
    }
    ui.horizontal_wrapped(|ui| {
        if ui
            .add(skin::Key::new(t("Zum Patch hinzufügen", "Add to patch")))
            .on_hover_text(tf!(
                "Benutzt das Fixture direkt aus der Bibliothek und speichert {}.",
                "Uses the fixture straight from the library and saves {}.",
                show.patch_file
            ))
            .clicked()
        {
            let id = format!("{}{}", config::LIB_PREFIX, library::slug(&e.manufacturer, &e.model));
            st.patch.push(PatchEntry {
                name: if st.lib_name.trim().is_empty() {
                    e.model.clone()
                } else {
                    st.lib_name.trim().to_string()
                },
                fixture: id,
                universe: st.lib_universe,
                address: st.lib_address.max(1),
                mode: (ft.modes.len() > 1).then(|| mode.name.clone()),
                count: st.lib_count.max(1),
                spacing: None,
                shared: Vec::new(),
                labels: Vec::new(),
                addresses: Vec::new(),
                notes: Vec::new(),
                group: String::new(),
                stage: 0,
            });
            let r = config::write_patch(&show.dir, &config::patch_path(&show.dir, &show.patch_name), &st.patch, &st.groups);
            if r.is_ok() {
                st.patch_base = st.patch.clone();
                st.groups_base = st.groups.clone();
            }
            let addr = st.lib_address;
            st.lib_address = 0;
            let file = show.patch_file.clone();
            report(
                st,
                shared,
                r.map(|_| {
                    tf!(
                        "„{}“ ab Adresse {addr} gepatcht ({file})",
                        "“{}” patched from address {addr} ({file})",
                        e.model
                    )
                }),
            );
        }
        if ui
            .add(skin::Key::new(t("In Meine Fixtures kopieren", "Copy to My Fixtures")))
            .on_hover_text(t(
                "Nur nötig, wenn du das Fixture anpassen willst.",
                "Only needed if you want to modify the fixture.",
            ))
            .clicked()
        {
            if let Ok(id) = install(st) {
                report(st, shared, Ok(tf!("fixtures/{id}.qxf angelegt", "fixtures/{id}.qxf created")));
            }
        }
    });
    info_line(ui, st);
    attribution(ui);
}

fn attribution(ui: &mut egui::Ui) {
    ui.add_space(8.0);
    ui.label(
        RichText::new(tf!(
            "Fixture-Bibliothek: größtenteils aus QLC+ (qlcplus.org, Apache License 2.0), ergänzt um eigene Einträge · {}",
            "Fixture library: mostly from QLC+ (qlcplus.org, Apache License 2.0), plus own entries · {}",
            library::VERSION.lines().next().unwrap_or("")
        ))
        .weak()
        .small(),
    );
}

// ---------------------------------------------------------------------------
// Settings
// ---------------------------------------------------------------------------

fn st_ip(text: &str) -> Option<std::net::Ipv4Addr> {
    text.trim().parse().ok()
}

/// Output type choices in the UI (one output per universe)
fn out_choice(k: &OutKind) -> usize {
    match k {
        OutKind::ArtNet(None) => 0,
        OutKind::ArtNet(Some(_)) => 1,
        OutKind::Sacn(None) => 2,
        OutKind::Sacn(Some(_)) => 3,
        OutKind::Osc(_) => 4,
        OutKind::Ola => 5,
        OutKind::EnttecPro(_) => 6,
        OutKind::OpenDmx(_) => 7,
        OutKind::Udmx => 8,
        OutKind::EurolitePro(_) => 9,
        OutKind::Dmx4all(_) => 10,
        OutKind::Off => 11,
    }
}

const OUT_CHOICES: usize = 12;

fn out_choice_label(i: usize) -> &'static str {
    match i {
        0 => t("Art-Net (Standard-IP)", "Art-Net (default IP)"),
        1 => t("Art-Net an eigene IP", "Art-Net to own IP"),
        2 => "sACN (E1.31) Multicast",
        3 => t("sACN (E1.31) an eigene IP", "sACN (E1.31) to own IP"),
        4 => "OSC",
        5 => t("OLA (auf diesem Rechner)", "OLA (on this computer)"),
        6 => "Enttec Pro / DMXking / Eurolite PRO MK2 …",
        7 => t("Open DMX / FTDI-Adapter", "Open DMX / FTDI adapter"),
        8 => "uDMX",
        9 => t("Eurolite USB-DMX512 PRO (alt, ohne MK2)", "Eurolite USB-DMX512 PRO (old, not MK2)"),
        10 => "DMX4ALL USB-DMX (Stage-Profi …)",
        _ => t("aus", "off"),
    }
}

fn outputs_section(ui: &mut egui::Ui, show: &Show, shared: &Arc<Shared>, st: &mut UiState, ip_ok: &mut bool) {
    let now = ui.input(|i| i.time);
    if st.usb_ports_t == 0.0 || now - st.usb_ports_t > 3.0 {
        st.usb_ports = crate::usb::list_ports();
        st.usb_ports_t = now.max(0.001);
    }
    let statuses = shared.usb_status.lock().map(|g| g.clone()).unwrap_or_default();
    let Some(s) = st.settings.as_mut() else { return };
    let ports = &st.usb_ports;
    let out_ip = &mut st.out_ip;

    // universes: patch, MIDI mapping (incl. unsaved), configured outputs
    let mut unis = show.universes_in_use();
    unis.extend(s.midi.iter().flatten().map(|m| m.universe));
    unis.extend(s.outputs.iter().map(|o| o.universe));
    unis.sort_unstable();
    unis.dedup();

    section(ui, t("Ausgänge je Universum", "Outputs per universe"), |ui| {
        egui::Grid::new("outgrid").striped(true).num_columns(4).show(ui, |ui| {
            for h in ["Uni.", t("Ausgang", "Output"), t("Ziel / Port", "Target / port"), "Status"] {
                ui.label(RichText::new(h).strong());
            }
            ui.end_row();
            for &u in &unis {
                let idx = s.outputs.iter().position(|o| o.universe == u);
                let cur = idx.map(|i| s.outputs[i].kind.clone()).unwrap_or(OutKind::ArtNet(None));
                let extra = s.outputs.iter().filter(|o| o.universe == u).count().saturating_sub(1);
                ui.label(format!("{u}"));

                // type
                let mut choice = out_choice(&cur);
                let before = choice;
                egui::ComboBox::from_id_salt(("outkind", u))
                    .selected_text(out_choice_label(choice))
                    .width(250.0)
                    .show_ui(ui, |ui| {
                        for i in 0..OUT_CHOICES {
                            // a line between network, USB and off
                            if i == 6 || i == OUT_CHOICES - 1 {
                                ui.separator();
                            }
                            ui.selectable_value(&mut choice, i, out_choice_label(i));
                        }
                    });
                let mut kind = cur.clone();
                if choice != before {
                    kind = match choice {
                        0 => OutKind::ArtNet(None),
                        1 => OutKind::ArtNet(Some(s.artnet_ip)),
                        2 => OutKind::Sacn(None),
                        3 => OutKind::Sacn(Some(s.artnet_ip)),
                        4 => OutKind::Osc(std::net::SocketAddrV4::new(std::net::Ipv4Addr::LOCALHOST, crate::netout::OSC_DEFAULT_PORT)),
                        5 => OutKind::Ola,
                        6 => OutKind::EnttecPro(String::new()),
                        7 => OutKind::OpenDmx(String::new()),
                        8 => OutKind::Udmx,
                        9 => OutKind::EurolitePro(String::new()),
                        10 => OutKind::Dmx4all(String::new()),
                        _ => OutKind::Off,
                    };
                    match &kind {
                        OutKind::ArtNet(Some(ip)) | OutKind::Sacn(Some(ip)) => {
                            out_ip.insert(u, ip.to_string());
                        }
                        OutKind::Osc(a) => {
                            out_ip.insert(u, a.to_string());
                        }
                        _ => {}
                    }
                }

                // target / port
                match &mut kind {
                    OutKind::ArtNet(None) => {
                        ui.label(RichText::new(format!("{}", s.artnet_ip)).weak());
                    }
                    OutKind::Sacn(None) => {
                        let su = crate::netout::sacn_universe(u);
                        ui.label(RichText::new(tf!("{} · sACN-Universum {su}", "{} · sACN universe {su}", crate::netout::sacn_multicast(su))).weak())
                            .on_hover_text(t("sACN zählt Universen ab 1: Universum 0 hier = sACN-Universum 1.", "sACN counts universes from 1: universe 0 here = sACN universe 1."));
                    }
                    OutKind::Osc(a) => {
                        let txt = out_ip.entry(u).or_insert_with(|| a.to_string());
                        ui.horizontal(|ui| {
                            ui.add(egui::TextEdit::singleline(txt).desired_width(150.0).hint_text("IP:Port"))
                                .on_hover_text(t("Ziel als IP:Port. Gesendet wird /<Universum>/dmx/<Kanal> mit 0–1, Kanäle ab 0 – wie bei QLC+.", "Target as IP:port. Sends /<universe>/dmx/<channel> with 0–1, channels from 0 – as QLC+ does."));
                            let parsed = if txt.contains(':') { txt.trim().parse().ok() } else { format!("{}:{}", txt.trim(), crate::netout::OSC_DEFAULT_PORT).parse().ok() };
                            match parsed {
                                Some(v) => *a = v,
                                None => {
                                    *ip_ok = false;
                                    ui.colored_label(RED, t("ungültig", "invalid"));
                                }
                            }
                        });
                    }
                    OutKind::Ola => {
                        ui.label(RichText::new(format!("127.0.0.1:{}", crate::netout::OLA_PORT)).weak());
                    }
                    OutKind::ArtNet(Some(ip)) | OutKind::Sacn(Some(ip)) => {
                        let txt = out_ip.entry(u).or_insert_with(|| ip.to_string());
                        ui.horizontal(|ui| {
                            ui.add(egui::TextEdit::singleline(txt).desired_width(130.0));
                            match st_ip(txt) {
                                Some(v) => *ip = v,
                                None => {
                                    *ip_ok = false;
                                    ui.colored_label(RED, t("ungültig", "invalid"));
                                }
                            }
                        });
                    }
                    OutKind::EnttecPro(port) | OutKind::OpenDmx(port) | OutKind::EurolitePro(port) | OutKind::Dmx4all(port) => {
                        let shown = if port.is_empty() {
                            t("automatisch", "automatic").to_string()
                        } else {
                            ports
                                .iter()
                                .find(|p| p.name == *port)
                                .map(|p| p.label())
                                .unwrap_or_else(|| tf!("{} (nicht angesteckt)", "{} (not plugged in)", port))
                        };
                        egui::ComboBox::from_id_salt(("outport", u))
                            .selected_text(shown)
                            .width(260.0)
                            .show_ui(ui, |ui| {
                                if ui.selectable_label(port.is_empty(), t("automatisch", "automatic")).clicked() {
                                    port.clear();
                                }
                                for p in ports {
                                    let label = p.label();
                                    if ui.selectable_label(*port == p.name, label).clicked() {
                                        *port = p.name.clone();
                                    }
                                }
                            });
                    }
                    OutKind::Udmx | OutKind::Off => {
                        ui.label("");
                    }
                }

                // status
                if kind.is_usb() || kind == OutKind::Ola {
                    match statuses.iter().find(|x| x.kind == kind) {
                        Some(x) => {
                            ui.colored_label(usb_color(x.level), x.text.as_str());
                        }
                        None => {
                            ui.label(RichText::new(t("nach dem Speichern aktiv", "active after saving")).weak());
                        }
                    }
                } else if extra > 0 {
                    ui.label(RichText::new(tf!("+{extra} weitere (config.txt)", "+{extra} more (config.txt)")).weak());
                } else {
                    ui.label("");
                }
                ui.end_row();

                // write back: Art-Net to the default IP is the default and needs no line
                if kind != cur {
                    match (idx, &kind) {
                        (Some(i), OutKind::ArtNet(None)) => {
                            s.outputs.retain(|o| o.universe != u);
                            let _ = i;
                        }
                        (Some(i), k) => s.outputs[i].kind = k.clone(),
                        (None, OutKind::ArtNet(None)) => {}
                        (None, k) => s.outputs.push(OutputCfg { universe: u, kind: k.clone() }),
                    }
                }
            }
        });
        // settings that only matter for some outputs: shown when one of them is used
        let any_sacn = s.outputs.iter().any(|o| matches!(o.kind, OutKind::Sacn(_)));
        let any_open = s.outputs.iter().any(|o| matches!(o.kind, OutKind::OpenDmx(_) | OutKind::EurolitePro(_)));
        if any_sacn || any_open {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if any_sacn {
                    ui.label(t("sACN-Priorität", "sACN priority"));
                    ui.add(egui::DragValue::new(&mut s.sacn_priority).range(0..=200)).on_hover_text(t(
                        "0–200, Standard 100. Sendet ein Hauspult mit höherer Priorität, übernimmt es – ohne Kabel umzustecken.",
                        "0–200, default 100. If a house desk sends with a higher priority, it takes over – no re-plugging.",
                    ));
                    ui.add_space(16.0);
                }
                if any_open {
                    ui.label(t("Open-DMX-Bildrate", "Open DMX frame rate"));
                    ui.add(egui::DragValue::new(&mut s.open_dmx_hz).range(5..=44).suffix(" Hz")).on_hover_text(t(
                        "Bilder pro Sekunde für Open-DMX-Adapter (Standard 30). Flackert ein billiger Klon, die Rate senken.",
                        "Frames per second for Open DMX adapters (default 30). If a cheap clone flickers, lower the rate.",
                    ));
                }
            });
        }
        ui.add_space(4.0);
        hint(ui, t("Ein Universum wird nur gesendet, wenn ihm ein MIDI-Kanal zugeordnet ist. USB-Adapter: Enttec Pro und \
                 kompatible (DMXking ultraDMX, Eurolite USB-DMX512 PRO MK2 …) und DMX4ALL brauchen den FTDI-Treiber; uDMX unter \
                 Windows den WinUSB-Treiber (Zadig); der alte Eurolite PRO (ohne MK2) den Treiber von eurolite.de.", "A universe is only sent when a MIDI channel is mapped to it. USB adapters: Enttec Pro and compatibles \
                 (DMXking ultraDMX, Eurolite USB-DMX512 PRO MK2 …) and DMX4ALL need the FTDI driver; uDMX on Windows the WinUSB \
                 driver (Zadig); the old Eurolite PRO (not MK2) the driver from eurolite.de."));
        hint(ui, t("Netzwerk: sACN (E1.31) zählt Universen ab 1 – Universum 0 hier ist sACN-Universum 1. OSC sendet \
                 /<Universum>/dmx/<Kanal> (0–1) wie QLC+. OLA braucht den laufenden OLA-Dienst (olad) auf diesem Rechner.", "Network: sACN (E1.31) counts universes from 1 – universe 0 here is sACN universe 1. OSC sends \
                 /<universe>/dmx/<channel> (0–1) like QLC+. OLA needs the OLA daemon (olad) running on this computer."));
        hint(ui, t("Status: grün = Adapter hat geantwortet. Gelb = Port ist offen, aber nicht bestätigt (Open DMX kann \
                 nie antworten). Rot = nicht verbunden. „automatisch“ sucht einen passenden FTDI-Adapter.", "Status: green = the adapter answered. Yellow = port open but not confirmed (an Open DMX can never \
                 answer). Red = not connected. “automatic” looks for a matching FTDI adapter."));
    });
}

/// The help box at the top of the settings: how MIDI becomes light, the limits, the colours
fn settings_help(ui: &mut egui::Ui, show: &Show) {
    let used = show.midi.iter().filter(|m| m.is_some()).count();
    egui::CollapsingHeader::new(RichText::new(t("So wird aus MIDI Licht – Universen, Blöcke, Grenzen", "How MIDI becomes light – universes, blocks, limits")).strong().color(INFO))
        .id_salt("settingshelp")
        .default_open(true)
        .show(ui, |ui| {
            egui::Frame::NONE
                .fill(Color32::from_rgb(28, 36, 48))
                .stroke(egui::Stroke::new(1.0_f32, Color32::from_rgb(0x55, 0x48, 0x36)))
                .corner_radius(6.0)
                .inner_margin(10.0)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let p = |ui: &mut egui::Ui, de: &str, en: &str| {
                        ui.label(if i18n::en() { en } else { de });
                    };
                    ui.label(RichText::new(t("Grundidee", "The idea")).strong());
                    p(ui,
                      "• Jede MIDI-Note steuert genau einen DMX-Kanal. Die Velocity ist der Wert (0–127 → 0–255), Note aus = Ruhewert des Kanals.",
                      "• Every MIDI note drives exactly one DMX channel. The velocity is the value (0–127 → 0–255), note off = the channel's rest value.");
                    p(ui,
                      "• Ein MIDI-Kanal hat 128 Noten – er steuert also 128 DMX-Kanäle am Stück. Das nennen wir einen Block.",
                      "• A MIDI channel has 128 notes – so it drives 128 DMX channels in a row. We call that a block.");
                    p(ui,
                      "• Ein DMX-Universum hat 512 Kanäle = 4 Blöcke. Ein volles Universum braucht also 4 MIDI-Kanäle: \
                       Block 1 = DMX 1–128, Block 2 = 129–256, Block 3 = 257–384, Block 4 = 385–512.",
                      "• A DMX universe has 512 channels = 4 blocks. A full universe takes 4 MIDI channels: \
                       block 1 = DMX 1–128, block 2 = 129–256, block 3 = 257–384, block 4 = 385–512.");
                    p(ui,
                      "• Standard: MIDI 1–4 → Universum 0 (Blöcke 1–4), MIDI 5–8 → Universum 1. Welche Note eine Lampe hat, steht im Patch in der Spalte MIDI.",
                      "• Default: MIDI 1–4 → universe 0 (blocks 1–4), MIDI 5–8 → universe 1. Which notes a device has is shown in the patch, column MIDI.");
                    ui.add_space(6.0);
                    ui.label(RichText::new(t("Grenzen", "Limits")).strong());
                    p(ui,
                      "• 16 MIDI-Kanäle × 128 Noten = 2048 DMX-Kanäle = höchstens 4 volle Universen pro Plugin. Mehr: ein zweites Plugin auf einer anderen Spur.",
                      "• 16 MIDI channels × 128 notes = 2048 DMX channels = at most 4 full universes per plugin. More: a second plugin on another track.");
                    p(ui,
                      "• Velocity hat nur 128 Stufen: DMX-Werte gehen in 2er-Schritten. Feiner und für Fades: MIDI-CC (CC-Nummer = Note) oder Poly-Aftertouch.",
                      "• Velocity has only 128 steps: DMX values move in steps of 2. Finer and for fades: MIDI CC (CC number = note) or poly aftertouch.");
                    p(ui,
                      "• Eigene MIDI-Noten (Patch ▸ „Eigene Belegung“) legen einzelne Kanäle auf eine andere Note – die Note steuert dann nur noch diesen Kanal.",
                      "• Custom MIDI notes (patch ▸ “Custom notes”) put single channels on another note – that note then drives only this channel.");
                    p(ui,
                      "• Universen zählen hier ab 0 wie bei Art-Net. sACN zählt ab 1: Universum 0 hier = sACN-Universum 1. DMX sendet höchstens 44-mal pro Sekunde.",
                      "• Universes count from 0 here, as in Art-Net. sACN counts from 1: universe 0 here = sACN universe 1. DMX sends at most 44 times a second.");
                    ui.label(RichText::new(tf!("Gerade belegt: {used} von 16 MIDI-Kanälen.", "In use now: {used} of 16 MIDI channels.")).color(INFO));
                    ui.add_space(6.0);
                    ui.label(RichText::new(t("Farben und Zeichen", "Colours and signs")).strong());
                    ui.horizontal_wrapped(|ui| {
                        ui.colored_label(GREEN, t("✔ grün = läuft", "✔ green = running"));
                        ui.label("·");
                        ui.colored_label(YELLOW, t("⚠ gelb = geändert, übersteuert oder prüfen", "⚠ yellow = changed, overridden or check it"));
                        ui.label("·");
                        ui.colored_label(RED, t("✖ rot = Fehler, Blackout oder Test", "✖ red = error, blackout or test"));
                        ui.label("·");
                        ui.colored_label(INFO, t("sandfarben = Info (Adressen, Noten, „Meine Fixtures“)", "sand = info (addresses, notes, “My Fixtures”)"));
                    });
                    ui.add_space(6.0);
                    ui.label(RichText::new(t("Begriffe", "Terms")).strong());
                    p(ui,
                      "Gerät = ein Licht im Patch (z. B. „PAR 1“). Fixture = die Beschreibung eines Gerätetyps: welcher Kanal was macht. \
                       Modus = eine Kanal-Belegung der Fixture (z. B. 8 Kanäle). Startadresse = erster DMX-Kanal des Geräts. \
                       Gruppe = zum Sortieren und für die Bühnenansicht.",
                      "Device = one light in the patch (e.g. “PAR 1”). Fixture = the description of a device type: which channel does what. \
                       Mode = one channel layout of the fixture (e.g. 8 channels). Start address = the device's first DMX channel. \
                       Group = for sorting and for the stage view.");
                });
        });
}

fn settings_tab(ui: &mut egui::Ui, show: &Show, params: &BridgeParams, shared: &Arc<Shared>, st: &mut UiState) {
    let mut ip_ok = true;

    // order by how often it's needed: how it all fits together, where the light goes,
    // which MIDI drives what – then looks, folder, REAPER, about
    settings_help(ui, show);
    ui.add_space(6.0);
    outputs_section(ui, show, shared, st, &mut ip_ok);
    ui.add_space(6.0);
    // ---- Art-Net details (left) | nodes on the network (right) ----
    if let Some(s) = st.settings.as_mut() {
        let ip_text = &mut st.ip_text;
        ui.columns(2, |cols| {
            section(&mut cols[0], "Art-Net", |ui| {
                egui::Grid::new("netgrid").num_columns(2).show(ui, |ui| {
                    ui.label(t("IP des Nodes", "Node IP"));
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(ip_text).desired_width(130.0));
                        if ui.add(skin::Key::new("Broadcast")).clicked() {
                            *ip_text = "255.255.255.255".into();
                        }
                    });
                    ui.end_row();
                    match st_ip(ip_text) {
                        Some(ip) => s.artnet_ip = ip,
                        None => {
                            ip_ok = false;
                            ui.label("");
                            ui.colored_label(RED, t("ungültige IP", "invalid IP"));
                            ui.end_row();
                        }
                    }
                    ui.label("Port");
                    ui.horizontal(|ui| {
                        ui.add(egui::DragValue::new(&mut s.artnet_port).range(1..=65535));
                        if ui
                            .add_enabled(s.artnet_port != 6454, skin::Key::new(t("Standard", "Default")))
                            .clicked()
                        {
                            s.artnet_port = 6454;
                        }
                    });
                    ui.end_row();
                    ui.label(t("Wiederholrate", "Refresh rate"));
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::DragValue::new(&mut s.refresh_hz)
                                .range(1.0..=44.0)
                                .speed(0.5)
                                .suffix(" Hz"),
                        );
                        if ui
                            .add_enabled((s.refresh_hz - 40.0).abs() > 0.01, skin::Key::new(t("Standard", "Default")))
                            .clicked()
                        {
                            s.refresh_hz = 40.0;
                        }
                    });
                    ui.end_row();
                    ui.label("MIDI-CCs");
                    ui.checkbox(&mut s.cc_input, t("als Werte annehmen (Fades)", "accept as values (fades)"));
                    ui.end_row();
                });
                if helped(ui.add(skin::Key::new(t("Alles auf Standard", "Reset all to default"))), "Setzt alle Einstellungen dieses Bereichs zurück (noch nicht gespeichert).", "Resets all settings of this section (not saved yet).").clicked() {
                    *ip_text = "255.255.255.255".into();
                    s.artnet_port = 6454;
                    s.refresh_hz = 40.0;
                    s.cc_input = true;
                }
                ui.add_space(4.0);
                hint(ui, t("Die IP des Art-Net-Nodes, nicht die deines Rechners. Broadcast erreicht alle Geräte, \
                         Unicast an die Node-IP ist zuverlässiger.", "The IP of the Art-Net node, not of your computer. Broadcast reaches every device; \
                         unicast to the node IP is more reliable."));
            });

            section(&mut cols[1], t("Nodes im Netz", "Nodes on the network"), |ui| {
                nodes_panel(ui, shared, st_ip(ip_text), ip_text);
            });
        });
    }

    ui.add_space(6.0);


    // ---- row 2: MIDI mapping as a list – only what is in use, more on demand ----
    if let Some(s) = st.settings.as_mut() {
        section(ui, t("MIDI-Kanal → Universum / Block", "MIDI channel → universe / block"), |ui| {
            hint(ui, t("Ein MIDI-Kanal hat 128 Noten und steuert damit 128 DMX-Kanäle = ein Block. \
                     Ein Universum (512 Kanäle) braucht 4 Blöcke: Block 1 = DMX 1–128, Block 2 = 129–256 usw.", "A MIDI channel has 128 notes and so drives 128 DMX channels = one block. \
                     A universe (512 channels) takes 4 blocks: block 1 = DMX 1–128, block 2 = 129–256 and so on."));
            let used: Vec<usize> = (0..16).filter(|&c| s.midi[c].is_some()).collect();
            let mut remove: Option<usize> = None;
            let mut moved: Option<(usize, usize)> = None;
            egui::Grid::new("midimap").striped(true).num_columns(5).show(ui, |ui| {
                for h in [t("MIDI-Kanal", "MIDI channel"), t("Universum", "Universe"), "Block", "DMX", ""] {
                    ui.label(RichText::new(h).strong());
                }
                ui.end_row();
                if used.is_empty() {
                    ui.label(RichText::new(t("– keine Zuordnung –", "– no mapping –")).weak());
                    ui.end_row();
                }
                for &ch in &used {
                    // the MIDI channel itself can be changed to any free one
                    let mut to = ch;
                    egui::ComboBox::from_id_salt(("mch", ch))
                        .selected_text(format!("MIDI {}", ch + 1))
                        .width(90.0)
                        .show_ui(ui, |ui| {
                            for c in (0..16).filter(|c| *c == ch || !used.contains(c)) {
                                ui.selectable_value(&mut to, c, format!("MIDI {}", c + 1));
                            }
                        });
                    if to != ch {
                        moved = Some((ch, to));
                    }
                    if let Some(m) = s.midi[ch].as_mut() {
                        ui.add(egui::DragValue::new(&mut m.universe).range(0..=config::MAX_UNIVERSE));
                        egui::ComboBox::from_id_salt(("blk", ch))
                            .selected_text(format!("{}", m.block + 1))
                            .width(40.0)
                            .show_ui(ui, |ui| {
                                for b in 0..4u8 {
                                    ui.selectable_value(&mut m.block, b, format!("{}", b + 1));
                                }
                            });
                        ui.label(format!("{}–{}", m.first_slot() + 1, m.first_slot() + BLOCK_SIZE));
                    }
                    if ui.add(skin::Key::new(RichText::new("×").size(19.0)).small()).on_hover_text(t("Zuordnung entfernen", "Remove mapping")).clicked() {
                        remove = Some(ch);
                    }
                    ui.end_row();
                }
            });
            if let Some((from, to)) = moved {
                s.midi[to] = s.midi[from].take();
            }
            if let Some(ch) = remove {
                s.midi[ch] = None;
            }
            ui.horizontal(|ui| {
                let free = (0..16).find(|&c| s.midi[c].is_none());
                if ui
                    .add_enabled(free.is_some(), skin::Key::new(t("+ Zuordnung hinzufügen", "+ Add mapping")))
                    .on_hover_text(t("Nächster freier MIDI-Kanal, auf den nächsten freien Block", "Next free MIDI channel, onto the next free block"))
                    .clicked()
                {
                    if let Some(c) = free {
                        // the first block (universe, block) no mapping uses yet
                        let taken: Vec<(u16, u8)> = s.midi.iter().flatten().map(|m| (m.universe, m.block)).collect();
                        let next = (0..=config::MAX_UNIVERSE)
                            .flat_map(|u| (0..4u8).map(move |b| (u, b)))
                            .find(|k| !taken.contains(k))
                            .unwrap_or((0, 0));
                        s.midi[c] = Some(MidiTarget { universe: next.0, block: next.1 });
                    }
                }
                if helped(ui.add(skin::Key::new(t("Standard-Zuordnung", "Default mapping"))), "MIDI-Kanal 1–4 → Universum 0, Blöcke 1–4 usw.", "MIDI channels 1–4 → universe 0, blocks 1–4 and so on.").clicked() {
                    s.midi = config::default_midi_map();
                }
            });
        });
    }


    // ---- save / discard settings ----
    let dirty = st.settings != st.settings_base;
    ui.horizontal_wrapped(|ui| {
        if ui
            .add_enabled(dirty && ip_ok, skin::Key::new(t("Einstellungen speichern", "Save settings")))
            .clicked()
        {
            if let Some(s) = st.settings.clone() {
                let r = config::write_config(&show.dir, &s)
                    .map(|_| t("config.txt gespeichert", "config.txt saved").to_string());
                if r.is_ok() {
                    st.settings_base = Some(s);
                }
                report(st, shared, r);
            }
        }
        if ui.add_enabled(dirty, skin::Key::new(t("Änderungen verwerfen", "Discard changes"))).clicked() {
            let s = show.settings();
            st.ip_text = s.artnet_ip.to_string();
            st.settings = Some(s.clone());
            st.settings_base = Some(s);
        }
        if dirty {
            ui.colored_label(YELLOW, t("ungespeicherte Änderungen", "unsaved changes"));
        }
    });
    info_line(ui, st);
    ui.add_space(6.0);

    // ---- row 3: display (left) | config folder (right) ----
    let mut prefs = st.prefs.clone();
    let mut window_reset = false;
    let mut dir_action: Option<u8> = None;
    let dir_edit = &mut st.dir_edit;
    ui.columns(2, |cols| {
        section(&mut cols[0], t("Darstellung", "Display"), |ui| {
            egui::Grid::new("dispgrid").num_columns(2).show(ui, |ui| {
                ui.label(t("Sprache", "Language"));
                ui.horizontal(|ui| {
                    ui.radio_value(&mut prefs.english, true, "English");
                    ui.radio_value(&mut prefs.english, false, "Deutsch");
                });
                ui.end_row();
                ui.label(t("Frequenzen", "Frequencies"));
                ui.horizontal(|ui| {
                    ui.radio_value(&mut prefs.bpm, false, "Hz");
                    ui.radio_value(&mut prefs.bpm, true, "BPM");
                });
                ui.end_row();
                ui.label(t("MIDI-Noten", "MIDI notes"));
                ui.horizontal(|ui| {
                    ui.radio_value(&mut prefs.notes, NoteFmt::Number, t("Zahl", "Number"));
                    ui.radio_value(&mut prefs.notes, NoteFmt::Name, "Name");
                    ui.radio_value(&mut prefs.notes, NoteFmt::Both, t("beides", "both"));
                });
                ui.end_row();
                ui.label("Art-Net-Monitor");
                ui.horizontal(|ui| {
                    ui.radio_value(&mut prefs.phosphor, false, t("schlicht", "plain"));
                    ui.radio_value(&mut prefs.phosphor, true, t("Phosphor (Tinotronix)", "Phosphor (Tinotronix)"))
                        .on_hover_text(t(
                            "Grüner Leuchtschirm mit Nachglühen im Messgeräte-Rahmen",
                            "Green phosphor screen with afterglow in an instrument frame",
                        ));
                });
                ui.end_row();
                ui.label(t("Fenster", "Window"));
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("{:.0} × {:.0}", prefs.window.0, prefs.window.1)).weak(),
                    );
                    if ui
                        .add_enabled(
                            prefs.window != config::DEFAULT_WINDOW,
                            skin::Key::new(t("Standardgröße", "Default size")),
                        )
                        .clicked()
                    {
                        prefs.window = config::DEFAULT_WINDOW;
                        window_reset = true;
                    }
                });
                ui.end_row();
                ui.label(t("Info unter Kacheln", "Info below tiles"));
                egui::ComboBox::from_id_salt("tileinfo2")
                    .selected_text(tile_info_label(prefs.tile))
                    .show_ui(ui, |ui| {
                        for ti in [TileInfo::Nothing, TileInfo::Address, TileInfo::Dimmer, TileInfo::Midi] {
                            ui.selectable_value(&mut prefs.tile, ti, tile_info_label(ti));
                        }
                    });
                ui.end_row();
                ui.label(t("Fader-Werte", "Fader values"));
                ui.horizontal(|ui| {
                    ui.radio_value(&mut prefs.value_fmt, 0, "DEC");
                    ui.radio_value(&mut prefs.value_fmt, 1, "%");
                    ui.radio_value(&mut prefs.value_fmt, 2, "HEX");
                });
                ui.end_row();
            });
            hint(ui, t("Zoom oben rechts, Fenstergröße per Griff unten rechts oder am Reaper-Fensterrand. \
                     Alles hier gilt für alle Projekte (ui.txt im Konfig-Ordner).", "Zoom: top right. Window size: grip in the bottom-right corner or Reaper's window edge. \
                     Everything here applies to all projects (ui.txt in the config folder)."));
        });

        section(&mut cols[1], t("Konfig-Ordner", "Config folder"), |ui| {
            ui.add(egui::TextEdit::singleline(dir_edit).desired_width(f32::INFINITY));
            ui.horizontal_wrapped(|ui| {
                if helped(ui.add(skin::Key::new(t("Übernehmen", "Apply"))), "Benutzt diesen Ordner für Konfiguration, Patches und Fixtures.", "Uses this folder for configuration, patches and fixtures.").clicked() {
                    dir_action = Some(1);
                }
                if ui.add(skin::Key::new(t("Standard", "Default"))).clicked() {
                    dir_action = Some(2);
                }
                if ui.add(skin::Key::new(t("Ordner öffnen", "Open folder"))).clicked() {
                    dir_action = Some(3);
                }
                if helped(ui.add(skin::Key::new(t("Neu laden", "Reload"))), "Liest alle Dateien neu ein (das Licht bleibt stehen).", "Reads all files again (the light stays as it is).").clicked() {
                    dir_action = Some(4);
                }
            });
            ui.horizontal_wrapped(|ui| {
                if helped(ui.add(skin::Key::new(t("Alle auf Ruhewert", "All to rest value"))), "Setzt alle Kanäle sofort auf ihren Ruhewert – wie Note-Off für alles.", "Puts every channel to its resting value at once – like note-off for everything.").clicked() {
                    dir_action = Some(5);
                }
                if ui
                    .add(skin::Key::new(t("Reaper-Notennamen exportieren", "Export Reaper note names")))
                    .clicked()
                {
                    dir_action = Some(6);
                }
            });
        });
    });

    if prefs != st.prefs {
        let lang_changed = prefs.english != st.prefs.english;
        i18n::set_english(prefs.english);
        st.prefs = prefs;
        save_prefs(params, st);
        if lang_changed {
            shared.reload_request.store(true, Relaxed);
        }
        if window_reset {
            request_window(params, &st.prefs);
        }
    }
    match dir_action {
        Some(1) => {
            if let Ok(mut d) = params.config_dir.write() {
                *d = st.dir_edit.trim().to_string();
            }
            shared.reload_request.store(true, Relaxed);
        }
        Some(2) => {
            if let Ok(mut d) = params.config_dir.write() {
                d.clear();
            }
            st.dir_edit = config::default_config_dir().display().to_string();
            shared.reload_request.store(true, Relaxed);
        }
        Some(3) => open_path(&artnet::effective_dir(params)),
        Some(4) => shared.reload_request.store(true, Relaxed),
        Some(5) => shared.reset_all_to_rest(),
        Some(6) => {
            let r = config::export_note_names(show).map(|p| {
                tf!(
                    "Notennamen gespeichert in {}",
                    "Note names saved to {}",
                    p.display()
                )
            });
            report(st, shared, r);
        }
        _ => {}
    }
    info_line(ui, st);

    ui.add_space(6.0);
    reaper_section(ui, params, shared, st);

    ui.add_space(6.0);
    section(ui, t("Über", "About"), |ui| {
        let tex = png_texture(ui.ctx(), "midi2dmx_logo_about", include_bytes!("../assets/midi2dmx.png"), 44.0);
        ui.image((tex.id(), tex.size_vec2() / ui.ctx().pixels_per_point()));
        update_ui(ui, params, show, st);
        ui.label(
            RichText::new(concat!(
                "v",
                env!("CARGO_PKG_VERSION"),
                " · MIDI → DMX · Art-Net · sACN · USB-DMX · CLAP / VST3 · GPL-3.0 · formerly MIDI ArtNet Bridge"
            ))
            .weak(),
        );
        ui.horizontal_wrapped(|ui| {
            if ui
                .add(skin::Key::new(t("Projekt auf GitHub", "Project on GitHub")))
                .on_hover_text(REPO_URL)
                .clicked()
            {
                open_url(REPO_URL);
            }
            if ui
                .add(skin::Key::new(t("Fehler melden", "Report a bug")))
                .on_hover_text(t(
                    "Öffnet ein vorausgefülltes Formular auf GitHub (Version und System sind schon eingetragen).",
                    "Opens a pre-filled form on GitHub (version and system already filled in).",
                ))
                .clicked()
            {
                open_url(&bug_report_url());
            }
            donate_buttons(ui);
        });
        attribution(ui);
    });
}

const REPO_URL: &str = "https://github.com/Der-Tino/MIDI_2_DMX";
const SPONSOR_URL: &str = "https://github.com/sponsors/Der-Tino";
const KOFI_URL: &str = "https://ko-fi.com/dertino";

fn update_mode_label(m: config::UpdateMode) -> &'static str {
    match m {
        config::UpdateMode::Off => t("Beim Start nicht nach Updates suchen", "Don't check for updates on startup"),
        config::UpdateMode::Stable => t("Beim Start nach Updates suchen", "Check for updates on startup"),
        config::UpdateMode::Beta => t("Beim Start nach Updates suchen, auch Beta-Versionen", "Check for updates on startup, including betas"),
    }
}

/// Update check in Settings → About
fn update_ui(ui: &mut egui::Ui, params: &BridgeParams, show: &Show, st: &mut UiState) {
    use crate::update;
    let state = update::state();
    ui.horizontal_wrapped(|ui| {
        let mut mode = st.prefs.updates;
        egui::ComboBox::from_id_salt("updmode")
            .selected_text(update_mode_label(mode))
            .width(330.0)
            .show_ui(ui, |ui| {
                for m in [config::UpdateMode::Stable, config::UpdateMode::Beta, config::UpdateMode::Off] {
                    ui.selectable_value(&mut mode, m, update_mode_label(m));
                }
            });
        if mode != st.prefs.updates {
            st.prefs.updates = mode;
            save_prefs(params, st);
        }
        let running = state.running.load(Relaxed);
        if ui
            .add_enabled(
                mode != config::UpdateMode::Off && !running,
                skin::Key::new(t("Jetzt prüfen", "Check now")),
            )
            .on_hover_text(t(
                "Fragt die Release-Liste auf GitHub ab. Es wird nichts heruntergeladen oder installiert.",
                "Asks GitHub for the list of releases. Nothing is downloaded or installed.",
            ))
            .clicked()
        {
            update::check_in_background(state, show.dir.clone());
        }
        if running {
            ui.spinner();
        }
    });
    if st.prefs.updates == config::UpdateMode::Off {
        return;
    }
    let latest = state.latest.lock().ok().and_then(|g| g.clone());
    let error = state.error.lock().ok().and_then(|g| g.clone());
    match latest.as_ref().and_then(|l| l.available(st.prefs.updates).cloned()) {
        Some(r) => {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(GREEN, tf!("Neue Version {} verfügbar", "New version {} available", r.tag));
                if ui.add(skin::Key::new(t("Zur Download-Seite", "Open download page"))).clicked() {
                    open_url(&r.url);
                }
            });
        }
        None if latest.is_some() => {
            ui.label(
                RichText::new(tf!(
                    "Du hast die neueste Version (v{}).",
                    "You have the latest version (v{}).",
                    update::CURRENT
                ))
                .weak(),
            );
        }
        None => {}
    }
    if let Some(e) = error {
        ui.label(RichText::new(tf!("Update-Prüfung fehlgeschlagen: {e}", "Update check failed: {e}")).weak().small());
    }
}

/// Donation links (same targets as .github/FUNDING.yml)
fn donate_buttons(ui: &mut egui::Ui) {
    if ui
        .add(skin::Key::new(t("♥ GitHub Sponsors", "♥ GitHub Sponsors")))
        .on_hover_text(SPONSOR_URL)
        .clicked()
    {
        open_url(SPONSOR_URL);
        ui.close_menu();
    }
    if ui
        .add(skin::Key::new(t("♥ Ko-fi (ohne GitHub-Konto)", "♥ Ko-fi (no GitHub account needed)")))
        .on_hover_text(KOFI_URL)
        .clicked()
    {
        open_url(KOFI_URL);
        ui.close_menu();
    }
}


/// Open a web address in the default browser
fn open_url(url: &str) {
    #[cfg(target_os = "windows")]
    let _ = std::process::Command::new("rundll32")
        .args(["url.dll,FileProtocolHandler", url])
        .spawn();
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(url).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let _ = std::process::Command::new("xdg-open").arg(url).spawn();
}

/// GitHub "new issue" link with version and system already filled in
fn bug_report_url() -> String {
    // fills the fields of .github/ISSUE_TEMPLATE/bug_report.yml
    let os = format!("{} {}", std::env::consts::OS, std::env::consts::ARCH);
    format!(
        "{REPO_URL}/issues/new?template=bug_report.yml&version={}&os={}",
        url_encode(env!("CARGO_PKG_VERSION")),
        url_encode(&os)
    )
}

fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Own IP, subnet check and ArtPoll node search
fn nodes_panel(
    ui: &mut egui::Ui,
    shared: &Arc<Shared>,
    target: Option<std::net::Ipv4Addr>,
    ip_text: &mut String,
) {
    if let Some(tg) = target {
        match artnet::local_ip_for(tg) {
            Some(own) => {
                ui.label(RichText::new(tf!("Dein Rechner sendet von {own}", "Your computer sends from {own}")).small());
                let same_net = tg.is_broadcast() || own.octets()[..3] == tg.octets()[..3];
                if !same_net {
                    ui.colored_label(
                        YELLOW,
                        RichText::new(tf!(
                            "Node {tg} liegt in einem anderen Netz – er braucht eine IP wie {}.{}.{}.x",
                            "Node {tg} is in a different subnet – it needs an IP like {}.{}.{}.x",
                            own.octets()[0],
                            own.octets()[1],
                            own.octets()[2]
                        ))
                        .small(),
                    );
                }
            }
            None => {
                ui.colored_label(YELLOW, RichText::new(t("Kein Netzwerk gefunden.", "No network found.")).small());
            }
        }
    }

    ui.horizontal_wrapped(|ui| {
        let running = shared.discovery_running.load(Relaxed);
        if ui
            .add_enabled(
                !running,
                skin::Key::new(if running {
                    t("Suche läuft …", "Searching …")
                } else {
                    t("Nodes suchen", "Search nodes")
                }),
            )
            .clicked()
        {
            artnet::start_discovery(shared.clone());
        }
        if let Ok(s) = shared.discovery_status.lock() {
            if !running && !s.is_empty() {
                ui.label(RichText::new(s.as_str()).small());
            }
        }
    });

    let nodes = shared.nodes.lock().map(|n| n.clone()).unwrap_or_default();
    if !nodes.is_empty() {
        egui::Grid::new("nodes").striped(true).num_columns(3).show(ui, |ui| {
            for n in nodes {
                let name = if n.long_name.is_empty() { n.short_name.clone() } else { n.long_name.clone() };
                ui.label(RichText::new(n.ip.to_string()).monospace());
                ui.label(name);
                if ui.add(skin::Key::new(t("übernehmen", "use"))).clicked() {
                    *ip_text = n.ip.to_string();
                }
                ui.end_row();
            }
        });
    }
    ui.add_space(4.0);
    ui.label(
        RichText::new(t(
            "Tippen geht nicht? In Reaper im FX-Fenster „Send all keyboard input to plugin“ einschalten.",
            "Can't type? In Reaper's FX window enable “Send all keyboard input to plugin”.",
        ))
        .weak()
        .small(),
    );
}
