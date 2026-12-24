//! Tells Zed how to start the Mosaic language server.

use zed_extension_api::settings::LspSettings;
use zed_extension_api::{self as zed, Command, LanguageServerId, Result, Worktree};

struct Mosaic;

impl zed::Extension for Mosaic {
    fn new() -> Self {
        Self
    }

    /// `lsp.mosaic.binary` in the settings, or else the `mosaic` in `PATH`.
    fn language_server_command(
        &mut self,
        id: &LanguageServerId,
        worktree: &Worktree,
    ) -> Result<Command> {
        let binary = LspSettings::for_worktree(id.as_ref(), worktree)?.binary;
        let (path, arguments) = binary.map_or((None, None), |b| (b.path, b.arguments));
        let command = path.or_else(|| worktree.which("mosaic")).ok_or(
            "There is no program called mosaic. Install it, or set lsp.mosaic.binary.path in the settings.",
        )?;
        Ok(Command {
            command,
            args: arguments.unwrap_or_else(|| vec!["lsp".into()]),
            env: worktree.shell_env(),
        })
    }
}

zed::register_extension!(Mosaic);
