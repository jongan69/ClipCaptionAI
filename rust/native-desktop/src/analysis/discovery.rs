//! Local listening queue over the original suggestions. No labels, edits, or
//! persistent IDs are generated here. Scores are ordering weights, not odds.
use super::{normalized_word, review_hints, Suggestion, Word};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Moment {
    /// Index in the caller's suggestions. Use that proposal for feedback.
    pub index: usize,
    /// Source-clock audition, which can include adjacent speech.
    pub start_ms: u64,
    pub end_ms: u64,
    pub score: u32,
    pub reason: String,
    /// Other suggestion indices represented here, excluding the leader.
    pub related: Vec<usize>,
}

const LEAD_MS: u64 = 12_000;
const TAIL_MS: u64 = 16_000;
const PAUSE_MS: u64 = 900;
const NEIGHBORS: usize = 128;
const REGIONS: usize = 8;

fn punctuation(w: &Word) -> &str {
    w.text.trim_end_matches(['"', '\'', '”', '’', ')', ']'])
}

fn question(w: &Word) -> bool {
    punctuation(w).ends_with(['?', '？'])
}

fn terminal(w: &Word) -> bool {
    punctuation(w).ends_with(['.', '?', '!', '。', '？', '！'])
}

fn gap(a: &Word, b: &Word) -> u64 {
    b.start_ms.saturating_sub(a.end_ms)
}

fn boundary(words: &[Word], at: usize) -> bool {
    at == 0
        || at == words.len()
        || gap(&words[at - 1], &words[at]) >= PAUSE_MS
        || terminal(&words[at - 1])
}

fn connective(token: &str) -> bool {
    matches!(token, "and" | "because" | "but" | "then" | "so" | "or" | "although" | "if")
}

struct Transcript<'a> {
    words: &'a [Word],
    tokens: Vec<String>,
    suspect: Vec<bool>,
    duration: u64,
}

