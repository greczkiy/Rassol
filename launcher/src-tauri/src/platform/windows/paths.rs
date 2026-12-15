use crate::config::{Config, GAME_EXE, Paths};
use std::{
    env,
    path::{Path, PathBuf},
};
/// Use the Windows display language, which may differ from the regional format.
pub fn system_language() -> Option<String> {
    #[cfg(windows)]
    {
        use windows::Win32::Globalization::{GetUserDefaultUILanguage, LCIDToLocaleName};
        let mut name = [0u16; 85];
        // SAFETY: the default sort ID is zero. The binding supplies the buffer length.
        let n =
            unsafe { LCIDToLocaleName(u32::from(GetUserDefaultUILanguage()), Some(&mut name), 0) };
        if n > 1 {
            return String::from_utf16(&name[..n as usize - 1]).ok();
        }
    }
    None
}

pub fn initial(base: &Path) -> Config {
    if base.join("rassol-portable.txt").is_file() {
        // The archive is self-contained. Never search another port's data,
        // bindings or executable via the working directory or parent env.
        let game_dir = [Some(base.to_owned()), base.parent().map(|p| p.join("Game"))]
            .into_iter().flatten().find(|p| p.join(GAME_EXE).is_file()).unwrap_or_default();
        return Config {
            language: "en".into(),
            paths: Paths {
                game_dir,
                larp_exe: base.join("engine").join("RassolCore.exe"),
                data_dir: base.join("data"),
                bindings: base.join("bindings.ini"),
                cache_dir: base.join("cache"),
                shader_replace: base.join("shader-replace"),
                mods_dir: PathBuf::new(),
            },
            launch: crate::config::LaunchOptions { disable_native_mods: true, ..Default::default() },
            ..Config::default()
        };
    }
    let from_env = |key| {
        env::var_os(key)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    let cwd = env::current_dir().ok();
    let launcher = env::current_exe().ok();
    let beside = launcher.as_deref().and_then(Path::parent);
    let game_dir = from_env("LARP_GAME_DIR")
        .or_else(|| {
            [cwd.as_deref(), beside, beside.and_then(Path::parent)]
                .into_iter()
                .flatten()
                .find(|dir| dir.join(GAME_EXE).is_file())
                .map(Path::to_owned)
        })
        .unwrap_or_default();
    let larp_exe = [beside, cwd.as_deref(), Some(game_dir.as_path())]
        .into_iter()
        .flatten()
        .filter(|dir| !dir.as_os_str().is_empty())
        .flat_map(|dir| {
            [
                dir.join("RassolCore.exe"),
                dir.join("bin").join("RassolCore.exe"),
                dir.join("vodka.exe"),
                dir.join("bin").join("vodka.exe"),
                dir.join("larp.exe"),
                dir.join("bin").join("larp.exe"),
            ]
        })
        .find(|file| file.is_file())
        .unwrap_or_default();
    let bindings = from_env("LARP_MNK_BINDINGS").unwrap_or_else(|| {
        let file = game_dir.join("bindings.ini");
        if file.is_absolute() && file.is_file() {
            file
        } else {
            PathBuf::new()
        }
    });
    let data_dir = from_env("LARP_DATA_DIR")
        .or_else(|| existing_subdir(&game_dir, "data"))
        .or_else(|| beside.and_then(|dir| existing_subdir(dir, "data")))
        .unwrap_or_else(|| base.join("data"));
    // A portable install keeps its cache beside the launcher (#709).
    let cache_dir = from_env("LARP_CACHE_DIR")
        .or_else(|| beside.and_then(|dir| existing_subdir(dir, "cache")))
        .unwrap_or_else(|| base.join("cache"));
    Config {
        paths: Paths {
            game_dir,
            larp_exe,
            data_dir,
            bindings,
            cache_dir,
            shader_replace: from_env("LARP_SHADER_REPLACE").unwrap_or_default(),
            mods_dir: PathBuf::new(),
        },
        ..Config::default()
    }
}
/// `<dir>/<name>` when `dir` is absolute and already holds that folder:
/// the `data` and `cache` folders of a packaged or portable install.
pub(crate) fn existing_subdir(dir: &Path, name: &str) -> Option<PathBuf> {
    let sub = dir.join(name);
    (sub.is_absolute() && sub.is_dir()).then_some(sub)
}

pub(crate) fn save_candidates() -> Vec<(PathBuf, String)> {
    use std::fs;
    let mut candidates: Vec<(PathBuf, String)> = Vec::new();
    if let Some(local) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
        candidates.push((local.join("larp").join("data"), "LarpCity (AppData)".into()));
        for entry in fs::read_dir(&local).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            if !(name.contains("larp") || name.contains("americas") || name.contains("gta")) {
                continue;
            }
            for sub in fs::read_dir(entry.path()).into_iter().flatten().flatten() {
                candidates.push((
                    sub.path().join("data"),
                    entry.file_name().to_string_lossy().into_owned(),
                ));
                for deeper in fs::read_dir(sub.path()).into_iter().flatten().flatten() {
                    candidates.push((
                        deeper.path().join("data"),
                        entry.file_name().to_string_lossy().into_owned(),
                    ));
                }
            }
        }
    }
    candidates
}

