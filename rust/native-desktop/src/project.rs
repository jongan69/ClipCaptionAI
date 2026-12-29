use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};

const VERSION: u64 = 1;
const MAX_PROJECT_BYTES: u64 = 32 * 1024 * 1024;
pub const MAX_SELECTS: usize = 200;
pub const MAX_CLIP_MS: u64 = 180_000;
const MAX_SOURCE_MS: u64 = 604_800_000;
const MAX_LABEL_BYTES: usize = 256;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Role {
    Aroll,
    Broll,
    #[default]
    Clip,
}

impl std::fmt::Display for Role {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Aroll => "A-roll",
            Self::Broll => "B-roll",
            Self::Clip => "Clip",
        })
    }
}

#[derive(Clone, Debug)]
pub struct Select {
    pub role: Role,
    pub label: String,
    pub start_ms: u64,
    pub end_ms: u64,
}

impl Select {
    pub fn new(label: String, role: Role, start_ms: u64, end_ms: u64) -> Result<Self, String> {
        let select = Self {
            role,
            label,
            start_ms,
            end_ms,
        };
        select.validate()?;
        Ok(select)
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.label.trim().is_empty()
            || self.label.len() > MAX_LABEL_BYTES
            || self.label.chars().any(char::is_control)
        {
            return Err(format!(
                "Each select needs a label of up to {MAX_LABEL_BYTES} bytes without control characters."
            ));
        }
        if self.start_ms >= self.end_ms
            || self.end_ms > MAX_SOURCE_MS
            || self.end_ms - self.start_ms > MAX_CLIP_MS
        {
            return Err("Each select requires an ordered range of up to three minutes.".into());
        }
        Ok(())
    }
}

fn validate_selects(selects: &[Select]) -> Result<(), String> {
    if selects.len() > MAX_SELECTS {
        return Err(format!("A project holds up to {MAX_SELECTS} selects."));
    }
    selects.iter().try_for_each(Select::validate)
}
/// In-memory preview identity established around an authoritative source hash.
/// Metadata drift blocks cheap preview. It is deliberately not a substitute
/// for SHA-256 verification on exports, persistence, or a newly opened snapshot.
#[derive(Clone, Debug, PartialEq, Eq)]
struct SourceStamp {
    path: PathBuf,
    len: u64,
    modified: std::time::SystemTime,
    created: Option<std::time::SystemTime>,
    #[cfg(unix)]
    dev_inode: (u64, u64),
}
impl SourceStamp {
    fn capture(path: &Path) -> Result<Self, String> {
        let path = crate::media::source_path(path)?;
        let meta = fs::metadata(&path).map_err(|e| format!("Inspect original source: {e}"))?;
        if !meta.is_file() {
            return Err("Source is not a regular file.".into());
        }
        #[cfg(unix)]
        use std::os::unix::fs::MetadataExt;
        Ok(Self {
            path,
            len: meta.len(),
            modified: meta.modified().map_err(|e| e.to_string())?,
            created: meta.created().ok(),
            #[cfg(unix)]
            dev_inode: (meta.dev(), meta.ino()),
        })
    }
}
#[derive(Clone, Debug)]
pub struct Project {
    pub source: PathBuf,
    pub source_sha256: String,
    pub selects: Vec<Select>,
    pub words: Vec<crate::analysis::Word>,
    source_stamp: Option<SourceStamp>,
    pub feedback: crate::feedback::Reviews,
}

impl Project {
    pub fn new(source: &Path, selects: Vec<Select>) -> Result<Self, String> {
        Self::new_with_progress(source, selects, |_| {})
    }

    pub fn new_with_progress(
        source: &Path, selects: Vec<Select>, mut progress: impl FnMut(u8),
    ) -> Result<Self, String> {
        let source = crate::media::source_path(source)?;
        let before = SourceStamp::capture(&source)?;
        let source_sha256 = fingerprint_with_progress(&source, &AtomicBool::new(false), &mut progress)?;
        let after = SourceStamp::capture(&source)?;
        if before != after {
            return Err("Source changed during initial verification.".into());
        }
        let project = Self {
            source,
            source_sha256,
            selects,
            words: Vec::new(),
            source_stamp: Some(after),
            feedback: Default::default(),
        };
        project.validate()?;
        progress(100);
        Ok(project)
    }

