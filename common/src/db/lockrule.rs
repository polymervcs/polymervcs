use serde::{Deserialize, Serialize};
use uuid::{NoContext, Timestamp, Uuid};

use super::{branch::BranchId, manytomany::lockruledestinations::LockRuleDestinations};

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone, toasty::Embed)]
pub struct LockRuleId(pub Uuid);

impl std::fmt::Display for LockRuleId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0.to_string())
    }
}

impl LockRuleId {
    pub fn new(time: &jiff::Timestamp) -> Self {
        let timestamp = Timestamp::from_unix(NoContext, time.as_second() as u64, time.subsec_nanosecond() as u32);
        LockRuleId(Uuid::new_v7(timestamp))
    }
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone, toasty::Model)]
pub struct LockRule {
    #[key]
    pub lock_rule_id: LockRuleId,
    #[has_many]
    #[serde(skip_serializing, default)]
    pub destinations: toasty::Deferred<Vec<LockRuleDestinations>>,
    // Full branch names or wildcards, e.g. "main/experiment", "main/experiments/*", "*/art-concepts/*"
    pub excluded_branches: Vec<String>,
    // A file or folder pattern ("*.png", "**/Library/*.prefs", "*.logicx"); a leading '!' never locks, later rules win
    pub pattern: String,
}
impl LockRule {
    pub fn validate_pattern(pattern: &str) -> Result<(), &'static str> {
        let pattern = pattern.strip_prefix('!').unwrap_or(pattern);
        if pattern.trim_matches('/').is_empty() {
            return Err("Enter a file or folder pattern");
        }
        if pattern.starts_with('!') {
            return Err("Use a single ! for files that should never lock");
        }
        validate_glob(pattern)
    }

    pub fn validate_excluded_branch(excluded_branch: &str) -> Result<(), &'static str> {
        if excluded_branch.is_empty() {
            return Err("Enter a branch name or pattern");
        }
        if excluded_branch.starts_with('!') {
            return Err("Excluded branches can't start with !");
        }
        if excluded_branch.starts_with('/') || excluded_branch.ends_with('/') {
            return Err("Full branch names don't start or end with /, like main/experiment");
        }
        validate_glob(excluded_branch)
    }
}

fn validate_glob(pattern: &str) -> Result<(), &'static str> {
    if pattern.chars().any(char::is_control) {
        return Err("Patterns can't contain tabs or line breaks");
    }
    if pattern.contains('\\') {
        return Err("Use / as the separator, not \\");
    }
    if pattern.contains("//") {
        return Err("Remove the empty name between //");
    }

    for segment in pattern.trim_matches('/').split('/') {
        if segment == "." || segment == ".." {
            return Err("Patterns can't use . or .. as a name");
        }
        if segment.contains("**") && segment != "**" {
            return Err("** has to stand alone between /, like **/Library");
        }
    }

    let mut in_class = false;
    let mut in_group = false;
    for c in pattern.chars() {
        match c {
            '[' if !in_class => in_class = true,
            ']' if in_class => in_class = false,
            '{' if !in_class && in_group => return Err("{ } groups can't be nested"),
            '{' if !in_class => in_group = true,
            '}' if !in_class && !in_group => return Err("There's a } without a {"),
            '}' if !in_class => in_group = false,
            _ => {}
        }
    }
    if in_class {
        return Err("There's a [ without a ]");
    }
    if in_group {
        return Err("There's a { without a }");
    }

    Ok(())
}

#[derive(Serialize, Deserialize, PartialEq, Eq, Hash, Debug, Clone)]
pub struct LockRuleDestination {
    pub branch_id: BranchId,
    pub full_branch_name: String,
}

// A LockRule with its destinations resolved, since the model's own are deferred and never serialized
#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
pub struct LockRuleDetails {
    pub lock_rule_id: LockRuleId,
    pub destinations: Vec<LockRuleDestination>,
    pub excluded_branches: Vec<String>,
    pub pattern: String,
}
