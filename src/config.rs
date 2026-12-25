//! Textdatei-basiertes Fixture-Management.
//!
//! Ordnerstruktur (Standard: Dokumente/Der-Tino/MIDI2DMX):
//!   config.txt          Art-Net-Ziel, MIDI-Kanal → Universum/Block
//!   patch.txt           Name | Fixture | Universum | Adresse | [Modus] [anzahl=n]
//!                       (Standard-Patch; weitere benannte Patches in patches/*.txt,
//!                       welcher aktiv ist, merkt sich jede Plugin-Instanz)
//!                       Fixture `lib:<slug>` = direkt aus der eingebauten Bibliothek
//!   fixtures/*.txt      eigenes Textformat (ein Typ pro Datei)
//!   fixtures/*.qxf      QLC+-Fixture-Definitionen, direkt importiert
//!
//! Der Parser ist absichtlich tolerant: unbekannte Schlüssel und zusätzliche
//! Spalten werden ignoriert (Aufwärtskompatibilität), Fehler landen als
//! Meldung in der GUI, statt das Plugin abstürzen zu lassen.

use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::hash::{Hash, Hasher};
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};

use crate::i18n::t;
use crate::qxf;
use crate::tf;

pub const BLOCK_SIZE: usize = 128;
pub const DMX_SIZE: usize = 512;
pub const MAX_UNIVERSE: u16 = 0x7FFF;
/// Strobe-Bereich, wenn nichts angegeben ist (typische China-PARs: 1–25 Hz)
pub const DEFAULT_STROBE: (f32, f32) = (1.0, 25.0);

pub type Rgb = [u8; 3];

const EXAMPLES: &[(&str, &str)] = &[
    ("config.txt", include_str!("../example-config/config.txt")),
    ("patch.txt", include_str!("../example-config/patch.txt")),
    (
        "fixtures/generic_wall_washer_rgbw.txt",
        include_str!("../example-config/fixtures/generic_wall_washer_rgbw.txt"),
    ),
    (
        "fixtures/generic_par_rgbwauv.txt",
        include_str!("../example-config/fixtures/generic_par_rgbwauv.txt"),
    ),
    (
        "fixtures/generic_par_rgbw.txt",
        include_str!("../example-config/fixtures/generic_par_rgbw.txt"),
    ),
    (
        "fixtures/generic_dimmer.txt",
        include_str!("../example-config/fixtures/generic_dimmer.txt"),
    ),
    (
        "fixtures/generic_moving_head.txt",
        include_str!("../example-config/fixtures/generic_moving_head.txt"),
    ),    (
        "fixtures/generic_par_rgb.txt",
        include_str!("../example-config/fixtures/generic_par_rgb.txt"),
    ),
    (
        "fixtures/generic_led_bar_rgbw.txt",
        include_str!("../example-config/fixtures/generic_led_bar_rgbw.txt"),
    ),
    (
        "fixtures/generic_blinder.txt",
        include_str!("../example-config/fixtures/generic_blinder.txt"),
    ),
    (
        "fixtures/generic_strobe.txt",
        include_str!("../example-config/fixtures/generic_strobe.txt"),
    ),
    (
        "fixtures/generic_fog_machine.txt",
        include_str!("../example-config/fixtures/generic_fog_machine.txt"),
    ),
    (
        "fixtures/generic_hazer.txt",
        include_str!("../example-config/fixtures/generic_hazer.txt"),
    ),
];

// ---------------------------------------------------------------------------
// Kanaltypen
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChanKind {
    Dimmer,
    DimmerFine,
    Red,
    Green,
    Blue,
    White,
    Amber,
    Uv,
    Lime,
    Indigo,
    Cyan,
    Magenta,
    Yellow,
    ColorWheel,
    ColorMacro,
    Cto,
    Shutter,
    Pan,
    PanFine,
    Tilt,
    TiltFine,
    PanTiltSpeed,
    Gobo,
    GoboRotation,
    Prism,
    PrismRotation,
    Focus,
    Zoom,
    Iris,
    Frost,
    Rotation,
    Effect,
    EffectSpeed,
    Fog,
    Maintenance,
    Other,
}

use ChanKind as K;

/// (type, German label, English label, keywords – first = German file keyword,
/// the English file keyword is listed separately)
const KIND_TABLE: &[(ChanKind, &str, &str, &str, &[&str])] = &[
    (K::Dimmer, "Dimmer", "Dimmer", "dimmer", &["dimmer", "master", "intensity", "intensität", "helligkeit"]),
    (K::DimmerFine, "Dimmer fein", "Dimmer fine", "dimmer_fine", &["dimmer_fein", "dimmer_fine"]),
    (K::Red, "Rot", "Red", "red", &["rot", "red", "r"]),
    (K::Green, "Grün", "Green", "green", &["grün", "gruen", "green", "g"]),
    (K::Blue, "Blau", "Blue", "blue", &["blau", "blue", "b"]),
    (K::White, "Weiß", "White", "white", &["weiß", "weiss", "white", "w"]),
    (K::Amber, "Amber", "Amber", "amber", &["amber", "a"]),
    (K::Uv, "UV", "UV", "uv", &["uv", "u"]),
    (K::Lime, "Lime", "Lime", "lime", &["lime"]),
    (K::Indigo, "Indigo", "Indigo", "indigo", &["indigo"]),
    (K::Cyan, "Cyan", "Cyan", "cyan", &["cyan", "c"]),
    (K::Magenta, "Magenta", "Magenta", "magenta", &["magenta", "m"]),
    (K::Yellow, "Gelb", "Yellow", "yellow", &["gelb", "yellow", "y"]),
    (K::ColorWheel, "Farbrad", "Color wheel", "colorwheel", &["farbrad", "colorwheel", "color_wheel"]),
    (K::ColorMacro, "Farbmakro", "Color macro", "colormacro", &["farbmakro", "colormacro", "color_macro"]),
    (K::Cto, "Farbtemperatur", "Color temp.", "cto", &["cto", "farbtemperatur", "ctc", "ctb"]),
    (K::Shutter, "Strobe/Shutter", "Strobe/Shutter", "strobe", &["strobe", "strobo", "shutter", "blitz"]),
    (K::Pan, "Pan", "Pan", "pan", &["pan"]),
    (K::PanFine, "Pan fein", "Pan fine", "pan_fine", &["pan_fein", "pan_fine"]),
    (K::Tilt, "Tilt", "Tilt", "tilt", &["tilt"]),
    (K::TiltFine, "Tilt fein", "Tilt fine", "tilt_fine", &["tilt_fein", "tilt_fine"]),
    (K::PanTiltSpeed, "Pan/Tilt-Speed", "Pan/tilt speed", "pt_speed", &["pt_speed", "pan_tilt_speed", "bewegung_speed"]),
    (K::Gobo, "Gobo", "Gobo", "gobo", &["gobo"]),
    (K::GoboRotation, "Gobo-Rotation", "Gobo rotation", "gobo_rotation", &["gobo_rotation", "goborotation"]),
    (K::Prism, "Prisma", "Prism", "prism", &["prisma", "prism"]),
    (K::PrismRotation, "Prisma-Rotation", "Prism rotation", "prism_rotation", &["prisma_rotation", "prism_rotation"]),
    (K::Focus, "Fokus", "Focus", "focus", &["fokus", "focus"]),
    (K::Zoom, "Zoom", "Zoom", "zoom", &["zoom"]),
    (K::Iris, "Iris", "Iris", "iris", &["iris"]),
    (K::Frost, "Frost", "Frost", "frost", &["frost"]),
    (K::Rotation, "Rotation", "Rotation", "rotation", &["rotation", "drehung"]),
    (K::Effect, "Effekt/Programm", "Effect/program", "effect", &["effekt", "effect", "programm", "program", "makro", "macro", "modus"]),
    (K::EffectSpeed, "Speed", "Speed", "speed", &["speed", "geschwindigkeit", "effekt_speed"]),
    (K::Fog, "Nebel", "Fog", "fog", &["nebel", "fog", "haze", "hazer"]),
    (K::Maintenance, "Wartung", "Maintenance", "maintenance", &["wartung", "maintenance", "reset"]),
    (K::Other, "Sonst", "Other", "other", &["sonst", "other", "sonstiges", "nichts", "-"]),
];

impl ChanKind {
    pub fn parse(s: &str) -> Option<Self> {
        let l = s.trim().to_lowercase();
        KIND_TABLE
            .iter()
            .find(|(_, _, _, _, keys)| keys.contains(&l.as_str()))
            .map(|(k, ..)| *k)
    }

    pub fn label(self) -> &'static str {
        KIND_TABLE
            .iter()
            .find(|(k, ..)| *k == self)
            .map(|(_, de, en, _, _)| t(de, en))
            .unwrap_or("?")
    }

    /// Keyword the editor writes into files (in the current UI language;
    /// both languages are always accepted when reading)
    pub fn keyword(self) -> &'static str {
        KIND_TABLE
            .iter()
            .find(|(k, ..)| *k == self)
            .map(|(_, _, _, en_key, keys)| t(keys[0], en_key))
            .unwrap_or("other")
    }

    pub fn all() -> impl Iterator<Item = ChanKind> {
        KIND_TABLE.iter().map(|(k, ..)| *k)
    }

    pub fn keyword_list() -> String {
        KIND_TABLE
            .iter()
            .map(|(_, _, _, en_key, keys)| t(keys[0], en_key))
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// Additive Lichtfarben (für Vorschau und Master ohne Dimmerkanal)
    pub fn is_additive(self) -> bool {
        matches!(
            self,
            K::Red | K::Green | K::Blue | K::White | K::Amber | K::Uv | K::Lime | K::Indigo
        )
    }
}

// ---------------------------------------------------------------------------
// Capabilities (Wertebereiche pro Kanal, wie bei QLC+)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    /// keine Funktion / nur Beschriftung
    Nothing,
    /// Shutter offen, Licht an (kein Strobe)
    Open,
    /// Shutter zu, dunkel
    Closed,
    /// Strobe von `from` bis `to` Hz über den Bereich
    Strobe { from: f32, to: f32, random: bool },
    /// Farbe auf Farbrad/Makro (zweite Farbe = geteiltes Rad)
    Color(Rgb, Option<Rgb>),
    /// freie Funktion (Gobo 3, Auto-Programm …)
    Text,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Capability {
    pub min: u8,
    pub max: u8,
    pub effect: Effect,
    pub label: String,
}

impl Capability {
    pub fn strobe_hz(&self, v: u8) -> Option<f32> {
        let Effect::Strobe { from, to, .. } = self.effect else {
            return None;
        };
        if self.max <= self.min {
            return Some(from);
        }
        let t = v.saturating_sub(self.min) as f32 / (self.max - self.min) as f32;
        Some(from + (to - from) * t.clamp(0.0, 1.0))
    }

    pub fn cap_contains(&self, v: u8) -> bool {
        v >= self.min && v <= self.max
    }

    /// DMX-Wert für eine Wunschfrequenz (None, wenn außerhalb des Bereichs)
    pub fn value_for_hz(&self, hz: f32) -> Option<u8> {
        let Effect::Strobe { from, to, .. } = self.effect else {
            return None;
        };
        let (lo, hi) = (from.min(to), from.max(to));
        if hz < lo - 1e-3 || hz > hi + 1e-3 {
            return None;
        }
        if (to - from).abs() < 1e-6 || self.max == self.min {
            return Some(self.min);
        }
        let t = ((hz - from) / (to - from)).clamp(0.0, 1.0);
        Some((self.min as f32 + t * (self.max - self.min) as f32).round() as u8)
    }

