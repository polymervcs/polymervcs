use dioxus::prelude::*;

use common::{auth::user::User, db::{branch::{Branch, BranchId, DeletedBranch, EditedBranch}, onetomany::{branchcommits::BranchCommits, branchparents::{BranchParents, Parent}}}};
use crate::db::op::lastupdated::touch_last_updated;

pub async fn create_branch(db: &mut toasty::Db, user: User, name: String, working_parent: Parent) -> Result<BranchId, anyhow::Error> {
    let Some(parent_branch) = Branch::get_from_parent(db, &working_parent).await? else {
        return Err(HttpError::new(StatusCode::BAD_REQUEST, "The branch's parent no longer exists").into());
    };

    if Branch::get_child(db, &parent_branch, &name).await?.is_some() {
        return Err(HttpError::new(StatusCode::CONFLICT, "A branch with that name already exists under this parent").into());
    }

    let creation_time = jiff::Timestamp::now();
    let branch_id = BranchId::new(&creation_time);

    let mut tx = db.transaction().await?;
    {
        toasty::create!(Branch {
            branch_id,
            name,
            creation_time,
            user_id: user.id,
        }).exec(&mut tx).await?;

        toasty::create!(BranchParents {
            branch_id,
            creation_time,
            parent: toasty::Json(working_parent),
        }).exec(&mut tx).await?;

        touch_last_updated(&mut tx).await?;
    }
    tx.commit().await?;

    Ok(branch_id)
}

pub async fn delete_branch(db: &mut dyn toasty::Executor, branch_id: BranchId) -> Result<(), anyhow::Error> {
    if Branch::filter_by_branch_id(&branch_id).first().exec(db).await?.is_none() {
        return Err(anyhow::anyhow!("Branch {:?} does not exist", branch_id));
    }

    if BranchCommits::filter_by_branch_id(&branch_id).first().exec(db).await?.is_some() {
        return Err(HttpError::new(StatusCode::CONFLICT, "This branch has commits and cannot be deleted").into());
    }

    // BranchParents.parent is an opaque JSON blob, so it can't be filtered on directly (see
    // Branch::get_child for the same workaround) - scan for any branch whose parent points here.
    let has_children = BranchParents::all().exec(db).await?
        .into_iter()
        .any(|branch_parent| branch_parent.parent.0 == Parent::Branch(branch_id));
    if has_children {
        return Err(HttpError::new(StatusCode::CONFLICT, "This branch has child branches and cannot be deleted").into());
    }

    let mut tx = db.transaction().await?;
    {
        BranchParents::filter_by_branch_id(&branch_id).delete().exec(&mut tx).await?;
        EditedBranch::filter_by_branch_id(&branch_id).delete().exec(&mut tx).await?;
        Branch::filter_by_branch_id(&branch_id).delete().exec(&mut tx).await?;
        toasty::create!(DeletedBranch {
            branch_id,
            time: jiff::Timestamp::now(),
        }).exec(&mut tx).await?;
        touch_last_updated(&mut tx).await?;
    }
    tx.commit().await?;

    Ok(())
}

pub async fn rename_branch(db: &mut dyn toasty::Executor, branch_id: BranchId, name: String) -> Result<(), anyhow::Error> {
    let Some(branch) = Branch::filter_by_branch_id(&branch_id).first().exec(db).await? else {
        return Err(anyhow::anyhow!("Branch {:?} does not exist", branch_id));
    };

    if let Some(parent_branch) = Branch::get_parent(db, &branch).await? {
        if let Some(sibling) = Branch::get_child(db, &parent_branch, &name).await? {
            if sibling.branch_id != branch_id {
                return Err(HttpError::new(StatusCode::CONFLICT, "A branch with that name already exists under this parent").into());
            }
        }
    }

    let mut tx = db.transaction().await?;
    {
        Branch::update_by_branch_id(branch_id).name(name).exec(&mut tx).await?;
        EditedBranch::upsert_by_branch_id(branch_id).time(jiff::Timestamp::now()).exec(&mut tx).await?;
        touch_last_updated(&mut tx).await?;
    }
    tx.commit().await?;

    Ok(())
}
