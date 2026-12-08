use std::{collections::HashMap, iter::Peekable, str::Chars};

use serde::{Deserialize, Serialize};
use uuid::{NoContext, Timestamp, Uuid};

use super::{branch::{Branch, BranchId}, manytomany::lockruledestinations::LockRuleDestinations};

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

    let mut chars = pattern.chars().peekable();
    let mut in_group = false;
    while let Some(c) = chars.next() {
        match c {
            '[' => validate_class(&mut chars)?,
            '{' if in_group => return Err("{ } groups can't be nested"),
            '{' => in_group = true,
            '}' if !in_group => return Err("There's a } without a {"),
            '}' => in_group = false,
            _ => {}
        }
    }
    if in_group {
        return Err("There's a { without a }");
    }

    Ok(())
}

// Reads a [ ] class after its [, the way the matcher's glob library (globset) does, so the form refuses what it can't
// compile: a ] or - first in the class (after any ! or ^) is a character, a range has to go from low to high, and
// [:name:] inside the class is a POSIX class
fn validate_class(chars: &mut Peekable<Chars>) -> Result<(), &'static str> {
    if matches!(chars.peek(), Some('!' | '^')) {
        chars.next();
    }
    // Where the last character or range starts, the low end of a range a following - makes
    let mut range_start = '\0';
    let mut in_range = false;
    let mut first = true;
    while let Some(c) = chars.next() {
        match c {
            ']' if !first => return Ok(()),
            '-' if !first && !in_range => in_range = true,
            '[' if !in_range && chars.peek() == Some(&':') => {
                range_start = posix_class(chars).map_or('[', |ranges| ranges.last().map_or('[', |range| range.0));
            }
            c if in_range => {
                if c < range_start {
                    return Err("Ranges in [ ] go from low to high, like [a-z]");
                }
                in_range = false;
            }
            c => range_start = c,
        }
        first = false;
    }
    Err("There's a [ without a ]")
}

// Reads a POSIX class like [:alpha:] after its [, as globset does: a name that isn't one it knows is used up all the
// same, while anything other than lowercase letters leaves the text to be read as characters
fn posix_class(chars: &mut Peekable<Chars>) -> Option<&'static [(char, char)]> {
    let mut ahead = chars.clone();
    ahead.next(); // The :
    let mut name = String::new();
    loop {
        match ahead.next() {
            Some(':') if ahead.peek() == Some(&']') => {
                ahead.next();
                *chars = ahead;
                return posix_class_ranges(&name);
            }
            Some(c) if c.is_ascii_lowercase() && name.len() < 8 => name.push(c),
            _ => return None,
        }
    }
}

fn posix_class_ranges(name: &str) -> Option<&'static [(char, char)]> {
    Some(match name {
        "alnum" => &[('0', '9'), ('A', 'Z'), ('a', 'z')],
        "alpha" => &[('A', 'Z'), ('a', 'z')],
        "blank" => &[('\t', '\t'), (' ', ' ')],
        "cntrl" => &[('\x00', '\x1f'), ('\x7f', '\x7f')],
        "digit" => &[('0', '9')],
        "graph" => &[('!', '~')],
        "lower" => &[('a', 'z')],
        "print" => &[(' ', '~')],
        "punct" => &[('!', '/'), (':', '@'), ('[', '`'), ('{', '~')],
        "space" => &[('\t', '\r'), (' ', ' ')],
        "upper" => &[('A', 'Z')],
        "xdigit" => &[('0', '9'), ('A', 'F'), ('a', 'f')],
        _ => return None,
    })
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

impl LockRuleDetails {
    pub async fn get_all(db: &mut dyn toasty::Executor) -> Result<Vec<LockRuleDetails>, anyhow::Error> {
        let lock_rules = LockRule::all().exec(db).await?;
        if lock_rules.is_empty() { return Ok(vec![]); }

        let mut branch_names = HashMap::new();
        for branch in Branch::all().exec(db).await? {
            branch_names.insert(branch.branch_id, branch.branch_id.get_full_branch_name(db).await?);
        }
        let lock_rule_destinations = LockRuleDestinations::all().exec(db).await?;

        let mut lock_rules: Vec<LockRuleDetails> = lock_rules
            .into_iter()
            .map(|lock_rule| {
                let mut destinations: Vec<LockRuleDestination> = lock_rule_destinations.iter()
                    .filter(|destination| destination.lock_rule_id == lock_rule.lock_rule_id)
                    .filter_map(|destination| branch_names.get(&destination.branch_id).map(|full_branch_name| LockRuleDestination {
                        branch_id: destination.branch_id,
                        full_branch_name: full_branch_name.clone(),
                    }))
                    .collect();
                destinations.sort_by(|a, b| a.full_branch_name.cmp(&b.full_branch_name));

                LockRuleDetails {
                    lock_rule_id: lock_rule.lock_rule_id,
                    destinations,
                    excluded_branches: lock_rule.excluded_branches,
                    pattern: lock_rule.pattern,
                }
            })
            .collect();

        lock_rules.sort_by(|a, b| a.lock_rule_id.0.cmp(&b.lock_rule_id.0));

        Ok(lock_rules)
    }
}
