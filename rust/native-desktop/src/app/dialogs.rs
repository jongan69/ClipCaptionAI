//! Native user-initiated file choices. No shell commands or silent paths.
use std::path::{Path, PathBuf};
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Video,
    Project,
    ReviewList,
    LocalSetup,
    SaveProject,
    Relink,
    ExportFolder,
    PreviousPackage,
    CompanionFolder,
    CompanionReturn,
    ExportMp4,
    ExportOtio,
}
pub(super) const fn available() -> bool {
    cfg!(any(windows, target_os = "macos"))
}

/// Read only the fixed manifest. Never follow paths supplied by its entries.
pub(super) fn check_previous_package(path: &Path, source_sha256: &str) -> Result<(), String> {
    use clipcaptionai_native::analysis::is_local_path;
    use std::{fs::File, io::Read};

    const LIMIT: u64 = 2 * 1024 * 1024;
    let invalid = "Choose a previous Clips and captions folder containing selects.json.";
    if !is_local_path(path) || path.file_name().is_none() || path.to_str().is_none()
        || !path.symlink_metadata().is_ok_and(|m| m.is_dir())
        || !path.canonicalize().is_ok_and(|p| is_local_path(&p))
    {
        return Err(invalid.into());
    }
    let manifest = path.join("selects.json");
    if !manifest.symlink_metadata().is_ok_and(|m| m.is_file() && m.len() <= LIMIT) {
        return Err(invalid.into());
    }
    let mut bytes = Vec::new();
    File::open(manifest)
        .and_then(|f| f.take(LIMIT + 1).read_to_end(&mut bytes))
        .map_err(|e| format!("Read previous package manifest: {e}"))?;
    if bytes.len() as u64 > LIMIT {
        return Err(invalid.into());
    }
    let data: serde_json::Value = serde_json::from_slice(&bytes).map_err(|_| invalid)?;
    if data["version"] != 1 || !data["selects"].as_array().is_some_and(|items| {
        !items.is_empty() && items.iter().all(|item| {
            item["video"].as_str().is_some_and(|v| v.ends_with(".mp4") && !v.contains(['/', '\\']))
                && matches!((item["start_ms"].as_u64(), item["end_ms"].as_u64()), (Some(a), Some(b)) if a < b)
        })
    }) {
        return Err(invalid.into());
    }
    if data["source_sha256"].as_str() != Some(source_sha256) {
        return Err("Choose a package from the open recording.".into());
    }
    Ok(())
}

