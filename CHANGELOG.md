# Changelog

Only what changed for users – beta-to-beta back-and-forth is left out.

## 1.3.0 (pre-release)

### New name and look
- **MIDI2DMX by Der-Tino** is the new name of MIDI ArtNet Bridge / DMX Bridge: the plugin speaks
  far more than Art-Net by now, and Art-Net is someone else's name. In the host it shows as
  „MIDI2DMX (Der-Tino)“, the files are `MIDI2DMX.clap` / `MIDI2DMX.vst3`. The plugin IDs stay the
  same, so REAPER projects keep loading it. **Delete the old `DMX Bridge.clap` / `.vst3`** – the
  same plugin twice confuses the host.
- **Tidier download:** the plugins and a short `README.txt` at the top, every licence text in
  `licenses/`. No more empty leftover `DMX Bridge.vst3` from the build cache.
- **Config folder** is now `Documents/Der-Tino/MIDI2DMX` (room for more Tino plugins). The old
  `Documents/DMX-Bridge` is moved there once, with everything in it, the first time the plugin starts.
- **New logo:** a 5-pin MIDI socket whose contacts flash with incoming MIDI, next to the
  wordmark „MIDI₂DMX“ – a picture file (`assets/midi2dmx.png`), sharp at every UI size.
- **Fixture library** updated to QLC+ 4148033 (2026-12-23), with our fix for the *ADB Warp M*
  (external DMX output channel names) that QLC+ accepted.
- **Tinotronix emblem** on the scope is a picture file too (`assets/tinotronix.png`); replace the
  file to change it.
- **One look, 2000s style:** every button is a glossy key, the tabs are big keys that are easy to
  hit, the master fader has a glowing run and a chrome cap, *View* is a List/Stage switch, the
  header folds away with a handle in the middle. Groups are framed – heading and rows sit inside
  one outline with an orange bar. The Art-Net monitor grid is an amber LCD panel.
- *(rc.1/rc.2 only)* **Skins** (*Settings → Display → Skin*) – dropped again in rc.3:
  - **Rack '02** (new default): faceplate like the rack plugins of the early 2000s – steel
    plate, screws, 70s stripes, amber LCD readouts, lit keys, fader caps like on a desk; group
    headings as warm bands, universe and address as small LCD windows, lighter every second line.
  - **Classic**: the plain dark look of 1.2.
  Skins only change colours and edges; sizes, layout and what colours mean stay the same.

## 1.2.0 (2026-12-22)

### Built for the stage
- Saving during a show no longer drops the light: a reload keeps every channel whose assignment
  didn't change – value, override, lock and group levels.
- If the config folder or patch can't be read for a moment (USB stick, network/cloud folder),
  the last show keeps running; the header says so in red.
- Should the sending ever crash, it restarts itself at once (shown in the header).
- Removing the plugin no longer waits long for an update check on an offline laptop.
- **Bypass in the host stops the output** – the plugin has a real bypass now: the light goes to
  black for a moment, then nothing is sent; before, it kept sending the last state while bypassed.
- Output / Blackout / Master act at once, even after the plugin sat idle for a long time (the
  Output switch could no longer be switched back on).
- Art-Net Monitor: input (from the network) and output (this instance) side by side, each
  foldable; plain universe numbers, and a hint with the usual causes when nothing arrives from
  the network.
- The master lights up yellow when it isn't at 100 % and red at 0 %; the Blackout switch is red
  while on – a dimmed or dark show can't go unnoticed.
- **A patch carries copies of its own fixtures.** A deleted fixture or a patch handed to someone
  else keeps working; *Add to “My Fixtures”* turns the copy into a file again.

### First start and usability round
- **Example patch on first start:** 2 RGB PARs (group *Stage Front*) and an RGBW wash
  (*Stage Rear*), so faders, stage view, groups and MIDI notes are visible right away. A card in
  *Live* says what it is and how to replace it.
- **Stage view:** the preview in *Live* has a *View* menu – *Stage* puts every group at its place
  (front / middle / rear × left / centre / right, chosen at the group heading in *Patch*), *List*
  shows all devices side by side as before.
- **Help box in Settings:** how MIDI becomes light (one note = one DMX channel, 128 notes = one
  block, 4 blocks = one universe), the limits (16 MIDI channels = at most 4 full universes,
  velocity steps of 2, sACN counts from 1), the colours and the terms. Settings start with the
  outputs, then the MIDI mapping.
