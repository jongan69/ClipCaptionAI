use firevault_core::learning::{EvidenceState, LearningInput, report};
fn input() -> LearningInput {
    serde_json::from_str(r#"{"account":"clipmagnet69","now":10000000,"experiments":[{"name":"opening-quote-v1","enabled":true,"checkedAt":9999999,"error":null,"targetPerGroup":20,"measurementHours":24,"groups":[{"variant":"control","measured":3,"medianViews":1374},{"variant":"headline","measured":9,"medianViews":4578}]}]}"#).unwrap()
}
#[test]
fn small_sample_never_declares_a_winner() {
    let result = report(input()).unwrap();
    assert_eq!(result.experiments[0].state, EvidenceState::Collecting);
    let mut mature = input();
    for group in &mut mature.experiments[0].groups {
        group.measured = 20;
    }
    assert_eq!(
        report(mature).unwrap().experiments[0].state,
        EvidenceState::ReadyForReview
    );
}
#[test]
fn stale_missing_error_and_disabled_remain_distinct() {
    let mut value = input();
    value.experiments[0].checked_at = Some(1);
    assert_eq!(
        report(value).unwrap().experiments[0].state,
        EvidenceState::Stale
    );
    let mut value = input();
    value.experiments[0].checked_at = None;
    assert_eq!(
        report(value).unwrap().experiments[0].state,
        EvidenceState::Unavailable
    );
    let mut value = input();
    value.experiments[0].error = Some("Provider unavailable".into());
    assert_eq!(
        report(value).unwrap().experiments[0].state,
        EvidenceState::Unavailable
    );
    let mut value = input();
    value.experiments[0].enabled = false;
    assert_eq!(
        report(value).unwrap().experiments[0].state,
        EvidenceState::Disabled
    );
}
#[test]
fn invalid_samples_and_duplicate_variants_fail() {
    let mut value = input();
    value.experiments[0].groups[0].median_views = Some(-1.0);
    assert!(report(value).is_err());
    let mut value = input();
    value.experiments[0].groups[0].measured = 0;
    assert!(report(value).is_err());
    let mut value = input();
    value.experiments[0].groups[1].variant = "control".into();
    assert!(report(value).is_err());
}
