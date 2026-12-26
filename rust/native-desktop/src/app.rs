use clipcaptionai_native::project::{Project, Role, Select, MAX_SELECTS};
use clipcaptionai_native::{
    analysis::{self, Analysis, Hardware, Model, Suggestion, Word},
    export_timeline, media, package, parse_seconds as seconds,
};
use iced::widget::{button, checkbox, column, image, pick_list, row, slider, text, text_input};
use iced::{Element, Length, Task};
use std::path::PathBuf;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};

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
    dirty: bool,
    discard: Option<Discard>,
    status: String,
    hardware: Option<Hardware>,
    media_health: Option<Result<String, String>>,
    model: Model,
    decoder_path: String,
    model_path: String,
    cache_path: String,
    expected_decoder_sha256: Option<String>,
    pending_close: Option<iced::window::Id>,
    setup_stop: Option<Arc<AtomicBool>>,
    playback_stop: Option<Arc<AtomicBool>>,
    trim_window: Option<(u64, u64)>,
    gpu: bool,
    words: Vec<Word>,
    suggestions: Vec<Suggestion>,
    suggestion_order: Vec<usize>,
    suggestion_page: usize,
    chronological: bool,
    seam_flags: Vec<analysis::SeamFlag>,
    review_seams: bool,
    analysis_stop: Option<Arc<AtomicBool>>,
    analysis_progress: Option<(usize, usize)>,
    auto_analyze: bool,
    pending_open: Option<PathBuf>,
    hardware_checked: bool,
    opening: Option<OpenKind>,
    word_selected: Option<usize>,
    word_draft: String,
    word_start: String,
    word_end: String,
    word_page: usize,
}