- **Status at a glance:** one output pill in the header (✔ green sending · ⚠ yellow check it ·
  ✖ red not getting out; details on hover, click = settings) and a MIDI lamp that flashes with
  every incoming message. States carry a sign as well as a colour.
- **Tables:** calmer blue-grey heading with a clear edge, visible lines, an opened device sits in
  a frame; narrower columns and short labels (*Ch. mode*, *12 ch*, *Uni.*); the *Fixture*
  column is gone (change it in the ▸ part of the line); one channel shows *53*, one note
  *note 52*; *Active range* only for channels that really have ranges; custom notes with separate
  *MIDI channel* and *MIDI note* columns.
- **Fewer slips:** Ctrl+S saves the patch or the fixture, Esc closes windows; click the ⚠ of an
  overlapping line to move it to the next free address; a missing fixture says so in the line
  and the ▸ part offers another one; **unsaved patch changes survive closing the plugin or
  REAPER** (kept in `drafts/`, back on next open).
- **Group manager** (*Patch → Groups …*): create, rename, sort and delete groups and set their
  stage place; every patch line has a *Group* dropdown (with *+ New group …*). The fixture picker
  in the ▸ part is gone – it only appears when a line's fixture is missing. A new group is named
  after the first free stage place (*Front centre* …) and follows its place until you rename it.
- **Art-Net Monitor:** input and output tables sit next to each other without a gap; opens with the plain view; the phosphor scope (Tinotronix) is an option in
  *Settings → Display*.
- Brighter hint text and slightly larger small text – readable on a dark stage.

### Easier
- **Patch:** the patch file in one line (*Save* turns yellow when there are changes; the rest sits
  behind *⋯*); one *+ Add device* window with search (*My Fixtures · Fixture Library*); every
  line shows its MIDI notes; clear column names; overlapping addresses in red naming the other
  device; *Edit* on every line opens its fixture (a template or library fixture becomes your own
  copy); *Undo* after *Remove* (also Ctrl+Z).
- **Custom MIDI notes:** in an expanded device line, *Custom notes* lets you give single channels
  any MIDI channel and note; custom notes are yellow everywhere.
- **Colours:** yellow means “changed / overridden”; plain information (DMX range, MIDI notes) is
  blue.
- **Groups for sorting:** give patch lines a group (*Stage Left*, *Stage Right*, *Blinder*,
  *Ambience* …); patch, Live and the stage view are ordered by it, the stage shows the groups
  side by side. The old groups (one note on a group channel) are gone – custom MIDI notes cover
  that; old group lines in a patch are ignored with a note.
- **Same columns in Patch and Live:** name (your own or the model), maker (*My Fixtures* and
  templates in italic blue – not a company), channel mode, universe, DMX, MIDI.
- **MIDI mapping** (*Settings*) is a list now: only the channels in use, *+ Add mapping* for more.
- **More outputs (as in QLC+):** E1.31 / sACN (multicast or unicast), OSC (`/<universe>/dmx/<channel>`,
  like QLC+) and OLA; Eurolite USB-DMX512 PRO (old version) and DMX4ALL USB-DMX; Pro-compatible
  adapters (DMXking ultraDMX, Eurolite PRO MK2) named in the list; sACN priority and Open DMX frame
  rate adjustable. The QLC+ import takes these outputs over too.
- **Templates:** more of them (RGB PAR, LED bar, blinder, strobe, fog machine, hazer); they are
  starting points in *My Fixtures*, no longer devices of their own.
- **Address plan:** *Save as PDF* (into export/, no print dialog) next to *Print*.
- **My Fixtures:** ranges explain themselves (*Custom label* instead of *Text*); no switching away
  from a fixture with unsaved changes.
- **Live:** device lines and faders as a table with column headings; values as DEC, % or HEX;
  the type column only where it adds something.
- **Quick start** on the Live tab until devices and MIDI are set up; the active patch is always
  shown at the top; *Custom Fixtures* is now *My Fixtures*; more help texts in help mode.

### New
- **USB DMX adapters** next to Art-Net: Enttec DMX USB Pro and compatibles, Open DMX (FTDI),
  uDMX. Output chosen per universe (*Settings → Outputs*: Art-Net / USB / off). An Enttec Pro
  is asked for its firmware, so “connected” means it really answered; ports are listed as
  FTDI / USB / not USB.
