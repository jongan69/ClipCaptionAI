//! Keep the preview and export independent, including during cancellation.
use super::*;
use clipcaptionai_native::playback::PlaybackRange;
use std::collections::HashSet;

#[derive(Clone, Copy, Debug)]
pub(super) enum Edge {
    Opening,
    Ending,
    AcrossIn,
    AcrossOut,
    Exchange,
    Reaction(u64),
    ReactionScene(u64),
}

#[derive(Clone, Debug)]
pub(super) enum Product {
    Frame(u64, Option<StyleProof>, Vec<u8>),
    Played,
    Exported(PathBuf),
}

#[derive(Debug)]
pub(super) struct Job {
    pub id: u64,
    pub label: String,
    pub phase: String,
    stop: Arc<AtomicBool>,
}

impl Job {
    pub fn stopping(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    pub fn cancel(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

#[derive(Default)]
pub(super) struct Jobs {
    next_id: u64,
    pub preview: Option<Job>,
    pub export: Option<Job>,
    // Superseded workers are still draining their own child processes.
    pending: HashSet<u64>,
}

impl Jobs {
    pub fn running(&self) -> bool {
        !self.pending.is_empty()
    }

    pub fn supersede(&mut self) {
        if let Some(job) = self.preview.take() {
            job.cancel();
        }
    }

    pub fn stop_all(&self) {
        for job in self.preview.iter().chain(&self.export) {
            job.cancel();
        }
    }

    pub fn progress(&mut self, id: u64, phase: String) {
        if let Some(job) = self.preview.iter_mut().chain(&mut self.export)
            .find(|j| j.id == id && !j.stopping())
        {
            job.phase = phase;
        }
    }

    fn register(&mut self, export: bool, label: String, phase: &str) -> (u64, Arc<AtomicBool>) {
        let stop = Arc::new(AtomicBool::new(false));
        self.next_id = self.next_id.wrapping_add(1);
        let id = self.next_id;
        self.pending.insert(id);
        let job = Job { id, label, phase: phase.into(), stop: stop.clone() };
        if export {
            self.export = Some(job);
        } else {
            self.supersede();
            self.preview = Some(job);
        }
        (id, stop)
    }

    pub fn start(
        &mut self,
        export: bool,
        label: String,
        phase: &str,
        work: impl FnOnce(&AtomicBool, &mut dyn FnMut(String)) -> Result<Product, String> + Send + 'static,
    ) -> Task<Message> {
        if export && self.export.is_some() {
            return Task::none();
        }
        let (id, stop) = self.register(export, label, phase);
        let (send, receive) = iced::futures::channel::mpsc::unbounded();
        let finished = background(
            move || work(&stop, &mut |phase| {
                let _ = send.unbounded_send(Message::JobProgress(id, phase));
            }),
            move |result| Message::JobDone(id, result),
        );
        Task::run(receive, |message| message).chain(finished)
    }

    fn take(&mut self, id: u64) -> Option<(bool, Job)> {
        self.pending.remove(&id);
        for (export, slot) in [(false, &mut self.preview), (true, &mut self.export)] {
            if slot.as_ref().is_some_and(|j| j.id == id) {
                return slot.take().map(|job| (export, job));
            }
        }
        None
    }
}

impl App {
    pub(super) fn finish_job(&mut self, id: u64, result: Result<Product, String>) -> Task<Message> {
        let active = self.jobs.take(id);
        if !self.jobs.running() {
            if let Some(window) = self.pending_close.take() {
                return self.update(Message::CloseRequested(window));
            }
        }
        let Some((export, job)) = active else {
            return Task::none();
        };
        // A late stop cannot undo a completed no-clobber export commit.
        if !export && job.stopping() {
            self.auto_analyze = false;
            self.status = "Preview stopped.".into();
            return Task::none();
        }
        match result {
            Ok(Product::Exported(path)) => {
                self.status = format!("Export complete. Saved the edits from export start to {}", path.display());
                self.record_output(path);
            }
            Ok(Product::Played) => {}
            Ok(Product::Frame(at, proof, bytes)) => {
                if seconds(&self.position) != Some(at)
                    || (proof.is_some() && self.current_style_proof() != proof)
                {
                    return Task::none();
                }
                self.preview = Some(image::Handle::from_bytes(bytes));
                self.frame_at = Some(at);
                self.style_proof = proof;
                return self.maybe_auto_analyze();
            }
            Err(e) if export && job.stopping() && e == "Cancelled." => {
                self.status = "Export cancelled.".into();
            }
            Err(e) => {
                // A failed initial still is not a failed audio analysis. Only a
                // queued import can continue here. Stop and stale jobs returned above.
                if !export && self.auto_analyze && self.preview.is_none() {
                    self.import_frame_failed = true;
                    let task = self.maybe_auto_analyze();
                    self.status = format!("{} failed. {e} {}", job.label, self.status);
                    return task;
                }
                self.status = format!("{} failed. {e}", job.label);
            }
        }
        Task::none()
    }

    pub(super) fn record_output(&mut self, path: PathBuf) {
        self.last_output = if path.is_dir() { Some(path) } else { path.parent().map(PathBuf::from) }
            .filter(|p| p.is_dir());
    }

    fn preview_source(&self) -> Result<(Project, Arc<ReviewSession>), String> {
        if let (Some(project), Some((path, _)), Some(session)) =
            (&self.saved, &self.loaded, &self.review_session)
        {
            if path == &project.source && path == std::path::Path::new(self.source.trim()) {
                return Ok((project.preview_identity(), session.clone()));
            }
        }
        Err("Relink the original before preview.".into())
    }

    pub(super) fn request_frame(&mut self, styled: bool) -> Task<Message> {
        let (project, session) = match self.preview_source() {
            Ok(source) => source,
            Err(e) => {
                self.status = e;
                return Task::none();
            }
        };
        let proof = if styled {
            let Some(proof) = self.current_style_proof() else {
                self.status = "Choose a valid range and export style first.".into();
                return Task::none();
            };
            Some(proof)
        } else {
            None
        };
        let position = seconds(&self.position);
        let at = if let Some(style) = &proof {
            position.filter(|&ms| (style.start..style.end).contains(&ms)).unwrap_or(style.start)
        } else if let Some(ms) = position.filter(|&ms| ms < session.duration_ms()) {
            ms
        } else {
            self.status = "Enter a preview time within the recording.".into();
            return Task::none();
        };
        self.position = time_text(at);
        self.style_proof = None;
        self.preview = None;
        let words = styled.then(|| self.words.clone());
        self.jobs.start(false, format!("Frame at {} s", time_text(at)), "Reading frame…", move |stop, _| {
            let bytes = if let Some(style) = &proof {
                project.verify_preview_source()?;
                let frame = media::ExportSource::open_controlled(&project.source, stop)?
                    .preview_styled_controlled(style.start, style.end, at, style.style,
                        words.as_deref().unwrap_or_default(), stop)?;
                project.verify_preview_source()?;
                frame
            } else {
                session.frame_controlled(&project, at, stop)?
            };
            Ok(Product::Frame(at, proof, bytes))
        })
    }

    // Use source clocks only. Recognition can drift well across a cut.
    // The audition does not move the playhead, select or feedback target.
    pub(super) fn edge_bounds(&self, edge: Edge) -> Option<(u64, u64)> {
        let (a, b) = self.feedback_range()?;
        let duration = self.loaded.as_ref()?.1;
        let margin = u64::from(self.transcript_context.unwrap_or(4)) * 1_000;
        let around = |t: u64| (t.saturating_sub(margin), t.saturating_add(margin).min(duration));
        Some(match edge {
            Edge::Opening => (a, a.saturating_add(6_000).min(b)),
            Edge::Ending => (b.saturating_sub(6_000).max(a), b),
            Edge::AcrossIn => around(a),
            Edge::AcrossOut => around(b),
            Edge::Reaction(peak) => {
                let cue = self.timeline_cues().into_iter().find(|c| c.peak_ms == peak)?;
                let pad = u64::from(self.transcript_context.unwrap_or(5)) * 1000;
                (cue.start_ms.saturating_sub(pad), cue.end_ms.saturating_add(pad).min(duration))
            }
            Edge::ReactionScene(peak) => {
                self.timeline_cues().into_iter().find(|c| c.peak_ms == peak)?;
                let scene = self.finder.scenes.iter().find(|s| s.cue.peak_ms == peak)?;
                (scene.start_ms, scene.end_ms)
            }
            Edge::Exchange => {
                let ((start,end),_) = self.timeline_dialogue()?;
                let cap = clipcaptionai_native::project::MAX_CLIP_MS;
                if end <= start || end > duration || end-start > cap { return None; }
                // Always play the entire proposal, including the original
                // lead-in, even when the draft now starts inside the answer.
                let pad = u64::from(self.transcript_context.unwrap_or(8)) * 1000;
                let room = cap - (end-start);
                let left = start.min(pad).min(room/2);
                let right = (duration-end).min(pad).min(room-left);
                (start - start.min(pad).min(room-right), end + right)
            }
        })
    }

    fn play_bounds(&self, message: &Message, duration: u64) -> Result<PlaybackRange, String> {
        if let Message::PlayWord(index) = message {
            let at = self.words.get(*index).ok_or("Select a timed word.")?.start_ms;
            return PlaybackRange::new(at, at.saturating_add(8_000).min(duration), at, duration);
        }
        let (start, end) = self.feedback_range().ok_or("Choose a valid range up to three minutes.")?;
        let at = if matches!(message, Message::PlayRange(true)) {
            seconds(&self.position).ok_or("Enter a cursor time inside the selection.")?
        } else {
            start
        };
        PlaybackRange::new(start, end, at, duration)
    }

    pub(super) fn start_play(&mut self, message: Message) -> Task<Message> {
        let (project, session) = match self.preview_source() {
            Ok(source) => source,
            Err(e) => {
                self.status = e;
                return Task::none();
            }
        };
        let range = match self.play_bounds(&message, session.duration_ms()) {
            Ok(range) => range,
            Err(e) => {
                self.status = e;
                return Task::none();
            }
        };
        let audio = self.preview_audio;
        let seekable = matches!(message, Message::PlaySeekable);
        self.position = time_text(range.position_ms);
        let label = format!("A/V {}–{} s", self.position, time_text(range.end_ms));
        self.jobs.start(false, label, "Opening preview…", move |stop, report| {
            session.play_controlled(&project, range, stop, audio, seekable, report)?;
            Ok(Product::Played)
        })
    }

    pub(super) fn play_context(&mut self, start: u64, end: u64) -> Task<Message> {
        let (project, session) = match self.preview_source() {
            Ok(pair) => pair,
            Err(e) => { self.status = e; return Task::none(); }
        };
        let range = match PlaybackRange::new(start, end, start, session.duration_ms()) {
            Ok(range) => range,
            Err(e) => { self.status = e; return Task::none(); }
        };
        let audio = self.preview_audio;
        let label = format!("A/V {}–{} s", time_text(start), time_text(end));
        self.jobs.start(false, label, "Opening context…", move |stop, report| {
            session.play_controlled(&project, range, stop, audio, false, report)?;
            Ok(Product::Played)
        })
    }

    pub(super) fn start_export(&mut self, mode: ExportMode) -> Task<Message> {
        self.launch_export(mode, None)
    }

    pub(super) fn launch_export(&mut self, mode: ExportMode, revision: Option<usize>) -> Task<Message> {
        if self.busy || self.jobs.export.is_some() || self.export_pending.is_some() {
            return Task::none();
        }
        let (Some(project), Some((source, _))) = (&self.saved, &self.loaded) else {
            return Task::none();
        };
        if source != &project.source || source != std::path::Path::new(self.source.trim()) {
            self.status = "Relink the original before export.".into();
            return Task::none();
        }
        if self.output.trim().is_empty() {
            self.status = "Choose a new destination.".into();
            return Task::none();
        }
        if self.caption_draft() || (mode != ExportMode::Vertical && self.has_select_draft()) {
            self.status = "Apply or discard pending edits before exporting saved clips.".into();
            return Task::none();
        }
        if mode != ExportMode::Resolve && !self.crop_reviewed(mode == ExportMode::Package && revision.is_none()) {
            self.status = "Preview the manual crop for one clip before exporting.".into();
            return Task::none();
        }
        let range = self.feedback_range();
        if mode == ExportMode::Vertical && range.is_none() {
            self.status = "Choose a valid MP4 range up to three minutes.".into();
            return Task::none();
        }
        // Only copy on explicit export. Edits after this point apply to the next export.
        let mut snapshot = project.preview_identity();
        let selects = self.selects.clone();
        let words = self.words.clone();
        let base = PathBuf::from(self.output.trim());
        let project_path = self.bound_snapshot.clone().filter(|_| !self.dirty);
        let named_files = self.named_files;
        let captions = (!self.captions_path.trim().is_empty())
            .then(|| PathBuf::from(self.captions_path.trim()));
        let style = self.render_style;
        let audio = if self.normalize_audio { media::AudioMode::Normalize } else { media::AudioMode::Original };
        self.status = "Export uses the current snapshot. You can keep editing.".into();
        let label = revision.map(|i| format!("Revise clip {:03}", i + 1)).unwrap_or_else(|| "Export".into());
        self.jobs.start(true, label, "Checking inputs…", move |stop, report| {
            let destination = match revision {
                Some(i) => package::next_revision_path(&base, i)?,
                None => base,
            };
            snapshot.replace_selects(selects)?;
            snapshot.replace_words(words)?;
            match mode {
                ExportMode::Resolve => {
                    package::export_timeline_controlled(&snapshot, &destination, stop, report)?;
                }
                ExportMode::Package => {
                    let options = package::PackageOptions {
                        named_files, revision, project_path: project_path.as_deref(),
                    };
                    package::export_clips_controlled(
                        &snapshot, &destination, captions.as_deref(), audio, style, options, stop, report,
                    )?;
                }
                ExportMode::Vertical => {
                    let (start, end) = range.ok_or("Invalid MP4 range.")?;
                    package::export_vertical_controlled(
                        &snapshot, &destination, start, end, audio, style.resolved(true), stop, report,
                    )?;
                }
            }
            Ok(Product::Exported(destination))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn editor() -> App {
        App {
            loaded: Some((PathBuf::from("fixture.mp4"), 90_000)),
            source: "fixture.mp4".into(),
            selects: vec![Select::new("Interview".into(), Role::Broll, 1000, 5000).unwrap()],
            start: "1".into(), end: "5".into(), position: "2".into(),
            selected: Some(0), label: "Interview".into(), role: Role::Broll,
            ..App::default()
        }
    }

    #[test]
    fn first_frame_error_preserves_queued_import_but_cancellation_does_not() {
        let mut app = App { auto_analyze: true, ..App::default() };
        let (id,_) = app.jobs.register(false,"frame".into(),"reading");
        let _ = app.update(Message::JobDone(id,Err("still failed".into())));
        assert!(app.status.contains("still failed") && app.auto_analyze && app.import_frame_failed);
        let (id,_) = app.jobs.register(false,"frame".into(),"reading");
        let _ = app.update(Message::CancelPlayback);
        let _ = app.update(Message::JobDone(id,Err("cancelled".into())));
        assert!(!app.auto_analyze);
    }

    #[test]
    fn controls_stay_live_revert_does_no_decode_and_stale_frames_are_ignored() {
        let mut app = editor();
        let (old, stop) = app.jobs.register(false, "frame".into(), "decoding");
        let _ = app.update(Message::End("7.25".into()));
        assert!(app.has_select_draft() && !app.busy);
        let _ = app.update(Message::RevertRange);
        assert_eq!(app.jobs.next_id, old);
        assert!(stop.load(Ordering::Relaxed) && app.jobs.preview.is_none());
        assert_eq!(seconds(&app.end), Some(5000));
        let (new, _) = app.jobs.register(false, "new frame".into(), "reading");
        let _ = app.update(Message::JobProgress(old, "stale".into()));
        let _ = app.update(Message::JobDone(old, Ok(Product::Frame(1000, None, vec![1]))));
        assert!(app.preview.is_none());
        assert_eq!(app.jobs.preview.as_ref().unwrap().phase, "reading");
        let _ = app.update(Message::CancelPlayback);
        let _ = app.update(Message::JobDone(new, Ok(Product::Frame(1000, None, vec![2]))));
        assert!(app.preview.is_none() && !app.jobs.running());
    }

    #[test]
    fn edited_fields_can_become_a_new_clip_without_mutating_the_original() {
        let mut app = editor();
        let _ = app.update(Message::End("6".into()));
        let _ = app.update(Message::DuplicateRange);
        assert_eq!(app.selected, None);
        assert!(app.has_select_draft());
        assert_eq!(app.role, Role::Broll);
        let _ = app.update(Message::UpdateSelect);
        let _ = app.update(Message::EditSelect(0));
        assert_eq!(app.selected, None);
        let _ = app.update(Message::Role(Role::Clip));
        let _ = app.update(Message::AddSelect);
        let _ = app.update(Message::AddSelect);
        assert_eq!(app.selects.len(), 2);
        assert_eq!((app.selects[0].role, app.selects[0].end_ms), (Role::Broll, 5000));
        assert_eq!((app.selects[1].role, app.selects[1].end_ms), (Role::Clip, 6000));
        let _ = app.update(Message::DuplicateRange);
        assert!(app.label.ends_with(" copy"));
        let _ = app.update(Message::RevertRange);
        assert_eq!(app.selected, Some(1));
        assert_eq!(app.selects.len(), 2);
        let _ = app.update(Message::Position("88".into()));
        let _ = app.update(Message::NewRange);
        assert_eq!(app.selected, None);
        assert_eq!(app.role, Role::Clip);
        assert_eq!(app.feedback_range(), Some((88_000, 90_000)));
    }

    #[test]
    fn click_uses_word_clock_including_context_and_clips_at_recording_end() {
        let mut app = editor();
        app.words = [250, 3150, 89_500].into_iter().map(|at| Word {
            text: "word".into(), start_ms: at, end_ms: at + 100, confidence: None,
        }).collect();
        for (i, start, end) in [(0,250,8250), (1,3150,11150), (2,89500,90000)] {
            let range = app.play_bounds(&Message::PlayWord(i), 90_000).unwrap();
            assert_eq!((range.start_ms, range.position_ms, range.end_ms), (start, start, end));
        }
        assert!(app.play_bounds(&Message::PlayWord(3), 90_000).is_err());
        assert_eq!(app.feedback_range(), Some((1000, 5000)));
        assert!(!app.dirty && !app.has_select_draft());
    }

    #[test]
    fn edge_checks_use_source_clocks_even_when_a_word_spans_the_cut() {
        let mut app = editor();
        app.words.push(Word{start_ms:0, end_ms:17_000, text:"the".into(), confidence:Some(0.1)});
        assert_eq!(app.edge_bounds(Edge::Opening),Some((1000,5000)));
        assert_eq!(app.edge_bounds(Edge::Ending),Some((1000,5000)));
        assert_eq!(app.edge_bounds(Edge::AcrossIn),Some((0,5000)));
        assert_eq!(app.edge_bounds(Edge::AcrossOut),Some((1000,9000)));
        assert_eq!(app.position,"2");
        assert!(!app.has_select_draft());
        app.end = "89.98".into();
        assert_eq!(app.edge_bounds(Edge::Opening),Some((1000,7000)));
        assert_eq!(app.edge_bounds(Edge::Ending),Some((83980,89980)));
        assert_eq!(app.edge_bounds(Edge::AcrossOut),Some((85980,90000)));
        app.end = "0.5".into();
        assert_eq!(app.edge_bounds(Edge::AcrossOut),None);
    }

    #[test]
    fn export_has_independent_cancel_progress_and_commit_result() {
        let mut app = editor();
        let (preview, pstop) = app.jobs.register(false, "preview".into(), "starting");
        let (export, stop) = app.jobs.register(true, "export".into(), "starting");
        let _ = app.update(Message::JobProgress(export, "Clip 1 of 2".into()));
        let _ = app.update(Message::End("6".into()));
        let _ = app.update(Message::UpdateSelect);
        let _ = app.update(Message::Reset);
        assert_eq!(app.selects[0].end_ms, 6000);
        assert!(!app.busy && app.dirty);
        assert_eq!(app.jobs.export.as_ref().unwrap().phase, "Clip 1 of 2");
        let _ = app.update(Message::CancelExport);
        assert!(stop.load(Ordering::Relaxed) && !pstop.load(Ordering::Relaxed));
        let _ = app.update(Message::JobDone(export, Err("Cancelled.".into())));
        assert!(app.status.contains("cancelled") && app.last_output.is_none());
        let _ = app.update(Message::JobDone(preview, Err("Cannot open player".into())));
        assert!(app.status.contains("Cannot open player") && !app.jobs.running());
        let dir = tempfile::tempdir().unwrap();
        let (id, _) = app.jobs.register(true, "export".into(), "committing");
        let _ = app.update(Message::CancelExport);
        let _ = app.update(Message::JobDone(id, Ok(Product::Exported(dir.path().into()))));
        assert_eq!(app.last_output.as_deref(), Some(dir.path()));
        assert!(app.status.contains("complete"));
    }
}
