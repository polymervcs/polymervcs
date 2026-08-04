use std::collections::{HashMap, HashSet};

use crate::{db::{committedfile::CommittedFile, file::FileEntry, manytomany::ancestry::Ancestry}, pvcserror::PVCSError};

pub async fn find_diffs(
    db: &mut dyn toasty::Executor,
    create: &mut Vec<(CommittedFile, String)>,
    delete: &mut Vec<(CommittedFile, String)>,
    change: &mut Vec<(CommittedFile, String)>,
    from_file_ancestry: &Ancestry,
    to_file_ancestry: &Ancestry
) -> Result<(), PVCSError> {
    if from_file_ancestry.child_file_id == to_file_ancestry.child_file_id { return Ok(()) };

    let from_commited_file = from_file_ancestry.committed_file().exec(db).await?;
    let to_committed_file  = to_file_ancestry.committed_file().exec(db).await?;

    match (&from_commited_file.entry.0, &to_committed_file.entry.0)  {
        (FileEntry::Directory, FileEntry::Directory) => {
            let from_ancestries = Ancestry::filter_by_parent_file_id(&from_file_ancestry.child_file_id).exec(db).await?;
            println!("from_ancestries: {:?}", from_ancestries);

            let to_ancestries   = Ancestry::filter_by_parent_file_id(&to_file_ancestry.child_file_id).exec(db).await?;
            println!("to_ancestries: {:?}", to_ancestries);

            let from_files_path_lookup = get_path_lookup(db, &from_ancestries).await?;
            let to_files_path_lookup   = get_path_lookup(db, &to_ancestries).await?;

            let from_file_paths = from_files_path_lookup.iter().map(|(k, _)| k).collect::<HashSet<&String>>();
            let to_file_paths   = to_files_path_lookup.iter().map(|(k, _)| k).collect::<HashSet<&String>>();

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
                Box::pin(find_diffs(db, create, delete, change, &from_ancestry, &to_ancrestry)).await?;
            }
        },
        _ => {
            let from_file_ancestry_path = from_file_ancestry.file_path().exec(db).await?;
            change.push((from_commited_file, from_file_ancestry_path.file_path));
        }
    }

    Ok(())
}

async fn get_path_lookup<'a>(db: &mut dyn toasty::Executor, ancestries: &'a Vec<Ancestry>) -> Result<HashMap<String, &'a Ancestry>, PVCSError> {
    let mut lookup = HashMap::new();
    for ancestry in ancestries {
        let path = ancestry.file_path().exec(db).await?;
        lookup.insert(path.file_path, ancestry);
    }
    Ok(lookup)
}
