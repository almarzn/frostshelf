//! Application state, worker plumbing, the app shell (sidebar, top row, bottom bar),
//! sync flow and the settings page. The library / game pages live in `ui_library.rs`, artwork browsing in
//! `ui_artwork.rs`.
use crate::model::{ArtKind, Backdrop, LogoPin, Settings, Shortcut, SteamUser};
use crate::sgdb::{Asset, GameHit};
use crate::theme::space;
use crate::{steam, theme};
use eframe::egui::{self, Align, Align2, Color32, Id, Layout, Margin, Order, RichText, Sense, Vec2};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::Duration;

pub const SETTINGS_KEY: &str = "frostshelf.settings";
pub const SGDB_KEY_URL: &str = "https://www.steamgriddb.com/profile/preferences/api";

// ---------------------------------------------------------------------- layout constants
// Spacing comes from `theme::space` / theme tokens only; the consts below are sizes (or derived offsets).

// Top row.
/// Height of the top row (chevrons, search, sync). The sidebar's wordmark row uses the same height.
const TOP_ROW_H: f32 = 36.0;
/// Padding above / below the top row. The sidebar's top margin is the same, so the wordmark's vertical
/// centre lines up with the search bar's.
const TOP_ROW_PAD_Y: f32 = space::M;
/// Diameter of the round icon buttons (back / forward / reload).
const ICON_BTN: f32 = 32.0;
/// The chevron glyph sits about this far inside its hit circle. The top row starts this much left of
/// PAGE_PAD so the visible chevron lines up with the page title below.
const CHEVRON_INSET: f32 = space::M;
/// Gap between the top row's last control and the window caption buttons.
const CAPTION_GAP: f32 = space::L;
/// Width reserved for the right-hand cluster (reload + sync pill); the search field takes the rest.
const TOP_ACTIONS_W: f32 = 230.0;
/// Left: PAGE_PAD minus the chevron's optical inset. Right: clear of the caption buttons (flush top-right,
/// 34 px tall, so they overlap the row vertically). Vertical padding is smaller than horizontal.
const TOP_ROW_MARGIN: Margin = Margin {
    left: theme::PAGE_PAD - CHEVRON_INSET,
    right: crate::chrome::CONTROLS_W + CAPTION_GAP,
    top: TOP_ROW_PAD_Y,
    bottom: TOP_ROW_PAD_Y,
};
const SEARCH_MIN_W: f32 = 160.0;
const SEARCH_MAX_W: f32 = 480.0;
/// Height of the white "Sync to Steam" pill (matches theme::search_field).
const SYNC_PILL_H: f32 = 34.0;
/// Height of the unsaved-count badge inside the sync pill.
const BADGE_H: f32 = 22.0;

// Sidebar.
/// SIDEBAR_PAD, except the top, which matches the central top row so the wordmark centres on the search bar.
const SIDEBAR_MARGIN: Margin = Margin {
    left: theme::SIDEBAR_PAD.x,
    right: theme::SIDEBAR_PAD.x,
    top: TOP_ROW_PAD_Y,
    bottom: theme::SIDEBAR_PAD.y,
};
// These mirror the geometry of `theme::nav_item` so other rows can share its columns.
/// Inner left padding of a nav item (its icon column starts here).
const NAV_PAD_X: f32 = space::M;
/// Width of a nav item's icon column.
const NAV_ICON_W: f32 = 16.0;
/// Where a nav item's label starts, relative to its left edge.
const NAV_TEXT_X: f32 = NAV_PAD_X + NAV_ICON_W + space::M;
/// Nav item label font size (for truncating game names).
const NAV_FONT_SIZE: f32 = 13.5;
/// Height of the small status lines (Steam running / closed).
const STATUS_LINE_H: f32 = 18.0;
/// Status dot box (toast / Steam status).
const DOT_W: f32 = 10.0;

// Bottom bar.
const BOTTOM_BAR_MARGIN: Margin =
    Margin { left: theme::SIDEBAR_PAD.x, right: theme::SIDEBAR_PAD.x, top: space::S, bottom: space::S };
/// Tall enough for a pill plus the vertical margin.
const BOTTOM_BAR_H: f32 = theme::PILL_H + 2.0 * space::S;
/// Height of a single-line label slot in the bottom bar.
const BAR_LINE_H: f32 = 24.0;
const AUTO_TEXT_MAX_W: f32 = 320.0;
const DISMISS_BTN: f32 = 24.0;
/// Thickness of the progress line along the bottom bar's top edge.
const PROGRESS_H: f32 = 2.0;

// Modals.
const MODAL_W: f32 = 440.0;
const MODAL_SPINNER: f32 = 20.0;

// Settings page.
const SETTINGS_MAX_W: f32 = 640.0;
/// Label column of a settings row: this fraction of the column, at most SETTINGS_LABEL_MAX_W.
const SETTINGS_LABEL_FRAC: f32 = 0.52;
const SETTINGS_LABEL_MAX_W: f32 = 340.0;
/// Label column of the artwork style rows (narrower: the chips need the room).
const STYLE_LABEL_W: f32 = 130.0;
const BACKDROP_COMBO_W: f32 = 170.0;
const LOGO_PIN_COMBO_W: f32 = 150.0;
const KEY_FIELD_MIN_W: f32 = 120.0;
const KEY_FIELD_MAX_W: f32 = 250.0;
/// `theme::toggle` keeps this gap for its label even when the label is empty.
const TOGGLE_LABEL_GAP: f32 = 10.0;

// Empty states.
const EMPTY_ICON_SIZE: f32 = 46.0;
const EMPTY_TEXT_W: f32 = 460.0;
/// Fraction of the free height above an empty state.
const EMPTY_TOP_FRAC: f32 = 0.28;

/// Results sent back from worker threads.
pub enum Msg {
    Init { root: Option<PathBuf>, users: Vec<SteamUser> },
    SteamRunning(bool),
    Loaded { account: u32, grid: PathBuf, result: Result<Vec<Shortcut>, String>, art: Vec<((u32, ArtKind), PathBuf)> },
    ArtScan { account: u32, art: Vec<((u32, ArtKind), PathBuf)> },
    Added(Vec<Shortcut>),
    Picked { appid: u32, field: PickField, path: PathBuf },
    SyncNeedsConfirm,
    SyncStage(String),
    Synced(Result<SyncOutcome, String>),
    Search { appid: u32, auto: bool, result: Result<Vec<GameHit>, String> },
    Matched { appid: u32, game: (u64, String) },
    Assets { key: AssetsKey, result: Result<Vec<Asset>, String> },
    ArtSaved { appid: u32, kind: ArtKind, asset_id: Option<u64>, old: Option<PathBuf>, result: Result<PathBuf, String> },
    ArtRemoved { appid: u32, kind: ArtKind, old: PathBuf, result: Result<(), String> },
    LogoPositioned(Result<(), String>),
    AutoProgress { done: usize, total: usize, current: String },
    AutoDone { saved: usize, failures: Vec<String>, cancelled: bool },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PickField {
    Exe,
    StartDir,
    Icon,
}

pub struct SyncOutcome {
    pub backup: Option<PathBuf>,
    pub reloaded: Result<Vec<Shortcut>, String>,
    pub relaunch_err: Option<String>,
    /// Steam was running and we wrote without restarting it.
    pub steam_left_running: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncMode {
    /// Check whether Steam runs first; ask the user if it does (and auto-restart is on).
    Check,
    Restart,
    Anyway,
}

pub enum SyncState {
    Idle,
    Confirm,
    Running(String),
}

/// Identifies one asset listing request so stale responses can be dropped.
#[derive(Clone, Debug, PartialEq)]
pub struct AssetsKey {
    pub game_id: u64,
    pub kind: ArtKind,
    pub styles: Vec<String>,
    pub animated: bool,
    pub nsfw: bool,
    pub humor: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Clean,
    New,
    Modified,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    Info,
    Success,
    Error,
}

pub struct Toast {
    pub text: String,
    pub kind: ToastKind,
    pub until: f64,
}

pub struct AutoState {
    pub cancel: Arc<AtomicBool>,
    pub done: usize,
    pub total: usize,
    pub current: String,
}

/// SteamGridDB browsing state.
pub struct SgdbState {
    pub term: String,
    pub term_for: Option<u32>,
    pub results: Vec<GameHit>,
    pub results_for: Option<u32>,
    pub show_results: bool,
    pub searching: bool,
    /// Chosen SteamGridDB game (id, name) per shortcut appid (session memory).
    pub chosen: HashMap<u32, (u64, String)>,
    pub auto_searched: HashSet<u32>,
    pub tab: ArtKind,
    pub assets_key: Option<AssetsKey>,
    pub assets: Vec<Asset>,
    pub assets_loading: bool,
    pub assets_error: Option<String>,
    pub downloading: HashSet<(u32, ArtKind)>,
    pub downloading_asset: HashSet<u64>,
}

impl Default for SgdbState {
    fn default() -> Self {
        Self {
            term: String::new(),
            term_for: None,
            results: vec![],
            results_for: None,
            show_results: false,
            searching: false,
            chosen: HashMap::new(),
            auto_searched: HashSet::new(),
            tab: ArtKind::Grid,
            assets_key: None,
            assets: vec![],
            assets_loading: false,
            assets_error: None,
            downloading: HashSet::new(),
            downloading_asset: HashSet::new(),
        }
    }
}

/// Sends messages from a worker and wakes the UI.
#[derive(Clone)]
pub struct Courier {
    tx: Sender<Msg>,
    ctx: egui::Context,
}

impl Courier {
    pub fn send(&self, msg: Msg) -> bool {
        let ok = self.tx.send(msg).is_ok();
        self.ctx.request_repaint();
        ok
    }
}

pub fn err_str(e: anyhow::Error) -> String {
    format!("{e:#}")
}

/// `file://` URI for a local image, as understood by egui_extras' file loader.
pub fn file_uri(path: &Path) -> String {
    format!("file://{}", path.display())
}

/// Which page the central area shows (sidebar navigation, ytm-rs style).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    /// Grid of all non-Steam games.
    Library,
    /// One game: hero, details, artwork.
    Game(u32),
    Settings,
}

pub struct App {
    /// Current page plus back/forward history (top-bar chevrons).
    pub(crate) page: Page,
    pub(crate) back_stack: Vec<Page>,
    pub(crate) fwd_stack: Vec<Page>,
    pub(crate) ctx: egui::Context,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    pub(crate) settings: Settings,
    /// API key that came from SGDB_API_KEY / sgdb_key.txt (not persisted unless edited).
    external_key: Option<String>,
    show_key: bool,
    applied_backdrop: (Backdrop, [u8; 4]),
    effective_backdrop: Backdrop,
    backdrop_error: Option<String>,

