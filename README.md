# blackhole

A cross-platform daemon that turns directories into black holes: anything that
falls in is **permanently** deleted — recursively and by force. Deletions bypass
the Recycle Bin / Trash entirely. The watch list and log destination are driven
by a single TOML file.

Runs on Linux, macOS, and Windows via a unified filesystem-notification backend
(`inotify`, `FSEvents`, `ReadDirectoryChangesW`).

## Features

- Single CLI argument: the path to a `config.toml`.
- Recursive, forced removal (clears read-only attributes on `PermissionDenied`).
- Direct unlink — never routes through Recycle Bin / Trash.
- Optional initial purge of existing contents.
- Event debouncing so large trees are removed in one pass.
- UTC-stamped logging to a rotating daily file and (optionally) the console.
- Graceful `Ctrl-C` shutdown.

## Quick start

```bash
cargo build --release
./target/release/blackhole ./config.toml
```

## Configuration

All behaviour lives in the TOML file. See [`docs/configuration.md`](docs/configuration.md)
for the full reference, and [`config.toml`](config.toml) for a commented example.

## Documentation

- [`docs/configuration.md`](docs/configuration.md) — every key explained.
- [`docs/usage.md`](docs/usage.md) — running it, and installing as a service.
- [`docs/architecture.md`](docs/architecture.md) — how the watch/delete loop works.

## Important: permanent vs. unrecoverable

blackhole **unlinks** files immediately, so they do not appear in the Recycle Bin
or Trash. It does **not** overwrite disk blocks, so data may still be recoverable
with forensic tools until that space is reused. If you need *unrecoverable*
erasure (secure overwrite), that is a separate feature and is unreliable on SSDs,
copy-on-write, and journaling filesystems by design.

## License

Apache 2.0
