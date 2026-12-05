//! Compatibility core for FireVault. No publishing or network side effects.
pub mod share_access;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fs, io::Write, path::Path};

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
const MAX_SAFE_INTEGER: u64 = 9_007_199_254_740_991;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum Role {
    Unknown,
    Raw,
    Edit,
    Proxy,
}
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum Decision {
    Unreviewed,
    Shortlisted,
    ChangesRequested,
    Rejected,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ReviewInput {
    pub id: String,
    pub identity: String,
    pub revision: u64,
    pub role: Role,
    pub decision: Decision,
    pub notes: String,
}
impl ReviewInput {
    pub fn validate(&self) -> Result<()> {
        if !(32..=36).contains(&self.id.len())
            || !self
                .id
                .bytes()
                .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c) || c == b'-')
        {
            return Err("Choose an indexed asset.".into());
        }
        if self.identity.len() != 64
            || !self
                .identity
                .bytes()
                .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
        {
            return Err("Invalid source identity.".into());
        }
        if self.revision >= MAX_SAFE_INTEGER {
            return Err("Invalid revision.".into());
        }
        // JavaScript counts UTF-16 code units, not Unicode scalar values.
        if self.notes.encode_utf16().count() > 2000 {
            return Err("Notes exceed 2000 characters.".into());
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Record {
    #[serde(flatten)]
    pub input: ReviewInput,
    #[serde(rename = "updatedAt")]
    pub updated_at: DateTime<Utc>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ReviewState {
    pub version: u32,
    pub assets: BTreeMap<String, Record>,
}
impl Default for ReviewState {
    fn default() -> Self {
        Self {
            version: 1,
            assets: BTreeMap::new(),
        }
    }
}
impl ReviewState {
    pub fn load(file: &Path) -> Result<Self> {
        let bytes = match fs::read(file) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self::default());
            }
            Err(error) => return Err(error.into()),
        };
        let state: Self = serde_json::from_slice(&bytes)?;
        if state.version != 1 {
            return Err("Unsupported review state.".into());
        }
        for (id, record) in &state.assets {
            record.input.validate()?;
            if id != &record.input.id {
                return Err("Saved review ID mismatch.".into());
            }
        }
        Ok(state)
    }
    /// Caller must resolve current identity from the catalog, never from request metadata.
    /// One process owns the state file; &mut self serializes its commits.
    pub fn update(
        &mut self,
        file: &Path,
        input: ReviewInput,
        current_identity: &str,
    ) -> Result<Record> {
        input.validate()?;
        if input.identity != current_identity {
            return Err("Source changed. Reload before reviewing.".into());
        }
        let revision = self
            .assets
            .get(&input.id)
            .map_or(0, |row| row.input.revision);
        if input.revision != revision {
            return Err("Review changed on another device. Reload first.".into());
        }
        let record = Record {
            input: ReviewInput {
                revision: revision + 1,
                ..input
            },
            updated_at: Utc::now(),
        };
        let mut next = self.clone();
        next.assets.insert(record.input.id.clone(), record.clone());
        save_atomic(file, &serde_json::to_vec(&next)?)?;
        *self = next;
        Ok(record)
    }
    pub fn stale(&self, id: &str, current_identity: &str) -> bool {
        self.assets
            .get(id)
            .is_some_and(|row| row.input.identity != current_identity)
    }
}
fn save_atomic(file: &Path, bytes: &[u8]) -> Result<()> {
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_nanos();
    let temporary = file.with_extension(format!("{}.{}.tmp", std::process::id(), nonce));
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let result = (|| -> Result<()> {
        let mut output = options.open(&temporary)?;
        output.write_all(bytes)?;
        output.sync_all()?;
        fs::rename(&temporary, file)?;
        Ok(())
    })();
    if result.is_err() && temporary.exists() {
        fs::remove_file(&temporary)?;
    }
    result
}
/// Node identity compatibility for integer catalog timestamps and byte counts.
/// This is metadata identity, not a publication approval or media checksum.
pub fn identity(
    id: &str,
    bytes: Option<u64>,
    modified: Option<u64>,
    sha256: Option<&str>,
) -> Result<String> {
    if bytes.is_some_and(|n| n > MAX_SAFE_INTEGER) || modified.is_some_and(|n| n > MAX_SAFE_INTEGER)
    {
        return Err("Metadata exceeds JavaScript safe integer range.".into());
    }
    let json = serde_json::to_vec(&(id, bytes, modified, sha256))?;
    Ok(format!("{:x}", Sha256::digest(json)))
}

pub mod learning;