    init_done: bool,
    pub(crate) root: Option<PathBuf>,
    users: Vec<SteamUser>,
    pub(crate) account: Option<u32>,
    pub(crate) grid_dir: Option<PathBuf>,
    pub(crate) loading: bool,
    pub(crate) shortcuts: Vec<Shortcut>,
    disk: Vec<Shortcut>,
    disk_index: HashMap<u32, usize>,
    pub(crate) selected: Option<u32>,
    pub(crate) filter: String,
    /// Local artwork per (appid, kind).
    pub(crate) art: HashMap<(u32, ArtKind), PathBuf>,
    pub(crate) steam_running: Option<bool>,
    /// Comma separated tag edit buffer for the selected game.
    pub(crate) tags_buf: (Option<u32>, String),
    pub(crate) sgdb: SgdbState,
    pub(crate) auto: Option<AutoState>,
    sync: SyncState,
    toast: Option<Toast>,
    reload_armed_until: f64,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let mut settings: Settings =
            cc.storage.and_then(|s| eframe::get_value(s, SETTINGS_KEY)).unwrap_or_default();
        // Migrate the light tint from the first release to the darker default.
        if settings.acrylic_tint == [18, 22, 32, 110] {
            settings.acrylic_tint = Settings::default().acrylic_tint;
        }
        let mut external_key = None;
        if settings.sgdb_api_key.trim().is_empty() {
            if let Some(k) = find_external_key() {
                settings.sgdb_api_key = k.clone();
                external_key = Some(k);
            }
        }

        crate::chrome::round_corners(cc);
        let backdrop_result = theme::apply_backdrop!(cc, settings.backdrop, settings.acrylic_tint);
        let (effective_backdrop, backdrop_error) = match backdrop_result {
            Ok(()) => (settings.backdrop, None),
            Err(e) => (Backdrop::None, Some(e)),
        };
        theme::apply(&cc.egui_ctx, effective_backdrop);

        let (tx, rx) = channel();
        let mut app = Self {
            page: Page::Library,
            back_stack: vec![],
            fwd_stack: vec![],
            ctx: cc.egui_ctx.clone(),
            tx,
            rx,
            applied_backdrop: (settings.backdrop, settings.acrylic_tint),
            settings,
            external_key,
            show_key: false,
            effective_backdrop,
            backdrop_error,
            init_done: false,
            root: None,
            users: vec![],
            account: None,
            grid_dir: None,
            loading: false,
            shortcuts: vec![],
            disk: vec![],
            disk_index: HashMap::new(),
            selected: None,
            filter: String::new(),
            art: HashMap::new(),
            steam_running: None,
            tags_buf: (None, String::new()),
            sgdb: SgdbState::default(),
            auto: None,
            sync: SyncState::Idle,
            toast: None,
            reload_armed_until: 0.0,
        };
        app.start_steam_poll();
        app.init_steam();
        app
    }

    // ------------------------------------------------------------------ navigation

    /// Navigate to `page`, pushing the current one on the back stack.
    pub(crate) fn go(&mut self, page: Page) {
        if page == self.page {
            return;
        }
        self.back_stack.push(self.page);
        self.fwd_stack.clear();
        self.set_page(page);
    }

    pub(crate) fn back(&mut self) {
        if let Some(p) = self.back_stack.pop() {
            self.fwd_stack.push(self.page);
            self.set_page(p);
        }
    }

    pub(crate) fn forward(&mut self) {
        if let Some(p) = self.fwd_stack.pop() {
            self.back_stack.push(self.page);
            self.set_page(p);
        }
    }

    fn set_page(&mut self, page: Page) {
        self.page = page;
        if let Page::Game(id) = page {
            self.selected = Some(id);
        }
    }

    /// Drop history entries for games that no longer exist (after remove / reload).
    pub(crate) fn prune_history(&mut self) {
        let alive = |p: &Page, list: &[Shortcut]| match p {
            Page::Game(id) => list.iter().any(|s| s.appid == *id),
            _ => true,
        };
        let list = self.shortcuts.clone();
        self.back_stack.retain(|p| alive(p, &list));
        self.fwd_stack.retain(|p| alive(p, &list));
        if !alive(&self.page, &list) {
            self.page = Page::Library;
        }
    }

    // ------------------------------------------------------------------ workers

    pub(crate) fn courier(&self) -> Courier {
        Courier { tx: self.tx.clone(), ctx: self.ctx.clone() }
    }

    /// Run `f` on a worker thread and deliver its message.
    pub(crate) fn spawn<F>(&self, f: F)
    where
        F: FnOnce() -> Msg + Send + 'static,
    {
        let courier = self.courier();
        std::thread::spawn(move || {
            courier.send(f());
        });
    }

    fn start_steam_poll(&self) {
        let courier = self.courier();
        std::thread::spawn(move || {
            let mut last = None;
            loop {
                let running = steam::is_running();
                if last != Some(running) {
                    last = Some(running);
                    if !courier.send(Msg::SteamRunning(running)) {
                        break;
                    }
                }
                std::thread::sleep(Duration::from_secs(3));
            }
        });
    }

    fn init_steam(&mut self) {
        self.init_done = false;
        self.spawn(|| {
            let root = steam::steam_root();
            let users = root.as_deref().map(steam::users).unwrap_or_default();
            Msg::Init { root, users }
        });
    }

    pub(crate) fn load_account(&mut self, account: u32) {
        let Some(root) = self.root.clone() else { return };
        self.account = Some(account);
        self.settings.last_user = Some(account);
        self.loading = true;
        self.spawn(move || {
            let grid = steam::grid_dir(&root, account);
            let result = steam::load_shortcuts(&root, account).map_err(err_str);
            let art = match &result {
                Ok(list) => scan_art(&grid, list.iter().map(|s| s.appid)),
                Err(_) => vec![],
            };
            Msg::Loaded { account, grid, result, art }
        });
    }

    /// Look for existing local artwork for some appids (e.g. freshly added games).
    pub(crate) fn scan_art_for(&self, appids: Vec<u32>) {
        let (Some(grid), Some(account)) = (self.grid_dir.clone(), self.account) else { return };
        self.spawn(move || Msg::ArtScan { account, art: scan_art(&grid, appids.into_iter()) });
    }

    pub(crate) fn api_key(&self) -> Option<String> {
        let k = self.settings.sgdb_api_key.trim();
        (!k.is_empty()).then(|| k.to_owned())
    }

    // ------------------------------------------------------------------ state helpers

    pub(crate) fn sel_idx(&self) -> Option<usize> {
        let id = self.selected?;
        self.shortcuts.iter().position(|s| s.appid == id)
    }

