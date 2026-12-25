use std::path::Path;

pub const WIN_PROG_ID: &str = "GridCadeHTML";
pub const WIN_APP_NAME: &str = "GridCade";
pub const WIN_APP_DESC: &str = "GridCade Web Browser with Ghost-Shield AdBlock & Built-in Arcade";
pub const LINUX_DESKTOP_ID: &str = "pacbrowse.desktop";

pub fn format_windows_open_command(exe_path: &Path) -> String {
    format!("\"{}\" \"%1\"", exe_path.display())
}

pub fn format_linux_desktop_entry(exe_path: &Path, icon_path: &Path) -> String {
    let exe_str = exe_path.display().to_string();
    let exec_cmd = if exe_str.contains(' ') {
        format!("\"{}\" %u", exe_str.replace('"', "\\\""))
    } else {
        format!("{} %u", exe_str)
    };
    format!(
        "[Desktop Entry]\n\
Type=Application\n\
Name={WIN_APP_NAME}\n\
GenericName=Web Browser\n\
Comment=Blazing-fast web browser with Ghost-Shield AdBlock & Built-in Arcade\n\
Exec={exec_cmd}\n\
Icon={}\n\
Categories=Network;WebBrowser;\n\
MimeType=text/html;text/xml;application/xhtml+xml;x-scheme-handler/http;x-scheme-handler/https;\n\
StartupNotify=true\n\
StartupWMClass=pacbrowse\n\
Terminal=false\n",
        icon_path.display()
    )
}

pub fn parse_default_browser_prog_id(val: &str) -> bool {
    val.trim().eq_ignore_ascii_case(WIN_PROG_ID)
}

pub fn parse_linux_default_desktop(val: &str) -> bool {
    val.trim().eq_ignore_ascii_case(LINUX_DESKTOP_ID)
}

