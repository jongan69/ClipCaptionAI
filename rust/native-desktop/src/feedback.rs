use serde_json::{json, Value};
use std::{collections::BTreeMap, io::Write, path::Path};

pub mod operator;

const MAX_REVIEWS: usize = 2048;
const MAX_SOURCE_MS: u64 = 604_800_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Judgment {
    Good,
    Reject,
    NeedsTrim,
    Abstain,
}
impl Judgment {
    pub fn label(self) -> &'static str {
        match self {
            Self::Good => "Keep",
            Self::Reject => "Not a clip",
            Self::NeedsTrim => "Wrong boundary",
            Self::Abstain => "Abstain",
        }
    }
    fn key(self) -> &'static str {
        match self {
            Self::Good => "good",
            Self::Reject => "reject",
            Self::NeedsTrim => "needs_trim",
            Self::Abstain => "abstain",
        }
    }
    fn parse(value: &Value) -> Result<Self, String> {
        match value.as_str() {
            Some("good") => Ok(Self::Good),
            Some("reject") => Ok(Self::Reject),
            Some("needs_trim") => Ok(Self::NeedsTrim),
            Some("abstain") => Ok(Self::Abstain),
            _ => Err("Invalid review judgment.".into()),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Review {
    pub proposed: (u64, u64),
    pub edited: (u64, u64),
    pub judgment: Judgment,
}
impl Review {
    fn valid_interval((start, end): (u64, u64)) -> bool {
        start < end && end <= MAX_SOURCE_MS && end - start <= crate::project::MAX_CLIP_MS
    }
    fn validate(self) -> Result<(), String> {
        if !Self::valid_interval(self.proposed) || !Self::valid_interval(self.edited) {
            return Err("Review requires valid source-clock intervals.".into());
        }
        Ok(())
    }
    fn parse(v: &Value) -> Result<Self, String> {
        let get = |key| v[key].as_u64().ok_or("Invalid review time.".to_owned());
        let review = Self {
            proposed: (get("proposed_start_ms")?, get("proposed_end_ms")?),
            edited: (get("edited_start_ms")?, get("edited_end_ms")?),
            judgment: Judgment::parse(&v["judgment"])?,
        };
        review.validate()?;
        Ok(review)
    }
    fn value(self) -> Value {
        json!({
            "proposed_start_ms": self.proposed.0, "proposed_end_ms": self.proposed.1,
            "edited_start_ms": self.edited.0, "edited_end_ms": self.edited.1,
            "judgment": self.judgment.key()
        })
    }
}

/// One explicit, replaceable human judgment per exact proposal/source.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reviews(BTreeMap<(u64, u64), Review>);
impl Reviews {
    pub fn len(&self) -> usize {
        self.0.len()
    }
    pub fn count(&self, judgment: Judgment) -> usize {
        self.0.values().filter(|r| r.judgment == judgment).count()
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub fn get(&self, proposed: (u64, u64)) -> Option<Review> {
        self.0.get(&proposed).copied()
    }
    pub fn set(&mut self, review: Review) -> Result<(), String> {
        review.validate()?;
        if self.len() >= MAX_REVIEWS && !self.0.contains_key(&review.proposed) {
            return Err("Review feedback limit reached.".into());
        }
        self.0.insert(review.proposed, review);
        Ok(())
    }
    pub fn remove(&mut self, proposed: (u64, u64)) -> bool {
        self.0.remove(&proposed).is_some()
    }
    pub(crate) fn value(&self, source: &str) -> Value {
        json!({"version":1,"source_sha256":source,"proposal_kind":"speech_heuristic_v1","judgment_provenance":"explicit_human","reviews":self.0.values().map(|r|r.value()).collect::<Vec<_>>()})
    }
    pub(crate) fn parse(input: Option<&Value>, source: &str) -> Result<Self, String> {
        let Some(v) = input else {
            return Ok(Self::default());
        };
        if v["version"].as_u64() != Some(1)
            || v["source_sha256"].as_str() != Some(source)
            || v["proposal_kind"].as_str() != Some("speech_heuristic_v1")
            || v["judgment_provenance"].as_str() != Some("explicit_human")
        {
            return Err("Review feedback is not bound to this source.".into());
        }
        let rows = v["reviews"].as_array().ok_or("Invalid review list.")?;
        if rows.len() > MAX_REVIEWS {
            return Err("Review feedback limit reached.".into());
        }
        let mut records = Self::default();
        for row in rows {
            let review = Review::parse(row)?;
            if records.get(review.proposed).is_some() {
                return Err("Duplicate review proposal.".into());
            }
            records.set(review)?;
        }
        Ok(records)
    }
    pub(crate) fn export(&self, source: &str, path: &Path) -> Result<(), String> {
        if self.is_empty() {
            return Err("Record a human review first.".into());
        }
        if !crate::analysis::is_local_path(path)
            || !path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("json"))
        {
            return Err("Choose an absolute local JSON feedback path.".into());
        }
        let parent = path
            .parent()
            .ok_or("Missing feedback folder.")?
            .canonicalize()
            .map_err(|e| e.to_string())?;
        if !crate::analysis::is_local_path(&parent) {
            return Err("Choose a local feedback folder.".into());
        }
        let mut file = tempfile::NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
        serde_json::to_writer_pretty(&mut file, &self.value(source)).map_err(|e| e.to_string())?;
        file.write_all(b"\n")
            .and_then(|()| file.as_file().sync_all())
            .map_err(|e| e.to_string())?;
        file.persist_noclobber(path)
            .map_err(|e| e.error.to_string())?;
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn revisions_remain_bound_and_export_is_timing_only() {
        let tmp = tempfile::tempdir().unwrap();
        let source = tmp.path().join("recording.mp4");
        std::fs::write(&source, b"synthetic source bytes").unwrap();
        let mut project = crate::project::Project::new(&source, Vec::new()).unwrap();
        let legacy = tmp.path().join("legacy.json");
        project.save(&legacy).unwrap();
        assert!(crate::project::Project::open(&legacy)
            .unwrap()
            .feedback
            .is_empty());
        project
            .replace_words(vec![crate::analysis::Word {
                text: "secret synthetic text".into(),
                start_ms: 1200,
                end_ms: 1400,
                confidence: None,
            }])
            .unwrap();
        let proposed = (1000, 5000);
        let mut review = Review {
            proposed,
            edited: (1200, 4700),
            judgment: Judgment::NeedsTrim,
        };
        project.feedback.set(review).unwrap();
        review.judgment = Judgment::Good;
        project.feedback.set(review).unwrap();
        assert_eq!(project.feedback.len(), 1);
        let revision = tmp.path().join("revision.json");
        project.save(&revision).unwrap();
        let reopened = crate::project::Project::open(&revision).unwrap();
        assert_eq!(reopened.feedback.get(proposed), Some(review));
        let export = tmp.path().join("feedback.json");
        reopened.export_review_feedback(&export).unwrap();
        assert!(reopened.export_review_feedback(&export).is_err());
        let content = std::fs::read_to_string(&export).unwrap();
        assert!(!content.contains("secret synthetic text") && !content.contains("recording.mp4"));
        let value: Value = serde_json::from_str(&content).unwrap();
        assert_eq!(value["source_sha256"], reopened.source_sha256);
        assert_eq!(value["proposal_kind"], "speech_heuristic_v1");
        assert_eq!(value["judgment_provenance"], "explicit_human");
        assert_eq!(value["reviews"][0]["edited_end_ms"], 4700);
        assert!(Reviews::parse(Some(&value), &"a".repeat(64)).is_err());
        assert!(project.feedback.remove(proposed));
        assert!(project.feedback.is_empty());
        assert_eq!(
            crate::project::Project::open(&revision)
                .unwrap()
                .feedback
                .get(proposed),
            Some(review)
        );
    }
    #[test]
    fn duplicate_and_bad_bounds_rejected() {
        let source = "b".repeat(64);
        let mut reviews = Reviews::default();
        let review = Review {
            proposed: (1000, 2000),
            edited: (1200, 2200),
            judgment: Judgment::Abstain,
        };
        reviews.set(review).unwrap();
        assert!(reviews
            .set(Review {
                edited: (2000, 1000),
                ..review
            })
            .is_err());
        let mut value = reviews.value(&source);
        value["reviews"]
            .as_array_mut()
            .unwrap()
            .push(review.value());
        assert!(Reviews::parse(Some(&value), &source).is_err());
    }
}
