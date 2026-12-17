use dioxus::prelude::*;

use common::{auth::user::User, db::{branch::{Branch, BranchId, DeletedBranch}, user::UserId, onetomany::branchparents::{BranchParents, Parent}}};
use crate::db::op::revision::bump_revision;

pub async fn create_branch(db: &mut toasty::Db, user: User, name: String, working_parent: Parent) -> Result<BranchId, anyhow::Error> {
    if let Err(reason) = Branch::validate_name(&name) {
        return Err(HttpError::new(StatusCode::BAD_REQUEST, reason).into());
    }
    let creation_time = jiff::Timestamp::now();
    let branch_id = BranchId::new(&creation_time);

    let mut tx = db.transaction().await?;
    {
        let revision = bump_revision(&mut tx).await?.revision;

        let Some(parent_branch) = Branch::get_from_parent(&mut tx, &working_parent).await? else {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "The branch's parent no longer exists").into());
        };

        if Branch::get_child(&mut tx, &parent_branch, &name).await?.is_some() {
            return Err(HttpError::new(StatusCode::CONFLICT, "A branch with that name already exists under this parent").into());
        }

        toasty::create!(Branch {
            branch_id,
            name,
            creation_time,
            user_id: user.id,
            revision,
        }).exec(&mut tx).await?;

        toasty::create!(BranchParents {
            branch_id,
            creation_time,
            parent: working_parent,
            revision,
        }).exec(&mut tx).await?;
    }
    tx.commit().await?;

    Ok(branch_id)
}

pub async fn get_branch_creator(db: &mut dyn toasty::Executor, branch_id: &BranchId) -> Result<Option<UserId>, anyhow::Error> {
    Ok(Branch::filter_by_branch_id(branch_id).first().exec(db).await?.map(|branch| branch.user_id))
}

pub async fn delete_branch(db: &mut dyn toasty::Executor, branch_id: BranchId) -> Result<(), anyhow::Error> {
    let mut tx = db.transaction().await?;
    {
        let revision = bump_revision(&mut tx).await?.revision;

        if Branch::filter_by_branch_id(&branch_id).first().exec(&mut tx).await?.is_none() {
            return Err(anyhow::anyhow!("Branch {:?} does not exist", branch_id));
        }

        if let Some(blocker) = branch_id.get_delete_blocker(&mut tx).await? {
            return Err(HttpError::new(StatusCode::CONFLICT, blocker.to_string()).into());
        }

        BranchParents::filter_by_branch_id(&branch_id).delete().exec(&mut tx).await?;
        Branch::filter_by_branch_id(&branch_id).delete().exec(&mut tx).await?;
        toasty::create!(DeletedBranch {
            branch_id,
            time: jiff::Timestamp::now(),
            revision,
        }).exec(&mut tx).await?;
    }
    tx.commit().await?;

    Ok(())
}

pub async fn rename_branch(db: &mut dyn toasty::Executor, branch_id: BranchId, name: String) -> Result<(), anyhow::Error> {
    if let Err(reason) = Branch::validate_name(&name) {
        return Err(HttpError::new(StatusCode::BAD_REQUEST, reason).into());
    }
    let mut tx = db.transaction().await?;
    {
        let revision = bump_revision(&mut tx).await?.revision;

        let Some(branch) = Branch::filter_by_branch_id(&branch_id).first().exec(&mut tx).await? else {
            return Err(anyhow::anyhow!("Branch {:?} does not exist", branch_id));
        };

        if let Some(parent_branch) = Branch::get_parent(&mut tx, &branch).await? {
            if let Some(sibling) = Branch::get_child(&mut tx, &parent_branch, &name).await? {
                if sibling.branch_id != branch_id {
                    return Err(HttpError::new(StatusCode::CONFLICT, "A branch with that name already exists under this parent").into());
                }
            }
        }

        Branch::update_by_branch_id(branch_id).name(name).revision(revision).exec(&mut tx).await?;
    }
    tx.commit().await?;

    Ok(())
}

#[cfg(test)]
#[path = "../../../../test/server/unit/db/op/branch.rs"]
mod tests;
