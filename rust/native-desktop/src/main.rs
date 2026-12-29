#![cfg_attr(all(windows, feature = "editor", not(test)), windows_subsystem = "windows")]

#[cfg(all(windows, feature = "editor", not(test)))]
mod windows_stdio;

#[cfg(feature = "nearby")]
mod nearby;
#[cfg(feature = "web")]
mod web;

#[cfg(feature = "editor")]
mod app;
mod doctor;
#[cfg(feature = "editor")]
mod timeline;

use clipcaptionai_native::project::Project;
use clipcaptionai_native::{captions, companion, demo, export_timeline, media, package, parse_seconds};

fn main() -> std::process::ExitCode {
    let arguments: Vec<_> = std::env::args_os().skip(1).collect();
    #[cfg(all(windows, feature = "editor", not(test)))]
    windows_stdio::initialize(arguments.is_empty());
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
            #[cfg(all(windows, feature = "editor", not(test)))]
            if arguments.is_empty() {
                windows_stdio::startup_error(&error);
            }
            std::process::ExitCode::FAILURE
        }
    }
}

fn preview_role(
    style: clipcaptionai_native::render_style::RenderStyle,
    clips: &[clipcaptionai_native::project::Select],
    start: u64, end: u64,
) -> Result<clipcaptionai_native::render_style::RenderStyle, String> {
    use clipcaptionai_native::{project::Role, render_style::Framing};
    if style.framing != Framing::ByRole { return Ok(style); }
    let mut roles = clips.iter().filter(|s| (s.start_ms,s.end_ms)==(start,end))
        .map(|s| s.role == Role::Clip);
    // An arbitrary source range without a saved role retains source framing.
    let vertical = roles.next().unwrap_or(false);
    if roles.any(|v| v != vertical) {
        return Err("Multiple roles use these times. Choose --framing=source or fit for preview.".into());
    }
    Ok(style.resolved(vertical))
}

#[test]
fn role_preview_follows_the_selected_export_and_rejects_ambiguity() {
    use clipcaptionai_native::{project::{Role,Select}, render_style::{RenderStyle,Framing}};
    let mut clips=vec![Select::new("Pick".into(),Role::Clip,0,5000).unwrap()];
    let style=RenderStyle::default();
    assert_eq!(preview_role(style,&clips,0,5000).unwrap().framing,Framing::VerticalFit);
    assert_eq!(preview_role(style,&clips,0,4000).unwrap().framing,Framing::Source);
    clips.push(Select::new("Other".into(),Role::Aroll,0,5000).unwrap());
    assert!(preview_role(style,&clips,0,5000).is_err());
    assert!(preview_role(style.resolved(true),&clips,0,5000).is_ok());
}

fn style_options(
    rest: &[std::ffi::OsString],
    allow_crop: bool,
) -> Result<
    (
        clipcaptionai_native::render_style::RenderStyle,
        media::AudioMode,
        Option<&std::ffi::OsStr>,
    ),
    String,