    pub(crate) fn change_of(&self, s: &Shortcut) -> Change {
        match self.disk_index.get(&s.appid) {
            None => Change::New,
            Some(&i) if self.disk[i] != *s => Change::Modified,
            Some(_) => Change::Clean,
        }
    }

    pub(crate) fn deleted_ids(&self) -> Vec<u32> {
        let current: HashSet<u32> = self.shortcuts.iter().map(|s| s.appid).collect();
        self.disk.iter().map(|s| s.appid).filter(|id| !current.contains(id)).collect()
    }

    pub(crate) fn unsaved_count(&self) -> usize {
        self.shortcuts.iter().filter(|s| self.change_of(s) != Change::Clean).count() + self.deleted_ids().len()
    }

    fn set_from_disk(&mut self, list: Vec<Shortcut>) {
        self.disk_index = list.iter().enumerate().map(|(i, s)| (s.appid, i)).collect();
        self.disk = list.clone();
        self.shortcuts = list;
        if self.sel_idx().is_none() {
            self.selected = None;
        }
        self.tags_buf.0 = None;
        self.prune_history();
    }

    pub(crate) fn busy_syncing(&self) -> bool {
        !matches!(self.sync, SyncState::Idle)
    }

    fn now(&self) -> f64 {
        self.ctx.input(|i| i.time)
    }

    pub(crate) fn toast(&mut self, kind: ToastKind, text: impl Into<String>) {
        let secs = match kind {
            ToastKind::Error => 9.0,
            ToastKind::Success => 6.0,
            ToastKind::Info => 4.0,
        };
        self.toast = Some(Toast { text: text.into(), kind, until: self.now() + secs });
    }

    pub(crate) fn toast_ok(&mut self, text: impl Into<String>) {
        self.toast(ToastKind::Success, text)
    }

    pub(crate) fn toast_err(&mut self, text: impl Into<String>) {
        self.toast(ToastKind::Error, text)
    }

    pub(crate) fn name_of(&self, appid: u32) -> String {
        self.shortcuts.iter().find(|s| s.appid == appid).map(|s| s.app_name.clone()).unwrap_or_default()
    }

    // ------------------------------------------------------------------ messages

    fn drain(&mut self) {
        while let Ok(msg) = self.rx.try_recv() {
            self.handle(msg);
        }
    }

    fn handle(&mut self, msg: Msg) {
        match msg {
            Msg::Init { root, users } => {
                self.init_done = true;
                self.root = root;
                self.users = users;
                if self.root.is_some() {
                    let pick = self
                        .settings
                        .last_user
                        .filter(|id| self.users.iter().any(|u| u.account_id == *id))
                        .or_else(|| self.users.iter().find(|u| u.most_recent).map(|u| u.account_id))
                        .or_else(|| self.users.first().map(|u| u.account_id));
                    if let Some(id) = pick {
                        self.load_account(id);
                    }
                }
            }
            Msg::SteamRunning(r) => self.steam_running = Some(r),
            Msg::Loaded { account, grid, result, art } => {
                if self.account != Some(account) {
                    return;
                }
                self.loading = false;
                self.grid_dir = Some(grid);
                match result {
                    Ok(list) => {
                        self.art = art.into_iter().collect();
                        self.set_from_disk(list);
                    }
                    Err(e) => {
                        self.art.clear();
                        self.set_from_disk(vec![]);
                        self.toast_err(format!("Couldn't read shortcuts.vdf: {e}"));
                    }
                }
            }
            Msg::ArtScan { account, art } => {
                if self.account == Some(account) {
                    self.art.extend(art);
                }
            }
            Msg::Added(list) => {
                let mut added = vec![];
                let mut dupes = 0;
                for s in list {
                    if self.shortcuts.iter().any(|x| x.appid == s.appid) {
                        dupes += 1;
                        continue;
                    }
                    added.push(s.appid);
                    self.shortcuts.push(s);
                }
                if let Some(&last) = added.last() {
                    self.selected = Some(last);
                    if added.len() == 1 {
                        self.go(Page::Game(last));
                    }
                }
                match (added.len(), dupes) {
                    (0, 0) => {}
                    (0, d) => self.toast(ToastKind::Info, format!("Already on your shelf ({d} skipped)")),
                    (n, 0) => self.toast_ok(format!("Added {n} game{} — sync to write them to Steam", plural(n))),
                    (n, d) => self.toast_ok(format!("Added {n} game{} ({d} already present)", plural(n))),
                }
                if !added.is_empty() {
                    self.scan_art_for(added);
                }
            }
            Msg::Picked { appid, field, path } => {
                if let Some(s) = self.shortcuts.iter_mut().find(|s| s.appid == appid) {
                    let p = path.display().to_string();
                    match field {
                        PickField::Exe => {
                            s.exe = crate::vdf::quote(&p);
                            if s.start_dir.trim().is_empty() || s.start_dir == "\"\"" {
                                if let Some(dir) = path.parent() {
                                    s.start_dir = crate::vdf::quote(&dir.display().to_string());
                                }
                            }
                        }
                        PickField::StartDir => s.start_dir = crate::vdf::quote(&p),
                        PickField::Icon => s.icon = p,
                    }
                }
            }
            Msg::SyncNeedsConfirm => self.sync = SyncState::Confirm,
            Msg::SyncStage(s) => {
                if let SyncState::Running(stage) = &mut self.sync {
                    *stage = s;
                }
            }
            Msg::Synced(result) => {
                self.sync = SyncState::Idle;
                match result {
                    Ok(o) => {
                        let n = self.shortcuts.len();
                        match o.reloaded {
                            Ok(list) => self.set_from_disk(list),
                            Err(e) => {
                                let current = self.shortcuts.clone();
                                self.set_from_disk(current);
                                self.toast_err(format!("Saved, but re-reading failed: {e}"));
                                return;
                            }
                        }
                        let mut text = format!("Synced {n} game{} to Steam", plural(n));
                        if let Some(b) = &o.backup {
                            text.push_str(&format!(" · backup: {}", b.display()));
                        }
                        if let Some(e) = o.relaunch_err {
                            self.toast_err(format!("{text}. Couldn't restart Steam: {e}"));
                        } else if o.steam_left_running {
                            self.toast(
                                ToastKind::Info,
                                format!("{text}. Steam is running — restart it to pick up the changes."),
                            );
                        } else {
                            self.toast_ok(text);
                        }
                    }
                    Err(e) => self.toast_err(format!("Sync failed: {e}")),
                }
            }
            Msg::Search { appid, auto, result } => {
                self.sgdb.searching = false;
                match result {
                    Ok(hits) => {
                        if auto && !self.sgdb.chosen.contains_key(&appid) {
                            if let Some(best) = best_hit(&hits) {
                                self.sgdb.chosen.insert(appid, (best.id, best.name.clone()));
                            }
                        }
                        if self.selected == Some(appid) {
                            self.sgdb.show_results = !auto || !self.sgdb.chosen.contains_key(&appid);
                            if !auto && hits.is_empty() {
                                self.toast(ToastKind::Info, "No SteamGridDB matches — try a shorter name");
                            }
                            self.sgdb.results = hits;
                            self.sgdb.results_for = Some(appid);
                        }
                    }
                    Err(e) => {
                        if self.selected == Some(appid) {
                            self.toast_err(format!("SteamGridDB search failed: {e}"));
                        }
                    }
                }
            }
            Msg::Matched { appid, game } => {
                self.sgdb.chosen.entry(appid).or_insert(game);
            }
            Msg::Assets { key, result } => {
                if self.sgdb.assets_key.as_ref() != Some(&key) {
                    return;
                }
                self.sgdb.assets_loading = false;
                match result {
                    Ok(a) => {
                        self.sgdb.assets = a;
                        self.sgdb.assets_error = None;
                    }
                    Err(e) => {
                        self.sgdb.assets.clear();
                        self.sgdb.assets_error = Some(e);
                    }
                }
            }
            Msg::ArtSaved { appid, kind, asset_id, old, result } => {
                self.sgdb.downloading.remove(&(appid, kind));
                if let Some(id) = asset_id {
                    self.sgdb.downloading_asset.remove(&id);
                }
                match result {
                    Ok(path) => {
                        if let Some(old) = old {
                            self.ctx.forget_image(&file_uri(&old));
                        }
                        self.ctx.forget_image(&file_uri(&path));
                        if kind == ArtKind::Icon {
                            if let Some(s) = self.shortcuts.iter_mut().find(|s| s.appid == appid) {
                                s.icon = path.display().to_string();
                            }
                        }
                        self.art.insert((appid, kind), path);
                        if asset_id.is_some() {
                            let name = self.name_of(appid);
                            let extra = if kind == ArtKind::Icon { " — sync to update the shortcut icon" } else { "" };
                            self.toast_ok(format!("{} applied to {name}{extra}", kind.label()));
                        }
                    }
                    Err(e) => self.toast_err(format!("Couldn't save {}: {e}", kind.label().to_lowercase())),
                }
            }
            Msg::ArtRemoved { appid, kind, old, result } => match result {
                Ok(()) => {
                    self.ctx.forget_image(&file_uri(&old));
                    self.art.remove(&(appid, kind));
                    if kind == ArtKind::Icon {
                        let old_s = old.display().to_string();
                        if let Some(s) = self.shortcuts.iter_mut().find(|s| s.appid == appid) {
                            if s.icon == old_s {
                                s.icon.clear();
                            }
                        }
                    }
                    self.toast(ToastKind::Info, format!("{} removed", kind.label()));
                }
                Err(e) => self.toast_err(format!("Couldn't remove {}: {e}", kind.label().to_lowercase())),
            },
            Msg::LogoPositioned(r) => match r {
                Ok(()) => self.toast_ok("Logo position saved"),
                Err(e) => self.toast_err(format!("Couldn't save logo position: {e}")),
            },
            Msg::AutoProgress { done, total, current } => {
                if let Some(a) = &mut self.auto {
                    a.done = done;
                    a.total = total;
                    a.current = current;
                }
            }
            Msg::AutoDone { saved, failures, cancelled } => {
                self.auto = None;
                let head = if cancelled { "Auto-art cancelled" } else { "Auto-art finished" };
                let mut text = format!("{head}: {saved} image{} saved", plural(saved));
                if failures.is_empty() {
                    self.toast_ok(text);
                } else {
                    let shown: Vec<_> = failures.iter().take(3).cloned().collect();
                    text.push_str(&format!(" · {} problem{}: {}", failures.len(), plural(failures.len()), shown.join("; ")));
                    if failures.len() > 3 {
                        text.push('…');
                    }
                    self.toast_err(text);
                }
            }
        }
    }

