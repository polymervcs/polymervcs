pub mod arrows;
pub mod branch;
pub mod branchname;
pub mod branchstart;
pub mod commit;
pub mod datecolumntitle;
pub mod workingcommit;

use std::{collections::{HashMap, HashSet}, iter, path::PathBuf, rc::Rc};

use common::{client::{BranchDisplayData, BranchParentDisplayData, CommitDisplayData, CommitDisplayDataStoreExt, FindCommitsAndDisplayData, FindCommitsAndDisplayDataStoreExt}, db::{branch::{Branch, BranchId}, commit::{Commit, CommitId}, onetomany::branchparents::Parent, user::UserId}, workspace::manytomany::pendingfile::PendingFile};
use commonui::components::icons::arrowpath::ArrowPath;
use dioxus::{fullstack::Loader, html::geometry::{euclid::Vector2D, PixelsRect}, prelude::*};
use itertools::Itertools;
use jiff::{Timestamp, tz::TimeZone};

use crate::{components::{commitdetails::CommitDetails, detailspanel::DetailsPanel, select::{Select, use_selection}}, views::workspace::{Message, SendWorkspaceMsg}};

pub(crate) type AnchorMountedDataMap = HashMap<ArrowAnchor, Rc<MountedData>>;
pub(crate) type AnchorRectMap = HashMap<ArrowAnchor, PixelsRect>;
pub(crate) type CommitParentMap = HashMap<ArrowAnchor, CommitId>;
pub(crate) type ForkParentMap = HashMap<ArrowAnchor, CommitId>;
pub(crate) type MergeParentMap = HashMap<ArrowAnchor, CommitId>;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum ArrowAnchor {
    Commit(CommitId),
    BranchStart(BranchId),
    WorkingCommit,
}

#[derive(Clone, Copy)]
enum BranchItem<'a> {
    Commit { cdd: &'a CommitDisplayData, time: Timestamp },
    WorkingCommit { time: Timestamp },
}

impl BranchItem<'_> {
    fn time(&self) -> Timestamp {
        match self {
            BranchItem::Commit { time, .. } | BranchItem::WorkingCommit { time } => *time,
        }
    }

    fn anchor(&self) -> ArrowAnchor {
        match self {
            BranchItem::Commit { cdd, .. } => ArrowAnchor::Commit(cdd.commit.commit_id),
            BranchItem::WorkingCommit { .. } => ArrowAnchor::WorkingCommit,
        }
    }
}

enum DisplayCell {
    BranchStart {
        bdd: BranchDisplayData,
        col: usize,
        row: usize,
        show_as_last: bool,
    },
    BranchEmpty {
        bdd: BranchDisplayData,
        col: usize,
        col_span: usize,
        row: usize,
        date: Timestamp,
        show_as_last: bool,
    },
    Commit {
        cdd: CommitDisplayData,
        col: usize,
        row: usize,
        date: Timestamp,
        show_as_first: bool,
        show_as_last: bool,
    },
    WorkingCommit {
        bdd: BranchDisplayData,
        col: usize,
        row: usize,
        date: Timestamp,
        show_as_first: bool,
        show_as_last: bool,
    },
}

