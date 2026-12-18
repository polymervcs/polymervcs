use std::{collections::HashMap, path::{Path, PathBuf}};

use bstr::BStr;
use gix_ignore::{glob::search::pattern::List, search::{pattern_matching_relative_path, Ignore as Patterns}};
// Whether patterns match regardless of case, for `Ignore::with_case`
pub use gix_ignore::glob::pattern::Case;

use crate::paths::{RepoPath, is_dot_pvcs, parent_paths, workspace_absolute_path};

pub const PVCS_IGNORE_FILE: &str = ".pvcsignore";

// Like git's core.ignoreCase, which is on where file systems usually ignore case
const CASE: Case = if cfg!(any(windows, target_os = "macos")) { Case::Fold } else { Case::Sensitive };

// Which untracked files stay out of the pending changes, from the .pvcsignore files in the workspace's folders. They
// follow the rules for .gitignore files: a file's patterns apply to what's under its folder, a deeper file's patterns
// take precedence over a shallower one's and later patterns over earlier ones, and nothing under an ignored folder can
// be re-included. Ignoring never applies to tracked files, so it's only checked for untracked ones.
//
// Only a file named exactly .pvcsignore holds rules, on every system, and every name some system reads as the
// workspace's .pvcs folder is always ignored, whatever the rules say. No commit can have either of those names
// spelled another way (`paths::component`), so what's ignored, and what a commit can have, is the same everywhere.
pub struct Ignore {
    workspace_dir: PathBuf,
    // Whether patterns match regardless of case
    case: Case,
    // Each folder's patterns by its path in the workspace, read when first needed
    lists: HashMap<RepoPath, Option<List<Patterns>>>,
}

impl Ignore {
    // Matching case the way this platform's file systems usually do
    #[must_use]
    pub fn new(workspace_dir: &Path) -> Self {
        Self::with_case(workspace_dir, CASE)
    }

    // Matching case as `case` says, whatever the platform. Lets tests check both on any platform.
    #[must_use]
    pub fn with_case(workspace_dir: &Path, case: Case) -> Self {
        Self { workspace_dir: workspace_dir.to_path_buf(), case, lists: HashMap::new() }
    }

    // Whether an untracked `path` is ignored, by its own name or because a folder it's in is
    pub fn is_ignored(&mut self, path: &[String], is_dir: bool) -> bool {
        self.in_ignored_folder(path) || self.matches(path, is_dir)
    }

    // Whether a folder `path` is in is ignored, which ignores everything under it
    pub fn in_ignored_folder(&mut self, path: &[String]) -> bool {
        let folders = parent_paths(path).collect::<Vec<_>>();
        // Outermost first, as each folder's own ignoring only counts if the folders it's in aren't ignored
        folders.into_iter().rev().any(|folder| self.matches(folder, true))
    }

    // Whether `path` is ignored by its own name, for when the folders it's in aren't. The last pattern matching it
    // decides, starting from the .pvcsignore in its own folder.
    pub fn matches(&mut self, path: &[String], is_dir: bool) -> bool {
        let Some((name, _)) = path.split_last() else { return false; };
        // Never tracked, like git's own folder. No commit can have a file or folder any system reads as it, so one is
        // ignored rather than left pending for the server to refuse.
        if is_dot_pvcs(name) { return true; }

        // Patterns are matched against the path written with `/` between names, as .gitignore patterns are
        let slash_path = path.join("/");
        let name_start = (path.len() > 1).then(|| slash_path.len() - name.len());
        let case = self.case;
        for folder in parent_paths(path).chain(std::iter::once(&[][..])) {
            let Some(list) = self.list(folder) else { continue; };
            if let Some(matched) = pattern_matching_relative_path(list, BStr::new(slash_path.as_bytes()), name_start, Some(is_dir), case) {
                return !matched.pattern.is_negative();
            }
        }
        false
    }

    fn list(&mut self, folder: &[String]) -> Option<&List<Patterns>> {
        if !self.lists.contains_key(folder) {
            let folder_path = workspace_absolute_path(&self.workspace_dir, folder);
            let source = folder_path.join(PVCS_IGNORE_FILE);
            // Like git, a .pvcsignore that's a symbolic link isn't followed, and one that can't be read has no patterns
            let list = match is_named_exactly(&folder_path, PVCS_IGNORE_FILE) {
                true => List::from_file(source, Some(self.workspace_dir.as_path()), false, &mut vec![], Patterns { support_precious: false }).ok().flatten(),
                false => None,
            };
            self.lists.insert(RepoPath::from(folder), list);
        }
        #[expect(clippy::indexing_slicing, reason = "the folder's list was put in above if it wasn't there")]
        let list = &self.lists[folder];
        list.as_ref()
    }
}

// Whether `folder` holds something named exactly `name`. Where file systems ignore case, opening `name` would also open
// an entry named the same in another case, so when something opens, the folder's listing says which it is.
fn is_named_exactly(folder: &Path, name: &str) -> bool {
    if std::fs::symlink_metadata(folder.join(name)).is_err() { return false; }
    let Ok(entries) = std::fs::read_dir(folder) else { return false; };
    entries.flatten().any(|entry| entry.file_name() == name)
}