#[derive(Clone, Copy)]
enum Discard {
    Reset,
    Reopen,
    Close(iced::window::Id),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OpenKind {
    Import,
    Reopen,
    Relink,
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
    DiscardChanges,
    KeepChanges,
    ReopenConfirmed,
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
    Reopened(
        OpenKind,
        Result<(Project, Result<media::Source, String>), String>,
    ),
    Preview,
    PlayRange(bool),
    CancelPlayback,
    PlaybackDone(Result<(), String>),
    Export,
    Previewed(Result<Vec<u8>, String>),
    Exported(Result<(), String>),
    HardwareDetected(Result<Hardware, String>),
    MediaTools(Result<String, String>),
    RecheckMedia,
    DecoderPath(String),
    ModelPath(String),
    CachePath(String),
    RememberSetup,
    ProvisionModel,
    ProvisionRuntime,
    ProvisionRecommended,
    RecommendedProvisioned(Result<analysis::Setup, String>),
    RuntimeProvisioned(Result<PathBuf, String>),
    ModelProvisioned(Result<PathBuf, String>),
    TrimStart(f64),
    TrimEnd(f64),
    ZoomTrim,
    Timeline(crate::timeline::Action),
    SetupRemembered(Result<String, String>),
    CloseRequested(iced::window::Id),
    Model(Model),
    UseGpu(bool),
    Analyze,
    CancelAnalysis,
    AnalysisProgress(usize, usize),
    Analyzed(Result<Analysis, String>),
    OpenSuggestion(usize),
    SuggestionPage(usize),
    Chronological(bool),
    ReviewSeams(bool),
    EditWord(usize),
    PreviewWord(usize),
    WordDraft(String),
    WordStart(String),
    WordEnd(String),
    CommitWord,
    WordPage(usize),
    MoveDown(usize),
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
    fn reset_project(&mut self) {
        let hardware = self.hardware.clone();
        let hardware_checked = self.hardware_checked;
        let media_health = self.media_health.clone();
        let model = self.model;
        let decoder_path = self.decoder_path.clone();
        let model_path = self.model_path.clone();
        let gpu = self.gpu;
        let cache_path = self.cache_path.clone();
        let expected_decoder_sha256 = self.expected_decoder_sha256.clone();
        *self = Self {
            hardware,
            hardware_checked,
            media_health,
            model,
            decoder_path,
            model_path,
            gpu,
            cache_path,
            expected_decoder_sha256,
            ..Self::default()
        };
    }
    fn initial() -> Self {
        let mut app = Self {
            cache_path: analysis::default_cache().to_string_lossy().into_owned(),
            ..Self::default()
        };
        if let Some(setup) = analysis::load_setup() {
            app.decoder_path = setup.decoder.to_string_lossy().into_owned();
            app.model_path = setup.model.to_string_lossy().into_owned();
            app.model = setup.kind;
            app.gpu = setup.gpu;
            app.cache_path = setup.cache.to_string_lossy().into_owned();
            app.expected_decoder_sha256 = setup.expected_decoder_sha256;
        } else if let Some(path) = analysis::discover_decoder() {
            app.decoder_path = path.to_string_lossy().into_owned();
        }
        app
    }
    fn setup(&self) -> analysis::Setup {
        analysis::Setup {
            decoder: PathBuf::from(self.decoder_path.trim()),
            model: PathBuf::from(self.model_path.trim()),
            kind: self.model,
            gpu: self.gpu,
            cache: PathBuf::from(self.cache_path.trim()),
            expected_decoder_sha256: self.expected_decoder_sha256.clone(),
        }
    }
    fn refresh_suggestions(&mut self) {
        self.suggestion_order = analysis::suggestion_order(&self.suggestions, self.chronological);
        self.suggestion_page = 0;
    }
    fn mark_trim_window(&mut self) {
        if let Some((_, duration)) = &self.loaded {
            let start = seconds(&self.start).unwrap_or(0).min(*duration);
            let end = seconds(&self.end).unwrap_or(start + 30_000).min(*duration);
            self.trim_window = Some((start.saturating_sub(15_000), (end + 15_000).min(*duration)));
        }
    }
    fn setup_ready(&self) -> bool {
        let decoder = std::path::Path::new(self.decoder_path.trim());
        let model = std::path::Path::new(self.model_path.trim());
        analysis::is_local_path(decoder)
            && analysis::is_local_path(model)
            && decoder.is_file()
            && model.is_file()
    }
    fn auto_ready(&self) -> bool {
        self.auto_analyze
            && !self.busy
            && self.pending_close.is_none()
            && self.discard.is_none()
            && self.hardware_checked
            && matches!(self.media_health, Some(Ok(_)))
            && self.preview.is_some()
            && self.setup_ready()
            && self.words.is_empty()
            && self.selects.is_empty()
            && !self.dirty
            && matches!((&self.loaded,&self.saved),(Some((path,_)),Some(project)) if path==&project.source && path==std::path::Path::new(self.source.trim()))
    }
    fn maybe_auto_analyze(&mut self) -> Task<Message> {
        if !self.busy
            && self.auto_analyze
            && matches!(self.media_health, Some(Ok(_)))
            && self
                .pending_open
                .as_ref()
                .is_some_and(|p| p == std::path::Path::new(self.source.trim()))
        {
            return self.update(Message::Open);
        }
        if self.auto_ready() {
            self.auto_analyze = false;
            return self.update(Message::Analyze);
        }
        if self.auto_analyze && !self.busy && self.loaded.is_some() && self.words.is_empty() {
            self.status = if self.hardware_checked && matches!(self.media_health, Some(Ok(_))) {
                "Footage queued. Verify/install the recommended local speech setup; analysis will start automatically. No downloads unless you choose setup.".into()
            } else {
                "Footage queued. Waiting for local hardware and media-tool checks.".into()
            };
        }
        Task::none()
    }
    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::MediaTools(result) => {
                self.media_health = Some(result);
                return self.maybe_auto_analyze();
            }
            Message::RecheckMedia => return background(crate::doctor::check, Message::MediaTools),
            Message::HardwareDetected(result) => {
                self.hardware_checked = true;
                if let Ok(h) = result {
                    if self.model_path.is_empty() {
                        self.model = h.recommended();
                        self.gpu = self.model == Model::Turbo;
                        if let Some(path) = analysis::discover_model(self.model) {
                            self.model_path = path.to_string_lossy().into_owned();
                        }
                    }
                    self.hardware = Some(h);
                }
                return self.maybe_auto_analyze();
            }
            Message::DecoderPath(path) => {
                self.decoder_path = path;
                self.expected_decoder_sha256 = None;
            }
            Message::ModelPath(path) => self.model_path = path,
            Message::CachePath(path) => self.cache_path = path,
            Message::ProvisionRecommended if !self.busy => {
                let setup = self.setup();
                let stop = Arc::new(AtomicBool::new(false));
                self.setup_stop = Some(stop.clone());
                self.busy = true;
                self.status="Setting up the verified local speech engine and model; only missing official assets download.".into();
                return background(
                    move || analysis::provision_setup(setup, &stop),
                    Message::RecommendedProvisioned,
                );
            }
            Message::ProvisionRecommended => {}
            Message::RecommendedProvisioned(result) => {
                self.busy = false;
                self.setup_stop = None;
                let success = result.is_ok();
                match result {
                    Ok(setup) => {
                        self.decoder_path = setup.decoder.to_string_lossy().into_owned();
                        self.model_path = setup.model.to_string_lossy().into_owned();
                        self.cache_path = setup.cache.to_string_lossy().into_owned();
                        self.expected_decoder_sha256 = setup.expected_decoder_sha256;
                        self.status =
                            "Local speech setup verified and saved. Ready for footage.".into();
                    }
                    Err(e) => {
                        self.status = e;
                    }
                }
                if let Some(id) = self.pending_close.take() {
                    if self.dirty {
                        self.discard = Some(Discard::Close(id));
                    } else {
                        return iced::window::close(id);
                    }
                } else if success {
                    return self.maybe_auto_analyze();
                }
            }
            Message::ProvisionRuntime if !self.busy => {
                let gpu = self.gpu;
                let root = analysis::runtime_root();
                let stop = Arc::new(AtomicBool::new(false));
                self.setup_stop = Some(stop.clone());
                self.busy = true;
                self.status="Downloading the pinned official local runtime, then verifying and extracting privately.".into();
                return background(
                    move || analysis::provision_runtime(gpu, &root, &stop),
                    Message::RuntimeProvisioned,
                );
            }
            Message::ProvisionRuntime => {}
            Message::RuntimeProvisioned(result) => {
                self.busy = false;
                self.setup_stop = None;
                let success = result.is_ok();
                match result {
                    Ok(path) => {
                        self.decoder_path = path.to_string_lossy().into_owned();
                        self.expected_decoder_sha256 = None;
                        self.status="Verified local Whisper runtime extracted. Select or download the official model.".into()
                    }
                    Err(e) => self.status = e,
                }
                if let Some(id) = self.pending_close.take() {
                    if self.dirty {
                        self.discard = Some(Discard::Close(id));
                    } else {
                        return iced::window::close(id);
                    }
                } else if success {
                    return self.maybe_auto_analyze();
                }
            }
            Message::ProvisionModel if !self.busy => {
                let model = self.model;
                let candidate = PathBuf::from(self.model_path.trim());
                let destination = if analysis::is_local_path(&candidate)
                    && candidate.file_name().and_then(|v| v.to_str()) == Some(model.filename())
                {
                    candidate
                } else {
                    analysis::runtime_root()
                        .join("models")
                        .join(model.filename())
                };
                let stop = Arc::new(AtomicBool::new(false));
                self.setup_stop = Some(stop.clone());
                self.busy = true;
                self.status = format!(
                    "Downloading official MIT {} ({}); verifying SHA-256 before installing.",
                    model.filename(),
                    model.size()
                );
                return background(
                    move || analysis::provision_model(model, &destination, &stop),
                    Message::ModelProvisioned,
                );
            }
            Message::ProvisionModel => {}
            Message::ModelProvisioned(result) => {
                self.busy = false;
                self.setup_stop = None;
                let success = result.is_ok();
                match result {
                    Ok(path) => {
                        self.model_path = path.to_string_lossy().into_owned();
                        self.status="Verified local model installed. Select the local Whisper engine, then remember setup.".into()
                    }
                    Err(e) => self.status = e,
                }
                if let Some(id) = self.pending_close.take() {
                    if self.dirty {
                        self.discard = Some(Discard::Close(id));
                    } else {
                        return iced::window::close(id);
                    }
                } else if success {
                    return self.maybe_auto_analyze();
                }
            }
            Message::Timeline(action) if !self.busy => match action {
                crate::timeline::Action::In(ms) => {
                    return self.update(Message::TrimStart(ms as f64 / 1000.0))
                }
                crate::timeline::Action::Out(ms) => {
                    return self.update(Message::TrimEnd(ms as f64 / 1000.0))
                }
                crate::timeline::Action::Open(index) => {
                    return self.update(Message::OpenSuggestion(index))
                }
                crate::timeline::Action::Seek(ms) => self.position = time_text(ms),
                crate::timeline::Action::Preview(ms) => {
                    if let Some((_, duration)) = &self.loaded {
                        self.position = time_text(ms.min(duration.saturating_sub(1)));
                        return self.update(Message::Preview);
                    }
                }
            },
            Message::Timeline(_) => {}
            Message::TrimStart(value) if !self.busy => {
                if let Some(end) = seconds(&self.end) {
                    let start = (value * 1000.0).round().max(0.0) as u64;
                    if start < end && end - start <= clipcaptionai_native::project::MAX_CLIP_MS {
                        self.start = time_text(start);
                        self.position = self.start.clone();
                    }
                }
            }
            Message::TrimEnd(value) if !self.busy => {
                if let (Some(start), Some((_, duration))) =
                    (seconds(&self.start), self.loaded.as_ref())
                {
                    let end = (value * 1000.0).round().max(0.0) as u64;
                    if end > start
                        && end <= *duration
                        && end - start <= clipcaptionai_native::project::MAX_CLIP_MS
                    {
                        self.end = time_text(end);
                    }
                }
            }
            Message::ZoomTrim if !self.busy => self.mark_trim_window(),
            Message::TrimStart(_) | Message::TrimEnd(_) | Message::ZoomTrim => {}
            Message::RememberSetup if !self.busy && self.setup_ready() => {
                let setup = self.setup();
                let stop = Arc::new(AtomicBool::new(false));
                self.setup_stop = Some(stop.clone());
                self.busy = true;
                self.status = "Checking exact model and local engine before saving setup.".into();
                return background(
                    move || analysis::remember_setup(&setup, &stop),
                    Message::SetupRemembered,
                );
            }
            Message::RememberSetup => {}
            Message::SetupRemembered(result) => {
                self.busy = false;
                self.setup_stop = None;
                let success = result.is_ok();
                match result {
                    Ok(h) => {
                        self.expected_decoder_sha256 = Some(h);
                        self.status="Local setup saved. Dropping footage now starts local analysis after preview.".into()
                    }
                    Err(e) => self.status = e,
                }
                if let Some(id) = self.pending_close.take() {
                    if self.dirty {
                        self.discard = Some(Discard::Close(id));
                    } else {
                        return iced::window::close(id);
                    }
                } else if success {
                    return self.maybe_auto_analyze();
                }
            }
            Message::CloseRequested(id) => {
                if let Some(stop) = self
                    .analysis_stop
                    .as_ref()
                    .or(self.setup_stop.as_ref())
                    .or(self.playback_stop.as_ref())
                {
                    stop.store(true, Ordering::Relaxed);
                    self.pending_close = Some(id);
                    self.status = "Stopping local work before closing.".into();
                } else if self.busy {
                    self.status = "Wait for the current local operation before closing.".into();
                } else if self.dirty {
                    self.discard = Some(Discard::Close(id));
                } else {
                    return iced::window::close(id);
                }
            }
            Message::Model(model) if !self.busy => {
                if self.model != model {
                    self.model_path = analysis::discover_model(model)
                        .map(|p| p.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    self.model = model;
                }
                self.gpu = model == Model::Turbo;
            }
            Message::UseGpu(value) if !self.busy => self.gpu = value,
            Message::Model(_) | Message::UseGpu(_) => {}
            Message::Analyze if !self.busy => {
                self.auto_analyze = false;
                self.pending_open = None;
                if self
                    .loaded
                    .as_ref()
                    .is_none_or(|(p, _)| p != std::path::Path::new(self.source.trim()))
                {
                    self.status = "Open the original footage before analysis.".into();
                    return Task::none();
                }
                if !self.setup_ready() {
                    self.status="Install or select a local whisper.cpp executable and the recommended model file. Nothing is downloaded automatically.".into();
                    return Task::none();
                }
                let Some(project) = self.saved.clone() else {
                    return Task::none();
                };
                if !self.words.is_empty() {
                    self.status="This project already contains editable captions. Open a new project to reanalyze without losing edits.".into();
                    return Task::none();
                }
                let setup = self.setup();
                let stop = Arc::new(AtomicBool::new(false));
                self.analysis_stop = Some(stop.clone());
                self.analysis_progress = Some((0, 0));
                self.busy = true;
                self.status =
                    "Verifying source and local model, then transcribing bounded chunks...".into();
                let (send, receive) = iced::futures::channel::mpsc::unbounded();
                std::thread::spawn(move || {
                    let result = analysis::analyze(&project, &setup, &stop, |done, total| {
                        let _ = send.unbounded_send(Message::AnalysisProgress(done, total));
                    });
                    let _ = send.unbounded_send(Message::Analyzed(result));
                });
                return Task::run(receive, |message| message);
            }
            Message::Analyze => {}
            Message::CancelAnalysis => {
                self.auto_analyze = false;
                self.pending_open = None;
                if let Some(stop) = self.analysis_stop.as_ref().or(self.setup_stop.as_ref()) {
                    stop.store(true, Ordering::Relaxed);
                    self.status = "Cancelling local speech work; completed chunks are kept.".into();
                } else {
                    self.status =
                        "Queued analysis cancelled. Use Analyze to resume manually.".into();
                }
            }
            Message::AnalysisProgress(done, total) => {
                self.analysis_progress = Some((done, total));
                self.status=format!("Local transcription: {done}/{total} chunks. Cancel safely or resume after interruption.");
            }
            Message::Analyzed(result) => {
                if self.analysis_stop.is_none() {
                    return Task::none();
                }
                self.busy = false;
                let cancelled = self
                    .analysis_stop
                    .take()
                    .is_some_and(|s| s.load(Ordering::Relaxed));
                let result = if cancelled {
                    Err("Analysis cancelled. Completed chunks can be resumed.".into())
                } else {
                    result
                };
                self.analysis_progress = None;
                match result {
                    Ok(analysis) => {
                        self.words = analysis.words;
                        self.suggestions = analysis.suggestions;
                        self.refresh_suggestions();
                        self.seam_flags = analysis::seam_flags(&self.words);
                        self.dirty = true;
                        self.status=format!("{} editable timed words, {} review suggestions; {} of {} chunks resumed from cache.",self.words.len(),self.suggestions.len(),analysis.resumed,analysis.chunks);
                    }
                    Err(error) => self.status = error,
                }
                if let Some(id) = self.pending_close.take() {
                    if self.dirty {
                        self.discard = Some(Discard::Close(id));
                    } else {
                        return iced::window::close(id);
                    }
                }
            }
            Message::SuggestionPage(page) => self.suggestion_page = page,
            Message::Chronological(value) => {
                self.chronological = value;
                self.refresh_suggestions();
            }
            Message::ReviewSeams(value) => {
                self.review_seams = value;
                self.word_page = 0;
            }
            Message::OpenSuggestion(index) => {
                let Some(s) = self.suggestions.get(index).cloned() else {
                    return Task::none();
                };
                let label = format!("Suggested moment {}", index + 1);
                if let Some(existing) = self
                    .selects
                    .iter()
                    .position(|x| x.label == label && x.role == Role::Clip)
                {
                    return self.update(Message::EditSelect(existing));
                }
                if self.selects.len() >= MAX_SELECTS {
                    self.status = "Timeline select limit reached.".into();
                    return Task::none();
                }
                if let Ok(select) = Select::new(label.clone(), Role::Clip, s.start_ms, s.end_ms) {
                    self.selects.push(select);
                    self.dirty = true;
                    return self.update(Message::EditSelect(self.selects.len() - 1));
                }
            }
            Message::PreviewWord(index) if !self.busy => {
                if let Some(w) = self.words.get(index) {
                    self.position = time_text(w.start_ms);
                    return self.update(Message::Preview);
                }
            }
            Message::PreviewWord(_) => {}
            Message::EditWord(index) => {
                if let Some(w) = self.words.get(index) {
                    self.word_selected = Some(index);
                    self.word_draft = w.text.clone();
                    self.word_start = time_text(w.start_ms);
                    self.word_end = time_text(w.end_ms);
                }
            }
            Message::WordDraft(value) => self.word_draft = value,
            Message::WordStart(value) => self.word_start = value,
            Message::WordEnd(value) => self.word_end = value,
            Message::CommitWord => {
                if let Some(i) = self.word_selected {
                    if let Some(w) = self.words.get(i) {
                        let (Some(start_ms), Some(end_ms)) =
                            (seconds(&self.word_start), seconds(&self.word_end))
                        else {
                            self.status = "Enter valid word times in seconds.".into();
                            return Task::none();
                        };
                        let mut edited = w.clone();
                        edited.text = self.word_draft.trim().to_owned();
                        edited.start_ms = start_ms;
                        edited.end_ms = end_ms;
                        edited.confidence = None;
                        let previous = i
                            .checked_sub(1)
                            .and_then(|p| self.words.get(p))
                            .map(|w| w.start_ms)
                            .unwrap_or(0);
                        let next = self
                            .words
                            .get(i + 1)
                            .map(|w| w.start_ms)
                            .unwrap_or(u64::MAX);
                        if start_ms < previous
                            || start_ms > next
                            || self
                                .loaded
                                .as_ref()
                                .is_none_or(|(_, duration)| end_ms > *duration)
                        {
                            self.status="Word timing must preserve the source clock and neighboring word order.".into();
                            return Task::none();
                        }
                        match edited.validate() {
                            Ok(()) => {
                                self.words[i] = edited;
                                self.seam_flags = analysis::seam_flags(&self.words);
                                self.dirty = true;
                                self.word_selected = None;
                                self.word_draft.clear();
                                self.status="Caption corrected; save a project snapshot to preserve the edit.".into()
                            }
                            Err(e) => self.status = e,
                        }
                    }
                }
            }
            Message::WordPage(page) => self.word_page = page,
            Message::MoveDown(index) => {
                if index + 1 < self.selects.len() {
                    self.selects.swap(index, index + 1);
                    self.dirty = true;
                    self.selected = None;
                }
            }
            Message::Source(value) if !self.busy => {
                if self.source != value {
                    self.auto_analyze = false;
                    self.pending_open = None;
                }
                self.source = value;
                self.status.clear();
            }
            Message::Source(_) => {}
            Message::Dropped(path) if !self.busy => {
                if self.saved.is_some() {
                    if self.loaded.as_ref().is_some_and(|(current, _)| {
                        path.canonicalize().ok().as_ref() == Some(current)
                    }) {
                        return Task::none();
                    }
                    self.status="Current project preserved. Choose New project before importing different footage, or use Relink for the original source.".into();
                } else {
                    self.source = path.to_string_lossy().into_owned();
                    return self.update(Message::Open);
                }
            }
            Message::Dropped(_) => {}
            Message::Reset if self.busy => {}
            Message::Reset if self.dirty => self.discard = Some(Discard::Reset),
            Message::Reset => self.reset_project(),
            Message::KeepChanges => self.discard = None,
            Message::DiscardChanges => match self.discard.take() {
                Some(Discard::Reset) => self.reset_project(),
                Some(Discard::Reopen) => return self.update(Message::ReopenConfirmed),
                Some(Discard::Close(id)) => return iced::window::close(id),
                None => {}
            },
            Message::ProjectPath(value) => self.project_path = value,
            Message::CaptionsPath(value) => self.captions_path = value,
            Message::Label(value) => self.label = value,
            Message::Role(value) => self.role = value,
            Message::AddSelect | Message::UpdateSelect if self.busy => {}
            Message::AddSelect | Message::UpdateSelect => {
                self.auto_analyze = false;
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
                self.word_page = 0;
                self.mark_trim_window();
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
            Message::SaveProject if self.busy => {}
            Message::SaveProject => {
                self.auto_analyze = false;
                let Some((source, _)) = self.loaded.clone() else {
                    return Task::none();
                };
                let path = PathBuf::from(self.project_path.trim());
                let selects = self.selects.clone();
                let words = self.words.clone();
                let saved = self.saved.clone();
                self.busy = true;
                self.status = "Saving project snapshot…".into();
                return background(
                    move || {
                        let project = checked_project(saved, &source, selects, words)?;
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
            Message::ReopenProject | Message::ReopenConfirmed | Message::Relink if self.busy => {}
            Message::ReopenProject if self.dirty => self.discard = Some(Discard::Reopen),
            Message::ReopenProject | Message::ReopenConfirmed | Message::Relink => {
                let path = PathBuf::from(self.project_path.trim());
                let replacement = PathBuf::from(self.source.trim());
                let saved = self.saved.clone();
                let selects = self.selects.clone();
                let words = self.words.clone();
                self.auto_analyze = false;
                self.pending_open = None;
                let relink = matches!(message, Message::Relink);
                let kind = if relink {
                    OpenKind::Relink
                } else {
                    OpenKind::Reopen
                };
                self.opening = Some(kind);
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
                            checked_project(saved, &replacement, selects, words)?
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
                    move |result| Message::Reopened(kind, result),
                );
            }
            Message::Reopened(kind, result) => {
                if self.opening != Some(kind) {
                    return Task::none();
                }
                self.opening = None;
                let relinked = kind == OpenKind::Relink;
                self.busy = false;
                match result {
                    Ok((project, info)) => {
                        self.dirty = relinked;
                        self.selects = project.selects.clone();
                        self.words = project.words.clone();
                        self.suggestions.clear();
                        self.refresh_suggestions();
                        self.seam_flags = analysis::seam_flags(&self.words);
                        self.word_selected = None;
                        self.word_page = 0;
                        self.source = project.source.to_string_lossy().into_owned();
                        self.selected = None;
                        self.preview = None;
                        self.saved = Some(project);
                        match info {
                            Ok(info) => {
                                self.loaded = Some((PathBuf::from(&self.source), info.duration_ms));
                                if !self.words.is_empty() {
                                    self.suggestions =
                                        analysis::suggest(&self.words, info.duration_ms);
                                    self.refresh_suggestions();
                                }
                                // ONLY an explicit new import may consume queued intent.
                                self.auto_analyze &= kind == OpenKind::Import
                                    && self.words.is_empty()
                                    && self.selects.is_empty();
                                if let Some(first) = self.selects.first() {
                                    self.start = time_text(first.start_ms);
                                    self.end = time_text(first.end_ms);
                                    self.position = self.start.clone();
                                } else {
                                    self.start = "0".into();
                                    self.end = time_text(info.duration_ms.min(30_000));
                                    self.position = "0".into();
                                }
                                self.mark_trim_window();
                                return self.update(Message::Preview);
                            }
                            Err(error) => {
                                self.auto_analyze = false;
                                self.loaded = None;
                                self.status = format!("{error} Enter the original file path and select Relink if it moved.");
                            }
                        }
                    }
                    Err(error) => {
                        self.auto_analyze = false;
                        self.status = error;
                    }
                }
            }
            Message::ExportPackage | Message::ExportTimeline => {
                let Some((source, _)) = self.loaded.clone() else {
                    return Task::none();
                };
                let destination = PathBuf::from(self.output.trim());
                let selects = self.selects.clone();
                let words = self.words.clone();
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
                        let project = checked_project(saved, &source, selects, words)?;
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
            Message::Open if !self.busy => {
                if !self.selects.is_empty() || self.saved.is_some() {
                    self.status="Use Relink for this project, or start a new project to pick different footage.".into();
                    return Task::none();
                }
                let source = PathBuf::from(self.source.trim());
                if !analysis::is_local_path(&source) || !source.is_file() {
                    self.status = "Choose a local video file.".into();
                    self.pending_open = None;
                    self.auto_analyze = false;
                    return Task::none();
                }
                self.auto_analyze = true;
                if !matches!(self.media_health, Some(Ok(_))) {
                    self.pending_open = Some(source);
                    self.status="Footage queued. Install/recheck local FFmpeg and FFprobe; import will resume automatically.".into();
                    return Task::none();
                }
                self.pending_open = None;
                self.opening = Some(OpenKind::Import);
                self.busy = true;
                self.status = "Reading source.".into();
                self.loaded = None;
                self.preview = None;
                return background(
                    move || {
                        let project = Project::new(&source, Vec::new())?;
                        let info = media::probe(&project.source);
                        Ok((project, info))
                    },
                    |result| Message::Reopened(OpenKind::Import, result),
                );
            }
            Message::Open => {}
            Message::PlayRange(from_playhead) if !self.busy => {
                let Some(project) = self.saved.clone() else {
                    return Task::none();
                };
                let Some((_, duration)) = self.loaded.as_ref() else {
                    return Task::none();
                };
                let (Some(start), Some(end)) = (seconds(&self.start), seconds(&self.end)) else {
                    self.status = "Set a valid in/out range before playback.".into();
                    return Task::none();
                };
                let position = if from_playhead {
                    seconds(&self.position).unwrap_or(start)
                } else {
                    start
                };
                let range = match clipcaptionai_native::playback::PlaybackRange::new(
                    start, end, position, *duration,
                ) {
                    Ok(range) => range,
                    Err(e) => {
                        self.status = e;
                        return Task::none();
                    }
                };
                let stop = Arc::new(AtomicBool::new(false));
                self.playback_stop = Some(stop.clone());
                self.busy = true;
                self.status="Preparing a private selected-range A/V preview. Player: Space pauses, arrows seek, Escape closes.".into();
                return background(
                    move || clipcaptionai_native::playback::play(&project, range, &stop),
                    Message::PlaybackDone,
                );
            }
            Message::PlayRange(_) => {}
            Message::CancelPlayback => {
                if let Some(stop) = &self.playback_stop {
                    stop.store(true, Ordering::Relaxed);
                    self.status = "Stopping playback and cleaning temporary preview.".into();
                }
            }
            Message::PlaybackDone(result) => {
                self.busy = false;
                let cancelled = self
                    .playback_stop
                    .take()
                    .is_some_and(|s| s.load(Ordering::Relaxed));
                self.status = if cancelled {
                    "Playback stopped.".into()
                } else {
                    result
                        .err()
                        .unwrap_or_else(|| "Local player closed; temporary preview removed.".into())
                };
                if let Some(id) = self.pending_close.take() {
                    if self.dirty {
                        self.discard = Some(Discard::Close(id));
                    } else {
                        return iced::window::close(id);
                    }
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
                        return self.maybe_auto_analyze();
                    }
                    Err(error) => {
                        self.auto_analyze = false;
                        self.status = error;
                    }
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
                self.status = "Exporting vertical MP4…".into();
                return background(
                    move || {
                        let project = saved.ok_or("Open the original footage first.")?;
                        project.verify_source()?;
                        media::export(&project.source, &output, start, end)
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
        match &self.media_health {
            Some(Ok(report)) => content = content.push(text(report).size(13)),
            Some(Err(error)) => {
                content = content.push(text(format!("Media setup required: {error}")));
                content=content.push(text("Install official FFmpeg/FFprobe with libx264 and AAC from https://ffmpeg.org/download.html, or launch via the prepared app shortcut.").size(14));
                content = content.push(
                    button("Recheck media tools")
                        .on_press_maybe(idle.then_some(Message::RecheckMedia)),
                );
            }
            None => content = content.push(text("Checking local media tools...").size(13)),
        }
        content = content.push(text("Local speech analysis").size(22));
        if let Some(h) = &self.hardware {
            content=content.push(text(format!("{} logical CPUs  -  RAM {}  -  detected NVIDIA VRAM {}. Suggested: {}. GPU is not qualified until local decoding succeeds.",h.logical_cpus,h.ram_bytes.map(|v|format!("{} GiB",v/(1<<30))).unwrap_or_else(||"unknown".into()),h.gpu_vram_mib.map(|v|format!("{v} MiB")).unwrap_or_else(||"unknown".into()),h.recommended())));
        }
        content=content.push(text("Install whisper.cpp locally (MIT): https://github.com/ggml-org/whisper.cpp/releases. Select the executable and exact model file. No cloud AI. Downloads occur only when you choose the verified setup buttons."));
        if let Some(h) = &self.hardware {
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
                pick_list(Model::ALL, Some(self.model), Message::Model),
                checkbox("Try GPU backend", self.gpu)
                    .on_toggle_maybe(idle.then_some(Message::UseGpu))
            ]
            .spacing(8),
        );
        content = content.push(
            text(format!(
                "{}  -  {}  -  MIT. SHA-256: {}",
                self.model.filename(),
                self.model.size(),
                self.model.sha256()
            ))
            .size(14),
        );
        content = content.push(text(self.model.source()).size(12));
        content = content.push(
            text_input(
                "Absolute path to local whisper-cli executable",
                &self.decoder_path,
            )
            .on_input_maybe(idle.then_some(Message::DecoderPath)),
        );
        content = content.push(
            text_input(
                "Absolute path to the selected local GGML model",
                &self.model_path,
            )
            .on_input_maybe(idle.then_some(Message::ModelPath)),
        );
        content = content.push(
            text_input(
                "Local cache folder (choose a drive with free space)",
                &self.cache_path,
            )
            .on_input_maybe(idle.then_some(Message::CachePath)),
        );
        content =
            content
                .push(button("Verify and remember local setup").on_press_maybe(
                    (idle && self.setup_ready()).then_some(Message::RememberSetup),
                ));
        if cfg!(all(target_os = "windows", target_arch = "x86_64"))
            && !std::path::Path::new(self.decoder_path.trim()).is_file()
        {
            let release = analysis::runtime_release(self.gpu);
            content = content.push(
                text(format!(
                    "Official Windows x64 b5907 {} runtime, {:.1} MB, MIT. SHA-256: {}",
                    if self.gpu { "CUDA 12.4" } else { "CPU" },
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
                self.model.filename(),
                self.model.size()
            )))
            .on_press_maybe(idle.then_some(Message::ProvisionModel)),
        );
        let runtime = analysis::runtime_release(self.gpu);
        if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
            content=content.push(text(format!("Guided setup reuses local files; if missing, downloads official {} runtime (up to {:.1} MB) and {} model ({}), MIT, to {}. No source footage is uploaded.",if self.gpu{"CUDA"}else{"CPU"},runtime.bytes as f64/1_000_000.0,self.model.filename(),self.model.size(),analysis::runtime_root().display())).size(14));
            content = content.push(
                button("Approve and set up local speech (verified downloads only)")
                    .on_press_maybe(idle.then_some(Message::ProvisionRecommended)),
            );
        }
        content = content.push(
            row![
                button("Analyze / resume local transcription").on_press_maybe(
                    (ready && self.setup_ready() && self.words.is_empty())
                        .then_some(Message::Analyze)
                ),
                button("Cancel analysis / queued import").on_press_maybe(
                    (self.analysis_stop.is_some()
                        || self.setup_stop.is_some()
                        || self.auto_analyze
                        || self.pending_open.is_some())
                    .then_some(Message::CancelAnalysis)
                )
            ]
            .spacing(8),
        );
        if let Some((done, total)) = self.analysis_progress {
            if total > 0 {
                content = content.push(text(format!("{done}/{total} completed chunks")));
            }
        }
        if self.loaded.is_some() && !source_matches {
            content = content.push(text(
                "The path changed. Relink the recording or restore its original path to continue.",
            ));
        }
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
            content=content.push(row![
                button("Play selected range (A/V)").on_press_maybe(ready.then_some(Message::PlayRange(false))),
                button("Play from playhead").on_press_maybe(ready.then_some(Message::PlayRange(true))),
                button("Stop player").on_press_maybe(self.playback_stop.is_some().then_some(Message::CancelPlayback))
            ].spacing(6)).push(text("Local separate player: Space pause/resume; arrows or mouse seek inside selected excerpt; Escape close. Main ruler remains exact frame scrub.").size(13));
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
            if let Some(window) = self.trim_window {
                let start = seconds(&self.start).unwrap_or(window.0);
                let end = seconds(&self.end).unwrap_or(window.1);
                content=content.push(text("Source timeline: teal markers = suggested moments; gold handles = drag In/Out; white playhead = drag to seek.").size(14));
                content = content.push(
                    crate::timeline::SourceTimeline::new(
                        *duration,
                        window,
                        (start, end),
                        seconds(&self.position).unwrap_or(start),
                        &self.suggestions,
                        ready,
                        Message::Timeline,
                    )
                    .with_seams(&self.seam_flags),
                );
            }
            if let Some((a, b)) = self.trim_window {
                if b > a {
                    let lo = a as f64 / 1000.0;
                    let hi = b as f64 / 1000.0;
                    let start = (seconds(&self.start).unwrap_or(a) as f64 / 1000.0).clamp(lo, hi);
                    let end = (seconds(&self.end).unwrap_or(b) as f64 / 1000.0).clamp(lo, hi);
                    content = content.push(
                        column![
                            row![
                                text(format!("In handle {:.3}s", start)).width(Length::Fill),
                                button("Focus trim range")
                                    .on_press_maybe(ready.then_some(Message::ZoomTrim))
                            ],
                            slider(lo..=hi, start, Message::TrimStart).step(0.001),
                            text(format!("Out handle {:.3}s", end)),
                            slider(lo..=hi, end, Message::TrimEnd).step(0.001)
                        ]
                        .spacing(4),
                    );
                }
            }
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
        if !self.suggestions.is_empty() {
            content = content.push(
                text("Suggested moments - local speech/punctuation heuristic; review and trim")
                    .size(22),
            );
            let pages = self.suggestion_order.len().div_ceil(12).max(1);
            let page = self.suggestion_page.min(pages - 1);
            content = content.push(
                row![
                    checkbox("Chronological", self.chronological).on_toggle(Message::Chronological),
                    text(format!(
                        "{} candidates - page {}/{}",
                        self.suggestion_order.len(),
                        page + 1,
                        pages
                    ))
                    .width(Length::Fill),
                    button("Previous").on_press_maybe(
                        (page > 0).then_some(Message::SuggestionPage(page.saturating_sub(1)))
                    ),
                    button("Next").on_press_maybe(
                        (page + 1 < pages).then_some(Message::SuggestionPage(page + 1))
                    )
                ]
                .spacing(6),
            );
            for &i in self.suggestion_order.iter().skip(page * 12).take(12) {
                let s = &self.suggestions[i];
                let excerpt: String = s.text.chars().take(280).collect();
                content = content.push(
                    column![
                        row![
                            text(format!(
                                "{}-{} s  -  score {}",
                                time_text(s.start_ms),
                                time_text(s.end_ms),
                                s.score
                            ))
                            .width(Length::Fill),
                            button("Open in editor")
                                .on_press_maybe(ready.then_some(Message::OpenSuggestion(i)))
                        ]
                        .spacing(6),
                        text(excerpt).size(16),
                        text(&s.reason).size(12)
                    ]
                    .spacing(2),
                );
            }
        }
        if !self.selects.is_empty() {
            content = content.push(text("Editable timeline  -  A-roll / B-roll / clips").size(22));
            for role in [Role::Aroll, Role::Broll, Role::Clip] {
                let mut lane = row![text(role.to_string()).width(Length::Fixed(80.0))].spacing(4);
                for (index, select) in self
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
                        button("Down").on_press_maybe(
                            (idle && index + 1 < self.selects.len())
                                .then_some(Message::MoveDown(index))
                        ),
                        button("Remove")
                            .on_press_maybe(idle.then_some(Message::RemoveSelect(index)))
                    ]
                    .spacing(8),
                );
            }
        }
        if !self.words.is_empty() {
            content = content.push(text("Editable transcript  -  current source range").size(22));
            let start = seconds(&self.start).unwrap_or(0);
            let end = seconds(&self.end).unwrap_or(start + 30_000);
            content=content.push(checkbox(format!("Review possible chunk-seam duplicates ({}) - orange marks; no words removed",self.seam_flags.len()),self.review_seams).on_toggle(Message::ReviewSeams));
            let indices = if self.review_seams {
                self.seam_flags
                    .iter()
                    .flat_map(|f| [f.left, f.right])
                    .collect::<Vec<_>>()
            } else {
                self.words
                    .iter()
                    .enumerate()
                    .filter(|(_, w)| w.end_ms > start && w.start_ms < end)
                    .map(|(i, _)| i)
                    .collect::<Vec<_>>()
            };
            let pages = indices.len().div_ceil(60).max(1);
            let page = self.word_page.min(pages - 1);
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
            if self.word_selected.is_some() {
                content = content.push(
                    row![
                        text_input("Correct selected word", &self.word_draft)
                            .on_input_maybe(ready.then_some(Message::WordDraft)),
                        text_input("Start s", &self.word_start)
                            .on_input_maybe(ready.then_some(Message::WordStart))
                            .width(Length::Fixed(90.0)),
                        text_input("End s", &self.word_end)
                            .on_input_maybe(ready.then_some(Message::WordEnd))
                            .width(Length::Fixed(90.0)),
                        button("Save correction")
                            .on_press_maybe(ready.then_some(Message::CommitWord))
                    ]
                    .spacing(6),
                );
            }
            for i in indices.into_iter().skip(page * 60).take(60) {
                let w = &self.words[i];
                content = content.push(
                    row![
                        text(format!(
                            "{}-{}  {}{}",
                            time_text(w.start_ms),
                            time_text(w.end_ms),
                            w.text,
                            if self.seam_flags.iter().any(|f| f.left == i || f.right == i) {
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
    words: Vec<Word>,
) -> Result<Project, String> {
    if let Some(mut project) = saved {
        project.relink(source)?;
        project.replace_selects(selects)?;
        project.replace_words(words)?;
        Ok(project)
    } else {
        let mut project = Project::new(source, selects)?;
        project.replace_words(words)?;
        Ok(project)
    }
}

pub fn run() -> Result<(), String> {
    iced::application("ClipCaptionAI", App::update, App::view)
        .subscription(|_| {
            iced::event::listen_with(|event, _, id| match event {
                iced::Event::Window(iced::window::Event::FileDropped(path)) => {
                    Some(Message::Dropped(path))
                }
                iced::Event::Window(iced::window::Event::CloseRequested) => {
                    Some(Message::CloseRequested(id))
                }
                _ => None,
            })
        })
        .theme(|_| iced::Theme::Dark)
        .window(iced::window::Settings {
            exit_on_close_request: false,
            ..Default::default()
        })
        .run_with(|| {
            (
                App::initial(),
                Task::batch([
                    background(|| Ok(analysis::hardware()), Message::HardwareDetected),
                    background(crate::doctor::check, Message::MediaTools),
                ]),
            )
        })
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn drop_waits_for_checks_then_queues_once_and_cancel_prevents_late_auto_analysis() {
        let tmp = tempfile::tempdir().unwrap();
        let source = tmp.path().join("fixture.mp4");
        let ok = std::process::Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-nostdin",
                "-f",
                "lavfi",
                "-i",
                "color=black:s=160x90:r=25:d=1",
                "-c:v",
                "libx264",
                "-threads",
                "1",
                "-pix_fmt",
                "yuv420p",
            ])
            .arg(&source)
            .status()
            .unwrap();
        assert!(ok.success());
        let source = source.canonicalize().unwrap();
        let project = Project::new(&source, Vec::new()).unwrap();
        let mut app = App::default();
        let _ = app.update(Message::Dropped(source.clone()));
        assert!(app.auto_analyze);
        assert_eq!(app.pending_open.as_ref(), Some(&source));
        assert!(!app.busy);
        let _ = app.update(Message::MediaTools(Ok("fixture tools".into())));
        assert_eq!(app.opening, Some(OpenKind::Import));
        assert!(app.busy);
        let _ = app.update(Message::Dropped(tmp.path().join("other.mp4")));
        assert_eq!(app.source, source.to_string_lossy());
        let _ = app.update(Message::Reopened(
            OpenKind::Reopen,
            Ok((project.clone(), media::probe(&source))),
        ));
        assert!(app.saved.is_none()); // mismatched asynchronous result ignored
        let _ = app.update(Message::Reopened(
            OpenKind::Import,
            Ok((project.clone(), media::probe(&source))),
        ));
        let _ = app.update(Message::Previewed(media::preview(&source, 0)));
        assert!(app.auto_analyze && !app.busy && !app.auto_ready());
        let _ = app.update(Message::Dropped(source.clone()));
        assert!(app.auto_analyze);
        let _ = app.update(Message::CancelAnalysis);
        assert!(!app.auto_analyze);
        let _ = app.update(Message::HardwareDetected(Err("fixture".into())));
        assert!(!app.busy && app.analysis_stop.is_none());
        // Reopen, even an unedited empty project with setup ready, never queues.
        app.opening = Some(OpenKind::Reopen);
        app.auto_analyze = true;
        let _ = app.update(Message::Reopened(
            OpenKind::Reopen,
            Ok((project, media::probe(&source))),
        ));
        let _ = app.update(Message::Previewed(media::preview(&source, 0)));
        assert!(!app.auto_analyze && app.analysis_stop.is_none());
    }

    #[test]
    fn ready_queued_import_dispatches_once_and_late_cancelled_result_is_ignored() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("fixture.mp4");
        std::fs::write(&src, b"test source hash only").unwrap();
        let source = src.canonicalize().unwrap();
        let project = Project::new(&source, Vec::new()).unwrap();
        let decoder = tmp.path().join("mock.exe");
        std::fs::write(&decoder, b"never executed").unwrap();
        let model = tmp.path().join(Model::default().filename());
        std::fs::write(&model, b"wrong hash - fails before decode").unwrap();
        let decoder = decoder.canonicalize().unwrap();
        let model = model.canonicalize().unwrap();
        let mut app = App {
            source: source.to_string_lossy().into_owned(),
            loaded: Some((source.clone(), 1000)),
            saved: Some(project),
            decoder_path: String::new(),
            model_path: String::new(),
            cache_path: tmp.path().to_string_lossy().into_owned(),
            hardware_checked: true,
            media_health: Some(Ok("test".into())),
            preview: Some(image::Handle::from_bytes(vec![0])),
            auto_analyze: true,
            ..App::default()
        };
        assert!(!app.auto_ready());
        let _ = app.maybe_auto_analyze();
        assert!(app.auto_analyze && !app.busy);
        // Explicit setup completion consumes the *same queued import* exactly once.
        let _ = app.update(Message::RecommendedProvisioned(Ok(analysis::Setup {
            decoder,
            model,
            kind: app.model,
            gpu: false,
            cache: tmp.path().to_path_buf(),
            expected_decoder_sha256: None,
        })));
        assert!(app.busy && !app.auto_analyze && app.analysis_stop.is_some());
        let first = app.analysis_stop.as_ref().unwrap().clone();
        let _ = app.maybe_auto_analyze();
        assert!(Arc::ptr_eq(&first, app.analysis_stop.as_ref().unwrap()));
        let _ = app.update(Message::Source("other".into()));
        assert_eq!(app.source, source.to_string_lossy());
        let _ = app.update(Message::CancelAnalysis);
        assert!(first.load(Ordering::Relaxed));
        let result = Analysis {
            words: vec![Word {
                text: "late".into(),
                start_ms: 100,
                end_ms: 200,
                confidence: Some(0.9),
            }],
            suggestions: vec![],
            chunks: 1,
            resumed: 0,
        };
        let _ = app.update(Message::Analyzed(Ok(result.clone())));
        assert!(app.words.is_empty() && !app.busy);
        let _ = app.update(Message::Analyzed(Ok(result)));
        assert!(app.words.is_empty() && app.analysis_stop.is_none());
    }

    #[test]
    fn suggested_pages_and_seam_review_preserve_words_and_candidate_ids() {
        let mut app = App::default();
        let words = vec![
            Word {
                text: "same".into(),
                start_ms: 59_780,
                end_ms: 60_180,
                confidence: Some(0.99),
            },
            Word {
                text: "same".into(),
                start_ms: 59_940,
                end_ms: 60_290,
                confidence: Some(0.99),
            },
        ];
        let suggestions = (0..36)
            .rev()
            .map(|i| Suggestion {
                start_ms: i * 1000,
                end_ms: i * 1000 + 500,
                text: "fixture".into(),
                score: i as u32,
                reason: "fixture".into(),
            })
            .collect();
        app.analysis_stop = Some(Arc::new(AtomicBool::new(false)));
        let _ = app.update(Message::Analyzed(Ok(Analysis {
            words: words.clone(),
            suggestions,
            chunks: 2,
            resumed: 0,
        })));
        assert_eq!(app.suggestion_order.len(), 36);
        assert_eq!(app.suggestion_order[0], 0);
        let _ = app.update(Message::SuggestionPage(2));
        assert_eq!(app.suggestion_page, 2);
        let _ = app.update(Message::Chronological(true));
        assert_eq!(app.suggestion_page, 0);
        assert_eq!(app.suggestion_order[0], 35);
        assert_eq!(app.seam_flags.len(), 1);
        let _ = app.update(Message::ReviewSeams(true));
        assert!(app.review_seams);
        assert_eq!(app.words, words);
    }
    #[test]
    fn actual_editor_message_path_preserves_word_and_select_edits() {
        let tmp = tempfile::tempdir().unwrap();
        let source = tmp.path().join("media.mp4");
        std::fs::write(&source, b"source identity fixture").unwrap();
        let project = Project::new(&source, Vec::new()).unwrap();
        let canonical = project.source.clone();
        let mut app = App {
            loaded: Some((canonical.clone(), 30_000)),
            source: canonical.to_string_lossy().into_owned(),
            saved: Some(project),
            start: "0".into(),
            end: "20".into(),
            label: "First".into(),
            ..App::default()
        };
        let words = vec![Word {
            text: "wrong".into(),
            start_ms: 100,
            end_ms: 300,
            confidence: Some(0.9),
        }];
        app.analysis_stop = Some(Arc::new(AtomicBool::new(false)));
        let _ = app.update(Message::Analyzed(Ok(Analysis {
            words,
            suggestions: Vec::new(),
            chunks: 1,
            resumed: 0,
        })));
        let _ = app.update(Message::EditWord(0));
        let _ = app.update(Message::WordDraft("correct".into()));
        let _ = app.update(Message::WordStart("0.120".into()));
        let _ = app.update(Message::CommitWord);
        assert_eq!(app.words[0].text, "correct");
        assert_eq!(app.words[0].start_ms, 120);
        assert_eq!(app.words[0].confidence, None);
        let _ = app.update(Message::AddSelect);
        app.label = "Second".into();
        app.role = Role::Broll;
        let _ = app.update(Message::AddSelect);
        let _ = app.update(Message::MoveUp(1));
        let _ = app.update(Message::MoveDown(0));
        let saved = checked_project(
            app.saved.clone(),
            &canonical,
            app.selects.clone(),
            app.words.clone(),
        )
        .unwrap();
        let path = tmp.path().join("edit.json");
        saved.save(&path).unwrap();
        let reopened = Project::open(&path).unwrap();
        reopened.verify_source().unwrap();
        assert_eq!(reopened.words[0].text, "correct");
        assert_eq!(reopened.selects[0].label, "First");
        assert_eq!(reopened.selects[1].role, Role::Broll);
    }
}
