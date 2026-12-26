use clipcaptionai_native::project::{Project, Role, Select, MAX_SELECTS};
use clipcaptionai_native::{export_timeline, media, package, parse_seconds as seconds};
use iced::widget::{button, column, image, pick_list, row, slider, text, text_input};
use iced::{Element, Length, Task};
use std::path::PathBuf;

const ZOOM_MS: u64 = 120_000;

#[derive(Default)]
struct App {
    source: String,
    loaded: Option<(PathBuf, u64)>,
    position: String,
    zoom_start_ms: u64,
    start: String,
    end: String,
    output: String,
    preset: Preset,
    project_path: String,
    captions_path: String,
    label: String,
    role: Role,
    selects: Vec<Select>,
    selected: Option<usize>,
    saved: Option<Project>,
    preview: Option<image::Handle>,
    busy: bool,
    dirty: bool,
    discard: Option<Discard>,
    status: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Preset {
    #[default]
    ByRole,
    Vertical,
    SourceQuality,
    LosslessVideo,
}

impl Preset {
    fn profile(self) -> Option<media::ExportProfile> {
        match self {
            Self::ByRole => None,
            Self::Vertical => Some(media::ExportProfile::Vertical),
            Self::SourceQuality => Some(media::ExportProfile::SourceQuality),
            Self::LosslessVideo => Some(media::ExportProfile::LosslessVideo),
        }
    }
}

impl std::fmt::Display for Preset {
    fn fmt(&self, writer: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        writer.write_str(match self {
            Self::ByRole => "Auto by clip role",
            Self::Vertical => "Vertical MP4",
            Self::SourceQuality => "Source framing · high quality",
            Self::LosslessVideo => "Lossless video · AAC audio",
        })
    }
}

#[derive(Clone, Copy)]
enum Discard {
    Reset,
    Reopen,
}

#[derive(Debug, Clone)]
enum Message {
    Source(String),
    Dropped(PathBuf),
    Position(String),
    Seek(u32),
    FineSeek(u32),
    CenterZoom,
    Step(i64),
    Start(String),
    End(String),
    Output(String),
    Preset(Preset),
    MarkIn,
    MarkOut,
    Open,
    Reset,
    DiscardChanges,
    KeepChanges,
    ReopenConfirmed,
    ProjectPath(String),
    CaptionsPath(String),
    Label(String),
    Role(Role),
    AddSelect,
    FindMoments,
    MomentsFound(Result<Vec<Select>, String>),
    UpdateSelect,
    EditSelect(usize),
    RemoveSelect(usize),
    MoveUp(usize),
    SaveProject,
    ReopenProject,
    Relink,
    ExportPackage,
    ExportTimeline,
    Saved(Result<Project, String>),
    Reopened(
        bool,
        Result<(Project, Result<media::Source, String>), String>,
    ),
    Preview,
    Export,
    PlayRange,
    PlaybackDone(Result<(), String>),
    Previewed(Result<Vec<u8>, String>),
    Exported(Result<(), String>),
}

fn background<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
    done: impl FnOnce(Result<T, String>) -> Message + Send + 'static,
) -> Task<Message> {
    let (send, receive) = iced::futures::channel::oneshot::channel();
    std::thread::spawn(move || {
        let _ = send.send(work());
    });
    Task::perform(
        async move {
            done(
                receive
                    .await
                    .unwrap_or_else(|_| Err("Media worker stopped unexpectedly.".into())),
            )
        },
        |message| message,
    )
}