#[expect(clippy::unwrap_used, clippy::expect_used, reason = "the lookups are built above from the same commits and dates")]
#[component]
pub fn BranchExplorer(
    send_workspace_msg: SendWorkspaceMsg,
    workspace_dir: ReadSignal<PathBuf>,
    parent_branch: ReadSignal<Branch>,
    parent_commit: ReadStore<Option<Commit>>,
    pending_files: ReadStore<Vec<PendingFile>>,
    merge_from_commit_id: Option<CommitId>,
    find_commits_and_display_data: ReadStore<FindCommitsAndDisplayData>,
    user_emails_by_id: Loader<HashMap<UserId, String>>,
) -> Element {
    let display_data = find_commits_and_display_data.cloned();

    let anchor_mounted_data = use_signal(|| AnchorMountedDataMap::new());
    let mut arrow_overlay_mounted = use_signal(|| None::<Rc<MountedData>>);
    let mut anchor_rects = use_resource(move || async move {
        let anchor_mounted_data = anchor_mounted_data.read().clone();
        let arrow_overlay = arrow_overlay_mounted.read().clone();

        let Some(arrow_overlay) = arrow_overlay else { return HashMap::new(); };
        let Ok(overlay_rect) = arrow_overlay.get_client_rect().await else { return HashMap::new(); };
        let to_overlay_space = Vector2D::new(-overlay_rect.origin.x, -overlay_rect.origin.y);

        let mut rects = HashMap::new();
        for (anchor, mounted) in &anchor_mounted_data {
            let Ok(client_rect) = mounted.get_client_rect().await else { continue; };
            rects.insert(*anchor, client_rect.translate(to_overlay_space));
        }
        rects
    });

    // Shift-click ranges go by commit ID, which follows the timeline across all branches
    let commit_ids = use_memo(move || find_commits_and_display_data.commits().read().iter().map(|cdd| cdd.commit.commit_id).sorted().collect::<Vec<_>>());
    let selection = use_selection();
    let mut details_open = use_signal(|| false);

    let now = Timestamp::now();
    let has_pending_changes = merge_from_commit_id.is_some() || !pending_files.read().is_empty();
    let working_parent_commit_id = parent_commit.read().as_ref().map(|commit| commit.commit_id);
    let working_commit = (working_parent_commit_id.is_none() || has_pending_changes).then(|| (parent_branch.read().branch_id, now));

    let branchid_to_items_lookup = get_branch_id_to_sorted_items(&display_data.commits, working_commit);
    let all_unique_sorted_dates = get_all_unique_sorted_dates(&branchid_to_items_lookup, &display_data.branches, get_date(&now));
    let date_widths = get_date_widths(&all_unique_sorted_dates, &branchid_to_items_lookup);
    let date_col_starts = get_date_col_starts(&all_unique_sorted_dates, &date_widths);
    let branch_rows = get_branch_rows(&display_data.branches);
    let bg_class_lookup = get_bg_class_lookup(&all_unique_sorted_dates);
    let branch_full_names = &display_data.branch_full_names;
    let commit_parents = get_commit_parents(&branchid_to_items_lookup, working_parent_commit_id);
    let fork_parents = get_fork_parents(&branchid_to_items_lookup, &display_data.branch_parents);
    let merge_parents = get_merge_parents(&display_data.commits);
    let deletable_commit_ids = display_data.deletable_commit_ids();

    let commit_stores = find_commits_and_display_data.commits().iter()
        .map(|cdd| {
            let commit = cdd.commit();
            let commit_id = commit.read().commit_id;
            (commit_id, (commit, cdd.branch()))
        })
        .collect::<HashMap<_, _>>();

    let selected_commit_ids = selection.read().selected_in_order(&commit_ids.read());

    let width: usize = date_widths.values().sum();
    let height = display_data.branches.len();

    let cells = get_display_cells(
        &display_data.branches,
        &branchid_to_items_lookup,
        &all_unique_sorted_dates,
        &date_col_starts,
        &date_widths,
        &branch_rows,
    );

    // Use regular css grid functionality instead of tailwind classes
    // as most of the data is dynamic and won't be generated by tailwind
    rsx! {
        div { class: "flex flex-col h-full",
            div { class: "flex py-1 border-y-2 border-base-200",
                button {
                    class: "btn btn-square",
                    title: "Refresh",
                    aria_label: "Refresh",
                    onclick: move |_| { send_workspace_msg.call(Message::Refresh) },
                    ArrowPath { class: "h-[1.25em]" }
                },
                button {
                    class: format!("btn ml-auto {}", if details_open() { "btn-active" } else { "" }),
                    aria_pressed: "{details_open}",
                    onclick: move |_| details_open.toggle(),
                    "Details"
                },
            },
            div { class: "flex-1 min-h-0",
                display: "flex",
                div { class: "relative px-2 overflow-auto",
                    display: "grid",
                    grid_template_columns: format!("repeat({width}, minmax(6rem, auto))"),
                    // The trailing 1fr row takes the leftover height, so the date columns reach the bottom without stretching the branch rows
                    grid_template_rows: format!("2rem repeat({height}, auto) 1fr"),
                    for date in &all_unique_sorted_dates {
                        datecolumntitle::datecolumntitle {
                            date: date.to_zoned_datetime(TimeZone::UTC).date().to_string(),
                            grid_column_start: *date_col_starts.get(date).unwrap(),
                            col_span: *date_widths.get(date).unwrap_or(&1usize),
                            bg_class: bg_class_lookup.get(date).unwrap(),
                        },
                    }
                    Select::<CommitId> { keys: commit_ids, selection,
                        // Keyed, so cells keep their own elements (and the arrow anchors registered on mount)
                        // when the working commit comes and goes and shifts every cell after it
                        {cells.into_iter().map(|cell| {
                            match cell {
                                DisplayCell::BranchStart { bdd, col, row, show_as_last } => {
                                    let bg_class = bg_class_lookup.get(&get_date(&bdd.branch.creation_time)).unwrap();
                                    let branch_name = get_branch_label(&branch_full_names, &bdd.branch.branch_id, &bdd.branch.name);
                                    let key = format!("branch-start-{}", bdd.branch.branch_id);
                                    rsx! {
                                        branchstart::branch_start {
                                            key: "{key}",
                                            bg_class,
                                            branch_name,
                                            branch_display_data: bdd,
                                            anchor_mounted_data,
                                            grid_column_start: col,
                                            grid_row_start: row,
                                            show_as_last,
                                        }
                                    }
                                },
                                DisplayCell::BranchEmpty { bdd, col, col_span, row, date, show_as_last } => {
                                    let bg_class = bg_class_lookup.get(&date).unwrap();
                                    let key = format!("branch-empty-{}-{}", bdd.branch.branch_id, date.as_second());
                                    rsx! {
                                        branch::branch {
                                            key: "{key}",
                                            bg_class,
                                            branch_display_data: bdd,
                                            grid_column_start: col,
                                            col_span,
                                            grid_row_start: row,
                                            show_as_last,
                                        }
                                    }
                                },
                                DisplayCell::Commit { cdd, col, row, date, show_as_first, show_as_last } => {
                                    let bg_class = bg_class_lookup.get(&date).unwrap();
                                    let is_working_parent = match parent_commit.transpose() {
                                        Some(parent_commit) => parent_commit.read().commit_id == cdd.commit.commit_id,
                                        None => false,
                                    };
                                    let branch_name = get_branch_label(&branch_full_names, &cdd.branch.branch_id, &cdd.branch.name);
                                    let (commit, branch) = *commit_stores.get(&cdd.commit.commit_id).expect("commit store not found");
                                    let key = format!("commit-{}", cdd.commit.commit_id.0);
                                    rsx! {
                                        commit::commit {
                                            key: "{key}",
                                            send_workspace_msg,
                                            bg_class,
                                            branch_name,
                                            commit,
                                            branch,
                                            show_as_first,
                                            show_as_last,
                                            anchor_mounted_data,
                                            grid_column_start: col,
                                            grid_row_start: row,
                                            is_working_parent,
                                            has_pending_changes,
                                            can_delete: deletable_commit_ids.contains(&cdd.commit.commit_id),
                                            keys: commit_ids,
                                            selection,
                                        }
                                    }
                                },
                                DisplayCell::WorkingCommit { bdd, col, row, date, show_as_first, show_as_last } => {
                                    let bg_class = bg_class_lookup.get(&date).unwrap();
                                    let branch_name = get_branch_label(&branch_full_names, &bdd.branch.branch_id, &bdd.branch.name);
                                    let key = format!("working-commit-{}", bdd.branch.branch_id);
                                    rsx! {
                                        workingcommit::working_commit {
                                            key: "{key}",
                                            bg_class,
                                            branch_name,
                                            show_as_first,
                                            show_as_last,
                                            anchor_mounted_data,
                                            grid_column_start: col,
                                            grid_row_start: row,
                                            has_pending_changes,
                                        }
                                    }
                                },
                            }
                        })},
                    },
                    div {
                        class: "absolute inset-0 size-full",
                        pointer_events: "none",
                        onmounted: move |e: Event<MountedData>| {
                            arrow_overlay_mounted.set(Some(e.data()));
                            anchor_rects.restart();
                        },
                        onresize: move |_| { anchor_rects.restart(); },
                        arrows::arrows {
                            anchor_rects,
                            commit_parents,
                            fork_parents,
                            merge_parents,
                            merge_from_commit_id,
                        }
                    },
                },
                DetailsPanel { is_open: details_open(),
                    match selected_commit_ids.as_slice() {
                        [] => rsx! { p { class: "text-sm opacity-70", "Select a commit to see its details" } },
                        [commit_id] => {
                            let (commit, branch) = *commit_stores.get(commit_id).expect("commit store not found");
                            let branch = branch.read();
                            let branch_name = get_branch_label(&branch_full_names, &branch.branch_id, &branch.name);
                            rsx! { CommitDetails { send_workspace_msg, workspace_dir, commit, branch_name, user_emails_by_id } }
                        },
                        _ => rsx! { p { class: "text-sm opacity-70", "{selected_commit_ids.len()} commits selected" } },
                    }
                },
            }
        }
    }
}

