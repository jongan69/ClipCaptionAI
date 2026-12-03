//! Read-only experiment reporting. Never authorizes publication or declares causality.
use crate::Result;
use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Group {
    pub variant: String,
    pub measured: u64,
    pub median_views: Option<f64>,
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Experiment {
    pub name: String,
    pub enabled: bool,
    pub checked_at: Option<u64>,
    pub error: Option<String>,
    pub target_per_group: u64,
    pub groups: Vec<Group>,
    pub measurement_hours: u64,
}
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LearningInput {
    pub account: String,
    pub now: u64,
    pub experiments: Vec<Experiment>,
}
#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum EvidenceState {
    Disabled,
    Unavailable,
    Stale,
    Collecting,
    ReadyForReview,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExperimentReport {
    pub state: EvidenceState,
    pub experiment: Experiment,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LearningReport {
    pub version: u32,
    pub account: String,
    pub sampled_at: u64,
    pub experiments: Vec<ExperimentReport>,
    pub guidance: &'static str,
}
fn validate(experiment: &Experiment) -> Result<()> {
    if experiment.name.is_empty()
        || experiment.name.len() > 100
        || experiment.groups.len() > 32
        || experiment.target_per_group == 0
        || experiment.target_per_group > 10_000
        || ![24, 72].contains(&experiment.measurement_hours)
        || experiment.error.as_ref().is_some_and(|e| e.len() > 500)
    {
        return Err("Invalid experiment metadata.".into());
    }
    let mut variants = std::collections::BTreeSet::new();
    for group in &experiment.groups {
        if group.variant.is_empty()
            || group.variant.len() > 100
            || !variants.insert(&group.variant)
            || group.measured > 9_007_199_254_740_991
            || group
                .median_views
                .is_some_and(|v| !v.is_finite() || v < 0.0)
            || (group.measured == 0) != group.median_views.is_none()
        {
            return Err("Invalid or duplicate measured group.".into());
        }
    }
    Ok(())
}
pub fn report(input: LearningInput) -> Result<LearningReport> {
    if input.account.is_empty()
        || input.account.len() > 64
        || !input
            .account
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'.')
        || input.experiments.len() > 8
    {
        return Err("Invalid learning account or experiment list.".into());
    }
    let mut reports = Vec::new();
    for experiment in input.experiments {
        validate(&experiment)?;
        let state = if !experiment.enabled {
            EvidenceState::Disabled
        } else if experiment.error.is_some()
            || experiment
                .checked_at
                .is_none_or(|t| t == 0 || t > input.now)
        {
            EvidenceState::Unavailable
        } else if input.now.saturating_sub(experiment.checked_at.unwrap_or(0)) > 2 * 60 * 60 * 1000
        {
            EvidenceState::Stale
        } else if experiment.groups.len() < 2
            || experiment
                .groups
                .iter()
                .any(|g| g.measured < experiment.target_per_group)
        {
            EvidenceState::Collecting
        } else {
            EvidenceState::ReadyForReview
        };
        reports.push(ExperimentReport { state, experiment });
    }
    Ok(LearningReport {
        version: 1,
        account: input.account,
        sampled_at: input.now,
        experiments: reports,
        guidance: "Compare posts at the same age. These are descriptive signals, not proof of causality. Preserve source, edit recipe and publication receipt; do not repost a winning clip as a new experiment.",
    })
}