    // ------------------------------------------------------------------ sync

    pub(crate) fn start_sync(&mut self, mode: SyncMode) {
        let (Some(root), Some(account)) = (self.root.clone(), self.account) else { return };
        let list = self.shortcuts.clone();
        let deleted = self.deleted_ids();
        let auto_restart = self.settings.auto_restart_steam;
        self.sync = SyncState::Running("Preparing…".into());
        let c = self.courier();
        std::thread::spawn(move || {
            let running = steam::is_running();
            if mode == SyncMode::Check && running && auto_restart {
                c.send(Msg::SyncNeedsConfirm);
                return;
            }
            let restart = mode == SyncMode::Restart;
            if restart && running {
                c.send(Msg::SyncStage("Closing Steam…".into()));
                match steam::shutdown_and_wait(&root, 30) {
                    Ok(true) => {}
                    Ok(false) => {
                        c.send(Msg::Synced(Err(
                            "Steam didn't close within 30 seconds, so nothing was written.".into()
                        )));
                        return;
                    }
                    Err(e) => {
                        c.send(Msg::Synced(Err(format!("couldn't close Steam: {}", err_str(e)))));
                        return;
                    }
                }
            }
            c.send(Msg::SyncStage("Writing shortcuts.vdf…".into()));
            let backup = match steam::save_shortcuts(&root, account, &list, &deleted) {
                Ok(b) => b,
                Err(e) => {
                    if restart && running {
                        let _ = steam::launch(&root);
                    }
                    c.send(Msg::Synced(Err(err_str(e))));
                    return;
                }
            };
            c.send(Msg::SyncStage("Reading back…".into()));
            let reloaded = steam::load_shortcuts(&root, account).map_err(err_str);
            let relaunch_err = if restart {
                c.send(Msg::SyncStage("Starting Steam…".into()));
                steam::launch(&root).err().map(err_str)
            } else {
                None
            };
            c.send(Msg::Synced(Ok(SyncOutcome { backup, reloaded, relaunch_err, steam_left_running: running && !restart })));
        });
    }

    fn reload(&mut self) {
        let unsaved = self.unsaved_count();
        let now = self.now();
        if unsaved > 0 && now > self.reload_armed_until {
            self.reload_armed_until = now + 4.0;
            self.toast(
                ToastKind::Info,
                format!("Click Reload again within 4 s to discard {unsaved} unsaved change{}", plural(unsaved)),
            );
            return;
        }
        self.reload_armed_until = 0.0;
        self.ctx.forget_all_images();
        self.sgdb.assets_key = None;
        if let Some(acc) = self.account {
            self.load_account(acc);
        } else {
            self.init_steam();
        }
    }

    // ------------------------------------------------------------------ backdrop

    fn sync_backdrop(&mut self, frame: &eframe::Frame) {
        let wanted = (self.settings.backdrop, self.settings.acrylic_tint);
        if wanted == self.applied_backdrop {
            return;
        }
        self.applied_backdrop = wanted;
        match theme::apply_backdrop!(frame, wanted.0, wanted.1) {
            Ok(()) => {
                self.effective_backdrop = wanted.0;
                self.backdrop_error = None;
            }
            Err(e) => {
                self.effective_backdrop = Backdrop::None;
                self.backdrop_error = Some(e);
            }
        }
        theme::apply(&self.ctx, self.effective_backdrop);
    }

    // ------------------------------------------------------------------ UI: navigation input

