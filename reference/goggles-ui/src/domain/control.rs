//! Deserialize-only shapes for the control replies: `mods.list` → `ModEntry`,
//! `plugin.validate` → `Validation`, `logs.tail` → `LogEntry`, parsed at the JSON
//! boundary like the rest of `domain`. No behaviour, no `Serialize`: nothing here
//! re-emits JSON. Fields that are not `Option` are required — one `mods.list` entry
//! missing `id`, `name` or `path` fails the parse — while `warnings` defaults to empty.
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
pub struct ModEntry {
    pub id: String,
    pub name: String,
    pub enabled: Option<bool>,
    pub path: String,
}
#[derive(Debug, Clone, Deserialize)]
pub struct Validation {
    pub valid: bool,
    pub id: String,
    pub abi: Option<String>,
    pub machine: Option<String>,
    pub exports: Option<Vec<String>>,
    pub has_descriptor: Option<bool>,
    #[serde(default)]
    pub warnings: Vec<String>,
    pub reason_code: Option<String>,
    pub reason: Option<String>,
}
#[derive(Debug, Clone, Deserialize)]
pub struct LogEntry {
    pub t: Option<String>,
    pub level: String,
    pub msg: String,
}
