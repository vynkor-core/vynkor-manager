//! `vynm adopt <slug>` (FOUNDATION FND-05): take a plugin that was put in
//! the plugin dir by hand (a local build, a copied tree) into the ledger as
//! a `dev` install.
//!
//! A dev entry records the tree digest at adopt time so `vynm verify` can
//! tell whether it changed since, but reports `DEV` instead of `TAMPERED`;
//! `vynm update` never replaces it (nothing in a registry owns its content).
//! Re-run `adopt` after rebuilding to re-baseline the digest. To hand the
//! plugin back to the store, `vynm install <slug>` over it.

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::dropin::plugin_dir;
use crate::error::VynmError;
use crate::installer::tree_digest;
use crate::state::{load_state, record_install, InstalledEntry, DEV_SOURCE};

/// Record `<plugin dir>/<slug>` as a dev install. An existing non-dev
/// ledger entry is only replaced with `force`.
pub fn adopt(tmp_dir: &Path, slug: &str, force: bool) -> Result<InstalledEntry, VynmError> {
    let dir = plugin_dir(tmp_dir).join(slug);
    let manifest_path = dir.join("plugin.json");
    let raw = std::fs::read_to_string(&manifest_path).map_err(|e| {
        VynmError::InvalidInput(format!(
            "'{slug}': no plugin at {} ({e}) — adopt takes trees inside the plugin dir",
            dir.display()
        ))
    })?;
    let manifest: serde_json::Value = serde_json::from_str(&raw).map_err(|e| {
        VynmError::InvalidInput(format!(
            "'{slug}': {} is not JSON: {e}",
            manifest_path.display()
        ))
    })?;
    let plugin_id = manifest["plugin_id"].as_str().unwrap_or_default();
    if plugin_id != slug {
        return Err(VynmError::InvalidInput(format!(
            "'{slug}': plugin.json says plugin_id '{plugin_id}' — the dir name must match it"
        )));
    }
    let version = manifest["version"]
        .as_str()
        .filter(|v| !v.is_empty())
        .ok_or_else(|| VynmError::InvalidInput(format!("'{slug}': plugin.json has no version")))?
        .to_string();

    if let Some(existing) = load_state(tmp_dir).get(slug) {
        if existing.source != DEV_SOURCE && !force {
            return Err(VynmError::InvalidInput(format!(
                "'{slug}' is already installed from '{}' ({}); `vynm adopt --force {slug}` \
                 re-records the tree on disk as a dev install (update will then skip it)",
                existing.source, existing.version
            )));
        }
    }

    let entry = InstalledEntry {
        slug: slug.to_string(),
        version,
        sha256: String::new(),
        installed_at: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0),
        source_url: dir.display().to_string(),
        source: DEV_SOURCE.to_string(),
        tree_sha256: Some(tree_digest(&dir)?),
        previous: None,
    };
    record_install(tmp_dir, entry.clone())?;
    Ok(entry)
}

pub fn adopt_cmd(tmp_dir: &Path, slugs: &[String], force: bool) -> Result<(), VynmError> {
    let mut failed = 0;
    for slug in slugs {
        match adopt(tmp_dir, slug, force) {
            Ok(e) => println!(
                "✓ {}: adopted {} as a dev install (tree {})",
                e.slug,
                e.version,
                e.tree_sha256
                    .as_deref()
                    .map(|d| &d[..d.len().min(12)])
                    .unwrap_or("?")
            ),
            Err(err) => {
                eprintln!("✗ {err}");
                failed += 1;
            }
        }
    }
    if failed > 0 {
        return Err(VynmError::InvalidInput(format!(
            "{failed} of {} plugin(s) not adopted",
            slugs.len()
        )));
    }
    Ok(())
}
