# Configuration reference

blackhole takes exactly one argument — the full path to a TOML file:

```bash
blackhole /etc/blackhole/config.toml
```

Unknown keys are rejected, so typos surface as a startup error rather than being
silently ignored.

## Top level

| Key     | Type        | Required | Description                                                          |
|---------|-------------|----------|----------------------------------------------------------------------|
| `watch` | list of str | yes      | Event horizons: directories whose contents are permanently deleted.  |

Paths may be absolute or relative to the working directory. Each is canonicalised
at startup; entries that are missing, are not directories, or resolve to a
filesystem/drive root are logged and skipped. If none remain, blackhole exits
with an error.

Windows paths must use forward slashes or escaped backslashes:
`"C:/dropzone"` or `"C:\\dropzone"`.

## `[deletion]`

| Key             | Type | Default | Description                                                                  |
|-----------------|------|---------|------------------------------------------------------------------------------|
| `initial_purge` | bool | `true`  | Swallow contents already present at startup, not only new arrivals.          |
| `debounce_ms`   | int  | `250`   | Window for batching filesystem events, so bulk drops are removed in one pass. |

The whole section may be omitted to accept the defaults.

## `[logging]`

| Key         | Type | Default  | Description                                                   |
|-------------|------|----------|---------------------------------------------------------------|
| `directory` | str  | —        | Directory for log files; created if absent. **Required.**     |
| `console`   | bool | `true`   | Also write logs to stderr.                                    |
| `level`     | str  | `"info"` | `error` \| `warn` \| `info` \| `debug` \| `trace`.            |

Logs are written to `blackhole.log` inside `directory`, rotated daily with a
dated suffix. Every line begins with an RFC 3339 timestamp in UTC, e.g.:

```
2026-12-15T09:14:31.882901Z  INFO swallowed path=/srv/dropzone/report.tmp
```