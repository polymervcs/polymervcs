use std::collections::{HashMap, HashSet};

use native_db::transaction::RTransaction;

use crate::{db::{commit::Commit, committedfile::CommittedFile, file::{FileEntry, FileId}, manytomany::ancestry::Ancestry}, pvcserror::PVCSError};

pub fn find_diffs<'a>(
    db_r: &RTransaction<'a>,
    create: &mut Vec<(CommittedFile, String)>,
    delete: &mut Vec<(CommittedFile, String)>,
    change: &mut Vec<(CommittedFile, String)>,
    from_file_ancestry: &Ancestry,
    to_file_ancestry: &Ancestry
) -> Result<(), PVCSError> {
    if from_file_ancestry.file_id == to_file_ancestry.file_id { return Ok(()) };

    let from_commited_file = CommittedFile::get(db_r, &from_file_ancestry.file_id)?.unwrap();
    let to_committed_file  = CommittedFile::get(db_r, &to_file_ancestry.file_id)?.unwrap();

    match (&from_commited_file.entry, &to_committed_file.entry)  {
        (FileEntry::Directory, FileEntry::Directory) => {
            let from_ancestries = Ancestry::get_children(db_r, &from_file_ancestry.file_id)?;
            println!("from_ancestries: {:?}", from_ancestries);
            
            let to_ancestries   = Ancestry::get_children(db_r, &to_file_ancestry.file_id)?;
            println!("to_ancestries: {:?}", to_ancestries);

            let from_files_path_lookup = get_path_lookup(&from_ancestries);
            let to_files_path_lookup   = get_path_lookup(&to_ancestries);

            let from_file_paths = from_ancestries.iter().map(|f| &f.path).collect::<HashSet<&String>>();
            let to_file_paths   = to_ancestries.iter().map(|f| &f.path).collect::<HashSet<&String>>();

            // if not in "from" but in "to", file was created
            println!("to diff from: {:?}", to_file_paths.difference(&from_file_paths));
            for created_path in to_file_paths.difference(&from_file_paths) {
                create.push((to_committed_file.clone(), (**created_path).clone()));
            }
            
            // if in "from" but not in "to", file was deleted
            println!("from diff to: {:?}", from_file_paths.difference(&to_file_paths));
            for deleted_path in from_file_paths.difference(&to_file_paths) {
                delete.push((from_commited_file.clone(), (**deleted_path).clone()));
            }

            // if in both "from" and "to", check if file was changed
            println!("from to intersect: {:?}", from_file_paths.intersection(&to_file_paths));
            for intersect in from_file_paths.intersection(&to_file_paths) {
                let from_ancestry = from_files_path_lookup.get(*intersect).unwrap();
                let to_ancrestry  = to_files_path_lookup.get(*intersect).unwrap();
                find_diffs(db_r, create, delete, change , &from_ancestry, &to_ancrestry)?;
            }
        },
        _ => {
            change.push((from_commited_file, from_file_ancestry.path.clone()));
        }
    }

    Ok(())
}

fn get_path_lookup<'a>(files: &'a Vec<Ancestry>) -> HashMap<String, &'a Ancestry> {
    files.iter()
        .map(|f| (f.path.clone(), f))
        .collect::<HashMap<String, &Ancestry>>()
}
