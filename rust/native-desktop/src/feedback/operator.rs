//! Private operator feedback, independent of project revisions and media exports.
//! Existing project reviews are a one-time, unverified seed. The sidecar becomes
//! authoritative on first commit so clearing a legacy review survives a restart.
use super::{Review, Reviews, MAX_REVIEWS, MAX_SOURCE_MS};
use crate::analysis::is_local_path;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{ErrorKind, Read, Write},
    path::{Path, PathBuf},
};

pub type Span = (u64, u64);
const HISTORY: usize = 20;
const LIMIT: u64 = 4 * 1024 * 1024;
const INVALID: &str = "Invalid review data. Existing feedback was left intact.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cursor {
    pub target: Span,
    pub podcast: bool,
    pub tight: bool,
    pub all: bool,
    pub chronological: bool,
}

impl Cursor {
    fn validate(self, duration: u64) -> Result<(), String> {
        if !Review::valid_interval(self.target) || self.target.1 > duration {
            return Err("Review target lies outside the recording.".into());
        }
        Ok(())
    }

    fn value(self) -> Value {
        json!({"target":self.target, "podcast":self.podcast, "tight":self.tight,
            "all":self.all, "chronological":self.chronological})
    }

    fn parse(v: &Value, duration: u64) -> Result<Self, String> {
        let flag = |key: &str| v[key].as_bool().ok_or(INVALID);
        let cursor = Self {
            target: (v["target"][0].as_u64().ok_or(INVALID)?,
                     v["target"][1].as_u64().ok_or(INVALID)?),
            podcast: flag("podcast")?,
            tight: flag("tight")?,
            all: flag("all")?,
            chronological: flag("chronological")?,
        };
        cursor.validate(duration)?;
        Ok(cursor)
    }

    fn algorithm(self) -> &'static str {
        match (self.podcast, self.tight) {
            (false, _) => "speech_heuristic_v1",
            (true, true) => "podcast_tight_v1",
            (true, false) => "podcast_full_v1",
        }
    }
}

#[derive(Debug, Clone, Default)]
struct Evidence {
    // None means a project label without an independently recorded decision.
    algorithm: Option<&'static str>,
    reason: Option<String>,
    model: Option<String>,
}