    /// Open a snapshot even when its original has moved, so it can be relinked.
    pub fn open(path: &Path) -> Result<Self, String> {
        let bytes = read_snapshot(path)?;
        let value: serde_json::Value =
            serde_json::from_slice(&bytes).map_err(|e| format!("Read project JSON: {e}"))?;
        if value["version"].as_u64() != Some(VERSION) {
            return Err("Unsupported project version.".into());
        }
        let source = PathBuf::from(
            value["source"]
                .as_str()
                .ok_or("Project source is missing.")?,
        );
        let source_sha256 = value["source_sha256"]
            .as_str()
            .ok_or("Project source fingerprint is missing.")?
            .to_owned();
        let rows = value["selects"]
            .as_array()
            .ok_or("Project selects are missing.")?;
        if rows.len() > MAX_SELECTS {
            return Err(format!("A project holds up to {MAX_SELECTS} selects."));
        }
        let mut selects = Vec::with_capacity(rows.len());
        for row in rows {
            selects.push(Select {
                role: match row["role"].as_str() {
                    Some("A-roll") => Role::Aroll,
                    Some("B-roll") => Role::Broll,
                    Some("Clip") => Role::Clip,
                    _ => return Err("Select role is invalid.".into()),
                },
                label: row["label"]
                    .as_str()
                    .ok_or("Select label is missing.")?
                    .to_owned(),
                start_ms: row["start_ms"].as_u64().ok_or("Select start is invalid.")?,
                end_ms: row["end_ms"].as_u64().ok_or("Select end is invalid.")?,
            });
        }
        let words = match value.get("words") {
            None => Vec::new(),
            Some(value) => value
                .as_array()
                .ok_or("Invalid project word clock")?
                .iter()
                .map(crate::analysis::Word::from_value)
                .collect::<Result<Vec<_>, _>>()?,
        };
        let feedback =
            crate::feedback::Reviews::parse(value.get("review_feedback"), &source_sha256)?;
        let project = Self {
            source,
            source_sha256,
            selects,
            words,
            source_stamp: None,
            feedback,
        };
        project.validate()?;
        Ok(project)
    }

    /// Save a new snapshot beside an existing project directory.
    pub fn save(&self, path: &Path) -> Result<(), String> {
        self.validate()?;
        if path.symlink_metadata().is_ok() {
            return Err("A snapshot already exists at that path. Choose a new revision.".into());
        }
        self.verify_preview_source()?;
        let directory = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let source = self
            .source
            .to_str()
            .ok_or("Source path is not valid Unicode.")?;
        let selects: Vec<_> = self
            .selects
            .iter()
            .map(|select| {
                serde_json::json!({
                    "label": select.label,
                    "role": select.role.to_string(),
                    "start_ms": select.start_ms,
                    "end_ms": select.end_ms,
                })
            })
            .collect();
        let mut value = serde_json::json!({
            "version": VERSION,
            "source": source,
            "source_sha256": self.source_sha256,
            "selects": selects,
            "words": self.words.iter().map(crate::analysis::Word::value).collect::<Vec<_>>(),
        });
        if !self.feedback.is_empty() {
            value["review_feedback"] = self.feedback.value(&self.source_sha256);
        }
        let mut file = tempfile::NamedTempFile::new_in(directory)
            .map_err(|e| format!("Prepare project save: {e}"))?;
        serde_json::to_writer_pretty(&mut file, &value)
            .map_err(|e| format!("Write project: {e}"))?;
        file.write_all(b"\n")
            .and_then(|()| file.as_file().sync_all())
            .map_err(|e| format!("Sync project: {e}"))?;
        if file.as_file().metadata().map_err(|e| e.to_string())?.len() > MAX_PROJECT_BYTES {
            return Err("Project exceeds 32 MiB.".into());
        }
        self.verify_preview_source()?;
        file.persist_noclobber(path)
            .map_err(|e| format!("Save project snapshot: {}", e.error))?;
        Ok(())
    }

    pub fn export_review_feedback(&self, path: &Path) -> Result<(), String> {
        self.verify_preview_source()?;
        self.feedback.export(&self.source_sha256, path)
    }

    pub fn replace_selects(&mut self, selects: Vec<Select>) -> Result<(), String> {
        validate_selects(&selects)?;
        self.selects = selects;
        Ok(())
    }

    pub fn replace_words(&mut self, words: Vec<crate::analysis::Word>) -> Result<(), String> {
        crate::analysis::validate_words(&words)?;
        self.words = words;
        Ok(())
    }

