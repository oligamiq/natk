//! Thin Zed adapter. The installed server executes in the selected worktree.
use zed_extension_api as zed;
struct Natk;
impl zed::Extension for Natk {
    fn new() -> Self {
        Self
    }
    fn language_server_command(
        &mut self,
        _id: &zed::LanguageServerId,
        worktree: &zed::Worktree,
    ) -> zed::Result<zed::Command> {
        let command = worktree.which("natk-lsp").ok_or_else(|| {
            "natk-lsp not found in worktree PATH; install tooling/natk-lsp first".to_string()
        })?;
        Ok(zed::Command {
            command,
            args: vec![],
            env: worktree.shell_env(),
        })
    }
}
zed::register_extension!(Natk);
