# Drift

A fork of Tubefast, shown to users as Drift. `APP_ID`, the crate and the data folder stay `tubefast`, so existing libraries and sign-ins keep working. `drift-arm64.exe` is the main program; the same file is also published as `tubefast-arm64.exe`, which older installs look for.

YouTube Music desktop client in Rust + egui (eframe 0.33, glow). No browser engine. Windows, macOS, Linux. Public repo `yigitbozyaka/tubefast`, MIT, Rust 1.90, edition 2024.

## Commands

```sh
cargo run -- --profile dev     # separate library and sign-in, use this to try changes
cargo run -- --selftest        # search, stream, decode, seek against YouTube, no window
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test   # CI runs exactly these, all must pass
```

`cargo test -- --include-ignored` also drives sign-in through a real headless Edge/Chrome. Skip it unless you touched `auth.rs`.

## Where to look

Big files: `ui.rs` (~2.9k lines), `ytm.rs` (~1.5k) and `app.rs` (~1.3k). Grep for the function you need. Do not read them whole.

| File | Owns |
|---|---|
| `src/app.rs` | `App` state, `Saved` (persisted), `Action` enum, `apply()` handles every action, `Event` from background threads, queue, shuffle, repeat |
| `src/ui.rs` | All drawing. `draw()` returns `Vec<Action>`, never mutates state. Colors and sizes are consts at the top |
| `src/ytm.rs` | YouTube API client, parsing, streams, lyrics (lrclib.net) |
| `clients.json` | YouTube client name/version/UA. Installed copies read it live from `master`, so a bad value breaks everyone. Run `--selftest` after changing it |
| `src/player.rs`, `src/opus.rs` | Download, decode, audio output |
| `src/meter.rs` | Data counter. Build every `ureq` agent with `meter::agent()` so its traffic is counted |
| `src/cache.rs` | Covers and lyrics on disk (size-limited), the public Home, and `private/` with the library and personal Home, tied to one account and wiped on sign-out |
| `src/songs.rs` | Played songs kept on disk: one labelled file per song, renamed into place only when whole, best quality wins, least recently played goes first, pinned songs last and in pin order (`src/pins.rs`) |
| `src/plugins.rs` | `Plugins` settings, frugal switch. The page is `plugins_page` in `ui.rs`, applied by `App::tune_with` |
| `src/network.rs` | Which network Windows is on and whether it is metered, told once per change. `Plugins::follow` decides when Data Saver flips |
| `src/pins.rs` | Pinned lists and the one background worker that saves them: one song at a time, daily limit, long rests after a refusal. Keep it polite: never add parallel downloads, new identities or quick retries |
| `src/diary.rs` | Play counts and listening time, kept only in `diary.json` on this computer. Feeds the stats page and the replays kept offline |
| `src/eq.rs` | Ten-band equalizer: presets, one tune per output device, and filters that glide to a new setting so nothing clicks |
| `src/effects.rs` | Slowed + reverb, reverb, auto sound, rain, ducking and spectrum, wrapped around the player output |
| `src/game.rs`, `src/remote.rs` | Smart volume (turns the music down for other apps) and the Roblox watcher; `now-playing.json` and the `DriftRemote` window used by Abyss |
| `src/moment.rs`, `src/sight.rs` | Song position kept apart from the library save; whether another window covers Drift or the screen is off |
| `src/popup.rs`, `src/deal.rs` | Song pop-up: a card drawn once in memory and shown in its own click-through Windows window, kept out of screen captures; the shuffles |
| `src/scene.rs` | The painted backgrounds: loads one picture at a time off the UI thread, moves its small sprites, drops it while hidden. Style indexes in `Saved.style` are fixed; `STYLE_ORDER` in `ui.rs` sets the order shown |
| `src/beat.rs` | The position you hear: anchored in the audio callback, minus the sound still queued, kept per song so a seek or a new song never shows an old position |
| `src/captions.rs`, `src/stage.rs`, `src/sign.rs` | Floating lyrics: cues, placement and the window loop; the glass card and its springs; the neon sign (English letters only, other alphabets use the glass card). `assets/neon/letters.pack` holds the 3D-rendered letters, made in `assets/neon/source` by `city.py`, then `sign.py` (Blender), then `pack.py` |
| `src/mini.rs` | The Windows mini-player: its own window and thread, painted in memory only when something moves, asleep while paused. `Saved.overlay` turns it on; Linux and macOS keep the older overlay in `ui.rs` |
| `src/hotkeys.rs` | Global hotkeys and their key combos |
| `src/media.rs` | Media keys, Windows overlay, macOS Now Playing, Linux MPRIS |
| `src/update.rs` | Updater: checksum-verified download, swap exe, restart with `--updated` |
| `src/auth.rs`, `src/art.rs`, `src/discord.rs` | Sign-in and cookie storage, artwork cache, Discord Rich Presence |

## How a feature is wired

1. UI: draw it in `ui.rs` in the style of existing custom controls (`icon_button`, `label`, `fit`, `paragraph`, consts like `ACCENT`, `FLOATING`). Do not use stock egui widgets.
2. Interaction: push a new `Action` variant; handle it in `App::apply`.
3. Slow work (network, disk, decoding): `self.background(|yt| Some(Event::...))`, then handle the `Event`. Never block the UI thread.
4. Persisted setting: add a field to `Saved` and to its `Default` impl. `#[serde(default)]` keeps old saves loading.
5. Tests live in a `mod tests` at the bottom of the same file. Add one small test for parsing or logic.

## Rules

- No code comments. Intent goes in names.
- Changes to Saved must stay readable by older builds: only add fields with defaults, never rename a field or change its type, because a downgrade has an older build read the newer save.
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

Push to `moonlight-builds` to publish a test version. The workflow runs the tests on ARM64 first, then replaces the `moonlight` prerelease. Only people who turned on Moonlight builds get it, inside the app. Keep `version` in `Cargo.toml` at the last released version on that branch: `0.28.2-moonlight.N` sorts after 0.28.2 and before 0.29.0, so the real release replaces it.

## Releasing

1. Bump `version` in `Cargo.toml`, run `cargo build` so `Cargo.lock` updates, add new features to the README table, check `RELEASE_NOTES.md`.
2. PR titled `Tubefast X.Y.Z`, merge.
3. Push tag `vX.Y.Z` on `master`. `.github/workflows/release.yml` builds Windows x64 and ARM64, writes `SHA256SUMS.txt`, publishes the release. The in-app updater picks it up from `releases/latest`.
