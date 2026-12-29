//! Find scenes from measured audio, even where speech recognition found no candidate.
//! A cue belongs inside a review window. Its timestamp is never a requested edit.
use super::{laughter::Cue, review_hints, Word};
use std::cmp::Reverse;

#[derive(Clone, Debug)]
pub struct Scene {
    pub start_ms: u64,
    pub end_ms: u64,
    pub cue: Cue,
    pub count: usize,
    pub score: u32,
    pub reason: String,
}

fn ends(w: &Word) -> bool {
    w.text.trim_end_matches(['"', '”', ')']).ends_with(['.', '?', '!'])
}

fn prompt(words: &[Word], i: usize) -> bool {
    let Some(w) = words.get(i) else { return false };
    matches!(w.text.to_ascii_lowercase().as_str(),
        "who" | "what" | "when" | "why" | "how" | "remember" | "where")
}

// Look for a plausible new thought or an earlier question. Follow through
// intervening turns after the cue until a pause or sentence end.
fn scene(words: &[Word], hints: &[bool], cues: &[Cue], duration: u64) -> Scene {
    let first = cues[0].start_ms;
    let last = cues.iter().map(|c| c.end_ms).max().unwrap();
    let cue = cues.iter().max_by_key(|c| c.strength).unwrap().clone();
    let from = first.saturating_sub(50_000);
    let to = last.saturating_add(36_000).min(duration);
    let left = words.partition_point(|w| w.start_ms < from);
    let right = words.partition_point(|w| w.start_ms < to);
    let mut start = first.saturating_sub(24_000);
    let mut end = last.saturating_add(17_000).min(duration);
    let mut best = None;
    let mut tail = None;
    let mut before = 0;
    let mut after = 0;
    let mut suspect = 0;
    for i in left..right.min(left + 1536) {
        let w = &words[i];
        let delta = first.saturating_sub(w.start_ms);
        if delta >= 9_000 {
            let boundary = i == 0 || ends(&words[i-1])
                || w.start_ms.saturating_sub(words[i-1].end_ms) >= 700;
            let question = prompt(words, i) && !hints[i];
            if (boundary || question) && !hints[i] {
                let weight = 20 * i64::from(boundary) + 18 * i64::from(question)
                    - (delta.abs_diff(23_000) / 1000) as i64;
                if best.is_none_or(|(n, _)| weight > n) {
                    best = Some((weight, w.start_ms.saturating_sub(300)));
                }
            }
        }
        if w.end_ms >= last.saturating_add(9_000) && w.end_ms <= to && !hints[i] {
            let pause = words.get(i+1).is_none_or(|next| next.start_ms.saturating_sub(w.end_ms) >= 800);
            if (pause || ends(w)) && !w.text.ends_with('?') {
                let cost = (w.end_ms - last).abs_diff(16_000);
                if tail.is_none_or(|(n, _)| cost < n) {
                    tail = Some((cost, w.end_ms.saturating_add(450).min(duration)));
                }
            }
        }
        if w.start_ms >= first.saturating_sub(20_000) && w.start_ms < last.saturating_add(15_000) {
            if hints[i] { suspect += 1; }
            else if w.start_ms < first { before += 1; }
            else if w.start_ms >= last { after += 1; }
        }
    }
    if let Some((_, value)) = best { start = value; }
    if let Some((_, value)) = tail { end = value; }
    // Fallback clocks can land inside a word. Expand toward the outside.
    for w in &words[left..right.min(left + 1536)] {
        if w.start_ms < start && w.end_ms > start { start = w.start_ms; }
        if w.start_ms < end && w.end_ms > end { end = w.end_ms.min(to).max(end); }
    }
    let weak = suspect >= 6 && 2 * suspect >= before + after;
    let reason = if weak { "Repeated transcript. Check both sides" }
        else if before < 6 || after < 4 { "Sparse transcript. Check the recording" }
        else if best.is_some() && tail.is_some() { "Speech and boundary cues on both sides" }
        else { "Check the opening and continuation" };
    let score = cue.strength.min(140)
        + 4 * (cues.len().min(3) as u32 - 1)
        + 10 * u32::from(before >= 6 && after >= 4 && !weak)
        + 5 * u32::from(best.is_some()) + 5 * u32::from(tail.is_some());
    Scene { start_ms: start, end_ms: end, cue, count: cues.len(), score, reason: reason.into() }
}

