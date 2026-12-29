use clipcaptionai_native::analysis::acoustic_review::{self, ReviewData, TranscriptHit};
use clipcaptionai_native::feedback::{Judgment, Review};
use clipcaptionai_native::playback::{PreviewAudio, ReviewSession};
use clipcaptionai_native::project::{Project, Role, Select, MAX_SELECTS};
use clipcaptionai_native::render_style::{Framing, RenderStyle};
use clipcaptionai_native::{
    analysis::{self, Analysis, Hardware, Model, Suggestion, Word},
    companion, media, package, parse_seconds as seconds,
};
use iced::widget::image;
mod dialogs;
mod finder;
mod jobs;
mod operator;
use jobs::{Jobs, Product};
mod transcript;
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
    // The editable field may be a future save target or a failed open.
    bound_snapshot: Option<PathBuf>,
    opening_snapshot: Option<PathBuf>,
    captions_path: String,
    companion_folder: String,
    companion_return: String,
    #[cfg(any(feature = "nearby", test))]
    nearby_address: String,
    #[cfg(any(feature = "nearby", test))]
    nearby_addresses: Vec<String>,
    nearby_stop: Option<Arc<AtomicBool>>,
    #[cfg(feature = "nearby")]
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
    // Keep an explicit choice even when the hardware probe finishes later.
    model_chosen: bool,
    gpu_chosen: bool,
    media_health: Option<Result<String, String>>,
    model: Model,
    decoder_path: String,
    model_path: String,
    cache_path: String,
    expected_decoder_sha256: Option<String>,
    pending_close: Option<iced::window::Id>,
    setup_stop: Option<Arc<AtomicBool>>,
    jobs: Jobs,
    frame_at: Option<u64>,
    draft_edited: bool,
    draft_return: Option<usize>,
    transcript_width: Option<u16>,
    // Per-session seconds on either side of a cut. None keeps the review defaults.
    transcript_context: Option<u8>,
    transcript_focus: bool,
    review_session: Option<Arc<ReviewSession>>,
    preview_audio: PreviewAudio,
    trim_window: Option<(u64, u64)>,
    gpu: bool,
    words: Vec<Word>,
    suggestions: Vec<Suggestion>,
    finder: finder::Finder,
    progress: operator::Progress,
    suggestion_order: Vec<usize>,
    suggestion_page: usize,
    active_feedback: Option<(String, (u64, u64))>,
    chronological: bool,
    podcast_mode: bool,
    tight_questions: bool,
    seam_flags: Vec<analysis::SeamFlag>,
    review_seams: bool,
    show_word_details: bool,
    analysis_stop: Option<Arc<AtomicBool>>,
    analysis_progress: Option<(usize, usize)>,
    auto_analyze: bool,
    import_frame_failed: bool,
    pending_open: Option<PathBuf>,
    hardware_checked: bool,
    opening: Option<OpenKind>,
    open_progress: Option<u8>,
    word_selected: Option<usize>,
    word_draft: String,
    word_start: String,
    word_end: String,
    panel: Panel,
    viewport: Option<iced::Size>,
    export_mode: ExportMode,
    normalize_audio: bool,
    named_files: bool,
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
    ScanLaughter,
    IncludeWeak(bool),
    AudioProgress(u64, u64),
    AudioScanned(u64, String, Result<Vec<analysis::laughter::Cue>, String>),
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
    NamedFiles(bool),
    Framing(Framing),
    FocusX(u8),
    FocusY(u8),
    BottomX(u8),
    BottomY(u8),
    StackZoom(u8),
    BurnCaptions(bool),
    PreviewStyled,
    JobProgress(u64, String),
    JobDone(u64, Result<Product, String>),
    CancelExport,
    PlaySeekable,
    PlayWord(usize),
    CheckEdge(jobs::Edge),
    TranscriptWidth(u16),
    TranscriptContext(Option<u8>),
    TranscriptFocus,
    DuplicateRange,
    CancelWord,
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
    ExportCompanion { nearby: bool },
    ImportCompanion,
    #[cfg(feature = "nearby")]
    NearbyAddress(String),
    #[cfg(feature = "nearby")]
    RefreshNearbyAddresses,
    #[cfg(feature = "nearby")]
    StopNearby,
    #[cfg(feature = "nearby")]
    NearbyInvite(image::Handle),
    #[cfg(feature = "nearby")]
    NearbyFinished(Result<(Project, PathBuf), String>),
    CompanionImported(Result<Project, String>),
    ExportPackage,
    ExportRevision,
    ExportTimeline,
    Saved(Result<(Project, PathBuf), String>),
    OpenProgress(u8),
    Reopened(
        OpenKind,
        Result<(Project, Result<Arc<ReviewSession>, String>), String>,
    ),
    Preview,
    PlayRange(bool),
    PreviewAudio(PreviewAudio),
    CancelPlayback,
    Export,
    Exported(Result<(), String>),
    HardwareDetected(Result<(Hardware, Model, Option<PathBuf>), String>),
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
    Audition(finder::Item, finder::Action),
    MarkSession(finder::Item, finder::MarkTarget, Option<finder::SessionMark>),
    MomentMode(finder::Mode),
    FinderPage(usize),
    PicksLoaded(Result<Vec<analysis::review_list::Pick>, String>),
    Rate(operator::Aim, Option<Judgment>),
    ProgressLoaded(u64, Result<Arc<clipcaptionai_native::feedback::operator::Book>, String>),
    ReviewSaved(Result<operator::Change, String>),
    Reason(operator::Reason),
    AutoNext(bool),
    UndoReview,
    ResumeReview,
    ReloadReviews,
    ReviewFilter(finder::ReviewFilter),
    NextUnreviewed,
    ExportFeedback,
    FeedbackExported(Result<PathBuf, String>),
    SuggestionPage(usize),
    Chronological(bool),
    PodcastMode(bool),
    FullExchanges(bool),
    ReviewSeams(bool),
    ShowWordDetails(bool),
    EditWord(usize),
    InAtWord(usize),
    OutAtWord(usize),
    PreviewWord(usize),
    WordDraft(String),
    WordStart(String),
    WordEnd(String),
    CommitWord,
    SplitWord,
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

