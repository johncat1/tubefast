<p align="center"><img src="assets/icon.png" alt="Nightboat" width="96" height="96"></p>

<h1 align="center">Nightboat</h1>

<p align="center">A calm, light YouTube Music player for Windows.<br>No browser inside, so it stays out of the way of your games.</p>

![Nightboat's Home in the Midnight style, with waves moving behind it](docs/home.png)

| | In use | Behind a fullscreen game | Minimized |
|---|---|---|---|
| Memory | about 23 MB | about 3 MB | about 3.5 MB |

Measured on 1 January 2027 on a Windows 11 ARM64 test machine, with made-up songs in a 2304 × 1536 window. Yours will differ.

## What it does

**Looks**
- Four styles with moving backgrounds: Midnight, Rain room, Night harbour and Afterglow. They follow the music and stop when you can't see them
- Accent colours from the album cover, the style or your own pick

**Music**
- Search, artists, albums and playlists, plus your own Home and library if you sign in
- A queue that is still there next time, smart shuffle and a radio when it runs out
- DJ mode that mixes songs on the beat, a ten-band equalizer, slowed + reverb, nightcore and rain sounds

**Lyrics**
- Timed lyrics that follow the song, with extra searching for remixes and small artists
- Floating lyrics over your games, in five styles

**Games and hotspots**
- Lets go of almost all its memory behind a fullscreen game
- Data Saver that turns itself on when you're on a hotspot
- Songs you've played replay without data, and playlists can be pinned offline

**Privacy**
- Songs play in a guest session that isn't linked to your Google account
- The mini-player, floating lyrics and song pop-up stay out of recordings and screen shares
- Your stats stay on your computer, and nothing is sent about you

## Get it

Download it from [Releases](https://github.com/johncat1/nightboat/releases):

- **`nightboat-arm64.exe`** for Windows on ARM, such as a Surface Laptop 7
- **`nightboat-x64.exe`** for Intel and AMD

There is nothing to install. Put it in a folder of its own and open it. Nightboat isn't code signed, so Windows may say "Windows protected your PC". Choose **More info**, then **Run anyway**. The SHA-256 of every download is in `SHA256SUMS.txt`, and Nightboat checks it before it updates itself.

To try new things early, turn on **Moonlight builds** under Settings > Updates.

## Good to know

- **Nightboat is unofficial.** It isn't made, endorsed or sponsored by YouTube or Google. YouTube's terms don't provide for other players, so use it at your own risk. If that worries you, stay signed out.
- **It can break** when YouTube changes something.
- **Your data** is in `%APPDATA%\tubefast\data`. The folder kept its old name so nobody loses their library. If Nightboat crashes, the reason is in `crash.log` there.
- **What it talks to:** YouTube, GitHub for updates and fixes, [lrclib.net](https://lrclib.net) for lyrics, DeepL if you turn on translation, and the Discord app on your computer if you turn that on.

## Build it yourself

You need [Rust](https://rustup.rs) 1.95 or newer.

```sh
cargo run --release
```

## Where it came from

Nightboat started from [Tubefast](https://github.com/yigitbozyaka/tubefast) by Yiğit Bozyaka and its contributors, and still uses a good part of its code for talking to YouTube and playing songs. The window, the look and many of the features were made for Nightboat. Much of Nightboat's code was written with Claude.

Both are under the [MIT licence](LICENSE). The window is made with [Slint](https://slint.dev), the icons are [Phosphor](https://phosphoricons.com) and the letters are Gabarito.
