use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Read, Write},
    path::PathBuf,
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
#[derive(Deserialize, Serialize, Clone)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Moment {
    id: String,
    asset_id: String,
    identity: String,
    start: f64,
    end: f64,
    summary: String,
    tags: Vec<String>,
    people: Vec<String>,
    location: String,
    story_role: String,
    evidence_kind: String,
    evidence_reference: String,
    confirmed: bool,
    revision: u64,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Request {
    state: PathBuf,
    action: String,
    query: Option<String>,
    moment: Option<Moment>,
    duration: Option<f64>,
}
fn valid(m: &Moment, duration: f64) -> Result<()> {
    for id in [&m.id, &m.asset_id] {
        if !(32..=36).contains(&id.len()) || !id.bytes().all(|c| c.is_ascii_hexdigit() || c == b'-')
        {
            return Err("Invalid moment or asset ID".into());
        }
    }
    if m.identity.len() != 64 || !m.identity.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err("Invalid source revision".into());
    }
    if !m.start.is_finite()
        || !m.end.is_finite()
        || !duration.is_finite()
        || m.start < 0.
        || m.end <= m.start
        || m.end > duration
    {
        return Err("Moment must be within source duration".into());
    }
    if m.summary.is_empty()
        || m.summary.len() > 2000
        || m.tags.len() > 20
        || m.people.len() > 10
        || m.tags
            .iter()
            .chain(&m.people)
            .any(|s| s.is_empty() || s.len() > 100)
        || m.location.len() > 200
        || m.evidence_reference.is_empty()
        || m.evidence_reference.len() > 500
    {
        return Err("Invalid annotation text or missing evidence reference".into());
    }
    if ![
        "setup",
        "action",
        "reaction",
        "payoff",
        "context",
        "transition",
        "dialogue",
        "unassigned",
    ]
    .contains(&m.story_role.as_str())
    {
        return Err("Invalid story role".into());
    }
    if ![
        "editor-observation",
        "ai-visual-suggestion",
        "transcript",
        "owner-label",
    ]
    .contains(&m.evidence_kind.as_str())
    {
        return Err("Invalid evidence kind".into());
    }
    if m.evidence_kind == "ai-visual-suggestion" && m.confirmed {
        return Err("AI suggestions require a separate editor confirmation".into());
    }
    Ok(())
}
fn run(r: Request) -> Result<serde_json::Value> {
    let lock = r.state.with_extension("lock");
    let mut guard = None;
    if r.action == "update" || r.action == "suggest" {
        guard = Some(
            fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&lock)?,
        );
    }
    let result = (|| -> Result<serde_json::Value> {
        let mut rows: Vec<Moment> = match fs::read(&r.state) {
            Ok(b) => serde_json::from_slice(&b)?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
            Err(e) => return Err(e.into()),
        };
        if r.action == "search" {
            let query = r.query.unwrap_or_default();
            if query.len() > 500 {
                return Err("Query too long".into());
            }
            let words = query
                .to_lowercase()
                .split_whitespace()
                .map(str::to_owned)
                .collect::<Vec<_>>();
            let found = rows
                .iter()
                .filter(|m| {
                    let text = format!(
                        "{} {} {} {} {}",
                        m.summary,
                        m.tags.join(" "),
                        m.people.join(" "),
                        m.location,
                        m.story_role
                    )
                    .to_lowercase();
                    words.iter().all(|w| text.contains(w))
                })
                .collect::<Vec<_>>();
            return Ok(
                serde_json::json!({"items":found,"total":found.len(),"indexedMoments":rows.len(),"searchMethod":"keywords across evidence-backed annotations; not exhaustive visual recognition"}),
            );
        }
        if r.action != "update" && r.action != "suggest" {
            return Err("Unsupported moment action".into());
        }
        let mut m = r.moment.ok_or("Missing moment")?;
        valid(&m, r.duration.ok_or("Missing resolved duration")?)?;
        let index = rows.iter().position(|row| row.id == m.id);
        if r.action == "suggest" {
            if m.evidence_kind != "ai-visual-suggestion" || m.confirmed || m.revision != 0 {
                return Err("Invalid automatic suggestion".into());
            }
            if let Some(i) = index {
                if rows[i].asset_id != m.asset_id || rows[i].identity != m.identity {
                    return Err("Suggestion identity collision".into());
                }
                // A retry must never overwrite an editor's later correction.
                return Ok(serde_json::json!({"moment": rows[i], "existing": true}));
            }
        }
        let expected = index.map_or(0, |i| rows[i].revision);
        if expected != m.revision {
            return Err("Moment changed; reload before saving".into());
        }
        if index.is_some_and(|i| rows[i].asset_id != m.asset_id) {
            return Err("Moment cannot change source asset".into());
        }
        m.revision = m.revision.checked_add(1).ok_or("Revision overflow")?;
        if let Some(i) = index {
            rows[i] = m.clone();
        } else {
            rows.push(m.clone());
        }
        let temporary = r
            .state
            .with_extension(format!("{}.tmp", std::process::id()));
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)?;
        f.write_all(&serde_json::to_vec(&rows)?)?;
        f.sync_all()?;
        fs::rename(temporary, &r.state)?;
        Ok(serde_json::json!({"moment":m}))
    })();
    if guard.is_some() {
        drop(guard);
        fs::remove_file(lock)?;
    }
    result
}
fn main() {
    let result = (|| -> Result<serde_json::Value> {
        let mut s = String::new();
        io::stdin().take(65536).read_to_string(&mut s)?;
        run(serde_json::from_str(&s)?)
    })();
    match result {
        Ok(r) => println!("{r}"),
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    }
}