fn get_all_unique_sorted_dates(branchid_to_items_lookup: &HashMap<BranchId, Vec<BranchItem>>, branches: &HashMap<BranchId, Branch>, today: Timestamp) -> Vec<Timestamp> {
    let item_dates = branchid_to_items_lookup.values()
        .flatten()
        .map(|item| get_date(&item.time()));

    let branch_creation_dates = branches.iter()
        .map(|(_, b)| get_date(&b.creation_time));

    item_dates.chain(branch_creation_dates)
        .chain(iter::once(today))
        .sorted()
        .dedup()
        .collect::<Vec<_>>()
}

#[expect(clippy::indexing_slicing, reason = "commit_times has every commit")]
fn get_branch_id_to_sorted_items(
    commits: &Vec<CommitDisplayData>,
    working_commit: Option<(BranchId, Timestamp)>,
) -> HashMap<BranchId, Vec<BranchItem<'_>>> {
    let commit_times = get_commit_times(commits);
    let mut branch_to_items_lookup = commits.iter()
        .map(|cdd| (cdd.branch.branch_id, cdd))
        .into_group_map()
        .into_iter()
        .map(|(branch_id, commits)| {
            let items = get_commits_in_parent_order(commits).into_iter()
                .map(|cdd| BranchItem::Commit { cdd, time: commit_times[&cdd.commit.commit_id] })
                .collect();
            (branch_id, items)
        })
        .collect::<HashMap<_, Vec<_>>>();
    if let Some((branch_id, time)) = working_commit {
        let items = branch_to_items_lookup.entry(branch_id).or_default();
        // Commit times come from the server, so a local clock running behind mustn't sort the working commit before them
        let time = items.last().map_or(time, |last_item| last_item.time().max(time));
        items.push(BranchItem::WorkingCommit { time });
    }
    branch_to_items_lookup
}