    /// Copy only the source identity for a read-only media worker. A scrub
    /// must not clone every word and annotation in a multi-hour recording.
    pub fn preview_identity(&self) -> Self {
        Self {
            source: self.source.clone(),
            source_sha256: self.source_sha256.clone(),
            source_stamp: self.source_stamp.clone(),
            selects: Vec::new(),
            words: Vec::new(),
            feedback: Default::default(),
        }
    }

    /// Fast preview only: verify same canonical path, size and timestamps.
    /// A reopened snapshot without this process-local stamp requires a full
    /// hash; any stamp drift requires explicit relink. Final export still hashes.
    pub fn verify_preview_source(&self) -> Result<(), String> {
        if let Some(expected) = &self.source_stamp {
            if SourceStamp::capture(&self.source)? != *expected {
                return Err(
                    "Original source changed. Relink the exact recording before preview.".into(),
                );
            }
            Ok(())
        } else {
            self.verify_source()
        }
    }

    /// Audio suggestions are session-only. Reuse the verified identity just
    /// like preview. Freshly read JSON has no stamp, so verify its source first.
    pub(crate) fn audio_scan_identity(
        &self,
        stop: &std::sync::atomic::AtomicBool,
    ) -> Result<Self, String> {
        let identity = self.preview_identity();
        if identity.source_stamp.is_some() {
            identity.verify_preview_source()?;
            Ok(identity)
        } else {
            identity.verified_preview_clone(stop)
        }
    }

    /// Establish one cancellable authoritative source hash and return a
    /// session-local stamp for read-only analysis/preview after that hash.
    pub(crate) fn verified_preview_clone(
        &self,
        stop: &std::sync::atomic::AtomicBool,
    ) -> Result<Self, String> {
        let before = SourceStamp::capture(&self.source)?;
        if crate::analysis::digest_file(&before.path, stop)? != self.source_sha256 {
            return Err("The source bytes differ from the saved project.".into());
        }
        let after = SourceStamp::capture(&self.source)?;
        if before != after {
            return Err("Source changed during verification.".into());
        }
        let mut checked = self.clone();
        checked.source = after.path.clone();
        checked.source_stamp = Some(after);
        Ok(checked)
    }

    pub fn verify_source(&self) -> Result<(), String> {
        self.verify_source_controlled(&AtomicBool::new(false), |_| {})
    }

    pub(crate) fn verify_source_controlled(
        &self,
        stop: &AtomicBool,
        progress: impl FnMut(u8),
    ) -> Result<(), String> {
        self.check_fingerprint(&self.source, stop, progress)
    }

    pub fn relink(&mut self, replacement: &Path) -> Result<(), String> {
        self.relink_with_progress(replacement, |_| {})
    }

    /// Report whole percentages of bytes hashed. Only emit 100 once the
    /// digest matches and both source stamps agree.
    pub fn relink_with_progress(
        &mut self,
        replacement: &Path,
        mut progress: impl FnMut(u8),
    ) -> Result<(), String> {
        let replacement = crate::media::source_path(replacement)?;
        let before = SourceStamp::capture(&replacement)?;
        self.check_fingerprint(&replacement, &AtomicBool::new(false), &mut progress)?;
        let after = SourceStamp::capture(&replacement)?;
        if before != after {
            return Err("Source changed while relinking.".into());
        }
        self.source = replacement;
        self.source_stamp = Some(after);
        progress(100);
        Ok(())
    }

    fn check_fingerprint(&self, path: &Path, stop: &AtomicBool, progress: impl FnMut(u8)) -> Result<(), String> {
        if fingerprint_with_progress(path, stop, progress)? != self.source_sha256 {
            return Err("The source bytes differ from the saved project.".into());
        }
        Ok(())
    }

    fn validate(&self) -> Result<(), String> {
        if !self.source.is_absolute() || self.source.as_os_str().len() > 4096 {
            return Err("The project requires an absolute source path.".into());
        }
        if self.source_sha256.len() != 64
            || !self
                .source_sha256
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        {
            return Err("The project source fingerprint is invalid.".into());
        }
        validate_selects(&self.selects)?;
        crate::analysis::validate_words(&self.words)
    }
}

fn read_snapshot(path: &Path) -> Result<Vec<u8>, String> {
    let path = crate::media::source_path(path)?;
    if !fs::metadata(&path)
        .map_err(|e| format!("Open project: {e}"))?
        .is_file()
    {
        return Err("Choose a local project file.".into());
    }
    let mut data = Vec::new();
    File::open(&path)
        .and_then(|file| file.take(MAX_PROJECT_BYTES + 1).read_to_end(&mut data))
        .map_err(|e| format!("Read project: {e}"))?;
    if data.len() as u64 > MAX_PROJECT_BYTES {
        return Err("Project exceeds 32 MiB.".into());
    }
    Ok(data)
}

