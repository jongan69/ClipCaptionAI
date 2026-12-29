//! Durable candidate decisions. The project and its manual edits remain separate.
use super::*;
use clipcaptionai_native::feedback::{operator::{Book, Cursor, Span}, Reviews};
use finder::{Action, Item, Mode, ReviewFilter};
use sha2::{Digest, Sha256};
use std::sync::atomic::AtomicU64;

static SESSION: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Aim {
    session: u64,
    cursor: Cursor,
    edited: Span,
}

#[derive(Default)]
pub(super) struct Progress {
    session: u64,
    pub book: Option<Arc<Book>>,
    pub loading: bool,
    pub notice: String,
    pub issue: bool,
    pub reason: Option<&'static str>,
    pub stay: bool,
    pub model: Option<&'static str>,
    pub pending_model: Option<&'static str>,
}

#[derive(Clone, Debug)]
pub(super) struct Change {
    session: u64,
    book: Arc<Book>,
    aim: Option<Aim>,
    advance: bool,
}

pub(super) fn local_root() -> Result<PathBuf, String> {
    #[cfg(target_os = "windows")]
    let path = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    #[cfg(target_os = "macos")]
    let path = std::env::var_os("HOME").map(|p| PathBuf::from(p).join("Library/Application Support"));
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let path = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".local/share")));
    path.map(|p| p.join("ClipCaptionAI").join("reviews"))
        .ok_or_else(|| "Local application folder unavailable.".into())
}

// Ignore recognition confidence. A project round-trip may omit it. Hash the
// exact UTF-8 tokens and boundaries with lengths, never export raw words.
fn transcript_id(words: &[Word]) -> String {
    let mut hash = Sha256::new();
    hash.update(b"ClipCaptionAI:timed-words:v1");
    for w in words {
        hash.update(w.start_ms.to_le_bytes());
        hash.update(w.end_ms.to_le_bytes());
        hash.update((w.text.len() as u64).to_le_bytes());
        hash.update(w.text.as_bytes());
    }
    format!("{:x}", hash.finalize())
}

impl App {
    pub(super) fn load_progress(&mut self, model: Option<&'static str>, seed: bool) -> Task<Message> {
        let session = SESSION.fetch_add(1, Ordering::Relaxed);
        self.progress = Progress { session, model, ..Progress::default() };
        if self.words.is_empty() { return Task::none(); }
        let (Some(project), Some((path, duration))) = (&self.saved, &self.loaded) else {
            return Task::none();
        };
        if path != &project.source { return Task::none(); }
        let duration = *duration;
        let source = project.source_sha256.clone();
        let legacy = if seed { project.feedback.clone() } else { Reviews::default() };
        let words = self.words.clone();
        self.progress.loading = true;
        background(move || {
            Book::open(&local_root()?, &source, &transcript_id(&words), duration, &legacy).map(Arc::new)
        }, move |result| Message::ProgressLoaded(session, result))
    }

    pub(super) fn reviews(&self) -> Option<&Reviews> {
        self.progress.book.as_ref().map(|b| &b.reviews)
            .or_else(|| self.saved.as_ref().map(|p| &p.feedback))
    }

    pub(super) fn notice(&mut self, text: impl Into<String>, issue: bool) {
        self.progress.issue = issue;
        self.progress.notice = text.into();
    }

    pub(super) fn accept_progress(&mut self, session: u64, result: Result<Arc<Book>, String>) {
        if self.progress.session != session || !self.progress.loading { return; }
        self.progress.loading = false;
        match result {
            Ok(book) => {
                self.progress.book = Some(book);
                self.refresh_suggestions();
                self.restore_reason();
            }
            Err(e) => self.notice(format!("Cannot load reviews. {e}"), true),
        }
    }

    pub(super) fn restore_reason(&mut self) {
        self.progress.reason = self.feedback_target()
            .and_then(|key| self.progress.book.as_ref()?.reason(key))
            .and_then(|s| REASONS.iter().find(|&&r| r.key() == Some(s)).copied())
            .and_then(Reason::key);
    }

    fn cursor(&self, target: Span) -> Cursor {
        Cursor { target, podcast: self.podcast_mode, tight: self.tight_questions,
            all: self.finder.mode == Mode::All, chronological: self.chronological }
    }

    pub(super) fn current_aim(&self) -> Option<Aim> {
        let target = self.feedback_target()?;
        let Item::Candidate(_) = self.current_item()? else { return None };
        if !matches!(self.finder.mode, Mode::All | Mode::Discover) { return None; }
        Some(Aim { session: self.progress.session, cursor: self.cursor(target), edited: self.feedback_range()? })
    }

