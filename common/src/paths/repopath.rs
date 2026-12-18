//! [`RepoPath`], a path in a repository or workspace, as the names it's made of.

use std::{borrow::Borrow, fmt, ops::Deref};

use serde::{Deserialize, Serialize};
use toasty::{
    codegen_support::{core as toasty_core, index::IndexableField},
    schema::{Field, Load},
    stmt::{Assign, Assignment, Expr, IntoExpr, List, Path as ToastyPath, Type, Value},
};

/// A path in a repository or workspace: the names of the folders it's in, outermost first, then its own name. The
/// workspace folder, the root, is the path with no names. A boundary between two names is a folder separator on every
/// system.
///
/// Paths stay as names everywhere in PolymerVCS. They're joined into a string only to be shown, to be matched by
/// ignore and lock rules (which are written as `/`-separated patterns), and to be stored: the database keeps each
/// one as its names joined by `/` in a text column, so it can be a key, part of one, or indexed, which the
/// database can't do with a list of names.
///
/// That joining can be undone only while no name holds a `/`. Every name a commit or a pending file can have is checked
/// by [`component()`](super::component()), which refuses them, and names from disk can't hold one.
#[derive(Clone, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct RepoPath(Vec<String>);

impl RepoPath {
    /// The workspace folder: the path with no names.
    #[must_use]
    pub fn root() -> Self {
        RepoPath(Vec::new())
    }

    #[must_use]
    pub fn new(names: Vec<String>) -> Self {
        RepoPath(names)
    }

    /// The path that `path` names with `/` between names, as [`to_slash()`](Self::to_slash) writes it: `""` is the
    /// root. Only for paths that were written that way, like ones a person typed, or a rule matched.
    pub fn from_slash(path: &str) -> Self {
        match path.is_empty() {
            true => Self::root(),
            false => RepoPath(path.split('/').map(str::to_owned).collect()),
        }
    }

    /// The names joined by `/`, which is how a path is shown, matched by ignore and lock rules, and stored.
    #[must_use]
    pub fn to_slash(&self) -> String {
        self.0.join("/")
    }

    #[must_use]
    pub fn names(&self) -> &[String] {
        &self.0
    }

    #[must_use]
    pub fn into_names(self) -> Vec<String> {
        self.0
    }

    #[must_use]
    pub fn is_root(&self) -> bool {
        self.0.is_empty()
    }

    /// Its own name: the last one. The root has none.
    pub fn name(&self) -> Option<&str> {
        self.0.last().map(String::as_str)
    }

    /// The folder it's in. The root is in none.
    #[must_use]
    pub fn parent(&self) -> Option<&[String]> {
        self.0.split_last().map(|(_, parent)| parent)
    }

    /// The path of `name` in this folder.
    #[must_use]
    pub fn join(&self, name: impl Into<String>) -> RepoPath {
        let mut path = self.clone();
        path.push(name);
        path
    }

    pub fn push(&mut self, name: impl Into<String>) {
        self.0.push(name.into());
    }

    /// The folders it's in, innermost first, not including the root.
    pub fn parent_paths(&self) -> impl Iterator<Item = &[String]> {
        parent_paths(&self.0)
    }

    /// Whether it's `folder`, or in it at any depth.
    #[must_use]
    pub fn is_at_or_under(&self, folder: &[String]) -> bool {
        self.0.starts_with(folder)
    }

    /// Whether it's in `folder` at any depth, and isn't `folder` itself.
    #[must_use]
    pub fn is_under(&self, folder: &[String]) -> bool {
        self.0.len() > folder.len() && self.0.starts_with(folder)
    }

    /// This path, with `from` (a folder it's at or under) replaced by `to`, as when that folder is renamed or moved.
    #[must_use]
    pub fn moved(&self, from: &[String], to: &[String]) -> RepoPath {
        debug_assert!(self.is_at_or_under(from), "{self:?} isn't under {from:?}");
        RepoPath(to.iter().chain(self.0.iter().skip(from.len())).cloned().collect())
    }

    /// This path with its own name replaced by `name`. The root has no name to replace, so stays as it is.
    #[must_use]
    pub fn with_name(&self, name: impl Into<String>) -> RepoPath {
        match self.parent() {
            Some(parent) => RepoPath(parent.to_vec()).join(name),
            None => self.clone(),
        }
    }
}

/// The folders `path` is in, innermost first, not including the root.
pub fn parent_paths(path: &[String]) -> impl Iterator<Item = &[String]> {
    std::iter::successors(path.split_last().map(|(_, parent)| parent), |path| path.split_last().map(|(_, parent)| parent))
        .filter(|parent| !parent.is_empty())
}

impl Deref for RepoPath {
    type Target = [String];

    fn deref(&self) -> &[String] {
        &self.0
    }
}

// `Hash`, `Eq` and `Ord` are derived from the names alone, which hash and compare as the slice does, so maps and sets
// keyed by `RepoPath` can be looked up by a `&[String]`, like a folder from `parent_paths()`.
impl Borrow<[String]> for RepoPath {
    fn borrow(&self) -> &[String] {
        &self.0
    }
}

impl From<Vec<String>> for RepoPath {
    fn from(names: Vec<String>) -> Self {
        RepoPath(names)
    }
}

impl From<&[String]> for RepoPath {
    fn from(names: &[String]) -> Self {
        RepoPath(names.to_vec())
    }
}

impl<S: Into<String>> FromIterator<S> for RepoPath {
    fn from_iter<I: IntoIterator<Item = S>>(names: I) -> Self {
        RepoPath(names.into_iter().map(Into::into).collect())
    }
}

