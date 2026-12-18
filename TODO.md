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
- [ ] POSITION knob: tan cap bigger and its inner (smooth) circle bigger too – too many ribs
      as it is now
- [ ] Emblem: sine thinner and tighter (more periods), reaching even closer to the rim; the
      tube's top (bulb) a bit thicker and less round
- [ ] CH / DIV: the red trim turns along with the knob (standing still looks odd while it has
      no job of its own)

## Ideas / to discuss

- [ ] Easier fades in the timeline (originally: “pitch-shift-like” fades). Today: CC lanes
      and poly aftertouch. Possible: a fade/release time per channel in the fixture file.
- [ ] RDM – out of scope for now