pub(crate) fn base_dir(
    launcher: &Path,
    fallback: impl FnOnce() -> anyhow::Result<PathBuf>,
) -> anyhow::Result<PathBuf> {
    use crate::{portable_directory, use_legacy_directory};
    let legacy = Path::new("F:/UserData/larp-launcher");
    let portable = launcher.parent().map(Path::to_owned)
        .filter(|dir| portable_directory(dir));
    let base = if let Some(dir) = portable {
        dir
    } else if use_legacy_directory(legacy, cfg!(debug_assertions)) {
        legacy.to_owned()
    } else {
        fallback()?
    };
    Ok(base)
}

pub(crate) fn shader_dir(root: &Path) -> Option<PathBuf> {
    let bundled = root.join("shader-replace");
    if bundled.is_dir() { return Some(bundled); }
    #[cfg(debug_assertions)]
    if !root.join("rassol-portable.txt").is_file() {
        let local = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../shaders/replace");
        if local.is_dir() { return Some(local); }
    }
    None
}

pub(crate) use crate::config::validate_path as check_path;

pub(crate) use crate::config::migrate_core_exe as migrate_core;

#[cfg(test)]
mod rassol_portable_checks {
    use super::*;
    #[test]
    fn portable_language_defaults_to_english_and_preserves_saved_preferences() {
        let temp = tempfile::tempdir().unwrap();
        let base = temp.path();
        std::fs::write(base.join("rassol-portable.txt"), b"RASSOL").unwrap();
        let first = Config::load(base).unwrap();
        assert_eq!(first.language, "en");
        assert_eq!(first.launch.game_language, "auto");
        for choice in ["ru", "en", "auto", "de"] {
            let mut saved = first.clone();
            saved.language = choice.into();
            std::fs::write(base.join("launcher-config.json"), serde_json::to_vec(&saved).unwrap()).unwrap();
            let reloaded = Config::load(base).unwrap();
            assert_eq!(reloaded.language, choice);
            assert_eq!(reloaded.launch.game_language, "auto");
        }
    }

    #[test]
    fn first_start_never_selects_another_ports_data_or_core() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().join("Rassol");
        let game = dir.path().join("Game");
        for p in [&base, &game] {
            std::fs::create_dir_all(p).unwrap();
            std::fs::write(p.join("vodka.exe"), b"").unwrap();
            std::fs::write(p.join("larp.exe"), b"").unwrap();
        }
        std::fs::create_dir(game.join("data")).unwrap();
        std::fs::write(game.join(GAME_EXE), b"").unwrap();
        std::fs::write(game.join("bindings.ini"), b"untouched").unwrap();
        std::fs::write(base.join("rassol-portable.txt"), b"RASSOL").unwrap();
        assert!(crate::portable_directory(&base));
        assert!(shader_dir(&base).is_none());
        assert!(initial(&base).launch.disable_native_mods);
        assert_eq!(initial(&base).language, "en");
        assert_eq!(initial(&base).launch.game_language, "auto");
        let paths = initial(&base).paths;
        assert_eq!(paths.game_dir, game);
        assert_eq!(paths.larp_exe, base.join("engine").join("RassolCore.exe"));
        assert_eq!(paths.data_dir, base.join("data"));
        assert_eq!(paths.cache_dir, base.join("cache"));
        assert_eq!(paths.bindings, base.join("bindings.ini"));
        assert_eq!(paths.shader_replace, base.join("shader-replace"));
        assert_eq!(crate::bindings::resolve_path(Path::new(""), &game, &paths.data_dir, &base), base.join("bindings.ini"));
        assert_eq!(std::fs::read(game.join("bindings.ini")).unwrap(), b"untouched");
    }
}
