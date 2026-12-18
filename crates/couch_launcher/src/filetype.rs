//! Double-click a `.couch` file to open it in Couch Bonbon (Phase 8, E; Windows only).
//!
//! Registered for the current user only (`HKCU\Software\Classes`, no admin rights). The open
//! command is `"<launcher.exe>" --install "%1"`, which only ever opens the install
//! confirmation. Registered again when the launcher has moved (the release is a zip that can
//! be unpacked anywhere); the Settings row "Open .couch files with Couch Bonbon" removes it.

use std::path::Path;

/// Where file types live for the current user, under `HKEY_CURRENT_USER`.
pub const CLASSES: &str = r"Software\Classes";
pub const PROG_ID: &str = "CouchBonbon.Game";
pub const EXTENSION_KEY: &str = ".couch";

/// The keys and default values written, as (key under [`CLASSES`], value).
pub fn entries(exe: &Path) -> Vec<(String, String)> {
    let exe = exe.display();
    vec![
        (EXTENSION_KEY.into(), PROG_ID.into()),
        (PROG_ID.into(), "Couch Bonbon game".into()),
        (format!(r"{PROG_ID}\DefaultIcon"), format!("\"{exe}\",0")),
        (format!(r"{PROG_ID}\shell\open\command"), format!("\"{exe}\" --install \"%1\"")),
    ]
}

/// Whether an open command (as [`entries`] writes it) starts this launcher. Windows paths
/// are compared without regard to case.
pub fn command_points_at(command: &str, exe: &Path) -> bool {
    let ours = entries(exe).pop().map(|(_, v)| v).unwrap_or_default();
    command.eq_ignore_ascii_case(&ours)
}

#[cfg(windows)]
mod windows {
    use super::*;
    use std::io;
    use winreg::{RegKey, enums::HKEY_CURRENT_USER};

    fn classes(base: &str) -> io::Result<RegKey> {
        RegKey::predef(HKEY_CURRENT_USER).create_subkey(base).map(|(k, _)| k)
    }

    /// Whether every entry is in place for this launcher.
    pub fn is_registered(base: &str, exe: &Path) -> bool {
        let Ok(root) = classes(base) else { return false };
        entries(exe).iter().all(|(key, want)| {
            root.open_subkey(key).and_then(|k| k.get_value::<String, _>("")).is_ok_and(|v| &v == want)
        })
    }

    /// Register (or repair) the file type. Returns whether anything changed.
    pub fn register(base: &str, exe: &Path) -> io::Result<bool> {
        if is_registered(base, exe) {
            return Ok(false);
        }
        let root = classes(base)?;
        for (key, value) in entries(exe) {
            let (k, _) = root.create_subkey(&key)?;
            k.set_value("", &value)?;
        }
        Ok(true)
    }

    /// Remove the registration. `.couch` is cleared only if it still points here (another app
    /// may have taken it over since).
    pub fn unregister(base: &str) -> io::Result<()> {
        let root = classes(base)?;
        match root.delete_subkey_all(PROG_ID) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        if let Ok(ext) = root.open_subkey_with_flags(EXTENSION_KEY, winreg::enums::KEY_ALL_ACCESS)
            && ext.get_value::<String, _>("").is_ok_and(|v| v == PROG_ID)
        {
            ext.delete_value("")?;
        }
        Ok(())
    }

    /// Remove the registration only if it opens files with this launcher (the uninstaller:
    /// a portable copy that registered itself since keeps its registration). Returns whether
    /// it was removed.
    pub fn unregister_if_ours(base: &str, exe: &Path) -> io::Result<bool> {
        let command = classes(base)?
            .open_subkey(format!(r"{PROG_ID}\shell\open\command"))
            .and_then(|k| k.get_value::<String, _>(""));
        match command {
            Ok(c) if command_points_at(&c, exe) => unregister(base).map(|()| true),
            _ => Ok(false),
        }
    }
}

