//! `vynm install --dev <dir>` (FOUNDATION FND-05): install a local build
//! through the same pipeline as an archive install (manifest validation,
//! permission gate, `.bak`/`.prev` swap, tree digest), then record it in the
//! ledger as a `dev` install whose `source_url` is the build dir.
//!
//! `verify` reports it as `DEV`, `update` skips it, `rollback` restores the
//! tree it replaced. `vynm install <slug>` hands the plugin back to the store.

use std::path::{Path, PathBuf};

use vynkor_wire::manifest::{default_resolver, validate_manifest, InstallManifest};

use crate::dropin::plugin_dir;
use crate::error::VynmError;
use crate::installer::{install_archive, ArchiveOrigin, InstalledPlugin};
use crate::package::{collect_archive_files, write_zip};
use crate::state::{load_state, record_install, DEV_SOURCE};

/// What `--dev --dry-run` prints: the plugin and the files that would land.
pub struct DevPlan {
    pub manifest: InstallManifest,
    pub files: Vec<String>,
}

/// Validate `dir` (plugin.json + built binary, the same layout
/// `vynm package` takes) without touching anything.
pub fn plan(dir: &Path) -> Result<DevPlan, VynmError> {
    let manifest = validate_manifest(&dir.join("plugin.json"), None, default_resolver)
        .map_err(|e| VynmError::InvalidInput(format!("{}: {e}", dir.display())))?;
    let files = collect_archive_files(dir, &manifest)?
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    Ok(DevPlan { manifest, files })
}

#[allow(clippy::too_many_arguments)]
pub async fn install_dev(
    tmp_dir: &Path,
    dir: &Path,
    max_archive_bytes: u64,
    max_extracted_bytes: u64,
    max_archive_entries: usize,
    confirm: impl FnOnce(&InstallManifest) -> Result<(), VynmError>,
) -> Result<InstalledPlugin, VynmError> {
    let dir: PathBuf = dir
        .canonicalize()
        .map_err(|e| VynmError::InvalidInput(format!("'{}': {e}", dir.display())))?;
    let manifest = validate_manifest(&dir.join("plugin.json"), None, default_resolver)
        .map_err(|e| VynmError::InvalidInput(format!("{}: {e}", dir.display())))?;
    let files = collect_archive_files(&dir, &manifest)?;

    let base = plugin_dir(tmp_dir);
    std::fs::create_dir_all(&base).map_err(VynmError::Io)?;
    let zip = base.join(format!(
        ".{}.dev-{}.zip",
        manifest.plugin_id,
        std::process::id()
    ));
    let result = async {
        write_zip(&files, &zip)?;
        install_archive(
            &ArchiveOrigin::LocalPath(zip.clone()),
            tmp_dir,
            max_archive_bytes,
            max_extracted_bytes,
            max_archive_entries,
            false,
            confirm,
        )
        .await
    }
    .await;
    let _ = std::fs::remove_file(&zip);
    let installed = result?;

    // re-label the ledger entry the archive pipeline just wrote (keeps its
    // tree digest and `previous`, so rollback still works)
    let mut entry = load_state(tmp_dir)
        .get(&installed.slug)
        .cloned()
        .ok_or_else(|| VynmError::Internal(format!("'{}' missing from ledger", installed.slug)))?;
    entry.source = DEV_SOURCE.to_string();
    entry.source_url = dir.display().to_string();
    record_install(tmp_dir, entry)?;
    Ok(installed)
}
