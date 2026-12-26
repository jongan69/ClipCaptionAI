//! Resolve one local media toolset from the portable executable layout,
//! then an absolute installed PATH entry. No machine environment changes.
use std::{
    path::{Path, PathBuf},
    process::Command,
};

fn filename(name: &str) -> String {
    assert!(
        matches!(name, "ffmpeg" | "ffprobe" | "ffplay"),
        "known media tool names only"
    );
    if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.into()
    }
}
fn bundle_dir(exe: &Path) -> Option<PathBuf> {
    let parent = exe.parent()?;
    [
        parent.join("bin"),
        parent.join("ffmpeg").join("bin"),
        parent.to_path_buf(),
    ]
    .into_iter()
    .find(|root| {
        ["ffmpeg", "ffprobe", "ffplay"]
            .iter()
            .all(|name| root.join(filename(name)).is_file())
    })
    .and_then(|root| root.canonicalize().ok())
    .filter(|root| crate::analysis::is_local_path(root))
}
fn resolve(exe: Option<&Path>, path: Option<&std::ffi::OsStr>, name: &str) -> Option<PathBuf> {
    let filename = filename(name);
    if let Some(dir) = exe.and_then(bundle_dir) {
        return Some(dir.join(&filename));
    }
    path.into_iter()
        .flat_map(std::env::split_paths)
        .filter(|dir| crate::analysis::is_local_path(dir))
        .map(|dir| dir.join(&filename))
        .filter(|candidate| candidate.is_file())
        .find_map(|p| {
            p.canonicalize()
                .ok()
                .filter(|p| crate::analysis::is_local_path(p))
        })
}
pub fn command(name: &str) -> Command {
    let exe = std::env::current_exe().ok();
    let path = std::env::var_os("PATH");
    if let Some(tool) = resolve(exe.as_deref(), path.as_deref(), name) {
        return Command::new(tool);
    }
    // A checked missing absolute path gives the caller a useful spawn error;
    // never fall back to an arbitrary working-directory executable.
    let name = filename(name);
    let absent = exe
        .and_then(|p| p.parent().map(|d| d.join("bin").join(name)))
        .unwrap_or_else(|| {
            PathBuf::from(if cfg!(windows) {
                "C:/ClipCaptionAI-missing-tool"
            } else {
                "/ClipCaptionAI-missing-tool"
            })
        });
    Command::new(absent)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn complete_bundle_beats_path_and_relative_paths_never_resolve() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let bin = root.join("bin");
        std::fs::create_dir(&bin).unwrap();
        let other = root.join("other");
        std::fs::create_dir(&other).unwrap();
        let exe = root.join("app");
        std::fs::write(other.join(filename("ffmpeg")), b"other").unwrap();
        std::fs::write(bin.join(filename("ffmpeg")), b"partial").unwrap();
        let search = std::env::join_paths([&other]).unwrap();
        assert_eq!(
            resolve(Some(&exe), Some(&search), "ffmpeg").unwrap(),
            other.join(filename("ffmpeg")).canonicalize().unwrap()
        );
        for name in ["ffprobe", "ffplay"] {
            std::fs::write(bin.join(filename(name)), b"fixture").unwrap();
        }
        assert_eq!(
            resolve(Some(&exe), None, "ffmpeg").unwrap(),
            bin.canonicalize().unwrap().join(filename("ffmpeg"))
        );
        assert!(resolve(None, Some(std::ffi::OsStr::new(".")), "ffmpeg").is_none());
    }
}