fn hash(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

impl Evidence {
    fn operator(algorithm: &'static str, reason: Option<&str>, model: Option<&str>)
        -> Result<Self, String>
    {
        if !matches!(reason, None | Some("setup" | "payoff" | "speech" | "repeat" | "other"))
            || model.is_some_and(|m| !hash(m))
        {
            return Err("Invalid reason or model identity.".into());
        }
        Ok(Self {
            algorithm: Some(algorithm),
            reason: reason.map(str::to_owned),
            model: model.map(str::to_owned),
        })
    }

    fn parse(v: &Value) -> Result<Self, String> {
        match v["origin"].as_str() {
            Some("legacy_unverified") => Ok(Self::default()),
            Some("explicit_operator") => {
                let algorithm = match v["proposal_kind"].as_str() {
                    Some("speech_heuristic_v1") => "speech_heuristic_v1",
                    Some("podcast_full_v1") => "podcast_full_v1",
                    Some("podcast_tight_v1") => "podcast_tight_v1",
                    _ => return Err(INVALID.into()),
                };
                Self::operator(algorithm, v["reason"].as_str(), v["model_sha256"].as_str())
            }
            _ => Err(INVALID.into()),
        }
    }

    fn value(&self, source: &str, review: Review) -> Value {
        // Neither rank, trim, queue, nor a changed transcript alters this ID.
        let (start, end) = review.proposed;
        let id = Sha256::digest(format!("clipcaptionai:proposal:v1:{source}:{start}:{end}"));
        let mut row = review.value();
        row["candidate_id"] = json!(format!("{id:x}"));
        row["origin"] = json!(if self.algorithm.is_some() {
            "explicit_operator"
        } else {
            "legacy_unverified"
        });
        row["proposal_kind"] = json!(self.algorithm.unwrap_or("speech_heuristic_v1"));
        row["reason"] = json!(self.reason);
        row["model_sha256"] = json!(self.model);
        row
    }
}

type Entry = (Review, Evidence);

#[derive(Debug, Clone)]
pub struct Book {
    pub reviews: Reviews,
    pub cursor: Option<Cursor>,
    evidence: BTreeMap<Span, Evidence>,
    history: Vec<(Cursor, Option<Entry>)>,
    path: PathBuf,
    source: String,
    transcript: String,
    duration: u64,
    revision: u64,
    stamp: Option<[u8; 32]>,
}

fn read(path: &Path) -> Result<Option<Vec<u8>>, String> {
    match path.symlink_metadata() {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
        Ok(meta) if !meta.is_file() || meta.len() > LIMIT => return Err(INVALID.into()),
        Ok(_) => {}
    }
    let mut buf = Vec::new();
    File::open(path).and_then(|f| f.take(LIMIT + 1).read_to_end(&mut buf))
        .map_err(|e| format!("Read review progress failed. {e}"))?;
    if buf.len() as u64 > LIMIT { return Err(INVALID.into()); }
    Ok(Some(buf))
}

fn local_directory(path: &Path) -> Result<(), String> {
    if !is_local_path(path) { return Err("Choose a local review folder.".into()); }
    // Reject network targets even if a local directory is a link to a share.
    for p in path.ancestors() {
        match p.canonicalize() {
            Ok(dir) if is_local_path(&dir) && dir.is_dir() => return Ok(()),
            Err(e) if e.kind() == ErrorKind::NotFound => continue,
            _ => break,
        }
    }
    Err("Review folder unavailable. Check local storage.".into())
}

fn write(path: &Path, bytes: &[u8], replace: bool) -> Result<(), String> {
    if bytes.len() as u64 > LIMIT { return Err("Review size limit reached.".into()); }
    let parent = path.parent().ok_or(INVALID)?;
    let mut tmp = tempfile::NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
    tmp.write_all(bytes).and_then(|()| tmp.as_file().sync_all()).map_err(|e| e.to_string())?;
    if replace { tmp.persist(path) } else { tmp.persist_noclobber(path) }
        .map_err(|e| format!("Save review failed. {}", e.error))?;
    #[cfg(unix)]
    let _ = File::open(parent).and_then(|dir| dir.sync_all());
    Ok(())
}

impl Book {
    pub fn open(root: &Path, source: &str, transcript: &str, duration: u64, legacy: &Reviews)
        -> Result<Self, String>
    {
        if !hash(source) || !hash(transcript) || duration == 0 || duration > MAX_SOURCE_MS {
            return Err("Invalid source or transcript identity.".into());
        }
        local_directory(root)?;
        let key = Sha256::digest(format!("clipcaptionai:review:v2:{source}:{transcript}"));
        let path = root.join(format!("{key:x}.json"));
        let mut book = Self {
            reviews: Reviews::default(), cursor: None, evidence: BTreeMap::new(),
            history: Vec::new(), path, source: source.into(), transcript: transcript.into(),
            duration, revision: 0, stamp: None,
        };
        let Some(bytes) = read(&book.path)? else {
            for &r in legacy.0.values() {
                book.put(r, Evidence::default())?;
            }
            return Ok(book);
        };
        let v: Value = serde_json::from_slice(&bytes).map_err(|_| INVALID)?;
        if v["version"] != 2 || v["source_sha256"] != source
            || v["transcript_sha256"] != transcript || v["duration_ms"] != duration
        {
            return Err("Review version or recording identity mismatch.".into());
        }
        book.revision = v["revision"].as_u64().filter(|&n| n > 0).ok_or(INVALID)?;
        let rows = v["reviews"].as_array().ok_or(INVALID)?;
        let history = v["undo"].as_array().ok_or(INVALID)?;
        if rows.len() > MAX_REVIEWS || history.len() > HISTORY { return Err(INVALID.into()); }
        for row in rows {
            book.put(Review::parse(row)?, Evidence::parse(row)?)?;
        }
        if !v["cursor"].is_null() {
            book.cursor = Some(Cursor::parse(&v["cursor"], duration)?);
        }
        for event in history {
            let cursor = Cursor::parse(&event["current"], duration)?;
            let previous = &event["previous"];
            let entry = if previous.is_null() { None } else {
                let r = Review::parse(previous)?;
                if r.proposed != cursor.target || r.edited.1 > duration {
                    return Err(INVALID.into());
                }
                Some((r, Evidence::parse(previous)?))
            };
            book.history.push((cursor, entry));
        }
        // Verify derived IDs, exact fields and types, uniqueness and canonical
        // ordering. Incompatible data must never be silently rewritten.
        if book.value(true) != v { return Err(INVALID.into()); }
        book.stamp = Some(Sha256::digest(&bytes).into());
        Ok(book)
    }

    fn put(&mut self, r: Review, evidence: Evidence) -> Result<(), String> {
        if r.proposed.1 > self.duration || r.edited.1 > self.duration {
            return Err("Review timing exceeds the recording.".into());
        }
        self.reviews.set(r)?;
        self.evidence.insert(r.proposed, evidence);
        Ok(())
    }

    pub fn reason(&self, span: Span) -> Option<&str> {
        self.evidence.get(&span)?.reason.as_deref()
    }

    pub fn is_operator(&self, span: Span) -> bool {
        self.evidence.get(&span).is_some_and(|e| e.algorithm.is_some())
    }

    pub fn legacy_count(&self) -> usize {
        self.evidence.values().filter(|e| e.algorithm.is_none()).count()
    }

    pub fn can_undo(&self) -> bool { !self.history.is_empty() }

    fn value(&self, private: bool) -> Value {
        let rows: Vec<_> = self.reviews.0.iter().map(|(k, &r)| {
            self.evidence.get(k).cloned().unwrap_or_default().value(&self.source, r)
        }).collect();
        let mut v = json!({"version":2, "source_sha256":self.source,
            "transcript_sha256":self.transcript, "duration_ms":self.duration, "reviews":rows});
        if private {
            v["revision"] = json!(self.revision);
            v["cursor"] = json!(self.cursor.map(Cursor::value));
            v["undo"] = Value::Array(self.history.iter().map(|(cursor, previous)| {
                let before = previous.as_ref().map(|(r, e)| e.value(&self.source, *r));
                json!({"current":cursor.value(),"previous":before})
            }).collect());
        }
        v
    }

    fn unchanged(&self) -> Result<(), String> {
        let disk = read(&self.path)?.map(|b| <[u8; 32]>::from(Sha256::digest(b)));
        if disk != self.stamp {
            return Err("Review progress changed elsewhere. Reopen before continuing.".into());
        }
        Ok(())
    }

    fn commit(&mut self, mut updated: Self) -> Result<(), String> {
        let root = self.path.parent().ok_or(INVALID)?;
        local_directory(root)?;
        fs::create_dir_all(root).map_err(|e| e.to_string())?;
        local_directory(root)?;
        // Lock a separate file. Replacing the JSON would invalidate a lock
        // on the old inode. OS locks automatically release on process exit.
        let lock = File::options().read(true).write(true).create(true).truncate(false)
            .open(self.path.with_extension("lock")).map_err(|e| e.to_string())?;
        lock.try_lock().map_err(|_| "Another review save is in progress. Try again.")?;
        self.unchanged()?;
        updated.revision = self.revision.checked_add(1).ok_or(INVALID)?;
        let bytes = serde_json::to_vec(&updated.value(true)).map_err(|e| e.to_string())?;
        write(&self.path, &bytes, self.stamp.is_some())?;
        updated.stamp = Some(Sha256::digest(bytes).into());
        *self = updated;
        Ok(())
    }

    pub fn record(&mut self, current: Cursor, review: Option<Review>, reason: Option<&str>,
                  next: Option<Cursor>, model: Option<&str>) -> Result<(), String> {
        current.validate(self.duration)?;
        if let Some(c) = next { c.validate(self.duration)?; }
        let key = current.target;
        let previous = self.reviews.get(key)
            .map(|r| (r, self.evidence.get(&key).cloned().unwrap_or_default()));
        let prior_model = self.evidence.get(&key).and_then(|e| e.model.as_deref());
        let evidence = Evidence::operator(current.algorithm(), reason, model.or(prior_model))?;
        let mut updated = self.clone();
        if let Some(r) = review {
            if r.proposed != key { return Err("Review target changed.".into()); }
            updated.put(r, evidence)?;
        } else {
            if !updated.reviews.remove(key) { return Err("No review to clear.".into()); }
            updated.evidence.remove(&key);
        }
        if updated.history.len() == HISTORY { updated.history.remove(0); }
        updated.history.push((current, previous));
        updated.cursor = next;
        self.commit(updated)
    }

    pub fn undo(&mut self) -> Result<Cursor, String> {
        let mut updated = self.clone();
        let (current, previous) = updated.history.pop().ok_or("No review to undo.")?;
        if let Some((r, e)) = previous {
            updated.put(r, e)?;
        } else {
            updated.reviews.remove(current.target);
            updated.evidence.remove(&current.target);
        }
        updated.cursor = Some(current);
        self.commit(updated)?;
        Ok(current)
    }

    pub fn export(&self, path: &Path) -> Result<(), String> {
        if self.reviews.is_empty() { return Err("Record a review first.".into()); }
        if !is_local_path(path) || !path.extension().is_some_and(|s| s.eq_ignore_ascii_case("json")) {
            return Err("Choose an absolute local JSON feedback path.".into());
        }
        if path == self.path {
            return Err("Choose a separate file for the review export.".into());
        }
        local_directory(path.parent().ok_or(INVALID)?)?;
        local_directory(self.path.parent().ok_or(INVALID)?)?;
        self.unchanged()?;
        let bytes = serde_json::to_vec_pretty(&self.value(false)).map_err(|e| e.to_string())?;
        write(path, &bytes, false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::feedback::Judgment;

    fn open(root: &Path, legacy: &Reviews) -> Book {
        Book::open(root, &"a".repeat(64), &"b".repeat(64), 120_000, legacy).unwrap()
    }

    fn cursor(n: u64) -> Cursor {
        Cursor {
            target: (n * 1000, n * 1000 + 8000),
            podcast: true, tight: false, all: true, chronological: false,
        }
    }

    fn review(c: Cursor) -> Review {
        Review {
            proposed: c.target,
            edited: (c.target.0 + 100, c.target.1 - 125),
            judgment: Judgment::NeedsTrim,
        }
    }

    #[test]
    fn legacy_seed_clear_undo_and_resume_survive_restart() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("reviews");
        let (c, next) = (cursor(2), cursor(30));
        let mut legacy = Reviews::default();
        legacy.set(review(c)).unwrap();
        let mut book = open(&root, &legacy);
        assert!(!root.exists() && !book.is_operator(c.target));
        let replacement = Review {
            judgment: Judgment::Good, edited: (2100, 9200), ..review(c)
        };
        book.record(c, Some(replacement), Some("payoff"), Some(next), Some(&"d".repeat(64))).unwrap();
        let mut book = open(&root, &legacy);
        assert_eq!(book.cursor, Some(next));
        assert!(book.is_operator(c.target));
        assert_eq!(book.reason(c.target), Some("payoff"));
        assert_eq!(book.reviews.get(c.target), Some(replacement));
        book.record(c, None, None, None, None).unwrap();
        let mut book = open(&root, &legacy);
        assert!(book.cursor.is_none() && book.reviews.is_empty());
        assert_eq!(book.undo().unwrap(), c);
        let mut book = open(&root, &legacy);
        assert_eq!(book.cursor, Some(c));
        assert_eq!(book.reason(c.target), Some("payoff"));
        assert_eq!(book.reviews.get(c.target), Some(replacement));
        assert_eq!(book.undo().unwrap(), c);
        let book = open(&root, &legacy);
        assert_eq!(book.reviews, legacy);
        assert!(!book.is_operator(c.target) && !book.can_undo());
    }

    #[test]
    fn export_distinguishes_origins_and_keeps_candidate_id_across_trims() {
        let tmp = tempfile::tempdir().unwrap();
        let (c, other) = (cursor(2), cursor(12));
        let mut legacy = Reviews::default();
        legacy.set(review(other)).unwrap();
        let mut book = open(tmp.path(), &legacy);
        book.record(c, Some(review(c)), Some("setup"), Some(other), Some(&"d".repeat(64))).unwrap();
        let first = book.value(false)["reviews"][0]["candidate_id"].clone();
        let changed = Review {
            judgment: Judgment::Reject, edited: c.target, ..review(c)
        };
        book.record(c, Some(changed), Some("repeat"), None, None).unwrap();
        let export = tmp.path().join("audit.json");
        book.export(&export).unwrap();
        assert!(book.export(&export).is_err());
        let v: Value = serde_json::from_slice(&fs::read(export).unwrap()).unwrap();
        assert_eq!(v["version"], 2);
        assert!(v.get("cursor").is_none() && v.get("undo").is_none());
        let r = &v["reviews"][0];
        assert_eq!(r["candidate_id"], first);
        assert_eq!(r["origin"], "explicit_operator");
        assert_eq!(r["proposal_kind"], "podcast_full_v1");
        assert_eq!(r["model_sha256"], "d".repeat(64));
        assert_eq!(r["judgment"], "reject");
        assert_eq!(r["reason"], "repeat");
        assert_eq!(v["reviews"][1]["origin"], "legacy_unverified");
        assert!(v["reviews"][1]["model_sha256"].is_null());
        assert!(!v.to_string().contains("setup"));
    }

    #[test]
    fn competing_saves_and_failed_undo_leave_disk_and_state_intact() {
        let tmp = tempfile::tempdir().unwrap();
        let empty = Reviews::default();
        let mut a = open(tmp.path(), &empty);
        let mut b = a.clone();
        let c = cursor(5);
        a.record(c, Some(review(c)), None, Some(cursor(21)), None).unwrap();
        let disk = fs::read(&a.path).unwrap();
        assert!(b.record(c, Some(review(c)), None, None, None).is_err());
        assert!(b.cursor.is_none() && !b.can_undo() && b.reviews.is_empty());
        let guard = File::options().read(true).write(true)
            .open(a.path.with_extension("lock")).unwrap();
        guard.try_lock().unwrap();
        assert!(a.undo().is_err());
        assert!(a.can_undo());
        assert_eq!(a.cursor, Some(cursor(21)));
        assert_eq!(fs::read(&a.path).unwrap(), disk);
        drop(guard);
        assert_eq!(a.undo().unwrap(), c);
        // Even the empty book now has a newer revision than b.
        assert!(b.record(c, Some(review(c)), None, None, None).is_err());
    }

    #[test]
    fn unavailable_folder_does_not_commit_a_decision_or_advance() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("reserved");
        let c = cursor(2);
        let mut book = open(&root, &Reviews::default());
        fs::write(&root, b"existing file").unwrap();
        assert!(book.record(c, Some(review(c)), None, Some(cursor(9)), None).is_err());
        assert_eq!(fs::read(root).unwrap(), b"existing file");
        assert!(book.reviews.is_empty() && !book.can_undo() && book.cursor.is_none());
    }

    #[test]
    fn invalid_input_and_corruption_never_advance_or_replace_progress() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let empty = Reviews::default();
        let mut book = open(root, &empty);
        let c = cursor(3);
        assert!(book.record(c, Some(review(c)), Some("private text"), None, None).is_err());
        assert!(book.record(c, Some(review(c)), None, None, Some("unknown")).is_err());
        assert!(book.record(c, Some(review(cursor(4))), None, None, None).is_err());
        assert!(book.record(c, Some(review(c)), None, Some(cursor(119)), None).is_err());
        assert!(!book.path.exists() && !book.can_undo());
        book.record(c, Some(review(c)), None, None, None).unwrap();
        let read_book = |s: &str, t: &str| Book::open(root, s, t, 120_000, &empty);
        let (a, b, d) = ("a".repeat(64), "b".repeat(64), "d".repeat(64));
        assert!(read_book(&a, &d).unwrap().reviews.is_empty());
        assert!(read_book(&d, &b).unwrap().reviews.is_empty());
        assert!(read_book(&a.to_uppercase(), &b).is_err());
        for key in ["version", "duration_ms", "transcript_sha256", "source_sha256", "candidate_id"] {
            let mut v = book.value(true);
            if key == "candidate_id" {
                v["reviews"][0][key] = json!(d);
            } else {
                v[key] = json!(0);
            }
            let bad = serde_json::to_vec(&v).unwrap();
            fs::write(&book.path, &bad).unwrap();
            assert!(read_book(&a, &b).is_err());
            assert!(book.undo().is_err());
            assert_eq!(fs::read(&book.path).unwrap(), bad);
        }
    }

    #[test]
    fn history_limit_keeps_only_the_last_twenty_actions() {
        let tmp = tempfile::tempdir().unwrap();
        let empty = Reviews::default();
        let mut book = open(tmp.path(), &empty);
        for n in 1..=21 {
            book.record(cursor(n), Some(review(cursor(n))), None, None, None).unwrap();
        }
        let mut reopened = open(tmp.path(), &empty);
        assert_eq!(reopened.history.len(), HISTORY);
        assert_eq!(reopened.history[0].0, cursor(2));
        assert_eq!(reopened.undo().unwrap(), cursor(21));
        assert_eq!(reopened.reviews.len(), 20);
        assert!(reopened.reviews.get(cursor(1).target).is_some());
    }
}