pub fn scenes(words: &[Word], cues: &[Cue], duration: u64) -> Vec<Scene> {
    let mut sorted: Vec<_> = cues.iter().filter(|c| c.start_ms <= c.peak_ms
        && c.peak_ms < c.end_ms && c.end_ms <= duration && c.end_ms-c.start_ms <= 15_000)
        .cloned().collect();
    sorted.sort_by_key(|c| c.start_ms);
    let hints = review_hints(words);
    let mut grouped = Vec::new();
    let mut i = 0;
    while i < sorted.len() {
        let mut j = i + 1;
        while j < sorted.len() && sorted[j].start_ms.saturating_sub(sorted[j-1].end_ms) <= 10_000
            && sorted[j].end_ms - sorted[i].start_ms <= 35_000
        { j += 1; }
        grouped.push(scene(words, &hints, &sorted[i..j], duration));
        i = j;
    }
    grouped.sort_by_key(|s| (Reverse(s.score), s.start_ms));
    // Collapse nearby alternatives only if both peaks stay in the winner.
    let mut selected: Vec<Scene> = Vec::new();
    let mut positions = std::collections::BTreeMap::<u64, usize>::new();
    for s in grouped {
        let duplicate = positions.range(s.start_ms..s.end_ms).find_map(|(_, &k)| {
            let other: &Scene = &selected[k];
            let overlap = s.end_ms.min(other.end_ms).saturating_sub(s.start_ms.max(other.start_ms));
            let longest = (s.end_ms-s.start_ms).max(other.end_ms-other.start_ms);
            (overlap * 4 >= longest * 3 && s.cue.start_ms >= other.start_ms
                && s.cue.end_ms <= other.end_ms).then_some(k)
        });
        if let Some(k) = duplicate {
            selected[k].count += s.count;
        } else {
            positions.insert(s.cue.peak_ms, selected.len());
            selected.push(s);
        }
    }
    selected
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hit(ms: u64, strength: u32) -> Cue {
        Cue { start_ms: ms, end_ms: ms + 1100, peak_ms: ms + 500,
              pulses: 6, strength, evidence: String::new() }
    }
    fn word(start_ms: u64, text: &str) -> Word {
        Word { start_ms, end_ms: start_ms+450, text: text.into(), confidence: None }
    }

    #[test]
    fn no_text_alone_can_create_laughter_and_audio_can_find_an_unscripted_scene() {
        let words = vec![word(1200, "*laughter*"), word(2300, "haha")];
        assert!(scenes(&words, &[], 50000).is_empty());
        let list = scenes(&[], &[hit(25000, 92)], 50000);
        assert_eq!(list.len(), 1);
        assert_eq!((list[0].start_ms, list[0].end_ms), (1000,43100));
        assert!(list[0].reason.contains("Sparse"));
    }
    #[test]
    fn keeps_setup_and_followup_when_laugh_is_mid_sentence() {
        let words = vec![
            word(2000,"Earlier."),word(10000,"How"),word(10600,"come?"),
            word(29000,"Before"),word(33000,"after"),word(46500,"punchline."),
            word(58000,"Unrelated."),
        ];
        let list = scenes(&words, &[hit(30000,98)], 65000);
        assert_eq!(list[0].start_ms, 9700);
        assert_eq!(list[0].end_ms, 47400);
        assert!(list[0].cue.peak_ms < list[0].end_ms-15000);
    }
    #[test]
    fn coalesces_local_runs_and_prioritizes_stronger_audio_across_the_recording() {
        let items = scenes(&[], &[hit(1000,44),hit(200000,98),hit(207000,96),hit(398900,60)],400000);
        assert_eq!(items.len(),3);
        assert_eq!(items[0].count,2);
        assert_eq!(items[0].cue.peak_ms,200500);
        assert!(items[0].start_ms < 200000 && items[0].end_ms>208100);
        assert!(items.iter().any(|s| s.start_ms == 0));
        assert!(items.iter().any(|s| s.end_ms == 400000));
    }
    #[test]
    fn rejects_invalid_clocks_and_bounds_long_chains() {
        let inputs = (0..100).map(|i| hit(1000+i*3500,80)).collect::<Vec<_>>();
        let list = scenes(&[], &inputs, 349000);
        assert!(list.len() > 1);
        assert!(list.iter().all(|x| x.end_ms <= 349000 && x.end_ms-x.start_ms<=180000));
        let mut bad = hit(14000,90);
        bad.peak_ms = 12000;
        assert!(scenes(&[], &[bad], 60000).is_empty());
    }
}
