//! Text-only listening prompts. Genuine chants and repeated speech can match.
use super::{normalized_word, Word};

/// Include this much context on either side when reviewing a transcript slice.
pub const HINT_CONTEXT: usize = 16;

/// One flag per original word. A gap ends a run, even if the words match.
pub fn review_hints(words: &[Word]) -> Vec<bool> {
    let mut flags = vec![false; words.len()];
    let mut offset = 0;
    for run in words.chunk_by(|a, b| b.start_ms.saturating_sub(a.end_ms) <= 1_200) {
        mark_run(run, &mut flags[offset..offset + run.len()]);
        offset += run.len();
    }
    flags
}

fn mark_run(words: &[Word], flags: &mut [bool]) {
    // Descriptions such as *sound of glass* may span multiple timed tokens.
    // Retain original indices while skipping standalone punctuation in comparisons.
    let mut tokens = Vec::new();
    for (i, word) in words.iter().enumerate() {
        if word.text.starts_with('*') {
            if let Some(last) = words[i..]
                .iter()
                .take(HINT_CONTEXT)
                .position(|w| w.text.ends_with('*'))
            {
                flags[i..=i + last].fill(true);
            }
        }
        let token = normalized_word(&word.text);
        if !token.is_empty() {
            tokens.push((i, token));
        }
    }

    for (first, (start, _)) in tokens.iter().enumerate() {
        let window = &tokens[first..];
        let matches = |at: usize, count: usize| {
            window.get(at + count - 1).is_some_and(|(end, _)| {
                end - start < HINT_CONTEXT
                    && (0..count).all(|i| window[i].1 == window[at + i].1)
            })
        };
        // Require three copies for a single word or two-word phrase.
        for width in 1..=2 {
            if matches(width, 2 * width) {
                flags[*start..=window[3 * width - 1].0].fill(true);
            }
        }
        // Overlapping three-word matches also catch longer loops with small
        // variations. Leave the intervening words unmarked.
        for at in 3..=window.len().min(HINT_CONTEXT).saturating_sub(3) {
            if matches(at, 3) {
                flags[*start..=window[2].0].fill(true);
                flags[window[at].0..=window[at + 2].0].fill(true);
            }
        }
    }
}

/// Preserve the original boundaries and score unless a substantial part of
/// the proposal is suspect. A short emphasis or doubled three-word phrase
/// alone can prompt listening without changing the rank.
pub(super) fn score(words: &[Word]) -> (u32, String) {
    let flags = review_hints(words);
    let flagged = flags.iter().filter(|&&flag| flag).count();
    let discount = flagged >= 7 && 3 * flagged >= words.len();
    let cues = words
        .iter()
        .zip(flags)
        .filter(|(word, flag)| (!discount || !flag) && word.text.ends_with(['?', '!']))
        .count();
    let (count, reason) = if discount {
        (
            words.len() - flagged,
            format!(
                "Check audio. Possible repeats or sound descriptions in {flagged} of {} words. These words and their punctuation do not count toward the score.",
                words.len()
            ),
        )
    } else {
        (
            words.len(),
            format!(
                "{} timed words, {cues} question/exclamation cues. Review context.",
                words.len()
            ),
        )
    };
    ((count.min(150) + cues * 12) as u32, reason)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{suggest, suggestion_order};

    fn timed(sentence: &str, offset: u64) -> Vec<Word> {
        sentence
            .split_whitespace()
            .enumerate()
            .map(|(i, text)| Word {
                text: text.to_owned(),
                start_ms: offset + i as u64 * 700,
                end_ms: offset + i as u64 * 700 + 600,
                confidence: None,
            })
            .collect()
    }

    #[test]
    fn inflated_cues_drop_below_speech_without_losing_a_proposal() {
        let repeated = "GO! now? go now go now GO! NOW?";
        let speech = "I found the missing keys outside the office.";
        let mut words = timed(repeated, 1_000);
        words.extend(timed(speech, 15_000));
        let original = words.clone();
        let proposals = suggest(&words, 25_000);
        assert_eq!(proposals.len(), 2);
        assert_eq!(proposals[0].text, speech);
        assert_eq!(proposals[0].score, 8);
        assert_eq!(proposals[1].text, repeated);
        assert_eq!(proposals[1].score, 0);
        assert!(proposals[1].reason.contains("Check audio"));
        assert_eq!((proposals[1].start_ms, proposals[1].end_ms), (500, 7_200));
        assert_eq!(suggestion_order(&proposals, true), [1, 0]);
        assert_eq!(words, original);
    }

    #[test]
    fn slight_variations_and_detached_punctuation_keep_following_question() {
        let words = timed(
            "falling on the floor , falling onto the floor . Falling on the floor! Ready now?",
            0,
        );
        let hints = review_hints(&words);
        assert!(hints[..4].iter().all(|&f| f));
        assert!(!hints[6]); // changed preposition
        assert_eq!(&hints[14..], &[false, false]);
        assert!(score(&words).1.contains("Check audio"));
        assert_eq!(score(&words).0, 15); // changed preposition and two-word question
    }

    #[test]
    fn sound_descriptions_do_not_penalize_the_next_answer() {
        let words = timed("*Sound of glass* *sound of glass* *sigh* Are you ready?", 0);
        assert_eq!(&review_hints(&words)[7..], &[false; 3]);
        assert_eq!(score(&words).0, 3 + 12);
    }

    #[test]
    fn emphasis_pauses_and_short_refrains_preserve_normal_credit() {
        let mut words = timed("Wait wait! Can we go? Can we go?", 0);
        assert_eq!(score(&words).0, 8 + 3 * 12);
        for word in &mut words[5..] {
            word.start_ms += 2_000;
            word.end_ms += 2_000;
        }
        assert_eq!(review_hints(&words), [false; 8]);
        assert_eq!(score(&words).0, 8 + 3 * 12);
    }
}