    pub fn describe(&self, v: u8) -> String {
        match self.strobe_hz(v) {
            Some(hz) => format!("{} · {hz:.1} Hz", self.label),
            None => self.label.clone(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct FixtureChannel {
    pub kind: ChanKind,
    pub label: String,
    pub rest: u8,
    pub caps: Vec<Capability>,
}

impl FixtureChannel {
    pub fn cap_at(&self, v: u8) -> Option<&Capability> {
        self.caps.iter().find(|c| v >= c.min && v <= c.max)
    }
}

/// Standard für Strobe-Kanäle ohne eigene Bereiche: 0–9 offen, 10–255 = 1–25 Hz
pub fn default_shutter_caps() -> Vec<Capability> {
    vec![
        Capability {
            min: 0,
            max: 9,
            effect: Effect::Open,
            label: t("offen", "open").into(),
        },
        Capability {
            min: 10,
            max: 255,
            effect: Effect::Strobe {
                from: DEFAULT_STROBE.0,
                to: DEFAULT_STROBE.1,
                random: false,
            },
            label: "Strobe".into(),
        },
    ]
}

pub(crate) fn finalize_channel(ch: &mut FixtureChannel) {
    if ch.kind == ChanKind::Shutter && ch.caps.is_empty() {
        ch.caps = default_shutter_caps();
    }
    ch.caps.sort_by_key(|c| c.min);
}

/// "#ff8800", "ff8800" oder ein Farbname
pub fn parse_color(s: &str) -> Option<Rgb> {
    let l = s.trim().to_lowercase();
    let named: Option<u32> = match l.as_str() {
        "rot" | "red" => Some(0xff0000),
        "grün" | "gruen" | "green" => Some(0x00ff00),
        "blau" | "blue" => Some(0x0000ff),
        "weiß" | "weiss" | "white" => Some(0xffffff),
        "gelb" | "yellow" => Some(0xffff00),
        "cyan" => Some(0x00ffff),
        "magenta" => Some(0xff00ff),
        "orange" => Some(0xff8000),
        "pink" => Some(0xff69b4),
        "lila" | "violett" | "purple" => Some(0x8000ff),
        "amber" => Some(0xffbf00),
        "uv" => Some(0x6a00ff),
        "warmweiß" | "warmweiss" | "warmwhite" => Some(0xffd8a8),
        "kaltweiß" | "kaltweiss" | "coldwhite" => Some(0xe8f0ff),
        _ => None,
    };
    let v = match named {
        Some(v) => v,
        None => {
            let hex = l.trim_start_matches('#');
            if hex.len() != 6 {
                return None;
            }
            u32::from_str_radix(hex, 16).ok()?
        }
    };
    Some([(v >> 16) as u8, (v >> 8) as u8, v as u8])
}

fn parse_range(s: &str) -> Option<(u8, u8)> {
    let (a, b) = s.split_once('-')?;
    let a: u8 = a.trim().parse().ok()?;
    let b: u8 = b.trim().parse().ok()?;
    (a <= b).then_some((a, b))
}

/// "offen", "zu", "strobe 1-25", "zufall 5-20", "farbe #ff0000 [#00ff00]", sonst Text
fn parse_effect(s: &str) -> Result<Effect, String> {
    let l = s.trim().to_lowercase();
    let mut it = l.split_whitespace();
    let word = it.next().unwrap_or("");
    let rest: Vec<&str> = it.collect();
    Ok(match word {
        "" | "aus" | "nichts" | "-" | "none" | "keine" => Effect::Nothing,
        "offen" | "open" | "an" | "on" => Effect::Open,
        "zu" | "geschlossen" | "closed" | "blackout" => Effect::Closed,
        "strobe" | "strobo" | "puls" | "pulse" | "zufall" | "random" => {
            let random = matches!(word, "zufall" | "random");
            let raw = rest.join(" ");
            let per_minute = raw.contains("bpm");
            let joined = raw.replace("bpm", " ").replace("hz", " ").replace(',', ".");
            let nums: Result<Vec<f32>, _> = joined
                .split(|c: char| c.is_whitespace() || c == '-' || c == '–')
                .filter(|s| !s.is_empty())
                .map(str::parse::<f32>)
                .collect();
            let nums = nums.map_err(|_| tf!("'{s}': Hz-Angabe unverständlich", "'{s}': frequency not understood"))?;
            let k = if per_minute { 1.0 / 60.0 } else { 1.0 };
            let (from, to) = match nums.as_slice() {
                [] => DEFAULT_STROBE,
                [a] => (*a * k, *a * k),
                [a, b, ..] => (*a * k, *b * k),
            };
            Effect::Strobe { from, to, random }
        }
        "farbe" | "color" | "colour" => {
            let cols: Vec<Rgb> = rest.iter().filter_map(|c| parse_color(c)).collect();
            match cols.as_slice() {
                // "Colour wheel rotation" o. Ä. ist freier Text, kein Farbfehler
                [] if !rest.iter().any(|r| r.starts_with('#')) => Effect::Text,
                [] => return Err(tf!("'{s}': Farbe als #rrggbb oder Name angeben", "'{s}': give a colour as #rrggbb or a name")),
                [a] => Effect::Color(*a, None),
                [a, b, ..] => Effect::Color(*a, Some(*b)),
            }
        }
        _ => Effect::Text,
    })
}

// ---------------------------------------------------------------------------
// Fixtures und Patch
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct FixtureMode {
    pub name: String,
    pub channels: Vec<FixtureChannel>,
}

#[derive(Clone, Debug)]
pub struct FixtureType {
    pub id: String,
    pub name: String,
    /// manufacturer (QLC+ fixtures); empty for own text fixtures
    pub maker: String,
    pub modes: Vec<FixtureMode>,
}

#[derive(Clone, Debug)]
pub struct PatchedFixture {
    pub name: String,
    pub type_id: String,
    pub type_name: String,
    pub mode_name: String,
    pub universe: u16,
    /// 1-basiert, wie auf dem Gerät eingestellt
    pub address: u16,
    pub channels: Vec<FixtureChannel>,
    pub has_dimmer: bool,
    /// group of its patch line, for sorting ("" = none)
    pub group: String,
    /// place on the stage view (0 = not placed, see STAGE_POS)
    pub stage: u8,
}

impl PatchedFixture {
    /// 0-basierter Slot des Kanals `c` im Universum
    pub fn slot(&self, c: usize) -> usize {
        self.address as usize - 1 + c
    }

    /// Master/Blackout: Hat das Gerät einen Dimmer, wird nur der gedimmt
    /// (Farben bleiben sauber), sonst die additiven Farbkanäle.
    pub fn master_affects(&self, c: usize) -> bool {
        let k = self.channels[c].kind;
        if self.has_dimmer {
            k == ChanKind::Dimmer
        } else {
            k.is_additive()
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MidiTarget {
    pub universe: u16,
    /// 0..=3
    pub block: u8,
}

impl MidiTarget {
    pub fn first_slot(&self) -> usize {
        self.block as usize * BLOCK_SIZE
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Info,
    Warn,
    Error,
}

#[derive(Clone, Debug)]
pub struct Message {
    pub level: Level,
    pub text: String,
}

#[derive(Clone, Debug)]
pub struct Show {
    pub dir: PathBuf,
    pub artnet_ip: Ipv4Addr,
    pub artnet_port: u16,
    pub refresh_hz: f32,
    /// sACN priority 0–200 (a house desk with a higher one takes over)
    pub sacn_priority: u8,
    /// frames per second for Open DMX adapters (cheap clones may flicker at high rates)
    pub open_dmx_hz: u32,
    pub cc_input: bool,
    pub midi: [Option<MidiTarget>; 16],
    /// Ausgänge je Universum (leer = alles per Art-Net an artnet_ip)
    pub outputs: Vec<OutputCfg>,
    /// MIDI-Kanal (0-basiert) für Gruppen, None = aus
    pub group_channel: Option<u8>,
    /// Gruppen des aktiven Patches
    pub groups: Vec<Group>,
    pub fixtures: Vec<PatchedFixture>,
    pub messages: Vec<Message>,
    /// Patch-Zeilen wie in patch.txt (für den Editor)
    pub patch: Vec<PatchEntry>,
    /// Name des aktiven Patches ("" = patch.txt)
    pub patch_name: String,
    /// Datei des aktiven Patches relativ zum Ordner, z. B. "patch.txt" oder "patches/Tour.txt"
    pub patch_file: String,
    /// alle Fixture-Typen aus fixtures/
    pub types: Vec<TypeInfo>,
    /// Universum → 512 Slots → (Fixture-Index, Kanal-Index)
    slots: HashMap<u16, Vec<Option<(usize, usize)>>>,
    /// own notes from the patch: (MIDI channel, note) → (universe, slot) and back
    pub note_slot: HashMap<(u8, u8), (u16, usize)>,
    pub slot_note: HashMap<(u16, usize), (u8, u8)>,
}

/// Eine Zeile aus patch.txt
#[derive(Clone, Debug, PartialEq)]
pub struct PatchEntry {
    pub name: String,
    pub fixture: String,
    pub universe: u16,
    pub address: u16,
    pub mode: Option<String>,
    pub count: usize,
    pub spacing: Option<usize>,
    /// channels (1-based) shared by all `count` devices: instance 1's note drives them all
    pub shared: Vec<u16>,
    /// own name per device of the line (e.g. "Stage Left"); empty = "<name> <n>"
    pub labels: Vec<String>,
    /// own start address per device of the line; None = in a row after the previous one
    pub addresses: Vec<Option<u16>>,
    /// own MIDI notes for single channels (instead of the note that follows from the address)
    pub notes: Vec<NoteOverride>,
    /// group for sorting, e.g. „Stage Left“ or „Blinder“ ("" = none)
    pub group: String,
    /// place on the stage view (0 = not placed, 1–9 see STAGE_POS); set for a whole group in the UI
    pub stage: u8,
}

/// Places on the stage view: file key, (German, English) label. Index + 1 = PatchEntry.stage.
/// Laid out 3 × 3 as seen from the audience: rear row on top, front row at the bottom.
pub const STAGE_POS: [(&str, &str, &str); 9] = [
    ("rear-left", "Hinten links", "Rear left"),
    ("rear", "Hinten Mitte", "Rear centre"),
    ("rear-right", "Hinten rechts", "Rear right"),
    ("mid-left", "Mitte links", "Middle left"),
    ("mid", "Mitte", "Middle"),
    ("mid-right", "Mitte rechts", "Middle right"),
    ("front-left", "Vorne links", "Front left"),
    ("front", "Vorne Mitte", "Front centre"),
    ("front-right", "Vorne rechts", "Front right"),
];

/// Stage place from its file key ("front-left" …), 0 = unknown/none
pub fn stage_from_key(k: &str) -> u8 {
    let k = k.trim().to_lowercase().replace([' ', '_'], "-");
    STAGE_POS.iter().position(|(key, _, _)| *key == k).map_or(0, |i| i as u8 + 1)
}

/// Label of a stage place in the current language ("" for 0)
pub fn stage_label(p: u8) -> &'static str {
    match p {
        1..=9 => {
            let (_, de, en) = STAGE_POS[p as usize - 1];
            crate::i18n::t(de, en)
        }
        _ => "",
    }
}

/// One channel of one device of a patch line, played by a chosen MIDI note
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NoteOverride {
    /// device of the line, 0-based
    pub device: u16,
    /// channel of the fixture mode, 0-based
    pub channel: u16,
    /// MIDI channel, 0-based
    pub midi_ch: u8,
    pub note: u8,
}

impl PatchEntry {
    /// Own note for channel `c` of device `k`, if one is set
    pub fn note_override(&self, k: usize, c: usize) -> Option<(u8, u8)> {
        self.notes
            .iter()
            .find(|o| o.device as usize == k && o.channel as usize == c)
            .map(|o| (o.midi_ch, o.note))
    }
}

impl PatchEntry {
    /// Name of device `k` of this line
    pub fn instance_name(&self, k: usize) -> String {
        match self.labels.get(k).map(|l| l.trim()).filter(|l| !l.is_empty()) {
            Some(l) => l.to_string(),
            None if self.count > 1 => format!("{} {}", self.name, k + 1),
            None => self.name.clone(),
        }
    }
}

/// A group: one note on the group MIDI channel drives any set of channels
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Group {
    pub name: String,
    pub members: Vec<GroupMember>,
}

/// One channel of one patch line, for all its devices or some of them
#[derive(Clone, Debug, PartialEq)]
pub struct GroupMember {
    /// name of the patch line
    pub entry: String,
    /// 1-based channel of the fixture mode
    pub channel: u16,
    /// 1-based device numbers within the line; empty = all
    pub instances: Vec<u16>,
}

impl GroupMember {
    /// "Moving Head:3" or "Moving Head:3@1+8"
    pub fn to_text(&self) -> String {
        let mut s = format!("{}:{}", self.entry.replace([',', '|'], " "), self.channel);
        if !self.instances.is_empty() {
            let v: Vec<String> = self.instances.iter().map(|i| i.to_string()).collect();
            s.push('@');
            s.push_str(&v.join("+"));
        }
        s
    }

    pub fn parse(t: &str) -> Option<GroupMember> {
        let (left, inst) = match t.split_once('@') {
            Some((l, i)) => (l, Some(i)),
            None => (t, None),
        };
        let (entry, ch) = left.rsplit_once(':')?;
        let channel = ch.trim().parse::<u16>().ok().filter(|c| *c >= 1)?;
        let instances = inst
            .map(|i| {
                i.split(['+', ' ', ';'])
                    .filter_map(|x| x.trim().parse::<u16>().ok())
                    .filter(|x| *x >= 1)
                    .collect()
            })
            .unwrap_or_default();
        Some(GroupMember {
            entry: entry.trim().to_string(),
            channel,
            instances,
        })
    }
}

/// Source of a linked DMX channel
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkSrc {
    /// another slot (universe, 0-based address)
    Slot(u16, usize),
    /// a group value (0-based group index = note on the group channel)
    Group(u8),
}

#[derive(Clone, Debug)]
pub struct TypeInfo {
    pub ft: FixtureType,
    /// path relative to fixtures/, e.g. "par.fixture" or "Band XY/par.fixture" ("" for templates)
    pub file: String,
    pub is_qxf: bool,
    /// direkt aus der eingebauten Bibliothek (ID `lib:<slug>`), nicht in fixtures/
    pub from_library: bool,
    /// a shipped template (built in, no file) – copy it to make an own fixture
    pub template: bool,
    /// sub-folder inside fixtures/ ("" = top level), for sorting own fixtures, e.g. per band
    pub folder: String,
    /// not in fixtures/ – the copy stored inside the patch file is used
    pub embedded: bool,
}

/// File endings: own patches and own fixtures (older versions used .txt for both)
pub const PATCH_EXT: &str = "dmxpatch";
pub const FIXTURE_EXT: &str = "fixture";

/// Bearbeitbare Grundeinstellungen (config.txt)
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub artnet_ip: Ipv4Addr,
    pub artnet_port: u16,
    pub refresh_hz: f32,
    pub sacn_priority: u8,
    pub open_dmx_hz: u32,
    pub cc_input: bool,
    pub midi: [Option<MidiTarget>; 16],
    pub outputs: Vec<OutputCfg>,
    /// MIDI channel (0-based) for groups, None = off
    pub group_channel: Option<u8>,
}

/// Where a universe goes
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum OutKind {
    /// Art-Net; `None` = the default target (artnet_ip)
    ArtNet(Option<Ipv4Addr>),
    /// Enttec DMX USB Pro and compatibles; port "" = find automatically
    EnttecPro(String),
    /// Enttec Open DMX / plain FTDI adapters; port "" = find automatically
    OpenDmx(String),
    /// Anyma uDMX
    Udmx,
    /// Eurolite USB-DMX512 PRO (first version, Microchip CDC port); port "" = find automatically
    EurolitePro(String),
    /// DMX4ALL USB-DMX (Stage-Profi and relatives); port "" = find automatically
    Dmx4all(String),
    /// E1.31 / sACN; `None` = multicast, else unicast to this IP
    Sacn(Option<Ipv4Addr>),
    /// OSC: `/<universe>/dmx/<channel>` (float 0–1) to this address
    Osc(std::net::SocketAddrV4),
    /// OLA daemon on this computer
    Ola,
    /// send nothing
    Off,
}

impl OutKind {
    pub fn is_usb(&self) -> bool {
        matches!(
            self,
            OutKind::EnttecPro(_) | OutKind::OpenDmx(_) | OutKind::Udmx | OutKind::EurolitePro(_) | OutKind::Dmx4all(_)
        )
    }

    /// Text as in config.txt (after "ausgang N =")
    pub fn to_text(&self) -> String {
        match self {
            OutKind::ArtNet(None) => "artnet".into(),
            OutKind::ArtNet(Some(ip)) => format!("artnet {ip}"),
            OutKind::EnttecPro(p) if p.is_empty() => "enttec-pro".into(),
            OutKind::EnttecPro(p) => format!("enttec-pro {p}"),
            OutKind::OpenDmx(p) if p.is_empty() => "open-dmx".into(),
            OutKind::OpenDmx(p) => format!("open-dmx {p}"),
            OutKind::Udmx => "udmx".into(),
            OutKind::EurolitePro(p) if p.is_empty() => "eurolite-pro".into(),
            OutKind::EurolitePro(p) => format!("eurolite-pro {p}"),
            OutKind::Dmx4all(p) if p.is_empty() => "dmx4all".into(),
            OutKind::Dmx4all(p) => format!("dmx4all {p}"),
            OutKind::Sacn(None) => "sacn".into(),
            OutKind::Sacn(Some(ip)) => format!("sacn {ip}"),
            OutKind::Osc(a) => format!("osc {a}"),
            OutKind::Ola => "ola".into(),
            OutKind::Off => t("aus", "off").into(),
        }
    }

    pub fn parse(v: &str) -> Result<OutKind, String> {
        let mut it = v.split_whitespace();
        let kind = it.next().unwrap_or("").to_lowercase();
        let arg = it.collect::<Vec<_>>().join(" ");
        let port = if arg.eq_ignore_ascii_case("auto") { String::new() } else { arg.clone() };
        Ok(match kind.as_str() {
            "artnet" | "art-net" => {
                if arg.is_empty() {
                    OutKind::ArtNet(None)
                } else {
                    OutKind::ArtNet(Some(
                        arg.parse().map_err(|_| tf!("ungültige IP '{arg}'", "invalid IP '{arg}'"))?,
                    ))
                }
            }
            // Pro-compatible adapters answer the same protocol
            "enttec-pro" | "enttec_pro" | "enttecpro" | "usbpro" | "usb-pro" | "dmxusbpro" | "dmxking" | "ultradmx" | "eurolite-mk2"
            => OutKind::EnttecPro(port),
            // the first Eurolite PRO (not MK2 – that one is FTDI and runs as Enttec Pro)
            "eurolite-pro" | "eurolite" => OutKind::EurolitePro(port),
            "dmx4all" | "stageprofi" | "stage-profi" => OutKind::Dmx4all(port),
            "sacn" | "e131" | "e1.31" => {
                if arg.is_empty() {
                    OutKind::Sacn(None)
                } else {
                    OutKind::Sacn(Some(arg.parse().map_err(|_| tf!("ungültige IP '{arg}'", "invalid IP '{arg}'"))?))
                }
            }
            "osc" => {
                let a = if arg.contains(':') { arg.clone() } else { format!("{arg}:{}", crate::netout::OSC_DEFAULT_PORT) };
                OutKind::Osc(a.parse().map_err(|_| tf!("ungültige OSC-Adresse '{arg}' (IP:Port)", "invalid OSC address '{arg}' (IP:port)"))?)
            }
            "ola" => OutKind::Ola,
            "open-dmx" | "open_dmx" | "opendmx" | "ftdi" => OutKind::OpenDmx(port),
            "udmx" => OutKind::Udmx,
            "aus" | "off" | "none" | "nichts" => OutKind::Off,
            _ => {
                return Err(tf!(
                    "unbekannter Ausgang '{kind}' (artnet, sacn, osc, ola, enttec-pro, open-dmx, udmx, eurolite-pro, dmx4all, aus)",
                    "unknown output '{kind}' (artnet, sacn, osc, ola, enttec-pro, open-dmx, udmx, eurolite-pro, dmx4all, off)"
                ))
            }
        })
    }

    /// Short label for lists and status lines
    pub fn label(&self) -> String {
        match self {
            OutKind::ArtNet(None) => "Art-Net".into(),
            OutKind::ArtNet(Some(ip)) => format!("Art-Net {ip}"),
            OutKind::EnttecPro(p) => format!("Enttec Pro {}", if p.is_empty() { "(auto)" } else { p }),
            OutKind::OpenDmx(p) => format!("Open DMX {}", if p.is_empty() { "(auto)" } else { p }),
            OutKind::Udmx => "uDMX".into(),
            OutKind::EurolitePro(p) => format!("Eurolite PRO {}", if p.is_empty() { "(auto)" } else { p }),
            OutKind::Dmx4all(p) => format!("DMX4ALL {}", if p.is_empty() { "(auto)" } else { p }),
            OutKind::Sacn(None) => "sACN multicast".into(),
            OutKind::Sacn(Some(ip)) => format!("sACN {ip}"),
            OutKind::Osc(a) => format!("OSC {a}"),
            OutKind::Ola => "OLA".into(),
            OutKind::Off => t("aus", "off").into(),
        }
    }
}

/// One "ausgang N = …" line
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutputCfg {
    pub universe: u16,
    pub kind: OutKind,
}

/// Outputs of one universe: the configured ones, or Art-Net to the default target
pub fn outputs_for(outputs: &[OutputCfg], universe: u16) -> Vec<OutKind> {
    let v: Vec<OutKind> = outputs
        .iter()
        .filter(|o| o.universe == universe)
        .map(|o| o.kind.clone())
        .collect();
    if v.is_empty() {
        vec![OutKind::ArtNet(None)]
    } else {
        v
    }
}

impl Show {
    pub fn settings(&self) -> Settings {
        Settings {
            artnet_ip: self.artnet_ip,
            artnet_port: self.artnet_port,
            refresh_hz: self.refresh_hz,
            sacn_priority: self.sacn_priority,
            open_dmx_hz: self.open_dmx_hz,
            cc_input: self.cc_input,
            midi: self.midi,
            outputs: self.outputs.clone(),
            group_channel: self.group_channel,
        }
    }

    /// DMX start (0-based) of device `k` (0-based) of a patch line, and the line's channel count
    pub fn instance_start(&self, e: &PatchEntry, k: usize) -> (usize, usize) {
        let len = self.entry_channels(e).max(1);
        let step = e.spacing.unwrap_or(len);
        match e.addresses.get(k).copied().flatten() {
            Some(a) => (a as usize - 1, len),
            None => (e.address as usize - 1 + k * step, len),
        }
    }

    /// All linked channels: (target universe, target 0-based address, source)
    pub fn links(&self) -> Vec<(u16, usize, LinkSrc)> {
        // "shared channels" (gemeinsam=…) were dropped in 1.2.0-beta.4: still read, no effect
        let mut v = Vec::new();
        for (gi, g) in self.groups.iter().enumerate().take(BLOCK_SIZE) {
            for m in &g.members {
                let Some(e) = self.patch.iter().find(|e| e.name == m.entry) else { continue };
                let (_, len) = self.instance_start(e, 0);
                if m.channel as usize > len {
                    continue;
                }
                let ks: Vec<usize> = if m.instances.is_empty() {
                    (0..e.count.max(1)).collect()
                } else {
                    m.instances
                        .iter()
                        .map(|i| *i as usize - 1)
                        .filter(|k| *k < e.count.max(1))
                        .collect()
                };
                for k in ks {
                    let (start, _) = self.instance_start(e, k);
                    let a = start + m.channel as usize - 1;
                    if a < DMX_SIZE {
                        v.push((e.universe, a, LinkSrc::Group(gi as u8)));
                    }
                }
            }
        }
        v
    }

    /// Universes that appear in the patch, the MIDI mapping or the outputs (sorted)
    pub fn universes_in_use(&self) -> Vec<u16> {
        let mut v: Vec<u16> = self
            .patch
            .iter()
            .map(|e| e.universe)
            .chain(self.midi.iter().flatten().map(|m| m.universe))
            .chain(self.outputs.iter().map(|o| o.universe))
            .collect();
        v.sort_unstable();
        v.dedup();
        v
    }

    pub fn type_info(&self, id: &str) -> Option<&TypeInfo> {
        self.types.iter().find(|t| t.ft.id == id)
    }

    /// Erste freie Adresse für `len` Kanäle in einem Universum
    /// (berücksichtigt die übergebenen Patch-Zeilen, nicht nur den geladenen Stand).
    pub fn next_free_address(&self, entries: &[PatchEntry], universe: u16, len: usize) -> Option<u16> {
        let mut used = vec![false; DMX_SIZE];
        for e in entries.iter().filter(|e| e.universe == universe) {
            let n = self.entry_channels(e).max(1);
            let step = e.spacing.unwrap_or(n);
            for i in 0..e.count.max(1) {
                let start = e.address as usize - 1 + i * step;
                for s in start..(start + n).min(DMX_SIZE) {
                    used[s] = true;
                }
            }
        }
        let len = len.max(1);
        (0..=DMX_SIZE.saturating_sub(len))
            .find(|&a| used[a..a + len].iter().all(|u| !u))
            .map(|a| a as u16 + 1)
    }

    /// Kanalanzahl einer Patch-Zeile (0, wenn Fixture/Modus unbekannt)
    pub fn entry_channels(&self, e: &PatchEntry) -> usize {
        self.type_info(&e.fixture)
            .and_then(|t| pick_mode(&t.ft, e.mode.as_deref()))
            .map_or(0, |m| m.channels.len())
    }
}

pub fn pick_mode<'a>(ft: &'a FixtureType, req: Option<&str>) -> Option<&'a FixtureMode> {
    match req {
        Some(req) => {
            let r = req.to_lowercase();
            ft.modes
                .iter()
                .find(|m| m.name.to_lowercase() == r)
                .or_else(|| ft.modes.iter().find(|m| m.name.to_lowercase().contains(&r)))
        }
        None => ft.modes.first(),
    }
}

impl Show {
    fn empty(dir: PathBuf) -> Self {
        Self {
            dir,
            artnet_ip: Ipv4Addr::BROADCAST,
            artnet_port: 6454,
            refresh_hz: 40.0,
            sacn_priority: 100,
            open_dmx_hz: 30,
            cc_input: true,
            midi: default_midi_map(),
            outputs: Vec::new(),
            group_channel: None,
            groups: Vec::new(),
            fixtures: Vec::new(),
            messages: Vec::new(),
            patch: Vec::new(),
            patch_name: String::new(),
            patch_file: "patch.txt".into(),
            types: Vec::new(),
            slots: HashMap::new(),
            note_slot: HashMap::new(),
            slot_note: HashMap::new(),
        }
    }

    fn msg(&mut self, level: Level, text: impl Into<String>) {
        self.messages.push(Message {
            level,
            text: text.into(),
        });
    }

    /// (Ruhewert, Master wirkt) für einen 0-basierten Slot
    pub fn slot_info(&self, universe: u16, slot: usize) -> (u8, bool) {
        match self.lookup_idx(universe, slot) {
            Some((f, c)) => {
                let fx = &self.fixtures[f];
                (fx.channels[c].rest, fx.master_affects(c))
            }
            None => (0, false),
        }
    }

    fn lookup_idx(&self, universe: u16, slot: usize) -> Option<(usize, usize)> {
        self.slots.get(&universe)?.get(slot).copied().flatten()
    }

    pub fn lookup(&self, universe: u16, slot: usize) -> Option<(&PatchedFixture, &FixtureChannel)> {
        let (f, c) = self.lookup_idx(universe, slot)?;
        let fx = self.fixtures.get(f)?;
        Some((fx, fx.channels.get(c)?))
    }

    /// Welche MIDI-Kanal/Note-Kombination steuert diesen Slot? (Kanal 0-basiert)
    /// An own note from the patch wins; a note taken by another slot no longer drives its
    /// own one.
    pub fn midi_for(&self, universe: u16, slot: usize) -> Option<(u8, u8)> {
        if let Some(&x) = self.slot_note.get(&(universe, slot)) {
            return Some(x);
        }
        self.default_midi_for(universe, slot).filter(|d| !self.note_slot.contains_key(d))
    }

    /// The note that follows from the MIDI mapping alone (no own notes)
    pub fn default_midi_for(&self, universe: u16, slot: usize) -> Option<(u8, u8)> {
        self.midi.iter().enumerate().find_map(|(ch, t)| match t {
            Some(t) if t.universe == universe && t.block as usize == slot / BLOCK_SIZE => {
                Some((ch as u8, (slot % BLOCK_SIZE) as u8))
            }
            _ => None,
        })
    }

    pub fn error_count(&self) -> usize {
        self.messages.iter().filter(|m| m.level == Level::Error).count()
    }
}

pub fn default_midi_map() -> [Option<MidiTarget>; 16] {
    let mut m = [None; 16];
    for (ch, slot) in m.iter_mut().enumerate().take(8) {
        *slot = Some(MidiTarget {
            universe: (ch / 4) as u16,
            block: (ch % 4) as u8,
        });
    }
    m
}

/// MIDI-Notenname, Reaper-Standard (Note 60 = C4)
pub fn note_name(n: u8) -> String {
    const NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
    format!("{}{}", NAMES[n as usize % 12], n as i32 / 12 - 1)
}

fn documents_dir() -> PathBuf {
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    home.join("Documents")
}

/// The folder before 1.3.0: Documents/DMX-Bridge
pub fn legacy_config_dir() -> PathBuf {
    documents_dir().join("DMX-Bridge")
}

/// Documents/Der-Tino/MIDI2DMX (one folder per Tino plugin). The old Documents/DMX-Bridge is
/// moved there once, whole; if that fails (a file open elsewhere …) the old folder is used.
pub fn default_config_dir() -> PathBuf {
    static DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    DIR.get_or_init(|| {
        let new = documents_dir().join("Der-Tino").join("MIDI2DMX");
        let old = legacy_config_dir();
        if new.exists() || !old.is_dir() {
            return new;
        }
        let moved = new.parent().is_some_and(|p| fs::create_dir_all(p).is_ok()) && fs::rename(&old, &new).is_ok();
        if moved || new.exists() {
            new
        } else {
            old
        }
    })
    .clone()
}

// ---------------------------------------------------------------------------
// Laden
// ---------------------------------------------------------------------------

/// Lädt den kompletten Show-Ordner. Schlägt nie fehl – Probleme landen in
/// `show.messages`, im Zweifel gelten Standardwerte.
pub fn load_show(dir: &Path, patch_name: &str) -> Show {
    crate::i18n::set_english(read_ui_prefs(dir).english);
    let mut show = Show::empty(dir.to_path_buf());

    if !dir.exists() {
        match write_examples(dir) {
            Ok(()) => show.msg(Level::Info, t("Konfig-Ordner war leer – Beispieldateien angelegt.", "Config folder was empty – example files created.")),
            Err(e) => {
                show.msg(
                    Level::Error,
                    tf!("Konnte Ordner {} nicht anlegen: {e}", "Could not create folder {}: {e}", dir.display()),
                );
                return show;
            }
        }
    }

    for m in migrate_files(dir) {
        show.msg(Level::Info, m);
    }

    match read_text(&dir.join("config.txt")) {
        Ok(t) => parse_config(&mut show, &t),
        Err(e) => show.msg(Level::Warn, tf!("config.txt: {e} – Standardwerte aktiv", "config.txt: {e} – using defaults")),
    }

    let mut types = load_fixture_types(&mut show, &dir.join("fixtures"));

    show.patch_name = sanitize_patch_name(patch_name);
    show.patch_file = patch_label(&show.patch_name);
    let first_msg = show.messages.len();
    match read_text(&patch_path(dir, &show.patch_name)) {
        Ok(t) => {
            let (body, embeds) = split_embedded(&t);
            add_embedded_types(&mut show, &embeds, &mut types);
            add_library_types(&mut show, &body, &mut types);
            parse_patch(&mut show, &body, &types)
        }
        Err(e) => show.msg(Level::Warn, tf!("{}: {e} – nichts gepatcht", "{}: {e} – nothing patched", show.patch_file)),
    }
    // Meldungen auf den echten Dateinamen umschreiben
    {
        let label = show.patch_file.clone();
        for m in show.messages[first_msg..].iter_mut() {
            if m.text.starts_with("patch.txt") {
                m.text = m.text.replacen("patch.txt", &label, 1);
            }
        }
    }
    let mut infos: Vec<TypeInfo> = types.into_values().collect();
    infos.sort_by(|a, b| a.ft.name.to_lowercase().cmp(&b.ft.name.to_lowercase()));
    let n_types = infos.len();
    show.types = infos;

    validate(&mut show);
    validate_groups(&mut show);
    // own notes only work in universes that have a MIDI channel (that is where the buffers are)
    let mapped: Vec<u16> = show.midi.iter().flatten().map(|m| m.universe).collect();
    let mut lost: Vec<u16> = show.slot_note.keys().map(|k| k.0).filter(|u| !mapped.contains(u)).collect();
    lost.sort_unstable();
    lost.dedup();
    for u in lost {
        show.msg(
            Level::Warn,
            tf!(
                "Eigene MIDI-Noten in Universum {u} wirken nicht – diesem Universum ist kein MIDI-Kanal zugeordnet (Einstellungen)",
                "Own MIDI notes in universe {u} have no effect – no MIDI channel is mapped to that universe (Settings)"
            ),
        );
    }
    let info = tf!(
        "{n_types} Fixture-Typen, {} Geräte gepatcht",
        "{n_types} fixture types, {} devices patched",
        show.fixtures.len()
    );
    show.msg(Level::Info, info);
    show
}

/// Billiger Fingerabdruck (Größe + Änderungszeit) aller relevanten Dateien,
/// damit gespeicherte Änderungen automatisch neu geladen werden.
pub fn fingerprint(dir: &Path, patch_name: &str) -> u64 {
    fn meta(p: &Path, h: &mut DefaultHasher) {
        match fs::metadata(p) {
            Ok(m) => {
                m.len().hash(h);
                if let Ok(t) = m.modified() {
                    t.hash(h);
                }
            }
            Err(_) => 0u8.hash(h),
        }
    }
    let mut h = DefaultHasher::new();
    dir.hash(&mut h);
    meta(&dir.join("config.txt"), &mut h);
    patch_name.hash(&mut h);
    meta(&patch_path(dir, &sanitize_patch_name(patch_name)), &mut h);
    for (_, p) in fixture_files(dir) {
        p.hash(&mut h);
        meta(&p, &mut h);
    }
    h.finish()
}

/// Shipped templates: (id, text). Built in – they are not files in fixtures/ any more.
pub fn templates() -> impl Iterator<Item = (&'static str, &'static str)> {
    EXAMPLES.iter().filter_map(|(rel, content)| {
        rel.strip_prefix("fixtures/").map(|f| (f.trim_end_matches(".txt"), *content))
    })
}

/// Is this fixture ID one of the shipped templates?
pub fn is_generic_template(id: &str) -> bool {
    templates().any(|(t_id, _)| t_id == id)
}

/// One-time tidy-up of files from older versions, run on every load (cheap when done):
/// - patch.txt and patches/*.txt become .dmxpatch
/// - shipped templates that were copied into fixtures/ and never changed are removed
///   (they are built in now; patches using them keep working)
/// - own fixtures *.txt become .fixture
/// Never overwrites: a file whose new name is taken stays as it is.
pub fn migrate_files(dir: &Path) -> Vec<String> {
    let mut msgs = Vec::new();
    let rename = |from: PathBuf, msgs: &mut Vec<String>| {
        let to = from.with_extension(if from.starts_with(dir.join("fixtures")) { FIXTURE_EXT } else { PATCH_EXT });
        if !to.exists() && fs::rename(&from, &to).is_ok() {
            let rel = |p: &Path| p.strip_prefix(dir).unwrap_or(p).to_string_lossy().replace('\\', "/");
            msgs.push(tf!("{} → {} umbenannt", "{} renamed to {}", rel(&from), rel(&to)));
        }
    };
    let old_default = dir.join("patch.txt");
    if old_default.exists() {
        rename(old_default, &mut msgs);
    }
    if let Ok(rd) = fs::read_dir(dir.join(PATCH_DIR)) {
        for p in rd.filter_map(|e| e.ok().map(|e| e.path())) {
            if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("txt")) {
                rename(p, &mut msgs);
            }
        }
    }
    let fdir = dir.join("fixtures");
    let mut removed = 0;
    for (id, content) in templates() {
        let p = fdir.join(format!("{id}.txt"));
        if fs::read_to_string(&p).is_ok_and(|t| t == content) && fs::remove_file(&p).is_ok() {
            removed += 1;
        }
    }
    if removed > 0 {
        msgs.push(tf!(
            "{removed} unveränderte Vorlage(n) aus fixtures/ entfernt – sie sind jetzt eingebaut (Meine Fixtures → „Aus Vorlage …“)",
            "{removed} unchanged template(s) removed from fixtures/ – they are built in now (My Fixtures → “From template …”)"
        ));
    }
    for (_, p) in fixture_files(dir) {
        if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("txt")) {
            rename(p, &mut msgs);
        }
    }
    msgs
}

/// All fixture files in fixtures/ and its sub-folders (up to 3 levels): (path relative to
/// fixtures/ with "/", full path). Sorted.
pub fn fixture_files(dir: &Path) -> Vec<(String, PathBuf)> {
    fn walk(base: &Path, d: &Path, depth: usize, out: &mut Vec<(String, PathBuf)>) {
        let Ok(rd) = fs::read_dir(d) else { return };
        for p in rd.filter_map(|e| e.ok().map(|e| e.path())) {
            if p.is_dir() {
                if depth < 3 && !p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.')) {
                    walk(base, &p, depth + 1, out);
                }
                continue;
            }
            let ext = p.extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
            if ext == FIXTURE_EXT || ext == "txt" || ext == "qxf" {
                let rel = p.strip_prefix(base).unwrap_or(&p).to_string_lossy().replace('\\', "/");
                out.push((rel, p));
            }
        }
    }
    let base = dir.join("fixtures");
    let mut out = Vec::new();
    walk(&base, &base, 0, &mut out);
    out.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));
    out
}

