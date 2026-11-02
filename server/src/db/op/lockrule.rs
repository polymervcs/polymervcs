use std::collections::{HashMap, HashSet};

use dioxus::prelude::*;

use common::db::{branch::{Branch, BranchId}, lockrule::{LockRule, LockRuleDestination, LockRuleDetails, LockRuleId}, manytomany::lockruledestinations::LockRuleDestinations};
use crate::db::op::revision::take_write_lock;

pub async fn get_lock_rules(db: &mut dyn toasty::Executor) -> Result<Vec<LockRuleDetails>, anyhow::Error> {
    let branch_names: HashMap<BranchId, String> = get_lock_rule_branches(db).await?
        .into_iter()
        .map(|destination| (destination.branch_id, destination.full_branch_name))
        .collect();
    let lock_rule_destinations = LockRuleDestinations::all().exec(db).await?;

    let mut lock_rules: Vec<LockRuleDetails> = LockRule::all().exec(db).await?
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

pub async fn get_lock_rule_branches(db: &mut dyn toasty::Executor) -> Result<Vec<LockRuleDestination>, anyhow::Error> {
    let mut branches = vec![];
    for branch in Branch::all().exec(db).await? {
        branches.push(LockRuleDestination {
            full_branch_name: branch.branch_id.get_full_branch_name(db).await?,
            branch_id: branch.branch_id,
        });
    }
    branches.sort_by(|a, b| a.full_branch_name.cmp(&b.full_branch_name));

    Ok(branches)
}

pub async fn create_lock_rules(db: &mut dyn toasty::Executor, patterns: Vec<String>, destinations: Vec<BranchId>, excluded_branches: Vec<String>) -> Result<Vec<LockRuleId>, anyhow::Error> {
    let patterns = trim_lines(patterns);
    if patterns.is_empty() {
        return Err(HttpError::new(StatusCode::BAD_REQUEST, "Add at least one file or folder pattern").into());
    }
    let mut seen_patterns = HashSet::new();
    for pattern in &patterns {
        validate_pattern(pattern)?;
        if !seen_patterns.insert(pattern) {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, format!("\"{pattern}\" is listed more than once")).into());
        }
    }
    let (destinations, excluded_branches) = validate_branches(destinations, excluded_branches)?;

    let now = jiff::Timestamp::now();
    let mut lock_rule_ids = vec![];
    let mut tx = db.transaction().await?;
    {
        take_write_lock(&mut tx).await?;
        check_destinations_exist(&mut tx, &destinations).await?;

        for (index, pattern) in patterns.into_iter().enumerate() {
            let lock_rule_id = LockRuleId::new(&(now + jiff::SignedDuration::from_millis(index as i64)));

            toasty::create!(LockRule {
                lock_rule_id: lock_rule_id.clone(),
                excluded_branches: excluded_branches.clone(),
                pattern,
            }).exec(&mut tx).await?;

            for branch_id in &destinations {
                toasty::create!(LockRuleDestinations {
                    lock_rule_id: lock_rule_id.clone(),
                    branch_id: *branch_id,
                }).exec(&mut tx).await?;
            }

            lock_rule_ids.push(lock_rule_id);
        }
    }
    tx.commit().await?;

    Ok(lock_rule_ids)
}

pub async fn update_lock_rule(db: &mut dyn toasty::Executor, lock_rule_id: LockRuleId, pattern: String, destinations: Vec<BranchId>, excluded_branches: Vec<String>) -> Result<(), anyhow::Error> {
    let pattern = pattern.trim().to_owned();
    validate_pattern(&pattern)?;
    let (destinations, excluded_branches) = validate_branches(destinations, excluded_branches)?;

    let mut tx = db.transaction().await?;
    {
        take_write_lock(&mut tx).await?;

        if LockRule::filter_by_lock_rule_id(&lock_rule_id).first().exec(&mut tx).await?.is_none() {
            return Err(HttpError::new(StatusCode::NOT_FOUND, "That lock rule no longer exists").into());
        }
        check_destinations_exist(&mut tx, &destinations).await?;

        LockRule::update_by_lock_rule_id(&lock_rule_id)
            .excluded_branches(excluded_branches)
            .pattern(pattern)
            .exec(&mut tx).await?;

        LockRuleDestinations::filter_by_lock_rule_id(&lock_rule_id).delete().exec(&mut tx).await?;
        for branch_id in destinations {
            toasty::create!(LockRuleDestinations {
                lock_rule_id: lock_rule_id.clone(),
                branch_id,
            }).exec(&mut tx).await?;
        }
    }
    tx.commit().await?;

    Ok(())
}

pub async fn delete_lock_rule(db: &mut dyn toasty::Executor, lock_rule_id: LockRuleId) -> Result<(), anyhow::Error> {
    let mut tx = db.transaction().await?;
    {
        take_write_lock(&mut tx).await?;

        if LockRule::filter_by_lock_rule_id(&lock_rule_id).first().exec(&mut tx).await?.is_none() {
            return Err(HttpError::new(StatusCode::NOT_FOUND, "That lock rule no longer exists").into());
        }

        LockRuleDestinations::filter_by_lock_rule_id(&lock_rule_id).delete().exec(&mut tx).await?;
        LockRule::filter_by_lock_rule_id(&lock_rule_id).delete().exec(&mut tx).await?;
    }
    tx.commit().await?;

    Ok(())
}

fn validate_pattern(pattern: &str) -> Result<(), anyhow::Error> {
    LockRule::validate_pattern(pattern)
        .map_err(|reason| HttpError::new(StatusCode::BAD_REQUEST, format!("\"{pattern}\": {reason}")).into())
}

fn validate_branches(destinations: Vec<BranchId>, excluded_branches: Vec<String>) -> Result<(HashSet<BranchId>, Vec<String>), anyhow::Error> {
    let destinations: HashSet<BranchId> = destinations.into_iter().collect();
    let mut seen_excluded_branches = HashSet::new();
    let excluded_branches: Vec<String> = trim_lines(excluded_branches).into_iter()
        .filter(|excluded_branch| seen_excluded_branches.insert(excluded_branch.clone()))
        .collect();

    if destinations.is_empty() {
        return Err(HttpError::new(StatusCode::BAD_REQUEST, "A lock rule needs at least one destination branch").into());
    }
    for excluded_branch in &excluded_branches {
        if let Err(reason) = LockRule::validate_excluded_branch(excluded_branch) {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, format!("Excluded branch \"{excluded_branch}\": {reason}")).into());
        }
    }

    Ok((destinations, excluded_branches))
}

async fn check_destinations_exist(db: &mut dyn toasty::Executor, destinations: &HashSet<BranchId>) -> Result<(), anyhow::Error> {
    for branch_id in destinations {
        if Branch::filter_by_branch_id(branch_id).first().exec(db).await?.is_none() {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "One of the destination branches no longer exists").into());
        }
    }

    Ok(())
}

fn trim_lines(lines: Vec<String>) -> Vec<String> {
    lines.into_iter()
        .map(|line| line.trim().to_owned())
        .filter(|line| !line.is_empty())
        .collect()
}
