use crate::{
    captions, media,
    media::process::{check, progress_text},
    project::{Project, Role, Select, MAX_SELECTS},
    render_style::RenderStyle,
};
use std::{
    fs,
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
    time::Instant,
};

pub fn export(
    project: &Project,
    destination: &Path,
    subtitle: Option<&Path>,
) -> Result<(), String> {
    export_with_audio(project, destination, subtitle, media::AudioMode::Original)
}
pub fn export_with_audio(
    project: &Project,
    destination: &Path,
    subtitle: Option<&Path>,
    audio: media::AudioMode,
) -> Result<(), String> {
    export_styled(
        project,
        destination,
        subtitle,
        audio,
        crate::render_style::RenderStyle::default(),
    )
}
pub fn export_styled(
    project: &Project,
    destination: &Path,
    subtitle: Option<&Path>,
    audio: media::AudioMode,
    style: crate::render_style::RenderStyle,
) -> Result<(), String> {
    export_styled_controlled(
        project, destination, subtitle, audio, style, &AtomicBool::new(false), &mut |_| {},
    )
}

fn verify(
    project: &Project,
    phase: &str,
    stop: &AtomicBool,
    report: &mut dyn FnMut(String),
) -> Result<(), String> {
    let started = Instant::now();
    project.verify_source_controlled(stop, |percent| {
        let text = progress_text(u64::from(percent), 100, started.elapsed());
        report(format!("{phase} · {text}"));
    })
}

// Keep files private until source verification and all renders succeed.
// A same-volume staging directory makes publication short even for large media.
fn stage(destination: &Path) -> Result<tempfile::TempDir, String> {
    if destination.symlink_metadata().is_ok() {
        return Err("The output already exists. Choose a new destination.".into());
    }
    let parent = destination.parent().filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    tempfile::Builder::new().prefix(".cca-export-").tempdir_in(parent)
        .map_err(|e| format!("Prepare export folder: {e}"))
}

fn publish(staged: &Path, destination: &Path) -> Result<(), String> {
    tempfile::TempPath::try_from_path(staged)
        .map_err(|e| format!("Locate staged export: {e}"))?
        .persist_noclobber(destination)
        .map_err(|e| format!("Save new export {}: {e}", destination.display()))
}

pub fn export_timeline_controlled(
    project: &Project,
    destination: &Path,
    stop: &AtomicBool,
    report: &mut dyn FnMut(String),
) -> Result<(), String> {
    verify(project, "Verifying source", stop, report)?;
    crate::handoff::export_controlled(&project.source, destination, &project.selects, stop, report)
}

#[allow(clippy::too_many_arguments)]
pub fn export_vertical_controlled(
    project: &Project,
    destination: &Path,
    start_ms: u64,
    end_ms: u64,
    audio: media::AudioMode,
    style: RenderStyle,
    stop: &AtomicBool,
    report: &mut dyn FnMut(String),
) -> Result<(), String> {
    check(stop)?;
    let staging = stage(destination)?;
    let clip = staging.path().join(destination.file_name().ok_or("Choose an MP4 filename.")?);
    verify(project, "Verifying source", stop, report)?;
    report("Inspecting video…".into());
    let source = media::ExportSource::open_controlled(&project.source, stop)?;
    let result = source.export_controlled(
        &clip, start_ms, end_ms, style, &project.words, audio, stop, report,
    );
    check(stop)?;
    result?;
    verify(project, "Rechecking source", stop, report)?;
    check(stop)?;
    publish(&clip, destination)
}

pub fn export_styled_controlled(
    project: &Project,
    destination: &Path,
    subtitle: Option<&Path>,
    audio: media::AudioMode,
    style: RenderStyle,
    stop: &AtomicBool,
    report: &mut dyn FnMut(String),
) -> Result<(), String> {
    export_clips_controlled(
        project, destination, subtitle, audio, style, PackageOptions::default(), stop, report,
    )
}

