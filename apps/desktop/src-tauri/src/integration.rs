//! "Browser integration" setting: whether the app answers browser extensions at all (off by
//! default), and the registration that makes browsers start `oxkey-native-host`. The setting is a
//! small JSON file in the app data folder.

use std::{fs, path::Path};

const HOST_NAME: &str = "dev.oxkey.browser";
const CHROMIUM_EXTENSION_ID: &str = "hkjkkehihiaoemcmdhfmifdblcogfjna";
const FIREFOX_EXTENSION_ID: &str = "browser@oxkey.dev";

pub fn enabled(data_dir: &Path) -> bool {
    fs::read(data_dir.join("settings.json"))
        .ok()
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
        .is_some_and(|v| v["browser_integration"] == true)
}

pub fn save_enabled(data_dir: &Path, on: bool) -> Result<(), String> {
    fs::create_dir_all(data_dir).map_err(|e| e.to_string())?;
    // ponytail: the file only holds this one setting; merge keys when more settings exist
    fs::write(data_dir.join("settings.json"), serde_json::json!({ "browser_integration": on }).to_string())
        .map_err(|e| e.to_string())
}

fn manifest(host: &Path, chromium: bool) -> String {
    let mut m = serde_json::json!({
        "name": HOST_NAME,
        "description": "Oxkey browser integration",
        "path": host,
        "type": "stdio",
    });
    if chromium {
        m["allowed_origins"] = serde_json::json!([format!("chrome-extension://{CHROMIUM_EXTENSION_ID}/")]);
    } else {
        m["allowed_extensions"] = serde_json::json!([FIREFOX_EXTENSION_ID]);
    }
    serde_json::to_string_pretty(&m).unwrap_or_default()
}

/// Browsers look the host up by name: on Windows through a registry key per browser that points
/// at the manifest file. Removing the key (and file) switches the browsers' access off.
#[cfg(windows)]
pub fn register(data_dir: &Path, on: bool) -> Result<(), String> {
    use winreg::{enums::HKEY_CURRENT_USER, RegKey};
    const BROWSERS: [(&str, bool); 6] = [
        (r"Software\Google\Chrome", true),
        (r"Software\Chromium", true),
        (r"Software\BraveSoftware\Brave-Browser", true),
        (r"Software\Microsoft\Edge", true),
        (r"Software\Mozilla", false),
    ];
    let dir = data_dir.join("native-messaging");
    let host = std::env::current_exe()
        .map_err(|e| e.to_string())?
        .with_file_name("oxkey-native-host.exe");
    let root = RegKey::predef(HKEY_CURRENT_USER);
    for (chromium, file) in [(true, "chromium.json"), (false, "firefox.json")] {
        let path = dir.join(file);
        if on {
            fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            fs::write(&path, manifest(&host, chromium)).map_err(|e| e.to_string())?;
        } else {
            let _ = fs::remove_file(&path);
        }
        for (key, is_chromium) in BROWSERS.iter().filter(|(_, c)| *c == chromium) {
            let _ = is_chromium;
            let name = format!(r"{key}\NativeMessagingHosts\{HOST_NAME}");
            if on {
                let (k, _) = root.create_subkey(&name).map_err(|e| e.to_string())?;
                k.set_value("", &path.to_string_lossy().as_ref()).map_err(|e| e.to_string())?;
            } else {
                let _ = root.delete_subkey_all(&name);
            }
        }
    }
    Ok(())
}

