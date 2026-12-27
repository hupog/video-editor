use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StartSet {
    #[default]
    Basic,
    Social,
    Cinema,
    All,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PickedBy {
    #[default]
    Start,
    User,
    Assistant,
    Rule,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ToolView {
    pub start: StartSet,
    pub shown: BTreeSet<String>,
    pub hidden: BTreeSet<String>,
    pub picked: PickedBy,
    pub reason: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ToolDefaults {
    pub start: StartSet,
    pub own: Option<ToolView>,
    pub uses_own: bool,
}