// When each commit goes on the timeline. A clock running behind can date a commit before what it builds on, so
// it goes no earlier than its parent or its branch. Going by ID reaches each commit's parent before the commit.
fn get_commit_times(commits: &Vec<CommitDisplayData>) -> HashMap<CommitId, Timestamp> {
    let mut times = HashMap::new();
    for cdd in commits.iter().sorted_by_key(|cdd| cdd.commit.commit_id) {
        let parent_time = cdd.commit.parent_commit_id.and_then(|parent_commit_id| times.get(&parent_commit_id).copied());
        let time = cdd.commit.creation_time.max(cdd.branch.creation_time);
        times.insert(cdd.commit.commit_id, parent_time.map_or(time, |parent_time| time.max(parent_time)));
    }
    times
}

// Commits on a branch can't share a parent, so they form one chain. The first's parent, if any, is on another branch.
fn get_commits_in_parent_order(commits: Vec<&CommitDisplayData>) -> Vec<&CommitDisplayData> {
    let commit_ids = commits.iter().map(|cdd| cdd.commit.commit_id).collect::<HashSet<_>>();
    let children = commits.iter()
        .filter_map(|cdd| Some((cdd.commit.parent_commit_id?, *cdd)))
        .collect::<HashMap<_, _>>();
    let first = commits.iter().copied()
        .find(|cdd| !cdd.commit.parent_commit_id.is_some_and(|parent_commit_id| commit_ids.contains(&parent_commit_id)));

    iter::successors(first, |cdd| children.get(&cdd.commit.commit_id).copied()).collect()
}