/// Suggest an unused sibling of a package or previous revision. The index is
/// zero-based. This does not reserve a path. Publication still uses create_dir.
pub fn next_revision_path(package: &Path, index: usize) -> Result<PathBuf, String> {
    if index >= MAX_SELECTS {
        return Err("Select a clip to revise.".into());
    }
    let name = package.file_name().and_then(|n| n.to_str())
        .filter(|n| !n.trim().is_empty()).ok_or("Choose a package folder.")?;
    let parent = package.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    if !parent.is_dir() || (package.exists() && !package.is_dir()) {
        return Err("Choose a package folder with an existing parent.".into());
    }
    // Strip only our own terminal suffix. Preserve user names such as Cut-v002.
    let previous = name.rsplit_once("-clip-").and_then(|(base, suffix)| {
        let (slot, version) = suffix.split_once("-v")?;
        if base.is_empty() || slot.len() != 3 || version.len() < 3
            || !slot.bytes().chain(version.bytes()).all(|b| b.is_ascii_digit())
        {
            return None;
        }
        let slot = slot.parse::<usize>().ok()?;
        let version = version.parse::<u32>().ok()?;
        ((1..=MAX_SELECTS).contains(&slot) && version > 0).then_some((base, slot, version))
    });
    let number = index + 1;
    let (base, first) = match previous {
        Some((base, slot, version)) if slot == number => (base, version.saturating_add(1)),
        Some((base, _, _)) => (base, 1),
        None => (name, 1),
    };
    for version in first..first.saturating_add(1000) {
        let path = package.with_file_name(format!("{base}-clip-{number:03}-v{version:03}"));
        match path.symlink_metadata() {
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(path),
            Err(e) => return Err(format!("Check revision destination: {e}")),
            Ok(_) => continue,
        }
    }
    Err("Choose a new package name for further revisions.".into())
}

struct Revision<'a> {
    index: usize,
    project_filename: Option<&'a str>,
}

struct ExportSet<'a> {
    clips: &'a [Select],
    revision: Option<Revision<'a>>,
    named_files: bool,
}

#[derive(Default)]
pub struct PackageOptions<'a> {
    pub named_files: bool,
    /// Zero-based project selection for a single-clip revision, or None for all.
    pub revision: Option<usize>,
    pub project_path: Option<&'a Path>,
}

fn role_name(role: Role) -> &'static str {
    match role {
        Role::Aroll => "a-roll",
        Role::Broll => "b-roll",
        Role::Clip => "clip",
    }
}

/// Use the same one-based timeline number in the inspector and on disk.
/// It disambiguates duplicate labels and keeps device names like CON safe.
pub fn clip_stem(number: usize, clip: &Select, named_files: bool) -> String {
    if named_files {
        let mut slug = clip.label.split(|c: char| !c.is_ascii_alphanumeric())
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join("-")
            .to_ascii_lowercase();
        // At most 64 ASCII bytes including the number, separator and extension.
        slug.truncate(56);
        let slug = slug.trim_end_matches('-');
        if !slug.is_empty() {
            return format!("{number:03}-{slug}");
        }
    }
    format!("{number:03}-{}", role_name(clip.role))
}

/// Export only the explicitly selected, applied clip. The caller supplies the
/// zero-based index in the complete project and the last saved snapshot path,
/// if known. Only its basename is retained, including for cross-platform paths.
#[allow(clippy::too_many_arguments)]
pub fn export_revision_controlled(
    project: &Project,
    destination: &Path,
    index: usize,
    project_path: Option<&Path>,
    subtitle: Option<&Path>,
    audio: media::AudioMode,
    style: RenderStyle,
    stop: &AtomicBool,
    report: &mut dyn FnMut(String),
) -> Result<(), String> {
    let options = PackageOptions { revision: Some(index), project_path, ..Default::default() };
    export_clips_controlled(project, destination, subtitle, audio, style, options, stop, report)
}