    /// Esc / mouse back & forward buttons move through the page history.
    fn nav_input(&mut self, ctx: &egui::Context) {
        if self.busy_syncing() {
            return;
        }
        let (back_btn, fwd_btn) = ctx.input(|i| {
            (i.pointer.button_pressed(egui::PointerButton::Extra1), i.pointer.button_pressed(egui::PointerButton::Extra2))
        });
        // Esc only when nothing else wants it (text field focused, popup / combo open).
        let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape))
            && ctx.memory(|m| m.focused().is_none() && !m.any_popup_open());
        if back_btn || esc {
            self.back();
        } else if fwd_btn {
            self.forward();
        }
    }

    // ------------------------------------------------------------------ UI: sidebar

    fn sidebar(&mut self, ctx: &egui::Context) {
        egui::SidePanel::left("sidebar")
            .exact_width(theme::SIDEBAR_W)
            .resizable(false)
            .show_separator_line(false)
            .frame(theme::chrome_frame(ctx, SIDEBAR_MARGIN))
            .show(ctx, |ui| {
                // Every block below spans the full content width (one left edge); text that has no nav item
                // around it is inset by NAV_PAD_X so it lines up with the nav items' icon column.
                ui.spacing_mut().item_spacing.y = space::S;

                // Settings pinned at the bottom.
                egui::TopBottomPanel::bottom("sidebar_bottom")
                    .frame(egui::Frame::none())
                    .show_separator_line(false)
                    .show_inside(ui, |ui| {
                        if theme::nav_item(ui, "⚙", "Settings", self.page == Page::Settings).clicked() {
                            self.go(Page::Settings);
                        }
                    });

                // Wordmark: same height and top padding as the central top row, and a window drag area.
                let row = egui::Rect::from_min_size(ui.cursor().min, Vec2::new(ui.available_width(), TOP_ROW_H));
                let drag = row + Margin { bottom: 0.0, ..SIDEBAR_MARGIN };
                crate::chrome::drag_region(ui, drag, "sidebar_top");
                ui.allocate_new_ui(egui::UiBuilder::new().max_rect(row).layout(Layout::left_to_right(Align::Center)), |ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.add_space(NAV_PAD_X);
                    // The snowflake sits in the nav icon column, the name where nav labels start.
                    let (icon, _) = ui.allocate_exact_size(Vec2::new(NAV_ICON_W, TOP_ROW_H), Sense::hover());
                    ui.painter().text(
                        icon.center(),
                        Align2::CENTER_CENTER,
                        "❄",
                        egui::FontId::proportional(21.0),
                        theme::ACCENT,
                    );
                    ui.add_space(space::M);
                    ui.label(RichText::new("Frostshelf").font(egui::FontId::new(19.0, theme::bold())).color(theme::TEXT));
                });
                vgap(ui, space::XL);

                // Navigation.
                if theme::nav_item(ui, "▦", "Library", self.page == Page::Library).clicked() {
                    self.go(Page::Library);
                }
                let open_game = match self.page {
                    Page::Game(id) => Some(id),
                    _ => self.selected,
                };
                if let Some(id) = open_game.filter(|id| self.shortcuts.iter().any(|s| s.appid == *id)) {
                    let name = self.name_of(id);
                    let name = if name.trim().is_empty() { "Untitled game".to_owned() } else { name };
                    let max_w = ui.available_width() - NAV_TEXT_X - NAV_PAD_X;
                    let shown = truncate_to_width(ui, &name, &egui::FontId::new(NAV_FONT_SIZE, theme::semibold()), max_w);
                    let resp = theme::nav_item(ui, "▶", &shown, self.page == Page::Game(id));
                    let resp = if shown != name { resp.on_hover_text(&name) } else { resp };
                    if resp.clicked() {
                        self.go(Page::Game(id));
                    }
                }

                // Divider, centred in the XL gap between the two blocks.
                // (The cursor already moved one item spacing past the last nav item.)
                let gap_top = ui.cursor().min.y - ui.spacing().item_spacing.y;
                vgap(ui, space::XL);
                let x = ui.max_rect().x_range().shrink(NAV_PAD_X);
                ui.painter().hline(x, gap_top + space::XL / 2.0, theme::stroke(1.0, theme::white(14)));

                // Steam account.
                inset_row(ui, |ui| {
                    theme::overline(ui, "Steam account");
                });
                if self.root.is_some() && !self.users.is_empty() {
                    self.user_combo(ui);
                } else {
                    inset_row(ui, |ui| {
                        let text = if self.init_done { "No Steam users found" } else { "Looking for Steam…" };
                        ui.label(theme::caption(text));
                    });
                }
                self.steam_status(ui);
            });
    }

    fn user_combo(&mut self, ui: &mut egui::Ui) {
        let label = self
            .account
            .and_then(|a| self.users.iter().find(|u| u.account_id == a))
            .map(user_label)
            .unwrap_or_else(|| "Select a Steam user".to_owned());
        let enabled = self.unsaved_count() == 0 && !self.busy_syncing();
        let mut pick = None;
        let resp = ui.add_enabled_ui(enabled, |ui| {
            // Surface pill look. Text starts at NAV_PAD_X like the overline above it; the pill spans the
            // full sidebar width like the nav items (ComboBox::width is the outer width).
            ui.spacing_mut().button_padding = Vec2::new(NAV_PAD_X, space::S);
            let full = egui::Rounding::same(17.0);
            let w = &mut ui.visuals_mut().widgets;
            for v in [&mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
                v.rounding = full;
            }
            let width = ui.available_width();
            egui::ComboBox::from_id_salt("steam_user")
                .selected_text(RichText::new(label).font(egui::FontId::new(13.5, theme::semibold())))
                .width(width)
                .truncate()
                .show_ui(ui, |ui| {
                    for u in &self.users {
                        if ui.selectable_label(Some(u.account_id) == self.account, user_label(u)).clicked() {
                            pick = Some(u.account_id);
                        }
                    }
                });
        });
        resp.response.on_disabled_hover_text("Sync or reload first — there are unsaved changes.");
        if let Some(id) = pick {
            if Some(id) != self.account {
                self.sgdb = SgdbState { tab: self.sgdb.tab, ..Default::default() };
                self.selected = None;
                self.load_account(id);
            }
        }
    }

    fn steam_status(&self, ui: &mut egui::Ui) {
        let (text, color) = match self.steam_running {
            Some(true) => ("Steam running", theme::GOOD),
            Some(false) => ("Steam closed", theme::TEXT_FAINT),
            None => ("Checking Steam…", theme::TEXT_FAINT),
        };
        // Dot in the nav icon column, text where nav labels start.
        inset_row(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let (r, _) = ui.allocate_exact_size(Vec2::new(NAV_ICON_W, STATUS_LINE_H), Sense::hover());
            paint_status_dot(ui, r.center(), color);
            ui.add_space(space::M);
            ui.label(theme::caption(text));
        })
        .response
        .on_hover_text("Steam rewrites shortcuts.vdf while it runs, so Frostshelf closes it before syncing.");
    }

    // ------------------------------------------------------------------ UI: top row

    fn top_row(&mut self, ui: &mut egui::Ui) {
        // The whole strip, padding included (outside its widgets), drags the borderless window. Registered
        // before the widgets so they keep their clicks.
        let row = egui::Rect::from_min_size(ui.max_rect().min, Vec2::new(ui.max_rect().width(), TOP_ROW_H));
        crate::chrome::drag_region(ui, row + TOP_ROW_MARGIN, "top_row");
        ui.horizontal(|ui| {
            ui.set_min_height(TOP_ROW_H);
            // Spacing is applied after each widget with the value current at that time:
            // XS between the two chevrons, M after the pair.
            ui.spacing_mut().item_spacing.x = space::XS;
            let back = ui.add_enabled_ui(!self.back_stack.is_empty(), |ui| theme::icon_button(ui, "‹", ICON_BTN)).inner;
            if back.on_hover_text("Back").clicked() {
                self.back();
            }
            ui.spacing_mut().item_spacing.x = space::M;
            let fwd = ui.add_enabled_ui(!self.fwd_stack.is_empty(), |ui| theme::icon_button(ui, "›", ICON_BTN)).inner;
            if fwd.on_hover_text("Forward").clicked() {
                self.forward();
            }

            let search_w = (ui.available_width() - TOP_ACTIONS_W).clamp(SEARCH_MIN_W, SEARCH_MAX_W);
            let resp = theme::search_field(ui, &mut self.filter, "Search your shelf", search_w);
            if resp.changed() && self.page != Page::Library {
                self.go(Page::Library);
            }

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = theme::ROW_GAP;
                let unsaved = self.unsaved_count();
                let can_act = self.account.is_some() && !self.busy_syncing();
                let resp = ui.add_enabled_ui(can_act, |ui| sync_pill(ui, unsaved)).inner;
                let resp = resp.on_hover_text(if unsaved > 0 {
                    format!("Write {unsaved} pending change{} to Steam", plural(unsaved))
                } else {
                    "Write your shelf to Steam's shortcuts.vdf".to_owned()
                });
                if resp.clicked() {
                    self.start_sync(SyncMode::Check);
                }

                let armed = self.now() < self.reload_armed_until;
                let reload_tip = if unsaved > 0 {
                    format!("Re-read shortcuts.vdf (discards {unsaved} unsaved change{})", plural(unsaved))
                } else {
                    "Re-read shortcuts.vdf and artwork from disk".to_owned()
                };
                let r = ui
                    .add_enabled_ui(self.init_done && !self.busy_syncing(), |ui| theme::icon_button(ui, "⟳", ICON_BTN))
                    .inner;
                if armed {
                    // Waiting for the confirming second click.
                    ui.painter().circle_stroke(r.rect.center(), ICON_BTN / 2.0 - 1.0, theme::stroke(1.5, theme::WARN));
                    ui.ctx().request_repaint_after(Duration::from_millis(250));
                }
                if r.on_hover_text(reload_tip).clicked() {
                    self.reload();
                }
            });
        });
    }

    // ------------------------------------------------------------------ UI: bottom bar

    fn bottom_bar(&mut self, ctx: &egui::Context) {
        let now = self.now();
        if self.toast.as_ref().is_some_and(|t| t.until < now) {
            self.toast = None;
        }
        if let Some(t) = &self.toast {
            ctx.request_repaint_after(Duration::from_secs_f64((t.until - now).max(0.05)));
        }
        egui::TopBottomPanel::bottom("bottom_bar")
            .exact_height(BOTTOM_BAR_H)
            // Full width under the sidebar, so its horizontal padding is SIDEBAR_PAD.x: the status text starts
            // on the same left edge as the sidebar's nav items and pinned Settings row right above it.
            .frame(theme::chrome_frame(ctx, BOTTOM_BAR_MARGIN))
            .show_separator_line(false)
            .show(ctx, |ui| {
                // Thin progress line along the bar's top edge (outside the padding).
                let bar = ui.max_rect() + BOTTOM_BAR_MARGIN;
                let line = egui::Rect::from_min_size(bar.min, Vec2::new(bar.width(), PROGRESS_H));
                if let Some(a) = &self.auto {
                    let frac = if a.total == 0 { 0.0 } else { a.done as f32 / a.total as f32 };
                    theme::paint_progress_line(ui, line, frac);
                } else if self.busy_syncing() {
                    paint_indeterminate_line(ui, line);
                }

                let mut dismiss = false;
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = theme::ROW_GAP;
                    // Right: auto-art progress.
                    if let Some(a) = &self.auto {
                        let cancel = a.cancel.clone();
                        if theme::pill_button(ui, None, "Cancel", theme::PillKind::Secondary).clicked() {
                            cancel.store(true, std::sync::atomic::Ordering::Relaxed);
                        }
                        let mut text = format!("Auto-art {}/{}", a.done, a.total);
                        if !a.current.is_empty() {
                            text.push_str(&format!("  ·  {}", a.current));
                        }
                        let w = (ui.available_width() * 0.45).min(AUTO_TEXT_MAX_W);
                        ui.allocate_ui_with_layout(Vec2::new(w, BAR_LINE_H), Layout::right_to_left(Align::Center), |ui| {
                            ui.add(egui::Label::new(theme::caption(text)).truncate());
                        });
                    } else if let SyncState::Running(stage) = &self.sync {
                        ui.label(theme::caption(stage.clone()));
                    }

                    // Left: toast / status.
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = theme::ROW_GAP;
                        if let Some(t) = &self.toast {
                            let color = match t.kind {
                                ToastKind::Info => theme::ACCENT,
                                ToastKind::Success => theme::GOOD,
                                ToastKind::Error => theme::BAD,
                            };
                            let (dot, _) = ui.allocate_exact_size(Vec2::splat(DOT_W), Sense::hover());
                            paint_status_dot(ui, dot.center(), color);
                            // Leave room for the dismiss button and the gap before it.
                            let text_w = (ui.available_width() - DISMISS_BTN - theme::ROW_GAP).max(40.0);
                            ui.allocate_ui_with_layout(Vec2::new(text_w, BAR_LINE_H), Layout::left_to_right(Align::Center), |ui| {
                                ui.add(egui::Label::new(RichText::new(&t.text).size(13.0).color(theme::TEXT)).truncate())
                                    .on_hover_text(&t.text);
                            });
                            if theme::icon_button(ui, "✕", DISMISS_BTN).on_hover_text("Dismiss").clicked() {
                                dismiss = true;
                            }
                        } else if self.account.is_some() {
                            let unsaved = self.unsaved_count();
                            let mut s = format!("{} game{}", self.shortcuts.len(), plural(self.shortcuts.len()));
                            if unsaved > 0 {
                                s.push_str(&format!("  ·  {unsaved} unsaved change{}", plural(unsaved)));
                            }
                            if let Some(e) = &self.backdrop_error {
                                s.push_str(&format!("  ·  backdrop unavailable ({e})"));
                            }
                            ui.add(egui::Label::new(theme::caption(s)).truncate());
                        }
                    });
                });
                if dismiss {
                    self.toast = None;
                }
            });
    }

    // ------------------------------------------------------------------ UI: modals

    /// Dim the window and show a centred dialog above everything.
    fn modal(ctx: &egui::Context, id: &str, add: impl FnOnce(&mut egui::Ui)) {
        let screen = ctx.screen_rect();
        egui::Area::new(Id::new((id, "dim"))).order(Order::Foreground).fixed_pos(screen.min).show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(screen.size(), Sense::click_and_drag());
            ui.painter().rect_filled(rect, 0.0, Color32::from_black_alpha(150));
        });
        let frame = egui::Frame::window(&ctx.style())
            .rounding(egui::Rounding::same(16.0))
            .inner_margin(Margin::symmetric(space::XL, space::L))
            .stroke(theme::stroke(1.0, theme::white(10)));
        egui::Window::new(id)
            .id(Id::new(id))
            .order(Order::Tooltip)
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .frame(frame)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .fixed_size([MODAL_W, 0.0])
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing = Vec2::new(theme::ROW_GAP, space::S);
                add(ui);
            });
    }

    /// Overline + title, XS apart, as one block.
    fn modal_heading(ui: &mut egui::Ui, overline: &str, title: &str) {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = space::XS;
            theme::overline(ui, overline);
            Self::modal_title(ui, title);
        });
    }

    fn modal_title(ui: &mut egui::Ui, text: &str) {
        ui.label(RichText::new(text).font(egui::FontId::new(20.0, theme::bold())).color(theme::TEXT));
    }

    fn sync_modals(&mut self, ctx: &egui::Context) {
        match &self.sync {
            SyncState::Idle => {}
            SyncState::Running(stage) => {
                let stage = stage.clone();
                Self::modal(ctx, "sync_running", |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = space::M;
                        ui.add(egui::Spinner::new().size(MODAL_SPINNER).color(theme::ACCENT));
                        Self::modal_title(ui, "Syncing with Steam");
                    });
                    ui.label(RichText::new(stage).color(theme::TEXT_WEAK));
                    vgap(ui, space::L);
                    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), PROGRESS_H), Sense::hover());
                    paint_indeterminate_line(ui, r);
                });
            }
            SyncState::Confirm => {
                let mut choice = None;
                Self::modal(ctx, "sync_confirm", |ui| {
                    Self::modal_heading(ui, "Sync to Steam", "Steam is running");
                    ui.label(RichText::new(
                        "Steam keeps its own copy of your non-Steam shortcuts and writes it back to \
                         shortcuts.vdf when it exits — anything written while it runs is overwritten.",
                    ));
                    ui.label(theme::caption(
                        "Frostshelf can close Steam, write your shelf, then start Steam again. \
                         A backup of the previous file is kept either way.",
                    ));
                    vgap(ui, space::L);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = theme::ROW_GAP;
                        if theme::pill_button(ui, None, "Close Steam, write & relaunch", theme::PillKind::Primary).clicked() {
                            choice = Some(Some(SyncMode::Restart));
                        }
                        if theme::pill_button(ui, None, "Write anyway", theme::PillKind::Secondary).clicked() {
                            choice = Some(Some(SyncMode::Anyway));
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if theme::pill_button(ui, None, "Cancel", theme::PillKind::Ghost).clicked() {
                                choice = Some(None);
                            }
                        });
                    });
                });
                if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                    choice = Some(None);
                }
                match choice {
                    Some(Some(mode)) => self.start_sync(mode),
                    Some(None) => self.sync = SyncState::Idle,
                    None => {}
                }
            }
        }
    }

    // ------------------------------------------------------------------ UI: settings page

    /// The Settings page: a column of sections with label-left / control-right rows. The column starts at the
    /// page's left edge (PAGE_PAD, like every other page title) and is at most SETTINGS_MAX_W wide.
    pub(crate) fn settings_page(&mut self, ui: &mut egui::Ui) {
        let w = ui.available_width().min(SETTINGS_MAX_W);
        ui.allocate_ui_with_layout(Vec2::new(w, 0.0), Layout::top_down(Align::Min), |ui| {
            ui.set_width(w);
            ui.spacing_mut().item_spacing.y = space::XS;
            theme::overline(ui, "Preferences");
            theme::page_title(ui, "Settings");
            vgap(ui, space::L);
            // Inside sections: rows M apart (HEADER_GAP is added explicitly after each header).
            ui.spacing_mut().item_spacing.y = space::M;
            self.settings_sections(ui);
        });
    }

    fn settings_sections(&mut self, ui: &mut egui::Ui) {
        // --- SteamGridDB
        settings_header(ui, "SteamGridDB", None);
        let external = self.external_key.is_some() && self.external_key.as_deref() == Some(self.settings.sgdb_api_key.as_str());
        let show_key = &mut self.show_key;
        let key = &mut self.settings.sgdb_api_key;
        setting_row(
            ui,
            "API key",
            |ui| {
                ui.label(theme::caption("Artwork comes from SteamGridDB and needs a free API key."));
                ui.hyperlink_to(RichText::new("Get your API key ↗").size(12.5), SGDB_KEY_URL);
                if external {
                    ui.label(theme::caption("Loaded from SGDB_API_KEY / sgdb_key.txt (not stored)."));
                }
            },
            |ui| {
                let eye = if *show_key { "Hide" } else { "Show" };
                if theme::pill_button(ui, None, eye, theme::PillKind::Ghost).clicked() {
                    *show_key = !*show_key;
                }
                // Text padding: more horizontal than vertical. desired_width is the inner width.
                let margin = Vec2::new(space::M, space::S);
                let w = (ui.available_width() - 2.0 * margin.x).clamp(KEY_FIELD_MIN_W, KEY_FIELD_MAX_W);
                ui.add(
                    egui::TextEdit::singleline(key)
                        .password(!*show_key)
                        .hint_text("Paste your API key")
                        .margin(margin)
                        .desired_width(w),
                );
            },
        );
        section_gap(ui);

        // --- Appearance
        settings_header(ui, "Appearance", None);
        let backdrop = &mut self.settings.backdrop;
        setting_row(
            ui,
            "Window backdrop",
            |ui| {
                ui.label(theme::caption("Windows 11 material behind the app."));
            },
            |ui| {
                egui::ComboBox::from_id_salt("backdrop").selected_text(theme::backdrop_label(*backdrop)).width(BACKDROP_COMBO_W).show_ui(
                    ui,
                    |ui| {
                        for b in [Backdrop::Acrylic, Backdrop::Mica, Backdrop::Tabbed, Backdrop::None] {
                            ui.selectable_value(backdrop, b, theme::backdrop_label(b));
                        }
                    },
                );
            },
        );
        if self.settings.backdrop == Backdrop::Acrylic {
            let tint = &mut self.settings.acrylic_tint;
            setting_row(
                ui,
                "Acrylic tint",
                |ui| {
                    ui.label(theme::caption("Colour and strength of the acrylic blur."));
                },
                |ui| {
                    let [r, g, b, a] = *tint;
                    let mut c = Color32::from_rgba_unmultiplied(r, g, b, a);
                    if egui::color_picker::color_edit_button_srgba(ui, &mut c, egui::color_picker::Alpha::OnlyBlend).changed() {
                        *tint = c.to_srgba_unmultiplied();
                    }
                },
            );
        }
        if let Some(e) = &self.backdrop_error {
            ui.label(RichText::new(format!("This backdrop isn't available here: {e}")).size(12.5).color(theme::WARN));
        }
        section_gap(ui);

        // --- Artwork preferences
        settings_header(ui, "Artwork", Some("Preferred styles per slot. None selected = any style."));
        for kind in ArtKind::ALL {
            let settings = &mut self.settings;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.allocate_ui_with_layout(Vec2::new(STYLE_LABEL_W, theme::CHIP_H), Layout::left_to_right(Align::Center), |ui| {
                    ui.set_width(STYLE_LABEL_W);
                    ui.label(RichText::new(kind.label()).color(theme::TEXT));
                });
                ui.allocate_ui_with_layout(
                    Vec2::new(ui.available_width(), theme::CHIP_H),
                    Layout::left_to_right(Align::Center).with_main_wrap(true),
                    |ui| {
                        ui.spacing_mut().item_spacing = Vec2::splat(theme::ROW_GAP);
                        style_chips(ui, settings, kind);
                    },
                );
            });
        }
        let toggles = [
            ("Animated", "Include animated images (WebP / APNG).", &mut self.settings.animated),
            ("NSFW", "Include artwork tagged as adult content.", &mut self.settings.nsfw),
            ("Humor", "Include joke / meme artwork.", &mut self.settings.humor),
        ];
        for (label, hint, value) in toggles {
            setting_row(
                ui,
                label,
                |ui| {
                    ui.label(theme::caption(hint));
                },
                |ui| {
                    trailing_toggle(ui, value);
                },
            );
        }
        let settings = &mut self.settings;
        setting_row(
            ui,
            "Logo position",
            |ui| {
                ui.label(theme::caption("Where Steam places the logo on the hero banner."));
            },
            |ui| {
                egui::ComboBox::from_id_salt("settings_logo_pin").selected_text(pin_label(settings.logo_pin)).width(LOGO_PIN_COMBO_W).show_ui(
                    ui,
                    |ui| {
                        for p in LOGO_PINS {
                            ui.selectable_value(&mut settings.logo_pin, p, pin_label(p));
                        }
                    },
                );
            },
        );
        setting_row(
            ui,
            "Logo width",
            |ui| {
                ui.label(theme::caption("Logo size relative to the hero width."));
            },
            |ui| {
                ui.add(egui::Slider::new(&mut settings.logo_width_pct, 10.0..=100.0).suffix(" %").fixed_decimals(0));
            },
        );
        section_gap(ui);

        // --- Steam
        settings_header(ui, "Steam", None);
        let auto_restart = &mut self.settings.auto_restart_steam;
        setting_row(
            ui,
            "Close & relaunch Steam when syncing",
            |ui| {
                ui.label(theme::caption(
                    "Steam overwrites shortcuts.vdf on exit, so Frostshelf offers to restart it around a sync.",
                ));
            },
            |ui| {
                trailing_toggle(ui, auto_restart);
            },
        );
        let folder = self.root.as_ref().map(|r| r.display().to_string());
        setting_row(
            ui,
            "Steam folder",
            |ui| {
                let text = folder.as_deref().unwrap_or("Not found");
                ui.add(egui::Label::new(theme::caption(text)).wrap());
            },
            |_| {},
        );
    }

    // ------------------------------------------------------------------ UI: central

    fn central(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default().frame(theme::central_frame(ctx)).show(ctx, |ui| {
            egui::Frame::none().inner_margin(TOP_ROW_MARGIN).show(ui, |ui| self.top_row(ui));

            let page = self.page;
            if page != Page::Settings && self.empty_states(ui) {
                return;
            }
            let salt = match page {
                Page::Library => Id::new("page_library"),
                Page::Game(id) => Id::new(("page_game", id)),
                Page::Settings => Id::new("page_settings"),
            };
            egui::ScrollArea::vertical().id_salt(salt).auto_shrink([false, false]).show(ui, |ui| {
                theme::page_frame().show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    match page {
                        Page::Library => self.library_page(ui),
                        Page::Game(id) => self.game_page(ui, id),
                        Page::Settings => self.settings_page(ui),
                    }
                });
            });
        });
    }

    /// Shows a full-page empty state if there is nothing to browse yet; returns true if it did.
    fn empty_states(&mut self, ui: &mut egui::Ui) -> bool {
        if !self.init_done {
            empty_state(ui, None, "Looking for Steam…", "");
            return true;
        }
        if self.root.is_none() {
            let retry = empty_state(
                ui,
                Some("Retry"),
                "Steam wasn't found",
                "Frostshelf looks for Steam via the registry (HKCU\\Software\\Valve\\Steam) and in \
                 Program Files (x86)\\Steam. Install Steam and sign in once, then retry.",
            );
            if retry {
                self.init_steam();
            }
            return true;
        }
        if self.users.is_empty() {
            let retry = empty_state(
                ui,
                Some("Retry"),
                "No Steam users yet",
                "Sign in to Steam at least once so it creates your userdata folder, then retry.",
            );
            if retry {
                self.init_steam();
            }
            return true;
        }
        if self.loading {
            empty_state(ui, None, "Reading your shortcuts…", "");
            return true;
        }
        if self.account.is_none() {
            empty_state(ui, None, "Pick a Steam account", "Choose an account in the sidebar to see its non-Steam games.");
            return true;
        }
        false
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        self.drain();
        self.sync_backdrop(frame);
        self.nav_input(ctx);

        self.bottom_bar(ctx);
        self.sidebar(ctx);
        self.central(ctx);
        self.sync_modals(ctx);
        crate::chrome::caption_buttons(ctx);
        crate::chrome::edge_resize(ctx);
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        let mut s = self.settings.clone();
        if self.external_key.as_deref() == Some(s.sgdb_api_key.as_str()) {
            s.sgdb_api_key.clear();
        }
        eframe::set_value(storage, SETTINGS_KEY, &s);
    }

    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        if self.effective_backdrop == Backdrop::None {
            visuals.panel_fill.to_normalized_gamma_f32()
        } else {
            [0.0; 4]
        }
    }
}

