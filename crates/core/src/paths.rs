//! Auto-detection of the Steam install, the Stellaris folder and save folders.

use std::path::{Path, PathBuf};

pub const STELLARIS_APP_ID: &str = "281990";

/// Every Steam install found. Windows and macOS have one; on Linux the distribution's
/// package, Flatpak and Snap each keep their own.
pub fn detect_steam_installs() -> Vec<PathBuf> {
    #[cfg(target_os = "linux")]
    {
        match (dirs::home_dir(), dirs::data_dir()) {
            (Some(home), Some(data)) => linux_steam_installs(&home, &data),
            _ => Vec::new(),
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        detect_steam_path().into_iter().collect()
    }
}

/// Steam's install folder, from the registry (Windows) or common defaults
/// (`~/Library/Application Support/Steam` on macOS).
#[cfg(not(target_os = "linux"))]
fn detect_steam_path() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        for (hive, value) in [
            (r"HKCU\Software\Valve\Steam", "SteamPath"),
            (r"HKLM\SOFTWARE\WOW6432Node\Valve\Steam", "InstallPath"),
            (r"HKLM\SOFTWARE\Valve\Steam", "InstallPath"),
        ] {
            if let Some(p) = reg_query(hive, value) {
                let p = PathBuf::from(p.replace('/', "\\"));
                if p.is_dir() {
                    return Some(p);
                }
            }
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Some(p) = dirs::data_dir().map(|d| d.join("Steam")) {
            if p.is_dir() {
                return Some(p);
            }
        }
    }
    let defaults = [r"C:\Program Files (x86)\Steam", r"C:\Program Files\Steam"];
    defaults.iter().map(PathBuf::from).find(|p| p.is_dir())
}

/// Where a Linux home folder can keep what programs store for their user: the user's own
/// folder (`data`, normally `~/.local/share`), Flatpak Steam's and Snap Steam's.
#[cfg(target_os = "linux")]
fn linux_data_homes(home: &Path, data: &Path) -> Vec<PathBuf> {
    let flatpak = home.join(".var/app/com.valvesoftware.Steam");
    vec![
        data.to_path_buf(),
        home.join(".local/share"),
        flatpak.join(".local/share"),
        flatpak.join("data"),
        home.join("snap/steam/common/.local/share"),
    ]
}

/// The Steam installs in a Linux home folder. Steam keeps `~/.steam/steam` as a link to
/// its install folder, wherever the distribution's package puts that (Debian, Ubuntu and
/// Mint use `~/.steam/debian-installation`); `~/.local/share/Steam` is Steam's own
/// default, and Flatpak and Snap have the same folder inside their own.
#[cfg(target_os = "linux")]
fn linux_steam_installs(home: &Path, data: &Path) -> Vec<PathBuf> {
    let mut places: Vec<PathBuf> = ["steam", "root", "debian-installation"]
        .iter()
        .map(|n| home.join(".steam").join(n))
        .collect();
    places.extend(linux_data_homes(home, data).iter().map(|d| d.join("Steam")));
    places.retain(|p| p.join("steamapps").is_dir());
    real_folders(places)
}

/// The save folders in a Linux home folder: the Linux version's own, and those of the
/// Windows version run through Proton, which are in the Steam library the game is in.
#[cfg(target_os = "linux")]
fn linux_save_dirs(home: &Path, data: &Path) -> Vec<PathBuf> {
    let game = "Paradox Interactive/Stellaris/save games";
    let mut places: Vec<PathBuf> = linux_data_homes(home, data)
        .iter()
        .map(|d| d.join(game))
        .collect();
    for lib in linux_steam_installs(home, data)
        .iter()
        .flat_map(|steam| steam_libraries(steam))
    {
        let user = lib
            .join("steamapps/compatdata")
            .join(STELLARIS_APP_ID)
            .join("pfx/drive_c/users/steamuser");
        places.push(user.join("Documents").join(game));
        places.push(user.join("My Documents").join(game));
    }
    real_folders(places)
}

/// The `places` that are folders, with links followed (the real folder is what Steam's
/// own library list names), each once.
#[cfg(target_os = "linux")]
fn real_folders(places: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    for real in places.iter().filter_map(|p| p.canonicalize().ok()) {
        if real.is_dir() && !out.contains(&real) {
            out.push(real);
        }
    }
    out
}

