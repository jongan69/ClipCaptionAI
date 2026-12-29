//! Review-only podcast retrieval from the local timed transcript. No speaker
//! identities, emotion, laughter, or publishability are inferred by this mode.
use super::{validate_words, Suggestion, Word};
use std::collections::BTreeMap;

const MAX_Q_MS: u64 = 18_000;
const MAX_CLIP_MS: u64 = 110_000;
const MIN_ANSWER_MS: u64 = 2_000;
const MAX_BRIDGE_MS: u64 = 4_000;

fn clean(s: &str) -> String {
    s.trim_matches(|c: char| !c.is_alphanumeric() && c != '\'')
        .to_lowercase()
}
fn gap(words: &[Word], i: usize) -> u64 {
    if i == 0 { u64::MAX } else { words[i].start_ms.saturating_sub(words[i - 1].end_ms) }
}
fn terminal(s: &str) -> bool {
    s.trim_end_matches(['"', '\'', ')', ']']).ends_with(['.', '?', '!'])
}
fn question_mark(s: &str) -> bool {
    s.trim_end_matches(['"', '\'', ')', ']']).ends_with('?')
}
fn turn(s: &str) -> bool {
    s.trim_start().starts_with(['-', '—', '–'])
}
fn direct_question(tokens: &[String], i: usize) -> bool {
    let Some(a) = tokens.get(i).map(String::as_str) else { return false };
    let b = tokens.get(i + 1).map(String::as_str).unwrap_or("");
    let subject = matches!(b, "you" | "ya" | "y'all" | "we" | "they" | "he" | "she" | "it" | "there");
    matches!(a, "what's" | "whats" | "who's" | "how's" | "where's" | "why's" | "explain")
        || (matches!(a, "what" | "why" | "how" | "where" | "when" | "who" | "which") &&
            (subject || matches!(b, "is" | "was" | "are" | "were" | "do" | "did" | "does" | "would" | "could" | "can" | "have" | "many" | "much" | "your" | "the" | "about")))
        || (matches!(a, "would" | "could" | "can" | "should" | "do" | "did" | "does" | "are" | "were" | "have" | "has" | "is" | "will") && subject)
}
// Prefer interview prompts with an explicit subject over conversational
// fragments such as "what's up". This is textual evidence only.
fn personal_prompt(tokens: &[String], i: usize) -> bool {
    let token = |offset| tokens.get(i + offset).map(String::as_str).unwrap_or("");
    match (token(0), token(1), token(2)) {
        ("what's" | "whats" | "who's", "your", _) => true,
        ("what" | "who", "is" | "was" | "are" | "were", "your") => true,
        ("would" | "could" | "have" | "did" | "do", "you" | "ya" | "y'all", "ever") => true,
        ("would" | "could" | "have" | "did" | "do", "you", "guys") => token(3) == "ever",
        ("are", "you", "a" | "an") => true,
        _ => false,
    }
}
fn response(s: &str) -> bool {
    matches!(s, "yes" | "no" | "yeah" | "yep" | "nope" | "never" | "sure" | "definitely" | "probably" | "maybe" | "absolutely" | "actually" | "well" | "oh" | "um" | "honestly" | "fuck")
}
fn filler(s: &str) -> bool {
    matches!(s, "" | "um" | "uh" | "erm" | "like" | "yeah" | "yep" | "okay" | "ok" | "so" | "well" | "right" | "you" | "know" | "i" | "mean" | "the" | "a" | "an" | "and" | "to" | "of" | "it" | "that" | "this" | "is" | "was" | "just" | "really")
}
fn unfinished(s: &str) -> bool {
    matches!(s, "" | "and" | "or" | "but" | "because" | "to" | "the" | "of" | "a" | "an" | "if" | "when" | "like" | "they'll" | "would" | "could" | "should" | "going")
}
/// Only explicit transcript cues; these are not observed reactions or laughter.
fn reaction_text(s: &str) -> bool {
    let s = s.to_lowercase();
    matches!(s.trim_matches(['[', ']', '(', ')', '!', '.', '?']), "laughs" | "laughter" | "laughing" | "wow" | "hilarious" | "really" | "seriously" | "damn")
}
fn question_start(words: &[Word], tokens: &[String], i: usize) -> bool {
    if !direct_question(tokens, i) { return false; }
    // Whisper often omits punctuation; use direct question syntax even in the
    // middle of a phrase, but let the confidence score reflect the boundary.
    i == 0 || personal_prompt(tokens, i) || gap(words, i) >= 100 || terminal(&words[i-1].text) || turn(&words[i].text)
        || words[i].text.chars().next().is_some_and(char::is_uppercase)
        || matches!(tokens[i].as_str(), "what's" | "what" | "would" | "explain")
}
fn topic_shift(tokens: &[String], i: usize) -> bool {
    let a = tokens.get(i).map(String::as_str).unwrap_or("");
    let b = tokens.get(i+1).map(String::as_str).unwrap_or("");
    let c = tokens.get(i+2).map(String::as_str).unwrap_or("");
    matches!((a,b), ("next","question")|("moving","on")|("we","covered")|("what","else")|("let's","talk")|("so","anyway"))
        || (matches!(a,"um"|"uh"|"okay"|"so"|"alright"|"right") && matches!((b,c),("we","covered")|("next","question")|("moving","on")|("what","else")))
}
fn answer_onset(words: &[Word], tokens: &[String], a: usize, duration: u64) -> Option<(usize, u32, &'static str)> {
    let mut best: Option<(usize,u32,&'static str)> = None;
    for b in a+2..words.len() {
        let elapsed = words[b].start_ms.saturating_sub(words[a].start_ms);
        if elapsed > MAX_Q_MS || gap(words,b) > MAX_BRIDGE_MS || words[b].start_ms >= duration { break; }
        if b < a+3 || elapsed < 900 { continue; }
        // A nearby explicit boundary can disambiguate a reply cue, but
        // do not let a much later sentence retroactively redefine it.
        if let Some((prior, weight, _)) = best {
            if weight >= 23 && words[b].start_ms.saturating_sub(words[prior].start_ms) > 2_000 {
                break;
            }
        }
        let after_q = question_mark(&words[b-1].text);
        let starts_question = question_start(words,tokens,b);
        // An explicitly new question is not the prior question's answer.
        // A weaker mid-clause question-like phrase is not enough to stop.
        if starts_question && (after_q || turn(&words[b].text) || gap(words,b) >= 550) {
            return best;
        }
        let marker = turn(&words[b].text) && !starts_question;
        let hesitation = tokens[b] == "hmm" && personal_prompt(tokens, a) && b >= a+5;
        let cue = hesitation || (response(&tokens[b]) && (gap(words,b) >= 130 || b >= a+5));
        let reply_clause = matches!(tokens[b].as_str(), "i"|"we"|"they"|"it's"|"it"|"so") && gap(words,b) >= 300;
        let pause = gap(words,b) >= 550 && b >= a+5 && !question_start(words,tokens,b);
        if after_q || marker || cue || reply_clause || pause {
            let weight = if after_q { 34 } else if marker { 29 } else if cue { 23 } else if reply_clause { 17 } else { 10 };
            let reason = if after_q { "question punctuation" } else if marker { "text turn marker" } else if hesitation { "possible reply after hesitation" } else if cue { "reply-word cue" } else if reply_clause { "reply clause after pause" } else { "pause-based reply hypothesis" };
            if best.is_none_or(|(_, prior, _)| weight > prior) { best = Some((b, weight, reason)); }
            // Prefer explicit punctuation or a marked turn to a filler
            // token inside the question. Keep ambiguous cues as fallback.
            if after_q || marker { break; }
        }
    }
    best
}

pub fn overlaps(a: (u64, u64), b: (u64, u64)) -> bool {
    let smaller = a.1.saturating_sub(a.0).min(b.1.saturating_sub(b.0));
    smaller > 0 && a.1.min(b.1).saturating_sub(a.0.max(b.0)) * 100 >= smaller * 65
}

/// Retrieve one strong review candidate per question, with nearby answer and
/// payoff kept together. All timing hypotheses must be listened to and trimmed.
/// Returns no candidate when a plausible answer/boundary cannot be found.
pub fn suggest(words: &[Word], duration: u64, excluded: &[(u64,u64)]) -> Vec<Suggestion> {
    review_exchanges(words, duration, excluded, false).into_iter().map(|(s,_)| s).collect()
}

/// Allow a reply to run through a hesitation or a reaction. The result is
/// still a proposed edit. The original tighter retrieval stays selectable.
pub fn full_exchanges(words: &[Word], duration: u64, excluded: &[(u64,u64)]) -> Vec<Suggestion> {
    review_exchanges(words, duration, excluded, true).into_iter().map(|(s,_)| s).collect()
}

fn continuation(s: &str) -> bool {
    matches!(s, "and" | "but" | "so" | "because" | "then" | "which" | "like" | "except" | "until")
}

fn open_clause(token: &str, stop: bool) -> bool {
    unfinished(token) || (!stop && matches!(token,
        "is" | "was" | "just" | "my" | "your" | "our" | "their" | "about" | "with"
        | "from" | "for" | "so" | "that" | "i" | "we" | "he" | "she" | "they" | "i'm"))
}

fn exchange_window(words: &[Word], tokens: &[String], a: usize, b: usize, duration: u64)
    -> (usize, usize, bool)
{
    let mut left = a;
    // Include a connected lead-in only if its beginning is identifiable.
    if !personal_prompt(tokens,a) && !turn(&words[a].text) {
        for k in (a.saturating_sub(36)..=a).rev() {
            if words[a].start_ms - words[k].start_ms > 8_000 { break; }
            if k == 0 || gap(words,k) >= 750 || terminal(&words[k-1].text) || turn(&words[k].text) {
                left = k;
                break;
            }
            if k < a && (question_start(words,tokens,k) || topic_shift(tokens,k)) { break; }
        }
    }
    // Keep a brief interjection or the speaker turn before a self-correction.
    if left == a && a > 0 && gap(words,a) < 300 && !terminal(&words[a-1].text) {
        match tokens[a-1].as_str() {
            "wait" | "sorry" => {
                for k in (a.saturating_sub(28)..a).rev() {
                    if words[a].start_ms - words[k].start_ms > 5_000
                        || gap(words,k+1) >= 750 || question_mark(&words[k].text)
                        || topic_shift(tokens,k) || question_start(words,tokens,k) { break; }
                    if turn(&words[k].text) {
                        left = k;
                        break;
                    }
                }
            }
            "hey" | "dude" | "man" | "bro" | "wow" | "damn" | "yo" => left = a-1,
            _ => {}
        }
    }
    // Treat silence as supporting evidence. Fast conversation without
    // punctuation often has only clause breaks, not a full second of silence.
    // Never truncate at the look-ahead limit just to make a longer clip.
    // Seek a real sentence, topic change or pause. Otherwise retain the
    // original point and warn that the reply may be incomplete.
    let deadline = (words[b].end_ms + 30_000).min(words[left].start_ms + 150_000).min(duration);
    let mut fallback = b;
    let mut best_pause = 0;
    for j in b..words.len().min(b+120) {
        if words[j].end_ms > deadline { break; }
        let n = j + 1;
        let stop = terminal(&words[j].text);
        let dangling = open_clause(&tokens[j], stop);
        if n == words.len() || words[n].start_ms >= duration {
            return (left,j,stop && !dangling);
        }
        let pause = gap(words,n);
        let new_question = question_start(words,tokens,n)
            && (stop || pause >= 300 || turn(&words[n].text)
                || (j > b && personal_prompt(tokens,n)));
        if topic_shift(tokens,n) || new_question || pause >= 1_600 {
            return (left,j,!dangling);
        }
        if dangling || reaction_text(&words[n].text) { continue; }
        if !continuation(&tokens[n]) && (stop || pause >= 1_000) {
            return (left,j,true);
        }
        // A weaker, unpunctuated clause is only a fallback for an open
        // answer. Require more than a tiny hesitation and report uncertainty.
        if pause >= 200 && pause >= best_pause && j > b {
            fallback = j;
            best_pause = pause;
        }
    }
    (left,fallback,false)
}

// A quoted question or a brief interruption can split an anecdote in two.
// Require a narrative setup, a bridge at the proposed cut, AND a subsequent
// reply/reaction. Otherwise keep the ordinary exchange boundary.
fn story_tail(words: &[Word], tokens: &[String], head: usize, tail: usize, duration: u64)
    -> Option<usize>
{
    let next = tail + 1;
    if next >= words.len() || gap(words,next) >= 1_600 { return None; }
    let t = |i: usize| tokens.get(i).map(String::as_str).unwrap_or("");
    let setup = (head..tail).take_while(|&i| words[i].start_ms - words[head].start_ms <= 20_000)
        .find(|&i| matches!((t(i),t(i+1),t(i+2)),
            ("when","i","was") | ("when","we","were") | ("i"|"we","remember"|"recall",_)
            | ("one","night"|"day"|"time",_) | ("there","was","this") | ("the","first","time")))?;
    let reported = (setup..tail).any(|i| matches!((t(i),t(i+1)),
        ("he"|"she"|"they"|"i"|"we","said"|"asked"|"told"|"goes"|"went")
        | ("he's"|"she's"|"they're"|"i'm"|"was"|"were","like") | ("telling","me")));
    let quoted_question = reported && question_start(words,tokens,next);
    let resumed = (next..words.len().min(next+10)).any(|i| {
        words[i].start_ms - words[next].start_ms < 4_000
            && matches!((t(i),t(i+1)), ("and"|"but"|"so","then"))
    });
    if !quoted_question && !resumed { return None; }

    let deadline = (words[head].start_ms + 120_000).min(words[tail].end_ms + 45_000).min(duration);
    // A hesitant reply may have a short gap before the listener responds.
    // Keep the ordinary bridge limit here. A related coda needs separate evidence.
    let stop_before = |i: usize| {
        i == words.len() || topic_shift(tokens,i) || gap(words,i) > MAX_BRIDGE_MS
            || (gap(words,i) >= 1_600 && !response(t(i)) && !reaction_text(&words[i].text))
    };
    let mut response_seen = false;
    let mut continuation_seen = false;
    let mut last = None;
    for i in next..words.len().min(next + 200) {
        if words[i].end_ms > deadline || stop_before(i)
            || personal_prompt(tokens,i) || (i > next && question_start(words,tokens,i)
                && (turn(&words[i].text) || terminal(&words[i-1].text))) { break; }
        response_seen |= reaction_text(&words[i].text) || response(t(i))
            || (i > next && turn(&words[i].text));
        continuation_seen |= (quoted_question && i > next && question_mark(&words[i-1].text))
            || (t(i) == "then" && matches!(t(i-1),"and"|"but"|"so"));
        if !response_seen || !continuation_seen || i < next+5 || open_clause(t(i), terminal(&words[i].text))
            || question_mark(&words[i].text) { continue; }
        let j = i+1;
        let pause = stop_before(j);
        if !pause && !terminal(&words[i].text) { continue; }
        last = Some(i);
        if pause { break; }
        // Stay with an immediate reaction, marked turn or continuation.
        let fragment = words[j].text.starts_with(char::is_lowercase)
            && words[j..words.len().min(j+8)].iter().any(|w| turn(&w.text));
        if !turn(&words[j].text) && !continuation(t(j)) && !reaction_text(&words[j].text)
            && !fragment && !matches!(t(j),"i"|"we"|"yeah"|"oh") { break; }
    }
    let end = last?;
    Some(related_coda(words,tokens,head,end,duration).unwrap_or(end))
}

// A hole in ASR is not proof of silence. For one bounded follow-up only,
// require an exact recurring pair of content words early in the next turn.
// An unrelated question, a second gap or an open-ended tail stops the search.
fn related_coda(words: &[Word], tokens: &[String], head: usize, end: usize, duration: u64)
    -> Option<usize>
{
    let start = end+1;
    if start >= words.len() || !(4_000..=8_000).contains(&gap(words,start)) { return None; }
    let deadline = (words[head].start_ms + 120_000).min(words[start].start_ms + 18_000).min(duration);
    let mut linked = false;
    for i in start..words.len().min(start+80) {
        if words[i].end_ms > deadline || topic_shift(tokens,i) || question_start(words,tokens,i) {
            return None;
        }
        if !linked {
            if words[i].start_ms - words[start].start_ms > 5_000 { return None; }
            if i > start && tokens[i-1..=i].iter().all(|s| s.len() >= 3 && !filler(s)) {
                linked = tokens[head..=end].windows(2).any(|pair| pair == &tokens[i-1..=i]);
            }
        }
        let next = i+1;
        if next == words.len() || gap(words,next) >= 1_600 || topic_shift(tokens,next) {
            return (linked && !open_clause(&tokens[i], terminal(&words[i].text)) && !question_mark(&words[i].text)).then_some(i);
        }
    }
    None
}

/// The question may follow a lead-in. The inferred reply may be wrong.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dialogue {
    pub question_ms: u64,
    pub reply_ms: u64,
    pub basis: &'static str,
}

