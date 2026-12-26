pub mod analysis;
pub mod captions;
pub mod companion;
pub mod demo;
pub mod feedback;
mod handoff;
pub mod media;
pub mod media_tools;
pub mod package;
pub mod playback;
pub mod project;
pub mod render_style;

pub fn export_timeline(
    project: &project::Project,
    destination: &std::path::Path,
) -> Result<(), String> {
    handoff::export(&project.source, destination, &project.selects)
}

pub fn parse_seconds(value: &str) -> Option<u64> {
    let value = value.trim();
    let total = if value.contains(':') {
        let fields = value.split(':').collect::<Vec<_>>();
        if fields.len() != 3 {
            return None;
        }
        let hours = fields[0].parse::<u64>().ok()?;
        let minutes = fields[1].parse::<u64>().ok()?;
        let seconds = fields[2].parse::<f64>().ok()?;
        if minutes >= 60 || !seconds.is_finite() || !(0.0..60.0).contains(&seconds) {
            return None;
        }
        hours.checked_mul(3600)?.checked_add(minutes * 60)? as f64 + seconds
    } else {
        value.parse::<f64>().ok()?
    };
    (total.is_finite() && total >= 0.0 && total * 1000.0 < u64::MAX as f64)
        .then(|| (total * 1000.0).round() as u64)
}
#[cfg(test)]
mod time_tests {
    #[test]
    fn decimal_and_timecode_match() {
        assert_eq!(super::parse_seconds("00:15:44.770"), Some(944770));
        assert_eq!(super::parse_seconds("944.770"), Some(944770));
        assert_eq!(super::parse_seconds("1:40:46.343"), Some(6046343));
        for bad in [
            "00:60:00",
            "00:00:60",
            "-1:00:00",
            "1:2",
            "NaN",
            "00:00:NaN",
        ] {
            assert!(super::parse_seconds(bad).is_none());
        }
    }
}
