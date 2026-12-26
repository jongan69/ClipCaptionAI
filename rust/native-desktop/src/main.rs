#[cfg(feature = "web")]
mod web;

#[cfg(feature = "desktop")]
mod app;
mod doctor;
#[cfg(feature = "desktop")]
mod timeline;

use clipcaptionai_native::project::Project;
use clipcaptionai_native::{captions, demo, export_timeline, media, package, parse_seconds};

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
        "  --trim-srt INPUT OUTPUT START END
",
        "  --export-selects PROJECT NEW_FOLDER [SOURCE_SRT] [--normalize-audio]
",
        "  --export-timeline PROJECT OUTPUT.otio"
    );
    match arguments {
        [command] if command == "--help" || command == "-h" => {
            println!("{usage}");
            return Ok(());
        }
        [command] if command == "--doctor" => return doctor::run(),
        [command] if command == "--local-setup" => {
            use clipcaptionai_native::analysis::{default_cache, hardware, Model};
            let h = hardware();
            println!("{} logical CPUs; RAM {:?} bytes; NVIDIA VRAM {:?} MiB; suggested {} (backend not benchmarked)",h.logical_cpus,h.ram_bytes,h.gpu_vram_mib,h.recommended());
            println!("Default cache free bytes: {:?}", h.cache_free_bytes);
            println!("Local cache: {}", default_cache().display());
            println!(
                "Detected local decoder: {:?}",
                clipcaptionai_native::analysis::discover_decoder()
            );
            println!(
                "Detected recommended model: {:?}",
                clipcaptionai_native::analysis::discover_model(h.recommended())
            );
            println!("Install the MIT whisper.cpp CLI from https://github.com/ggml-org/whisper.cpp/releases (no automatic download).");
            for model in Model::ALL {
                println!(
                    "{} | {} | SHA256 {} | MIT | {}",
                    model,
                    model.size(),
                    model.sha256(),
                    model.source()
                );
            }
            return Ok(());
        }
        [command, input, cache, decoder, model, output, rest @ ..]
            if command == "--analyze-project" && rest.len() <= 1 =>
        {
            use clipcaptionai_native::analysis::{self, Model, Setup};
            let gpu = match rest.first().and_then(|x| x.to_str()) {
                None | Some("cpu") => false,
                Some("gpu") => true,
                _ => return Err(usage.into()),
            };
            let model = std::path::PathBuf::from(model);
            let kind = Model::infer(&model).ok_or("Select a supported official model filename.")?;
            let out = Path::new(output);
            if out.exists() {
                return Err("Choose a new project snapshot filename.".into());
            }
            let mut project = Project::new(Path::new(input), Vec::new())?;
            let setup = Setup {
                decoder: std::path::PathBuf::from(decoder),
                model,
                kind,
                gpu,
                cache: std::path::PathBuf::from(cache),
                expected_decoder_sha256: None,
            };
            let result = analysis::analyze(
                &project,
                &setup,
                &std::sync::atomic::AtomicBool::new(false),
                |done, total| eprintln!("Local transcription {done}/{total}"),
            )?;
            project.replace_words(result.words)?;
            project.save(out)?;
            println!(
                "{}",
                serde_json::json!({"chunks":result.chunks,"resumed":result.resumed,"words":project.words.len(),"suggestions":result.suggestions.iter().map(|s|serde_json::json!({"start_ms":s.start_ms,"end_ms":s.end_ms,"text":s.text,"score":s.score,"reason":s.reason})).collect::<Vec<_>>() })
            );
            return Ok(());
        }
        [command, destination] if command == "--demo" => return demo::run(Path::new(destination)),
        [command, input, output, rest @ ..]
            if command == "--export-selects" || command == "--export-timeline" =>
        {
            let project = Project::open(Path::new(input))?;
            if command == "--export-timeline" && rest.is_empty() {
                project.verify_source()?;
                return export_timeline(&project, Path::new(output));
            }
            if command == "--export-selects" && rest.len() <= 2 {
                let normalize = rest.iter().any(|v| v == "--normalize-audio");
                if rest.iter().filter(|&v| v == "--normalize-audio").count() > 1 {
                    return Err(usage.into());
                }
                let subtitles = rest
                    .iter()
                    .filter(|&v| v != "--normalize-audio")
                    .collect::<Vec<_>>();
                if subtitles.len() > 1 {
                    return Err(usage.into());
                }
                return package::export_with_audio(
                    &project,
                    Path::new(output),
                    subtitles.first().map(Path::new),
                    if normalize {
                        media::AudioMode::Normalize
                    } else {
                        media::AudioMode::Original
                    },
                );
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
        Some("--export-normalized") => {
            media::export_with_audio(input, output, start, end, media::AudioMode::Normalize)
        }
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
