//! Offline evaluation of one transcript. From rust/native-desktop run
//! cargo run --locked --offline --no-default-features --example evaluate_discovery -- PROJECT.json LABELS.json
//! cargo test --locked --offline --no-default-features --example evaluate_discovery
//!
//! PROJECT is a saved snapshot or {"words":[...]} using the same word clock.
//! LABELS example: {"duration_ms":120000,"positive":[[10000,20000]],"negative":[[30000,60000]]}
//! Intervals are [start,end) in source milliseconds. "negative" is optional.
//! An optional "source_sha256" must match the snapshot's recorded digest.
//! Podcast results include all questions and, separately, the queue with saved
//! selects excluded before deduplication. Audio tie-breaks require a local scan
//! and are outside this text evaluation. Only aggregate results are printed.
//!
//! Recall uses the supplied positives only. Unmatched proposals (including
//! duplicates) and mixed-sign matches are unjudged. Precision bounds count
//! these as all false or all true. Judged precision requires explicit negative
//! labels and describes the matched subset only. The separate 80% and 100%
//! coverage checks allow excess context. Use independent labels held out from tuning.

use clipcaptionai_native::analysis::{self, discovery, Word};
use serde_json::{json, Value};
use std::{collections::VecDeque, fs::File, io::Read, path::Path, process::ExitCode};

type Span = [u64; 2];
type Result<T> = std::result::Result<T, &'static str>;

struct Labels {
    duration_ms: u64,
    positive: Vec<Span>,
    negative: Vec<Span>,
}

fn read_json(path: &Path) -> Result<Value> {
    const MAX_BYTES: u64 = 32 * 1024 * 1024;
    let path = std::path::absolute(path).map_err(|_| "Invalid input path.")?;
    if !analysis::is_local_path(&path) {
        return Err("Choose a local JSON file.");
    }
    let path = path.canonicalize().map_err(|_| "Cannot locate input file.")?;
    if !analysis::is_local_path(&path) || !path.is_file() {
        return Err("Choose a local regular file.");
    }
    let mut bytes = Vec::new();
    File::open(path)
        .and_then(|file| file.take(MAX_BYTES + 1).read_to_end(&mut bytes))
        .map_err(|_| "Cannot read input file.")?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err("Input exceeds 32 MiB.");
    }
    serde_json::from_slice(&bytes).map_err(|_| "Invalid JSON.")
}

fn labels(mut data: Value, project: &Value) -> Result<Labels> {
    let obj = data.as_object_mut().ok_or("Expected a labels object.")?;
    let duration_ms = obj.remove("duration_ms").and_then(|n| n.as_u64())
        .filter(|d| (1..=604_800_000).contains(d))
        .ok_or("Specify a positive duration_ms of up to seven days.")?;
    if let Some(digest) = obj.remove("source_sha256") {
        if digest != project["source_sha256"]
            || !digest.as_str().is_some_and(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        {
            return Err("The recorded source digest does not match.");
        }
    }
    let intervals = |v| -> Result<Vec<Span>> {
        let mut ranges: Vec<Span> = serde_json::from_value(v)
            .map_err(|_| "Labels must be arrays of [start_ms, end_ms] pairs.")?;
        ranges.sort_unstable();
        if ranges.iter().any(|&[a, b]| a >= b || b > duration_ms)
            || ranges.windows(2).any(|pair| pair[0] == pair[1])
        {
            return Err("Use distinct, ordered intervals within the recording.");
        }
        Ok(ranges)
    };
    let positive = intervals(obj.remove("positive").ok_or("Missing positive labels.")?)?;
    let negative = intervals(obj.remove("negative").unwrap_or_else(|| json!([])))?;
    if !obj.is_empty() || positive.is_empty() || positive.iter().any(|p| negative.binary_search(p).is_ok()) {
        return Err("Check label keys, missing positives or conflicting labels.");
    }
    Ok(Labels { duration_ms, positive, negative })
}

// Maximum cardinality by augmenting in ranking order and visiting labels in
// timestamp order. Displacing an earlier match requires finding it another
// eligible label. No recursion or dependence on input label order.
fn matched(edges: &[Vec<usize>], label_count: usize) -> usize {
    let mut owners = vec![None; label_count];
    let mut assigned = vec![None; edges.len()];
    let mut hits = 0;
    for (rank, neighbors) in edges.iter().enumerate() {
        if hits == label_count {
            break;
        }
        if neighbors.is_empty() {
            continue;
        }
        let mut via = vec![None; label_count];
        let mut queue = VecDeque::from([rank]);
        'search: while let Some(i) = queue.pop_front() {
            for &j in &edges[i] {
                if via[j].is_some() {
                    continue;
                }
                via[j] = Some(i);
                if let Some(other) = owners[j] {
                    queue.push_back(other);
                    continue;
                }
                let mut next = Some(j);
                while let Some(label) = next {
                    let candidate = via[label].expect("visited path");
                    owners[label] = Some(candidate);
                    next = assigned[candidate].replace(label);
                }
                hits += 1;
                break 'search;
            }
        }
    }
    hits
}

