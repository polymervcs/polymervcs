use dioxus::prelude::*;

use common::{auth::user::User, db::{branch::{Branch, BranchId, DeletedBranch}, manytomany::lockruledestinations::LockRuleDestinations, user::UserId, onetomany::{branchcommits::BranchCommits, branchparents::{BranchParents, Parent}}}};
use crate::db::op::revision::bump_revision;

pub async fn create_branch(db: &mut toasty::Db, user: User, name: String, working_parent: Parent) -> Result<BranchId, anyhow::Error> {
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

        if BranchCommits::filter_by_branch_id(&branch_id).first().exec(&mut tx).await?.is_some() {
            return Err(HttpError::new(StatusCode::CONFLICT, "This branch has commits and cannot be deleted").into());
        }

        // It has no commits (checked above), so any child must branch off the branch itself.
        let has_children = BranchParents::filter(BranchParents::fields().parent().branch().matches(|parent| parent.inner().eq(&branch_id)))
            .first()
            .exec(&mut tx).await?
            .is_some();
        if has_children {
            return Err(HttpError::new(StatusCode::CONFLICT, "This branch has child branches and cannot be deleted").into());
        }

        BranchParents::filter_by_branch_id(&branch_id).delete().exec(&mut tx).await?;
        LockRuleDestinations::filter_by_branch_id(&branch_id).delete().exec(&mut tx).await?;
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
mod tests {
    use common::{db::{blobsize::BlobSize, commit::{Commit, CommitId}, file::FileId, repository::{Repository, RepositoryId}, user::UserId}, db_models};
    use toasty_driver_turso::Turso;

    use super::*;

    async fn create_branch(db: &mut toasty::Db, name: &str, parent: Option<Parent>) -> BranchId {
        let creation_time = jiff::Timestamp::now();
        let branch_id = BranchId::new(&creation_time);
        toasty::create!(Branch { branch_id, name, creation_time, user_id: UserId::default(), revision: 1 }).exec(db).await.unwrap();
        if let Some(parent) = parent {
            toasty::create!(BranchParents { branch_id, creation_time, parent, revision: 1 }).exec(db).await.unwrap();
        }
        branch_id
    }

    fn status(result: Result<(), anyhow::Error>) -> Option<StatusCode> {
        result.err().map(|err| err.downcast_ref::<HttpError>().expect("expected an HttpError").status)
    }

    #[tokio::test]
    async fn delete_branch_refuses_branches_with_children() {
        let mut db = toasty::Db::builder().models(db_models()).build(Turso::in_memory()).await.unwrap();
        db.push_schema().await.unwrap();
        let now = jiff::Timestamp::now();
        toasty::create!(Repository {
            repository_id: RepositoryId::default(),
            name: "Repository",
            commit_count: 0,
            blob_size: BlobSize { min: 1, average: 2, max: 3 },
            revision: 1,
            pruned_revision: 0,
        }).exec(&mut db).await.unwrap();

        let main = create_branch(&mut db, "main", None).await;
        let parent = create_branch(&mut db, "parent", Some(Parent::Branch(main))).await;
        let child = create_branch(&mut db, "child", Some(Parent::Branch(parent))).await;
        // Branched off a commit, so it must not count as a child of any branch without commits.
        toasty::create!(Commit { commit_id: CommitId(1), creation_time: now, message: "", root_file_id: FileId::default(), user_id: UserId::default(), revision: 1 }).exec(&mut db).await.unwrap();
        toasty::create!(BranchCommits { branch_id: main, commit_id: CommitId(1), creation_time: now, revision: 1 }).exec(&mut db).await.unwrap();
        create_branch(&mut db, "from-commit", Some(Parent::Commit(CommitId(1)))).await;

        assert_eq!(status(delete_branch(&mut db, parent).await), Some(StatusCode::CONFLICT));
        assert_eq!(status(delete_branch(&mut db, child).await), None);
        assert_eq!(status(delete_branch(&mut db, parent).await), None);
        assert!(Branch::filter_by_branch_id(&parent).first().exec(&mut db).await.unwrap().is_none());
    }
}