#[cfg(windows)]
pub(super) fn choose(kind: Kind, suggested: &Path) -> Result<Option<PathBuf>, String> {
    if matches!(kind, Kind::ExportFolder | Kind::CompanionFolder | Kind::PreviousPackage) {
        return folder(kind == Kind::PreviousPackage);
    }
    use std::{
        ffi::OsString,
        os::windows::ffi::{OsStrExt, OsStringExt},
    };
    use windows_sys::Win32::UI::Controls::Dialogs::*;
    let (label, pattern, ext, save) = match kind {
        Kind::Video | Kind::Relink => {
            ("Video recordings", "*.mp4;*.mov;*.mkv;*.webm", "mp4", false)
        }
        Kind::Project => ("ClipCaptionAI projects", "*.json", "json", false),
        Kind::LocalSetup => ("Trusted local speech setup", "whisper-setup.json", "json", false),
        Kind::ReviewList => ("ClipCaptionAI review list", "*.json", "json", false),
        Kind::CompanionReturn => ("Returned Companion timeline", "*.json", "json", false),
        Kind::SaveProject => ("ClipCaptionAI project snapshot", "*.json", "json", true),
        Kind::ExportMp4 => ("MP4 video", "*.mp4", "mp4", true),
        Kind::ExportOtio => ("Resolve timeline", "*.otio", "otio", true),
        Kind::ExportFolder | Kind::CompanionFolder | Kind::PreviousPackage => unreachable!(),
    };
    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }
    let filter: Vec<u16> = format!("{label}\0{pattern}\0All files\0*.*\0\0")
        .encode_utf16()
        .collect();
    let title = wide(label);
    let ext = wide(ext);
    let mut file = vec![0u16; 32768];
    if save {
        let suggested = if suggested.is_absolute() {
            suggested.as_os_str()
        } else {
            suggested.file_name().unwrap_or_default()
        };
        let initial = suggested.encode_wide().collect::<Vec<_>>();
        if initial.len() < file.len() {
            file[..initial.len()].copy_from_slice(&initial);
        }
    }
    let mut ofn = OPENFILENAMEW::default();
    ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
    ofn.lpstrFilter = filter.as_ptr();
    ofn.nFilterIndex = 1;
    ofn.lpstrFile = file.as_mut_ptr();
    ofn.nMaxFile = file.len() as u32;
    ofn.lpstrTitle = title.as_ptr();
    ofn.lpstrDefExt = ext.as_ptr();
    ofn.Flags = OFN_EXPLORER
        | OFN_ENABLESIZING
        | OFN_NOCHANGEDIR
        | OFN_DONTADDTORECENT
        | OFN_PATHMUSTEXIST
        | OFN_HIDEREADONLY;
    if !save {
        ofn.Flags |= OFN_FILEMUSTEXIST;
    }
    // Buffers remain alive for the synchronous Win32 call. No hooks or owner
    // window manipulation; launched only from an explicit button message.
    let success = unsafe {
        if save {
            GetSaveFileNameW(&mut ofn)
        } else {
            GetOpenFileNameW(&mut ofn)
        }
    };
    if success == 0 {
        let error = unsafe { CommDlgExtendedError() };
        return if error == 0 {
            Ok(None)
        } else {
            Err(format!(
                "Windows file picker could not open ({error}). Paste a local path instead."
            ))
        };
    }
    let end = file
        .iter()
        .position(|&c| c == 0)
        .ok_or("Invalid selected filename.")?;
    let path = PathBuf::from(OsString::from_wide(&file[..end]));
    if !clipcaptionai_native::analysis::is_local_path(&path) {
        return Err("Choose a local filesystem path, not a network or device path.".into());
    }
    Ok(Some(path))
}
#[cfg(windows)]
fn folder(previous: bool) -> Result<Option<PathBuf>, String> {
    use std::{ffi::OsString, os::windows::ffi::OsStringExt};
    use windows_sys::Win32::System::Com::{
        CoInitializeEx, CoTaskMemFree, CoUninitialize, COINIT_APARTMENTTHREADED,
    };
    use windows_sys::Win32::UI::Shell::{
        SHBrowseForFolderW, SHGetPathFromIDListEx, BIF_NEWDIALOGSTYLE, BIF_NONEWFOLDERBUTTON, BIF_RETURNONLYFSDIRS,
        BROWSEINFOW,
    };
    let hr = unsafe { CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32) };
    if hr < 0 {
        return Err("Windows folder picker unavailable. Paste a local folder path instead.".into());
    }
    struct Apartment;
    impl Drop for Apartment {
        fn drop(&mut self) {
            unsafe { CoUninitialize() }
        }
    }
    let _apartment = Apartment;
    let prompt = if previous {
        "Choose the previous package folder containing selects.json"
    } else {
        "Choose parent folder for new clip export"
    };
    let title: Vec<u16> = prompt.encode_utf16().chain(Some(0)).collect();
    let mut info = BROWSEINFOW::default();
    let mut display_name = [0u16; 260];
    info.pszDisplayName = display_name.as_mut_ptr();
    info.lpszTitle = title.as_ptr();
    info.ulFlags = BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE;
    if previous {
        info.ulFlags |= BIF_NONEWFOLDERBUTTON;
    }
    let selected = unsafe { SHBrowseForFolderW(&info) };
    if selected.is_null() {
        return Ok(None);
    }
    let mut buffer = vec![0u16; 32768];
    let result =
        unsafe { SHGetPathFromIDListEx(selected, buffer.as_mut_ptr(), buffer.len() as u32, 0) };
    unsafe {
        CoTaskMemFree(selected.cast());
    }
    if result == 0 {
        return Err("The selected folder has no local filesystem path.".into());
    }
    let len = buffer
        .iter()
        .position(|&c| c == 0)
        .ok_or("Invalid folder result.")?;
    let path = PathBuf::from(OsString::from_wide(&buffer[..len]));
    if !clipcaptionai_native::analysis::is_local_path(&path) || !path.is_dir() {
        return Err("Choose an existing local folder.".into());
    }
    Ok(Some(path))
}
#[cfg(target_os = "macos")]
pub(super) fn choose(kind: Kind, suggested: &Path) -> Result<Option<PathBuf>, String> {
    let (instruction, prompt) = match kind {
        Kind::Video | Kind::Relink => ("open", "Choose the original video"),
        Kind::Project => ("open", "Open a ClipCaptionAI project"),
        Kind::LocalSetup => ("review-list", "Choose your trusted whisper-setup.json"),
        Kind::ReviewList => ("review-list", "Open a ClipCaptionAI review list"),
        Kind::CompanionReturn => ("open", "Choose the returned Companion timeline"),
        Kind::PreviousPackage => ("folder", "Choose the previous package folder containing selects.json"),
        Kind::ExportFolder | Kind::CompanionFolder => ("folder", "Choose the destination folder"),
        Kind::SaveProject => ("save", "Save a project snapshot"),
        Kind::ExportMp4 => ("save", "Export an MP4"),
        Kind::ExportOtio => ("save", "Export a Resolve timeline"),
    };
    let filename = suggested
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("ClipCaptionAI");
    let script = r#"
on run argv
    set actionName to item 1 of argv
    set promptText to item 2 of argv
    try
        if actionName is "folder" then
            set picked to choose folder with prompt promptText
        else if actionName is "review-list" then
            set picked to choose file of type {"public.json"} with prompt promptText
        else if actionName is "save" then
            set picked to choose file name with prompt promptText default name (item 3 of argv)
        else
            set picked to choose file with prompt promptText
        end if
        return POSIX path of picked
    on error number -128
        return ""
    end try
end run
"#;
    let result = std::process::Command::new("/usr/bin/osascript")
        .args(["-e", script, instruction, prompt, filename])
        .output()
        .map_err(|e| format!("Open macOS file picker: {e}"))?;
    if !result.status.success() {
        return Err("macOS file picker failed. Paste an absolute local path instead.".into());
    }
    let output = String::from_utf8(result.stdout).map_err(|_| "Unreadable file picker path.")?;
    let path = output.strip_suffix('\n').unwrap_or(&output);
    if path.is_empty() {
        return Ok(None);
    }
    let path = PathBuf::from(path);
    if !clipcaptionai_native::analysis::is_local_path(&path) {
        return Err("Choose a local filesystem path.".into());
    }
    Ok(Some(path))
}
#[cfg(not(any(windows, target_os = "macos")))]
pub(super) fn choose(_: Kind, _: &Path) -> Result<Option<PathBuf>, String> {
    Err("Native picker not available on this platform; paste an absolute local path.".into())
}
#[cfg(windows)]
pub(super) fn open_folder(path: &Path) -> Result<(), String> {
    if !path.is_dir() || !clipcaptionai_native::analysis::is_local_path(path) {
        return Err("Output folder is missing or not local.".into());
    }
    let explorer = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .ok_or("Windows folder browser unavailable.")?
        .join("explorer.exe");
    std::process::Command::new(explorer)
        .arg(path)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}
#[cfg(target_os = "macos")]
pub(super) fn open_folder(path: &Path) -> Result<(), String> {
    if !path.is_dir() || !clipcaptionai_native::analysis::is_local_path(path) {
        return Err("Output folder is missing or not local.".into());
    }
    std::process::Command::new("/usr/bin/open")
        .arg(path)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}
#[cfg(not(any(windows, target_os = "macos")))]
pub(super) fn open_folder(_: &Path) -> Result<(), String> {
    Err("Open the displayed output folder from your file manager.".into())
}
