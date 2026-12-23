use super::*;

fn write(p: &Path, s: &str) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, s).unwrap();
}

fn read(p: &Path) -> Option<String> {
    fs::read_to_string(p).ok()
}

struct Fx {
    _tmp: tempfile::TempDir,
    base: PathBuf,
    data: PathBuf,
    paths: DataPaths,
}

fn fx() -> Fx {
    let tmp = tempfile::tempdir().unwrap();
    let base = tmp.path().join("lib/plugins");
    let data = tmp.path().join("data");
    fs::create_dir_all(&base).unwrap();
    let paths = DataPaths::new(&data, "notes");
    Fx {
        _tmp: tmp,
        base,
        data,
        paths,
    }
}

#[test]
fn paths_follow_the_kernel_layout() {
    let p = DataPaths::new(Path::new("/d"), "notes");
    assert_eq!(p.plugin_dir, PathBuf::from("/d/plugins/notes"));
    assert_eq!(p.db_file, PathBuf::from("/d/plugins/database/notes.db"));
}

#[test]
fn rollback_restores_snapshot_and_keeps_newer_data_for_roll_forward() {
    let f = fx();
    write(&f.paths.plugin_dir.join("state.json"), "v1");
    write(&f.paths.plugin_dir.join("sub/x"), "x1");
    write(&f.paths.db_file, "db-v1");
    write(
        &PathBuf::from(format!("{}-wal", f.paths.db_file.display())),
        "wal-v1",
    );

    assert!(snapshot_with(&f.base, "notes", Some(f.data.clone())));

    // the new version migrates: rewrites, adds a file, checkpoints the wal
    write(&f.paths.plugin_dir.join("state.json"), "v2");
    write(&f.paths.plugin_dir.join("new"), "n");
    write(&f.paths.db_file, "db-v2");
    fs::remove_file(format!("{}-wal", f.paths.db_file.display())).unwrap();

    assert_eq!(
        swap_with(&f.base, "notes", Some(f.data.clone())).unwrap(),
        Restore::Restored
    );
    assert_eq!(
        read(&f.paths.plugin_dir.join("state.json")).as_deref(),
        Some("v1")
    );
    assert_eq!(
        read(&f.paths.plugin_dir.join("sub/x")).as_deref(),
        Some("x1")
    );
    assert!(
        !f.paths.plugin_dir.join("new").exists(),
        "files added after the snapshot go"
    );
    assert_eq!(read(&f.paths.db_file).as_deref(), Some("db-v1"));
    assert_eq!(
        read(&PathBuf::from(format!("{}-wal", f.paths.db_file.display()))).as_deref(),
        Some("wal-v1")
    );

    // second rollback = roll forward
    assert_eq!(
        swap_with(&f.base, "notes", Some(f.data.clone())).unwrap(),
        Restore::Restored
    );
    assert_eq!(
        read(&f.paths.plugin_dir.join("state.json")).as_deref(),
        Some("v2")
    );
    assert!(f.paths.plugin_dir.join("new").exists());
    assert_eq!(read(&f.paths.db_file).as_deref(), Some("db-v2"));
    assert!(!PathBuf::from(format!("{}-wal", f.paths.db_file.display())).exists());
}

#[test]
fn data_created_after_an_empty_snapshot_is_removed_on_rollback() {
    let f = fx();
    assert!(snapshot_with(&f.base, "notes", Some(f.data.clone())));
    write(&f.paths.db_file, "db-v2");
    assert_eq!(
        swap_with(&f.base, "notes", Some(f.data.clone())).unwrap(),
        Restore::Restored
    );
    assert!(!f.paths.db_file.exists());
    assert!(!f.paths.plugin_dir.exists());
}

#[test]
fn no_snapshot_and_database_plugin_are_left_alone() {
    let f = fx();
    write(&f.paths.db_file, "db");
    assert_eq!(
        swap_with(&f.base, "notes", Some(f.data.clone())).unwrap(),
        Restore::NoSnapshot
    );
    assert_eq!(
        swap_with(&f.base, "notes", None).unwrap(),
        Restore::NoSnapshot
    );
    assert!(!snapshot_with(&f.base, "database", Some(f.data.clone())));
    assert!(!snapshot_dir(&f.base, "database").exists());
    assert_eq!(
        swap_with(&f.base, "database", Some(f.data.clone())).unwrap(),
        Restore::Skipped
    );
    assert_eq!(read(&f.paths.db_file).as_deref(), Some("db"));
}

#[test]
fn snapshots_off_clears_a_stale_snapshot() {
    let f = fx();
    write(&snapshot_dir(&f.base, "notes").join("plugin/old"), "stale");
    assert!(!snapshot_with(&f.base, "notes", None));
    assert!(!snapshot_dir(&f.base, "notes").exists());
}
