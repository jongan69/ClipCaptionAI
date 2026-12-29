/// Local-only, source-bound long-recording analysis. No remote inference or downloads.
pub mod acoustic_review;
pub mod podcast;
pub mod discovery;
pub mod review_list;
pub mod laughter;
pub mod reactions;
mod repetition;
pub use repetition::{review_hints, HINT_CONTEXT};
use crate::{media, project::Project};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};

const CHUNK_MS: u64 = 60_000;
const CONTEXT_MS: u64 = 1_500;
const MAX_RECORDING_MS: u64 = 12 * 60 * 60 * 1000;
const MAX_JSON: u64 = 8 * 1024 * 1024;
pub const MAX_WORDS: usize = 200_000;
const RECIPE: &str = "local-whisper-full-json-v1";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Model {
    Base,
    #[default]
    Small,
    Turbo,
}
impl Model {
    pub const ALL: [Self; 3] = [Self::Base, Self::Small, Self::Turbo];
    pub fn filename(self) -> &'static str {
        match self {
            Self::Base => "ggml-base.en-q5_1.bin",
            Self::Small => "ggml-small.en-q5_1.bin",
            Self::Turbo => "ggml-large-v3-turbo-q5_0.bin",
        }
    }
    pub fn sha256(self) -> &'static str {
        match self {
            Self::Base => "4baf70dd0d7c4247ba2b81fafd9c01005ac77c2f9ef064e00dcf195d0e2fdd2f",
            Self::Small => "bfdff4894dcb76bbf647d56263ea2a96645423f1669176f4844a1bf8e478ad30",
            Self::Turbo => "394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2",
        }
    }
    pub fn source(self) -> String {
        let revision = match self {
            Self::Base => "fb5ed9369c26eaf08392504d8446da431e0fffb9",
            Self::Small => "5359861c739e955e79d9a303bcbc70fb988958b1",
            Self::Turbo => "0b364b566045a405be7225ee1e415a073e04da77",
        };
        format!(
            "https://huggingface.co/ggerganov/whisper.cpp/resolve/{revision}/{}",
            self.filename()
        )
    }
    pub fn size(self) -> &'static str {
        match self {
            Self::Base => "60 MB",
            Self::Small => "190 MB",
            Self::Turbo => "574 MB",
        }
    }
    fn maximum_download_bytes(self) -> u64 {
        match self {
            Self::Base => 64_000_000,
            Self::Small => 210_000_000,
            Self::Turbo => 610_000_000,
        }
    }
    pub fn infer(path: &Path) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|m| path.file_name().and_then(|s| s.to_str()) == Some(m.filename()))
    }
}
impl std::fmt::Display for Model {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Base => "Base English (CPU, low memory)",
            Self::Small => "Small English (CPU fallback)",
            Self::Turbo => "Large-v3 Turbo (GPU candidate)",
        })
    }
}

#[derive(Debug, Clone)]
pub struct Hardware {
    pub logical_cpus: usize,
    pub ram_bytes: Option<u64>,
    pub gpu_vram_mib: Option<u64>,
    pub cache_free_bytes: Option<u64>,
}
impl Hardware {
    pub fn recommended(&self) -> Model {
        if self.gpu_vram_mib.is_some_and(|v| v >= 6 * 1024)
            && self.ram_bytes.is_some_and(|v| v >= 16 * 1024 * 1024 * 1024)
        {
            Model::Turbo
        } else if self.ram_bytes.is_some_and(|v| v >= 8 * 1024 * 1024 * 1024) {
            Model::Small
        } else {
            Model::Base
        }
    }
}
pub fn hardware() -> Hardware {
    let ram_bytes = memory_bytes();
    // Query capability metadata only; it does not prove this Whisper build has a GPU backend.
    let gpu_vram_mib = bounded_output(
        Command::new("nvidia-smi")
            .args(["--query-gpu=memory.total", "--format=csv,noheader,nounits"]),
        Duration::from_secs(2),
        &AtomicBool::new(false),
    )
    .ok()
    .and_then(|v| String::from_utf8(v).ok())
    .and_then(|s| s.lines().filter_map(|x| x.trim().parse::<u64>().ok()).max());
    Hardware {
        logical_cpus: thread::available_parallelism()
            .map(|v| v.get())
            .unwrap_or(1),
        ram_bytes,
        gpu_vram_mib,
        cache_free_bytes: disk_free(&default_cache()),
    }
}
#[cfg(target_os = "windows")]
fn memory_bytes() -> Option<u64> {
    #[repr(C)]
    struct Memory {
        len: u32,
        load: u32,
        total: u64,
        avail: u64,
        page_total: u64,
        page_avail: u64,
        virtual_total: u64,
        virtual_avail: u64,
        extended: u64,
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GlobalMemoryStatusEx(memory: *mut Memory) -> i32;
    }
    let mut m = Memory {
        len: std::mem::size_of::<Memory>() as u32,
        load: 0,
        total: 0,
        avail: 0,
        page_total: 0,
        page_avail: 0,
        virtual_total: 0,
        virtual_avail: 0,
        extended: 0,
    };
    // Documented Win32 structure, initialized with its exact size.
    (unsafe { GlobalMemoryStatusEx(&mut m) } != 0).then_some(m.total)
}
#[cfg(target_os = "linux")]
fn memory_bytes() -> Option<u64> {
    fs::read_to_string("/proc/meminfo")
        .ok()?
        .lines()
        .find(|l| l.starts_with("MemTotal:"))?
        .split_whitespace()
        .nth(1)?
        .parse::<u64>()
        .ok()?
        .checked_mul(1024)
}
#[cfg(target_os = "macos")]
fn memory_bytes() -> Option<u64> {
    String::from_utf8(
        bounded_output(
            Command::new("/usr/sbin/sysctl").args(["-n", "hw.memsize"]),
            Duration::from_secs(2),
            &AtomicBool::new(false),
        )
        .ok()?,
    )
    .ok()?
    .trim()
    .parse()
    .ok()
}
#[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
fn memory_bytes() -> Option<u64> {
    None
}

#[derive(Debug, Clone, PartialEq)]
pub struct Word {
    pub text: String,
    pub start_ms: u64,
    pub end_ms: u64,
    pub confidence: Option<f64>,
}
impl Word {
    pub fn value(&self) -> Value {
        json!({"text":self.text,"start_ms":self.start_ms,"end_ms":self.end_ms,"confidence":self.confidence})
    }
    pub fn from_value(v: &Value) -> Result<Self, String> {
        let w = Self {
            text: v["text"].as_str().ok_or("Missing word text")?.into(),
            start_ms: v["start_ms"].as_u64().ok_or("Missing word start")?,
            end_ms: v["end_ms"].as_u64().ok_or("Missing word end")?,
            confidence: if v["confidence"].is_null() {
                None
            } else {
                Some(v["confidence"].as_f64().ok_or("Invalid confidence")?)
            },
        };
        w.validate()?;
        Ok(w)
    }
    pub fn validate(&self) -> Result<(), String> {
        if self.text.trim().is_empty()
            || self.text.len() > 256
            || self.text.chars().any(char::is_control)
            || self.start_ms >= self.end_ms
            || self.end_ms > 604_800_000
            || self
                .confidence
                .is_some_and(|x| !x.is_finite() || !(0.0..=1.0).contains(&x))
        {
            return Err("Invalid editable word or timestamp".into());
        }
        Ok(())
    }
}
pub fn validate_words(words: &[Word]) -> Result<(), String> {
    if words.len() > MAX_WORDS {
        return Err("Transcript exceeds the bounded word count".into());
    }
    let mut previous = 0;
    for w in words {
        w.validate()?;
        if w.start_ms < previous {
            return Err("Word clock moves backwards".into());
        }
        previous = w.start_ms;
    }
    Ok(())
}
#[derive(Debug, Clone)]
pub struct Suggestion {
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
    pub score: u32,
    pub reason: String,
}
#[derive(Debug, Clone)]
pub struct Analysis {
    pub words: Vec<Word>,
    pub suggestions: Vec<Suggestion>,
    pub chunks: usize,
    pub resumed: usize,
}
#[derive(Debug, Clone)]
pub struct Setup {
    pub decoder: PathBuf,
    pub model: PathBuf,
    pub kind: Model,
    pub gpu: bool,
    pub cache: PathBuf,
    pub expected_decoder_sha256: Option<String>,
}

