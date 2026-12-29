use std::{collections::HashMap, path::{Path, PathBuf}};

use common::{PVCS_ROOT_DIR, auth::{loginsession::LoginSession, validation::serverurl::ServerUrl}, client::{BranchDisplayData, FindCommitsAndDisplayData, branch::{WorkspaceBranchDeleteBlocker, branch, delete_branch, rename_branch}, commit::{commit, delete_commit, edit_commit_message}, findbranches::{find_branch_delete_blockers, find_branches_and_display_data}, findcommits::find_commits_and_display_data, diff::{DiffBase, open_commit_diff_tool, open_diff_tool, open_merged_diff_tool}, findusers::find_users, lock::{FileLock, auto_lock, find_file_locks, lock_files, release_locks, undo_releasing_locks}, merge::{KeepSide, apply_merge, cancel_merge, merge_from_commit, resolve_conflict_with_merge_tool_output, resolve_conflicts, run_merge_tool, unresolve_conflict}, switch::switch}, db::{branch::{Branch, BranchId}, commit::{Commit, CommitId}, onetomany::branchparents::Parent, user::UserId}, get_working_parent_branch_and_commit, get_workspace, localconfig::localconfig::*, open_db, open_workspace_db, paths::{RepoPath, workspace_exists, workspace_relative_path, workspace_repo_path}, workspace::{activemerge::ActiveMerge, manytomany::pendingfile::{PendingFile, PendingFileType}, op::{addfile::add_file, changefile::change_file, deletefile::delete_file, pending::{refresh_pending, update_pending_files_to_be_committed}, refreshignored::{ignore_rules_folder, refresh_ignored}, renameworkspace::rename_workspace}, workspace::Workspace}};
use commonui::components::icons::arrowrightonrectangle::ArrowRightOnRectangle;
use dioxus::{CapturedError, core::Task, fullstack::{Loader, serde::{Deserialize, Serialize}}, prelude::*};

use notify::{event::{ModifyKind, RenameMode}, Config, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use tokio::sync::mpsc;

use crate::{
    components::{
        branches::Branches, branchexplorer::BranchExplorer, commits::Commits, createbranchfrombranch::CreateBranchFromBranch, createbranchfromcommit::CreateBranchFromCommit, deletebranch::DeleteBranch, deletecommit::DeleteCommit, editcommitmessage::EditCommitMessage, merge::Merge, modals::{
            modal::Modal,
            operationmodal::{
                OperationErrorModal,
                OperationModal
            },
        }, navbar::Navbar, navbarelement::NavbarElement, pendingchanges::{PendingChanges, PendingFilesResult, PendingFilesResultStoreExt}, renamebranch::RenameBranch, renameworkspace::RenameWorkspace
    }, localconfig::use_local_config
};

// An error from the file watcher, for its modal
#[derive(Debug, Clone)]
pub(crate) struct WatcherError {
    operation: String,
    err: CapturedError,
}

#[derive(Debug, PartialEq, Clone, Store)]
pub(crate) enum ComponentState {
    None,
    ApplyMerge,
    CancelMerge,
    Commit,
    CreateBranchFromBranch { branch: ReadSignal<Branch> },
    CreateBranchFromCommit{ commit: ReadSignal<Commit>, branch: ReadSignal<Branch> },
    DeleteBranch { branch: ReadSignal<Branch>, blocker: Option<WorkspaceBranchDeleteBlocker> },
    DeleteCommit{ commit: ReadSignal<Commit> },
    DeletingBranch,
    DeletingCommit,
    DiffInExternalTool,
    EditCommitMessage{ commit: ReadSignal<Commit> },
    LockFiles,
    MergeFromCommit{ commit: ReadSignal<Commit> },
    MergeInExternalTool,
    Refresh,
    ReleaseLocks,
    RenameBranch { branch: ReadSignal<Branch> },
    RenameWorkspace,
    RenamingBranch,
    RenamingWorkspace,
    ResolveConflicts,
    SwitchToBranch{ branch: ReadSignal<Branch> },
    SwitchToCommit{ commit: ReadSignal<Commit> },
    SwitchToNewBranch,
    Undo,
    UnresolveConflict,
    UpdatePendingFileToBeCommitted{ pending_file: ReadSignal<PendingFile>, to_be_committed: bool },
    UpdatePendingFilesToBeCommitted{ pending_files: ReadStore<Vec<PendingFile>>, to_be_committed: bool },
    Error{ operation: ReadSignal<String>, err: CapturedError },
}

#[derive(Debug)]
pub(crate) enum Message {
    ApplyMerge,
    CancelMerge,
    #[allow(dead_code)] // Nothing sends this yet
    CreateBranchFromBranch{ branch: ReadSignal<Branch> },
    CreateBranchFromCommit{ commit: ReadSignal<Commit>, branch: ReadSignal<Branch> },
    Commit{ message: Signal<String> },
    DeleteBranch { branch: ReadSignal<Branch> },
    DeleteCommit{ commit: ReadSignal<Commit> },
    DiffCommitInExternalTool { commit_id: CommitId, paths: Vec<RepoPath> },
    DiffInExternalTool { paths: Vec<RepoPath>, base: DiffBase },
    DiffMergedInExternalTool { paths: Vec<RepoPath> },
    EditCommitMessage{ commit: ReadSignal<Commit> },
    LockFiles { paths: Vec<RepoPath> },
    MergeFromCommit{ commit: ReadSignal<Commit> },
    MergeInExternalTool { paths: Vec<RepoPath> },
    Refresh,
    ReleaseLocks { paths: Vec<RepoPath> },
    RenameBranch { branch: ReadSignal<Branch> },
    RenameWorkspace,
    ResolveConflicts { paths: Vec<RepoPath>, side: KeepSide },
    SwitchToBranch{ branch: ReadSignal<Branch> },
    SwitchToCommit{ commit: ReadSignal<Commit> },
    UpdatePendingFileToBeCommitted{ pending_file: ReadSignal<PendingFile>, to_be_committed: bool },
    UpdatePendingFilesToBeCommitted{ pending_files: ReadStore<Vec<PendingFile>>, to_be_committed: bool },
    Undo,
    UnresolveConflict { path: RepoPath },
}

pub(crate) type SendWorkspaceMsg = Action<(Message,), ()>;

#[derive(Debug, PartialEq, Clone, Copy)]
enum WorkspaceTab {
    PendingChanges,
    BranchExplorer,
    Branches,
    Commits,
    Merge,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, Store)]
pub(crate) struct WorkspaceResult {
    pub workspace: Workspace,
    pub parent_branch: Branch,
    pub parent_branch_full_name: String,
    pub parent_commit: Option<Commit>,
    pub merge_from_branch_full_name: Option<String>,
    pub pending_files_result: PendingFilesResult,
    pub find_commits_and_display_data: FindCommitsAndDisplayData,
    pub branches_display_data: Vec<BranchDisplayData>,
    // Only the branches that can't be deleted, with the reason
    pub branch_delete_blockers: HashMap<BranchId, WorkspaceBranchDeleteBlocker>,
    pub file_locks: HashMap<RepoPath, FileLock>,
}