impl Transcript<'_> {
    // suggest() pads by 500/700 ms. Prefer those exact word boundaries,
    // falling back to the timestamps for clipped edges and custom proposals.
    fn anchor(&self, s: &Suggestion) -> Option<(usize, usize)> {
        let words = self.words;
        if s.start_ms >= s.end_ms || s.end_ms > self.duration {
            return None;
        }
        let mut a = words.partition_point(|w| w.start_ms < s.start_ms);
        let mut b = words.partition_point(|w| w.start_ms < s.end_ms);
        if a >= b {
            return None;
        }
        if s.start_ms > 0 {
            let onset = s.start_ms.saturating_add(500);
            let i = words.partition_point(|w| w.start_ms < onset);
            if i < b && words[i].start_ms == onset {
                a = i;
            }
        }
        if s.end_ms < self.duration {
            if let Some(i) = (a..b).rev().take(16).find(|&i| {
                words[i].end_ms.saturating_add(700) == s.end_ms
            }) {
                b = i + 1;
            }
        }
        Some((a, b))
    }

    fn evaluate(&self, index: usize, s: &Suggestion) -> Option<Moment> {
        let (a, b) = self.anchor(s)?;
        let words = self.words;
        let tokens = &self.tokens;
        let mut left = a;
        let mut right = b;
        let earliest = s.start_ms.saturating_sub(LEAD_MS);
        let latest = s.end_ms.saturating_add(TAIL_MS).min(self.duration);
        // Include an immediately preceding question or finish a cut sentence.
        // Never cross a long pause to manufacture a conversational exchange.
        while left > 0 && a - left < NEIGHBORS {
            let prev = &words[left - 1];
            let pause = gap(prev, &words[left]);
            let setup = left == a && (question(prev) || connective(&tokens[a]));
            if prev.start_ms < earliest || pause > 2_000 || (boundary(words, left) && !setup) {
                break;
            }
            left -= 1;
        }
        while right < words.len() && right - b < NEIGHBORS {
            let prev = &words[right - 1];
            let next = &words[right];
            let follow = right == b && (question(prev) || connective(&tokens[b - 1]));
            if next.end_ms > latest || gap(prev, next) > 2_000 || (boundary(words, right) && !follow) {
                break;
            }
            right += 1;
        }

        let start_ok = boundary(words, left) && !connective(&tokens[left]);
        let end_ok = boundary(words, right)
            && (right < words.len() || terminal(&words[right - 1])
                || self.duration.saturating_sub(words[right - 1].end_ms) >= PAUSE_MS)
            && !connective(&tokens[right - 1])
            && !matches!(tokens[right - 1].as_str(), "the" | "to" | "a" | "of");
        // Bound scoring work even with overlapping or malformed, very dense
        // word clocks. Context alone cannot supply the anchor's novelty.
        let mut vocabulary = BTreeSet::new();
        let mut useful = 0;
        let mut flagged = 0;
        let mut turn = false;
        let mut contrast = false;
        let mut asked = false;
        let mut response = false;
        let mut after_question = 0;
        for i in left..right.min(left + 768) {
            let t = tokens[i].as_str();
            let anchor = (a..b).contains(&i);
            if self.suspect[i] || t.is_empty() {
                flagged += usize::from(anchor);
                continue;
            }
            if anchor {
                if !matches!(t, "um" | "uh" | "hmm" | "yeah" | "okay" | "like" | "oh") {
                    useful += 1;
                    vocabulary.insert(t);
                }
                if i >= left + 3 && i + 3 < right {
                    contrast |= matches!(t, "but" | "instead" | "except" | "actually" | "until" | "however" | "finally");
                    turn |= words[i].text.starts_with(['-', '—', '–'])
                        || (350..=2_000).contains(&gap(&words[i - 1], &words[i]));
                }
            }
            if asked {
                // An opening "how did" is not a reply. Require speech after
                // punctuation, a pause, or a turn marker.
                response |= terminal(&words[i - 1])
                    || gap(&words[i - 1], &words[i]) >= 350
                    || words[i].text.starts_with(['-', '—', '–']);
                after_question += usize::from(response);
            }
            // A punctuation-free prompt is only a cue. Require an interrogative
            // two-word pattern, not an isolated "what" or "how".
            if i < b && !asked {
                let next = tokens.get(i + 1).map(String::as_str).unwrap_or_default();
                asked = question(&words[i]) || (i + 1 < right && matches!((t, next),
                    ("how" | "what" | "when" | "where" | "why" | "who",
                     "do" | "did" | "does" | "is" | "are" | "was" | "would" | "can" | "many")
                    | ("do" | "did" | "would" | "could" | "are" | "can", "you" | "we")
                ));
            }
        }
        let exchange = asked && after_question >= 4;
        let repeated = flagged >= 6 && flagged * 3 >= b.min(left + 768) - a;
        let sparse = useful < 6 || vocabulary.len() * 4 < useful;
        let mut score = 28 + vocabulary.len().min(16) as i32;
        score += if start_ok { 8 } else { -7 };
        score += if end_ok { 10 } else { -10 };
        score += if exchange { 16 } else if asked { 3 } else { 0 };
        score += 9 * i32::from(contrast) + 6 * i32::from(turn);
        score -= 42 * i32::from(repeated) + 22 * i32::from(sparse);
        let cue = if repeated {
            "Check repeated words or descriptions"
        } else if sparse {
            "Limited distinct speech"
        } else if exchange {
            "Question cue with follow-up speech"
        } else if contrast {
            "Contrast in wording"
        } else if turn {
            "Pause or turn marker"
        } else if asked {
            "Question cue"
        } else {
            "Speech"
        };
        let edges = match (start_ok, end_ok) {
            (true, true) => "boundary cues at both ends",
            (true, false) => "check ending",
            (false, true) => "check opening",
            (false, false) => "check both cuts",
        };
        Some(Moment {
            index,
            start_ms: words[left].start_ms.saturating_sub(250).clamp(earliest, s.start_ms),
            end_ms: words[right - 1].end_ms.saturating_add(350).clamp(s.end_ms, latest),
            score: score.max(0) as u32,
            reason: format!("{cue} · {edges}"),
            related: Vec::new(),
        })
    }
}

fn overlaps(a: &Moment, b: &Moment) -> bool {
    let shared = a.end_ms.min(b.end_ms).saturating_sub(a.start_ms.max(b.start_ms));
    let longer = (a.end_ms - a.start_ms).max(b.end_ms - b.start_ms);
    shared.saturating_mul(4) >= longer.saturating_mul(3)
}

