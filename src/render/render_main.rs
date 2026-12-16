use crate::facts::facts_main;
use crate::rules::rules_main;

use clap::ValueEnum;

#[derive(Clone, Copy, Debug, ValueEnum)]
pub enum Format {
    Text,
    Json,
    Markdown,
}
pub struct RenderOptions {
    pub color: bool,
    pub verbose: bool,
}

pub enum RenderError {
    Serialize(String),
} // the only fallible part

pub fn render_report(
    r: &facts_main::Report,
    f: Format,
    o: &RenderOptions,
) -> Result<String, RenderError> {
    Ok(String::from("Report rendering not implemented yet"))
}

pub fn render_events(
    e: &[facts_main::OomEvent],
    f: Format,
    o: &RenderOptions,
) -> Result<String, RenderError> {
    Ok(String::from("Report rendering not implemented yet"))
}

pub fn render_event_detail(
    e: &facts_main::OomEvent,
    findings: Option<&[facts_main::Finding]>,
    f: Format,
    o: &RenderOptions,
) -> Result<String, RenderError> {
    Ok(String::from("Report rendering not implemented yet"))
}

pub fn render_check(
    c: &facts_main::CheckReport,
    f: Format,
    o: &RenderOptions,
) -> Result<String, RenderError> {
    Ok(String::from("Report rendering not implemented yet"))
}

pub fn render_cgroup(
    s: &facts_main::CgroupSnapshot,
    f: Format,
    o: &RenderOptions,
) -> Result<String, RenderError> {
    Ok(String::from("Report rendering not implemented yet"))
}

pub fn render_rules(
    r: &[rules_main::RuleInfo],
    f: Format,
    o: &RenderOptions,
) -> Result<String, RenderError> {
    Ok(String::from("Report rendering not implemented yet"))
}
