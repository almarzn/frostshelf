//! Shared types. Every module depends on these; keep them stable.
use serde::{Deserialize, Serialize};

/// One value inside Valve's binary KeyValues (shortcuts.vdf).
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Map(Vec<(String, Value)>), // 0x00
    Str(String),               // 0x01
    Int(i32),                  // 0x02
    Float(f32),                // 0x03
    U64(u64),                  // 0x07
}

/// A non-Steam game as stored in userdata/<id>/config/shortcuts.vdf.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shortcut {
    /// Unsigned 32-bit shortcut id (stored on disk as signed int "appid").
    /// Artwork files in config/grid are named after this number.
    pub appid: u32,
    pub app_name: String,
    /// Executable path, stored quoted on disk, e.g. "\"C:\\Games\\x.exe\"".
    pub exe: String,
    /// Working dir, stored quoted on disk.
    pub start_dir: String,
    /// Absolute path to an icon image (png/ico/exe), unquoted.
    pub icon: String,
    pub shortcut_path: String,
    pub launch_options: String,
    pub is_hidden: bool,
    pub allow_desktop_config: bool,
    pub allow_overlay: bool,
    pub open_vr: bool,
    pub devkit: bool,
    pub devkit_game_id: String,
    pub devkit_override_app_id: i32,
    pub last_play_time: u32,
    pub flatpak_app_id: String,
    pub sortas: String,
    pub tags: Vec<String>,
    /// Unknown keys, preserved verbatim for round-tripping.
    pub extra: Vec<(String, Value)>,
}

#[derive(Clone, Debug)]
pub struct SteamUser {
    /// 32-bit account id = the folder name in userdata/.
    pub account_id: u32,
    pub persona_name: String,
    pub most_recent: bool,
}

/// The five artwork slots Steam's library uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ArtKind {
    Grid,     // portrait capsule 600x900  -> {appid}p.ext
    WideGrid, // horizontal 920x430        -> {appid}.ext
    Hero,     // library banner 1920x620   -> {appid}_hero.ext
    Logo,     // transparent logo          -> {appid}_logo.png
    Icon,     // icon                      -> {appid}_icon.png (+ shortcut.icon)
}

impl ArtKind {
    pub const ALL: [ArtKind; 5] = [ArtKind::Grid, ArtKind::WideGrid, ArtKind::Hero, ArtKind::Logo, ArtKind::Icon];
    pub fn label(self) -> &'static str {
        match self {
            ArtKind::Grid => "Capsule",
            ArtKind::WideGrid => "Wide capsule",
            ArtKind::Hero => "Hero",
            ArtKind::Logo => "Logo",
            ArtKind::Icon => "Icon",
        }
    }
    /// Styles SteamGridDB accepts for this kind.
    pub fn styles(self) -> &'static [&'static str] {
        match self {
            ArtKind::Grid | ArtKind::WideGrid => &["alternate", "blurred", "white_logo", "material", "no_logo"],
            ArtKind::Hero => &["alternate", "blurred", "material"],
            ArtKind::Logo => &["official", "white", "black", "custom"],
            ArtKind::Icon => &["official", "custom"],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Backdrop {
    Acrylic,
    Mica,
    Tabbed,
    None,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LogoPin {
    BottomLeft,
    UpperLeft,
    CenterCenter,
    UpperCenter,
    BottomCenter,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub sgdb_api_key: String,
    pub backdrop: Backdrop,
    /// RGBA tint for the acrylic backdrop.
    pub acrylic_tint: [u8; 4],
    /// Preferred styles per kind (subset of ArtKind::styles). Empty = any.
    pub grid_styles: Vec<String>,
    pub wide_styles: Vec<String>,
    pub hero_styles: Vec<String>,
    pub logo_styles: Vec<String>,
    pub icon_styles: Vec<String>,
    pub animated: bool,
    pub nsfw: bool,
    pub humor: bool,
    pub logo_pin: LogoPin,
    /// Logo width as percent of the hero (Steam's nWidthPct).
    pub logo_width_pct: f32,
    /// Close Steam before writing shortcuts.vdf and relaunch afterwards.
    pub auto_restart_steam: bool,
    pub last_user: Option<u32>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            sgdb_api_key: String::new(),
            backdrop: Backdrop::Acrylic,
            acrylic_tint: [12, 12, 14, 200],
            grid_styles: vec![],
            wide_styles: vec![],
            hero_styles: vec![],
            logo_styles: vec![],
            icon_styles: vec![],
            animated: false,
            nsfw: false,
            humor: true,
            logo_pin: LogoPin::BottomLeft,
            logo_width_pct: 50.0,
            auto_restart_steam: true,
            last_user: None,
        }
    }
}

impl Settings {
    pub fn styles_for(&self, kind: ArtKind) -> &Vec<String> {
        match kind {
            ArtKind::Grid => &self.grid_styles,
            ArtKind::WideGrid => &self.wide_styles,
            ArtKind::Hero => &self.hero_styles,
            ArtKind::Logo => &self.logo_styles,
            ArtKind::Icon => &self.icon_styles,
        }
    }
    pub fn styles_for_mut(&mut self, kind: ArtKind) -> &mut Vec<String> {
        match kind {
            ArtKind::Grid => &mut self.grid_styles,
            ArtKind::WideGrid => &mut self.wide_styles,
            ArtKind::Hero => &mut self.hero_styles,
            ArtKind::Logo => &mut self.logo_styles,
            ArtKind::Icon => &mut self.icon_styles,
        }
    }
}
