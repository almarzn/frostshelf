//! Library page (grid of capsule cards) and the per-game page (hero, actions, details, artwork).
use crate::app::{file_uri, App, Change, Msg, Page, PickField, ToastKind};
use crate::model::{ArtKind, Shortcut};
use crate::theme::{self, space, Fit, ImgState, PillKind};
use crate::{steam, vdf};
use eframe::egui::{self, Align, Align2, Color32, FontId, Layout, RichText, Rounding, Sense, Vec2};

// ---- sizes (not spacing; spacing always comes from `theme::space` / theme constants)

/// Target capsule width (Steam portrait grid art is 2:3); cards stretch a little to fill the row.
const CARD_W: f32 = 150.0;
/// Never shrink a card below this.
const CARD_MIN_W: f32 = 60.0;
/// Grid art aspect (height / width).
const CARD_ASPECT: f32 = 1.5;
/// The card caption is drawn 1px in from the card edge, so titles get 2px less room.
const CARD_TEXT_SLACK: f32 = 2.0;
/// Width of the label column on the game page.
const LABEL_W: f32 = 140.0;
/// Max width of the details form, so fields don't stretch across huge windows.
const FORM_MAX_W: f32 = 860.0;
/// Below this width the library's chips and action pills go on two rows.
const TOOLBAR_INLINE_MIN_W: f32 = 860.0;
/// Max width of the text in an empty state.
const EMPTY_TEXT_W: f32 = 460.0;
/// Hero banner height range and the art's native aspect (1920x620).
const HERO_MIN_H: f32 = 220.0;
const HERO_MAX_H: f32 = 320.0;
const HERO_ASPECT: f32 = 620.0 / 1920.0;
/// Under this hero width the fallback title uses the smaller size.
const HERO_NARROW_W: f32 = 520.0;
/// Drop shadow offset of the hero's fallback title.
const HERO_SHADOW_Y: f32 = 2.0;

// ---- spacing (all tokens)

/// Text/logo/badges inside the hero: more horizontal than vertical inset, on every side that has content.
const HERO_PAD: Vec2 = Vec2::new(space::XL, space::L);
/// Inset of status badges from the corner of a card's artwork.
const CARD_BADGE_INSET: f32 = space::S;
/// Gap between neighbouring status badges (cards and hero).
const BADGE_GAP: f32 = space::XS;
/// Inner margin of the details text fields (x > y).
const FIELD_MARGIN: Vec2 = Vec2::new(space::M, space::S);
/// Distance from the content above to an empty state's icon.
const EMPTY_TOP: f32 = space::XXXL;

/// Make the distance from the previous widget to the next one exactly `g`
/// (the ui's `item_spacing.y` is already added after every widget, so it isn't stacked on top).
fn gap(ui: &mut egui::Ui, g: f32) {
    ui.add_space((g - ui.spacing().item_spacing.y).max(0.0));
}

/// Library filter chips. Kept in egui temp memory, not in `App`.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum LibFilter {
    #[default]
    All,
    MissingArt,
    Unsaved,
    Hidden,
}

impl LibFilter {
    const ALL: [LibFilter; 4] = [LibFilter::All, LibFilter::MissingArt, LibFilter::Unsaved, LibFilter::Hidden];

    fn label(self) -> &'static str {
        match self {
            LibFilter::All => "All",
            LibFilter::MissingArt => "Missing art",
            LibFilter::Unsaved => "Unsaved",
            LibFilter::Hidden => "Hidden",
        }
    }
}

fn lib_filter_id() -> egui::Id {
    egui::Id::new("frostshelf.library.filter")
}

enum CardAction {
    Open(u32),
    Remove(u32),
    AutoArt(u32),
}

/// File name of a (possibly quoted) exe path, e.g. `"C:\Games\x.exe"` -> `x.exe`.
fn exe_file_name(exe: &str) -> String {
    let path = vdf::unquote(exe);
    let trimmed = path.trim().trim_end_matches(['\\', '/']);
    std::path::Path::new(trimmed)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| trimmed.to_owned())
}

fn display_name(s: &Shortcut) -> &str {
    if s.app_name.trim().is_empty() {
        "Untitled"
    } else {
        s.app_name.as_str()
    }
}

fn plural(n: usize) -> &'static str {
    if n == 1 {
        ""
    } else {
        "s"
    }
}

