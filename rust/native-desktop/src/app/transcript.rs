//! Read-only, source-indexed presentation. Context never changes the cut or captions.
use super::{analysis, Word};

const CONTEXT_MS: u64 = 8_000;
const GAP_MS: u64 = 1_200;

/// A quick cue for the active cut, independent of any external subtitle file.
/// Whisper times can drift, so never certify an edge from missing words.
pub(super) fn edge_note(words: &[Word], start: u64, end: u64) -> Option<String> {
    if start >= end || words.is_empty() { return None; }
    let right = words.partition_point(|w| w.start_ms < end);
    let left = words[..right].partition_point(|w| w.start_ms < start);
    // Include a preceding timed word crossing In. Starts are ordered, ends
    // can overlap. The transcript pane provides the full overlap view.
    let first = if left > 0 && words[left - 1].end_ms > start { left - 1 } else { left };
    let slice = &words[first..right];
    if slice.is_empty() {
        return Some("No nearby timed words in this range. Check the audio.".into());
    }
    let excerpt = |s: &[Word]| s.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ");
    let opening = excerpt(&slice[..slice.len().min(4)]);
    let closing = excerpt(&slice[slice.len().saturating_sub(4)..]);
    let tight_in = slice[0].start_ms <= start.saturating_add(120);
    let tight_out = slice[slice.len()-1].end_ms >= end.saturating_sub(120);
    let cue = match (tight_in, tight_out) {
        (true, true) => "Check both edges",
        (true, false) => "Check In",
        (false, true) => "Check Out",
        _ => "Listen to verify",
    };
    Some(format!("Transcript · In “{opening}” · Out “{closing}” · {cue}"))
}

#[derive(Debug)]
pub(super) struct Entry {
    pub index: usize,
    pub selected: bool,
    pub check_audio: bool,
}

#[derive(Debug, Default)]
pub(super) struct Window {
    pub entries: Vec<Entry>,
    // Positions between entries, including silence and cuts inside words.
    pub in_at: usize,
    pub out_at: usize,
}

pub(super) fn window(words: &[Word], start: u64, end: u64) -> Window {
    with_context(words, start, end, CONTEXT_MS)
}

pub fn with_context(words: &[Word], start: u64, end: u64, margin: u64) -> Window {
    if start >= end {
        return Window::default();
    }
    let from = start.saturating_sub(margin);
    let to = end.saturating_add(margin);
    // Starts are ordered but overlapping word ends need not be. Filter by
    // actual overlap, keeping the original indices for playback and editing.
    let mut entries = words[..words.partition_point(|w| w.start_ms < to)]
        .iter()
        .enumerate()
        .filter(|(_, w)| w.end_ms > from)
        .map(|(index, w)| Entry {
            index,
            selected: w.start_ms < end && w.end_ms > start,
            check_audio: false,
        })
        .collect::<Vec<_>>();
    for run in entries.chunk_by_mut(|a, b| b.index == a.index + 1) {
        let left = run[0].index.saturating_sub(analysis::HINT_CONTEXT);
        let right = (run[run.len() - 1].index + 1 + analysis::HINT_CONTEXT).min(words.len());
        let hints = analysis::review_hints(&words[left..right]);
        for entry in run {
            entry.check_audio = hints[entry.index - left];
        }
    }
    let out_at = entries.partition_point(|e| words[e.index].start_ms < end);
    let in_at = entries.iter().position(|e| e.selected).unwrap_or(out_at);
    Window { entries, in_at, out_at }
}

