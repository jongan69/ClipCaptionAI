//! Optional, display-only listening ranges for one already verified recording.
//! The list cannot supply a source path, action, or judgment.
use super::is_local_path;
use crate::project::MAX_CLIP_MS;
use serde_json::Value;
use std::{collections::BTreeSet, fs::File, io::Read, path::Path};

const MAX_BYTES: u64 = 128 * 1024;
const MAX_PICKS: usize = 100;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pick {
    pub title: String,
    pub start_ms: u64,
    pub end_ms: u64,
}

pub fn load(path: &Path, source_sha256: &str, duration_ms: u64) -> Result<Vec<Pick>, String> {
    if !is_local_path(path) || path.as_os_str().as_encoded_bytes().starts_with(b"//") {
        return Err("Choose an absolute local review list path.".into());
    }
    let meta = path.symlink_metadata().map_err(|e| format!("Inspect review list: {e}"))?;
    if !meta.is_file() || meta.len() > MAX_BYTES {
        return Err("Choose a regular review list file of at most 128 KiB.".into());
    }
    let resolved = path.canonicalize().map_err(|e| format!("Locate review list: {e}"))?;
    if !is_local_path(&resolved) {
        return Err("The review list must be local.".into());
    }
    let file = File::open(resolved).map_err(|e| format!("Open review list: {e}"))?;
    if !file.metadata().is_ok_and(|m| m.is_file()) {
        return Err("Choose a regular review list file.".into());
    }
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1).read_to_end(&mut bytes)
        .map_err(|e| format!("Read review list: {e}"))?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err("Review list exceeds 128 KiB.".into());
    }
    parse(&bytes, source_sha256, duration_ms)
}

// serde_json::Value collapses duplicate keys. In this fixed, flat schema,
// each object has exactly three fields. Count only validated JSON separators
// outside of string literals, so duplicate keys cannot shadow earlier values.
fn field_count(bytes: &[u8]) -> usize {
    let mut input = bytes.iter();
    let mut quoted = false;
    let mut count = 0;
    while let Some(&byte) = input.next() {
        match byte {
            b'"' => quoted = !quoted,
            b'\\' if quoted => { input.next(); }
            b':' if !quoted => count += 1,
            _ => {}
        }
    }
    count
}

fn valid_title(title: &str) -> bool {
    if title.len() > 256 || title.chars().count() > 96
        || !title.chars().any(char::is_alphanumeric)
    {
        return false;
    }
    let mut chars = title.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            ' ' | '-' | '_' | '–' | '—' | '\'' | '’' | '"' | '“' | '”' | '?' | '!' | ','
            | '(' | ')' | '&' | '+' | '#' | '%' | '…' => {}
            ':' if chars.peek() == Some(&' ') => {}
            '.' if !chars.peek().is_some_and(|next| next.is_alphabetic()) => {}
            _ if c.is_alphanumeric() => {}
            _ => return false,
        }
    }
    true
}

