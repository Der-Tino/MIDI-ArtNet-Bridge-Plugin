//! Import from QLC+:
//!
//! - **Workspace (.qxw):** fixtures → a new named patch, universe outputs (Art-Net IP,
//!   DMX USB, uDMX) → config.txt, plus MIDI channels for universes that have none yet
//! - **Own QLC+ fixtures (.qxf)** from the QLC+ user folder → fixtures/
//!
//! QLC+ functions (scenes, chasers, shows) have no counterpart here – the show lives
//! in the DAW as MIDI.

use std::collections::HashMap;
use std::fs;
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};

use crate::config::{self, MidiTarget, OutKind, OutputCfg, PatchEntry, Settings, BLOCK_SIZE};
use crate::i18n::t;
use crate::library;
use crate::qxf::{self, Elem};
use crate::tf;

fn home() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

/// Where QLC+ keeps the user's own fixture definitions
pub fn user_fixture_dirs() -> Vec<PathBuf> {
    let h = home();
    let mut v = vec![
        h.join("QLC+").join("Fixtures"),
        h.join("QLC+").join("fixtures"),
        h.join(".qlcplus").join("Fixtures"),
        h.join(".qlcplus").join("fixtures"),
        h.join("Library").join("Application Support").join("QLC+").join("Fixtures"),
    ];
    if let Some(la) = std::env::var_os("LOCALAPPDATA") {
        v.push(PathBuf::from(la).join("QLC+").join("Fixtures"));
    }
    v.into_iter().filter(|p| p.is_dir()).collect()
}

/// .qxw files in the usual places (newest first)
pub fn find_workspaces() -> Vec<PathBuf> {
    let h = home();
    let roots = [
        h.join("Documents"),
        h.join("Documents").join("QLC+"),
        h.join("QLC+"),
        h.join(".qlcplus"),
        h.join("Desktop"),
        h.join("Downloads"),
        h.join("Library").join("Application Support").join("QLC+"),
    ];
    let mut found: Vec<(std::time::SystemTime, PathBuf)> = Vec::new();
    for r in &roots {
        walk(r, 1, &mut found);
    }
    found.sort_by(|a, b| b.0.cmp(&a.0));
    found.into_iter().map(|(_, p)| p).take(40).collect()
}

fn walk(d: &Path, depth: u8, found: &mut Vec<(std::time::SystemTime, PathBuf)>) {
    let Ok(rd) = fs::read_dir(d) else { return };
    for e in rd.flatten().take(500) {
        let p = e.path();
        if p.is_dir() {
            if depth > 0 {
                walk(&p, depth - 1, found);
            }
        } else if p.extension().map_or(false, |x| x.eq_ignore_ascii_case("qxw")) {
            let m = e
                .metadata()
                .and_then(|m| m.modified())
                .unwrap_or(std::time::UNIX_EPOCH);
            if !found.iter().any(|(_, q)| *q == p) {
                found.push((m, p));
            }
        }
    }
}

fn mfr_model_key(manufacturer: &str, model: &str) -> String {
    library::slug(manufacturer, model)
}

/// Copy the user's own QLC+ fixtures into fixtures/.
/// Returns (newly installed, total found, manufacturer+model → fixture id).
pub fn import_user_fixtures(dir: &Path) -> Result<(usize, usize, HashMap<String, String>), String> {
    let mut map = HashMap::new();
    let (mut new, mut total) = (0, 0);
    for d in user_fixture_dirs() {
        let Ok(rd) = fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            if !p.extension().map_or(false, |x| x.eq_ignore_ascii_case("qxf")) {
                continue;
            }
            let Ok(text) = fs::read_to_string(&p) else { continue };
            let Ok(doc) = qxf::parse_xml(&text) else { continue };
            // the parser returns a document node; the fixture is the <FixtureDefinition> in it
            let Some(root) = doc.child("FixtureDefinition") else { continue };
            let manu = root.child("Manufacturer").map(|e| e.text().to_string()).unwrap_or_default();
            let model = root.child("Model").map(|e| e.text().to_string()).unwrap_or_default();
            if model.is_empty() {
                continue;
            }
            total += 1;
            let base = format!("qlc_{}", mfr_model_key(&manu, &model));
            let existed = dir.join("fixtures").join(format!("{base}.qxf")).exists();
            let id = config::install_qxf(dir, &base, &text)?;
            if !existed {
                new += 1;
            }
            map.insert(mfr_model_key(&manu, &model), id);
        }
    }
    Ok((new, total, map))
}

