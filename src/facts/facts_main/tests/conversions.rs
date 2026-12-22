use super::super::*;
use super::helpers::*;

#[test]
fn kind_unknown_gives_no_event_kind_fact() {
    let mut ev = cgroup_event();
    ev.kind = OomKind::Unknown;
    assert!(
        !facts_from_event(&ev)
            .iter()
            .any(|f| f.key == FactKey::EventKind)
    );
}

#[test]
fn cgroup_kind_becomes_text() {
    let facts = facts_from_event(&cgroup_event());
    let f = facts.iter().find(|f| f.key == FactKey::EventKind).unwrap();
    assert_eq!(f.value, FactValue::Text("cgroup".into()));
}

#[test]
fn victim_pid_and_score_have_the_right_types() {
    let mut ev = cgroup_event();
    ev.victim = Some(victim(83447, Some(-1000)));
    let facts = facts_from_event(&ev);
    let get = |k: FactKey| facts.iter().find(|f| f.key == k).map(|f| f.value.clone());
    assert_eq!(get(FactKey::VictimPid), Some(FactValue::Count(83447)));
    assert_eq!(get(FactKey::VictimOomScoreAdj), Some(FactValue::Int(-1000)));
}

#[test]
fn victim_without_score_gives_no_score_fact() {
    let mut ev = cgroup_event();
    ev.victim = Some(victim(1, None));
    assert!(
        !facts_from_event(&ev)
            .iter()
            .any(|f| f.key == FactKey::VictimOomScoreAdj)
    );
}

#[test]
fn every_fact_has_kernel_log_source_and_first_line_evidence() {
    for f in facts_from_event(&cgroup_event()) {
        assert_eq!(f.source, FactSource::KernelLog);
        assert_eq!(f.evidence, Evidence::LogLine { index: 10 });
    }
}