pub fn local_file(path: &Path) -> bool {
    is_local_path(path) && path.is_file()
}

impl Setup {
    pub fn file_summary(&self) -> String {
        let name = self.kind.filename();
        match (local_file(&self.decoder), local_file(&self.model)) {
            (true, true) => format!(
                "{} selected. Both files found. The app will check the model hash before transcription.",
                self.kind
            ),
            (true, false) => {
                format!("Decoder found. Choose a local {name} file or switch models in Setup.")
            }
            (false, true) => format!(
                "{} selected. Model file found. Choose a trusted local whisper-cli in Setup.",
                self.kind
            ),
            (false, false) => format!("Choose a trusted local whisper-cli and {name} in Setup."),
        }
    }
}

#[cfg(target_os = "windows")]
pub fn disk_free(path: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    extern "system" {
        fn GetDiskFreeSpaceExW(
            path: *const u16,
            available: *mut u64,
            total: *mut u64,
            free: *mut u64,
        ) -> i32;
    }
    let existing = path.ancestors().find(|p| p.is_dir())?;
    let wide: Vec<u16> = existing
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut available = 0;
    let mut total = 0;
    let mut free = 0;
    (unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut available, &mut total, &mut free) } != 0)
        .then_some(available)
}
#[cfg(not(target_os = "windows"))]
pub fn disk_free(path: &Path) -> Option<u64> {
    let existing = path.ancestors().find(|p| p.is_dir())?;
    let bytes = bounded_output(
        Command::new("df").arg("-Pk").arg(existing),
        Duration::from_secs(2),
        &AtomicBool::new(false),
    )
    .ok()?;
    String::from_utf8(bytes)
        .ok()?
        .lines()
        .last()?
        .split_whitespace()
        .nth(3)?
        .parse::<u64>()
        .ok()?
        .checked_mul(1024)
}
/// Reject Windows network paths and device namespaces for local analysis.
pub fn is_local_path(path: &Path) -> bool {
    #[cfg(windows)]
    {
        use std::path::{Component, Prefix};
        let Some(Component::Prefix(p)) = path.components().next() else {
            return false;
        };
        let drive = match p.kind() {
            Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) if path.is_absolute() => letter,
            _ => return false,
        };
        // Reject network-mapped drive letters before filesystem access.
        #[link(name = "kernel32")]
        extern "system" {
            fn GetDriveTypeW(root: *const u16) -> u32;
        }
        let root = [u16::from(drive), b':' as u16, 92, 0];
        matches!(unsafe { GetDriveTypeW(root.as_ptr()) }, 2 | 3 | 5 | 6)
    }
    #[cfg(not(windows))]
    {
        path.is_absolute()
    }
}
fn portable_root_for_exe(exe: &Path) -> Option<PathBuf> {
    exe.parent()
        .and_then(Path::parent)
        .map(|p| p.join("Whisper"))
}
fn portable_whisper_root() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()
        .and_then(|exe| portable_root_for_exe(&exe))
}
pub fn runtime_root() -> PathBuf {
    portable_whisper_root()
        .filter(|p| is_local_path(p) && p.is_dir())
        .unwrap_or_else(|| {
            default_cache()
                .parent()
                .expect("cache parent")
                .join("Whisper")
        })
}
pub fn discover_decoder() -> Option<PathBuf> {
    let name = if cfg!(windows) {
        "whisper-cli.exe"
    } else {
        "whisper-cli"
    };
    let root = runtime_root();
    let sibling = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join(name)));
    [
        root.join("runtime-b5907-cuda12.4")
            .join("Release")
            .join(name),
        root.join("runtime-b5907-cpu").join("Release").join(name),
    ]
    .into_iter()
    .chain(sibling)
    .chain(
        std::env::var_os("PATH")
            .into_iter()
            .flat_map(|p| std::env::split_paths(&p).collect::<Vec<_>>())
            .map(|p| p.join(name)),
    )
    .find(|p| is_local_path(p) && p.is_file())
    .and_then(|p| p.canonicalize().ok())
}
fn model_directories() -> Vec<PathBuf> {
    let mut dirs = vec![runtime_root().join("models")];
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            dirs.push(parent.join("models"));
        }
    }
    if let Some(parent) = default_cache().parent() {
        let dir = parent.join("models");
        if !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }
    dirs
}

fn model_in(kind: Model, dirs: &[PathBuf]) -> Option<PathBuf> {
    dirs.iter()
        .map(|dir| dir.join(kind.filename()))
        .find(|path| local_file(path))
}

/// An explicit model selection must never silently switch tiers.
pub fn discover_model(kind: Model) -> Option<PathBuf> {
    model_in(kind, &model_directories())
}

fn first_run_in(recommended: Model, dirs: &[PathBuf]) -> (Model, Option<PathBuf>) {
    // Prefer the recommended tier across all roots before considering a smaller one.
    let candidates: &[Model] = match recommended {
        Model::Turbo => &[Model::Turbo, Model::Small, Model::Base],
        Model::Small => &[Model::Small, Model::Base],
        Model::Base => &[Model::Base],
    };
    candidates
        .iter()
        .find_map(|&kind| model_in(kind, dirs).map(|path| (kind, Some(path))))
        .unwrap_or((recommended, None))
}

/// Probe filenames only. The model digest is checked before inference or saving.
pub fn first_run_model(recommended: Model) -> (Model, Option<PathBuf>) {
    first_run_in(recommended, &model_directories())
}