- **Outputs at a glance:** the top of the window shows every output with its universes,
  adapter, port and state (green answered, yellow unconfirmed, red not connected).
- **QLC+ import:** take over a QLC+ workspace – patch, own fixtures and output settings.
- **Groups:** one note drives several channels at once (e.g. all dimmers), played on their own
  MIDI channel (default CH 16, *Settings*).
- **Address plan** (*Patch*): what to set on every fixture – start address and DIP switches
  side by side; copy as text or print on A4.
- **Fixture test** (*Live → Fader → Test*): test buttons per device and for all devices, held
  or latched (*Test hold*); per channel you tick what goes to 255. Overrides MIDI, master and
  blackout; the fader area glows red while testing.
- **Test values:** in test mode a fader, *0* or *Max* sets a test-only value (red) – it holds
  while testing and vanishes when test mode ends; normal overrides underneath stay as they were.
  Faders show their state: yellow = override or locked, red = test value.
- **Fader overrides:** a moved fader wins until MIDI arrives on that channel; a lock keeps it
  against MIDI; *Reset faders* / *Reset faders + locks*. The fader area glows yellow while
  overrides are active.
- **Art-Net Monitor** (new tab): every Art-Net sender on the network per universe, two senders
  on one universe flagged in red, plus this bridge's own output (also unicast / USB). All 512
  channels with *Memory* (channels that were ever on). Shown as a vintage oscilloscope by
  default – INTENSITY, FOCUS, SCALE ILLUM, POWER, SOURCE and CHANNEL knobs; plain grid in
  *Settings*. DISPLAY buttons: values as DEC, % or HEX, or TRACE – all 512 channels drawn as
  one beam curve with afterglow and a cursor on the selected channel. In TRACE, CH / DIV zooms
  (512 down to 16 channels across the screen) and POSITION picks the block.
- **Update check** on startup (*Settings → About*, can be switched off), optionally including betas.
- **REAPER:** the CLAP version switches “Prevent anticipative FX” on for its track by itself.

### Changed
- Patch: a device line opens (▸) to show every channel with its MIDI note per device; the DMX
  column shows the start address in yellow. Consistent wording: Uni., Add., Amount, CH n.
- Live tab takes the colour of the fader area (red = test, yellow = overrides).
- Patch: *Save* / *Discard* sit in the Patches row; greyed-out buttons say why on hover.
- Patch: devices are added from the *Devices* heading – *+ Custom device …* (searchable) or
  *+ From the Fixture Library …* (the library in a window); the address plan opens in its own
  window; groups moved to the bottom. The Custom Fixtures picker can be searched.
- **Own file formats:** patches are `.dmxpatch`, own fixtures `.fixture` (old `.txt` files are
  renamed once on start). QLC+ projects are only ever imported into a new patch, never written.
- **Templates:** the shipped generic fixtures are built-in templates now – *From template …*
  makes an own copy; unchanged copies from older versions are removed (patches keep working).
- **Own fixtures:** can always be deleted, sorted into folders (e.g. per band), exported as a
  QLC+ `.qxf`; *Expand all ranges* sits in the Channels heading.
- **Patch:** each device of a line can get its own name (e.g. Stage Left) and its own start address.
- The header folds away (▲ top right) to one line with the tabs and the packets/s indicator.
- Art-Net Monitor: *Run in background* keeps listening and remembering (MEMORY) while the
  monitor is not shown; off by default, then it costs nothing.
- Help mode (**?** top right): hovering sections and controls explains them; the grey hint lines
  only show while it is on.
- Art-Net Monitor: explanations behind a *?* in the heading; the row shown in the scope is
  always marked; this bridge's rows show their send rate.

### Fixed
- QLC+ project (.qxw) import said “no <Engine>” for real QLC+ files.
- REAPER crashed when the plugin was removed after the monitor had been open.
- Move-down button in the device list; rounded corners on selected tabs; glyphs the font lacks.

### Removed
- “Shared channels” per patch line (use groups instead). `gemeinsam=` / `shared=` in old patch
  files is still read and ignored.

## 1.1.0
- Named patches with a file manager; generic templates installed automatically.
- Library fixtures usable straight from the library (*Add to patch*, *Copy to custom fixtures*).
- Delete custom fixtures; *Add device* lets you choose the fixture; minimum window size.

## 1.0.0
- First stable release: MIDI notes → DMX over Art-Net, fixture library from QLC+, live view.
