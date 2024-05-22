use chrono::Utc;
use common::{db::{create_working_ancestry, get_committed_from_file_name, get_working_from_file_name}, vcerror::VCError};
use native_db::Database;

pub fn clean_up(db: &Database, file_name: String, delete: bool) -> Result<(), VCError> {
    if !delete { return Ok(()) }

    let now = Utc::now();

    let rw = db.rw_transaction()?;
    if let Some((working, working_ancestry)) = get_working_from_file_name(&db.r_transaction()?, &file_name[..])? {
        create_working_ancestry(&rw, &working_ancestry.full_path[..], working.stat.attributes, &working.stat.security_descriptor, now)?;
        rw.remove(working)?;
        rw.remove(working_ancestry)?;
    } else if let Some((committed, ancestry)) = get_committed_from_file_name(&db.r_transaction()?, &file_name[..])? {
        create_working_ancestry(&rw, &ancestry.full_path[..], committed.stat.attributes, &committed.stat.security_descriptor, now)?;
    }
    rw.commit()?;

    Ok(())
}
