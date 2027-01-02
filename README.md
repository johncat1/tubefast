<p align="center"><img src="docs/banner.webp" alt="Nightboat. A calm, light YouTube Music player for Windows" width="100%"></p>

<p align="center">
  <a href="https://github.com/johncat1/nightboat/releases/download/moonlight/nightboat-x64.exe"><b>Download for Intel and AMD</b></a>
  &nbsp;·&nbsp; <a href="https://github.com/johncat1/nightboat/releases/download/moonlight/nightboat.exe"><b>Download for ARM</b></a>
  &nbsp;·&nbsp; <a href="#what-it-does">What it does</a>
  &nbsp;·&nbsp; <a href="#get-it">How to install</a>
  &nbsp;·&nbsp; <a href="#want-it-on-something-else">Mac or Linux?</a>
  &nbsp;·&nbsp; <a href="#questions">Questions</a>
  &nbsp;·&nbsp; <a href="https://github.com/johncat1/nightboat/issues">Report a problem</a>
</p>

Nightboat plays YouTube Music without a web browser inside it. It's a small Windows program written in Rust, with moving backgrounds, floating lyrics and almost no memory use while you're in a game.

![Home in the Night harbour style, with the harbour moving behind it](docs/harbour.webp)

## How light is it?

![Memory use. Window open: Nightboat 22 MB, YouTube Music in Edge 183 MB, Pear Desktop 321 MB. Minimized: 3.5, 127 and 208 MB](docs/memory.png)

With its window open, Nightboat uses about **8 times less memory than YouTube Music in a browser tab**, even with a song and the moving background running. Minimized, it drops to 3.5 MB.

<details>
<summary><b>The numbers, and how they were measured</b></summary>

<br>

| | Window open | Minimized |
|---|---|---|
| **Nightboat** on ARM, with music and the moving background | 22 MB | 3.5 MB |
| **Nightboat** on Intel, with music and the moving background | 23 MB | 3 MB |
| **Nightboat** on ARM, nothing playing | 2 to 7 MB | 2 MB |
| **YouTube Music in Microsoft Edge 159**, nothing playing | 183 MB | 127 MB |
| **Pear Desktop 3.12.1**, nothing playing | 321 MB | 208 MB |

- Everything except the Intel row ran on the same kind of Windows 11 ARM64 test machine with four cores, on 2 January 2027. The Intel row comes from a four-core Xeon test machine on the same day. Each number for Edge and Pear Desktop is the average of two runs.
- Memory is the figure Task Manager shows, added up over all of an app's processes.
- Edge had a fresh profile with one or two YouTube Music tabs and no extensions. Edge and Pear Desktop were signed out on the Home page in a 1920 × 1080 window. The Nightboat measurement with music used made-up songs and a larger, 2304 × 1536 window.
- With music and the moving background, Nightboat used about 5% of the whole processor on both machines. Behind a fullscreen window or minimized, it used 0%.
- You can run the comparison yourself: it is [compare.yml](.github/workflows/compare.yml).

Your computer will give different numbers. Pear Desktop also does things Nightboat doesn't, such as its own plugins.

</details>

## Four places to listen

Each style has its own scene, which moves with the music and rests when you can't see it. The colours can follow the album cover.

| | |
|---|---|
| <img src="docs/harbour-list.webp" alt="Night harbour: a boat rocking under the moon, with a playlist open" width="420"> | <img src="docs/midnight.webp" alt="Midnight: soft ribbons of light, with the lyrics open" width="420"> |
| **Night harbour**, a boat rocking under the moon | **Midnight**, slow ribbons of light |
| <img src="docs/rain.webp" alt="Rain room: raindrops sliding down a window, with Plugins open" width="420"> | <img src="docs/afterglow.webp" alt="Afterglow: a sunset over water, with the song and queue" width="420"> |
| **Rain room**, drops sliding down a city window | **Afterglow**, the last light over the water |

*The songs, artists and covers in these pictures are made up.*

## Lyrics that float over your games

![Neon: the words light up as they are sung](docs/lyrics-neon.webp)

**Neon** lights up each word as it's sung. There are five more:

| | |
|---|---|
| <img src="docs/lyrics-slam.webp" alt="Slam: big words that hit the screen one by one" width="420"> | <img src="docs/lyrics-glow.webp" alt="Glow: small soft words that build up a line" width="420"> |
| **Slam** throws each word at the screen, then breaks it apart | **Glow** builds the line softly, syllable by syllable |
| <img src="docs/lyrics-pulse.webp" alt="Pulse: quiet words, then one heavy word that beats" width="420"> | <img src="docs/lyrics-whisper.webp" alt="Whisper: small plain words that swap sides" width="420"> |
| **Pulse** stays quiet until the word that matters | **Whisper** is small and plain, and swaps sides |
| <img src="docs/lyrics-glass.webp" alt="Glass: a clear card with the line before and after" width="420"> | **Glass** is a clear card with the line before and the one after.<br><br>Put any of them where you like and scroll to resize. Clicks go straight through to your game, and they never show up when you record or share your screen. |

## What it does

**Listening**
- Search, artists, albums and playlists, plus your own Home and library if you sign in
- Smart shuffle, a radio when the queue runs out, and a queue that is still there next time
- Timed lyrics that also follow slowed, sped up, remixed and mashup versions, and translation if you add a DeepL key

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

1. Download the one for your computer:
   - [**nightboat-x64.exe**](https://github.com/johncat1/nightboat/releases/download/moonlight/nightboat-x64.exe) for **Intel and AMD**, which is most Windows computers
   - [**nightboat.exe**](https://github.com/johncat1/nightboat/releases/download/moonlight/nightboat.exe) for **Windows on ARM**, such as a Surface Laptop 7

   Not sure? Look for **System type** under Settings > System > About. "x64-based" is Intel or AMD.
2. Put it in a folder of its own and open it. There is nothing to install.
3. If Windows says "Windows protected your PC", choose **More info**, then **Run anyway**. It says that because Nightboat isn't code signed.

This is an early build, called a **Moonlight build**. To keep getting new ones inside the app, turn on **Moonlight builds** under Settings > Updates. Every update is checked against its SHA-256 before it is used, and you can check your download against `SHA256SUMS.txt` on the [release page](https://github.com/johncat1/nightboat/releases).

## Want it on something else?

Nightboat runs on Windows with Intel, AMD and ARM so far. If you want it for **macOS, Linux** or anything else, [**ask for it here**](https://github.com/johncat1/nightboat/issues/new?template=another_version.yml). It's a short form, and the versions people ask for most come first.

Something broken, or an idea? [Open an issue](https://github.com/johncat1/nightboat/issues/new/choose).

## Questions

**Do I have to sign in?**
No. Search and play work signed out. Signing in adds your own Home, playlists and library.

**Is it official?**
No. Nightboat isn't made, endorsed or sponsored by YouTube or Google. YouTube's terms don't provide for other players, so use it at your own risk. If that worries you, stay signed out.

**Will it stop working one day?**
It can break when YouTube changes something. Small fixes reach the app by themselves, and bigger ones come as an update.

**Will it run on my Mac or Linux computer?**
Not yet. [Ask for your version](#want-it-on-something-else), or [build it yourself](#build-it-yourself).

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
