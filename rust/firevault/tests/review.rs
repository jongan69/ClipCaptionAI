use firevault_core::{Decision, ReviewInput, ReviewState, Role, identity};
use std::{fs, path::PathBuf};
static NEXT_FIXTURE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
fn fixture() -> PathBuf {
    let sequence = NEXT_FIXTURE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let path = std::env::temp_dir().join(format!(
        "firevault-rust-{}-{nonce}-{sequence}",
        std::process::id()
    ));
    fs::create_dir(&path).unwrap();
    path
}
fn input() -> ReviewInput {
    ReviewInput {
        id: "a".repeat(32),
        identity: "b".repeat(64),
        revision: 0,
        role: Role::Edit,
        decision: Decision::Shortlisted,
        notes: "Keep the opening".into(),
    }
}
#[test]
fn restart_conflict_and_source_change() {
    let root = fixture();
    let file = root.join("reviews.json");
    let mut state = ReviewState::load(&file).unwrap();
    let review = input();
    state
        .update(&file, review.clone(), &review.identity)
        .unwrap();
    let mut restored = ReviewState::load(&file).unwrap();
    assert_eq!(restored.assets[&review.id].input.revision, 1);
    assert_eq!(
        restored.assets[&review.id].input.decision,
        Decision::Shortlisted
    );
    assert!(
        restored
            .update(&file, review.clone(), &review.identity)
            .is_err()
    );
    let next = ReviewInput {
        revision: 1,
        ..review.clone()
    };
    assert!(
        restored
            .update(&file, next.clone(), &"c".repeat(64))
            .is_err()
    );
    assert!(restored.stale(&review.id, &"c".repeat(64)));
    restored.update(&file, next, &review.identity).unwrap();
    fs::remove_dir_all(root).unwrap();
}
#[test]
fn corrupt_state_and_invalid_decisions_fail() {
    let root = fixture();
    let file = root.join("reviews.json");
    fs::write(&file, "{\"version\":2,\"assets\":{}}").unwrap();
    assert!(ReviewState::load(&file).is_err());
    let mut data = serde_json::to_value(input()).unwrap();
    data["decision"] = "approved".into();
    assert!(serde_json::from_value::<ReviewInput>(data).is_err());
    let mut long = input();
    long.notes = "😀".repeat(1001);
    assert!(long.validate().is_err());
    fs::remove_dir_all(root).unwrap();
}
#[test]
fn node_identity_fixture() {
    assert_eq!(
        identity(&"a".repeat(32), Some(12), Some(1234), None).unwrap(),
        "26cc0f93e3d42d092b78e087cf99d58f6198de7f1679ccb2e391603736783b47"
    );
}
#[test]
fn failed_write_does_not_advance_memory() {
    let root = fixture();
    let file = root.join("missing/reviews.json");
    let mut state = ReviewState::default();
    let review = input();
    assert!(
        state
            .update(&file, review.clone(), &review.identity)
            .is_err()
    );
    assert!(state.assets.is_empty());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn reads_actual_node_generated_store() {
    let file =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/node-reviews.json");
    let state = ReviewState::load(&file).unwrap();
    let review = &state.assets[&"a".repeat(32)];
    assert_eq!(review.input.notes, "Tighten opening 🎬");
    assert_eq!(review.input.revision, 1);
    assert_eq!(review.input.decision, Decision::ChangesRequested);
}
