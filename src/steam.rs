//! Locating Steam, users, reading/writing shortcuts offline.
use crate::model::{Shortcut, SteamUser, Value};
use crate::vdf;
use anyhow::{Context, Result};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const STEAMID64_BASE: u64 = 76561197960265728;
const MAX_BACKUPS: usize = 5;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
#[cfg(windows)]
const DETACHED_PROCESS: u32 = 0x0000_0008;
#[cfg(windows)]
const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;

/// Steam install dir (HKCU\Software\Valve\Steam\SteamPath, fallback Program Files (x86)\Steam).
pub fn steam_root() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        use winreg::enums::HKEY_CURRENT_USER;
        use winreg::RegKey;
        let from_reg = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey("Software\\Valve\\Steam")
            .and_then(|k| k.get_value::<String, _>("SteamPath"))
            .ok()
            .map(|s| PathBuf::from(s.trim().replace('/', "\\")))
            .filter(|p| !p.as_os_str().is_empty() && p.is_dir());
        if from_reg.is_some() {
            return from_reg;
        }
        let fallback = PathBuf::from(r"C:\Program Files (x86)\Steam");
        if fallback.is_dir() {
            return Some(fallback);
        }
        None
    }
    #[cfg(not(windows))]
    {
        let home = std::env::var_os("HOME")?;
        let p = PathBuf::from(home).join(".steam").join("steam");
        p.is_dir().then_some(p)
    }
}

fn map_get<'a>(m: &'a [(String, Value)], key: &str) -> Option<&'a Value> {
    m.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v)
}

fn str_of(v: Option<&Value>) -> Option<String> {
    match v? {
        Value::Str(s) => Some(s.clone()),
        Value::Int(i) => Some(i.to_string()),
        _ => None,
    }
}

/// account_id -> (persona_name, most_recent, timestamp) from config/loginusers.vdf.
fn login_users(root: &Path) -> Vec<(u32, String, bool, u64)> {
    let path = root.join("config").join("loginusers.vdf");
    let Ok(bytes) = std::fs::read(&path) else { return Vec::new() };
    let text = String::from_utf8_lossy(&bytes);
    let Ok(parsed) = vdf::parse_text(&text) else { return Vec::new() };
    let Some(Value::Map(users)) = map_get(&parsed, "users") else { return Vec::new() };
    users
        .iter()
        .filter_map(|(sid, v)| {
            let Value::Map(m) = v else { return None };
            let sid: u64 = sid.trim().parse().ok()?;
            let account = sid.checked_sub(STEAMID64_BASE)? as u32;
            let name = str_of(map_get(m, "PersonaName")).unwrap_or_default();
            let recent = str_of(map_get(m, "MostRecent")).map(|s| s.trim() == "1").unwrap_or(false);
            let ts = str_of(map_get(m, "Timestamp")).and_then(|s| s.trim().parse().ok()).unwrap_or(0);
            Some((account, name, recent, ts))
        })
        .collect()
}

/// Users with a userdata/<id> folder, names from config/loginusers.vdf. Most recent first.
pub fn users(root: &std::path::Path) -> Vec<SteamUser> {
    let logins = login_users(root);
    let mut out: Vec<(SteamUser, u64)> = Vec::new();
    let Ok(rd) = std::fs::read_dir(root.join("userdata")) else { return Vec::new() };
    for e in rd.flatten() {
        if !e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            continue;
        }
        let name = e.file_name().to_string_lossy().into_owned();
        let Ok(id) = name.parse::<u32>() else { continue };
        if id == 0 {
            continue;
        }
        let info = logins.iter().find(|l| l.0 == id);
        let persona = info
            .map(|l| l.1.clone())
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| format!("User {id}"));
        out.push((
            SteamUser { account_id: id, persona_name: persona, most_recent: info.map(|l| l.2).unwrap_or(false) },
            info.map(|l| l.3).unwrap_or(0),
        ));
    }
    out.sort_by(|(a, ta), (b, tb)| {
        b.most_recent
            .cmp(&a.most_recent)
            .then_with(|| a.persona_name.to_lowercase().cmp(&b.persona_name.to_lowercase()))
            .then_with(|| tb.cmp(ta))
            .then_with(|| a.account_id.cmp(&b.account_id))
    });
    out.into_iter().map(|(u, _)| u).collect()
}

pub fn shortcuts_path(root: &std::path::Path, account_id: u32) -> PathBuf {
    root.join("userdata").join(account_id.to_string()).join("config").join("shortcuts.vdf")
}

/// userdata/<id>/config/grid (created if missing).
pub fn grid_dir(root: &std::path::Path, account_id: u32) -> PathBuf {
    let p = root.join("userdata").join(account_id.to_string()).join("config").join("grid");
    let _ = std::fs::create_dir_all(&p);
    p
}