/// Shorten `text` with an ellipsis so it fits `max_w` in `font`.
fn ellipsize(ui: &egui::Ui, text: &str, font: &FontId, max_w: f32) -> String {
    ui.fonts(|f| {
        let full: f32 = text.chars().map(|c| f.glyph_width(font, c)).sum();
        if full <= max_w {
            return text.to_owned();
        }
        let budget = max_w - f.glyph_width(font, '…');
        let mut w = 0.0;
        let mut out = String::new();
        for c in text.chars() {
            w += f.glyph_width(font, c);
            if w > budget {
                break;
            }
            out.push(c);
        }
        format!("{}…", out.trim_end())
    })
}

enum EmptyIcon<'a> {
    Glyph(&'a str),
    Spinner,
}

/// Friendly centred empty state (icon, title, body, optional pill), the same rhythm everywhere:
/// EMPTY_TOP above, icon → title M, title → body S, text → button L.
/// `button` is (icon, label, kind); returns true when it was clicked.
fn empty_message(ui: &mut egui::Ui, icon: EmptyIcon, title: &str, body: &str, button: Option<(&str, &str, PillKind)>) -> bool {
    let mut clicked = false;
    ui.vertical_centered(|ui| {
        gap(ui, EMPTY_TOP);
        ui.spacing_mut().item_spacing.y = 0.0;
        match icon {
            EmptyIcon::Glyph(g) => {
                ui.label(RichText::new(g).size(52.0).color(theme::TEXT_WEAK));
            }
            EmptyIcon::Spinner => {
                ui.spinner();
            }
        }
        if !title.is_empty() {
            ui.add_space(space::M);
            ui.label(RichText::new(title).font(FontId::new(24.0, theme::bold())).color(theme::TEXT));
        }
        if !body.is_empty() {
            ui.add_space(if title.is_empty() { space::M } else { space::S });
            ui.set_max_width(EMPTY_TEXT_W);
            ui.label(RichText::new(body).size(14.0).color(theme::TEXT_WEAK));
        }
        if let Some((icon, label, kind)) = button {
            ui.add_space(space::L);
            clicked = theme::pill_button(ui, Some(icon), label, kind).clicked();
        }
    });
    clicked
}

impl App {
    // ================================================================== library page