fn ratio(num: usize, den: usize) -> Option<f64> {
    (den > 0).then(|| num as f64 / den as f64)
}

fn metrics(predictions: &[Span], truth: &Labels) -> Value {
    let mut positive = Vec::new();
    let mut negative = Vec::new();
    let mut coverage = Vec::new();
    let mut entire = Vec::new();
    let mut ambiguous = 0;
    for &[a, b] in predictions {
        let overlap = |[c, d]: Span| b.min(d).saturating_sub(a.max(c));
        let hits = |labels: &[Span]| -> Vec<usize> {
            labels.iter().enumerate().filter_map(|(i, &[c, d])| {
                let union = b.max(d) - a.min(c);
                (2 * overlap([c, d]) >= union).then_some(i)
            }).collect()
        };
        let pos = hits(&truth.positive);
        let neg = hits(&truth.negative);
        if !pos.is_empty() && !neg.is_empty() {
            ambiguous += 1;
        } else {
            positive.push(pos);
            negative.push(neg);
        }
        entire.push(truth.positive.iter().enumerate().filter_map(|(i, &[c, d])| {
            (a <= c && d <= b).then_some(i)
        }).collect());
        coverage.push(truth.positive.iter().enumerate().filter_map(|(i, &[c, d])| {
            (5 * overlap([c, d]) >= 4 * (d - c)).then_some(i)
        }).collect());
    }
    let n = predictions.len();
    let tp = matched(&positive, truth.positive.len());
    let fp = matched(&negative, truth.negative.len());
    let covered = matched(&coverage, truth.positive.len());
    let judged = if truth.negative.is_empty() { None } else { ratio(tp, tp + fp) };
    json!({
        "returned": n,
        "positive_matches": tp,
        "negative_matches": fp,
        "unjudged": n - tp - fp,
        "ambiguous_within_unjudged": ambiguous,
        "recall": ratio(tp, truth.positive.len()),
        "precision_lower_bound": ratio(tp, n),
        "precision_upper_bound": ratio(n - fp, n),
        "judged_precision": judged,
        "coverage80_recall": ratio(covered, truth.positive.len()),
        "coverage100_recall": ratio(matched(&entire, truth.positive.len()), truth.positive.len()),
    })
}