pub fn load_shortcuts(root: &std::path::Path, account_id: u32) -> Result<Vec<Shortcut>> {
    let path = shortcuts_path(root, account_id);
    let bytes = match std::fs::read(&path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e).with_context(|| format!("reading {}", path.display())),
    };
    vdf::decode_shortcuts(&bytes).with_context(|| format!("parsing {}", path.display()))
}

/// Keep only the `MAX_BACKUPS` newest `shortcuts.vdf.<ts>.bak` files in `dir`.
fn prune_backups(dir: &Path) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut baks: Vec<(u64, PathBuf)> = rd
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let ts = name.strip_prefix("shortcuts.vdf.")?.strip_suffix(".bak")?.parse::<u64>().ok()?;
            Some((ts, e.path()))
        })
        .collect();
    baks.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, p) in baks.into_iter().skip(MAX_BACKUPS) {
        let _ = std::fs::remove_file(p);
    }
}

fn merge(list: &[Shortcut], disk: &[Shortcut], deleted: &[u32]) -> Vec<Shortcut> {
    let mut out: Vec<Shortcut> = list
        .iter()
        .map(|s| {
            let mut s = s.clone();
            if let Some(d) = disk.iter().find(|d| d.appid == s.appid) {
                s.last_play_time = s.last_play_time.max(d.last_play_time);
            }
            s
        })
        .collect();
    let ours: HashSet<u32> = list.iter().map(|s| s.appid).collect();
    let deleted: HashSet<u32> = deleted.iter().copied().collect();
    out.extend(disk.iter().filter(|d| !ours.contains(&d.appid) && !deleted.contains(&d.appid)).cloned());
    out
}

/// Writes shortcuts.vdf atomically after making a timestamped backup.
/// Merges with what's on disk: keeps max(LastPlayTime), keeps disk-only entries
/// unless their appid is in `deleted`. Returns the backup path, if any.
pub fn save_shortcuts(root: &std::path::Path, account_id: u32, list: &[Shortcut], deleted: &[u32]) -> Result<Option<PathBuf>> {
    let path = shortcuts_path(root, account_id);
    let dir = path.parent().expect("shortcuts path has a parent").to_path_buf();
    std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;

    let mut backup = None;
    let mut disk = Vec::new();
    if path.is_file() {
        let bytes = std::fs::read(&path).with_context(|| format!("reading {}", path.display()))?;
        let ts = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let bak = dir.join(format!("shortcuts.vdf.{ts}.bak"));
        std::fs::write(&bak, &bytes).with_context(|| format!("writing backup {}", bak.display()))?;
        prune_backups(&dir);
        backup = Some(bak);
        // A corrupt file on disk is preserved in the backup; don't let it block saving.
        disk = vdf::decode_shortcuts(&bytes).unwrap_or_default();
    }

    let merged = merge(list, &disk, deleted);
    let bytes = vdf::encode_shortcuts(&merged);
    let tmp = dir.join("shortcuts.vdf.tmp");
    std::fs::write(&tmp, &bytes).with_context(|| format!("writing {}", tmp.display()))?;
    std::fs::rename(&tmp, &path).with_context(|| format!("replacing {}", path.display()))?;
    Ok(backup)
}

pub fn is_running() -> bool {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};
    let mut sys = System::new();
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::new());
    let target = if cfg!(windows) { "steam.exe" } else { "steam" };
    sys.processes().values().any(|p| p.name().to_string_lossy().eq_ignore_ascii_case(target))
}

fn steam_exe(root: &Path) -> PathBuf {
    if cfg!(windows) {
        root.join("steam.exe")
    } else {
        root.join("steam.sh")
    }
}

/// `steam.exe -shutdown`, then wait (polling) up to `timeout_secs` for exit. Ok(true) if exited.
pub fn shutdown_and_wait(root: &std::path::Path, timeout_secs: u64) -> Result<bool> {
    if !is_running() {
        return Ok(true);
    }
    let exe = steam_exe(root);
    let mut cmd = Command::new(&exe);
    cmd.arg("-shutdown");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd.spawn().with_context(|| format!("starting {} -shutdown", exe.display()))?;

    let deadline = Instant::now() + Duration::from_secs(timeout_secs);
    loop {
        std::thread::sleep(Duration::from_millis(500));
        if !is_running() {
            // Give Steam a moment to finish flushing its files.
            std::thread::sleep(Duration::from_millis(1500));
            return Ok(true);
        }
        if Instant::now() >= deadline {
            return Ok(false);
        }
    }
}

/// Start Steam detached.
pub fn launch(root: &std::path::Path) -> Result<()> {
    let exe = steam_exe(root);
    let mut cmd = Command::new(&exe);
    cmd.current_dir(root)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
    }
    cmd.spawn().with_context(|| format!("starting {}", exe.display()))?;
    Ok(())
}

