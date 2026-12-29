use iced::widget::column;
use super::*;
use finder::{Action, Item, Mode, ReviewFilter, SessionMark, BATCH};

pub(super) fn sample(words: &[Word], a: u64, b: u64) -> String {
    let from = words.partition_point(|w| w.start_ms < a);
    let to = words.partition_point(|w| w.start_ms < b);
    let words = &words[from..to.max(from)];
    let join = |group: &[Word]| group.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ");
    match words.len() {
        0 => "No timed speech here. Check the recording.".into(),
        1..=28 => join(words),
        n => format!("{}  …  {}", join(&words[..15]), join(&words[n-11..])),
    }.chars().take(230).collect()
}

fn control<'a>(item: Item, action: Action, label: &'static str, enabled: bool)
    -> iced::widget::Button<'a, Message>
{
    button(text(label).size(13))
        .style(if action == Action::Context { button::primary } else { button::secondary })
        .on_press_maybe(enabled.then_some(Message::Audition(item, action)))
}

fn evidence<'a>(app: &'a App, mut col: Column<'a, Message>) -> Column<'a, Message> {
    let enabled = ready(app);
    // Keep the evidence in the scrollable inspector and quick playback
    // alongside the timeline. A cue can be in the middle of an answer.
    use super::super::jobs::Edge;
    if let Some(((lo,hi), dialogue)) = app.timeline_dialogue() {
        if let Some((a,b)) = app.edge_bounds(Edge::Exchange) {
            let q = dialogue.question_ms;
            let r = dialogue.reply_ms;
            col = col.push(card(column![
                text("Suggested exchange · ASR").size(15),
                text(format!("Question {} · {}", tc(q),sample(&app.words,q,r))).size(13)
                    .color(crate::timeline::QUESTION),
                text(format!("Possible reply {} · {}",tc(r),sample(&app.words,r,hi))).size(13)
                    .color(crate::timeline::REPLY),
                text(format!("{} · Proposal {}–{}",dialogue.basis,tc(lo),tc(hi))).size(12).color(MUTED),
                button(text(format!("Play with context  {}–{}",tc(a),tc(b))).size(12))
                    .on_press_maybe(enabled.then_some(Message::CheckEdge(Edge::Exchange))),
                note("Check the speaker and the full answer. Adjust padding in Transcript. Your trim stays intact.")
            ].spacing(4)));
        }
    }
    let cues = app.timeline_cues();
    if !cues.is_empty() {
        let mut details = column![
            text("Audio cues in this cut").size(15).color(crate::timeline::REACTION),
            note("Points rank sounds. Speech can match. Check both sides with audio. Adjust padding in Transcript.")
        ].spacing(5);
        for c in cues {
            details = details.push(text(format!("{}–{} · {}",tc(c.start_ms),tc(c.end_ms),c.evidence)).size(13))
                .push(button(text(format!("Play peak {} · {} pts",tc(c.peak_ms),c.strength)).size(12))
                    .style(button::secondary)
                    .on_press_maybe(enabled.then_some(Message::CheckEdge(Edge::Reaction(c.peak_ms)))));
            // A short excerpt can miss the setup. Offer the enclosing
            // reaction scene without switching items or resetting the trim.
            let edge = Edge::ReactionScene(c.peak_ms);
            if let Some((a, b)) = app.edge_bounds(edge) {
                details = details.push(
                    button(text(format!("Play scene  {}–{}", tc(a), tc(b))).size(12))
                        .on_press_maybe(enabled.then_some(Message::CheckEdge(edge))),
                );
            }
        }
        col = col.push(card(details));
    }
    col
}

