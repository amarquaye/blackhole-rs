# Usage

## Build

```bash
cargo build --release
```

The release profile enables LTO and symbol stripping for a small, fast binary at
`target/release/blackhole`.

## Run

```bash
blackhole /path/to/config.toml
```

Stop with `Ctrl-C`; shutdown is graceful and flushes the log writer.

## Run as a systemd service (Linux)

`/etc/systemd/system/blackhole.service`:

```ini
[Unit]
Description=blackhole
After=local-fs.target

[Service]
ExecStart=/usr/local/bin/blackhole /etc/blackhole/config.toml
Restart=on-failure

[Install]
WantedBy=multi-user.target
```

```bash
sudo systemctl enable --now blackhole
journalctl -u blackhole -f
```

With `console = true` the logs also reach the journal; the rotating file remains
the source of truth under `[logging].directory`.

## Run as a service on Windows

Wrap the binary with a service manager such as [NSSM](https://nssm.cc/):

```powershell
nssm install blackhole "C:\Program Files\blackhole\blackhole.exe" "C:\ProgramData\blackhole\config.toml"
nssm start blackhole
```