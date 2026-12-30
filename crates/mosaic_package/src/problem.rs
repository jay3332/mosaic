//! Why a version isn't there.

use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::version::Version;

/// Why there are no files of a version.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Problem {
    /// The repository has only these versions.
    NoTag(Arc<[Version]>),
    /// Two tags for the version name different commits.
    TwoTags(String, String),
    /// They would have to be fetched, but that isn't wanted.
    Offline,
    /// They would have to be fetched, but this went wrong with too many others already.
    NotTried,
    /// `git` isn't installed.
    NoGit,
    /// `git` failed and says this.
    Git(String),
    /// The files of a list can't be fetched, or aren't what they should be, because of this.
    Files(String),
    /// The repository can't be used, because of this.
    Refused(String),
    /// The commit in `mosaic.lock` isn't there any more.
    CommitGone(String),
    /// The files don't have the hash in `mosaic.lock`, but this one.
    Changed(String),
    /// The system has no folder for the cache, and nobody has named one.
    NoPlace,
    /// The cache can't be used.
    Cache(PathBuf, String),
}

impl Problem {
    pub(crate) fn cache(place: &Path, error: &io::Error) -> Self {
        Self::Cache(place.to_owned(), error.to_string())
    }
}

/// As a sentence about a repository.
impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoTag(versions) if versions.is_empty() => {
                write!(f, "it has no tags such as `v1.0.0`, which name versions")
            }
            Self::NoTag(versions) => {
                let last: Vec<String> = versions
                    .iter()
                    .rev()
                    .take(5)
                    .map(Version::to_string)
                    .collect();
                write!(f, "it doesn't have this version, but {}", last.join(", "))
            }
            Self::TwoTags(a, b) => write!(f, "its tags `{a}` and `{b}` name different commits"),
            Self::Offline => write!(
                f,
                "it isn't in the cache, and nothing is fetched while offline"
            ),
            Self::NotTried => write!(f, "nobody asked for it, because too many others failed"),
            Self::NoGit => write!(f, "`git` isn't installed"),
            Self::Git(message) => write!(f, "`git` says: {message}"),
            Self::Files(why) => write!(f, "{why}"),
            Self::Refused(why) => write!(f, "it can't be used: {why}"),
            Self::CommitGone(commit) => write!(f, "it doesn't have the commit {commit} any more"),
            Self::Changed(found) => write!(f, "its files have the hash {found} now"),
            Self::NoPlace => write!(
                f,
                "there is no place for its files, and `MOSAIC_CACHE` can name one"
            ),
            Self::Cache(place, message) => {
                write!(f, "`{}` can't be used: {message}", place.display())
            }
        }
    }
}

impl std::error::Error for Problem {}