/// Prefer sentence breaks. Limit shaping work for punctuation-free speech
/// without truncating the transcript or requiring page changes.
pub(super) fn paragraphs<'a>(
    entries: &'a [Entry],
    words: &'a [Word],
) -> impl Iterator<Item = &'a [Entry]> {
    let mut at = 0;
    std::iter::from_fn(move || {
        let first = entries.get(at)?;
        let start = at;
        at += 1;
        while at < entries.len() && at - start < 48 {
            let prev = &words[entries[at - 1].index];
            let next = &entries[at];
            if next.selected != first.selected
                || next.index != entries[at - 1].index + 1
                || words[next.index].start_ms.saturating_sub(prev.end_ms) > GAP_MS
                || (at - start >= 14 && prev.text.ends_with(['.', '?', '!']))
            {
                break;
            }
            at += 1;
        }
        Some(&entries[start..at])
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(text: &str, start_ms: u64, end_ms: u64) -> Word {
        Word { text: text.into(), start_ms, end_ms, confidence: Some(0.99) }
    }

    #[test]
    fn ninety_three_point_nine_seconds_are_continuous_with_bounded_context() {
        let words: Vec<_> = (0..400)
            .map(|i| word(&i.to_string(), i * 300, i * 300 + 300))
            .collect();
        let view = window(&words, 12_000, 105_900);
        assert_eq!(view.entries[view.in_at].index, 40);
        assert_eq!(view.entries[view.out_at].index, 353);
        let rendered: Vec<_> = paragraphs(&view.entries, &words).flatten().collect();
        assert_eq!(rendered.iter().filter(|e| e.selected).count(), 313);
        let indices: Vec<_> = rendered.iter().map(|e| e.index).collect();
        assert_eq!(indices, (13..380).collect::<Vec<_>>());
    }

    #[test]
    fn export_edge_note_reports_tight_words_without_certifying_the_cut() {
        let words = [word("wait", 200, 550), word("here", 600, 1100), word("but", 1400, 2000)];
        let note = edge_note(&words, 400, 1700).unwrap();
        assert!(note.contains("wait here but") && note.contains("Check both edges"));
        assert!(edge_note(&words, 0, 2000).unwrap().contains("Check Out"));
        assert!(edge_note(&words, 0, 1400).unwrap().contains("Listen to verify"));
        assert!(!edge_note(&words, 0, 1400).unwrap().contains("but"));
        assert!(edge_note(&words, 2200, 2600).unwrap().contains("No nearby"));
        assert!(edge_note(&[], 200, 800).is_none());
    }

    #[test]
    fn silence_invalid_order_and_clip_inside_a_word() {
        let words = [
            word("left", 0, 200),
            word("right", 500, 1_000),
        ];
        let silence = window(&words, 200, 500);
        assert_eq!((silence.in_at, silence.out_at), (1, 1));
        assert!(silence.entries.iter().all(|e| !e.selected));
        assert!(window(&words, 500, 500).entries.is_empty());
        assert!(window(&words, 500, 0).entries.is_empty());
        let partial = window(&words, 510, 540);
        assert_eq!((partial.in_at, partial.out_at), (1, 2));
        assert_eq!(partial.entries[1].index, 1);
    }

    #[test]
    fn overlapping_clocks_keep_original_word_links_and_skip_holes() {
        let words = [
            word("long", 0, 15_000),
            word("earlier", 1_000, 1_100),
            word("now", 14_000, 16_001),
            word("next", 16_000, 16_500),
        ];
        let view = window(&words, 14_000, 16_000);
        let indices: Vec<_> = view.entries.iter().map(|e| (e.index, e.selected)).collect();
        assert_eq!(indices, [(0, true), (2, true), (3, false)]);
        assert_eq!(paragraphs(&view.entries, &words).count(), 3);
    }

    #[test]
    fn sigh_runs_keep_gaps_and_overlapping_end_word() {
        let mut words: Vec<_> = [0, 2, 30, 32, 34, 36, 38, 40, 42].into_iter()
            .map(|s| word("*Sigh*", s * 1000, s * 1000 + 2000)).collect();
        words.extend([
            word("Are", 44000, 44400), word("we", 44400, 44660),
            word("rolling?", 44660, 46000), word("*Sigh*", 46000, 48000)
        ]);
        let original = words.clone();
        let all = window(&words, 0, 46700);
        assert_eq!(paragraphs(&all.entries, &words).next().unwrap().len(), 2);
        let selected = window(&words, 29500, 46700);
        assert_eq!(selected.entries[0].index, 2);
        assert!(selected.entries.last().unwrap().selected);
        for e in &selected.entries {
            assert_eq!(e.check_audio, words[e.index].text.starts_with('*'));
        }
        assert_eq!(words, original);
    }

    #[test]
    fn repeated_descriptions_do_not_taint_following_answer() {
        let mut words = Vec::new();
        for (i, t) in "*Sounds of a glass of glass* *Sounds of a glass of glass of glass* Are you nervous? Not really."
            .split_whitespace().enumerate()
        {
            let start = i as u64 * 400;
            words.push(word(t, start, start + 400));
        }
        let view = window(&words, 1_200, 6_800);
        assert!(view.entries[..14].iter().all(|e| e.check_audio));
        assert!(view.entries[14..].iter().all(|e| !e.check_audio));
        assert_eq!((view.in_at, view.out_at), (3, 17));
    }

    #[test]
    fn hint_crosses_the_visible_left_boundary_without_leaking_hidden_words() {
        let words: Vec<_> = "Sounds of a glass of glass sounds of a glass of glass. Yes yes"
            .split_whitespace().enumerate().map(|(i, t)| {
                let at = i as u64 * 1_000;
                word(t, at, at + 1_000)
            }).collect();
        let view = window(&words, 14_000, 15_000);
        assert_eq!(view.entries[0].index, 6);
        assert!(view.entries[..6].iter().all(|e| e.check_audio));
        assert!(view.entries[6..].iter().all(|e| !e.check_audio));
    }
}
