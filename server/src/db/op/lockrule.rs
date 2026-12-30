use std::collections::HashSet;

use dioxus::prelude::*;

use common::db::{branch::{Branch, BranchId}, lockrule::{LockRule, LockRuleDestination, LockRuleDetails, LockRuleId}, lockrulematcher::LockRuleMatcher, manytomany::lockruledestinations::LockRuleDestinations, user::UserId};
use crate::{
    db::op::revision::bump_revision,
    events::{
        details::{lockrulecreated::LockRuleCreated, lockruledeleted::LockRuleDeleted, lockruleupdated::LockRuleUpdated},
        event::Event,
        eventbranch::EventBranch,
        eventdetails::EventDetails,
        events::Events,
    },
};

pub async fn get_lock_rules(db: &mut dyn toasty::Executor) -> Result<Vec<LockRuleDetails>, anyhow::Error> {
    LockRuleDetails::get_all(db).await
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

pub async fn create_lock_rules(db: &mut dyn toasty::Executor, events: &Events, user_id: UserId, patterns: Vec<String>, destinations: Vec<BranchId>, excluded_branches: Vec<String>) -> Result<Vec<LockRuleId>, anyhow::Error> {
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
    let mut new_events = vec![];
    let mut tx = db.transaction().await?;
    {
        // Clients sync lock rules, to know which files need locks
        let revision = bump_revision(&mut tx).await?.revision;
        check_destinations_exist(&mut tx, &destinations).await?;
        let event_destinations = EventBranch::load_all(&mut tx, destinations.clone()).await?;

        for (index, pattern) in patterns.into_iter().enumerate() {
            let lock_rule_id = LockRuleId::new(&(now + jiff::SignedDuration::from_millis(index as i64)));

            toasty::create!(LockRule {
                lock_rule_id: lock_rule_id,
                excluded_branches: excluded_branches.clone(),
                pattern: pattern.clone(),
            }).exec(&mut tx).await?;

            for branch_id in &destinations {
                toasty::create!(LockRuleDestinations {
                    lock_rule_id: lock_rule_id,
                    branch_id: *branch_id,
                }).exec(&mut tx).await?;
            }

            lock_rule_ids.push(lock_rule_id);
            new_events.push(Event::new(Some(revision), Some(user_id), EventDetails::LockRuleCreated(LockRuleCreated {
                lock_rule_id,
                pattern,
                destinations: event_destinations.clone(),
                excluded_branches: excluded_branches.clone(),
            })));
        }
    }
    tx.commit().await?;
    for event in new_events {
        events.publish(event);
    }

    Ok(lock_rule_ids)
}

pub async fn update_lock_rule(db: &mut dyn toasty::Executor, events: &Events, user_id: UserId, lock_rule_id: LockRuleId, pattern: String, destinations: Vec<BranchId>, excluded_branches: Vec<String>) -> Result<(), anyhow::Error> {
    let pattern = pattern.trim().to_owned();
    validate_pattern(&pattern)?;
    let (destinations, excluded_branches) = validate_branches(destinations, excluded_branches)?;

    let mut tx = db.transaction().await?;
    let event = {
        let revision = bump_revision(&mut tx).await?.revision;

        let Some(old_lock_rule) = LockRule::filter_by_lock_rule_id(&lock_rule_id).first().exec(&mut tx).await? else {
            return Err(HttpError::new(StatusCode::NOT_FOUND, "That lock rule no longer exists").into());
        };
        check_destinations_exist(&mut tx, &destinations).await?;
        let old_destinations = get_event_destinations(&mut tx, &lock_rule_id).await?;

        LockRule::update_by_lock_rule_id(&lock_rule_id)
            .excluded_branches(excluded_branches.clone())
            .pattern(pattern.clone())
            .exec(&mut tx).await?;

        LockRuleDestinations::filter_by_lock_rule_id(&lock_rule_id).delete().exec(&mut tx).await?;
        for branch_id in &destinations {
            toasty::create!(LockRuleDestinations {
                lock_rule_id: lock_rule_id,
                branch_id: *branch_id,
            }).exec(&mut tx).await?;
        }

        Event::new(Some(revision), Some(user_id), EventDetails::LockRuleUpdated(LockRuleUpdated {
            lock_rule_id,
            pattern,
            old_pattern: old_lock_rule.pattern,
            destinations: EventBranch::load_all(&mut tx, destinations).await?,
            old_destinations,
            excluded_branches,
            old_excluded_branches: old_lock_rule.excluded_branches,
        }))
    };
    tx.commit().await?;
    events.publish(event);

    Ok(())
}

pub async fn delete_lock_rule(db: &mut dyn toasty::Executor, events: &Events, user_id: UserId, lock_rule_id: LockRuleId) -> Result<(), anyhow::Error> {
    let mut tx = db.transaction().await?;
    let event = {
        let revision = bump_revision(&mut tx).await?.revision;

        let Some(lock_rule) = LockRule::filter_by_lock_rule_id(&lock_rule_id).first().exec(&mut tx).await? else {
            return Err(HttpError::new(StatusCode::NOT_FOUND, "That lock rule no longer exists").into());
        };
        let destinations = get_event_destinations(&mut tx, &lock_rule_id).await?;

        LockRuleDestinations::filter_by_lock_rule_id(&lock_rule_id).delete().exec(&mut tx).await?;
        LockRule::filter_by_lock_rule_id(&lock_rule_id).delete().exec(&mut tx).await?;

        Event::new(Some(revision), Some(user_id), EventDetails::LockRuleDeleted(LockRuleDeleted {
            lock_rule_id,
            pattern: lock_rule.pattern,
            destinations,
            excluded_branches: lock_rule.excluded_branches,
        }))
    };
    tx.commit().await?;
    events.publish(event);

    Ok(())
}

async fn get_event_destinations(db: &mut dyn toasty::Executor, lock_rule_id: &LockRuleId) -> Result<Vec<EventBranch>, anyhow::Error> {
    let branch_ids = LockRuleDestinations::filter_by_lock_rule_id(lock_rule_id).exec(db).await?.into_iter()
        .map(|destination| destination.branch_id)
        .collect();
    EventBranch::load_all(db, branch_ids).await
}

fn validate_pattern(pattern: &str) -> Result<(), anyhow::Error> {
    if let Err(reason) = LockRule::validate_pattern(pattern) {
        return Err(HttpError::new(StatusCode::BAD_REQUEST, format!("\"{pattern}\": {reason}")).into());
    }
    LockRuleMatcher::check_pattern(pattern)
        .map_err(|err| HttpError::new(StatusCode::BAD_REQUEST, format!("\"{pattern}\": {}", err.kind())).into())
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
        if let Err(err) = LockRuleMatcher::check_excluded_branch(excluded_branch) {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, format!("Excluded branch \"{excluded_branch}\": {}", err.kind())).into());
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

pub(crate) fn trim_lines(lines: Vec<String>) -> Vec<String> {
    lines.into_iter()
        .map(|line| line.trim().to_owned())
        .filter(|line| !line.is_empty())
        .collect()
}
