//! Exercise the packaged entry point without using a real model or user settings.
use clipcaptionai_native::analysis::Model;
use serde_json::json;
use std::{env::consts::EXE_SUFFIX, fs, process::Command};

#[test]
fn portable_first_run_is_read_only_and_respects_saved_paths() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    let app = root.join("Portable \u{e9}");
    let whisper = root.join("Whisper");
    let profile = root.join("Empty profile");
    fs::create_dir_all(app.join("models")).unwrap();
    fs::create_dir_all(&whisper).unwrap();
    fs::create_dir(&profile).unwrap();
    let exe = app.join(format!("clipcaptionai-native{EXE_SUFFIX}"));
    fs::copy(env!("CARGO_BIN_EXE_clipcaptionai-native"), &exe).unwrap();
    let probe = || {
        let out = Command::new(&exe)
            .current_dir(&profile)
            .env("LOCALAPPDATA", &profile)
            .env("HOME", &profile)
            .env("USERPROFILE", &profile)
            .env("APPDATA", &profile)
            .env("PATH", "")
            .arg("--local-setup")
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        String::from_utf8(out.stdout).unwrap()
    };

    let setup = whisper.join("whisper-setup.json");
    let base = app.join("models").join(Model::Base.filename());
    let decoder = app.join(format!("whisper-cli{EXE_SUFFIX}"));
    fs::write(&base, b"unverified marker").unwrap();
    fs::write(&decoder, b"never execute").unwrap();
    let first = probe();
    assert!(first.contains("Selected (first run): Base English"));
    assert!(first.contains("try GPU: false"));
    assert!(first.contains("Both files found"));
    assert!(!setup.exists());

    // A stale but well-formed saved setup must not be silently redirected to Base.
    let saved = json!({
        "version": 1, "decoder": decoder, "decoder_sha256": "a".repeat(64),
        "model": whisper.join(Model::Small.filename()), "model_sha256": Model::Small.sha256(),
        "gpu": true, "cache": profile.join("cache")
    }).to_string();
    fs::write(&setup, &saved).unwrap();
    let next = probe();
    assert!(next.contains("Selected (saved): Small English"));
    assert!(next.contains("try GPU: true"));
    assert!(next.contains("Decoder found. Choose a local ggml-small"));
    assert_eq!(fs::read_to_string(setup).unwrap(), saved);
    assert_eq!(fs::read(base).unwrap(), b"unverified marker");
    assert!(!profile.join("cache").exists());
}
