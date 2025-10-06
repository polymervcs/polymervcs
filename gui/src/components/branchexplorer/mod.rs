pub mod arrows;
pub mod branch;
pub mod commit;
pub mod datecolumntitle;

use std::{collections::{HashMap, HashSet}, ops::Index, path::PathBuf, rc::Rc};

use chrono::{DateTime, FixedOffset, NaiveTime, TimeDelta, TimeZone, Utc};
use common::{client::findcommits::{find_commits_and_display_data, CommitDisplayData}, db::{branch::BranchId, commit::{Commit, CommitId}, file::FileId, onetomany::branchparents::Parent}, localconfig::localconfig::LocalConfig, pvcserror::PVCSError, workspace::workspace::Workspace};
use dioxus::{html::{g::pointer_events, geometry::{euclid::Vector2D, PixelsRect}}, logger::tracing, prelude::*};
use itertools::{sorted_unstable, Itertools, MinMaxResult};

type CommitMountedDataMap = HashMap<usize, Rc<MountedData>>;
type CommitRectMap = HashMap<usize, PixelsRect>;
type CommitParentMap = HashMap<usize, usize>;

enum BranchExplorerSelection {
    None,
    Commit(CommitId),
    Branch(BranchId),
}

#[derive(Debug, Clone)]
struct BranchBox {
    name: String,
    sorted_dates: Vec<String>,
}

impl BranchBox {
    fn new(name: String, set: HashSet<String>) -> BranchBox {
        BranchBox {
            name,
            sorted_dates: set.into_iter().sorted().collect(),
        }
    }

    fn first(&self) -> &String {
        self.sorted_dates.first().unwrap()
    }

    fn last(&self) -> &String {
        self.sorted_dates.last().unwrap()
    }

    fn width(&self) -> usize {
        self.sorted_dates.len()
    }
}

#[component]
pub fn branch_explorer(
    local_config: LocalConfig,
    workspace_resource: Resource<Result<Workspace, PVCSError>>,
    workspace: Workspace,
    workspace_dir: PathBuf,
) -> Element { 
    
    let commits_resource_workspace_dir = workspace_dir.clone();
    let commits_display_data_resource = use_resource(move || {
        let workspace_dir = commits_resource_workspace_dir.clone();
        async move {
            let commits_display_data = match find_commits_and_display_data(&workspace_dir).await {
                Ok(c) => c,
                Err(err) => {
                    tracing::debug!("Error getting commits display data: {:?}", err);
                    (vec![], HashMap::new())
                }
            };
            
            commits_display_data
        }
    });
    let commits_display_data = commits_display_data_resource.suspend()?.cloned();
    
    let commit_mounted_data = use_signal(|| CommitMountedDataMap::new());
    let mut commit_rects = use_resource(move || async move {
        let commit_mounted_data = &*commit_mounted_data.read();

        let mut rects = HashMap::new();
        for (commit, mounted) in commit_mounted_data {
            let client_rect = mounted.get_client_rect().await.unwrap();
            let client_rect = client_rect.translate(Vector2D::new(0.0, -1.5 * client_rect.height()));
            rects.insert(commit.clone(), client_rect);
        }
        rects
    });

    let mut commit_parents = use_resource(move || async move {
        let commit_mounted_data = &*commit_mounted_data.read();

        let mut parents = HashMap::new();
        for (commit, _) in commit_mounted_data {
            parents.insert(commit + 1, commit.clone());
        }
        parents
    });

    
    let selection = use_signal(|| BranchExplorerSelection::None);
    
    let onclick_refresh = move |e: Event<MouseData>| {
        e.prevent_default();
        workspace_resource.restart();
    };
        
    get_display_data_rsx(
        &workspace,
        &commits_display_data.0,
        &commits_display_data.1,
        commit_mounted_data,
        commit_rects,
        commit_parents,
    )
}

