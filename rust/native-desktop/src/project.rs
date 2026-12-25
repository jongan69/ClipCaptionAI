use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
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
#[derive(Clone, Debug)]
pub struct Project {
    pub source: PathBuf,
    pub source_sha256: String,
    pub selects: Vec<Select>,
    pub words: Vec<crate::analysis::Word>,
}

impl Project {
    pub fn new(source: &Path, selects: Vec<Select>) -> Result<Self, String> {
        let source = source
            .canonicalize()
            .map_err(|e| format!("Open source: {e}"))?;
        let source_sha256 = fingerprint(&source)?;
        let project = Self {
            source,
            source_sha256,
            selects,
            words: Vec::new(),
        };
        project.validate()?;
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
        let project = Self {
            source,
            source_sha256,
            selects,
            words,
        };
        project.validate()?;
        Ok(project)
    }

    /// Save a new snapshot beside an existing project directory.
    pub fn save(&self, path: &Path) -> Result<(), String> {
        self.validate()?;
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
        let value = serde_json::json!({
            "version": VERSION,
            "source": source,
            "source_sha256": self.source_sha256,
            "selects": selects,
            "words": self.words.iter().map(crate::analysis::Word::value).collect::<Vec<_>>(),
        });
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
        file.persist_noclobber(path)
            .map_err(|e| format!("Save project snapshot: {}", e.error))?;
        Ok(())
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

    pub fn verify_source(&self) -> Result<(), String> {
        self.check_fingerprint(&self.source)
    }

    pub fn relink(&mut self, replacement: &Path) -> Result<(), String> {
        let replacement = replacement
            .canonicalize()
            .map_err(|e| format!("Open replacement: {e}"))?;
        self.check_fingerprint(&replacement)?;
        self.source = replacement;
        Ok(())
    }

    fn check_fingerprint(&self, path: &Path) -> Result<(), String> {
        if fingerprint(path)? != self.source_sha256 {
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
    if !fs::metadata(path)
        .map_err(|e| format!("Open project: {e}"))?
        .is_file()
    {
        return Err("Choose a local project file.".into());
    }
    let mut data = Vec::new();
    File::open(path)
        .and_then(|file| file.take(MAX_PROJECT_BYTES + 1).read_to_end(&mut data))
        .map_err(|e| format!("Read project: {e}"))?;
    if data.len() as u64 > MAX_PROJECT_BYTES {
        return Err("Project exceeds 32 MiB.".into());
    }
    Ok(data)
}

fn fingerprint(path: &Path) -> Result<String, String> {
    if !fs::metadata(path)
        .map_err(|e| format!("Open source: {e}"))?
        .is_file()
    {
        return Err("Choose a regular source file.".into());
    }
    let mut source = File::open(path).map_err(|e| format!("Open source: {e}"))?;
    let before = source
        .metadata()
        .map_err(|e| format!("Inspect source: {e}"))?;
    let mut hash = Sha256::new();
    let bytes = std::io::copy(&mut source, &mut hash).map_err(|e| format!("Read source: {e}"))?;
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