// ---------------------------------------------------------------------- free helpers

const LOGO_PINS: [LogoPin; 5] =
    [LogoPin::BottomLeft, LogoPin::UpperLeft, LogoPin::CenterCenter, LogoPin::UpperCenter, LogoPin::BottomCenter];

/// Shorten `text` with an ellipsis so it fits `max_w` when laid out in `font`.
fn truncate_to_width(ui: &egui::Ui, text: &str, font: &egui::FontId, max_w: f32) -> String {
    let width = |s: &str| ui.fonts(|f| f.layout_no_wrap(s.to_owned(), font.clone(), Color32::WHITE).size().x);
    if width(text) <= max_w {
        return text.to_owned();
    }
    let chars: Vec<char> = text.chars().collect();
    let (mut lo, mut hi) = (0usize, chars.len());
    // Largest prefix length whose "prefix…" still fits.
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        let s: String = chars[..mid].iter().collect::<String>().trim_end().to_owned() + "…";
        if width(&s) <= max_w {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    chars[..lo].iter().collect::<String>().trim_end().to_owned() + "…"
}

/// The white "Sync to Steam" pill with an inset dark count badge for unsaved changes.
fn sync_pill(ui: &mut egui::Ui, unsaved: usize) -> egui::Response {
    let h = SYNC_PILL_H;
    let galley = ui.painter().layout_no_wrap(
        "Sync to Steam".to_owned(),
        egui::FontId::new(13.5, theme::semibold()),
        theme::ON_ACCENT,
    );
    let badge = (unsaved > 0).then(|| {
        let txt = if unsaved > 99 { "99+".to_owned() } else { unsaved.to_string() };
        ui.painter().layout_no_wrap(txt, egui::FontId::new(11.0, theme::semibold()), Color32::WHITE)
    });
    // The badge is inset by the same amount on top, bottom and right; it is at least round.
    let badge_inset = (h - BADGE_H) / 2.0;
    let badge_w = badge.as_ref().map(|g| (g.size().x + 2.0 * space::S).max(BADGE_H));
    let right_pad = match badge_w {
        Some(bw) => space::S + bw + badge_inset,
        None => theme::PILL_PAD_X,
    };
    let size = Vec2::new(theme::PILL_PAD_X + galley.size().x + right_pad, h);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        p.rect_filled(rect, egui::Rounding::same(h / 2.0), Color32::WHITE);
        if resp.hovered() && ui.is_enabled() {
            p.rect_filled(rect, egui::Rounding::same(h / 2.0), Color32::from_black_alpha(26));
        }
        let tp = egui::pos2(rect.left() + theme::PILL_PAD_X, rect.center().y - galley.size().y / 2.0);
        p.galley(tp, galley, theme::ON_ACCENT);
        if let (Some(g), Some(bw)) = (badge, badge_w) {
            let br = egui::Rect::from_min_size(
                egui::pos2(rect.right() - badge_inset - bw, rect.center().y - BADGE_H / 2.0),
                Vec2::new(bw, BADGE_H),
            );
            p.rect_filled(br, egui::Rounding::same(BADGE_H / 2.0), theme::ON_ACCENT);
            p.galley(br.center() - g.size() / 2.0, g, Color32::WHITE);
        }
    }
    if ui.is_enabled() {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

/// An animated (indeterminate) thin progress line, for work without a known length.
fn paint_indeterminate_line(ui: &egui::Ui, rect: egui::Rect) {
    let p = ui.painter().with_clip_rect(rect);
    p.rect_filled(rect, egui::Rounding::ZERO, theme::white(14));
    let t = ui.input(|i| i.time) as f32;
    let seg = rect.width() * 0.28;
    let x = rect.left() - seg + (rect.width() + seg) * (t * 0.6).fract();
    p.rect_filled(egui::Rect::from_min_size(egui::pos2(x, rect.top()), Vec2::new(seg, rect.height())), egui::Rounding::ZERO, theme::ACCENT);
    ui.ctx().request_repaint();
}

/// Settings section header (+ optional description XS below it), then HEADER_GAP to the content.
fn settings_header(ui: &mut egui::Ui, title: &str, description: Option<&str>) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = space::XS;
        theme::section_header(ui, title);
        if let Some(d) = description {
            ui.label(theme::caption(d));
        }
    });
    vgap(ui, theme::HEADER_GAP);
}