/// Where [`detect_steam_installs`] looks, in words, for a "Steam wasn't found" message.
/// `None` where Steam isn't looked for at all.
pub fn steam_places() -> Option<String> {
    if cfg!(windows) {
        Some("the registry or C:/Program Files (x86)/Steam".into())
    } else if cfg!(target_os = "macos") {
        Some(
            dirs::data_dir()
                .map(|d| d.join("Steam").display().to_string())
                .unwrap_or_else(|| "~/Library/Application Support/Steam".into()),
        )
    } else if cfg!(target_os = "linux") {
        Some("~/.steam, ~/.local/share/Steam, and Flatpak's and Snap's folders".into())
    } else {
        None
    }
}

/// Where Steam installs Stellaris by default on this system, as an example path.
pub fn example_game_path() -> String {
    if cfg!(windows) {
        return "C:/Program Files (x86)/Steam/steamapps/common/Stellaris".into();
    }
    dirs::data_dir()
        .map(|d| {
            d.join("Steam/steamapps/common/Stellaris")
                .to_string_lossy()
                .replace('\\', "/")
        })
        .unwrap_or_else(|| "/path/to/Steam/steamapps/common/Stellaris".into())
}

#[cfg(windows)]
fn reg_query(key: &str, value: &str) -> Option<String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let out = std::process::Command::new("reg")
        .args(["query", key, "/v", value])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    for line in text.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix(value) {
            // "SteamPath    REG_SZ    c:/program files (x86)/steam"
            let rest = rest.trim_start();
            if let Some(idx) = rest.find("REG_") {
                let after = &rest[idx..];
                let val = after.split_once(char::is_whitespace).map(|x| x.1.trim())?;
                return Some(val.to_string());
            }
        }
    }
    None
}

/// All Steam library folders listed in steamapps/libraryfolders.vdf.
pub fn steam_libraries(steam: &Path) -> Vec<PathBuf> {
    let mut libs = vec![steam.to_path_buf()];
    let vdf = steam.join("steamapps").join("libraryfolders.vdf");
    if let Ok(text) = std::fs::read_to_string(vdf) {
        libs.extend(parse_libraryfolders(&text));
    }
    libs.dedup();
    libs
}

/// Extracts `"path"  "D:\\SteamLibrary"` entries from libraryfolders.vdf.
pub fn parse_libraryfolders(text: &str) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for line in text.lines() {
        let parts: Vec<&str> = line.split('"').collect();
        // ["\t\t", "path", "\t\t", "D:\\\\SteamLibrary", ""]
        if parts.len() >= 4 && parts[1].eq_ignore_ascii_case("path") {
            out.push(PathBuf::from(parts[3].replace("\\\\", "\\")));
        }
    }
    out
}

pub fn detect_game_path() -> Option<PathBuf> {
    detect_steam_installs()
        .iter()
        .flat_map(|steam| steam_libraries(steam))
        .map(|lib| lib.join("steamapps").join("common").join("Stellaris"))
        .find(|p| p.join("common").join("technology").is_dir())
}

/// Paradox Interactive/Stellaris/save games in Documents (`~/.local/share` on Linux, as
/// `gameDataPath` in the game's launcher-settings.json says, or the folder Proton keeps)
/// and every Steam/userdata/<id>/281990/remote/save games that exists.
pub fn detect_save_dirs() -> Vec<PathBuf> {
    let mut out = Vec::new();
    #[cfg(target_os = "linux")]
    if let (Some(home), Some(data)) = (dirs::home_dir(), dirs::data_dir()) {
        out.extend(linux_save_dirs(&home, &data));
    }
    #[cfg(not(target_os = "linux"))]
    if let Some(docs) = dirs::document_dir() {
        let p = docs
            .join("Paradox Interactive")
            .join("Stellaris")
            .join("save games");
        if p.is_dir() {
            out.push(p);
        }
    }
    for steam in detect_steam_installs() {
        if let Ok(rd) = std::fs::read_dir(steam.join("userdata")) {
            for e in rd.flatten() {
                let p = e
                    .path()
                    .join(STELLARIS_APP_ID)
                    .join("remote")
                    .join("save games");
                if p.is_dir() {
                    out.push(p);
                }
            }
        }
    }
    out
}

