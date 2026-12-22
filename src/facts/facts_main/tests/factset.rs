use super::super::*;
use super::helpers::*;

fn set(facts: Vec<Fact>) -> FactSet {
    FactSet::from(facts)
}

#[test]
fn empty_set_answers_nothing() {
    let s = FactSet::default();
    assert_eq!(s.bytes(FactKey::Limit), None);
    assert!(s.all(FactKey::Limit).is_empty());
    assert!(!s.has_source(FactSource::KernelLog));
    assert_eq!(s.agree(FactKey::Limit), None);
}

#[test]
fn bytes_returns_the_value_of_a_single_fact() {
    let s = set(vec![fact(FactKey::Limit, 10, FactSource::KernelLog)]);
    assert_eq!(s.bytes(FactKey::Limit), Some(10));
    assert_eq!(s.bytes(FactKey::Anon), None);
}

#[test]
fn a_real_zero_is_a_value() {
    let s = set(vec![fact(FactKey::SwapMax, 0, FactSource::KernelLog)]);
    assert_eq!(s.bytes(FactKey::SwapMax), Some(0));
}

#[test]
fn wrong_type_gives_none() {
    let s = set(facts_from_event(&cgroup_event()));
    assert_eq!(s.bytes(FactKey::EventKind), None);
    assert_eq!(s.text(FactKey::Limit), None);
    assert_eq!(s.text(FactKey::EventKind), Some("cgroup"));
}

#[test]
fn kernel_log_wins_over_live_cgroup_in_any_order() {
    let a = set(vec![
        fact(FactKey::Limit, 99, FactSource::LiveCgroup),
        fact(FactKey::Limit, 10, FactSource::KernelLog),
    ]);
    let b = set(vec![
        fact(FactKey::Limit, 10, FactSource::KernelLog),
        fact(FactKey::Limit, 99, FactSource::LiveCgroup),
    ]);
    assert_eq!(a.bytes(FactKey::Limit), Some(10));
    assert_eq!(b.bytes(FactKey::Limit), Some(10));
    assert_eq!(
        a.fact(FactKey::Limit).unwrap().source,
        FactSource::KernelLog
    );
}

#[test]
fn all_returns_every_sources_answer() {
    let s = set(vec![
        fact(FactKey::Limit, 10, FactSource::KernelLog),
        fact(FactKey::Limit, 20, FactSource::LiveCgroup),
        fact(FactKey::Anon, 5, FactSource::KernelLog),
    ]);
    assert_eq!(s.all(FactKey::Limit).len(), 2);
    assert_eq!(s.all(FactKey::Anon).len(), 1);
}

#[test]
fn has_source_reports_only_what_is_present() {
    let s = set(vec![fact(FactKey::Limit, 10, FactSource::KernelLog)]);
    assert!(s.has_source(FactSource::KernelLog));
    assert!(!s.has_source(FactSource::LiveCgroup));
}

#[test]
fn agree_is_none_with_one_source() {
    let s = set(vec![fact(FactKey::Limit, 10, FactSource::KernelLog)]);
    assert_eq!(s.agree(FactKey::Limit), None);
}

#[test]
fn agree_is_true_when_two_sources_match() {
    let s = set(vec![
        fact(FactKey::Limit, 10, FactSource::KernelLog),
        fact(FactKey::Limit, 10, FactSource::LiveCgroup),
    ]);
    assert_eq!(s.agree(FactKey::Limit), Some(true));
}

#[test]
fn agree_is_false_when_two_sources_differ() {
    let s = set(vec![
        fact(FactKey::Limit, 10, FactSource::KernelLog),
        fact(FactKey::Limit, 20, FactSource::LiveCgroup),
    ]);
    assert_eq!(s.agree(FactKey::Limit), Some(false));
}

#[test]
fn a_set_built_from_a_real_event_answers_like_the_event() {
    let s = set(facts_from_event(&cgroup_event()));
    assert_eq!(s.bytes(FactKey::Limit), Some(1_048_576));
    assert_eq!(s.bytes(FactKey::SwapMax), Some(0));
    assert_eq!(s.text(FactKey::EventKind), Some("cgroup"));
}