/// Keep the strongest representative. Compare against leaders only to avoid
/// transitive chains joining a whole conversation. Text matches require 80%
/// of the larger distinct trigram set, with at least six distinct trigrams.
fn group(ranked: Vec<Moment>, suggestions: &[Suggestion]) -> Vec<Moment> {
    let mut leaders: Vec<Moment> = Vec::new();
    let mut times = BTreeMap::<(u64, usize), usize>::new();
    let mut postings = HashMap::<[String; 3], Vec<usize>>::new();
    let mut sizes = Vec::<usize>::new();
    for m in ranked {
        let from = m.start_ms.saturating_sub(LEAD_MS + 47_000 + TAIL_MS);
        let nearby = times.range((from, 0)..(m.end_ms, 0))
            .take(64)
            .map(|(_, &i)| i)
            .filter(|&i| overlaps(&m, &leaders[i]))
            .min();
        if let Some(i) = nearby {
            leaders[i].related.push(m.index);
            continue;
        }
        let tokens: Vec<_> = suggestions[m.index].text.split_whitespace()
            .take(512).map(normalized_word).filter(|t| !t.is_empty()).collect();
        let phrases: BTreeSet<_> = tokens.windows(3)
            .map(|w| [w[0].clone(), w[1].clone(), w[2].clone()]).collect();
        if phrases.len() >= 6 {
            let mut hits = BTreeMap::<usize, usize>::new();
            for phrase in &phrases {
                if let Some(indices) = postings.get(phrase) {
                    for &i in indices {
                        *hits.entry(i).or_default() += 1;
                    }
                }
            }
            if let Some((i, _)) = hits.into_iter()
                .find(|&(i, count)| 5 * count >= 4 * sizes[i].max(phrases.len()))
            {
                leaders[i].related.push(m.index);
                continue;
            }
        }
        sizes.push(phrases.len());
        for phrase in phrases {
            let indices = postings.entry(phrase).or_default();
            // Common boilerplate must not make matching quadratic.
            if indices.len() < 8 {
                indices.push(leaders.len());
            }
        }
        times.insert((m.start_ms, m.index), leaders.len());
        leaders.push(m);
    }
    leaders
}