/// Reads `rawVersion` from launcher-settings.json in the install folder.
pub fn installed_game_version(game: &Path) -> Option<String> {
    let text = std::fs::read_to_string(game.join("launcher-settings.json")).ok()?;
    for key in ["\"rawVersion\"", "\"version\""] {
        if let Some(idx) = text.find(key) {
            let rest = &text[idx + key.len()..];
            let rest = rest.trim_start().strip_prefix(':')?.trim_start();
            let rest = rest.strip_prefix('"')?;
            let end = rest.find('"')?;
            return Some(rest[..end].to_string());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_vdf_paths() {
        let vdf = "\"libraryfolders\"\n{\n\t\"0\"\n\t{\n\t\t\"path\"\t\t\"C:\\\\Program Files (x86)\\\\Steam\"\n\t}\n\t\"1\"\n\t{\n\t\t\"path\"\t\t\"D:\\\\SteamLibrary\"\n\t\t\"apps\"\n\t\t{\n\t\t\t\"281990\"\t\t\"123\"\n\t\t}\n\t}\n}";
        let p = parse_libraryfolders(vdf);
        assert_eq!(
            p,
            vec![
                PathBuf::from(r"C:\Program Files (x86)\Steam"),
                PathBuf::from(r"D:\SteamLibrary")
            ]
        );
    }
}

/// Finding things on Linux, in made-up home folders.
#[cfg(all(test, target_os = "linux"))]
mod linux_tests {
    use super::*;
    use std::os::unix::fs::symlink;

    /// A home folder that is removed when dropped.
    struct Home(PathBuf);

    impl Home {
        fn new(name: &str) -> Home {
            let p =
                std::env::temp_dir().join(format!("overseer-home-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&p);
            std::fs::create_dir_all(&p).unwrap();
            Home(p.canonicalize().unwrap())
        }
        fn dir(&self, p: &str) -> PathBuf {
            let d = self.0.join(p);
            std::fs::create_dir_all(&d).unwrap();
            d
        }
        fn steams(&self) -> Vec<PathBuf> {
            linux_steam_installs(&self.0, &self.0.join(".local/share"))
        }
        fn saves(&self) -> Vec<PathBuf> {
            linux_save_dirs(&self.0, &self.0.join(".local/share"))
        }
    }

    impl Drop for Home {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    const SAVES: &str = "Paradox Interactive/Stellaris/save games";

    #[test]
    fn follows_steams_link() {
        let h = Home::new("links");
        h.dir(".steam");
        let link = |to: PathBuf, name: &str| symlink(to, h.0.join(".steam").join(name)).unwrap();
        // a link left behind by a removed Steam
        link(h.0.join("gone"), "root");
        assert!(h.steams().is_empty());
        // Steam somewhere of the distribution's own choosing, found through its link
        let real = h.dir("opt/steam");
        h.dir("opt/steam/steamapps");
        link(real.clone(), "steam");
        assert_eq!(h.steams(), [real]);
    }

    #[test]
    fn finds_every_kind_of_steam_once() {
        let h = Home::new("steams");
        // an empty Steam folder isn't an install
        h.dir(".local/share/Steam");
        assert!(h.steams().is_empty());
        let wanted = [
            ".steam/debian-installation",
            ".local/share/Steam",
            ".var/app/com.valvesoftware.Steam/.local/share/Steam",
            "snap/steam/common/.local/share/Steam",
        ];
        for w in wanted {
            h.dir(&format!("{w}/steamapps"));
        }
        for n in ["steam", "root"] {
            symlink(h.0.join(wanted[0]), h.0.join(".steam").join(n)).unwrap();
        }
        assert_eq!(h.steams(), wanted.map(|w| h.0.join(w)));
    }

    #[test]
    fn finds_native_and_proton_saves() {
        let h = Home::new("saves");
        assert!(h.saves().is_empty());
        let native = h.dir(&format!(".local/share/{SAVES}"));
        // the Proton one is in a second library, as Steam's libraryfolders.vdf lists it
        let steam = h.dir(".steam/debian-installation/steamapps");
        let user = "games/steamapps/compatdata/281990/pfx/drive_c/users/steamuser";
        let proton = h.dir(&format!("{user}/Documents/{SAVES}"));
        // Proton links the old name to the new one
        symlink(
            h.0.join(user).join("Documents"),
            h.0.join(user).join("My Documents"),
        )
        .unwrap();
        let lib = h.0.join("games").display().to_string();
        std::fs::write(
            steam.join("libraryfolders.vdf"),
            format!("\"libraryfolders\"\n{{\n\t\"1\"\n\t{{\n\t\t\"path\"\t\t\"{lib}\"\n\t}}\n}}"),
        )
        .unwrap();
        assert_eq!(h.saves(), [native, proton]);
    }

    #[test]
    fn uses_the_users_own_data_folder() {
        let h = Home::new("xdg");
        let own = h.dir(&format!("elsewhere/{SAVES}"));
        assert_eq!(linux_save_dirs(&h.0, &h.0.join("elsewhere")), [own]);
    }

    #[test]
    fn says_where_it_looks() {
        let places = steam_places().unwrap();
        assert!(places.contains("~/.steam"), "{places}");
    }
}
