//! Optional local add-ons. This module never executes or downloads installers.
//! Only known file names and SHA-256 digests embedded at build time are eligible.
use super::{check_dir, create_dir, metadata, move_file, runner};
use crate::config::Config;
use anyhow::{Context, Result, ensure};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fs, io::{Read, Write}, path::{Path, PathBuf}, sync::OnceLock};

type Files = BTreeMap<String, String>;
type Catalog = BTreeMap<String, Files>;
const GROUPS: [&str; 4] = ["host", "kerosene", "radio", "oneclick"];
const LIMIT: u64 = 192 * 1024 * 1024;
fn manifest() -> &'static Catalog {
    static FILES: OnceLock<Catalog> = OnceLock::new();
    FILES.get_or_init(|| serde_json::from_str(include_str!("optional-files.json")).expect("embedded catalog"))
}

#[derive(Debug, Serialize)]
#[serde(rename_all="camelCase")]
pub struct Entry {
    id: String,
    installed: bool,
    enabled: bool,
    conflict: bool,
    partial: bool,
}

fn executable(name: &str) -> bool {
    [".dll", ".asi", ".addon64"].iter().any(|ext| name.ends_with(ext))
}
fn parked(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(".disabled");
    PathBuf::from(name)
}
fn regular(path: &Path) -> Result<bool> {
    if !check_dir(path.parent().context("Missing parent")?)? { return Ok(false); }
    let Some(meta) = metadata(path)? else {return Ok(false)};
    ensure!(meta.is_file() && meta.len() <= LIMIT, "Unexpected file {}", path.display());
    Ok(true)
}
fn state(root: &Path, id: &str, files: &Files) -> Result<Entry> {
    let mut on = 0;
    let mut off = 0;
    let mut total = 0;
    let mut conflict = false;
    for name in files.keys().filter(|n| executable(n)) {
        total += 1;
        let a = root.join(name);
        let b = parked(&a);
        let mut other = a.as_os_str().to_os_string();
        other.push(".off");
        conflict |= regular(Path::new(&other))?;
        let active = regular(&a)?;
        let idle = regular(&b)?;
        conflict |= active && idle;
        on += usize::from(active);
        off += usize::from(idle);
    }
    ensure!(total > 0, "Invalid optional file group");
    // Older builds let the graphics host run on its own. Preserve those
    // files until an explicit switch or import, including a parked host.
    let installed = on + off == total;
    let partial = on + off > 0 && (!installed || (on != 0 && off != 0));
    conflict |= id != "oneclick" && partial;
    Ok(Entry {id:id.into(), installed, enabled:on == total, conflict, partial})
}