/// Linux browsers read `NativeMessagingHosts/<name>.json` from their own config folder. Only
/// browsers that are installed (their folder exists) get a manifest; switching off removes it.
/// `.mozilla` is always written: a Snap Firefox has no such folder, yet its portal reads manifests there.
const LINUX_BROWSERS: [(&str, bool); 8] = [
    (".config/google-chrome", true),
    (".config/chromium", true),
    (".config/BraveSoftware/Brave-Browser", true),
    (".config/microsoft-edge", true),
    (".config/net.imput.helium", true),
    (".mozilla", false),
    (".librewolf", false),
    (".config/librewolf", false), // newer LibreWolf follows XDG
];

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn write_linux_manifests(home: &Path, host: &Path, on: bool) -> Result<(), String> {
    for (folder, chromium) in LINUX_BROWSERS {
        let base = home.join(folder);
        let dir = if chromium { base.join("NativeMessagingHosts") } else { base.join("native-messaging-hosts") };
        let file = dir.join(format!("{HOST_NAME}.json"));
        if !on {
            let _ = fs::remove_file(&file);
        } else if base.is_dir() || folder == ".mozilla" {
            fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            fs::write(&file, manifest(host, chromium)).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// The host sits next to the app (`/usr/bin/oxkey-native-host` in the packages).
/// ponytail: Flatpak/Snap browsers read other folders; add them when someone needs it.
#[cfg(target_os = "linux")]
pub fn register(_data_dir: &Path, on: bool) -> Result<(), String> {
    let home = std::env::var_os("HOME").ok_or("HOME is not set")?;
    let host = std::env::current_exe().map_err(|e| e.to_string())?.with_file_name("oxkey-native-host");
    write_linux_manifests(Path::new(&home), &host, on)
}

#[cfg(not(any(windows, target_os = "linux")))]
pub fn register(_data_dir: &Path, _on: bool) -> Result<(), String> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_setting_is_off_until_saved_and_survives_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        assert!(!enabled(dir.path()));
        save_enabled(dir.path(), true).unwrap();
        assert!(enabled(dir.path()));
        save_enabled(dir.path(), false).unwrap();
        assert!(!enabled(dir.path()));
    }

    #[test]
    fn linux_manifests_go_to_installed_browsers_only_and_come_off_again() {
        let home = tempfile::tempdir().unwrap();
        fs::create_dir_all(home.path().join(".config/chromium")).unwrap();
        fs::create_dir_all(home.path().join(".config/net.imput.helium")).unwrap();
        fs::create_dir_all(home.path().join(".librewolf")).unwrap();
        fs::create_dir_all(home.path().join(".config/librewolf")).unwrap();
        let host = Path::new("/usr/bin/oxkey-native-host");
        write_linux_manifests(home.path(), host, true).unwrap();
        let chromium = home.path().join(".config/chromium/NativeMessagingHosts/dev.oxkey.browser.json");
        let firefox = home.path().join(".mozilla/native-messaging-hosts/dev.oxkey.browser.json"); // no .mozilla before: still written
        let helium = home.path().join(".config/net.imput.helium/NativeMessagingHosts/dev.oxkey.browser.json");
        let librewolf = home.path().join(".librewolf/native-messaging-hosts/dev.oxkey.browser.json");
        let librewolf_xdg = home.path().join(".config/librewolf/native-messaging-hosts/dev.oxkey.browser.json");
        assert!(chromium.is_file() && firefox.is_file() && librewolf.is_file() && librewolf_xdg.is_file() && helium.is_file());
        assert!(!home.path().join(".config/google-chrome").exists());
        write_linux_manifests(home.path(), host, false).unwrap();
        assert!(!chromium.exists() && !firefox.exists() && !librewolf.exists() && !librewolf_xdg.exists() && !helium.exists());
    }

    #[test]
    fn manifests_name_the_right_extension() {
        let host = Path::new("C:/Oxkey/oxkey-native-host.exe");
        let c: serde_json::Value = serde_json::from_str(&manifest(host, true)).unwrap();
        assert_eq!(c["allowed_origins"][0], format!("chrome-extension://{CHROMIUM_EXTENSION_ID}/"));
        assert!(c["allowed_extensions"].is_null());
        let f: serde_json::Value = serde_json::from_str(&manifest(host, false)).unwrap();
        assert_eq!(f["allowed_extensions"][0], FIREFOX_EXTENSION_ID);
        assert_eq!(f["type"], "stdio");
    }
}
