//! Small texts that the system keeps for one program: what the service `secrets` of `std/core/secrets.mos` asks for. [`docs/design/secrets.md`]
//! says where each system keeps them, and why.
//!
//! [`docs/design/secrets.md`]: https://github.com/jay3332/mosaic/blob/main/docs/design/secrets.md

mod fresh;
mod hidden;
#[cfg(not(target_family = "wasm"))]
mod sealed;
#[cfg(not(target_family = "wasm"))]
mod system;
#[cfg(not(target_family = "wasm"))]
mod vault;

use std::fmt;
use std::path::PathBuf;

#[cfg(not(target_family = "wasm"))]
pub use fresh::fresh;
pub use fresh::in_address;
pub use hidden::{HIDDEN, Kept, Secrets};
#[cfg(not(target_family = "wasm"))]
pub use sealed::{Problem as SealProblem, Seal, SealedFile};
#[cfg(not(target_family = "wasm"))]
pub use vault::{Place, Vault};

/// Whose secrets they are.
#[derive(Clone, Debug)]
pub struct Owner {
    /// The `id` of the app, such as `org.example.notes`. Another one has other secrets.
    pub id: String,
    /// What people call it, for systems that show them the list.
    pub name: String,
    /// The folder of the app, for systems that only encrypt.
    pub folder: PathBuf,
}

/// What a program wants with the text of a name.
#[derive(Clone, PartialEq, Eq)]
pub enum Ask {
    /// To have it. The answer is [`Told::Text`] or [`Told::Nothing`].
    Get,
    /// To keep this one in its place. The answer is [`Told::Done`].
    Set(String),
    /// To forget it. The answer is [`Told::Done`], also if there was none.
    Remove,
}

/// What became of it.
#[derive(Clone, PartialEq, Eq)]
pub enum Told {
    /// It is done.
    Done,
    /// The text.
    Text(String),
    /// There is no text with this name.
    Nothing,
    /// This system has no place for secrets.
    Unsupported,
    /// A person has to unlock the place, and can't be asked here.
    Locked,
    /// The person or the system said no.
    Refused,
    /// Anything else, for people. It never has the text in it.
    Failed(String),
}

// Neither shows a text, because what is written for whoever looks for a mistake ends in logs.

impl fmt::Debug for Ask {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Get => "Get",
            Self::Set(_) => "Set(•••)",
            Self::Remove => "Remove",
        })
    }
}

impl fmt::Debug for Told {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Done => f.write_str("Done"),
            Self::Text(_) => f.write_str("Text(•••)"),
            Self::Nothing => f.write_str("Nothing"),
            Self::Unsupported => f.write_str("Unsupported"),
            Self::Locked => f.write_str("Locked"),
            Self::Refused => f.write_str("Refused"),
            Self::Failed(why) => write!(f, "Failed({why:?})"),
        }
    }
}
