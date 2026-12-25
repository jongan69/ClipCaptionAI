pub mod analysis;
pub mod captions;
pub mod demo;
mod handoff;
pub mod media;
pub mod package;
pub mod playback;
pub mod project;

pub fn export_timeline(
    project: &project::Project,
    destination: &std::path::Path,
) -> Result<(), String> {
    handoff::export(&project.source, destination, &project.selects)
}

pub fn parse_seconds(value: &str) -> Option<u64> {
    value
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite() && *value >= 0.0 && *value * 1000.0 < u64::MAX as f64)
        .map(|value| (value * 1000.0).round() as u64)
}
