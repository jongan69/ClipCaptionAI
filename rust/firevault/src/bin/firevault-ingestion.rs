use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Read, Write},
    path::PathBuf,
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Record {
    asset_id: String,
    identity: String,
    revision: u64,
    shoot: String,
    location: String,
    recorded_at: Option<String>,
    participants: Vec<String>,
    camera_profile: String,
    evidence: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    state: PathBuf,
    records: Option<Vec<Record>>,
}
#[derive(Default, Deserialize, Serialize)]
struct Store {
    version: u8,
    records: BTreeMap<String, Record>,
}
fn validate(r: &Record) -> Result<()> {
    if r.asset_id.len() != 32
        || !r.asset_id.bytes().all(|c| c.is_ascii_hexdigit())
        || r.identity.len() != 64
        || !r.identity.bytes().all(|c| c.is_ascii_hexdigit())
    {
        return Err("Invalid asset identity".into());
    }
    if r.shoot.trim().is_empty()
        || r.shoot.len() > 160
        || r.location.len() > 200
        || r.evidence.trim().is_empty()
        || r.evidence.len() > 500
        || r.participants.len() > 20
        || r.participants
            .iter()
            .any(|p| p.trim().is_empty() || p.len() > 80)
    {
        return Err("Supply a shoot, evidence and bounded metadata".into());
    }
    if let Some(date) = &r.recorded_at {
        chrono::DateTime::parse_from_rfc3339(date)?;
    }
    if ![
        "unknown",
        "rec709",
        "sony-slog3-sgamut3cine",
        "sony-slog3-sgamut3",
        "sony-slog2-sgamut",
        "sony-cine3",
        "sony-scinetone",
        "dji-dlog-m",
        "dji-dlog",
        "dji-dlog2",
        "hlg",
        "pq",
    ]
    .contains(&r.camera_profile.as_str())
    {
        return Err("Unsupported camera profile".into());
    }
    Ok(())
}
fn merge(store: &mut Store, records: Vec<Record>) -> Result<()> {
    if records.is_empty() || records.len() > 24 {
        return Err("Select 1–24 assets".into());
    }
    let mut seen = std::collections::BTreeSet::new();
    for r in &records {
        validate(r)?;
        if !seen.insert(&r.asset_id) {
            return Err("Duplicate asset in batch".into());
        }
        let revision = store.records.get(&r.asset_id).map_or(0, |old| old.revision);
        if r.revision != revision {
            return Err("Metadata changed on another device; reload".into());
        }
        if r.revision == u64::MAX {
            return Err("Revision overflow".into());
        }
    }
    for mut r in records {
        r.revision += 1;
        store.records.insert(r.asset_id.clone(), r);
    }
    Ok(())
}
struct Lock(PathBuf);
impl Drop for Lock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}
fn run() -> Result<()> {
    let mut text = String::new();
    io::stdin().take(65537).read_to_string(&mut text)?;
    if text.len() > 65536 {
        return Err("Request too large".into());
    }
    let input: Request = serde_json::from_str(&text)?;
    let lock_path = input.state.with_extension("lock");
    let _lock = if input.records.is_some() {
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&lock_path)
            .map_err(|_| "Ingestion metadata is locked; retry or inspect interrupted writer")?;
        Some(Lock(lock_path))
    } else {
        None
    };
    let mut store: Store = match fs::read(&input.state) {
        Ok(bytes) => serde_json::from_slice(&bytes)?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => Store {
            version: 1,
            ..Store::default()
        },
        Err(e) => return Err(e.into()),
    };
    if store.version != 1 {
        return Err("Unsupported ingestion record version".into());
    }
    for (id, r) in &store.records {
        validate(r)?;
        if id != &r.asset_id {
            return Err("Invalid record key".into());
        }
    }
    if let Some(records) = input.records {
        merge(&mut store, records)?;
        let temporary = input
            .state
            .with_extension(format!("{}.tmp", std::process::id()));
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)?;
        file.write_all(&serde_json::to_vec(&store)?)?;
        file.sync_all()?;
        fs::rename(&temporary, &input.state)?;
    }
    println!("{}", serde_json::to_string(&store)?);
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn record() -> Record {
        Record {
            asset_id: "a".repeat(32),
            identity: "b".repeat(64),
            revision: 0,
            shoot: "Utah".into(),
            location: String::new(),
            recorded_at: None,
            participants: vec!["Jude".into()],
            camera_profile: "unknown".into(),
            evidence: "Editor supplied shoot roster, not appearances".into(),
        }
    }
    #[test]
    fn revisions_and_batches_are_atomic() {
        let mut s = Store::default();
        merge(&mut s, vec![record()]).unwrap();
        let mut fresh = record();
        fresh.asset_id = "c".repeat(32);
        assert!(merge(&mut s, vec![fresh, record()]).is_err());
        assert_eq!(s.records.len(), 1);
        let mut updated = record();
        updated.revision = 1;
        merge(&mut s, vec![updated]).unwrap();
        assert_eq!(s.records[&"a".repeat(32)].revision, 2);
    }
    #[test]
    fn metadata_fails_closed() {
        let mut r = record();
        r.camera_profile = "guess-log".into();
        assert!(validate(&r).is_err());
        r = record();
        r.recorded_at = Some("yesterday".into());
        assert!(validate(&r).is_err());
        r = record();
        r.evidence.clear();
        assert!(validate(&r).is_err());
        assert!(merge(&mut Store::default(), vec![record(), record()]).is_err());
    }
}