/// A settings row: label (+ optional description lines from `left`, XS apart) in the label column, control(s)
/// right-aligned so they end exactly at the column's right edge. Rows are spaced by the parent's item spacing.
fn setting_row(ui: &mut egui::Ui, label: &str, left: impl FnOnce(&mut egui::Ui), right: impl FnOnce(&mut egui::Ui)) {
    let w = ui.available_width();
    ui.allocate_ui_with_layout(Vec2::new(w, 0.0), Layout::left_to_right(Align::Min), |ui| {
        let lw = (w * SETTINGS_LABEL_FRAC).min(SETTINGS_LABEL_MAX_W);
        ui.allocate_ui_with_layout(Vec2::new(lw, 0.0), Layout::top_down(Align::Min), |ui| {
            ui.set_width(lw);
            // At least as tall as a control, so single-line rows centre their control on the label.
            ui.set_min_height(theme::PILL_H);
            ui.spacing_mut().item_spacing.y = space::XS;
            ui.label(RichText::new(label).size(14.0).color(theme::TEXT));
            left(ui);
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = theme::ROW_GAP;
            right(ui);
        });
    });
}

/// `theme::toggle` without a label, shifted right by the label gap it still reserves, so the switch track
/// ends exactly at the right edge (use inside a right-to-left layout).
fn trailing_toggle(ui: &mut egui::Ui, on: &mut bool) -> egui::Response {
    let max = ui.max_rect().translate(Vec2::new(TOGGLE_LABEL_GAP, 0.0));
    let mut child = ui.new_child(
        egui::UiBuilder::new().id_salt("trailing_toggle").max_rect(max).layout(Layout::right_to_left(Align::Center)),
    );
    let resp = theme::toggle(&mut child, on, "");
    // Reserve the visible part in the real layout.
    ui.allocate_exact_size(Vec2::new(resp.rect.width() - TOGGLE_LABEL_GAP, resp.rect.height()), Sense::hover());
    resp
}

