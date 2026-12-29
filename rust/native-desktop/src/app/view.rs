//! Focused editor workspace: UI dispatches typed messages only.
use super::*;
mod discover;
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
pub(super) fn inspector_id() -> scrollable::Id {
    scrollable::Id::new("review-inspector")
}
fn ready(app: &App) -> bool {
    !app.busy
        && app
            .loaded
            .as_ref()
            .is_some_and(|(p, _)| p == std::path::Path::new(app.source.trim()))
}
fn compact(app: &App) -> bool {
    // Starting playback must not replace the transcript scroll container.
    app.viewport.is_some_and(|s| s.width < 990.0 || s.height < 700.0)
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
        button("New").on_press_maybe((idle && app.jobs.export.is_none()).then_some(Message::Reset)),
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
                "{filename}  |  {}  |  Moments {}  |  Clips {}  |  {}",
                tc(*duration),
                app.suggestions.len(),
                app.selects.len(),
                if app.dirty || app.has_select_draft() || app.caption_draft() {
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
    for (slot, action, label) in [
        (&app.jobs.preview, Message::CancelPlayback, "Stop preview"),
        (&app.jobs.export, Message::CancelExport, "Cancel export"),
    ] {
        if let Some(job) = slot {
            header = header.push(
                row![
                    text(&job.label).size(14).color(ACCENT),
                    text(if job.stopping() { "Stopping…" } else { &job.phase })
                        .size(14).width(Length::Fill),
                    button(text(label).size(14))
                        .style(button::danger)
                        .on_press_maybe((!job.stopping()).then_some(action)),
                ].spacing(10).align_y(Alignment::Center)
            );
        }
    }
    if let Some(percent) = app.open_progress {
        header = header.push(
            row![
                progress_bar(0.0..=100.0, f32::from(percent))
                    .height(Length::Fixed(8.0))
                    .width(Length::Fill),
                text(format!("{percent}%")).size(13)
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        );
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
                    "Drop a video to find moments from local speech. Scan for possible laughter in Moments, then listen before choosing clips."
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
    if app.finder.scanning && app.review_run.is_some() {
        let ms = app.finder.progress;
        let pct = ms.saturating_mul(100) / app.loaded.as_ref().map_or(1, |p| p.1.max(1));
        let phase = if ms == 0 { "Checking audio source…".into() }
            else if pct >= 100 { "Finishing audio scan…".into() }
            else { format!("Scanning for possible laughter  ·  {pct}%") };
        header = header.push(row![
            text(phase).size(14).color(ACCENT).width(Length::Fill),
            button("Cancel scan").on_press(Message::CancelAcoustics),
        ].spacing(7).align_y(Alignment::Center));
    }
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
    let mut share = 50;
    if app.panel == Panel::Transcript {
        let mut controls = row![button(if app.transcript_focus { "Show editor" } else { "Expand transcript" })
            .on_press(Message::TranscriptFocus).style(button::secondary)]
            .spacing(10).align_y(Alignment::Center);
        if !narrow && !app.transcript_focus {
            let width = app.viewport.map_or(1200.0, |s| s.width) - 88.0;
            let lo = ((37500.0 / width).ceil() as u16).clamp(35, 48);
            let hi = 100 - ((43000.0 / width).ceil() as u16).clamp(35, 50);
            share = app.transcript_width.unwrap_or(55).clamp(lo, hi);
            controls = controls.push(note("Transcript width"))
                .push(iced::widget::slider(lo..=hi, share, Message::TranscriptWidth)
                    .width(Length::Fixed(160.0)))
                .push(text(format!("{share}%")).size(13));
        }
        header = header.push(controls);
        if app.transcript_focus {
            return column![header, card(scrollable(container(transcript(app)).padding(iced::Padding::default().right(16))).id(inspector_id()).height(Length::Fill))
                .height(Length::Fill).width(Length::Fill)]
                .padding(12).spacing(8).into();
        }
    }
    let pane = container(inspector(app)).padding(iced::Padding::default().right(16));
    let timeline = card(editor_timeline(app));
    let player = card(preview(app));
    if !narrow && matches!(app.panel, Panel::Moments | Panel::Transcript) {
        return column![
            header,
            row![
                column![
                    player.height(Length::Fill).width(Length::Fill),
                    timeline.width(Length::Fill)
                ].spacing(8).width(Length::FillPortion(100 - share)).height(Length::Fill),
                card(scrollable(pane).id(inspector_id()).height(Length::Fill))
                    .width(Length::FillPortion(share)).height(Length::Fill)
            ].spacing(9).height(Length::Fill)
        ].padding(12).spacing(8).into();
    }
    if narrow {
        let stack = if matches!(app.panel, Panel::Moments | Panel::Transcript) {
            column![card(pane), timeline, player]
        } else {
            column![timeline, player, card(pane)]
        };
        column![
            header,
            scrollable(stack.spacing(8)).id(inspector_id()).height(Length::Fill)
        ]
        .padding(10)
        .spacing(7)
        .into()
    } else {
        column![
            header,
            row![
                player.width(Length::FillPortion(100 - share)).height(Length::Fill),
                card(scrollable(pane).id(inspector_id()).height(Length::Fill))
                    .width(Length::FillPortion(share))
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
            "Source frame"
        })
        .width(Length::Fill),
        text(app.frame_at.filter(|_| app.preview.is_some()).map(tc).unwrap_or_default())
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
            container(text(if app.jobs.preview.is_some() { "Preview in progress" } else { "Choose Frame to show a still" }))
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
        ]
        .spacing(6),
    );
    let audio = row![note("Playback only")].spacing(8).align_y(Alignment::Center);
    panel = panel.push(if can_edit {
        audio.push(pick_list(
            [PreviewAudio::Original, PreviewAudio::Boost, PreviewAudio::Speech],
            Some(app.preview_audio),
            Message::PreviewAudio,
        ).text_size(14))
    } else {
        audio.push(text(app.preview_audio.to_string()).size(14))
    });
    panel.push(
        row![
            button("Play from cursor").on_press_maybe(can_edit.then_some(Message::PlayRange(true))),
            button("Seekable play").style(button::secondary)
                .on_press_maybe(can_edit.then_some(Message::PlaySeekable))
        ]
        .spacing(5),
    )
}
fn editor_timeline(app: &App) -> Column<'_, Message> {
    let can_edit = ready(app);
    let editing = app.selected.is_some();
    let changed = app.has_select_draft();
    let context = match app.selected {
        Some(i) => format!("Editing #{} · {}", i + 1, app.role),
        None => format!("New draft · {}", app.role),
    };
    let mut content = column![row![
        text(context).size(19).color(ACCENT).width(Length::Fill),
        text(if changed { "Unapplied" } else if editing { "In project" } else { "Not added" })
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
    if app.finder.scanning && app.review_run.is_some() {
        wave_row = row![note("Listening for repeated audio bursts…")];
    } else if app.review_run.is_some() {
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
        let marks = app.timeline_candidates();
        let dialogue = app.timeline_dialogue();
        let cues = app.timeline_cues();
        content = content.push(
            crate::timeline::SourceTimeline::new(
                *duration,
                window,
                (start, end),
                seconds(&app.position).unwrap_or(start),
                marks,
                can_edit,
                Message::Timeline,
            )
            .with_seams(&app.seam_flags)
            .with_evidence(dialogue.map(|(_,d)| (d.question_ms,d.reply_ms)),
                cues.iter().map(|c| c.peak_ms).collect())
            .with_review(app.waveform_data()),
        );
        // Show original ASR clocks even after trimming. Playback never
        // changes the selected clip, draft or playhead.
        use super::jobs::Edge;
        use crate::timeline::{QUESTION, REACTION, REPLY};
        if let Some((proposal, d)) = dialogue {
            let label = if proposal == (start,end) { "Play Q&A" } else { "Play proposal" };
            content = content.push(row![
                button(text(label).size(13)).padding([4,7])
                    .on_press_maybe(can_edit.then_some(Message::CheckEdge(Edge::Exchange))),
                text(format!("ASR Q {}", tc(d.question_ms))).size(12).color(QUESTION),
                text(format!("Reply? {}", tc(d.reply_ms))).size(12).color(REPLY)
            ].align_y(Alignment::Center).spacing(6));
        }
        if !cues.is_empty() {
            let mut list = column![].spacing(3);
            for c in &cues {
                let label = if c.is_priority() { "Possible laugh" } else { "Weak cue" };
                let play = button(text(format!("Play {}",tc(c.peak_ms))).size(12))
                    .padding([4,7]).style(button::secondary)
                    .on_press_maybe(can_edit.then_some(Message::CheckEdge(Edge::Reaction(c.peak_ms))));
                list = list.push(row![play, text(format!("{label} · {} pulses · {} pts",c.pulses,c.strength))
                    .size(12).color(REACTION)].spacing(6).align_y(Alignment::Center));
            }
            content = if cues.len() == 1 { content.push(list) }
                else { content.push(scrollable(list).height(Length::Fixed(55.))) };
        }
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
    let verb = if editing { "Apply" } else { "Add" };
    let mut actions = row![
        note("Role"),
        pick_list([Role::Clip, Role::Aroll, Role::Broll], Some(app.role), Message::Role)
            .text_size(14),
        button(text(format!("{verb} {}", app.role)).size(14))
            .style(button::primary)
            .on_press_maybe((can_edit && app.current_select().is_some()
                && (if editing { changed } else { app.selects.len() < MAX_SELECTS }))
                .then_some(if editing { Message::UpdateSelect } else { Message::AddSelect })),
    ].spacing(5).align_y(Alignment::Center);
    if !changed {
        actions = actions.push(button(text("New at cursor").size(14))
            .style(button::secondary).on_press_maybe(can_edit.then_some(Message::NewRange)));
    }
    if editing {
        actions = actions.push(button(text(if changed { "Use as new" } else { "Duplicate" }).size(14))
            .style(button::secondary)
            .on_press_maybe((can_edit && app.selects.len() < MAX_SELECTS).then_some(Message::DuplicateRange)));
    }
    if changed || app.draft_return.is_some() {
        actions = actions.push(button(text(if editing { "Revert" } else { "Discard draft" }).size(14))
            .style(button::secondary).on_press_maybe(can_edit.then_some(Message::RevertRange)));
    }
    content.push(actions)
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
    #[cfg(not(feature = "nearby"))]
    let pane = column![title("Companion"), note("File transfer mode. Nearby pairing requires the full desktop build.")].spacing(10);
    #[cfg(feature = "nearby")]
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
                        .then_some(Message::ExportCompanion { nearby: true })
                ),
            button("Stop nearby")
                .on_press_maybe(app.nearby_stop.is_some().then_some(Message::StopNearby))
        ]
        .spacing(8),
    ]
    .spacing(10);
    #[cfg(feature = "nearby")]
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
                    .then_some(Message::ExportCompanion { nearby: false })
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
    if let Some(job) = &app.jobs.export {
        return column![
            title("Export in progress"),
            text(if job.stopping() { "Stopping…" } else { &job.phase }),
            note("The estimate covers the current step. New edits apply to your next export."),
            button("Cancel export").style(button::danger)
                .on_press_maybe((!job.stopping()).then_some(Message::CancelExport)),
        ].spacing(10);
    }
    let valid = can_edit && !app.output.trim().is_empty();
    let range_ok = app.current_style_proof().is_some();
    let package = app.export_mode == ExportMode::Package;
    let (label,message,enabled,description)=match app.export_mode{
        ExportMode::Package=>("Export all clips",Message::ExportPackage,valid&&!app.selects.is_empty()&&app.crop_reviewed(true),"MP4s and editable retimed SRT sidecars from selected clips."),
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
        let active = app.feedback_range().filter(|&(a,b)| {
            !package || app.selected.and_then(|i| app.selects.get(i))
                .is_some_and(|clip| (clip.start_ms,clip.end_ms) == (a,b))
        });
        if let Some((a,b)) = active {
            use super::jobs::Edge;
            if let Some(hint) = transcript::edge_note(&app.words,a,b) {
                content = content.push(text(format!("Active range · {hint}")).size(13).color(CHECK_AUDIO));
            }
            content = content.push(row![
                button(text("Across In").size(13)).on_press_maybe(can_edit.then_some(Message::CheckEdge(Edge::AcrossIn))),
                button(text("Across Out").size(13)).on_press_maybe(can_edit.then_some(Message::CheckEdge(Edge::AcrossOut))),
                button(text("Transcript").size(13)).on_press(Message::Panel(Panel::Transcript)),
            ].spacing(5));
        }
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
            .push(note("Check ASR wording and both cuts against audio. Captions can miss words or drift. Packages include editable SRT when available."))
            .push(button("Preview export framing").style(button::secondary).on_press_maybe((can_edit&&range_ok).then_some(Message::PreviewStyled)))
            .push(checkbox("Normalize audio (-16 LUFS / -2 dBTP target)",app.normalize_audio).on_toggle_maybe(can_edit.then_some(Message::NormalizeAudio)))
            .push(note("Optional whole-track loudness processing, not speech isolation."));
    }
    if package {
        content = content.push(
            checkbox("Use clip names in filenames", app.named_files)
                .on_toggle_maybe(can_edit.then_some(Message::NamedFiles)),
        );
        let index = app.selected.unwrap_or(0);
        if let Some(clip) = app.selects.get(index) {
            let stem = package::clip_stem(index + 1, clip, app.named_files);
            content = content.push(text(format!("{stem}.mp4 · Matching SRT when available")).size(13).color(MUTED));
        }
    }
    let picker = match app.export_mode {
        ExportMode::Package => dialogs::Kind::ExportFolder,
        ExportMode::Resolve => dialogs::Kind::ExportOtio,
        ExportMode::Vertical => dialogs::Kind::ExportMp4,
    };
    if dialogs::available() {
        content = content.push(
            button(if package { "Choose parent for new package" } else { "Choose destination..." })
                .on_press_maybe(can_edit.then_some(Message::Browse(picker))),
        );
    }
    if package {
        if let Some((index, clip)) = app.selected.and_then(|i| app.selects.get(i).map(|s| (i, s))) {
            content = content.push(card(column![
                text(format!("Only #{:03}  ·  {}", index + 1, clip.label)).size(16).color(ACCENT),
                if dialogs::available() {
                    column![button("Use previous package")
                        .on_press_maybe(can_edit.then_some(Message::Browse(dialogs::Kind::PreviousPackage)))]
                } else { column![] },
                note("Use the folder containing selects.json or paste its path below. A new revision goes beside it."),
                button(text(format!("Export revision of #{:03}", index + 1)))
                    .on_press_maybe((valid && !app.has_select_draft() && !app.caption_draft()
                        && app.crop_reviewed(false)).then_some(Message::ExportRevision)),
                note("Apply trims first. Earlier folders stay untouched.")
            ].spacing(6)));
        } else {
            content = content.push(note("For one revision, first select a saved clip in Clips."));
        }
    }
    if app.last_output.is_some() && dialogs::available() {
        content = content.push(
            button("Open output folder").on_press_maybe((!app.busy).then_some(Message::OpenOutput)),
        );
    }
    let destination_hint = if package { "New or previous package path" } else { "New destination path" };
    if package {
        content = content.push(text_input("Optional source SRT for sidecars", &app.captions_path)
            .on_input_maybe(can_edit.then_some(Message::CaptionsPath)));
        if !app.captions_path.trim().is_empty() {
            content = content.push(note("SRT files use the external captions. Burned captions use the edited transcript."));
        }
    }
    content.push(text_input(destination_hint, &app.output).on_input_maybe(can_edit.then_some(Message::Output)))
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
    if dialogs::available() {
        content = content.push(button("Reuse local Whisper setup")
            .on_press_maybe(idle.then_some(Message::Browse(dialogs::Kind::LocalSetup))))
            .push(note("Select your trusted whisper-setup.json. Check its decoder path before analysis. Session only, no download."));
    }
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
    content = content.push(checkbox("Podcast Q&A", app.podcast_mode)
        .on_toggle_maybe((!app.busy).then_some(Message::PodcastMode)));
    if app.podcast_mode {
        content = content.push(checkbox("Full exchange", !app.tight_questions)
            .on_toggle_maybe((!app.busy).then_some(Message::FullExchanges)));
        content = content.push(note(if app.tight_questions {
            "Tighter Q&A. Check both edges. Saved overlaps are hidden."
        } else {
            "Follow replies and stories across interruptions. ASR gaps can contain speech. Check both cuts. New drafts use A-roll."
        }));
    }
    content = content.push(discover::header(app));
    if !app.suggestions.is_empty() && app.finder.mode == finder::Mode::All {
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
            note("Check context, consent and rights separately from your speech review."),
            button("Next unreviewed").on_press_maybe(
                (ready && app.finder.filter != finder::ReviewFilter::Shortlist)
                    .then_some(Message::NextUnreviewed)
            ),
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
            let excerpt = discover::sample(&app.words, s.start_ms, s.end_ms);
            let cue = app.priority_cue(s.start_ms, s.end_ms).map(|c| {
                text(format!("Possible laughter at {} · {} · breaks score ties only. Listen to check.",
                    tc(c.peak_ms), c.evidence)).size(13).color(ACCENT)
            });
            content = content.push(card(
                column![
                    row![
                        text(format!("{} - {}", tc(s.start_ms), tc(s.end_ms)))
                            .width(Length::Fill)
                            .size(14),
                        button(text("Play").size(13))
                            .on_press_maybe(ready.then_some(Message::Audition(finder::Item::Candidate(i), finder::Action::Context))),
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
                    text(format!("{} {} · {}", if app.podcast_mode { "Q&A cues" } else { "Speech weight" }, s.score, s.reason))
                        .size(12)
                        .color(MUTED)
                ]
                .push_maybe(cue)
                .spacing(5),
            ));
        }
    }
    if app.suggestions.is_empty() && app.finder.mode == finder::Mode::Discover {
        content=content.push(title("Moments")).push(note("Suggestions appear after local analysis. You can also trim any part of the source now."));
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
            "Sound changes alone cannot identify laughter. Play includes up to 8 s of lead-in. Play from cursor starts at the marker.",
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
        content = content.push(note("Resolve exports these clips in order on one synchronized timeline."));
        for (index, select) in app.selects.iter().enumerate() {
            let can_reorder = idle && !app.has_select_draft();
            content = content.push(card(
                column![
                    text(format!(
                        "#{} | {} | {} | {} - {}",
                        index + 1,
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
fn transcript_window(app: &App, start: u64, end: u64, reviewing: bool) -> (transcript::Window, u8) {
    let margin = app.transcript_context.unwrap_or(if reviewing { 30 } else { 8 });
    let view = if margin == 8 {
        transcript::window(&app.words, start, end)
    } else {
        transcript::with_context(&app.words, start, end, u64::from(margin) * 1_000)
    };
    (view, margin)
}

fn transcript(app: &App) -> Column<'_, Message> {
    let ready = ready(app);
    let mut content = column![].spacing(9);
    if !app.words.is_empty() {
        content = content.push(
            row![
                text_input("Find a word or phrase", &app.search_query)
                    .on_input(Message::SearchQuery)
                    .on_submit(Message::SearchTranscript),
                button("Search")
                    .style(button::primary)
                    .on_press(Message::SearchTranscript)
            ]
            .spacing(6),
        );
        if let Some(index) = app.word_selected.filter(|&i| i < app.words.len()) {
            content = content.push(word_editor(app, index));
        }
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

        if !app.seam_flags.is_empty() || app.review_seams {
            content = content.push(
                checkbox(format!("Check chunk boundaries ({})", app.seam_flags.len()), app.review_seams)
                    .on_toggle(Message::ReviewSeams),
            );
        }
        if app.review_seams {
            if app.seam_flags.is_empty() {
                return content.push(note("No possible seam duplicates."));
            }
            for seam in &app.seam_flags {
                content = content.push(text(format!("Seam at {}", tc(seam.boundary_ms))).color(ACCENT));
                for index in [seam.left, seam.right] {
                    content = content.push(word_controls(app, index, true, false));
                }
            }
            return content;
        }

        let (Some(start), Some(end)) = (seconds(&app.start), seconds(&app.end)) else {
            return content.push(note("Enter both In and Out to review a range."));
        };
        if start >= end || end - start > clipcaptionai_native::project::MAX_CLIP_MS {
            return content.push(note("Set Out after In and keep the range within three minutes."));
        }
        use super::jobs::Edge;
        let edge = |label, which| button(text(label).size(13)).padding([5, 7])
            .on_press_maybe((ready && app.feedback_range().is_some()).then_some(Message::CheckEdge(which)));
        let item = app.current_item();
        let (view, margin) = transcript_window(app, start, end, item.is_some());
        let across = app.transcript_context.unwrap_or(4);
        let mut choices = row![note("Context")].spacing(4).align_y(Alignment::Center);
        for choice in [None, Some(4), Some(8), Some(15), Some(30)] {
            let label = choice.map_or_else(|| "Auto".into(), |s| format!("{s} s"));
            let option = button(text(label).size(13)).padding([4, 7])
                .on_press(Message::TranscriptContext(choice));
            choices = choices.push(if choice == app.transcript_context {
                option.style(button::primary)
            } else {
                option.style(button::secondary)
            });
        }
        content = content.push(choices)
            .push(text(format!("Show up to {margin} s per side. Across In and Out play up to {across} s per side. Context also adjusts Q&A and audio cue playback."))
                .size(13).color(MUTED))
            .push(row![edge("First 6 s", Edge::Opening), edge("Last 6 s", Edge::Ending),
                edge("Across In", Edge::AcrossIn), edge("Across Out", Edge::AcrossOut)].spacing(4));
        if let Some(item) = item {
            content = content.push(row![
                button(text("Back to moments").size(13)).on_press(Message::Panel(Panel::Moments)),
                button(text("Play wider").size(13)).on_press_maybe(ready.then_some(Message::Audition(item, finder::Action::Wider)))
            ].spacing(7));
        }
        let selected = view.entries.iter().filter(|e| e.selected).count();
        content = content
            .push(row![
                text(format!("{selected} words in range")).size(17).color(ACCENT).width(Length::Fill),
                checkbox("Edit words", app.show_word_details).on_toggle(Message::ShowWordDetails),
            ].spacing(8).align_y(Alignment::Center))
            .push(note("Click a word to hear up to 8 s, even past Out. Gray words give context. Playback keeps the cut intact."));
        if app.show_word_details {
            content = content.push(note("In and Out set a draft edge at the word start or end. Listen across both cuts. ASR timing can drift."));
        }
        if view.entries.iter().any(|e| word_warning(&app.words[e.index]).is_some()) {
            content = content.push(
                text("Pink marks long words (2 s or more) or low confidence (under 50%). Check SRT sidecar timing against the audio.")
                    .size(13)
                    .color(CHECK_TIMING),
            );
        }
        if view.entries.iter().any(|e| e.check_audio && word_warning(&app.words[e.index]).is_none()) {
            content = content.push(
                text("Orange marks possible repeats and sound descriptions. Check the audio.")
                    .size(13)
                    .color(CHECK_AUDIO),
            );
        }
        let position = seconds(&app.position);
        let entries = &view.entries;
        for (marker, section) in [
            (None, &entries[..view.in_at]),
            (Some(("IN", start)), &entries[view.in_at..view.out_at]),
            (Some(("OUT", end)), &entries[view.out_at..]),
        ] {
            if let Some((name, ms)) = marker {
                let crossing = entries.iter().any(|e| {
                    let w = &app.words[e.index];
                    w.start_ms < ms && w.end_ms > ms
                });
                let label = if crossing { "   Timed word overlaps cut" } else { "" };
                content = content.push(
                    text(format!("{name}   {}{label}", tc(ms))).size(14).color(ACCENT),
                );
                if name == "IN" && selected == 0 {
                    content = content.push(note("No timed words overlap this range."));
                }
            }
            if app.show_word_details {
                for entry in section {
                    content = content.push(word_controls(app, entry.index, entry.selected, entry.check_audio));
                }
                continue;
            }
            for paragraph in transcript::paragraphs(section, &app.words) {
                use iced::widget::{rich_text, span};
                let first = paragraph[0].index;
                let spans = paragraph.iter().map(|entry| {
                    let w = &app.words[entry.index];
                    let current = position.is_some_and(|ms| w.start_ms <= ms && ms < w.end_ms);
                    let warning = word_warning(w).is_some();
                    span(format!("{} ", w.text))
                        .link_maybe(ready.then_some(entry.index))
                        .color(word_color(entry.selected, entry.check_audio, warning))
                        .background_maybe(if current {
                            Some(Color::from_rgb8(35, 83, 92))
                        } else {
                            warning.then_some(Color::from_rgb8(75, 39, 55))
                        })
                }).collect::<Vec<_>>();
                let words: Element<'_, usize> = rich_text(spans)
                    .width(Length::Fill)
                    .size(17)
                    .line_height(text::LineHeight::Relative(1.45))
                    .wrapping(text::Wrapping::WordOrGlyph)
                    .into();
                content = content
                    .push(
                        row![
                            text(tc(app.words[first].start_ms)).size(13).color(MUTED).width(Length::Fill),
                            button(text("Frame").size(13))
                                .padding([2, 6])
                                .style(button::secondary)
                                .on_press_maybe(ready.then_some(Message::PreviewWord(first))),
                        ]
                        .align_y(Alignment::Center),
                    )
                    .push(words.map(Message::PlayWord));
            }
        }
    } else {
        content = content
            .push(title("Transcript"))
            .push(note("Timed editable words appear after local analysis."));
    }
    content
}

const CHECK_AUDIO: Color = Color::from_rgb(1.0, 0.74, 0.44);
const CHECK_TIMING: Color = Color::from_rgb(1.0, 0.66, 0.77);

fn word_warning(word: &Word) -> Option<&'static str> {
    let long = word.end_ms.saturating_sub(word.start_ms) >= 2_000;
    let uncertain = word.confidence.is_some_and(|value| value < 0.5);
    match (long, uncertain) {
        (true, true) => Some("Long word · low confidence"),
        (true, false) => Some("Long word"),
        (false, true) => Some("Low confidence"),
        (false, false) => None,
    }
}

fn word_color(selected: bool, check_audio: bool, warning: bool) -> Color {
    if warning {
        CHECK_TIMING
    } else if check_audio {
        CHECK_AUDIO
    } else if selected {
        Color::from_rgb8(235, 240, 245)
    } else {
        MUTED
    }
}

fn word_controls(app: &App, i: usize, selected: bool, check_audio: bool) -> Column<'_, Message> {
    let ready = ready(app);
    let word = &app.words[i];
    let warning = word_warning(word);
    let mut times = format!("{} – {} s", time_text(word.start_ms), time_text(word.end_ms));
    if let Some(reason) = warning {
        times.push_str(" · ");
        times.push_str(reason);
    }
    column![
        text(times)
            .size(12)
            .color(if warning.is_some() { CHECK_TIMING } else { MUTED }),
        row![
            button(text(&word.text).color(word_color(selected, check_audio, warning.is_some())))
                .style(button::text)
                .padding([2, 0])
                .width(Length::Fill)
                .on_press_maybe(ready.then_some(Message::PlayWord(i))),
            button(text("In").size(13)).padding([4,6]).on_press_maybe(ready.then_some(Message::InAtWord(i))),
            button(text("Out").size(13)).padding([4,6]).on_press_maybe(ready.then_some(Message::OutAtWord(i))),
            button("Frame").on_press_maybe(ready.then_some(Message::PreviewWord(i))),
            button("Edit").on_press_maybe(ready.then_some(Message::EditWord(i))),
        ]
        .spacing(5)
        .align_y(Alignment::Center),
    ]
    .spacing(4)
}

fn word_editor(app: &App, index: usize) -> Element<'_, Message> {
    let ready = ready(app);
    card(column![
                text(format!("Editing word {} at {}", index + 1, tc(app.words[index].start_ms))).size(13),
                text_input("Correct word or enter a missing phrase", &app.word_draft)
                    .on_input_maybe(ready.then_some(Message::WordDraft)),
                row![
                    text_input("Start time", &app.word_start)
                        .on_input_maybe(ready.then_some(Message::WordStart)),
                    text_input("End time", &app.word_end)
                        .on_input_maybe(ready.then_some(Message::WordEnd)),
                ].spacing(5),
                row![
                    button("Cancel").on_press(Message::CancelWord),
                    button("Split phrase").on_press_maybe(
                        (ready && app.word_draft.split_whitespace().nth(1).is_some()).then_some(Message::SplitWord)
                    ),
                    button("Apply")
                        .style(button::primary)
                        .on_press_maybe(ready.then_some(Message::CommitWord)),
                ].spacing(5),
                note("Apply keeps one cue. Split phrase replaces it with evenly timed words. Play to check estimated timing.")
            ]
            .spacing(5),
    ).into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::advanced::{clipboard, layout, mouse, widget::Tree, Layout, Shell};

    #[test]
    fn context_choice_links_transcript_and_edge_playback_without_editing_the_cut() {
        use super::super::jobs::Edge;
        let mut app = App {
            loaded: Some((PathBuf::from("local.mp4"), 60_000)),
            source: "local.mp4".into(),
            start: "20".into(),
            end: "40".into(),
            position: "28".into(),
            ..App::default()
        };
        app.words = [1_000, 9_000, 15_000, 23_000, 39_900, 45_000, 51_100, 59_000]
            .into_iter()
            .map(|ms| Word {
                text: format!("w{ms}"), start_ms: ms, end_ms: ms + 100, confidence: None,
            })
            .collect();
        let original = app.words.clone();
        let indices = |app: &App, reviewing| {
            transcript_window(app, 20_000, 40_000, reviewing)
                .0.entries.into_iter().map(|e| e.index).collect::<Vec<_>>()
        };
        assert_eq!(indices(&app, false), [2, 3, 4, 5]);
        assert_eq!(indices(&app, true).len(), 8);
        assert_eq!(app.edge_bounds(Edge::AcrossIn), Some((16_000, 24_000)));
        for (s, count) in [(4, 2), (8, 4), (15, 6), (30, 8)] {
            let _ = app.update(Message::TranscriptContext(Some(s)));
            assert_eq!(indices(&app, false).len(), count);
            assert_eq!(indices(&app, false), indices(&app, true));
            let m = u64::from(s) * 1_000;
            assert_eq!(app.edge_bounds(Edge::AcrossIn), Some((20_000u64.saturating_sub(m), 20_000 + m)));
            assert_eq!(app.edge_bounds(Edge::AcrossOut), Some((40_000 - m, (40_000 + m).min(60_000))));
            assert_eq!(app.edge_bounds(Edge::Opening), Some((20_000, 26_000)));
            assert_eq!(app.edge_bounds(Edge::Ending), Some((34_000, 40_000)));
        }
        let _ = app.update(Message::TranscriptContext(Some(255)));
        assert_eq!(app.transcript_context, Some(30));
        let _ = app.update(Message::TranscriptContext(None));
        assert_eq!(indices(&app, false), [2, 3, 4, 5]);
        assert_eq!(app.feedback_range(), Some((20_000, 40_000)));
        assert_eq!(app.position, "28");
        assert_eq!(app.words, original);
        assert!(!app.dirty && !app.draft_edited);
    }

    #[test]
    fn word_warnings_distinguish_long_uncertain_and_unknown_confidence() {
        let mut w = Word { text: "word".into(), start_ms: 1, end_ms: 2_000, confidence: None };
        assert_eq!(word_warning(&w), None);
        w.confidence = Some(0.5);
        assert_eq!(word_warning(&w), None);
        w.confidence = Some(0.499);
        assert_eq!(word_warning(&w), Some("Low confidence"));
        w.end_ms = 2_001;
        assert_eq!(word_warning(&w), Some("Long word · low confidence"));
        w.confidence = None;
        assert_eq!(word_warning(&w), Some("Long word"));
        assert_eq!(word_color(true, true, true), CHECK_TIMING);
        assert_eq!(word_color(true, true, false), CHECK_AUDIO);
    }

    #[test]
    fn clicking_text_uses_the_source_index_even_after_the_old_page_boundary() {
        let mut app = App {
            loaded: Some((PathBuf::from("local.mp4"), 120_000)),
            source: "local.mp4".into(),
            start: "90".into(),
            end: "93".into(),
            ..App::default()
        };
        app.words = (0..70).map(|i| Word {
            text: "earlier".into(), start_ms: i * 500, end_ms: i * 500 + 400, confidence: None,
        }).collect();
        app.words.push(Word {
            text: "Question".into(), start_ms: 91_000, end_ms: 92_000, confidence: None,
        });
        let mut element: Element<'_, Message> = transcript(&app).into();
        let widget = element.as_widget_mut();
        let renderer = iced::Renderer::new(iced::Font::DEFAULT, iced::Pixels(16.0));
        let mut tree = Tree::new(&*widget);
        let limits = layout::Limits::new(iced::Size::ZERO, iced::Size::new(600.0, 900.0));
        let node = widget.layout(&mut tree, &renderer, &limits);
        // With no post-roll text the paragraph immediately precedes OUT.
        let body = node.children()[node.children().len() - 2].bounds();
        let cursor = mouse::Cursor::Available(iced::Point::new(body.x + 7.0, body.center_y()));
        let mut messages = Vec::new();
        let mut shell = Shell::new(&mut messages);
        for input in [
            mouse::Event::ButtonPressed(mouse::Button::Left),
            mouse::Event::ButtonReleased(mouse::Button::Left),
        ] {
            let _ = widget.on_event(
                &mut tree, iced::Event::Mouse(input), Layout::new(&node), cursor, &renderer,
                &mut clipboard::Null, &mut shell, &node.bounds(),
            );
        }
        assert!(matches!(messages.as_slice(), [Message::PlayWord(70)]), "{messages:?}");
    }
}
