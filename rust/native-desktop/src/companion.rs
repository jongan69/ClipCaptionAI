//! Path-free timeline interchange for the single-source desktop workbench.
use crate::{
    analysis::Word,
    media,
    playback::{render_proxy, PlaybackRange},
    project::{Project, Role, Select, MAX_SELECTS},
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::Path,
    sync::atomic::AtomicBool,
};

const MAX_DURATION_MS: u64 = 120_000;
const MAX_BYTES: u64 = 8 * 1024 * 1024;

pub fn export(project: &Project, output: &Path) -> Result<(), String> {
    project.verify_source()?;
    let duration = media::probe(&project.source)?.duration_ms;
    encode(output, &manifest(project, duration)?)
}

/// Render only the selected ranges as bounded phone playback proxies.
/// The original edit decisions and caption clocks remain in timeline.json.
pub fn export_media(project: &Project, destination: &Path) -> Result<(), String> {
    export_media_cancellable(project, destination, &AtomicBool::new(false))
}

pub fn export_media_cancellable(
    project: &Project,
    destination: &Path,
    stop: &AtomicBool,
) -> Result<(), String> {
    let project = project.verified_preview_clone(stop)?;
    let duration = media::probe(&project.source)?.duration_ms;
    let mut timeline = manifest(&project, duration)?;
    fs::create_dir(destination).map_err(|e| format!("Create new Companion folder: {e}"))?;
    let mut proxies = Vec::with_capacity(project.selects.len());
    for (index, clip) in project.selects.iter().enumerate() {
        let name = format!("clip-{:03}.mp4", index + 1);
        let path = destination.join(&name);
        let range = PlaybackRange::new(clip.start_ms, clip.end_ms, clip.start_ms, duration)?;
        render_proxy(&project.source, range, &path, stop)?;
        project.verify_preview_source()?;
        let size = fs::metadata(&path)
            .map_err(|e| format!("Inspect Companion proxy: {e}"))?
            .len();
        let sha256 = crate::analysis::digest_file(&path, stop)?;
        proxies.push(json!({
            "file": name, "bytes": size, "sha256": sha256,
            "source_start_ms": clip.start_ms, "source_end_ms": clip.end_ms,
        }));
    }
    timeline["proxies"] = Value::Array(proxies);
    if crate::analysis::digest_file(&project.source, stop)? != project.source_sha256 {
        return Err("The source changed while preparing Companion previews.".into());
    }
    project.verify_preview_source()?;
    let mut editor = File::options()
        .write(true)
        .create_new(true)
        .open(destination.join("edit-timeline.html"))
        .map_err(|e| format!("Create Companion editor: {e}"))?;
    editor
        .write_all(include_bytes!("../web/companion.html"))
        .and_then(|()| editor.sync_all())
        .map_err(|e| format!("Write Companion editor: {e}"))?;
    encode(&destination.join("timeline.json"), &timeline)
}

