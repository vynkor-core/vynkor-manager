//! FND-07: a plugin's data travels with its binary through update/rollback.
//!
//! An install over an existing version copies the plugin's data into
//! `<plugin_dir>/<slug>.prev.data/` next to the `<slug>.prev` tree:
//!
//! - `plugin/`: the plugin's own `VYN_DATA_DIR`, `<data_dir>/plugins/<slug>`;
//! - `database/<slug>.db[-wal|-shm]`: its namespace in the `database`
//!   plugin, `<data_dir>/plugins/database/<slug>.db`.
//!
//! `vynm rollback` swaps the snapshot with the current data, so rolling
//! back twice also returns the data. `data_dir` is the kernel config key
//! (same default as the kernel); `VYNM_DATA_DIR` overrides it. With a
//! custom `VYNM_PLUGIN_DIR` and no data dir given, snapshots are off: the
//! layout is not the kernel's.
//!
//! The copy is taken while the kernel may be running. SQLite's db, -wal and
//! -shm are copied together; a write landing mid-copy can still tear the
//! snapshot, so update a plugin that is idle (or stopped) when its data
//! matters.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// The database plugin keeps every plugin's namespace: its own data is all
/// of them, so it is never snapshotted or restored per plugin.
const DATABASE_SLUG: &str = "database";
const DB_SUFFIXES: [&str; 3] = ["", "-wal", "-shm"];

static CONFIG_DATA_DIR: OnceLock<PathBuf> = OnceLock::new();

/// Called once by `Ctx::load` with the kernel config's `data_dir`.
pub fn set_config_data_dir(dir: PathBuf) {
    let _ = CONFIG_DATA_DIR.set(dir);
}

/// The kernel's default `data_dir` (kernel `utils/config.rs`).
pub fn default_data_dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("XDG_DATA_HOME").filter(|d| !d.is_empty()) {
        return Some(PathBuf::from(dir).join("vyn").join("data"));
    }
    std::env::var_os("HOME").filter(|h| !h.is_empty()).map(|h| {
        let home = PathBuf::from(h);
        if cfg!(target_os = "macos") {
            home.join("Library/Application Support/vynkor/data")
        } else {
            home.join(".local/share/vyn/data")
        }
    })
}

/// The kernel data dir snapshots read and restore, or `None` = off.
pub fn data_dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("VYNM_DATA_DIR").filter(|d| !d.is_empty()) {
        return Some(PathBuf::from(dir));
    }
    if let Some(dir) = CONFIG_DATA_DIR.get() {
        return Some(dir.clone());
    }
    if std::env::var_os("VYNM_PLUGIN_DIR").is_some() {
        return None;
    }
    default_data_dir()
}

/// Where a slug's data lives under `data_dir`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataPaths {
    pub plugin_dir: PathBuf,
    /// `<slug>.db`; `-wal`/`-shm` are derived.
    pub db_file: PathBuf,
}

impl DataPaths {
    pub fn new(data_dir: &Path, slug: &str) -> Self {
        let plugins = data_dir.join("plugins");
        Self {
            plugin_dir: plugins.join(slug),
            db_file: plugins.join(DATABASE_SLUG).join(format!("{slug}.db")),
        }
    }

    fn db_variants(&self) -> Vec<(String, PathBuf)> {
        let name = self
            .db_file
            .file_name()
            .unwrap()
            .to_string_lossy()
            .to_string();
        DB_SUFFIXES
            .iter()
            .map(|s| {
                (
                    format!("{name}{s}"),
                    PathBuf::from(format!("{}{s}", self.db_file.display())),
                )
            })
            .collect()
    }

    fn is_empty(&self) -> bool {
        !self.plugin_dir.exists() && self.db_variants().iter().all(|(_, p)| !p.exists())
    }
}

/// `<plugin_dir>/<slug>.prev.data`
pub fn snapshot_dir(plugin_base: &Path, slug: &str) -> PathBuf {
    plugin_base.join(format!("{slug}.prev.data"))
}

fn copy_tree(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let ty = entry.file_type()?;
        let dest = to.join(entry.file_name());
        if ty.is_dir() {
            copy_tree(&entry.path(), &dest)?;
        } else if ty.is_file() {
            fs::copy(entry.path(), &dest)?;
        }
        // symlinks and sockets are not data a plugin can rely on: skipped
    }
    Ok(())
}