/// What happened during an import (for the UI)
#[derive(Debug, Default)]
pub struct Report {
    pub patch_name: String,
    pub devices: usize,
    pub lines: Vec<String>,
}

fn child_text<'a>(e: &'a Elem, name: &str) -> &'a str {
    e.child(name).map(|c| c.text().trim()).unwrap_or("")
}

/// Mode names of a fixture definition
fn mode_names(text: &str) -> Vec<String> {
    qxf::parse_xml(text)
        .map(|r| r.all("Mode").filter_map(|m| m.attr("Name").map(|s| s.to_string())).collect())
        .unwrap_or_default()
}

/// Import a QLC+ workspace: new patch + outputs + MIDI channels; `current` = saved settings
pub fn import_workspace(dir: &Path, path: &Path, current: &Settings) -> Result<Report, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let doc = qxf::parse_xml(&text)?;
    // the parser returns a document node: <Workspace> sits in it, and <Engine> in that
    let engine = doc
        .child("Workspace")
        .and_then(|w| w.child("Engine"))
        .or_else(|| doc.child("Engine"))
        .ok_or_else(|| {
            t(
                "Das ist keine QLC+-Projektdatei (.qxw) – es fehlt der Geräte-Teil (<Workspace><Engine>).",
                "This is not a QLC+ project file (.qxw) – the device part (<Workspace><Engine>) is missing.",
            )
            .to_string()
        })?;
    let mut rep = Report::default();

    // own fixtures first, so the patch can use them
    let (new_fx, _, custom) = import_user_fixtures(dir).unwrap_or_default();
    if new_fx > 0 {
        rep.lines.push(tf!(
            "{new_fx} eigene QLC+-Fixture(s) nach fixtures/ übernommen",
            "{new_fx} own QLC+ fixture(s) copied to fixtures/"
        ));
    }

    // ---- universes and outputs ----
    let mut uni_map: HashMap<u32, u16> = HashMap::new();
    let mut outputs: Vec<OutputCfg> = Vec::new();
    if let Some(io) = engine.child("InputOutputMap") {
        for u in io.all("Universe") {
            let Some(id) = u.attr("ID").and_then(|s| s.parse::<u32>().ok()) else { continue };
            let mut ours = id.min(config::MAX_UNIVERSE as u32) as u16;
            let name = u.attr("Name").unwrap_or("").to_string();
            for o in u.all("Output") {
                let plugin = o.attr("Plugin").unwrap_or("");
                let params = o.child("PluginParameters");
                let kind = match plugin {
                    "ArtNet" => {
                        if let Some(n) = params.and_then(|p| p.attr("outputUni")).and_then(|s| s.parse::<u16>().ok()) {
                            ours = n.min(config::MAX_UNIVERSE);
                        }
                        let ip = params
                            .and_then(|p| p.attr("outputIP"))
                            .and_then(|s| s.parse::<Ipv4Addr>().ok());
                        OutKind::ArtNet(ip)
                    }
                    "DMX USB" => {
                        let hint = format!("{} {}", o.attr("UID").unwrap_or(""), o.attr("Line").unwrap_or("")).to_lowercase();
                        if hint.contains("open") {
                            OutKind::OpenDmx(String::new())
                        } else {
                            rep.lines.push(tf!(
                                "„{name}“: DMX USB als Enttec Pro angenommen – bei Open-DMX-Adaptern unter Einstellungen → Ausgänge umstellen",
                                "“{name}”: DMX USB assumed to be an Enttec Pro – for Open DMX adapters change it under Settings → Outputs"
                            ));
                            OutKind::EnttecPro(String::new())
                        }
                    }
                    "uDMX" => OutKind::Udmx,
                    "E1.31" => {
                        // sACN universes count from 1
                        if let Some(n) = params.and_then(|p| p.attr("universe")).and_then(|s| s.parse::<u16>().ok()) {
                            ours = n.saturating_sub(1).min(config::MAX_UNIVERSE);
                        }
                        let multicast = params.and_then(|p| p.attr("multicast")).map_or(true, |m| m != "0");
                        let ip = params.and_then(|p| p.attr("ucastIP")).and_then(|s| s.parse::<Ipv4Addr>().ok());
                        OutKind::Sacn(if multicast { None } else { ip })
                    }
                    "OSC" => {
                        let ip = params
                            .and_then(|p| p.attr("outputIP"))
                            .and_then(|s| s.parse::<Ipv4Addr>().ok())
                            .unwrap_or(Ipv4Addr::LOCALHOST);
                        let port = params
                            .and_then(|p| p.attr("outputPort"))
                            .and_then(|s| s.parse::<u16>().ok())
                            .unwrap_or(crate::netout::OSC_DEFAULT_PORT);
                        OutKind::Osc(std::net::SocketAddrV4::new(ip, port))
                    }
                    "OLA" => OutKind::Ola,
                    "Peperoni" => OutKind::Peperoni,
                    "Velleman" => OutKind::Velleman,
                    "" => continue,
                    other => {
                        rep.lines.push(tf!(
                            "„{name}“: Ausgang {other} wird nicht unterstützt – Art-Net bleibt",
                            "“{name}”: output {other} is not supported – stays on Art-Net"
                        ));
                        continue;
                    }
                };
                outputs.push(OutputCfg { universe: ours, kind });
            }
            uni_map.insert(id, ours);
        }
    }

    // ---- fixtures ----
    let lib = library::get().ok();
    let mut entries: Vec<PatchEntry> = Vec::new();
    // DMX channels per entry (for the MIDI block mapping)
    let mut widths: Vec<usize> = Vec::new();
    for f in engine.all("Fixture") {
        let manu = child_text(f, "Manufacturer");
        let model = child_text(f, "Model");
        let mode = child_text(f, "Mode");
        let name = child_text(f, "Name");
        let qlc_uni: u32 = child_text(f, "Universe").parse().unwrap_or(0);
        let address: u16 = child_text(f, "Address").parse::<u16>().unwrap_or(0) + 1;
        let channels: usize = child_text(f, "Channels").parse().unwrap_or(1).max(1);
        let universe = *uni_map.get(&qlc_uni).unwrap_or(&(qlc_uni.min(config::MAX_UNIVERSE as u32) as u16));
        let label = if name.is_empty() { model } else { name };

        // QLC+ generic dimmer pack: n × 1 channel
        if manu.eq_ignore_ascii_case("generic") && model.eq_ignore_ascii_case("generic") {
            entries.push(PatchEntry {
                name: label.to_string(),
                fixture: "generic_dimmer".into(),
                universe,
                address,
                mode: None,
                count: channels,
                spacing: Some(1),
                shared: Vec::new(),
                labels: Vec::new(),
                addresses: Vec::new(),
                notes: Vec::new(),
                group: String::new(),
            });
            widths.push(channels);
            continue;
        }

        let key = mfr_model_key(manu, model);
        let (fixture, def_text) = if let Some(id) = custom.get(&key) {
            let text = fs::read_to_string(dir.join("fixtures").join(format!("{id}.qxf"))).unwrap_or_default();
            (id.clone(), text)
        } else if let Some((l, e)) = lib.and_then(|l| {
            l.entries
                .iter()
                .find(|e| library::slug(&e.manufacturer, &e.model) == key)
                .map(|e| (l, e))
        }) {
            (format!("{}{}", config::LIB_PREFIX, key), l.text(e).into_owned())
        } else {
            rep.lines.push(tf!(
                "„{label}“ ({manu} {model}) nicht gefunden – übersprungen",
                "“{label}” ({manu} {model}) not found – skipped"
            ));
            continue;
        };

        let modes = mode_names(&def_text);
        let mode = if mode.is_empty() || modes.len() <= 1 {
            None
        } else if modes.iter().any(|m| m.eq_ignore_ascii_case(mode)) {
            Some(mode.to_string())
        } else {
            rep.lines.push(tf!(
                "„{label}“: Modus „{mode}“ nicht gefunden – erster Modus genommen",
                "“{label}”: mode “{mode}” not found – using the first mode"
            ));
            None
        };
        entries.push(PatchEntry {
            name: label.to_string(),
            fixture,
            universe,
            address,
            mode,
            count: 1,
            spacing: None,
            shared: Vec::new(),
            labels: Vec::new(),
            addresses: Vec::new(),
            notes: Vec::new(),
            group: String::new(),
        });
        widths.push(channels);
    }
    if entries.is_empty() {
        return Err(t("Keine importierbaren Geräte im Workspace gefunden.", "No importable devices found in the workspace.").into());
    }
    rep.devices = entries.len();

    // ---- new named patch ----
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "QLC+".into());
    let base = format!("QLC+ {stem}");
    let mut name = config::sanitize_patch_name(&base);
    let mut n = 2;
    while config::patch_path(dir, &name).exists() {
        name = config::sanitize_patch_name(&format!("{base} {n}"));
        n += 1;
    }
    rep.patch_name = config::create_patch(dir, &name, &entries, &[])?;

    // ---- settings: outputs + MIDI channels for new universes/blocks ----
    let mut s = current.clone();
    let imported_unis: Vec<u16> = {
        let mut v: Vec<u16> = outputs.iter().map(|o| o.universe).collect();
        v.sort_unstable();
        v.dedup();
        v
    };
    s.outputs.retain(|o| !imported_unis.contains(&o.universe));
    s.outputs.extend(outputs.iter().cloned());

    let mut needed: Vec<(u16, u8)> = Vec::new();
    for (e, len) in entries.iter().zip(widths.iter().copied()) {
        let first = (e.address as usize - 1) / BLOCK_SIZE;
        let last = ((e.address as usize - 1) + len.saturating_sub(1)).min(511) / BLOCK_SIZE;
        for b in first..=last {
            let k = (e.universe, b as u8);
            if !needed.contains(&k) {
                needed.push(k);
            }
        }
    }
    needed.sort_unstable();
    let mut added = Vec::new();
    let mut missing = Vec::new();
    for (u, b) in needed {
        if s.midi.iter().flatten().any(|m| m.universe == u && m.block == b) {
            continue;
        }
        match s.midi.iter().position(|m| m.is_none()) {
            Some(ch) => {
                s.midi[ch] = Some(MidiTarget { universe: u, block: b });
                added.push(format!("MIDI {} → {} {u} / Block {}", ch + 1, t("Universum", "universe"), b + 1));
            }
            None => missing.push(format!("{u}/{}", b + 1)),
        }
    }
    if s != *current {
        config::write_config(dir, &s)?;
    }
    if !added.is_empty() {
        rep.lines.push(added.join(", "));
    }
    if !missing.is_empty() {
        rep.lines.push(tf!(
            "Keine freien MIDI-Kanäle mehr für Universum/Block {} – unter Einstellungen zuordnen",
            "No free MIDI channels left for universe/block {} – assign them under Settings",
            missing.join(", ")
        ));
    }
    for o in &outputs {
        rep.lines.push(tf!(
            "Universum {} → {}",
            "Universe {} → {}",
            o.universe,
            o.kind.label()
        ));
    }
    Ok(rep)
}
