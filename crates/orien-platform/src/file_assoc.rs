pub const SUPPORTED_AUDIO_EXTENSIONS: &[&str] = &[
    ".flac", ".mp3", ".m4a", ".alac", ".wav", ".ogg", ".opus", ".aac", ".aiff", ".aif", ".wv",
    ".m3u", ".m3u8",
];

pub fn format_open_command(exe_path: &std::path::Path) -> String {
    format!("\"{}\" \"%1\"", exe_path.display())
}

#[cfg(target_os = "windows")]
mod imp {
    use super::{SUPPORTED_AUDIO_EXTENSIONS, format_open_command};
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_OPTION_NON_VOLATILE, REG_SZ, RegCloseKey,
        RegCreateKeyExW, RegDeleteTreeW, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW,
    };
    use windows::Win32::UI::Shell::{SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify};
    use windows::core::HSTRING;

    const PROG_ID: &str = "Orien.AudioFile";
    const APP_REG_PATH: &str = "Software\\Orien";
    const CAPABILITIES_PATH: &str = "Software\\Orien\\Capabilities";
    const FILE_ASSOC_CAP_PATH: &str = "Software\\Orien\\Capabilities\\FileAssociations";
    const REGISTERED_APPS_PATH: &str = "Software\\RegisteredApplications";
    const PROG_ID_PATH: &str = "Software\\Classes\\Orien.AudioFile";
    const PROG_ID_ICON_PATH: &str = "Software\\Classes\\Orien.AudioFile\\DefaultIcon";
    const PROG_ID_CMD_PATH: &str = "Software\\Classes\\Orien.AudioFile\\shell\\open\\command";
    const APP_EXE_PATH: &str = "Software\\Classes\\Applications\\orien.exe";
    const APP_EXE_CMD_PATH: &str =
        "Software\\Classes\\Applications\\orien.exe\\shell\\open\\command";
    const APP_EXE_TYPES_PATH: &str = "Software\\Classes\\Applications\\orien.exe\\SupportedTypes";

    struct OwnedKey(HKEY);

    impl Drop for OwnedKey {
        fn drop(&mut self) {
            unsafe {
                let _ = RegCloseKey(self.0);
            }
        }
    }

    fn create_key(subkey: &str) -> Result<OwnedKey, String> {
        let wide = HSTRING::from(subkey);
        let mut hkey = HKEY::default();
        let status = unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                &wide,
                None,
                None,
                REG_OPTION_NON_VOLATILE,
                KEY_WRITE,
                None,
                &mut hkey,
                None,
            )
        };
        if status != ERROR_SUCCESS {
            return Err(format!(
                "RegCreateKeyExW failed for '{subkey}' (code {})",
                status.0
            ));
        }
        Ok(OwnedKey(hkey))
    }

    fn set_sz(key: &OwnedKey, name: Option<&str>, value: &str) -> Result<(), String> {
        let name_wide = name.map(HSTRING::from);
        let mut val_wide: Vec<u16> = value.encode_utf16().collect();
        val_wide.push(0);
        let bytes = unsafe {
            std::slice::from_raw_parts(val_wide.as_ptr() as *const u8, val_wide.len() * 2)
        };
        let status = unsafe {
            RegSetValueExW(
                key.0,
                name_wide.as_ref().unwrap_or(&HSTRING::new()),
                None,
                REG_SZ,
                Some(bytes),
            )
        };
        if status != ERROR_SUCCESS {
            return Err(format!("RegSetValueExW failed (code {})", status.0));
        }
        Ok(())
    }

    pub fn is_registered() -> bool {
        let wide = HSTRING::from(PROG_ID_PATH);
        let mut hkey = HKEY::default();
        let status = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, &wide, None, KEY_READ, &mut hkey) };
        if status == ERROR_SUCCESS {
            unsafe {
                let _ = RegCloseKey(hkey);
            }
            true
        } else {
            false
        }
    }

    pub fn register() -> Result<(), String> {
        let exe = std::env::current_exe().map_err(|e| format!("failed to locate exe: {e}"))?;
        let open_cmd = format_open_command(&exe);
        let icon_val = format!("{},0", exe.display());

        let prog_key = create_key(PROG_ID_PATH)?;
        set_sz(&prog_key, None, "Orien Audio File")?;
        set_sz(&prog_key, Some("FriendlyTypeName"), "Orien Audio File")?;

        let icon_key = create_key(PROG_ID_ICON_PATH)?;
        set_sz(&icon_key, None, &icon_val)?;

        let cmd_key = create_key(PROG_ID_CMD_PATH)?;
        set_sz(&cmd_key, None, &open_cmd)?;

        let app_cmd_key = create_key(APP_EXE_CMD_PATH)?;
        set_sz(&app_cmd_key, None, &open_cmd)?;
        let app_types_key = create_key(APP_EXE_TYPES_PATH)?;

        let cap_key = create_key(CAPABILITIES_PATH)?;
        set_sz(&cap_key, Some("ApplicationName"), "Orien")?;
        set_sz(
            &cap_key,
            Some("ApplicationDescription"),
            "Bit-accurate desktop music player and local library manager",
        )?;
        let cap_assoc_key = create_key(FILE_ASSOC_CAP_PATH)?;

        for ext in SUPPORTED_AUDIO_EXTENSIONS {
            let ext_open_with = format!("Software\\Classes\\{ext}\\OpenWithProgids");
            let ext_key = create_key(&ext_open_with)?;
            set_sz(&ext_key, Some(PROG_ID), "")?;
            set_sz(&app_types_key, Some(ext), "")?;
            set_sz(&cap_assoc_key, Some(ext), PROG_ID)?;
        }

        let reg_apps_key = create_key(REGISTERED_APPS_PATH)?;
        set_sz(&reg_apps_key, Some("Orien"), CAPABILITIES_PATH)?;

        unsafe {
            SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None);
        }
        Ok(())
    }

    pub fn unregister() -> Result<(), String> {
        unsafe {
            let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(PROG_ID_PATH));
            let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(APP_EXE_PATH));
            let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(APP_REG_PATH));

            let mut reg_apps = HKEY::default();
            if RegOpenKeyExW(
                HKEY_CURRENT_USER,
                &HSTRING::from(REGISTERED_APPS_PATH),
                None,
                KEY_WRITE,
                &mut reg_apps,
            ) == ERROR_SUCCESS
            {
                let _guard = OwnedKey(reg_apps);
                let _ = RegDeleteValueW(reg_apps, &HSTRING::from("Orien"));
            }

            for ext in SUPPORTED_AUDIO_EXTENSIONS {
                let ext_open_with = format!("Software\\Classes\\{ext}\\OpenWithProgids");
                let mut hkey = HKEY::default();
                if RegOpenKeyExW(
                    HKEY_CURRENT_USER,
                    &HSTRING::from(&ext_open_with),
                    None,
                    KEY_WRITE,
                    &mut hkey,
                ) == ERROR_SUCCESS
                {
                    let _guard = OwnedKey(hkey);
                    let _ = RegDeleteValueW(hkey, &HSTRING::from(PROG_ID));
                }
            }

            SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None);
        }
        Ok(())
    }
}

#[cfg(not(target_os = "windows"))]
mod imp {
    pub fn is_registered() -> bool {
        false
    }

    pub fn register() -> Result<(), String> {
        Ok(())
    }

    pub fn unregister() -> Result<(), String> {
        Ok(())
    }
}

pub fn is_file_associations_registered() -> bool {
    imp::is_registered()
}

pub fn register_file_associations() -> Result<(), String> {
    imp::register()
}

pub fn unregister_file_associations() -> Result<(), String> {
    imp::unregister()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn formats_quoted_open_command_and_covers_extensions() {
        let cmd = format_open_command(Path::new(r"C:\Program Files\Orien\orien.exe"));
        assert_eq!(cmd, r#""C:\Program Files\Orien\orien.exe" "%1""#);
        assert!(SUPPORTED_AUDIO_EXTENSIONS.contains(&".flac"));
        assert!(SUPPORTED_AUDIO_EXTENSIONS.contains(&".mp3"));
        assert!(SUPPORTED_AUDIO_EXTENSIONS.contains(&".m3u8"));
        assert!(
            SUPPORTED_AUDIO_EXTENSIONS
                .iter()
                .all(|e| e.starts_with('.'))
        );
    }
}