#[cfg(target_os = "windows")]
mod imp {
    use super::*;
    use std::os::windows::process::CommandExt;
    use std::process::Command;
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_DWORD, REG_OPTION_NON_VOLATILE, REG_SZ,
        REG_VALUE_TYPE, RegCloseKey, RegCreateKeyExW, RegOpenKeyExW, RegQueryValueExW,
        RegSetValueExW,
    };
    use windows::Win32::UI::Shell::{SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify};
    use windows::core::PCWSTR;

    const CREATE_NO_WINDOW: u32 = 0x08000000;

    fn to_wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn set_sz(subkey: &str, name: Option<&str>, value: &str) -> Result<(), String> {
        let subkey_w = to_wide(subkey);
        let name_w = name.map(to_wide);
        let val_w = to_wide(value);
        let val_bytes = unsafe {
            std::slice::from_raw_parts(val_w.as_ptr() as *const u8, val_w.len() * 2)
        };
        let mut hkey = HKEY::default();
        let status = unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(subkey_w.as_ptr()),
                Some(0),
                PCWSTR::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_WRITE,
                None,
                &mut hkey,
                None,
            )
        };
        if status != ERROR_SUCCESS {
            return Err(format!("RegCreateKeyExW({subkey}) failed: {}", status.0));
        }
        let name_ptr = match &name_w {
            Some(w) => PCWSTR(w.as_ptr()),
            None => PCWSTR::null(),
        };
        let set_status =
            unsafe { RegSetValueExW(hkey, name_ptr, Some(0), REG_SZ, Some(val_bytes)) };
        unsafe {
            let _ = RegCloseKey(hkey);
        }
        if set_status != ERROR_SUCCESS {
            return Err(format!("RegSetValueExW({subkey}) failed: {}", set_status.0));
        }
        Ok(())
    }

    fn set_dword(subkey: &str, name: &str, value: u32) -> Result<(), String> {
        let subkey_w = to_wide(subkey);
        let name_w = to_wide(name);
        let bytes = value.to_le_bytes();
        let mut hkey = HKEY::default();
        let status = unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(subkey_w.as_ptr()),
                Some(0),
                PCWSTR::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_WRITE,
                None,
                &mut hkey,
                None,
            )
        };
        if status != ERROR_SUCCESS {
            return Err(format!("RegCreateKeyExW({subkey}) failed: {}", status.0));
        }
        let set_status = unsafe {
            RegSetValueExW(
                hkey,
                PCWSTR(name_w.as_ptr()),
                Some(0),
                REG_DWORD,
                Some(&bytes),
            )
        };
        unsafe {
            let _ = RegCloseKey(hkey);
        }
        if set_status != ERROR_SUCCESS {
            return Err(format!("RegSetValueExW({subkey}) failed: {}", set_status.0));
        }
        Ok(())
    }

    fn query_sz(subkey: &str, name: &str) -> Option<String> {
        let subkey_w = to_wide(subkey);
        let name_w = to_wide(name);
        let mut hkey = HKEY::default();
        let status = unsafe {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(subkey_w.as_ptr()),
                Some(0),
                KEY_READ,
                &mut hkey,
            )
        };
        if status != ERROR_SUCCESS {
            return None;
        }
        let mut data_type = REG_VALUE_TYPE::default();
        let mut size: u32 = 0;
        let q1 = unsafe {
            RegQueryValueExW(
                hkey,
                PCWSTR(name_w.as_ptr()),
                None,
                Some(&mut data_type),
                None,
                Some(&mut size),
            )
        };
        if q1 != ERROR_SUCCESS || size == 0 || data_type != REG_SZ {
            unsafe {
                let _ = RegCloseKey(hkey);
            }
            return None;
        }
        let mut buf = vec![0u8; size as usize];
        let q2 = unsafe {
            RegQueryValueExW(
                hkey,
                PCWSTR(name_w.as_ptr()),
                None,
                Some(&mut data_type),
                Some(buf.as_mut_ptr()),
                Some(&mut size),
            )
        };
        unsafe {
            let _ = RegCloseKey(hkey);
        }
        if q2 != ERROR_SUCCESS {
            return None;
        }
        let u16_slice: Vec<u16> = buf
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .take_while(|&w| w != 0)
            .collect();
        String::from_utf16(&u16_slice).ok()
    }

    pub fn register_as_browser(exe_path: &Path) -> Result<(), String> {
        let exe_str = exe_path.display().to_string();
        let icon = format!("{exe_str},0");
        let open_cmd = format_windows_open_command(exe_path);
        let launch_cmd = format!("\"{exe_str}\"");

        // 1. Software\Classes\GridCadeHTML
        let prog_root = format!(r"Software\Classes\{WIN_PROG_ID}");
        set_sz(&prog_root, None, "GridCade HTML Document")?;
        set_sz(&prog_root, Some("URL Protocol"), "")?;
        set_sz(&prog_root, Some("FriendlyTypeName"), "GridCade HTML Document")?;
        set_sz(
            &format!(r"{prog_root}\Application"),
            Some("ApplicationName"),
            WIN_APP_NAME,
        )?;
        set_sz(
            &format!(r"{prog_root}\Application"),
            Some("ApplicationDescription"),
            WIN_APP_DESC,
        )?;
        set_sz(
            &format!(r"{prog_root}\Application"),
            Some("ApplicationIcon"),
            &icon,
        )?;
        set_sz(&format!(r"{prog_root}\DefaultIcon"), None, &icon)?;
        set_sz(&format!(r"{prog_root}\shell\open\command"), None, &open_cmd)?;

        // 2. Software\Clients\StartMenuInternet\GridCade
        let client_root = format!(r"Software\Clients\StartMenuInternet\{WIN_APP_NAME}");
        set_sz(&client_root, None, WIN_APP_NAME)?;
        let cap_root = format!(r"{client_root}\Capabilities");
        set_sz(&cap_root, Some("ApplicationName"), WIN_APP_NAME)?;
        set_sz(&cap_root, Some("ApplicationDescription"), WIN_APP_DESC)?;
        set_sz(&cap_root, Some("ApplicationIcon"), &icon)?;

        let file_assoc = format!(r"{cap_root}\FileAssociations");
        for ext in [".htm", ".html", ".shtml", ".xht", ".xhtml", ".webp", ".svg"] {
            set_sz(&file_assoc, Some(ext), WIN_PROG_ID)?;
        }

        set_sz(
            &format!(r"{cap_root}\Startmenu"),
            Some("StartMenuInternet"),
            WIN_APP_NAME,
        )?;

        let url_assoc = format!(r"{cap_root}\URLAssociations");
        for scheme in ["http", "https"] {
            set_sz(&url_assoc, Some(scheme), WIN_PROG_ID)?;
        }

        set_sz(&format!(r"{client_root}\DefaultIcon"), None, &icon)?;
        set_dword(&format!(r"{client_root}\InstallInfo"), "IconsVisible", 1)?;
        set_sz(
            &format!(r"{client_root}\shell\open\command"),
            None,
            &launch_cmd,
        )?;

        // 3. Software\RegisteredApplications
        set_sz(
            r"Software\RegisteredApplications",
            Some(WIN_APP_NAME),
            &format!(r"Software\Clients\StartMenuInternet\{WIN_APP_NAME}\Capabilities"),
        )?;

        // 4. App Paths
        let app_paths = r"Software\Microsoft\Windows\CurrentVersion\App Paths\pacbrowse.exe";
        set_sz(app_paths, None, &exe_str)?;
        if let Some(parent) = exe_path.parent() {
            set_sz(app_paths, Some("Path"), &parent.display().to_string())?;
        }

        unsafe {
            SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None);
        }
        Ok(())
    }

    pub fn is_default_browser() -> bool {
        if let Some(prog) = query_sz(
            r"Software\Microsoft\Windows\Shell\Associations\UrlAssociations\https\UserChoice",
            "ProgId",
        ) && parse_default_browser_prog_id(&prog)
        {
            return true;
        }
        if let Some(prog) = query_sz(
            r"Software\Microsoft\Windows\Shell\Associations\UrlAssociations\http\UserChoice",
            "ProgId",
        ) {
            return parse_default_browser_prog_id(&prog);
        }
        false
    }

    pub fn request_set_default_browser(exe_path: &Path) -> Result<String, String> {
        register_as_browser(exe_path)?;
        let arg = format!("ms-settings:defaultapps?registeredAppUser={WIN_APP_NAME}");
        Command::new("explorer.exe")
            .arg(&arg)
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| format!("Failed to open Windows Default Apps: {e}"))?;
        Ok("Opened Windows Default Apps — click 'Set default' next to GridCade.".to_string())
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use super::*;
    use std::fs;
    use std::path::PathBuf;
    use std::process::Command;

    fn applications_dir() -> Option<PathBuf> {
        if let Ok(xdg) = std::env::var("XDG_DATA_HOME")
            && !xdg.trim().is_empty()
        {
            return Some(PathBuf::from(xdg).join("applications"));
        }
        dirs::data_dir().map(|d| d.join("applications"))
    }

    pub fn register_as_browser(exe_path: &Path) -> Result<(), String> {
        let app_dir = applications_dir()
            .ok_or_else(|| "Could not determine XDG applications directory".to_string())?;
        fs::create_dir_all(&app_dir).map_err(|e| e.to_string())?;
        let icon_path = exe_path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join("icon.png");
        let entry = format_linux_desktop_entry(exe_path, &icon_path);
        let desktop_path = app_dir.join(LINUX_DESKTOP_ID);
        fs::write(&desktop_path, entry).map_err(|e| e.to_string())?;
        let _ = Command::new("update-desktop-database")
            .arg(&app_dir)
            .status();
        Ok(())
    }

    pub fn is_default_browser() -> bool {
        if let Ok(out) = Command::new("xdg-settings")
            .args(["get", "default-web-browser"])
            .output()
            && out.status.success()
        {
            let s = String::from_utf8_lossy(&out.stdout);
            if parse_linux_default_desktop(&s) {
                return true;
            }
        }
        if let Ok(out) = Command::new("xdg-mime")
            .args(["query", "default", "x-scheme-handler/https"])
            .output()
            && out.status.success()
        {
            let s = String::from_utf8_lossy(&out.stdout);
            return parse_linux_default_desktop(&s);
        }
        false
    }

    pub fn request_set_default_browser(exe_path: &Path) -> Result<String, String> {
        register_as_browser(exe_path)?;
        let s1 = Command::new("xdg-settings")
            .args(["set", "default-web-browser", LINUX_DESKTOP_ID])
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        let s2 = Command::new("xdg-mime")
            .args([
                "default",
                LINUX_DESKTOP_ID,
                "x-scheme-handler/http",
                "x-scheme-handler/https",
                "text/html",
                "application/xhtml+xml",
            ])
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if s1 || s2 || is_default_browser() {
            Ok("GridCade is now your default browser!".to_string())
        } else {
            Ok("Registered GridCade. Select GridCade in your desktop's Default Applications settings.".to_string())
        }
    }
}

