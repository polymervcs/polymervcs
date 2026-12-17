use std::{io::BufRead, path::PathBuf};

use crate::{get_workspace, open_workspace_db, workspace::activemerge::ActiveMerge};

#[expect(clippy::print_stdout, reason = "cmd's interactive merge-resolve prompt, which isn't finished")]
pub async fn merge_resolve(workspace_dir: &PathBuf) -> Result<(), anyhow::Error> {
    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let workspace = get_workspace(&mut workspace_db).await?;
    let conflicts = match workspace.active_merge.as_ref() {
        Some(ActiveMerge::ResolvingMerge { conflicts, .. }) => conflicts,
        Some(ActiveMerge::MergeReady { .. }) => return Err(anyhow::anyhow!("Merge has already been applied")),
        None => return Err(anyhow::anyhow!("No active merge")),
    };

    let Some(_conflict) = conflicts.last() else {
        println!("No conflicts in active merge");
        return Ok(());
    };

    println!("Merge Resolution");
    println!("1) Keep current");
    println!("2) Replace with merging");
    println!("3) Run merge tool");
    println!("4) Cancel");

    let mut input = String::new();
    std::io::stdin().lock().read_line(&mut input)?;

    // match input.as_str() {
    //     "1" => {
    //         write_file(&r, blobs_dir, &conflict.from, current_dir).await?;
    //         pop_conflict(&workspace_db, active_merge, &workspace)?;
    //     },
    //     "2" => {
    //         write_file(&r, blobs_dir, &conflict.to, current_dir).await?;
    //         pop_conflict(&workspace_db, active_merge, &workspace)?;
    //     },
    //     "3" => {
    //         let config = LocalConfig::read(&LocalConfig::path())?;
    //         let Some(merge_tool) = config.merge_tool else {
    //             return Err(anyhow::anyhow!("Merge tool not set in config"));
    //         };

    //         let temp_dir = std::env::temp_dir().join(Uuid::now_v7().to_string());

    //         let (from_path, to_path, ancestor_path) = tokio::join!(
    //             write_temp_file(&r, &blobs_dir, &temp_dir, &conflict.from),
    //             write_temp_file(&r, &blobs_dir, &temp_dir, &conflict.to),
    //             write_temp_file(&r, &blobs_dir, &temp_dir, &conflict.ancestor)
    //         );

    //         let from_path = from_path?.canonicalize().unwrap();
    //         let to_path = to_path?.canonicalize().unwrap();
    //         let ancestor_path = ancestor_path?.canonicalize().unwrap();

    //         let _output = cmd!(merge_tool.path, from_path.to_str().unwrap(), ancestor_path.to_str().unwrap(), to_path.to_str().unwrap())
    //             .dir(std::env::current_dir().unwrap())
    //             .run()?;

    //         remove_dir_all(temp_dir).await?;
    //     },
    //     "4" => (),
    //     _ => { return Err(anyhow::anyhow!("Invalid option"));}
    // }

    Ok(())
}

// async fn write_file<'a>(r: &RTransaction<'a>, blobs_dir: &PathBuf, file_id: &FileId, workspace_dir: &PathBuf) -> Result<(), anyhow::Error> {
//     let Some((committed_file, ancestry)) = file_id.get_committed_file_and_ancestry(r)? else {
//         return Err(anyhow::anyhow!(""));
//     };

//     let FileEntry::File(blobs) = committed_file.entry else {
//         return Err(anyhow::anyhow!("file is a directory"));
//     };

//     write(workspace_dir.join(ancestry.path), to_bytes(&blobs, blobs_dir)?).await?;
//     Ok(())
// }

// async fn write_temp_file<'a>(r: &RTransaction<'a>, blobs_dir: &PathBuf, temp_dir: &PathBuf, file_id: &FileId) -> Result<PathBuf, anyhow::Error>{
//     let Some((committed_file, ancestry)) = file_id.get_committed_file_and_ancestry(r)? else {
//         return Err(anyhow::anyhow!(""));
//     };

//     let FileEntry::File(blobs) = committed_file.entry else {
//         return Err(anyhow::anyhow!("file is a directory"));
//     };

//     let bytes = to_bytes(&blobs, blobs_dir)?;
//     let path = temp_dir.join(format!("{}/", file_id.0.to_string())).join(ancestry.path);

//     create_dir_all(path.parent().unwrap()).await?;
//     write(&path, bytes).await?;

//     Ok(path)
// }