fn evaluate(project: Value, annotations: Value) -> Result<Value> {
    let truth = labels(annotations, &project)?;
    let rows = project["words"].as_array().ok_or("Missing word clock.")?;
    if rows.is_empty() || rows.len() > analysis::MAX_WORDS {
        return Err("Expected a nonempty transcript within the word limit.");
    }
    let words = rows.iter().map(Word::from_value)
        .collect::<std::result::Result<Vec<_>, _>>().map_err(|_| "Invalid transcript word.")?;
    analysis::validate_words(&words).map_err(|_| "Invalid transcript timing.")?;
    if words.iter().any(|w| w.end_ms > truth.duration_ms) {
        return Err("Transcript extends beyond the labeled duration.");
    }

    let mut saved = Vec::new();
    if let Some(selects) = project.get("selects") {
        let rows = selects.as_array().ok_or("Invalid selects.")?;
        if rows.len() > clipcaptionai_native::project::MAX_SELECTS {
            return Err("Too many saved intervals.");
        }
        for row in rows {
            let a = row["start_ms"].as_u64().ok_or("Invalid select start.")?;
            let b = row["end_ms"].as_u64().ok_or("Invalid select end.")?;
            if a >= b || b > truth.duration_ms { return Err("Select outside recording."); }
            saved.push((a, b));
        }
    }
    let podcast = |skip: &[(u64, u64)], full: bool| {
        let retrieve = if full { analysis::podcast::full_exchanges } else { analysis::podcast::suggest };
        retrieve(&words, truth.duration_ms, skip)
            .iter().map(|s| [s.start_ms, s.end_ms]).collect::<Vec<_>>()
    };
    let all_questions = podcast(&[], false);
    let remaining = if saved.is_empty() { all_questions.clone() } else { podcast(&saved, false) };
    let exchanges = podcast(&[], true);
    let new_exchanges = if saved.is_empty() { exchanges.clone() } else { podcast(&saved, true) };
    let suggestions = analysis::suggest(&words, truth.duration_ms);
    let moments = discovery::shortlist(&words, &suggestions, truth.duration_ms, suggestions.len());
    let anchor = |i: usize| [suggestions[i].start_ms, suggestions[i].end_ms];
    let baseline: Vec<_> = analysis::suggestion_order(&suggestions, false)
        .into_iter().map(anchor).collect();
    let anchors: Vec<_> = moments.iter().map(|m| anchor(m.index)).collect();
    let context: Vec<_> = moments.iter().map(|m| [m.start_ms, m.end_ms]).collect();
    let mut results = Vec::new();
    for k in [5, 10, 12, 20, usize::MAX] {
        let at = |spans: &[Span]| metrics(&spans[..k.min(spans.len())], &truth);
        results.push(json!({
            "k": if k == usize::MAX { json!("all") } else { json!(k) },
            "baseline": at(&baseline),
            "podcast": at(&all_questions),
            "podcast_without_saved": at(&remaining),
            "full_exchanges": at(&exchanges),
            "full_exchanges_without_saved": at(&new_exchanges),
            "shortlist_anchor": at(&anchors),
            "shortlist_context": at(&context),
        }));
    }
    Ok(json!({
        "positive_labels": truth.positive.len(),
        "negative_labels": truth.negative.len(),
        "iou_threshold": 0.5,
        "coverage_threshold": 0.8,
        "results": results,
    }))
}

fn run() -> Result<Value> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let [project, labels] = args.as_slice() else {
        return Err("Usage: evaluate_discovery PROJECT.json LABELS.json");
    };
    evaluate(read_json(Path::new(project))?, read_json(Path::new(labels))?)
}

