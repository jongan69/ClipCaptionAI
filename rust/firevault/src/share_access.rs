use std::{fs, path::Path, process::Command};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub fn rule(account: &str, directory: bool) -> Result<String> {
    if account.is_empty()
        || account.len() > 32
        || !account
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
    {
        return Err("Invalid sharing account".into());
    }
    let rights = if directory {
        "list,search,readattr,readextattr,readsecurity,directory_inherit"
    } else {
        "read,readattr,readextattr,readsecurity"
    };
    Ok(format!("user:{account} allow {rights}"))
}

pub fn apply(path: &Path, account: &str) -> Result<()> {
    if !cfg!(target_os = "macos") {
        return Err("Managed SMB permissions require macOS".into());
    }
    let metadata = fs::symlink_metadata(path)?;
    if metadata.file_type().is_symlink() {
        return Err("Share permission symlink rejected".into());
    }
    let output = Command::new("/bin/chmod")
        .arg("+a")
        .arg(rule(account, metadata.is_dir())?)
        .arg(path)
        .output()?;
    if !output.status.success() {
        return Err(format!(
            "Cannot grant sharing access: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )
        .into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn directory_rules_allow_traversal_but_media_is_read_only() {
        assert!(rule("rr", true).unwrap().contains("list,search,"));
        assert!(rule("rr", true).unwrap().contains("directory_inherit"));
        let file = rule("rr", false).unwrap();
        assert!(!file.contains("search"));
        assert!(!file.contains("write"));
        assert!(!file.contains("execute"));
    }
    #[test]
    fn account_cannot_inject_acl_rights() {
        for account in ["", "rr allow write", "rr:admin", "../rr"] {
            assert!(rule(account, true).is_err());
        }
    }
}