pub fn apply(project: &mut Project, input: &Path) -> Result<(), String> {
    project.verify_source()?;
    let duration = media::probe(&project.source)?.duration_ms;
    let base = manifest(project, duration)?;
    let mut bytes = Vec::new();
    File::open(input)
        .and_then(|file| file.take(MAX_BYTES + 1).read_to_end(&mut bytes))
        .map_err(|error| format!("Read Companion timeline: {error}"))?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err("Companion timeline exceeds 8 MiB.".into());
    }
    let edited: Value = serde_json::from_slice(&bytes)
        .map_err(|error| format!("Read Companion timeline JSON: {error}"))?;
    for field in [
        "version",
        "source_sha256",
        "source_duration_ms",
        "base_revision",
    ] {
        if edited[field] != base[field] {
            return Err(format!(
                "Companion timeline does not match this desktop revision ({field})."
            ));
        }
    }
    let rows = edited["clips"]
        .as_array()
        .ok_or("Companion clips are missing.")?;
    if rows.len() > MAX_SELECTS {
        return Err("Too many Companion clips.".into());
    }
    let selects = rows
        .iter()
        .map(|row| {
            let role = match row["role"].as_str() {
                Some("A-roll") => Role::Aroll,
                Some("B-roll") => Role::Broll,
                Some("Clip") => Role::Clip,
                _ => return Err("Invalid Companion clip role.".into()),
            };
            Select::new(
                row["label"].as_str().ok_or("Missing clip label.")?.into(),
                role,
                row["start_ms"].as_u64().ok_or("Invalid clip start.")?,
                row["end_ms"].as_u64().ok_or("Invalid clip end.")?,
            )
        })
        .collect::<Result<Vec<_>, String>>()?;
    check_duration(&selects, duration)?;

    let rows = edited["words"]
        .as_array()
        .ok_or("Companion words are missing.")?;
    let original_words = base["words"].as_array().expect("manifest words array");
    if rows.len() != original_words.len() {
        return Err("Companion caption changes must retain the exported word IDs.".into());
    }
    let mut words = project.words.clone();
    for (row, original) in rows.iter().zip(original_words) {
        let id = original["id"].as_u64().expect("manifest word ID");
        if row["id"].as_u64() != Some(id) {
            return Err("Invalid Companion word ID or order.".into());
        }
        let mut word = Word::from_value(row)?;
        let prior = &words[id as usize];
        // Filter out client-supplied confidence. An edited word remains a manual correction.
        word.confidence = if word.text == prior.text
            && word.start_ms == prior.start_ms
            && word.end_ms == prior.end_ms
        {
            prior.confidence
        } else {
            None
        };
        if word.end_ms > duration {
            return Err("Companion word lies outside the original source.".into());
        }
        words[id as usize] = word;
    }
    words.sort_by_key(|word| (word.start_ms, word.end_ms));
    crate::analysis::validate_words(&words)?;
    project.replace_selects(selects)?;
    project.replace_words(words)
}

fn check_duration(selects: &[Select], source_duration: u64) -> Result<(), String> {
    if selects.is_empty() {
        return Err("Add at least one clip before sharing a Companion timeline.".into());
    }
    let mut duration = 0;
    for select in selects {
        select.validate()?;
        if select.end_ms > source_duration {
            return Err("A Companion clip lies outside the original source.".into());
        }
        duration += select.end_ms - select.start_ms;
        if duration > MAX_DURATION_MS {
            return Err("Companion timelines can be up to two minutes.".into());
        }
    }
    Ok(())
}

fn manifest(project: &Project, duration: u64) -> Result<Value, String> {
    check_duration(&project.selects, duration)?;
    let clips: Vec<_> = project.selects.iter().map(|clip| json!({
        "role":clip.role.to_string(),"label":clip.label,"start_ms":clip.start_ms,"end_ms":clip.end_ms
    })).collect();
    let words: Vec<_> = project.words.iter().enumerate().filter(|(_, word)| {
        project.selects.iter().any(|clip| word.start_ms < clip.end_ms && word.end_ms > clip.start_ms)
    }).map(|(index, word)| {
        json!({"id":index,"text":word.text,"start_ms":word.start_ms,"end_ms":word.end_ms})
    }).collect();
    let base_words: Vec<_> = project.words.iter().map(Word::value).collect();
    let base = json!({"source":project.source_sha256,"clips":clips,"words":base_words});
    let revision = format!("{:x}", Sha256::digest(base.to_string()));
    Ok(
        json!({"version":1,"source_sha256":project.source_sha256,"source_duration_ms":duration,
        "base_revision":revision,"clips":clips,"words":words}),
    )
}

fn encode(output: &Path, manifest: &Value) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(manifest).map_err(|error| error.to_string())?;
    if bytes.len() as u64 >= MAX_BYTES {
        return Err("Companion timeline exceeds 8 MiB.".into());
    }
    let parent = output
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut file = tempfile::NamedTempFile::new_in(parent)
        .map_err(|e| format!("Stage Companion timeline: {e}"))?;
    file.write_all(&bytes)
        .and_then(|()| file.write_all(b"\n"))
        .and_then(|()| file.as_file().sync_all())
        .map_err(|e| format!("Write Companion timeline: {e}"))?;
    file.persist_noclobber(output)
        .map_err(|e| format!("Save Companion timeline: {}", e.error))?;
    Ok(())
}
