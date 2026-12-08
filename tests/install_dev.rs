//! FND-05: `vynm install --dev <dir>` installs a local build through the
//! archive pipeline and records it as a dev install: verify says DEV, a
//! second install keeps the replaced tree for rollback. Own test binary, so
//! the env lock covers every test touching VYNM_STATE_DIR / VYNM_PLUGIN_DIR.
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use tempfile::{tempdir, TempDir};
use vynkor_manager::install_dev::{install_dev, plan};
use vynkor_manager::state::{load_state, DEV_SOURCE};
use vynkor_manager::verify::{verify_entry, VerifyStatus};

static ENV_LOCK: Mutex<()> = Mutex::new(());
const MB: u64 = 1024 * 1024;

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
    fn plugins(&self) -> PathBuf {
        self.dir.path().join("plugins")
    }
    /// A build dir as `cargo build` + plugin.json leave it, plus noise that
    /// must not be installed.
    fn build(&self, version: &str, body: &str) -> PathBuf {
        let d = self.dir.path().join("build");
        fs::create_dir_all(&d).unwrap();
        fs::write(
            d.join("plugin.json"),
            format!(
                r#"{{"plugin_id":"demo","version":"{version}","permissions":[],"binary":"demo","kernel_compatibility_range":{{"min":"0.1.0","max":"*"}}}}"#
            ),
        )
        .unwrap();
        let bin = d.join("demo");
        fs::write(&bin, body).unwrap();
        fs::set_permissions(&bin, fs::Permissions::from_mode(0o755)).unwrap();
        fs::write(d.join("notes.txt"), "not shipped").unwrap();
        d
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        std::env::remove_var("VYNM_STATE_DIR");
        std::env::remove_var("VYNM_PLUGIN_DIR");
    }
}

async fn run(env: &Env, dir: &Path) -> vynkor_manager::installer::InstalledPlugin {
    install_dev(env.tmp(), dir, 16 * MB, 16 * MB, 100, |_| Ok(()))
        .await
        .unwrap()
}

#[tokio::test]
async fn install_dev_records_a_dev_entry_and_keeps_the_previous_tree() {
    let env = Env::new();
    let dir = env.build("0.1.0", "#!/bin/sh\necho one\n");

    let p = plan(&dir).unwrap();
    assert_eq!(p.files, vec!["demo".to_string(), "plugin.json".to_string()]);

    let installed = run(&env, &dir).await;
    assert_eq!(installed.slug, "demo");
    let dest = env.plugins().join("demo");
    assert!(dest.join("demo").is_file());
    assert!(!dest.join("notes.txt").exists(), "only manifest files land");
    let meta = fs::metadata(dest.join("demo")).unwrap();
    assert_ne!(meta.permissions().mode() & 0o111, 0, "exec bit kept");

    let rec = load_state(env.tmp()).get("demo").cloned().unwrap();
    assert_eq!(rec.source, DEV_SOURCE);
    assert_eq!(
        rec.source_url,
        dir.canonicalize().unwrap().display().to_string()
    );
    assert_eq!(
        verify_entry(&rec, &env.plugins()),
        VerifyStatus::Dev { changed: false }
    );

    // rebuild + reinstall: new version, previous kept for rollback
    let dir = env.build("0.1.1", "#!/bin/sh\necho two\n");
    run(&env, &dir).await;
    let rec = load_state(env.tmp()).get("demo").cloned().unwrap();
    assert_eq!(rec.version, "0.1.1");
    assert_eq!(rec.source, DEV_SOURCE);
    assert_eq!(
        rec.previous.as_ref().map(|p| p.version.as_str()),
        Some("0.1.0")
    );

    // no staging zip left behind in the plugin dir
    let stray: Vec<_> = fs::read_dir(env.plugins())
        .unwrap()
        .filter_map(Result::ok)
        .filter(|e| e.file_name().to_string_lossy().ends_with(".zip"))
        .collect();
    assert!(stray.is_empty());
}

#[tokio::test]
async fn install_dev_refuses_a_dir_without_its_binary() {
    let env = Env::new();
    let dir = env.build("0.1.0", "x");
    fs::remove_file(dir.join("demo")).unwrap();
    let err = install_dev(env.tmp(), &dir, MB, MB, 100, |_| Ok(()))
        .await
        .unwrap_err();
    assert!(err.to_string().contains("'demo' not found"), "{err}");
    assert!(load_state(env.tmp()).get("demo").is_none());
}