fn main() -> ExitCode {
    match run() {
        Ok(summary) => {
            println!("{summary}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_half_iou_is_inclusive_and_assignments_are_one_to_one() {
        let truth = labels(json!({
            "duration_ms": 100, "positive": [[5, 10], [0, 5]]
        }), &Value::Null).unwrap();
        // The first proposal can hit either label. The second requires the
        // earlier one. Neither proposal can claim both even at exact 0.5.
        let single = metrics(&[[0, 10]], &truth);
        assert_eq!(single["recall"], 0.5);
        assert_eq!(single["coverage80_recall"], 0.5);
        assert_eq!(single["coverage100_recall"], 0.5);
        let partial = metrics(&[[0, 4]], &truth);
        assert_eq!(partial["coverage80_recall"], 0.5);
        assert_eq!(partial["coverage100_recall"], 0.0);
        let result = metrics(&[[0, 10], [0, 5], [0, 5], [50, 90]], &truth);
        assert_eq!(result["positive_matches"], 2);
        assert_eq!(result["unjudged"], 2);
        assert_eq!(result["precision_lower_bound"], 0.5);
        assert_eq!(result["precision_upper_bound"], 1.0);
        assert!(result["judged_precision"].is_null());
        assert!(metrics(&[], &truth)["precision_lower_bound"].is_null());
    }

    #[test]
    fn explicit_negatives_context_and_conflicts() {
        let truth = labels(json!({
            "duration_ms": 100, "positive": [[0, 10]], "negative": [[10, 20]]
        }), &Value::Null).unwrap();
        let result = metrics(&[[0, 10], [10, 20], [0, 20], [50, 60]], &truth);
        assert_eq!(result["positive_matches"], 1);
        assert_eq!(result["negative_matches"], 1);
        assert_eq!(result["ambiguous_within_unjudged"], 1);
        assert_eq!(result["unjudged"], 2);
        assert_eq!(result["judged_precision"], 0.5);
        assert_eq!(result["precision_lower_bound"], 0.25);
        assert_eq!(result["precision_upper_bound"], 0.75);
        let context = metrics(&[[0, 60]], &truth);
        assert_eq!(context["coverage80_recall"], 1.0);
        assert_eq!(context["coverage100_recall"], 1.0);
        assert_eq!(context["recall"], 0.0);
        assert!(context["judged_precision"].is_null());
    }

    #[test]
    fn synthetic_transcript_compares_rankings_without_disclosing_content() {
        let mut words = Vec::new();
        for start in [0, 12_000, 24_000] {
            for i in 0..8 {
                words.push(json!({
                    "text": format!("fixture{i}"),
                    "start_ms": start + i * 1000,
                    "end_ms": start + i * 1000 + 600
                }));
            }
        }
        let project = json!({"words": words, "source": "private-path"});
        let annotations = json!({
            "duration_ms": 32000, "positive": [[0, 8000]], "negative": [[12000, 20000]]
        });
        let report = evaluate(project.clone(), annotations.clone()).unwrap();
        assert_eq!(report, evaluate(project, annotations).unwrap());
        assert_eq!(report["results"][2]["k"], 12);
        let full = &report["results"][4];
        assert_eq!(full["baseline"]["returned"], 3);
        assert_eq!(full["baseline"]["judged_precision"], 0.5);
        assert_eq!(full["baseline"]["unjudged"], 1);
        assert_eq!(full["shortlist_anchor"]["returned"], full["shortlist_context"]["returned"]);
        assert!(!report.to_string().contains("private-path"));
        assert!(!report.to_string().contains("fixture"));
    }

    #[test]
    fn podcast_excludes_saved_intervals_without_using_ratings_for_ranking() {
        let tokens = "What was your first job? I sold imaginary insurance. [laughs]";
        let words = tokens.split_whitespace().enumerate().map(|(i,t)| {
            json!({"text":t, "start_ms":i*500, "end_ms":i*500+300})
        }).collect::<Vec<_>>();
        let mut project = json!({"words":words,"selects":[{"start_ms":0,"end_ms":5000}]});
        let truth = json!({"duration_ms":5300,"positive":[[0,5000]]});
        let report = evaluate(project.clone(), truth.clone()).unwrap();
        let full = &report["results"][4];
        assert_eq!(full["podcast"]["positive_matches"],1);
        assert_eq!(full["podcast_without_saved"]["returned"],0);
        assert!(!report.to_string().contains("insurance"));
        project["selects"][0]["end_ms"] = json!(6500);
        assert!(evaluate(project, truth).is_err());
    }

    #[test]
    fn independent_dialogues_keep_the_reply_after_a_mid_sentence_laugh() {
        // Authored independently of the media and scoring rules. Artificial
        // time intervals and a text marker cannot evaluate an audio detector.
        let cases: Value = serde_json::from_str(include_str!("fixtures/podcast-dialogues.json")).unwrap();
        let mut words = Vec::new();
        let mut positive = Vec::new();
        let mut negative = Vec::new();
        let mut t = 0;
        for case in cases.as_array().unwrap() {
            let start = t;
            for text in case["text"].as_str().unwrap().split_whitespace() {
                words.push(json!({"text":text, "start_ms":t, "end_ms":t+320}));
                t += 320;
            }
            if case["positive"] == true { positive.push([start,t]); } else { negative.push([start,t]); }
            if case["id"] == "alarm" {
                let clock = words.iter().map(|v| Word::from_value(v).unwrap()).collect::<Vec<_>>();
                let rows = analysis::podcast::full_exchanges(&clock, t, &[]);
                assert!(rows.iter().any(|s| s.text.contains("[laughter]") && s.end_ms == t));
            }
            t += 6000;
        }
        let stats = evaluate(json!({"words":words}), json!({
            "duration_ms":t, "positive":positive, "negative":negative
        })).unwrap();
        let full = &stats["results"][2]["full_exchanges"];
        assert_eq!(stats["positive_labels"],4);
        assert_eq!(stats["negative_labels"],4);
        assert!(full["positive_matches"].as_u64().unwrap() >= 2);
        println!("Independent dialogue results {full}");
    }

    #[test]
    fn rejects_inconsistent_labels_without_printing_them() {
        for spans in [json!([]), json!([[5,5]]), json!([[1,11]]), json!([[0,1],[0,1]])] {
            assert!(labels(json!({"duration_ms": 10, "positive": spans}), &Value::Null).is_err());
        }
        let conflict = json!({"duration_ms": 10, "positive": [[0,5]], "negative": [[0,5]]});
        assert!(labels(conflict, &Value::Null).is_err());
    }
}
