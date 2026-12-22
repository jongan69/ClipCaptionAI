mod captions;
mod handoff;
mod media;
mod package;
mod project;

use iced::widget::{button, column, image, pick_list, row, text, text_input};
use iced::{Element, Length, Task};
use project::{Project, Role, Select};
use std::path::PathBuf;

#[derive(Default)]
struct App {
    source: String,
    loaded: Option<(PathBuf, u64)>,
    position: String,
    start: String,
    end: String,
    output: String,
    project_path: String,
    captions_path: String,
    label: String,
    role: Role,
    selects: Vec<Select>,
    selected: Option<usize>,
    saved: Option<Project>,
    preview: Option<image::Handle>,
    busy: bool,
    status: String,
}

#[derive(Debug, Clone)]
enum Message {
    Source(String),
    Dropped(PathBuf),
    Position(String),
    Start(String),
    End(String),
    Output(String),
    Open,
    Reset,
    ProjectPath(String),
    CaptionsPath(String),
    Label(String),
    Role(Role),
    AddSelect,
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
    Reopened(Result<(Project, Result<media::Source, String>), String>),
    Preview,
    Export,
    Opened(PathBuf, Result<media::Source, String>),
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
            Message::Reset => *self = Self::default(),
            Message::ProjectPath(value) => self.project_path = value,
            Message::CaptionsPath(value) => self.captions_path = value,
            Message::Label(value) => self.label = value,
            Message::Role(value) => self.role = value,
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
                    if self.selects.len() >= 100 {
                        self.status = "A project can hold up to 100 selects.".into();
                        return Task::none();
                    }
                    self.selects.push(select);
                }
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
                return self.update(Message::Preview);
            }
            Message::RemoveSelect(index) => {
                self.selects.remove(index);
                self.selected = None;
            }
            Message::MoveUp(index) => {
                self.selects.swap(index, index - 1);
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
                        self.saved = Some(project);
                        self.status =
                            "Project snapshot saved. Use a new filename to save another revision."
                                .into();
                    }
                    Err(error) => self.status = error,
                }
            }
            Message::ReopenProject | Message::Relink => {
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
                        let info = project
                            .verify_source()
                            .and_then(|()| media::probe(&project.source));
                        Ok((project, info))
                    },
                    Message::Reopened,
                );
            }
            Message::Reopened(result) => {
                self.busy = false;
                match result {
                    Ok((project, info)) => {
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
                                return self.update(Message::Preview);
                            }
                            Err(_) => {
                                self.loaded = None;
                                self.status = "Footage is unavailable or has changed. Enter the original file’s new path and select Relink.".into();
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
                            package::export(&project, &destination, captions.as_deref())
                        }
                    },
                    Message::Exported,
                );
            }
            Message::Position(value) => self.position = value,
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
                let input = source.clone();
                return background(
                    move || media::probe(&input),
                    move |result| Message::Opened(source, result),
                );
            }
            Message::Opened(source, result) => {
                self.busy = false;
                match result {
                    Ok(info) => {
                        let duration = info.duration_ms;
                        self.start = "0".into();
                        self.position = "0".into();
                        self.end = (duration.min(30_000) as f64 / 1000.0).to_string();
                        self.loaded = Some((source, duration));
                        self.status = format!(
                            "{} × {} · {:.2} seconds",
                            info.width,
                            info.height,
                            duration as f64 / 1000.0
                        );
                        return self.update(Message::Preview);
                    }
                    Err(error) => self.status = error,
                }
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
                let Some((source, duration)) = self.loaded.clone() else {
                    return Task::none();
                };
                let (Some(start), Some(end)) = (seconds(&self.start), seconds(&self.end)) else {
                    self.status = "Enter a start and end time in seconds.".into();
                    return Task::none();
                };
                if start >= end || end > duration || self.output.trim().is_empty() {
                    self.status = "Choose a valid range and a new MP4 output path.".into();
                    return Task::none();
                }
                let output = PathBuf::from(self.output.trim());
                self.busy = true;
                self.status = "Exporting vertical MP4…".into();
                return background(
                    move || media::export(&source, &output, start, end),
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
        let label = self.label.trim();
        if label.is_empty()
            || label.chars().count() > 80
            || end_ms > *duration
            || start_ms >= end_ms
            || end_ms - start_ms > 180_000
        {
            return None;
        }
        Some(Select {
            label: label.into(),
            start_ms,
            end_ms,
            role: self.role,
        })
    }

    fn view(&self) -> Element<'_, Message> {
        let idle = !self.busy;
        let ready = idle && self.loaded.is_some();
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
        if let Some((_, duration)) = &self.loaded {
            content = content
                .push(text(format!("Source duration  {} s", time_text(*duration))))
                .push(
                    row![
                        text_input("Preview time (seconds)", &self.position)
                            .on_input_maybe(ready.then_some(Message::Position)),
                        button("Preview frame").on_press_maybe(ready.then_some(Message::Preview))
                    ]
                    .spacing(8),
                );
            if let Some(frame) = &self.preview {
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
                .push(text("Export").size(22))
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
                        button("Export current vertical clip")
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
        project.selects = selects;
        Ok(project)
    } else {
        Project::new(source, selects)
    }
}

fn seconds(value: &str) -> Option<u64> {
    value
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite() && *value >= 0.0 && *value * 1000.0 < u64::MAX as f64)
        .map(|value| (value * 1000.0).round() as u64)
}

fn main() -> std::process::ExitCode {
    let arguments: Vec<_> = std::env::args_os().skip(1).collect();
    let result = if arguments.is_empty() {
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

    let usage = "Usage: clipcaptionai-native --export|--trim-srt INPUT OUTPUT START END\n       clipcaptionai-native --export-selects PROJECT NEW_FOLDER [SOURCE_SRT]\n       clipcaptionai-native --export-timeline PROJECT OUTPUT.otio";
    match arguments {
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
            .and_then(seconds)
            .ok_or_else(|| "Enter a valid time in seconds.".to_string())
    };
    let start = read_time(start)?;
    let end = read_time(end)?;
    match command.to_str() {
        Some("--export") => media::export(input, output, start, end),
        Some("--trim-srt") => {
            captions::trim_file(input, output, start as f64 / 1000.0, end as f64 / 1000.0)
        }
        _ => Err(usage.into()),
    }
}

fn export_timeline(project: &Project, destination: &std::path::Path) -> Result<(), String> {
    let ranges = project
        .selects
        .iter()
        .map(|select| (select.start_ms, select.end_ms))
        .collect::<Vec<_>>();
    handoff::export(&project.source, destination, &ranges)
}