#[cfg(not(any(target_os = "windows", target_os = "linux")))]
mod imp {
    use super::*;

    pub fn register_as_browser(_exe_path: &Path) -> Result<(), String> {
        Ok(())
    }

    pub fn is_default_browser() -> bool {
        false
    }

    pub fn request_set_default_browser(_exe_path: &Path) -> Result<String, String> {
        Ok("Set GridCade as your default browser in your operating system settings.".to_string())
    }
}

pub fn register_as_browser(exe_path: &Path) -> Result<(), String> {
    imp::register_as_browser(exe_path)
}

pub fn is_default_browser() -> bool {
    imp::is_default_browser()
}

pub fn request_set_default_browser(exe_path: &Path) -> Result<String, String> {
    imp::request_set_default_browser(exe_path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_windows_open_command() {
        let p = Path::new(r"C:\Users\Test\AppData\Local\PacBrowse\pacbrowse.exe");
        assert_eq!(
            format_windows_open_command(p),
            r#""C:\Users\Test\AppData\Local\PacBrowse\pacbrowse.exe" "%1""#
        );
    }

    #[test]
    fn test_linux_desktop_entry_plain_and_spaces() {
        let exe = Path::new("/home/user/.local/share/PacBrowse/pacbrowse");
        let icon = Path::new("/home/user/.local/share/PacBrowse/icon.png");
        let entry = format_linux_desktop_entry(exe, icon);
        assert!(entry.contains("Name=GridCade"));
        assert!(entry.contains("Exec=/home/user/.local/share/PacBrowse/pacbrowse %u"));
        assert!(entry.contains(
            "MimeType=text/html;text/xml;application/xhtml+xml;x-scheme-handler/http;x-scheme-handler/https;"
        ));
        assert!(entry.contains("Categories=Network;WebBrowser;"));
        assert!(entry.contains("StartupWMClass=pacbrowse"));

        let spaced = Path::new("/home/my user/PacBrowse/pacbrowse");
        let entry2 = format_linux_desktop_entry(spaced, icon);
        assert!(entry2.contains("Exec=\"/home/my user/PacBrowse/pacbrowse\" %u"));
    }

    #[test]
    fn test_parse_default_ids() {
        assert!(parse_default_browser_prog_id("GridCadeHTML"));
        assert!(parse_default_browser_prog_id("  gridcadehtml \r\n"));
        assert!(!parse_default_browser_prog_id("ChromeHTML"));
        assert!(!parse_default_browser_prog_id(""));

        assert!(parse_linux_default_desktop("pacbrowse.desktop"));
        assert!(parse_linux_default_desktop("  PacBrowse.desktop\n"));
        assert!(!parse_linux_default_desktop("firefox.desktop"));
    }
}