#[component]
pub fn workspace(
    server_url: ReadSignal<ServerUrl>,
    login_session: LoginSession,
    workspace_view: Store<WorkspaceViewState>,
) -> Element {
    let local_config = use_local_config();
    let workspace_dir = workspace_view.workspace_dir();

    if !workspace_exists(&*workspace_dir.read()) {
        // workspace_dir is a lens into local_config, so it can't be read while local_config is borrowed for writing.
        let missing_workspace_dir = workspace_dir.cloned();
        local_config.workspaces().write().retain(|dir| *dir != missing_workspace_dir);
        *local_config.gui_state().write() = GuiState::SignedIn(SignedInState {
            server_url: server_url.cloned(),
            gui_view: GuiViewState::Home,
        });
        return rsx! { };
    }

    let mut workspace_resource = use_loader(move || async move {
        info!("Running workspace_resource");
        let mut db = open_db(&*workspace_dir.read()).await?;

        let mut workspace_db = open_workspace_db(&*workspace_dir.read()).await?;
        let workspace = get_workspace(&mut workspace_db).await?;

        let ((parent_branch, parent_branch_full_name), parent_commit) = get_working_parent_branch_and_commit(&mut db, &workspace.working_parent).await?;

        let merge_from_branch_full_name = match &*workspace.active_merge {
            Some(active_merge) => match Branch::get_from_commit_id(&mut db, active_merge.from_commit_id()).await? {
                Some(from_branch) => Some(from_branch.branch_id.get_full_branch_name(&mut db).await?),
                None => None,
            },
            None => None,
        };

        let all_pending_files = workspace.pending_files().exec(&mut workspace_db).await?;

        let mut pending_files_result = PendingFilesResult::default();
        for pending_file in all_pending_files {
            match pending_file.pending_file_type {
                PendingFileType::Add        => pending_files_result.added_files.push(pending_file.clone()),
                PendingFileType::Delete { .. }  => pending_files_result.deleted_files.push(pending_file.clone()),
                PendingFileType::Changed { .. } => pending_files_result.changed_files.push(pending_file.clone()),
                PendingFileType::Renamed { .. } | PendingFileType::RenamedAndChanged { .. } => pending_files_result.renamed_files.push(pending_file.clone()),
            }
            pending_files_result.all_files.push(pending_file);
        }

        info!("pending_files_result.added_files {:?}", &pending_files_result.added_files.len());

        let find_commits_and_display_data = find_commits_and_display_data(&*workspace_dir.read()).await?;
        let branches_display_data = find_branches_and_display_data(&*workspace_dir.read()).await?;
        let branch_delete_blockers = find_branch_delete_blockers(&mut db, &workspace.working_parent).await?;
        let pending_file_paths = pending_files_result.all_files.iter().filter(|pending_file| !pending_file.is_dir).map(|pending_file| pending_file.path.clone());
        let file_locks = find_file_locks(&mut db, &workspace.working_parent, pending_file_paths).await?;

        Ok::<WorkspaceResult, CapturedError>(WorkspaceResult {
            workspace,
            parent_branch,
            parent_branch_full_name,
            parent_commit,
            merge_from_branch_full_name,
            pending_files_result,
            find_commits_and_display_data,
            branches_display_data,
            branch_delete_blockers,
            file_locks,
        })
    })?;

    let user_emails_by_id = use_loader(move || async move {
        let user_emails_by_id = match find_users(&*workspace_dir.read()).await {
            Ok(users) => users.into_iter().map(|user| (user.id, user.email)).collect(),
            Err(err) => {
                debug!("Error getting users for creator emails: {:?}", err);
                HashMap::<UserId, String>::new()
            }
        };
        Ok::<_, CapturedError>(user_emails_by_id)
    })?;

    let mut workspace_store = use_store(|| workspace_resource.cloned());
    use_effect(move || workspace_store.set(workspace_resource.cloned()));

    let mut lock_warnings = use_signal(Vec::<(Vec<RepoPath>, String)>::new);
    // What adding (or, where renames come as pairs, renaming) a file the watcher was told of failed with, shown apart
    // from `component_state`, as it can come while another operation's modal is open
    let mut watcher_error = use_signal(|| None::<WatcherError>);
    let mut watcher_task = use_signal(|| Some(spawn_workspace_watcher(workspace_dir.into(), workspace_resource, lock_warnings, watcher_error)));
    let mut component_state = use_store(|| ComponentState::None);
    let mut selected_tab = use_signal(|| WorkspaceTab::PendingChanges);

    let commit_operation = use_signal(|| "Committing".to_string());
    let mut on_commit = use_action(move |mut message: Signal<String>| async move {
        let message_text = message.cloned();
        let dir = workspace_dir.cloned();
        match commit(&message_text, &dir).await {
            Ok(_) => {
                message.set(String::new());
                component_state.set(ComponentState::None);
                workspace_resource.restart();
            },
            Err(err) => {
                debug!("Error Committing: {:?}", &err);
                component_state.set(ComponentState::Error{ operation: commit_operation.into(), err: err.into() });
            },
        };
        Ok::<(), CapturedError>(())
    });

    let switch_operation = use_signal(|| "Switching".to_string());
    let mut on_switch = use_action(move |to: Parent| async move {
        if let Some(task) = watcher_task.write().take() {
            task.cancel();
        }
        
        match switch(&to, &*workspace_dir.read()).await {
            Ok(()) => {
                component_state.set(ComponentState::None);
            },
            Err(err) => {
                error!("Error Switching: {:?}", &err);
                component_state.set(ComponentState::Error{ operation: switch_operation.into(), err: err.into() });                
            },
        };
        
        workspace_resource.restart();
        watcher_task.set(Some(spawn_workspace_watcher(workspace_dir.into(), workspace_resource, lock_warnings, watcher_error)));
        
        Ok::<(), CapturedError>(())
    });

    let undo_operation = use_signal(|| "Undoing".to_string());
    let mut on_undo = use_action(move || async move {
        if let Some(task) = watcher_task.write().take() {
            task.cancel();
        }

        match undo_releasing_locks(workspace_dir.cloned()).await {
            Ok(()) => {
                component_state.set(ComponentState::None);
            },
            Err(err) => {
                error!("Error Undoing: {:?}", &err);
                component_state.set(ComponentState::Error{ operation: undo_operation.into(), err: err.into() });
            },
        };

        workspace_resource.restart();
        watcher_task.set(Some(spawn_workspace_watcher(workspace_dir.into(), workspace_resource, lock_warnings, watcher_error)));

        Ok::<(), CapturedError>(())
    });

    let lock_files_operation = use_signal(|| "Locking Files".to_string());
    let mut on_lock_files = use_action(move |paths: Vec<RepoPath>| async move {
        match lock_files(&*workspace_dir.read(), paths.clone()).await {
            Ok(_) => {
                lock_warnings.write().retain(|(warning_paths, _)| !warning_paths.iter().any(|path| paths.contains(path)));
                component_state.set(ComponentState::None);
            },
            Err(err) => {
                error!("Error Locking Files: {:?}", &err);
                component_state.set(ComponentState::Error{ operation: lock_files_operation.into(), err: err.into() });
            },
        };

        workspace_resource.restart();

        Ok::<(), CapturedError>(())
    });

    let release_locks_operation = use_signal(|| "Releasing Locks".to_string());
    let mut on_release_locks = use_action(move |paths: Vec<RepoPath>| async move {
        let lock_ids = {
            let result = workspace_store.read();
            paths.iter()
                .filter_map(|path| result.file_locks.get(path))
                .filter(|file_lock| file_lock.is_locked_by(&result.workspace))
                .filter_map(|file_lock| file_lock.lock.as_ref().map(|lock| lock.lock_id))
                .collect::<Vec<_>>()
        };
        match release_locks(&*workspace_dir.read(), lock_ids, false).await {
            Ok(()) => {
                component_state.set(ComponentState::None);
            },
            Err(err) => {
                error!("Error Releasing Locks: {:?}", &err);
                component_state.set(ComponentState::Error{ operation: release_locks_operation.into(), err: err.into() });
            },
        };

        workspace_resource.restart();

        Ok::<(), CapturedError>(())
    });

    let refresh_operation = use_signal(|| "Refreshing".to_string());
    let mut on_refresh = use_action(move || async move {
        match refresh_pending(&*workspace_dir.read()).await {
            Ok(()) => {
                component_state.set(ComponentState::None);
            },
            Err(err) => {
                error!("Error Refreshing: {:?}", &err);
                component_state.set(ComponentState::Error{ operation: refresh_operation.into(), err: err.into() });
            },
        };

        workspace_resource.restart();

        Ok::<(), CapturedError>(())
    });

    let apply_merge_operation = use_signal(|| "Applying Merge".to_string());
    let mut on_apply_merge = use_action(move || async move {
        if let Some(task) = watcher_task.write().take() {
            task.cancel();
        }

        match apply_merge(&*workspace_dir.read()).await {
            Ok(()) => {
                // The Merge tab is only shown while resolving, so don't leave it selected.
                selected_tab.set(WorkspaceTab::PendingChanges);
                component_state.set(ComponentState::None);
            },
            Err(err) => {
                error!("Error Applying Merge: {:?}", &err);
                component_state.set(ComponentState::Error{ operation: apply_merge_operation.into(), err: err.into() });
            },
        };

        workspace_resource.restart();
        watcher_task.set(Some(spawn_workspace_watcher(workspace_dir.into(), workspace_resource, lock_warnings, watcher_error)));

        Ok::<(), CapturedError>(())
    });

    let cancel_merge_operation = use_signal(|| "Cancelling Merge".to_string());
    let mut on_cancel_merge = use_action(move || async move {
        // Cancelling puts the merged files back itself, so the watcher mustn't pick up the writes.
        if let Some(task) = watcher_task.write().take() {
            task.cancel();
        }

        match cancel_merge(&*workspace_dir.read()).await {
            Ok(()) => {
                // The Merge tab goes away with the merge, so don't leave it selected.
                selected_tab.set(WorkspaceTab::PendingChanges);
                component_state.set(ComponentState::None);
            },
            Err(err) => {
                error!("Error Cancelling Merge: {:?}", &err);
                component_state.set(ComponentState::Error{ operation: cancel_merge_operation.into(), err: err.into() });
            },
        };

        workspace_resource.restart();
        watcher_task.set(Some(spawn_workspace_watcher(workspace_dir.into(), workspace_resource, lock_warnings, watcher_error)));

        Ok::<(), CapturedError>(())
    });

    let unresolve_conflict_operation = use_signal(|| "Undoing Resolution".to_string());
    let mut on_unresolve_conflict = use_action(move |path: RepoPath| async move {
        if let Some(task) = watcher_task.write().take() {
            task.cancel();
        }

        match unresolve_conflict(&*workspace_dir.read(), &path).await {
            Ok(()) => {
                component_state.set(ComponentState::None);
            },
            Err(err) => {
                error!("Error Undoing Resolution: {:?}", &err);
                component_state.set(ComponentState::Error{ operation: unresolve_conflict_operation.into(), err: err.into() });
            },
        };

        workspace_resource.restart();
        watcher_task.set(Some(spawn_workspace_watcher(workspace_dir.into(), workspace_resource, lock_warnings, watcher_error)));

        Ok::<(), CapturedError>(())
    });

    let resolve_conflicts_operation = use_signal(|| "Resolving Conflicts".to_string());
    let mut on_resolve_conflicts = use_action(move |paths: Vec<RepoPath>, side: KeepSide| async move {
        // Resolving writes the file and its pending change itself, so the watcher mustn't pick up the write.
        if let Some(task) = watcher_task.write().take() {
            task.cancel();
        }

        match resolve_conflicts(&*workspace_dir.read(), &paths, side).await {
            Ok(()) => {
                component_state.set(ComponentState::None);
            },
            Err(err) => {
                error!("Error Resolving Conflicts: {:?}", &err);
                component_state.set(ComponentState::Error{ operation: resolve_conflicts_operation.into(), err: err.into() });
            },
        };

        workspace_resource.restart();
        watcher_task.set(Some(spawn_workspace_watcher(workspace_dir.into(), workspace_resource, lock_warnings, watcher_error)));

        Ok::<(), CapturedError>(())
    });

    let merge_in_external_tool_operation = use_signal(|| "Merging in External Tool".to_string());
    let mut on_merge_in_external_tool = use_action(move |paths: Vec<RepoPath>| async move {
        let dir = workspace_dir.cloned();
        let mut result = Ok(());
        for path in paths {
            result = match run_merge_tool(&dir, &path).await {
                Ok(merge_tool_output) => {
                    // Resolving writes the file and its pending change itself, so the watcher mustn't pick up the write.
                    if let Some(task) = watcher_task.write().take() {
                        task.cancel();
                    }
                    let result = resolve_conflict_with_merge_tool_output(&dir, &merge_tool_output).await;
                    watcher_task.set(Some(spawn_workspace_watcher(workspace_dir.into(), workspace_resource, lock_warnings, watcher_error)));
                    result
                },
                Err(err) => Err(err),
            };
            if result.is_err() { break; }
        }

        match result {
            Ok(()) => {
                component_state.set(ComponentState::None);
            },
            Err(err) => {
                error!("Error Merging in External Tool: {:?}", &err);
                component_state.set(ComponentState::Error{ operation: merge_in_external_tool_operation.into(), err: err.into() });
            },
        };

        workspace_resource.restart();

        Ok::<(), CapturedError>(())
    });

    let diff_in_external_tool_operation = use_signal(|| "Opening Diff Tool".to_string());
    let mut on_diff_in_external_tool = use_action(move |paths: Vec<RepoPath>, base: DiffBase| async move {
        match open_diff_tool(&*workspace_dir.read(), &paths, base).await {
            Ok(()) => {
                component_state.set(ComponentState::None);
            },
            Err(err) => {
                error!("Error Opening Diff Tool: {:?}", &err);
                component_state.set(ComponentState::Error{ operation: diff_in_external_tool_operation.into(), err: err.into() });
            },
        };

        Ok::<(), CapturedError>(())
    });

    let mut on_diff_commit_in_external_tool = use_action(move |commit_id: CommitId, paths: Vec<RepoPath>| async move {
        match open_commit_diff_tool(&*workspace_dir.read(), &commit_id, &paths).await {
            Ok(()) => {
                component_state.set(ComponentState::None);
            },
            Err(err) => {
                error!("Error Opening Diff Tool: {:?}", &err);
                component_state.set(ComponentState::Error{ operation: diff_in_external_tool_operation.into(), err: err.into() });
            },
        };

        Ok::<(), CapturedError>(())
    });

    let mut on_diff_merged_in_external_tool = use_action(move |paths: Vec<RepoPath>| async move {
        match open_merged_diff_tool(&*workspace_dir.read(), &paths).await {
            Ok(()) => {
                component_state.set(ComponentState::None);
            },
            Err(err) => {
                error!("Error Opening Diff Tool: {:?}", &err);
                component_state.set(ComponentState::Error{ operation: diff_in_external_tool_operation.into(), err: err.into() });
            },
        };

        Ok::<(), CapturedError>(())
    });

    let merge_from_commit_operation = use_signal(|| "Merging".to_string());
    let mut on_merge_from_commit = use_action(move |from_commit_id: CommitId| async move {
        match merge_from_commit(&from_commit_id, &*workspace_dir.read()).await {
            Ok(()) => {
                selected_tab.set(WorkspaceTab::Merge);
                component_state.set(ComponentState::None);
            },
            Err(err) => {
                error!("Error Merging: {:?}", &err);
                component_state.set(ComponentState::Error{ operation: merge_from_commit_operation.into(), err: err.into() });
            },
        };

        workspace_resource.restart();

        Ok::<(), CapturedError>(())
    });

    // Whether a file is to be committed is only stored in the workspace db, so like refresh the watcher can keep running.
    let update_to_be_committed_operation = use_signal(|| "Updating Pending Files".to_string());
    let mut on_update_pending_files_to_be_committed = use_action(move |paths: Vec<RepoPath>, to_be_committed: bool| async move {
        match update_pending_files_to_be_committed(&*workspace_dir.read(), to_be_committed, paths).await {
            Ok(()) => {
                component_state.set(ComponentState::None);
            },
            Err(err) => {
                error!("Error Updating Pending Files To Be Committed: {:?}", &err);
                component_state.set(ComponentState::Error{ operation: update_to_be_committed_operation.into(), err: err.into() });
            },
        };

        workspace_resource.restart();

        Ok::<(), CapturedError>(())
    });

    let delete_commit_operation = use_signal(|| "Deleting Commit".to_string());
    let on_delete_commit = use_action(move |commit: ReadSignal<Commit>| async move {
        let commit_id = (&*commit.read()).commit_id;
        component_state.set(ComponentState::DeletingCommit);
        // Deleting the commit the workspace is on moves it back a commit, so the watcher mustn't pick up the rewritten files.
        if let Some(task) = watcher_task.write().take() {
            task.cancel();
        }

        match delete_commit(&commit_id, &*workspace_dir.read()).await {
            Ok(()) => {
                component_state.set(ComponentState::None);
            },
            Err(err) => {
                error!("Error Deleting Commit: {:?}", &err);
                component_state.set(ComponentState::Error{ operation: delete_commit_operation.into(), err: err.into() });
            },
        };

        workspace_resource.restart();
        watcher_task.set(Some(spawn_workspace_watcher(workspace_dir.into(), workspace_resource, lock_warnings, watcher_error)));

        Ok::<(), CapturedError>(())
    });

    let mut send_workspace_msg = use_action(move |msg: Message| { async move {
        if &ComponentState::None != &*component_state.read() { 
            return Ok::<(), CapturedError>(());
        };
        
        match msg {
            Message::ApplyMerge => {
                component_state.set(ComponentState::ApplyMerge);
                on_apply_merge.call();
            },
            Message::CancelMerge => {
                component_state.set(ComponentState::CancelMerge);
                on_cancel_merge.call();
            },
            Message::CreateBranchFromBranch { branch } => {
                component_state.set(ComponentState::CreateBranchFromBranch { branch });
            },
            Message::CreateBranchFromCommit { commit, branch } => {
                component_state.set(ComponentState::CreateBranchFromCommit { commit, branch });
            },
            Message::Commit { message } => {
                component_state.set(ComponentState::Commit);
                on_commit.call(message);
            },
            Message::DeleteBranch { branch } => {
                let blocker = workspace_store.branch_delete_blockers().read().get(&(&*branch.read()).branch_id).copied();
                component_state.set(ComponentState::DeleteBranch { branch, blocker });
            },
            Message::DeleteCommit { commit } => {
                component_state.set(ComponentState::DeleteCommit { commit });
            },
            Message::DiffCommitInExternalTool { commit_id, paths } => {
                component_state.set(ComponentState::DiffInExternalTool);
                on_diff_commit_in_external_tool.call(commit_id, paths);
            },
            Message::DiffInExternalTool { paths, base } => {
                component_state.set(ComponentState::DiffInExternalTool);
                on_diff_in_external_tool.call(paths, base);
            },
            Message::DiffMergedInExternalTool { paths } => {
                component_state.set(ComponentState::DiffInExternalTool);
                on_diff_merged_in_external_tool.call(paths);
            },
            Message::EditCommitMessage { commit } => {
                component_state.set(ComponentState::EditCommitMessage { commit });
            },
            Message::MergeFromCommit { commit } => {
                component_state.set(ComponentState::MergeFromCommit { commit });
                on_merge_from_commit.call((&*commit.read()).commit_id);
            },
            Message::MergeInExternalTool { paths } => {
                component_state.set(ComponentState::MergeInExternalTool);
                on_merge_in_external_tool.call(paths);
            },
            Message::LockFiles { paths } => {
                component_state.set(ComponentState::LockFiles);
                on_lock_files.call(paths);
            },
            Message::Refresh => {
                component_state.set(ComponentState::Refresh);
                on_refresh.call();
            },
            Message::ReleaseLocks { paths } => {
                component_state.set(ComponentState::ReleaseLocks);
                on_release_locks.call(paths);
            },
            Message::RenameBranch { branch } => {
                component_state.set(ComponentState::RenameBranch { branch });
            },
            Message::RenameWorkspace => {
                component_state.set(ComponentState::RenameWorkspace);
            },
            Message::ResolveConflicts { paths, side } => {
                component_state.set(ComponentState::ResolveConflicts);
                on_resolve_conflicts.call(paths, side);
            },
            Message::SwitchToBranch { branch } => {
                component_state.set(ComponentState::SwitchToBranch { branch });
                on_switch.call(Parent::Branch((&*branch.read()).branch_id));
            },
            Message::SwitchToCommit { commit } => {
                component_state.set(ComponentState::SwitchToCommit { commit });
                on_switch.call(Parent::Commit((&*commit.read()).commit_id));
            },
            Message::UpdatePendingFileToBeCommitted { pending_file, to_be_committed } => {
                component_state.set(ComponentState::UpdatePendingFileToBeCommitted { pending_file, to_be_committed });
                on_update_pending_files_to_be_committed.call(vec![(&*pending_file.read()).path.clone()], to_be_committed);
            },
            Message::UpdatePendingFilesToBeCommitted { pending_files, to_be_committed } => {
                component_state.set(ComponentState::UpdatePendingFilesToBeCommitted { pending_files, to_be_committed });
                on_update_pending_files_to_be_committed.call(pending_files.iter().map(|p| (&*p.read()).path.clone()).collect(), to_be_committed);
            },
            Message::Undo => {
                component_state.set(ComponentState::Undo);
                on_undo.call();
            },
            Message::UnresolveConflict { path } => {
                component_state.set(ComponentState::UnresolveConflict);
                on_unresolve_conflict.call(path);
            },
        };

        Ok::<(), CapturedError>(())
    }});

    let onclick_home = move |e: Event<MouseData>| {
        e.prevent_default();
        *local_config.gui_state().write() = GuiState::SignedIn(SignedInState {
            server_url: server_url.cloned(),
            gui_view: GuiViewState::Home,
        });
    };

    let onkeydown_create_branch = move|e: Event<KeyboardData>| {
        if !e.modifiers().ctrl() { return; };
        if e.code() != Code::KeyN { return; };

        e.prevent_default();
        //worspace_op_tx.send(Message::CreateBranchFromCommit { name: () })
    };

    let edit_commit_message_operation = use_signal(|| "Editing Commit Message...".to_string());
    let on_edit_commit_message = use_action(move |commit: ReadSignal<Commit>, message: String| async move {
        match edit_commit_message(&((&*commit.read())).commit_id, &message, &*workspace_dir.read()).await {
            Ok(()) => {
                component_state.set(ComponentState::None);
                workspace_resource.restart();
            },
            Err(err) => {
                debug!("Error Editing Commit Message: {:?}", &err);
                component_state.set(ComponentState::Error{ operation: edit_commit_message_operation.into(), err: err.into() });
            },
        };
        Ok::<(), CapturedError>(())
    });

    let create_branch_from_branch_operation = use_signal(|| "Creating Branch from Branch...".to_string());
    let on_create_branch_from_branch = use_action(move |parent_branch: ReadSignal<Branch>, new_name: String, switch_to_branch: bool| async move {
        match branch(&Parent::Branch((&*parent_branch.read()).branch_id), &new_name, &*workspace_dir.read()).await {
            Ok(branch_id) => {
                if switch_to_branch {
                    // on_switch clears the state and restarts the workspace resource once it's done.
                    component_state.set(ComponentState::SwitchToNewBranch);
                    on_switch.call(Parent::Branch(branch_id));
                } else {
                    component_state.set(ComponentState::None);
                    workspace_resource.restart();
                }
            },
            Err(err) => {
                debug!("Error Creating Branch {:?}", &err);
                component_state.set(ComponentState::Error{ operation: create_branch_from_branch_operation.into(), err: err.into() });
            },
        }
        
        Ok::<(), CapturedError>(())
    });

    let create_branch_from_commit_operation = use_signal(|| "Creating Branch from Commit...".to_string());
    let on_create_branch_from_commit = use_action(move |commit: ReadSignal<Commit>, new_name: String, switch_to_branch: bool| async move {
        match branch(&Parent::Commit((&*commit.read()).commit_id), &new_name, &*workspace_dir.read()).await {
            Ok(branch_id) => {
                if switch_to_branch {
                    // on_switch clears the state and restarts the workspace resource once it's done.
                    component_state.set(ComponentState::SwitchToNewBranch);
                    on_switch.call(Parent::Branch(branch_id));
                } else {
                    component_state.set(ComponentState::None);
                    workspace_resource.restart();
                }
            },
            Err(err) => {
                debug!("Error Creating Branch {:?}", &err);
                component_state.set(ComponentState::Error{ operation: create_branch_from_commit_operation.into(), err: err.into() });
            },
        }
        
        Ok::<(), CapturedError>(())
    });

    let rename_branch_operation = use_signal(|| "Renaming Branch".to_string());
    let on_rename_branch = use_action(move |branch: ReadSignal<Branch>, new_name: String| async move {
        component_state.set(ComponentState::RenamingBranch);
        match rename_branch(&(&*branch.read()).branch_id, &new_name, &*workspace_dir.read()).await {
            Ok(()) => {
                component_state.set(ComponentState::None);
                workspace_resource.restart();
            },
            Err(err) => {
                debug!("Error Renaming Branch {:?}", &err);
                component_state.set(ComponentState::Error{ operation: rename_branch_operation.into(), err: err.into() });
            },
        };
        Ok::<(), CapturedError>(())
    });

    let rename_workspace_operation = use_signal(|| "Renaming Workspace".to_string());
    let on_rename_workspace = use_action(move |new_name: String| async move {
        component_state.set(ComponentState::RenamingWorkspace);
        match rename_workspace(&*workspace_dir.read(), &new_name).await {
            Ok(()) => {
                component_state.set(ComponentState::None);
                workspace_resource.restart();
            },
            Err(err) => {
                debug!("Error Renaming Workspace {:?}", &err);
                component_state.set(ComponentState::Error{ operation: rename_workspace_operation.into(), err: err.into() });
            },
        };
        Ok::<(), CapturedError>(())
    });

    let delete_branch_operation = use_signal(|| "Deleting Branch".to_string());
    let on_delete_branch = use_action(move |branch: ReadSignal<Branch>| async move {
        component_state.set(ComponentState::DeletingBranch);
        match delete_branch(&(&*branch.read()).branch_id, &*workspace_dir.read()).await {
            Ok(()) => {
                component_state.set(ComponentState::None);
            },
            Err(err) => {
                debug!("Error Deleting Branch {:?}", &err);
                component_state.set(ComponentState::Error{ operation: delete_branch_operation.into(), err: err.into() });
            },
        };

        workspace_resource.restart();

        Ok::<(), CapturedError>(())
    });

    let has_pending_changes = !workspace_store.pending_files_result().all_files().read().is_empty();
    let working_parent_commit_id = workspace_store.parent_commit().read().as_ref().map(|commit| commit.commit_id);

    let modal = get_modal(
        server_url,
        component_state,
        has_pending_changes,
        working_parent_commit_id,
        workspace_store.workspace().read().name.clone(),
        on_delete_branch,
        on_delete_commit,
        on_edit_commit_message,
        on_create_branch_from_branch,
        on_create_branch_from_commit,
        on_rename_branch,
        on_rename_workspace,
    );

    let is_resolving_merge = matches!(&*workspace_store.workspace().read().active_merge, Some(ActiveMerge::ResolvingMerge { .. }));
    let merge_from_commit_id = (*workspace_store.workspace().read().active_merge).as_ref().map(|active_merge| *active_merge.from_commit_id());

    rsx! {
        SuspenseBoundary {
            fallback: |_| rsx! {
                div {
                    class: "h-screen w-screen",
                    div {
                        class: "flex flex-row m-auto gap-2",
                        "Loading Workspace"
                        span {
                            class: "loading loading-xs loading-spinner text-primary"
                        }
                    }
                }
            },
            div { class: "flex flex-col h-screen",
                Navbar {
                    button {
                        class: "btn btn-ghost bg-neutral",
                        r#type: "button",
                        onclick: onclick_home,
                        ArrowRightOnRectangle {
                            class: "h-[1em]",
                        }
                        "Home"
                    }
                    NavbarElement {
                        "{login_session.user.email}"
                    }
                    button {
                        class: "btn btn-ghost bg-neutral",
                        r#type: "button",
                        title: "Rename workspace",
                        onclick: move |_| send_workspace_msg.call(Message::RenameWorkspace),
                        "{workspace_store.workspace().read().name}"
                    }
                    NavbarElement {
                        {format!("{} @ {}", (&*workspace_store.parent_branch().read()).name, server_url.read())}
                    }
                },
                div {
                    class: "tabs tabs-border flex-1 min-h-0 focus:outline-none",
                    tabindex: "-1",
                    onkeydown: onkeydown_create_branch,
                    input {
                        r#type: "radio",
                        name: "workspace",
                        class: "tab",
                        aria_label: "Pending Changes",
                        checked: selected_tab() == WorkspaceTab::PendingChanges,
                        onchange: move |_| selected_tab.set(WorkspaceTab::PendingChanges),
                    },
                    div { class: "tab-content",
                        PendingChanges {
                            send_workspace_msg,
                            pending_changes: workspace_store.pending_files_result(),
                            workspace_view,
                            workspace: workspace_store.workspace(),
                            merge_from_branch_full_name: workspace_store.merge_from_branch_full_name(),
                            file_locks: workspace_store.file_locks(),
                            lock_warnings,
                            user_emails_by_id,
                        }
                    },
                    input {
                        r#type: "radio",
                        name: "workspace",
                        class: "tab",
                        aria_label: "Branch Explorer",
                        checked: selected_tab() == WorkspaceTab::BranchExplorer,
                        onchange: move |_| selected_tab.set(WorkspaceTab::BranchExplorer),
                    },
                    div { class: "tab-content",
                        BranchExplorer {
                            send_workspace_msg,
                            workspace_dir,
                            parent_branch: workspace_store.parent_branch(),
                            parent_commit: workspace_store.parent_commit(),
                            pending_files: workspace_store.pending_files_result().all_files(),
                            merge_from_commit_id,
                            find_commits_and_display_data: workspace_store.find_commits_and_display_data(),
                            user_emails_by_id,
                        }
                    },
                    input {
                        r#type: "radio",
                        name: "workspace",
                        class: "tab",
                        aria_label: "Branches",
                        checked: selected_tab() == WorkspaceTab::Branches,
                        onchange: move |_| selected_tab.set(WorkspaceTab::Branches),
                    },
                    div { class: "tab-content",
                        Branches {
                            send_workspace_msg,
                            parent_branch: workspace_store.parent_branch(),
                            branches_display_data: workspace_store.branches_display_data(),
                            user_emails_by_id,
                        }
                    },
                    input {
                        r#type: "radio",
                        name: "workspace",
                        class: "tab",
                        aria_label: "Commits",
                        checked: selected_tab() == WorkspaceTab::Commits,
                        onchange: move |_| selected_tab.set(WorkspaceTab::Commits),
                    },
                    div { class: "tab-content",
                        Commits {
                            send_workspace_msg,
                            parent_commit: workspace_store.parent_commit(),
                            find_commits_and_display_data: workspace_store.find_commits_and_display_data(),
                            user_emails_by_id,
                        }
                    },
                    if is_resolving_merge {
                        input {
                            r#type: "radio",
                            name: "workspace",
                            class: "tab",
                            aria_label: "Merge",
                            checked: selected_tab() == WorkspaceTab::Merge,
                            onchange: move |_| selected_tab.set(WorkspaceTab::Merge),
                        },
                        div { class: "tab-content",
                            Merge {
                                send_workspace_msg,
                                workspace: workspace_store.workspace(),
                                from_branch_full_name: workspace_store.merge_from_branch_full_name(),
                                workspace_branch_full_name: workspace_store.parent_branch_full_name(),
                            }
                        },
                    }
                    { modal },
                    if let Some(WatcherError { operation, err }) = watcher_error.cloned() {
                        OperationErrorModal {
                            operation: operation,
                            err: err,
                            onclose: move |_| watcher_error.set(None),
                        }
                    }
                },            
            },
        }
    }
}