#[cfg(windows)]
pub use windows::{is_registered, register, unregister, unregister_if_ours};

/// Make the registration match the setting. Logs and carries on if the registry refuses.
pub fn sync(on: bool, exe: Option<&Path>) {
    #[cfg(windows)]
    {
        let result = match (on, exe) {
            (true, Some(exe)) => register(CLASSES, exe).map(|changed| {
                if changed {
                    bevy::log::info!(".couch files now open with {}", exe.display());
                }
            }),
            (true, None) => Ok(()),
            (false, _) => unregister(CLASSES),
        };
        if let Err(e) = result {
            bevy::log::warn!("could not update the .couch file type: {e}");
        }
    }
    #[cfg(not(windows))]
    let _ = (on, exe);
}

/// Whether this computer offers the setting (Windows only this phase).
pub const OFFERED: bool = cfg!(windows);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_open_command_only_asks_to_install_the_clicked_file() {
        let exe = Path::new(r"C:\Games\Couch Bonbón\couch_launcher.exe");
        let e = entries(exe);
        assert_eq!(e[0], (".couch".to_string(), PROG_ID.to_string()));
        let command = &e.iter().find(|(k, _)| k.ends_with(r"shell\open\command")).unwrap().1;
        assert_eq!(command, &format!("\"{}\" --install \"%1\"", exe.display()));
    }

    #[test]
    fn the_uninstaller_recognises_only_its_own_command() {
        let exe = Path::new(r"C:\Users\Ann\AppData\Local\Programs\Couch Bonbon\couch_launcher.exe");
        let ours = entries(exe).pop().unwrap().1;
        assert!(command_points_at(&ours, exe));
        assert!(command_points_at(&ours.to_uppercase(), exe), "Windows paths ignore case");
        let portable = entries(Path::new(r"E:\couch_bonbon\couch_launcher.exe")).pop().unwrap().1;
        assert!(!command_points_at(&portable, exe));
    }

    /// Real registry, under a throwaway key instead of `Software\Classes`.
    #[cfg(windows)]
    #[test]
    fn registers_moves_and_unregisters_for_the_current_user() {
        let base = format!(r"Software\CouchBonbonTest\{}\Classes", std::process::id());
        let a = Path::new(r"C:\Couch Bonbon\couch_launcher.exe");
        let b = Path::new(r"D:\Elsewhere\couch_launcher.exe");
        assert!(!is_registered(&base, a));
        assert!(register(&base, a).unwrap());
        assert!(is_registered(&base, a));
        assert!(!register(&base, a).unwrap(), "nothing to do the second time");
        assert!(!is_registered(&base, b), "a moved launcher is noticed");
        assert!(register(&base, b).unwrap());
        assert!(is_registered(&base, b));
        unregister(&base).unwrap();
        assert!(!is_registered(&base, b));
        unregister(&base).unwrap();
        // Another app took .couch over: turning the setting off leaves it alone.
        register(&base, a).unwrap();
        let root = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER).open_subkey(&base).unwrap();
        root.open_subkey_with_flags(EXTENSION_KEY, winreg::enums::KEY_ALL_ACCESS)
            .unwrap()
            .set_value("", &"Other.App")
            .unwrap();
        unregister(&base).unwrap();
        let ext: String = root.open_subkey(EXTENSION_KEY).unwrap().get_value("").unwrap();
        assert_eq!(ext, "Other.App");
        // The uninstaller removes only its own registration.
        register(&base, a).unwrap();
        assert!(!unregister_if_ours(&base, b).unwrap(), "a portable copy's registration is left alone");
        assert!(is_registered(&base, a));
        assert!(unregister_if_ours(&base, a).unwrap());
        assert!(!is_registered(&base, a));
        assert!(!unregister_if_ours(&base, a).unwrap(), "nothing left to remove");
        let _ = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
            .delete_subkey_all(format!(r"Software\CouchBonbonTest\{}", std::process::id()));
    }
}
