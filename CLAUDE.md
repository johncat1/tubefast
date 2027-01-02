# Nightboat

Nightboat was called Drift until January 2027 and started from Tubefast. `APP_ID`, the crate and the data folder stay `tubefast`, so existing libraries and sign-ins keep working. `nightboat.exe` is the program for Windows on ARM and `nightboat-x64.exe` the one for Intel and AMD; other kinds come later. `PROGRAM` in `src/update.rs` picks the right one. On the old `johncat1/tubefast` page the same file is also published as `drift-arm64.exe`, which older installs look for. The `DriftRemote` window class and the `DRIFTS01` mark in saved songs stay too: Abyss and existing song files depend on them.

YouTube Music desktop client in Rust + Slint 1.19 (winit, software renderer, no OpenGL). No browser engine. Windows, macOS, Linux. Public repo `johncat1/nightboat`, which was `johncat1/tubefast` until January 2027; started from `yigitbozyaka/tubefast`, whose copyright line must stay in `LICENSE`. MIT, Rust 1.95, edition 2024.

## Commands

```sh
cargo run -- --profile dev     # separate library and sign-in, use this to try changes
cargo run -- --selftest        # search, stream, decode, seek against YouTube, no window
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test   # CI runs exactly these, all must pass
```

`cargo test -- --include-ignored` also drives sign-in through a real headless Edge/Chrome. Skip it unless you touched `auth.rs`.

## Where to look

Big files: `player.rs`, `app.rs` and `ytm.rs`. Grep for the function you need. Do not read them whole.

`cargo build --features demo` opens the window with made-up songs and covers: `NIGHTBOAT_PAGE` is home, list, search, library, liked, settings, plugins, stats, now or lyrics, `NIGHTBOAT_STYLE` 0 to 3, `NIGHTBOAT_SIZE` like 2304x1536 and `NIGHTBOAT_SCALE` like 1.5. Adding `slint/live-preview` with `SLINT_LIVE_PREVIEW=1` reads `ui/` when it starts, so changes to the drawing need no new build.

| File | Owns |
|---|---|
| `src/app.rs` | `App` state, `Saved` (persisted), `Action` enum, `apply()` handles every action, `Event` from background threads, queue, shuffle, repeat |
| `ui/*.slint` | All drawing. `theme.slint` has the colours, sizes and timings, `parts.slint` the shared controls, `main.slint` the window |
| `src/window.rs` | The window: event loop, `tick()`, keys, scale, saved place, and the rest and wake steps of a hidden window |
| `src/screen/` | Fills the `.slint` globals from `App` (`mod.rs`, `lines.rs`, `shelf.rs`, `side.rs`, `singing.rs`, `stats.rs`, `dialogs.rs`, `menus.rs`) and turns presses into `Action`s (`wire.rs`). `prefs.rs` lists every row of Settings and Plugins. `strip.rs` keeps only the rows in view |
| `src/keep.rs` | `app.ron`, the save file, in the format older builds read |
| `src/lettering.rs` | Text and shapes for the floating windows, which are painted in memory with `egui` and made only when one is shown |
| `src/telemetry.rs` | Memory and processor use once a minute, written only to `performance.csv` on this computer |
| `src/demo.rs` | The made-up library behind `--features demo` |
| `vendor/softbuffer` | Puts the picture on the window. Changed so the memory behind it can be handed back (`hand_back`) and held still while a hidden window wakes (`hold`), and so a picture can lie behind the drawing (`lay`, `stir`): `ui/` draws see-through, and the two are mixed only as they are shown |
| `src/ytm.rs` | YouTube API client, parsing, streams, lyrics (lrclib.net) |
| `clients.json` | YouTube client name/version/UA. Installed copies read it live from `master`, so a bad value breaks everyone. Run `--selftest` after changing it |
| `src/finder.rs`, `src/heard.rs` | Which lyrics belong to a song, and the matching of real lyrics with YouTube's automatic captions: the captions tell when something is sung, the lyrics tell what. Used for edits, remixes and mashups (`finder::altered`). `cargo test real_songs_get_lyrics -- --ignored` with `LYRICS_OF="a; b"` tries real songs |
| `src/player.rs`, `src/opus.rs` | Download, decode, audio output |
| `src/meter.rs` | Data counter. Build every `ureq` agent with `meter::agent()` so its traffic is counted |
| `src/cache.rs` | Covers and lyrics on disk (size-limited), the public Home, and `private/` with the library and personal Home, tied to one account and wiped on sign-out |
| `src/songs.rs` | Played songs kept on disk: one labelled file per song, renamed into place only when whole, best quality wins, least recently played goes first, pinned songs last and in pin order (`src/pins.rs`) |
| `src/plugins.rs` | `Plugins` settings, frugal switch. The page is in `src/screen/prefs.rs`, applied by `App::tune_with` |
| `src/network.rs` | Which network Windows is on and whether it is metered, told once per change. `Plugins::follow` decides when Data Saver flips |
| `src/pins.rs` | Pinned lists and the one background worker that saves them: one song at a time, daily limit, long rests after a refusal. Keep it polite: never add parallel downloads, new identities or quick retries |
| `src/diary.rs` | Play counts and listening time, kept only in `diary.json` on this computer. Feeds the stats page and the replays kept offline |
| `src/eq.rs` | Ten-band equalizer: presets, one tune per output device, and filters that glide to a new setting so nothing clicks |
| `src/effects.rs` | Slowed + reverb, reverb, auto sound, rain, ducking and spectrum, wrapped around the player output |
| `src/game.rs`, `src/remote.rs` | Smart volume (turns the music down for other apps) and the watcher for fullscreen games; `now-playing.json` and the `DriftRemote` window used by Abyss |
| `src/moment.rs`, `src/sight.rs` | Song position kept apart from the library save; whether another window covers Nightboat or the screen is off |
| `src/popup.rs`, `src/deal.rs` | Song pop-up: a card drawn once in memory and shown in its own click-through Windows window, kept out of screen captures; the shuffles |
| `sky/` | The moving backgrounds, drawn at half size and widened as they are shown: ribbons, rain, water, music bars. Its own crate so it is built for speed. `Sky::changes` tells which parts moved since the last step, so only those are mixed and sent; its test compares that with painting everything. `cargo run --release --example time` in `sky/` times each scene |
| `src/scene.rs`, `src/screen/scenery.rs` | Which background a style has, and its clock: 20 steps a second while music plays and the window can be seen, otherwise nothing. Style indexes in `Saved.style` are fixed; `STYLE_ORDER` in `look.rs` sets the order shown |
| `src/alphabets.rs` | The Windows fonts offered for letters the app's own font does not have |
| `src/beat.rs` | The position you hear: anchored in the audio callback, minus the sound still queued, kept per song so a seek or a new song never shows an old position |
| `src/captions.rs`, `src/stage.rs`, `src/sign.rs` | Floating lyrics: cues, placement and the window loop; the glass card and its springs; the neon sign (English letters only, other alphabets use the glass card). `assets/neon/letters.pack` holds the 3D-rendered letters, made in `assets/neon/source` by `city.py`, then `sign.py` (Blender), then `pack.py` |
| `src/verse.rs` | The word-by-word floating lyrics (Slam, Glow, Pulse, Whisper): each word is drawn once, then moved, and only the part that changed is painted |
| `src/mini.rs` | The Windows mini-player: its own window and thread, painted in memory only when something moves, asleep while paused. `Saved.overlay` turns it on. Windows only |
| `src/hotkeys.rs` | Global hotkeys and their key combos |
| `src/media.rs` | Media keys, Windows overlay, macOS Now Playing, Linux MPRIS |
| `src/update.rs` | Updater, which asks each address in `HOMES` in turn and stays with the first that has a release: checksum-verified download, swap exe, restart with `--updated` |
| `src/auth.rs`, `src/art.rs`, `src/discord.rs` | Sign-in and cookie storage, artwork cache, Discord Rich Presence |

