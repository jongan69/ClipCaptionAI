use clipcaptionai_native::analysis::acoustic_review::{self, ReviewData, TranscriptHit};
use clipcaptionai_native::feedback::{Judgment, Review};
use clipcaptionai_native::project::{Project, Role, Select, MAX_SELECTS};
use clipcaptionai_native::render_style::{Framing, RenderStyle};
use clipcaptionai_native::{
    analysis::{self, Analysis, Hardware, Model, Suggestion, Word},
    companion, export_timeline, media, package, parse_seconds as seconds,
};
use iced::widget::image;
mod dialogs;
mod view;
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
    companion_folder: String,
    companion_return: String,
    nearby_address: String,
    nearby_addresses: Vec<String>,
    nearby_stop: Option<Arc<AtomicBool>>,
    nearby_qr: Option<image::Handle>,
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
    active_feedback: Option<(String, (u64, u64))>,
    only_unreviewed: bool,
    chronological: bool,
    podcast_mode: bool,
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
    panel: Panel,
    viewport: Option<iced::Size>,
    export_mode: ExportMode,
    normalize_audio: bool,
    render_style: RenderStyle,
    style_proof: Option<StyleProof>,
    word_revision: u64,
    export_pending: Option<PathBuf>,
    last_output: Option<PathBuf>,
    review_run: Option<ReviewRun>,
    review_generation: u64,
    acoustic_review: Option<ReviewData>,
    waveform: Option<crate::timeline::WaveformPresentation>,
    acoustic_status: String,
    search_query: String,
    search_hits: Vec<TranscriptHit>,
    search_binding: Option<(String, u64)>,
    search_page: usize,
}

#[derive(Clone, Debug)]
struct ReviewRun {
    id: u64,
    source: String,
    stop: Arc<AtomicBool>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
struct StyleProof {
    source: String,
    start: u64,
    end: u64,
    style: RenderStyle,
    words_revision: u64,
}
#[derive(Clone, Copy)]
enum Discard {
    Reset,
    Reopen,
    Close(iced::window::Id),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Panel {
    #[default]
    Moments,
    Clips,
    Transcript,
    Export,
    Project,
    Companion,
    Setup,
}
impl Panel {
    const ALL: [Self; 7] = [
        Self::Moments,
        Self::Clips,
        Self::Transcript,
        Self::Export,
        Self::Project,
        Self::Companion,
        Self::Setup,
    ];
}
impl std::fmt::Display for Panel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Moments => "Moments",
            Self::Clips => "Clips",
            Self::Transcript => "Transcript",
            Self::Export => "Export",
            Self::Project => "Project",
            Self::Companion => "Companion",
            Self::Setup => "Setup",
        })
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum ExportMode {
    #[default]
    Package,
    Resolve,
    Vertical,
}
impl ExportMode {
    const ALL: [Self; 3] = [Self::Package, Self::Resolve, Self::Vertical];
}
impl std::fmt::Display for ExportMode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Package => "Clips and captions",
            Self::Resolve => "Resolve OTIO",
            Self::Vertical => "Vertical MP4",
        })
    }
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
    Browse(dialogs::Kind),
    Picked(dialogs::Kind, Result<Option<PathBuf>, String>),
    OpenOutput,
    AnalyzeAcoustics,
    CancelAcoustics,
    AcousticReady(u64, String, Result<ReviewData, String>),
    ReviewAcoustic(usize),
    SearchQuery(String),
    SearchTranscript,
    SearchPage(usize),
    OpenSearchHit(usize),
    Panel(Panel),
    Resized(iced::Size),
    ExportMode(ExportMode),
    NormalizeAudio(bool),
    Framing(Framing),
    FocusX(u8),
    FocusY(u8),
    BottomX(u8),
    BottomY(u8),
    StackZoom(u8),
    BurnCaptions(bool),
    PreviewStyled,
    StyledPreviewed(StyleProof, Result<Vec<u8>, String>),
    NewRange,
    RevertRange,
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
    CompanionFolder(String),
    CompanionReturnPath(String),
    ExportCompanion,
    ImportCompanion,
    NearbyAddress(String),
    RefreshNearbyAddresses,
    StartNearby,
    StopNearby,
    NearbyInvite(image::Handle),
    NearbyFinished(Result<(Project, PathBuf), String>),
    CompanionImported(Result<Project, String>),
    ExportPackage,
    ExportTimeline,
    Saved(Result<(Project, PathBuf), String>),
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
    FeedbackJudgment(Judgment),
    ClearFeedback,
    UnreviewedOnly(bool),
    NextUnreviewed,
    ExportFeedback,
    FeedbackExported(Result<PathBuf, String>),
    SuggestionPage(usize),
    Chronological(bool),
    PodcastMode(bool),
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

fn qr_handle(code: &qrcode::QrCode) -> image::Handle {
    const BORDER: usize = 4;
    const SCALE: usize = 6;
    let size = (code.width() + BORDER * 2) * SCALE;
    let mut pixels = Vec::with_capacity(size * size * 4);
    for y in 0..size {
        for x in 0..size {
            let dark = x / SCALE >= BORDER
                && y / SCALE >= BORDER
                && x / SCALE < BORDER + code.width()
                && y / SCALE < BORDER + code.width()
                && code[(x / SCALE - BORDER, y / SCALE - BORDER)] == qrcode::Color::Dark;
            let color = if dark { 0 } else { 255 };
            pixels.extend_from_slice(&[color, color, color, 255]);
        }
    }
    image::Handle::from_rgba(size as u32, size as u32, pixels)
}

