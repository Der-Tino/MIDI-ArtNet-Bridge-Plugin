# TODO / Roadmap

## Done

- [x] **Resize grip (FabFilter style)** in the bottom-right corner: drag to resize, the zoom
      level stays; double-click or *Settings → Display → Default size* to reset. The window
      size is stored in `ui.txt` (in layout points, so it keeps its shape at every zoom level).
- [x] **Host-driven resize**: drag the edge of Reaper's FX window – the plugin follows, so it
      never has to extend past the bottom of the screen. Implemented in the vendored copy of
      NIH-plug (CLAP: `gui.can_resize/get_resize_hints/adjust_size/set_size`,
      VST3: `canResize/onSize/checkSizeConstraint`), see `vendor/nih_plug/VENDORED.md`.
- [x] **Language from the system locale** on first start (German systems → German,
      everything else → English); switchable at any time.

## Next

- [x] **Live table polish (seen in rc.4):**
  - header columns sit ~8 px right of the row columns (the space for ▸ in the header is wider
    than the real icon); the ▸ sits higher than the row text
  - singular/plural: “1 channels” → “1 channel”; a single address “53–53” → “53”; one note
    “notes 52–52” → “note 52” (Live and Patch)
  - old group line in a patch: say that saving the patch removes it (“… – saving the patch removes
    the line”)
  - “Info below tiles: nothing” → capital (“Nothing”), same wording as in Settings
- [x] **Patch table: drop the Fixture column** (redundant next to Name + Maker). Changing the
  fixture of a line moves into the ▸ expansion (combo there); Name, Maker, Channel mode … stay.
- [x] **Patch (and Live) columns narrower, shorter labels:**
  - “Channel mode” → “Ch. mode”; cell “12 channels” → “12 ch”
  - “Universe” → “Uni.”
  - all columns clearly narrower – lots of width for little information
  - Qty.: the number field only as wide as the heading “Qty.”
  - Start address: a bit narrower (keep the name)
  - MIDI cell stays “MIDI 1 · notes 0–11” (clear enough – revised)
  - heading “Order” above the ⏶⏷ arrows on the right
- [x] **Tables: clearer edges, less grey mush (Patch and Live):**
  - header row more clearly set off; not black – a calmer tinted dark (e.g. blue-grey)
  - an expanded device (e.g. the faders of Warp M in Live, the ▸ part in Patch) needs a visible
    frame/background, so you see where it starts and ends
  - focused text field in a table cell: its highlight is cut off at the cell edge (clip rect too
    tight – expand it horizontally too)
- [x] **QLC+ library check (rc.4, 1781 fixtures, `tools/check_library.py`):** structurally clean – no
  broken XML, no overlapping/gapped/out-of-range ranges, no modes with unknown channels. Found:
  - real copy-paste errors: ADB Warp M (ch. “…(Channel 3)” has range “…(Channel 1)”, channel names
    “Shutter D In/Out 3” and “…(Channe 2)”); Sagitter Prince “Reserved 3”
  - the same channel name twice with *different* content (a mode can't tell them apart; first one
    is used, as in QLC+): Shehds Big Bee Eyes 19x40W (Effect-R/G/B/W), Stairville Crown FX PAR77
    (Program mode), Stairville LED Par56 MKII RGBA and RGBW (Mode)
  - ~85 single ranges named a bit differently from their channel (e.g. Eurolite PIX-12 “Red Pixel
    1+2” → “Red 1”) – harmless, and hidden by the “active range only where ranges exist” rule
  - idea: report the real errors upstream to QLC+ (issue/PR), so they get fixed at the source
- [x] **Custom notes matrix:** split the heading into “MIDI channel” and “MIDI note” (two columns,
  there is room); the cells keep “MIDI 1” + note.
- [x] **Live “Active range” only where ranges exist:** a channel with a single 0–255 capability (most
  QLC+ channels) has no ranges – show “–” instead of repeating its name. Seen with ADB Warp M:
  its QLC+ definition has copy-paste names (channel 41 “…(Channel 3)” has the capability
  “…(Channel 1)”, channel 31 “Shutter D In/Out 3” → “Shutter D In/Out”) – library data, not our
  bug; with the rule above those disappear from the range column.

- [x] **Art-Net Monitor: gap between Input and Output (seen in rc.6):** the two columns take half
  the width each, so on a wide window there is a big empty space between the input table and the
  output table. Make the columns only as wide as their tables (input left, output right after it
  with a normal gap), or let the input table stretch its *Sender* column to fill.
- [x] **Group manager + group dropdown in the patch line (asked after rc.6):**
  - *Groups …* button in the patch toolbar opens a small manager: list of groups with name
    (rename), stage place, order (⏶⏷), device count, delete (devices go to “no group”),
    *+ New group*. Groups can exist empty (kept in the patch file, e.g. `@group Stage Front | stage=front`).
  - In every patch line a **Group** dropdown (own column, after Name): “–” + all groups +
    “New group …”. Replaces typing the name in the ▸ part.
  - Stage place then lives in the manager (heading in the table keeps a short label).
