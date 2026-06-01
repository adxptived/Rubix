use anyhow::Result;
use std::env;

/// Registry path used for the directory-background right-click entry.
const DIRECTORY_BG_PATH: &str = r"Software\Classes\Directory\Background\shell\Rubix";
/// Registry path used for the arbitrary-file right-click entry.
const FILE_PATH: &str = r"Software\Classes\*\shell\Rubix";

/// Build the command string the OS will launch for a context-menu click.
fn build_command(exe: &str) -> String {
    let escaped = exe.replace('%', "%%");
    format!("\"{}\" --from-context \"%V\"", escaped)
}

/// Register the context-menu entry for one specific registry path.
#[cfg(windows)]
fn register_path(hkcu: &winreg::RegKey, path: &str) -> Result<()> {
    let (key, _) = hkcu.create_subkey(path)?;
    key.set_value("", &"Rubix")?;

    let exe_path = env::current_exe()?;
    let exe_path_str = exe_path.to_string_lossy();
    key.set_value("Icon", &format!("{},1", exe_path_str.as_ref()))?;
    let command = build_command(&exe_path_str);

    let command_path = format!(r"{}\command", path);
    let (cmd_key, _) = hkcu.create_subkey(&command_path)?;
    cmd_key.set_value("", &command)?;
    Ok(())
}
#[cfg(windows)]
pub fn register_context_menu() -> Result<()> {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    register_path(&hkcu, DIRECTORY_BG_PATH)?;
    // Also register for arbitrary files so the user can drop a
    // single .txt / .url / .webloc into the queue from Explorer.
    register_path(&hkcu, FILE_PATH)?;
    Ok(())
}

#[cfg(not(windows))]
pub fn register_context_menu() -> Result<()> {
    Ok(())
}

#[cfg(windows)]
pub fn unregister_context_menu() -> Result<()> {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    // Clean both keys so a previous install does not leave a
    // stale "Rubix" entry under arbitrary files.
    let _ = hkcu.delete_subkey_all(DIRECTORY_BG_PATH);
    let _ = hkcu.delete_subkey_all(FILE_PATH);
    Ok(())
}

#[cfg(not(windows))]
pub fn unregister_context_menu() -> Result<()> {
    Ok(())
}

#[cfg(windows)]
pub fn is_registered() -> bool {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    hkcu.open_subkey(DIRECTORY_BG_PATH).is_ok()
        || hkcu.open_subkey(FILE_PATH).is_ok()
}

#[cfg(not(windows))]
pub fn is_registered() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_command_normal_path() {
        let cmd = build_command(r"C:\Program Files\Rubix\yt-downloader.exe");
        assert_eq!(
            cmd,
            r#""C:\Program Files\Rubix\yt-downloader.exe" --from-context "%V""#
        );
    }

    #[test]
    fn build_command_escapes_percent() {
        let cmd = build_command(r"C:\100%\app.exe");
        assert_eq!(
            cmd,
            r#""C:\100%%\app.exe" --from-context "%V""#
        );
        assert!(cmd.contains("%%"), "% must be escaped as %%");
    }

    #[test]
    fn build_command_preserves_v_variable() {
        let cmd = build_command("app.exe");
        assert!(
            cmd.ends_with("\"%V\""),
            "command must end with %V for shell expansion"
        );
    }

    #[test]
    fn icon_registry_uses_resource_id_1() {
        let src = std::fs::read_to_string(file!()).unwrap();
        assert!(
            src.contains(r#""{},1""#),
            "Icon registry value must use resource ID 1 (winresource default)"
        );
    }
}
