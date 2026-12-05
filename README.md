<p align="center">
  <img src="assets/readme/banner.png" alt="Karalume: the words light up, you sing" width="100%">
</p>

<p align="center">
  <a href="LICENSE"><img alt="License: MIT" src="https://img.shields.io/badge/license-MIT-E0483B?style=flat-square&labelColor=140D0B"></a>
  <img alt="Platform: Windows 10/11" src="https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-8F7465?style=flat-square&labelColor=140D0B">
  <img alt="Built with Rust" src="https://img.shields.io/badge/built%20with-Rust-F4EBDD?style=flat-square&labelColor=140D0B&logo=rust&logoColor=F4EBDD">
  <img alt="No API keys" src="https://img.shields.io/badge/API%20keys-none%20needed-E0483B?style=flat-square&labelColor=140D0B">
</p>

<p align="center">
  <b>Karalume</b> shows synced, karaoke-style lyrics for whatever is playing on your PC.<br>
  Use it as a full player or as a translucent horizontal widget that shows lyrics, track details, and the local time.
</p>

<p align="center">
  <a href="https://karalumewebapp.vercel.app/">Website</a> ·
  <a href="#-features">Features</a> ·
  <a href="#-getting-started">Getting started</a> ·
  <a href="#-controls">Controls</a> ·
  <a href="#-customize-it">Customize</a> ·
  <a href="#-pronunciation-subtitles">Subtitles</a> ·
  <a href="#-legal">Legal</a>
</p>

---

## ✦ Features

<table>
  <tr>
    <td width="50%" valign="top">
      <h3>🎧 Works with any player</h3>
      Karalume reads the song from Windows media controls, so it works with Spotify, YouTube and SoundCloud in any browser, Apple Music, TIDAL, Media Player and more. There's nothing to connect and nothing to log in to.
    </td>
    <td width="50%" valign="top">
      <h3>🎤 Real karaoke timing</h3>
      Lyrics fill in as they're sung, in one of four karaoke styles. During intros and instrumental breaks, a <code>● ● ●</code> countdown shows when the singing starts again.
    </td>
  </tr>
  <tr>
    <td valign="top">
      <h3>🪟 Player or floating widget</h3>
      The <b>Player</b> shows the local time, album art, scrolling lyrics, progress and playback controls. At narrow widths, playback and lyric adjustments move onto separate rows. Press <kbd>W</kbd> for the floating <b>Widget</b>, a horizontal strip with lyrics on the left and the local time, song and artist on the right. Press <kbd>O</kbd> to adjust its translucent background.
    </td>
    <td valign="top">
      <h3>🎨 Themes from the album art</h3>
      The <b>Album</b> theme takes its colors from the cover art and turns them into a slow lava lamp behind the lyrics. There are 9 other themes as well.
    </td>
  </tr>
  <tr>
    <td colspan="2" valign="top">
      <h3>💿 Fullscreen turntable</h3>
      Press <kbd>F11</kbd> to open fullscreen and <kbd>V</kbd> to cycle through five scenes. Each scene shows the local time, date and calendar in a matching style. The turntable spins at 33⅓ rpm with the album cover as its label, and the tonearm tracks playback.
      <ul>
        <li><b>Café</b> pairs a sunlit table and rising coffee steam with a realistic oak turntable.</li>
        <li><b>Karaoke</b> gives the lyrics the spotlight, with a 3-2-1 count-in, a waveform and a black-and-gold turntable fitted to the side table.</li>
        <li><b>Home</b> has a starry window, a crackling fire and a matching 8-bit turntable.</li>
        <li><b>Night</b> looks up through a dark forest at the current Moon phase. A firefly crosses the overhead turntable, a serpentine line shows song progress, and a quote follows the mood of the music. The scene typography follows the selected lyrics font.</li>
        <li><b>Minimalist</b> uses a drafting grid, red accents and an overhead turntable. The split-circle button by the exit switches between cream and graphite and remembers your choice.</li>
      </ul>
    </td>
  </tr>
  <tr>
    <td valign="top">
      <h3>🈁 Pronunciation subtitles</h3>
      Japanese, Korean, Chinese and other non-Latin lyrics get a small subtitle in Latin letters, so you can sing along even if you can't read the script.
    </td>
    <td valign="top">
      <h3>🔤 Fonts that match the genre</h3>
      Auto mode picks a font to fit each song: Impact for metal, a handwritten font for lo-fi, Georgia Italic for jazz.
    </td>
  </tr>
</table>

## 🚀 Getting started

### Download