#[cfg(feature = "nearby")]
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
        let tight_questions = self.tight_questions;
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
        self.jobs.supersede();
        *self = Self {
            jobs: std::mem::take(&mut self.jobs),
            hardware,
            hardware_checked,
            model_chosen: self.model_chosen,
            gpu_chosen: self.gpu_chosen,
            viewport,
            podcast_mode,
            tight_questions,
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
    fn new_range_role(&self) -> Role {
        if self.podcast_mode && !self.tight_questions { Role::Aroll } else { Role::Clip }
    }

    fn rebuild_moments(&mut self) {
        let Some((_, duration)) = self.loaded.as_ref() else { return; };
        self.finder.dialogues.clear();
        self.suggestions = if self.podcast_mode {
            let saved = self.selects.iter().map(|c| (c.start_ms, c.end_ms)).collect::<Vec<_>>();
            analysis::podcast::review_exchanges(&self.words, *duration, &saved, !self.tight_questions)
                .into_iter().map(|(s, d)| {
                    self.finder.dialogues.insert((s.start_ms, s.end_ms), d);
                    s
                }).collect()
        } else {
            analysis::suggest(&self.words, *duration)
        };
        self.rebuild_discovery();
    }
    fn refresh_suggestions(&mut self) {
        let mut order = analysis::suggestion_order(&self.suggestions, self.chronological);
        if self.finder.scanned && !self.chronological {
            // Strong pulse runs break equal text scores only. Keep the same
            // proposed boundaries, IDs, feedback and manual review choices.
            order.sort_by_cached_key(|&i| {
                let s = &self.suggestions[i];
                (std::cmp::Reverse(s.score), self.priority_cue(s.start_ms, s.end_ms).is_none())
            });
        }
        order.retain(|&i| self.visible_proposal(&self.suggestions[i]));
        self.suggestion_order = order;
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
        analysis::local_file(decoder) && analysis::local_file(model)
    }
    fn cancel_review(&mut self) {
        if let Some(run) = &self.review_run {
            run.stop.store(true, Ordering::Relaxed);
        }
        self.active_feedback = None;
        self.finder.active_extra = None;
        self.finder.events.clear();
        self.finder.scenes.clear();
        self.finder.scanned = false;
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
        self.finder.active_extra = None;
        self.selected = None;
        self.start = time_text(start);
        self.end = time_text(end);
        self.position = time_text(at);
        self.label = label;
        self.role = self.new_range_role();
        self.draft_return = None;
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
            && (self.preview.is_some() || self.import_frame_failed)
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
                format!("Footage queued. {} No automatic downloads.", self.setup().file_summary())
            } else {
                "Footage queued. Waiting for local hardware and media-tool checks.".into()
            };
        }
        Task::none()
    }
    fn update(&mut self, message: Message) -> Task<Message> {
        let task = self.apply_message(message);
        // A styled still must never be displayed for a different export recipe.
        // This also covers early returns from range, caption and mode edits.
        if self.style_proof.is_some() && self.style_proof != self.current_style_proof() {
            self.preview = None;
            self.frame_at = None;
            self.style_proof = None;
        }
        task
    }
    fn apply_message(&mut self, message: Message) -> Task<Message> {
        if !self.busy && self.selected.is_none() && matches!(message,
            Message::Start(_) | Message::End(_) | Message::Label(_) | Message::Role(_)
            | Message::TrimStart(_) | Message::TrimEnd(_))
        {
            self.draft_edited = true;
            self.auto_analyze = false;
        }
        if self.jobs.export.is_some() && matches!(message,
            Message::Reset | Message::ReopenProject | Message::ReopenConfirmed | Message::Relink
            | Message::Source(_) | Message::ExportCompanion { .. } | Message::ImportCompanion
            | Message::Browse(dialogs::Kind::Project | dialogs::Kind::Relink))
        {
            self.status = "Finish or cancel the active export before changing projects.".into();
            return Task::none();
        }
        match message {
            Message::Browse(dialogs::Kind::Relink) if self.has_select_draft() || self.caption_draft() => {
                self.status = "Apply or discard edits before relinking.".into();
            }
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
                let digest = self.saved.as_ref().map(|p| p.source_sha256.clone());
                return background(
                    move || {
                        let picked = dialogs::choose(kind, &suggestion)?;
                        if let (dialogs::Kind::PreviousPackage, Some(folder)) = (kind, &picked) {
                            dialogs::check_previous_package(
                                folder, digest.as_deref().ok_or("Open the recording first.")?,
                            )?;
                        }
                        Ok(picked)
                    },
                    move |r| Message::Picked(kind, r),
                );
            }
            Message::Browse(_) => {}
            Message::Picked(kind, result) => {
                self.busy = false;
                match result {
                    Ok(Some(path)) => match kind {
                        dialogs::Kind::LocalSetup => {
                            if let Some(setup) = analysis::load_setup_at(&path)
                                .filter(|s| s.decoder.is_file() && s.model.is_file())
                            {
                                self.auto_analyze = false;
                                self.decoder_path = setup.decoder.to_string_lossy().into_owned();
                                self.model_path = setup.model.to_string_lossy().into_owned();
                                self.model = setup.kind;
                                self.gpu = setup.gpu;
                                self.cache_path = setup.cache.to_string_lossy().into_owned();
                                self.expected_decoder_sha256 = setup.expected_decoder_sha256;
                                self.status = "Local setup loaded for this session. Check the paths, then drop a video or use Analyze / resume in Moments.".into();
                            } else {
                                self.status = "Choose your own whisper-setup.json with an available local decoder and supported model.".into();
                            }
                        }
                        dialogs::Kind::ReviewList => return self.read_picks(path),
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
                        dialogs::Kind::PreviousPackage => {
                            self.output = path.to_string_lossy().into_owned();
                            self.status = "Previous package selected. The revision will go beside it.".into();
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
            Message::IncludeWeak(value) => {
                if self.finder.scanned {
                    self.finder.include_weak = value;
                    if let Some((_, duration)) = &self.loaded {
                        self.finder.scenes = self.reaction_scenes(*duration);
                        if matches!(self.finder.active_extra, Some(finder::Item::Reaction(_))) {
                            self.finder.active_extra = None;
                        }
                        self.finder.page = 0;
                    }
                }
            }
            Message::ScanLaughter => return self.scan_laughter(),
            Message::AudioProgress(id, ms) => {
                if self.finder.scanning && self.review_run.as_ref().is_some_and(|r| r.id == id) {
                    self.finder.progress = self.finder.progress.max(ms);
                }
            }
            Message::AudioScanned(id, sha, result) => return self.receive_laughter(id, sha, result),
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
                    // Give the reviewer time to hear what preceded the change.
                    // Keep the cursor on the event and the range editable.
                    let start = h.start_ms.min(h.event_ms).saturating_sub(8_000);
                    let end = h.end_ms.max(h.event_ms).saturating_add(3_000).min(duration);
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
                #[cfg(feature = "nearby")]
                if panel == Panel::Companion && !self.busy {
                    self.refresh_nearby_addresses();
                }
                return finder::top();
            }
            Message::Resized(size) => self.viewport = Some(size),
            Message::NormalizeAudio(value) if !self.busy => self.normalize_audio = value,
            Message::NormalizeAudio(_) => {}
            Message::NamedFiles(value) if !self.busy => self.named_files = value,
            Message::NamedFiles(_) => {}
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
            Message::JobProgress(id, phase) => self.jobs.progress(id, phase),
            Message::JobDone(id, result) => return self.finish_job(id, result),
            Message::CancelExport => {
                if let Some(job) = &self.jobs.export {
                    job.cancel();
                }
            }
            Message::CancelPlayback => {
                if let Some(job) = &self.jobs.preview {
                    job.cancel();
                }
            }
            Message::Preview | Message::PreviewStyled => {
                if !self.busy {
                    return self.request_frame(matches!(message, Message::PreviewStyled));
                }
            }
            Message::PlayRange(_) | Message::PlaySeekable | Message::PlayWord(_) => {
                if !self.busy {
                    return self.start_play(message);
                }
            }
            Message::CheckEdge(edge) => {
                if !self.busy {
                    if let Some((a,b)) = self.edge_bounds(edge) {
                        return self.play_context(a,b);
                    }
                    self.status = "Choose a valid range before checking the cut.".into();
                }
            }
            Message::TranscriptWidth(width) => self.transcript_width = Some(width.clamp(35, 65)),
            Message::TranscriptContext(choice) => {
                if matches!(choice, None | Some(4 | 8 | 15 | 30)) {
                    self.transcript_context = choice;
                }
            }
            Message::TranscriptFocus => self.transcript_focus = !self.transcript_focus,
            Message::ExportMode(mode) => {
                if self.export_mode != mode {
                    self.export_mode = mode;
                    self.output = self.default_output();
                }
            }
            Message::NewRange | Message::DuplicateRange if !self.busy => {
                self.auto_analyze = false;
                let Some((_, duration)) = self.loaded.as_ref() else {
                    return Task::none();
                };
                if self.selected.is_none() && self.draft_edited {
                    self.status = "Add or discard the current draft first.".into();
                    return Task::none();
                }
                let duplicate = matches!(message, Message::DuplicateRange);
                let edited = self.has_select_draft();
                if duplicate && self.selected.is_none() {
                    return Task::none();
                }
                self.draft_return = self.selected.take();
                self.active_feedback = None;
                self.finder.active_extra = None;
                self.draft_edited = duplicate || edited;
                if duplicate || edited {
                    // Detach the fields without writing back to the saved select.
                    if !edited {
                        let name = format!("{} copy", self.label);
                        self.label = if name.len() <= 256 { name } else {
                            format!("Clip {} copy", self.selects.len() + 1)
                        };
                    }
                    self.status = "New draft from these fields. The original stays unchanged.".into();
                } else {
                    let start = seconds(&self.position).filter(|&p| p < *duration)
                        .or_else(|| seconds(&self.start).filter(|&p| p < *duration)).unwrap_or(0);
                    self.start = time_text(start);
                    self.end = time_text((start + 30_000).min(*duration));
                    self.position = self.start.clone();
                    self.label = format!("Clip {}", self.selects.len() + 1);
                    self.role = self.new_range_role();
                    self.status = "New draft at cursor. Adjust the times and role, then add it.".into();
                }
                self.mark_trim_window();
            }
            Message::RevertRange if !self.busy => {
                self.jobs.supersede();
                self.draft_edited = false;
                let target = self.selected.or(self.draft_return.take());
                if let Some((index, saved)) = target.and_then(|i| self.selects.get(i).map(|s| (i, s))) {
                    self.selected = Some(index);
                    self.start = time_text(saved.start_ms);
                    self.end = time_text(saved.end_ms);
                    self.label.clone_from(&saved.label);
                    self.role = saved.role;
                } else {
                    self.selected = None;
                    self.start = "0.000".into();
                    self.end = time_text(self.loaded.as_ref().map_or(0, |(_, d)| (*d).min(30_000)));
                    self.role = self.new_range_role();
                    self.label = format!("Clip {}", self.selects.len() + 1);
                    self.active_feedback = None;
                    self.finder.active_extra = None;
                }
                self.position = self.start.clone();
                self.mark_trim_window();
                // Revert is a state change. Decoding a different frame is opt-in.
                self.status = "Range restored. Use Frame to refresh the still.".into();
            }
            Message::NewRange | Message::DuplicateRange | Message::RevertRange => {}
            Message::MediaTools(result) => {
                self.media_health = Some(result);
                return self.maybe_auto_analyze();
            }
            Message::RecheckMedia => return background(crate::doctor::check, Message::MediaTools),
            Message::HardwareDetected(result) => {
                self.hardware_checked = true;
                if let Ok((h, model, path)) = result {
                    if !self.model_chosen && self.model_path.is_empty() {
                        self.model = model;
                        if !self.gpu_chosen {
                            self.gpu = model == Model::Turbo;
                        }
                        if let Some(path) = path {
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
            Message::ModelPath(path) => {
                self.model_chosen = true;
                self.model_path = path;
            }
            Message::CachePath(path) => self.cache_path = path,
            Message::ProvisionRecommended if !self.busy => {
                self.model_chosen = true;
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
                    return self.update(Message::CloseRequested(id));
                } else if success {
                    return self.maybe_auto_analyze();
                }
            }
            Message::ProvisionRuntime if !self.busy => {
                self.gpu_chosen = true;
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
                    return self.update(Message::CloseRequested(id));
                } else if success {
                    return self.maybe_auto_analyze();
                }
            }
            Message::ProvisionModel if !self.busy => {
                self.model_chosen = true;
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
                    return self.update(Message::CloseRequested(id));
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
                    return self.update(Message::CloseRequested(id));
                } else if success {
                    return self.maybe_auto_analyze();
                }
            }
            Message::CloseRequested(id) => {
                if self.jobs.running() {
                    self.jobs.stop_all();
                    self.pending_close = Some(id);
                    self.status = "Stopping media work before closing.".into();
                    return Task::none();
                }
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
                    .or(self.nearby_stop.as_ref())
                {
                    stop.store(true, Ordering::Relaxed);
                    self.pending_close = Some(id);
                    self.status = "Stopping local work before closing.".into();
                } else if self.busy {
                    self.status = "Wait for the current local operation before closing.".into();
                } else if self.dirty || self.has_select_draft() || self.caption_draft() {
                    self.discard = Some(Discard::Close(id));
                } else {
                    return iced::window::close(id);
                }
            }
            Message::Model(model) if !self.busy => {
                self.model_chosen = true;
                if self.model != model || self.model_path.trim().is_empty() {
                    self.model_path = analysis::discover_model(model)
                        .map(|p| p.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    self.model = model;
                }
                if !self.gpu_chosen {
                    self.gpu = model == Model::Turbo;
                }
            }
            Message::UseGpu(value) if !self.busy => {
                self.gpu_chosen = true;
                self.gpu = value;
            }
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
                    self.status = self.setup().file_summary();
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
                self.progress.pending_model = Some(setup.kind.sha256());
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
                let model = self.progress.pending_model.take();
                let mut restore = Task::none();
                match result {
                    Ok(analysis) => {
                        self.words = analysis.words;
                        restore = self.load_progress(model, false);
                        self.word_revision = self.word_revision.wrapping_add(1);
                        self.search_hits.clear();
                        self.search_binding = None;
                        self.search_page = 0;
                        self.suggestions = analysis.suggestions;
                        if self.podcast_mode { self.rebuild_moments(); } else { self.rebuild_discovery(); }
                        self.panel = Panel::Moments;
                        self.seam_flags = analysis::seam_flags(&self.words);
                        self.dirty = true;
                        self.status=format!("{} editable timed words, {} review suggestions; {} of {} chunks resumed from cache.",self.words.len(),self.suggestions.len(),analysis.resumed,analysis.chunks);
                    }
                    Err(error) => self.status = error,
                }
                if let Some(id) = self.pending_close.take() {
                    return self.update(Message::CloseRequested(id));
                }
                return restore;
            }
            Message::Audition(item, action) => return self.audition(item, action),
            Message::MarkSession(item, target, mark) => self.set_session_mark(item, target, mark),
            Message::MomentMode(mode) => {
                self.finder.mode = mode;
                self.finder.page = 0;
                self.suggestion_page = 0;
                return finder::top();
            }
            Message::PicksLoaded(result) => {
                self.busy = false;
                match result {
                    Ok(picks) => {
                        self.finder.picks = picks;
                        self.finder.active_extra = None;
                        self.status = "Local listening list opened. Your clips are unchanged.".into();
                        self.panel = Panel::Moments;
                        return self.update(Message::MomentMode(finder::Mode::Picks));
                    }
                    Err(e) => self.status = e,
                }
            }
            Message::FinderPage(page) => {
                self.finder.page = page;
                return finder::top();
            }
            Message::SuggestionPage(page) => {
                self.suggestion_page = page;
                return finder::top();
            }
            Message::Chronological(value) => {
                self.chronological = value;
                self.refresh_suggestions();
            }
            Message::FullExchanges(full) if !self.busy => {
                self.tight_questions = !full;
                return self.update(Message::PodcastMode(true));
            }
            Message::FullExchanges(_) => {}
            Message::PodcastMode(value) if !self.busy => {
                self.podcast_mode = value;
                if self.selected.is_none() && !self.draft_edited && self.current_item().is_none() {
                    self.role = self.new_range_role();
                }
                self.finder.mode = if value { finder::Mode::All } else { finder::Mode::Discover };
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
            }
            Message::ShowWordDetails(value) => self.show_word_details = value,
            Message::OpenSuggestion(index) if !self.busy => {
                if self.load_item(finder::Item::Candidate(index)) {
                    return self.update(Message::Preview);
                }
            }
            Message::ProgressLoaded(id, data) => self.accept_progress(id, data),
            Message::ReviewSaved(result) => return self.finish_review(result),
            Message::Rate(aim, judgment) => return self.commit_review(Some((aim, judgment))),
            Message::UndoReview => return self.commit_review(None),
            Message::ResumeReview => return self.resume_review(),
            Message::Reason(reason) => self.progress.reason = reason.key(),
            Message::AutoNext(advance) => self.progress.stay = !advance,
            Message::ReloadReviews => {
                if !self.busy {
                    return self.load_progress(self.progress.model, true);
                }
            }
            Message::ReviewFilter(filter) if !self.busy => {
                self.finder.filter = filter;
                self.finder.page = 0;
                self.refresh_suggestions();
                return finder::top();
            }
            Message::NextUnreviewed if !self.busy => {
                if let Some((_, index)) = self.next_unreviewed() {
                    return self.audition(finder::Item::Candidate(index), finder::Action::Context);
                }
                self.status = "No other unrated proposals.".into();
            }
            Message::ExportFeedback if !self.busy => {
                let (Some(project), Some(book)) = (&self.saved, self.progress.book.clone()) else {
                    return Task::none();
                };
                let project = project.preview_identity();
                if book.reviews.is_empty() {
                    return Task::none();
                }
                if self.loaded.as_ref().is_none_or(|(path, _)| {
                    path != &project.source || path != std::path::Path::new(self.source.trim())
                }) {
                    self.status = "Relink the current source before exporting feedback.".into();
                    return Task::none();
                }
                self.busy = true;
                return background(
                    move || {
                        project.verify_preview_source()?;
                        // Keep this export in the same local data area. A project
                        // directory may be synced or shared with a collaborator.
                        let folder = operator::local_root()?.join("exports");
                        std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
                        let path = next_snapshot_path(&folder.join(format!(
                            "reviews-{}.json", &project.source_sha256[..12]
                        )))?;
                        book.export(&path)?;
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
            Message::ReviewFilter(_)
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
            Message::InAtWord(i) | Message::OutAtWord(i) => {
                if self.busy { return Task::none(); }
                if self.caption_draft() {
                    self.status = "Apply or cancel the word edit before setting an edge.".into();
                    return Task::none();
                }
                let (Some(word), Some((_, duration)), Some((a,b))) =
                    (self.words.get(i), &self.loaded, self.feedback_range()) else {
                        self.status = "Choose a valid clip range first.".into();
                        return Task::none();
                    };
                let opening = matches!(message, Message::InAtWord(_));
                let (start, end) = if opening { (word.start_ms,b) } else { (a,word.end_ms) };
                if start >= end || end > *duration || end-start > clipcaptionai_native::project::MAX_CLIP_MS {
                    self.status = "That word would reverse the range or exceed three minutes.".into();
                    return Task::none();
                }
                let command = if opening {
                    Message::TrimStart(start as f64 / 1000.0)
                } else {
                    Message::TrimEnd(end as f64 / 1000.0)
                };
                let task = self.update(command);
                self.mark_trim_window();
                self.status = "Draft edge set from transcript timing. Listen across the cut before applying.".into();
                return task;
            }
            Message::CancelWord => self.word_selected = None,
            Message::EditWord(index) => {
                if self.caption_draft() {
                    self.status = "Apply or cancel the pending word edit first.".into();
                    return Task::none();
                }
                if let Some(w) = self.words.get(index) {
                    self.word_selected = Some(index);
                    self.word_draft = w.text.clone();
                    self.word_start = time_text(w.start_ms);
                    self.word_end = time_text(w.end_ms);
                    return iced::widget::scrollable::snap_to(
                        view::inspector_id(), iced::widget::scrollable::RelativeOffset::START,
                    );
                }
            }
            Message::WordDraft(value) => self.word_draft = value,
            Message::WordStart(value) => self.word_start = value,
            Message::WordEnd(value) => self.word_end = value,
            Message::CommitWord | Message::SplitWord if self.busy => {}
            Message::CommitWord | Message::SplitWord => {
                let split = matches!(message, Message::SplitWord);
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
                                if split {
                                    // Use only the explicitly edited interval. Whisper can
                                    // omit several words or roll them into a single token.
                                    let tokens: Vec<_> = edited.text.split_whitespace().collect();
                                    let count = tokens.len() as u64;
                                    if count < 2 || self.words.len() + tokens.len() - 1 > analysis::MAX_WORDS
                                        || end_ms - start_ms < count * 10 || end_ms > next
                                        || i.checked_sub(1).is_some_and(|p| self.words[p].end_ms > start_ms)
                                    {
                                        self.status = "Use at least two words and a non-overlapping range with at least 10 ms per word.".into();
                                        return Task::none();
                                    }
                                    let at = |n: usize| start_ms + (end_ms - start_ms) * n as u64 / count;
                                    let replacements = tokens.into_iter().enumerate().map(|(n, text)| Word {
                                        text: text.to_owned(), start_ms: at(n), end_ms: at(n + 1), confidence: None,
                                    });
                                    self.words.splice(i..=i, replacements);
                                } else {
                                    self.words[i] = edited;
                                }
                                self.word_revision = self.word_revision.wrapping_add(1);
                                self.search_hits.clear();
                                self.search_binding = None;
                                self.search_page = 0;
                                self.seam_flags = analysis::seam_flags(&self.words);
                                self.rebuild_moments();
                                self.dirty = true;
                                self.word_selected = None;
                                self.word_draft.clear();
                                self.status = if split {
                                    "Approximate word times applied. Play to check sync and save a new snapshot."
                                } else {
                                    "Caption corrected. Save a project snapshot to preserve the edit."
                                }.into();
                                return self.load_progress(self.progress.model, false);
                            }
                            Err(e) => self.status = e,
                        }
                    }
                }
            }
            Message::MoveDown(index) if !self.busy => {
                if index < self.selects.len().saturating_sub(1) && !self.has_select_draft() {
                    self.swap_clips(index, index + 1);
                }
            }
            Message::MoveDown(_) => {}
            Message::Source(_) | Message::Relink
                if self.has_select_draft() || self.caption_draft() =>
            {
                self.status = "Apply or discard edits before relinking.".into();
            }
            Message::Source(value) if !self.busy => {
                if self.source != value {
                    self.jobs.supersede();
                    self.cancel_review();
                    self.auto_analyze = false;
                    self.pending_open = None;
                }
                self.source = value;
                self.status.clear();
            }
            Message::Source(_) => {}
            Message::Dropped(path) if !self.busy => {
                if self.saved.is_some() && path.extension().is_some_and(|e| e.eq_ignore_ascii_case("json")) {
                    return self.read_picks(path);
                }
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
            Message::Reset if self.dirty || self.has_select_draft() || self.caption_draft() => {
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
            Message::AddSelect if self.selected.is_some() => {}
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
                if self.podcast_mode { self.rebuild_moments(); }
                self.draft_edited = false;
                self.draft_return = None;
                let action = if matches!(message, Message::AddSelect) { "added" } else { "updated" };
                self.status = format!("{} {action}. Save a snapshot to keep changes.", self.role);
            }
            Message::EditSelect(index) if !self.busy => {
                if self.has_select_draft() {
                    self.status = "Apply or revert clip changes first.".into();
                    return Task::none();
                }
                if self.select_existing(index) {
                    return self.update(Message::Preview);
                }
            }
            Message::EditSelect(_) => {}
            Message::RemoveSelect(index)
                if !self.busy && index < self.selects.len() && !self.has_select_draft() =>
            {
                self.selects.remove(index);
                if self.podcast_mode { self.rebuild_moments(); }
                self.dirty = true;
                for slot in [&mut self.selected, &mut self.draft_return] {
                    *slot = slot.and_then(|i| match i.cmp(&index) {
                        std::cmp::Ordering::Equal => None,
                        std::cmp::Ordering::Greater => Some(i - 1),
                        std::cmp::Ordering::Less => Some(i),
                    });
                }
            }
            Message::RemoveSelect(_) => {}
            Message::MoveUp(index)
                if !self.busy
                    && index > 0
                    && index < self.selects.len()
                    && !self.has_select_draft() =>
            {
                self.swap_clips(index, index - 1);
            }
            Message::MoveUp(_) => {}
            Message::SaveProject if self.busy => {}
            Message::SaveProject => {
                if self.has_select_draft() || self.caption_draft() {
                    self.status = "Apply or discard pending clip or word edits before saving.".into();
                    self.panel = if self.caption_draft() { Panel::Transcript } else { Panel::Clips };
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
                        self.bound_snapshot = Some(path.clone());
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
            Message::ReopenProject if self.dirty || self.has_select_draft() || self.caption_draft() => {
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
                self.jobs.supersede();
                self.cancel_review();
                let relink = matches!(message, Message::Relink);
                let kind = if relink {
                    OpenKind::Relink
                } else {
                    OpenKind::Reopen
                };
                self.opening_snapshot = (!relink).then(|| path.clone());
                self.opening = Some(kind);
                self.open_progress = None;
                self.busy = true;
                self.status = if relink {
                    "Verifying relinked footage…"
                } else {
                    "Opening project…"
                }
                .into();
                let (send, receive) = iced::futures::channel::mpsc::unbounded();
                let finished = background(
                    move || {
                        let mut project = if relink {
                            checked_project(saved, &replacement, selects, words)?
                        } else {
                            Project::open(&path)?
                        };
                        let info = if relink {
                            ReviewSession::open(&project)
                        } else {
                            let original = project.source.clone();
                            project
                                .relink_with_progress(&original, |percent| {
                                    let _ = send.unbounded_send(Message::OpenProgress(percent));
                                })
                                .and_then(|()| ReviewSession::open(&project))
                        };
                        Ok((project, info))
                    },
                    move |result| Message::Reopened(kind, result),
                );
                // The worker is already running. Drain its progress events
                // before completion so none can overwrite a later status.
                return Task::run(receive, |message| message).chain(finished);
            }
            Message::OpenProgress(percent) => {
                if matches!(self.opening, Some(OpenKind::Reopen | OpenKind::Import)) {
                    self.open_progress = Some(percent);
                    self.status = if percent == 100 {
                        "Recording verified. Reading media information...".into()
                    } else {
                        "Checking the full local recording (SHA-256)…".into()
                    };
                }
            }
            Message::Reopened(kind, result) => {
                if self.opening != Some(kind) {
                    return Task::none();
                }
                self.opening = None;
                let snapshot = self.opening_snapshot.take();
                self.open_progress = None;
                let relinked = kind == OpenKind::Relink;
                self.busy = false;
                match result {
                    Ok((project, info)) => {
                        self.preview_audio = PreviewAudio::Original;
                        self.import_frame_failed = false;
                        self.draft_edited = false;
                        self.draft_return = None;
                        self.label = "Clip 1".into();
                        self.role = self.new_range_role();
                        self.bound_snapshot = snapshot;
                        self.dirty = relinked;
                        self.selects = project.selects.clone();
                        self.words = project.words.clone();
                        self.word_revision = self.word_revision.wrapping_add(1);
                        self.search_hits.clear();
                        self.search_binding = None;
                        self.search_page = 0;
                        self.style_proof = None;
                        self.active_feedback = None;
                        self.finder.active_extra = None;
                        self.suggestions.clear();
                        self.finder = finder::Finder::default();
                        self.progress = operator::Progress::default();
                        if self.podcast_mode { self.finder.mode = finder::Mode::All; }
                        self.rebuild_discovery();
                        self.seam_flags = analysis::seam_flags(&self.words);
                        self.word_selected = None;
                        self.source = project.source.to_string_lossy().into_owned();
                        self.selected = None;
                        self.preview = None;
                        self.saved = Some(project);
                        self.frame_at = None;
                        self.last_output = None;
                        if !relinked {
                            self.captions_path.clear();
                            self.render_style = Default::default();
                            self.jobs.supersede();
                        }
                        if kind == OpenKind::Reopen {
                            self.output = self.default_output();
                        }
                        if kind == OpenKind::Import {
                            self.panel = Panel::Moments;
                            if self.project_path.trim().is_empty() {
                                self.project_path = self.default_project_path();
                            }
                            if self.output.trim().is_empty() {
                                self.output = self.default_output();
                            }
                        }
                        self.review_session = None;
                        match info {
                            Ok(session) => {
                                let duration = session.duration_ms();
                                self.review_session = Some(session);
                                self.loaded = Some((PathBuf::from(&self.source), duration));
                                if !self.words.is_empty() {
                                    self.rebuild_moments();
                                }
                                // ONLY an explicit new import may consume queued intent.
                                self.auto_analyze &= kind == OpenKind::Import
                                    && self.words.is_empty()
                                    && self.selects.is_empty();
                                if let Some(first) = self.selects.first() {
                                    self.selected = Some(0);
                                    self.role = first.role;
                                    self.label.clone_from(&first.label);
                                    self.start = time_text(first.start_ms);
                                    self.end = time_text(first.end_ms);
                                    self.position = self.start.clone();
                                } else {
                                    self.start = "0".into();
                                    self.end = time_text(duration.min(30_000));
                                    self.position = "0".into();
                                }
                                self.mark_trim_window();
                                self.status.clear();
                                let restore = self.load_progress(None, true);
                                return Task::batch([restore, self.update(Message::Preview)]);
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
            #[cfg(feature = "nearby")]
            Message::NearbyAddress(value) if !self.busy => self.nearby_address = value,
            #[cfg(feature = "nearby")]
            Message::NearbyAddress(_) => {}
            #[cfg(feature = "nearby")]
            Message::RefreshNearbyAddresses if !self.busy => self.refresh_nearby_addresses(),
            #[cfg(feature = "nearby")]
            Message::RefreshNearbyAddresses => {}

            #[cfg(feature = "nearby")]
            Message::StopNearby => {
                if let Some(stop) = &self.nearby_stop {
                    stop.store(true, Ordering::Relaxed);
                    self.nearby_qr = None;
                    self.status = "Stopping nearby transfer…".into();
                }
            }
            #[cfg(feature = "nearby")]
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
            #[cfg(feature = "nearby")]
            Message::NearbyFinished(result) => {
                self.nearby_stop = None;
                self.nearby_qr = None;
                self.busy = false;
                match result {
                    Ok((project, output)) => {
                        let _ = self.update(Message::CompanionImported(Ok(project)));
                        self.bound_snapshot = Some(output.clone());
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
            Message::ExportCompanion { .. } | Message::ImportCompanion
                if !self.busy =>
            {
                let Some((source, _)) = self.loaded.clone() else {
                    return Task::none();
                };
                if self.has_select_draft() || self.caption_draft() {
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
                #[cfg(not(feature = "nearby"))]
                if matches!(message, Message::ExportCompanion { nearby: true }) {
                    self.status = "Pairing requires the full desktop build.".into();
                    return Task::none();
                }
                #[cfg(feature = "nearby")]
                if matches!(message, Message::ExportCompanion { nearby: true }) {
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
                if matches!(message, Message::ExportCompanion { .. }) {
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
            Message::ExportCompanion { .. } | Message::ImportCompanion => {}
            Message::CompanionImported(result) => {
                self.busy = false;
                match result {
                    Ok(project) => {
                        self.selects = project.selects.clone();
                        self.words = project.words.clone();
                        self.saved = Some(project);
                        self.selected = None;
                        self.draft_return = None;
                        self.draft_edited = false;
                        self.active_feedback = None;
                        self.finder.active_extra = None;
                        self.word_selected = None;
                        self.word_revision = self.word_revision.wrapping_add(1);
                        self.search_hits.clear();
                        self.search_binding = None;
                        self.search_page = 0;
                        self.rebuild_moments();
                        self.seam_flags = analysis::seam_flags(&self.words);
                        self.dirty = true;
                        self.status =
                            "Companion edits applied. Review them and save a new project snapshot."
                                .into();
                        return self.load_progress(None, false);
                    }
                    Err(error) => self.status = error,
                }
            }
            Message::ExportRevision => {
                if self.selected.is_some() && self.export_mode == ExportMode::Package {
                    return self.launch_export(ExportMode::Package, self.selected);
                }
                self.status = "Select a clip and apply your edits before exporting a revision.".into();
            }
            Message::ExportPackage => return self.start_export(ExportMode::Package),
            Message::ExportTimeline => return self.start_export(ExportMode::Resolve),
            Message::Export => return self.start_export(ExportMode::Vertical),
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
                self.review_session = None;
                self.preview = None;
                let (send, receive) = iced::futures::channel::mpsc::unbounded();
                let finished = background(
                    move || {
                        let project = Project::new_with_progress(&source, Vec::new(), |percent| {
                            let _ = send.unbounded_send(Message::OpenProgress(percent));
                        })?;
                        let info = ReviewSession::open(&project);
                        Ok((project, info))
                    },
                    |result| Message::Reopened(OpenKind::Import, result),
                );
                return Task::run(receive, |m| m).chain(finished);
            }
            Message::Open => {}
            Message::PreviewAudio(value) => {
                if !self.busy {
                    self.preview_audio = value;
                }
            }
            Message::Exported(result) => {
                self.busy = false;
                let path = self.export_pending.take();
                match result {
                    Ok(()) => {
                        if let Some(path) = path {
                            self.record_output(path);
                        }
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
    fn swap_clips(&mut self, a: usize, b: usize) {
        self.selects.swap(a, b);
        self.dirty = true;
        for slot in [&mut self.selected, &mut self.draft_return] {
            *slot = slot.map(|i| if i == a { b } else if i == b { a } else { i });
        }
    }

    fn caption_draft(&self) -> bool {
        self.word_selected.and_then(|i| self.words.get(i)).is_some_and(|word| {
            self.word_draft.trim() != word.text
                || seconds(&self.word_start) != Some(word.start_ms)
                || seconds(&self.word_end) != Some(word.end_ms)
        })
    }

    fn has_select_draft(&self) -> bool {
        if self.selected.is_none() {
            return self.draft_edited;
        }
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
    #[cfg(feature = "nearby")]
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

    #[cfg(any(feature = "nearby", test))]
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

    #[cfg(test)]
    fn test_frame(&mut self, result: Result<Vec<u8>, String>) -> Task<Message> {
        let Some(job) = self.jobs.preview.as_ref() else { return Task::none() };
        let at = seconds(&self.position).unwrap();
        self.update(Message::JobDone(job.id, result.map(|bytes| Product::Frame(at, None, bytes))))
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
                    background(
                        || {
                            let h = analysis::hardware();
                            let (model, path) = analysis::first_run_model(h.recommended());
                            Ok((h, model, path))
                        },
                        Message::HardwareDetected,
                    ),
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
    fn previous_package_uses_exact_folder_and_keeps_old_path_on_error_or_cancel() {
        let tmp = tempfile::tempdir().unwrap();
        let folder = tmp.path().join("Prior export");
        std::fs::create_dir(&folder).unwrap();
        let digest = "a".repeat(64);
        let manifest = folder.join("selects.json");
        let kind = dialogs::Kind::PreviousPackage;
        let mut app = App { output: "keep".into(), ..App::default() };
        let error = dialogs::check_previous_package(&folder, &digest).unwrap_err();
        let _ = app.update(Message::Picked(kind, Err(error)));
        let _ = app.update(Message::Picked(kind, Ok(None)));
        assert_eq!(app.output, "keep");
        std::fs::write(&manifest, b"{}").unwrap();
        assert!(dialogs::check_previous_package(&folder, &digest).is_err());
        let data = serde_json::json!({
            "version": 1, "source_sha256": digest,
            "selects": [{"video": "004-clip.mp4", "start_ms": 50, "end_ms": 4000}]
        }).to_string();
        std::fs::write(&manifest, &data).unwrap();
        assert!(dialogs::check_previous_package(&folder, &"b".repeat(64)).is_err());
        dialogs::check_previous_package(&folder, &digest).unwrap();
        let _ = app.update(Message::Picked(kind, Ok(Some(folder.clone()))));
        assert_eq!(PathBuf::from(&app.output), folder);
        let next = package::next_revision_path(std::path::Path::new(&app.output), 3).unwrap();
        assert_eq!(next, tmp.path().join("Prior export-clip-004-v001"));
        assert!(!next.exists());
        assert_eq!(std::fs::read_to_string(manifest).unwrap(), data);
        assert_eq!(std::fs::read_dir(folder).unwrap().count(), 1);
    }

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
    #[cfg(feature = "nearby")]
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
        let _ = app.test_frame(media::preview(&source, 1000));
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
    fn acoustic_review_keeps_lead_in_and_never_accepts_a_clip() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("fixture.mp4");
        std::fs::write(&file, b"identity fixture").unwrap();
        let project = Project::new(&file, vec![]).unwrap();
        let hint = |start_ms, event_ms, end_ms| acoustic_review::ReactionHint {
            start_ms, event_ms, end_ms, strength: 10.0, observed_hits: 2,
        };
        let mut app = App {
            source: project.source.to_string_lossy().into_owned(),
            loaded: Some((project.source.clone(), 300_000)),
            acoustic_review: Some(ReviewData {
                key: acoustic_review::ReviewKey {
                    source_sha256: project.source_sha256.clone(),
                    source_bytes: std::fs::metadata(&file).unwrap().len(),
                    duration_ms: 300_000,
                    tool_sha256: "a".repeat(64),
                },
                frame_count: 0,
                waveform: vec![],
                reaction_hints: vec![
                    hint(287_232, 289_152, 291_328),
                    hint(0, 128, 256),
                    hint(299_500, 299_700, 299_900),
                ],
            }),
            saved: Some(project),
            ..App::default()
        };
        for (i, start, cursor, end) in [
            (0, 279_232, 289_152, 294_328),
            (1, 0, 128, 3_256),
            (2, 291_500, 299_700, 300_000),
        ] {
            let _ = app.update(Message::ReviewAcoustic(i));
            assert_eq!(seconds(&app.start), Some(start));
            assert_eq!(seconds(&app.position), Some(cursor));
            assert_eq!(seconds(&app.end), Some(end));
            assert!(app.selects.is_empty() && !app.dirty && app.active_feedback.is_none());
            let _ = app.test_frame(Err("No decoded frame".into()));
        }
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
    fn reopening_progress_clears_on_failure_and_ignores_late_messages() {
        let mut app = App {
            opening: Some(OpenKind::Reopen),
            busy: true,
            ..App::default()
        };
        let _ = app.update(Message::OpenProgress(47));
        assert_eq!(app.open_progress, Some(47));
        assert!(app.busy && app.status.contains("SHA-256"));
        let _ = app.update(Message::Reopened(OpenKind::Reopen, Err("Mismatch".into())));
        let _ = app.update(Message::OpenProgress(100));
        assert_eq!(app.status, "Mismatch");
        assert!(!app.busy && app.open_progress.is_none());
    }

    #[test]
    fn preview_modes_do_not_edit_clips_clocks_or_export_audio() {
        let mut app = App {
            position: "112".into(),
            start: "110".into(),
            end: "130".into(),
            selects: vec![Select::new("Keep".into(), Role::Clip, 110_000, 130_000).unwrap()],
            normalize_audio: true,
            ..App::default()
        };
        for mode in [PreviewAudio::Boost, PreviewAudio::Speech, PreviewAudio::Original] {
            let _ = app.update(Message::PreviewAudio(mode));
            assert_eq!(app.preview_audio, mode);
            assert!(app.normalize_audio && !app.dirty);
            assert_eq!((&*app.start, &*app.position, &*app.end), ("110", "112", "130"));
            assert_eq!((app.selects[0].start_ms, app.selects[0].end_ms), (110_000, 130_000));
        }
        app.busy = true;
        let _ = app.update(Message::PreviewAudio(PreviewAudio::Speech));
        assert_eq!(app.preview_audio, PreviewAudio::Original);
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
        assert_eq!(app.preview_audio, PreviewAudio::Original);
        let _ = app.update(Message::PreviewAudio(PreviewAudio::Boost));
        assert_eq!(app.preview_audio, PreviewAudio::Boost);
        let _ = app.update(Message::PreviewAudio(PreviewAudio::Speech));
        assert_eq!(app.preview_audio, PreviewAudio::Speech);
        assert!(!app.dirty && !app.normalize_audio);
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
            Ok((project.clone(), ReviewSession::open(&project))),
        ));
        assert!(app.saved.is_none()); // mismatched asynchronous result ignored
        let _ = app.update(Message::Reopened(
            OpenKind::Import,
            Ok((project.clone(), ReviewSession::open(&project))),
        ));
        assert_eq!(app.preview_audio, PreviewAudio::Original);
        let imported = app.review_session.clone().unwrap();
        let _ = app.test_frame(media::preview(&source, 0));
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
        let _ = app.update(Message::OpenProgress(100));
        assert_eq!(app.open_progress, Some(100));
        let _ = app.update(Message::Reopened(
            OpenKind::Reopen,
            Ok((project.clone(), ReviewSession::open(&project))),
        ));
        assert!(app.open_progress.is_none());
        assert!(!Arc::ptr_eq(&imported, app.review_session.as_ref().unwrap()));
        let _ = app.test_frame(media::preview(&source, 0));
        assert!(!app.auto_analyze && app.analysis_stop.is_none());
    }

    fn turbo_probe(model: Model, path: Option<PathBuf>) -> Message {
        let h = Hardware {
            logical_cpus: 8,
            ram_bytes: Some(32 << 30),
            gpu_vram_mib: Some(8192),
            cache_free_bytes: None,
        };
        Message::HardwareDetected(Ok((h, model, path)))
    }

    #[test]
    fn first_run_uses_offline_model_without_assuming_verification() {
        let tmp = tempfile::tempdir().unwrap();
        let model = tmp.path().join(Model::Base.filename());
        let decoder = tmp.path().join("whisper-cli");
        std::fs::write(&model, b"wrong digest").unwrap();
        std::fs::write(&decoder, b"never executed").unwrap();
        let mut app = App {
            decoder_path: decoder.to_string_lossy().into_owned(),
            ..App::default()
        };
        let _ = app.update(turbo_probe(Model::Base, Some(model.clone())));
        assert!(app.setup_ready() && !app.gpu && !app.busy);
        assert_eq!(app.model, Model::Base);
        assert_eq!(app.setup().model, model);
        assert!(app.setup().file_summary().contains("will check"));
        assert!(app.expected_decoder_sha256.is_none());
        assert!(app.setup_stop.is_none() && app.analysis_stop.is_none());
        let _ = app.update(Message::ModelPath(decoder.to_string_lossy().into_owned()));
        assert!(!app.setup().file_summary().contains(Model::Base.filename()));
        let _ = app.update(Message::ModelPath(String::new()));
        assert!(!app.setup_ready());
        assert!(app.setup().file_summary().contains("Decoder found"));
        let _ = app.update(Message::DecoderPath(String::new()));
        let _ = app.update(Message::ModelPath(model.to_string_lossy().into_owned()));
        assert!(app.setup().file_summary().contains("Choose a trusted"));
    }

    #[test]
    fn first_run_respects_manual_controls_during_probe_and_reset() {
        let mut app = App::default();
        let _ = app.update(Message::Model(Model::Base));
        let _ = app.update(Message::ModelPath(String::new()));
        app.reset_project();
        let _ = app.update(turbo_probe(Model::Turbo, Some("detected".into())));
        assert_eq!(app.model, Model::Base);
        assert!(app.model_path.is_empty() && !app.gpu);

        let mut app = App::default();
        let _ = app.update(Message::UseGpu(false));
        let _ = app.update(turbo_probe(Model::Turbo, Some("detected".into())));
        assert_eq!(app.model, Model::Turbo);
        assert_eq!(app.model_path, "detected");
        assert!(!app.gpu);
        let _ = app.update(Message::Model(Model::Turbo));
        assert!(!app.gpu);
    }

    #[test]
    fn first_run_preserves_stale_saved_paths_and_decoder_pin() {
        let mut app = App {
            model: Model::Small,
            model_path: "unavailable".into(),
            decoder_path: "saved".into(),
            expected_decoder_sha256: Some("a".repeat(64)),
            ..App::default()
        };
        let _ = app.update(turbo_probe(Model::Base, Some("replacement".into())));
        assert_eq!(app.model, Model::Small);
        assert_eq!(app.model_path, "unavailable");
        assert_eq!(app.decoder_path, "saved");
        assert_eq!(app.expected_decoder_sha256, Some("a".repeat(64)));
        assert!(!app.setup_ready());
        assert!(app.setup().file_summary().contains(Model::Small.filename()));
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
    fn save_target_and_failed_reopen_cannot_rename_revision_provenance() {
        let tmp = tempfile::tempdir().unwrap();
        let source = tmp.path().join("source.mp4");
        std::fs::write(&source, b"offline").unwrap();
        let mut app = App::default();
        let saved = Project::new(&source, Vec::new()).unwrap();
        let path = tmp.path().join("saved.json");
        let _ = app.update(Message::Saved(Ok((saved, path.clone()))));
        let _ = app.update(Message::ProjectPath("other.json".into()));
        let _ = app.update(Message::ReopenConfirmed);
        let _ = app.update(Message::Reopened(OpenKind::Reopen, Err("invalid".into())));
        assert_eq!(app.bound_snapshot.as_ref(), Some(&path));
        assert!(app.opening_snapshot.is_none());
        app.reset_project();
        assert!(app.bound_snapshot.is_none());
    }

    #[test]
    fn by_role_proof_expires_with_layout_or_range() {
        let tmp = tempfile::tempdir().unwrap();
        let source = tmp.path().join("source.mp4");
        std::fs::write(&source, b"offline").unwrap();
        let saved = Project::new(&source, Vec::new()).unwrap();
        let mut app = App {
            source: saved.source.to_string_lossy().into_owned(),
            loaded: Some((saved.source.clone(), 10000)),
            saved: Some(saved), start: "1".into(), end: "6".into(), role: Role::Aroll,
            ..App::default()
        };
        for change in [Message::ExportMode(ExportMode::Vertical), Message::End("5".into())] {
            app.style_proof = Some(app.current_style_proof().unwrap());
            app.preview = Some(image::Handle::from_bytes(vec![1]));
            app.frame_at = Some(1000);
            let _ = app.update(change);
            assert!(app.style_proof.is_none() && app.preview.is_none() && app.frame_at.is_none());
        }
    }

    #[test]
    fn reopening_cannot_carry_another_sources_subtitles_or_style() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("offline.mp4");
        std::fs::write(&file, b"offline fixture").unwrap();
        let saved = Project::new(&file, Vec::new()).unwrap();
        let mut app = App { opening: Some(OpenKind::Reopen),
            captions_path:"old.srt".into(), output:"old-folder".into(), last_output:Some(tmp.path().into()),
            ..App::default() };
        app.render_style.burn_captions = true;
        app.render_style.framing = Framing::StackedTwoGuest;
        let _=app.update(Message::Reopened(OpenKind::Reopen,Ok((saved,Err("missing".into())))));
        assert!(app.captions_path.is_empty() && app.last_output.is_none());
        assert!(!app.render_style.burn_captions && app.output!="old-folder");
        assert_eq!(app.render_style.framing,Framing::ByRole);
    }

    #[test]
    fn full_exchange_changes_default_framing_without_rewriting_manual_edits() {
        let mut app = App::default();
        let _ = app.update(Message::PodcastMode(true));
        assert_eq!(app.role, Role::Aroll);
        assert_eq!(app.render_style.resolved(false).framing, Framing::Source);
        app.render_style.framing = Framing::StackedTwoGuest;
        let _ = app.update(Message::Role(Role::Broll));
        let _ = app.update(Message::FullExchanges(false));
        assert_eq!(app.role, Role::Broll);
        assert_eq!(app.render_style.framing, Framing::StackedTwoGuest);
        app.reset_project();
        assert!(app.tight_questions);
        assert_eq!(app.new_range_role(), Role::Clip);
    }

    #[test]
    fn podcast_mode_keeps_saved_clips_and_hides_overlap() {
        let words=(0..14).map(|i| Word { text: match i {0=>"What",1=>"did",2=>"you",3=>"learn?",4=>"Well",5=>"apples",6=>"grow",7=>"slowly",8=>"during",9=>"very",10=>"cold",11=>"weather",12=>"too",_=>"today."}.into(), start_ms:i*500,end_ms:i*500+350,confidence:None }).collect::<Vec<_>>();
        let mut app=App { source:"fixture.mp4".into(), loaded:Some((PathBuf::from("fixture.mp4"),9000)), words:words.clone(), ..App::default() };
        let _=app.update(Message::PodcastMode(true));
        assert_eq!(app.suggestions.len(),1);
        assert_eq!(app.suggestion_order.len(),1);
        let item = finder::Item::Candidate(0);
        assert!(app.load_item(item));
        assert_eq!(app.listening_bounds(item, finder::Action::Context), Some((0,9000)));
        assert!(app.feedback_range().unwrap().1 < 9000);
        app.selects.push(Select::new("Existing".into(),Role::Clip,0,7000).unwrap());
        app.refresh_suggestions();
        assert!(app.suggestion_order.is_empty());
        assert!(app.timeline_candidates().is_empty());
        app.finder.mode = finder::Mode::Discover;
        assert!(app.review_order().is_empty() && app.timeline_candidates().is_empty());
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
        let _ = app.update(Message::ShowWordDetails(true));
        assert!(app.show_word_details && app.review_seams);
        let _ = app.update(Message::ShowWordDetails(false));
        assert!(app.review_seams && !app.show_word_details);
        assert_eq!(app.words, words);
    }
    #[test]
    fn transcript_edges_change_only_the_draft_and_reject_reversed_cuts() {
        let saved = Select::new("Existing".into(), Role::Clip, 3000, 8000).unwrap();
        let mut app = App {
            loaded: Some(("test.mp4".into(), 30000)),
            selects: vec![saved.clone()],
            words: vec![
                Word { start_ms: 1200, end_ms: 1780, text: "setup".into(), confidence: None },
                Word { start_ms: 10850, end_ms: 11230, text: "reply".into(), confidence: None },
            ],
            ..App::default()
        };
        app.select_existing(0);
        let _ = app.update(Message::InAtWord(1));
        assert_eq!(app.feedback_range(), Some((3000,8000)));
        let _ = app.update(Message::InAtWord(0));
        let _ = app.update(Message::OutAtWord(1));
        assert_eq!(app.feedback_range(), Some((1200,11230)));
        assert_eq!(app.selects.len(), 1);
        assert_eq!((app.selects[0].start_ms, app.selects[0].end_ms), (saved.start_ms,saved.end_ms));
        assert!(app.has_select_draft() && !app.dirty && app.jobs.preview.is_none());
    }

    #[test]
    fn phrase_repair_preserves_neighbors_and_refuses_overlap() {
        let mut app = App {
            loaded: Some(("fixture.mp4".into(), 4000)),
            words: (0..3).map(|n| Word {
                start_ms: n * 1000, end_ms: n * 1000 + 900,
                text: format!("w{n}"), confidence: Some(0.6),
            }).collect(),
            ..App::default()
        };
        let _ = app.update(Message::EditWord(1));
        let _ = app.update(Message::WordDraft("three missed words".into()));
        let _ = app.update(Message::WordEnd("2.2".into()));
        let _ = app.update(Message::SplitWord);
        assert_eq!(app.words.len(), 3);
        assert!(app.caption_draft() && !app.dirty);
        let _ = app.update(Message::WordEnd("1.9".into()));
        let _ = app.update(Message::SplitWord);
        assert_eq!(app.words.iter().map(|w| w.text.as_str()).collect::<Vec<_>>(),
            ["w0", "three", "missed", "words", "w2"]);
        assert_eq!(app.words[1].start_ms, 1000);
        assert_eq!(app.words[3].end_ms, 1900);
        assert_eq!(app.words[2].start_ms, 1300);
        assert!(app.words[2].confidence.is_none() && app.dirty && !app.caption_draft());
        analysis::validate_words(&app.words).unwrap();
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
