//! Property tests: arbitrary input never panics and basic invariants hold.

use proptest::prelude::*;

use super::super::*;
use super::helpers::*;

fn line_strategy() -> impl Strategy<Value = String> {
    let markers: Vec<String> = [
        TRIGGER,
        CPU,
        MEMORY,
        SWAP,
        STATS_START,
        "anon 1",
        MIN_PROTECTION,
        TASKS_START,
        TASKS_HEADER,
        TASK_ROW,
        OOM_KILL,
        KILLED,
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    prop_oneof![
        3 => proptest::sample::select(markers),
        1 => "\\PC{0,80}",
    ]
}

fn check(out: &ParseOutput) -> Result<(), TestCaseError> {
    for (i, e) in out.events.iter().enumerate() {
        prop_assert_eq!(e.id, i + 1);
        prop_assert!(e.first_line <= e.last_line);
    }
    Ok(())
}

proptest! {
    #[test]
    fn arbitrary_text_never_panics(raw in proptest::collection::vec("\\PC{0,100}", 0..60)) {
        let out = parse_events(to_lines(&raw).into_iter());
        check(&out)?;
    }

    #[test]
    fn shuffled_real_lines_never_panic(raw in proptest::collection::vec(line_strategy(), 0..120)) {
        let out = parse_events(to_lines(&raw).into_iter());
        check(&out)?;
    }
}