/// Keep the ASR clocks with the chosen timing through sorting and grouping.
/// These are review annotations only. Project and export clocks stay intact.
pub fn review_exchanges(words: &[Word], duration: u64, excluded: &[(u64,u64)], full: bool)
    -> Vec<(Suggestion, Dialogue)>
{
    if duration == 0 || validate_words(words).is_err() { return Vec::new(); }
    let tokens: Vec<_> = words.iter().map(|w| clean(&w.text)).collect();
    // Score the chosen window once. Genuine emphasis can also repeat.
    let hints = super::review_hints(words);
    let mut candidates = Vec::new();
    for a in 0..words.len() {
        let start = words[a].start_ms;
        if start >= duration { break; }
        if !question_start(words,&tokens,a) { continue; }
        let Some((answer, reply_score, reason)) = answer_onset(words,&tokens,a,duration) else { continue; };
        let dialogue = Dialogue { question_ms: start, reply_ms: words[answer].start_ms, basis: reason };
        let personal = personal_prompt(&tokens, a);
        let mut best = None::<(usize,i32,usize,bool)>;
        let mut content = 0usize;
        let mut reactions = 0usize;
        let mut short_answer_closed = false;
        let mut reaction_after_answer = false;
        for b in answer..words.len() {
            let end = words[b].end_ms.min(duration);
            let span = end.saturating_sub(start);
            if words[b].start_ms >= duration || span > MAX_CLIP_MS || (b > answer && gap(words,b) > MAX_BRIDGE_MS) { break; }
            if !filler(&tokens[b]) { content += 1; }
            let reaction = reaction_text(&words[b].text);
            if reaction {
                reactions += 1;
                reaction_after_answer |= short_answer_closed;
            }
            if reply_score >= 29 && content >= 3 && b >= answer+3 && terminal(&words[b].text)
                && !unfinished(&tokens[b]) && !question_mark(&words[b].text)
                && end.saturating_sub(words[answer].start_ms) >= 1_000 {
                short_answer_closed = true;
            }
            let next = b+1;
            let next_question = next<words.len() && question_start(words,&tokens,next)
                && (gap(words,next)>=240 || turn(&words[next].text) || terminal(&words[b].text));
            let shift = next < words.len() && topic_shift(&tokens,next);
            let strong_boundary = shift || next == words.len() || words.get(next).is_some_and(|w| w.start_ms >= duration)
                || gap(words,next) >= 450 || (words.get(next).is_some_and(|w| turn(&w.text)) && terminal(&words[b].text)) || next_question;
            let boundary = strong_boundary || terminal(&words[b].text);
            let full_answer = content >= 6 && b >= answer+4 && span >= 5_000
                && end.saturating_sub(words[answer].start_ms) >= MIN_ANSWER_MS;
            // Short answers without reliable closure remain review-excluded.
            // A clear short sentence plus a subsequent reaction is useful
            // even when below the normal content/length preference.
            let short_payoff = reaction_after_answer && span >= 3_500;
            if (full_answer || short_payoff)
                && boundary && !unfinished(&tokens[b]) && (!question_mark(&words[b].text) || reaction) {
                let strong_start = a==0 || gap(words,a)>=450 || terminal(&words[a-1].text) || turn(&words[a].text);
                let length_bonus = (content.min(36) / 3) as i32;
                let closure = if shift { 23 } else if next_question { 18 } else if strong_boundary { 12 } else { 5 };
                let long_penalty = (span.saturating_sub(75_000)/5_000) as i32;
                let filler_penalty = if content*3 < b-answer+1 { 10 } else { 0 };
                let score = 25 + reply_score as i32 + if strong_start { 8 } else { 0 }
                    + length_bonus + closure + (reactions.min(3)*3) as i32 - long_penalty - filler_penalty;
                if best.is_none_or(|(_,prior,_,_)| score > prior) { best = Some((b,score,reactions,strong_boundary)); }
            }
            // Once a plausible answer ends at a clearly marked next question,
            // keep that boundary instead of swallowing unrelated questions.
            if best.is_some() && ((shift && content >= 6)
                || (next_question && content >= 9 && span >= 10_000)
                || (short_payoff && (shift || next_question))) {
                break;
            }
            if next < words.len() && gap(words,next) >= 900 && best.is_some() && content >= 6
                && !reaction_text(&words[next].text) && !matches!(tokens[next].as_str(), "and"|"but"|"because"|"then"|"like") { break; }
        }
        let Some((b,score,reactions,closed)) = best else { continue; };
        let (head, tail, clear) = if full {
            exchange_window(words, &tokens, a, b, duration)
        } else { (a,b,closed) };
        let story = if full { story_tail(words,&tokens,head,tail,duration) } else { None };
        for (tail, story_mode) in std::iter::once((tail,false)).chain(story.map(|t| (t,true))) {
            let extended = tail > b;
            let reactions = reactions + words[b+1..tail+1].iter()
                .filter(|w| reaction_text(&w.text)).count();
            let (a,b) = (head,tail);
            let start = words[a].start_ms;
            let end = words[b].end_ms.min(duration);
            let padded_start = start.saturating_sub(180).max(a.checked_sub(1).map(|i| words[i].end_ms.min(start)).unwrap_or(0));
            // Leave review room in a long ASR gap, never assume silence.
            let gap_after = words.get(b+1).is_some_and(|w| w.start_ms >= end + 3_000);
            let hold = if story_mode && gap_after { 2_000 } else { 350 };
            let padded_end = end.saturating_add(hold).min(duration).min(words.get(b+1).map(|w| w.start_ms.max(end)).unwrap_or(duration));
            if padded_start >= padded_end || excluded.iter().any(|&r| overlaps((padded_start,padded_end), r)) { continue; }
            let flagged = hints[a..=b].iter().filter(|&&hit| hit).count();
            let suspect = flagged >= 7 && flagged * 3 >= b - a + 1;
            // A specific second-person setup should be visible even when a
            // longer overlapping clip has accumulated more filler or reactions.
            let prompt = if personal { "Personal question. " } else { "" };
            let score = score + if personal { 14 } else { 0 };
            let (score, evidence) = if !full {
                (score, if closed { "turn/pause boundary" } else { "sentence boundary" })
            } else if story_mode {
                (score + 18, "possible story continuation across dialogue, verify the setup and ending")
            } else if !clear {
                (score - if extended { 4 } else { 9 }, "uncertain ending, check the next sentence")
            } else {
                (score, "possible end of exchange")
            };
            let score = if suspect { score / 2 } else { score };
            let warning = if suspect {
                "Possible ASR loop or sound description. Check audio. Rank reduced. "
            } else { "" };
            let edge = if full && (gap_after || (a+1..=b).any(|i| gap(words,i) >= 3_000)) {
                "ASR gap may contain speech. "
            } else if full && gap(words,a) < 100 {
                "Little space before In. "
            } else { "" };
            candidates.push((Suggestion {start_ms:padded_start,end_ms:padded_end,
                text:words[a..=b].iter().map(|w|w.text.as_str()).collect::<Vec<_>>().join(" "),score:score.max(0) as u32,
                reason:format!("{warning}{edge}{prompt}Podcast Q&A: {reason}, {}. {} ASR reaction cues. Check both edges and listen for the payoff.", evidence, reactions)}, dialogue));
        }
    }
    candidates.sort_by_key(|(s,_)| (std::cmp::Reverse(s.score),s.start_ms,s.end_ms));
    let mut kept: Vec<(Suggestion, Dialogue)> = Vec::new();
    let mut alternate: Vec<bool> = Vec::new();
    let mut starts = BTreeMap::<u64, Vec<usize>>::new();
    for (mut s, dialogue) in candidates {
        // No accepted interval exceeds the clip limit plus endpoint padding.
        // A clock-indexed query avoids quadratic scanning on long recordings.
        let duplicate = starts.range(s.start_ms.saturating_sub(151_000)..=s.end_ms)
            .flat_map(|(_,indices)|indices.iter().copied())
            .filter(|&i| { let k=&kept[i].0; overlaps((s.start_ms,s.end_ms),(k.start_ms,k.end_ms)) })
            .min();
        if let Some(i) = duplicate {
            let k=&kept[i].0;
            // A materially earlier setup or later payoff is useful as an edit
            // choice, not a new topic. Keep at most one explicitly labeled
            // alternate per primary, not a page of near-identical clips.
            if alternate[i] || s.start_ms.abs_diff(k.start_ms).max(s.end_ms.abs_diff(k.end_ms)) < 8_000 { continue; }
            let same_setup = full && s.start_ms == k.start_ms;
            if !same_setup && s.score.saturating_add(15) < k.score { continue; }
            alternate[i] = true;
            // Keep alternate timings available behind distinct subjects.
            if full { s.score = s.score.saturating_sub(18); }
            s.reason.insert_str(0,"Boundary alternative — ");
            starts.entry(s.start_ms).or_default().push(kept.len());
            kept.push((s,dialogue)); alternate.push(true);
        } else {
            starts.entry(s.start_ms).or_default().push(kept.len());
            kept.push((s,dialogue)); alternate.push(false);
        }
    }
    if full { kept.sort_by_key(|(s,_)| (std::cmp::Reverse(s.score),s.start_ms,s.end_ms)); }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;
    fn words(parts: &[(&str,u64)])->Vec<Word> {
        parts.iter().map(|(text,start)|Word{text:(*text).into(),start_ms:*start,end_ms:*start+200,confidence:None}).collect()
    }
    fn dialogue(text: &str) -> Vec<Word> {
        text.split_whitespace().enumerate().map(|(i,s)| Word {
            text: s.into(), start_ms: i as u64 * 500, end_ms: i as u64 * 500 + 460, confidence: None,
        }).collect()
    }

    #[test]
    fn a_quoted_question_stays_with_its_story_and_the_reply() {
        let w = dialogue("What did you do? I remember the old post office clerk weighing my parcel behind the counter and he said this. Why did you mail a brick? Well my laptop needed a paperweight. Wow! Next question please.");
        let rows = full_exchanges(&w,25_000,&[]);
        let story = rows.iter().find(|s| s.reason.contains("story continuation")).unwrap();
        let annotated = review_exchanges(&w, 25_000, &[], true);
        let (_, d) = annotated.iter().find(|(s, _)| s.text == story.text).unwrap();
        assert_eq!((d.question_ms, d.reply_ms), (0, 2000));
        assert_eq!(d.basis, "question punctuation");
        assert!(story.text.starts_with("What did"));
        assert!(story.text.ends_with("paperweight. Wow!"));
        assert!(suggest(&w,25_000,&[]).iter().all(|s| !s.reason.contains("story continuation")));
        assert!(!full_exchanges(&w,25_000,&[(0,20_000)]).iter()
            .any(|s| s.reason.contains("story continuation")));
    }

    #[test]
    fn a_short_interjection_can_resume_but_an_interview_change_cannot() {
        let setup = "When I was nine I built a glider from sheets.";
        let tail = setup.split_whitespace().count()-1;
        for (suffix, expected) in [
            ("- Oh yeah! - And then the dog flew it. - Wow! Next question", Some("Wow!")),
            ("- Oh yeah! - And then I", None),
            ("Next question and then we can move on. Wow!", None),
            ("What is your favorite food? And then we can eat. Wow!", None),
            ("- Oh yeah! - Nice day for a flight.", None),
        ] {
            let w = dialogue(&format!("{setup} {suffix}"));
            let t: Vec<_> = w.iter().map(|x| clean(&x.text)).collect();
            let found = story_tail(&w,&t,0,tail,30_000).map(|i| w[i].text.as_str());
            assert_eq!(found,expected,"{suffix}");
        }
    }

    #[test]
    fn a_gap_alone_or_unrelated_follow_up_cannot_extend_an_anecdote() {
        for (suffix, gap_ms, allowed) in [
            ("Actually the paper airplane came back.", 5000, true),
            ("Actually the paper money came back.", 5000, false),
            ("Moving on to the paper airplane today.", 5000, false),
            ("Actually the paper airplane came back.", 9000, false),
            ("Actually the paper airplane was going to", 5000, false),
        ] {
            let mut w = dialogue(&format!("We folded a paper airplane. {suffix}"));
            for x in &mut w[5..] { x.start_ms += gap_ms; x.end_ms += gap_ms; }
            let tokens: Vec<_> = w.iter().map(|x| clean(&x.text)).collect();
            assert_eq!(related_coda(&w,&tokens,0,4,30_000).is_some(),allowed,"{suffix}");
        }
    }

    #[test]
    fn self_correction_can_recover_the_marked_speaker_setup() {
        let w = dialogue("Earlier. - He always plays bass. Wait, what's your favorite instrument? Piano.");
        let t: Vec<_> = w.iter().map(|x| clean(&x.text)).collect();
        let (a,_,_) = exchange_window(&w,&t,7,11,10_000);
        assert_eq!(a,1);
        let w = dialogue("Earlier. Hey what's your favorite instrument? Piano.");
        let t: Vec<_> = w.iter().map(|x| clean(&x.text)).collect();
        assert_eq!(exchange_window(&w,&t,2,6,10_000).0,1);
    }

    #[test]
    fn a_brief_hesitation_keeps_the_reply_before_the_topic_changes() {
        let w = words(&[("What",0),("did",250),("you",700),("order?",1050),("I",1450),
            ("ordered",1800),("six",2200),("boxes",2650),("of",3100),("very",3500),
            ("expensive",3950),("fresh",4550),("tomatoes",5050),("which",6200),
            ("my",6550),("dog",6950),("promptly",7300),("ate.",7700),("Next",8100),
            ("question",8500),("please.",8900)]);
        let tight = suggest(&w,9200,&[]);
        let full = full_exchanges(&w,9200,&[]);
        assert!(tight[0].end_ms < 6200);
        assert!(full[0].text.ends_with("promptly ate."));
        assert!(full[0].end_ms <= 8100);
        assert!(full_exchanges(&w,9200,&[(0,8100)]).is_empty());
    }
    #[test]
    fn question_answer_and_payoff_survive() {
        let w=words(&[("What",0),("is",250),("your",500),("biggest",750),("mistake?",1000),("Oh",1500),("I",1800),("forgot",2200),("the",2500),("tickets",3000),("and",3400),("then",3900),("the",4300),("owner",4700),("laughed.",5200),("Wow!",5900),("What",6800),("did",7100),("you",7400),("do?",7700)]);
        let s=suggest(&w,9000,&[]);
        assert_eq!(s.len(),1);
        assert!(s[0].text.starts_with("What is your biggest mistake?"));
        assert!(s[0].text.ends_with("Wow!"));
        assert!(s[0].end_ms<6800);
        assert!(suggest(&w,9000,&[(0,6400)]).is_empty());
    }
    #[test]
    fn punctuation_poor_reply_keeps_real_word_clocks() {
        let w=words(&[("would",900),("y'all",1200),("ever",1500),("do",1800),("that",2100),("no",2700),("i",3000),("would",3300),("never",3600),("buy",4000),("another",4500),("terrible",4900),("ticket",5300),("again",5800),("next",6900),("topic",7200)]);
        let s=suggest(&w,7800,&[]);
        assert_eq!(s.len(),1);
        assert!(s[0].text.starts_with("would y'all"));
        assert!(s[0].text.ends_with("again"));
        assert!(s[0].reason.contains("hypothesis") || s[0].reason.contains("reply-word cue"));
    }
    #[test]
    fn unpunctuated_explicit_topic_shift_does_not_swallow_new_topic() {
        let w=words(&[("would",0),("you",250),("ever",500),("do",750),("that",1000),("no",1400),("that",1700),("decision",2000),("cost",2300),("my",2600),("team",3000),("far",3500),("too",4000),("much",4500),("money",5000),("um",5300),("we",5600),("covered",5900),("another",6300),("topic",6700)]);
        let s=suggest(&w,7500,&[]);
        assert!(!s.is_empty());
        assert!(s[0].text.ends_with("money"));
    }
    #[test]
    fn no_answer_or_incomplete_connective_not_promoted() {
        let w=words(&[("What",0),("did",500),("you",1000),("want?",1500),("Yeah",2300),("um",2900),("so",3500),("like",4000),("because",5000)]);
        assert!(suggest(&w,5500,&[]).is_empty());
        let bad=words(&[("bad",400),("time",0)]);
        assert!(suggest(&bad,1000,&[]).is_empty());
    }
    #[test]
    fn held_out_skips_unanswered_question_before_new_topic() {
        let w=words(&[("What",0),("did",250),("you",500),("eat?",750),
            ("What",1600),("did",1850),("you",2100),("buy?",2350),
            ("I",2750),("bought",3100),("a",3400),("new",3700),("bicycle",4100),("for",4450),("my",4800),("brother.",5300),
            ("Next",6400),("question",6700)]);
        let s=suggest(&w,7500,&[]);
        assert!(!s.is_empty());
        assert!(s.iter().all(|p| !p.text.starts_with("What did you eat?")));
        assert!(s.iter().any(|p| p.text.starts_with("What did you buy?")));
    }
    #[test]
    fn specific_personal_prompt_survives_an_unpunctuated_lead_in() {
        let w=words(&[("so",0),("are",200),("you",450),("a",700),("morning",950),("person",1300),
            ("no",1700),("every",2250),("alarm",2900),("clock",3400),("loses",4100),("against",4650),
            ("my",5000),("pillow.",5600)]);
        let rows=suggest(&w,6500,&[]);
        assert!(rows[0].text.starts_with("are you a morning"));
        assert!(rows[0].reason.contains("Personal question"));
    }
    #[test]
    fn short_payoff_keeps_reaction_and_stops_before_another_interview_question() {
        let w=words(&[("What",0),("was",350),("your",700),("first",1050),("job?",1400),
            ("I",2000),("sold",2400),("imaginary",2800),("insurance.",3400),("[laughs]",4100),
            ("What",5300),("did",5600),("you",6000),("drive?",6400),("I",7000),("drove",7300),
            ("a",7600),("large",7900),("red",8200),("delivery",8500),("truck",9000),("every",9300),
            ("summer.",9700),("Next",10200),("question",10800)]);
        let rows=suggest(&w,11500,&[]);
        let first=rows.iter().find(|s| s.text.starts_with("What was")).unwrap();
        assert!(first.text.ends_with("[laughs]") && first.end_ms <= 5300);
    }
    #[test]
    fn reaction_inside_an_unfinished_reply_is_not_a_short_payoff() {
        let w=words(&[("What",0),("was",350),("your",700),("first",1050),("job?",1400),
            ("I",2000),("really",2400),("sold",2800),("imaginary",3300),("insurance.",3700)]);
        assert!(suggest(&w,4500,&[]).is_empty());
    }
    #[test]
    fn possible_asr_loop_is_retained_with_lower_weight() {
        let w=words(&[("What",0),("was",350),("your",700),("first",1050),("job?",1400),
            ("I",2000),("sold",2400),("imaginary",2800),("insurance",3200),
            ("sold",3600),("imaginary",4000),("insurance",4400),
            ("sold",4800),("imaginary",5200),("insurance.",5600)]);
        let mut clean=w.clone();
        for (word,text) in clean[8..14].iter_mut().zip(["until","one","client","finally","claimed","real"]) {
            word.text=text.into();
        }
        let repeated=suggest(&w,6500,&[]);
        let other=suggest(&clean,6500,&[]);
        assert!(repeated[0].reason.contains("Rank reduced"));
        assert!(repeated[0].score < other[0].score);
    }
    #[test]
    fn held_out_preserves_short_complete_answer_and_reaction() {
        let w=words(&[("What",0),("was",350),("your",700),("first",1050),("job?",1400),
            ("I",2000),("sold",2400),("imaginary",2800),("insurance.",3400),
            ("[laughs]",4100),("Next",5300),("question",5600)]);
        let s=suggest(&w,6400,&[]);
        assert!(s.iter().any(|p| p.text.ends_with("[laughs]") && p.text.contains("imaginary insurance.")));
    }
    #[test]
    fn held_out_reply_marker_is_preferred_over_question_internal_filler() {
        let w=words(&[("What",0),("did",250),("you",500),("think",750),("about",1000),("oh",1250),("that",1500),("new",1800),("car?",2100),
            ("I",2800),("thought",3200),("the",3500),("engine",3900),("sounded",4400),("like",4800),("a",5100),("washing",5500),("machine.",6000),("[laughs]",6600)]);
        let tokens=w.iter().map(|x|clean(&x.text)).collect::<Vec<_>>();
        let (onset,_,reason)=answer_onset(&w,&tokens,0,7600).unwrap();
        assert_eq!(onset,9);
        assert_eq!(reason,"question punctuation");
        let s=suggest(&w,7600,&[]);
        assert!(s.iter().any(|p| p.text.ends_with("[laughs]")));
    }
}
