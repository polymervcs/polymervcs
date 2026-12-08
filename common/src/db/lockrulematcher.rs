use globset::{GlobBuilder, GlobMatcher};

use crate::db::{filepath::FilePath, lockrule::{LockRuleDestination, LockRuleDetails}};

pub struct LockRuleMatcher {
    rules: Vec<CompiledLockRule>,
}

struct CompiledLockRule {
    pattern: GlobMatcher,
    is_negative: bool,
    folders_only: bool,
    destinations: Vec<LockRuleDestination>,
    excluded_branches: Vec<GlobMatcher>,
}

pub struct BranchLockRules<'a> {
    rules: Vec<(&'a CompiledLockRule, &'a LockRuleDestination)>,
}

impl LockRuleMatcher {
    pub fn new(rules: Vec<LockRuleDetails>) -> Self {
        let rules = rules.into_iter()
            .filter_map(|rule| match CompiledLockRule::new(&rule) {
                Ok(compiled) => Some(compiled),
                Err(err) => {
                    dioxus::prelude::warn!("Ignoring lock rule {} (\"{}\"): {err}", rule.lock_rule_id, rule.pattern);
                    None
                },
            })
            .collect();
        Self { rules }
    }

    pub fn check_pattern(pattern: &str) -> Result<(), globset::Error> {
        compile_pattern(pattern).map(|_| ())
    }

    pub fn check_excluded_branch(excluded_branch: &str) -> Result<(), globset::Error> {
        compile_branch_pattern(excluded_branch).map(|_| ())
    }

    pub fn for_branch(&self, full_branch_name: &str) -> BranchLockRules<'_> {
        let rules = self.rules.iter()
            .filter(|rule| !rule.excluded_branches.iter().any(|excluded_branch| excluded_branch.is_match(full_branch_name)))
            .filter_map(|rule| {
                let destination = rule.destinations.iter()
                    .filter(|destination| is_at_or_under(full_branch_name, &destination.full_branch_name))
                    .max_by_key(|destination| destination.full_branch_name.len())?;
                Some((rule, destination))
            })
            .collect();
        BranchLockRules { rules }
    }
}

impl BranchLockRules<'_> {
    pub fn is_empty(&self) -> bool {
        self.rules.is_empty()
    }

    pub fn destination(&self, path: &str) -> Option<&LockRuleDestination> {
        let (rule, destination) = self.rules.iter().rev().find(|(rule, _)| rule.matches(path))?;
        (!rule.is_negative).then_some(*destination)
    }
}

impl CompiledLockRule {
    fn new(rule: &LockRuleDetails) -> Result<Self, globset::Error> {
        let (pattern, is_negative, folders_only) = compile_pattern(&rule.pattern)?;
        let excluded_branches = rule.excluded_branches.iter()
            .map(|excluded_branch| compile_branch_pattern(excluded_branch))
            .collect::<Result<_, _>>()?;
        Ok(Self { pattern, is_negative, folders_only, destinations: rule.destinations.clone(), excluded_branches })
    }

    fn matches(&self, path: &str) -> bool {
        (!self.folders_only && self.pattern.is_match(path)) || FilePath::parent_paths(path).any(|folder| self.pattern.is_match(folder))
    }
}

fn compile_pattern(pattern: &str) -> Result<(GlobMatcher, bool, bool), globset::Error> {
    let (is_negative, pattern) = match pattern.strip_prefix('!') {
        Some(pattern) => (true, pattern),
        None => (false, pattern),
    };
    let folders_only = pattern.ends_with('/');
    let pattern = pattern.trim_end_matches('/');
    let glob = match pattern.contains('/') {
        true => pattern.trim_start_matches('/').to_string(),
        false => format!("**/{pattern}"),
    };
    let matcher = GlobBuilder::new(&glob)
        .literal_separator(true)
        .case_insensitive(true)
        .backslash_escape(false)
        .build()?
        .compile_matcher();
    Ok((matcher, is_negative, folders_only))
}

fn compile_branch_pattern(pattern: &str) -> Result<GlobMatcher, globset::Error> {
    Ok(GlobBuilder::new(pattern)
        .literal_separator(true)
        .backslash_escape(false)
        .build()?
        .compile_matcher())
}

fn is_at_or_under(full_branch_name: &str, destination: &str) -> bool {
    full_branch_name.strip_prefix(destination).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    #[rstest]
    #[case::the_branch_itself("main", "main", true)]
    #[case::a_child("main/feature", "main", true)]
    #[case::a_grandchild("main/feature/fix", "main", true)]
    #[case::a_name_starting_with_it("main2", "main", false)]
    #[case::a_child_of_a_name_starting_with_it("main2/feature", "main", false)]
    #[case::a_parent("main", "main/feature", false)]
    #[case::a_sibling("main/other", "main/feature", false)]
    #[case::case_matters("Main/feature", "main", false)]
    // Branch names only use "/"
    #[case::backslash_is_part_of_a_name("main\\feature", "main", false)]
    fn is_at_or_under_checks_whole_branch_names(#[case] full_branch_name: &str, #[case] destination: &str, #[case] expected: bool) {
        assert_eq!(is_at_or_under(full_branch_name, destination), expected);
    }
}