impl App {
    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Source(value) => {
                self.source = value;
                self.status.clear();
            }
            Message::Dropped(path) if !self.busy => {
                self.source = path.to_string_lossy().into_owned();
                if self.saved.is_some() {
                    self.status = "Select Relink to verify the original footage.".into();
                } else {
                    return self.update(Message::Open);
                }
            }
            Message::Dropped(_) => {}
            Message::Reset if self.dirty => self.discard = Some(Discard::Reset),
            Message::Reset => *self = Self::default(),
            Message::KeepChanges => self.discard = None,
            Message::DiscardChanges => match self.discard.take() {
                Some(Discard::Reset) => *self = Self::default(),
                Some(Discard::Reopen) => return self.update(Message::ReopenConfirmed),
                None => {}
            },
            Message::ProjectPath(value) => self.project_path = value,
            Message::CaptionsPath(value) => self.captions_path = value,
            Message::Label(value) => self.label = value,
            Message::Role(value) => self.role = value,
            Message::FindMoments => {
                let Some((source, duration)) = self.loaded.clone() else {
                    return Task::none();
                };
                self.busy = true;
                self.status = "Analyzing audio activity…".into();
                return background(
                    move || clipcaptionai_native::moments::suggest(&source, duration),
                    Message::MomentsFound,
                );
            }
            Message::MomentsFound(result) => {
                self.busy = false;
                match result {
                    Ok(candidates) => {
                        let before = self.selects.len();
                        for candidate in candidates {
                            if self.selects.len() == MAX_SELECTS {
                                break;
                            }
                            if !self.selects.iter().any(|select| {
                                select.start_ms == candidate.start_ms
                                    && select.end_ms == candidate.end_ms
                            }) {
                                self.selects.push(candidate);
                            }
                        }
                        let count = self.selects.len() - before;
                        self.dirty |= count > 0;
                        self.status = if count > 0 {
                            format!("Added {count} audio activity suggestions. Review the cuts before export.")
                        } else {
                            "No new audio activity suggestions.".into()
                        };
                    }
                    Err(error) => self.status = error,
                }
            }
            Message::AddSelect | Message::UpdateSelect => {
                let Some(select) = self.current_select() else {
                    self.status = "Enter a name and a valid range up to three minutes.".into();
                    return Task::none();
                };
                if matches!(message, Message::UpdateSelect) {
                    let Some(index) = self.selected else {
                        return Task::none();
                    };
                    self.selects[index] = select;
                } else {
                    if self.selects.len() >= MAX_SELECTS {
                        self.status = format!("A project can hold up to {MAX_SELECTS} selects.");
                        return Task::none();
                    }
                    self.selects.push(select);
                }
                self.dirty = true;
                self.selected = None;
                self.label.clear();
                self.status = "Select added to the project.".into();
            }
            Message::EditSelect(index) => {
                let select = &self.selects[index];
                self.start = time_text(select.start_ms);
                self.end = time_text(select.end_ms);
                self.position = self.start.clone();
                self.label = select.label.clone();
                self.role = select.role;
                self.selected = Some(index);
                self.center_zoom();
                return self.update(Message::Preview);
            }
            Message::RemoveSelect(index) => {
                self.selects.remove(index);
                self.dirty = true;
                self.selected = None;
            }
            Message::MoveUp(index) => {
                self.selects.swap(index, index - 1);
                self.dirty = true;
                self.selected = None;
            }
            Message::SaveProject => {
                let Some((source, _)) = self.loaded.clone() else {
                    return Task::none();
                };
                let path = PathBuf::from(self.project_path.trim());
                let selects = self.selects.clone();
                let saved = self.saved.clone();
                self.busy = true;
                self.status = "Saving project snapshot…".into();
                return background(
                    move || {
                        let project = checked_project(saved, &source, selects)?;
                        project.save(&path)?;
                        Ok(project)
                    },
                    Message::Saved,
                );
            }
            Message::Saved(result) => {
                self.busy = false;
                match result {
                    Ok(project) => {
                        self.dirty = false;
                        self.saved = Some(project);
                        self.status =
                            "Project snapshot saved. Use a new filename to save another revision."
                                .into();
                    }
                    Err(error) => self.status = error,
                }
            }
            Message::ReopenProject if self.dirty => self.discard = Some(Discard::Reopen),
            Message::ReopenProject | Message::ReopenConfirmed | Message::Relink => {
                let path = PathBuf::from(self.project_path.trim());
                let replacement = PathBuf::from(self.source.trim());
                let saved = self.saved.clone();
                let selects = self.selects.clone();
                let relink = matches!(message, Message::Relink);
                self.busy = true;
                self.status = if relink {
                    "Verifying relinked footage…"
                } else {
                    "Opening project…"
                }
                .into();
                return background(
                    move || {
                        let project = if relink {
                            checked_project(saved, &replacement, selects)?
                        } else {
                            Project::open(&path)?
                        };
                        let info = if relink {
                            media::probe(&project.source)
                        } else {
                            project
                                .verify_source()
                                .and_then(|()| media::probe(&project.source))
                        };
                        Ok((project, info))
                    },
                    move |result| Message::Reopened(relink, result),
                );
            }
            Message::Reopened(relinked, result) => {
                self.busy = false;
                match result {
                    Ok((project, info)) => {
                        self.dirty = relinked;
                        self.selects = project.selects.clone();
                        self.source = project.source.to_string_lossy().into_owned();
                        self.selected = None;
                        self.preview = None;
                        self.saved = Some(project);
                        match info {
                            Ok(info) => {
                                self.loaded = Some((PathBuf::from(&self.source), info.duration_ms));
                                if let Some(first) = self.selects.first() {
                                    self.start = time_text(first.start_ms);
                                    self.end = time_text(first.end_ms);
                                    self.position = self.start.clone();
                                } else {
                                    self.start = "0".into();
                                    self.end = time_text(info.duration_ms.min(30_000));
                                    self.position = "0".into();
                                }
                                self.center_zoom();
                                return self.update(Message::Preview);
                            }
                            Err(error) => {
                                self.loaded = None;
                                self.status = format!("{error} Enter the original file path and select Relink if it moved.");
                            }
                        }
                    }
                    Err(error) => self.status = error,
                }
            }
            Message::ExportPackage | Message::ExportTimeline => {
                let Some((source, _)) = self.loaded.clone() else {
                    return Task::none();
                };
                let destination = PathBuf::from(self.output.trim());
                let selects = self.selects.clone();
                let saved = self.saved.clone();
                let captions = (!self.captions_path.trim().is_empty())
                    .then(|| PathBuf::from(self.captions_path.trim()));
                let timeline = matches!(message, Message::ExportTimeline);
                let profile = self.preset.profile();
                self.busy = true;
                self.status = if timeline {
                    "Writing editable timeline…"
                } else {
                    "Exporting selects…"
                }
                .into();
                return background(
                    move || {
                        let project = checked_project(saved, &source, selects)?;
                        if timeline {
                            export_timeline(&project, &destination)
                        } else {
                            package::export_with_profile(
                                &project,
                                &destination,
                                captions.as_deref(),
                                profile,
                            )
                        }
                    },
                    Message::Exported,
                );
            }
            Message::Preset(value) => self.preset = value,
            Message::MarkIn => self.start.clone_from(&self.position),
            Message::MarkOut => self.end.clone_from(&self.position),
            Message::Position(value) => self.position = value,
            Message::Seek(position) | Message::FineSeek(position) if !self.busy => {
                self.position = time_text(position.into());
                if matches!(message, Message::Seek(_)) {
                    self.center_zoom();
                }
            }
            Message::CenterZoom if !self.busy => self.center_zoom(),
            Message::Step(delta) if !self.busy => {
                let Some((_, duration)) = self.loaded else {
                    return Task::none();
                };
                let position = seconds(&self.position)
                    .unwrap_or(0)
                    .saturating_add_signed(delta)
                    .min(duration.saturating_sub(1));
                self.position = time_text(position);
                self.center_zoom();
                return self.update(Message::Preview);
            }
            Message::Seek(_) | Message::FineSeek(_) | Message::CenterZoom | Message::Step(_) => {}

