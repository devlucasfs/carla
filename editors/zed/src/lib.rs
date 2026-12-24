//! Tells Zed how to start `carla lsp`. The server is in the compiler (`src/lsp`).

use zed_extension_api::{
    self as zed, settings::LspSettings, Command, LanguageServerId, Os, Result, Worktree,
};

struct Carla;

impl zed::Extension for Carla {
    fn new() -> Self {
        Self
    }

    /// In this order: `lsp.carla-lsp.binary.path` of the settings, the `PATH` and `~/.carla/bin`.
    fn language_server_command(&mut self, id: &LanguageServerId, worktree: &Worktree) -> Result<Command> {
        let binary = LspSettings::for_worktree(id.as_ref(), worktree).ok().and_then(|s| s.binary);
        let (path, args) = binary.map_or((None, None), |b| (b.path, b.arguments));

        let mut env = worktree.shell_env();
        let var = |env: &[(String, String)], name: &str| {
            env.iter().find(|(k, _)| k == name).map(|(_, v)| v.clone()).filter(|v| !v.is_empty())
        };
        let home = var(&env, "HOME")
            .or_else(|| var(&env, "USERPROFILE"))
            .ok_or("can't find the home folder, where Carla is installed")?;
        let bin = format!("{home}/.carla/bin");

        let command = path
            .or_else(|| worktree.which("carla"))
            .unwrap_or_else(|| format!("{bin}/carla"));

        // the compiler needs its libraries, and Zed may not have been opened from a terminal
        let (name, separator) = match zed::current_platform().0 {
            Os::Windows => ("PATH", ";"),
            Os::Mac => ("DYLD_LIBRARY_PATH", ":"),
            Os::Linux => ("LD_LIBRARY_PATH", ":"),
        };
        let value = match var(&env, name) {
            Some(old) => format!("{bin}{separator}{old}"),
            None => bin,
        };
        env.retain(|(k, _)| k != name);
        env.push((name.into(), value));

        Ok(Command { command, args: args.unwrap_or_else(|| vec!["lsp".into()]), env })
    }
}

zed::register_extension!(Carla);
