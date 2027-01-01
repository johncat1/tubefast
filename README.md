<p align="center"><img src="docs/banner.webp" alt="Nightboat. A calm, light YouTube Music player for Windows" width="100%"></p>

<p align="center">
  <a href="https://github.com/johncat1/nightboat/releases/download/moonlight/nightboat.exe"><b>Download nightboat.exe</b></a>
  &nbsp;·&nbsp; <a href="#what-it-does">What it does</a>
  &nbsp;·&nbsp; <a href="#get-it">How to install</a>
  &nbsp;·&nbsp; <a href="#questions">Questions</a>
  &nbsp;·&nbsp; <a href="https://github.com/johncat1/nightboat/issues">Report a problem</a>
</p>

Nightboat plays YouTube Music without a web browser inside it. It's a small Windows program written in Rust, with moving backgrounds, floating lyrics and almost no memory use while you're in a game.

![Home in the Night harbour style, with the harbour moving behind it](docs/harbour.webp)

## How light is it?

| | Memory | Processor |
|---|---|---|
| **Open, with music and the moving background** | about 22 MB | about 5% |
| **Behind a fullscreen window** | about 3 MB | 0% |
| **Minimized** | about 3.5 MB | 0% |

The download is one 28 MB file. These numbers were measured on 2 January 2027 on a Windows 11 ARM64 test machine with four cores, using made-up songs in a 2304 × 1536 window. Memory is what Task Manager shows. Yours will differ, and turning off the moving background brings the 5% down.

## Four places to listen

Each style has its own scene, which moves with the music and rests when you can't see it. The colours can follow the album cover.

| | |
|---|---|
| ![Night harbour: a boat rocking under the moon, with a playlist open](docs/harbour-list.webp) | ![Midnight: soft ribbons of light, with the lyrics open](docs/midnight.webp) |
| **Night harbour**, a boat rocking under the moon | **Midnight**, slow ribbons of light |
| ![Rain room: raindrops sliding down a window, with Plugins open](docs/rain.webp) | ![Afterglow: a sunset over water, with the song and queue](docs/afterglow.webp) |
| **Rain room**, drops sliding down a city window | **Afterglow**, the last light over the water |

*The songs, artists and covers in these pictures are made up.*

## Lyrics that float over your games

![The five floating lyric styles: Neon, Glass, Bubble, Clean and Caption](docs/lyrics.webp)

Five styles, in time with the song. Drag them anywhere and scroll to resize. Clicks go straight through to your game, and they never show up when you record or share your screen.

## What it does

**Listening**
- Search, artists, albums and playlists, plus your own Home and library if you sign in
- Smart shuffle, a radio when the queue runs out, and a queue that is still there next time
- Timed lyrics, with extra searching for remixes and small artists, and translation if you add a DeepL key

**Sound**
- DJ mode that mixes one song into the next on the beat, or a plain crossfade
- Ten-band equalizer that remembers a tune for each speaker or headphone
- Slowed + reverb, nightcore, room reverb and a rain mixer

**While you play or work**
- Game mode that stops every animation when a game is in front
- Smart volume that turns the music down while a video, game or call has sound
- Mini-player, song pop-up, global hotkeys and Discord status

**On a hotspot**
- Data Saver that turns itself on when you connect to one, and off again on Wi-Fi
- Songs you've played replay without data, and playlists can be pinned for offline

**Private by default**
- Songs play in a guest session that is never linked to your Google account
- Your sign-in is encrypted by Windows and only loads your own Home, playlists and library
- Your listening stats stay on your computer. Nightboat sends nothing about you

## Get it

1. Download [**nightboat.exe**](https://github.com/johncat1/nightboat/releases/download/moonlight/nightboat.exe). It is for **Windows on ARM**, such as a Surface Laptop 7. Intel and AMD come later.
2. Put it in a folder of its own and open it. There is nothing to install.
3. If Windows says "Windows protected your PC", choose **More info**, then **Run anyway**. It says that because Nightboat isn't code signed.

This is an early build, called a **Moonlight build**. To keep getting new ones inside the app, turn on **Moonlight builds** under Settings > Updates. Every update is checked against its SHA-256 before it is used, and you can check your download against `SHA256SUMS.txt` on the [release page](https://github.com/johncat1/nightboat/releases).

## Questions

**Do I have to sign in?**
No. Search and play work signed out. Signing in adds your own Home, playlists and library.

**Is it official?**
No. Nightboat isn't made, endorsed or sponsored by YouTube or Google. YouTube's terms don't provide for other players, so use it at your own risk. If that worries you, stay signed out.

**Will it stop working one day?**
It can break when YouTube changes something. Small fixes reach the app by themselves, and bigger ones come as an update.

**Will it run on my Intel or AMD computer?**
There is no download for those yet, but you can [build it yourself](#build-it-yourself).

**Where is my data?**
In `%APPDATA%\tubefast\data`. The folder kept its old name so nobody loses their library. If Nightboat crashes, the reason is in `crash.log` there.

**What does it connect to?**
YouTube, GitHub for updates and fixes, [lrclib.net](https://lrclib.net) for lyrics, DeepL if you turn on translation, and the Discord app on your computer if you turn that on.

## Build it yourself

You need [Rust](https://rustup.rs) 1.95 or newer.

```sh
cargo run --release
```

Bug reports, ideas and fixes are welcome. [CONTRIBUTING.md](CONTRIBUTING.md) says where to start. If you like Nightboat, a star helps other people find it.

## Where it came from

Nightboat started from [Tubefast](https://github.com/yigitbozyaka/tubefast) by Yiğit Bozyaka and its contributors, and still uses a good part of its code for talking to YouTube and playing songs. The window, the look and many of the features were made for Nightboat. Much of Nightboat's code was written with Claude.

Both are under the [MIT licence](LICENSE). The window is made with [Slint](https://slint.dev), the icons are [Phosphor](https://phosphoricons.com) and the letters are Gabarito.