/// Return a deterministic prefix of the grouped review order. Passing the
/// number of suggestions gives the full queue. Original suggestions and
/// judgments remain independently addressable in every case.
pub fn shortlist(
    words: &[Word],
    suggestions: &[Suggestion],
    duration_ms: u64,
    limit: usize,
) -> Vec<Moment> {
    if limit == 0 || duration_ms == 0 || words.is_empty() || suggestions.is_empty() {
        return Vec::new();
    }
    let transcript = Transcript {
        words,
        tokens: words.iter().map(|w| normalized_word(&w.text)).collect(),
        suspect: review_hints(words),
        duration: duration_ms,
    };
    let mut ranked: Vec<_> = suggestions.iter().enumerate()
        .filter_map(|(i, s)| transcript.evaluate(i, s)).collect();
    ranked.sort_by_key(|m| (Reverse(m.score), m.start_ms, m.index));
    let mut queues: [VecDeque<Moment>; REGIONS] = std::array::from_fn(|_| VecDeque::new());
    for m in group(ranked, suggestions) {
        let start = suggestions[m.index].start_ms;
        let bin = start.saturating_mul(REGIONS as u64) / duration_ms;
        queues[bin as usize].push_back(m);
    }
    // A modest, capped discount for regions already represented encourages
    // whole-recording coverage without forcing weak picks into the shortlist.
    let mut seen = [0u32; REGIONS];
    let mut result = Vec::new();
    while result.len() < limit {
        let best = queues.iter().enumerate().filter_map(|(i, q)| {
            let m = q.front()?;
            let weight = m.score.saturating_sub(8 * seen[i].min(3));
            Some((Reverse(weight), seen[i], m.start_ms, m.index, i))
        }).min();
        let Some((Reverse(weight), _, _, _, i)) = best else { break };
        let mut m = queues[i].pop_front().unwrap();
        m.score = weight;
        seen[i] += 1;
        result.push(m);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::suggest;

    fn timed(text: &str, start: u64) -> Vec<Word> {
        text.split_whitespace().enumerate().map(|(i, token)| {
            let start_ms = start + 700 * i as u64;
            Word {
                text: token.into(),
                start_ms,
                end_ms: start_ms + 600,
                confidence: None,
            }
        }).collect()
    }

    fn proposal(words: &[Word]) -> Suggestion {
        Suggestion {
            start_ms: words[0].start_ms.saturating_sub(500),
            end_ms: words.last().unwrap().end_ms + 700,
            text: words.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" "),
            score: 0,
            reason: String::new(),
        }
    }

    #[test]
    fn question_and_answer_across_proposals_share_one_context() {
        let words = timed("Which of those routes did they finally choose? We took the old road beside the river.", 700);
        let inputs = [proposal(&words[..8]), proposal(&words[8..])];
        let view = shortlist(&words, &inputs, 13_000, 10);
        assert_eq!(view.len(), 1);
        assert!(view[0].start_ms <= words[0].start_ms);
        assert!(view[0].end_ms >= words.last().unwrap().end_ms);
        assert!(view[0].reason.contains("follow-up"));
        assert_eq!(view[0].related, [1 - view[0].index]);
        assert_ne!(inputs[0].start_ms, inputs[1].start_ms);
    }

    #[test]
    fn capped_context_reports_a_cut_without_crossing_pauses() {
        let mut words = timed("Which of those routes did they finally choose?", 0);
        words.extend(timed("We took the old road beside the river.", 10_000));
        let s = proposal(&words[..8]);
        let view = shortlist(&words, &[s], 18_000, 1);
        assert!(view[0].end_ms < 10_000);
        assert!(!view[0].reason.contains("follow-up"));

        let words: Vec<_> = (0..120).map(|i| Word {
            text: format!("token{i}"),
            start_ms: i * 700,
            end_ms: i * 700 + 600,
            confidence: None,
        }).collect();
        let s = proposal(&words[40..56]);
        let view = shortlist(&words, std::slice::from_ref(&s), 84_000, 1);
        let m = &view[0];
        assert!((s.start_ms - LEAD_MS..s.start_ms).contains(&m.start_ms));
        assert!((s.end_ms + 1..=s.end_ms + TAIL_MS).contains(&m.end_ms));
        assert!(m.reason.contains("check both cuts"));
    }

    #[test]
    fn a_repeated_exclamation_cannot_outrank_an_actual_exchange() {
        let mut words = timed("Hey! Hey! Hey! Hey! Hey! Hey! Hey! Hey!", 0);
        words.extend(timed("What went wrong? The wheel fell off the cart.", 25_000));
        let original = words.clone();
        let suggestions = suggest(&words, 32_000);
        let queue = shortlist(&words, &suggestions, 32_000, suggestions.len());
        assert_eq!(queue.len(), 2);
        assert!(queue[0].reason.contains("follow-up"));
        assert!(queue[0].score > queue[1].score);
        assert!(queue[1].reason.contains("repeated"));
        assert_eq!(words, original);
    }

    #[test]
    fn normalized_near_duplicates_group_but_shared_openers_do_not() {
        let mut words = timed("We nearly missed the train but the driver waited for us.", 700);
        words.extend(timed("WE nearly missed the train but the driver waited for them!", 30_000));
        words.extend(timed("We nearly missed the train because a tree blocked our road.", 60_000));
        let input = [proposal(&words[..11]), proposal(&words[11..22]), proposal(&words[22..])];
        let queue = shortlist(&words, &input, 72_000, 3);
        assert_eq!(queue.len(), 2);
        let pair = queue.iter().find(|m| !m.related.is_empty()).unwrap();
        assert_eq!(pair.related, [1 - pair.index]);
        assert!(queue.iter().any(|m| m.index == 2));
    }

    #[test]
    fn stable_prefix_covers_equivalent_speech_late_in_the_recording() {
        let mut words = Vec::new();
        for (i, start) in [0, 20_000, 40_000, 770_000].into_iter().enumerate() {
            words.extend(timed(&format!("Topic{i} says item{i} returned by train{i} after sunrise."), start));
        }
        let proposals = suggest(&words, 800_000);
        let all = shortlist(&words, &proposals, 800_000, proposals.len());
        assert_eq!(all.len(), 4);
        assert!(all[1].start_ms > 750_000);
        for limit in 0..=all.len() {
            assert_eq!(shortlist(&words, &proposals, 800_000, limit), all[..limit]);
        }
        assert!(all.windows(2).all(|p| p[0].score >= p[1].score));
    }

    #[test]
    fn empty_or_out_of_bounds_proposals_cannot_generate_an_audition() {
        let words = timed("one two three four five six seven eight", 0);
        let inputs = [proposal(&words)];
        assert!(shortlist(&words, &inputs, 1_000, 1).is_empty());
        assert!(shortlist(&words, &inputs, 0, 1).is_empty());
        assert!(shortlist(&[], &inputs, 7_000, 1).is_empty());
        assert!(shortlist(&words, &[], 7_000, 1).is_empty());
    }
}