    // Only the time fields of a candidate draft are captured in feedback.
    // A changed clip, name, role or caption must never be discarded by Next.
    pub(super) fn can_leave_review(&self) -> bool {
        if self.caption_draft() { return false; }
        if !self.has_select_draft() { return true; }
        let Some(Item::Candidate(i)) = self.current_item() else { return false };
        self.selected.is_none() && self.label == format!("Suggested moment {}", i + 1)
            && self.role == Role::Aroll && self.draft_return.is_none()
    }

    fn next_cursor(&self, current: Span) -> Option<Cursor> {
        let reviews = self.reviews()?;
        let keys: Vec<_> = self.review_order().into_iter().filter_map(|item| {
            let Item::Candidate(i) = item else { return None };
            let s = self.suggestions.get(i)?;
            Some((s.start_ms,s.end_ms))
        }).collect();
        let start = keys.iter().position(|&k| k == current).map_or(0, |i| i+1);
        keys[start..].iter().chain(&keys[..start]).copied()
            .find(|&k| k != current && reviews.get(k).is_none()).map(|k| self.cursor(k))
    }

    pub(super) fn commit_review(&mut self, request: Option<(Aim, Option<Judgment>)>) -> Task<Message> {
        match self.prepare_review(request) {
            Some(write) => background(write, Message::ReviewSaved),
            None => Task::none(),
        }
    }

    fn prepare_review(&mut self, request: Option<(Aim, Option<Judgment>)>)
        -> Option<impl FnOnce() -> Result<Change, String> + Send + 'static>
    {
        let book = self.progress.book.clone()?;
        if self.busy || self.progress.loading { return None; }
        let project = self.saved.as_ref()?.preview_identity();
        if self.loaded.as_ref().is_none_or(|(p,_)| p != &project.source || p != std::path::Path::new(self.source.trim())) {
            self.notice("Reopen the matching recording first.", true);
            return None;
        }
        let mut next = None;
        let mut advance = false;
        let aim = request.map(|(a,_)| a);
        if let Some((a, verdict)) = request {
            if self.current_aim() != Some(a) {
                self.notice("The active proposal or trim changed. Review it again.", true);
                return None;
            }
            if verdict.is_some() {
                next = if self.progress.stay { Some(a.cursor) } else { self.next_cursor(a.cursor.target) };
                advance = !self.progress.stay && self.can_leave_review();
            } else {
                next = Some(a.cursor);
            }
        } else if self.has_select_draft() || self.caption_draft() {
            self.notice("Apply or revert pending edits before undo.", true);
            return None;
        }
        let session = self.progress.session;
        let model = self.progress.model;
        let reason = self.progress.reason;
        self.busy = true;
        self.notice("Saving review locally…", false);
        Some(move || {
            project.verify_preview_source()?;
            let mut book = (*book).clone();
            if let Some((a, verdict)) = request {
                let review = verdict.map(|judgment| Review {
                    proposed: a.cursor.target, edited: a.edited, judgment
                });
                book.record(a.cursor, review, reason, next, model)?;
            } else {
                book.undo()?;
            }
            Ok(Change { session, book: Arc::new(book), aim, advance })
        })
    }

    pub(super) fn finish_review(&mut self, result: Result<Change,String>) -> Task<Message> {
        self.busy = false;
        let change = match result {
            Ok(c) if c.session == self.progress.session => c,
            Ok(_) => return Task::none(),
            Err(e) => {
                self.notice(format!("Review not saved. {e}"), true);
                return Task::none();
            }
        };
        let undo = change.aim.is_none();
        let next = change.book.cursor;
        let unchanged = undo || self.current_aim() == change.aim;
        self.progress.book = Some(change.book);
        self.refresh_suggestions();
        self.restore_reason();
        if undo {
            self.notice("Last review undone.", false);
            return self.resume_review();
        }
        // Only release a timing draft after its exact range was committed.
        if unchanged && self.can_leave_review() && self.feedback_target()
            .and_then(|k| self.reviews()?.get(k)).map(|r| r.edited) == self.feedback_range()
        {
            self.draft_edited = false;
        }
        if change.advance && unchanged && self.can_leave_review() {
            if let Some(cursor) = next {
                self.notice("Saved locally.", false);
                return self.open_cursor(cursor);
            }
            self.notice("Saved locally. No more unrated candidates in this queue.", false);
        } else if self.has_select_draft() || self.caption_draft() {
            self.notice("Review saved. Apply or revert your pending edits before moving on.", false);
        } else {
            self.notice("Saved locally.", false);
        }
        Task::none()
    }

