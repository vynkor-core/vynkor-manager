//! §6.1 registry sources: one configured origin of plugin registries.
//!
//! V-04 constructs exactly one instance from today's single-source config
//! keys (`registry_url` / `marketplace_public_key` / `registry_cache_ttl_secs`
//! → [`official_source`] when unset); multi-source parsing is V-09. Every
//! fetch/verify function takes `&RegistrySource` instead of loose tuples, so
//! adding N sources later changes resolution logic, not signatures.

/// The built-in default source entry (D5): the pinned maintainer key and the
/// official registry URL live HERE and nowhere else — no other compiled-in
/// URL or key may exist in this crate (CI/test-enforced). An operator config
/// overrides any field by constructing a different source.
fn official_endpoint(os: &str, arch: &str) -> (&'static str, &'static str) {
    match (os, arch) {
        ("macos", "aarch64") => (
            "official-macos-aarch64",
            "https://dl.vynkor.win/macos/aarch64/registry.json",
        ),
        ("macos", "x86_64") => (
            "official-macos-x86_64",
            "https://dl.vynkor.win/macos/x86_64/registry.json",
        ),
        _ => ("official", "https://dl.vynkor.win/registry.json"),
    }
}

pub fn official_source() -> RegistrySource {
    let (name, url) = official_endpoint(std::env::consts::OS, std::env::consts::ARCH);
    RegistrySource {
        name: name.into(),
        // the R2 bucket's custom domain; the old pub-….r2.dev URL still
        // serves the same bucket, so configs written before keep working
        url: url.into(),
        public_key: Some(
            // offline maintainer key; rotate = re-sign entries + ship a new
            // default here. Private half never touches any repo.
            "6ee352d706eaf5b5114a1252fb76bb8a2bfbf177b0e4c8e9c21f73b9019083ee".into(),
        ),
        allow_unsigned: false,
        cache_ttl_secs: 3600,
        enabled: true,
    }
}

/// §6.1 — a named registry origin. `public_key: None` means "no signature
/// verification"; such a source must be explicitly opted in via
/// `allow_unsigned` when non-interactive (§7.3 gating).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegistrySource {
    /// Ledger/cache identity (`installed.json#source`, cache file name).
    pub name: String,
    pub url: String,
    pub public_key: Option<String>,
    /// D8/§7.3 consent knob: accept http:// URLs and unsigned content from
    /// this source in non-interactive runs.
    pub allow_unsigned: bool,
    pub cache_ttl_secs: u64,
    pub enabled: bool,
}

impl Default for RegistrySource {
    fn default() -> Self {
        official_source()
    }
}

#[test]
fn official_mac_registries_have_distinct_cache_and_ledger_names() {
    let linux = official_endpoint("linux", "x86_64");
    let arm = official_endpoint("macos", "aarch64");
    let intel = official_endpoint("macos", "x86_64");
    assert!(arm.1.ends_with("/macos/aarch64/registry.json"));
    assert!(intel.1.ends_with("/macos/x86_64/registry.json"));
    assert_ne!(arm.0, intel.0);
    assert_ne!(arm.0, linux.0);
}
