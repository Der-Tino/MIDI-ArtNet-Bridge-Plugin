MIDI notes in your DAW → DMX over Art-Net or USB, as a CLAP/VST3 plugin.
*(Deutsch: siehe README.de.md im Repository.)*

> ⚠️ As with any live tool: run your show once before the gig.

CHANGES_HERE

### Downloads
| System | File |
|---|---|
| Windows | `DMX-Bridge-windows.zip` |
| Linux | `DMX-Bridge-linux.zip` |
| macOS (Intel + Apple Silicon) | `DMX-Bridge-macos-universal.zip` – full releases only |

### Installation
- **Windows:** `DMX Bridge.clap` → `%COMMONPROGRAMFILES%\CLAP\` (or `DMX Bridge.vst3` → `%COMMONPROGRAMFILES%\VST3\`)
- **macOS:** `~/Library/Audio/Plug-Ins/CLAP/`, then once in Terminal:
  `xattr -dr com.apple.quarantine ~/Library/Audio/Plug-Ins/CLAP/"DMX Bridge.clap"`
- **Linux:** `~/.clap/` or `~/.vst3/`
- REAPER: the CLAP version sets “Prevent anticipative FX” for its track by itself; for VST3 switch
  it off by hand.

Full documentation: [README](REPO_URL#readme) · [Changelog](REPO_URL/blob/main/CHANGELOG.md) · License: GPL-3.0-or-later
