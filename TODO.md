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

## Art-Net Monitor (Tinotronics scope) – finishing touches (done in 1.2.0-beta.15)

- [x] **Logo:** own vintage emblem in the spirit of 1950s instrument logos – circle, a little
      CRT tube, slanted block letters “TINOTRONIX” with a 3D shadow (our own drawing, not a
      copy of any real logo). Top left, together with the model line **“DMX512”** and below it
      **“ART-NET MONITOR”** – plain words, no “·” separators. The nameplate on the right goes.
- [x] **SOURCE section:** the black window sits directly above the SOURCE knob and only shows the
      universe (“U0”), no “BRIDGE OUT”. The LINK lamp moves into this section (left of the knob).
      A black line separates SOURCE from the CHANNEL / CH / VALUE section, like the printed
      section borders on the 475 front.
- [x] **Sources:** the sender list above (“Art-Net on the network”, incl. this bridge) is where
      you pick the sender; the SOURCE knob only steps through that sender's universes.
- [x] **SCALE ILLUM glow:** besides lighting the graticule, a warm yellow-orange glow creeping in
      from the edge of the screen (edge-lit faceplate, as on the real 475) – drawn *under* the
      phosphor.
- [x] **Mouse wheel on the knobs** (all six), one detent per notch; must not scroll the page.
- [x] **FOCUS sweet spot really sharp:** in the middle no ghosting, no sideways smear and only
      a hint of edge defocus; the softness only comes when turning away from it.

## Scope – next
- [x] Memory dashes look cut off at the ends: the glow strokes have square caps – draw the
      dash and its glow with rounded ends (capsules) so they fade out softly.

## Scope – done in 1.2.0-beta.22
- [x] Emblem: bigger tube and bulb, neck as wide as the socket and flowing into it, round
      socket top, thinner smoother sine edge to edge, TINOTRONIX diagonal with a slight swing
- [x] Share Tech Mono as the only screen font (Hershey / Lekton / B612 / Comic Mono removed)
- [x] SCALE ILLUM lit like a bulb: brighter in the middle, softer towards the edges
- [x] DISPLAY buttons: DEC / % / HEX / TRACE

## Scope – beta.23
- [x] TRACE: halo per flat run, jumps stay faint (no more bright bars)
- [x] CH / DIV dial (clear skirt, grey knob, red trim) zooms the trace; POSITION knob + window picks the block
- [x] MEMORY / CLEAR moved to the top bar; knobs grey with red pointer
- [ ] Red trim in the CH / DIV knob has no job yet

## Ideas / to discuss

- [ ] Easier fades in the timeline (originally: “pitch-shift-like” fades). Today: CC lanes
      and poly aftertouch. Possible: a fade/release time per channel in the fixture file.
- [ ] RDM – out of scope for now
