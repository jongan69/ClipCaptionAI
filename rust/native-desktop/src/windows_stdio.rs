//! Explorer launches the desktop without a console. Keep redirected CLI
//! handles intact and never allocate a new console for a desktop session.
use std::{fs, os::windows::io::IntoRawHandle, path::PathBuf};
use windows_sys::Win32::{
    Foundation::INVALID_HANDLE_VALUE,
    System::Console::{
        AttachConsole, GetStdHandle, SetStdHandle, ATTACH_PARENT_PROCESS, STD_ERROR_HANDLE,
        STD_OUTPUT_HANDLE,
    },
    UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK},
};

pub(super) fn initialize(desktop: bool) {
    let missing = |stream| {
        // SAFETY: query only the standard output/error slots.
        let handle = unsafe { GetStdHandle(stream) };
        handle.is_null() || handle == INVALID_HANDLE_VALUE
    };
    if !desktop {
        if missing(STD_OUTPUT_HANDLE) && missing(STD_ERROR_HANDLE) {
            // SAFETY: attach only to the invoking command shell if it has a console.
            unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
        }
        return;
    }
    if !missing(STD_ERROR_HANDLE) {
        return;
    }
    let Some(base) = std::env::var_os("LOCALAPPDATA") else { return };
    let dir = PathBuf::from(base).join("ClipCaptionAI");
    if !clipcaptionai_native::analysis::is_local_path(&dir) || fs::create_dir_all(&dir).is_err() {
        return;
    }
    if let Ok(file) = fs::OpenOptions::new().create(true).append(true).open(dir.join("desktop.log")) {
        // SAFETY: the standard error slot must remain valid until process exit.
        // Windows closes the transferred handle when the process exits.
        use std::os::windows::io::AsRawHandle;
        if unsafe { SetStdHandle(STD_ERROR_HANDLE, file.as_raw_handle()) } != 0 {
            let _ = file.into_raw_handle();
        }
    }
}

pub(super) fn startup_error(error: &str) {
    let message: Vec<u16> = error.encode_utf16().chain(Some(0)).collect();
    let title: Vec<u16> = "ClipCaptionAI".encode_utf16().chain(Some(0)).collect();
    // SAFETY: both strings remain terminated and live throughout the modal call.
    unsafe {
        MessageBoxW(std::ptr::null_mut(), message.as_ptr(), title.as_ptr(), MB_OK | MB_ICONERROR);
    }
}