#[derive(Debug, Clone, Copy)]
pub struct RuntimeRelease {
    pub gpu: bool,
    pub bytes: u64,
    pub sha256: &'static str,
    pub url: &'static str,
    pub folder: &'static str,
}
pub fn runtime_release(gpu: bool) -> RuntimeRelease {
    if gpu {
        RuntimeRelease{gpu:true,bytes:735571214,sha256:"34f872ce724ca1ff0a4afca481853e5ee74250f8cb22153e499f953562846039",url:"https://github.com/ggml-org/whisper.cpp/releases/download/b5907/whisper-bin-win-cuda-12.4.0-x64.zip",folder:"runtime-b5907-cuda12.4"}
    } else {
        RuntimeRelease{gpu:false,bytes:9168428,sha256:"ecca07b277d943e9b9f4712856a144b857271a6b333104e511e1988e80db582b",url:"https://github.com/ggml-org/whisper.cpp/releases/download/b5907/whisper-bin-x64.zip",folder:"runtime-b5907-cpu"}
    }
}
fn download_static(
    url: &str,
    destination: &Path,
    maximum: u64,
    stop: &AtomicBool,
) -> Result<(), String> {
    #[cfg(windows)]
    let curl =
        PathBuf::from(std::env::var_os("SystemRoot").ok_or("Windows SystemRoot unavailable")?)
            .join("System32")
            .join("curl.exe");
    #[cfg(not(windows))]
    let curl = PathBuf::from("/usr/bin/curl");
    if !curl.is_file() {
        return Err(
            "System HTTPS download tool unavailable; install the verified asset manually.".into(),
        );
    }
    bounded_output(
        Command::new(curl)
            .args([
                "--fail",
                "--location",
                "--proto",
                "=https",
                "--proto-redir",
                "=https",
                "--silent",
                "--show-error",
                "--max-filesize",
                &maximum.to_string(),
                "--output",
            ])
            .arg(destination)
            .arg(url),
        Duration::from_secs(1200),
        stop,
    )?;
    Ok(())
}
/// Only the verified Windows x64 bundle, in a new app-owned local directory.
/// No installers executed, no PATH, registry or system configuration changes.
#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
pub fn provision_runtime(gpu: bool, root: &Path, stop: &AtomicBool) -> Result<PathBuf, String> {
    cancel(stop)?;
    if !is_local_path(root) {
        return Err("Choose a local Whisper installation folder.".into());
    }
    let release = runtime_release(gpu);
    let final_dir = root.join(release.folder);
    if final_dir.exists() {
        return Err("A runtime folder already exists. Use the discovered or select the existing local executable; no overwrite.".into());
    }
    if disk_free(root).is_none_or(|n| n < 4 * release.bytes + 1_073_741_824) {
        return Err("Insufficient verified disk space for runtime extraction.".into());
    }
    fs::create_dir_all(root).map_err(|e| e.to_string())?;
    let download = tempfile::tempdir_in(root).map_err(|e| e.to_string())?;
    let archive = download.path().join("official-runtime.zip");
    download_static(release.url, &archive, release.bytes, stop)?;
    if fs::metadata(&archive).map_err(|e| e.to_string())?.len() != release.bytes
        || digest_file(&archive, stop)? != release.sha256
    {
        return Err("Runtime package does not match the exact official byte pin.".into());
    }
    let tar =
        PathBuf::from(std::env::var_os("SystemRoot").ok_or("Windows SystemRoot unavailable")?)
            .join("System32")
            .join("tar.exe");
    if !tar.is_file() {
        return Err(
            "Windows archive extractor unavailable. Select the verified runtime manually.".into(),
        );
    }
    let listed = String::from_utf8(bounded_output(
        Command::new(&tar).arg("-tf").arg(&archive),
        Duration::from_secs(30),
        stop,
    )?)
    .map_err(|e| e.to_string())?;
    let mut members = std::collections::BTreeSet::new();
    for name in listed.lines() {
        let name = name.trim_end_matches('/');
        if name.is_empty()
            || name
                .chars()
                .any(|c| c.is_control() || c as u32 == 92 || c == ':')
            || Path::new(name)
                .components()
                .any(|c| !matches!(c, std::path::Component::Normal(_)))
            || !members.insert(name.to_ascii_lowercase())
        {
            return Err("Unexpected archive entry; nothing installed.".into());
        }
    }
    if members.len() > 256 || !members.contains("release/whisper-cli.exe") {
        return Err("Runtime archive structure differs from the pinned release.".into());
    }
    let types = String::from_utf8(bounded_output(
        Command::new(&tar).arg("-tvf").arg(&archive),
        Duration::from_secs(30),
        stop,
    )?)
    .map_err(|e| e.to_string())?;
    if types
        .lines()
        .filter(|l| !l.is_empty())
        .any(|l| !l.starts_with(['-', 'd']))
    {
        return Err("Archive contains special or linked entries; refusing extraction.".into());
    }
    let extracted = tempfile::tempdir_in(root).map_err(|e| e.to_string())?;
    bounded_output(
        Command::new(&tar)
            .arg("-xf")
            .arg(&archive)
            .arg("-C")
            .arg(extracted.path()),
        Duration::from_secs(120),
        stop,
    )?;
    let cli = extracted.path().join("Release").join("whisper-cli.exe");
    if !cli.is_file() {
        return Err("Exact local CLI is missing after verified extraction.".into());
    }
    cancel(stop)?;
    if final_dir.exists() {
        return Err("Runtime folder appeared during setup; no overwrite.".into());
    }
    fs::rename(extracted.path(), &final_dir)
        .map_err(|e| format!("Install verified runtime: {e}"))?;
    Ok(final_dir.join("Release").join("whisper-cli.exe"))
}
#[cfg(not(all(target_os = "windows", target_arch = "x86_64")))]
pub fn provision_runtime(_: bool, _: &Path, _: &AtomicBool) -> Result<PathBuf, String> {
    Err("This platform needs the official local Whisper runtime selected manually.".into())
}
/// Invoked only by an explicit user setup action. This downloads static
/// official model weights, never sends media or calls remote inference.
pub fn provision_model(
    kind: Model,
    destination: &Path,
    stop: &AtomicBool,
) -> Result<PathBuf, String> {
    cancel(stop)?;
    if !is_local_path(destination)
        || destination.file_name().and_then(|v| v.to_str()) != Some(kind.filename())
    {
        return Err("Choose a local destination using the official model filename.".into());
    }
    if destination.exists() {
        if digest_file(destination, stop)? == kind.sha256() {
            return Ok(destination.to_path_buf());
        }
        return Err(
            "A different file already exists at this model location. Choose another folder.".into(),
        );
    }
    cancel(stop)?;
    let parent = destination.parent().ok_or("Missing model folder")?;
    if disk_free(parent).is_none_or(|n| n < kind.maximum_download_bytes() + 1_073_741_824) {
        return Err("Not enough verified space for model download and local work.".into());
    }
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let temporary = tempfile::tempdir_in(parent).map_err(|e| e.to_string())?;
    let partial = temporary.path().join(kind.filename());
    download_static(
        &kind.source(),
        &partial,
        kind.maximum_download_bytes(),
        stop,
    )?;
    if digest_file(&partial, stop)? != kind.sha256() {
        return Err(
            "Downloaded model SHA-256 did not match the official pin; file not installed.".into(),
        );
    }
    cancel(stop)?;
    File::open(&partial)
        .and_then(|f| f.sync_all())
        .map_err(|e| e.to_string())?;
    fs::hard_link(&partial, destination)
        .map_err(|e| format!("Install model without overwrite: {e}"))?;
    Ok(destination.to_path_buf())
}
pub fn default_cache() -> PathBuf {
    if let Some(portable) = portable_whisper_root().filter(|p| is_local_path(p) && p.is_dir()) {
        return portable.join("cache");
    }
    let root = std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    root.join("ClipCaptionAI").join("local-analysis-v1")
}
fn setup_file() -> PathBuf {
    default_cache()
        .parent()
        .expect("cache has parent")
        .join("whisper-setup.json")
}
/// Single explicit guided-setup action. Reuse installed assets where present;
/// only missing official static files are downloaded. The configured executable
/// must expose the local Whisper CLI contract before its fingerprint is saved.
pub fn provision_setup(mut setup: Setup, stop: &AtomicBool) -> Result<Setup, String> {
    cancel(stop)?;
    if !is_local_path(&setup.decoder) || !setup.decoder.is_file() {
        setup.decoder = match discover_decoder() {
            Some(p) => p,
            None => provision_runtime(setup.gpu, &runtime_root(), stop)?,
        };
    }
    if !is_local_path(&setup.model) || !setup.model.is_file() {
        setup.model = match discover_model(setup.kind) {
            Some(p) => p,
            None => {
                let path = if is_local_path(&setup.model)
                    && setup.model.file_name().and_then(|v| v.to_str())
                        == Some(setup.kind.filename())
                {
                    setup.model.clone()
                } else {
                    runtime_root().join("models").join(setup.kind.filename())
                };
                provision_model(setup.kind, &path, stop)?
            }
        };
    }
    let digest = remember_setup(&setup, stop)?;
    setup.expected_decoder_sha256 = Some(digest);
    Ok(setup)
}
pub fn load_setup() -> Option<Setup> {
    load_setup_at(&setup_file())
}

