use anyhow::Result;
use std::env;

#[cfg(windows)]
pub fn register_context_menu() -> Result<()> {
    use winreg::enums::*;
    use winreg::RegKey;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let path = r#"Software\Classes\Directory\Background\shell\YTDownloader"#;

    let (key, _) = hkcu.create_subkey(path)?;
    key.set_value("", &"YT Downloader")?;

    let exe_path = env::current_exe()?;
    let exe_path_str = exe_path.to_string_lossy();

    let command_path = format!(r#"{}\command"#, path);
    let (cmd_key, _) = hkcu.create_subkey(&command_path)?;

    let command = format!("\"{}\" --from-context \"%V\"", exe_path_str);
    cmd_key.set_value("", &command)?;

    Ok(())
}

#[cfg(not(windows))]
pub fn register_context_menu() -> Result<()> {
    Ok(())
}

#[cfg(windows)]
pub fn unregister_context_menu() -> Result<()> {
    use winreg::enums::*;
    use winreg::RegKey;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let path = r#"Software\Classes\Directory\Background\shell\YTDownloader"#;

    let _ = hkcu.delete_subkey_all(path);
    Ok(())
}

#[cfg(not(windows))]
pub fn unregister_context_menu() -> Result<()> {
    Ok(())
}

#[cfg(windows)]
pub fn is_registered() -> bool {
    use winreg::enums::*;
    use winreg::RegKey;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let path = r#"Software\Classes\Directory\Background\shell\YTDownloader"#;
    hkcu.open_subkey(path).is_ok()
}

#[cfg(not(windows))]
pub fn is_registered() -> bool {
    false
}