/// A path relative to fixtures/ is safe: no "..", no absolute path, no drive letters
fn safe_rel(rel: &str) -> bool {
    !rel.is_empty()
        && !rel.contains("..")
        && !rel.starts_with('/')
        && !rel.starts_with('\\')
        && !rel.contains(':')
        && rel.split(['/', '\\']).count() <= 4
}

/// Delete a fixture file (path relative to fixtures/, sub-folders allowed)
pub fn delete_fixture(dir: &Path, file: &str) -> Result<(), String> {
    if !safe_rel(file) {
        return Err(t("Ungültiger Dateiname", "Invalid file name").into());
    }
    fs::remove_file(dir.join("fixtures").join(file)).map_err(|e| e.to_string())?;
    // an emptied folder goes too
    if let Some(parent) = dir.join("fixtures").join(file).parent() {
        if parent != dir.join("fixtures") {
            let _ = fs::remove_dir(parent);
        }
    }
    Ok(())
}

/// Clean folder name for own fixtures ("" = top level)
pub fn sanitize_folder(name: &str) -> String {
    name.chars()
        .filter(|c| !matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|'))
        .collect::<String>()
        .trim()
        .trim_matches('.')
        .to_string()
}

/// Move a fixture file into a folder of fixtures/ ("" = top level). Returns the new relative path.
pub fn move_fixture(dir: &Path, file: &str, folder: &str) -> Result<String, String> {
    if !safe_rel(file) {
        return Err(t("Ungültiger Dateiname", "Invalid file name").into());
    }
    let folder = sanitize_folder(folder);
    let base = dir.join("fixtures");
    let from = base.join(file);
    let fname = from.file_name().ok_or("?")?.to_owned();
    let to_dir = if folder.is_empty() { base.clone() } else { base.join(&folder) };
    fs::create_dir_all(&to_dir).map_err(|e| e.to_string())?;
    let to = to_dir.join(&fname);
    if to == from {
        return Ok(file.to_string());
    }
    if to.exists() {
        return Err(tf!("Im Ordner gibt es die Datei schon.", "The folder already has that file."));
    }
    fs::rename(&from, &to).map_err(|e| e.to_string())?;
    if let Some(parent) = from.parent() {
        if parent != base {
            let _ = fs::remove_dir(parent);
        }
    }
    Ok(to.strip_prefix(&base).unwrap_or(&to).to_string_lossy().replace('\\', "/"))
}

// ---------------------------------------------------------------------------
// Patches: patch.txt (default) + named patches in patches/*.txt
// ---------------------------------------------------------------------------

pub const PATCH_DIR: &str = "patches";
/// Prefix for fixtures used directly from the built-in library
pub const LIB_PREFIX: &str = "lib:";

/// Allowed patch name: no path characters, trimmed, max. 60 characters
pub fn sanitize_patch_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .filter(|c| !matches!(*c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') && !c.is_control())
        .take(60)
        .collect();
    let cleaned = cleaned.trim().trim_matches('.').trim().to_string();
    if cleaned.eq_ignore_ascii_case("patch") {
        String::new()
    } else {
        cleaned
    }
}

/// File of a patch: "" → patch.txt, otherwise patches/<name>.txt
pub fn patch_path(dir: &Path, name: &str) -> PathBuf {
    if name.is_empty() {
        dir.join(format!("patch.{PATCH_EXT}"))
    } else {
        dir.join(PATCH_DIR).join(format!("{name}.{PATCH_EXT}"))
    }
}

/// Unsaved changes of a patch, kept while the plugin is closed: drafts/<name>.dmxpatch
/// (written while there are changes, removed on save or discard)
pub fn draft_path(dir: &Path, name: &str) -> PathBuf {
    let stem = if name.is_empty() { "patch".to_string() } else { name.to_string() };
    dir.join("drafts").join(format!("{stem}.{PATCH_EXT}"))
}

/// Write the draft of a patch (creates drafts/ if needed)
pub fn write_draft(dir: &Path, name: &str, entries: &[PatchEntry]) -> Result<(), String> {
    let p = draft_path(dir, name);
    if let Some(d) = p.parent() {
        fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    write_patch(dir, &p, entries, &[])
}

/// Remove the draft of a patch (nothing happens if there is none)
pub fn remove_draft(dir: &Path, name: &str) {
    let _ = fs::remove_file(draft_path(dir, name));
}

/// Patch lines of a draft, if there is one
pub fn read_draft(dir: &Path, name: &str) -> Option<Vec<PatchEntry>> {
    let text = read_text(&draft_path(dir, name)).ok()?;
    let mut sh = Show::empty(dir.to_path_buf());
    parse_patch(&mut sh, &split_embedded(&text).0, &HashMap::new());
    Some(sh.patch)
}

/// Display file name relative to the config folder
pub fn patch_label(name: &str) -> String {
    if name.is_empty() {
        format!("patch.{PATCH_EXT}")
    } else {
        format!("{PATCH_DIR}/{name}.{PATCH_EXT}")
    }
}

/// Names of all saved patches in patches/ (sorted, without the default patch.txt)
pub fn list_patches(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(dir.join(PATCH_DIR))
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .map(|e| e.path())
                .filter(|p| p.extension().map_or(false, |x| x.eq_ignore_ascii_case(PATCH_EXT)))
                .filter_map(|p| p.file_stem().map(|s| s.to_string_lossy().into_owned()))
                .filter(|n| !sanitize_patch_name(n).is_empty())
                .collect()
        })
        .unwrap_or_default();
    v.sort_by_key(|n| n.to_lowercase());
    v
}

/// Create a new patch file (fails if the name is taken). Returns the clean name.
pub fn create_patch(dir: &Path, name: &str, entries: &[PatchEntry], groups: &[Group]) -> Result<String, String> {
    let name = sanitize_patch_name(name);
    if name.is_empty() {
        return Err(t("Bitte einen Namen eingeben (nicht „patch“).", "Please enter a name (not “patch”).").into());
    }
    let p = patch_path(dir, &name);
    if p.exists() {
        return Err(tf!("Patch „{name}“ gibt es schon.", "Patch “{name}” already exists."));
    }
    fs::create_dir_all(dir.join(PATCH_DIR)).map_err(|e| e.to_string())?;
    write_patch(dir, &p, entries, groups)?;
    Ok(name)
}

pub fn rename_patch(dir: &Path, old: &str, new: &str) -> Result<String, String> {
    let new = sanitize_patch_name(new);
    if old.is_empty() || new.is_empty() {
        return Err(t("Der Standard-Patch kann nicht umbenannt werden.", "The default patch cannot be renamed.").into());
    }
    let to = patch_path(dir, &new);
    if to.exists() && !new.eq_ignore_ascii_case(old) {
        return Err(tf!("Patch „{new}“ gibt es schon.", "Patch “{new}” already exists."));
    }
    fs::rename(patch_path(dir, old), to).map_err(|e| e.to_string())?;
    Ok(new)
}

pub fn delete_patch(dir: &Path, name: &str) -> Result<(), String> {
    if name.is_empty() {
        return Err(t("Der Standard-Patch kann nicht gelöscht werden.", "The default patch cannot be deleted.").into());
    }
    fs::remove_file(patch_path(dir, name)).map_err(|e| e.to_string())
}

/// Fixture types the patch uses directly from the built-in library (`lib:<slug>`)
/// Copies of the own fixtures a patch uses are stored at the end of the patch file, so the
/// patch still works when a fixture file is missing (deleted, or the patch was shared).
/// A file in fixtures/ always wins over the copy.
const EMBED_BEGIN: &str = "@@fixture ";
const EMBED_END: &str = "@@end";

/// Patch text without the stored fixture copies, and the copies as (file name, content)
pub fn split_embedded(text: &str) -> (String, Vec<(String, String)>) {
    let mut body = String::new();
    let mut embeds: Vec<(String, String)> = Vec::new();
    let mut cur: Option<(String, String)> = None;
    for line in text.lines() {
        if let Some((name, content)) = cur.as_mut() {
            if line.trim_end() == EMBED_END {
                embeds.push((std::mem::take(name), std::mem::take(content)));
                cur = None;
            } else {
                content.push_str(line);
                content.push('\n');
            }
        } else if let Some(name) = line.strip_prefix(EMBED_BEGIN) {
            cur = Some((name.trim().to_string(), String::new()));
        } else {
            body.push_str(line);
            body.push('\n');
        }
    }
    // a copy without its end line: take it anyway
    if let Some(c) = cur {
        embeds.push(c);
    }
    (body, embeds)
}

/// ID of a stored copy: file name without folder and ending, lower case
fn embed_id(fname: &str) -> String {
    let base = fname.rsplit('/').next().unwrap_or(fname);
    base.rsplit_once('.').map_or(base, |(s, _)| s).to_lowercase()
}

fn add_embedded_types(show: &mut Show, embeds: &[(String, String)], types: &mut HashMap<String, TypeInfo>) {
    for (fname, content) in embeds {
        let id = embed_id(fname);
        if id.is_empty() || types.contains_key(&id) {
            continue;
        }
        let qxf = fname.to_lowercase().ends_with(".qxf");
        let ft = if qxf {
            match qxf::parse_qxf(&id, content) {
                Ok((ft, _)) => Some(ft),
                Err(e) => {
                    show.msg(Level::Error, format!("{fname}: {e}"));
                    None
                }
            }
        } else {
            parse_fixture(show, &id, fname, content)
        };
        if let Some(ft) = ft {
            show.msg(
                Level::Info,
                tf!(
                    "Fixture „{}“ fehlt in fixtures/ – die Kopie aus dem Patch wird benutzt",
                    "Fixture “{}” is missing from fixtures/ – using the copy stored in the patch",
                    ft.name
                ),
            );
            types.insert(
                id,
                TypeInfo { ft, file: String::new(), is_qxf: qxf, from_library: false, template: false, folder: String::new(), embedded: true },
            );
        }
    }
}

/// Write the copy of fixture `id` stored in the patch back into fixtures/ (as an own fixture again)
pub fn adopt_embedded(dir: &Path, patch_name: &str, id: &str) -> Result<String, String> {
    let text = read_text(&patch_path(dir, patch_name))?;
    let (_, embeds) = split_embedded(&text);
    let (fname, content) = embeds
        .into_iter()
        .find(|(f, _)| embed_id(f) == id.to_lowercase())
        .ok_or_else(|| t("Keine Kopie dieser Fixture im Patch gefunden.", "No copy of this fixture found in the patch.").to_string())?;
    let base = fname.rsplit('/').next().unwrap_or(&fname).to_string();
    let base = if base.contains('.') { base } else { format!("{base}.{FIXTURE_EXT}") };
    let path = dir.join("fixtures").join(&base);
    if path.exists() {
        return Err(tf!("fixtures/{base} gibt es schon.", "fixtures/{base} already exists."));
    }
    fs::create_dir_all(dir.join("fixtures")).map_err(|e| e.to_string())?;
    write_atomic(&path, &content)?;
    Ok(base)
}

fn add_library_types(show: &mut Show, patch_text: &str, types: &mut HashMap<String, TypeInfo>) {
    for (ln, line) in clean_lines(patch_text) {
        let Some(col) = line.split('|').nth(1) else { continue };
        let id = col.trim().to_lowercase();
        let Some(slug) = id.strip_prefix(LIB_PREFIX) else { continue };
        if types.contains_key(&id) {
            continue;
        }
        let lib = match crate::library::get() {
            Ok(l) => l,
            Err(e) => {
                show.msg(Level::Error, tf!("Bibliothek nicht ladbar: {e}", "Library could not be loaded: {e}"));
                return;
            }
        };
        let Some(e) = lib
            .entries
            .iter()
            .find(|e| crate::library::slug(&e.manufacturer, &e.model) == slug)
        else {
            show.msg(
                Level::Error,
                tf!(
                    "patch.txt Zeile {ln}: '{id}' nicht in der Bibliothek",
                    "patch.txt line {ln}: '{id}' not in the library"
                ),
            );
            continue;
        };
        match qxf::parse_qxf(&id, &lib.text(e)) {
            Ok((ft, _)) => {
                types.insert(
                    id.clone(),
                    TypeInfo {
                        ft,
                        file: format!("{} {}", e.manufacturer.replace('_', " "), e.model),
                        is_qxf: true,
                        from_library: true,
                        template: false,
                        folder: String::new(),
                        embedded: false,
                    },
                );
            }
            Err(err) => show.msg(Level::Error, format!("{id}: {err}")),
        }
    }
}

fn write_examples(dir: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dir.join("fixtures"))?;
    for (rel, content) in EXAMPLES.iter().filter(|(rel, _)| !rel.starts_with("fixtures/")) {
        let rel = if *rel == "patch.txt" { format!("patch.{PATCH_EXT}") } else { rel.to_string() };
        let p = dir.join(rel);
        if !p.exists() {
            fs::write(p, content)?;
        }
    }
    Ok(())
}