- [x] **Patch ▸ part: drop the Fixture dropdown (rc.6):** not needed – the fixture is chosen when
  adding a device, *Edit* opens it. Show a fixture picker only when the fixture is **missing**
  (red line “Fixture missing – choose another …”). Also: the first line of the ▸ frame is cut off
  at the top edge (frame top margin too small).
- [x] **Tinotronix as an option, not the default** (next release): the Art-Net Monitor opens with
  the plain view; the phosphor scope (Tinotronix) is switched on in *Settings* (e.g. “Phosphor
  display (Tinotronix)”), off by default.

- [x] **Check for updates** (*Settings → About*): ask the GitHub API
      (`/repos/Der-Tino/MIDI-ArtNet-Bridge-Plugin/releases`) at most once a day in a
      background thread, compare with `CARGO_PKG_VERSION` (semver incl. `-beta.N`), show
      “Version x.y.z available” with a link to the release page – never download or
      install anything by itself. Option to switch the check off (no network calls).
- [x] **Beta channel** (*Settings → About*: “Also offer beta versions”): off = only normal
      releases count, on = pre-releases too. Stored in `ui.txt` (`updates = off|stable|beta`). Done in 1.2.0-beta.2.
- [ ] **Windows installer** (Inno Setup, built in CI next to the ZIP): choose CLAP and/or
      VST3, installs to `%COMMONPROGRAMFILES%\CLAP` / `\VST3` (admin) or the user folder,
      adds an uninstaller, leaves the config folder (`Documents\DMX-Bridge`) alone. The ZIP
      stays. Unsigned at first → SmartScreen warning; code signing costs money per year.
      **Upgrades must carry old installs over cleanly:**
      - remove plugin files from older versions / older names (e.g. a previous
        `DMX Bridge.clap` / `.vst3` in the other folder, or in the user folder when the new one
        goes system-wide) so Reaper does not list two copies;
      - migrate the config folder once, with a backup (`DMX-Bridge/backup-<version>/`) first:
        `oberflaeche.txt` → `ui.txt`, German keys → English keys, drop leftovers that no longer
        do anything (`address_view`, `gemeinsam=` / `shared=` in patch files), refresh the
        generic templates; a `version.txt` in the config folder says what was migrated;
      - the same migration also runs inside the plugin on first start (for ZIP users), the
        installer only triggers it early – one code path, no surprises.
- [ ] **macOS installer** (`.pkg`) together with the next full release – without an Apple
      developer account ($99/year, notarization) Gatekeeper still warns.

## Art-Net Monitor scope (1.2.0)

- [x] Instrument front after the Tektronix 475: own TINOTRONIX emblem, alu frame, bezel,
      INTENSITY / FOCUS (sweet spot) / SCALE ILLUM (bulb-lit graticule, warm edge glow), POWER
      pull switch with pilot lamp, SOURCE section with LINK lamp, CHANNEL knob with CH / VALUE
      windows, mouse wheel on all knobs, grey knurled knobs with red pointers.
- [x] Phosphor look: afterglow, bloom, focus blur, edge defocus, weathered glass; MEMORY as
      glowing capsule dashes; Share Tech Mono as the screen font.
- [x] DISPLAY buttons DEC / % / HEX / TRACE; TRACE draws all channels as one beam curve,
      CH / DIV dial (clear skirt) zooms 512 → 16 channels, POSITION picks the block.
- [ ] Red trim in the CH / DIV knob has no job yet (idea: afterglow length).
- [x] POSITION knob: tan cap bigger and its inner (smooth) circle bigger too – too many ribs
      as it is now
- [x] Emblem: sine thinner and tighter (more periods), reaching even closer to the rim; the
      tube's top (bulb) a bit thicker and less round
- [x] CH / DIV: the red trim turns along with the knob (standing still looks odd while it has
      no job of its own)

## Custom fixtures, patch files, help – next round (from testing beta.29)

Custom Fixtures
- [x] "Discard" → "Discard changes"; every custom fixture can be deleted
- [x] Shipped generic fixtures become **templates**: not installed into fixtures/ any more,
      "Create fixture from template …" picks one and makes an own copy. Migration: unchanged
      generic files are removed and resolve as built-in types (patches keep working); changed
      ones stay as the user's own
- [x] "Expand all ranges" moves from the top bar into the Channels section
- [x] Folders for own fixtures (e.g. per band): sub-folders of fixtures/, grouped in every picker,
      "move to folder"
- [ ] Smoother layout of the fixture editor

Patch
- [x] Per-instance labels for devices with amount > 1 (e.g. Stage Left / Stage Right), each with
      its own address, kept in the patch
- [x] Patches section less cluttered; import (QLC+) visually separated below a rule
- [x] Own, unambiguous file format for patches (.dmxpatch / .fixture, done); a QLC+
      project is only ever imported into a new own patch, never written back

Help
- [ ] Help: hover tooltips like FabFilter's help hints (chosen) – coverage of all controls still growing

## Ideas / to discuss

- [ ] Easier fades in the timeline (originally: “pitch-shift-like” fades). Today: CC lanes
      and poly aftertouch. Possible: a fade/release time per channel in the fixture file.
- [ ] RDM – out of scope for now
