<img width="1200" alt="Tino MIDI2DMX" src="docs/banner.png" />

> **MIDI₂DMX by Der-Tino** is the new name of *MIDI ArtNet Bridge / DMX Bridge* (since 1.3). Old REAPER projects keep loading it; delete the old `DMX Bridge.clap/.vst3` once. Your config folder moves by itself to `Documents/Der-Tino/MIDI2DMX`.


# Tino MIDI₂DMX – MIDI → DMX as a CLAP/VST3 plugin

*[Deutsche Version](README.de.md)*

[![GitHub Sponsors](https://img.shields.io/badge/Sponsor-GitHub-ea4aaa?logo=githubsponsors&logoColor=white)](https://github.com/sponsors/Der-Tino) [![Ko-fi](https://img.shields.io/badge/Support-Ko--fi-FF5E5B?logo=ko-fi&logoColor=white)](https://ko-fi.com/dertino)

Program your light show as MIDI notes in your DAW (built and tested for **Reaper**) – the
plugin sends it straight out as **Art-Net**. No QLC+, no virtual MIDI cable, no background script.

- Note = DMX channel, velocity = value, CC lanes for fades
- Built-in fixture library (~1800 fixtures) plus your own fixtures
- Patch editor, live stage preview with colours and strobe
- Output via **Art-Net, sACN (E1.31), OSC or OLA**, or a **USB DMX adapter** (Enttec DMX USB Pro
  and compatibles, Open DMX / FTDI, uDMX, Eurolite PRO, DMX4ALL)
- **Import from QLC+**: devices, universe outputs and your own fixtures
- English and German interface (follows your system language)

## Installation

**1. Download** the ZIP for your system from the
[**Releases page**](https://github.com/Der-Tino/MIDI_2_DMX/releases/latest)
(under *Assets*: `MIDI2DMX-windows.zip`, `MIDI2DMX-macos-universal.zip` or
`MIDI2DMX-linux.zip`). Don't use the green *Code* button – that's the source code.

**2. Unzip** it. Inside are `MIDI2DMX.clap` and `MIDI2DMX.vst3`. You only need one
of them – **CLAP is recommended** for Reaper.

**3. Copy** the plugin into the plugin folder. Paste the short path into the address bar
of Explorer / *Go to Folder* in Finder; create the folder if it doesn't exist.

**Windows** (paste into the Explorer address bar)

| Format | Paste this | Full path |
|---|---|---|
| CLAP | `%COMMONPROGRAMFILES%\CLAP` | `C:\Program Files\Common Files\CLAP` |
| VST3 | `%COMMONPROGRAMFILES%\VST3` | `C:\Program Files\Common Files\VST3` |
| CLAP without admin rights | `%LOCALAPPDATA%\Programs\Common\CLAP` | `C:\Users\<you>\AppData\Local\Programs\Common\CLAP` |

`MIDI2DMX.vst3` is a folder on Windows – copy the whole folder.

**macOS** (Finder → *Go* → *Go to Folder…*, or ⇧⌘G)

| Format | Paste this | Full path |
|---|---|---|
| CLAP | `~/Library/Audio/Plug-Ins/CLAP` | `/Users/<you>/Library/Audio/Plug-Ins/CLAP` |
| VST3 | `~/Library/Audio/Plug-Ins/VST3` | `/Users/<you>/Library/Audio/Plug-Ins/VST3` |

The plugin is not signed, so remove the quarantine flag once in Terminal:

```bash
xattr -dr com.apple.quarantine ~/Library/Audio/Plug-Ins/CLAP/"MIDI2DMX.clap"
```

**Linux**

| Format | Short | Full path |
|---|---|---|
| CLAP | `~/.clap` | `/home/<you>/.clap` |
| VST3 | `~/.vst3` | `/home/<you>/.vst3` |

**4. In Reaper:** *Options → Preferences → Plug-ins → CLAP* (or *VST*) → **Re-scan**.
Then add **MIDI2DMX (Der-Tino)** to your light MIDI track.

**5. Your settings and fixtures** live in the configuration folder, created on first start:

| System | Paste this | Full path |
|---|---|---|
| Windows | `%USERPROFILE%\Documents\Der-Tino\MIDI2DMX` | `C:\Users\<you>\Documents\Der-Tino\MIDI2DMX` |
| macOS | `~/Documents/Der-Tino/MIDI2DMX` | `/Users/<you>/Documents/Der-Tino/MIDI2DMX` |
| Linux | `~/Documents/Der-Tino/MIDI2DMX` | `/home/<you>/Documents/Der-Tino/MIDI2DMX` |

On Windows it is always this folder in your user profile, even if your Documents
folder is synced to OneDrive. You can pick another folder under *Settings*.

**Updating:** download the new release and overwrite the old plugin file. Your
configuration folder stays untouched. The plugin tells you when a new version is out – it
asks GitHub once a day and only shows a link, nothing is downloaded. Under
*Settings → About* you can include beta versions or switch the check off.

## Quick start in Reaper

Reaper works out of the box:

1. Put the plugin on the track with your light MIDI (**one instance per project**) and
   set your node's IP under *Settings* (or let the plugin search for nodes).
2. That's it with the **CLAP** version: it switches on **Prevent anticipative FX** for its
   own track (*Settings → REAPER*, on by default). By default Reaper renders tracks about
   200 ms ahead; for audio that doesn't matter, but the plugin sends Art-Net the moment it
   is processed, so the light would come early. With the **VST3** version set it by hand:
   right-click the track → *Track performance options* → **Prevent anticipative FX**.

New setup? The *Live* tab shows a **quick start** with the three steps (output, devices, MIDI
mapping) and buttons that take you there, until everything is set up.

Tips:

- Can't type into text or number fields? In the FX window enable
  **“Send all keyboard input to plugin”**.
- *Settings → Export Reaper note names*, then in the MIDI editor
  *File → Note names → Load note names from file* – shows “Washer: Red” instead of “C#-1”.

## Outputs and USB DMX adapters

*Settings → Outputs per universe*: choose per universe **Art-Net** (default IP or its own IP),
**sACN / E1.31** (multicast, or unicast to an IP – sACN counts universes from 1, so universe 0
here is sACN universe 1), **OSC** (`/<universe>/dmx/<channel>` with 0–1, as QLC+ sends it),
**OLA** (the OLA daemon on this computer), **Enttec DMX USB Pro** (and compatibles such as
DMXking ultraDMX or Eurolite USB-DMX512 PRO MK2), **Open DMX / FTDI adapter**, **uDMX**,
**Eurolite USB-DMX512 PRO** (the old one without MK2) or **DMX4ALL USB-DMX** (Stage-Profi …).
With sACN you can set the **priority** (a house desk with a higher one takes over); with Open
DMX the **frame rate** (cheap clones sometimes flicker – lower it). The port can stay on *automatic*. A universe is only sent when a MIDI channel is
mapped to it. The top of the window shows every output with its universes, the adapter,
its port and whether it answers (green), is open but unconfirmed (yellow – an Open DMX can never
answer) or not connected (red).

- Enttec Pro, Open DMX and other FTDI adapters need the
  [FTDI VCP driver](https://ftdichip.com/drivers/vcp-drivers/) (built into macOS and Linux).
- uDMX on Windows needs the WinUSB driver, installed once with [Zadig](https://zadig.akeo.ie/).
- Linux: add yourself to the `dialout` group (serial ports) or set a udev rule (uDMX).

## Import from QLC+

*Patch → ⋯ Patch file → Import from QLC+ …*: pick a QLC+ project (`.qxw`, the plugin lists the
ones it finds in Documents, Desktop and Downloads) or paste its path. The `.qxw` is only read, never
written. The import creates a **new patch of your own** with all devices, takes over the **outputs per universe** (Art-Net IP, DMX USB, uDMX),
maps free MIDI channels to universes that have none yet and copies **your own QLC+ fixtures**
into *My Fixtures*. Scenes and chasers have no counterpart – the show lives as MIDI in your DAW.

## Groups and the address plan

- **Channels** (*Patch*, ▸ in front of a device line): every channel of the line with the MIDI
  note that drives it on each device. *Custom notes* there lets you give single channels any MIDI
  channel and note (yellow); that note then drives only this channel. In the file:
  `notes=1.2=1:40` (device 1, channel 2 → MIDI channel 1, note 40).
- **Devices of a line** (▸ when the amount is more than 1): each device can get its own name
  (e.g. *Stage Left* / *Stage Right*) and its own start address.
- **Groups** (column *Group* in the patch, *Groups …* for the group manager): sort lines into
  groups such as *Stage Left*, *Stage Right*, *Blinder* or *Ambience*. Patch, Live and the stage
  view are ordered by them. The group manager creates, renames, sorts and deletes groups and sets
  their stage place. In the file: `group=Stage Left`.
- **Stage view** (*Live → Stage → View: Stage*): every group stands at its place – pick
  *Stage place* (front / middle / rear × left / centre / right) in the group manager (*Patch → Groups …*).
  In the file: `stage=front-left`. *View: List* shows all devices side by side.
- **First start:** an example patch (2 RGB PARs in *Stage Front*, an RGBW wash in *Stage Rear*)
  shows everything at once; replace it with your own devices. *Settings* starts with a help box:
  one note = one DMX channel, 128 notes = one block, 4 blocks (4 MIDI channels) = one universe,
  16 MIDI channels = at most 4 full universes per plugin.
- **Unsaved changes** to a patch are kept in `drafts/` and come back after closing the plugin or
  REAPER; *Ctrl+S* saves.
  To drive several channels with one note, give them the same custom MIDI note.
- **Address plan** (*Patch → Devices → Address plan …*, opens in its own window): one row per fixture with the start address (for the
  display) and the DIP switches side by side, output and MIDI notes; copy as text, *Save as PDF*
  (into `export/`, to pass on) or *Print* on A4.

## Fixture test and Art-Net monitor

- **Faders** (*Live*): a moved fader is an override (the fader area glows yellow) and holds until
  MIDI arrives on that channel; the lock next to it keeps it even against MIDI. *Reset faders* /
  *Reset faders + locks* hand control back to MIDI.
- **Fixture test** (*Live → Fader → Test*, the area glows red): hold the *Test* button of a device
  or *Test all* – on while held; with *Test hold* they latch (click on, click off) so you can walk
  over and check. Expanded, a *Test* tick per channel sets what goes to 255 (default:
  dimmer and colours – no strobe, no fog; saved in `test.txt`); everything else goes to its rest
  value. The test overrides MIDI, master and blackout.
- **Test values:** while test mode is on, a fader, *0* or *Max* sets a test-only value (the fader
  turns red) – e.g. to pin a dimmer while checking colours. Switching test mode off drops them;
  your normal overrides underneath are back as they were. Faders show their state: yellow =
  override or locked, red = test value.
- **Art-Net monitor** (tab): every Art-Net sender this computer sees, per universe, with packets per
  second and a view of all 512 channels. Two senders on one universe are flagged in red.
  *Memory* marks every channel that was ever above 0 – handy when a MIDI note
  lands on the wrong channel. *Settings → Art-Net monitor* switches between the plain grid and *Phosphor* (default), drawn as an oscilloscope:
  a CRT with afterglow and bloom in an instrument front – *INTENSITY* (faint trace up to blown out),
  *FOCUS* (sharp in the middle), *SCALE ILLUM* (graticule bulb), *MEMORY* / *CLEAR* buttons and a
  *CHANNEL* knob that steps through the channels and shows channel and value in its windows
  (drag the knobs, double-click = default; hovering or clicking a cell works too).
  *DISPLAY* shows the values as DEC, % or HEX – or **TRACE**: all channels as one beam curve,
  with *CH / DIV* to zoom (512 down to 16 channels) and *POSITION* to pick the block.
- **Run in background** (monitor): keeps listening and remembering (*Memory*) while the monitor
  is closed – for programming. Off by default: then the monitor costs nothing on a show laptop.
  On Windows, while the monitor listens, another Art-Net program on the same PC may miss unicast
  packets.

## Built for the stage

- **Saving during a show doesn't drop the light:** a reload (patch, fixture or settings saved)
  keeps every channel whose assignment didn't change – value, override and lock.
- **Config folder gone for a moment** (USB stick, network or cloud folder syncing): the last show
  keeps running, the header says so in red, changes are picked up when the files are back.
- **Self-healing output:** should the sending ever crash, it restarts itself at once and the header
  shows it.
- MIDI is handled lock-free in the audio thread; nothing there can block or stall your DAW.

## How it works

```
MIDI channel →  universe + block   (like the input blocks on an X32)
Note 0–127   →  slot in the block  (note 0 = first channel of the block)
Velocity     →  DMX value          (1–127 → 2–255, 127 = full)
Note off     →  rest value         (from the fixture file, default 0)
CC 0–119     →  same slot as the note, value is held → for fades
```

Default mapping (changeable under *Settings*):

| MIDI channel | Universe | Block | DMX      |
|-------------:|---------:|------:|----------|
| 1–4          | 0        | 1–4   | 1–512    |
| 5–8          | 1        | 1–4   | 1–512    |
| 9–16         | off      |       |          |

**Fades:** draw a curve in a CC lane with the same number as the note (slots 0–119 of
each block). Poly aftertouch changes a held note. The latest event wins.

## The tabs

| Tab | What |
|---|---|
| **Live** | fixture test, stage view with live colours and strobe, a fader per channel, strobe calculator (Hz/BPM) |
| **Patch** | several named patches; *+ Add device* (My Fixtures or the library – one window with search); each line shows its MIDI notes; *Edit* opens its fixture; overlapping addresses in red; per-device names, addresses and custom notes |
| **My Fixtures** | your own fixtures (channels, types, rest values, value ranges): new, from a template, in folders (e.g. per band), delete, export as QLC+ `.qxf` |
| **Fixture Library** | ~1800 fixtures by manufacturer, searchable; add straight to the patch |
| **Art-Net Monitor** | who sends Art-Net on the network, per universe, with all channel values |
| **Settings** | node IP and node search, MIDI channel → universe/block, display, config folder |

Size (50–200 %) and language are at the top right; resize the window at the grip in the
bottom-right corner or at the edge of Reaper's FX window. **▲** folds the header away to a single
line (tabs, active patch, packets/s) – more room for the monitor. **?** switches on help mode:
hovering sections and controls explains them.

## Support the project

Found a bug? *Settings → About → Report a bug* opens a pre-filled
[issue form](https://github.com/Der-Tino/MIDI_2_DMX/issues/new/choose).
If you like the plugin, you can support it via
[**GitHub Sponsors**](https://github.com/sponsors/Der-Tino) or [**Ko-fi**](https://ko-fi.com/dertino)
(no GitHub account needed) – also via the ♥ button in the plugin.

---

# Reference

## Configuration folder

Everything can be edited in the plugin or by hand in any text editor – **saved changes
are picked up automatically** within about a second. Each save keeps the previous
version as `.bak`. To move your setup to another computer, copy the whole folder.

```
Der-Tino/MIDI2DMX/
├── config.txt          Art-Net target IP, refresh rate, MIDI channel → universe/block, outputs
├── patch.dmxpatch      default patch: name | fixture | universe | start address
├── patches/            more named patches (Tour.dmxpatch, Club.dmxpatch, …)
├── fixtures/           your own fixture types, one per file (.fixture or QLC+ .qxf),
│                       in sub-folders if you like (e.g. fixtures/Band XY/)
├── export/             fixtures exported as QLC+ .qxf
├── ui.txt              size, language, Hz/BPM, note display, update check (all projects)
├── update-check.txt    result of the last update check
└── reaper-notennamen/  Reaper note-name files (created on request)
```

### config.txt

```
artnet_ip   = 192.168.0.50     # IP of your Art-Net node (255.255.255.255 = broadcast)
artnet_port = 6454
refresh_hz  = 40
cc_input    = on
midi1       = 0 1              # MIDI channel 1 → universe 0, block 1 (DMX 1–128)
midi2       = 0 2
midi3       = off
```

The target IP is the **node's** IP, not your computer's. The *Settings* tab shows
which IP your computer sends from, warns if the node is in a different subnet, and can
search the network for nodes.

### Fixture files

`fixtures/my_par.fixture` (file name = fixture name used in the patch; older versions used `.txt`
and are renamed once):

```
name = My PAR
# channel | type | label | rest value
1 | dimmer | Dimmer | 255
2 | red    | Red
3 | green  | Green
4 | blue   | Blue
5 | white  | White
6 | amber  | Amber
7 | uv     | UV
8 | strobe | Strobe
  0-9    | open        | no strobe        ← value ranges for the channel above
  10-255 | strobe 1-25 | strobe 1–25 Hz
```

**Channel types:** `dimmer, dimmer_fine, red, green, blue, white, amber, uv, lime, indigo,
cyan, magenta, yellow, colorwheel, colormacro, cto, strobe, pan, pan_fine, tilt, tilt_fine,
pt_speed, gobo, gobo_rotation, prism, prism_rotation, focus, zoom, iris, frost, rotation,
effect, speed, fog, maintenance, other` (German keywords work as well).

**Value ranges** (`from-to | function | label`), equivalent to QLC+ capabilities:

| Function               | Meaning                                              |
|------------------------|------------------------------------------------------|
| `open`                 | light on, no strobe                                  |
| `closed`               | shutter closed, dark                                 |
| `strobe 1-25`          | strobe across the range, 1 → 25 Hz (also `strobe 60-1500 bpm`) |
| `random 1-20`          | random strobe                                        |
| `color #ff8000`        | colour on a colour wheel/macro (also `color red`)    |
| `color red green`      | split colour                                         |
| `off`                  | no function                                          |
| anything else          | free text (gobo 3, auto program …)                   |

A strobe channel without ranges defaults to 0–9 open, 10–255 = 1–25 Hz – check the
threshold on your fixture.

QLC+ fixture files (`.qxf`) can simply be dropped into `fixtures/`; channels, modes,
default values and capabilities (incl. strobe Hz and colours) are imported.

### patch.dmxpatch

```
Washer | generic_wall_washer_rgbw | 0 | 1
PAR    | generic_par_rgbwauv      | 0 | 9   | count=12          ← PAR 1 … PAR 12 in a row
Spot   | my_spot         | 0 | 105 | mode=8 Channel    ← mode of a .qxf fixture
```

Optional columns: `mode=…`, `count=n` (or `x12`), `spacing=n` (address step,
default = channel count), `names=Stage Left, Stage Right` and `addresses=1, 40` (own name / start
address per device of the line, `-` = in a row).

A fixture written as `lib:<manufacturer_model>` (e.g. `lib:eurolite_led_par_56`) is used
straight from the built-in library – *Fixture Library → Add to patch* does that for you,
so library fixtures don't have to be copied to `fixtures/`. Copy one to *My
Fixtures* only if you want to change it.

**Several patches:** besides `patch.dmxpatch` you can keep named patches in `patches/`
(*Patch → ⋯ Patch file*: new, save as, rename, delete). Each plugin instance remembers its
active patch in the DAW project, so different songs or projects can use different patches.

The generic templates (dimmer, RGB/RGBW PARs, wall washer, LED bar, blinder, strobe, fog machine,
hazer, moving head) are built in and not files in `fixtures/`; *My Fixtures → From template …*
makes an own copy you can change.

**Fixture copies in the patch:** on saving, a patch stores a copy of every own fixture it uses at
its end. If a fixture file is missing (deleted, or the patch came from someone else), the copy is
used; *Add to “My Fixtures”* in the expanded line turns it into a file again. A file in
`fixtures/` always wins over the copy.

Errors (typos, overlapping addresses, devices without a MIDI mapping) are shown in
yellow/red in the plugin; the rest of the configuration keeps running.

## Technical details

- The audio thread only writes atomics – no locks, no allocations.
- Art-Net runs in its own thread with a 40 Hz keep-alive; changes go out immediately
  (max. ~44 Hz per universe). Network errors are recovered automatically.
- *Art-Net output* off = nothing is sent at all (e.g. when the house desk takes over).
- Master and blackout are plugin parameters and can be automated or mapped to a
  controller. With a dimmer channel only the dimmer is pulled down, so colours stay clean.

## Building from source

```bash
# Rust: https://rustup.rs
cargo xtask bundle midi2dmx --release
# macOS universal binary (Intel + Apple Silicon):
cargo xtask bundle-universal midi2dmx --release
```

Output: `target/bundled/`. GitHub Actions builds Windows, macOS and Linux on every push;
*Actions → Build → Run workflow* with a release tag (e.g. `v1.2.0`) creates a release.

Update the embedded QLC+ library:

```bash
git clone --depth 1 https://github.com/mcallegari/qlcplus /tmp/qlcplus
python3 tools/update_library.py /tmp/qlcplus
```

## License

Tino MIDI2DMX – Copyright (C) 2026 Der-Tino and contributors

This program is free software: you can redistribute it and/or modify it under the terms
of the **GNU General Public License** as published by the Free Software Foundation,
either **version 3** of the License, or (at your option) any later version.
It is distributed in the hope that it will be useful, but WITHOUT ANY WARRANTY.
See [`LICENSE`](LICENSE) for the full text.

In short: everyone may use, study, modify and share it for free. Anyone who distributes
it – modified or not – must do so under the same license and include the source code.

## Third-party components

| Component | License | Notes |
|---|---|---|
| [QLC+](https://www.qlcplus.org) fixture definitions | Apache 2.0 | `library/` – embedded, files unchanged (only packed into one file); update with `tools/update_library.py` |
| Own fixture definitions | GPL-3.0-or-later | `library/custom/` – e.g. a 9 × 15 W RGBW wall washer |
| [NIH-plug](https://github.com/robbert-vdh/nih-plug) | ISC | plugin framework; `vendor/nih_plug` is a modified copy, see `VENDORED.md` |
| [vst3-sys](https://github.com/RustAudio/vst3-sys) | GPLv3 | VST3 bindings used for the VST3 build |
| `vendor/nih_plug_egui` | ISC | modified copy, see `VENDORED.md` |
| `vendor/egui-baseview` | MIT | modified copy (UI zoom), see `VENDORED.md` |
| [Space Grotesk](https://github.com/floriankarsten/space-grotesk) Bold | SIL OFL 1.1 | `assets/fonts/` – wordmark font, embedded |
| [Share Tech Mono](https://fonts.google.com/specimen/Share+Tech+Mono) | SIL OFL 1.1 | `assets/fonts/` – characters on the scope screen, embedded |
| [Fira Sans](https://github.com/mozilla/Fira) SemiBold (Latin subset) | SIL OFL 1.1 | `assets/fonts/` – key labels, embedded |
| [serialport-rs](https://github.com/serialport/serialport-rs) | MPL-2.0 | USB DMX via serial port (Enttec, FTDI) |
| [socket2](https://github.com/rust-lang/socket2) | MIT / Apache-2.0 | Art-Net monitor (shared UDP port) |
| [rusb](https://github.com/a1ien/rusb) / [libusb](https://libusb.info) | MIT / LGPL-2.1 | uDMX; libusb is built in |

Every download has a `licenses/` folder with `THIRD-PARTY-LICENSES.txt`: the licence of each Rust crate in the
build (generated by `tools/third_party_licenses.py`, which also stops the build if a crate's
licence doesn't go with the GPL), plus the licence texts of QLC+ and the fonts. Manufacturer and
product names in the fixture library belong to their owners and only name the devices.