fn parse(bytes: &[u8], source_sha256: &str, duration_ms: u64) -> Result<Vec<Pick>, String> {
    let doc: Value = serde_json::from_slice(bytes).map_err(|_| "Invalid review list JSON.")?;
    if doc["version"].as_u64() != Some(1) {
        return Err("Expected review list version 1.".into());
    }
    if source_sha256.len() != 64
        || !source_sha256.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        || doc["source_sha256"].as_str() != Some(source_sha256)
    {
        return Err("This review list does not match the open recording.".into());
    }
    let rows = doc["picks"].as_array().ok_or("Expected a list of review picks.")?;
    if !(1..=MAX_PICKS).contains(&rows.len()) {
        return Err("A review list must contain 1 to 100 picks.".into());
    }
    if field_count(bytes) != 3 * (1 + rows.len()) {
        return Err("Use only the required review list fields, once each.".into());
    }
    let mut seen = BTreeSet::new();
    let mut picks = Vec::with_capacity(rows.len());
    for (i, row) in rows.iter().enumerate() {
        let number = i + 1;
        let (Some(start_ms), Some(end_ms), Some(title)) = (
            row["start_ms"].as_u64(),
            row["end_ms"].as_u64(),
            row["title"].as_str(),
        ) else {
            return Err(format!("Pick {number} requires a title and integer millisecond times."));
        };
        if start_ms >= end_ms || end_ms > duration_ms || end_ms - start_ms > MAX_CLIP_MS {
            return Err(format!("Pick {number} needs a valid range of up to three minutes."));
        }
        if !seen.insert((start_ms, end_ms)) {
            return Err(format!("Pick {number} repeats an earlier range."));
        }
        if !valid_title(title) {
            return Err(format!("Pick {number} needs a short plain title without links or paths."));
        }
        picks.push(Pick { title: title.trim().into(), start_ms, end_ms });
    }
    Ok(picks)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const SOURCE: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    fn list() -> Value {
        json!({
            "version": 1,
            "source_sha256": SOURCE,
            "picks": [
                {"start_ms": 200_000, "end_ms": 380_000, "title": "Café: \"opening\""},
                {"start_ms": 0, "end_ms": 1_000, "title": "Second pick"}
            ]
        })
    }

    fn read(doc: &Value) -> Result<Vec<Pick>, String> {
        parse(&serde_json::to_vec(doc).unwrap(), SOURCE, 380_000)
    }

    #[test]
    fn file_bound_to_exact_source_and_preserves_priority_order() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("review.json");
        let bytes = serde_json::to_vec_pretty(&list()).unwrap();
        std::fs::write(&path, &bytes).unwrap();
        let picks = load(&path, SOURCE, 380_000).unwrap();
        assert_eq!(picks.len(), 2);
        assert_eq!(picks[0].start_ms, 200_000);
        assert_eq!(picks[0].title, "Café: \"opening\"");
        assert_eq!(picks[1].start_ms, 0);
        assert!(load(&path, &"b".repeat(64), 380_000).is_err());
        assert_eq!(std::fs::read(path).unwrap(), bytes);
    }

    #[test]
    fn reject_nonregular_oversize_and_relative_paths() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("large.json");
        assert!(load(tmp.path(), SOURCE, 380_000).is_err());
        assert!(load(Path::new("relative.json"), SOURCE, 380_000).is_err());
        let mut bytes = serde_json::to_vec(&list()).unwrap();
        bytes.resize(MAX_BYTES as usize, b' ');
        std::fs::write(&path, &bytes).unwrap();
        assert!(load(&path, SOURCE, 380_000).is_ok());
        bytes.push(b' ');
        std::fs::write(&path, bytes).unwrap();
        assert!(load(&path, SOURCE, 380_000).is_err());
    }

    #[test]
    fn strict_schema_source_and_display_only_titles() {
        for hash in ["abc".into(), "A".repeat(64), "z".repeat(64)] {
            let mut doc = list();
            doc["source_sha256"] = json!(hash);
            assert!(parse(doc.to_string().as_bytes(), &hash, 380_000).is_err());
        }
        for title in ["  ", "Line\nbreak", "https://example.org", "www.example.org",
            "file:local", "folder\\item", "a\u{202e}hidden", &"x".repeat(97)]
        {
            let mut doc = list();
            doc["picks"][0]["title"] = json!(title);
            assert!(read(&doc).is_err());
        }
        let mut doc = list();
        doc["picks"][0]["action"] = json!("export");
        assert!(read(&doc).is_err());
        let mut doc = list();
        doc["version"] = json!(2);
        assert!(read(&doc).is_err());
        let duplicate = list().to_string().replacen('{', "{\"version\":2,", 1);
        assert!(parse(duplicate.as_bytes(), SOURCE, 380_000).is_err());
    }

    #[test]
    fn reject_invalid_duplicate_or_excess_intervals_as_a_whole() {
        for (start, end) in [(1, 1), (2, 1), (0, 180_001), (380_000, 380_001), (0, 1_000)] {
            let mut doc = list();
            doc["picks"][0]["start_ms"] = json!(start);
            doc["picks"][0]["end_ms"] = json!(end);
            assert!(read(&doc).is_err());
        }
        let mut doc = list();
        doc["picks"][1]["start_ms"] = json!(1.5);
        assert!(read(&doc).is_err());
        for count in [0, 100, 101] {
            let rows: Vec<_> = (0..count).map(|i| {
                json!({"start_ms": i, "end_ms": i+1, "title": "Review"})
            }).collect();
            doc["picks"] = json!(rows);
            assert_eq!(read(&doc).is_ok(), count == 100);
        }
    }
}