/// Copy the current data of `paths` into `dest` (replaced). An empty
/// `dest/` still records "no data", so a restore removes what appeared
/// later.
pub fn take(paths: &DataPaths, dest: &Path) -> io::Result<()> {
    if dest.exists() {
        fs::remove_dir_all(dest)?;
    }
    fs::create_dir_all(dest)?;
    if paths.plugin_dir.is_dir() {
        copy_tree(&paths.plugin_dir, &dest.join("plugin"))?;
    }
    for (name, path) in paths.db_variants() {
        if path.is_file() {
            fs::create_dir_all(dest.join("database"))?;
            fs::copy(&path, dest.join("database").join(name))?;
        }
    }
    Ok(())
}

/// Replace the current data of `paths` with the snapshot in `from`.
fn put_back(from: &Path, paths: &DataPaths) -> io::Result<()> {
    if paths.plugin_dir.exists() {
        fs::remove_dir_all(&paths.plugin_dir)?;
    }
    if from.join("plugin").is_dir() {
        copy_tree(&from.join("plugin"), &paths.plugin_dir)?;
    }
    for (name, path) in paths.db_variants() {
        if path.exists() {
            fs::remove_file(&path)?;
        }
        let saved = from.join("database").join(&name);
        if saved.is_file() {
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::copy(&saved, &path)?;
        }
    }
    Ok(())
}

/// Install side: snapshot `slug`'s data before a new version replaces the
/// old one. Never fails the install; returns whether a snapshot was kept.
pub fn snapshot_before_install(plugin_base: &Path, slug: &str) -> bool {
    snapshot_with(plugin_base, slug, data_dir())
}

fn snapshot_with(plugin_base: &Path, slug: &str, data: Option<PathBuf>) -> bool {
    let dest = snapshot_dir(plugin_base, slug);
    let Some(data) = data.filter(|_| slug != DATABASE_SLUG) else {
        let _ = fs::remove_dir_all(&dest);
        return false;
    };
    let paths = DataPaths::new(&data, slug);
    match take(&paths, &dest) {
        Ok(()) => true,
        Err(e) => {
            let _ = fs::remove_dir_all(&dest);
            tracing::warn!(
                "could not snapshot the data of '{slug}' ({e}); a rollback will restore \
                 the binary only"
            );
            false
        }
    }
}

/// What [`swap_on_rollback`] did.
#[derive(Debug, PartialEq, Eq)]
pub enum Restore {
    /// Data restored; the replaced data is the new snapshot.
    Restored,
    /// No snapshot for this version (older vynm, or snapshots off).
    NoSnapshot,
    /// The database plugin: per-plugin restore does not apply.
    Skipped,
}

/// Rollback side: swap the snapshot with the current data.
pub fn swap_on_rollback(plugin_base: &Path, slug: &str) -> io::Result<Restore> {
    swap_with(plugin_base, slug, data_dir())
}

fn swap_with(plugin_base: &Path, slug: &str, data: Option<PathBuf>) -> io::Result<Restore> {
    if slug == DATABASE_SLUG {
        return Ok(Restore::Skipped);
    }
    let snap = snapshot_dir(plugin_base, slug);
    let Some(data) = data else {
        return Ok(Restore::NoSnapshot);
    };
    if !snap.is_dir() {
        return Ok(Restore::NoSnapshot);
    }
    let paths = DataPaths::new(&data, slug);
    let current = plugin_base.join(format!("{slug}.data.rb-tmp"));
    take(&paths, &current)?;
    if let Err(e) = put_back(&snap, &paths) {
        // best effort: put the data we just saved back where it was
        let _ = put_back(&current, &paths);
        let _ = fs::remove_dir_all(&current);
        return Err(e);
    }
    fs::remove_dir_all(&snap)?;
    fs::rename(&current, &snap)?;
    Ok(Restore::Restored)
}

/// Whether `slug` has data at all (for messages).
pub fn has_data(slug: &str) -> bool {
    data_dir()
        .map(|d| !DataPaths::new(&d, slug).is_empty())
        .unwrap_or(false)
}

#[cfg(test)]
#[path = "data_snapshot_tests.rs"]
mod tests;
