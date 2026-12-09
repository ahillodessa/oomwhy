use crate::facts::facts_main;

pub trait FactProvider {
    fn name(&self) -> &'static str;
    fn collect(&self, ctx: &ProviderContext) -> ProviderResult;
}

pub struct ProviderContext<'a> {
    pub event: &'a facts_main::OomEvent,
    pub unit: Option<String>,
    pub container: Option<String>,
}

pub enum ProviderResult {
    Facts(Vec<facts_main::Fact>),
    NotApplicable(String),       // e.g. no unit name known
    Unavailable(String),         // e.g. tool missing, denied, timeout
}

pub struct Collected {
    pub facts: Vec<facts_main::Fact>,
    pub checked: Vec<String>,    // "systemd: unavailable (systemctl not found)"
}

pub fn collect_all(providers: &[Box<dyn FactProvider>], ctx: &ProviderContext) -> Collected {
    Collected {
        facts: Vec::new(),
        checked: Vec::new(),
    }
}
pub fn check_available() -> Vec<facts_main::CheckItem> {
    let ret_val = Vec::new();
    ret_val
}     // systemctl, docker, podman present?