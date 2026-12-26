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
    export_with_profile(project, destination, subtitle, None)
}

pub fn export_with_profile(
    project: &Project,
    destination: &Path,
    subtitle: Option<&Path>,
    profile: Option<media::ExportProfile>,
) -> Result<(), String> {
    if project.selects.is_empty() {
        return Err("Add at least one select before exporting.".into());
    }
    let captions = subtitle.map(captions::Captions::read).transpose()?;
    let source = media::ExportSource::open(&project.source)?;
    for item in &project.selects {
        source.check_range(item.start_ms, item.end_ms)?;
    }
    if let Some(profile) = profile {
        source.check_profile(profile)?;
    }
    fs::create_dir(destination).map_err(|error| format!("Create a new export folder: {error}"))?;
    let result = write_selects(project, &source, destination, captions.as_ref(), profile);
    result.map_err(|error| format!("Export incomplete in {}: {error}", destination.display()))
}

fn write_selects(
    project: &Project,
    source: &media::ExportSource,
    destination: &Path,
    subtitle: Option<&captions::Captions>,
    profile: Option<media::ExportProfile>,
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
        source.export_with_profile(
            &destination.join(&clip),
            item.start_ms,
            item.end_ms,
            profile.unwrap_or(if item.role == Role::Clip {
                media::ExportProfile::Vertical
            } else {
                media::ExportProfile::SourceQuality
            }),
        )?;
        let mut sidecar = None;
        if let Some(input) = subtitle {
            let name = format!("{base}.srt");
            if input.write_trimmed(&destination.join(&name), item.start_ms, item.end_ms)? {
                sidecar = Some(name);
            }
        }
        items.push(serde_json::json!({
            "role": role,
            "name": item.label,
            "start_ms": item.start_ms,
            "end_ms": item.end_ms,
            "video": clip,
            "captions": sidecar,
        }));
    }
    fs::write(
        destination.join("caption-handoff.html"),
        include_str!("../web/handoff.html"),
    )
    .map_err(|error| format!("Write caption handoff: {error}"))?;
    let manifest = serde_json::json!({
        "version": 1,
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