/// Vertical space between settings sections (instead of separator lines).
fn section_gap(ui: &mut egui::Ui) {
    vgap(ui, theme::SECTION_GAP);
}

/// Make the gap between the previous widget and the next one exactly `total`, accounting for the item spacing
/// that was already added after the previous widget (so spacing never stacks).
fn vgap(ui: &mut egui::Ui, total: f32) {
    let already = ui.spacing().item_spacing.y;
    ui.add_space((total - already).max(0.0));
}

/// A sidebar row whose content starts at NAV_PAD_X, i.e. on the nav items' icon column.
fn inset_row<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> egui::InnerResponse<R> {
    ui.horizontal(|ui| {
        ui.add_space(NAV_PAD_X);
        add(ui)
    })
}

/// Small status dot with a soft halo (toast kind, Steam running).
fn paint_status_dot(ui: &egui::Ui, center: egui::Pos2, color: Color32) {
    ui.painter().circle_filled(center, 6.0, color.gamma_multiply(0.22));
    ui.painter().circle_filled(center, 3.5, color);
}

pub fn plural(n: usize) -> &'static str {
    if n == 1 {
        ""
    } else {
        "s"
    }
}

fn user_label(u: &SteamUser) -> String {
    if u.persona_name.trim().is_empty() {
        format!("Account {}", u.account_id)
    } else {
        u.persona_name.clone()
    }
}

pub fn best_hit(hits: &[GameHit]) -> Option<&GameHit> {
    hits.iter().find(|h| h.verified).or_else(|| hits.first())
}

fn scan_art(grid: &Path, appids: impl Iterator<Item = u32>) -> Vec<((u32, ArtKind), PathBuf)> {
    let mut out = vec![];
    for appid in appids {
        for kind in ArtKind::ALL {
            if let Some(p) = crate::artwork::existing(grid, appid, kind) {
                out.push(((appid, kind), p));
            }
        }
    }
    out
}

/// SGDB key from the environment or a `sgdb_key.txt` next to the exe / in the current dir.
fn find_external_key() -> Option<String> {
    if let Ok(k) = std::env::var("SGDB_API_KEY") {
        let k = k.trim();
        if !k.is_empty() {
            return Some(k.to_owned());
        }
    }
    let mut candidates = vec![];
    if let Some(dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)) {
        candidates.push(dir.join("sgdb_key.txt"));
    }
    candidates.push(PathBuf::from("sgdb_key.txt"));
    candidates.into_iter().find_map(|p| {
        let s = std::fs::read_to_string(p).ok()?;
        let s = s.trim();
        (!s.is_empty()).then(|| s.to_owned())
    })
}

/// Style chips bound to `settings.styles_for_mut(kind)`.
pub fn style_chips(ui: &mut egui::Ui, settings: &mut Settings, kind: ArtKind) {
    for style in kind.styles() {
        let on = settings.styles_for(kind).iter().any(|s| s == style);
        if theme::chip(ui, on, &style.replace('_', " ")).clicked() {
            let list = settings.styles_for_mut(kind);
            if on {
                list.retain(|s| s != style);
            } else {
                list.push((*style).to_owned());
            }
        }
    }
}

pub fn pin_label(p: LogoPin) -> &'static str {
    match p {
        LogoPin::BottomLeft => "Bottom left",
        LogoPin::UpperLeft => "Upper left",
        LogoPin::CenterCenter => "Center",
        LogoPin::UpperCenter => "Upper center",
        LogoPin::BottomCenter => "Bottom center",
    }
}

/// Centred empty state; returns true if the optional button was clicked.
/// Icon / spinner, title and body are S apart; the button follows the text after L.
pub fn empty_state(ui: &mut egui::Ui, button: Option<&str>, title: &str, body: &str) -> bool {
    let mut clicked = false;
    ui.vertical_centered(|ui| {
        ui.spacing_mut().item_spacing.y = space::S;
        ui.add_space((ui.available_height() * EMPTY_TOP_FRAC).max(space::XL));
        if button.is_none() && body.is_empty() {
            ui.spinner();
        } else {
            ui.label(RichText::new("❄").size(EMPTY_ICON_SIZE).color(theme::ACCENT.gamma_multiply(0.8)));
        }
        ui.label(RichText::new(title).font(egui::FontId::new(20.0, theme::semibold())));
        if !body.is_empty() {
            ui.set_max_width(EMPTY_TEXT_W);
            ui.label(RichText::new(body).color(theme::TEXT_WEAK));
        }
        if let Some(b) = button {
            vgap(ui, space::L);
            clicked = theme::primary_button(ui, b).clicked();
        }
    });
    clicked
}
