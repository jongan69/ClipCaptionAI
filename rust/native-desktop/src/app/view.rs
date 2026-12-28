//! Focused editor workspace: UI dispatches typed messages only.
use super::*;
use iced::widget::{
    button, checkbox, column, container, image, pick_list, progress_bar, row, scrollable, text,
    text_input, Column,
};
use iced::{Alignment, Color};
const ACCENT: Color = Color::from_rgb(0.34, 0.82, 0.80);
const MUTED: Color = Color::from_rgb(0.65, 0.72, 0.76);
fn title(label: &str) -> iced::widget::Text<'_> {
    text(label).size(22).color(ACCENT)
}
fn note(label: &str) -> iced::widget::Text<'_> {
    text(label).size(13).color(MUTED)
}
fn card<'a>(body: impl Into<Element<'a, Message>>) -> iced::widget::Container<'a, Message> {
    container(body)
        .padding(12)
        .style(|_: &iced::Theme| container::Style {
            background: Some(iced::Background::Color(Color::from_rgb8(25, 29, 36))),
            text_color: Some(Color::from_rgb8(229, 234, 237)),
            border: iced::Border {
                color: Color::from_rgb8(52, 61, 73),
                width: 1.0,
                radius: 8.0.into(),
            },
            ..Default::default()
        })
}
fn ready(app: &App) -> bool {
    !app.busy
        && app
            .loaded
            .as_ref()
            .is_some_and(|(p, _)| p == std::path::Path::new(app.source.trim()))
}
fn compact(app: &App) -> bool {
    app.viewport
        .is_some_and(|s| s.width < 990.0 || s.height < 650.0)
}
fn tc(ms: u64) -> String {
    format!(
        "{:02}:{:02}:{:02}.{:03}",
        ms / 3600000,
        (ms / 60000) % 60,
        (ms / 1000) % 60,
        ms % 1000
    )
}
pub(super) fn render(app: &App) -> Element<'_, Message> {
    if app.discard.is_some() {
        return container(
            column![
                title("Unsaved changes"),
                text("Apply and save your clips before leaving, or discard this draft."),
                row![
                    button("Keep editing").on_press(Message::KeepChanges),
                    button("Discard")
                        .style(button::danger)
                        .on_press(Message::DiscardChanges)
                ]
                .spacing(8)
            ]
            .spacing(16),
        )
        .padding(20)
        .into();
    }
    let idle = !app.busy;
    let can_edit = ready(app);
    let narrow = compact(app);
    let mut header = column![row![
        text("ClipCaptionAI")
            .size(25)
            .color(ACCENT)
            .width(Length::Fill),
        button("New").on_press_maybe(idle.then_some(Message::Reset)),
        button("Save").style(button::primary).on_press_maybe(
            (can_edit && !app.project_path.trim().is_empty()).then_some(Message::SaveProject)
        )
    ]
    .spacing(7)
    .align_y(Alignment::Center)]
    .spacing(5);
    if let Some((source, duration)) = &app.loaded {
        let filename = source
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .chars()
            .take(58)
            .collect::<String>();
        header = header.push(
            text(format!(
                "{filename}  |  {}  |  {} moments  |  {} clips  |  {}",
                tc(*duration),
                app.suggestions.len(),
                app.selects.len(),
                if app.dirty || app.has_select_draft() {
                    "Unsaved"
                } else {
                    "Local"
                }
            ))
            .size(13)
            .color(MUTED),
        );
    }
    if !app.status.is_empty() {
        header = header.push(scrollable(text(&app.status).size(14)).height(Length::Fixed(
            if app.status.len() > 115 { 44.0 } else { 26.0 },
        )));
    }
    if let Some((done, total)) = app.analysis_progress {
        if total > 0 {
            header = header.push(
                row![
                    progress_bar(0.0..=total as f32, done as f32)
                        .height(Length::Fixed(8.0))
                        .width(Length::Fill),
                    text(format!("{done}/{total} chunks")).size(13),
                    button("Cancel").on_press(Message::CancelAnalysis)
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            );
        }
    }
    if app.loaded.is_none() {
        let body = column![card(
            column![
                title("Drop a recording"),
                button("Browse video")
                    .style(button::primary)
                    .on_press_maybe(
                        (idle && dialogs::available() && app.saved.is_none())
                            .then_some(Message::Browse(dialogs::Kind::Video))
                    ),
                text(
                    "Local transcription finds suggested moments. Original media stays untouched."
                ),
                text_input("Or paste a local video path", &app.source)
                    .on_input_maybe(idle.then_some(Message::Source)),
                row![
                    button("Import").style(button::primary).on_press_maybe(
                        (idle && !app.source.trim().is_empty() && app.saved.is_none())
                            .then_some(Message::Open)
                    ),
                    button("Open project").on_press(if dialogs::available() {
                        Message::Browse(dialogs::Kind::Project)
                    } else {
                        Message::Panel(Panel::Project)
                    }),
                    button("Setup").on_press(Message::Panel(Panel::Setup))
                ]
                .spacing(7),
                if app.auto_analyze || app.pending_open.is_some() || app.setup_stop.is_some() {
                    column![button("Cancel queued import").on_press(Message::CancelAnalysis)]
                } else {
                    column![]
                }
            ]
            .spacing(12)
        )]
        .spacing(10);
        let mut body = body;
        if app.panel == Panel::Project || app.saved.is_some() {
            body = body.push(card(project(app)));
        }
        if app.panel == Panel::Setup
            || (!app.setup_ready() && app.hardware_checked)
            || matches!(app.media_health, Some(Err(_)))
        {
            body = body.push(card(setup(app)));
        }
        return column![header, scrollable(body).height(Length::Fill)]
            .padding(12)
            .spacing(8)
            .into();
    }
    let tabs: Element<'_, Message> = if narrow {
        row![
            text("Workspace").size(13),
            pick_list(Panel::ALL, Some(app.panel), Message::Panel).width(Length::Fill)
        ]
        .spacing(6)
        .align_y(Alignment::Center)
        .into()
    } else {
        Panel::ALL
            .into_iter()
            .fold(row![].spacing(5), |r, p| {
                r.push(
                    button(text(p.to_string()).size(14))
                        .style(if p == app.panel {
                            button::primary
                        } else {
                            button::secondary
                        })
                        .on_press(Message::Panel(p)),
                )
            })
            .into()
    };
    header = header.push(tabs);
    if app.auto_analyze && !app.busy {
        header = header.push(
            row![
                note("Waiting for local setup").width(Length::Fill),
                button("Setup").on_press(Message::Panel(Panel::Setup)),
                button("Cancel").on_press(Message::CancelAnalysis)
            ]
            .spacing(7),
        );
    }
    let pane = inspector(app);
    let timeline = card(editor_timeline(app));
    let player = card(preview(app));
    if narrow {
        column![
            header,
            scrollable(column![timeline, player, card(pane)].spacing(8)).height(Length::Fill)
        ]
        .padding(10)
        .spacing(7)
        .into()
    } else {
        column![
            header,
            row![
                player.width(Length::FillPortion(5)).height(Length::Fill),
                card(scrollable(pane).height(Length::Fill))
                    .width(Length::FillPortion(5))
                    .height(Length::Fill)
            ]
            .spacing(9)
            .height(Length::Fill),
            timeline
        ]
        .padding(12)
        .spacing(8)
        .into()
    }
}
fn preview(app: &App) -> Column<'_, Message> {
    let can_edit = ready(app);
    let mut panel = column![row![
        title(if app.style_proof.is_some() {
            "Export preview"
        } else {
            "Source preview"
        })
        .width(Length::Fill),
        text(tc(seconds(&app.position).unwrap_or(0)))
            .size(14)
            .color(MUTED)
    ]
    .spacing(5)]
    .spacing(7);
    if let Some(frame) = &app.preview {
        panel = panel.push(
            container(
                image::viewer(frame.clone())
                    .width(Length::Fill)
                    .height(Length::Fill),
            )
            .height(if compact(app) {
                Length::Fixed(180.0)
            } else {
                Length::Fill
            })
            .width(Length::Fill),
        );
    } else {
        panel = panel.push(
            container(text("Waiting for preview"))
                .height(Length::Fixed(110.0))
                .center_x(Length::Fill)
                .center_y(Length::Fixed(110.0)),
        );
    }
    panel = panel.push(
        row![
            text_input("Timecode", &app.position)
                .on_input_maybe(can_edit.then_some(Message::Position))
                .width(Length::Fill),
            button("Frame").on_press_maybe(can_edit.then_some(Message::Preview)),
            button("Play")
                .style(button::primary)
                .on_press_maybe(can_edit.then_some(Message::PlayRange(false))),
            button("Stop").on_press_maybe(
                app.playback_stop
                    .is_some()
                    .then_some(Message::CancelPlayback)
            )
        ]
        .spacing(6),
    );
    panel.push(
        row![
            button("Play from cursor").on_press_maybe(can_edit.then_some(Message::PlayRange(true))),
            note("Space pauses; arrows seek; Esc closes.").width(Length::Fill)
        ]
        .spacing(5),
    )
}
fn editor_timeline(app: &App) -> Column<'_, Message> {
    let can_edit = ready(app);
    let mut content = column![row![
        title("Timeline").width(Length::Fill),
        text(if app.has_select_draft() {
            "Unapplied changes"
        } else {
            "Trim range"
        })
        .color(MUTED)
        .size(13),
        button("Focus").on_press_maybe(can_edit.then_some(Message::ZoomTrim))
    ]
    .spacing(6)
    .align_y(Alignment::Center)]
    .spacing(5);
    let mut wave_row =
        row![note("Waveform: green peak energy, violet acoustic-change hints").width(Length::Fill)]
            .spacing(5);
    if app.review_run.is_some() {
        wave_row = wave_row.push(button("Cancel waveform").on_press(Message::CancelAcoustics));
    } else if app.review_data().is_none() {
        wave_row = wave_row.push(
            button("Build waveform").on_press_maybe(can_edit.then_some(Message::AnalyzeAcoustics)),
        );
    }
    content = content.push(wave_row);
    if !app.acoustic_status.is_empty() {
        content = content.push(text(&app.acoustic_status).size(12).color(MUTED));
    }
    if let (Some((_, duration)), Some(window)) = (&app.loaded, app.trim_window) {
        let start = seconds(&app.start).unwrap_or(window.0);
        let end = seconds(&app.end).unwrap_or(window.1);
        // A sparse top recommendation overview. All other candidates stay accessible in Moments.
        let marks = app.suggestions.len().min(24);
        content = content.push(
            crate::timeline::SourceTimeline::new(
                *duration,
                window,
                (start, end),
                seconds(&app.position).unwrap_or(start),
                &app.suggestions[..marks],
                can_edit,
                Message::Timeline,
            )
            .with_seams(&app.seam_flags)
            .with_review(app.waveform_data()),
        );
    }
    content = content.push(
        row![
            text(format!("In {}", tc(seconds(&app.start).unwrap_or(0))))
                .size(13)
                .width(Length::Fill),
            text(format!("Out {}", tc(seconds(&app.end).unwrap_or(0))))
                .size(13)
                .width(Length::Fill)
        ]
        .spacing(5),
    );
    content = content.push(
        row![
            text_input("In time", &app.start)
                .on_input_maybe(can_edit.then_some(Message::Start))
                .width(Length::Fill),
            text_input("Out time", &app.end)
                .on_input_maybe(can_edit.then_some(Message::End))
                .width(Length::Fill),
            text_input("Clip name", &app.label)
                .on_input_maybe(can_edit.then_some(Message::Label))
                .width(Length::FillPortion(2))
        ]
        .spacing(6),
    );
    content.push(
        row![
            pick_list(
                [Role::Clip, Role::Aroll, Role::Broll],
                Some(app.role),
                Message::Role
            ),
            button(if app.selected.is_some() {
                "Apply"
            } else {
                "Add clip"
            })
            .style(button::primary)
            .on_press_maybe((can_edit && app.current_select().is_some()).then_some(
                if app.selected.is_some() {
                    Message::UpdateSelect
                } else {
                    Message::AddSelect
                }
            )),
            button("New range").on_press_maybe(can_edit.then_some(Message::NewRange)),
            button("Revert").on_press_maybe(
                (can_edit && app.has_select_draft()).then_some(Message::RevertRange)
            )
        ]
        .spacing(5),
    )
}
fn inspector(app: &App) -> Column<'_, Message> {
    match app.panel {
        Panel::Moments => moments(app),
        Panel::Clips => clips(app),
        Panel::Transcript => transcript(app),
        Panel::Export => export(app),
        Panel::Project => project(app),
        Panel::Companion => companion(app),
        Panel::Setup => setup(app),
    }
}
fn project(app: &App) -> Column<'_, Message> {
    let idle = !app.busy;
    let mut pane = column![
        title("Project"),
        note("Save keeps previous snapshots and automatically creates a new revision."),
        text_input("Project snapshot (.json)", &app.project_path)
            .on_input_maybe(idle.then_some(Message::ProjectPath)),
        row![
            button("Browse project").on_press_maybe(
                (idle && dialogs::available()).then_some(Message::Browse(dialogs::Kind::Project))
            ),
            button("Open path").on_press_maybe(
                (idle && !app.project_path.trim().is_empty()).then_some(Message::ReopenProject)
            ),
            button("Save")
                .style(button::primary)
                .on_press_maybe(ready(app).then_some(Message::SaveProject))
        ]
        .spacing(6),
        button("Save As...").on_press_maybe(
            (ready(app) && dialogs::available())
                .then_some(Message::Browse(dialogs::Kind::SaveProject))
        )
    ]
    .spacing(10);
    if app.saved.is_some() {
        pane = pane
            .push(note(
                "If original footage moves, verify the exact source before editing.",
            ))
            .push(
                text_input("Original source path", &app.source)
                    .on_input_maybe(idle.then_some(Message::Source)),
            )
            .push(
                row![
                    button("Browse original").on_press_maybe(
                        (idle && dialogs::available())
                            .then_some(Message::Browse(dialogs::Kind::Relink))
                    ),
                    button("Relink path").on_press_maybe(
                        (idle && !app.source.trim().is_empty()).then_some(Message::Relink)
                    )
                ]
                .spacing(6),
            );
    }
    pane
}
fn companion(app: &App) -> Column<'_, Message> {
    let can_edit = ready(app);
    let mut pane = column![
        title("Companion"),
        note("Pair on the same local network. Choose the address on your phone’s Wi-Fi network."),
        pick_list(
            app.nearby_addresses.as_slice(),
            app.nearby_addresses
                .iter()
                .find(|address| **address == app.nearby_address),
            Message::NearbyAddress
        )
        .placeholder("Local desktop addresses")
        .width(Length::Fill),
        button("Refresh addresses")
            .on_press_maybe((!app.busy).then_some(Message::RefreshNearbyAddresses)),
        text_input("Desktop IPv4 address", &app.nearby_address)
            .on_input_maybe(can_edit.then_some(Message::NearbyAddress)),
        row![
            button("Show pairing QR")
                .style(button::primary)
                .on_press_maybe(
                    (can_edit && !app.selects.is_empty() && !app.nearby_address.trim().is_empty())
                        .then_some(Message::StartNearby)
                ),
            button("Stop nearby")
                .on_press_maybe(app.nearby_stop.is_some().then_some(Message::StopNearby))
        ]
        .spacing(8),
    ]
    .spacing(10);
    if let Some(qr) = &app.nearby_qr {
        pane = pane.push(
            iced::widget::image(qr.clone())
                .filter_method(iced::widget::image::FilterMethod::Nearest)
                .width(Length::Fill)
                .height(Length::Fixed(250.0)),
        );
    }
    pane.push(
        column![
            note("Export up to two minutes of editable clips with phone previews."),
            text_input("New bundle folder", &app.companion_folder)
                .on_input_maybe(can_edit.then_some(Message::CompanionFolder)),
            button("Choose bundle location").on_press_maybe(
                (can_edit && dialogs::available())
                    .then_some(Message::Browse(dialogs::Kind::CompanionFolder))
            ),
            button("Prepare Companion bundle")
                .style(button::primary)
                .on_press_maybe(
                    (can_edit
                        && !app.selects.is_empty()
                        && !app.companion_folder.trim().is_empty())
                    .then_some(Message::ExportCompanion)
                ),
            button("Open output folder").on_press_maybe(
                (can_edit && dialogs::available() && app.last_output.is_some())
                    .then_some(Message::OpenOutput)
            ),
            note(
                "Apply a returned timeline to the same desktop revision, then save a new snapshot."
            ),
            text_input("Returned timeline JSON", &app.companion_return)
                .on_input_maybe(can_edit.then_some(Message::CompanionReturnPath)),
            button("Browse returned timeline").on_press_maybe(
                (can_edit && dialogs::available())
                    .then_some(Message::Browse(dialogs::Kind::CompanionReturn))
            ),
            button("Apply returned edits").on_press_maybe(
                (can_edit && !app.companion_return.trim().is_empty())
                    .then_some(Message::ImportCompanion)
            ),
        ]
        .spacing(10),
    )
}
fn export(app: &App) -> Column<'_, Message> {
    let can_edit = ready(app);
    let valid = can_edit && !app.output.trim().is_empty();
    let range_ok = app.current_style_proof().is_some();
    let package = app.export_mode == ExportMode::Package;
    let (label,message,enabled,description)=match app.export_mode{
        ExportMode::Package=>("Export clips",Message::ExportPackage,valid&&!app.selects.is_empty()&&app.crop_reviewed(true),"MP4s and editable retimed SRT sidecars from selected clips."),
        ExportMode::Resolve=>("Export OTIO",Message::ExportTimeline,valid&&!app.selects.is_empty(),"Hard-cut Resolve handoff. No framing/burn effects are baked into OTIO. VFR or nonzero-start media is rejected."),
        ExportMode::Vertical=>("Export MP4",Message::Export,valid&&range_ok&&app.crop_reviewed(false),"Render the current range using the explicit framing below."),
    };
    let mut content = column![
        title("Export"),
        pick_list(ExportMode::ALL, Some(app.export_mode), Message::ExportMode).width(Length::Fill),
        text(description)
    ]
    .spacing(10);
    if app.export_mode != ExportMode::Resolve {
        content = content.push(
            pick_list(
                Framing::ALL,
                Some(app.render_style.framing),
                Message::Framing,
            )
            .width(Length::Fill),
        );
        if app.render_style.framing == Framing::VerticalCrop {
            content = content
                .push(note(
                    "Manual crop: use the preview to place both faces or choose safe letterbox.",
                ))
                .push(text(format!("Horizontal focus {}%", app.render_style.focus_x)).size(13))
                .push(iced::widget::slider(
                    0..=100,
                    app.render_style.focus_x,
                    Message::FocusX,
                ))
                .push(text(format!("Vertical focus {}%", app.render_style.focus_y)).size(13))
                .push(iced::widget::slider(
                    0..=100,
                    app.render_style.focus_y,
                    Message::FocusY,
                ));
            if package && app.selects.len() != 1 {
                content = content.push(note("Manual crop requires a single reviewed selection."));
            }
        }
        if app.render_style.framing == Framing::StackedTwoGuest {
            content = content.push(note("Manual two-guest framing, not face tracking. Review each range: both guest crops and their headroom can change as the source camera moves. Captions use the middle band."));
            for (label,value,message) in [
                ("Top guest X",app.render_style.focus_x,Message::FocusX as fn(u8)->Message),
                ("Top guest Y",app.render_style.focus_y,Message::FocusY),
                ("Bottom guest X",app.render_style.bottom_x,Message::BottomX),
                ("Bottom guest Y",app.render_style.bottom_y,Message::BottomY),
            ] {
                content = content.push(text(format!("{label} {value}%")).size(13)).push(iced::widget::slider(0..=100,value,message));
            }
            content = content.push(text(format!("Source crop size {}% (lower = closer)",app.render_style.stack_zoom)).size(13))
                .push(iced::widget::slider(40..=100,app.render_style.stack_zoom,Message::StackZoom));
            if package && app.selects.len() != 1 { content=content.push(note("A manual stack requires a single reviewed selection.")); }
        }
        content=content
            .push(checkbox("Burn editable timed words into video",app.render_style.burn_captions).on_toggle_maybe((can_edit&&!app.words.is_empty()).then_some(Message::BurnCaptions)))
            .push(note("Short phrases with active-word accent. Editable SRT stays available in clip packages."))
            .push(button("Preview export framing").style(button::secondary).on_press_maybe((can_edit&&range_ok).then_some(Message::PreviewStyled)))
            .push(checkbox("Normalize audio (-16 LUFS / -2 dBTP target)",app.normalize_audio).on_toggle_maybe(can_edit.then_some(Message::NormalizeAudio)))
            .push(note("Optional whole-track loudness processing, not speech isolation."));
    }
    let picker = match app.export_mode {
        ExportMode::Package => dialogs::Kind::ExportFolder,
        ExportMode::Resolve => dialogs::Kind::ExportOtio,
        ExportMode::Vertical => dialogs::Kind::ExportMp4,
    };
    if dialogs::available() {
        content = content.push(
            button("Choose destination...")
                .on_press_maybe(can_edit.then_some(Message::Browse(picker))),
        );
    }
    if app.last_output.is_some() && dialogs::available() {
        content = content.push(
            button("Open output folder").on_press_maybe((!app.busy).then_some(Message::OpenOutput)),
        );
    }
    content.push(text_input("New destination path",&app.output).on_input_maybe(can_edit.then_some(Message::Output)))
        .push(text_input("Optional source SRT override",&app.captions_path).on_input_maybe(can_edit.then_some(Message::CaptionsPath)))
        .push(button(label).style(button::primary).on_press_maybe(enabled.then_some(message)))
        .push(note("No existing output file is replaced. Apply clip changes before saved-selection export."))
}
fn setup(app: &App) -> Column<'_, Message> {
    let idle = !app.busy;
    let mut content = column![].spacing(9);
    match &app.media_health {
        Some(Ok(report)) => content = content.push(text(report).size(13)),
        Some(Err(error)) => {
            content = content.push(text(format!("Media setup required: {error}")));
            content=content.push(text("Install official FFmpeg/FFprobe with libx264 and AAC from https://ffmpeg.org/download.html, or launch via the prepared app shortcut.").size(14));
            content = content.push(
                button("Recheck media tools").on_press_maybe(idle.then_some(Message::RecheckMedia)),
            );
        }
        None => content = content.push(text("Checking local media tools...").size(13)),
    }
    content = content.push(text("Local speech analysis").size(22));
    if let Some(h) = &app.hardware {
        content=content.push(text(format!("{} logical CPUs  -  RAM {}  -  detected NVIDIA VRAM {}. Suggested: {}. GPU is not qualified until local decoding succeeds.",h.logical_cpus,h.ram_bytes.map(|v|format!("{} GiB",v/(1<<30))).unwrap_or_else(||"unknown".into()),h.gpu_vram_mib.map(|v|format!("{v} MiB")).unwrap_or_else(||"unknown".into()),h.recommended())));
    }
    content=content.push(text("Install whisper.cpp locally (MIT): https://github.com/ggml-org/whisper.cpp/releases. Select the executable and exact model file. No cloud AI. Downloads occur only when you choose the verified setup buttons."));
    if let Some(h) = &app.hardware {
        content = content.push(
            text(format!(
                "Default cache free: {}",
                h.cache_free_bytes
                    .map(|v| format!("{:.1} GiB", v as f64 / (1u64 << 30) as f64))
                    .unwrap_or_else(|| "unknown".into())
            ))
            .size(14),
        );
    }
    content = content.push(
        row![
            pick_list(Model::ALL, Some(app.model), Message::Model),
            checkbox("Try GPU backend", app.gpu).on_toggle_maybe(idle.then_some(Message::UseGpu))
        ]
        .spacing(8),
    );
    content = content.push(
        text(format!(
            "{}  -  {}  -  MIT. SHA-256: {}",
            app.model.filename(),
            app.model.size(),
            app.model.sha256()
        ))
        .size(14),
    );
    content = content.push(text(app.model.source()).size(12));
    content = content.push(
        text_input(
            "Absolute path to local whisper-cli executable",
            &app.decoder_path,
        )
        .on_input_maybe(idle.then_some(Message::DecoderPath)),
    );
    content = content.push(
        text_input(
            "Absolute path to the selected local GGML model",
            &app.model_path,
        )
        .on_input_maybe(idle.then_some(Message::ModelPath)),
    );
    content = content.push(
        text_input(
            "Local cache folder (choose a drive with free space)",
            &app.cache_path,
        )
        .on_input_maybe(idle.then_some(Message::CachePath)),
    );
    content = content.push(
        button("Verify and remember local setup")
            .on_press_maybe((idle && app.setup_ready()).then_some(Message::RememberSetup)),
    );
    if cfg!(all(target_os = "windows", target_arch = "x86_64"))
        && !std::path::Path::new(app.decoder_path.trim()).is_file()
    {
        let release = analysis::runtime_release(app.gpu);
        content = content.push(
            text(format!(
                "Official Windows x64 b5907 {} runtime, {:.1} MB, MIT. SHA-256: {}",
                if app.gpu { "CUDA 12.4" } else { "CPU" },
                release.bytes as f64 / 1_000_000.0,
                release.sha256
            ))
            .size(14),
        );
        content = content.push(
            button("Download and verify local Whisper runtime")
                .on_press_maybe(idle.then_some(Message::ProvisionRuntime)),
        );
    }
    content = content.push(
        button(text(format!(
            "Download verified {} model ({}, MIT)",
            app.model.filename(),
            app.model.size()
        )))
        .on_press_maybe(idle.then_some(Message::ProvisionModel)),
    );
    let runtime = analysis::runtime_release(app.gpu);
    if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
        content=content.push(text(format!("Guided setup reuses local files; if missing, downloads official {} runtime (up to {:.1} MB) and {} model ({}), MIT, to {}. No source footage is uploaded.",if app.gpu{"CUDA"}else{"CPU"},runtime.bytes as f64/1_000_000.0,app.model.filename(),app.model.size(),analysis::runtime_root().display())).size(14));
        content = content.push(
            button("Approve and set up local speech (verified downloads only)")
                .on_press_maybe(idle.then_some(Message::ProvisionRecommended)),
        );
    }
    content = content.push(button("Return to moments").on_press(Message::Panel(Panel::Moments)));
    content
}
fn moments(app: &App) -> Column<'_, Message> {
    let ready = ready(app);
    let mut content = column![].spacing(9);
    content = content.push(checkbox("Podcast Q&A (question and answer)", app.podcast_mode).on_toggle_maybe((!app.busy).then_some(Message::PodcastMode)))
        .push(note("Podcast mode uses local timed question/reply cues; review full answers and jokes. It hides near-overlaps with saved clips. No speaker or laughter detection is implied."));
    if !app.suggestions.is_empty() {
        content = content.push(title("Review candidates"));
        let reviews = app.saved.as_ref().map(|p| &p.feedback);
        let count = reviews.map(|r| r.len()).unwrap_or(0);
        let counts = reviews
            .map(|r| {
                format!(
                    "Good {}  |  Reject {}  |  Needs trim {}  |  Abstain {}",
                    r.count(Judgment::Good),
                    r.count(Judgment::Reject),
                    r.count(Judgment::NeedsTrim),
                    r.count(Judgment::Abstain)
                )
            })
            .unwrap_or_default();
        content = content.push(card(column![
            text(format!("{count} explicit human reviews")).size(15),
            text(counts).size(12).color(MUTED),
            note("Review a proposal, adjust the timeline, then record your own judgment. Viewing and adding clips never labels them."),
            note("Speech heuristic only. Check context, sensitivity, consent and rights yourself; a Good judgment is not publication clearance."),
            row![
                checkbox("Unreviewed only", app.only_unreviewed).on_toggle_maybe(ready.then_some(Message::UnreviewedOnly)),
                button("Next unreviewed").on_press_maybe(ready.then_some(Message::NextUnreviewed))
            ].spacing(5),
            button("Export timing-only feedback").on_press_maybe((ready && count > 0).then_some(Message::ExportFeedback))
        ].spacing(5)));
        if let Some(proposed) = app.feedback_target() {
            let record = reviews.and_then(|r| r.get(proposed));
            let current = record
                .map(|r| {
                    format!(
                        "Last judgment: {} | {} - {}",
                        r.judgment.label(),
                        tc(r.edited.0),
                        tc(r.edited.1)
                    )
                })
                .unwrap_or_else(|| "No judgment recorded".into());
            let can_label = ready && app.feedback_range().is_some();
            content = content.push(card(column![
                text(format!("Reviewing {} - {}",tc(proposed.0),tc(proposed.1))).size(15),
                text(current).size(13).color(MUTED),
                row![
                    button("Good").on_press_maybe(can_label.then_some(Message::FeedbackJudgment(Judgment::Good))),
                    button("Reject").on_press_maybe(can_label.then_some(Message::FeedbackJudgment(Judgment::Reject)))
                ].spacing(5),
                row![
                    button("Needs trim").on_press_maybe(can_label.then_some(Message::FeedbackJudgment(Judgment::NeedsTrim))),
                    button("Abstain").on_press_maybe(can_label.then_some(Message::FeedbackJudgment(Judgment::Abstain))),
                    button("Clear").on_press_maybe((ready && record.is_some()).then_some(Message::ClearFeedback))
                ].spacing(5),
                note("Save a project revision to keep the latest review. Clear removes just this judgment.")
            ].spacing(5)));
        }
        let pages = app.suggestion_order.len().div_ceil(12).max(1);
        let page = app.suggestion_page.min(pages - 1);
        content = content
            .push(
                row![
                    checkbox("Chronological", app.chronological).on_toggle(Message::Chronological),
                    text(format!("{} review candidates", app.suggestion_order.len()))
                        .width(Length::Fill)
                        .size(13)
                ]
                .spacing(5),
            )
            .push(
                row![
                    text(format!("Page {} / {}", page + 1, pages)).width(Length::Fill),
                    button("Previous").on_press_maybe(
                        (page > 0).then_some(Message::SuggestionPage(page.saturating_sub(1)))
                    ),
                    button("Next").on_press_maybe(
                        (page + 1 < pages).then_some(Message::SuggestionPage(page + 1))
                    )
                ]
                .spacing(5),
            );
        for &i in app.suggestion_order.iter().skip(page * 12).take(12) {
            let s = &app.suggestions[i];
            let excerpt: String = s.text.chars().take(280).collect();
            content = content.push(card(
                column![
                    row![
                        text(format!("{} - {}", tc(s.start_ms), tc(s.end_ms)))
                            .width(Length::Fill)
                            .size(14),
                        button("Review")
                            .style(button::primary)
                            .on_press_maybe(ready.then_some(Message::OpenSuggestion(i)))
                    ]
                    .spacing(5),
                    text(excerpt).size(14),
                    text(
                        reviews
                            .and_then(|r| r.get((s.start_ms, s.end_ms)))
                            .map(|r| r.judgment.label())
                            .unwrap_or("Unreviewed")
                    )
                    .size(12)
                    .color(ACCENT),
                    text(format!("Review score {} | {}", s.score, s.reason))
                        .size(12)
                        .color(MUTED)
                ]
                .spacing(5),
            ));
        }
    }
    if app.suggestions.is_empty() {
        content=content.push(title("Moments")).push(note("If no candidates appear, switch modes or trim any part of the source manually."));
    }
    content = content
        .push(
            button("Analyze / resume")
                .style(button::primary)
                .on_press_maybe(
                    (ready && app.setup_ready() && app.words.is_empty())
                        .then_some(Message::Analyze),
                ),
        )
        .push(button("Local setup").on_press(Message::Panel(Panel::Setup)));
    if let Some(data) = app.review_data() {
        content = content.push(title("Acoustic changes")).push(note(
            "Relative local energy / spectrum hints, not laughter or story labels.",
        ));
        let indices = app
            .waveform_data()
            .map(|w| w.strongest.as_slice())
            .unwrap_or(&[]);
        for &i in indices.iter().take(8) {
            let hint = &data.reaction_hints[i];
            content = content.push(
                row![
                    text(tc(hint.event_ms)).width(Length::Fill),
                    button("Review range")
                        .on_press_maybe(ready.then_some(Message::ReviewAcoustic(i)))
                ]
                .spacing(5),
            );
        }
    }
    content
}
fn clips(app: &App) -> Column<'_, Message> {
    let idle = !app.busy;
    let ready = ready(app);
    let mut content = column![].spacing(9);
    if !app.selects.is_empty() {
        content = content.push(text("Editable timeline  -  A-roll / B-roll / clips").size(22));
        for role in [Role::Aroll, Role::Broll, Role::Clip] {
            let mut lane = row![text(role.to_string()).width(Length::Fixed(80.0))].spacing(4);
            for (index, select) in app
                .selects
                .iter()
                .enumerate()
                .filter(|(_, s)| s.role == role)
                .take(30)
            {
                let label: String = select.label.chars().take(18).collect();
                lane = lane.push(
                    button(text(label).size(13))
                        .on_press_maybe(ready.then_some(Message::EditSelect(index)))
                        .width(Length::Fixed(
                            ((select.end_ms - select.start_ms) as f32 / 1000.0 * 3.0)
                                .clamp(75.0, 210.0),
                        )),
                );
            }
            content = content.push(iced::widget::scrollable(lane).direction(
                iced::widget::scrollable::Direction::Horizontal(
                    iced::widget::scrollable::Scrollbar::default(),
                ),
            ));
        }
        content=content.push(text("Role lanes are ordered review selects; Resolve export remains a synchronized hard-cut timeline, not a parallel track composite.").size(13));
        for (index, select) in app.selects.iter().enumerate() {
            let can_reorder = idle && !app.has_select_draft();
            content = content.push(card(
                column![
                    text(format!(
                        "{} | {} | {} - {}",
                        select.role,
                        select.label,
                        tc(select.start_ms),
                        tc(select.end_ms)
                    ))
                    .size(14),
                    row![
                        button(if app.selected == Some(index) {
                            "Selected"
                        } else {
                            "Edit"
                        })
                        .on_press_maybe(
                            (ready && !app.has_select_draft())
                                .then_some(Message::EditSelect(index))
                        ),
                        button("Up").on_press_maybe(
                            (can_reorder && index > 0).then_some(Message::MoveUp(index))
                        ),
                        button("Down").on_press_maybe(
                            (can_reorder && index + 1 < app.selects.len())
                                .then_some(Message::MoveDown(index))
                        ),
                        button("Remove")
                            .on_press_maybe(can_reorder.then_some(Message::RemoveSelect(index)))
                    ]
                    .spacing(5)
                ]
                .spacing(5),
            ));
        }
    }
    if app.selects.is_empty() {
        content = content.push(title("Saved clips")).push(note(
            "Open a suggested moment or select a range and add a clip.",
        ));
    }
    content
}
fn transcript(app: &App) -> Column<'_, Message> {
    let ready = ready(app);
    let mut content = column![].spacing(9);
    if !app.words.is_empty() {
        content = content.push(title("Find in transcript")).push(
            row![
                text_input("Word or phrase", &app.search_query)
                    .on_input(Message::SearchQuery)
                    .on_submit(Message::SearchTranscript),
                button("Search")
                    .style(button::primary)
                    .on_press(Message::SearchTranscript)
            ]
            .spacing(6),
        );
        if app.search_binding.is_some() {
            let pages = app.search_hits.len().div_ceil(8).max(1);
            let page = app.search_page.min(pages - 1);
            content = content.push(
                row![
                    text(format!(
                        "{} matches (up to 100), page {}/{}",
                        app.search_hits.len(),
                        page + 1,
                        pages
                    ))
                    .size(13)
                    .width(Length::Fill),
                    button("Previous").on_press_maybe(
                        (page > 0).then_some(Message::SearchPage(page.saturating_sub(1)))
                    ),
                    button("Next").on_press_maybe(
                        (page + 1 < pages).then_some(Message::SearchPage(page + 1))
                    )
                ]
                .spacing(5),
            );
            for (i, hit) in app.search_hits.iter().enumerate().skip(page * 8).take(8) {
                content = content.push(card(
                    column![
                        row![
                            text(tc(hit.start_ms)).width(Length::Fill),
                            button("Review range")
                                .style(button::primary)
                                .on_press_maybe(ready.then_some(Message::OpenSearchHit(i)))
                        ]
                        .spacing(6),
                        text(hit.context.chars().take(270).collect::<String>()).size(14)
                    ]
                    .spacing(5),
                ));
            }
        }

        content = content.push(text("Editable transcript  -  current source range").size(22));
        let start = seconds(&app.start).unwrap_or(0);
        let end = seconds(&app.end).unwrap_or(start + 30_000);
        content = content.push(
            checkbox(
                format!(
                    "Review possible chunk-seam duplicates ({}) - orange marks; no words removed",
                    app.seam_flags.len()
                ),
                app.review_seams,
            )
            .on_toggle(Message::ReviewSeams),
        );
        let indices = if app.review_seams {
            app.seam_flags
                .iter()
                .flat_map(|f| [f.left, f.right])
                .collect::<Vec<_>>()
        } else {
            app.words
                .iter()
                .enumerate()
                .filter(|(_, w)| w.end_ms > start && w.start_ms < end)
                .map(|(i, _)| i)
                .collect::<Vec<_>>()
        };
        let pages = indices.len().div_ceil(60).max(1);
        let page = app.word_page.min(pages - 1);
        content = content.push(
            row![
                text(format!(
                    "{} words  -  page {}/{}",
                    indices.len(),
                    page + 1,
                    pages
                ))
                .width(Length::Fill),
                button("Previous").on_press_maybe(
                    (ready && page > 0).then_some(Message::WordPage(page.saturating_sub(1)))
                ),
                button("Next").on_press_maybe(
                    (ready && page + 1 < pages).then_some(Message::WordPage(page + 1))
                )
            ]
            .spacing(5),
        );
        if app.word_selected.is_some() {
            content = content.push(card(
                column![
                    text_input("Correct selected word", &app.word_draft)
                        .on_input_maybe(ready.then_some(Message::WordDraft)),
                    row![
                        text_input("Start time", &app.word_start)
                            .on_input_maybe(ready.then_some(Message::WordStart)),
                        text_input("End time", &app.word_end)
                            .on_input_maybe(ready.then_some(Message::WordEnd)),
                        button("Apply")
                            .style(button::primary)
                            .on_press_maybe(ready.then_some(Message::CommitWord))
                    ]
                    .spacing(5)
                ]
                .spacing(5),
            ));
        }
        for i in indices.into_iter().skip(page * 60).take(60) {
            let w = &app.words[i];
            content = content.push(
                row![
                    text(format!(
                        "{}-{}  {}{}",
                        time_text(w.start_ms),
                        time_text(w.end_ms),
                        w.text,
                        if app.seam_flags.iter().any(|f| f.left == i || f.right == i) {
                            "  [seam review]"
                        } else {
                            ""
                        }
                    ))
                    .width(Length::Fill),
                    button("Preview").on_press_maybe(ready.then_some(Message::PreviewWord(i))),
                    button("Edit word").on_press_maybe(ready.then_some(Message::EditWord(i)))
                ]
                .spacing(5),
            );
        }
    }
    if app.words.is_empty() {
        content = content
            .push(title("Transcript"))
            .push(note("Timed editable words appear after local analysis."));
    }
    content
}
