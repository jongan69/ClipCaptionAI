#[cfg(feature = "web")]
mod web;

#[cfg(feature = "desktop")]
mod app;
mod doctor;

use clipcaptionai_native::project::Project;
use clipcaptionai_native::{
    captions, demo, export_timeline, media, moments, package, parse_seconds,
};

fn main() -> std::process::ExitCode {
    let arguments: Vec<_> = std::env::args_os().skip(1).collect();
    let result = if arguments.as_slice() == ["--serve-web"] {
        run_web()
    } else if arguments.is_empty() {
        run_desktop()
    } else {
        run_cli(&arguments)
    };
    match result {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            std::process::ExitCode::FAILURE
        }
    }
}

fn run_cli(arguments: &[std::ffi::OsString]) -> Result<(), String> {
    use std::path::Path;

    let usage = concat!(
        "ClipCaptionAI native clipping workbench
",
        "  --doctor                         Check the local media tools
",
        "  --demo NEW_FOLDER                Create an example project and exports
",
        "  --serve-web                      Open a local browser workbench (web feature)
",
        "  --export INPUT OUTPUT START END  Export a vertical MP4 using seconds
",
        "  --find-moments INPUT             Print suggested audio ranges as JSON\n",
        "  --trim-srt INPUT OUTPUT START END
",
        "  --export-selects PROJECT NEW_FOLDER [SOURCE_SRT]
",
        "  --export-timeline PROJECT OUTPUT.otio"
    );
    match arguments {
        [command] if command == "--help" || command == "-h" => {
            println!("{usage}");
            return Ok(());
        }
        [command] if command == "--doctor" => return doctor::run(),
        [command, destination] if command == "--demo" => return demo::run(Path::new(destination)),
        [command, input] if command == "--find-moments" => {
            let input = Path::new(input);
            let source = media::probe(input)?;
            let rows: Vec<_> = moments::suggest(input, source.duration_ms)?
                .into_iter()
                .map(|select| {
                    serde_json::json!({
                        "label": select.label,
                        "start_ms": select.start_ms,
                        "end_ms": select.end_ms,
                    })
                })
                .collect();
            println!("{}", serde_json::Value::Array(rows));
            return Ok(());
        }
        [command, input, output, rest @ ..]
            if command == "--export-selects" || command == "--export-timeline" =>
        {
            let project = Project::open(Path::new(input))?;
            project.verify_source()?;
            if command == "--export-timeline" && rest.is_empty() {
                return export_timeline(&project, Path::new(output));
            }
            if command == "--export-selects" && rest.len() <= 1 {
                return package::export(&project, Path::new(output), rest.first().map(Path::new));
            }
            return Err(usage.into());
        }
        _ => {}
    }
    let [command, input, output, start, end] = arguments else {
        return Err(usage.into());
    };
    let input = Path::new(input);
    let output = Path::new(output);
    let read_time = |value: &std::ffi::OsStr| {
        value
            .to_str()
            .and_then(parse_seconds)
            .ok_or_else(|| "Enter a valid time in seconds.".to_string())
    };
    let start = read_time(start)?;
    let end = read_time(end)?;
    match command.to_str() {
        Some("--export") => media::export(input, output, start, end),
        Some("--trim-srt") => captions::trim_file(input, output, start, end),
        _ => Err(usage.into()),
    }
}

#[cfg(feature = "desktop")]
fn run_desktop() -> Result<(), String> {
    app::run()
}

#[cfg(not(feature = "desktop"))]
fn run_desktop() -> Result<(), String> {
    Err("This build has no desktop interface. Provide an export command.".into())
}

#[cfg(feature = "web")]
fn run_web() -> Result<(), String> {
    web::run()
}

#[cfg(not(feature = "web"))]
fn run_web() -> Result<(), String> {
    Err("Rebuild with --features web to serve the browser interface.".into())
}
