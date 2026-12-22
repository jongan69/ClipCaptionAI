use crate::{
    captions, media,
    project::{Project, Role},
};
use std::{fs, path::Path};

pub fn export(
    project: &Project,
    destination: &Path,
    subtitle: Option<&Path>,
) -> Result<(), String> {
    if project.selects.is_empty() {
        return Err("Add at least one select before exporting.".into());
    }
    if subtitle.is_some_and(|source| !source.is_file()) {
        return Err("Choose an existing SRT file or leave the captions path empty.".into());
    }
    let duration = media::probe(&project.source)?.duration_ms;
    if project
        .selects
        .iter()
        .any(|item| item.end_ms > duration || item.end_ms - item.start_ms > 180_000)
    {
        return Err(
            "Every select must fit inside the footage and be at most three minutes.".into(),
        );
    }
    fs::create_dir(destination).map_err(|error| format!("Create a new export folder: {error}"))?;
    let result = write_selects(project, destination, subtitle);
    result.map_err(|error| format!("Export incomplete in {}: {error}", destination.display()))
}

fn write_selects(
    project: &Project,
    destination: &Path,
    subtitle: Option<&Path>,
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
        media::export_select(
            &project.source,
            &destination.join(&clip),
            item.start_ms,
            item.end_ms,
            item.role == Role::Clip,
        )?;
        let mut sidecar = None;
        if let Some(input) = subtitle {
            let name = format!("{base}.srt");
            match captions::trim_file(
                input,
                &destination.join(&name),
                item.start_ms as f64 / 1000.0,
                item.end_ms as f64 / 1000.0,
            ) {
                Ok(()) => sidecar = Some(name),
                Err(error) if error == captions::NO_OVERLAP => {}
                Err(error) => return Err(error),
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
    let manifest = serde_json::json!({
        "version": 1,
        "source_sha256": project.source_sha256,
        "selects": items,
    });
    let file = fs::File::create_new(destination.join("selects.json"))
        .map_err(|error| format!("Create export manifest: {error}"))?;
    serde_json::to_writer_pretty(&file, &manifest)
        .map_err(|error| format!("Write export manifest: {error}"))?;
    file.sync_all()
        .map_err(|error| format!("Save export manifest: {error}"))
}