Get the latest version from [**Releases**](https://github.com/Dromos-Labs-Co/Karalume/releases/latest). The installer and portable ZIP are available for Windows 10 and 11.

| | File | Best for |
|---|---|---|
| 💿 **Installer** | `Karalume-vX.Y.Z-setup.exe` | Most people. Adds Karalume to the Start menu, can start it with Windows, doesn't ask for administrator rights, and **keeps itself up to date**: when it opens, Karalume checks for a new version and, if there is one, asks whether you want to update. Nothing is installed unless you choose *Update*; the new version is verified, installed, and Karalume opens again. |
| 🎒 **Portable** | `Karalume-vX.Y.Z-portable.zip` | Using Karalume without installing it, for example from a USB stick. Unzip it anywhere and run `karalume.exe`. Settings are kept in the `Karalume Data` folder next to it. It tells you when a new version is out; to update, replace `karalume.exe`. |

The first time you open Karalume, a short guide shows you how it works. Press <kbd>F1</kbd> to see it again.

> [!NOTE]
> The executable isn't code-signed yet, so Windows SmartScreen may warn you the first time. Click **More info → Run anyway**.

### Build from source

**Requirements**

- Windows 10 or 11
- A recent stable [Rust toolchain](https://rustup.rs)

```powershell
git clone https://github.com/Dromos-Labs-Co/Karalume.git
cd Karalume
cargo run --release
```

The app is built to `target\release\karalume.exe`, with its icon embedded. You can copy that one file anywhere and run it. The first build downloads the Japanese dictionary from lindera.dev once.

To build the installer and the portable zip into `dist\`, install [Inno Setup 6](https://jrsoftware.org/isinfo.php) and run `scripts\package.ps1`.

Play a song in any app and Karalume picks it up within a second.

### Launch options

```powershell
karalume.exe --widget --theme album --karaoke neon --font auto --opacity 0.84
```

| Flag | What it does |
|---|---|
| `--player` / `--widget` | Start in the player or the widget view |
| `--theme <name>` | `karalume`, `album`, `aurora`, `midnight`, `mono`, `paper`, `rose`, `ocean`, `forest`, `sunset` |
| `--font <mood>` | `auto`, `clean`, `calm`, `aggressive`, `chill`, `electric` |
| `--karaoke <style>` | `sweep`, `bounce`, `wave`, `neon`, `off` |
| `--opacity <0.68..0.92>` | Background opacity of the widget |
| `--romanize on\|off` | Pronunciation subtitles |
| `--panel` | Open the customization panel |
| `--guide [page]` | Open the quick guide, optionally on a given page (1–5) |
| `--stage [scene]` | Open the fullscreen turntable: `café`, `karaoke`, `home`, `night` or `minimalist` |
| `--windowed` | With `--stage`, show it in a 1280×720 window instead of fullscreen |
| `--demo "Artist" "Title" <start> [duration]` | Simulate a song, for testing without a player. When it ends, a "next" song starts so you can see the record swap |

## ⌨️ Controls

| Action | How |
|---|---|
| Themes, fonts & karaoke panel | Palette button in the player (<kbd>Esc</kbd> closes it) |
| Next theme / font / karaoke style | <kbd>T</kbd> / <kbd>F</kbd> / <kbd>K</kbd>, or the palette, Aa and ✦ buttons in the widget |
| Switch player ↔ widget | Double-click, the window button, or <kbd>W</kbd> |
| Fullscreen turntable | <kbd>F11</kbd> or the record button in the player. <kbd>Esc</kbd> or double-click to leave |
| Turntable scene / play-pause | <kbd>V</kbd> / <kbd>Space</kbd> (in fullscreen) |
| Minimalist light / dark | Split-circle button next to the fullscreen exit |
| Always on top | Pin button or <kbd>P</kbd> |
| Widget background opacity | ◐ button or <kbd>O</kbd> |
| Lyrics too early or late | <kbd>[</kbd> / <kbd>]</kbd> (±0.25 s) |
| Text size | <kbd>-</kbd> / <kbd>=</kbd>, or the A− / A+ buttons |
| Pronunciation subtitles on/off | <kbd>L</kbd>, or the あ button in the widget |
| Retry lyrics lookup | <kbd>R</kbd> |
| Quick guide | <kbd>F1</kbd>, or the ? button in the player |
| Move / resize | Drag anywhere / use the grip in the bottom-right corner |

Settings, window size and position are saved between runs.

## 🎨 Customize it

### Karaoke styles

<p align="center"><img src="assets/readme/karaoke-styles.png" alt="Sweep, Bounce, Wave and Neon karaoke styles" width="720"></p>

| Style | Effect |
|---|---|
| **Sweep** | Color fills the line from left to right, with a soft edge in the theme's accent color |
| **Bounce** | Words light up one at a time, and the word being sung hops and grows |
| **Wave** | Sung letters ripple in a wave of the theme's accent colors |
| **Neon** | Letters light up like glowing neon tubes, and the newest one flickers |
| **Off** | Only the current line is highlighted |

### Themes

| Theme | Look |
|---|---|
| **Karalume** *(default)* | Espresso background with cream lyrics that light up in red |
| **Album** | Colors from the cover art, moving like a lava lamp |
| **Aurora** | Each song gets its own color |
| **Midnight · Mono · Rose · Ocean · Forest · Sunset** | Minimalist dark themes |
| **Paper** | Light theme |

Cover art comes from the player itself, or from the iTunes Search API when the player doesn't share it.

### Font moods

| Mood | Font | Picked automatically for |
|---|---|---|
| **Clean** | Bricolage Grotesque ExtraBold *(bundled)* | pop, and any genre it doesn't recognize |
| **Calm** | Georgia Italic | jazz, classical, folk, acoustic, soundtrack, blues, country |
| **Aggressive** | Impact, UPPERCASE | rock, metal, punk, hip-hop, rap, trap |
| **Chill** | Ink Free, lowercase | R&B, soul, indie, alternative, reggae, lo-fi, Latin |
| **Electric** | Century Gothic Bold, spaced | electronic, dance, house, K-pop, reggaeton |

**Auto** looks up the song's genre on the iTunes Search API and picks a mood from it. The genre it finds is shown in the player's header.

## 🈁 Pronunciation subtitles

| Language | How it's read | Example |
|---|---|---|
| Japanese | Lindera + IPADIC dictionary, for each word's actual reading, including conjugations and particles | 二人だけの空 → *futari dake no sora* |
| Korean | Revised Romanization, with sound changes between syllables | 여긴 온통 겨울 → *yeogin ontong gyeoul* |
| Chinese | Pinyin with tone marks | 我爱你 → *wǒ ài nǐ* |
| Russian, Greek, Arabic, Thai, Hindi… | Standard transliteration | Я люблю тебя → *Ya lyublyu tebya* |

The language is detected for each song, so kanji in a Japanese song are read in Japanese, not Chinese. The subtitle under the current line fills in time with the karaoke effect.

> [!NOTE]
> Songs sometimes give a kanji an artistic reading, for example 運命 sung as "sadame". In that case the subtitle shows the usual dictionary reading.

## 🧩 How it works

```
Windows media controls ──► current song + position
        │
        ├──► LRCLIB ───────────► time-synced lyrics (.lrc), cached locally
        ├──► iTunes Search ────► cover art fallback + genre (font mood)
        └──► Romanizer ────────► Lindera/IPADIC · Revised Romanization · Pinyin
                                     │
                                     ▼
                          egui renderer: player · widget · karaoke styles
```

- Written in Rust with [egui](https://github.com/emilk/egui), and runs as a single native `.exe`.
- Lyrics are cached in `%APPDATA%\Karalume\cache` (or in `Karalume Data\cache` for the portable version), so songs you've already played load instantly and work offline.
- While a game has the mouse (cursor hidden or locked to its window), Karalume lets clicks pass through so it never interrupts the game. Pause the game or open its menu to use the widget.
- No accounts, no API keys, no telemetry.

> [!TIP]
> If you used an older build called **LyricFloat**, its settings are moved over automatically the first time you run Karalume.

## ⚖️ Legal

- **Lyrics** come from [LRCLIB](https://lrclib.net), a free community database. **Album art and genres** come from the iTunes Search API. Karalume downloads them when needed and doesn't include or redistribute them. Lyrics, artwork and song information belong to their authors and rights holders.
- Karalume is an independent project. It isn't affiliated with or endorsed by LRCLIB, Apple, Spotify, or any music service or artist. Product names are used only to say what Karalume works with.
- Karalume is free and non-commercial. A paid or ad-supported product that shows lyrics needs a lyrics license, for example from Musixmatch or LyricFind.

## 📄 License

Karalume's code is released under the [MIT License](LICENSE).

The executable also includes third-party data, fonts and libraries, each under its own license. These include the mecab-ipadic Japanese dictionary and the Bricolage Grotesque and DM Sans fonts (SIL Open Font License). See [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) for the details.

<p align="center"><br><img src="assets/icon.png" width="48" alt=""><br><sub>Made with Rust and a lot of singing along.</sub></p>