    pub(super) fn resume_review(&mut self) -> Task<Message> {
        if self.busy || self.has_select_draft() || self.caption_draft() {
            self.notice("Apply or revert pending edits before resuming.", true);
            return Task::none();
        }
        let Some(c) = self.progress.book.as_ref().and_then(|b| b.cursor) else {
            return Task::none();
        };
        if self.loaded.as_ref().is_none_or(|(p,_)| p != std::path::Path::new(self.source.trim())) {
            self.notice("Reopen the matching recording first.", true);
            return Task::none();
        }
        let rebuild = (self.podcast_mode,self.tight_questions) != (c.podcast,c.tight);
        self.podcast_mode = c.podcast;
        self.tight_questions = c.tight;
        self.finder.mode = if c.all { Mode::All } else { Mode::Discover };
        self.finder.filter = ReviewFilter::Any;
        self.chronological = c.chronological;
        if rebuild { self.rebuild_moments(); } else { self.refresh_suggestions(); }
        self.panel = Panel::Moments;
        self.open_cursor(c)
    }

    fn open_cursor(&mut self, c: Cursor) -> Task<Message> {
        let item = self.review_order().into_iter().find(|&item| {
            let Item::Candidate(i) = item else { return false };
            let s = &self.suggestions[i];
            (s.start_ms,s.end_ms) == c.target
        });
        let Some(item) = item else {
            self.notice("The saved proposal is absent from this queue. Choose another candidate.", true);
            return Task::none();
        };
        // Load explicitly even if undo returns to the still-visible candidate.
        if self.load_item(item) { self.audition(item, Action::Context) } else { Task::none() }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Reason { None, Setup, Payoff, Speech, Repeat, Other }
pub(super) const REASONS: [Reason; 6] = [Reason::None, Reason::Setup, Reason::Payoff, Reason::Speech, Reason::Repeat, Reason::Other];
impl Reason {
    pub fn key(self) -> Option<&'static str> {
        match self {
            Self::None => None, Self::Setup => Some("setup"), Self::Payoff => Some("payoff"),
            Self::Speech => Some("speech"), Self::Repeat => Some("repeat"), Self::Other => Some("other"),
        }
    }
}
impl std::fmt::Display for Reason {
    fn fmt(&self, f:&mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::None => "Reason (optional)", Self::Setup => "Missing setup", Self::Payoff => "Missing payoff",
            Self::Speech => "Speech only", Self::Repeat => "Repeated speech", Self::Other => "Other",
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> (tempfile::TempDir, App) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("private.mp4");
        std::fs::write(&path, b"synthetic source").unwrap();
        let project = Project::new(&path, vec![]).unwrap();
        let book = Book::open(dir.path(), &project.source_sha256, &transcript_id(&[]), 30_000, &project.feedback).unwrap();
        let mut app = App {
            source: project.source.to_string_lossy().into_owned(),
            loaded: Some((project.source.clone(),30_000)),
            saved: Some(project),
            ..App::default()
        };
        app.progress.book = Some(Arc::new(book));
        app.finder.mode = Mode::All;
        app.suggestions = [1000, 7000, 14000].into_iter().map(|start_ms| Suggestion {
            start_ms, end_ms: start_ms+4000, text: "Synthetic".into(), score: 1, reason: "Review".into(),
        }).collect();
        app.refresh_suggestions();
        (dir, app)
    }

    // Use the production worker with synchronous completion. A timing-only
    // fixture cannot start real playback. The native system test covers that.
    fn rate(app: &mut App, judgment: Option<Judgment>) {
        let aim = app.current_aim().unwrap();
        let worker = app.prepare_review(Some((aim,judgment))).unwrap();
        let result = worker();
        assert!(result.is_ok(), "{result:?}");
        let _ = app.update(Message::ReviewSaved(result));
    }