> {
    use clipcaptionai_native::render_style::{Framing, RenderStyle};
    let mut style = RenderStyle::default();
    let mut audio = media::AudioMode::Original;
    let mut subtitle = None;
    let mut framing_seen = false;
    for item in rest {
        match item.to_str() {
            Some("--normalize-audio") if audio == media::AudioMode::Original => {
                audio = media::AudioMode::Normalize
            }
            Some("--burn-captions") if !style.burn_captions => style.burn_captions = true,
            Some(flag) if flag.starts_with("--framing=") && !framing_seen => {
                framing_seen = true;
                let value = &flag[10..];
                style.framing=match value{
                    "source"=>Framing::Source,"fit"=>Framing::VerticalFit,"role"=>Framing::ByRole,
                    v if allow_crop&&v.starts_with("crop-")=>{
                        let parts=v[5..].split('-').collect::<Vec<_>>();
                        if parts.len()!=2{return Err("Crop preview syntax is crop-X-Y (0-100).".into());}
                        style.focus_x=parts[0].parse::<u8>().ok().filter(|x|*x<=100).ok_or("Crop X must be 0-100.")?;
                        style.focus_y=parts[1].parse::<u8>().ok().filter(|x|*x<=100).ok_or("Crop Y must be 0-100.")?;
                        Framing::VerticalCrop
                    }
                    v if allow_crop&&v.starts_with("stack-")=>{
                        let parts=v[6..].split('-').map(str::parse::<u8>).collect::<Result<Vec<_>,_>>().map_err(|_|"Stack preview syntax is stack-TOPX-TOPY-BOTTOMX-BOTTOMY-SIZE.")?;
                        if parts.len()!=5 || parts[..4].iter().any(|x|*x>100) || !(40..=100).contains(&parts[4]) {return Err("Stack preview needs four 0-100 positions and 40-100 crop size.".into());}
                        style.focus_x=parts[0]; style.focus_y=parts[1]; style.bottom_x=parts[2]; style.bottom_y=parts[3]; style.stack_zoom=parts[4];
                        Framing::StackedTwoGuest
                    }
                    _=>return Err("Choose --framing=source, fit or role; manual framing export requires editor preview.".into())
                };
            }
            Some(v) if v.starts_with("--") => {
                return Err("Unknown or duplicate render option.".into())
            }
            _ if subtitle.is_none() => subtitle = Some(item.as_os_str()),
            _ => return Err("Only one source SRT override is supported.".into()),
        }
    }
    Ok((style, audio, subtitle))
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
        "  --suggest-exchanges PROJECT      Find fuller exchanges with extra setup and reply context\n",
        "  --suggest-podcast PROJECT        Rank question/answer moments from a saved local transcript\n",
        "  --trim-srt INPUT OUTPUT START END
",
        "  --export-selects PROJECT NEW_FOLDER [SOURCE_SRT] [--normalize-audio] [--burn-captions] [--framing=source|fit|role]
",
        "  --export-timeline PROJECT OUTPUT.otio\n",
        "  --export-companion PROJECT TIMELINE.json\n",
        "  --export-companion-media PROJECT NEW_FOLDER\n",
        "  --pair-companion PROJECT RETURN.json PRIVATE_IPV4 (nearby feature)\n",
        "  --apply-companion PROJECT TIMELINE.json NEW_PROJECT.json\n",
        "  --preview-export-frame PROJECT OUTPUT.png START END AT [--framing=source|fit|crop-X-Y|stack-TOPX-TOPY-BOTTOMX-BOTTOMY-SIZE] [--burn-captions]"
    );
    match arguments {
        [command] if command == "--help" || command == "-h" => {
            println!("{usage}");
            return Ok(());
        }
        [command] if command == "--doctor" => return doctor::run(),
        #[cfg(feature = "nearby")]
        [command, project, output, address] if command == "--pair-companion" => {
            return nearby::run(
                Project::open(Path::new(project))?,
                output.into(),
                address.to_str().ok_or("Invalid local IPv4 address.")?,
            );
        }
        [command, project, output] if command == "--export-companion-media" => {
            return companion::export_media(&Project::open(Path::new(project))?, Path::new(output));
        }
        [command, project, output] if command == "--export-companion" => {
            return companion::export(&Project::open(Path::new(project))?, Path::new(output));
        }
        [command, project, input, output] if command == "--apply-companion" => {
            let mut project = Project::open(Path::new(project))?;
            companion::apply(&mut project, Path::new(input))?;
            return project.save(Path::new(output));
        }
        [command] if command == "--local-setup" => {
            use clipcaptionai_native::analysis::{self, Model, Setup};
            let h = analysis::hardware();
            println!("{} logical CPUs; RAM {:?} bytes; NVIDIA VRAM {:?} MiB; suggested {} (backend not benchmarked)",h.logical_cpus,h.ram_bytes,h.gpu_vram_mib,h.recommended());
            println!("Default cache free bytes: {:?}", h.cache_free_bytes);
            let saved = analysis::load_setup();
            let origin = if saved.is_some() { "saved" } else { "first run" };
            let setup = saved.unwrap_or_else(|| {
                let (kind, model) = analysis::first_run_model(h.recommended());
                Setup {
                    decoder: analysis::discover_decoder().unwrap_or_default(),
                    model: model.unwrap_or_default(),
                    kind,
                    gpu: kind == Model::Turbo,
                    cache: analysis::default_cache(),
                    expected_decoder_sha256: None,
                }
            });
            println!("Local cache: {}", setup.cache.display());
            println!("Selected ({origin}): {} | try GPU: {}", setup.kind, setup.gpu);
            println!("Decoder path: {}", setup.decoder.display());
            println!("Model path: {}", setup.model.display());
            println!("{}", setup.file_summary());
            println!("Discovery only. No verification, inference or download performed.");
            if !analysis::local_file(&setup.decoder) {
                println!("MIT whisper.cpp CLI: https://github.com/ggml-org/whisper.cpp/releases");
            }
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
        [command, input] if command == "--suggest-podcast" || command == "--suggest-exchanges" => {
            let project = Project::open(Path::new(input))?;
            project.verify_source()?;
            if project.words.is_empty() { return Err("Analyze the local recording before requesting podcast moments.".into()); }
            let duration=media::probe(&project.source)?.duration_ms;
            let saved=project.selects.iter().map(|s|(s.start_ms,s.end_ms)).collect::<Vec<_>>();
            let candidates = if command == "--suggest-exchanges" {
                clipcaptionai_native::analysis::podcast::full_exchanges(&project.words, duration, &saved)
            } else {
                clipcaptionai_native::analysis::podcast::suggest(&project.words, duration, &saved)
            };
            println!("{}",serde_json::json!({"words":project.words.len(),"saved_selects":saved.len(),"suggestions":candidates.iter().map(|s|serde_json::json!({"start_ms":s.start_ms,"end_ms":s.end_ms,"text":s.text,"score":s.score,"reason":s.reason})).collect::<Vec<_>>() }));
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
            if command == "--export-selects" {
                let (style, audio, subtitle) = style_options(rest, false)?;
                return package::export_styled(
                    &project,
                    Path::new(output),
                    subtitle.map(Path::new),
                    audio,
                    style,
                );
            }
            return Err(usage.into());
        }
        [command, project, cache] if command == "--acoustic-review" => {
            let project = Project::open(Path::new(project))?;
            let duration = media::probe(&project.source)?.duration_ms;
            let result = clipcaptionai_native::analysis::acoustic_review::analyze_cached(
                &project,
                duration,
                Path::new(cache),
                &std::sync::atomic::AtomicBool::new(false),
            )?;
            println!("Local waveform: {} source-bound bins, {} acoustic-change hints, {} observed frames; duration {}ms.",result.waveform.len(),result.reaction_hints.len(),result.frame_count,result.key.duration_ms);
            return Ok(());
        }
        [command, project, output, start, end, at, rest @ ..]
            if command == "--preview-export-frame" =>
        {
            let read = |v: &std::ffi::OsStr| {
                v.to_str()
                    .and_then(parse_seconds)
                    .ok_or("Use valid timecode or seconds.")
            };
            let (style, audio, subtitle) = style_options(rest, true)?;
            if audio != media::AudioMode::Original || subtitle.is_some() {
                return Err("Frame preview uses edited timed words and no audio.".into());
            }
            let output = Path::new(output);
            if output
                .extension()
                .and_then(|v| v.to_str())
                .is_none_or(|v| !v.eq_ignore_ascii_case("png"))
                || output.symlink_metadata().is_ok()
            {
                return Err("Choose a new PNG filename.".into());
            }
            let mut project = Project::open(Path::new(project))?;
            let source = project.source.clone();
            project.relink(&source)?;
            let (start,end)=(read(start)?,read(end)?);
            let style=preview_role(style, &project.selects, start, end)?;
            let frame = media::ExportSource::open(&source)?.preview_styled(
                start,
                end,
                read(at)?,
                style,
                &project.words,
            )?;
            project.verify_preview_source()?;
            let parent = output
                .parent()
                .filter(|v| !v.as_os_str().is_empty())
                .unwrap_or(Path::new("."));
            let mut temp = tempfile::NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
            std::io::Write::write_all(&mut temp, &frame).map_err(|e| e.to_string())?;
            temp.persist_noclobber(output).map_err(|e| e.to_string())?;
            return Ok(());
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

#[cfg(feature = "editor")]
fn run_desktop() -> Result<(), String> {
    app::run()
}

#[cfg(not(feature = "editor"))]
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