/// UTF-8 (mit/ohne BOM), Fallback Latin-1 für alte Windows-Editoren.
fn read_text(p: &Path) -> Result<String, String> {
    let bytes = fs::read(p).map_err(|e| e.to_string())?;
    let s = match String::from_utf8(bytes) {
        Ok(s) => s,
        Err(e) => e.into_bytes().iter().map(|&b| b as char).collect(),
    };
    Ok(s.trim_start_matches('\u{feff}').to_string())
}

/// (Zeilennummer, Inhalt ohne Kommentar), leere Zeilen übersprungen
fn clean_lines(text: &str) -> impl Iterator<Item = (usize, &str)> {
    text.lines()
        .enumerate()
        .map(|(i, l)| (i + 1, strip_comment(l).trim()))
        .filter(|(_, l)| !l.is_empty())
}

/// '#' leitet einen Kommentar ein – außer direkt vor einer Hex-Farbe (#ff0000)
fn strip_comment(l: &str) -> &str {
    let b = l.as_bytes();
    let mut i = 0;
    while let Some(p) = l[i..].find('#') {
        let pos = i + p;
        let hex = b.len() >= pos + 7
            && b[pos + 1..pos + 7].iter().all(|c| c.is_ascii_hexdigit())
            && b.get(pos + 7).map_or(true, |c| !c.is_ascii_alphanumeric());
        if !hex {
            return &l[..pos];
        }
        i = pos + 1;
    }
    l
}

fn parse_bool(v: &str) -> Option<bool> {
    match v.trim().to_lowercase().as_str() {
        "an" | "on" | "ja" | "yes" | "true" | "1" => Some(true),
        "aus" | "off" | "nein" | "no" | "false" | "0" => Some(false),
        _ => None,
    }
}

fn parse_target(v: &str) -> Result<Option<MidiTarget>, String> {
    let l = v.trim().to_lowercase();
    if matches!(l.as_str(), "aus" | "off" | "-" | "none") {
        return Ok(None);
    }
    let parts: Vec<&str> = l
        .split(|c: char| c.is_whitespace() || matches!(c, '/' | ',' | ':' | ';'))
        .filter(|s| !s.is_empty())
        .collect();
    if parts.len() != 2 {
        return Err(tf!("'{v}': erwartet '<universum> <block>' oder 'aus'", "'{v}': expected '<universe> <block>' or 'off'"));
    }
    let universe: u16 = parts[0]
        .trim_start_matches('u')
        .parse()
        .ok()
        .filter(|u| *u <= MAX_UNIVERSE)
        .ok_or_else(|| tf!("'{}': Universum muss 0–{MAX_UNIVERSE} sein", "'{}': universe must be 0–{MAX_UNIVERSE}", parts[0]))?;
    let block: u8 = parts[1]
        .trim_start_matches('b')
        .parse()
        .ok()
        .filter(|b| (1..=4).contains(b))
        .ok_or_else(|| tf!("'{}': Block muss 1–4 sein", "'{}': block must be 1–4", parts[1]))?;
    Ok(Some(MidiTarget {
        universe,
        block: block - 1,
    }))
}