/// Read only an explicitly selected local ClipCaptionAI setup. This function
/// never starts the decoder, writes settings or provisions missing assets.
pub fn load_setup_at(path: &Path) -> Option<Setup> {
    if !is_local_path(path) || path.file_name()? != "whisper-setup.json" {
        return None;
    }
    let meta = path.symlink_metadata().ok()?;
    if !meta.is_file() || meta.len() > 128 * 1024 || !is_local_path(&path.canonicalize().ok()?) {
        return None;
    }
    let v = read_json(path).ok()?;
    if v["version"] != 1 {
        return None;
    }
    let decoder = PathBuf::from(v["decoder"].as_str()?);
    let model = PathBuf::from(v["model"].as_str()?);
    let cache = PathBuf::from(v["cache"].as_str()?);
    let kind = Model::infer(&model)?;
    let h = v["decoder_sha256"].as_str()?;
    if h.len() != 64
        || !h.bytes().all(|b| b.is_ascii_hexdigit())
        || !is_local_path(&decoder)
        || !is_local_path(&model)
        || !is_local_path(&cache)
        || v["model_sha256"] != kind.sha256()
    {
        return None;
    }
    Some(Setup {
        decoder,
        model,
        kind,
        gpu: v["gpu"].as_bool()?,
        cache,
        expected_decoder_sha256: Some(h.to_owned()),
    })
}
pub fn remember_setup(setup: &Setup, stop: &AtomicBool) -> Result<String, String> {
    if !is_local_path(&setup.decoder)
        || !is_local_path(&setup.model)
        || !is_local_path(&setup.cache)
    {
        return Err("Choose absolute local paths.".into());
    }
    let h = digest_file(&setup.decoder, stop)?;
    if digest_file(&setup.model, stop)? != setup.kind.sha256() {
        return Err("Model SHA-256 mismatch; setup not saved.".into());
    }
    let (out, err) = bounded_capture(
        Command::new(&setup.decoder).arg("--help"),
        Duration::from_secs(20),
        stop,
    )?;
    let help = [String::from_utf8_lossy(&out), String::from_utf8_lossy(&err)].concat();
    if !help.contains("--output-json-full")
        || !help.contains("--split-on-word")
        || !help.contains("--no-gpu")
    {
        return Err("Local runtime does not expose the required Whisper CLI capabilities.".into());
    }
    cancel(stop)?;
    let path = setup_file();
    let parent = path.parent().ok_or("Settings path missing")?;
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let mut temp = tempfile::NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
    serde_json::to_writer(&mut temp,&json!({"version":1,"decoder":setup.decoder,"decoder_sha256":h,"model":setup.model,"model_sha256":setup.kind.sha256(),"gpu":setup.gpu,"cache":setup.cache})).map_err(|e|e.to_string())?;
    temp.as_file().sync_all().map_err(|e| e.to_string())?;
    temp.persist(path).map_err(|e| e.error.to_string())?;
    Ok(h)
}
fn cancel(stop: &AtomicBool) -> Result<(), String> {
    if stop.load(Ordering::Relaxed) {
        Err("Analysis cancelled. Completed chunks are kept for resume.".into())
    } else {
        Ok(())
    }
}
pub(crate) fn digest_file(path: &Path, stop: &AtomicBool) -> Result<String, String> {
    let mut f = File::open(path).map_err(|e| format!("Open local file: {e}"))?;
    let pre = f.metadata().map_err(|e| e.to_string())?;
    if !pre.is_file() {
        return Err("Choose a regular local file.".into());
    }
    let mut hasher = Sha256::new();
    let mut buf = vec![0; 1024 * 1024];
    let mut size = 0;
    loop {
        cancel(stop)?;
        let n = f.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        size += n as u64;
    }
    let post = f.metadata().map_err(|e| e.to_string())?;
    if size != pre.len() || pre.len() != post.len() || pre.modified().ok() != post.modified().ok() {
        return Err("Local file changed during verification.".into());
    }
    Ok(format!("{:x}", hasher.finalize()))
}
fn read_json(path: &Path) -> Result<Value, String> {
    let mut data = Vec::new();
    File::open(path)
        .and_then(|f| f.take(MAX_JSON + 1).read_to_end(&mut data))
        .map_err(|e| e.to_string())?;
    if data.len() as u64 > MAX_JSON {
        return Err("Local decoder output exceeds the bound.".into());
    }
    serde_json::from_slice(&data).map_err(|e| format!("Read local JSON: {e}"))
}
fn persist(path: &Path, value: &Value) -> Result<(), String> {
    let mut temp =
        tempfile::NamedTempFile::new_in(path.parent().ok_or("Cache path has no parent")?)
            .map_err(|e| e.to_string())?;
    serde_json::to_writer(&mut temp, value).map_err(|e| e.to_string())?;
    temp.write_all(b"\n")
        .and_then(|_| temp.as_file().sync_all())
        .map_err(|e| e.to_string())?;
    temp.persist_noclobber(path)
        .map_err(|e| format!("Cache already changed or exists: {}", e.error))?;
    Ok(())
}
pub(crate) fn bounded_capture(
    command: &mut Command,
    timeout: Duration,
    stop: &AtomicBool,
) -> Result<(Vec<u8>, Vec<u8>), String> {
    cancel(stop)?;
    let out = tempfile::tempfile().map_err(|e| e.to_string())?;
    let err = tempfile::tempfile().map_err(|e| e.to_string())?;
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    let mut child = command
        .stdin(Stdio::null())
        .stdout(out.try_clone().map_err(|e| e.to_string())?)
        .stderr(err.try_clone().map_err(|e| e.to_string())?)
        .spawn()
        .map_err(|e| format!("Start local tool: {e}"))?;
    let began = Instant::now();
    loop {
        if stop.load(Ordering::Relaxed)
            || began.elapsed() > timeout
            || out.metadata().map(|m| m.len() > MAX_JSON).unwrap_or(true)
            || err.metadata().map(|m| m.len() > MAX_JSON).unwrap_or(true)
        {
            let _ = child.kill();
            let _ = child.wait();
            cancel(stop)?;
            return Err("Local tool timed out; completed chunks are kept.".into());
        }
        match child.try_wait() {
            Ok(Some(status)) => {
                if !status.success() {
                    return Err(format!(
                        "Local tool exited {status}; verify the installed engine and codec."
                    ));
                }
                break;
            }
            Ok(None) => thread::sleep(Duration::from_millis(100)),
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(e.to_string());
            }
        }
    }
    use std::io::{Seek, SeekFrom};
    fn read(mut file: File) -> Result<Vec<u8>, String> {
        file.seek(SeekFrom::Start(0)).map_err(|e| e.to_string())?;
        let mut data = Vec::new();
        file.take(MAX_JSON + 1)
            .read_to_end(&mut data)
            .map_err(|e| e.to_string())?;
        if data.len() as u64 > MAX_JSON {
            return Err("Local tool output exceeds bound".into());
        }
        Ok(data)
    }
    Ok((read(out)?, read(err)?))
}
fn bounded_output(
    command: &mut Command,
    timeout: Duration,
    stop: &AtomicBool,
) -> Result<Vec<u8>, String> {
    bounded_capture(command, timeout, stop).map(|(stdout, _)| stdout)
}
fn seconds(ms: u64) -> String {
    format!("{}.{:03}", ms / 1000, ms % 1000)
}
/// Whisper full JSON token timestamps (ms), joining tokenizer continuations.
pub fn parse_tokens(
    v: &Value,
    origin: u64,
    span: u64,
    owner_start: u64,
    owner_end: u64,
) -> Result<Vec<Word>, String> {
    let rows = v["transcription"]
        .as_array()
        .ok_or("Expected Whisper full JSON transcription")?;
    let mut local: Vec<Word> = Vec::new();
    let mut unclocked_speech = false;
    for row in rows {
        let tokens = row["tokens"]
            .as_array()
            .ok_or("Whisper output lacks timed tokens; use a compatible full JSON CLI.")?;
        for token in tokens {
            let raw = token["text"].as_str().ok_or("Malformed Whisper token")?;
            let t = raw.trim();
            if t.is_empty() || t.starts_with("<|") || t.starts_with('[') && t.ends_with(']') {
                continue;
            }
            let Some(start) = token["offsets"]["from"].as_u64() else {
                unclocked_speech |= t.chars().any(char::is_alphanumeric);
                continue;
            };
            let Some(end) = token["offsets"]["to"].as_u64() else {
                unclocked_speech |= t.chars().any(char::is_alphanumeric);
                continue;
            };
            if start >= span || end < start || end > span + 500 {
                continue;
            }
            let end = if end == start {
                row["offsets"]["to"]
                    .as_u64()
                    .filter(|e| *e > start && *e <= span)
                    .unwrap_or(start + 1)
            } else {
                end
            };
            let end = end.min(span);
            let confidence = token["p"].as_f64().filter(|p| {
                p.is_finite() && (0.0..=1.0).contains(p) && t.chars().any(char::is_alphanumeric)
            });
            if !raw.starts_with(char::is_whitespace) {
                if let Some(previous) = local.last_mut() {
                    if start.abs_diff(previous.end_ms.saturating_sub(origin)) <= 500
                        && previous.text.len() + t.len() <= 256
                    {
                        previous.text.push_str(t);
                        previous.end_ms = previous.end_ms.max(origin + end);
                        if let Some(p) = confidence {
                            previous.confidence = Some(previous.confidence.unwrap_or(1.0).min(p))
                        }
                        continue;
                    }
                }
            }
            let w = Word {
                text: t.into(),
                start_ms: origin + start,
                end_ms: origin + end,
                confidence,
            };
            w.validate()?;
            local.push(w);
        }
    }
    local.retain(|w| {
        !w.text.starts_with("<|") && !(w.text.starts_with('[') && w.text.ends_with(']'))
    });
    // Full JSON with real words but unavailable token clocks is not silence.
    if unclocked_speech && local.is_empty() {
        return Err("Decoder did not provide usable word timestamps.".into());
    }
    local.retain(|w| {
        let mid = w.start_ms + (w.end_ms - w.start_ms) / 2;
        mid >= owner_start && mid < owner_end
    });
    local.sort_by_key(|w| (w.start_ms, w.end_ms));
    validate_words(&local)?;
    Ok(local)
}
fn extract_audio(
    project: &Project,
    decode_start: u64,
    decode_end: u64,
    audio: &Path,
    stop: &AtomicBool,
) -> Result<(), String> {
    bounded_output(
        crate::media_tools::command("ffmpeg")
            .args(["-hide_banner", "-v", "error", "-nostdin", "-n"])
            .args(media::LOCAL_INPUT)
            .args(["-ss", &seconds(decode_start), "-i"])
            .arg(&project.source)
            .args([
                "-t",
                &seconds(decode_end - decode_start),
                "-map",
                "0:a:0",
                "-vn",
                "-ac",
                "1",
                "-ar",
                "16000",
                "-c:a",
                "pcm_s16le",
                "-threads",
                "1",
            ])
            .arg(audio),
        Duration::from_secs(120),
        stop,
    )?;
    Ok(())
}
fn decode_chunk(
    project: &Project,
    setup: &Setup,
    start: u64,
    end: u64,
    duration: u64,
    stop: &AtomicBool,
) -> Result<Vec<Word>, String> {
    let decode_start = start.saturating_sub(CONTEXT_MS);
    let decode_end = (end + CONTEXT_MS).min(duration);
    let temp = tempfile::tempdir().map_err(|e| e.to_string())?;
    let audio = temp.path().join("audio.wav");
    let prefix = temp.path().join("words");
    extract_audio(project, decode_start, decode_end, &audio, stop)?;
    let mut cli = Command::new(&setup.decoder);
    cli.arg("-m")
        .arg(&setup.model)
        .arg("-f")
        .arg(&audio)
        .args(["-l", "en", "-t", "4", "-ojf", "-ml", "1", "-sow", "-of"])
        .arg(&prefix);
    if !setup.gpu {
        cli.arg("-ng");
    }
    let (_stdout, stderr) = bounded_capture(&mut cli, Duration::from_secs(900), stop)?;
    for line in String::from_utf8_lossy(&stderr)
        .lines()
        .filter(|l| l.starts_with("ggml_cuda_init:") || l.starts_with("whisper_backend_init_gpu:"))
        .take(12)
    {
        eprintln!(
            "Local decoder backend: {}",
            line.chars().take(160).collect::<String>()
        );
    }
    parse_tokens(
        &read_json(&prefix.with_extension("json"))?,
        decode_start,
        decode_end - decode_start,
        start,
        end,
    )
}
/// Durable chunk records are immutable; cache identity includes source bytes,
/// exact model, decoder and recipe. No partial result is offered as complete.
pub fn analyze(
    project: &Project,
    setup: &Setup,
    stop: &AtomicBool,
    mut progress: impl FnMut(usize, usize),
) -> Result<Analysis, String> {
    cancel(stop)?;
    if !is_local_path(&project.source) {
        return Err("Choose a local source file, not a network path.".into());
    }
    if digest_file(&project.source, stop)? != project.source_sha256 {
        return Err("Source bytes changed; relink the original.".into());
    }
    if !is_local_path(&setup.decoder) || !is_local_path(&setup.model) {
        return Err("Select absolute local Whisper executable and model paths.".into());
    }
    let decoder_sha = digest_file(&setup.decoder, stop)?;
    if setup
        .expected_decoder_sha256
        .as_ref()
        .is_some_and(|h| h != &decoder_sha)
    {
        return Err(
            "Remembered local Whisper executable changed; verify and remember setup again.".into(),
        );
    }
    if !is_local_path(&setup.cache) {
        return Err("Choose an absolute local cache folder.".into());
    }
    if disk_free(&setup.cache).is_some_and(|v| v < 1_073_741_824) {
        return Err("Choose a cache volume with at least 1 GiB available.".into());
    }
    if digest_file(&setup.model, stop)? != setup.kind.sha256() {
        return Err("Model SHA-256 does not match the selected official local model. No inference performed.".into());
    }
    let ffmpeg_sha = ffmpeg_identity(stop)?;
    let result = run_chunks(
        project,
        &setup.cache,
        &decoder_sha,
        setup.kind.sha256(),
        setup.gpu,
        &ffmpeg_sha,
        stop,
        &mut progress,
        |start, end, duration| decode_chunk(project, setup, start, end, duration, stop),
    )?;
    if digest_file(&setup.model, stop)? != setup.kind.sha256()
        || digest_file(&setup.decoder, stop)? != decoder_sha
        || ffmpeg_identity(stop)? != ffmpeg_sha
    {
        return Err("Local tools changed before analysis completion.".into());
    }
    Ok(result)
}
fn ffmpeg_identity(stop: &AtomicBool) -> Result<String, String> {
    Ok(format!(
        "{:x}",
        Sha256::digest(bounded_output(
            crate::media_tools::command("ffmpeg").arg("-version"),
            Duration::from_secs(10),
            stop
        )?)
    ))
}
#[allow(clippy::too_many_arguments)]
fn run_chunks(
    project: &Project,
    cache: &Path,
    decoder_sha: &str,
    model_sha: &str,
    gpu: bool,
    ffmpeg_sha: &str,
    stop: &AtomicBool,
    mut progress: impl FnMut(usize, usize),
    mut decode: impl FnMut(u64, u64, u64) -> Result<Vec<Word>, String>,
) -> Result<Analysis, String> {
    let duration = media::probe(&project.source)?.duration_ms;
    if duration > MAX_RECORDING_MS {
        return Err("A recording up to 12 hours is supported in this local analysis pass.".into());
    }
    let chunks = duration.div_ceil(CHUNK_MS) as usize;
    let key = format!(
        "{:x}",
        Sha256::digest(format!(
            "{RECIPE}:{}:{decoder_sha}:{model_sha}:{gpu}:{duration}:{ffmpeg_sha}",
            project.source_sha256
        ))
    );
    let dir = cache.join(key);
    fs::create_dir_all(&dir).map_err(|e| format!("Prepare analysis cache: {e}"))?;
    let initial = fs::metadata(&project.source).map_err(|e| e.to_string())?;
    let mut words = Vec::new();
    let mut resumed = 0;
    for index in 0..chunks {
        cancel(stop)?;
        let start = index as u64 * CHUNK_MS;
        let end = (start + CHUNK_MS).min(duration);
        let path = dir.join(format!("chunk-{index:05}.json"));
        let header = json!({"recipe":RECIPE,"source":project.source_sha256,"decoder":decoder_sha,"model":model_sha,"gpu":gpu,"ffmpeg":ffmpeg_sha,"start_ms":start,"end_ms":end});
        let chunk = if path.exists() {
            resumed += 1;
            let value = read_json(&path)?;
            if value["identity"] != header {
                return Err("Cached chunk identity mismatch; do not reuse the cache.".into());
            }
            let bytes = serde_json::to_vec(&value["words"]).map_err(|e| e.to_string())?;
            if value["words_sha256"].as_str() != Some(&format!("{:x}", Sha256::digest(&bytes))) {
                return Err("Cached transcript bytes changed; do not reuse.".into());
            }
            let mut result = Vec::new();
            for row in value["words"].as_array().ok_or("Missing cached words")? {
                result.push(Word::from_value(row)?)
            }
            result
        } else {
            let result = decode(start, end, duration)?;
            cancel(stop)?;
            let current = fs::metadata(&project.source).map_err(|e| e.to_string())?;
            if initial.len() != current.len() || initial.modified().ok() != current.modified().ok()
            {
                return Err("Source changed during analysis; existing source-bound chunks are not completed.".into());
            }
            let payload = result.iter().map(Word::value).collect::<Vec<_>>();
            let payload_sha = format!(
                "{:x}",
                Sha256::digest(serde_json::to_vec(&payload).map_err(|e| e.to_string())?)
            );
            persist(
                &path,
                &json!({"identity":header,"words":payload,"words_sha256":payload_sha}),
            )?;
            result
        };
        validate_words(&chunk)?;
        if chunk.iter().any(|w| {
            let mid = w.start_ms + (w.end_ms - w.start_ms) / 2;
            mid < start || mid >= end || w.end_ms > duration
        }) {
            return Err("Chunk word clock outside the source range.".into());
        }
        if words.len() + chunk.len() > MAX_WORDS {
            return Err("Transcript exceeds bounded word count.".into());
        }
        words.extend(chunk);
        progress(index + 1, chunks);
    }
    cancel(stop)?;
    if !is_local_path(&project.source) {
        return Err("Choose a local source file, not a network path.".into());
    }
    if digest_file(&project.source, stop)? != project.source_sha256 {
        return Err("Source changed before analysis completion.".into());
    }
    words.sort_by_key(|w| (w.start_ms, w.end_ms));
    validate_words(&words)?;
    let suggestions = suggest(&words, duration);
    Ok(Analysis {
        words,
        suggestions,
        chunks,
        resumed,
    })
}
/// A review hint, not a correction or an assertion about the audio.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeamFlag {
    pub left: usize,
    pub right: usize,
    pub boundary_ms: u64,
}
fn midpoint(w: &Word) -> u64 {
    w.start_ms + w.end_ms.saturating_sub(w.start_ms) / 2
}
fn normalized_word(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}
pub fn seam_flags(words: &[Word]) -> Vec<SeamFlag> {
    let mut flags = Vec::new();
    for (i, pair) in words.windows(2).enumerate() {
        let (a, b) = (&pair[0], &pair[1]);
        let (ma, mb) = (midpoint(a), midpoint(b));
        let bucket = ma / CHUNK_MS;
        if mb / CHUNK_MS != bucket + 1 || mb.saturating_sub(ma) > 450 {
            continue;
        }
        let da = a.end_ms.saturating_sub(a.start_ms);
        let db = b.end_ms.saturating_sub(b.start_ms);
        let lo = a.start_ms.max(b.start_ms);
        let hi = a.end_ms.min(b.end_ms);
        let overlap = hi.saturating_sub(lo);
        if da.min(db) == 0
            || da.max(db) > 1200
            || overlap < 100
            || overlap * 100 < da.min(db) * 60
            || !a.confidence.is_some_and(|p| p >= 0.8)
            || !b.confidence.is_some_and(|p| p >= 0.8)
        {
            continue;
        }
        let normalized = normalized_word(&a.text);
        if normalized.is_empty() || normalized != normalized_word(&b.text) {
            continue;
        }
        // If another adjacent word competes for the same shared interval,
        // or the nearby sequence repeats the same word, leave this ambiguous.
        let ambiguous = i
            .checked_sub(1)
            .and_then(|j| words.get(j))
            .into_iter()
            .chain(words.get(i + 2))
            .any(|w| {
                (w.start_ms < hi && w.end_ms > lo)
                    || (midpoint(w).abs_diff(ma).min(midpoint(w).abs_diff(mb)) <= 450
                        && normalized_word(&w.text) == normalized)
            });
        if !ambiguous {
            flags.push(SeamFlag {
                left: i,
                right: i + 1,
                boundary_ms: (bucket + 1) * CHUNK_MS,
            });
        }
    }
    flags
}

