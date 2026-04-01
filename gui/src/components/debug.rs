use std::{path::PathBuf, rc::Rc};

use common::{db::{committedfile::CommittedFile, file::FileEntry, manytomany::ancestry::Ancestry, path::Path}, localconfig::localconfig::LocalConfig, open_db};
use dioxus::{logger::tracing, prelude::*};
use dioxus_primitives::collapsible::{Collapsible, CollapsibleContent, CollapsibleTrigger};
use itertools::Itertools;

#[component]
pub fn debug(
    local_config: Rc<LocalConfig>,
    workspace_dir: PathBuf,
) -> Element {
    let db = open_db(&workspace_dir)?;
    let db_r = db.r_transaction()?;
    let ancestries: Vec<Ancestry> = db_r.scan().primary::<Ancestry>()?.all()?.try_collect()?;
    let paths: Vec<Path> = db_r.scan().primary::<Path>()?.all()?.try_collect()?;
    let committed_files: Vec<CommittedFile> = db_r.scan().primary::<CommittedFile>()?.all()?.try_collect()?;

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
                        td { { format!("{:?}", path.path)} }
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
                        td { {  match committed_file.entry {
                            FileEntry::File(_) => "File",
                            FileEntry::Directory => "Directory",
                        }} }
                    }
                }
            }           
        }
    }
}