use crate::{
    captions, media,
    project::{Project, Role},
};
use std::{fs, io::Write, path::Path};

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
    project.verify_source()?;
    if project.selects.is_empty() {
        return Err("Add at least one select before exporting.".into());
    }
    let captions = if let Some(path) = subtitle {
        Some(captions::Captions::read(path)?)
    } else if !project.words.is_empty() {
        Some(captions::Captions::from_words(&project.words)?)
    } else {
        None
    };
    let source = media::ExportSource::open(&project.source)?;
    for item in &project.selects {
        source.check_style(
            item.start_ms,
            item.end_ms,
            style.resolved(item.role == Role::Clip),
            &project.words,
        )?;
    }
    if style.manual() && project.selects.len() != 1 {
        return Err("Manual framing requires reviewing one selection at a time.".into());
    }
    fs::create_dir(destination).map_err(|error| format!("Create a new export folder: {error}"))?;
    let result = write_selects(
        project,
        &source,
        destination,
        captions.as_ref(),
        audio,
        style,
    );
    result.map_err(|error| format!("Export incomplete in {}: {error}", destination.display()))
}

fn write_selects(
    project: &Project,
    source: &media::ExportSource,
    destination: &Path,
    subtitle: Option<&captions::Captions>,
    audio: media::AudioMode,
    style: crate::render_style::RenderStyle,
) -> Result<(), String> {
    let mut items = Vec::new();
    for (index, item) in project.selects.iter().enumerate() {
        let role = match item.role {
            Role::Aroll => "a-roll",
            Role::Broll => "b-roll",
            Role::Clip => "clip",
        };
        let base = format!("{:03}-{role}", index + 1);
        let clip = format!("{base}.mp4");
        let item_style = style.resolved(item.role == Role::Clip);
        let audio_review = source.export_styled_report(
            &destination.join(&clip),
            item.start_ms,
            item.end_ms,
            item_style,
            &project.words,
            audio,
        )?;
        let mut sidecar = None;
        if let Some(input) = subtitle {
            let name = format!("{base}.srt");
            if input.write_trimmed(&destination.join(&name), item.start_ms, item.end_ms)? {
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
    project.verify_source()?;
    let manifest = serde_json::json!({
        "version": 1,
        "audio": audio.name(),
        "source_sha256": project.source_sha256,
        "selects": items,
    });
    let mut file = tempfile::NamedTempFile::new_in(destination)
        .map_err(|error| format!("Prepare export manifest: {error}"))?;
    serde_json::to_writer_pretty(&mut file, &manifest)
        .map_err(|error| format!("Write export manifest: {error}"))?;
    file.write_all(b"\n")
        .and_then(|()| file.as_file().sync_all())
        .map_err(|error| format!("Save export manifest: {error}"))?;
    file.persist_noclobber(destination.join("selects.json"))
        .map_err(|error| format!("Publish export manifest: {error}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{analysis::Word, project::Select};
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
        let normalized = temp.path().join("normalized");
        export_with_audio(&project, &normalized, None, media::AudioMode::Normalize).unwrap();
        let manifest: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(normalized.join("selects.json")).unwrap())
                .unwrap();
        assert_eq!(manifest["selects"][0]["audio_review"]["status"], "silent");
        assert!(manifest["selects"][0]["audio_review"]["integrated_lufs"].is_null());
    }
}