// Cancelling the returned task drops the watcher and stops watching.
fn spawn_workspace_watcher(
    workspace_dir: ReadStore<PathBuf>,
    mut workspace_resource: Loader<WorkspaceResult>,
    mut lock_warnings: Signal<Vec<(Vec<RepoPath>, String)>>,
    mut watcher_error: Signal<Option<WatcherError>>,
) -> Task {
    spawn(async move {
        #[inline(always)]
        async fn handle_file(
            workspace_dir: &Path,
            file_path: &Path,
            kind: &EventKind,
            // Only needed where renames arrive as From/To pairs
            #[cfg_attr(unix, allow(unused_variables, unused_mut))]
            mut in_progress_rename: Signal<Option<RepoPath>>,
            mut watcher_error: Signal<Option<WatcherError>>,
        ) {
            // Like a name no commit can have, which can't be pending
            let mut show_error = move |operation: &'static str, result: Result<(), anyhow::Error>| {
                if let Err(err) = result {
                    error!("{operation} {}: {err:?}", file_path.display());
                    watcher_error.set(Some(WatcherError { operation: operation.to_string(), err: err.into() }));
                }
            };
            info!("path: {:?} | kind: {:?}", file_path, kind);
            // Outside the workspace, or a name that isn't valid UTF-8, which can't be pending (`refresh_pending` says so)
            let relative_path = match workspace_repo_path(workspace_dir, file_path) {
                Ok(relative_path) => relative_path,
                Err(err) => return warn!("{err}"),
            };
            match kind {
                EventKind::Any => { },
                EventKind::Access(_) => { },
                EventKind::Create(_) => {
                    show_error("Adding File", add_file(workspace_dir, &file_path, relative_path).await);
                },
                EventKind::Modify(modify_kind) => {
                    //debug!("path: {:?} | modify kind: {:?}", file_path, modify_kind);
                    match modify_kind {
                        // Windows reports content changes as Any, Linux and kqueue as Data
                        ModifyKind::Any | ModifyKind::Data(_) => {
                            if let Err(err) = change_file(&workspace_dir, &file_path).await {
                                warn!("Changing {}: {err:?}", file_path.display());
                            }
                        },
                        ModifyKind::Name(rename_mode) => {
                            match rename_mode {
                                RenameMode::From => {
                                    #[cfg(unix)]
                                    if let Err(err) = delete_file(&workspace_dir, &file_path).await {
                                        warn!("Deleting {}: {err:?}", file_path.display());
                                    }
                                    #[cfg(not(unix))]
                                    {
                                        assert!(!in_progress_rename.cloned().is_some());
                                        #[allow(unused_assignments)]
                                        {
                                            debug!("RenameMode::From: {:?}", relative_path);
                                            in_progress_rename.set(Some(relative_path));
                                        }
                                    }
                                },
                                RenameMode::To => {
                                    #[cfg(unix)]
                                    {
                                        show_error("Adding File", add_file(&workspace_dir, &file_path, relative_path).await);
                                    }
                                    #[cfg(not(unix))]
                                    {
                                        use common::workspace::op::renamefile::rename_file;

                                        let from_path = in_progress_rename.peek().clone().expect("in_progress_rename has no value!");
                                        show_error("Renaming File", rename_file(&workspace_dir, &from_path, relative_path).await);
                                        #[allow(unused_assignments)]
                                        {
                                            in_progress_rename.set(None);
                                        }
                                    }
                                },
                                _ => (),
                            }
                        },
                        _ => { },
                    }
                },
                EventKind::Remove(_) => {
                    if let Err(err) = delete_file(&workspace_dir, &file_path).await {
                        warn!("Deleting {}: {err:?}", file_path.display());
                    }
                },
                EventKind::Other => { },
            };
        }
        
        let (tx, mut rx) = mpsc::channel(16);

        let watcher_workspace_dir = workspace_dir.cloned();
        let watcher = RecommendedWatcher::new(
            move |ev: notify::Result<notify::Event>| {

                let tx = tx.clone();
                let Ok(ev) = ev else { return; };

                // Ignore any changes in PVCS_ROOT_DIR and any event about a path outside the workspace
                for path in &ev.paths {
                    match workspace_relative_path(&watcher_workspace_dir, path) {
                        Ok(relative_path) if relative_path.starts_with(PVCS_ROOT_DIR) => return,
                        Ok(_) => {},
                        Err(err) => return warn!("{err}"),
                    }
                }

                match ev.kind {
                    // Fails once the watcher task has been cancelled, while the watcher is still shutting down.
                    EventKind::Create(_) | EventKind::Modify(_) | EventKind::Remove(_) => {
                        #[expect(clippy::let_underscore_must_use, reason = "it only fails once no one is listening")]
                        let _ = tx.blocking_send(ev);
                    },
                    _ => (),
                }
            },
            Config::default(),
        );

        let watcher_workspace_dir = workspace_dir.cloned();
        // Watching fails on Linux when the workspace has more folders than inotify may watch (fs.inotify.max_user_watches)
        let watching = watcher.and_then(|mut watcher| watcher.watch(&watcher_workspace_dir, RecursiveMode::Recursive).map(|()| watcher));
        // watcher should stop watching on drop
        let _watcher = match watching {
            Ok(watcher) => watcher,
            Err(err) => {
                error!("Not watching {} for changes: {err}", watcher_workspace_dir.display());
                let err = anyhow::Error::from(err).context("Changes made in the workspace won't show until it's refreshed");
                watcher_error.set(Some(WatcherError { operation: "Watching the Workspace".to_string(), err: err.into() }));
                return;
            },
        };

        let in_progress_rename = Signal::new(None);
        while let Some(ev) = rx.recv().await {
            let mut changed_paths = vec![];
            for file_path in &ev.paths {
                let is_rename_to = matches!(ev.kind, EventKind::Modify(ModifyKind::Name(RenameMode::To)));
                let renamed_from = if is_rename_to { in_progress_rename.peek().clone() } else { None };
                handle_file(&watcher_workspace_dir, file_path, &ev.kind, in_progress_rename, watcher_error).await;

                // A .pvcsignore changes what's ignored under its folder. Where renames come as From/To pairs, that waits
                // for the To, so the file at the new path isn't taken for a new one before the rename is followed.
                if cfg!(not(unix)) && matches!(ev.kind, EventKind::Modify(ModifyKind::Name(RenameMode::From))) { continue; }
                let Ok(relative_path) = workspace_repo_path(&watcher_workspace_dir, file_path) else { continue; };
                for path in std::iter::once(relative_path).chain(renamed_from) {
                    if let Some(folder) = ignore_rules_folder(&path)
                        && let Err(err) = refresh_ignored(&watcher_workspace_dir, &folder).await {
                        warn!("Refreshing what's ignored under {folder}: {err:?}");
                    }
                    changed_paths.push(path);
                }
            }
            if !changed_paths.is_empty() {
                // Each warning names the paths it's about: one for each that couldn't be locked, or all of them if
                // looking for what needed locking failed
                let failed = match auto_lock(&watcher_workspace_dir, changed_paths.clone()).await {
                    Ok(failed) => failed.into_iter().map(|(path, reason)| (vec![path], reason)).collect::<Vec<_>>(),
                    Err(err) => vec![(changed_paths.clone(), err.to_string())],
                };
                let mut lock_warnings = lock_warnings.write();
                lock_warnings.retain(|(warning_paths, _)| !warning_paths.iter().any(|path| changed_paths.contains(path) || failed.iter().any(|(failed_paths, _)| failed_paths.contains(path))));
                lock_warnings.extend(failed);
            }
            if ev.paths.len() > 0 {
                info!("Post-handing-file: Restarting workspace");
                workspace_resource.restart();
            }
        }
    })
}

