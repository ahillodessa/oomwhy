use crate::facts::data_model;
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
    r: &data_model::Report,
    f: Format,
    o: &RenderOptions,
) -> Result<String, RenderError> {
    Ok(String::from("Report rendering not implemented yet"))
}

pub fn render_events(
    e: &[data_model::OomEvent],
    f: Format,
    o: &RenderOptions,
) -> Result<String, RenderError> {
    Ok(String::from("Report rendering not implemented yet"))
}

pub fn render_event_detail(
    e: &data_model::OomEvent,
    findings: Option<&[data_model::Finding]>,
    f: Format,
    o: &RenderOptions,
) -> Result<String, RenderError> {
    Ok(String::from("Report rendering not implemented yet"))
}

pub fn render_check(
    c: &data_model::CheckReport,
    f: Format,
    o: &RenderOptions,
) -> Result<String, RenderError> {
    Ok(String::from("Report rendering not implemented yet"))
}

pub fn render_cgroup(
    s: &data_model::CgroupSnapshot,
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
