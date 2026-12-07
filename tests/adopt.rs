//! FND-05: `vynm adopt` records hand-placed trees as dev installs; verify
//! reports them as DEV (changed or not), never TAMPERED, and update skips
//! them. Own test binary, so the env lock covers every test touching
//! VYNM_STATE_DIR / VYNM_PLUGIN_DIR.
use std::fs;
use std::path::Path;
use std::sync::{Mutex, MutexGuard};

use tempfile::{tempdir, TempDir};
use vynkor_manager::adopt::adopt;
use vynkor_manager::state::{load_state, record_install, InstalledEntry, DEV_SOURCE};
use vynkor_manager::verify::{verify_entry, VerifyStatus};

static ENV_LOCK: Mutex<()> = Mutex::new(());

struct Env {
    dir: TempDir,
    _guard: MutexGuard<'static, ()>,
}

impl Env {
    fn new() -> Self {
        let guard = ENV_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        let dir = tempdir().unwrap();
        std::env::set_var("VYNM_STATE_DIR", dir.path().join("state"));
        std::env::set_var("VYNM_PLUGIN_DIR", dir.path().join("plugins"));
        Env { dir, _guard: guard }
    }
    fn tmp(&self) -> &Path {
        self.dir.path()
    }
    fn plugins(&self) -> std::path::PathBuf {
        self.dir.path().join("plugins")
    }
    fn place(&self, slug: &str, plugin_id: &str, version: &str) {
        let d = self.plugins().join(slug);
        fs::create_dir_all(&d).unwrap();
        fs::write(
            d.join("plugin.json"),
            format!(r#"{{"plugin_id":"{plugin_id}","version":"{version}","binary":"{slug}"}}"#),
        )
        .unwrap();
        fs::write(d.join(slug), b"#!/bin/sh\n").unwrap();
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        std::env::remove_var("VYNM_STATE_DIR");
        std::env::remove_var("VYNM_PLUGIN_DIR");
    }
}

#[test]
fn adopt_records_a_dev_entry_and_verify_tracks_changes() {
    let env = Env::new();
    env.place("speech", "speech", "0.1.0");
    let e = adopt(env.tmp(), "speech", false).unwrap();
    assert_eq!(e.source, DEV_SOURCE);
    assert_eq!(e.version, "0.1.0");
    let ledger = load_state(env.tmp());
    let rec = ledger.get("speech").unwrap();
    assert_eq!(
        verify_entry(rec, &env.plugins()),
        VerifyStatus::Dev { changed: false }
    );

    fs::write(
        env.plugins().join("speech/speech"),
        b"#!/bin/sh\necho rebuilt\n",
    )
    .unwrap();
    assert_eq!(
        verify_entry(rec, &env.plugins()),
        VerifyStatus::Dev { changed: true }
    );

    // re-adopt re-baselines without --force (it is already dev)
    adopt(env.tmp(), "speech", false).unwrap();
    let rec = load_state(env.tmp()).get("speech").cloned().unwrap();
    assert_eq!(
        verify_entry(&rec, &env.plugins()),
        VerifyStatus::Dev { changed: false }
    );
}

#[test]
fn adopt_refuses_store_entries_without_force_and_bad_trees() {
    let env = Env::new();
    env.place("notes", "notes", "0.2.1");
    record_install(
        env.tmp(),
        InstalledEntry {
            slug: "notes".into(),
            version: "0.2.1".into(),
            sha256: "abc".into(),
            installed_at: 1,
            source_url: "https://registry.example".into(),
            source: "official".into(),
            tree_sha256: Some("0".repeat(64)),
            previous: None,
        },
    )
    .unwrap();
    let err = adopt(env.tmp(), "notes", false).unwrap_err().to_string();
    assert!(err.contains("--force"), "{err}");
    assert_eq!(adopt(env.tmp(), "notes", true).unwrap().source, DEV_SOURCE);

    env.place("odd", "other-id", "0.1.0");
    let err = adopt(env.tmp(), "odd", false).unwrap_err().to_string();
    assert!(err.contains("plugin_id 'other-id'"), "{err}");

    let err = adopt(env.tmp(), "absent", false).unwrap_err().to_string();
    assert!(err.contains("no plugin at"), "{err}");
}
