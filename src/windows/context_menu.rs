use anyhow::Result;
use std::env;

/// Registry path used for the directory-background right-click entry.
const DIRECTORY_BG_PATH: &str = r"Software\Classes\Directory\Background\shell\Rubix";
/// Registry path used for the arbitrary-file right-click entry.
const FILE_PATH: &str = r"Software\Classes\*\shell\Rubix";

/// Legacy registry paths from before the rename to "Rubix".
const LEGACY_DIRECTORY_BG_PATH: &str = r"Software\Classes\Directory\Background\shell\YTDownloader";
const LEGACY_FILE_PATH: &str = r"Software\Classes\*\shell\YTDownloader";

/// Build the command string the OS will launch for a context-menu click.
fn build_command(exe: &str, shell_var: &str) -> String {
    let escaped = exe.replace('%', "%%");
    format!("\"{}\" --from-context \"{}\"", escaped, shell_var)
}

/// Register the context-menu entry for one specific registry path.
#[cfg(windows)]
fn register_path(hkcu: &winreg::RegKey, path: &str) -> Result<()> {
    let (key, _) = hkcu.create_subkey(path)?;
    key.set_value("", &"Rubix")?;

    let exe_path = env::current_exe()?;
    let exe_path_str = exe_path.to_string_lossy();
    key.set_value("Icon", &exe_path_str.as_ref())?;
    let shell_var = if path == DIRECTORY_BG_PATH { "%V" } else { "%1" };
    let command = build_command(&exe_path_str, shell_var);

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
    // Clean up legacy entries from before the rename
    let _ = hkcu.delete_subkey_all(LEGACY_DIRECTORY_BG_PATH);
    let _ = hkcu.delete_subkey_all(LEGACY_FILE_PATH);
    register_path(&hkcu, DIRECTORY_BG_PATH)?;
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
    let _ = hkcu.delete_subkey_all(DIRECTORY_BG_PATH);
    let _ = hkcu.delete_subkey_all(FILE_PATH);
    // Also remove legacy entries from before the rename
    let _ = hkcu.delete_subkey_all(LEGACY_DIRECTORY_BG_PATH);
    let _ = hkcu.delete_subkey_all(LEGACY_FILE_PATH);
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
    fn build_command_directory_uses_percent_v() {
        let cmd = build_command(r"C:\Program Files\Rubix\yt-downloader.exe", "%V");
        assert_eq!(
            cmd,
            r#""C:\Program Files\Rubix\yt-downloader.exe" --from-context "%V""#
        );
    }

    #[test]
    fn build_command_file_uses_percent_1() {
        let cmd = build_command(r"C:\Program Files\Rubix\yt-downloader.exe", "%1");
        assert_eq!(
            cmd,
            r#""C:\Program Files\Rubix\yt-downloader.exe" --from-context "%1""#
        );
    }

    #[test]
    fn build_command_escapes_percent() {
        let cmd = build_command(r"C:\100%\app.exe", "%V");
        assert_eq!(
            cmd,
            r#""C:\100%%\app.exe" --from-context "%V""#
        );
        assert!(cmd.contains("%%"), "% must be escaped as %%");
    }

    #[test]
    fn build_command_preserves_shell_variable() {
        let cmd_dir = build_command("app.exe", "%V");
        assert!(
            cmd_dir.ends_with("\"%V\""),
            "directory command must end with %V"
        );
        let cmd_file = build_command("app.exe", "%1");
        assert!(
            cmd_file.ends_with("\"%1\""),
            "file command must end with %1"
        );
    }

    #[test]
    fn icon_registry_uses_exe_path() {
        let src = std::fs::read_to_string(file!()).unwrap();
        assert!(
            src.contains(r#"set_value("Icon", &exe_path_str.as_ref())"#),
            "Icon registry value should be set to the exe path"
        );
    }
}