fn get_display_data_rsx(
    workspace: &Workspace,
    commits_display_data: &Vec<CommitDisplayData>,
    branch_parent_lookup: &HashMap<String, String>,
    commit_mounted_data: Signal<CommitMountedDataMap>,
    mut commit_rects: Resource<CommitRectMap>,
    mut commit_parents: Resource<CommitParentMap>,
) -> Element {
    let unique_sorted_dates = commits_display_data.iter()
        .map(|c| c.commit.creation_time.get_date())
        .sorted()
        .dedup()
        .collect::<Vec<_>>();

    let bg_class_lookup = &unique_sorted_dates.iter()
        .enumerate()
        .map(|(i, d)| {
            let bg_class = if i % 2 == 0 { "bg-base-100" } else { "bg-base-200" };
            (d, bg_class)
        })
        .collect::<HashMap<_, _>>();

    let date_commit_count_map = commits_display_data.iter()
        .map(|cdd| {
            (cdd.branch_name.clone(), cdd.commit.creation_time.get_date())
         })
        .counts_by(|(b, d)| d);

    let dist_btwn_dates = unique_sorted_dates.iter()
        .tuple_windows()
        .map(|(a, b)| (*b - *a).num_days() as usize)
        .collect::<Vec<_>>();
        
    let branch_to_cdd_map = commits_display_data.iter()
        .into_group_map_by(| a| a.branch_name.clone());
        
    let sorted_branch_boxes = branch_to_cdd_map.iter()
        .map(|(b, cdd)| {
            let set = cdd.iter()
                .map(|c| c.commit.creation_time.0.format("%Y-%m-%d").to_string())
                .collect::<HashSet<_>>();
            BranchBox::new(b.clone(), set)
        })
        .sorted_by(|a, b| Ord::cmp(&a.sorted_dates.first(), &b.sorted_dates.first()))
        .collect::<Vec<_>>();

    //let mut last_per_row = HashMap::new();
    let mut branch_rows = HashMap::new();

    for branch_box in &sorted_branch_boxes {
        // Always display child branches "above" their parent
        let row = if let Some(parent) = branch_parent_lookup.get(&branch_box.name) {
            branch_rows.get(parent).unwrap_or(&0usize) + 1
        } else {
            // Main branch
            0usize
        };

        branch_rows.insert(branch_box.name.clone(), row);
        //last_per_row.insert(row, date_to_dateindex_map.get(branch_box.last()).unwrap());
    }

    let width = commits_display_data.len();
    let height = branch_rows.len();

    // Use regular css grid functionality instead of tailwind classes
    // as most of the data is dynamic and won't be generated by tailwind

    rsx! {
        div { display: "flex",
            div { class: "relative px-2 overflow-auto",
                display: "grid",
                grid_template_columns: format!("repeat({width}, auto)"),
                grid_template_rows: format!("auto repeat({height}, auto)"),               
                for date in &unique_sorted_dates {
                    datecolumntitle::datecolumntitle {  
                        date: date.clone(),
                        col_span: *date_commit_count_map.get(date).unwrap(),
                    },
                },
                for (index, cdd) in commits_display_data.into_iter().enumerate() {
                    commit::commit {
                        commit_display_data: cdd.clone(),
                        index,
                        last: commits_display_data.len() - 1,
                        commit_mounted_data,
                        bg_class: bg_class_lookup.get(&cdd.commit.creation_time.get_date()).unwrap().to_string(),
                        is_working_parent: is_working_parent(&workspace, &cdd.commit.commit_id),
                    },
                },
                div { 
                    class: "absolute inset-0 size-full",
                    pointer_events: "none",
                    onresize: move |_| { commit_rects.restart(); commit_parents.restart(); },
                    arrows::arrows {
                        commit_rects,
                        commit_parents,
                    }
                },
            },
        }
    }.clone().clone()
}

fn is_working_parent(workspace: &Workspace, commit_id: &CommitId) -> bool {
    let Some(Parent::Commit(parent_commit_id)) = workspace.working_parent else { return false };
    parent_commit_id == *commit_id
}