            Message::Start(value) => self.start = value,
            Message::End(value) => self.end = value,
            Message::Output(value) => self.output = value,
            Message::Open => {
                if !self.selects.is_empty() || self.saved.is_some() {
                    self.status = "Use Relink for this project, or start a new project to pick different footage.".into();
                    return Task::none();
                }
                let source = PathBuf::from(self.source.trim());
                self.busy = true;
                self.status = "Reading source…".into();
                self.loaded = None;
                self.preview = None;
                return background(
                    move || {
                        let project = Project::new(&source, Vec::new())?;
                        let info = media::probe(&project.source);
                        Ok((project, info))
                    },
                    |result| Message::Reopened(false, result),
                );
            }
            Message::PlayRange => {
                let Some((source, _)) = self.loaded.clone() else {
                    return Task::none();
                };
                let (Some(start), Some(end)) = (seconds(&self.start), seconds(&self.end)) else {
                    self.status = "Set valid In and Out times to play a range.".into();
                    return Task::none();
                };
                self.busy = true;
                self.status =
                    "Playing range in FFplay. Close the player to continue editing.".into();
                return background(
                    move || media::play_range(&source, start, end),
                    Message::PlaybackDone,
                );
            }
            Message::PlaybackDone(result) => {
                self.busy = false;
                self.status = result
                    .err()
                    .unwrap_or_else(|| "Range playback ended.".into());
            }
            Message::Preview => {
                let Some((source, duration)) = self.loaded.clone() else {
                    return Task::none();
                };
                let Some(position) = seconds(&self.position).filter(|value| *value < duration)
                else {
                    self.status = "Enter a preview time within the recording.".into();
                    return Task::none();
                };
                self.busy = true;
                self.preview = None;
                self.status = "Reading frame…".into();
                return background(
                    move || media::preview(&source, position),
                    Message::Previewed,
                );
            }
            Message::Previewed(result) => {
                self.busy = false;
                match result {
                    Ok(bytes) => {
                        self.preview = Some(image::Handle::from_bytes(bytes));
                        self.status = "Preview frame ready.".into();
                    }
                    Err(error) => self.status = error,
                }
            }
            Message::Export => {
                let Some((_, duration)) = self.loaded.as_ref() else {
                    return Task::none();
                };
                let (Some(start), Some(end)) = (seconds(&self.start), seconds(&self.end)) else {
                    self.status = "Enter a start and end time in seconds.".into();
                    return Task::none();
                };
                if start >= end || end > *duration || self.output.trim().is_empty() {
                    self.status = "Choose a valid range and a new MP4 output path.".into();
                    return Task::none();
                }
                let output = PathBuf::from(self.output.trim());
                let saved = self.saved.clone();
                self.busy = true;
                self.status = "Exporting MP4…".into();
                let profile = self.preset.profile().unwrap_or_default();
                return background(
                    move || {
                        let project = saved.ok_or("Open the original footage first.")?;
                        project.verify_source()?;
                        media::export_with_profile(&project.source, &output, start, end, profile)
                    },
                    Message::Exported,
                );
            }
            Message::Exported(result) => {
                self.busy = false;
                self.status = result.err().unwrap_or_else(|| "Export complete.".into());
            }
        }
        Task::none()
    }

    fn current_select(&self) -> Option<Select> {
        let (_, duration) = self.loaded.as_ref()?;
        let start_ms = seconds(&self.start)?;
        let end_ms = seconds(&self.end)?;
        if end_ms > *duration {
            return None;
        }
        Select::new(self.label.trim().into(), self.role, start_ms, end_ms).ok()
    }

    fn center_zoom(&mut self) {
        if let Some((_, duration)) = self.loaded {
            let position = seconds(&self.position).unwrap_or(0);
            self.zoom_start_ms = position
                .saturating_sub(ZOOM_MS / 2)
                .min(duration.saturating_sub(ZOOM_MS));
        }
    }

    fn view(&self) -> Element<'_, Message> {
        if self.discard.is_some() {
            return column![
                text("Unsaved changes").size(28),
                text("Save a project snapshot before leaving, or discard your unsaved changes."),
                row![
                    button("Keep editing").on_press(Message::KeepChanges),
                    button("Discard changes").on_press(Message::DiscardChanges)
                ]
                .spacing(8)
            ]
            .spacing(14)
            .padding(24)
            .into();
        }
        let idle = !self.busy;
        let source_matches = self
            .loaded
            .as_ref()
            .is_some_and(|(path, _)| path == std::path::Path::new(self.source.trim()));
        let ready = idle && source_matches;
        let path_ready = idle && !self.project_path.trim().is_empty();
        let source_ready = idle && !self.source.trim().is_empty();
        let export_ready = ready && !self.selects.is_empty() && !self.output.trim().is_empty();
        let mut content = column![
            row![
                text("ClipCaptionAI").size(34).width(Length::Fill),
                button("New project").on_press_maybe(idle.then_some(Message::Reset))
            ]
            .spacing(12),
            row![
                text_input("Project snapshot path (.json)", &self.project_path)
                    .on_input_maybe(idle.then_some(Message::ProjectPath)),
                button("Open project").on_press_maybe(path_ready.then_some(Message::ReopenProject)),
                button("Save snapshot")
                    .on_press_maybe((path_ready && ready).then_some(Message::SaveProject))
            ]
            .spacing(8),
            row![
                text_input("Drop footage or enter its path", &self.source)
                    .on_input_maybe(idle.then_some(Message::Source)),
                button("Open footage").on_press_maybe(
                    (source_ready && self.saved.is_none() && self.selects.is_empty())
                        .then_some(Message::Open)
                ),
                button("Relink").on_press_maybe(
                    (source_ready && self.saved.is_some()).then_some(Message::Relink)
                )
            ]
            .spacing(8),
            text(&self.status)
        ]
        .spacing(14)
        .padding(24);
        if self.loaded.is_some() && !source_matches {
            content = content.push(text(
                "The path changed. Relink the recording or restore its original path to continue.",
            ));
        }
        if let Some((_, duration)) = &self.loaded {
            if ready && *duration > 1 {
                let max = duration - 1;
                let position = seconds(&self.position).unwrap_or(0).min(max);
                let zoom_start = self.zoom_start_ms.min(duration.saturating_sub(ZOOM_MS));
                let zoom_end = zoom_start.saturating_add(ZOOM_MS).min(max);
                content = content.push(text("Source overview")).push(
                    slider(0..=max as u32, position as u32, Message::Seek)
                        .step(100_u32.min(max as u32))
                        .on_release(Message::Preview),
                );
                if *duration > ZOOM_MS {
                    content = content
                        .push(text(format!(
                            "Fine seek  {}–{} s",
                            time_text(zoom_start),
                            time_text(zoom_end)
                        )))
                        .push(
                            slider(
                                zoom_start as u32..=zoom_end as u32,
                                position.clamp(zoom_start, zoom_end) as u32,
                                Message::FineSeek,
                            )
                            .step(10_u32)
                            .on_release(Message::Preview),
                        );
                }
                content = content.push(
                    row![
                        button("Back 10 s").on_press(Message::Step(-10_000)),
                        button("Forward 10 s").on_press(Message::Step(10_000)),
                        button("Center fine seek")
                            .on_press_maybe((*duration > ZOOM_MS).then_some(Message::CenterZoom))
                    ]
                    .spacing(8),
                );
            }
            content = content
                .push(text(format!("Source duration  {} s", time_text(*duration))))
                .push(
                    row![
                        text_input("Preview time (seconds)", &self.position)
                            .on_input_maybe(ready.then_some(Message::Position)),
                        button("Preview frame").on_press_maybe(ready.then_some(Message::Preview)),
                        button("Find audio moments")
                            .on_press_maybe(ready.then_some(Message::FindMoments))
                    ]
                    .spacing(8),
                );
            if let Some(frame) = self.preview.as_ref().filter(|_| source_matches) {
                content = content.push(image(frame.clone()).height(Length::Fixed(220.0)));
            }
            content = content.push(
                row![
                    column![
                        text("Start (seconds)"),
                        text_input("0", &self.start)
                            .on_input_maybe(ready.then_some(Message::Start))
                    ],
                    column![
                        text("End (seconds)"),
                        text_input("30", &self.end).on_input_maybe(ready.then_some(Message::End))
                    ],
                    column![
                        text("Select name"),
                        text_input("Name this select", &self.label)
                            .on_input_maybe(ready.then_some(Message::Label))
                    ],
                    column![
                        text("Role"),
                        pick_list(
                            [Role::Aroll, Role::Broll, Role::Clip],
                            Some(self.role),
                            Message::Role
                        )
                    ],
                ]
                .spacing(8),
            );
            content = content.push(
                row![
                    button("Set In to playhead").on_press_maybe(ready.then_some(Message::MarkIn)),
                    button("Set Out to playhead").on_press_maybe(ready.then_some(Message::MarkOut)),
                    button("Play range").on_press_maybe(ready.then_some(Message::PlayRange)),
                    button("Add select").on_press_maybe(ready.then_some(Message::AddSelect)),
                    button("Update selected").on_press_maybe(
                        (ready && self.selected.is_some()).then_some(Message::UpdateSelect)
                    )
                ]
                .spacing(8),
            );
        }
        if !self.selects.is_empty() {
            content = content.push(text("Selects").size(22));
            for (index, select) in self.selects.iter().enumerate() {
                content = content.push(
                    row![
                        text(format!(
                            "{} · {} · {}–{} s",
                            select.role,
                            select.label,
                            time_text(select.start_ms),
                            time_text(select.end_ms)
                        ))
                        .width(Length::Fill),
                        button("Edit").on_press_maybe(ready.then_some(Message::EditSelect(index))),
                        button("Up")
                            .on_press_maybe((idle && index > 0).then_some(Message::MoveUp(index))),
                        button("Remove")
                            .on_press_maybe(idle.then_some(Message::RemoveSelect(index)))
                    ]
                    .spacing(8),
                );
            }
        }
        if self.loaded.is_some() {
            content = content
                .push(
                    row![
                        text("Export").size(22).width(Length::Fill),
                        pick_list(
                            [
                                Preset::ByRole,
                                Preset::Vertical,
                                Preset::SourceQuality,
                                Preset::LosslessVideo
                            ],
                            Some(self.preset),
                            Message::Preset
                        )
                    ]
                    .spacing(8),
                )
                .push(
                    text_input(
                        "Output path (.otio, .mp4, or a new folder for selects)",
                        &self.output,
                    )
                    .on_input_maybe(ready.then_some(Message::Output)),
                )
                .push(
                    text_input("Optional source captions (.srt)", &self.captions_path)
                        .on_input_maybe(ready.then_some(Message::CaptionsPath)),
                )
                .push(
                    row![
                        button("Export selects")
                            .on_press_maybe(export_ready.then_some(Message::ExportPackage)),
                        button("Export Resolve timeline")
                            .on_press_maybe(export_ready.then_some(Message::ExportTimeline)),
                        button("Export current clip")
                            .on_press_maybe(ready.then_some(Message::Export))
                    ]
                    .spacing(8),
                );
        }
        iced::widget::scrollable(content).into()
    }
}

fn time_text(milliseconds: u64) -> String {
    format!("{}.{:03}", milliseconds / 1000, milliseconds % 1000)
}

fn checked_project(
    saved: Option<Project>,
    source: &std::path::Path,
    selects: Vec<Select>,
) -> Result<Project, String> {
    if let Some(mut project) = saved {
        project.relink(source)?;
        project.replace_selects(selects)?;
        Ok(project)
    } else {
        Project::new(source, selects)
    }
}

pub fn run() -> Result<(), String> {
    iced::application("ClipCaptionAI", App::update, App::view)
        .subscription(|_| {
            iced::event::listen_with(|event, _, _| match event {
                iced::Event::Window(iced::window::Event::FileDropped(path)) => {
                    Some(Message::Dropped(path))
                }
                _ => None,
            })
        })
        .theme(|_| iced::Theme::Dark)
        .run()
        .map_err(|error| error.to_string())
}
