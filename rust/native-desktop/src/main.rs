mod captions;
mod media;

use iced::widget::{button, column, image, row, text, text_input};
use iced::{Element, Length, Task};
use std::path::PathBuf;

#[derive(Default)]
struct App {
    source: String,
    loaded: Option<(PathBuf, u64)>,
    position: String,
    start: String,
    end: String,
    output: String,
    preview: Option<image::Handle>,
    busy: bool,
    status: String,
}

#[derive(Debug, Clone)]
enum Message {
    Source(String),
    Position(String),
    Start(String),
    End(String),
    Output(String),
    Open,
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
                self.loaded = None;
                self.preview = None;
                self.status.clear();
            }
            Message::Position(value) => self.position = value,
            Message::Start(value) => self.start = value,
            Message::End(value) => self.end = value,
            Message::Output(value) => self.output = value,
            Message::Open => {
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

    fn view(&self) -> Element<'_, Message> {
        let open = button("Open").on_press_maybe(
            (!self.busy && !self.source.trim().is_empty()).then_some(Message::Open),
        );
        let ready = !self.busy && self.loaded.is_some();
        let mut content = column![
            text("ClipCaptionAI").size(34),
            text("Load a local recording"),
            row![
                text_input("Source file path", &self.source)
                    .on_input_maybe((!self.busy).then_some(Message::Source)),
                open
            ]
            .spacing(12),
            text(&self.status)
        ]
        .spacing(14)
        .padding(24);
        if self.loaded.is_some() {
            content = content.push(
                row![
                    text_input("Preview seconds", &self.position)
                        .on_input_maybe(ready.then_some(Message::Position)),
                    button("Preview frame").on_press_maybe(ready.then_some(Message::Preview))
                ]
                .spacing(12),
            );
            if let Some(frame) = &self.preview {
                content = content.push(image(frame.clone()).height(Length::Fixed(220.0)));
            }
            content = content
                .push(
                    row![
                        column![
                            text("Start (seconds)"),
                            text_input("0", &self.start)
                                .on_input_maybe(ready.then_some(Message::Start))
                        ],
                        column![
                            text("End (seconds)"),
                            text_input("30", &self.end)
                                .on_input_maybe(ready.then_some(Message::End))
                        ]
                    ]
                    .spacing(12),
                )
                .push(
                    text_input("New MP4 output path", &self.output)
                        .on_input_maybe(ready.then_some(Message::Output)),
                )
                .push(
                    button("Export vertical MP4").on_press_maybe(ready.then_some(Message::Export)),
                );
        }
        iced::widget::scrollable(content).into()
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

    let usage = "Usage: clipcaptionai-native [--export|--trim-srt INPUT OUTPUT START END]";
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
