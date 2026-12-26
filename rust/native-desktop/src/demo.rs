use crate::{
    export_timeline, package,
    project::{Project, Role, Select},
};
use std::{
    fs::{self, File},
    io::Write,
    path::Path,
    process::Stdio,
};

const CAPTIONS: &str = "1\n00:00:00,500 --> 00:00:02,000\nSynthetic opening\n\n2\n00:00:04,500 --> 00:00:06,000\nSynthetic cutaway\n\n3\n00:00:08,500 --> 00:00:10,000\nSynthetic vertical clip\n";

pub fn run(destination: &Path) -> Result<(), String> {
    fs::create_dir(destination).map_err(|error| {
        format!(
            "Create a new demo folder at {}: {error}",
            destination.display()
        )
    })?;
    let destination = destination
        .canonicalize()
        .map_err(|error| format!("Open the new demo folder: {error}"))?;
    generate(&destination)
        .map_err(|error| format!("Demo incomplete in {}: {error}", destination.display()))?;
    println!("Demo complete: {}", destination.display());
    println!("Open project.json in ClipCaptionAI, or inspect selects/ and edit.otio.");
    Ok(())
}

fn generate(destination: &Path) -> Result<(), String> {
    let source = destination.join("source.mp4");
    let captions = destination.join("source.srt");
    let result = crate::media_tools::command("ffmpeg")
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-nostdin",
            "-n",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=640x360:rate=30:duration=12",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:sample_rate=48000:duration=12",
            "-map",
            "0:v:0",
            "-map",
            "1:a:0",
            "-c:v",
            "libx264",
            "-threads:v",
            "2",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
            "-movflags",
            "+faststart",
        ])
        .arg(&source)
        .stdin(Stdio::null())
        .output()
        .map_err(|error| format!("Start FFmpeg: {error}"))?;
    if !result.status.success() {
        return Err(format!(
            "Generate the synthetic MP4: {}",
            String::from_utf8_lossy(&result.stderr).trim()
        ));
    }
    File::create_new(&captions)
        .and_then(|mut file| file.write_all(CAPTIONS.as_bytes()))
        .map_err(|error| format!("Write demo captions: {error}"))?;

    let selects = [
        ("Opening", Role::Aroll, 500, 2500),
        ("Cutaway", Role::Broll, 4000, 6000),
        ("Short", Role::Clip, 8500, 10500),
    ]
    .into_iter()
    .map(|(label, role, start, end)| Select::new(label.into(), role, start, end))
    .collect::<Result<Vec<_>, _>>()?;

    let project = Project::new(&source, selects)?;
    project.save(&destination.join("project.json"))?;
    package::export(&project, &destination.join("selects"), Some(&captions))?;
    export_timeline(&project, &destination.join("edit.otio"))
}