impl<'a> IntoIterator for &'a RepoPath {
    type Item = &'a String;
    type IntoIter = std::slice::Iter<'a, String>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

/// Shown with `/` between names, as [`to_slash()`](RepoPath::to_slash) writes it.
impl fmt::Display for RepoPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_slash())
    }
}

/// Shown as the quoted [`to_slash()`](RepoPath::to_slash) string, so messages that name a path with `{:?}` read as
/// they would for the path written out.
impl fmt::Debug for RepoPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&self.to_slash(), f)
    }
}

impl PartialEq<[String]> for RepoPath {
    fn eq(&self, other: &[String]) -> bool {
        self.0 == other
    }
}

impl PartialEq<&[String]> for RepoPath {
    fn eq(&self, other: &&[String]) -> bool {
        self.0 == *other
    }
}

impl PartialEq<RepoPath> for [String] {
    fn eq(&self, other: &RepoPath) -> bool {
        self == other.0
    }
}

impl PartialEq<RepoPath> for &[String] {
    fn eq(&self, other: &RepoPath) -> bool {
        *self == other.0
    }
}

/// Equal to its [`to_slash`](RepoPath::to_slash) form, compared without building it: `"a/b"` is `["a", "b"]`, and `""`
/// is the root. No name of a path holds a `/`, so each path has one slash form and each slash form is one path.
impl PartialEq<str> for RepoPath {
    fn eq(&self, other: &str) -> bool {
        match other {
            "" => self.0.is_empty(),
            other => self.0.iter().map(String::as_str).eq(other.split('/')),
        }
    }
}

impl PartialEq<&str> for RepoPath {
    fn eq(&self, other: &&str) -> bool {
        *self == **other
    }
}

impl PartialEq<RepoPath> for str {
    fn eq(&self, other: &RepoPath) -> bool {
        *other == *self
    }
}

impl PartialEq<RepoPath> for &str {
    fn eq(&self, other: &RepoPath) -> bool {
        *other == **self
    }
}

// Stored by toasty as a text column holding `to_slash()`, as the type docs explain. These follow what toasty implements
// for its own scalars, like `String`. `IndexableField` (which lets it be indexed and be a key) comes from
// `toasty::codegen_support`, which isn't part of toasty's documented API, so a toasty upgrade may need these changed.

impl Load for RepoPath {
    type Output = Self;

    fn ty() -> Type {
        Type::String
    }

    fn load(value: Value) -> Result<Self, toasty::Error> {
        match value {
            Value::String(path) => Ok(RepoPath::from_slash(&path)),
            _ => Err(toasty::Error::type_conversion(value, "RepoPath")),
        }
    }

    fn reload(target: &mut Self, value: Value) -> Result<(), toasty::Error> {
        *target = Self::load(value)?;
        Ok(())
    }
}

impl Field for RepoPath {
    type ExprTarget = Self;
    type Path<Origin> = ToastyPath<Origin, Self>;
    type ListPath<Origin> = ToastyPath<Origin, List<Self>>;
    type Update<'a> = ();
    type Inner = Self;

    fn new_path<Origin>(path: ToastyPath<Origin, Self>) -> Self::Path<Origin> {
        path
    }

    fn new_list_path<Origin>(path: ToastyPath<Origin, List<Self>>) -> Self::ListPath<Origin> {
        path
    }

    fn new_update<'a>(_assignments: &'a mut toasty_core::stmt::Assignments, _projection: toasty_core::stmt::Projection) -> Self::Update<'a> {}

    fn key_constraint<Origin>(&self, target: ToastyPath<Origin, Self>) -> Expr<bool> {
        target.eq(self)
    }
}

impl IndexableField for RepoPath {}

fn slash_expr(path: String) -> Expr<RepoPath> {
    Expr::from_untyped(toasty_core::stmt::Expr::Value(Value::String(path)))
}

// `&RepoPath` is covered by toasty's own `impl<T: IntoExpr<T>> IntoExpr<T> for &T`
impl IntoExpr<RepoPath> for RepoPath {
    fn into_expr(self) -> Expr<RepoPath> {
        slash_expr(self.to_slash())
    }

    fn by_ref(&self) -> Expr<RepoPath> {
        slash_expr(self.to_slash())
    }
}

impl IntoExpr<RepoPath> for &[String] {
    fn into_expr(self) -> Expr<RepoPath> {
        self.by_ref()
    }

    fn by_ref(&self) -> Expr<RepoPath> {
        slash_expr(self.join("/"))
    }
}

impl Assign<RepoPath> for RepoPath {
    fn into_assignment(self) -> Assignment<RepoPath> {
        toasty::stmt::set(self)
    }
}


#[cfg(feature = "non-wasm")]
mod os {
    use std::path::{Component, Path};

    use super::RepoPath;

    impl RepoPath {
        /// The path of `relative_path`, a path relative to the workspace folder. Each of its parts must be a name: one
        /// that isn't (like `..`, or a drive on Windows) or isn't valid UTF-8 is an error.
        pub fn from_relative(relative_path: &Path) -> Result<RepoPath, anyhow::Error> {
            relative_path.components().map(|component| match component {
                Component::Normal(name) => name.to_str().map(str::to_owned).ok_or_else(|| anyhow::anyhow!("{} isn't valid UTF-8", relative_path.display())),
                _ => Err(anyhow::anyhow!("{} isn't a path in the workspace", relative_path.display())),
            }).collect::<Result<Vec<_>, _>>().map(RepoPath)
        }
    }
}

#[cfg(test)]
#[path = "../../../test/common/unit/paths/repopath.rs"]
mod tests;
