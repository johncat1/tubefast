# Drift

A restyled build of [Tubefast](https://github.com/yigitbozyaka/tubefast) by yigitbozyaka, for Windows on ARM. Its window is made with [Slint](https://slint.dev) and drawn on the processor, so it needs no OpenGL and no graphics driver. Download `drift-arm64.exe` from [Releases](https://github.com/johncat1/tubefast/releases). MIT licensed, like the original. The original README follows; its pictures and download links are for Tubefast.

---

<p align="center">
  <img src="assets/icon.png" alt="Tubefast logo" width="88" height="88">
</p>

<h1 align="center">Tubefast</h1>

<p align="center"><strong>YouTube Music, native and fast.</strong><br>A lightweight desktop player for Windows, macOS and Linux with no browser engine inside.</p>

<p align="center">
  <a href="https://github.com/yigitbozyaka/tubefast/releases/latest"><strong>Download</strong></a> ·
  <a href="#what-you-get">Features</a> ·
  <a href="#build-from-source">Build from source</a> ·
  <a href="CONTRIBUTING.md">Contribute</a>
</p>

<p align="center">
  <a href="https://github.com/yigitbozyaka/tubefast/actions/workflows/ci.yml"><img src="https://github.com/yigitbozyaka/tubefast/actions/workflows/ci.yml/badge.svg" alt="CI status"></a>
  <a href="https://github.com/yigitbozyaka/tubefast/releases/latest"><img src="https://img.shields.io/github/v/release/yigitbozyaka/tubefast" alt="Latest release"></a>
  <a href="LICENSE"><img src="https://img.shields.io/github/license/yigitbozyaka/tubefast" alt="MIT license"></a>
</p>

![Tubefast playing a track, with the home feed in the middle and the queue on the right](docs/home.png)

| Idle, 60 seconds after launch | Tubefast | YouTube Music in a Chrome tab |
|---|---|---|
| Memory, proportional (PSS) | **89 MB** | 357 MB |
| Memory, resident (RSS) | **151 MB** | 1018 MB |
| Processes | 1 | 10 |
| Size on disk | **8.0 MB** AppImage, 10.2 MB Windows exe | 453 MB Chrome install |

Measured on 2026-11-17 in an Ubuntu 24.04 virtual machine (Hyper-V, 4 vCPU, 6 GB, GNOME on Wayland, software rendering), release v0.11.0 against Google Chrome 157 with a fresh profile on music.youtube.com. Nothing was playing and nobody was signed in. Each figure is the median of 3 runs, summed over every process of the app (the Chrome tab includes its renderer, GPU and utility processes). PSS splits shared pages between the processes that use them, RSS counts them in full for each process. Numbers on your machine will differ.

![Tubefast from cold start to synced lyrics: the home feed, a search, a song playing, and the lyrics following it](docs/demo.gif)

Tubefast is a YouTube Music client written in Rust with [Slint](https://slint.dev). It talks to YouTube directly, decodes the audio itself and draws every pixel natively. There is no Chromium and no WebView underneath, which is why it starts instantly and stays small.

| | Measured |
|---|---|
| Window on screen | 0.1 to 0.3 seconds |
| Memory on Windows | about 100 MB while playing, about 60 MB of it private |
| CPU while playing | under 1 % |
| Download | one `.exe`, about 10 MB |

Numbers are from the release build on Windows 11. Memory is the working set a few seconds into playback, and it grows with window size and with how much artwork you have scrolled past. The first launch from a new folder used about 60 MB more on the test machine (NVIDIA driver), once.

## What you get

| | |
|---|---|
| **Search and browse** | Results appear as you type. Artist, album and playlist pages, with back and forward history. On an artist page, **Show all** loads the full list of top songs, albums and singles and EPs. |
| **Open YouTube links** | Paste a YouTube or YouTube Music link into search and press `Enter` to open that song, album, playlist or artist. |
| **A queue that keeps going** | Play an album or a single song. When the queue runs out, a radio based on the last track continues it. Shuffle and repeat included. |
| **A queue you cannot lose** | Close the app and the queue, the track and the position are still there next time. Replace a queue you built by accident and **Undo** brings it back. Drag a row to reorder what plays next. The now playing panel on the right can be hidden with the button in its top corner and widened or narrowed by dragging its left edge. |
| **No gaps between songs** | The next song is prepared before the current one ends, so live albums and mixes play straight through. |
| **Even volume** | Loud songs are turned down so every song plays at a similar level. It is on by default, with a switch in Settings. |
| **Sleep timer** | The button in the player bar pauses the music after 15, 30, 45 or 60 minutes with a soft fade, or at the end of the song. |
| **Instant second start** | Covers are kept on your computer, up to 64 MB, and so is the signed-out home page, so both show at once the next time you open Tubefast. |
| **Now playing and lyrics** | Click the cover or the title in the bar for a full-window view of the track. Its lyrics tab follows the song line by line when YouTube Music has timed lyrics, looks for them on [lrclib.net](https://lrclib.net) when it does not, and shows plain text when neither has them. Korean and Russian lyrics can show an approximate romanized line under each line, with a switch in the lyrics panel. |
| **Lyrics translation** | Add your own [DeepL](https://www.deepl.com/pro-api) API key (the free one works, 500,000 characters a month) under **Lyrics translation** in Settings, pick a language, and a **Show translation** switch appears in the lyrics panel. Each translated line shows under the original, so it stays in time with timed lyrics. A song is translated once and remembered on your computer. It is off until you turn it on. |
| **Updates itself** | When a new version is out, Tubefast tells you and installs it with one click, then restarts with your queue where it was. It works on Windows, for the AppImage and for a binary in a folder you can write to on Linux, and for Tubefast.app in a folder you can write to on macOS. Installs from a package manager or a read-only folder show the download page instead. |
| **Beta updates** | Turn on **Beta updates** under Settings > Updates and Tubefast also offers early builds, one for every change merged to master, named like 0.12.0-beta.43. They are installed the same way and checked against the same SHA-256 list. Turning it off on a beta build asks whether to stay on that build until the next stable release or go back to the latest stable now, which backs up your data first. Off until you turn it on. |
| **Moonlight builds** | Flip **Moonlight builds** under Settings > Updates to get test versions inside the app, before they are released. Flip it off and Drift backs up your data and goes back to the normal version |
| **Scale** | **Scale** in Settings makes everything larger or smaller, and `Ctrl` + `+` and `Ctrl` + `-` change it too. On Linux the interface also follows your desktop's own scaling, such as Xfce's 2x. |
| **Media keys** | Play, pause, next and previous keys work from any window, and the track shows up in the Windows media overlay in Now Playing on macOS and in the Linux desktop's media controls (MPRIS), with its cover and progress. |
| **Global hotkeys** | Turn on **Global hotkeys** in Settings and play, pause, skip, change Tubefast's volume and open the media overlay while a game or any other app has focus. Every shortcut can be changed or cleared, and a shortcut another app already holds is marked. They go straight to Tubefast, so other media players do not get in the way. Off until you turn it on. On Linux they work on X11, and on Wayland through the desktop's global shortcuts portal (KDE Plasma has it), where the keys are chosen in the system settings; Settings says so if the portal is missing. |
| **Mini-player** | On Windows, a small bar that floats over your other windows and borderless games. It opens out when you point at it, can be dragged anywhere and remembers its spot. Turn it on in Settings, or with `Ctrl` + `Alt` + `O` when **Global hotkeys** are on. |
| **Minimize to tray** | Turn on **Minimize to tray on close** under Settings > Window and closing the window sends Tubefast to the tray. Music keeps playing and global hotkeys keep working. Left click the tray icon to bring it back, right click for Show and Quit. On Linux the tray needs a StatusNotifierItem host, which KDE Plasma has built in; GNOME needs the AppIndicator extension. On Wayland the window is minimized instead of hidden, and the tray menu may not be able to bring it back. |
| **Discord status** | Turn on **Show on Discord** in Settings (the gear at the bottom of the sidebar) and your Discord profile shows the song you are listening to, with its artist, cover and progress. The same section picks what the short status next to your name says: Tubefast, the artist, the song or a text of your own. It is off until you turn it on. |
| **A home feed that knows you** | Signed out, the feed is built from what you played here. Signed in, you get your own YouTube Music feed and playlists. |
| **Replays without data** | Songs you play all the way through are kept on your computer, 500 MB by default. Pick Off, 250 MB, 500 MB, 1 GB or 2 GB under **Saved songs** in Settings; the ones you have not played for longest go first. |
| **Pin offline** | Pin a playlist, album or your liked songs and Drift saves them slowly in the background on Wi-Fi, up to 50 a day, so they play without data. Your 25 most replayed songs are kept the same way, unless you turn that off in Settings. |
| **Accent colour** | Buttons and highlights take a readable colour from the album cover, from the style, or one you pick in Settings. |
| **Signed-out playback** | Songs play in their own guest session, which is never linked to your Google account. Your sign-in only loads your own Home, playlists and library. On by default, under **Strict account protection** in Settings. |
| **Private on screen share** | The mini-player, floating lyrics and song pop-up never show in recordings or screen shares on Windows, and **Hide Drift from recordings** in Settings hides the main window too. |
| **Your stats** | Your most played songs and artists, hours listened, and how much data Drift used and saved, on hotspots and everywhere. It is kept only on your computer. |
| **Data Saver** | Turn it on under Plugins for smaller audio and covers, less loading ahead and fewer refreshes. **Extreme** uses the smallest stream YouTube offers. On Windows it turns on by itself on a hotspot and off on Wi-Fi, and you can mark a network as a hotspot yourself. |
| **Equalizer** | Ten bands from 32 Hz to 16 kHz with Flat, Bass Boost, Vocal Clarity, Late Night and your own curve, under Plugins. Each speaker or headphone keeps its own setting. |
| **DJ mode** | Turn it on under Plugins and each song is mixed into the next on the beat. The mix lasts about 10 seconds, or any length from 6 to 14, in whole bars. When the two speeds are close, the ending song glides to the new song's speed first and the kicks land together. The bass is handed over gently in the middle. Songs without a clear beat, or too far apart in speed, get a long smooth blend. |
| **Floating lyrics** | Turn it on under Plugins and the lyrics float over your games and apps in five styles: Glass, which takes the colour of the cover, Neon, Bubble, Clean and Caption. Clicks go straight through and it stays out of screen captures. Press Move to drag it anywhere, and scroll on it to resize. Windows only. |
| **More lyrics** | Drift looks past clutter in titles, tries looser searches, slowed and sped-up versions, mashups and YouTube captions, and lets you search or paste your own. Lyrics without timing scroll along with the song. If they are off, nudge them by half a second and Drift remembers it for that song. |
| **Your library, kept locally** | Liked songs, listening history and saved albums, playlists and artists live on your computer. |
| **A library page and a sidebar you arrange** | **Library** lists your playlists, albums, artists, liked songs and folders as a grid or a list, with search, sorting and tags you add yourself. The sidebar shows either everything you saved or only what you pin to it, which you can reorder by dragging, group into colored folders, filter, make compact or shrink to an icon rail with the button in its top corner or `Ctrl` + `B`. Drag the right edge to resize it, double-click the edge to reset. Right-click an item for pin, move, folder and tag actions. |
| **Real covers, clean titles** | Music videos show the album cover of the song instead of a video frame whenever YouTube knows which song it is. Titles drop "(Official Audio)", "[Lyrics]" and the like, and a featured artist moves to the artist line. |
| **Share** | The share button copies a music.youtube.com link to the song, album, playlist or artist, from the player bar, a page's banner or a track's menu. |
| **Keyboard first** | Shortcuts for everything that matters, plus accessible names on every control for screen readers. |
| **Profiles** | Run separate libraries and accounts side by side with `--profile`. |

## Install

**With [Scoop](https://scoop.sh)**, which shows no Windows warning:

```sh
scoop install https://github.com/yigitbozyaka/tubefast/releases/latest/download/tubefast.json
```

**By hand:**

1. Download `tubefast-windows-x64.zip` from the [latest release](https://github.com/yigitbozyaka/tubefast/releases/latest).
2. Right-click the zip, choose **Properties**, tick **Unblock** and press **OK**.
3. Unzip it anywhere and run `tubefast.exe`.

Step 2 is there because Tubefast is not code signed. Windows trusts a new program only after enough people have run it, so without that step the first launch shows "Windows protected your PC". If you see it, choose **More info**, then **Run anyway**.

**On macOS** (Apple silicon and Intel, macOS 11 or later):

1. Download `tubefast-macos-universal.zip` from the [latest release](https://github.com/yigitbozyaka/tubefast/releases/latest) and unzip it.
2. Move `Tubefast.app` to **Applications**.
3. Tubefast is not notarized by Apple, so clear the download flag once before the first launch:

```sh
xattr -dr com.apple.quarantine /Applications/Tubefast.app
```

**On Linux** (x86-64, any distribution with glibc 2.35 or newer, such as Ubuntu 22.04, Debian 12 or Fedora 36):

- **AppImage:** download `Tubefast-x86_64.AppImage` from the [latest release](https://github.com/yigitbozyaka/tubefast/releases/latest), make it executable and run it:

  ```sh
  chmod +x Tubefast-x86_64.AppImage
  ./Tubefast-x86_64.AppImage
  ```

- **Installed for your user, with a menu entry:** download `tubefast-linux-x64.tar.gz`, unpack it and run the installer. It puts Tubefast in `~/.local/bin` and adds it to your app menu. `./install.sh --uninstall` removes it again.

  ```sh
  tar -xzf tubefast-linux-x64.tar.gz
  tubefast/install.sh
  ```

You can check that a download was built from this repository by GitHub, not by anyone else:

```sh
gh attestation verify tubefast-windows-x64.zip --repo yigitbozyaka/tubefast
```

Each release also lists the SHA-256 of every download in `SHA256SUMS.txt`.

Windows and macOS are the platforms it is used on most. On macOS and Linux the session file is protected by file permissions instead of encryption. Linux builds are new: the font fallback for non-Latin scripts is still missing there, and bug reports from Linux are very welcome. See [Contributing](CONTRIBUTING.md).

## Signing in

Everything except your personal feed and your playlists works without an account. To sign in, click **Sign in** at the bottom of the sidebar and pick one of two ways:

- **Continue in browser** opens a separate Edge or Chrome window. Sign in to Google there and the window closes by itself.
- **Paste your cookie** if the browser window is refused by Google. The dialog lists the three steps.

If your Google account has more than one channel, such as a brand channel, the account row at the bottom of the sidebar reads **Switch channel** and picks which one Tubefast uses. The choice is kept for next time.

Your session never leaves your computer. It is stored in your user profile, encrypted with your Windows account (DPAPI) or, on macOS and Linux, in a file only your user can read, and is sent only to YouTube. Sign out removes it.

## Shortcuts

| Key | Action |
|---|---|
| `Space` | Play or pause |
| `↑` / `↓` | Volume up or down by 1% |
| `M` | Mute, or bring the volume back |
| `Ctrl` + `K`, `Ctrl` + `F` or `/` | Jump to search |
| `Ctrl` + `→` / `Ctrl` + `←` | Next / previous track |
| `Ctrl` + `Z` | Bring back the queue you just replaced |
| `Esc` | Close the now playing view |
| Media keys | Play or pause, next, previous, from any window |
| `Alt` + `←` / `Alt` + `→` | Back / forward |
| `F5` or `Ctrl` + `R` | Reload the page |
| `Ctrl` + `Alt` + `O` | Show or hide the media overlay (needs Global hotkeys turned on in Settings, can be changed there) |

Right-click a track, or use the **⋯** button on a row, for play next, add to queue, like, go to artist and go to album.

## Command line

```sh
tubefast "daft punk"                 # open with a search
tubefast --play "get lucky"          # search and play the first result
tubefast --profile work              # separate library, history and sign-in
tubefast --selftest                  # check search, streaming and decoding without opening a window
```

## Build from source

You need [Rust](https://rustup.rs) 1.95 or newer.

```sh
git clone https://github.com/yigitbozyaka/tubefast
cd tubefast
cargo run --release
```

On macOS, `cargo build --release && macos/bundle.sh` makes `target/Tubefast.app`, which is what gives Now Playing its name and icon.

On Linux, install the ALSA and fontconfig headers first (`sudo apt install libasound2-dev libfontconfig-dev` on Debian and Ubuntu, `sudo dnf install alsa-lib-devel fontconfig-devel` on Fedora). `linux/package.sh` turns a release build into the same tarball the releases ship, and into an AppImage too when `appimagetool` is installed.

## How it works

- **Data** comes from the same internal API the YouTube Music website uses. Responses are parsed while streaming and the parts Tubefast never shows are skipped before they are allocated.
- **Audio** is fetched progressively, decoded with [Symphonia](https://github.com/pdeljanov/Symphonia) on its own thread and handed to [rodio](https://github.com/RustAudio/rodio). The interface never waits for the network. Tracks longer than about eight minutes keep a sliding 8 MB window in memory instead of the whole file, so an hour-long mix costs the same as a song.
- **The interface** is written in Slint and drawn on the processor, without OpenGL. Only the parts that change are drawn again, the memory behind the window is handed back a second after the last change, and everything a hidden window holds is let go until you look at it again.

## Good to know

- **Tubefast is unofficial.** It is not affiliated with, endorsed by or sponsored by YouTube or Google. YouTube and YouTube Music are trademarks of Google LLC.
- **It can break.** YouTube changes its internal API without notice. The settings that usually need changing live in one small file, [`clients.json`](clients.json). When playback fails, Tubefast fetches the current copy from this repository and tries again, so most breakages are fixed for everyone with one commit and no new download. `tubefast --selftest` tells you which step failed.
- **What it talks to.** YouTube, GitHub, lrclib.net for lyrics, and DeepL only if you turn on lyrics translation. At start it reads `clients.json` and checks whether a newer release exists. A new version is downloaded only when you click **Update**, from this repository's releases, and is installed only if it matches the SHA-256 published with the release. With **Beta updates** turned on it also reads a small version file from the rolling `beta` release, and betas are verified the same way. Copies installed with Scoop are updated with `scoop update tubefast` instead. When you open the lyrics of a song that YouTube Music has no timed lyrics for, its title, its first artist and its length are sent to [lrclib.net](https://lrclib.net) to look for them there. With **Show on Discord** turned on, the title, artist, cover and position of the playing song are also handed to the Discord app on your computer. With **Show translation** turned on, the lines of the lyrics you open are sent to DeepL, with the key you entered, to be translated. The key is kept in a private file in your profile folder, encrypted on Windows. Nothing else about you is sent, and there is no telemetry. Drift writes its own memory and processor use once a minute to `performance.csv` beside your data; that file stays on your computer.
- **If your Discord status does not show,** open the gear menu: the line under the switch says whether Tubefast found Discord. It needs the Discord desktop app, not Discord in a browser, running on the same computer, and a song that is playing rather than paused. If both are fine, look in Discord's own settings under **Activity Privacy**: sharing your activity with others has to be on there. How soon other people see a change is up to Discord.
- **If it crashes,** the reason is written to `crash.log` next to your data (`%APPDATA%\tubefast\data` on Windows, `~/Library/Application Support/tubefast` on macOS, `~/.local/share/tubefast` on Linux). Attach it to your bug report.
- **Use it at your own risk.** YouTube's Terms of Service do not provide for third-party clients. Nobody can promise how YouTube treats accounts that use one. If that worries you, stay signed out.
- **Audio quality** is Opus at about 160 kbps (variable bitrate) when YouTube offers it, otherwise 128 kbps AAC.

## Not there yet

Syncing likes back to your account, a light theme, an installer, a notarized macOS build, and Flathub and AUR packages. Pull requests for any of these are welcome.

## Acknowledgements

Tubefast exists because of **[Spotifast](https://github.com/crmne/spotifast)** by [@crmne](https://github.com/crmne). Spotifast showed that a streaming client can be a small native app instead of a browser in disguise. Tubefast takes the same idea and the same choices (Rust, egui, no browser engine) and applies them to YouTube Music. If you use Spotify, go and star it.

Made with [Slint](https://slint.dev). Built on [egui](https://github.com/emilk/egui) for the floating windows, [Symphonia](https://github.com/pdeljanov/Symphonia), [rodio](https://github.com/RustAudio/rodio) and [ureq](https://github.com/algesten/ureq). Icons are [Phosphor](https://phosphoricons.com) (MIT). The typeface is [Gabarito](https://fonts.google.com/specimen/Gabarito) (SIL Open Font License, texts in `assets/fonts`). Client parameters are kept in step with the research done by the [yt-dlp](https://github.com/yt-dlp/yt-dlp) project.

## License

[MIT](LICENSE)
