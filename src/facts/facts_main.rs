use crate::facts::data_model::*;

pub fn facts_from_event(event: &OomEvent) -> Vec<Fact> {
    let mut facts = Vec::new();
    // TODO: implementation for other sources
    // would be available in version up to 1.0
    let evidence = Evidence::LogLine {
        index: event.first_line,
    };
    let source = FactSource::KernelLog;

    let mut add_fact = |key: FactKey, value: Option<FactValue>| {
        if let Some(v) = value {
            facts.push(Fact {
                key,
                value: v,
                source,
                evidence: evidence.clone(),
            });
        }
    };

    if let Some(memcg) = &event.memcg {
        add_fact(FactKey::Usage, memcg.usage.map(FactValue::Bytes));
        add_fact(FactKey::Anon, memcg.anon.map(FactValue::Bytes));
        add_fact(FactKey::Limit, memcg.limit.map(FactValue::Bytes));
        add_fact(FactKey::File, memcg.file.map(FactValue::Bytes));
        add_fact(FactKey::KernelMem, memcg.kernel.map(FactValue::Bytes));
        add_fact(FactKey::Shmem, memcg.shmem.map(FactValue::Bytes));
        add_fact(FactKey::PageTables, memcg.page_tables.map(FactValue::Bytes));
        add_fact(FactKey::SwapUsage, memcg.swap_usage.map(FactValue::Bytes));
        add_fact(FactKey::SwapMax, memcg.swap_limit.map(FactValue::Bytes));
    };
    add_fact(
        FactKey::EventKind,
        event.kind.as_str().map(|s| FactValue::Text(s.to_string())),
    );
    if let Some(victim) = &event.victim {
        add_fact(
            FactKey::VictimPid,
            Some(FactValue::Count(u64::from(victim.task.pid))),
        );
        add_fact(
            FactKey::VictimOomScoreAdj,
            victim.oom_score_adj.map(|a| FactValue::Int(i64::from(a))),
        );
    };
    facts
}

pub fn facts_from_snapshot(_s: &CgroupSnapshot) -> Vec<Fact> {
    Vec::new()
}

#[cfg(test)]
mod tests;