/// Build a new shortcut for an executable (name from file stem, quoted exe/start dir, legacy appid,
/// allow_overlay/allow_desktop_config = true).
pub fn new_shortcut(exe_path: &std::path::Path, name: Option<&str>) -> Shortcut {
    let app_name = name
        .map(|n| n.trim().to_string())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| exe_path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default());
    let exe = vdf::quote(&exe_path.to_string_lossy());
    let start_dir = exe_path
        .parent()
        .map(|p| vdf::quote(&p.to_string_lossy()))
        .unwrap_or_default();
    Shortcut {
        appid: vdf::shortcut_appid(&exe, &app_name),
        app_name,
        exe,
        start_dir,
        icon: String::new(),
        allow_overlay: true,
        allow_desktop_config: true,
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(tag: &str) -> PathBuf {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let p = std::env::temp_dir().join(format!("frostshelf-test-{tag}-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(p.join("userdata").join("123").join("config")).unwrap();
        p
    }

    fn sc(appid: u32, name: &str, lpt: u32) -> Shortcut {
        Shortcut { appid, app_name: name.into(), last_play_time: lpt, ..Default::default() }
    }

    #[test]
    fn save_merge_and_backups() {
        let root = temp_root("save");
        assert!(load_shortcuts(&root, 123).unwrap().is_empty());

        // First save: nothing on disk, no backup.
        let first = vec![sc(1, "A", 100), sc(2, "B", 0), sc(3, "C", 0)];
        assert!(save_shortcuts(&root, 123, &first, &[]).unwrap().is_none());
        assert_eq!(load_shortcuts(&root, 123).unwrap(), first);

        // Steam updated play time for A on disk; we edit A (older time), drop C, B stays on disk only.
        let ours = vec![sc(1, "A renamed", 50), sc(4, "D", 7)];
        let bak = save_shortcuts(&root, 123, &ours, &[3]).unwrap().expect("backup");
        assert!(bak.is_file());
        assert_eq!(std::fs::read(&bak).unwrap(), vdf::encode_shortcuts(&first));
        let got = load_shortcuts(&root, 123).unwrap();
        assert_eq!(got, vec![sc(1, "A renamed", 100), sc(4, "D", 7), sc(2, "B", 0)]);
        assert!(!shortcuts_path(&root, 123).with_file_name("shortcuts.vdf.tmp").exists());

        // Backup pruning keeps the 5 newest.
        let cfg = shortcuts_path(&root, 123).parent().unwrap().to_path_buf();
        for ts in 1..=8u64 {
            std::fs::write(cfg.join(format!("shortcuts.vdf.{ts}.bak")), b"x").unwrap();
        }
        save_shortcuts(&root, 123, &got, &[]).unwrap();
        let mut baks: Vec<String> = std::fs::read_dir(&cfg)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.ends_with(".bak"))
            .collect();
        baks.sort();
        assert_eq!(baks.len(), MAX_BACKUPS);
        assert!(!baks.contains(&"shortcuts.vdf.1.bak".to_string()));
        assert!(!baks.contains(&"shortcuts.vdf.2.bak".to_string()));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn users_from_fake_root() {
        let root = temp_root("users");
        std::fs::create_dir_all(root.join("userdata").join("0")).unwrap();
        std::fs::create_dir_all(root.join("userdata").join("456")).unwrap();
        std::fs::create_dir_all(root.join("userdata").join("789")).unwrap();
        std::fs::create_dir_all(root.join("config")).unwrap();
        let sid = STEAMID64_BASE + 456;
        std::fs::write(
            root.join("config").join("loginusers.vdf"),
            format!("\"users\"\n{{\n\t\"{sid}\"\n\t{{\n\t\t\"PersonaName\"\t\"Zed\"\n\t\t\"MostRecent\"\t\"1\"\n\t}}\n}}\n"),
        )
        .unwrap();
        let u = users(&root);
        let ids: Vec<u32> = u.iter().map(|u| u.account_id).collect();
        assert_eq!(ids, vec![456, 123, 789]);
        assert_eq!(u[0].persona_name, "Zed");
        assert!(u[0].most_recent);
        assert_eq!(u[1].persona_name, "User 123");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn new_shortcut_fields() {
        let p = Path::new(r"C:\Games\Cool Game\cool.exe");
        let s = new_shortcut(p, None);
        assert_eq!(s.app_name, "cool");
        assert_eq!(s.exe, format!("\"{}\"", p.display()));
        assert!(s.start_dir.starts_with('"') && s.start_dir.ends_with('"'));
        assert!(s.allow_overlay && s.allow_desktop_config);
        assert_eq!(s.appid, vdf::shortcut_appid(&s.exe, "cool"));
        assert_eq!(new_shortcut(p, Some("Cool Game")).app_name, "Cool Game");
    }

    #[test]
    fn real_steam_smoke() {
        // Read-only; must not fail if Steam isn't installed.
        if let Some(root) = steam_root() {
            let _ = users(&root);
        }
        let _ = is_running();
    }
}