fn decisions(app: &App) -> Column<'_, Message> {
    use crate::app::operator::REASONS;
    let aim = app.current_aim();
    let book = app.progress.book.as_ref();
    let enabled = ready(app) && book.is_some();
    let key = app.feedback_target();
    let current = key.and_then(|k| app.reviews()?.get(k));
    let rate = |label, judgment| button(text(label).size(12)).padding([6, 7])
        .on_press_maybe(aim.filter(|_| enabled).map(|a| Message::Rate(a, Some(judgment))));
    let mut col = column![
        row![
            rate("KEEP", Judgment::Good).style(button::success),
            rate("NOT A CLIP", Judgment::Reject),
            rate("WRONG BOUNDARY", Judgment::NeedsTrim)
        ].spacing(4),
        row![
            pick_list(REASONS, REASONS.into_iter().find(|r| r.key() == app.progress.reason), Message::Reason)
                .text_size(12).padding(5),
            checkbox("Play next", !app.progress.stay).text_size(12).on_toggle(Message::AutoNext),
        ].spacing(8).align_y(Alignment::Center)
    ].spacing(5);
    let state = current.map(|r| {
        let origin = if book.is_some_and(|b| b.is_operator(r.proposed)) { "Saved" } else { "Legacy" };
        format!("{origin} · {} · {}–{}", r.judgment.label(),tc(r.edited.0),tc(r.edited.1))
    }).unwrap_or_else(|| "Unrated".into());
    col = col.push(row![
        text(state).size(12).width(Length::Fill),
        rate("Abstain", Judgment::Abstain).style(button::secondary),
        button(text("Clear").size(12)).padding([5,6]).style(button::secondary)
            .on_press_maybe(aim.filter(|_| enabled && current.is_some() && !app.has_select_draft())
                .map(|a| Message::Rate(a, None)))
    ].align_y(Alignment::Center).spacing(3));
    if aim.is_none() {
        col.push(note("Enter valid In and Out times to decide."))
    } else if !app.can_leave_review() {
        col.push(note("Pending clip or caption edits will keep this item open."))
    } else if app.feedback_range() != key {
        let (a,b) = app.feedback_range().unwrap();
        col.push(text(format!("Save correction {}–{} with this decision.", tc(a),tc(b))).size(12).color(ACCENT))
    } else {
        col.push(note("Adjust In/Out to include a correction. Keep saves a rating only."))
    }
}

fn review_progress(app: &App) -> Column<'_, Message> {
    let book = app.progress.book.as_ref();
    let available = ready(app) && book.is_some();
    let free = available && !app.has_select_draft() && !app.caption_draft();
    let (rated,total) = app.review_counts();
    let mut col = column![].spacing(4);
    if let Some(b) = book {
        let r = &b.reviews;
        let mut bar = row![text(format!("{rated}/{total} rated")).color(ACCENT).size(13)
            .width(Length::Fill)].align_y(Alignment::Center).spacing(4);
        let control = |name, action, yes: bool| button(text(name).size(12)).padding([5,6])
            .style(button::secondary).on_press_maybe(yes.then_some(action));
        if b.cursor.is_some() {
            bar = bar.push(control("Resume", Message::ResumeReview, free));
        } else if app.finder.mode == Mode::All && rated < total && app.finder.filter != ReviewFilter::Shortlist {
            bar = bar.push(control("Next unrated", Message::NextUnreviewed, free));
        }
        col = col.push(bar
            .push(control("Undo", Message::UndoReview, free && b.can_undo()))
            .push(control("Export JSON", Message::ExportFeedback, available && !r.is_empty())));
        if !r.is_empty() {
            col = col.push(text(format!("All ratings · {} keep · {} reject · {} trim · {} abstain",
                r.count(Judgment::Good), r.count(Judgment::Reject),
                r.count(Judgment::NeedsTrim), r.count(Judgment::Abstain))).size(12).color(MUTED));
            if b.legacy_count() != 0 {
                col = col.push(text(format!("Includes {} unverified legacy ratings.", b.legacy_count())).size(12).color(MUTED));
            }
        }
    } else if app.progress.loading {
        col = col.push(note("Loading local review history…"));
    }
    if !app.progress.notice.is_empty() {
        col = col.push(text(&app.progress.notice).size(12)
            .color(if app.progress.issue { Color::from_rgb(1.,0.72,0.50) } else { ACCENT }));
    }
    if app.progress.issue {
        col = col.push(button("Reload local reviews").on_press_maybe(ready(app).then_some(Message::ReloadReviews)));
    }
    col
}