## How a feature is wired

1. UI: draw it in `ui/` with the parts in `parts.slint` and the values in `theme.slint`. Do not use Slint's std widgets, except `AboutSlint`, which its licence asks for.
2. Interaction: call a callback of the right global, answer it in `src/screen/wire.rs` with an `Action` variant, and handle that in `App::apply`. Anything new to show goes in the `refresh` of its `src/screen` file.
3. Slow work (network, disk, decoding): `self.background(|yt| Some(Event::...))`, then handle the `Event`. Never block the UI thread.
4. Persisted setting: add a field to `Saved` and to its `Default` impl. `#[serde(default)]` keeps old saves loading.
5. Tests live in a `mod tests` at the bottom of the same file. Add one small test for parsing or logic.

## Rules

- No code comments. Intent goes in names.
- Changes to Saved must stay readable by older builds: only add fields with defaults, never rename a field or change its type, because a downgrade has an older build read the newer save.
- A cover is drawn without resizing, so ask for it in the exact size shown (`Covers.picture`). Anything that moves must stop while the window is hidden.
- Requests for songs (`player_request`, `audio_request`) never carry the sign-in.
- No new dependency without a strong reason. Memory and startup time are features.
- `rustfmt.toml` sets `max_width = 140`.
- `master` is protected. Work on a branch, open a PR, PRs are squashed. Commit and PR titles are one plain user-facing sentence, e.g. "Loud songs no longer crackle".
- PR body follows `.github/pull_request_template.md`. Attach a screenshot if anything on screen changed.

## Release notes

`RELEASE_NOTES.md` holds the notes for the next release, one line per item. It is built into the app with `include_str!` and shown once in a card at the bottom left after an update. The release workflow also puts it at the top of the GitHub release page.

- Any change users can notice: add a short line to `RELEASE_NOTES.md` in the same PR.
- Lines are for users: short, plain, no PR numbers or code names.
- When the version is bumped, `RELEASE_NOTES.md` must describe only that version. Remove the previous release's lines.

## Moonlight builds

Push to `moonlight-builds` to publish a test version. The workflow runs the tests on ARM64 and x64 first, then replaces the `moonlight` prerelease. Only people who turned on Moonlight builds get it, inside the app. Keep `version` in `Cargo.toml` at the last released version on that branch: `0.28.2-moonlight.N` sorts after 0.28.2 and before 0.29.0, so the real release replaces it.

## Releasing

1. Bump `version` in `Cargo.toml`, run `cargo build` so `Cargo.lock` updates, add new features to the README table, check `RELEASE_NOTES.md`.
2. PR titled `Nightboat X.Y.Z`, merge.
3. Push tag `vX.Y.Z` on `master`. `.github/workflows/release.yml` builds Windows ARM64 and x64, writes `SHA256SUMS.txt`, publishes the release. The in-app updater picks it up from `releases/latest`.
