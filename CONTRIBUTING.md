# Helping with Nightboat

Bug reports and fixes are welcome. For a new feature or a change to the look, open an issue first.

You need Rust 1.95 or newer.

```sh
cargo run -- --profile dev     # its own library and sign-in, so yours is left alone
cargo run -- --selftest        # search, stream and decode against YouTube, no window
cargo run --features demo      # the window with made-up songs
```

These three have to pass before a change goes in:

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

[CLAUDE.md](CLAUDE.md) says what each file does and the rules the code follows. The main ones: nothing slow runs on the window's thread, anything that moves stops when it can't be seen, songs are never asked for with your sign-in, and names say what comments would.

## When YouTube breaks something

`Nightboat.exe --selftest` says which step fails. The usual fix is a new value in `clients.json`. Nightboat reads that file from [Tubefast](https://github.com/yigitbozyaka/tubefast), so a fix there reaches Nightboat as well.
