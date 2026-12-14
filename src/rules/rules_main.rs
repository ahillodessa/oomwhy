use crate::facts::facts_main;

pub trait Rule {
    fn id(&self) -> RuleId;
    fn kind(&self) -> RuleKind; // Cause or Factor
    fn evaluate(&self, facts: &facts_main::FactSet) -> Option<facts_main::Finding>;
}

pub enum RuleKind {
    Cause,
    Factor,
}

#[derive(Debug)]
pub enum RuleId {
    CgroupLimitHit,
    GlobalShortage,
    SharedMemoryDominates,
    NotThePageCache,
    NoSwap,
    VictimVsBiggest,
    GroupKill,
    ThrottledFirst,
    HighMisconfigured,
    ManySmallProcesses,
    Exit137Ambiguous,
    OomdKill,
    LimitHitWithoutKill,
    NoEvidence,
}

pub struct RuleInfo {
    pub id: RuleId,
    pub kind: RuleKind,
    pub description: &'static str,
    pub needs: Vec<facts_main::FactKey>,
}

pub fn all_rules() -> Vec<Box<dyn Rule>> {
    Vec::new()
}
pub fn evaluate(facts: &facts_main::FactSet, checked: &[String]) -> Vec<facts_main::Finding> {
    Vec::new()
}
pub fn describe_all() -> Vec<RuleInfo> {
    Vec::new()
} // for `explain --list-rules`