fn get_modal(
    server_url: ReadSignal<ServerUrl>,
    mut component_state: Store<ComponentState>,
    has_pending_changes: bool,
    working_parent_commit_id: Option<CommitId>,
    workspace_name: String,
    on_delete_branch: Action<(ReadSignal<Branch>,), ()>,
    on_delete_commit: Action<(ReadSignal<Commit>,), ()>,
    on_edit_commit_message: Action<(ReadSignal<Commit>, String), ()>,
    on_create_branch_from_branch: Action<(ReadSignal<Branch>, String, bool), ()>,
    on_create_branch_from_commit: Action<(ReadSignal<Commit>, String, bool), ()>,
    on_rename_branch: Action<(ReadSignal<Branch>, String), ()>,
    on_rename_workspace: Action<(String,), ()>,
) -> Element {
    match &*component_state.read() {
        ComponentState::None => rsx! {},
        ComponentState::ApplyMerge => rsx! {
            OperationModal {
                operation: "Applying Merge".to_string(),
            },
        },
        ComponentState::CancelMerge => rsx! {
            OperationModal {
                operation: "Cancelling Merge".to_string(),
            },
        },
        ComponentState::Commit => rsx! {
            OperationModal {
                operation: "Committing".to_string(),
            },
        },
        ComponentState::CreateBranchFromBranch { branch } => rsx! {
            Modal {
                onclose: move || component_state.set(ComponentState::None),
                header: rsx! { "Create Branch from Branch" },
                body: rsx! {
                    CreateBranchFromBranch {
                        server_url,
                        branch: *branch,
                        has_pending_changes,
                        on_confirm: on_create_branch_from_branch,
                    }
                },
            }
        },
        ComponentState::CreateBranchFromCommit { commit, branch } => rsx! {
            Modal {
                onclose: move || component_state.set(ComponentState::None),
                header: rsx! { "Create Branch From Commit" },
                body: rsx! {
                    CreateBranchFromCommit {
                        server_url,
                        branch: *branch,
                        commit: *commit,
                        has_pending_changes,
                        on_confirm: on_create_branch_from_commit,
                    }
                },
            }
        },
        ComponentState::DeleteBranch { branch, blocker } => rsx! {
            Modal {
                onclose: move || component_state.set(ComponentState::None),
                header: rsx! { "Delete Branch" },
                body: rsx! {
                    DeleteBranch {
                        branch: *branch,
                        blocker: *blocker,
                        on_confirm: on_delete_branch,
                    }
                },
            }
        },
        ComponentState::DeleteCommit { commit } => rsx! {
            Modal {
                onclose: move || component_state.set(ComponentState::None),
                header: rsx! { "Delete Commit" },
                body: rsx! {
                    DeleteCommit {
                        commit: *commit,
                        is_working_parent: working_parent_commit_id == Some((&*commit.read()).commit_id),
                        has_pending_changes,
                        on_confirm: on_delete_commit,
                    }
                },
            }
        },
        ComponentState::DeletingBranch => rsx! {
            OperationModal {
                operation: "Deleting Branch".to_string(),
            },
        },
        ComponentState::DeletingCommit => rsx! {
            OperationModal {
                operation: "Deleting Commit".to_string(),
            },
        },
        ComponentState::DiffInExternalTool => rsx! {
            OperationModal {
                operation: "Opening Diff Tool".to_string(),
            },
        },
        ComponentState::EditCommitMessage { commit } => rsx! {
            Modal {
                onclose: move || component_state.set(ComponentState::None),
                header: rsx! { "Edit Commit Message" },
                body: rsx! {
                    EditCommitMessage {
                        commit: *commit,
                        on_confirm: on_edit_commit_message,
                    }
                },
            }
        },
        ComponentState::MergeFromCommit { commit: _ } => rsx! {
            OperationModal {
                operation: "Merging".to_string(),
            },
        },
        ComponentState::MergeInExternalTool => rsx! {
            OperationModal {
                operation: "Merging in External Tool".to_string(),
            },
        },
        ComponentState::LockFiles => rsx! {
            OperationModal {
                operation: "Locking Files".to_string(),
            },
        },
        ComponentState::ReleaseLocks => rsx! {
            OperationModal {
                operation: "Releasing Locks".to_string(),
            },
        },
        ComponentState::Refresh => rsx! {
            OperationModal {
                operation: "Refreshing".to_string(),
            },
        },
        ComponentState::RenameBranch{ branch } => rsx! {
            Modal {
                onclose: move || component_state.set(ComponentState::None),
                header: rsx! { "Rename Branch" },
                body: rsx! {
                    RenameBranch {
                        branch: *branch,
                        on_confirm: on_rename_branch,
                    }
                },
            }
        },
        ComponentState::RenameWorkspace => rsx! {
            Modal {
                onclose: move || component_state.set(ComponentState::None),
                header: rsx! { "Rename Workspace" },
                body: rsx! {
                    RenameWorkspace {
                        name: workspace_name,
                        on_confirm: on_rename_workspace,
                    }
                },
            }
        },
        ComponentState::RenamingBranch => rsx! {
            OperationModal {
                operation: "Renaming Branch".to_string(),
            },
        },
        ComponentState::RenamingWorkspace => rsx! {
            OperationModal {
                operation: "Renaming Workspace".to_string(),
            },
        },
        ComponentState::ResolveConflicts => rsx! {
            OperationModal {
                operation: "Resolving Conflicts".to_string(),
            },
        },
        ComponentState::SwitchToBranch { branch: _ } => rsx! {
            OperationModal {
                operation: "Switching".to_string(),
            },
        },
        ComponentState::SwitchToCommit { commit: _ } => rsx! {
            OperationModal {
                operation: "Switching".to_string(),
            },
        },
        ComponentState::SwitchToNewBranch => rsx! {
            OperationModal {
                operation: "Switching".to_string(),
            },
        },
        ComponentState::Undo => rsx! {
            OperationModal {
                operation: "Undoing".to_string(),
            },
        },
        ComponentState::UnresolveConflict => rsx! {
            OperationModal {
                operation: "Undoing Resolution".to_string(),
            },
        },
        ComponentState::UpdatePendingFileToBeCommitted { pending_file: _, to_be_committed: _ } => rsx! {
            OperationModal {
                operation: "Updating Pending Files".to_string(),
            },
        },
        ComponentState::UpdatePendingFilesToBeCommitted { pending_files: _, to_be_committed: _ } => rsx! {
            OperationModal {
                operation: "Updating Pending Files".to_string(),
            },
        },
        ComponentState::Error{ operation, err} => rsx! {
            OperationErrorModal {
                operation: *operation,
                err: err.clone(),
                onclose: move |_| component_state.set(ComponentState::None)
            }
        },
    }
}