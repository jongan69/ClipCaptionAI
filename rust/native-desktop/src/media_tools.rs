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
fn tool_command(path: PathBuf) -> Command {
    let mut command = Command::new(path);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW affects the console only. FFplay still creates
        // its SDL player window, and callers retain stdout/stderr capture.
        command.creation_flags(0x08000000);
    }
    command
}

pub fn command(name: &str) -> Command {
    let exe = std::env::current_exe().ok();
    let path = std::env::var_os("PATH");
    if let Some(tool) = resolve(exe.as_deref(), path.as_deref(), name) {
        return tool_command(tool);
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
    tool_command(absent)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(windows)]
    #[test]
    fn console_child_has_no_visible_window_and_keeps_both_pipes() {
        const CHILD: &str = "CLIPCAPTION_MEDIA_CHILD_TEST";
        if std::env::var_os(CHILD).is_some() {
            use windows_sys::Win32::{
                System::Console::GetConsoleWindow,
                UI::WindowsAndMessaging::IsWindowVisible,
            };
            // SAFETY: inspect only this test child's own console, without changing it.
            let hwnd = unsafe { GetConsoleWindow() };
            assert!(hwnd.is_null() || unsafe { IsWindowVisible(hwnd) } == 0);
            println!("child output");
            eprintln!("child diagnostic");
            return;
        }
        let out = tool_command(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "media_tools::tests::console_child_has_no_visible_window_and_keeps_both_pipes",
                "--nocapture",
            ])
            .env(CHILD, "1")
            .output()
            .unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        assert!(String::from_utf8_lossy(&out.stdout).contains("child output"));
        assert!(String::from_utf8_lossy(&out.stderr).contains("child diagnostic"));
    }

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