fn parse_config(show: &mut Show, text: &str) {
    let mut midi = [None; 16];
    let mut midi_seen = false;

    for (ln, line) in clean_lines(text) {
        let Some((k, v)) = line.split_once('=') else {
            show.msg(Level::Warn, tf!("config.txt Zeile {ln}: erwartet 'schlüssel = wert'", "config.txt line {ln}: expected 'key = value'"));
            continue;
        };
        let key = k.trim().to_lowercase();
        let v = v.trim();
        match key.as_str() {
            "format" => {}
            "artnet_ip" | "ip" => match v.parse::<Ipv4Addr>() {
                Ok(ip) => show.artnet_ip = ip,
                Err(_) => show.msg(Level::Error, tf!("config.txt Zeile {ln}: ungültige IP '{v}'", "config.txt line {ln}: invalid IP '{v}'")),
            },
            "artnet_port" | "port" => match v.parse::<u16>() {
                Ok(p) if p > 0 => show.artnet_port = p,
                _ => show.msg(Level::Error, tf!("config.txt Zeile {ln}: ungültiger Port '{v}'", "config.txt line {ln}: invalid port '{v}'")),
            },
            "sacn_priority" | "sacn_prioritaet" => match v.parse::<u8>() {
                Ok(n) => show.sacn_priority = n.min(200),
                Err(_) => show.msg(Level::Warn, tf!("config.txt Zeile {ln}: sacn_priority 0–200", "config.txt line {ln}: sacn_priority 0–200")),
            },
            "open_dmx_hz" => match v.parse::<u32>() {
                Ok(n) => show.open_dmx_hz = n.clamp(5, 44),
                Err(_) => show.msg(Level::Warn, tf!("config.txt Zeile {ln}: open_dmx_hz 5–44", "config.txt line {ln}: open_dmx_hz 5–44")),
            },
            "refresh_hz" => match v.replace(',', ".").parse::<f32>() {
                Ok(hz) if hz.is_finite() => show.refresh_hz = hz.clamp(1.0, 44.0),
                _ => show.msg(Level::Error, tf!("config.txt Zeile {ln}: ungültige Rate '{v}'", "config.txt line {ln}: invalid rate '{v}'")),
            },
            "cc_eingang" | "cc_input" => match parse_bool(v) {
                Some(b) => show.cc_input = b,
                None => show.msg(Level::Error, tf!("config.txt Zeile {ln}: 'an' oder 'aus' erwartet", "config.txt line {ln}: expected 'on' or 'off'")),
            },
            // the old group channel is gone – ignore the line of older config files
            "gruppen_kanal" | "gruppenkanal" | "group_channel" => {}
            _ if key.starts_with("ausgang") || key.starts_with("output") => {
                let num = key
                    .trim_start_matches("ausgang")
                    .trim_start_matches("output")
                    .trim()
                    .trim_start_matches(['_', ' '])
                    .parse::<u16>();
                match (num, OutKind::parse(v)) {
                    (Ok(u), Ok(kind)) if u <= MAX_UNIVERSE => show.outputs.push(OutputCfg { universe: u, kind }),
                    (Ok(_), Err(e)) => show.msg(Level::Error, tf!("config.txt Zeile {ln}: {e}", "config.txt line {ln}: {e}")),
                    _ => show.msg(
                        Level::Error,
                        tf!(
                            "config.txt Zeile {ln}: 'ausgang <universum> = …' erwartet",
                            "config.txt line {ln}: expected 'output <universe> = …'"
                        ),
                    ),
                }
            }
            _ if key.starts_with("midi") => {
                let num = key[4..].trim().trim_start_matches(['_', ' ']).parse::<usize>();
                match num {
                    Ok(n) if (1..=16).contains(&n) => match parse_target(v) {
                        Ok(t) => {
                            midi[n - 1] = t;
                            midi_seen = true;
                        }
                        Err(e) => show.msg(Level::Error, tf!("config.txt Zeile {ln}: {e}", "config.txt line {ln}: {e}")),
                    },
                    _ => show.msg(Level::Error, tf!("config.txt Zeile {ln}: MIDI-Kanal muss 1–16 sein", "config.txt line {ln}: MIDI channel must be 1–16")),
                }
            }
            _ => show.msg(
                Level::Warn,
                tf!("config.txt Zeile {ln}: unbekannter Schlüssel '{}' (ignoriert)", "config.txt line {ln}: unknown key '{}' (ignored)", k.trim()),
            ),
        }
    }

    // Sobald irgendein midiN-Eintrag existiert, gilt nur die Datei.
    if midi_seen {
        show.midi = midi;
    }
}

fn load_fixture_types(show: &mut Show, dir: &Path) -> HashMap<String, TypeInfo> {
    let mut map = HashMap::new();
    let root = dir.parent().unwrap_or(dir);
    for (rel, p) in fixture_files(root) {
        let ext = p
            .extension()
            .map(|x| x.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        let id = p
            .file_stem()
            .map(|s| s.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        let folder = rel.rsplit_once('/').map(|(f, _)| f.to_string()).unwrap_or_default();
        if map.contains_key(&id) {
            show.msg(Level::Warn, tf!("fixtures/{rel}: Name '{id}' doppelt, ignoriert", "fixtures/{rel}: name '{id}' used twice, ignored"));
            continue;
        }
        let text = match read_text(&p) {
            Ok(t) => t,
            Err(e) => {
                show.msg(Level::Error, format!("fixtures/{rel}: {e}"));
                continue;
            }
        };
        if ext == "qxf" {
            match qxf::parse_qxf(&id, &text) {
                Ok((ft, warnings)) => {
                    for w in warnings {
                        show.msg(Level::Warn, format!("fixtures/{rel}: {w}"));
                    }
                    map.insert(id, TypeInfo { ft, file: rel, is_qxf: true, from_library: false, template: false, folder, embedded: false });
                }
                Err(e) => show.msg(Level::Error, format!("fixtures/{rel}: {e}")),
            }
        } else if let Some(ft) = parse_fixture(show, &id, &rel, &text) {
            map.insert(id, TypeInfo { ft, file: rel, is_qxf: false, from_library: false, template: false, folder, embedded: false });
        }
    }
    // built-in templates (an own fixture with the same ID wins)
    for (id, text) in templates() {
        if map.contains_key(id) {
            continue;
        }
        if let Some(ft) = parse_fixture(show, id, id, text) {
            map.insert(
                id.to_string(),
                TypeInfo { ft, file: String::new(), is_qxf: false, from_library: false, template: true, folder: String::new(), embedded: false },
            );
        }
    }
    map
}

fn parse_fixture(show: &mut Show, id: &str, fname: &str, text: &str) -> Option<FixtureType> {
    let mut name = id.to_string();
    let mut chans: Vec<Option<FixtureChannel>> = Vec::new();
    let mut current: Option<usize> = None;

    for (ln, line) in clean_lines(text) {
        let here = |m: &str| tf!("fixtures/{fname} Zeile {ln}: {m}", "fixtures/{fname} line {ln}: {m}");

        if !line.contains('|') {
            if let Some((k, v)) = line.split_once('=') {
                if k.trim().eq_ignore_ascii_case("name") {
                    name = v.trim().to_string();
                }
                // andere Schlüssel: für spätere Versionen reserviert
                continue;
            }
            show.msg(Level::Warn, here(t("unverständlich, ignoriert", "not understood, ignored")));
            continue;
        }

        let parts: Vec<&str> = line.split('|').map(str::trim).collect();

        // --- Wertebereich für den vorigen Kanal: "10-255 | strobe 1-25 | Text"
        if parts[0].contains('-') {
            let Some((min, max)) = parse_range(parts[0]) else {
                show.msg(Level::Error, here(&tf!("Bereich '{}' ungültig (z. B. 10-255)", "range '{}' invalid (e.g. 10-255)", parts[0])));
                continue;
            };
            let Some(ci) = current else {
                show.msg(Level::Error, here(t("Bereich ohne vorherige Kanalzeile", "range without a channel line above")));
                continue;
            };
            let eff_str = parts.get(1).copied().unwrap_or("");
            let effect = match parse_effect(eff_str) {
                Ok(e) => e,
                Err(e) => {
                    show.msg(Level::Error, here(&e));
                    continue;
                }
            };
            let label = parts
                .get(2)
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string())
                .unwrap_or_else(|| eff_str.to_string());
            if let Some(Some(ch)) = chans.get_mut(ci) {
                ch.caps.push(Capability { min, max, effect, label });
            }
            continue;
        }

        // --- Kanalzeile: "1 | dimmer | Dimmer | 255"
        let n = match parts[0].parse::<usize>() {
            Ok(n) if (1..=DMX_SIZE).contains(&n) => n,
            _ => {
                show.msg(Level::Error, here(&tf!("Kanalnummer '{}' ungültig", "channel number '{}' invalid", parts[0])));
                continue;
            }
        };
        let kind_str = parts.get(1).copied().unwrap_or("");
        let Some(kind) = ChanKind::parse(kind_str) else {
            show.msg(
                Level::Error,
                here(&tf!(
                    "unbekannter Typ '{kind_str}' (erlaubt: {})",
                    "unknown type '{kind_str}' (allowed: {})",
                    ChanKind::keyword_list()
                )),
            );
            current = None;
            continue;
        };
        let label = parts
            .get(2)
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string())
            .unwrap_or_else(|| kind.label().to_string());
        let rest = match parts.get(3).filter(|s| !s.is_empty()) {
            None => 0,
            Some(s) => s.parse::<u8>().unwrap_or_else(|_| {
                show.msg(Level::Error, here(&tf!("Ruhewert '{s}' muss 0–255 sein", "rest value '{s}' must be 0–255")));
                0
            }),
        };

        if chans.len() < n {
            chans.resize(n, None);
        }
        if chans[n - 1].is_some() {
            show.msg(Level::Warn, here(&tf!("Kanal {n} doppelt, letzter gilt", "channel {n} defined twice, last one wins")));
        }
        chans[n - 1] = Some(FixtureChannel {
            kind,
            label,
            rest,
            caps: Vec::new(),
        });
        current = Some(n - 1);
    }

    if chans.is_empty() {
        show.msg(Level::Error, tf!("fixtures/{fname}: keine Kanäle definiert", "fixtures/{fname}: no channels defined"));
        return None;
    }

    let channels = chans
        .into_iter()
        .enumerate()
        .map(|(i, c)| {
            let mut ch = c.unwrap_or_else(|| FixtureChannel {
                kind: ChanKind::Other,
                label: tf!("Kanal {}", "Channel {}", i + 1),
                rest: 0,
                caps: Vec::new(),
            });
            finalize_channel(&mut ch);
            ch
        })
        .collect();

    Some(FixtureType {
        id: id.to_string(),
        name,
        maker: String::new(),
        modes: vec![FixtureMode {
            name: "Standard".into(),
            channels,
        }],
    })
}

