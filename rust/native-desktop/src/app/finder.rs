//! Review navigation. Only explicit feedback and Add/Apply mutate a project.
use super::*;
use analysis::{discovery, review_list::Pick};

pub(super) const BATCH: usize = 12;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Mode {
    #[default]
    Discover,
    All,
    Reactions,
    Picks,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum ReviewFilter {
    #[default]
    Any,
    Unreviewed,
    Shortlist,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Item {
    Candidate(usize),
    Pick(usize),
    Reaction(usize),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Action {
    Context,
    Opening,
    Ending,
    Cue,
    Wider,
    Read,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SessionMark {
    Provisional,
    Approved,
    Pass,
}

impl SessionMark {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Provisional => "Provisional",
            Self::Approved => "Approved for editing",
            Self::Pass => "Pass",
        }
    }
}

// Queue indices can be reused after loading another list or regrouping cues.
// Keep session marks attached to the recording, proposal and exact edited cut.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Proposal {
    Pick(String),
    Reaction(u64),
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct MarkTarget {
    source: String,
    proposal: Proposal,
    original: (u64, u64),
    cut: (u64, u64),
}

#[derive(Default)]
pub(super) struct Finder {
    pub mode: Mode,
    pub filter: ReviewFilter,
    pub moments: Vec<discovery::Moment>,
    pub dialogues: std::collections::BTreeMap<(u64,u64), analysis::podcast::Dialogue>,
    pub picks: Vec<Pick>,
    pub active_extra: Option<Item>,
    pub events: Vec<analysis::laughter::Cue>,
    pub scenes: Vec<analysis::reactions::Scene>,
    pub scanned: bool,
    pub include_weak: bool,
    pub scanning: bool,
    pub progress: u64,
    pub page: usize,
    marks: std::collections::BTreeMap<MarkTarget, SessionMark>,
}

pub(super) fn top() -> Task<Message> {
    iced::widget::scrollable::snap_to(
        view::inspector_id(), iced::widget::scrollable::RelativeOffset::START,
    )
}

impl App {
    pub(super) fn mark_target(&self, item: Item) -> Option<MarkTarget> {
        let (source, duration) = self.loaded.as_ref()?;
        let project = self.saved.as_ref()?;
        if source != &project.source || source != std::path::Path::new(self.source.trim()) {
            return None;
        }
        let (proposal, original) = match (self.finder.mode, item) {
            (Mode::Picks, Item::Pick(i)) => {
                let p = self.finder.picks.get(i)?;
                (Proposal::Pick(p.title.clone()), (p.start_ms, p.end_ms))
            }
            (Mode::Reactions, Item::Reaction(i)) => {
                let s = self.finder.scenes.get(i)?;
                (Proposal::Reaction(s.cue.peak_ms), (s.start_ms, s.end_ms))
            }
            _ => return None,
        };
        if original.0 >= original.1 || original.1 > *duration {
            return None;
        }
        let cut = if self.finder.active_extra == Some(item) {
            self.feedback_range()?
        } else {
            original
        };
        Some(MarkTarget { source: project.source_sha256.clone(), proposal, original, cut })
    }

    pub(super) fn session_mark(&self, item: Item) -> Option<SessionMark> {
        if self.finder.marks.is_empty() { return None; }
        self.finder.marks.get(&self.mark_target(item)?).copied()
    }

    pub(super) fn set_session_mark(&mut self, item: Item, target: MarkTarget, mark: Option<SessionMark>) {
        if self.busy || self.finder.active_extra != Some(item)
            || self.mark_target(item).as_ref() != Some(&target)
        {
            self.status = "Check the current item and times before marking it.".into();
            return;
        }
        if let Some(mark) = mark {
            self.finder.marks.insert(target, mark);
        } else {
            self.finder.marks.remove(&target);
        }
    }

    // Count only proposals in this queue. Hiding rated rows should not erase
    // progress, and older project reviews can refer to proposals now absent.
    fn eligible(&self, s: &Suggestion) -> bool {
        !self.podcast_mode || !self.selects.iter().any(|clip|
            analysis::podcast::overlaps((s.start_ms,s.end_ms),(clip.start_ms,clip.end_ms)))
    }

    // Filter on explicit judgments at the original proposal times. A saved
    // clip, changed trim, or session-only listening mark never implies a rating.
    pub(super) fn visible_proposal(&self, s: &Suggestion) -> bool {
        if !self.eligible(s) { return false; }
        let rating = || self.reviews()
            .and_then(|p| p.get((s.start_ms, s.end_ms)))
            .map(|r| r.judgment);
        match self.finder.filter {
            ReviewFilter::Any => true,
            ReviewFilter::Unreviewed => rating().is_none(),
            ReviewFilter::Shortlist => matches!(rating(), Some(Judgment::Good | Judgment::NeedsTrim)),
        }
    }

    // Both the hit target and the drawn range carry the original candidate ID.
    // Never turn a cue or imported pick into an unrelated transcript proposal.
    pub(super) fn timeline_candidates(&self) -> Vec<(usize, &Suggestion)> {
        match self.finder.mode {
            Mode::Picks | Mode::Reactions => vec![],
            Mode::Discover => self.finder.moments.iter().filter_map(|m| {
                let s = self.suggestions.get(m.index)?;
                self.visible_proposal(s).then_some((m.index, s))
            }).take(24).collect(),
            Mode::All => self.suggestion_order.iter().take(24)
                .filter_map(|&i| self.suggestions.get(i).map(|s| (i,s))).collect(),
        }
    }

    pub(super) fn priority_cue(&self, a: u64, b: u64) -> Option<&analysis::laughter::Cue> {
        if !self.finder.scanned { return None; }
        let events = &self.finder.events;
        let index = events.partition_point(|e| e.peak_ms < a);
        events[index..].iter().take_while(|e| e.peak_ms < b)
            .filter(|e| e.is_priority()).max_by_key(|e| e.strength)
    }

    fn same_timeline_source(&self) -> bool {
        self.loaded.as_ref().is_some_and(|(path,_)|
            path == std::path::Path::new(self.source.trim())
            && self.saved.as_ref().is_some_and(|project| &project.source == path))
    }

    // Cue identity is the peak on the source clock. Never match a reused row
    // index after a rescan, or expose a peak at the exclusive Out boundary.
    pub(super) fn timeline_cues(&self) -> Vec<&analysis::laughter::Cue> {
        let Some((a,b)) = self.feedback_range() else { return vec![] };
        if !self.same_timeline_source() || !self.finder.scanned { return vec![]; }
        let events = &self.finder.events;
        let from = events.partition_point(|c| c.peak_ms < a);
        events[from..].iter().take_while(|c| c.peak_ms < b)
            .filter(|c| c.is_priority() || self.finder.include_weak).collect()
    }

    pub(super) fn timeline_dialogue(&self) -> Option<((u64,u64), analysis::podcast::Dialogue)> {
        if !self.podcast_mode || !self.same_timeline_source() { return None; }
        let (a,b) = self.feedback_range()?;
        if let Some(key) = self.feedback_target() {
            // Original proposal clocks survive a trim. A changed mode or an
            // edited transcript can invalidate the original match.
            return self.finder.dialogues.get(&key).map(|&d| (key,d));
        }
        // A reaction scene or manual cut can span several questions. Label
        // the highest ranked matching proposal, never a guessed speaker.
        self.suggestions.iter().find_map(|s| {
            let key = (s.start_ms,s.end_ms);
            let &d = self.finder.dialogues.get(&key)?;
            (a <= d.question_ms && d.reply_ms < b).then_some((key,d))
        })
    }

    fn refresh_audio_order(&mut self) {
        let page = self.suggestion_page;
        self.refresh_suggestions();
        self.suggestion_page = page.min(self.suggestion_order.len().saturating_sub(1) / 12);
    }

    pub(super) fn next_unreviewed(&self) -> Option<(usize, usize)> {
        let saved = self.reviews()?;
        let active = self.feedback_target();
        let order = &self.suggestion_order;
        let from = order.iter().position(|&i| {
            let s=&self.suggestions[i];
            Some((s.start_ms,s.end_ms)) == active
        }).map_or(0, |p| p+1);
        let mut rows = order.iter().copied().enumerate();
        rows.clone().skip(from).chain(rows.by_ref().take(from)).find(|&(_,i)| {
            let s=&self.suggestions[i];
            let bounds=(s.start_ms,s.end_ms);
            Some(bounds)!=active && saved.get(bounds).is_none()
        })
    }

    pub(super) fn review_counts(&self) -> (usize, usize) {
        let rated = |s: &Suggestion| self.reviews()
            .is_some_and(|p| p.get((s.start_ms, s.end_ms)).is_some());
        match self.finder.mode {
            Mode::Discover => {
                let rows = self.finder.moments.iter().filter_map(|m| self.suggestions.get(m.index)).filter(|s| self.eligible(s));
                (rows.clone().filter(|s| rated(s)).count(), rows.count())
            }
            Mode::All => {
                let rows = self.suggestions.iter().filter(|s| self.eligible(s));
                (rows.clone().filter(|s| rated(s)).count(), rows.count())
            }
            Mode::Picks | Mode::Reactions => {
                let rows = self.review_order();
                (rows.iter().filter(|&&item| self.session_mark(item).is_some()).count(), rows.len())
            }
        }
    }

    pub(super) fn reaction_scenes(&self, duration: u64) -> Vec<analysis::reactions::Scene> {
        let cues = &self.finder.events;
        if self.finder.include_weak {
            analysis::reactions::scenes(&self.words, cues, duration)
        } else {
            analysis::reactions::scenes(&self.words, &analysis::laughter::priority(cues, cues.len()), duration)
        }
    }

    pub(super) fn rebuild_discovery(&mut self) {
        let duration = self.loaded.as_ref().map_or(0, |(_, duration)| *duration);
        let moments = discovery::shortlist(
            &self.words, &self.suggestions, duration, self.suggestions.len(),
        );
        self.finder.moments = moments;
        self.finder.page = 0;
        if self.finder.scanned {
            self.finder.scenes = self.reaction_scenes(duration);
            if matches!(self.finder.active_extra, Some(Item::Reaction(_))) {
                self.finder.active_extra = None;
            }
        }
        self.refresh_suggestions();
    }

    pub(super) fn current_item(&self) -> Option<Item> {
        if let Some(item) = self.finder.active_extra { return Some(item); }
        let bounds = self.feedback_target()?;
        self.suggestions.iter().position(|s| (s.start_ms, s.end_ms) == bounds).map(Item::Candidate)
    }

    pub(super) fn review_order(&self) -> Vec<Item> {
        match self.finder.mode {
            Mode::Reactions => (0..self.finder.scenes.len()).map(Item::Reaction).collect(),
            Mode::Picks => (0..self.finder.picks.len()).map(Item::Pick).collect(),
            Mode::Discover => self.finder.moments.iter().filter_map(|m| {
                let s = self.suggestions.get(m.index)?;
                self.visible_proposal(s).then_some(Item::Candidate(m.index))
            }).collect(),
            Mode::All => self.suggestion_order.iter().copied().map(Item::Candidate).collect(),
        }
    }

    pub(super) fn read_picks(&mut self, path: PathBuf) -> Task<Message> {
        let (Some(project), Some((source, duration))) = (&self.saved, &self.loaded) else {
            return Task::none();
        };
        if source != &project.source || source != std::path::Path::new(self.source.trim()) {
            self.status = "Relink the original before opening picks.".into();
            return Task::none();
        }
        let digest = project.source_sha256.clone();
        let duration = *duration;
        self.busy = true;
        self.status = "Checking local picks…".into();
        background(
            move || analysis::review_list::load(&path, &digest, duration),
            Message::PicksLoaded,
        )
    }

    pub(super) fn select_existing(&mut self, index: usize) -> bool {
        let Some(select) = self.selects.get(index) else { return false };
        self.active_feedback = None;
        self.finder.active_extra = None;
        self.start = time_text(select.start_ms);
        self.end = time_text(select.end_ms);
        self.position = self.start.clone();
        self.label = select.label.clone();
        self.role = select.role;
        self.selected = Some(index);
        self.draft_return = None;
        self.draft_edited = false;
        self.mark_trim_window();
        true
    }

    pub(super) fn load_item(&mut self, item: Item) -> bool {
        if self.busy || self.has_select_draft() || self.caption_draft() {
            self.status = "Apply or discard range and word edits before switching moments.".into();
            return false;
        }
        let Some((path, _)) = &self.loaded else { return false };
        if path != std::path::Path::new(self.source.trim()) { return false; }
        match item {
            Item::Pick(_) | Item::Reaction(_) => {
                let p = match item {
                    Item::Pick(i) => {
                        let Some(p) = self.finder.picks.get(i) else { return false };
                        p.clone()
                    }
                    Item::Reaction(i) => {
                        let Some(s) = self.finder.scenes.get(i) else { return false };
                        Pick { title: format!("Reaction at {} s", time_text(s.cue.peak_ms)),
                            start_ms: s.start_ms, end_ms: s.end_ms }
                    }
                    _ => unreachable!(),
                };
                self.jobs.supersede();
                // Equal times do not identify a saved clip. A listening cue
                // always opens its own draft, even over an existing select.
                self.status = if let Some(j) = self.selects.iter().position(|s|
                    (s.start_ms, s.end_ms) == (p.start_ms, p.end_ms)
                ) {
                    format!("Clip #{} already uses these times. Add creates a separate clip.", j + 1)
                } else {
                    String::new()
                };
                self.selected = None;
                self.start = time_text(p.start_ms);
                self.end = time_text(p.end_ms);
                self.position = self.start.clone();
                self.label = p.title;
                self.role = self.new_range_role();
                self.draft_return = None;
                self.draft_edited = false;
                self.active_feedback = None;
                self.mark_trim_window();
                self.finder.active_extra = Some(item);
                true
            }
            Item::Candidate(index) => {
                let Some(s) = self.suggestions.get(index).cloned() else {
                    return false;
                };
                self.finder.active_extra = None;
                self.jobs.supersede();
                let label = format!("Suggested moment {}", index + 1);
                let proposed = (s.start_ms, s.end_ms);
                let known_edit = self.reviews()
                    .and_then(|r| r.get(proposed))
                    .map(|r| r.edited);
                if let Some(existing) = self.selects.iter().position(|x| {
                    // A proposal's display rank may change on reopen. Match
                    // existing automatic labels only at the same source times.
                    x.label.strip_prefix("Suggested moment ").is_some_and(|n| n.parse::<usize>().is_ok())
                        && ((x.start_ms, x.end_ms) == proposed
                            || Some((x.start_ms, x.end_ms)) == known_edit)
                }) {
                    self.select_existing(existing);
                    self.active_feedback = self
                        .saved
                        .as_ref()
                        .map(|p| (p.source_sha256.clone(), proposed));
                    self.restore_reason();
                    return true;
                }
                // Only this explicit open binds a proposed interval. Do not infer
                // a review from an existing label, which can change when reranked.
                self.selected = None;
                // A saved correction is a review draft. Existing selects above
                // retain their own timing and framing until explicitly applied.
                let (start, end) = known_edit.unwrap_or(proposed);
                self.start = time_text(start);
                self.end = time_text(end);
                self.position = self.start.clone();
                self.label = label;
                self.role = Role::Aroll;
                self.draft_return = None;
                self.active_feedback = self
                    .saved
                    .as_ref()
                    .map(|p| (p.source_sha256.clone(), proposed));
                self.restore_reason();
                self.mark_trim_window();
                true
            }
        }
    }

    pub(super) fn listening_bounds(&self, item: Item, action: Action) -> Option<(u64, u64)> {
        let (_, duration) = self.loaded.as_ref()?;
        let (a, b) = self.feedback_range()?;
        let (lo, hi) = match action {
            Action::Cue => {
                let Item::Reaction(i) = item else { return None };
                let cue = &self.finder.scenes.get(i)?.cue;
                (cue.start_ms.saturating_sub(5_000), cue.end_ms.saturating_add(6_000).min(*duration))
            }
            Action::Opening => (a.saturating_sub(5_000), a.saturating_add(9_000).min(b)),
            Action::Ending => (b.saturating_sub(9_000).max(a), b.saturating_add(5_000).min(*duration)),
            Action::Wider => (a.saturating_sub(30_000), b.saturating_add(30_000).min(*duration)),
            _ => {
                if let Item::Candidate(i) = item {
                    let original = self.suggestions.get(i)?;
                    if (a, b) == (original.start_ms, original.end_ms) {
                        if let Some(m) = self.finder.moments.iter().find(|m| m.index == i) {
                            // Podcast turns can look complete in text even when
                            // a setup or reaction sits just outside the sentence.
                            if self.podcast_mode {
                                let lo = m.start_ms.min(a.saturating_sub(8_000));
                                let hi = m.end_ms.max(b.saturating_add(8_000)).min(*duration);
                                // Extra setup must not displace the end of a long answer.
                                let cap = clipcaptionai_native::project::MAX_CLIP_MS;
                                let lo = lo.max(b.saturating_sub(cap));
                                return Some((lo, hi.min(lo.saturating_add(cap))));
                            }
                            return Some((m.start_ms, m.end_ms));
                        }
                    }
                }
                (a.saturating_sub(8_000), b.saturating_add(8_000).min(*duration))
            }
        };
        let cap = clipcaptionai_native::project::MAX_CLIP_MS;
        let lo = if matches!(action, Action::Cue | Action::Opening) { lo } else { lo.max(b.saturating_sub(cap)) };
        Some((lo, hi.min(lo.saturating_add(cap))))
    }

    pub(super) fn audition(&mut self, item: Item, action: Action) -> Task<Message> {
        if self.busy { return Task::none(); }
        if self.current_item() != Some(item) && !self.load_item(item) {
            return Task::none();
        }
        if let Some(index) = self.review_order().iter().position(|&x| x == item) {
            self.finder.page = index / BATCH;
            if self.finder.mode == Mode::All {
                self.suggestion_page = self.finder.page;
            }
        }
        if action == Action::Read {
            self.panel = Panel::Transcript;
            self.review_seams = false;
            self.search_binding = None;
            self.show_word_details = false;
            return top();
        }
        let Some((start, end)) = self.listening_bounds(item, action) else {
            self.status = "Choose a valid range before listening.".into();
            return Task::none();
        };
        Task::batch([self.play_context(start, end), top()])
    }
}

impl App {
    pub(super) fn scan_laughter(&mut self) -> Task<Message> {
        if self.busy || self.review_run.is_some() { return Task::none(); }
        let (Some(project), Some((path, duration))) = (&self.saved, &self.loaded) else {
            return Task::none();
        };
        if path != &project.source || path != std::path::Path::new(self.source.trim()) {
            self.status = "Relink the original before scanning audio.".into();
            return Task::none();
        }
        let project = project.preview_identity();
        let duration = *duration;
        let stop = Arc::new(AtomicBool::new(false));
        let source = project.source_sha256.clone();
        self.review_generation = self.review_generation.wrapping_add(1);
        let id = self.review_generation;
        self.review_run = Some(ReviewRun { id, source: source.clone(), stop: stop.clone() });
        self.finder.scanning = true;
        self.finder.progress = 0;
        self.acoustic_status.clear();
        let (send, receive) = iced::futures::channel::mpsc::unbounded();
        let done = background(move || {
            let mut last = 0;
            analysis::laughter::scan(&project, duration, &stop, |ms| {
                let percent = ms.saturating_mul(100) / duration.max(1);
                if percent > last {
                    last = percent;
                    let _ = send.unbounded_send(Message::AudioProgress(id, ms));
                }
            })
        }, move |r| Message::AudioScanned(id, source, r));
        Task::run(receive, |m| m).chain(done)
    }

    pub(super) fn receive_laughter(
        &mut self, id: u64, sha: String, result: Result<Vec<analysis::laughter::Cue>, String>,
    ) -> Task<Message> {
        let Some(run) = self.review_run.as_ref().filter(|r| r.id == id && r.source == sha)
            else { return Task::none() };
        let cancelled = run.stop.load(Ordering::Relaxed);
        self.review_run = None;
        self.finder.scanning = false;
        let current = matches!((&self.saved,&self.loaded), (Some(p),Some((path, _)))
            if p.source_sha256 == sha && path == &p.source && path == std::path::Path::new(self.source.trim()));
        if current && !cancelled {
            match result {
                Ok(cues) => {
                    let duration = self.loaded.as_ref().unwrap().1;
                    self.finder.events = cues;
                    self.finder.events.sort_by_key(|c| c.peak_ms);
                    let scenes = self.reaction_scenes(duration);
                    self.acoustic_status = format!(
                        "Audio scan complete · {} raw cues. Verify by ear.", self.finder.events.len()
                    );
                    if matches!(self.finder.active_extra, Some(Item::Reaction(_))) {
                        self.finder.active_extra = None;
                    }
                    self.finder.scanned = true;
                    self.finder.scenes = scenes;
                    self.refresh_audio_order();
                    if self.panel == Panel::Moments && self.current_item().is_none()
                        && !self.finder.scenes.is_empty() && !self.has_select_draft()
                        && self.finder.mode == Mode::Discover
                    {
                        self.finder.mode = Mode::Reactions;
                        self.finder.page = 0;
                    }
                }
                Err(e) => {
                    // A failed verification or decode cannot certify previous
                    // cues. Keep the user's current range and edits intact.
                    self.finder.events.clear();
                    self.finder.scenes.clear();
                    self.finder.scanned = false;
                    self.refresh_audio_order();
                    self.finder.progress = 0;
                    self.finder.include_weak = false;
                    if matches!(self.finder.active_extra, Some(Item::Reaction(_))) {
                        self.finder.active_extra = None;
                    }
                    if self.finder.mode == Mode::Reactions {
                        self.finder.mode = Mode::Discover;
                        self.finder.page = 0;
                    }
                    self.acoustic_status = format!("Audio scan failed. {e}");
                }
            }
        } else if current {
            self.acoustic_status = "Audio scan stopped.".into();
        }
        if let Some(window) = self.pending_close.take() {
            return self.update(Message::CloseRequested(window));
        }
        Task::none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> App {
        let source = PathBuf::from("local.mp4");
        let select = Select::new("Keep".into(), Role::Broll, 1000, 4500).unwrap();
        let mut app = App {
            source: source.to_string_lossy().into_owned(), loaded: Some((source, 240_000)),
            selects: vec![select], ..App::default()
        };
        app.finder.picks = vec![
            Pick { title: "First".into(), start_ms: 1000, end_ms:4500 },
            Pick { title: "Story".into(), start_ms: 55_000, end_ms:105_000 },
        ];
        app.finder.mode = Mode::Picks;
        app
    }

    #[test]
    fn audio_markers_and_playback_require_a_current_peak_inside_the_cut() {
        use crate::app::jobs::Edge;
        let (_temp, mut app) = review_fixture();
        let cue = |peak_ms: u64, strength| analysis::laughter::Cue {
            peak_ms, strength, pulses: 5, evidence: "test".into(),
            start_ms: peak_ms - 250, end_ms: peak_ms + 400,
        };
        app.start = "2".into();
        app.end = "19".into();
        app.finder.events = vec![cue(2000, 110), cue(9000, 90), cue(19000, 105)];
        assert!(app.timeline_cues().is_empty());
        app.finder.scanned = true;
        assert_eq!(app.timeline_cues().len(), 1);
        assert_eq!(app.edge_bounds(Edge::Reaction(2000)), Some((0, 7400)));
        assert_eq!(app.edge_bounds(Edge::Reaction(19000)), None);
        assert_eq!(app.edge_bounds(Edge::Reaction(9000)), None);
        app.finder.include_weak = true;
        app.transcript_context = Some(4);
        assert_eq!(app.edge_bounds(Edge::Reaction(9000)), Some((4750, 13400)));
        app.finder.scenes = app.reaction_scenes(240_000);
        assert_eq!(app.edge_bounds(Edge::ReactionScene(2000)), Some((0, 36_400)));
        app.start = "3".into();
        assert_eq!(app.edge_bounds(Edge::ReactionScene(2000)), None);
        app.finder.events.remove(1);
        assert_eq!(app.edge_bounds(Edge::Reaction(9000)), None);
        app.source.push('x');
        assert!(app.timeline_cues().is_empty());
        assert_eq!(app.edge_bounds(Edge::Reaction(2000)), None);
    }

    #[test]
    fn exchange_replay_keeps_the_original_setup_and_leaves_the_trim_alone() {
        use crate::app::jobs::Edge;
        let (_temp, mut app) = review_fixture();
        let proposal = (10_000, 186_000);
        app.podcast_mode = true;
        app.finder.dialogues.insert(proposal, analysis::podcast::Dialogue {
            question_ms: 12_000, reply_ms: 19_000, basis: "question punctuation",
        });
        app.active_feedback = Some((app.saved.as_ref().unwrap().source_sha256.clone(), proposal));
        app.start = "35".into();
        app.end = "64".into();
        app.transcript_context = Some(30);
        assert_eq!(app.edge_bounds(Edge::Exchange), Some((8000, 188_000)));
        assert_eq!(app.feedback_range(), Some((35_000, 64_000)));
        assert_eq!(app.feedback_target(), Some(proposal));
        app.podcast_mode = false;
        assert_eq!(app.edge_bounds(Edge::Exchange), None);
        app.podcast_mode = true;
        app.finder.dialogues.clear();
        assert_eq!(app.edge_bounds(Edge::Exchange), None);
    }

    #[test]
    fn manual_cut_must_contain_both_estimated_turns_to_offer_a_proposal() {
        use crate::app::jobs::Edge;
        let (_temp, mut app) = review_fixture();
        app.podcast_mode = true;
        app.selects.clear();
        app.words = "What did you do? I remember the old post office clerk weighing my parcel behind the counter and he said this. Why did you mail a brick? Well my laptop needed a paperweight. Wow! Next question please."
            .split_whitespace().enumerate().map(|(i, s)| analysis::Word {
                text: s.into(), start_ms: i as u64 * 500, end_ms: i as u64 * 500 + 460, confidence: None,
            }).collect();
        app.rebuild_moments();
        app.start = "0".into();
        app.end = "2".into();
        assert_eq!(app.edge_bounds(Edge::Exchange), None);
        app.end = "6".into();
        let ((_, hi), d) = app.timeline_dialogue().unwrap();
        assert_eq!((d.question_ms, d.reply_ms), (0, 2000));
        assert!(hi > 6000);
        assert_eq!(app.edge_bounds(Edge::Exchange), Some((0, hi + 8000)));
        app.source.clear();
        assert_eq!(app.edge_bounds(Edge::Exchange), None);
    }

    #[test]
    fn extra_setup_cannot_displace_the_end_of_a_long_podcast_answer() {
        let mut app = fixture();
        app.podcast_mode = true;
        app.start = "30".into();
        app.end = "208".into();
        app.suggestions.push(analysis::Suggestion {
            start_ms: 30_000, end_ms: 208_000, score: 80,
            text: "Answer".into(), reason: "Long".into(),
        });
        app.finder.moments.push(discovery::Moment {
            index: 0, start_ms: 18_000, end_ms: 198_000, score: 80,
            reason: "Long".into(), related: Vec::new(),
        });
        assert_eq!(app.listening_bounds(Item::Candidate(0), Action::Context),
                   Some((28_000, 208_000)));
    }

    fn review_fixture() -> (tempfile::TempDir, App) {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("review.mp4");
        std::fs::write(&file, b"synthetic fixture").unwrap();
        let project = Project::new(&file, vec![]).unwrap();
        let mut app = fixture();
        app.source = project.source.to_string_lossy().into_owned();
        app.loaded = Some((project.source.clone(), 240_000));
        app.saved = Some(project);
        (temp, app)
    }

    #[test]
    fn session_marks_require_an_explicit_click_and_the_same_source_item_and_cut() {
        let (_temp, mut app) = review_fixture();
        let item = Item::Pick(0);
        assert!(app.load_item(item));
        assert_eq!(app.review_counts(), (0, 2));
        let target = app.mark_target(item).unwrap();
        let approve = Message::MarkSession(item, target.clone(), Some(SessionMark::Approved));
        let _ = app.update(approve.clone());
        assert_eq!(app.session_mark(item), Some(SessionMark::Approved));
        assert_eq!(app.review_counts(), (1, 2));
        assert!(!app.dirty && app.saved.as_ref().unwrap().feedback.is_empty());
        let _ = app.update(Message::End("5.000".into()));
        let _ = app.update(approve.clone());
        assert_eq!(app.session_mark(item), None);
        assert_eq!(app.review_counts(), (0, 2));
        assert_eq!(app.status, "Check the current item and times before marking it.");
        let _ = app.update(Message::RevertRange);
        assert!(app.load_item(Item::Pick(1)));
        let _ = app.update(approve.clone());
        assert_eq!(app.session_mark(Item::Pick(1)), None);
        assert!(app.load_item(item));
        assert_eq!(app.session_mark(item), Some(SessionMark::Approved));
        let _ = app.update(Message::MarkSession(item, target, None));
        assert_eq!(app.review_counts(), (0, 2));
        app.saved.as_mut().unwrap().source_sha256 = "0".repeat(64);
        let _ = app.update(approve);
        assert_eq!(app.session_mark(item), None);
    }

    #[test]
    fn regrouped_reaction_at_the_same_index_and_interval_does_not_inherit_a_mark() {
        let (_temp, mut app) = review_fixture();
        let cue = analysis::laughter::Cue {
            start_ms: 60_000, end_ms: 61_100, peak_ms: 60_500, pulses: 5,
            strength: 96, evidence: "test".into(),
        };
        app.finder.mode = Mode::Reactions;
        app.finder.scenes = analysis::reactions::scenes(&[], &[cue], 240_000);
        let item = Item::Reaction(0);
        assert!(app.load_item(item));
        let target = app.mark_target(item).unwrap();
        for mark in [SessionMark::Provisional, SessionMark::Pass] {
            let _ = app.update(Message::MarkSession(item, target.clone(), Some(mark)));
            assert_eq!(app.review_counts(), (1, 1));
            assert_eq!(app.session_mark(item), Some(mark));
        }
        app.finder.scenes[0].cue.peak_ms += 250;
        let _ = app.update(Message::MarkSession(item, target, Some(SessionMark::Approved)));
        assert_eq!(app.review_counts(), (0, 1));
        assert!(app.saved.as_ref().unwrap().feedback.is_empty() && !app.dirty);
    }

    #[test]
    fn speech_counts_use_only_current_queue_members_even_when_rated_rows_are_hidden() {
        let (_temp, mut app) = review_fixture();
        app.suggestions = [1_000, 20_000].into_iter().map(|start_ms| Suggestion {
            start_ms, end_ms: start_ms + 6_000, text: "Speech".into(),
            score: 20, reason: String::new(),
        }).collect();
        app.finder.moments.push(discovery::Moment {
            index: 1, start_ms: 20_000, end_ms: 26_000,
            score: 12, reason: String::new(), related: vec![0],
        });
        for proposed in [(1_000, 7_000), (40_000, 46_000)] {
            app.saved.as_mut().unwrap().feedback.set(Review {
                proposed, edited: proposed, judgment: Judgment::Good,
            }).unwrap();
        }
        app.finder.mode = Mode::Discover;
        assert_eq!(app.review_counts(), (0, 1));
        app.finder.mode = Mode::All;
        let _ = app.update(Message::ReviewFilter(ReviewFilter::Unreviewed));
        assert_eq!(app.review_order().len(), 1);
        assert_eq!(app.review_counts(), (1, 2));
        app.finder.mode = Mode::Picks;
        assert_eq!(app.review_counts(), (0, 2));
    }

    #[test]
    fn shortlist_filters_explicit_ratings_without_changing_coverage_clips_or_exports() {
        let (_temp, mut app) = review_fixture();
        app.finder.mode = Mode::All;
        app.suggestions = (0..5).map(|i| Suggestion {
            start_ms: i * 10_000, end_ms: i * 10_000 + 8_000,
            text: format!("Moment {i}"), score: i as u32, reason: String::new(),
        }).collect();
        let project = app.saved.as_mut().unwrap();
        for (i, judgment) in [Judgment::Good, Judgment::Reject, Judgment::NeedsTrim,
            Judgment::Abstain].into_iter().enumerate()
        {
            let start = i as u64 * 10_000;
            project.feedback.set(Review {
                proposed: (start, start + 8_000), edited: (start + 200, start + 7_900), judgment,
            }).unwrap();
        }
        let reviews = project.feedback.clone();
        app.export_mode = ExportMode::Resolve;
        app.output = "existing.otio".into();
        assert!(app.select_existing(0));
        app.finder.page = 2;
        app.suggestion_page = 2;
        let _ = app.update(Message::ReviewFilter(ReviewFilter::Shortlist));
        assert_eq!((app.finder.page, app.suggestion_page), (0, 0));
        assert_eq!(app.review_order(), [Item::Candidate(2), Item::Candidate(0)]);
        assert_eq!(app.timeline_candidates().iter().map(|t| t.0).collect::<Vec<_>>(), [2, 0]);
        assert_eq!(app.review_counts(), (4, 5));
        assert!(app.next_unreviewed().is_none());
        let _ = app.update(Message::ReviewFilter(ReviewFilter::Unreviewed));
        assert_eq!(app.suggestion_order, [4]);
        let _ = app.update(Message::ReviewFilter(ReviewFilter::Any));
        assert_eq!(app.suggestion_order, [4, 3, 2, 1, 0]);
        assert_eq!(app.saved.as_ref().unwrap().feedback, reviews);
        assert!(!app.dirty && !app.has_select_draft());
        assert_eq!((app.selected, app.selects.len()), (Some(0), 1));
        assert_eq!(app.feedback_range(), Some((1000, 4500)));
        assert_eq!(app.selects[0].label, "Keep");
        assert_eq!(app.export_mode, ExportMode::Resolve);
        assert_eq!(app.output, "existing.otio");
    }

    #[test]
    fn shortlist_keeps_explore_markers_in_sync_and_ignores_listening_marks() {
        let (_temp, mut app) = review_fixture();
        app.finder.mode = Mode::Discover;
        for index in 0..3 {
            let start_ms = index as u64 * 10_000 + 1_000;
            let end_ms = start_ms + 3500;
            app.suggestions.push(Suggestion {
                start_ms, end_ms, text: "Test".into(), score: 20, reason: String::new(),
            });
            app.finder.moments.push(discovery::Moment {
                start_ms, end_ms, index, score: 20, reason: String::new(), related: vec![],
            });
        }
        assert!(app.load_item(Item::Candidate(1)));
        // Existing project judgments must still drive the same filters.
        let key = app.feedback_target().unwrap();
        app.saved.as_mut().unwrap().feedback.set(Review {
            proposed: key, edited: key, judgment: Judgment::Good,
        }).unwrap();
        let _ = app.update(Message::ReviewFilter(ReviewFilter::Unreviewed));
        assert_eq!(app.review_order(), [Item::Candidate(0), Item::Candidate(2)]);
        let _ = app.update(Message::ReviewFilter(ReviewFilter::Shortlist));
        assert_eq!(app.review_order(), [Item::Candidate(1)]);
        assert_eq!(app.timeline_candidates()[0].0, 1);
        assert!(app.saved.as_mut().unwrap().feedback.remove(key));
        app.refresh_suggestions();
        assert!(app.timeline_candidates().is_empty() && app.review_order().is_empty());
        let _ = app.update(Message::MomentMode(Mode::Picks));
        assert_eq!(app.review_order(), [Item::Pick(0), Item::Pick(1)]);
        assert!(app.load_item(Item::Pick(0)));
        let target = app.mark_target(Item::Pick(0)).unwrap();
        let _ = app.update(Message::MarkSession(Item::Pick(0), target, Some(SessionMark::Approved)));
        let _ = app.update(Message::MomentMode(Mode::Discover));
        assert!(app.review_order().is_empty());
        assert_eq!(app.review_counts(), (0, 3));
    }

    #[test]
    fn listening_handles_do_not_change_a_cut_or_silently_add_a_duplicate() {
        let mut app = fixture();
        assert!(app.select_existing(0));
        assert!(app.load_item(Item::Pick(0)));
        assert_eq!(app.selected, None);
        assert_eq!(app.label, "First");
        assert_eq!(app.role, Role::Clip);
        assert!(app.status.contains("separate clip"));
        assert_eq!(app.selects.len(), 1);
        assert_eq!(app.selects[0].label, "Keep");
        assert_eq!(app.selects[0].role, Role::Broll);
        let item = Item::Pick(1);
        let _ = app.update(Message::Audition(item,Action::Read));
        assert_eq!(app.panel, Panel::Transcript);
        assert_eq!(app.current_item(),Some(item));
        assert_eq!(app.listening_bounds(item,Action::Context),Some((47000,113000)));
        assert_eq!(app.listening_bounds(item,Action::Opening),Some((50000,64000)));
        assert_eq!(app.listening_bounds(item,Action::Ending),Some((96000,110000)));
        assert_eq!(app.listening_bounds(item,Action::Wider),Some((25000,135000)));
        assert_eq!(app.feedback_range(),Some((55000,105000)));
        assert!(app.active_feedback.is_none() && !app.dirty);
        let _ = app.update(Message::Start("54.1".into()));
        let _ = app.update(Message::Audition(Item::Pick(0),Action::Context));
        assert_eq!(app.start,"54.1");
        assert_eq!(app.listening_bounds(item,Action::Opening),Some((49100,63100)));
        assert_eq!(app.selects[0].start_ms,1000);
        assert!(!app.load_item(Item::Pick(3)));
    }

    #[test]
    fn matching_reaction_can_only_be_added_as_an_explicit_new_clip() {
        let mut app = fixture();
        let cue = analysis::laughter::Cue {
            start_ms: 60_000, end_ms: 61_100, peak_ms: 60_500, pulses: 5,
            strength: 96, evidence: "test".into(),
        };
        app.finder.scenes = analysis::reactions::scenes(&[], &[cue], 240_000);
        let scene = &app.finder.scenes[0];
        app.selects[0].start_ms = scene.start_ms;
        app.selects[0].end_ms = scene.end_ms;
        assert!(app.load_item(Item::Reaction(0)));
        assert_eq!(app.selected, None);
        assert_eq!(app.selects.len(), 1);
        let _ = app.update(Message::Label("Separate".into()));
        let _ = app.update(Message::AddSelect);
        assert_eq!(app.selects.len(), 2);
        assert_eq!(app.selects[0].label, "Keep");
        assert_eq!(app.selects[1].label, "Separate");
    }

    #[test]
    fn next_unrated_and_timeline_follow_filtered_order_and_wrap() {
        let (_temp,mut app)=review_fixture();
        app.finder.mode=Mode::All;
        app.suggestions=(0..=BATCH).map(|i| Suggestion{
            start_ms:i as u64*10000,end_ms:i as u64*10000+8000,
            text:format!("Moment {i}"),score:i as u32,reason:"test".into()
        }).collect();
        app.refresh_suggestions();
        assert_eq!(app.timeline_candidates()[0].0,BATCH);
        for i in (0..=BATCH).rev() {
            let _=app.update(Message::NextUnreviewed);
            assert_eq!(app.current_item(),Some(Item::Candidate(i)));
            assert_eq!(app.suggestion_page,(BATCH-i)/BATCH);
        }
        assert_eq!(app.next_unreviewed(),Some((0,BATCH)));
        let _=app.update(Message::Chronological(true));
        assert_eq!(app.timeline_candidates()[0].0,0);
        app.finder.mode=Mode::Picks;
        assert!(app.timeline_candidates().is_empty());
    }

    #[test]
    fn all_mode_navigation_follows_visible_order_across_pages() {
        let mut app = fixture();
        app.finder.mode = Mode::All;
        app.suggestions = (0..=BATCH).map(|i| Suggestion {
            start_ms: i as u64 * 10_000, end_ms: i as u64 * 10_000 + 8_000,
            text: format!("Moment {i}"), score: i as u32, reason: String::new(),
        }).collect();
        app.suggestion_order = (0..=BATCH).rev().collect();
        let _ = app.audition(Item::Candidate(0), Action::Read);
        assert_eq!(app.suggestion_page, 1);
        let _ = app.audition(Item::Candidate(1), Action::Read);
        assert_eq!(app.suggestion_page, 0);
    }

    #[test]
    fn cancelled_rescan_keeps_cues_but_failure_invalidates_them_without_touching_edits() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("source.mp4");
        std::fs::write(&path, b"fixture").unwrap();
        let project = Project::new(&path, vec![]).unwrap();
        let sha = project.source_sha256.clone();
        let mut app = fixture();
        app.source = project.source.to_string_lossy().into_owned();
        app.loaded = Some((project.source.clone(), 240_000));
        app.saved = Some(project);
        app.finder.mode = Mode::Reactions;
        app.finder.scanned = true;
        app.finder.events.push(analysis::laughter::Cue {
            start_ms: 60_000, end_ms: 61_100, peak_ms: 60_500, pulses: 5,
            strength: 96, evidence: "test".into(),
        });
        app.finder.scenes = app.reaction_scenes(240_000);
        assert!(app.load_item(Item::Reaction(0)));
        let _ = app.update(Message::Start("35.4".into()));
        for (id, cancelled) in [(1, true), (2, false)] {
            app.finder.scanning = true;
            app.review_run = Some(ReviewRun {
                id, source: sha.clone(), stop: Arc::new(AtomicBool::new(cancelled)),
            });
            let _ = app.receive_laughter(id, sha.clone(), Err("Source changed".into()));
            assert_eq!(app.finder.scanned, cancelled);
            assert_eq!(app.finder.events.len(), usize::from(cancelled));
            assert_eq!(app.finder.scenes.len(), usize::from(cancelled));
            assert_eq!(app.current_item(), cancelled.then_some(Item::Reaction(0)));
            assert_eq!(app.start, "35.4");
            assert!(app.has_select_draft());
        }
        assert_eq!(app.finder.mode, Mode::Discover);
        assert!(app.acoustic_status.contains("Source changed"));
    }

    #[test]
    fn audio_ties_respect_context_chronology_and_uncertainty() {
        let mut app = fixture();
        let proposal = |a,score| Suggestion { start_ms:a, end_ms:a+20000, score,
            reason:"text".into(), text:"review".into() };
        app.suggestions = vec![proposal(10000,50),proposal(30000,50),proposal(50000,51)];
        let cue = |peak_ms, strength| analysis::laughter::Cue {
            start_ms:peak_ms-600, end_ms:peak_ms+600, peak_ms, pulses:5,
            strength, evidence:"pulses".into()
        };
        app.finder.events = vec![cue(22000,60),cue(40000,110)];
        app.finder.scanned = true;
        app.chronological = false;
        app.refresh_audio_order();
        assert_eq!(app.suggestion_order, [2,1,0]);
        assert!(app.priority_cue(10000, 40000).is_none());
        assert_eq!(app.priority_cue(30000,50000).unwrap().peak_ms,40000);
        assert_eq!(app.suggestions[1].end_ms,50000);
        app.chronological = true;
        app.refresh_audio_order();
        assert_eq!(app.suggestion_order, [0,1,2]);
        app.chronological = false;
        app.finder.scanned = false;
        app.refresh_audio_order();
        assert_eq!(app.suggestion_order, [2,0,1]);
    }

    #[test]
    fn reactions_work_without_asr_and_weaker_cues_are_opt_in() {
        let mut app = fixture();
        let hit = |start, strength| analysis::laughter::Cue {
            start_ms:start, end_ms:start+1100, peak_ms:start+500, pulses:5,
            strength,evidence:"test".into()
        };
        app.finder.scanned = true;
        app.finder.events = vec![hit(60_000,96),hit(170_000,58)];
        app.finder.mode = Mode::Reactions;
        app.rebuild_discovery();
        assert_eq!(app.review_order(),vec![Item::Reaction(0)]);
        let item = Item::Reaction(0);
        assert!(app.load_item(item));
        assert_eq!(app.listening_bounds(item,Action::Cue),Some((55_000,67_100)));
        let before = app.feedback_range().unwrap();
        assert!(before.0 < 55_000 && before.1 > 67_100);
        let _ = app.update(Message::IncludeWeak(true));
        assert_eq!(app.review_order().len(),2);
        assert_eq!(app.feedback_range(),Some(before));
        assert_eq!(app.current_item(),None);
        assert_eq!(app.selects.len(),1);
        assert!(!app.dirty);
    }

    #[test]
    fn late_audio_results_cannot_replace_another_source() {
        let mut app = fixture();
        app.finder.scanning = true;
        let stop = Arc::new(AtomicBool::new(false));
        app.review_run = Some(ReviewRun { id:9, source:"new".into(), stop:stop.clone() });
        let _ = app.update(Message::AudioProgress(8,9000));
        let _ = app.update(Message::AudioScanned(8,"old".into(),Ok(vec![])));
        assert!(app.review_run.is_some() && app.finder.scanning);
        assert_eq!(app.finder.progress,0);
        let _ = app.update(Message::CancelAcoustics);
        assert!(stop.load(Ordering::Relaxed));
        let _ = app.update(Message::AudioScanned(9,"new".into(),Ok(vec![])));
        assert!(app.review_run.is_none() && !app.finder.scanned && !app.finder.scanning);
    }
}

#[cfg(test)]
mod integration_guards {
    use super::*;

    #[test]
    fn import_progress_waits_for_the_hash_and_stops_at_the_verified_file() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("source.mp4");
        std::fs::write(&path, vec![9u8; 1_200_000]).unwrap();
        let mut received = Vec::new();
        let project = Project::new_with_progress(&path, vec![], |p| received.push(p)).unwrap();
        assert_eq!(received.first(), Some(&0));
        assert_eq!(received.last(), Some(&100));
        assert!(received.windows(2).all(|pair| pair[0] < pair[1]));
        std::fs::write(&path, b"changed").unwrap();
        assert!(analysis::laughter::scan(&project, 20_000, &AtomicBool::new(false), |_| {})
            .unwrap_err().contains("changed"));
    }

    #[test]
    fn missing_speech_settings_never_launch_work_or_replace_existing_fields() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("whisper-setup.json");
        std::fs::write(&file, b"{}").unwrap();
        let mut app = App { decoder_path:"keep".into(), ..App::default() };
        let _ = app.update(Message::Picked(dialogs::Kind::LocalSetup, Ok(Some(file))));
        assert!(!app.busy && !app.auto_analyze && !app.jobs.running());
        assert_eq!(app.decoder_path, "keep");
        assert!(app.status.contains("whisper-setup"));
    }
}