    #[test]
    fn explicit_feedback_labels_bound_proposal_and_trim_only() {
        let (_dir,mut app) = fixture();
        assert!(app.current_aim().is_none());
        assert!(app.load_item(Item::Candidate(0)));
        assert!(app.reviews().unwrap().is_empty());
        let _ = app.update(Message::Start("1.2".into()));
        let _ = app.update(Message::End("4.7".into()));
        let _ = app.update(Message::Reason(Reason::Setup));
        let _ = app.update(Message::AutoNext(false));
        rate(&mut app, Some(Judgment::NeedsTrim));
        assert!(!app.dirty && !app.has_select_draft());
        let review = app.reviews().unwrap().get((1000,5000)).unwrap();
        assert_eq!(review.edited, (1200,4700));
        assert_eq!(review.judgment, Judgment::NeedsTrim);
        assert!(app.load_item(Item::Candidate(1)));
        assert_eq!(app.progress.reason, None);
        assert!(app.load_item(Item::Candidate(0)));
        assert_eq!(app.progress.reason, Some("setup"));
        assert_eq!(app.feedback_range(), Some(review.edited));
        rate(&mut app, Some(Judgment::Good));
        assert_eq!(app.reviews().unwrap().len(),1);
        let _ = app.update(Message::ReviewFilter(ReviewFilter::Unreviewed));
        assert_eq!(app.suggestion_order,vec![1,2]);
        rate(&mut app,None);
        assert_eq!(app.suggestion_order,vec![0,1,2]);
        rate(&mut app, Some(Judgment::Reject));
        let stale = app.current_aim().unwrap();
        let _ = app.update(Message::NewRange);
        let _ = app.update(Message::Rate(stale,Some(Judgment::Abstain)));
        assert_eq!(app.reviews().unwrap().get(review.proposed).unwrap().judgment, Judgment::Reject);
        assert!(app.saved.as_ref().unwrap().feedback.is_empty() && app.selects.is_empty());
    }

    #[test]
    fn unreviewed_next_is_captured_before_filtering_and_undo_reopens_exact_candidate() {
        let (_dir,mut app) = fixture();
        let _ = app.update(Message::ReviewFilter(ReviewFilter::Unreviewed));
        assert!(app.load_item(Item::Candidate(1)));
        let _ = app.update(Message::Start("7.5".into()));
        rate(&mut app,Some(Judgment::NeedsTrim));
        assert_eq!(app.feedback_target(), Some((14000,18000)));
        assert_eq!(app.suggestion_order,vec![0,2]);
        let worker = app.prepare_review(None).unwrap();
        let _ = app.update(Message::ReviewSaved(worker()));
        assert_eq!(app.feedback_range(),Some((7000,11000)));
        assert!(app.reviews().unwrap().is_empty());
        assert_eq!(app.finder.filter, ReviewFilter::Any);
    }

    #[test]
    fn pending_manual_work_and_stale_actions_never_advance() {
        let (_dir,mut app) = fixture();
        assert!(app.load_item(Item::Candidate(0)));
        let stale = app.current_aim().unwrap();
        let _ = app.update(Message::Start("1.4".into()));
        let _ = app.update(Message::Rate(stale,Some(Judgment::Reject)));
        assert!(app.reviews().unwrap().is_empty() && !app.busy);
        let _ = app.update(Message::Label("custom name".into()));
        app.dirty = true;
        rate(&mut app, Some(Judgment::Good));
        assert!(app.dirty && app.has_select_draft());
        assert_eq!(app.label,"custom name");
        assert_eq!(app.feedback_target(),Some((1000,5000)));
        assert!(app.prepare_review(None).is_none());
        assert_eq!(app.feedback_range(),Some((1400,5000)));
    }

    #[test]
    fn failed_source_check_does_not_mark_or_move_and_stale_load_is_ignored() {
        let (_dir,mut app) = fixture();
        assert!(app.load_item(Item::Candidate(0)));
        let _ = app.update(Message::Start("1.4".into()));
        let aim = app.current_aim().unwrap();
        let worker = app.prepare_review(Some((aim, Some(Judgment::Good)))).unwrap();
        std::fs::write(&app.saved.as_ref().unwrap().source, b"replaced").unwrap();
        let _ = app.update(Message::ReviewSaved(worker()));
        assert!(app.progress.issue && !app.busy);
        assert_eq!(app.current_aim(),Some(aim));
        assert!(app.has_select_draft() && app.reviews().unwrap().is_empty());
        app.progress.loading = true;
        app.accept_progress(aim.session+1,Err("stale".into()));
        assert!(app.progress.loading && !app.progress.notice.contains("stale"));
    }

    #[test]
    fn transcript_changes_are_isolated_and_confidence_roundtrips_do_not_orphan_labels() {
        let mut words = vec![Word { text:"first".into(),start_ms:5,end_ms:55,confidence:None }];
        let id = transcript_id(&words);
        words[0].confidence = Some(0.9);
        assert_eq!(id,transcript_id(&words));
        words[0].end_ms = 56;
        assert_ne!(id,transcript_id(&words));
        words[0].end_ms = 55;
        words[0].text = "another".into();
        assert_ne!(id,transcript_id(&words));
    }
}