impl App {
    fn reset_project(&mut self) {
        let hardware = self.hardware.clone();
        let hardware_checked = self.hardware_checked;
        let viewport = self.viewport;
        let podcast_mode = self.podcast_mode;
        self.cancel_review();
        let review_run = self.review_run.take();
        let review_generation = self.review_generation;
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
            viewport,
            podcast_mode,
            review_run,
            review_generation,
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
    fn rebuild_moments(&mut self) {
        let Some((_, duration)) = self.loaded.as_ref() else { return; };
        self.suggestions = if self.podcast_mode {
            analysis::podcast::suggest(&self.words, *duration, &[])
        } else {
            analysis::suggest(&self.words, *duration)
        };
        self.refresh_suggestions();
    }
    fn refresh_suggestions(&mut self) {
        self.suggestion_order = analysis::suggestion_order(&self.suggestions, self.chronological);
        if self.podcast_mode {
            self.suggestion_order.retain(|&i| {
                let s=&self.suggestions[i];
                !self.selects.iter().any(|clip| analysis::podcast::overlaps((s.start_ms,s.end_ms),(clip.start_ms,clip.end_ms)))
            });
        }
        if self.only_unreviewed {
            if let Some(project) = &self.saved {
                self.suggestion_order.retain(|&i| {
                    let s = &self.suggestions[i];
                    project.feedback.get((s.start_ms, s.end_ms)).is_none()
                });
            }
        }
        self.suggestion_page = 0;
    }
    fn feedback_target(&self) -> Option<(u64, u64)> {
        let (sha, proposed) = self.active_feedback.as_ref()?;
        let project = self.saved.as_ref()?;
        let (path, duration) = self.loaded.as_ref()?;
        if sha != &project.source_sha256
            || path != &project.source
            || path != std::path::Path::new(self.source.trim())
            || proposed.0 >= proposed.1
            || proposed.1 > *duration
        {
            return None;
        }
        Some(*proposed)
    }
    fn feedback_range(&self) -> Option<(u64, u64)> {
        let (_, duration) = self.loaded.as_ref()?;
        let start = seconds(&self.start)?;
        let end = seconds(&self.end)?;
        (start < end
            && end <= *duration
            && end - start <= clipcaptionai_native::project::MAX_CLIP_MS)
            .then_some((start, end))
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
    fn cancel_review(&mut self) {
        if let Some(run) = &self.review_run {
            run.stop.store(true, Ordering::Relaxed);
        }
        self.active_feedback = None;
        self.acoustic_review = None;
        self.waveform = None;
        self.search_hits.clear();
        self.search_binding = None;
        self.search_page = 0;
    }
    fn review_data(&self) -> Option<&ReviewData> {
        let project = self.saved.as_ref()?;
        let (path, duration) = self.loaded.as_ref()?;
        if path != &project.source || path != std::path::Path::new(self.source.trim()) {
            return None;
        }
        self.acoustic_review.as_ref().filter(|d| {
            d.key.source_sha256 == project.source_sha256 && d.key.duration_ms == *duration
        })
    }
    fn waveform_data(&self) -> Option<&crate::timeline::WaveformPresentation> {
        let data = self.review_data()?;
        self.waveform.as_ref().filter(|w| {
            w.source_sha256 == data.key.source_sha256 && w.duration_ms == data.key.duration_ms
        })
    }
    fn open_review_range(&mut self, start: u64, end: u64, at: u64, label: String) -> Task<Message> {
        if self.busy || self.has_select_draft() {
            self.status =
                "Finish or revert current clip edits before opening another review range.".into();
            return Task::none();
        }
        let Some((path, duration)) = &self.loaded else {
            return Task::none();
        };
        if path != std::path::Path::new(self.source.trim())
            || start >= end
            || end > *duration
            || end - start > clipcaptionai_native::project::MAX_CLIP_MS
            || at < start
            || at >= end
        {
            self.status = "Review range is outside the current source.".into();
            return Task::none();
        }
        self.active_feedback = None;
        self.selected = None;
        self.start = time_text(start);
        self.end = time_text(end);
        self.position = time_text(at);
        self.label = label;
        self.role = Role::Aroll;
        self.word_page = 0;
        self.mark_trim_window();
        self.update(Message::Preview)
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
            Message::Browse(kind) if !self.busy => {
                let suggestion = match kind {
                    dialogs::Kind::SaveProject => {
                        next_snapshot_path(std::path::Path::new(&self.project_path))
                            .unwrap_or_else(|_| PathBuf::from(self.default_project_path()))
                    }
                    dialogs::Kind::ExportMp4
                    | dialogs::Kind::ExportOtio
                    | dialogs::Kind::ExportFolder => PathBuf::from(&self.output),
                    _ => PathBuf::new(),
                };
                self.busy = true;
                self.status = "Choose a local path in the file picker.".into();
                return background(
                    move || dialogs::choose(kind, &suggestion),
                    move |r| Message::Picked(kind, r),
                );
            }
            Message::Browse(_) => {}
            Message::Picked(kind, result) => {
                self.busy = false;
                match result {
                    Ok(Some(path)) => match kind {
                        dialogs::Kind::Video => return self.update(Message::Dropped(path)),
                        dialogs::Kind::Project => {
                            self.project_path = path.to_string_lossy().into_owned();
                            return self.update(Message::ReopenProject);
                        }
                        dialogs::Kind::SaveProject => {
                            self.project_path = path.to_string_lossy().into_owned();
                            return self.update(Message::SaveProject);
                        }
                        dialogs::Kind::Relink => {
                            self.source = path.to_string_lossy().into_owned();
                            return self.update(Message::Relink);
                        }
                        dialogs::Kind::CompanionReturn => {
                            self.companion_return = path.to_string_lossy().into_owned();
                            self.status = "Returned timeline selected.".into();
                        }
                        dialogs::Kind::ExportFolder | dialogs::Kind::CompanionFolder => {
                            let base = PathBuf::from(self.default_output());
                            let name = if kind == dialogs::Kind::CompanionFolder {
                                std::ffi::OsStr::new("ClipCaptionAI-Companion")
                            } else {
                                base.file_name()
                                    .unwrap_or_else(|| std::ffi::OsStr::new("ClipCaptionAI-clips"))
                            };
                            let initial = path.join(name);
                            let mut chosen = initial.clone();
                            for n in 2..1002 {
                                if chosen.symlink_metadata().is_err() {
                                    break;
                                }
                                chosen = path.join(format!("{}-v{n:03}", name.to_string_lossy()));
                            }
                            if chosen.symlink_metadata().is_ok() {
                                self.status = "Choose another output folder.".into();
                                return Task::none();
                            }
                            let path = chosen.to_string_lossy().into_owned();
                            if kind == dialogs::Kind::CompanionFolder {
                                self.companion_folder = path;
                            } else {
                                self.output = path;
                            }
                            self.status = "Output folder selected.".into();
                        }
                        dialogs::Kind::ExportMp4 | dialogs::Kind::ExportOtio => {
                            self.output = path.to_string_lossy().into_owned();
                            self.status = "Output path selected.".into();
                        }
                    },
                    Ok(None) => self.status = "File selection cancelled.".into(),
                    Err(e) => self.status = e,
                }
            }
            Message::OpenOutput if !self.busy => {
                if let Some(path) = &self.last_output {
                    if let Err(e) = dialogs::open_folder(path) {
                        self.status = e;
                    }
                }
            }
            Message::OpenOutput => {}
            Message::AnalyzeAcoustics if !self.busy && self.review_run.is_none() => {
                let (Some(project), Some((path, duration))) =
                    (self.saved.clone(), self.loaded.clone())
                else {
                    return Task::none();
                };
                if path != project.source || path != std::path::Path::new(self.source.trim()) {
                    self.acoustic_status = "Relink the source before local acoustic review.".into();
                    return Task::none();
                }
                let cache = PathBuf::from(self.cache_path.trim()).join("acoustic-review");
                if !analysis::is_local_path(&cache) {
                    self.acoustic_status = "Choose a local analysis cache directory.".into();
                    return Task::none();
                }
                self.review_generation = self.review_generation.wrapping_add(1);
                let id = self.review_generation;
                let source = project.source_sha256.clone();
                let stop = Arc::new(AtomicBool::new(false));
                self.review_run = Some(ReviewRun {
                    id,
                    source: source.clone(),
                    stop: stop.clone(),
                });
                self.acoustic_status="Building local waveform and acoustic-change hints; editing is still available.".into();
                return background(
                    move || acoustic_review::analyze_cached(&project, duration, &cache, &stop),
                    move |r| Message::AcousticReady(id, source, r),
                );
            }
            Message::AnalyzeAcoustics => {}
            Message::CancelAcoustics => {
                if let Some(run) = &self.review_run {
                    run.stop.store(true, Ordering::Relaxed);
                    self.acoustic_status = "Stopping local acoustic review.".into();
                }
            }
            Message::AcousticReady(id, source, result) => {
                let Some(run) = self
                    .review_run
                    .as_ref()
                    .filter(|r| r.id == id && r.source == source)
                else {
                    return Task::none();
                };
                let cancelled = run.stop.load(Ordering::Relaxed);
                self.review_run = None;
                let current = matches!((&self.saved,&self.loaded),(Some(p),Some((path,d))) if p.source_sha256==source&&path==&p.source&&path==std::path::Path::new(self.source.trim())&&*d>0);
                if !cancelled && current {
                    match result {
                        Ok(data)
                            if data.key.source_sha256 == source
                                && self
                                    .loaded
                                    .as_ref()
                                    .is_some_and(|(_, d)| *d == data.key.duration_ms) =>
                        {
                            self.acoustic_status=format!("Waveform ready: {} bins, {} acoustic-change hints (not laughter labels).",data.waveform.len(),data.reaction_hints.len());
                            self.waveform =
                                Some(crate::timeline::WaveformPresentation::from_review(&data));
                            self.acoustic_review = Some(data);
                        }
                        Ok(_) => {
                            self.acoustic_status =
                                "Acoustic result did not match the current source.".into()
                        }
                        Err(e) => self.acoustic_status = e,
                    }
                } else {
                    self.acoustic_status = "Local acoustic review stopped.".into();
                }
                if let Some(id) = self.pending_close.take() {
                    return self.update(Message::CloseRequested(id));
                }
            }
            Message::ReviewAcoustic(index) => {
                if let Some(h) = self
                    .review_data()
                    .and_then(|d| d.reaction_hints.get(index))
                    .cloned()
                {
                    let duration = self.loaded.as_ref().map(|(_, d)| *d).unwrap_or(0);
                    let start = h.start_ms.min(h.event_ms).saturating_sub(2000);
                    let end = (h.end_ms.max(h.event_ms) + 3000).min(duration);
                    return self.open_review_range(
                        start,
                        end,
                        h.event_ms,
                        format!("Acoustic review {}", index + 1),
                    );
                }
            }
            Message::SearchQuery(query) => {
                self.search_query = query.chars().take(512).collect();
                self.search_hits.clear();
                self.search_binding = None;
                self.search_page = 0;
            }
            Message::SearchTranscript => {
                if let Some(p) = &self.saved {
                    let mut snapshot = p.clone();
                    if snapshot.replace_words(self.words.clone()).is_ok() {
                        let result =
                            acoustic_review::search_project(&snapshot, &self.search_query, 100);
                        self.search_hits = result.hits;
                        self.search_binding = Some((result.source_sha256, self.word_revision));
                        self.search_page = 0;
                    }
                }
            }
            Message::SearchPage(page) => self.search_page = page,
            Message::OpenSearchHit(index) => {
                if matches!((&self.search_binding,&self.saved),(Some((sha,rev)),Some(p)) if sha==&p.source_sha256&&*rev==self.word_revision)
                {
                    if let Some(hit) = self.search_hits.get(index).cloned() {
                        let duration = self.loaded.as_ref().map(|(_, d)| *d).unwrap_or(0);
                        let start = hit
                            .context_start_ms
                            .max(hit.start_ms.saturating_sub(8000))
                            .saturating_sub(500);
                        let end = (hit.context_end_ms.min(hit.end_ms.saturating_add(8000)) + 700)
                            .min(duration);
                        return self.open_review_range(
                            start,
                            end,
                            hit.start_ms,
                            format!("Transcript review {}", index + 1),
                        );
                    }
                }
            }
            Message::Panel(panel) => {
                self.panel = panel;
                if panel == Panel::Companion && !self.busy {
                    self.refresh_nearby_addresses();
                }
            }
            Message::Resized(size) => self.viewport = Some(size),
            Message::NormalizeAudio(value) if !self.busy => self.normalize_audio = value,
            Message::NormalizeAudio(_) => {}
            Message::Framing(f) if !self.busy => {
                if self.render_style.framing != f && f == Framing::StackedTwoGuest {
                    self.render_style.focus_x = 0;
                    self.render_style.focus_y = 50;
                    self.render_style.bottom_x = 100;
                    self.render_style.bottom_y = 50;
                    self.render_style.stack_zoom = 62;
                }
                self.render_style.framing = f;
                if self.style_proof.is_some() {
                    self.preview = None;
                }
                self.style_proof = None;
            }
            Message::FocusX(x) if !self.busy => {
                self.render_style.focus_x = x.min(100);
                if self.style_proof.is_some() {
                    self.preview = None;
                }
                self.style_proof = None;
            }
            Message::FocusY(y) if !self.busy => {
                self.render_style.focus_y = y.min(100);
                if self.style_proof.is_some() {
                    self.preview = None;
                }
                self.style_proof = None;
            }
            Message::BottomX(x) | Message::BottomY(x) | Message::StackZoom(x) if !self.busy => {
                match message {
                    Message::BottomX(_) => self.render_style.bottom_x=x.min(100),
                    Message::BottomY(_) => self.render_style.bottom_y=x.min(100),
                    _ => self.render_style.stack_zoom=x.clamp(40,100),
                }
                if self.style_proof.is_some() { self.preview = None; }
                self.style_proof = None;
            }
            Message::BurnCaptions(b) if !self.busy => {
                self.render_style.burn_captions = b;
                if self.style_proof.is_some() {
                    self.preview = None;
                }
                self.style_proof = None;
            }
            Message::Framing(_)
            | Message::FocusX(_)
            | Message::FocusY(_)
            | Message::BottomX(_)
            | Message::BottomY(_)
            | Message::StackZoom(_)
            | Message::BurnCaptions(_) => {}
            Message::PreviewStyled if !self.busy => {
                let (Some(project), Some(proof)) = (self.saved.clone(), self.current_style_proof())
                else {
                    self.status = "Choose a valid source range and export style first.".into();
                    return Task::none();
                };
                let position = seconds(&self.position)
                    .filter(|&p| p >= proof.start && p < proof.end)
                    .unwrap_or(proof.start);
                self.position = time_text(position);
                let words = self.words.clone();
                let work = proof.clone();
                self.busy = true;
                self.status = "Rendering exact export-style frame.".into();
                return background(
                    move || {
                        project.verify_preview_source()?;
                        let frame = media::ExportSource::open(&project.source)?
                            .preview_styled(work.start, work.end, position, work.style, &words)?;
                        project.verify_preview_source()?;
                        Ok(frame)
                    },
                    move |result| Message::StyledPreviewed(proof, result),
                );
            }
            Message::PreviewStyled => {}
            Message::StyledPreviewed(proof, result) => {
                self.busy = false;
                match result {
                    Ok(frame) if self.current_style_proof().as_ref() == Some(&proof) => {
                        self.preview = Some(image::Handle::from_bytes(frame));
                        self.style_proof = Some(proof);
                        self.status = "Export framing preview ready.".into();
                    }
                    Ok(_) => {
                        self.status = "Export style changed; preview again.".into();
                    }
                    Err(e) => {
                        self.style_proof = None;
                        self.status = e;
                    }
                }
            }
            Message::ExportMode(mode) => {
                if self.export_mode != mode {
                    self.export_mode = mode;
                    self.output = self.default_output();
                }
            }
            Message::NewRange if !self.busy => {
                if self.has_select_draft() {
                    self.status = "Apply or revert the current clip changes first.".into();
                    return Task::none();
                }
                self.active_feedback = None;
                self.selected = None;
                self.label = format!("Clip {}", self.selects.len() + 1);
                self.role = Role::Aroll;
            }
            Message::RevertRange if !self.busy => {
                if let Some(index) = self.selected {
                    self.selected = None;
                    return self.update(Message::EditSelect(index));
                }
            }
            Message::NewRange | Message::RevertRange => {}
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
                    if self.dirty || self.has_select_draft() {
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
                    if self.dirty || self.has_select_draft() {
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
                    if self.dirty || self.has_select_draft() {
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
                    if self.dirty || self.has_select_draft() {
                        self.discard = Some(Discard::Close(id));
                    } else {
                        return iced::window::close(id);
                    }
                } else if success {
                    return self.maybe_auto_analyze();
                }
            }
            Message::CloseRequested(id) => {
                if let Some(run) = &self.review_run {
                    run.stop.store(true, Ordering::Relaxed);
                    self.pending_close = Some(id);
                    self.status = "Stopping local acoustic review before closing.".into();
                    return Task::none();
                }
                if let Some(stop) = self
                    .analysis_stop
                    .as_ref()
                    .or(self.setup_stop.as_ref())
                    .or(self.playback_stop.as_ref())
                    .or(self.nearby_stop.as_ref())
                {
                    stop.store(true, Ordering::Relaxed);
                    self.pending_close = Some(id);
                    self.status = "Stopping local work before closing.".into();
                } else if self.busy {
                    self.status = "Wait for the current local operation before closing.".into();
                } else if self.dirty || self.has_select_draft() {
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
                        self.word_revision = self.word_revision.wrapping_add(1);
                        self.search_hits.clear();
                        self.search_binding = None;
                        self.search_page = 0;
                        self.style_proof = None;
                        self.suggestions = analysis.suggestions;
                        if self.podcast_mode { self.rebuild_moments(); } else { self.refresh_suggestions(); }
                        self.seam_flags = analysis::seam_flags(&self.words);
                        self.dirty = true;
                        self.status=format!("{} editable timed words, {} review suggestions; {} of {} chunks resumed from cache.",self.words.len(),self.suggestions.len(),analysis.resumed,analysis.chunks);
                    }
                    Err(error) => self.status = error,
                }
                if let Some(id) = self.pending_close.take() {
                    if self.dirty || self.has_select_draft() {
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
            Message::PodcastMode(value) if !self.busy => {
                self.podcast_mode = value;
                self.rebuild_moments();
                self.status = if self.words.is_empty() {
                    "Moment mode selected for the next local recording analysis.".into()
                } else {
                    format!("{} review candidates using the selected mode. Listen to the complete setup and payoff.", self.suggestion_order.len())
                };
            }
            Message::PodcastMode(_) => {}
            Message::ReviewSeams(value) => {
                self.review_seams = value;
                self.word_page = 0;
            }
            Message::OpenSuggestion(index) if !self.busy => {
                if self.has_select_draft() {
                    self.status =
                        "Apply or revert clip changes before opening a new moment.".into();
                    return Task::none();
                }
                let Some(s) = self.suggestions.get(index).cloned() else {
                    return Task::none();
                };
                let label = format!("Suggested moment {}", index + 1);
                let proposed = (s.start_ms, s.end_ms);
                let known_edit = self
                    .saved
                    .as_ref()
                    .and_then(|p| p.feedback.get(proposed))
                    .map(|r| r.edited);
                if let Some(existing) = self.selects.iter().position(|x| {
                    x.label == label
                        && ((x.start_ms, x.end_ms) == proposed
                            || Some((x.start_ms, x.end_ms)) == known_edit)
                }) {
                    let task = self.update(Message::EditSelect(existing));
                    self.active_feedback = self
                        .saved
                        .as_ref()
                        .map(|p| (p.source_sha256.clone(), proposed));
                    return task;
                }
                // Only this explicit open binds a proposed interval. Do not infer
                // a review from an existing label, which can change when reranked.
                self.selected = None;
                self.start = time_text(s.start_ms);
                self.end = time_text(s.end_ms);
                self.position = self.start.clone();
                self.label = label;
                self.role = Role::Aroll;
                self.word_page = 0;
                self.active_feedback = self
                    .saved
                    .as_ref()
                    .map(|p| (p.source_sha256.clone(), proposed));
                self.mark_trim_window();
                return self.update(Message::Preview);
            }
            Message::FeedbackJudgment(judgment) if !self.busy => {
                let Some(proposed) = self.feedback_target() else {
                    self.status = "Open a suggestion before recording your review.".into();
                    return Task::none();
                };
                let Some(edited) = self.feedback_range() else {
                    self.status =
                        "Choose valid in/out boundaries before recording feedback.".into();
                    return Task::none();
                };
                let Some(project) = self.saved.as_mut() else {
                    return Task::none();
                };
                match project.feedback.set(Review {
                    proposed,
                    edited,
                    judgment,
                }) {
                    Ok(()) => {
                        self.dirty = true;
                        self.refresh_suggestions();
                        self.status = format!(
                            "{} recorded. Save a project revision to persist feedback.",
                            judgment.label()
                        );
                    }
                    Err(error) => self.status = error,
                }
            }
            Message::ClearFeedback if !self.busy => {
                if let Some(proposed) = self.feedback_target() {
                    if self
                        .saved
                        .as_mut()
                        .is_some_and(|p| p.feedback.remove(proposed))
                    {
                        self.dirty = true;
                        self.refresh_suggestions();
                        self.status = "Review removed. Save a revision to persist removal.".into();
                    }
                }
            }
            Message::UnreviewedOnly(value) if !self.busy => {
                self.only_unreviewed = value;
                self.refresh_suggestions();
            }
            Message::NextUnreviewed if !self.busy => {
                let active = self.feedback_target();
                let found = self.suggestion_order.iter().copied()
                    .find(|&i| {
                        let s = &self.suggestions[i];
                        let proposed = (s.start_ms, s.end_ms);
                        Some(proposed) != active
                            && self
                                .saved
                                .as_ref()
                                .is_some_and(|p| p.feedback.get(proposed).is_none())
                    });
                if let Some(index) = found {
                    return self.update(Message::OpenSuggestion(index));
                }
                self.status = "No other unreviewed candidates.".into();
            }
            Message::ExportFeedback if !self.busy => {
                let Some(project) = self.saved.clone() else {
                    return Task::none();
                };
                if project.feedback.is_empty() {
                    return Task::none();
                }
                if self.loaded.as_ref().is_none_or(|(path, _)| {
                    path != &project.source || path != std::path::Path::new(self.source.trim())
                }) {
                    self.status = "Relink the current source before exporting feedback.".into();
                    return Task::none();
                }
                let preferred = PathBuf::from(if self.project_path.trim().is_empty() {
                    self.default_project_path()
                } else {
                    self.project_path.trim().to_owned()
                });
                let stem = preferred
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("Project");
                let path = match next_snapshot_path(
                    &preferred.with_file_name(format!("{stem}-feedback.json")),
                ) {
                    Ok(path) => path,
                    Err(error) => {
                        self.status = error;
                        return Task::none();
                    }
                };
                self.busy = true;
                return background(
                    move || {
                        project.export_review_feedback(&path)?;
                        Ok(path)
                    },
                    Message::FeedbackExported,
                );
            }
            Message::FeedbackExported(result) => {
                self.busy = false;
                self.status = match result {
                    Ok(path) => format!("Timing-only feedback exported to {}", path.display()),
                    Err(error) => error,
                };
            }
            Message::FeedbackJudgment(_)
            | Message::ClearFeedback
            | Message::UnreviewedOnly(_)
            | Message::NextUnreviewed
            | Message::ExportFeedback => {}
            Message::OpenSuggestion(_) => {}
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
                                if self.podcast_mode { self.rebuild_moments(); }
                                self.word_revision = self.word_revision.wrapping_add(1);
                                self.search_hits.clear();
                                self.search_binding = None;
                                self.search_page = 0;
                                self.style_proof = None;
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
            Message::MoveDown(index) if !self.busy => {
                if index < self.selects.len().saturating_sub(1) && !self.has_select_draft() {
                    self.selects.swap(index, index + 1);
                    self.dirty = true;
                    self.selected = None;
                }
            }
            Message::MoveDown(_) => {}
            Message::Source(value) if !self.busy => {
                if self.source != value {
                    self.cancel_review();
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
                        clipcaptionai_native::analysis::is_local_path(&path)
                            && path.canonicalize().ok().as_ref() == Some(current)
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
            Message::Reset if self.dirty || self.has_select_draft() => {
                self.discard = Some(Discard::Reset)
            }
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
                    let Some(existing) = self.selects.get_mut(index) else {
                        self.selected = None;
                        return Task::none();
                    };
                    *existing = select;
                } else {
                    if self.selects.len() >= MAX_SELECTS {
                        self.status = format!("A project can hold up to {MAX_SELECTS} selects.");
                        return Task::none();
                    }
                    self.selects.push(select);
                    self.selected = Some(self.selects.len() - 1);
                }
                self.dirty = true;
                if self.podcast_mode { self.refresh_suggestions(); }
                self.status = "Clip saved in project. Save snapshot to persist it.".into();
            }
            Message::EditSelect(index) if !self.busy => {
                if self.has_select_draft() {
                    self.status = "Apply or revert clip changes first.".into();
                    return Task::none();
                }
                let Some(select) = self.selects.get(index) else {
                    return Task::none();
                };
                self.active_feedback = None;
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
            Message::EditSelect(_) => {}
            Message::RemoveSelect(index)
                if !self.busy && index < self.selects.len() && !self.has_select_draft() =>
            {
                self.selects.remove(index);
                if self.podcast_mode { self.refresh_suggestions(); }
                self.dirty = true;
                self.selected = None;
            }
            Message::RemoveSelect(_) => {}
            Message::MoveUp(index)
                if !self.busy
                    && index > 0
                    && index < self.selects.len()
                    && !self.has_select_draft() =>
            {
                self.selects.swap(index, index - 1);
                self.dirty = true;
                self.selected = None;
            }
            Message::MoveUp(_) => {}
            Message::SaveProject if self.busy => {}
            Message::SaveProject => {
                if self.has_select_draft() {
                    self.status = "Apply or revert clip changes before saving.".into();
                    self.panel = Panel::Clips;
                    return Task::none();
                }
                self.auto_analyze = false;
                let Some((source, _)) = self.loaded.clone() else {
                    return Task::none();
                };
                let preferred = PathBuf::from(if self.project_path.trim().is_empty() {
                    self.default_project_path()
                } else {
                    self.project_path.trim().to_owned()
                });
                let path = match next_snapshot_path(&preferred) {
                    Ok(p) => p,
                    Err(e) => {
                        self.status = e;
                        return Task::none();
                    }
                };
                let selects = self.selects.clone();
                let words = self.words.clone();
                let saved = self.saved.clone();
                self.busy = true;
                self.status = "Saving a new snapshot revision.".into();
                return background(
                    move || {
                        let mut project = saved.ok_or("Open the original footage first.")?;
                        if source != project.source {
                            return Err("Relink the original before saving.".into());
                        }
                        project.verify_preview_source()?;
                        project.replace_selects(selects)?;
                        project.replace_words(words)?;
                        project.save(&path)?;
                        Ok((project, path))
                    },
                    Message::Saved,
                );
            }
            Message::Saved(result) => {
                self.busy = false;
                match result {
                    Ok((project, path)) => {
                        self.dirty = false;
                        self.saved = Some(project);
                        self.project_path = path.to_string_lossy().into_owned();
                        self.status = format!(
                            "Saved as {}",
                            path.file_name().unwrap_or_default().to_string_lossy()
                        );
                    }
                    Err(e) => self.status = e,
                }
            }
            Message::ReopenProject | Message::ReopenConfirmed | Message::Relink if self.busy => {}
            Message::ReopenProject if self.dirty || self.has_select_draft() => {
                self.discard = Some(Discard::Reopen)
            }
            Message::ReopenProject | Message::ReopenConfirmed | Message::Relink => {
                let path = PathBuf::from(self.project_path.trim());
                let replacement = PathBuf::from(self.source.trim());
                let saved = self.saved.clone();
                let selects = self.selects.clone();
                let words = self.words.clone();
                self.auto_analyze = false;
                self.pending_open = None;
                self.cancel_review();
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
                        let mut project = if relink {
                            checked_project(saved, &replacement, selects, words)?
                        } else {
                            Project::open(&path)?
                        };
                        let info = if relink {
                            media::probe(&project.source)
                        } else {
                            let original = project.source.clone();
                            project
                                .relink(&original)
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
                        self.word_revision = self.word_revision.wrapping_add(1);
                        self.search_hits.clear();
                        self.search_binding = None;
                        self.search_page = 0;
                        self.style_proof = None;
                        self.active_feedback = None;
                        self.suggestions.clear();
                        self.refresh_suggestions();
                        self.seam_flags = analysis::seam_flags(&self.words);
                        self.word_selected = None;
                        self.word_page = 0;
                        self.source = project.source.to_string_lossy().into_owned();
                        self.selected = None;
                        self.preview = None;
                        self.saved = Some(project);
                        if kind == OpenKind::Import {
                            self.panel = Panel::Moments;
                            self.label = "Clip 1".into();
                            self.role = Role::Aroll;
                            if self.project_path.trim().is_empty() {
                                self.project_path = self.default_project_path();
                            }
                            if self.output.trim().is_empty() {
                                self.output = self.default_output();
                            }
                        }
                        match info {
                            Ok(info) => {
                                self.loaded = Some((PathBuf::from(&self.source), info.duration_ms));
                                if !self.words.is_empty() {
                                    self.rebuild_moments();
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
            Message::CompanionFolder(value) => self.companion_folder = value,
            Message::CompanionReturnPath(value) => self.companion_return = value,
            Message::NearbyAddress(value) if !self.busy => self.nearby_address = value,
            Message::NearbyAddress(_) => {}
            Message::RefreshNearbyAddresses if !self.busy => self.refresh_nearby_addresses(),
            Message::RefreshNearbyAddresses => {}

            Message::StopNearby => {
                if let Some(stop) = &self.nearby_stop {
                    stop.store(true, Ordering::Relaxed);
                    self.nearby_qr = None;
                    self.status = "Stopping nearby transfer…".into();
                }
            }
            Message::NearbyInvite(handle) => {
                if self
                    .nearby_stop
                    .as_ref()
                    .is_some_and(|stop| !stop.load(Ordering::Relaxed))
                {
                    self.nearby_qr = Some(handle);
                    self.status =
                        "Scan the private QR code in Companion. The invitation lasts ten minutes."
                            .into();
                }
            }
            Message::NearbyFinished(result) => {
                self.nearby_stop = None;
                self.nearby_qr = None;
                self.busy = false;
                match result {
                    Ok((project, output)) => {
                        let _ = self.update(Message::CompanionImported(Ok(project)));
                        self.project_path = output.to_string_lossy().into_owned();
                        self.dirty = false;
                        self.status = "Nearby edits saved as a new project snapshot.".into();
                    }
                    Err(error) => self.status = error,
                }
                if let Some(id) = self.pending_close.take() {
                    return self.update(Message::CloseRequested(id));
                }
            }
            Message::ExportCompanion | Message::ImportCompanion | Message::StartNearby
                if !self.busy =>
            {
                let Some((source, _)) = self.loaded.clone() else {
                    return Task::none();
                };
                let caption_draft = self
                    .word_selected
                    .and_then(|i| self.words.get(i))
                    .is_some_and(|word| {
                        self.word_draft.trim() != word.text
                            || seconds(&self.word_start) != Some(word.start_ms)
                            || seconds(&self.word_end) != Some(word.end_ms)
                    });
                if self.has_select_draft() || caption_draft {
                    self.status = "Apply the active clip or caption edit first.".into();
                    return Task::none();
                }
                let Some(mut project) = self.saved.clone() else {
                    return Task::none();
                };
                if project.source != source || source != std::path::Path::new(self.source.trim()) {
                    self.status = "Relink the original before using Companion.".into();
                    return Task::none();
                }
                if let Err(error) = project
                    .replace_selects(self.selects.clone())
                    .and_then(|()| project.replace_words(self.words.clone()))
                {
                    self.status = error;
                    return Task::none();
                }
                if matches!(message, Message::StartNearby) {
                    let stem = project
                        .source
                        .file_stem()
                        .unwrap_or_default()
                        .to_string_lossy();
                    let directory = std::path::Path::new(self.project_path.trim())
                        .parent()
                        .filter(|path| path.is_absolute() && path.is_dir())
                        .or_else(|| project.source.parent());
                    let Some(directory) = directory else {
                        self.status = "Save the project in a local folder before pairing.".into();
                        return Task::none();
                    };
                    let output =
                        match next_snapshot_path(&directory.join(format!("{stem}-companion.json")))
                        {
                            Ok(path) => path,
                            Err(error) => {
                                self.status = error;
                                return Task::none();
                            }
                        };
                    let address = self.nearby_address.trim().to_owned();
                    let stop = Arc::new(AtomicBool::new(false));
                    self.nearby_stop = Some(stop.clone());
                    self.busy = true;
                    self.status = "Preparing nearby clip previews…".into();
                    let (send, receive) = iced::futures::channel::mpsc::unbounded();
                    std::thread::spawn(move || {
                        let result = crate::nearby::run_session(
                            project,
                            output.clone(),
                            &address,
                            stop,
                            |_, qr| {
                                send.unbounded_send(Message::NearbyInvite(qr_handle(qr)))
                                    .map_err(|_| "Nearby invitation display closed.".into())
                            },
                        )
                        .and_then(|()| Project::open(&output).map(|project| (project, output)));
                        let _ = send.unbounded_send(Message::NearbyFinished(result));
                    });
                    return Task::run(receive, |message| message);
                }
                self.busy = true;
                if matches!(message, Message::ExportCompanion) {
                    let destination = PathBuf::from(self.companion_folder.trim());
                    self.export_pending = Some(destination.clone());
                    self.status = "Preparing Companion clip previews…".into();
                    return background(
                        move || companion::export_media(&project, &destination),
                        Message::Exported,
                    );
                }
                let returned = PathBuf::from(self.companion_return.trim());
                self.status = "Checking the returned Companion revision…".into();
                return background(
                    move || {
                        companion::apply(&mut project, &returned)?;
                        Ok(project)
                    },
                    Message::CompanionImported,
                );
            }
            Message::ExportCompanion | Message::ImportCompanion | Message::StartNearby => {}
            Message::CompanionImported(result) => {
                self.busy = false;
                match result {
                    Ok(project) => {
                        self.selects = project.selects.clone();
                        self.words = project.words.clone();
                        self.saved = Some(project);
                        self.selected = None;
                        self.active_feedback = None;
                        self.word_selected = None;
                        self.word_page = 0;
                        self.word_revision = self.word_revision.wrapping_add(1);
                        self.style_proof = None;
                        self.search_hits.clear();
                        self.search_binding = None;
                        self.search_page = 0;
                        self.suggestions.clear();
                        self.refresh_suggestions();
                        self.seam_flags = analysis::seam_flags(&self.words);
                        self.dirty = true;
                        self.status =
                            "Companion edits applied. Review them and save a new project snapshot."
                                .into();
                    }
                    Err(error) => self.status = error,
                }
            }
            Message::ExportPackage | Message::ExportTimeline => {
                if self.has_select_draft() {
                    self.status = "Apply or revert clip changes before export.".into();
                    self.panel = Panel::Clips;
                    return Task::none();
                }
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
                if !timeline && !self.crop_reviewed(true) {
                    self.status =
                        "Preview manual framing for the single selected clip before export.".into();
                    return Task::none();
                }
                let style = self.render_style;
                let audio = if self.normalize_audio {
                    media::AudioMode::Normalize
                } else {
                    media::AudioMode::Original
                };
                self.export_pending = Some(destination.clone());
                self.busy = true;
                self.status = if timeline {
                    "Writing editable timeline…"
                } else {
                    "Exporting selects…"
                }
                .into();
                return background(
                    move || {
                        let mut project = saved.ok_or("Open the original footage first.")?;
                        if project.source != source {
                            return Err("Relink the original before export.".into());
                        }
                        project.verify_preview_source()?;
                        project.replace_selects(selects)?;
                        project.replace_words(words)?;
                        if timeline {
                            project.verify_source()?;
                            export_timeline(&project, &destination)
                        } else {
                            package::export_styled(
                                &project,
                                &destination,
                                captions.as_deref(),
                                audio,
                                style,
                            )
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
                    if self.dirty || self.has_select_draft() {
                        self.discard = Some(Discard::Close(id));
                    } else {
                        return iced::window::close(id);
                    }
                }
            }
            Message::Preview if self.busy => {}
            Message::Preview => {
                self.style_proof = None;
                let Some((source, duration)) = self.loaded.clone() else {
                    return Task::none();
                };
                let Some(position) = seconds(&self.position).filter(|value| *value < duration)
                else {
                    self.status = "Enter a preview time within the recording.".into();
                    return Task::none();
                };
                let Some(project) = self.saved.clone() else {
                    return Task::none();
                };
                if project.source != source || source != std::path::Path::new(self.source.trim()) {
                    self.status = "Relink the original before preview.".into();
                    return Task::none();
                }
                self.busy = true;
                self.preview = None;
                self.status = "Reading frame…".into();
                return background(
                    move || {
                        project.verify_preview_source()?;
                        let frame = media::preview(&source, position)?;
                        project.verify_preview_source()?;
                        Ok(frame)
                    },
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
                if !self.crop_reviewed(false) {
                    self.status = "Preview this manual crop before exporting.".into();
                    return Task::none();
                }
                let style = self.render_style.resolved(true);
                let words = self.words.clone();
                let output = PathBuf::from(self.output.trim());
                let saved = self.saved.clone();
                self.export_pending = Some(output.clone());
                self.busy = true;
                let audio = if self.normalize_audio {
                    media::AudioMode::Normalize
                } else {
                    media::AudioMode::Original
                };
                self.status = "Exporting vertical MP4…".into();
                return background(
                    move || {
                        let project = saved.ok_or("Open the original footage first.")?;
                        project.verify_source()?;
                        media::ExportSource::open(&project.source)?
                            .export_styled(&output, start, end, style, &words, audio)?;
                        project.verify_source()
                    },
                    Message::Exported,
                );
            }
            Message::Exported(result) => {
                self.busy = false;
                let path = self.export_pending.take();
                match result {
                    Ok(()) => {
                        self.last_output = path
                            .and_then(|p| {
                                if p.is_dir() {
                                    Some(p)
                                } else {
                                    p.parent().map(PathBuf::from)
                                }
                            })
                            .filter(|p| p.is_dir());
                        self.status = "Export complete. Open output folder to review.".into();
                    }
                    Err(e) => self.status = e,
                }
            }
        }
        Task::none()
    }

    fn current_style_proof(&self) -> Option<StyleProof> {
        let project = self.saved.as_ref()?;
        let (source, duration) = self.loaded.as_ref()?;
        if source != &project.source || source != std::path::Path::new(self.source.trim()) {
            return None;
        }
        let start = seconds(&self.start)?;
        let end = seconds(&self.end)?;
        if start >= end
            || end > *duration
            || end - start > clipcaptionai_native::project::MAX_CLIP_MS
        {
            return None;
        }
        let vertical = if self.export_mode == ExportMode::Vertical {
            true
        } else {
            self.role == Role::Clip
        };
        Some(StyleProof {
            source: project.source_sha256.clone(),
            start,
            end,
            style: self.render_style.resolved(vertical),
            words_revision: self.word_revision,
        })
    }
    fn crop_reviewed(&self, package: bool) -> bool {
        if !self.render_style.manual() {
            return true;
        }
        let Some(proof) = self.current_style_proof() else {
            return false;
        };
        if self.style_proof.as_ref() != Some(&proof) {
            return false;
        }
        !package
            || (self.selects.len() == 1
                && self.selects[0].start_ms == proof.start
                && self.selects[0].end_ms == proof.end)
    }
    fn has_select_draft(&self) -> bool {
        let Some(saved) = self.selected.and_then(|i| self.selects.get(i)) else {
            return false;
        };
        self.current_select().is_none_or(|draft| {
            draft.start_ms != saved.start_ms
                || draft.end_ms != saved.end_ms
                || draft.label != saved.label
                || draft.role != saved.role
        })
    }
    fn refresh_nearby_addresses(&mut self) {
        match if_addrs::get_if_addrs() {
            Ok(interfaces) => {
                self.set_nearby_addresses(interfaces.into_iter().map(|interface| interface.ip()));
            }
            Err(error) => {
                self.nearby_addresses.clear();
                self.status = format!("Could not list local network addresses: {error}. Enter the desktop address manually.");
            }
        }
    }

    fn set_nearby_addresses(&mut self, addresses: impl IntoIterator<Item = std::net::IpAddr>) {
        use std::net::IpAddr;
        let mut local: Vec<_> = addresses
            .into_iter()
            .filter_map(|address| match address {
                IpAddr::V4(address) if address.is_private() => Some(address),
                _ => None,
            })
            .collect();
        local.sort_unstable();
        local.dedup();
        self.nearby_addresses = local
            .into_iter()
            .map(|address| address.to_string())
            .collect();
        if self.nearby_address.is_empty() && self.nearby_addresses.len() == 1 {
            self.nearby_address.clone_from(&self.nearby_addresses[0]);
        }
    }

    fn default_project_path(&self) -> String {
        self.saved
            .as_ref()
            .map(|p| {
                let stem = p.source.file_stem().unwrap_or_default().to_string_lossy();
                p.source
                    .with_file_name(format!("{stem}.clipcaptionai.json"))
                    .to_string_lossy()
                    .into_owned()
            })
            .unwrap_or_default()
    }
    fn default_output(&self) -> String {
        self.saved
            .as_ref()
            .map(|p| {
                let stem = p.source.file_stem().unwrap_or_default().to_string_lossy();
                let suffix = match self.export_mode {
                    ExportMode::Package => "-clips",
                    ExportMode::Resolve => "-timeline.otio",
                    ExportMode::Vertical => "-clip.mp4",
                };
                p.source
                    .with_file_name(format!("{stem}{suffix}"))
                    .to_string_lossy()
                    .into_owned()
            })
            .unwrap_or_default()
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
        view::render(self)
    }
}

/// Allocate a new immutable revision without filesystem writes or hashing.
/// The final atomic no-clobber publish still rejects races.
fn next_snapshot_path(path: &std::path::Path) -> Result<PathBuf, String> {
    if !clipcaptionai_native::analysis::is_local_path(path)
        || path
            .extension()
            .and_then(|v| v.to_str())
            .is_none_or(|v| !v.eq_ignore_ascii_case("json"))
    {
        return Err("Choose an absolute .json snapshot path.".into());
    }
    let parent = path.parent().ok_or("Choose a snapshot folder.")?;
    if !parent.is_dir() {
        return Err("Choose an existing folder for the new project snapshot.".into());
    }
    if path.symlink_metadata().is_err() {
        return Ok(path.to_owned());
    }
    let stem = path
        .file_stem()
        .and_then(|v| v.to_str())
        .ok_or("Invalid snapshot filename.")?;
    let (base, first) = stem
        .rsplit_once("-v")
        .and_then(|(base, n)| n.parse::<u32>().ok().map(|v| (base, v.saturating_add(1))))
        .unwrap_or((stem, 2));
    for n in first..first.saturating_add(1000) {
        let candidate = parent.join(format!("{base}-v{n:03}.json"));
        if candidate.symlink_metadata().is_err() {
            return Ok(candidate);
        }
    }
    Err("Too many revisions; choose a new project name.".into())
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
                iced::Event::Window(iced::window::Event::Resized(size)) => {
                    Some(Message::Resized(size))
                }
                _ => None,
            })
        })
        .theme(|_| iced::Theme::Dark)
        .window(iced::window::Settings {
            exit_on_close_request: false,
            size: iced::Size::new(1200.0, 800.0),
            min_size: Some(iced::Size::new(500.0, 460.0)),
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
    fn companion_suggests_only_private_ipv4_and_autoselects_unambiguous_address() {
        use std::net::IpAddr;
        let parse = |value: &str| value.parse::<IpAddr>().unwrap();
        let mut app = App::default();
        app.set_nearby_addresses(
            ["127.0.0.1", "169.254.1.4", "8.8.8.8", "::1"]
                .into_iter()
                .map(parse),
        );
        assert!(app.nearby_addresses.is_empty() && app.nearby_address.is_empty());
        app.set_nearby_addresses(
            ["192.168.1.8", "10.0.0.6", "10.0.0.6"]
                .into_iter()
                .map(parse),
        );
        assert_eq!(app.nearby_addresses, ["10.0.0.6", "192.168.1.8"]);
        assert!(app.nearby_address.is_empty());
        app.set_nearby_addresses(["192.168.1.8", "127.0.0.1"].into_iter().map(parse));
        assert_eq!(app.nearby_address, "192.168.1.8");
    }

    #[test]
    fn companion_qr_keeps_its_quiet_zone_and_disappears_on_stop() {
        let code = qrcode::QrCode::new(b"fixture pairing invitation").unwrap();
        let image = qr_handle(&code);
        let image::Handle::Rgba {
            width,
            height,
            pixels,
            ..
        } = &image
        else {
            panic!("expected RGBA QR image");
        };
        assert_eq!(width, height);
        let edge = *width as usize * 4;
        assert!(pixels[..edge * 24].iter().all(|&value| value == 255));
        assert_eq!(&pixels[edge * 24 + 24 * 4..][..4], &[0, 0, 0, 255]);
        let stop = Arc::new(AtomicBool::new(false));
        let mut app = App {
            nearby_stop: Some(stop.clone()),
            ..App::default()
        };
        let _ = app.update(Message::NearbyInvite(image.clone()));
        assert!(app.nearby_qr.is_some());
        let _ = app.update(Message::StopNearby);
        let _ = app.update(Message::NearbyInvite(image));
        assert!(stop.load(Ordering::Relaxed));
        assert!(app.nearby_qr.is_none());
    }

    #[test]
    fn companion_return_preserves_local_work_on_error_and_requires_save_on_success() {
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("source.mp4");
        std::fs::write(&source, b"source identity fixture").unwrap();
        let before = Select::new("Before".into(), Role::Clip, 0, 1000).unwrap();
        let mut project = Project::new(&source, vec![before.clone()]).unwrap();
        let mut app = App {
            selects: vec![before],
            busy: true,
            ..App::default()
        };
        let _ = app.update(Message::CompanionImported(Err("Stale return".into())));
        assert_eq!(app.selects[0].label, "Before");
        assert!(!app.dirty && !app.busy);

        let after = Select::new("After".into(), Role::Clip, 100, 900).unwrap();
        project.replace_selects(vec![after]).unwrap();
        let _ = app.update(Message::CompanionImported(Ok(project)));
        assert_eq!(app.selects[0].label, "After");
        assert!(app.dirty && !app.busy);
    }

    #[test]
    fn local_search_opens_context_draft_and_review_receipts_are_source_bound() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("search-fixture.mp4");
        let status = clipcaptionai_native::media_tools::command("ffmpeg")
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "color=black:s=160x90:r=25:d=4",
                "-c:v",
                "libx264",
                "-threads",
                "1",
                "-pix_fmt",
                "yuv420p",
            ])
            .arg(&file)
            .status()
            .unwrap();
        assert!(status.success());
        let source = file.canonicalize().unwrap();
        let project = Project::new(&source, Vec::new()).unwrap();
        let words = vec![
            Word {
                text: "context".into(),
                start_ms: 300,
                end_ms: 600,
                confidence: Some(0.9),
            },
            Word {
                text: "target".into(),
                start_ms: 1000,
                end_ms: 1400,
                confidence: Some(0.9),
            },
            Word {
                text: "reply".into(),
                start_ms: 1800,
                end_ms: 2200,
                confidence: Some(0.9),
            },
        ];
        let mut app = App {
            source: source.to_string_lossy().into_owned(),
            loaded: Some((source.clone(), 4000)),
            saved: Some(project.clone()),
            words,
            ..App::default()
        };
        let _ = app.update(Message::SearchQuery("target".into()));
        let _ = app.update(Message::SearchTranscript);
        assert_eq!(app.search_hits.len(), 1);
        assert_eq!(app.search_hits[0].start_ms, 1000);
        let _ = app.update(Message::OpenSearchHit(0));
        assert_eq!(seconds(&app.position), Some(1000));
        assert_eq!(seconds(&app.start), Some(0));
        assert_eq!(seconds(&app.end), Some(2900));
        assert!(app.selects.is_empty()); // review only, not auto accepted
        let _ = app.update(Message::Previewed(media::preview(&source, 1000)));
        let _ = app.update(Message::AddSelect);
        assert_eq!(app.selects.len(), 1);
        let key = acoustic_review::ReviewKey {
            source_sha256: project.source_sha256.clone(),
            source_bytes: std::fs::metadata(&source).unwrap().len(),
            duration_ms: 4000,
            tool_sha256: "b".repeat(64),
        };
        let data = ReviewData {
            key,
            frame_count: 0,
            waveform: vec![],
            reaction_hints: vec![],
        };
        let stop = Arc::new(AtomicBool::new(false));
        app.review_run = Some(ReviewRun {
            id: 7,
            source: project.source_sha256.clone(),
            stop: stop.clone(),
        });
        let _ = app.update(Message::AcousticReady(
            6,
            project.source_sha256.clone(),
            Ok(data.clone()),
        ));
        assert!(app.acoustic_review.is_none() && app.review_run.is_some());
        let _ = app.update(Message::CancelAcoustics);
        assert!(stop.load(Ordering::Relaxed));
        let _ = app.update(Message::AcousticReady(
            7,
            project.source_sha256.clone(),
            Ok(data.clone()),
        ));
        assert!(app.acoustic_review.is_none() && app.review_run.is_none());
        app.review_run = Some(ReviewRun {
            id: 8,
            source: project.source_sha256.clone(),
            stop: Arc::new(AtomicBool::new(false)),
        });
        let _ = app.update(Message::AcousticReady(8, project.source_sha256, Ok(data)));
        assert!(app.waveform_data().is_some());
        let _ = app.update(Message::Source("different.mp4".into()));
        assert!(app.waveform_data().is_none() && app.search_hits.is_empty());
    }
    #[test]
    fn revision_paths_never_replace_and_validate_before_source_hash() {
        let tmp = tempfile::tempdir().unwrap();
        let first = tmp.path().join("Project.json");
        assert_eq!(next_snapshot_path(&first).unwrap(), first);
        std::fs::write(&first, b"previous").unwrap();
        let second = next_snapshot_path(&first).unwrap();
        assert_eq!(second.file_name().unwrap(), "Project-v002.json");
        std::fs::write(&second, b"second").unwrap();
        assert_eq!(
            next_snapshot_path(&second).unwrap().file_name().unwrap(),
            "Project-v003.json"
        );
        assert!(next_snapshot_path(&tmp.path().join("missing").join("test.json")).is_err());
        assert_eq!(std::fs::read(&first).unwrap(), b"previous");
    }
    #[test]
    fn stale_indices_and_unapplied_range_edits_are_safe() {
        let mut app = App {
            loaded: Some((PathBuf::from("fixture.mp4"), 60_000)),
            start: "1".into(),
            end: "2".into(),
            label: "Clip".into(),
            ..App::default()
        };
        let _ = app.update(Message::AddSelect);
        assert_eq!(app.selected, Some(0));
        let _ = app.update(Message::End("2.5".into()));
        assert!(app.has_select_draft());
        let _ = app.update(Message::SaveProject);
        assert!(!app.busy);
        let _ = app.update(Message::RemoveSelect(0));
        let _ = app.update(Message::MoveUp(0));
        let _ = app.update(Message::EditSelect(999));
        let _ = app.update(Message::RemoveSelect(999));
        let _ = app.update(Message::MoveUp(999));
        let _ = app.update(Message::MoveDown(999));
        assert_eq!(app.selects.len(), 1);
        assert_eq!(app.selects[0].end_ms, 2000);
        let _ = app.update(Message::UpdateSelect);
        assert!(!app.has_select_draft());
        assert_eq!(app.selects[0].end_ms, 2500);
        assert_eq!(app.selected, Some(0));
    }

    #[test]
    fn explicit_feedback_labels_bound_proposal_and_trim_only() {
        let tmp = tempfile::tempdir().unwrap();
        let fixture = tmp.path().join("local.mp4");
        std::fs::write(&fixture, b"synthetic byte identity").unwrap();
        let project = Project::new(&fixture, Vec::new()).unwrap();
        let source = project.source.clone();
        let mut app = App {
            source: source.to_string_lossy().into_owned(),
            loaded: Some((source, 30_000)),
            saved: Some(project),
            ..App::default()
        };
        app.suggestions = vec![Suggestion {
            start_ms: 1000,
            end_ms: 5000,
            text: "Synthetic".into(),
            score: 1,
            reason: "Review".into(),
        }];
        app.refresh_suggestions();
        let _ = app.update(Message::FeedbackJudgment(Judgment::Good));
        assert!(app.saved.as_ref().unwrap().feedback.is_empty());
        let _ = app.update(Message::OpenSuggestion(0));
        assert!(app.saved.as_ref().unwrap().feedback.is_empty());
        // Finish the synthetic preview request without claiming a decoded frame.
        let _ = app.update(Message::Previewed(Err("Synthetic fixture".into())));
        app.start = time_text(1200);
        app.end = time_text(4700);
        let _ = app.update(Message::FeedbackJudgment(Judgment::NeedsTrim));
        assert!(app.dirty);
        let review = app
            .saved
            .as_ref()
            .unwrap()
            .feedback
            .get((1000, 5000))
            .unwrap();
        assert_eq!(review.edited, (1200, 4700));
        assert_eq!(review.judgment, Judgment::NeedsTrim);
        let _ = app.update(Message::FeedbackJudgment(Judgment::Good));
        assert_eq!(app.saved.as_ref().unwrap().feedback.len(), 1);
        let _ = app.update(Message::UnreviewedOnly(true));
        assert!(app.suggestion_order.is_empty());
        let _ = app.update(Message::ClearFeedback);
        assert_eq!(app.suggestion_order, vec![0]);
        let _ = app.update(Message::FeedbackJudgment(Judgment::Reject));
        let _ = app.update(Message::NewRange);
        let _ = app.update(Message::FeedbackJudgment(Judgment::Abstain));
        assert_eq!(
            app.saved
                .as_ref()
                .unwrap()
                .feedback
                .get((1000, 5000))
                .unwrap()
                .judgment,
            Judgment::Reject
        );
        assert!(app.selects.is_empty());
    }

    #[test]
    fn opening_review_moment_does_not_accept_it() {
        let mut app = App {
            loaded: Some((PathBuf::from("fixture.mp4"), 60_000)),
            source: "fixture.mp4".into(),
            ..App::default()
        };
        app.suggestions = vec![Suggestion {
            start_ms: 12000,
            end_ms: 22000,
            text: "Synthetic candidate".into(),
            score: 4,
            reason: "Review".into(),
        }];
        let _ = app.update(Message::OpenSuggestion(0));
        assert!(app.selects.is_empty());
        assert_eq!(app.start, "12.000");
        assert_eq!(app.role, Role::Aroll);
        let _ = app.update(Message::TrimEnd(21.5));
        let _ = app.update(Message::AddSelect);
        assert_eq!(app.selects.len(), 1);
        assert_eq!(app.selects[0].end_ms, 21500);
        // Existing accepted candidate is opened, not duplicated.
        let _ = app.update(Message::OpenSuggestion(0));
        assert_eq!(app.selects.len(), 1);
    }

    #[test]
    fn actual_workspace_layout_narrow_and_wide_without_window() {
        use iced::advanced::{layout, widget::Tree};
        let mut app = App {
            loaded: Some((PathBuf::from("fixture.mp4"), 7_200_000)),
            source: "fixture.mp4".into(),
            position: "120".into(),
            start: "120".into(),
            end: "145".into(),
            label: "Example".into(),
            trim_window: Some((100_000, 160_000)),
            ..App::default()
        };
        app.suggestions = (0..190)
            .map(|i| Suggestion {
                start_ms: i * 30_000,
                end_ms: i * 30_000 + 16000,
                text: "Example complete synthetic candidate.".into(),
                reason: "Review".into(),
                score: i as u32,
            })
            .collect();
        app.refresh_suggestions();
        app.words = vec![Word {
            text: "sample".into(),
            start_ms: 120_000,
            end_ms: 120_500,
            confidence: Some(0.9),
        }];
        app.selects = vec![Select::new("Clip".into(), Role::Clip, 120_000, 145_000).unwrap()];
        let renderer = iced::Renderer::new(iced::Font::DEFAULT, iced::Pixels(16.0));
        for size in [
            iced::Size::new(560.0, 600.0),
            iced::Size::new(1200.0, 800.0),
        ] {
            app.viewport = Some(size);
            for panel in Panel::ALL {
                app.panel = panel;
                let element = app.view();
                let widget = element.as_widget();
                let mut tree = Tree::new(widget);
                let node = widget.layout(
                    &mut tree,
                    &renderer,
                    &layout::Limits::new(iced::Size::ZERO, size),
                );
                let bounds = node.bounds();
                assert!(
                    bounds.width <= size.width + 0.01 && bounds.height <= size.height + 0.01,
                    "{:?} {:?} {:?}",
                    panel,
                    size,
                    bounds
                );
            }
        }
    }
    #[test]
    fn drop_waits_for_checks_then_queues_once_and_cancel_prevents_late_auto_analysis() {
        let tmp = tempfile::tempdir().unwrap();
        let source = tmp.path().join("fixture.mp4");
        let ok = clipcaptionai_native::media_tools::command("ffmpeg")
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
    fn podcast_mode_keeps_saved_clips_and_hides_overlap() {
        let words=(0..14).map(|i| Word { text: match i {0=>"What",1=>"did",2=>"you",3=>"learn?",4=>"Well",5=>"apples",6=>"grow",7=>"slowly",8=>"during",9=>"very",10=>"cold",11=>"weather",12=>"too",_=>"today."}.into(), start_ms:i*500,end_ms:i*500+350,confidence:None }).collect::<Vec<_>>();
        let mut app=App { loaded:Some((PathBuf::from("fixture.mp4"),9000)), words:words.clone(), ..App::default() };
        let _=app.update(Message::PodcastMode(true));
        assert_eq!(app.suggestions.len(),1);
        assert_eq!(app.suggestion_order.len(),1);
        app.selects.push(Select::new("Existing".into(),Role::Clip,0,7000).unwrap());
        app.refresh_suggestions();
        assert!(app.suggestion_order.is_empty());
        assert_eq!(app.words,words);
        assert_eq!(app.selects.len(),1);
        let _=app.update(Message::PodcastMode(false));
        assert!(!app.podcast_mode);
        assert_eq!(app.selects[0].label,"Existing");
        let _=app.update(Message::PodcastMode(true));
        app.reset_project();
        assert!(app.podcast_mode);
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
        let _ = app.update(Message::NewRange);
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
