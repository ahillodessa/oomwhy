use crate::facts::data_model;

pub trait Rule {
    fn id(&self) -> data_model::RuleId;
    fn kind(&self) -> RuleKind; // Cause or Factor
    fn evaluate(&self, facts: &data_model::FactSet) -> Option<data_model::Finding>;
}

pub enum RuleKind {
    Cause,
    Factor,
}

pub struct RuleInfo {
    pub id: data_model::RuleId,
    pub kind: RuleKind,
    pub description: &'static str,
    pub needs: Vec<data_model::FactKey>,
}

pub fn all_rules() -> Vec<Box<dyn Rule>> {
    Vec::new()
}
pub fn evaluate(facts: &data_model::FactSet, checked: &[String]) -> Vec<data_model::Finding> {
    Vec::new()
}
pub fn describe_all() -> Vec<RuleInfo> {
    Vec::new()
} // for `explain --list-rules`
