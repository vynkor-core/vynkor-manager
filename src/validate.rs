use crate::error::VynmError;

/// ma-17: one shape gate shared by slugs and plugin ids — non-empty ASCII
/// `[A-Za-z0-9._-]`, bounded length, never a bare path component. callers
/// layer their own extras (reserved names like `kernel`, tighter limits);
/// duplicating the charset here is how the two validators drifted apart.
/// ported verbatim from the kernel's `utils/validate.rs` (security boundary).
pub fn validate_identifier(id: &str, max_len: usize) -> Result<(), VynmError> {
    if id.is_empty() {
        return Err(VynmError::InvalidInput("must not be empty".into()));
    }
    if id.len() > max_len {
        return Err(VynmError::InvalidInput(format!(
            "too long ({} bytes, max {max_len})",
            id.len()
        )));
    }
    if id == "." || id == ".." {
        return Err(VynmError::InvalidInput(
            "'.' and '..' are reserved path components".into(),
        ));
    }
    if !id
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    {
        return Err(VynmError::InvalidInput(
            "only ASCII letters, digits, '.', '-', '_' are allowed".into(),
        ));
    }
    Ok(())
}

/// Widest plugin id the kernel accepts: ids travel in the 32-byte frame
/// target field, so the kernel rejects anything longer at registration
/// (vynkor `src/plugins/registry.rs::validate_plugin_id`).
pub const MAX_PLUGIN_ID_LEN: usize = 32;

/// The kernel's registration rule for plugin ids, applied before anything
/// is scaffolded, packaged or installed: a plugin that passes `vynm` but
/// fails here would install fine and then never register.
pub fn validate_plugin_id(id: &str) -> Result<(), VynmError> {
    validate_identifier(id, MAX_PLUGIN_ID_LEN)?;
    if id == "kernel" {
        return Err(VynmError::InvalidInput(
            "'kernel' is reserved for the kernel's own frame target".into(),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plugin_id_matches_kernel_rules() {
        assert!(validate_plugin_id("weather").is_ok());
        assert!(validate_plugin_id(&"a".repeat(32)).is_ok());
        assert!(validate_plugin_id(&"a".repeat(33)).is_err());
        assert!(validate_plugin_id("kernel").is_err());
        assert!(validate_plugin_id("*").is_err());
        assert!(validate_plugin_id("../x").is_err());
    }
}
