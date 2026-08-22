use common::{db::{branch::{Branch, BranchId, EditedBranch}}, pvcserror::PVCSError};
use crate::db::op::lastupdated::touch_last_updated;

pub async fn rename_branch(db: &mut dyn toasty::Executor, branch_id: BranchId, name: String) -> Result<(), PVCSError> {
    if Branch::filter_by_branch_id(&branch_id).first().exec(db).await?.is_none() {
        return Err(PVCSError::FindError(format!("Branch {:?} does not exist", branch_id)));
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
