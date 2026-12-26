<img width="1200" alt="Tino MIDI2DMX" src="docs/banner.png" />

> **MIDI₂DMX von Der-Tino** ist der neue Name von *MIDI ArtNet Bridge / DMX Bridge* (ab 1.3). Alte REAPER-Projekte laden es weiter; die alten `DMX Bridge.clap/.vst3` einmal löschen. Dein Konfig-Ordner zieht von selbst nach `Dokumente/Der-Tino/MIDI2DMX` um.


# Tino MIDI₂DMX – MIDI → DMX als CLAP/VST3

*[English version](README.md)*

[![GitHub Sponsors](https://img.shields.io/badge/Sponsor-GitHub-ea4aaa?logo=githubsponsors&logoColor=white)](https://github.com/sponsors/Der-Tino) [![Ko-fi](https://img.shields.io/badge/Support-Ko--fi-FF5E5B?logo=ko-fi&logoColor=white)](https://ko-fi.com/dertino)

Licht als MIDI-Noten in der DAW (gebaut und getestet für **Reaper**) – das Plugin schickt
die Werte direkt als **Art-Net** raus. Kein QLC+, kein virtuelles MIDI-Kabel, kein Hintergrund-Skript.

- Note = DMX-Kanal, Velocity = Wert, CC-Lanes für Fades
- Eingebaute Fixture-Bibliothek (~1800 Geräte) plus eigene Fixtures
- Patch-Editor, Live-Bühnenvorschau mit Farben und Strobe
- Ausgabe per **Art-Net, sACN (E1.31), OSC oder OLA** oder **USB-DMX-Adapter** (Enttec DMX USB Pro
  und kompatible, Open DMX / FTDI, uDMX, Eurolite PRO, DMX4ALL)
- **Import aus QLC+**: Geräte, Ausgänge je Universum und eigene Fixtures
- Oberfläche auf Deutsch und Englisch (richtet sich nach der Systemsprache)

## Installation

**1. Herunterladen:** Auf der
[**Releases-Seite**](https://github.com/Der-Tino/MIDI_2_DMX/releases/latest)
unter *Assets* die ZIP für dein System laden: `MIDI2DMX-windows.zip`,
`MIDI2DMX-macos-universal.zip` oder `MIDI2DMX-linux.zip`. Nicht den grünen
*Code*-Knopf nehmen – das ist der Quellcode.

**2. Entpacken.** Darin liegen `MIDI2DMX.clap` und `MIDI2DMX.vst3`. Du brauchst nur
eins davon – für Reaper **am besten CLAP**.

**3. In den Plugin-Ordner kopieren.** Den kurzen Pfad in die Adresszeile des Explorers
bzw. in Finder → *Gehe zu Ordner* einfügen; gibt es den Ordner noch nicht, einfach anlegen.

**Windows** (in die Adresszeile des Explorers einfügen)

| Format | Einfügen | Voller Pfad |
|---|---|---|
| CLAP | `%COMMONPROGRAMFILES%\CLAP` | `C:\Program Files\Common Files\CLAP` |
| VST3 | `%COMMONPROGRAMFILES%\VST3` | `C:\Program Files\Common Files\VST3` |
| CLAP ohne Admin-Rechte | `%LOCALAPPDATA%\Programs\Common\CLAP` | `C:\Users\<du>\AppData\Local\Programs\Common\CLAP` |

`MIDI2DMX.vst3` ist unter Windows ein Ordner – den ganzen Ordner kopieren.

**macOS** (Finder → *Gehe zu* → *Gehe zum Ordner …* oder ⇧⌘G)

| Format | Einfügen | Voller Pfad |
|---|---|---|
| CLAP | `~/Library/Audio/Plug-Ins/CLAP` | `/Users/<du>/Library/Audio/Plug-Ins/CLAP` |
| VST3 | `~/Library/Audio/Plug-Ins/VST3` | `/Users/<du>/Library/Audio/Plug-Ins/VST3` |

Das Plugin ist nicht signiert. Darum einmalig im Terminal die Quarantäne entfernen:

```bash
xattr -dr com.apple.quarantine ~/Library/Audio/Plug-Ins/CLAP/"MIDI2DMX.clap"
```

**Linux**

| Format | Kurz | Voller Pfad |
|---|---|---|
| CLAP | `~/.clap` | `/home/<du>/.clap` |
| VST3 | `~/.vst3` | `/home/<du>/.vst3` |

**4. In Reaper:** *Options → Preferences → Plug-ins → CLAP* (bzw. *VST*) → **Re-scan**.
Dann **MIDI2DMX (Der-Tino)** auf die Licht-MIDI-Spur legen.

**5. Deine Einstellungen und Fixtures** liegen im Konfig-Ordner, den das Plugin beim ersten Start anlegt:

| System | Einfügen | Voller Pfad |
|---|---|---|
| Windows | `%USERPROFILE%\Documents\Der-Tino\MIDI2DMX` | `C:\Users\<du>\Documents\Der-Tino\MIDI2DMX` |
| macOS | `~/Documents/Der-Tino/MIDI2DMX` | `/Users/<du>/Documents/Der-Tino/MIDI2DMX` |
| Linux | `~/Documents/Der-Tino/MIDI2DMX` | `/home/<du>/Documents/Der-Tino/MIDI2DMX` |

Unter Windows ist es immer dieser Ordner im Benutzerprofil, auch wenn deine Dokumente
mit OneDrive synchronisiert werden. Unter *Einstellungen* kannst du einen anderen Ordner wählen.

**Update:** Neues Release laden und die alte Plugin-Datei überschreiben. Der Konfig-Ordner bleibt, wie er ist.
Das Plugin sagt Bescheid, wenn es eine neue Version gibt – es fragt einmal am Tag bei GitHub nach
und zeigt nur einen Link, heruntergeladen wird nichts. Unter *Einstellungen → Über* kannst du auch
Beta-Versionen einschließen oder die Prüfung abschalten.

## Schnellstart in Reaper

Reaper funktioniert ohne Umbauten:

1. Plugin auf die Spur mit den Licht-MIDI-Noten legen (**eine Instanz pro Projekt**) und
   unter *Einstellungen* die IP deines Nodes eintragen (oder nach Nodes suchen lassen).
2. Das war's mit der **CLAP**-Version: Sie schaltet für ihre eigene Spur **Prevent
   anticipative FX** ein (*Einstellungen → REAPER*, standardmäßig an). Reaper rechnet Spuren
   sonst rund 200 ms im Voraus – für Audio egal, aber das Plugin schickt Art-Net in dem
   Moment raus, in dem es gerechnet wird, das Licht käme also zu früh. Mit der **VST3**-Version
   von Hand: Rechtsklick auf die Spur → *Track performance options* → **Prevent anticipative FX**.

Neu eingerichtet? Der Tab *Live* zeigt einen **Schnellstart** mit den drei Schritten (Ausgang,
Geräte, MIDI-Zuordnung) und Knöpfen, die dorthin führen – bis alles eingerichtet ist.

Tipps:

- Tippen in Eingabefelder geht nicht? Im FX-Fenster **„Send all keyboard input to plugin“** einschalten.
- *Einstellungen → Reaper-Notennamen exportieren*, dann im MIDI-Editor
  *File → Note names → Load note names from file* – statt „C#-1“ steht dann „Washer: Rot“ da.

## Ausgänge und USB-DMX-Adapter

*Einstellungen → Ausgänge je Universum*: Pro Universum **Art-Net** (Standard-IP oder eigene IP),
**sACN / E1.31** (Multicast oder Unicast an eine IP – sACN zählt Universen ab 1, Universum 0 hier
ist sACN-Universum 1), **OSC** (`/<Universum>/dmx/<Kanal>` mit 0–1, wie QLC+), **OLA** (OLA-Dienst
auf diesem Rechner), **Enttec DMX USB Pro** (und kompatible wie DMXking ultraDMX oder Eurolite
USB-DMX512 PRO MK2), **Open DMX / FTDI-Adapter**, **uDMX**, **Eurolite USB-DMX512 PRO** (der alte
ohne MK2) oder **DMX4ALL USB-DMX** (Stage-Profi …) wählen. Bei sACN lässt sich die **Priorität**
einstellen (ein Hauspult mit höherer übernimmt), bei Open DMX die **Bildrate** (billige Klone
flackern manchmal – dann senken). Der Port kann auf *automatisch* bleiben. Ein Universum wird nur gesendet, wenn
ihm ein MIDI-Kanal zugeordnet ist. Oben im Fenster stehen alle Ausgänge mit ihren Universen, dem
Adapter, dem Port und ob er antwortet (grün), offen aber nicht bestätigt ist (gelb – ein Open DMX
kann nie antworten) oder nicht verbunden (rot).

- Enttec Pro, Open DMX und andere FTDI-Adapter brauchen den
  [FTDI-VCP-Treiber](https://ftdichip.com/drivers/vcp-drivers/) (bei macOS und Linux eingebaut).
- uDMX braucht unter Windows den WinUSB-Treiber, einmalig mit [Zadig](https://zadig.akeo.ie/) installieren.
- Linux: Benutzer in die Gruppe `dialout` aufnehmen (serielle Ports) bzw. eine udev-Regel (uDMX).

## Import aus QLC+

*Patch → ⋯ Patch-Datei → Aus QLC+ importieren …*: ein QLC+-Projekt (`.qxw`) auswählen – das Plugin
listet die, die es in Dokumente, Desktop und Downloads findet – oder den Pfad einfügen. Die `.qxw`
wird nur gelesen, nie geschrieben. Der Import legt einen **neuen eigenen Patch** mit allen Geräten an, übernimmt die **Ausgänge je Universum** (Art-Net-IP,
DMX USB, uDMX), ordnet Universen ohne MIDI-Kanal freie Kanäle zu und kopiert **deine eigenen
QLC+-Fixtures** nach *Meine Fixtures*. Szenen und Chaser gibt es hier nicht – die Show liegt als MIDI in der DAW.

## Gruppen und Adress-Plan

- **Kanäle** (*Patch*, ▸ vor einer Gerätezeile): alle Kanäle der Zeile mit der MIDI-Note, die sie bei
  jedem Gerät steuert. Mit *Eigene Belegung* gibst du einzelnen Kanälen einen beliebigen MIDI-Kanal und
  eine beliebige Note (gelb); diese Note steuert dann nur noch diesen Kanal. In der Datei:
  `noten=1.2=1:40` (Gerät 1, Kanal 2 → MIDI-Kanal 1, Note 40).
- **Geräte einer Zeile** (▸ bei Anzahl über 1): jedes Gerät kann einen eigenen Namen bekommen
  (z. B. *Stage Left* / *Stage Right*) und eine eigene Startadresse.
- **Gruppen** (Spalte *Gruppe* im Patch, *Gruppen …* für den Gruppen-Manager): Zeilen in Gruppen
  sortieren, z. B. *Stage Left*, *Stage Right*, *Blinder* oder *Ambience*. Patch, Live und
  Bühnenansicht sind danach geordnet. Der Gruppen-Manager legt Gruppen an, benennt sie um, sortiert
  und löscht sie und wählt ihren Bühnenplatz. In der Datei: `gruppe=Stage Left`.
- **Bühnenansicht** (*Live → Bühne → Ansicht: Bühne*): jede Gruppe steht an ihrem Platz – den
  *Bühnenplatz* (vorne / Mitte / hinten × links / Mitte / rechts) wählst du im Gruppen-Manager
  (*Patch → Gruppen …*). In der Datei: `bühne=front-left`. *Ansicht: Liste* zeigt alle Geräte nebeneinander.
- **Erster Start:** ein Beispiel-Patch (2 RGB-PARs in *Stage Front*, ein RGBW-Wash in *Stage Rear*)
  zeigt alles auf einmal; ersetz ihn durch deine Geräte. Die *Einstellungen* beginnen mit einer
  Hilfe-Box: eine Note = ein DMX-Kanal, 128 Noten = ein Block, 4 Blöcke (4 MIDI-Kanäle) = ein
  Universum, 16 MIDI-Kanäle = höchstens 4 volle Universen pro Plugin.
- **Ungespeicherte Änderungen** am Patch landen in `drafts/` und sind nach dem Schließen von Plugin
  oder REAPER wieder da; *Strg+S* speichert.
- **Adress-Plan** (*Patch → Geräte → Adress-Plan …*, öffnet ein eigenes Fenster): eine Zeile pro Lampe mit Startadresse (fürs Display) und
  DIP-Schaltern nebeneinander, Ausgang und MIDI-Noten; als Text kopieren, *Als PDF speichern* (nach
  `export/`, zum Weiterschicken) oder auf A4 *Drucken*.

## Lampentest und Art-Net-Monitor

- **Fader** (*Live*): Ein bewegter Fader ist ein Override (der Fader-Bereich leuchtet gelb) und gilt,
  bis MIDI auf dem Kanal kommt; mit dem Schloss daneben bleibt er auch gegen MIDI stehen.
  *Fader zurücksetzen* / *Fader + Sperren zurücksetzen* geben die Kontrolle an MIDI zurück.
- **Lampentest** (*Live → Fader → Test*, der Bereich leuchtet rot): den *Test*-Taster eines Geräts
  oder *Alle testen* halten – an, solange gedrückt; mit *Test halten* rasten sie ein (Klick an, Klick aus),
  damit du zur Lampe laufen und prüfen kannst. Aufgeklappt legt pro Kanal ein *Test*-Häkchen fest, was auf
  255 geht (Standard: Dimmer und Farben – kein Strobe, kein Nebel; gespeichert in `test.txt`); alles
  andere geht auf den Ruhewert. Der Test überschreibt MIDI, Master und Blackout.
- **Testwerte:** Im Testmodus setzen ein Fader, *0* oder *Max* einen reinen Testwert (der Fader wird
  rot) – z. B. um einen Dimmer festzunageln, während du Farben prüfst. Testmodus aus = Testwerte weg;
  deine normalen Overrides darunter sind wieder wie vorher. Fader zeigen ihren Zustand: gelb =
  Override oder gesperrt, rot = Testwert.
- **Art-Net-Monitor** (Tab): alle Art-Net-Sender, die dieser Rechner sieht, je Universum mit Paketen
  pro Sekunde und allen 512 Kanälen. Zwei Sender auf einem Universum werden rot markiert.
  *Memory* markiert jeden Kanal, der schon einmal über 0 war – praktisch, wenn
  eine MIDI-Note auf dem falschen Kanal landet. *Einstellungen → Art-Net-Monitor → Phosphor* zeigt
  ihn wie ein Oszilloskop: Röhre mit Nachglühen und Überstrahlen in einer Messgeräte-Front – *INTENSITY*
  (schwache Spur bis überstrahlt), *FOCUS* (scharf in der Mitte), *SCALE ILLUM* (Rasterbeleuchtung),
  Tasten *MEMORY* / *CLEAR* und ein *CHANNEL*-Drehknopf, der rastend durch die Kanäle geht und Kanal
  und Wert im Fenster zeigt (Regler ziehen, Doppelklick = Standard; Hover oder Klick aufs Feld geht auch).
  *DISPLAY* zeigt die Werte als DEC, % oder HEX – oder **TRACE**: alle Kanäle als eine Strahl-Kurve,
  mit *CH / DIV* als Zoom (512 bis 16 Kanäle) und *POSITION* für den Block.
- **Im Hintergrund laufen** (Monitor): hört weiter zu und merkt sich (*Memory*), auch wenn der Monitor
  zu ist – zum Programmieren. Standardmäßig aus: dann kostet der Monitor auf dem Show-Laptop nichts.
  Unter Windows kann ein anderes Art-Net-Programm auf demselben PC Unicast-Pakete verpassen,
  solange der Monitor zuhört.

## Für die Bühne gebaut

- **Speichern während der Show lässt das Licht stehen:** Beim Neuladen (Patch, Fixture oder
  Einstellungen gespeichert) behält jeder Kanal, dessen Zuordnung gleich bleibt, Wert, Override und Sperre.
- **Konfig-Ordner kurz weg** (USB-Stick, Netz- oder Cloud-Ordner synchronisiert gerade): die letzte Show
  läuft weiter, oben steht es rot, Änderungen kommen an, sobald die Dateien wieder da sind.
- **Ausgabe heilt sich selbst:** Sollte das Senden je abstürzen, startet es sofort neu, und oben steht es.
- MIDI läuft im Audio-Thread ohne Sperren; dort kann nichts die DAW blockieren oder ausbremsen.

## Das Prinzip

```
MIDI-Kanal  →  Universum + Block   (wie die Input-Blocks am X32)
Note 0–127  →  Slot im Block       (Note 0 = erster Kanal des Blocks)
Velocity    →  DMX-Wert            (1–127 → 2–255, 127 = voll)
Note-Off    →  Ruhewert            (aus der Fixture-Datei, Standard 0)
CC 0–119    →  gleicher Slot wie die Note, Wert bleibt stehen → für Fades
```

Standard-Zuordnung (unter *Einstellungen* änderbar):

| MIDI-Kanal | Universum | Block | DMX      |
|-----------:|----------:|------:|----------|
| 1–4        | 0         | 1–4   | 1–512    |
| 5–8        | 1         | 1–4   | 1–512    |
| 9–16       | aus       |       |          |

**Fades:** Im MIDI-Editor eine CC-Lane mit derselben Nummer wie die Note öffnen und eine
Kurve zeichnen (Slots 0–119 jedes Blocks). Poly-Aftertouch ändert eine gehaltene Note.
Es gilt immer das letzte Event.

## Die Tabs

| Tab | Was |
|---|---|
| **Live** | Lampentest, Bühnenansicht mit Live-Farben und Strobe, Fader pro Kanal, Strobe-Rechner (Hz/BPM) |
| **Patch** | mehrere benannte Patches; *+ Gerät hinzufügen* (Meine Fixtures oder Bibliothek – ein Fenster mit Suche); jede Zeile zeigt ihre MIDI-Noten; *Bearbeiten* öffnet ihre Fixture; Adress-Überschneidungen rot; Namen, Adressen und eigene Noten pro Gerät |
| **Meine Fixtures** | eigene Fixtures (Kanäle, Typen, Ruhewerte, Wertebereiche): neu, aus Vorlage, in Ordnern (z. B. pro Band), löschen, als QLC+-`.qxf` exportieren |
| **Fixture-Bibliothek** | ~1800 Geräte nach Herstellern, durchsuchbar; direkt zum Patch hinzufügen |
| **Art-Net-Monitor** | wer im Netz Art-Net sendet, je Universum, mit allen Kanalwerten |
| **Einstellungen** | Node-IP und Node-Suche, MIDI-Kanal → Universum/Block, Anzeige, Konfig-Ordner |

Größe (50–200 %) und Sprache stellst du oben rechts ein; die Fenstergröße am Griff unten
rechts oder am Rand des Reaper-FX-Fensters. **▲** klappt den Kopfbereich auf eine Zeile ein (Tabs,
aktiver Patch, Pakete/s) – mehr Platz für den Monitor. **?** schaltet den Hilfe-Modus ein: Bereiche
und Bedienelemente erklären sich beim Drüberfahren.

## Unterstützen

Bug gefunden? *Einstellungen → Über → Fehler melden* öffnet ein vorausgefülltes
[Issue-Formular](https://github.com/Der-Tino/MIDI_2_DMX/issues/new/choose).
Wenn dir das Plugin gefällt, kannst du es über
[**GitHub Sponsors**](https://github.com/sponsors/Der-Tino) oder [**Ko-fi**](https://ko-fi.com/dertino)
(ohne GitHub-Konto) unterstützen – auch über den ♥-Knopf im Plugin.

---

# Referenz

## Konfig-Ordner

Alles lässt sich im Plugin oder per Hand in einem Texteditor bearbeiten – **gespeicherte
Änderungen werden nach ca. 1 s automatisch übernommen**. Beim Speichern bleibt die
vorherige Version als `.bak` liegen. Zum Umziehen auf ein anderes Gerät den ganzen Ordner kopieren.

```
Der-Tino/MIDI2DMX/
├── config.txt            Art-Net-IP, Rate, MIDI-Kanal → Universum/Block, Ausgänge
├── patch.dmxpatch        Standard-Patch: Name | Fixture | Universum | Startadresse
├── patches/              weitere benannte Patches (Tour.dmxpatch, Club.dmxpatch, …)
├── fixtures/             eigene Gerätetypen, einer pro Datei (.fixture oder QLC+ .qxf),
│                         gern in Unterordnern (z. B. fixtures/Band XY/)
├── export/               als QLC+-.qxf exportierte Fixtures
├── ui.txt                Größe, Sprache, Hz/BPM, Notenanzeige, Update-Prüfung (alle Projekte)
├── update-check.txt      Ergebnis der letzten Update-Prüfung
└── reaper-notennamen/    Notennamen-Dateien für Reaper (per Knopf erzeugt)
```

### Fixtures – eigenes Textformat

`fixtures/meinpar.fixture` (Dateiname = Name im Patch; ältere Versionen nutzten `.txt`, die werden
einmal umbenannt):

```
name = Mein PAR
# Kanal | Typ | Bezeichnung | Ruhewert
1 | dimmer | Dimmer | 255
2 | rot    | Rot
3 | grün   | Grün
4 | blau   | Blau
5 | weiß   | Weiß
6 | amber  | Amber
7 | uv     | UV
8 | strobe | Strobe
  0-9    | offen       | kein Strobe        ← Wertebereiche für den Kanal darüber
  10-255 | strobe 1-25 | Strobe 1–25 Hz
```

**Kanaltypen:** `dimmer, dimmer_fein, rot, grün, blau, weiß, amber, uv, lime, indigo,
cyan, magenta, gelb, farbrad, farbmakro, cto, strobe, pan, pan_fein, tilt, tilt_fein,
pt_speed, gobo, gobo_rotation, prisma, prisma_rotation, fokus, zoom, iris, frost,
rotation, effekt, speed, nebel, wartung, sonst`

**Wertebereiche** (`von-bis | Funktion | Text`), entsprechen den Capabilities in QLC+:

| Funktion             | Bedeutung                                      |
|----------------------|------------------------------------------------|
| `offen`              | Licht an, kein Strobe                          |
| `zu`                 | Shutter zu, dunkel                             |
| `strobe 1-25`        | Strobe, über den Bereich 1 → 25 Hz (auch `strobe 60-1500 bpm`) |
| `zufall 1-20`        | Zufalls-Strobe                                 |
| `farbe #ff8000`      | Farbe auf Farbrad/Makro (auch `farbe rot`)     |
| `farbe rot grün`     | geteilte Farbe                                 |
| `aus`                | keine Funktion                                 |
| alles andere         | freier Text (Gobo 3, Auto-Programm …)          |

Ein Strobe-Kanal ohne eigene Bereiche bekommt automatisch: 0–9 offen,
10–255 = 1–25 Hz. **Die Schwelle (10) bitte an deiner Lampe prüfen.**

### Fixtures – direkt aus QLC+ (.qxf)

Kopiere deine QLC+-Fixture-Dateien (Windows: `C:\Users\<du>\QLC+\Fixtures\`)
einfach in `fixtures/`. Übernommen werden Kanäle, Modi, Default-Werte und Capabilities
inkl. Strobe-Hz und Farben. Das alte und das neue QLC+-Format werden erkannt.

### Patch

```
Washer   | generic_wall_washer_rgbw | 0 | 1
PAR      | generic_par_rgbwauv      | 0 | 9  | anzahl=12          ← PAR 1 … PAR 12 am Stück
Washer Q | meine_washer    | 0 | 105 | modus=8 Channel   ← Modus einer .qxf
```

Optionale Spalten: `modus=…` (oder einfach der Modusname), `anzahl=n` (oder `x12`),
`abstand=n` (Adressabstand, Standard = Kanalanzahl), `namen=Stage Left, Stage Right` und
`adressen=1, 40` (eigener Name / eigene Startadresse je Gerät der Zeile, `-` = am Stück).

Ein Fixture der Form `lib:<hersteller_modell>` (z. B. `lib:eurolite_led_par_56`) kommt
direkt aus der eingebauten Bibliothek – *Fixture-Bibliothek → Zum Patch hinzufügen*
macht das für dich, Bibliotheks-Fixtures müssen also nicht nach `fixtures/` kopiert
werden. In *Meine Fixtures* kopieren lohnt sich nur, wenn du sie ändern willst.

**Mehrere Patches:** Neben `patch.dmxpatch` kannst du benannte Patches in `patches/` anlegen
(*Patch → ⋯ Patch-Datei*: neu, speichern unter, umbenennen, löschen). Jede Plugin-Instanz merkt
sich ihren aktiven Patch im DAW-Projekt – verschiedene Songs oder Projekte können also
verschiedene Patches nutzen.

Die Generic-Vorlagen (Dimmer, RGB-/RGBW-PARs, Wall Washer, LED-Bar, Blinder, Strobe, Nebelmaschine,
Hazer, Moving Head) sind eingebaut und keine Dateien in `fixtures/`; *Meine Fixtures → Aus Vorlage …*
macht eine eigene Kopie, die du ändern kannst.

**Fixture-Kopien im Patch:** Beim Speichern legt ein Patch am Ende eine Kopie jeder eigenen Fixture
ab, die er benutzt. Fehlt eine Fixture-Datei (gelöscht, oder der Patch kommt von jemand anderem),
wird die Kopie benutzt; *In „Meine Fixtures“ übernehmen* in der aufgeklappten Zeile macht wieder eine
Datei daraus. Eine Datei in `fixtures/` gilt immer vor der Kopie.

Fehler (Tippfehler, Überschneidungen, Geräte ohne MIDI-Zuordnung) zeigt das Plugin
gelb/rot an. Es stürzt deswegen nicht ab, und die restliche Konfiguration läuft weiter.

## Live-Ansicht im Detail

- **Bühne:** eine Kachel pro Gerät mit Live-Farbe (RGBWA+UV, CMY, Farbrad/Makro × Dimmer).
  Strobe blinkt mit der eingestellten Frequenz, die Hz-Zahl steht in der Kachel.
  Shutter „zu“ wird dunkel dargestellt. Die Vorschau ist eine Annäherung: Ab etwa
  20 Hz kommt die Bildrate der GUI nicht mehr ganz mit.
- **Hz oder BPM:** unter Einstellungen umschaltbar. An jedem Strobe-Kanal gibt es einen
  Rechner: Wunschfrequenz eingeben → passender DMX-Wert und die MIDI-Velocity für Reaper.
- **Geräte & Fader:** pro Kanal ein Fader zum Testen, dazu die aktuelle Funktion
  („Strobe · 12.6 Hz“, „Farbrad: Rot“) und die MIDI-Note. Ein Fader-Wert gilt bis zum
  nächsten MIDI-Event auf diesem Kanal. „Alle auf Ruhewert“ setzt alles zurück.
- **Master/Blackout:** Hat ein Gerät einen Dimmer, wird nur der Dimmer heruntergezogen,
  damit die Farben sauber bleiben. Ohne Dimmer werden die Farbkanäle skaliert.

## Technisches

- Der Audio-Thread schreibt nur atomare Werte: keine Locks, keine Allokationen.
- Art-Net läuft in einem eigenen Thread mit 40 Hz Keep-Alive. Änderungen gehen sofort raus,
  aber nie schneller als ca. 44 Hz pro Universum. Netzwerkfehler werden automatisch behoben.
- „Art-Net Ausgabe“ aus = es wird gar nichts gesendet (z. B. wenn die Haus-Lichtanlage übernimmt).
- Master und Blackout sind Plugin-Parameter und lassen sich automatisieren oder auf einen Controller legen.
- Beim Stop sendet Reaper „All Notes Off“: alle Slots gehen auf ihren Ruhewert. Falls Reaper
  dabei zusätzlich CCs zurücksetzt und Werte verstellt: in `config.txt` `cc_eingang = aus`
  setzen oder das CC-Reset in den Preferences abschalten.

## Selbst bauen

```bash
# einmalig: Rust installieren (https://rustup.rs)
cargo xtask bundle midi2dmx --release
# Mac (Intel + Apple Silicon in einer Datei):
cargo xtask bundle-universal midi2dmx --release
```

Ergebnis in `target/bundled/`. GitHub Actions baut bei jedem Push für Windows, macOS und Linux;
*Actions → Build → Run workflow* mit Release-Tag (z. B. `v1.2.0`) erstellt ein Release.

## QLC+-Fixture-Bibliothek

Die Fixture-Definitionen stammen aus dem Projekt [QLC+](https://www.qlcplus.org)
(Massimo Callegari und Mitwirkende) und stehen unter der Apache License 2.0
(`library/QLCPLUS-LICENSE.txt`). Sie sind komprimiert im Plugin eingebettet. Aktualisieren:

```bash
git clone --depth 1 https://github.com/mcallegari/qlcplus /tmp/qlcplus
python3 tools/update_library.py /tmp/qlcplus
```

## Lizenz

Tino MIDI2DMX – Copyright (C) 2026 Der-Tino und Mitwirkende

Freie Software unter der **GNU General Public License, Version 3** oder (nach deiner Wahl)
einer späteren Version, siehe [`LICENSE`](LICENSE). Kurz gesagt: Jeder darf das Plugin
gratis nutzen, verändern und weitergeben. Wer es weitergibt – verändert oder nicht –, muss
es unter derselben Lizenz und mit Quellcode tun. Ohne jede Gewährleistung.

Eingebundene Fremdkomponenten behalten ihre eigenen, GPL-kompatiblen Lizenzen:
QLC+-Fixtures (Apache 2.0), NIH-plug (ISC, `vendor/nih_plug` ist eine angepasste Kopie), vst3-sys (GPLv3),
`vendor/nih_plug_egui` (ISC), `vendor/egui-baseview` (MIT), Schriften Space Grotesk Bold, Share Tech Mono und Fira Sans SemiBold (alle SIL OFL 1.1) in `assets/fonts/`, serialport-rs (MPL-2.0), rusb (MIT) mit libusb (LGPL-2.1) für USB-DMX, socket2 (MIT / Apache-2.0) für den Art-Net-Monitor.

Jeder Download hat einen Ordner `licenses/` mit `THIRD-PARTY-LICENSES.txt`: der Lizenz jeder Rust-Bibliothek im Build
(erzeugt von `tools/third_party_licenses.py`, das den Build auch stoppt, wenn eine Lizenz nicht zur
GPL passt), dazu die Lizenztexte von QLC+ und den Schriften. Die QLC+-Fixture-Dateien sind
unverändert, nur in eine Datei gepackt. Hersteller- und Produktnamen in der Fixture-Bibliothek
gehören ihren Inhabern und bezeichnen nur die Geräte.
