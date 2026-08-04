use std::{path::PathBuf, rc::Rc};

use common::{db::{committedfile::CommittedFile, file::FileEntry, manytomany::ancestry::Ancestry, path::FilePath}, localconfig::localconfig::LocalConfig, open_db, pvcserror::PVCSError};
use dioxus::{logger::tracing, prelude::*};
use dioxus_primitives::collapsible::{Collapsible, CollapsibleContent, CollapsibleTrigger};
use itertools::Itertools;

type DebugData = Result<(Vec<Ancestry>, Vec<FilePath>, Vec<CommittedFile>), PVCSError>;

#[component]
pub fn debug(
    local_config: Rc<LocalConfig>,
    workspace_dir: PathBuf,
) -> Element {
    let debug_resource_workspace_dir = workspace_dir.clone();
    let debug_resource: Resource<DebugData> = use_resource(move || {
        let workspace_dir = debug_resource_workspace_dir.clone();
        async move {
            let mut db = open_db(&workspace_dir).await?;
            let ancestries: Vec<Ancestry> = Ancestry::all().exec(&mut db).await?;
            let paths: Vec<FilePath> = FilePath::all().exec(&mut db).await?;
            let committed_files: Vec<CommittedFile> = CommittedFile::all().exec(&mut db).await?;
            Ok((ancestries, paths, committed_files))
        }
    });

    let (ancestries, paths, committed_files) = match debug_resource.suspend()?.read().as_ref() {
        Ok(data) => data.clone(),
        Err(err) => {
            tracing::debug!("Error loading debug data: {:?}", err);
            return rsx! {};
        },
    };

    rsx! {
        div { class: "w-full font-black bg-base-300", "Ancestries" },
        table { class: "table-auto w-full",
            thead {
                tr {
                    th { "Child FileId" },
                    th { "Parent FileId" },
                }
            }
            tbody {
                for ancestry in ancestries {
                    tr {
                        td { { format!("{:?}", ancestry.child_file_id)} }
                        td { { format!("{:?}", ancestry.parent_file_id)} }
                    }
                }
            }
        },

        div { class: "w-full font-black bg-base-300", "Paths" },
        table { class: "table-auto w-full",
            thead {
                tr {
                    th { "FileId" },
                    th { "Path" },
                }
            }
            tbody {
                for path in paths {
                    tr {
                        td { { format!("{:?}", path.file_id)} }
                        td { { format!("{:?}", path.file_path)} }
                    }
                }
            }
        }

        div { class: "w-full font-black bg-base-300", "Committed Files" },
        table { class: "table-auto w-full",
            thead {
                tr {
                    th { "FileId" },
                    th { "File Entry Type" },
                }
            }
            tbody {
                for committed_file in committed_files {
                    tr {
                        td { { format!("{:?}", committed_file.file_id)} }
                        td { {  match committed_file.entry.0 {
                            FileEntry::File(_) => "File",
                            FileEntry::Directory => "Directory",
                        }} }
                    }
                }
            }
        }
    }
}