fn fingerprint_with_progress(path: &Path, stop: &AtomicBool, mut progress: impl FnMut(u8)) -> Result<String, String> {
    crate::media::process::check(stop)?;
    let path = crate::media::source_path(path)?;
    if !fs::metadata(&path)
        .map_err(|e| format!("Open source: {e}"))?
        .is_file()
    {
        return Err("Choose a regular source file.".into());
    }
    let mut source = File::open(&path).map_err(|e| format!("Open source: {e}"))?;
    let before = source
        .metadata()
        .map_err(|e| format!("Inspect source: {e}"))?;
    let mut hash = Sha256::new();
    let mut buffer = vec![0; 1024 * 1024];
    let mut bytes = 0u64;
    let mut last = 0;
    progress(0);
    loop {
        crate::media::process::check(stop)?;
        let n = match source.read(&mut buffer) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(format!("Read source: {e}")),
        };
        hash.update(&buffer[..n]);
        bytes += n as u64;
        let percent = (100 * u128::from(bytes) / u128::from(before.len().max(1))).min(99) as u8;
        if percent > last {
            progress(percent);
            last = percent;
        }
    }
    let after = source
        .metadata()
        .map_err(|e| format!("Inspect source: {e}"))?;
    if bytes != before.len()
        || bytes != after.len()
        || before.modified().ok() != after.modified().ok()
    {
        return Err("The source changed while it was being read.".into());
    }
    Ok(format!("{:x}", hash.finalize()))
}

#[cfg(test)]
mod preview_identity_tests {
    use super::*;
    #[test]
    fn source_hash_checks_cancel_between_reads_and_never_claims_success() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("fixture.mp4");
        fs::write(&file, vec![42; 3 * 1024 * 1024]).unwrap();
        let project = Project::new(&file, Vec::new()).unwrap();
        let stop = AtomicBool::new(false);
        let mut progress = Vec::new();
        let result = project.verify_source_controlled(&stop, |percent| {
            progress.push(percent);
            if percent > 0 {
                stop.store(true, std::sync::atomic::Ordering::Relaxed);
            }
        });
        assert_eq!(result.unwrap_err(), "Cancelled.");
        assert_eq!(progress.len(), 2);
        assert!(progress[1] > 0 && progress[1] < 99);
        project.verify_source().unwrap();
    }

    #[test]
    fn open_progress_requires_every_byte_and_a_matching_digest() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("fixture.mp4");
        let mut data = vec![37u8; 3 * 1024 * 1024 + 7];
        fs::write(&file, &data).unwrap();
        let mut project = Project::new(&file, vec![]).unwrap();
        assert_eq!(project.source_sha256, format!("{:x}", Sha256::digest(&data)));
        let mut updates = Vec::new();
        project.relink_with_progress(&file, |p| updates.push(p)).unwrap();
        assert_eq!(updates.first(), Some(&0));
        assert_eq!(updates.last(), Some(&100));
        assert!(updates.len() > 2 && updates.windows(2).all(|p| p[0] < p[1]));

        let other = tmp.path().join("different.mp4");
        *data.last_mut().unwrap() ^= 1;
        fs::write(&other, &data).unwrap();
        updates.clear();
        let error = project.relink_with_progress(&other, |p| updates.push(p)).unwrap_err();
        assert!(error.contains("differ"));
        assert!(!updates.contains(&100));
        assert_eq!(project.source, file.canonicalize().unwrap());
        project.verify_preview_source().unwrap();
    }

    #[test]
    fn session_stamp_detects_source_change_and_snapshot_still_hashes() {
        let tmp = tempfile::tempdir().unwrap();
        let source = tmp.path().join("original.mp4");
        fs::write(&source, b"first").unwrap();
        let p = Project::new(&source, Vec::new()).unwrap();
        p.verify_preview_source().unwrap();
        let snapshot = tmp.path().join("project.json");
        p.save(&snapshot).unwrap();
        let reopened = Project::open(&snapshot).unwrap();
        assert!(reopened.source_stamp.is_none());
        reopened.verify_preview_source().unwrap();
        fs::write(&source, b"second content").unwrap();
        assert!(p.verify_preview_source().is_err());
        assert!(reopened.verify_preview_source().is_err());
        assert!(p.verify_source().is_err());
    }
}