pub(super) fn header(app: &App) -> Column<'_, Message> {
    let enabled = ready(app);
    let f = &app.finder;
    let mut choices = row![].spacing(5);
    for (mode, label) in [
        (Mode::Discover, "Explore".into()),
        (Mode::All, if f.filter == ReviewFilter::Any {
            format!("All {}", app.suggestion_order.len())
        } else { "All".into() }),
        (Mode::Reactions, format!("Reactions {}", f.scenes.len())),
        (Mode::Picks, format!("Picks {}", f.picks.len())),
    ] {
        if (mode == Mode::Picks && f.picks.is_empty())
            || (mode == Mode::Reactions && !f.scanned) { continue }
        choices = choices.push(button(text(label).size(13))
            .style(if f.mode == mode { button::primary } else { button::secondary })
            .on_press(Message::MomentMode(mode)));
    }
    let mut tools = row![].spacing(6);
    if !f.scanning || app.review_run.is_none() {
        let label = if f.scanned { "Rescan audio" } else { "Scan for laughter" };
        tools = tools.push(button(text(label).size(13))
            .on_press_maybe((enabled && app.review_run.is_none()).then_some(Message::ScanLaughter)));
    }
    if dialogs::available() {
        tools = tools.push(button(text("Load picks").size(13)).style(button::secondary)
            .on_press_maybe(enabled.then_some(Message::Browse(dialogs::Kind::ReviewList))));
    }
    let mut col = column![choices, tools].spacing(7);
    let note_text = match f.mode {
        Mode::Discover => "Speech cues across the recording. Check setup, delivery and ending in A/V.",
        Mode::All if app.podcast_mode => "Questions with possible replies. Reaction words come from ASR. Use Play to hear the exchange.",
        Mode::All => "All speech proposals. Counts and punctuation alone cannot establish humor.",
        Mode::Reactions => "Possible laughter in the audio. Speech and beats can match. Quiet laughs can be missed.",
        Mode::Picks => "Local review list for this source. Listen before adding a clip.",
    };
    col = col.push(note(note_text));
    if matches!(f.mode, Mode::Discover | Mode::All) && !app.suggestions.is_empty() {
        let mut filters = row![].spacing(5);
        for (filter, label) in [
            (ReviewFilter::Any, "Any rating"),
            (ReviewFilter::Unreviewed, "Unreviewed"),
            (ReviewFilter::Shortlist, "Shortlist"),
        ] {
            filters = filters.push(button(text(label).size(13))
                .style(if f.filter == filter { button::primary } else { button::secondary })
                .on_press_maybe(enabled.then_some(Message::ReviewFilter(filter))));
        }
        col = col.push(filters);
        if f.filter == ReviewFilter::Shortlist {
            col = col.push(note("Keep and Wrong boundary, including older project ratings. This filter leaves your clips and exports unchanged."));
            if f.mode == Mode::Discover {
                col = col.push(note("Open All to include grouped alternatives."));
            }
        }
    }
    if f.mode == Mode::Reactions {
        col = col.push(checkbox("Include weaker audio cues", f.include_weak)
            .text_size(13).on_toggle(Message::IncludeWeak));
    }

    if matches!(f.mode, Mode::All | Mode::Discover) && !app.words.is_empty() {
        // Keep the actions above variable-length evidence so moving through
        // the queue does not move the decision buttons under the pointer.
        if app.feedback_target().is_some() && matches!(app.current_item(), Some(Item::Candidate(_))) {
            col = col.push(card(decisions(app)));
        }
        col = col.push(review_progress(app));
    }
    if f.mode == Mode::Discover && f.moments.is_empty() {
        return evidence(app, col).push(note("Drop a local picks JSON here or scan the audio to review without a transcript."));
    }
    if matches!(f.mode, Mode::Picks | Mode::Reactions) {
        let (rated,total) = app.review_counts();
        col = col.push(text(format!("{rated}/{total} marked · This session only")).size(13).color(ACCENT));
    }
    let items = app.review_order();
    if f.mode == Mode::All && f.filter == ReviewFilter::Shortlist && items.is_empty() {
        col = col.push(note("No shortlisted proposals in this list. Choose Any rating to see all candidates."));
    }
    let page = f.page.min(items.len().saturating_sub(1) / BATCH);
    let offset = page * BATCH;
    let current = app.current_item();
    let active = items.iter().position(|item| Some(*item) == current);
    let switches = enabled && !app.has_select_draft() && !app.caption_draft();
    if enabled && !switches && !app.can_leave_review() {
        col = col.push(note("Apply or discard pending edits to switch moments."));
    }
    if let Some(pos) = active {
        let item = items[pos];
        let detail = match item {
            Item::Reaction(i) => {
                let s = &f.scenes[i];
                format!("Possible laughter at {} · {}", tc(s.cue.peak_ms), s.cue.evidence)
            }
            Item::Pick(i) => f.picks[i].title.clone(),
            Item::Candidate(i) if app.podcast_mode => app.suggestions[i].reason.clone(),
            Item::Candidate(i) => format!("Speech at {} · {}", tc(app.suggestions[i].start_ms),
                app.finder.moments.iter().find(|m| m.index == i)
                    .map_or("Check context", |m| m.reason.as_str())),
        };
        let mut active_controls = column![
            row![
                text(format!("Review {} / {}", pos + 1, items.len())).color(ACCENT).width(Length::Fill),
                button(text("Back").size(13)).on_press_maybe(pos.checked_sub(1)
                    .filter(|_| switches).map(|k| Message::Audition(items[k], Action::Context))),
                button(text("Next + play").size(13)).style(button::primary)
                    .on_press_maybe(items.get(pos+1).filter(|_| switches)
                        .map(|&next| Message::Audition(next, Action::Context))),
            ].spacing(5).align_y(Alignment::Center),
            text(detail).size(14),
            row![
                control(item, Action::Context, "Play context", enabled),
                control(item, Action::Wider, "Wider", enabled),
                control(item, Action::Read, "Read", enabled && !app.words.is_empty()),
            ].spacing(5),
            row![
                control(item, Action::Opening, "Across In", enabled),
                control(item, Action::Ending, "Across Out", enabled),
            ].spacing(5),
            note("Check each cut with up to 5 s outside and 9 s inside. Wider adds up to 30 s per side.")
        ].spacing(6);
        if let Item::Reaction(_) = item {
            active_controls = active_controls.push(control(item, Action::Cue, "Replay cue with both sides", enabled));
        }
        if let Some(target) = app.mark_target(item) {
            let current = app.session_mark(item);
            let mut marks = row![].spacing(4);
            for (mark, label) in [
                (Some(SessionMark::Provisional), "Provisional"),
                (Some(SessionMark::Approved), "Approve for edit"),
                (Some(SessionMark::Pass), "Pass"),
                (None, "Clear"),
            ] {
                marks = marks.push(
                    button(text(label).size(12)).padding([4, 6])
                        .style(if current == mark && mark.is_some() { button::primary } else { button::secondary })
                        .on_press_maybe((enabled && (mark.is_some() || current.is_some()))
                            .then(|| Message::MarkSession(item, target.clone(), mark))),
                );
            }
            let state = current.map_or("Unmarked", SessionMark::label);
            active_controls = active_controls.push(marks)
                .push(text(format!("{state} · Applies only to the current In and Out.")).size(12).color(MUTED));
        } else if !matches!(item, Item::Candidate(_)) {
            active_controls = active_controls.push(note("Check the recording and range before marking."));
        }
        col = col.push(card(active_controls));
    }
    col = evidence(app, col);
    if f.mode == Mode::All { return col; }
    let mut nav = row![
        text(if items.is_empty() { "No matches".into() } else {
            format!("{}–{} of {}", offset+1, (offset+BATCH).min(items.len()), items.len())
        }).width(Length::Fill).size(14)
    ].spacing(5).align_y(Alignment::Center);
    if items.len() > BATCH {
        nav = nav.push(button(text("Prev").size(13)).on_press_maybe(page.checked_sub(1).map(Message::FinderPage)))
            .push(button(text("Next 12").size(13))
                .on_press_maybe((offset+BATCH < items.len()).then_some(Message::FinderPage(page+1))));
    }
    col = col.push(nav);
    for (pos, &item) in items.iter().enumerate().skip(offset).take(BATCH) {
        let (a, b, headline, reason) = match item {
            Item::Candidate(i) => {
                let s = &app.suggestions[i];
                let Some(m) = f.moments.iter().find(|m| m.index == i) else {continue};
                let mut reason = m.reason.clone();
                if !m.related.is_empty() {
                    reason.push_str(&format!(" · {} similar in All", m.related.len()));
                }
                let judgment = app.reviews().and_then(|p| p.get((s.start_ms,s.end_ms)))
                    .map(|r| r.judgment.label()).unwrap_or("");
                let head = format!("{}   {:.0} s  {judgment}", tc(s.start_ms), (s.end_ms-s.start_ms) as f64 / 1000.);
                (s.start_ms, s.end_ms, head, reason)
            }
            Item::Pick(i) => {
                let p = &f.picks[i];
                (p.start_ms, p.end_ms, p.title.clone(),
                    format!("{} – {}  ·  Check both cuts", tc(p.start_ms), tc(p.end_ms)))
            }
            Item::Reaction(i) => {
                let s = &f.scenes[i];
                (s.start_ms, s.end_ms, format!("Possible laughter at {}", tc(s.cue.peak_ms)),
                    format!("{} – {}  ·  {}\n{}", tc(s.start_ms), tc(s.end_ms), s.cue.evidence, s.reason))
            }
        };
        let on = current == Some(item);
        let headline = match app.session_mark(item) {
            Some(mark) => format!("{headline} · {}", mark.label()),
            None => headline,
        };
        let usable = switches || (on && enabled);
        let mut buttons = row![control(item, Action::Context, "Play context", usable)].spacing(5);
        if matches!(item, Item::Reaction(_)) {
            buttons = buttons.push(control(item, Action::Cue, "Cue", usable));
        }
        buttons = buttons.push(control(item, Action::Ending, "End", usable))
            .push(control(item, Action::Read, "Read", usable && !app.words.is_empty()));
        let mut body = column![
            text(format!("{:02}   {headline}", pos + 1)).size(16).color(if on { Color::WHITE } else { ACCENT }),
            text(sample(&app.words, a, b)).size(14),
            text(reason).size(13).color(MUTED),
        ].spacing(6);
        if f.mode == Mode::Discover && f.scanned {
            if let Some(c) = app.priority_cue(a,b) {
                body = body.push(text(format!("Possible laughter at {} · verify by ear", tc(c.peak_ms)))
                    .size(13).color(ACCENT));
            }
        }
        col = col.push(card(body.push(buttons).width(Length::Fill)));
    }
    col
}