    pub(crate) fn library_page(&mut self, ui: &mut egui::Ui) {
        let busy = self.busy_syncing();

        // --- overline → title XS
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = space::XS;
            theme::overline(ui, "Non-Steam games");
            ui.horizontal(|ui| {
                theme::page_title(ui, "Library");
                if !self.shortcuts.is_empty() {
                    ui.label(RichText::new(self.shortcuts.len().to_string()).font(FontId::new(20.0, theme::semibold())).color(theme::TEXT_FAINT));
                }
            });
        });

        if self.shortcuts.is_empty() {
            if self.loading {
                empty_message(ui, EmptyIcon::Spinner, "", "Loading your library…", None);
            } else if ui
                .add_enabled_ui(!busy, |ui| {
                    empty_message(
                        ui,
                        EmptyIcon::Glyph("❄"),
                        "Your shelf is empty",
                        "Add any .exe, .bat or shortcut and Frostshelf will put it into your Steam library, \
                         dressed with SteamGridDB artwork.",
                        Some(("+", "Add game", PillKind::Primary)),
                    )
                })
                .inner
            {
                self.pick_and_add(false);
            }
            return;
        }

        // --- chips + actions
        let mut filter = ui.ctx().data(|d| d.get_temp::<LibFilter>(lib_filter_id())).unwrap_or_default();
        let missing = self.missing_art_games();
        let count_of = |f: LibFilter| -> usize {
            match f {
                LibFilter::All => self.shortcuts.len(),
                LibFilter::MissingArt => missing.len(),
                LibFilter::Unsaved => self.shortcuts.iter().filter(|s| self.change_of(s) != Change::Clean).count(),
                LibFilter::Hidden => self.shortcuts.iter().filter(|s| s.is_hidden).count(),
            }
        };
        let counts: Vec<(LibFilter, usize)> = LibFilter::ALL.iter().map(|f| (*f, count_of(*f))).collect();

        let mut action_add = None;
        let mut action_auto = false;
        let chips = |ui: &mut egui::Ui, filter: &mut LibFilter| {
            for (f, n) in &counts {
                let label = if *f == LibFilter::All || *n == 0 { f.label().to_owned() } else { format!("{}  {n}", f.label()) };
                if theme::chip(ui, *filter == *f, &label).clicked() {
                    *filter = *f;
                }
            }
        };
        let running = self.auto.is_some();
        let has_key = self.api_key().is_some();
        let mut actions = |ui: &mut egui::Ui, rtl: bool| {
            let add_one = |ui: &mut egui::Ui| {
                ui.add_enabled_ui(!busy, |ui| theme::pill_button(ui, Some("+"), "Add game", PillKind::Primary))
                    .inner
                    .on_hover_text("Add one game (.exe, .bat, .lnk, .url…)")
                    .on_disabled_hover_text("Wait for the sync to finish")
                    .clicked()
            };
            let add_many = |ui: &mut egui::Ui| {
                ui.add_enabled_ui(!busy, |ui| theme::pill_button(ui, None, "Add multiple…", PillKind::Secondary))
                    .inner
                    .on_hover_text("Pick several programs at once")
                    .on_disabled_hover_text("Wait for the sync to finish")
                    .clicked()
            };
            let auto = |ui: &mut egui::Ui| {
                let enabled = !running && !missing.is_empty() && has_key;
                let label = if running { "Auto-art running…" } else { "Auto-art missing" };
                let disabled_tip = if running {
                    "Auto-art is already running".to_owned()
                } else if !has_key {
                    "Add a SteamGridDB API key in Settings first".to_owned()
                } else {
                    "Every game already has all five images".to_owned()
                };
                ui.add_enabled_ui(enabled, |ui| theme::pill_button(ui, Some(""), label, PillKind::Secondary))
                    .inner
                    .on_hover_text(format!("Fetch missing artwork for {} game{}", missing.len(), plural(missing.len())))
                    .on_disabled_hover_text(disabled_tip)
                    .clicked()
            };
            if rtl {
                if auto(ui) {
                    action_auto = true;
                }
                if add_many(ui) {
                    action_add = Some(true);
                }
                if add_one(ui) {
                    action_add = Some(false);
                }
            } else {
                if add_one(ui) {
                    action_add = Some(false);
                }
                if add_many(ui) {
                    action_add = Some(true);
                }
                if auto(ui) {
                    action_auto = true;
                }
            }
        };

        // --- title → toolbar L; chips/pills ROW_GAP apart (also between wrapped rows)
        gap(ui, space::L);
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(theme::ROW_GAP);
            if ui.available_width() >= TOOLBAR_INLINE_MIN_W {
                ui.horizontal(|ui| {
                    chips(ui, &mut filter);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| actions(ui, true));
                });
            } else {
                ui.horizontal_wrapped(|ui| actions(ui, false));
                ui.horizontal_wrapped(|ui| chips(ui, &mut filter));
            }
        });
        ui.ctx().data_mut(|d| d.insert_temp(lib_filter_id(), filter));

        // --- which games
        let needle = self.filter.trim().to_lowercase();
        let visible: Vec<usize> = (0..self.shortcuts.len())
            .filter(|&i| {
                let s = &self.shortcuts[i];
                let matches_text = needle.is_empty()
                    || s.app_name.to_lowercase().contains(&needle)
                    || exe_file_name(&s.exe).to_lowercase().contains(&needle);
                let matches_chip = match filter {
                    LibFilter::All => true,
                    LibFilter::MissingArt => missing.contains(&s.appid),
                    LibFilter::Unsaved => self.change_of(s) != Change::Clean,
                    LibFilter::Hidden => s.is_hidden,
                };
                matches_text && matches_chip
            })
            .collect();

        let mut action = None;
        if visible.is_empty() {
            let (title, body) = if needle.is_empty() {
                ("Nothing here", format!("No games match the “{}” filter.", filter.label()))
            } else {
                ("No matches", format!("Nothing on your shelf matches “{}”.", self.filter.trim()))
            };
            empty_message(ui, EmptyIcon::Glyph("🔍"), title, &body, None);
        } else {
            // toolbar → grid L (a row of controls → following content, same as the game page)
            gap(ui, space::L);
            action = self.card_grid(ui, &visible);
        }

        if let Some(add_multiple) = action_add {
            self.pick_and_add(add_multiple);
        }
        if action_auto {
            self.start_auto_art(missing);
        }
        match action {
            Some(CardAction::Open(id)) => self.go(Page::Game(id)),
            Some(CardAction::Remove(id)) => self.remove_shortcut(id),
            Some(CardAction::AutoArt(id)) => self.start_auto_art(vec![id]),
            None => {}
        }
    }

    /// Responsive wrapped grid of capsule cards whose outer edges line up with the page.
    fn card_grid(&self, ui: &mut egui::Ui, visible: &[usize]) -> Option<CardAction> {
        let grid_gap = theme::GRID_GAP;
        let avail = ui.available_width();
        let cols = (((avail + grid_gap.x) / (CARD_W + grid_gap.x)).floor() as usize).max(1);
        // Not floored: n cards + (n-1) gaps span exactly the content width, so the grid's
        // left and right edges sit on the page edges with no trailing gap.
        let card_w = ((avail - grid_gap.x * (cols as f32 - 1.0)) / cols as f32).max(CARD_MIN_W);
        let img = Vec2::new(card_w, (card_w * CARD_ASPECT).round());
        let title_font = FontId::new(13.5, theme::semibold());
        let sub_font = FontId::proportional(12.0);
        let can_auto = self.auto.is_none() && self.api_key().is_some();

        let mut action = None;
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing = grid_gap;
            for row in visible.chunks(cols) {
                ui.horizontal_top(|ui| {
                    for &i in row {
                        let s = &self.shortcuts[i];
                        let appid = s.appid;
                        let uri = self.art.get(&(appid, ArtKind::Grid)).map(|p| file_uri(p));
                        let name = display_name(s);
                        let title = ellipsize(ui, name, &title_font, card_w - CARD_TEXT_SLACK);
                        let subtitle = ellipsize(ui, &exe_file_name(&s.exe), &sub_font, card_w - CARD_TEXT_SLACK);
                        let resp = theme::cover_card(ui, img, uri.as_deref(), Fit::Cover, &title, &subtitle, false);
    
                        // Badges on the artwork's top-right corner.
                        let img_rect = egui::Rect::from_min_size(resp.rect.min, img);
                        let change = self.change_of(s);
                        if ui.is_rect_visible(img_rect) {
                            let mut anchor = egui::pos2(img_rect.right() - CARD_BADGE_INSET, img_rect.top() + CARD_BADGE_INSET);
                            match change {
                                Change::New => {
                                    anchor.y = theme::paint_badge(ui, anchor, "NEW", theme::ACCENT).bottom() + BADGE_GAP;
                                }
                                Change::Modified => {
                                    anchor.y = theme::paint_badge(ui, anchor, "UNSAVED", theme::WARN).bottom() + BADGE_GAP;
                                }
                                Change::Clean => {}
                            }
                            if s.is_hidden {
                                theme::paint_badge(ui, anchor, "HIDDEN", theme::TEXT_WEAK);
                            }
                        }
    
                        let resp = match change {
                            Change::New => resp.on_hover_text(format!("{name}\nNew — not in Steam yet. Sync to add it.")),
                            Change::Modified => resp.on_hover_text(format!("{name}\nUnsaved changes")),
                            Change::Clean if title != name => resp.on_hover_text(name),
                            Change::Clean => resp,
                        };
                        if resp.clicked() {
                            action = Some(CardAction::Open(appid));
                        }
                        resp.context_menu(|ui| {
                            if ui.button("Open").clicked() {
                                action = Some(CardAction::Open(appid));
                                ui.close_menu();
                            }
                            if ui
                                .add_enabled(can_auto, egui::Button::new(" Auto-art"))
                                .on_disabled_hover_text("Needs a SteamGridDB API key, and no auto-art running")
                                .clicked()
                            {
                                action = Some(CardAction::AutoArt(appid));
                                ui.close_menu();
                            }
                            ui.separator();
                            if ui.button(RichText::new("Remove from library").color(theme::BAD)).clicked() {
                                action = Some(CardAction::Remove(appid));
                                ui.close_menu();
                            }
                        });
                    }
                });
            }
        });
        action
    }

    /// Appids of games that miss at least one artwork slot.
    pub(crate) fn missing_art_games(&self) -> Vec<u32> {
        self.shortcuts
            .iter()
            .filter(|s| ArtKind::ALL.iter().any(|k| !self.art.contains_key(&(s.appid, *k))))
            .map(|s| s.appid)
            .collect()
    }

    pub(crate) fn pick_and_add(&self, multiple: bool) {
        self.spawn(move || {
            let dialog = rfd::FileDialog::new()
                .set_title(if multiple { "Add games" } else { "Add a game" })
                .add_filter("Programs & shortcuts", &["exe", "bat", "cmd", "lnk", "url"])
                .add_filter("All files", &["*"]);
            let files = if multiple { dialog.pick_files().unwrap_or_default() } else { dialog.pick_file().into_iter().collect() };
            Msg::Added(files.iter().map(|p| steam::new_shortcut(p, None)).collect())
        });
    }

    pub(crate) fn pick_path(&self, appid: u32, field: PickField, current: String) {
        self.spawn(move || {
            let start = std::path::PathBuf::from(&current);
            let dir = if start.is_dir() { Some(start.clone()) } else { start.parent().map(|p| p.to_path_buf()) };
            let mut d = rfd::FileDialog::new();
            if let Some(dir) = dir.filter(|d| d.is_dir()) {
                d = d.set_directory(dir);
            }
            let picked = match field {
                PickField::Exe => d
                    .set_title("Choose the game's executable")
                    .add_filter("Programs & shortcuts", &["exe", "bat", "cmd", "lnk", "url"])
                    .add_filter("All files", &["*"])
                    .pick_file(),
                PickField::StartDir => d.set_title("Choose the start-in folder").pick_folder(),
                PickField::Icon => d
                    .set_title("Choose an icon")
                    .add_filter("Icons & images", &["png", "ico", "exe", "jpg", "jpeg", "tga"])
                    .add_filter("All files", &["*"])
                    .pick_file(),
            };
            match picked {
                Some(path) => Msg::Picked { appid, field, path },
                // Nothing picked: an empty Added list is a no-op.
                None => Msg::Added(vec![]),
            }
        });
    }

    pub(crate) fn remove_shortcut(&mut self, appid: u32) {
        let Some(i) = self.shortcuts.iter().position(|s| s.appid == appid) else { return };
        let s = self.shortcuts.remove(i);
        if self.selected == Some(appid) {
            let next = i.min(self.shortcuts.len().saturating_sub(1));
            self.selected = self.shortcuts.get(next).map(|s| s.appid);
        }
        if self.page == Page::Game(appid) {
            self.go(Page::Library);
        }
        self.prune_history();
        if self.tags_buf.0 == Some(appid) {
            self.tags_buf.0 = None;
        }
        let name = if s.app_name.is_empty() { "Game".to_owned() } else { s.app_name };
        self.toast(ToastKind::Info, format!("{name} removed — sync to apply"));
    }

    // ================================================================== game page

    pub(crate) fn game_page(&mut self, ui: &mut egui::Ui, appid: u32) {
        let Some(idx) = self.shortcuts.iter().position(|s| s.appid == appid) else {
            if empty_message(
                ui,
                EmptyIcon::Glyph("❄"),
                "This game isn't on your shelf anymore",
                "It was removed or the library was reloaded.",
                Some(("‹", "Back to Library", PillKind::Secondary)),
            ) {
                self.go(Page::Library);
                self.prune_history();
            }
            return;
        };
        if self.selected != Some(appid) {
            self.selected = Some(appid);
        }
        if self.tags_buf.0 != Some(appid) {
            self.tags_buf = (Some(appid), self.shortcuts[idx].tags.join(", "));
        }

        // --- hero (full content width) → actions L
        self.hero(ui, idx);
        gap(ui, space::L);

        // --- action pills
        let change = self.change_of(&self.shortcuts[idx]);
        let folder = self.game_folder(idx);
        let mut launch = false;
        let mut auto = false;
        let mut browse = false;
        let mut remove = false;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = theme::ROW_GAP;
            let launch_resp = ui
                .add_enabled_ui(change != Change::New, |ui| theme::pill_button(ui, Some("▶"), "Launch", PillKind::Primary))
                .inner
                .on_disabled_hover_text("Steam doesn't know this game yet — sync to Steam first");
            let launch_resp = if change == Change::Modified {
                launch_resp.on_hover_text("Launch through Steam (unsaved edits aren't synced yet)")
            } else {
                launch_resp.on_hover_text("Launch through Steam")
            };
            launch = launch_resp.clicked();

            let has_key = self.api_key().is_some();
            auto = ui
                .add_enabled_ui(has_key && self.auto.is_none(), |ui| theme::pill_button(ui, Some(""), "Auto-art", PillKind::Secondary))
                .inner
                .on_hover_text("Fill every empty artwork slot with the best SteamGridDB match")
                .on_disabled_hover_text(if has_key { "Auto-art is already running" } else { "Add a SteamGridDB API key in Settings" })
                .clicked();

            browse = ui
                .add_enabled_ui(folder.is_some(), |ui| theme::pill_button(ui, None, "Browse files", PillKind::Secondary))
                .inner
                .on_hover_text("Open the game's folder in Explorer")
                .on_disabled_hover_text("The game's folder doesn't exist")
                .clicked();

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                remove = theme::pill_button(ui, None, "Remove", PillKind::Danger)
                    .on_hover_text("Remove from the library (applied on the next sync)")
                    .clicked();
            });
        });

        // --- actions → Details SECTION_GAP; header → content HEADER_GAP
        gap(ui, theme::SECTION_GAP);
        let form_w = ui.available_width().min(FORM_MAX_W);
        ui.allocate_ui_with_layout(Vec2::new(form_w, 0.0), Layout::top_down(Align::Min), |ui| {
            ui.set_width(form_w);
            ui.horizontal(|ui| {
                theme::section_header(ui, "Details");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(theme::caption(format!("App ID {appid}")))
                        .on_hover_text("Steam's id for this shortcut. Artwork files are named after it; it never changes on edits.");
                });
            });
            gap(ui, theme::HEADER_GAP);
            self.fields(ui, idx);
        });

        // --- Details → Artwork SECTION_GAP
        gap(ui, theme::SECTION_GAP);
        theme::section_header(ui, "Artwork");
        gap(ui, theme::HEADER_GAP);
        self.artwork_card(ui, appid);

        if launch {
            self.launch_game(appid);
        }
        if browse {
            if let Some(dir) = folder {
                self.open_folder(&dir);
            }
        }
        if remove {
            self.remove_shortcut(appid);
        } else if auto {
            self.start_auto_art(vec![appid]);
        }
    }

    /// Folder holding the game's executable (or its start-in folder) if it exists.
    fn game_folder(&self, idx: usize) -> Option<std::path::PathBuf> {
        let s = &self.shortcuts[idx];
        let exe = std::path::PathBuf::from(vdf::unquote(&s.exe).trim());
        let from_exe = if exe.is_dir() { Some(exe.clone()) } else { exe.parent().map(|p| p.to_path_buf()) };
        from_exe
            .filter(|d| !d.as_os_str().is_empty() && d.is_dir())
            .or_else(|| Some(std::path::PathBuf::from(vdf::unquote(&s.start_dir).trim())).filter(|d| !d.as_os_str().is_empty() && d.is_dir()))
    }

    fn open_folder(&mut self, dir: &std::path::Path) {
        if let Err(e) = std::process::Command::new("explorer").arg(dir).spawn() {
            self.toast_err(format!("Couldn't open Explorer: {e}"));
        }
    }

    /// Launch a shortcut through Steam: steam://rungameid/<(appid << 32) | 0x02000000>.
    fn launch_game(&mut self, appid: u32) {
        let long_id = ((appid as u64) << 32) | 0x0200_0000;
        let url = format!("steam://rungameid/{long_id}");
        let mut cmd = std::process::Command::new("cmd");
        cmd.args(["/c", "start", "", &url]);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        match cmd.spawn() {
            Ok(_) => {
                let name = self.name_of(appid);
                self.toast(ToastKind::Info, format!("Launching {name} through Steam…"));
            }
            Err(e) => self.toast_err(format!("Couldn't launch: {e}")),
        }
    }

    /// Full-width banner: hero art (cover), legibility gradient, logo or big title, status badges.
    fn hero(&self, ui: &mut egui::Ui, idx: usize) {
        let s = &self.shortcuts[idx];
        let width = ui.available_width();
        let height = (width * HERO_ASPECT).clamp(HERO_MIN_H, HERO_MAX_H);
        let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
        if !ui.is_rect_visible(rect) {
            return;
        }
        let r = theme::ROUNDING;
        let has_hero = match self.art.get(&(s.appid, ArtKind::Hero)) {
            Some(p) => theme::paint_image(ui, rect, &file_uri(p), Fit::Cover, r) != ImgState::Failed,
            None => false,
        };
        if !has_hero {
            theme::paint_frost_placeholder(ui, rect, r);
        }

        // Bottom-to-top dark gradient; the bottom strip carries the rounded corners.
        let p = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        let dark = Color32::from_black_alpha(200);
        let band = egui::Rect::from_min_max(egui::pos2(rect.left(), rect.top() + height * 0.25), egui::pos2(rect.right(), rect.bottom() - r));
        let mut mesh = egui::Mesh::default();
        mesh.colored_vertex(band.left_top(), Color32::TRANSPARENT);
        mesh.colored_vertex(band.right_top(), Color32::TRANSPARENT);
        mesh.colored_vertex(band.right_bottom(), dark);
        mesh.colored_vertex(band.left_bottom(), dark);
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        p.add(egui::Shape::mesh(mesh));
        let strip = egui::Rect::from_min_max(egui::pos2(rect.left(), rect.bottom() - r), rect.right_bottom());
        p.rect_filled(strip, Rounding { nw: 0.0, ne: 0.0, sw: r, se: r }, dark);

        // Logo (contain, bottom-left) or the name in a huge bold font with the exe as subtitle.
        // Everything inside the hero is inset by HERO_PAD (x > y): logo/name bottom-left, badges top-right.
        let inner = rect.shrink2(HERO_PAD);
        let logo_area = egui::Rect::from_min_max(
            egui::pos2(inner.left(), inner.bottom() - height * 0.45),
            egui::pos2(inner.left() + width * 0.4, inner.bottom()),
        );
        let has_logo = match self.art.get(&(s.appid, ArtKind::Logo)) {
            Some(path) => theme::paint_image(ui, logo_area, &file_uri(path), Fit::Contain(Align2::LEFT_BOTTOM), 0.0) != ImgState::Failed,
            None => false,
        };
        if !has_logo {
            let max_w = inner.width();
            let sub = exe_file_name(&s.exe);
            let sub_font = FontId::proportional(14.0);
            let sub_galley = p.layout(sub, sub_font, theme::TEXT_WEAK, max_w);
            let sub_pos = egui::pos2(inner.left(), inner.bottom() - sub_galley.size().y);
            let name = display_name(s).to_owned();
            let size = if width < HERO_NARROW_W { 34.0 } else { 46.0 };
            let font = FontId::new(size, theme::bold());
            let shadow = p.layout(name.clone(), font.clone(), Color32::from_black_alpha(140), max_w);
            let title = p.layout(name, font, Color32::WHITE, max_w);
            let title_gap = if sub_galley.size().y > 0.0 { space::XS } else { 0.0 };
            let title_pos = egui::pos2(inner.left(), sub_pos.y - title_gap - title.size().y);
            p.galley(title_pos + Vec2::new(0.0, HERO_SHADOW_Y), shadow, Color32::from_black_alpha(140));
            p.galley(title_pos, title, Color32::WHITE);
            p.galley(sub_pos, sub_galley, theme::TEXT_WEAK);
        }

        let mut anchor = inner.right_top();
        match self.change_of(s) {
            Change::New => {
                anchor.x = theme::paint_badge(ui, anchor, "NEW · NOT SYNCED", theme::ACCENT).left() - BADGE_GAP;
            }
            Change::Modified => {
                anchor.x = theme::paint_badge(ui, anchor, "UNSAVED CHANGES", theme::WARN).left() - BADGE_GAP;
            }
            Change::Clean => {}
        }
        if s.is_hidden {
            theme::paint_badge(ui, anchor, "HIDDEN", theme::TEXT_WEAK);
        }
    }

    /// The editable two-column form (label left, control right) plus option toggles.
    fn fields(&mut self, ui: &mut egui::Ui, idx: usize) {
        let mut pick: Option<(PickField, String)> = None;
        let appid = self.shortcuts[idx].appid;
        let s = &mut self.shortcuts[idx];
        let tags_buf = &mut self.tags_buf.1;

        let margin = FIELD_MARGIN;
        // TextEdit::desired_width is the *inner* width; the frame adds the margin on both sides.
        let inner = |outer: f32| (outer - margin.x * 2.0).max(0.0);
        // Exact width of a "Browse…" pill (text + PILL_PAD_X each side), so field + S + button
        // ends exactly on the form's right edge.
        const BROWSE: &str = "Browse…";
        let browse_w = ui.fonts(|f| f.layout_no_wrap(BROWSE.to_owned(), egui::TextStyle::Button.resolve(ui.style()), Color32::WHITE).size().x)
            + theme::PILL_PAD_X * 2.0;
        let field_w = |w: f32| inner(w - space::S - browse_w);
        let row = |ui: &mut egui::Ui, label: &str, add: &mut dyn FnMut(&mut egui::Ui, f32)| {
            ui.horizontal(|ui| {
                // label column → control L; a field → its Browse button S.
                ui.spacing_mut().item_spacing.x = space::L;
                let (lr, _) = ui.allocate_exact_size(Vec2::new(LABEL_W, theme::PILL_H), Sense::hover());
                ui.painter().text(
                    egui::pos2(lr.left(), lr.center().y),
                    Align2::LEFT_CENTER,
                    label,
                    FontId::proportional(14.0),
                    theme::TEXT_WEAK,
                );
                ui.spacing_mut().item_spacing.x = space::S;
                let w = ui.available_width();
                add(ui, w);
            });
        };

        // Form rows (and the toggles row) M apart.
        ui.spacing_mut().item_spacing.y = space::M;
        row(ui, "Name", &mut |ui, w| {
            ui.add(egui::TextEdit::singleline(&mut s.app_name).desired_width(inner(w)).margin(margin).hint_text("Game name"));
        });
        row(ui, "Target", &mut |ui, w| {
            let mut exe = vdf::unquote(&s.exe);
            if ui
                .add(egui::TextEdit::singleline(&mut exe).desired_width(field_w(w)).margin(margin).hint_text("C:\\Games\\Game.exe"))
                .changed()
            {
                s.exe = vdf::quote(&exe);
            }
            if theme::button(ui, BROWSE).clicked() {
                pick = Some((PickField::Exe, exe));
            }
        });
        row(ui, "Start in", &mut |ui, w| {
            let mut dir = vdf::unquote(&s.start_dir);
            if ui
                .add(egui::TextEdit::singleline(&mut dir).desired_width(field_w(w)).margin(margin).hint_text("Working folder"))
                .changed()
            {
                s.start_dir = vdf::quote(&dir);
            }
            if theme::button(ui, BROWSE).clicked() {
                pick = Some((PickField::StartDir, dir));
            }
        });
        row(ui, "Launch options", &mut |ui, w| {
            ui.add(
                egui::TextEdit::singleline(&mut s.launch_options)
                    .desired_width(inner(w))
                    .margin(margin)
                    .hint_text("-windowed -novid")
                    .font(egui::TextStyle::Monospace),
            );
        });
        row(ui, "Tags", &mut |ui, w| {
            if ui
                .add(egui::TextEdit::singleline(tags_buf).desired_width(inner(w)).margin(margin).hint_text("Comma separated, e.g. Favorites, RPG"))
                .changed()
            {
                s.tags = tags_buf.split(',').map(|t| t.trim().to_owned()).filter(|t| !t.is_empty()).collect();
            }
        });
        row(ui, "Icon path", &mut |ui, w| {
            ui.add(egui::TextEdit::singleline(&mut s.icon).desired_width(field_w(w)).margin(margin).hint_text("Path to .png / .ico / .exe"));
            if theme::button(ui, BROWSE).clicked() {
                pick = Some((PickField::Icon, s.icon.clone()));
            }
        });

        // Toggles: one more form row (M above, via item_spacing), aligned with the controls column.
        ui.horizontal(|ui| {
            ui.add_space(LABEL_W + space::L);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::splat(theme::ROW_GAP);
                theme::toggle(ui, &mut s.is_hidden, "Hidden");
                theme::toggle(ui, &mut s.allow_overlay, "Steam overlay");
                theme::toggle(ui, &mut s.allow_desktop_config, "Desktop config");
                theme::toggle(ui, &mut s.open_vr, "VR");
            });
        });

        if let Some((field, current)) = pick {
            self.pick_path(appid, field, current);
        }
    }
}
