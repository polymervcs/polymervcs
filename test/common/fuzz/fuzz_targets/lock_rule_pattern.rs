//! A lock rule's pattern and excluded branch as a person types them: any text, through the form's checks
//! (`LockRule::validate_pattern`, `validate_excluded_branch`) and the matcher's (`LockRuleMatcher::check_pattern`,
//! `check_excluded_branch`).
//!
//! None may panic, and whatever the form accepts the matcher compiles, as the server stores only what the form accepts
//! and every client compiles it. The input is split at its first NUL: the text before is the pattern and excluded
//! branch, the text after (split at `/`) a path and branch name to match it against, which must not panic either.

#![no_main]

use common::db::{
    branch::BranchId,
    lockrule::{LockRule, LockRuleDestination, LockRuleDetails, LockRuleId},
    lockrulematcher::LockRuleMatcher,
};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|text: &str| {
    let (pattern, path) = text.split_once('\0').unwrap_or((text, "a/b.txt"));

    let form = LockRule::validate_pattern(pattern);
    let compiled = LockRuleMatcher::check_pattern(pattern);
    if form.is_ok() {
        assert!(compiled.is_ok(), "the form accepts {pattern:?}, but it doesn't compile: {compiled:?}");
    }

    let form = LockRule::validate_excluded_branch(pattern);
    let compiled = LockRuleMatcher::check_excluded_branch(pattern);
    if form.is_ok() {
        assert!(compiled.is_ok(), "the form accepts the excluded branch {pattern:?}, but it doesn't compile: {compiled:?}");
    }

    let rule = LockRuleDetails {
        lock_rule_id: LockRuleId(Default::default()),
        destinations: vec![LockRuleDestination { branch_id: BranchId(Default::default()), full_branch_name: "main".into() }],
        excluded_branches: vec![pattern.to_owned()],
        pattern: pattern.to_owned(),
    };
    let matcher = LockRuleMatcher::new(vec![rule]);
    let path: Vec<String> = path.split('/').map(str::to_owned).collect();
    let branch = format!("main/{}", path.join("/"));
    let _ = matcher.for_branch(&branch).destination(&path);
    let _ = matcher.for_branch("main").destination(&path);
});
