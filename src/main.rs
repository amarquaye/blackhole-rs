// Copyright 2026 Jesse Amarquaye
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.


use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::Arc;
use std::time::Duration;

use anyhow::{bail, Context, Result};
use clap::Parser;
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use serde::Deserialize;
use tracing::{error, info, warn};
use tracing_appender::non_blocking::WorkerGuard;
use tracing_subscriber::fmt::format::Writer;
use tracing_subscriber::fmt::time::FormatTime;
use tracing_subscriber::prelude::*;
use tracing_subscriber::{fmt, EnvFilter};

/// blackhole — anything that falls into a watched directory is permanently gone.
#[derive(Parser, Debug)]
#[command(name = "blackhole", version, about, long_about = None)]
struct Cli {
    /// Path to the TOML configuration file.
    #[arg(value_name = "CONFIG")]
    config: PathBuf,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    /// Event horizons: directories whose contents are wiped recursively.
    watch: Vec<PathBuf>,
    #[serde(default)]
    deletion: Deletion,
    logging: Logging,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Deletion {
    #[serde(default = "default_true")]
    initial_purge: bool,
    #[serde(default = "default_debounce")]
    debounce_ms: u64,
}

impl Default for Deletion {
    fn default() -> Self {
        Self {
            initial_purge: true,
            debounce_ms: 250,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Logging {
    /// Directory for rotating log files; created if absent.
    directory: PathBuf,
    #[serde(default = "default_true")]
    console: bool,
    #[serde(default = "default_level")]
    level: String,
}

fn default_true() -> bool {
    true
}

fn default_debounce() -> u64 {
    250
}

fn default_level() -> String {
    "info".to_owned()
}

/// RFC 3339 timestamps in UTC for every log line.
struct UtcTime;

impl FormatTime for UtcTime {
    fn format_time(&self, w: &mut Writer<'_>) -> std::fmt::Result {
        write!(w, "{}", jiff::Timestamp::now())
    }
}

fn main() -> Result<()> {
    let cli = Cli::parse();

    let config = load_config(&cli.config)?;
    let _guard = init_logging(&config.logging)?;

    info!(config = %cli.config.display(), "blackhole starting");

    let roots = resolve_roots(&config.watch);
    if roots.is_empty() {
        bail!("none of the configured directories are available");
    }

    let (tx, rx) = mpsc::channel::<notify::Result<Event>>();
    let mut watcher = RecommendedWatcher::new(
        move |res| {
            let _ = tx.send(res);
        },
        notify::Config::default(),
    )
    .context("failed to initialise the filesystem watcher")?;

    for root in &roots {
        watcher
            .watch(root, RecursiveMode::Recursive)
            .with_context(|| format!("failed to watch {}", root.display()))?;
        info!(path = %root.display(), "event horizon open");
    }

    if config.deletion.initial_purge {
        for root in &roots {
            purge_dir(root);
        }
    }

    let running = Arc::new(AtomicBool::new(true));
    ctrlc::set_handler({
        let running = Arc::clone(&running);
        move || running.store(false, Ordering::SeqCst)
    })
    .context("failed to install the shutdown handler")?;

    let debounce = Duration::from_millis(config.deletion.debounce_ms);
    info!("blackhole is active; press Ctrl-C to stop");

    while running.load(Ordering::SeqCst) {
        let first = match rx.recv_timeout(Duration::from_millis(200)) {
            Ok(event) => event,
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => break,
        };

        std::thread::sleep(debounce);

        let mut events = vec![first];
        while let Ok(event) = rx.try_recv() {
            events.push(event);
        }

        for target in collect_targets(events, &roots) {
            delete(&target);
        }
    }

    info!("blackhole shutting down");
    Ok(())
}

fn load_config(path: &Path) -> Result<Config> {
    let text = fs::read_to_string(path)
        .with_context(|| format!("failed to read config file {}", path.display()))?;
    toml::from_str(&text).with_context(|| format!("failed to parse config file {}", path.display()))
}

/// Builds the file + optional console tracing stack, all stamped in UTC.
/// The returned guard must outlive the program to flush the async writer.
fn init_logging(cfg: &Logging) -> Result<WorkerGuard> {
    fs::create_dir_all(&cfg.directory)
        .with_context(|| format!("failed to create log directory {}", cfg.directory.display()))?;

    let appender = tracing_appender::rolling::daily(&cfg.directory, "blackhole.log");
    let (file_writer, guard) = tracing_appender::non_blocking(appender);

    let file_layer = fmt::layer()
        .with_timer(UtcTime)
        .with_ansi(false)
        .with_target(false)
        .with_writer(file_writer);

    let console_layer = cfg.console.then(|| {
        fmt::layer()
            .with_timer(UtcTime)
            .with_target(false)
            .with_writer(std::io::stderr)
    });

    tracing_subscriber::registry()
        .with(EnvFilter::new(&cfg.level))
        .with(file_layer)
        .with(console_layer)
        .init();

    Ok(guard)
}

/// Canonicalises each path, dropping those that are missing, are not directories,
/// or are a filesystem/drive root (which must never be wiped).
fn resolve_roots(dirs: &[PathBuf]) -> Vec<PathBuf> {
    let mut roots = Vec::with_capacity(dirs.len());
    for dir in dirs {
        match fs::canonicalize(dir) {
            Ok(path) if !path.is_dir() => {
                warn!(path = %dir.display(), "not a directory; skipping");
            }
            Ok(path) if path.parent().is_none() => {
                warn!(path = %path.display(), "refusing to watch a filesystem root; skipping");
            }
            Ok(path) => roots.push(path),
            Err(err) => warn!(path = %dir.display(), %err, "unavailable; skipping"),
        }
    }
    roots.sort();
    roots.dedup();
    roots
}

/// Reduces a batch of events to the set of top-level entries that must be removed.
fn collect_targets(events: Vec<notify::Result<Event>>, roots: &[PathBuf]) -> BTreeSet<PathBuf> {
    let mut targets = BTreeSet::new();
    for event in events {
        match event {
            Ok(event) if reacts_to(&event.kind) => {
                for path in event.paths {
                    if let Some(target) = top_level(&path, roots) {
                        targets.insert(target);
                    }
                }
            }
            Ok(_) => {}
            Err(err) => error!(%err, "watch error"),
        }
    }
    targets
}

/// Access and removal events never introduce new entries, so they are ignored.
fn reacts_to(kind: &EventKind) -> bool {
    !matches!(kind, EventKind::Access(_) | EventKind::Remove(_))
}

/// Maps any path inside a watched root to the immediate child of that root.
fn top_level(path: &Path, roots: &[PathBuf]) -> Option<PathBuf> {
    roots.iter().find_map(|root| {
        let relative = path.strip_prefix(root).ok()?;
        let first = relative.components().next()?;
        Some(root.join(first.as_os_str()))
    })
}

/// Removes every entry directly inside `root`.
fn purge_dir(root: &Path) {
    match fs::read_dir(root) {
        Ok(entries) => {
            for entry in entries.flatten() {
                delete(&entry.path());
            }
        }
        Err(err) => error!(path = %root.display(), %err, "cannot read directory for purge"),
    }
}

/// Permanently removes a file or directory tree, logging the outcome.
fn delete(path: &Path) {
    match force_remove(path) {
        Ok(()) => info!(path = %path.display(), "swallowed"),
        Err(err) => error!(path = %path.display(), %err, "deletion failed"),
    }
}

/// Unlinks directly (bypassing Recycle Bin / Trash), forcing past read-only entries.
fn force_remove(path: &Path) -> io::Result<()> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(err) => return Err(err),
    };

    let remove = |path: &Path| {
        if metadata.is_dir() {
            fs::remove_dir_all(path)
        } else {
            fs::remove_file(path)
        }
    };

    match remove(path) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(err) if err.kind() == io::ErrorKind::PermissionDenied => {
            clear_readonly(path)?;
            remove(path)
        }
        Err(err) => Err(err),
    }
}

/// Clears the read-only attribute on `path` and, for directories, the whole tree.
fn clear_readonly(path: &Path) -> io::Result<()> {
    let metadata = fs::symlink_metadata(path)?;
    let mut permissions = metadata.permissions();
    if permissions.readonly() {
        permissions.set_readonly(false);
        fs::set_permissions(path, permissions)?;
    }
    if metadata.file_type().is_dir() {
        for entry in fs::read_dir(path)?.flatten() {
            clear_readonly(&entry.path())?;
        }
    }
    Ok(())
}