fn managed_root(config: &Config, base: &Path) -> Result<PathBuf> {
    // A shell may start us with a different spelling of the same Windows
    // path. Validate the configured local path before comparing identities.
    let engine = runner(config)?;
    let parent = engine.parent().context("Missing portable folder")?;
    ensure!(engine.file_name().is_some_and(|s| s.eq_ignore_ascii_case("engine"))
        && config.paths.larp_exe.file_name().is_some_and(|s| s.eq_ignore_ascii_case("RassolCore.exe")),
        "Choose engine/RassolCore.exe in this RASSOL folder.");
    ensure!(regular(&parent.join("rassol-portable.txt"))?
        && fs::canonicalize(parent)? == fs::canonicalize(base)?,
        "This feature requires the RASSOL portable engine.");
    Ok(engine.to_owned())
}
pub(super) fn status(config: &Config, base: &Path, warnings: &mut Vec<String>) -> Vec<Entry> {
    let root = match managed_root(config, base) {
        Ok(root) => root,
        Err(error) => {
            if base.join("rassol-portable.txt").is_file() {
                warnings.push(format!("RASSOL: {error:#}"));
            }
            return Vec::new();
        }
    };
    GROUPS.iter().map(|id| {
        state(&root,id,&manifest()[*id]).unwrap_or_else(|e| {
            warnings.push(e.to_string());
            Entry {id:id.to_string(),installed:false,enabled:false,conflict:true,partial:false}
        })
    }).collect()
}
fn verify(path: &Path, expected: &str) -> Result<()> {
    ensure!(regular(path)?, "Missing file {}", path.display());
    let mut input = fs::File::open(path)?.take(LIMIT + 1);
    let mut hash = Sha256::new();
    let mut buf = [0; 65536];
    loop {
        let n = input.read(&mut buf)?;
        if n == 0 {break}
        hash.update(&buf[..n]);
    }
    ensure!(format!("{:x}", hash.finalize()) == expected, "Unsupported file version. Left untouched: {}", path.display());
    Ok(())
}
fn apply_moves(moves: &[(PathBuf,PathBuf)]) -> Result<()> {
    for (index,(from,to)) in moves.iter().enumerate() {
        if let Err(cause) = move_file(from,to) {
            let mut failed = Vec::new();
            for (prev,next) in moves[..index].iter().rev() {
                if move_file(next,prev).is_err() { failed.push(prev.display().to_string()); }
            }
            ensure!(failed.is_empty(), "Check these files after interrupted change: {failed:?}");
            return Err(cause)
        }
    }
    Ok(())
}
fn toggle(root: &Path, all: &Catalog, id: &str, enabled: bool) -> Result<()> {
    let files = all.get(id).context("Unknown optional mod")?;
    let item = state(root,id,files)?;
    ensure!(item.installed && !item.conflict && item.enabled != enabled, "Mod state changed. Refresh first.");
    let active = |group: &str| -> Result<bool> {
        let row=state(root,group,all.get(group).context("Missing dependency")?)?;
        ensure!(!row.conflict, "Resolve the conflict for {group} first");
        Ok(row.enabled)
    };
    if enabled && matches!(id,"kerosene"|"radio") {
        ensure!(active("host")?, "Enable ViceHook first.");
    }
    if !enabled && id=="host" {
        ensure!(!active("kerosene")? && !active("radio")?, "Disable Kerosene and Our Radio first.");
    }
    let mut moves = Vec::new();
    for (name,digest) in files {
        if !executable(name) {continue}
        let a = root.join(name);
        let b = parked(&a);
        let (from,to) = if enabled {(b,a)} else {(a,b)};
        if item.partial && regular(&to)? {
            verify(&to,digest)?;
            continue;
        }
        if enabled {verify(&from,digest)?;}
        moves.push((from,to));
    }
    // Activate the host last and park it first. All checks precede any move.
    if id == "oneclick" {
        moves.sort_by_key(|(from,_)| {
            let host = from.file_name().is_some_and(|s| s == "dxgi.dll" || s == "dxgi.dll.disabled");
            host == enabled
        });
    }
    if enabled && matches!(id,"oneclick"|"kerosene") {
        // Create defaults before the first activation. Keep user files as-is.
        // Kerosene otherwise picks F7, which the core reserves for first person.
        let (ini,settings): (PathBuf, &[u8]) = if id=="oneclick" {
            (root.join("ReShade.ini"), b"[RenoDX.DLSS5]\r\nNRToggleKey=54\r\n")
        } else {
            let folder=root.join("mods/Kerosene");
            ensure!(check_dir(&folder)?, "Missing Kerosene files. Import the full mod before enabling it.");
            (folder.join("settings.ini"), b"menu_key=F4\r\nclean_key=F3\r\nghost_key=F1\r\nnoclip_key=F11\r\nfirst_person_key=F12\r\n")
        };
        if !regular(&ini)? {
            let staging = tempfile::Builder::new().prefix("rassol-mod-").tempdir_in(root)?;
            let temp = staging.path().join("defaults.ini");
            fs::write(&temp,settings)?;
            moves.insert(0,(temp,ini));
            return apply_moves(&moves);
        }
    }
    apply_moves(&moves)
}
pub fn set(config: &Config, base: &Path, id: &str, enabled: bool) -> Result<()> {
    let root = managed_root(config,base)?;
    if enabled && matches!(id, "kerosene"|"radio"|"host") {
        ensure!(!config.launch.disable_native_mods, "Enable native mods first.");
        if let Some(extra) = super::extra_dir(config)? {
            if extra != root.join("mods") {
                for file in super::scan(&extra,None)? {
                    ensure!(!file.enabled || !["vicehook.dll","kerosene.asi","our-radio.asi"].contains(&file.name.to_ascii_lowercase().as_str()),
                        "Resolve duplicates in your extra mods folder first.");
                }
            }
        }
    }
    toggle(&root,manifest(),id,enabled)
}