#[allow(clippy::too_many_arguments)]
pub fn export_clips_controlled(
    project: &Project,
    destination: &Path,
    subtitle: Option<&Path>,
    audio: media::AudioMode,
    style: RenderStyle,
    options: PackageOptions<'_>,
    stop: &AtomicBool,
    report: &mut dyn FnMut(String),
) -> Result<(), String> {
    check(stop)?;
    let mut selection = ExportSet {
        clips: &project.selects,
        revision: None,
        named_files: options.named_files,
    };
    if let Some(index) = options.revision {
        let clip = project.selects.get(index).ok_or("Select a clip to revise.")?;
        clip.validate()?;
        let project_filename = options.project_path
            .and_then(Path::file_name)
            .and_then(|n| n.to_str())
            .and_then(|n| n.rsplit(['/', '\\']).next())
            .filter(|n| !n.is_empty() && !n.chars().any(char::is_control));
        selection.clips = std::slice::from_ref(clip);
        selection.revision = Some(Revision { index, project_filename });
    }
    if selection.clips.is_empty() {
        return Err("Add at least one select before exporting.".into());
    }
    let staging = stage(destination)?;
    verify(project, "Verifying source", stop, report)?;
    report("Checking captions and clip ranges…".into());
    let captions = if let Some(path) = subtitle {
        Some(captions::Captions::read(path)?)
    } else if !project.words.is_empty() {
        Some(captions::Captions::from_words(&project.words)?)
    } else {
        None
    };
    let source = media::ExportSource::open_controlled(&project.source, stop)?;
    for item in selection.clips {
        check(stop)?;
        source.check_style(
            item.start_ms,
            item.end_ms,
            style.resolved(item.role == Role::Clip),
            &project.words,
        )?;
    }
    if style.manual() && selection.clips.len() != 1 {
        return Err("Manual framing requires reviewing one selection at a time.".into());
    }
    let result = write_selects(
        project,
        &source,
        staging.path(),
        captions.as_ref(),
        audio,
        style,
        stop,
        report,
        selection,
    );
    check(stop)?;
    let files = result?;
    report("Saving verified clips…".into());
    check(stop)?;
    // Commit point. Reserve a new folder exclusively. The manifest goes last;
    // never recursively clean a public path, even after an I/O failure.
    fs::create_dir(destination).map_err(|error| format!("Create a new export folder: {error}"))?;
    for name in files {
        publish(&staging.path().join(&name), &destination.join(&name))
            .map_err(|error| format!("Export incomplete in {}: {error}", destination.display()))?;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn write_selects(
    project: &Project,
    source: &media::ExportSource,
    destination: &Path,
    subtitle: Option<&captions::Captions>,
    audio: media::AudioMode,
    style: RenderStyle,
    stop: &AtomicBool,
    report: &mut dyn FnMut(String),
    selection: ExportSet<'_>,
) -> Result<Vec<String>, String> {
    let mut items = Vec::new();
    let mut files = Vec::new();
    for (index, item) in selection.clips.iter().enumerate() {
        check(stop)?;
        let role = role_name(item.role);
        let number = selection.revision.as_ref().map_or(index, |r| r.index) + 1;
        let base = clip_stem(number, item, selection.named_files);
        let clip = format!("{base}.mp4");
        let item_style = style.resolved(item.role == Role::Clip);
        let prefix = if selection.revision.is_some() {
            format!("Revising clip {number:03} ({role})")
        } else {
            format!("Clip {} of {} ({role})", index + 1, selection.clips.len())
        };
        let audio_review = source.export_controlled(
            &destination.join(&clip),
            item.start_ms,
            item.end_ms,
            item_style,
            &project.words,
            audio,
            stop,
            &mut |text| report(format!("{prefix} · {text}")),
        ).map_err(|e| format!("{prefix}: {e}"))?;
        check(stop)?;
        files.push(clip.clone());
        let mut sidecar = None;
        if let Some(input) = subtitle {
            let name = format!("{base}.srt");
            if input.write_trimmed(&destination.join(&name), item.start_ms, item.end_ms)? {
                files.push(name.clone());
                sidecar = Some(name);
            }
        }
        let mut entry = serde_json::json!({
            "role": role,
            "name": item.label,
            "start_ms": item.start_ms,
            "end_ms": item.end_ms,
            "video": clip,
            "captions": sidecar,
            "framing":item_style.label(),
            "focus_x_pct":item_style.focus_x,
            "focus_y_pct":item_style.focus_y,
            "burned_word_captions":item_style.burn_captions,
        });
        if item_style.framing == crate::render_style::Framing::StackedTwoGuest {
            entry["bottom_x_pct"] = serde_json::json!(item_style.bottom_x);
            entry["bottom_y_pct"] = serde_json::json!(item_style.bottom_y);
            entry["stack_zoom_pct"] = serde_json::json!(item_style.stack_zoom);
        }
        if let Some(review) = audio_review {
            entry["audio_review"] = review.value();
        }
        items.push(entry);
    }
    // Source must still be exact before final manifest publication.
    verify(project, "Rechecking source", stop, report)?;
    let mut manifest = serde_json::json!({
        "version": 1,
        "audio": audio.name(),
        "source_sha256": project.source_sha256,
        "selects": items,
    });
    if let Some(revision) = selection.revision {
        manifest["revision"] = serde_json::json!({
            "kind": "single_clip",
            "original_selection_index": revision.index + 1,
            "original_selection_count": project.selects.len(),
            "project_filename": revision.project_filename,
        });
    }
    let mut file = tempfile::NamedTempFile::new_in(destination)
        .map_err(|error| format!("Prepare export manifest: {error}"))?;
    serde_json::to_writer_pretty(&mut file, &manifest)
        .map_err(|error| format!("Write export manifest: {error}"))?;
    file.write_all(b"\n")
        .and_then(|()| file.as_file().sync_all())
        .map_err(|error| format!("Save export manifest: {error}"))?;
    file.persist_noclobber(destination.join("selects.json"))
        .map_err(|error| format!("Publish export manifest: {error}"))?;
    files.push("selects.json".into());
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::Word;
    use std::sync::atomic::Ordering;

    fn two_clips(folder: &Path) -> Project {
        let source = folder.join("source video.mp4");
        let made = crate::media_tools::command("ffmpeg")
            .args([
                "-v", "error", "-nostdin", "-n", "-f", "lavfi", "-i",
                "color=c=black:s=64x64:r=10:d=3", "-c:v", "libx264", "-threads", "1",
            ])
            .arg(&source)
            .status()
            .unwrap();
        assert!(made.success());
        let mut project = Project::new(&source, vec![
            Select::new("first".into(), Role::Aroll, 0, 1000).unwrap(),
            Select::new("next".into(), Role::Broll, 1000, 2000).unwrap(),
        ]).unwrap();
        project.replace_words(vec![Word {
            text: "original".into(),
            start_ms: 100,
            end_ms: 400,
            confidence: None,
        }]).unwrap();
        project
    }

    #[test]
    fn clip_names_are_portable_bounded_and_optional() {
        let mut clip = Select::new(r#"../CON:<heat>|"cold"*?\."#.into(), Role::Clip, 0, 1000).unwrap();
        assert_eq!(clip_stem(4, &clip, false), "004-clip");
        assert_eq!(clip_stem(4, &clip, true), "004-con-heat-cold");
        clip.label = "CON".into();
        assert_eq!(clip_stem(4, &clip, true), "004-con");
        clip.label = "雪🎬...".into();
        assert_eq!(clip_stem(4, &clip, true), "004-clip");
        clip.label = "A".repeat(200);
        assert_eq!(clip_stem(4, &clip, true), format!("004-{}", "a".repeat(56)));
        clip.label = format!("{} tail", "a".repeat(55));
        assert_eq!(clip_stem(4, &clip, true), format!("004-{}", "a".repeat(55)));
    }

    #[test]
    fn named_package_and_revision_match_media_sidecars_and_manifest() {
        let tmp = tempfile::tempdir().unwrap();
        let mut project = two_clips(tmp.path());
        project.selects[0].label = "Heat / ideas".into();
        project.selects[1].label = "HEAT: ideas?".into();
        let captions = tmp.path().join("source.srt");
        fs::write(&captions, "1\n00:00:00,100 --> 00:00:01,900\nwords\n").unwrap();
        let package = tmp.path().join("clips");
        let revised = next_revision_path(&package, 1).unwrap();
        for (folder, revision) in [(&package, None), (&revised, Some(1))] {
            export_clips_controlled(
                &project, folder, Some(&captions), media::AudioMode::Original,
                RenderStyle::default(),
                PackageOptions { named_files: true, revision, project_path: None },
                &AtomicBool::new(false), &mut |_| {},
            ).unwrap();
            let manifest: serde_json::Value =
                serde_json::from_slice(&fs::read(folder.join("selects.json")).unwrap()).unwrap();
            let entries = manifest["selects"].as_array().unwrap();
            assert_eq!(entries.len(), if revision.is_some() { 1 } else { 2 });
            for (i, entry) in entries.iter().enumerate() {
                let index = revision.unwrap_or(i);
                let stem = format!("{:03}-heat-ideas", index + 1);
                assert_eq!(entry["name"], project.selects[index].label);
                assert_eq!(entry["role"], role_name(project.selects[index].role));
                for (key, extension) in [("video", "mp4"), ("captions", "srt")] {
                    let file = format!("{stem}.{extension}");
                    assert_eq!(entry[key], file);
                    assert!(folder.join(file).is_file());
                }
            }
        }
    }

    #[test]
    fn revision_paths_keep_one_suffix_and_skip_existing_entries() {
        let tmp = tempfile::tempdir().unwrap();
        let package = tmp.path().join("Friday cut-v002");
        fs::create_dir(&package).unwrap();
        let first = next_revision_path(&package, 3).unwrap();
        assert_eq!(first, tmp.path().join("Friday cut-v002-clip-004-v001"));
        assert!(!first.exists());
        fs::create_dir(&first).unwrap();
        let second = next_revision_path(&first, 3).unwrap();
        assert_eq!(second, tmp.path().join("Friday cut-v002-clip-004-v002"));
        fs::write(&second, b"occupied").unwrap();
        let third = tmp.path().join("Friday cut-v002-clip-004-v003");
        assert_eq!(next_revision_path(&package, 3).unwrap(), third);
        assert_eq!(next_revision_path(&first, 3).unwrap(), third);
        assert_eq!(next_revision_path(&first, 0).unwrap(), tmp.path().join("Friday cut-v002-clip-001-v001"));
        assert_eq!(fs::read(&second).unwrap(), b"occupied");
        assert!(next_revision_path(&package, usize::MAX).is_err());
        assert!(next_revision_path(Path::new(""), 0).is_err());
    }

    #[test]
    fn revision_only_exports_the_explicit_clip_with_style_and_provenance() {
        let tmp = tempfile::tempdir().unwrap();
        let mut project = two_clips(tmp.path());
        project.selects.push(Select::new("third".into(), Role::Aroll, 2000, 3000).unwrap());
        project.selects.push(Select::new("new cut".into(), Role::Clip, 1000, 1800).unwrap());
        project.replace_words(vec![Word {
            text: "burned".into(), start_ms: 1200, end_ms: 1400, confidence: None,
        }]).unwrap();
        let previous = tmp.path().join("package");
        fs::create_dir(&previous).unwrap();
        fs::write(previous.join("004-clip.mp4"), b"previous render").unwrap();
        let target = next_revision_path(&previous, 3).unwrap();
        let srt = tmp.path().join("external.srt");
        fs::write(&srt, "1\n00:00:01,100 --> 00:00:01,700\nsidecar\n").unwrap();
        let style = RenderStyle {
            framing: crate::render_style::Framing::VerticalCrop,
            focus_x: 40, focus_y: 50, burn_captions: true,
            ..RenderStyle::default()
        };
        let stop = AtomicBool::new(false);
        let mut events = Vec::new();
        export_revision_controlled(
            &project, &target, 3, Some(Path::new(r"C:\private\Review-v013.json")),
            Some(&srt), media::AudioMode::Normalize, style, &stop, &mut |s| events.push(s),
        ).unwrap();
        assert!(events.iter().any(|s| s.starts_with("Revising clip 004")));
        assert_eq!(fs::read_dir(&target).unwrap().count(), 3);
        let rendered = media::probe(&target.join("004-clip.mp4")).unwrap();
        assert_eq!((rendered.width, rendered.height), (720, 1280));
        let captions = fs::read_to_string(target.join("004-clip.srt")).unwrap();
        assert!(captions.contains("00:00:00,100 --> 00:00:00,700"));
        assert!(captions.contains("sidecar"));
        let raw = fs::read_to_string(target.join("selects.json")).unwrap();
        assert!(!raw.contains("private"));
        let manifest: serde_json::Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(manifest["version"], 1);
        assert_eq!(manifest["source_sha256"], project.source_sha256);
        assert_eq!(manifest["revision"]["kind"], "single_clip");
        assert_eq!(manifest["revision"]["original_selection_index"], 4);
        assert_eq!(manifest["revision"]["original_selection_count"], 4);
        assert_eq!(manifest["revision"]["project_filename"], "Review-v013.json");
        assert_eq!(manifest["selects"].as_array().unwrap().len(), 1);
        let clip = &manifest["selects"][0];
        assert_eq!(clip["start_ms"], 1000);
        assert_eq!(clip["end_ms"], 1800);
        assert_eq!(clip["video"], "004-clip.mp4");
        assert_eq!(clip["captions"], "004-clip.srt");
        assert_eq!(clip["framing"], "vertical_crop");
        assert_eq!(clip["focus_x_pct"], 40);
        assert_eq!(clip["burned_word_captions"], true);
        assert_eq!(clip["audio_review"]["status"], "no_audio");
        assert_eq!(fs::read(previous.join("004-clip.mp4")).unwrap(), b"previous render");
        project.verify_source().unwrap();
    }

    #[test]
    fn revision_rejects_missing_selection_source_changes_cancellation_and_late_collision() {
        let tmp = tempfile::tempdir().unwrap();
        let project = two_clips(tmp.path());
        let target = next_revision_path(&tmp.path().join("package"), 1).unwrap();
        let stop = AtomicBool::new(false);
        let run = |index, report: &mut dyn FnMut(String)| {
            export_revision_controlled(
                &project, &target, index, None, None, media::AudioMode::Original,
                RenderStyle::default(), &stop, report,
            )
        };
        assert!(run(2, &mut |_| {}).is_err());
        let result = run(1, &mut |text| {
            if text.starts_with("Rechecking source") {
                stop.store(true, Ordering::Relaxed);
            }
        });
        assert_eq!(result.unwrap_err(), "Cancelled.");
        assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 1);
        stop.store(false, Ordering::Relaxed);
        let result = run(1, &mut |text| {
            if text.starts_with("Saving verified") {
                fs::create_dir(&target).unwrap();
                fs::write(target.join("selects.json"), b"existing").unwrap();
            }
        });
        assert!(result.is_err());
        assert_eq!(fs::read(target.join("selects.json")).unwrap(), b"existing");
        assert_eq!(fs::read_dir(&target).unwrap().count(), 1);
        let next = next_revision_path(&target, 1).unwrap();
        fs::write(&project.source, b"changed synthetic source").unwrap();
        let result = export_revision_controlled(
            &project, &next, 1, None, None, media::AudioMode::Original,
            RenderStyle::default(), &stop, &mut |_| {},
        );
        assert!(result.unwrap_err().contains("differ"));
        assert!(!next.exists());
    }

    #[test]
    fn cancelling_second_clip_leaves_no_partial_package_and_can_retry() {
        let tmp = tempfile::tempdir().unwrap();
        let project = two_clips(tmp.path());
        let target = tmp.path().join("new package");
        let stop = AtomicBool::new(false);
        let mut events = Vec::new();
        let result = export_styled_controlled(
            &project, &target, None, media::AudioMode::Original, RenderStyle::default(),
            &stop, &mut |text| {
                if text.starts_with("Clip 2 of 2") {
                    stop.store(true, Ordering::Relaxed);
                }
                events.push(text);
            },
        );
        assert_eq!(result.unwrap_err(), "Cancelled.");
        assert!(events.iter().any(|t| t.starts_with("Clip 1 of 2") && t.contains("Checking video")));
        assert!(!target.exists());
        assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 1);
        project.verify_source().unwrap();
        stop.store(false, Ordering::Relaxed);
        export_styled_controlled(
            &project, &target, None, media::AudioMode::Original, RenderStyle::default(),
            &stop, &mut |text| events.push(text),
        ).unwrap();
        assert!(events.iter().any(|t| t.starts_with("Rechecking source")));
        assert!(target.join("001-a-roll.srt").is_file());
        assert!(target.join("002-b-roll.mp4").is_file());
        let manifest = target.join("selects.json");
        let original = fs::read(&manifest).unwrap();
        assert!(export(&project, &target, None).is_err());
        assert_eq!(fs::read(manifest).unwrap(), original);
    }

    #[test]
    fn vertical_cancel_during_recheck_and_late_output_collision_are_safe() {
        let tmp = tempfile::tempdir().unwrap();
        let project = two_clips(tmp.path());
        let target = tmp.path().join("new.mp4");
        let stop = AtomicBool::new(false);
        let run = |report: &mut dyn FnMut(String)| export_vertical_controlled(
            &project, &target, 0, 1000, media::AudioMode::Original,
            RenderStyle::default().resolved(true), &stop, report,
        );
        let result = run(&mut |text| {
            if text.starts_with("Rechecking source") {
                stop.store(true, Ordering::Relaxed);
            }
        });
        assert_eq!(result.unwrap_err(), "Cancelled.");
        assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 1);
        stop.store(false, Ordering::Relaxed);
        let result = run(&mut |text| {
            if text.starts_with("Rechecking source") && !target.exists() {
                fs::write(&target, b"unrelated existing file").unwrap();
            }
        });
        assert!(result.is_err());
        assert_eq!(fs::read(&target).unwrap(), b"unrelated existing file");
        assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 2);
        project.verify_source().unwrap();
    }

    #[test]
    fn controlled_timeline_cancel_then_save() {
        let tmp = tempfile::tempdir().unwrap();
        let project = two_clips(tmp.path());
        let target = tmp.path().join("output.otio");
        let stop = AtomicBool::new(false);
        let result = export_timeline_controlled(&project, &target, &stop, &mut |text| {
            if text.contains("clip 2 of 2") {
                stop.store(true, Ordering::Relaxed);
            }
        });
        assert_eq!(result.unwrap_err(), "Cancelled.");
        assert!(!target.exists());
        stop.store(false, Ordering::Relaxed);
        export_timeline_controlled(&project, &target, &stop, &mut |_| {}).unwrap();
        let timeline: serde_json::Value = serde_json::from_slice(&fs::read(&target).unwrap()).unwrap();
        assert_eq!(timeline["tracks"]["children"][0]["children"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn edited_words_export_as_source_relative_sidecar() {
        let temp = tempfile::tempdir().unwrap();
        let media = temp.path().join("source.mp4");
        let rc = crate::media_tools::command("ffmpeg")
            .args([
                "-v",
                "error",
                "-nostdin",
                "-n",
                "-f",
                "lavfi",
                "-i",
                "color=c=black:s=64x64:r=10",
                "-f",
                "lavfi",
                "-i",
                "anullsrc=r=16000:cl=mono",
                "-t",
                "3",
                "-c:v",
                "libx264",
                "-c:a",
                "aac",
                "-threads",
                "1",
            ])
            .arg(&media)
            .status()
            .unwrap();
        assert!(rc.success());
        let mut project = Project::new(
            &media,
            vec![Select::new("edit".into(), Role::Aroll, 1000, 2000).unwrap()],
        )
        .unwrap();
        project
            .replace_words(vec![Word {
                text: "corrected".into(),
                start_ms: 1100,
                end_ms: 1500,
                confidence: None,
            }])
            .unwrap();
        let destination = temp.path().join("exports");
        export(&project, &destination, None).unwrap();
        let srt = fs::read_to_string(destination.join("001-a-roll.srt")).unwrap();
        assert!(srt.contains("00:00:00,100 --> 00:00:00,500"));
        assert!(srt.contains("corrected"));
        assert!(destination.join("001-a-roll.mp4").is_file());
        assert!(destination.join("selects.json").is_file());
        let original: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(destination.join("selects.json")).unwrap())
                .unwrap();
        assert!(original["selects"][0].get("audio_review").is_none());
        assert!(original.get("revision").is_none());
        let normalized = temp.path().join("normalized");
        export_with_audio(&project, &normalized, None, media::AudioMode::Normalize).unwrap();
        let manifest: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(normalized.join("selects.json")).unwrap())
                .unwrap();
        assert_eq!(manifest["selects"][0]["audio_review"]["status"], "silent");
        assert!(manifest["selects"][0]["audio_review"]["integrated_lufs"].is_null());
    }
}