fn parse_patch(show: &mut Show, text: &str, types: &HashMap<String, TypeInfo>) {
    for (ln, line) in clean_lines(text) {
        let low = line.to_lowercase();
        let group_prefix = if low.starts_with("gruppe ") {
            Some(7)
        } else if low.starts_with("group ") {
            Some(6)
        } else {
            None
        };
        if group_prefix.is_some() {
            // the old groups (one note on a group channel) are gone – custom notes do that now
            show.msg(
                Level::Warn,
                tf!(
                    "patch.txt Zeile {ln}: alte Gruppen gibt es nicht mehr – Zeile wird ignoriert, Speichern des Patches entfernt sie (dafür: eigene MIDI-Noten)",
                    "patch.txt line {ln}: the old groups are gone – line ignored, saving the patch removes the line (use custom MIDI notes instead)"
                ),
            );
            continue;
        }
        let parts: Vec<&str> = line.split('|').map(str::trim).collect();
        if parts.len() < 4 {
            show.msg(
                Level::Error,
                tf!("patch.txt Zeile {ln}: erwartet 'Name | Fixture | Universum | Adresse'", "patch.txt line {ln}: expected 'name | fixture | universe | address'"),
            );
            continue;
        }
        let tid_lower = parts[1].to_lowercase();
        let tid = tid_lower
            .trim_end_matches(".txt")
            .trim_end_matches(".qxf")
            .to_string();
        let universe = match parts[2].parse::<u16>() {
            Ok(u) if u <= MAX_UNIVERSE => u,
            _ => {
                show.msg(Level::Error, tf!("patch.txt Zeile {ln}: Universum '{}' ungültig", "patch.txt line {ln}: universe '{}' invalid", parts[2]));
                continue;
            }
        };
        let address = match parts[3].parse::<usize>() {
            Ok(a) if (1..=DMX_SIZE).contains(&a) => a,
            _ => {
                show.msg(Level::Error, tf!("patch.txt Zeile {ln}: Adresse '{}' muss 1–512 sein", "patch.txt line {ln}: address '{}' must be 1–512", parts[3]));
                continue;
            }
        };

        // optionale Spalten: Modus, anzahl=n / xN, abstand=n
        let mut mode_req: Option<String> = None;
        let mut count = 1usize;
        let mut spacing: Option<usize> = None;
        let mut shared: Vec<u16> = Vec::new();
        let mut labels: Vec<String> = Vec::new();
        let mut addresses: Vec<Option<u16>> = Vec::new();
        let mut notes: Vec<NoteOverride> = Vec::new();
        let mut group = String::new();
        let mut stage: u8 = 0;
        for extra in parts.iter().skip(4).filter(|s| !s.is_empty()) {
            if let Some((k, v)) = extra.split_once('=') {
                let v = v.trim();
                match k.trim().to_lowercase().as_str() {
                    "modus" | "mode" => mode_req = Some(v.to_string()),
                    "anzahl" | "count" => match v.parse::<usize>() {
                        Ok(n) if (1..=DMX_SIZE).contains(&n) => count = n,
                        _ => show.msg(Level::Error, tf!("patch.txt Zeile {ln}: anzahl '{v}' ungültig", "patch.txt line {ln}: count '{v}' invalid")),
                    },
                    "abstand" | "spacing" => match v.parse::<usize>() {
                        Ok(n) if (1..=DMX_SIZE).contains(&n) => spacing = Some(n),
                        _ => show.msg(Level::Error, tf!("patch.txt Zeile {ln}: abstand '{v}' ungültig", "patch.txt line {ln}: spacing '{v}' invalid")),
                    },
                    "namen" | "names" => {
                        labels = v.split(',').map(|x| x.trim().to_string()).collect();
                    }
                    "adressen" | "addresses" => {
                        addresses = v
                            .split(',')
                            .map(|x| x.trim().parse::<u16>().ok().filter(|a| (1..=DMX_SIZE as u16).contains(a)))
                            .collect();
                    }
                    "gruppe" | "group" => group = v.trim().to_string(),
                    "bühne" | "buehne" | "stage" => {
                        stage = stage_from_key(v);
                        if stage == 0 && !v.trim().is_empty() {
                            show.msg(Level::Warn, tf!("patch.txt Zeile {ln}: Bühnenplatz '{v}' unbekannt (ignoriert)", "patch.txt line {ln}: stage place '{v}' unknown (ignored)"));
                        }
                    }
                    // own notes: device.channel=MIDI channel:note, e.g. "1.2=1:40, 2.2=1:41"
                    "noten" | "notes" => {
                        for item in v.split(',').map(str::trim).filter(|x| !x.is_empty()) {
                            let parsed = item.split_once('=').and_then(|(l, r)| {
                                let (d, c) = l.trim().split_once('.')?;
                                let (mc, n) = r.trim().split_once(':')?;
                                let d = d.trim().parse::<u16>().ok().filter(|x| *x >= 1)?;
                                let c = c.trim().parse::<u16>().ok().filter(|x| *x >= 1)?;
                                let mc = mc.trim().parse::<u8>().ok().filter(|x| (1..=16).contains(x))?;
                                let n = n.trim().parse::<u8>().ok().filter(|x| *x < 128)?;
                                Some(NoteOverride { device: d - 1, channel: c - 1, midi_ch: mc - 1, note: n })
                            });
                            match parsed {
                                Some(o) => notes.push(o),
                                None => show.msg(
                                    Level::Error,
                                    tf!(
                                        "patch.txt Zeile {ln}: Note '{item}' ungültig (Gerät.Kanal=MIDI-Kanal:Note)",
                                        "patch.txt line {ln}: note '{item}' invalid (device.channel=MIDI channel:note)"
                                    ),
                                ),
                            }
                        }
                    }
                    "gemeinsam" | "shared" => {
                        shared = v
                            .split([',', ' ', '+'])
                            .filter_map(|x| x.trim().parse::<u16>().ok())
                            .filter(|x| *x >= 1)
                            .collect();
                    }
                    other => show.msg(Level::Warn, tf!("patch.txt Zeile {ln}: '{other}' unbekannt (ignoriert)", "patch.txt line {ln}: '{other}' unknown (ignored)")),
                }
            } else if let Some(n) = extra
                .strip_prefix(['x', 'X', '×'])
                .and_then(|n| n.trim().parse::<usize>().ok())
            {
                count = n.clamp(1, DMX_SIZE);
            } else {
                mode_req = Some(extra.to_string());
            }
        }

        show.patch.push(PatchEntry {
            name: parts[0].to_string(),
            fixture: tid.clone(),
            universe,
            address: address as u16,
            mode: mode_req.clone(),
            count,
            spacing,
            shared,
            labels: labels.clone(),
            addresses: addresses.clone(),
            notes: notes.clone(),
            group: group.clone(),
            stage,
        });

        let Some(ft) = types.get(&tid).map(|t| &t.ft) else {
            show.msg(
                Level::Error,
                tf!("patch.txt Zeile {ln}: Fixture '{tid}' nicht in fixtures/ gefunden", "patch.txt line {ln}: fixture '{tid}' not found in fixtures/"),
            );
            continue;
        };

        let mode_list = || {
            ft.modes
                .iter()
                .map(|m| format!("'{}'", m.name))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let mode = pick_mode(ft, mode_req.as_deref());
        let Some(mode) = mode else {
            show.msg(
                Level::Error,
                tf!(
                    "patch.txt Zeile {ln}: Modus '{}' gibt es bei '{tid}' nicht (verfügbar: {})",
                    "patch.txt line {ln}: '{tid}' has no mode '{}' (available: {})",
                    mode_req.unwrap_or_default(),
                    mode_list()
                ),
            );
            continue;
        };
        if mode_req.is_none() && ft.modes.len() > 1 {
            show.msg(
                Level::Info,
                tf!(
                    "patch.txt Zeile {ln}: '{tid}' hat mehrere Modi, nehme '{}' (verfügbar: {})",
                    "patch.txt line {ln}: '{tid}' has several modes, using '{}' (available: {})",
                    mode.name,
                    mode_list()
                ),
            );
        }
        if mode.channels.is_empty() {
            show.msg(Level::Error, tf!("patch.txt Zeile {ln}: Modus '{}' hat keine Kanäle", "patch.txt line {ln}: mode '{}' has no channels", mode.name));
            continue;
        }

        let len = mode.channels.len();
        let step = spacing.unwrap_or(len);
        let has_dimmer = mode.channels.iter().any(|c| c.kind == ChanKind::Dimmer);
        let entry = show.patch.last().cloned();
        for i in 0..count {
            let addr = addresses.get(i).copied().flatten().map_or(address + i * step, |a| a as usize);
            let last = addr + len - 1;
            let name = entry.as_ref().map_or_else(|| parts[0].to_string(), |e| e.instance_name(i));
            if last > DMX_SIZE {
                show.msg(
                    Level::Error,
                    tf!("patch.txt Zeile {ln}: '{name}' ({len} Kanäle ab {addr}) endet bei {last} > 512", "patch.txt line {ln}: '{name}' ({len} channels from {addr}) ends at {last} > 512"),
                );
                break;
            }
            for o in notes.iter().filter(|o| o.device as usize == i && (o.channel as usize) < len) {
                let slot = addr - 1 + o.channel as usize;
                let key = (o.midi_ch, o.note);
                if let Some(&(u2, s2)) = show.note_slot.get(&key) {
                    show.msg(
                        Level::Error,
                        tf!(
                            "patch.txt Zeile {ln}: MIDI {}·Note {} ist schon vergeben (U{u2} DMX {})",
                            "patch.txt line {ln}: MIDI {}·note {} is already taken (U{u2} DMX {})",
                            o.midi_ch + 1,
                            o.note,
                            s2 + 1
                        ),
                    );
                    continue;
                }
                show.note_slot.insert(key, (universe, slot));
                show.slot_note.insert((universe, slot), key);
            }
            show.fixtures.push(PatchedFixture {
                name,
                type_id: tid.clone(),
                type_name: ft.name.clone(),
                mode_name: mode.name.clone(),
                universe,
                address: addr as u16,
                channels: mode.channels.clone(),
                has_dimmer,
                group: group.clone(),
                stage,
            });
        }
    }
}

/// Groups and shared channels: unknown devices or channels, group channel conflicts
fn validate_groups(show: &mut Show) {
    let mut msgs = Vec::new();
    if !show.groups.is_empty() {
        match show.group_channel {
            None => msgs.push(Message {
                level: Level::Warn,
                text: t(
                    "Gruppen sind angelegt, aber der Gruppen-Kanal ist aus (Einstellungen)",
                    "Groups exist but the group channel is off (Settings)",
                )
                .into(),
            }),
            Some(c) if show.midi[c as usize].is_some() => msgs.push(Message {
                level: Level::Warn,
                text: tf!(
                    "MIDI-Kanal {} ist Gruppen-Kanal und zugleich einem Universum zugeordnet – Gruppen haben Vorrang",
                    "MIDI channel {} is the group channel and also mapped to a universe – groups take precedence",
                    c + 1
                ),
            }),
            _ => {}
        }
    }
    for g in &show.groups {
        for m in &g.members {
            match show.patch.iter().find(|e| e.name == m.entry) {
                None => msgs.push(Message {
                    level: Level::Warn,
                    text: tf!(
                        "Gruppe „{}“: Gerät „{}“ nicht im Patch",
                        "Group “{}”: device “{}” not in the patch",
                        g.name,
                        m.entry
                    ),
                }),
                Some(e) => {
                    let len = show.entry_channels(e);
                    if m.channel as usize > len {
                        msgs.push(Message {
                            level: Level::Warn,
                            text: tf!(
                                "Gruppe „{}“: „{}“ hat keinen Kanal {}",
                                "Group “{}”: “{}” has no channel {}",
                                g.name,
                                m.entry,
                                m.channel
                            ),
                        });
                    }
                }
            }
        }
    }
    show.messages.extend(msgs);
}

fn validate(show: &mut Show) {
    let mut slots: HashMap<u16, Vec<Option<(usize, usize)>>> = HashMap::new();
    let mut msgs: Vec<Message> = Vec::new();
    let mut overlap_pairs: HashSet<(usize, usize)> = HashSet::new();

    for (fi, f) in show.fixtures.iter().enumerate() {
        let row = slots.entry(f.universe).or_insert_with(|| vec![None; DMX_SIZE]);
        for ci in 0..f.channels.len() {
            let s = f.slot(ci);
            match row[s] {
                Some((other, _)) => {
                    if overlap_pairs.insert((other, fi)) {
                        msgs.push(Message {
                            level: Level::Warn,
                            text: tf!(
                                "Überschneidung: '{}' und '{}' ab U{} DMX {} (erstes Gerät gewinnt)",
                                "Overlap: '{}' and '{}' from U{} DMX {} (first device wins)",
                                show.fixtures[other].name,
                                f.name,
                                f.universe,
                                s + 1
                            ),
                        });
                    }
                }
                None => row[s] = Some((fi, ci)),
            }
        }

        let unreachable = (0..f.channels.len())
            .filter(|&c| show.midi_for(f.universe, f.slot(c)).is_none())
            .count();
        if unreachable == f.channels.len() {
            msgs.push(Message {
                level: Level::Warn,
                text: format!(
                    "'{}' (U{}) hat keine MIDI-Zuordnung – Universum/Block in config.txt fehlt",
                    f.name, f.universe
                ),
            });
        } else if unreachable > 0 {
            msgs.push(Message {
                level: Level::Warn,
                text: tf!("'{}': {unreachable} Kanäle liegen in einem Block ohne MIDI-Kanal", "'{}': {unreachable} channels are in a block without a MIDI channel", f.name),
            });
        }
    }

    for i in 0..16 {
        for j in (i + 1)..16 {
            if let (Some(a), Some(b)) = (show.midi[i], show.midi[j]) {
                if a == b {
                    msgs.push(Message {
                        level: Level::Warn,
                        text: tf!(
                            "MIDI-Kanal {} und {} steuern denselben Block (U{} Block {})",
                            "MIDI channels {} and {} control the same block (U{} block {})",
                            i + 1,
                            j + 1,
                            a.universe,
                            a.block + 1
                        ),
                    });
                }
            }
        }
    }

    show.slots = slots;
    show.messages.extend(msgs);
}

// ---------------------------------------------------------------------------
// Reaper-Notennamen
// ---------------------------------------------------------------------------

/// Schreibt pro zugeordnetem MIDI-Kanal eine Reaper-Notennamen-Datei,
/// damit im Piano-Roll "PAR 1: Rot" statt "C#-1" steht.
pub fn export_note_names(show: &Show) -> Result<PathBuf, String> {
    let out = show.dir.join("reaper-notennamen");
    fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let mut written = 0;

    for (ch, t) in show.midi.iter().enumerate() {
        let Some(t) = t else { continue };
        let mut s = String::from("# MIDI note/CC name map\n");
        s.push_str(&format!(
            "# Tino MIDI2DMX: MIDI-Kanal {} -> Universum {}, Block {} (DMX {}-{})\n",
            ch + 1,
            t.universe,
            t.block + 1,
            t.first_slot() + 1,
            t.first_slot() + BLOCK_SIZE
        ));
        let mut any = false;
        for n in 0..BLOCK_SIZE {
            if let Some((f, c)) = show.lookup(t.universe, t.first_slot() + n) {
                s.push_str(&format!("{n} {}: {}\n", f.name, c.label));
                any = true;
            }
        }
        if !any {
            continue;
        }
        fs::write(out.join(format!("midi-kanal-{:02}.txt", ch + 1)), s).map_err(|e| e.to_string())?;
        written += 1;
    }

    if written == 0 {
        return Err(t("kein MIDI-Kanal mit gepatchten Geräten", "no MIDI channel with patched devices").into());
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// Schreiben (Editor im Plugin)
// ---------------------------------------------------------------------------

/// Schreibt erst in eine Temp-Datei und benennt dann um, damit der
/// Nachlade-Thread nie eine halb geschriebene Datei liest.
/// Die vorherige Version bleibt als `<datei>.bak` liegen.
fn write_atomic(path: &Path, content: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    if path.exists() {
        let mut bak = path.as_os_str().to_owned();
        bak.push(".bak");
        let _ = fs::copy(path, PathBuf::from(bak));
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    fs::write(&tmp, content).map_err(|e| e.to_string())?;
    fs::rename(&tmp, path).map_err(|e| e.to_string())
}

/// Text für eine Spalte: keine Trenner, keine Kommentarzeichen
fn cell(s: &str) -> String {
    s.replace('|', "/")
        .replace('#', "Nr.")
        .replace(['\n', '\r', '\t'], " ")
        .trim()
        .to_string()
}

pub fn file_slug(name: &str) -> String {
    let mut s = String::new();
    for c in name.to_lowercase().chars() {
        let c = match c {
            'ä' => 'a',
            'ö' => 'o',
            'ü' => 'u',
            'ß' => 's',
            c => c,
        };
        if c.is_ascii_alphanumeric() {
            s.push(c);
        } else if !s.is_empty() && !s.ends_with('_') {
            s.push('_');
        }
    }
    let s = s.trim_matches('_').to_string();
    if s.is_empty() {
        "fixture".into()
    } else {
        s
    }
}

pub fn write_patch(dir: &Path, path: &Path, entries: &[PatchEntry], groups: &[Group]) -> Result<(), String> {
    let mut out = String::from(t(
        "# Patch-Liste – gespeichert vom Tino-MIDI2DMX-Editor (Handbearbeitung weiterhin möglich)\n\
         # Name | Fixture | Universum | Startadresse | [modus=…] [anzahl=n] [abstand=n]\n\n",
        "# Patch list – saved by the Tino MIDI2DMX editor (editing by hand still works)\n\
         # name | fixture | universe | start address | [mode=…] [count=n] [spacing=n]\n\n",
    ));
    let w_name = entries.iter().map(|e| cell(&e.name).chars().count()).max().unwrap_or(4).max(4);
    let w_fix = entries.iter().map(|e| e.fixture.chars().count()).max().unwrap_or(7).max(7);
    for e in entries {
        let name = cell(&e.name);
        let mut line = format!(
            "{name:<w_name$} | {:<w_fix$} | {} | {}",
            e.fixture, e.universe, e.address
        );
        if let Some(m) = &e.mode {
            line.push_str(&format!(" | {}={}", t("modus", "mode"), cell(m)));
        }
        if e.count > 1 {
            line.push_str(&format!(" | {}={}", t("anzahl", "count"), e.count));
        }
        if let Some(sp) = e.spacing {
            line.push_str(&format!(" | {}={sp}", t("abstand", "spacing")));
        }
        // own names / addresses per device of the line (only as many as there are devices)
        let labels: Vec<String> = e.labels.iter().take(e.count).map(|l| l.replace([',', '|'], ";").trim().to_string()).collect();
        if labels.iter().any(|l| !l.is_empty()) {
            line.push_str(&format!(" | {}={}", t("namen", "names"), labels.join(", ")));
        }
        let own_notes: Vec<String> = e
            .notes
            .iter()
            .filter(|o| (o.device as usize) < e.count.max(1))
            .map(|o| format!("{}.{}={}:{}", o.device + 1, o.channel + 1, o.midi_ch + 1, o.note))
            .collect();
        if !e.group.trim().is_empty() {
            line.push_str(&format!(" | {}={}", t("gruppe", "group"), e.group.trim()));
        }
        if (1..=9).contains(&e.stage) {
            line.push_str(&format!(" | {}={}", t("bühne", "stage"), STAGE_POS[e.stage as usize - 1].0));
        }
        if !own_notes.is_empty() {
            line.push_str(&format!(" | {}={}", t("noten", "notes"), own_notes.join(", ")));
        }
        let addrs: Vec<Option<u16>> = e.addresses.iter().take(e.count).copied().collect();
        if addrs.iter().any(|a| a.is_some()) {
            let txt: Vec<String> = addrs.iter().map(|a| a.map_or("-".to_string(), |a| a.to_string())).collect();
            line.push_str(&format!(" | {}={}", t("adressen", "addresses"), txt.join(", ")));
        }
        out.push_str(line.trim_end());
        out.push('\n');
    }
    if !groups.is_empty() {
        out.push_str(t(
            "\n# Gruppen: eine Note auf dem Gruppen-Kanal steuert alle Kanäle der Gruppe\n\
             # gruppe Name = Gerät:Kanal, Gerät:Kanal@1+8   (@ = nur diese Geräte der Zeile)\n",
            "\n# Groups: one note on the group channel drives all channels of the group\n\
             # group name = device:channel, device:channel@1+8   (@ = only these devices of the line)\n",
        ));
        for g in groups {
            let m: Vec<String> = g.members.iter().map(|m| m.to_text()).collect();
            out.push_str(&format!(
                "{} {} = {}\n",
                t("gruppe", "group"),
                g.name.replace('=', "-"),
                m.join(", ")
            ));
        }
    }
    // copies of the own fixtures this patch uses: from fixtures/, or kept from the file as it was
    let old: Vec<(String, String)> = fs::read_to_string(path).map(|t| split_embedded(&t).1).unwrap_or_default();
    let files = fixture_files(dir);
    let mut ids: Vec<String> = entries.iter().map(|e| e.fixture.to_lowercase()).collect();
    ids.sort();
    ids.dedup();
    let mut copies: Vec<(String, String)> = Vec::new();
    for id in ids {
        if id.starts_with(LIB_PREFIX) {
            continue;
        }
        let on_disk = files
            .iter()
            .find(|(_, p)| p.file_stem().is_some_and(|s| s.to_string_lossy().eq_ignore_ascii_case(&id)));
        if let Some((rel, p)) = on_disk {
            if let Ok(text) = fs::read_to_string(p) {
                let name = rel.rsplit('/').next().unwrap_or(rel).to_string();
                copies.push((name, text));
            }
        } else if let Some(c) = old.iter().find(|(f, _)| embed_id(f) == id) {
            copies.push(c.clone());
        }
        // built-in templates need no copy
    }
    if !copies.is_empty() {
        out.push_str(t(
            "\n# Kopien der benutzten eigenen Fixtures – damit der Patch auch ohne die Dateien in fixtures/ läuft\n\
             # (z. B. weitergegeben). Liegt die Datei in fixtures/, gilt die. Wird beim Speichern erneuert.\n",
            "\n# Copies of the own fixtures in use – so the patch also works without the files in fixtures/\n\
             # (e.g. when shared). If the file is in fixtures/, that one counts. Renewed on every save.\n",
        ));
        for (name, text) in copies {
            out.push_str(EMBED_BEGIN);
            out.push_str(&name);
            out.push('\n');
            for l in text.lines() {
                // a line that looks like our end marker would cut the copy short
                if l.trim_end() == EMBED_END {
                    continue;
                }
                out.push_str(l);
                out.push('\n');
            }
            out.push_str(EMBED_END);
            out.push('\n');
        }
    }
    write_atomic(path, &out)
}

pub fn write_config(dir: &Path, s: &Settings) -> Result<(), String> {
    let mut out = String::new();
    out.push_str(t(
        "# Tino MIDI2DMX – Grundeinstellungen (gespeichert vom Editor)\nformat = 1\n\n",
        "# Tino MIDI2DMX – settings (saved by the editor)\nformat = 1\n\n",
    ));
    out.push_str(t(
        "# Art-Net-Ziel: IP des Nodes (Unicast empfohlen). 255.255.255.255 = Broadcast\n",
        "# Art-Net target: IP of the node (unicast recommended). 255.255.255.255 = broadcast\n",
    ));
    out.push_str(&format!("artnet_ip = {}\nartnet_port = {}\n\n", s.artnet_ip, s.artnet_port));
    out.push_str(t("# Wiederholrate pro Universum in Hz (1–44)\n", "# Refresh rate per universe in Hz (1–44)\n"));
    out.push_str(&format!("refresh_hz = {}\n\n", fmt_num(s.refresh_hz)));
    out.push_str(t(
        "# sACN-Priorität 0–200 (Standard 100; ein Pult mit höherer übernimmt)\n",
        "# sACN priority 0–200 (default 100; a desk with a higher one takes over)\n",
    ));
    out.push_str(&format!("sacn_priority = {}\n\n", s.sacn_priority));
    out.push_str(t(
        "# Bilder pro Sekunde für Open-DMX-Adapter (5–44; billige Klone flackern manchmal bei hohen Raten)\n",
        "# Frames per second for Open DMX adapters (5–44; cheap clones sometimes flicker at high rates)\n",
    ));
    out.push_str(&format!("open_dmx_hz = {}\n\n", s.open_dmx_hz));
    out.push_str(t(
        "# MIDI-CCs als Werte annehmen (CC-Nummer = Slot wie die Note)\n",
        "# Accept MIDI CCs as values (CC number = slot, like the note)\n",
    ));
    out.push_str(&format!(
        "{} = {}\n\n",
        t("cc_eingang", "cc_input"),
        if s.cc_input { t("an", "on") } else { t("aus", "off") }
    ));
    out.push_str(t(
        "# MIDI-Kanal → Universum + Block (1 = DMX 1–128, 2 = 129–256, 3 = 257–384, 4 = 385–512)\n",
        "# MIDI channel → universe + block (1 = DMX 1–128, 2 = 129–256, 3 = 257–384, 4 = 385–512)\n",
    ));
    for (i, target) in s.midi.iter().enumerate() {
        let key = format!("midi{}", i + 1);
        match target {
            Some(m) => out.push_str(&format!("{key:<6} = {} {}\n", m.universe, m.block + 1)),
            None => out.push_str(&format!("{key:<6} = {}\n", t("aus", "off"))),
        }
    }
    out.push_str(t(
        "\n# Ausgang je Universum (ohne Eintrag: Art-Net an artnet_ip)\n\
         #   artnet [IP] | enttec-pro [Port] | open-dmx [Port] | udmx | aus   (Port leer = automatisch)\n",
        "\n# Output per universe (no entry: Art-Net to artnet_ip)\n\
         #   artnet [IP] | enttec-pro [port] | open-dmx [port] | udmx | off   (no port = automatic)\n",
    ));
    let mut outs = s.outputs.clone();
    outs.sort_by_key(|o| o.universe);
    for o in &outs {
        out.push_str(&format!("{} {} = {}\n", t("ausgang", "output"), o.universe, o.kind.to_text()));
    }
    write_atomic(&dir.join("config.txt"), &out)
}

fn fmt_num(x: f32) -> String {
    if (x - x.round()).abs() < 1e-4 {
        format!("{}", x.round() as i64)
    } else {
        format!("{x:.2}").trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

fn hex(c: Rgb) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

pub fn effect_to_text(e: &Effect) -> String {
    match e {
        Effect::Nothing => t("aus", "off").into(),
        Effect::Open => t("offen", "open").into(),
        Effect::Closed => t("zu", "closed").into(),
        Effect::Strobe { from, to, random } => format!(
            "{} {}-{}",
            if *random { t("zufall", "random") } else { "strobe" },
            fmt_num(*from),
            fmt_num(*to)
        ),
        Effect::Color(a, None) => format!("{} {}", t("farbe", "color"), hex(*a)),
        Effect::Color(a, Some(b)) => format!("{} {} {}", t("farbe", "color"), hex(*a), hex(*b)),
        Effect::Text => "info".into(),
    }
}

pub fn fixture_to_text(name: &str, channels: &[FixtureChannel], source_note: Option<&str>) -> String {
    let mut out = String::new();
    out.push_str(t("# Fixture – gespeichert vom Tino-MIDI2DMX-Editor\n", "# Fixture – saved by the Tino MIDI2DMX editor\n"));
    if let Some(n) = source_note {
        out.push_str(&format!("# {}\n", cell(n)));
    }
    out.push_str(t(
        "# Kanal | Typ | Bezeichnung | Ruhewert\n#   von-bis | Funktion | Bezeichnung\n\n",
        "# channel | type | label | rest value\n#   from-to | function | label\n\n",
    ));
    out.push_str(&format!("name = {}\n\n", cell(name)));
    for (i, ch) in channels.iter().enumerate() {
        out.push_str(&format!(
            "{:<3} | {:<14} | {}",
            i + 1,
            ch.kind.keyword(),
            cell(&ch.label)
        ));
        if ch.rest != 0 {
            out.push_str(&format!(" | {}", ch.rest));
        }
        out.push('\n');
        for c in &ch.caps {
            out.push_str(&format!(
                "    {}-{} | {} | {}\n",
                c.min,
                c.max,
                effect_to_text(&c.effect),
                cell(&c.label)
            ));
        }
    }
    out
}

/// Speichert ein Fixture im Textformat; gibt die Fixture-ID (Dateiname ohne .txt) zurück.
pub fn write_fixture_txt(
    dir: &Path,
    id: &str,
    name: &str,
    channels: &[FixtureChannel],
    source_note: Option<&str>,
) -> Result<String, String> {
    if channels.is_empty() {
        return Err(t("ein Fixture braucht mindestens einen Kanal", "a fixture needs at least one channel").into());
    }
    let id = file_slug(id);
    let path = fixture_files(dir)
        .into_iter()
        .find(|(_, p)| {
            p.file_stem().is_some_and(|s| s.to_string_lossy().eq_ignore_ascii_case(&id))
                && p.extension().is_some_and(|x| !x.eq_ignore_ascii_case("qxf"))
        })
        .map(|(_, p)| p)
        .unwrap_or_else(|| dir.join("fixtures").join(format!("{id}.{FIXTURE_EXT}")));
    write_atomic(&path, &fixture_to_text(name, channels, source_note))?;
    Ok(id)
}

/// Freie Fixture-ID: `base`, sonst `base_2`, `base_3` …
pub fn unique_fixture_id(dir: &Path, base: &str) -> String {
    let base = file_slug(base);
    let files = fixture_files(dir);
    let taken = |id: &str| {
        is_generic_template(id)
            || files
                .iter()
                .any(|(_, p)| p.file_stem().is_some_and(|s| s.to_string_lossy().eq_ignore_ascii_case(id)))
    };
    if !taken(&base) {
        return base;
    }
    (2..)
        .map(|i| format!("{base}_{i}"))
        .find(|id| !taken(id))
        .unwrap_or(base)
}

/// QLC+-Definition aus der Bibliothek in fixtures/ ablegen. Ist dieselbe
/// Datei schon vorhanden, wird sie wiederverwendet. Gibt die ID zurück.
pub fn install_qxf(dir: &Path, base_id: &str, text: &str) -> Result<String, String> {
    let base = file_slug(base_id);
    let fdir = dir.join("fixtures");
    let same = fs::read_to_string(fdir.join(format!("{base}.qxf")))
        .map(|t| t == text)
        .unwrap_or(false);
    if same {
        return Ok(base);
    }
    let id = unique_fixture_id(dir, &base);
    write_atomic(&fdir.join(format!("{id}.qxf")), text)?;
    Ok(id)
}

// ---------------------------------------------------------------------------
// UI preferences (global, all projects): ui.txt (older versions: oberflaeche.txt)
// ---------------------------------------------------------------------------

pub const UI_SCALES: [f32; 6] = [0.5, 0.75, 1.0, 1.25, 1.5, 2.0];

/// How MIDI notes are shown
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum NoteFmt {
    #[default]
    Both,
    Number,
    Name,
}

/// Extra info line under each stage tile
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum TileInfo {
    #[default]
    Nothing,
    Address,
    Dimmer,
    Midi,
}

/// Window size in layout points (independent of the zoom level)
pub const DEFAULT_WINDOW: (f32, f32) = (960.0, 620.0);
/// below this the header row no longer fits next to the wordmark
pub const MIN_WINDOW: (f32, f32) = (860.0, 440.0);

#[derive(Clone, Debug, PartialEq)]
pub struct UiPrefs {
    pub scale: f32,
    pub bpm: bool,
    pub english: bool,
    pub notes: NoteFmt,
    pub tile: TileInfo,
    /// window size in layout points
    pub window: (f32, f32),
    /// REAPER: switch on "Prevent anticipative FX" for the plugin's track automatically
    pub reaper_prevent_anticipative: bool,
    /// update check: off, normal releases, or including pre-releases
    pub updates: UpdateMode,
    /// address plan shows DIP switches instead of the display address (unused since 1.2.0-beta.4)
    pub address_dip: bool,
    /// channel types the test button drives to full (everything else goes to its rest value)
    pub test_kinds: Vec<ChanKind>,
    /// Art-Net monitor drawn like an old oscilloscope (green phosphor, afterglow, Tek frame)
    pub phosphor: bool,
    /// phosphor knobs: INTENSITY 0.15–3 (3 = blown out), FOCUS 0–1 (sharp at 0.5)
    pub phosphor_intensity: f32,
    pub phosphor_focus: f32,
    /// SCALE ILLUM: brightness of the graticule 0–1
    pub phosphor_illum: f32,
    /// scope POWER switch
    pub phosphor_power: bool,
    /// what the scope shows: 0 DEC, 1 % , 2 HEX (values in the grid), 3 TRACE (all 512 as a curve)
    pub scope_display: u8,
    /// full header (logo, master, outputs …) or just one line with the tabs
    pub header_full: bool,
    /// help mode: hovering things explains them, extra hint lines are shown
    pub help: bool,
    /// Art-Net monitor keeps listening and remembering while not shown (off: costs nothing)
    pub monitor_background: bool,
    /// fader values in the Live tab: 0 DEC, 1 %, 2 HEX
    pub value_fmt: u8,
    /// Live preview as a stage (groups at their places) instead of a plain list
    pub stage_view: bool,
    /// the card that explains the shipped example patch was closed
    pub example_hint_closed: bool,
    /// look of the editor (Rack '02, Classic …)
    pub skin: crate::skin::Skin,
}

/// Default test look: light without strobe, fog or CMY (which would block the light)
pub fn default_test_kinds() -> Vec<ChanKind> {
    vec![
        K::Dimmer,
        K::DimmerFine,
        K::Red,
        K::Green,
        K::Blue,
        K::White,
        K::Amber,
        K::Lime,
        K::Indigo,
    ]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum UpdateMode {
    Off,
    #[default]
    Stable,
    Beta,
}

impl Default for UiPrefs {
    fn default() -> Self {
        Self {
            scale: 1.0,
            bpm: false,
            english: !crate::i18n::system_prefers_german(),
            notes: NoteFmt::Both,
            tile: TileInfo::Nothing,
            window: DEFAULT_WINDOW,
            reaper_prevent_anticipative: true,
            updates: UpdateMode::Stable,
            address_dip: false,
            test_kinds: default_test_kinds(),
            phosphor: false,
            phosphor_intensity: 1.0,
            phosphor_focus: 0.5,
            phosphor_illum: 0.5,
            phosphor_power: true,
            scope_display: 0,
            header_full: true,
            help: false,
            monitor_background: false,
            value_fmt: 0,
            stage_view: true,
            example_hint_closed: false,
            skin: crate::skin::Skin::Rack,
        }
    }
}

/// MIDI note as number, name (C4 = 60, like Reaper) or both
pub fn note_text(n: u8, fmt: NoteFmt) -> String {
    match fmt {
        NoteFmt::Number => n.to_string(),
        NoteFmt::Name => note_name(n),
        NoteFmt::Both => format!("{n} ({})", note_name(n)),
    }
}

pub fn read_ui_prefs(dir: &Path) -> UiPrefs {
    // no language chosen yet → system language (German systems → German, else English)
    let mut p = UiPrefs::default();
    let text = read_text(&dir.join("ui.txt")).or_else(|_| read_text(&dir.join("oberflaeche.txt")));
    let Ok(text) = text else {
        return p;
    };
    for (_, line) in clean_lines(&text) {
        let Some((k, v)) = line.split_once('=') else { continue };
        let v = v.trim().trim_end_matches('%').trim().to_lowercase();
        match k.trim().to_lowercase().as_str() {
            "skalierung" | "scale" => {
                if let Ok(x) = v.replace(',', ".").parse::<f32>() {
                    let x = if x > 5.0 { x / 100.0 } else { x };
                    p.scale = UI_SCALES
                        .iter()
                        .copied()
                        .min_by(|a, b| (a - x).abs().total_cmp(&(b - x).abs()))
                        .unwrap_or(1.0);
                }
            }
            "frequenz" | "frequency" => p.bpm = v == "bpm",
            "sprache" | "language" => p.english = !matches!(v.as_str(), "de" | "deutsch" | "german"),
            "noten" | "notes" => {
                p.notes = match v.as_str() {
                    "zahl" | "number" => NoteFmt::Number,
                    "name" => NoteFmt::Name,
                    _ => NoteFmt::Both,
                }
            }
            "fenster" | "window" => {
                let nums: Vec<f32> = v
                    .split(|c: char| c == 'x' || c == '×' || c.is_whitespace())
                    .filter_map(|n| n.trim().parse().ok())
                    .collect();
                if let [w, h] = nums.as_slice() {
                    p.window = (w.max(MIN_WINDOW.0).min(4000.0), h.max(MIN_WINDOW.1).min(3000.0));
                }
            }
            "adressansicht" | "address_view" => p.address_dip = v.as_str() == "dip",
            // "monitor = phosphor" of 1.2.0-rc.5 and older is ignored on purpose: the phosphor scope
            // (Tinotronix) is an option since 1.2.0, so everybody starts with the plain view once
            "monitor_look" => p.phosphor = v.as_str() == "phosphor",
            "example_hint" => p.example_hint_closed = v.as_str() == "closed",
            "skin" => p.skin = crate::skin::Skin::from_key(&v),
            "stage_view" | "buehnenansicht" => p.stage_view = !matches!(v.as_str(), "list" | "liste"),
            "intensity" => {
                if let Ok(x) = v.replace(',', ".").parse::<f32>() {
                    p.phosphor_intensity = x.clamp(0.15, 3.0);
                }
            }
            "header" | "kopf" => p.header_full = !matches!(v.as_str(), "compact" | "kompakt"),
            "monitor_background" | "monitor_hintergrund" => {
                p.monitor_background = matches!(v.as_str(), "on" | "an" | "ja" | "yes" | "true")
            }
            "help" | "hilfe" => p.help = matches!(v.as_str(), "on" | "an" | "ja" | "yes" | "true"),
            "values" | "werte" => {
                p.value_fmt = match v.as_str() {
                    "percent" | "prozent" => 1,
                    "hex" => 2,
                    _ => 0,
                }
            }
            "display" | "anzeige" => {
                p.scope_display = match v.as_str() {
                    "percent" | "prozent" => 1,
                    "hex" => 2,
                    "trace" => 3,
                    _ => 0,
                }
            }
            "power" => p.phosphor_power = !matches!(v.as_str(), "off" | "aus" | "0" | "false"),
            "scale_illum" | "illum" => {
                if let Ok(x) = v.replace(',', ".").parse::<f32>() {
                    p.phosphor_illum = x.clamp(0.0, 1.0);
                }
            }
            "focus" => {
                if let Ok(x) = v.replace(',', ".").parse::<f32>() {
                    p.phosphor_focus = x.clamp(0.0, 1.0);
                }
            }
            "test" => {
                p.test_kinds = v.split(',').filter_map(ChanKind::parse).collect();
            }
            "updates" | "update" => {
                p.updates = match v.as_str() {
                    "off" | "aus" | "no" | "nein" | "0" | "false" => UpdateMode::Off,
                    "beta" | "pre" | "prerelease" => UpdateMode::Beta,
                    _ => UpdateMode::Stable,
                }
            }
            "reaper_prevent_anticipative" | "reaper_live" => {
                p.reaper_prevent_anticipative = !matches!(v.as_str(), "off" | "aus" | "no" | "nein" | "0" | "false")
            }
            "kachel" | "tile" => {
                p.tile = match v.as_str() {
                    "adresse" | "address" => TileInfo::Address,
                    "dimmer" => TileInfo::Dimmer,
                    "midi" => TileInfo::Midi,
                    _ => TileInfo::Nothing,
                }
            }
            _ => {}
        }
    }
    p
}

pub fn write_ui_prefs(dir: &Path, p: &UiPrefs) -> Result<(), String> {
    let text = format!(
        "# Tino MIDI2DMX – user interface (applies to all projects)\n\
         scale = {:.0} %\n\
         frequency = {}\n\
         language = {}\n\
         notes = {}\n\
         tile = {}\n\
         window = {:.0} x {:.0}\n\
         reaper_prevent_anticipative = {}\n\
         updates = {}\n\
         address_view = {}\n\
         # test button: these channel types go to full, all others to their rest value\n\
         test = {}\n\
         monitor_look = {}\n\
         intensity = {:.2}\n\
         focus = {:.2}\n\
         scale_illum = {:.2}\n\
         power = {}\n\
         # scope display: dec, percent, hex or trace\n\
         display = {}\n\
         # header: full or compact (one line with the tabs)\n\
         header = {}\n\
         # help mode: on = hovering things explains them\n\
         help = {}\n\
         # Art-Net monitor keeps listening and remembering in the background: on / off\n\
         monitor_background = {}\n\
         # fader values in the Live tab: dec, percent or hex\n\
         values = {}\n\
         # preview in the Live tab: stage (places of the groups) or list\n\
         stage_view = {}\n\
         # card about the example patch: shown / closed\n\
         example_hint = {}\n\
         # look: rack or classic\n\
         skin = {}\n",
        p.scale * 100.0,
        if p.bpm { "bpm" } else { "hz" },
        if p.english { "en" } else { "de" },
        match p.notes {
            NoteFmt::Both => "both",
            NoteFmt::Number => "number",
            NoteFmt::Name => "name",
        },
        match p.tile {
            TileInfo::Nothing => "nothing",
            TileInfo::Address => "address",
            TileInfo::Dimmer => "dimmer",
            TileInfo::Midi => "midi",
        },
        p.window.0,
        p.window.1,
        if p.reaper_prevent_anticipative { "on" } else { "off" },
        match p.updates {
            UpdateMode::Off => "off",
            UpdateMode::Stable => "stable",
            UpdateMode::Beta => "beta",
        },
        if p.address_dip { "dip" } else { "display" },
        p.test_kinds
            .iter()
            .map(|k| {
                KIND_TABLE
                    .iter()
                    .find(|(x, ..)| x == k)
                    .map_or("other", |(_, _, _, en, _)| *en)
            })
            .collect::<Vec<_>>()
            .join(", "),
        if p.phosphor { "phosphor" } else { "normal" },
        p.phosphor_intensity,
        p.phosphor_focus,
        p.phosphor_illum,
        if p.phosphor_power { "on" } else { "off" },
        ["dec", "percent", "hex", "trace"][p.scope_display.min(3) as usize],
        if p.header_full { "full" } else { "compact" },
        if p.help { "on" } else { "off" },
        if p.monitor_background { "on" } else { "off" },
        ["dec", "percent", "hex"][p.value_fmt.min(2) as usize],
        if p.stage_view { "stage" } else { "list" },
        if p.example_hint_closed { "closed" } else { "shown" },
        p.skin.key(),
    );
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    fs::write(dir.join("ui.txt"), text).map_err(|e| e.to_string())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// A fresh, not yet existing config folder for one test
    pub(crate) fn tmp_dir(tag: &str) -> PathBuf {
        static N: AtomicUsize = AtomicUsize::new(0);
        let d = std::env::temp_dir().join(format!(
            "dmx-bridge-test-{}-{tag}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&d);
        d
    }

    /// First start (writes the examples), then the default patch replaced by `patch`
    pub(crate) fn show_with_patch(tag: &str, patch: &str) -> (PathBuf, Show) {
        let dir = tmp_dir(tag);
        let _ = load_show(&dir, "");
        fs::write(patch_path(&dir, ""), patch).unwrap();
        let show = load_show(&dir, "");
        (dir, show)
    }

    fn warns(show: &Show) -> usize {
        show.messages.iter().filter(|m| m.level == Level::Warn).count()
    }

    fn parse_entries(text: &str) -> Vec<PatchEntry> {
        let mut sh = Show::empty(PathBuf::new());
        parse_patch(&mut sh, &split_embedded(text).0, &HashMap::new());
        sh.patch
    }

    #[test]
    fn first_start_loads_the_example_patch() {
        let dir = tmp_dir("example");
        let show = load_show(&dir, "");
        assert_eq!(show.error_count(), 0, "{:?}", show.messages.iter().map(|m| &m.text).collect::<Vec<_>>());
        assert_eq!(show.patch.len(), 2);
        assert_eq!(show.fixtures.len(), 3, "2 PARs + 1 wash");
        assert_eq!(show.fixtures[0].group, "Stage Front");
        assert_eq!(show.fixtures[2].group, "Stage Rear");
        assert_eq!(show.fixtures[0].stage, stage_from_key("front"));
        assert_eq!(show.fixtures[2].stage, stage_from_key("rear"));
        // PAR 1 at 1, PAR 2 right behind it, the wash at 7
        assert_eq!(show.fixtures[0].address, 1);
        assert_eq!(show.fixtures[1].address, 1 + show.fixtures[0].channels.len() as u16);
        assert_eq!(show.fixtures[2].address, 7);
        // MIDI 1 → universe 0 block 1: note = DMX channel - 1
        assert_eq!(show.midi_for(0, show.fixtures[0].slot(0)), Some((0, 0)));
        assert_eq!(show.midi_for(0, show.fixtures[2].slot(0)), Some((0, 6)));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn default_midi_map_is_four_channels_per_universe() {
        let m = default_midi_map();
        assert_eq!(m[0], Some(MidiTarget { universe: 0, block: 0 }));
        assert_eq!(m[3], Some(MidiTarget { universe: 0, block: 3 }));
        assert_eq!(m[4], Some(MidiTarget { universe: 1, block: 0 }));
        assert_eq!(m[7], Some(MidiTarget { universe: 1, block: 3 }));
        assert!(m[8..].iter().all(|x| x.is_none()));
        assert_eq!(m[3].unwrap().first_slot(), 384);
    }

    #[test]
    fn notes_follow_blocks_and_universes() {
        let (dir, show) = show_with_patch(
            "blocks",
            "A | generic_par_rgb | 0 | 129\nB | generic_par_rgb | 1 | 1\nC | generic_par_rgb | 0 | 512\n",
        );
        // DMX 129 = block 2 = MIDI channel 2, note 0
        assert_eq!(show.midi_for(0, 128), Some((1, 0)));
        // universe 1 starts at MIDI channel 5
        assert_eq!(show.midi_for(1, 0), Some((4, 0)));
        // C runs past 512: that is an error, not a silent cut
        assert!(show.error_count() >= 1);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn custom_note_wins_and_frees_its_default() {
        let (dir, show) = show_with_patch("notes", "PAR | generic_par_rgb | 0 | 1 | noten=1.1=2:60, 1.2=1:0\n");
        assert_eq!(show.error_count(), 0);
        assert_eq!(show.patch[0].notes.len(), 2);
        // channel 1 on MIDI 2 note 60
        assert_eq!(show.midi_for(0, 0), Some((1, 60)));
        // channel 2 took MIDI 1 note 0
        assert_eq!(show.midi_for(0, 1), Some((0, 0)));
        // channel 3 keeps its default
        assert_eq!(show.midi_for(0, 2), Some((0, 2)));
        assert_eq!(show.default_midi_for(0, 1), Some((0, 1)));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn bad_custom_note_is_an_error() {
        let (dir, show) = show_with_patch("badnote", "PAR | generic_par_rgb | 0 | 1 | notes=1.1=17:60\n");
        assert!(show.error_count() >= 1);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn old_group_lines_are_ignored_with_a_warning() {
        let (dir, show) = show_with_patch("oldgroup", "PAR | generic_par_rgb | 0 | 1\ngruppe Rot | PAR:1\n");
        assert_eq!(show.error_count(), 0);
        assert_eq!(show.patch.len(), 1);
        assert!(warns(&show) >= 1);
        // the line is gone after writing the patch
        let p = dir.join("out.dmxpatch");
        write_patch(&dir, &p, &show.patch, &[]).unwrap();
        assert!(!fs::read_to_string(&p).unwrap().to_lowercase().contains("gruppe rot"));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn broken_lines_are_reported() {
        let (dir, show) = show_with_patch("broken", "only | two\nPAR | does_not_exist | 0 | 1\nX | generic_par_rgb | 0 | 1 | stage=balcony\n");
        assert!(show.error_count() >= 2, "short line and missing fixture");
        assert!(warns(&show) >= 1, "unknown stage place");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn patch_survives_write_and_read() {
        let dir = tmp_dir("roundtrip");
        let show = load_show(&dir, "");
        let mut entries = show.patch.clone();
        entries[0].labels = vec!["Links".into(), "Rechts".into()];
        entries[0].notes.push(NoteOverride { device: 1, channel: 2, midi_ch: 3, note: 99 });
        entries[1].group = "Hinten".into();
        entries[1].stage = 3;
        let p = dir.join("copy.dmxpatch");
        write_patch(&dir, &p, &entries, &[]).unwrap();
        let back = parse_entries(&fs::read_to_string(&p).unwrap());
        assert_eq!(back, entries);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn drafts_come_back_and_go_away() {
        let dir = tmp_dir("draft");
        let show = load_show(&dir, "");
        assert!(read_draft(&dir, "").is_none());
        let mut e = show.patch.clone();
        e[0].name = "Geändert".into();
        write_draft(&dir, "", &e).unwrap();
        assert_eq!(read_draft(&dir, "").unwrap(), e);
        remove_draft(&dir, "");
        assert!(read_draft(&dir, "").is_none());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn embedded_fixture_blocks_are_split_off() {
        let text = format!("A | x | 0 | 1\n{EMBED_BEGIN}mine.fixture\nname = Mine\n1 = red\n{EMBED_END}\nB | y | 0 | 9\n");
        let (body, embeds) = split_embedded(&text);
        assert_eq!(body, "A | x | 0 | 1\nB | y | 0 | 9\n");
        assert_eq!(embeds.len(), 1);
        assert_eq!(embeds[0].0, "mine.fixture");
        assert_eq!(embeds[0].1, "name = Mine\n1 = red\n");
        assert_eq!(embed_id("folder/Mine.fixture"), "mine");
        // a block without its end line is kept anyway
        let (_, e2) = split_embedded(&format!("{EMBED_BEGIN}x.fixture\n1 = red\n"));
        assert_eq!(e2.len(), 1);
    }

    #[test]
    fn stage_places() {
        for (i, (key, _, _)) in STAGE_POS.iter().enumerate() {
            assert_eq!(stage_from_key(key) as usize, i + 1);
        }
        assert_eq!(stage_from_key("Front Left"), stage_from_key("front-left"));
        assert_eq!(stage_from_key("balcony"), 0);
        assert_eq!(stage_label(0), "");
        assert!(!stage_label(5).is_empty());
    }

    #[test]
    fn output_names_and_aliases() {
        assert_eq!(OutKind::parse("artnet").unwrap(), OutKind::ArtNet(None));
        assert_eq!(OutKind::parse("artnet 10.0.0.5").unwrap(), OutKind::ArtNet(Some(Ipv4Addr::new(10, 0, 0, 5))));
        assert_eq!(OutKind::parse("e131").unwrap(), OutKind::Sacn(None));
        assert_eq!(OutKind::parse("dmxking COM3").unwrap(), OutKind::EnttecPro("COM3".into()));
        assert_eq!(OutKind::parse("enttec-pro auto").unwrap(), OutKind::EnttecPro(String::new()));
        assert_eq!(OutKind::parse("stageprofi").unwrap(), OutKind::Dmx4all(String::new()));
        assert_eq!(OutKind::parse("eurolite").unwrap(), OutKind::EurolitePro(String::new()));
        assert_eq!(OutKind::parse("aus").unwrap(), OutKind::Off);
        assert_eq!(OutKind::parse("ola").unwrap(), OutKind::Ola);
        match OutKind::parse("osc 192.168.1.2").unwrap() {
            OutKind::Osc(a) => assert_eq!(a.port(), crate::netout::OSC_DEFAULT_PORT),
            o => panic!("{o:?}"),
        }
        assert!(OutKind::parse("artnet 999.1.1.1").is_err());
        assert!(OutKind::parse("laser").is_err());
    }

    #[test]
    fn next_free_address_skips_used_channels() {
        let dir = tmp_dir("free");
        let show = load_show(&dir, "");
        let wash = &show.fixtures[2];
        let end = wash.address + wash.channels.len() as u16;
        assert_eq!(show.next_free_address(&show.patch, 0, 4), Some(end));
        // an empty universe starts at 1
        assert_eq!(show.next_free_address(&show.patch, 1, 4), Some(1));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn ui_prefs_round_trip() {
        let dir = tmp_dir("prefs");
        fs::create_dir_all(&dir).unwrap();
        let mut p = read_ui_prefs(&dir);
        assert!(!p.phosphor, "the Tinotronix scope is an option, not the default");
        assert!(p.stage_view);
        p.stage_view = false;
        p.example_hint_closed = true;
        p.phosphor = true;
        p.value_fmt = 2;
        write_ui_prefs(&dir, &p).unwrap();
        let q = read_ui_prefs(&dir);
        assert!(!q.stage_view && q.example_hint_closed && q.phosphor);
        assert_eq!(q.value_fmt, 2);
        // the old „monitor = phosphor“ of rc.5 and older no longer switches it on
        fs::write(dir.join("ui.txt"), "monitor = phosphor\n").unwrap();
        assert!(!read_ui_prefs(&dir).phosphor);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn patch_names_stay_inside_the_folder() {
        for bad in ["../evil", "a/b", "c:\\x", ".."] {
            let s = sanitize_patch_name(bad);
            assert!(!s.contains('/') && !s.contains('\\') && !s.contains(".."), "{bad} → {s}");
        }
        assert_eq!(patch_path(Path::new("cfg"), ""), Path::new("cfg").join(format!("patch.{PATCH_EXT}")));
    }

    #[test]
    fn own_fixture_text_round_trip() {
        let dir = tmp_dir("fixture");
        let show = load_show(&dir, "");
        let chans = show.fixtures[2].channels.clone();
        let text = fixture_to_text("Test Wash", &chans, None);
        let mut sh = Show::empty(dir.clone());
        let ft = parse_fixture(&mut sh, "test_wash", "test_wash.fixture", &text).expect("parses");
        assert_eq!(sh.error_count(), 0);
        let back = &ft.modes[0].channels;
        assert_eq!(back.len(), chans.len());
        for (a, b) in back.iter().zip(&chans) {
            assert_eq!(a.kind, b.kind);
            assert_eq!(a.rest, b.rest);
        }
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn colours_and_note_names() {
        assert!(parse_color("#ff8000").is_some());
        assert!(parse_color("nonsense").is_none());
        assert_eq!(note_name(60), "C4");
        assert_eq!(parse_range("10-20"), Some((10, 20)));
    }
}