// Stage only explicit manifest entries. Never enumerate the user's library,
// settings, installers, save folders or logs. No destination is overwritten.
fn import_group(root: &Path, source: &Path, files: &Files, id: &str) -> Result<()> {
    ensure!(check_dir(source)? && check_dir(root)?, "Choose the existing port folder.");
    ensure!(root.canonicalize()? != source.canonicalize()?, "Choose a separate source folder.");
    let status = state(root,id,files)?;
    ensure!(!status.installed && !status.conflict, "Already installed or conflicting files.");
    let staging = tempfile::Builder::new().prefix("import-").tempdir_in(root)?;
    let mut moves = Vec::new();
    for (index,(name,digest)) in files.iter().enumerate() {
        if id == "oneclick" && status.partial {
            let active = root.join(name);
            let inactive = parked(&active);
            if regular(&inactive)? {
                verify(&inactive,digest)?;
                continue;
            }
            if regular(&active)? {
                verify(&active,digest)?;
                moves.push((active,inactive));
                continue;
            }
        }
        let original = source.join(name);
        let input = if regular(&original)? {original} else {parked(&original)};
        ensure!(regular(&input)?, "Missing {name} in the selected folder.");
        let dest = root.join(name);
        let dest = if executable(name) { parked(&dest) } else {dest};
        if regular(&dest)? {
            ensure!(!executable(name), "File already exists");
            verify(&dest,digest)?;
            continue;
        }
        let temp = staging.path().join(format!("{index}.part"));
        let mut output = fs::File::create_new(&temp)?;
        std::io::copy(&mut fs::File::open(&input)?.take(LIMIT+1),&mut output)?;
        output.flush()?;
        drop(output);
        verify(&temp,digest).with_context(|| format!("Unsupported version of {name}"))?;
        moves.push((temp,dest));
    }
    for (_,dest) in &moves {create_dir(dest.parent().context("No parent")?)?;}
    if id=="radio" {create_dir(&root.join("mods/our-radio/music"))?;}
    apply_moves(&moves)
}
pub fn import(config: &Config, base: &Path, id: &str, source: &Path) -> Result<()> {
    let root = managed_root(config,base)?;
    let files = manifest().get(id).context("Unknown optional mod")?;
    import_group(&root,source,files,id)
}
pub(super) fn managed_file(config:&Config,path:&Path) -> bool {
    let Ok(root) = runner(config) else {return false};
    if !root.file_name().is_some_and(|s| s.eq_ignore_ascii_case("engine")) || !root.parent().is_some_and(|p| p.join("rassol-portable.txt").is_file())
        || path.parent()!=Some(root.join("mods").as_path()) {return false}
    path.file_name().and_then(|f| f.to_str()).is_some_and(|name| {
        let (base,_) = super::loaded_name(name);
        ["vicehook.dll","kerosene.asi","our-radio.asi"].contains(&base.to_ascii_lowercase().as_str())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn portable_list_checks_the_actual_launcher_folder() {
        let temp = tempfile::tempdir().unwrap();
        let base = temp.path().join("Rassol");
        let other = temp.path().join("Other");
        for folder in [&base, &other] {
            fs::create_dir_all(folder.join("engine/mods")).unwrap();
            fs::write(folder.join("rassol-portable.txt"), b"RASSOL").unwrap();
            fs::write(folder.join("engine/RassolCore.exe"), b"fixture").unwrap();
        }
        let mut config = Config::initial(&base);
        config.paths.larp_exe = base.join("engine/RassolCore.exe");
        fs::write(base.join("engine/mods/ViceHook.dll.disabled"), b"parked").unwrap();
        let list = super::super::portable_list(&config, &base.canonicalize().unwrap());
        assert_eq!(list.optional.len(), 4, "{:?}", list.warnings);
        assert!(list.optional[0].installed && !list.optional[0].enabled);
        assert!(list.mods.is_empty());
        config.paths.larp_exe = other.join("engine/RassolCore.exe");
        assert!(managed_root(&config, &base).is_err());
    }
    #[test]
    fn embedded_catalog_contains_only_optional_files() {
        let all=manifest();
        assert_eq!(all.len(),4);
        assert!(all["oneclick"].contains_key("dxgi.dll"));
        for id in GROUPS {
            let group=&all[id];
            assert_eq!(group.keys().filter(|n|executable(n)).count(),if id=="oneclick"{3}else{1});
            for (file,hash) in group {
                assert!(file.split('/').all(super::super::safe_name));
                assert!(!file.contains("..") && !file.contains("music") && !file.ends_with(".bat"));
                assert!(executable(file) || (id=="kerosene" && file.starts_with("mods/Kerosene/")));
                assert!(hash.len()==64 && hash.bytes().all(|b| b.is_ascii_hexdigit()));
            }
        }
    }
    #[test]
    fn oneclick_recovers_a_split_installation_without_overwriting_files() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("engine");
        let src = temp.path().join("source");
        fs::create_dir(&root).unwrap();
        fs::create_dir(&src).unwrap();
        let mut catalog = manifest().clone();
        for (file, digest) in catalog.get_mut("oneclick").unwrap() {
            *digest = format!("{:x}", Sha256::digest(file.as_bytes()));
            if file != "dxgi.dll" { fs::write(src.join(file),file.as_bytes()).unwrap(); }
        }
        let files = &catalog["oneclick"];
        let host = root.join("dxgi.dll");
        fs::write(&host,b"other").unwrap();
        assert!(import_group(&root,&src,files,"oneclick").is_err());
        assert_eq!(fs::read(&host).unwrap(),b"other");
        assert_eq!(fs::read_dir(&root).unwrap().count(),1);
        fs::write(&host,b"dxgi.dll").unwrap();
        let split = state(&root,"oneclick",files).unwrap();
        assert!(split.partial && !split.installed && !split.conflict);
        import_group(&root,&src,files,"oneclick").unwrap();
        assert!(files.keys().all(|name| parked(&root.join(name)).is_file()));
        move_file(&parked(&host),&host).unwrap();
        let split = state(&root,"oneclick",files).unwrap();
        assert!(split.installed && split.partial && !split.enabled && !split.conflict);
        fs::write(&host,b"other").unwrap();
        assert!(toggle(&root,&catalog,"oneclick",true).is_err());
        assert_eq!(fs::read(&host).unwrap(),b"other");
        fs::write(&host,b"dxgi.dll").unwrap();
        let ini = root.join("ReShade.ini");
        assert!(!ini.exists());
        toggle(&root,&catalog,"oneclick",true).unwrap();
        assert_eq!(fs::read_to_string(&ini).unwrap(), "[RenoDX.DLSS5]\r\nNRToggleKey=54\r\n");
        assert!(files.keys().all(|name| root.join(name).is_file()));
        toggle(&root,&catalog,"oneclick",false).unwrap();
        let personal = b"[RenoDX.DLSS5]\r\nNRToggleKey=117\r\n";
        fs::write(&ini, personal).unwrap();
        toggle(&root,&catalog,"oneclick",true).unwrap();
        toggle(&root,&catalog,"oneclick",false).unwrap();
        assert_eq!(fs::read(&ini).unwrap(), personal);
        assert!(files.keys().all(|name| parked(&root.join(name)).is_file()));
    }
    #[test]
    fn moves_never_replace_an_existing_file_and_roll_back() {
        let temp=tempfile::tempdir().unwrap();
        let p=|n:&str| temp.path().join(n);
        for n in ["one","two","occupied"] {fs::write(p(n),n).unwrap();}
        assert!(apply_moves(&[(p("one"),p("new")),(p("two"),p("occupied"))]).is_err());
        assert_eq!(fs::read(p("one")).unwrap(),b"one");
        assert_eq!(fs::read(p("occupied")).unwrap(),b"occupied");
        assert!(!p("new").exists());
    }
    #[test]
    fn import_is_inactive_and_does_not_read_music_or_invoke_code() {
        let temp=tempfile::tempdir().unwrap();
        let src=temp.path().join("old");
        let root=temp.path().join("engine");
        for dir in [src.join("mods/our-radio/music"),root.clone()] {fs::create_dir_all(dir).unwrap();}
        fs::write(src.join("mods/our-radio/music/test.mp3"),b"private").unwrap();
        let mut catalog=manifest().clone();
        for (id,group) in &mut catalog {
            // Keep one Kerosene data file so the fixture includes the real
            // settings directory created by the importer on a fresh install.
            group.retain(|file,_|executable(file) || file=="mods/Kerosene/locations.txt");
            for (file,digest) in group.iter_mut() {
                fs::create_dir_all(src.join(file).parent().unwrap()).unwrap();
                fs::write(src.join(file),file.as_bytes()).unwrap();
                *digest=format!("{:x}",Sha256::digest(file.as_bytes()));
            }
            import_group(&root,&src,group,id).unwrap();
            let s=state(&root,id,group).unwrap();
            assert!(s.installed && !s.enabled && !s.conflict);
            assert!(import_group(&root,&src,group,id).is_err());
        }
        assert_eq!(fs::read_dir(root.join("mods/our-radio/music")).unwrap().count(),0);
        assert!(toggle(&root,&catalog,"radio",true).is_err());
        assert!(toggle(&root,&catalog,"reshade",true).is_err());
        toggle(&root,&catalog,"oneclick",true).unwrap();
        assert!(catalog["oneclick"].keys().all(|n| root.join(n).is_file() && !parked(&root.join(n)).exists()));
        toggle(&root,&catalog,"oneclick",false).unwrap();
        for id in GROUPS {toggle(&root,&catalog,id,true).unwrap();}
        let menu=root.join("mods/Kerosene/settings.ini");
        let text=fs::read_to_string(&menu).unwrap();
        assert!(text.contains("menu_key=F4\r\n") && !text.contains("=F7"));
        toggle(&root,&catalog,"kerosene",false).unwrap();
        let personal=b"menu_key=Y\r\nremember=1\r\n";
        fs::write(&menu,personal).unwrap();
        toggle(&root,&catalog,"kerosene",true).unwrap();
        assert_eq!(fs::read(&menu).unwrap(),personal);
        assert!(toggle(&root,&catalog,"host",false).is_err());
        assert!(toggle(&root,&catalog,"reshade",false).is_err());
        for id in GROUPS.into_iter().rev() {toggle(&root,&catalog,id,false).unwrap();}
        fs::write(root.join("dxgi.dll.disabled"),b"changed").unwrap();
        assert!(toggle(&root,&catalog,"oneclick",true).is_err());
        assert!(catalog["oneclick"].keys().all(|n| !root.join(n).exists() && parked(&root.join(n)).is_file()));
        fs::write(root.join("dxgi.dll"),b"other").unwrap();
        assert!(state(&root,"oneclick",&catalog["oneclick"]).unwrap().conflict);
    }
    #[test]
    #[ignore="requires the owner's local files and a separate empty test directory"]
    fn check_local_optional_roundtrip() {
        let source=PathBuf::from(std::env::var_os("RASSOL_TEST_OPTIONAL_SOURCE").unwrap());
        let target=PathBuf::from(std::env::var_os("RASSOL_TEST_OPTIONAL_ROOT").unwrap());
        assert!(check_dir(&target).unwrap() && fs::read_dir(&target).unwrap().next().is_none());
        let base=target.parent().unwrap();
        let all=manifest();
        for id in GROUPS {import_group(&target,&source,&all[id],id).unwrap();}
        for id in GROUPS {toggle(&target,all,id,true).unwrap();}
        assert!(all["oneclick"].keys().all(|name| target.join(name).is_file()));
        assert!(toggle(&target,all,"reshade",false).is_err());
        for id in GROUPS.into_iter().rev() {toggle(&target,all,id,false).unwrap();}
        for id in GROUPS {
            let s=state(&target,id,&all[id]).unwrap();
            assert!(s.installed && !s.enabled && !s.conflict);
        }
        assert!(fs::read_dir(target.join("mods/our-radio/music")).unwrap().next().is_none());
        assert_eq!(fs::read_to_string(target.join("ReShade.ini")).unwrap(), "[RenoDX.DLSS5]\r\nNRToggleKey=54\r\n");
        // The release staging copy is built from the inactive manifest only.
        let menu=target.join("mods/Kerosene/settings.ini");
        assert!(fs::read_to_string(&menu).unwrap().lines().any(|line| line=="menu_key=F4"));
        fs::remove_file(menu).unwrap();
        fs::remove_file(target.join("ReShade.ini")).unwrap();
        assert!(!base.join("dxgi.dll").exists());
    }
}
