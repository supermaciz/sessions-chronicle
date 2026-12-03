use std::ffi::OsString;
use std::fs;
use std::path::PathBuf;

use super::is_flatpak;

pub struct SkillCommandContext {
    pub is_flatpak: bool,
    pub app_id: String,
    pub path_binary: Option<PathBuf>,
    pub current_exe: Option<PathBuf>,
}

impl SkillCommandContext {
    pub fn detect(app_id: &str) -> Self {
        Self {
            is_flatpak: is_flatpak(),
            app_id: app_id.into(),
            path_binary: path_binary_in(std::env::var_os("PATH")),
            current_exe: std::env::current_exe().and_then(fs::canonicalize).ok(),
        }
    }
}

pub fn path_binary_in(path_var: Option<OsString>) -> Option<PathBuf> {
    let path_var = path_var?;
    let cwd = std::env::current_dir().ok()?;
    let binary = which::which_in("sessions-chronicle", Some(path_var), cwd).ok()?;
    fs::canonicalize(binary).ok()
}

pub fn skill_command(name: &str, ctx: &SkillCommandContext) -> String {
    if ctx.is_flatpak {
        return format!("flatpak run {} --print-skill {name}", ctx.app_id);
    }
    let binary = match (&ctx.path_binary, &ctx.current_exe) {
        (Some(path), Some(exe)) if path == exe => "sessions-chronicle".to_string(),
        (_, Some(exe)) => shell_quote(&exe.to_string_lossy()),
        (_, None) => "sessions-chronicle".to_string(),
    };
    format!("{binary} --print-skill {name}")
}

fn shell_quote(path: &str) -> String {
    if !path.is_empty()
        && path
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "_@%+=:,./-".contains(c))
    {
        path.to_string()
    } else {
        format!("'{}'", path.replace('\'', "'\\''"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    fn ctx(
        flatpak: bool,
        app_id: &str,
        on_path: Option<&str>,
        exe: Option<&str>,
    ) -> SkillCommandContext {
        SkillCommandContext {
            is_flatpak: flatpak,
            app_id: app_id.into(),
            path_binary: on_path.map(PathBuf::from),
            current_exe: exe.map(PathBuf::from),
        }
    }

    #[test]
    fn flatpak_stable_uses_flatpak_run() {
        assert_eq!(
            skill_command(
                "query-sessions",
                &ctx(
                    true,
                    "dev.maciz.sessionschronicle",
                    None,
                    Some("/app/bin/sessions-chronicle")
                )
            ),
            "flatpak run dev.maciz.sessionschronicle --print-skill query-sessions"
        );
    }
    #[test]
    fn flatpak_devel_uses_devel_app_id() {
        assert_eq!(
            skill_command(
                "query-sessions",
                &ctx(true, "dev.maciz.sessionschronicle.Devel", None, None)
            ),
            "flatpak run dev.maciz.sessionschronicle.Devel --print-skill query-sessions"
        );
    }
    #[test]
    fn native_on_path_uses_bare_name() {
        let c = ctx(
            false,
            "x",
            Some("/usr/bin/sessions-chronicle"),
            Some("/usr/bin/sessions-chronicle"),
        );
        assert_eq!(
            skill_command("query-sessions", &c),
            "sessions-chronicle --print-skill query-sessions"
        );
    }
    #[test]
    fn native_off_path_uses_absolute_exe() {
        let c = ctx(
            false,
            "x",
            None,
            Some("/home/u/src/builddir/src/sessions-chronicle"),
        );
        assert_eq!(
            skill_command("query-sessions", &c),
            "/home/u/src/builddir/src/sessions-chronicle --print-skill query-sessions"
        );
    }
    #[test]
    fn native_path_resolving_elsewhere_uses_absolute_exe() {
        let c = ctx(
            false,
            "x",
            Some("/usr/bin/sessions-chronicle"),
            Some("/home/u/.local/bin/sessions-chronicle"),
        );
        assert_eq!(
            skill_command("query-sessions", &c),
            "/home/u/.local/bin/sessions-chronicle --print-skill query-sessions"
        );
    }
    #[test]
    fn native_without_any_exe_falls_back_to_bare_name() {
        assert_eq!(
            skill_command("query-sessions", &ctx(false, "x", None, None)),
            "sessions-chronicle --print-skill query-sessions"
        );
    }
    #[test]
    fn quoted_paths_round_trip_through_sh_as_one_argument() {
        for path in [
            "/tmp/my dir/sessions-chronicle",
            "/tmp/it's/sessions-chronicle",
            "/tmp/$HOME;rm -rf x/sessions-chronicle",
            "/tmp/a&b<c>`id`\"q\"/s-c",
        ] {
            let quoted = shell_quote(path);
            let out = std::process::Command::new("sh")
                .arg("-c")
                .arg(format!("printf '%s\\0' {quoted}"))
                .output()
                .unwrap();
            assert_eq!(
                out.stdout,
                format!("{path}\0").into_bytes(),
                "path {path:?} quoted as {quoted}"
            );
        }
        assert_eq!(
            shell_quote("/usr/bin/sessions-chronicle"),
            "/usr/bin/sessions-chronicle"
        );
    }
    #[test]
    fn path_binary_in_resolves_symlink_to_target() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let temp = tempfile::tempdir().unwrap();
        let real_dir = temp.path().join("real");
        let bin_dir = temp.path().join("bin");
        fs::create_dir(&real_dir).unwrap();
        fs::create_dir(&bin_dir).unwrap();
        let real_file = real_dir.join("sessions-chronicle");
        fs::write(&real_file, "").unwrap();
        fs::set_permissions(&real_file, fs::Permissions::from_mode(0o755)).unwrap();
        symlink(
            "../real/sessions-chronicle",
            bin_dir.join("sessions-chronicle"),
        )
        .unwrap();
        assert_eq!(
            path_binary_in(Some(bin_dir.into())),
            Some(fs::canonicalize(real_file).unwrap())
        );
    }
    #[test]
    fn path_binary_in_returns_none_when_missing() {
        let empty = tempfile::tempdir().unwrap();
        assert_eq!(path_binary_in(Some(empty.path().into())), None);
        assert_eq!(path_binary_in(None), None);
    }
}