fn get_date_widths(
    all_unique_sorted_dates: &Vec<Timestamp>,
    branchid_to_items_lookup: &HashMap<BranchId, Vec<BranchItem>>,
) -> HashMap<Timestamp, usize> {
    let mut widths = all_unique_sorted_dates.iter()
        .map(|date| (*date, 1usize))
        .collect::<HashMap<_, _>>();

    for items in branchid_to_items_lookup.values() {
        for (date, count) in items.iter().counts_by(|item| get_date(&item.time())) {
            let width = widths.entry(date).or_insert(1);
            *width = (*width).max(count);
        }
    }

    widths
}

fn get_date_col_starts(
    all_unique_sorted_dates: &Vec<Timestamp>,
    date_widths: &HashMap<Timestamp, usize>,
) -> HashMap<Timestamp, usize> {
    let mut col = 1usize;
    let mut starts = HashMap::new();
    for date in all_unique_sorted_dates {
        starts.insert(date.clone(), col);
        col += *date_widths.get(date).unwrap_or(&1);
    }
    starts
}

fn get_branch_rows(branches: &HashMap<BranchId, Branch>) -> HashMap<BranchId, usize> {
    get_branches_sorted_by_creation(branches).into_iter()
        .enumerate()
        .map(|(i, branch)| (branch.branch_id.clone(), i + 2))
        .collect()
}

fn get_branches_sorted_by_creation(branches: &HashMap<BranchId, Branch>) -> Vec<&Branch> {
    let mut sorted_branches: Vec<&Branch> = branches.values().collect();
    sorted_branches.sort_by(|a, b| a.creation_time.cmp(&b.creation_time));
    sorted_branches
}

#[expect(clippy::expect_used, reason = "the rows and columns are worked out from the same branches and dates")]
fn get_display_cells(
    branches: &HashMap<BranchId, Branch>,
    branchid_to_items_lookup: &HashMap<BranchId, Vec<BranchItem>>,
    all_unique_sorted_dates: &Vec<Timestamp>,
    date_col_starts: &HashMap<Timestamp, usize>,
    date_widths: &HashMap<Timestamp, usize>,
    branch_rows: &HashMap<BranchId, usize>,
) -> Vec<DisplayCell> {
    let mut cells = vec![];

    for branch in get_branches_sorted_by_creation(branches) {
        let row = *branch_rows.get(&branch.branch_id).expect("branch row not found");
        let branch_creation_date = get_date(&branch.creation_time);
        let bdd = BranchDisplayData { branch: branch.clone() };

        let items = branchid_to_items_lookup.get(&branch.branch_id).map(|items| items.as_slice()).unwrap_or_default();

        let Some(last_item) = items.last() else {
            cells.push(DisplayCell::BranchStart {
                bdd,
                col: *date_col_starts.get(&branch_creation_date).expect("date column not found"),
                row,
                show_as_last: true,
            });
            continue;
        };
        let last_item_date = get_date(&last_item.time());

        let items_by_date = items.iter().into_group_map_by(|item| get_date(&item.time()));

        for date in all_unique_sorted_dates {
            if *date < branch_creation_date || *date > last_item_date { continue; }

            let date_col_start = *date_col_starts.get(date).expect("date column not found");
            let date_width = *date_widths.get(date).unwrap_or(&1);
            let is_creation_date = *date == branch_creation_date;
            let is_last_date = *date == last_item_date;
            let days_items = items_by_date.get(date).map(|items| items.as_slice()).unwrap_or_default();

            // The branch start only gets its own cell when nothing else on the branch shares its date
            let used_cols = if is_creation_date && days_items.is_empty() {
                cells.push(DisplayCell::BranchStart {
                    bdd: bdd.clone(),
                    col: date_col_start,
                    row,
                    show_as_last: false,
                });
                1
            } else {
                days_items.len()
            };

            for (ordinal, item) in days_items.iter().enumerate() {
                let col = date_col_start + ordinal;
                let show_as_first = is_creation_date && ordinal == 0;
                let show_as_last = is_last_date && ordinal == date_width - 1;

                cells.push(match item {
                    BranchItem::Commit { cdd, .. } => DisplayCell::Commit {
                        cdd: (*cdd).clone(),
                        col,
                        row,
                        date: *date,
                        show_as_first,
                        show_as_last,
                    },
                    BranchItem::WorkingCommit { .. } => DisplayCell::WorkingCommit {
                        bdd: bdd.clone(),
                        col,
                        row,
                        date: *date,
                        show_as_first,
                        show_as_last,
                    },
                });
            }

            if used_cols < date_width {
                cells.push(DisplayCell::BranchEmpty {
                    bdd: bdd.clone(),
                    col: date_col_start + used_cols,
                    col_span: date_width - used_cols,
                    row,
                    date: *date,
                    show_as_last: is_last_date,
                });
            }
        }
    }

    cells
}