/// All ranked candidates are retained; display pages and order are UI concerns.
pub fn suggestion_order(suggestions: &[Suggestion], chronological: bool) -> Vec<usize> {
    let mut order = (0..suggestions.len()).collect::<Vec<_>>();
    if chronological {
        order.sort_by_key(|&i| (suggestions[i].start_ms, suggestions[i].end_ms, i));
    } else {
        order.sort_by_key(|&i| {
            (
                std::cmp::Reverse(suggestions[i].score),
                suggestions[i].start_ms,
                i,
            )
        });
    }
    order
}

/// Transparent review suggestions, never a story/virality guarantee.
/// Sentence-bounded local speech density and question/reaction cues, with
/// context and overlap suppression. User can open, trim, label and reorder.
pub fn suggest(words: &[Word], duration: u64) -> Vec<Suggestion> {
    let mut candidates = Vec::new();
    let mut a = 0;
    while a < words.len() {
        let start = words[a].start_ms;
        let mut b = a;
        while b + 1 < words.len() && words[b + 1].end_ms - start <= 45_000 {
            if words[b].end_ms - start >= 15_000 && words[b].text.ends_with(['.', '!', '?']) {
                break;
            }
            if words[b + 1].start_ms.saturating_sub(words[b].end_ms) > 4_000 {
                break;
            }
            b += 1;
        }
        let end = words[b].end_ms.min(duration);
        if end.saturating_sub(start) >= 5_000 && b - a >= 7 {
            let selected = &words[a..=b];
            let text = selected
                .iter()
                .map(|w| w.text.as_str())
                .collect::<Vec<_>>()
                .join(" ");
            let (score, reason) = repetition::score(selected);
            candidates.push(Suggestion {
                start_ms: start.saturating_sub(500),
                end_ms: (end + 700).min(duration),
                text,
                score,
                reason,
            });
        }
        a = b + 1;
    }
    candidates.sort_by_key(|s| (std::cmp::Reverse(s.score), s.start_ms));
    candidates
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn seam_hints_ambiguous_and_real_repeats_remain_untouched() {
        let w = |text: &str, start_ms, end_ms, confidence| Word {
            text: text.into(),
            start_ms,
            end_ms,
            confidence,
        };
        let a = w("Hello!", 59_780, 60_180, Some(0.99));
        let b = w("hello", 59_940, 60_290, Some(0.97));
        let original = vec![a.clone(), b.clone()];
        assert_eq!(
            seam_flags(&original),
            vec![SeamFlag {
                left: 0,
                right: 1,
                boundary_ms: 60_000
            }]
        );
        assert_eq!(original, vec![a.clone(), b.clone()]);
        for other in [
            w("hello", 60_300, 60_500, Some(0.99)), // genuine disjoint repetition
            w("there", 59_940, 60_290, Some(0.99)), // other word
            w("hello", 59_940, 60_290, None),       // corrected/unqualified
            w("hello", 60_125, 60_400, Some(0.99)), // too little intersection
            w("hello", 59_940, 62_290, Some(0.99)), // implausible timing
        ] {
            assert!(seam_flags(&[a.clone(), other]).is_empty());
        }
        assert!(
            seam_flags(&[w("hello", 59_600, 59_850, Some(0.99)), a.clone(), b.clone()]).is_empty()
        );
        assert!(seam_flags(&[a, b, w("there", 60_000, 60_250, Some(0.99))]).is_empty());
    }
    #[test]
    fn all_candidates_available_and_ordered_without_hidden_cap() {
        let mut words = Vec::new();
        for k in 0..45 {
            for j in 0..10 {
                words.push(Word {
                    text: if j == 9 {
                        "end.".into()
                    } else {
                        "sample".into()
                    },
                    start_ms: k * 15_000 + j * 700,
                    end_ms: k * 15_000 + j * 700 + 500,
                    confidence: Some(0.9),
                });
            }
        }
        let candidates = suggest(&words, 700_000);
        assert_eq!(candidates.len(), 45);
        let chronological = suggestion_order(&candidates, true);
        assert_eq!(chronological.len(), 45);
        assert!(chronological
            .windows(2)
            .all(|p| candidates[p[0]].start_ms <= candidates[p[1]].start_ms));
        assert_eq!(
            suggestion_order(&candidates, false),
            (0..45).collect::<Vec<_>>()
        );
    }
    #[test]
    fn token_clock_and_overlap_ownership() {
        let v = json!({"transcription":[{"tokens":[{"text":" Hello","offsets":{"from":100,"to":400},"p":0.9},{"text":"!","offsets":{"from":400,"to":410}},{"text":" world","offsets":{"from":1900,"to":2300},"p":0.7}]}]});
        let w = parse_tokens(&v, 59_000, 4_000, 60_000, 63_000).unwrap();
        assert_eq!(w.len(), 1);
        assert_eq!(w[0].text, "world");
        assert_eq!(w[0].start_ms, 60_900);
        assert!(parse_tokens(&json!({"transcription":[{}]}), 0, 1000, 0, 1000).is_err());
    }
    #[test]
    fn chooser_and_ranked_context() {
        assert_eq!(
            Hardware {
                logical_cpus: 12,
                ram_bytes: Some(32 << 30),
                gpu_vram_mib: Some(8192),
                cache_free_bytes: None
            }
            .recommended(),
            Model::Turbo
        );
        assert_eq!(
            Hardware {
                logical_cpus: 4,
                ram_bytes: Some(4 << 30),
                gpu_vram_mib: None,
                cache_free_bytes: None
            }
            .recommended(),
            Model::Base
        );
        let words = (0..30)
            .map(|i| Word {
                text: if i == 29 {
                    "really?".into()
                } else {
                    "word".into()
                },
                start_ms: i * 650,
                end_ms: i * 650 + 500,
                confidence: Some(0.8),
            })
            .collect::<Vec<_>>();
        let s = suggest(&words, 30_000);
        assert_eq!(s.len(), 1);
        assert!(s[0].text.ends_with("really?"));
        assert!(s[0].end_ms <= 30_000);
    }
    #[test]
    fn first_run_prefers_tier_before_directory_and_steps_down_offline() {
        let tmp = tempfile::tempdir().unwrap();
        let dirs = [tmp.path().join("Whisper models"), tmp.path().join("app")];
        for dir in &dirs {
            fs::create_dir(dir).unwrap();
        }
        let base = dirs[0].join(Model::Base.filename());
        let small = dirs[1].join(Model::Small.filename());
        let turbo = dirs[1].join(Model::Turbo.filename());
        fs::write(&base, b"marker").unwrap();
        for suggested in Model::ALL {
            assert_eq!(first_run_in(suggested, &dirs), (Model::Base, Some(base.clone())));
        }
        assert_eq!(model_in(Model::Small, &dirs), None);
        fs::write(&small, b"marker").unwrap();
        assert_eq!(first_run_in(Model::Turbo, &dirs), (Model::Small, Some(small)));
        fs::write(&turbo, b"marker").unwrap();
        assert_eq!(first_run_in(Model::Turbo, &dirs), (Model::Turbo, Some(turbo)));
        let primary = dirs[0].join(Model::Turbo.filename());
        fs::write(&primary, b"marker").unwrap();
        assert_eq!(first_run_in(Model::Turbo, &dirs), (Model::Turbo, Some(primary)));
    }

    #[test]
    fn first_run_never_steps_up_or_treats_directories_as_files() {
        let tmp = tempfile::tempdir().unwrap();
        let dirs = [tmp.path().to_path_buf()];
        for suggested in Model::ALL {
            assert_eq!(first_run_in(suggested, &dirs), (suggested, None));
        }
        fs::create_dir(tmp.path().join(Model::Base.filename())).unwrap();
        fs::write(tmp.path().join(Model::Turbo.filename()), b"marker").unwrap();
        let unknown = Hardware {
            logical_cpus: 1,
            ram_bytes: None,
            gpu_vram_mib: Some(8192),
            cache_free_bytes: None,
        };
        assert_eq!(first_run_in(unknown.recommended(), &dirs), (Model::Base, None));
        assert_eq!(first_run_in(Model::Small, &dirs), (Model::Small, None));
    }

    #[test]
    fn model_mismatch_fails_before_decode() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("source.mp4");
        fs::write(&src, b"fixture not media").unwrap();
        let project = Project::new(&src, vec![]).unwrap();
        let decoder = tmp.path().join("whisper-cli.exe");
        fs::write(&decoder, b"not a decoder").unwrap();
        let model = tmp.path().join(Model::Small.filename());
        fs::write(&model, b"wrong").unwrap();
        let cache = tmp.path().join("cache");
        let s = Setup {
            decoder,
            model,
            kind: Model::Small,
            gpu: false,
            cache: cache.clone(),
            expected_decoder_sha256: None,
        };
        assert!(analyze(&project, &s, &AtomicBool::new(false), |_, _| {})
            .unwrap_err()
            .contains("Model SHA-256"));
        assert!(!cache.exists());
    }

    #[test]
    fn real_media_chunk_cache_cancel_resume_and_source_binding() {
        use std::cell::Cell;
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("source.mp4");
        let cache = temp.path().join("cache");
        let status = crate::media_tools::command("ffmpeg")
            .args([
                "-v",
                "error",
                "-nostdin",
                "-n",
                "-f",
                "lavfi",
                "-i",
                "color=c=blue:s=64x64:r=1",
                "-f",
                "lavfi",
                "-i",
                "anullsrc=r=16000:cl=mono",
                "-t",
                "65",
                "-c:v",
                "libx264",
                "-c:a",
                "aac",
                "-threads",
                "1",
            ])
            .arg(&source)
            .status()
            .expect("FFmpeg fixture");
        assert!(status.success());
        let project = Project::new(&source, vec![]).unwrap();
        let stop = AtomicBool::new(false);
        let calls = Cell::new(0);
        let decode = |start: u64, end: u64, duration: u64| {
            calls.set(calls.get() + 1);
            let file = temp.path().join(format!("fixture-{start}.wav"));
            extract_audio(
                &project,
                start.saturating_sub(CONTEXT_MS),
                (end + CONTEXT_MS).min(duration),
                &file,
                &stop,
            )?;
            assert!(fs::metadata(file).unwrap().len() > 44);
            // Test-only decoder fixture. Never a production or real speech claim.
            Ok(vec![Word {
                text: "fixture".into(),
                start_ms: start + 100,
                end_ms: start + 400,
                confidence: Some(0.9),
            }])
        };
        let err = run_chunks(
            &project,
            &cache,
            "decoder-fixture",
            "model-fixture",
            false,
            "ffmpeg-fixture",
            &stop,
            |n, _| {
                if n == 1 {
                    stop.store(true, Ordering::Relaxed)
                }
            },
            decode,
        )
        .unwrap_err();
        assert!(err.contains("cancelled"));
        assert_eq!(calls.get(), 1);
        stop.store(false, Ordering::Relaxed);
        let result = run_chunks(
            &project,
            &cache,
            "decoder-fixture",
            "model-fixture",
            false,
            "ffmpeg-fixture",
            &stop,
            |_, _| {},
            decode,
        )
        .unwrap();
        assert_eq!(result.chunks, 2);
        assert_eq!(result.resumed, 1);
        assert_eq!(calls.get(), 2);
        assert_eq!(result.words[1].start_ms, 60_100);
        // Edit of a cache payload is rejected, never silently promoted.
        let dir = fs::read_dir(&cache)
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        let chunk = dir.join("chunk-00000.json");
        let mut value = read_json(&chunk).unwrap();
        value["words"][0]["text"] = json!("tampered");
        fs::write(chunk, serde_json::to_vec(&value).unwrap()).unwrap();
        assert!(run_chunks(
            &project,
            &cache,
            "decoder-fixture",
            "model-fixture",
            false,
            "ffmpeg-fixture",
            &stop,
            |_, _| {},
            |_, _, _| panic!("corrupt cache should not decode")
        )
        .unwrap_err()
        .contains("changed"));
    }

    #[test]
    fn setup_cancel_and_existing_mismatch_never_download_or_overwrite() {
        let tmp = tempfile::tempdir().unwrap();
        let model = tmp.path().join("new").join(Model::Turbo.filename());
        let cancelled = AtomicBool::new(true);
        assert!(provision_model(Model::Turbo, &model, &cancelled)
            .unwrap_err()
            .contains("cancelled"));
        assert!(!model.parent().unwrap().exists());
        #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
        {
            let runtime = tmp.path().join("runtime");
            assert!(provision_runtime(true, &runtime, &cancelled)
                .unwrap_err()
                .contains("cancelled"));
            assert!(!runtime.exists());
        }
        let existing = tmp.path().join(Model::Turbo.filename());
        fs::write(&existing, b"do not overwrite").unwrap();
        assert!(
            provision_model(Model::Turbo, &existing, &AtomicBool::new(false))
                .unwrap_err()
                .contains("already exists")
        );
        assert_eq!(fs::read(existing).unwrap(), b"do not overwrite");
    }
    #[test]
    fn portable_path_is_relative_to_actual_app_shortcut_binary() {
        let folder = PathBuf::from("D:/ClipCaptionAI Desktop/app/clipcaptionai-native.exe");
        assert_eq!(
            portable_root_for_exe(&folder),
            Some(PathBuf::from("D:/ClipCaptionAI Desktop/Whisper"))
        );
    }
}
