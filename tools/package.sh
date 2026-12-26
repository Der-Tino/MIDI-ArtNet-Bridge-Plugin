#!/usr/bin/env bash
# Pack target/bundled into a ZIP: the plugins at the top, a short read-me, all licence texts in
# licenses/. Usage: tools/package.sh <zip name> <rust target>...
set -euo pipefail
ZIP="$1"; shift
B=target/bundled
L="$B/licenses"
mkdir -p "$L"
cp LICENSE "$L/LICENSE-MIDI2DMX.txt"
cp library/QLCPLUS-LICENSE.txt "$L/"
cp assets/fonts/SpaceGrotesk-OFL.txt assets/fonts/ShareTechMono-OFL.txt assets/fonts/FiraSans-OFL.txt "$L/"
printf 'The embedded fixture library comes from QLC+ (https://www.qlcplus.org, Massimo Callegari and contributors),\nlicence: Apache License 2.0 (see QLCPLUS-LICENSE.txt). The fixture files are unchanged, only packed into one file.\n\nDie eingebettete Fixture-Bibliothek stammt aus QLC+ (https://www.qlcplus.org, Massimo Callegari und Mitwirkende),\nLizenz: Apache License 2.0 (siehe QLCPLUS-LICENSE.txt). Die Fixture-Dateien sind unverändert, nur in eine Datei gepackt.\n' > "$L/NOTICE-QLCPLUS.txt"
# licences of all Rust crates in the build (MIT/Apache/BSD want their text next to the binary)
PY=python3; command -v python3 >/dev/null || PY=python
$PY tools/third_party_licenses.py "$L/THIRD-PARTY-LICENSES.txt" "$@"
cat > "$B/README.txt" <<'TXT'
MIDI2DMX by Der-Tino – https://github.com/Der-Tino/MIDI_2_DMX

Install: copy MIDI2DMX.clap and/or MIDI2DMX.vst3 into your plugin folder
  Windows: C:\Program Files\Common Files\CLAP  and  ...\Common Files\VST3
  macOS:   /Library/Audio/Plug-Ins/CLAP  and  /Library/Audio/Plug-Ins/VST3
  Linux:   ~/.clap  and  ~/.vst3
Coming from "DMX Bridge"? Delete the old "DMX Bridge.clap" / "DMX Bridge.vst3" first.

Installieren: MIDI2DMX.clap und/oder MIDI2DMX.vst3 in den Plugin-Ordner kopieren (Pfade oben).
Vorher die alten "DMX Bridge.clap" / "DMX Bridge.vst3" löschen, falls vorhanden.

Licences / Lizenzen: see the folder licenses/.
TXT
cd "$B"
if [ "${RUNNER_OS:-}" = "Windows" ]; then
  7z a -tzip "../../$ZIP" ./*
else
  zip -r -y "../../$ZIP" ./*
fi
