# Architecture

## Pipeline

```
config.toml ─▶ load_config ─▶ resolve_roots ─▶ RecommendedWatcher
                                                      │ events
                                                      ▼
                                   recv_timeout + debounce batch
                                                      │
                                                      ▼
                                   collect_targets (top-level entries)
                                                      │
                                                      ▼
                                   force_remove (unlink + readonly retry)
```

## Watching

`notify::RecommendedWatcher` selects the native backend per platform. Each watch
root is monitored recursively. Roots are canonicalised before watching so event
paths share the same prefix on every OS, which makes `strip_prefix` matching
reliable (notably on macOS, where `FSEvents` reports resolved paths).

## Event handling

The main loop blocks on `recv_timeout` (also the Ctrl-C poll point), then sleeps
for the debounce window and drains everything queued. `Access` and `Remove`
events are ignored — they never introduce new entries, and ignoring `Remove`
prevents blackhole reacting to its own deletions.

Each remaining event path is reduced to the **immediate child** of its watched
root. A whole subtree is therefore removed by a single `remove_dir_all` on its
top-level directory rather than file by file. Targets are deduplicated per batch
via a `BTreeSet`.

## Forced, permanent deletion

`force_remove` unlinks directly through `std::fs`, which bypasses the Recycle Bin
and Trash on all platforms. On `PermissionDenied` it clears the read-only
attribute (recursively for directories) and retries — the common cause of a
failed delete on both Windows and Unix. Missing paths (`NotFound`) are treated as
success, which absorbs the races inherent in deleting a live, changing tree.

## Logging

A layered `tracing` subscriber writes to a daily-rotated file (via
`tracing-appender`, non-blocking) and optionally to stderr. A custom timer backed
by `jiff` stamps every line in UTC. The async writer's guard is held in `main`
for the process lifetime so buffered lines are flushed on exit.