fn get_commit_parents(
    branchid_to_items_lookup: &HashMap<BranchId, Vec<BranchItem>>,
    working_parent_commit_id: Option<CommitId>,
) -> CommitParentMap {
    let mut parents = HashMap::new();

    for items in branchid_to_items_lookup.values() {
        let commits = items.iter().filter_map(|item| match item {
            BranchItem::Commit { cdd, .. } => Some(cdd),
            BranchItem::WorkingCommit { .. } => None,
        });
        for (parent, child) in commits.tuple_windows() {
            parents.insert(ArrowAnchor::Commit(child.commit.commit_id), parent.commit.commit_id);
        }

        // The working commit builds on the working parent, which needn't be the latest commit on the branch
        let has_working_commit = items.iter().any(|item| matches!(item, BranchItem::WorkingCommit { .. }));
        if let (true, Some(working_parent_commit_id)) = (has_working_commit, working_parent_commit_id) {
            parents.insert(ArrowAnchor::WorkingCommit, working_parent_commit_id);
        }
    }

    parents
}

fn get_merge_parents(commits: &[CommitDisplayData]) -> MergeParentMap {
    commits.iter()
        .filter_map(|cdd| {
            let merge_from_commit_id = cdd.commit.merge_from_commit_id?;
            Some((ArrowAnchor::Commit(cdd.commit.commit_id), merge_from_commit_id))
        })
        .collect()
}

fn get_fork_parents(
    branchid_to_items_lookup: &HashMap<BranchId, Vec<BranchItem>>,
    branch_parents: &HashMap<BranchId, BranchParentDisplayData>,
) -> ForkParentMap {
    let mut parents = HashMap::new();

    for (branch_id, branch_parent) in branch_parents {
        let Parent::Commit(parent_commit_id) = branch_parent.parent else { continue; };
        let first_item = branchid_to_items_lookup.get(branch_id).and_then(|items| items.first());
        let child = match first_item {
            Some(first_item) => first_item.anchor(),
            None => ArrowAnchor::BranchStart(*branch_id),
        };
        parents.insert(child, parent_commit_id);
    }

    parents
}

fn get_branch_label(
    branch_full_names: &HashMap<BranchId, String>,
    branch_id: &BranchId,
    fallback_name: &str,
) -> String {
    let full_name = branch_full_names.get(branch_id)
        .map(|name| name.as_str())
        .unwrap_or(fallback_name);

    format!("/{full_name}")
}

fn get_bg_class_lookup(all_unique_sorted_dates: &Vec<Timestamp>) -> HashMap<Timestamp, String>{
    all_unique_sorted_dates.iter()
        .enumerate()
        .map(|(i, d)| {
            let bg_class = if i % 2 == 0 { "bg-base-100".to_string() } else { "bg-base-200".to_string() };
            (d.clone(), bg_class)
        })
        .collect::<HashMap<_, _>>()
}

#[expect(clippy::expect_used, reason = "only the first day jiff can hold has no start in range, and no commit is made then")]
fn get_date(ts: &Timestamp) -> Timestamp {
    ts.to_zoned_datetime(TimeZone::UTC).start_of_day().expect("Could not create date").timestamp()
}
