//! SteamGridDB search + artwork picker (rendered flat into the game page), downloads and
//! the auto-art worker.
use crate::app::{best_hit, err_str, file_uri, pin_label, style_chips, App, AssetsKey, AutoState, Courier, Msg, Page};
use crate::artwork;
use crate::model::{ArtKind, LogoPin, Settings};
use crate::sgdb::{self, Asset, Query};
use crate::theme::{self, space, Fit, ImgState, PillKind};
use eframe::egui::{self, Align2, Color32, FontFamily, FontId, RichText, Rounding, Sense, Vec2};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::SystemTime;

// ---------------------------------------------------------------------------- sizes

/// Below this width the slot preview and the filters stack instead of sitting side by side.
const NARROW_W: f32 = 760.0;
/// The left column (current preview) is at least this wide for logos, so the logo settings fit.
const LOGO_COL_MIN_W: f32 = 300.0;
/// How many search results are listed before "Show all".
const RESULTS_FOLDED: usize = 6;
/// Search field width: available width minus room for the Search pill, clamped to this range.
const SEARCH_RESERVE_W: f32 = 120.0;
const SEARCH_MIN_W: f32 = 200.0;
const SEARCH_MAX_W: f32 = 440.0;
/// Search result rows: max width, and height = one 14px text line (20) + S above and below.
const RESULTS_MAX_W: f32 = 560.0;
const RESULT_ROW_H: f32 = 20.0 + 2.0 * space::S;
/// Width kept free in a result row for year / "verified" / check mark next to the name.
const RESULT_META_W: f32 = 200.0;
const RESULT_ROUNDING: f32 = 8.0;
/// Logo placement controls.
const LOGO_PIN_COMBO_W: f32 = 150.0;
const LOGO_WIDTH_SLIDER_W: f32 = 170.0;
/// Busy spinner drawn over a tile.
const TILE_SPINNER: f32 = 24.0;
/// Spinner next to a slot chip while it downloads.
const CHIP_SPINNER: f32 = 14.0;

// ---------------------------------------------------------------------------- spacing

/// Column gap between the current-slot preview and the filters.
const COLUMN_GAP: f32 = space::XL;
/// Height of the title + subtitle block under a gallery tile (same as `theme::cover_card` with a subtitle).
const TILE_TEXT_H: f32 = 44.0;
/// Image → caption title (same as `theme::cover_card`).
const CAPTION_GAP: f32 = space::S;
/// Caption title → subtitle baseline step (same as `theme::cover_card`).
const CAPTION_LINE: f32 = 19.0;
/// Optical 1px nudge of caption text (same as `theme::cover_card`).
const CAPTION_NUDGE_X: f32 = 1.0;
/// Badge inset from a tile's bottom-right corner: x / y (more horizontal).
const BADGE_INSET: Vec2 = Vec2::new(space::S, space::XS);
/// Badge font/padding as drawn by `theme::paint_badge` (needed to anchor it from the bottom).
const BADGE_FONT: f32 = 10.5;
const BADGE_PAD_Y: f32 = space::XS;
/// Inset of contained (logo / icon) art inside its checkerboard: preview, and tile range.
const PREVIEW_CONTAIN_INSET: f32 = space::M;
const TILE_CONTAIN_INSET_MIN: f32 = space::XS;
const TILE_CONTAIN_INSET_MAX: f32 = space::M;

/// Add vertical space so the visible gap to the previous widget is exactly `gap`
/// (accounts for the ui's `item_spacing.y`, which egui adds on its own).
fn vgap(ui: &mut egui::Ui, gap: f32) {
    let extra = gap - ui.spacing().item_spacing.y;
    if extra > 0.0 {
        ui.add_space(extra);
    }
}

/// Horizontal counterpart of [`vgap`] (inside a horizontal layout).
fn hgap(ui: &mut egui::Ui, gap: f32) {
    let extra = gap - ui.spacing().item_spacing.x;
    if extra > 0.0 {
        ui.add_space(extra);
    }
}

/// Width / height of a slot's artwork.
fn aspect(kind: ArtKind) -> f32 {
    match kind {
        ArtKind::Grid => 2.0 / 3.0,
        ArtKind::WideGrid => 460.0 / 215.0,
        ArtKind::Hero => 1920.0 / 620.0,
        ArtKind::Logo => 2.0,
        ArtKind::Icon => 1.0,
    }
}

/// Target gallery tile width per kind (the real width stretches so the grid edges align).
fn tile_target_w(kind: ArtKind) -> f32 {
    match kind {
        ArtKind::Grid => 150.0,
        ArtKind::WideGrid => 260.0,
        ArtKind::Hero => 340.0,
        ArtKind::Logo => 230.0,
        ArtKind::Icon => 112.0,
    }
}

/// Preview box for the current local image of a slot.
fn preview_size(kind: ArtKind) -> Vec2 {
    match kind {
        ArtKind::Grid => Vec2::new(160.0, 240.0),
        ArtKind::WideGrid => Vec2::new(300.0, 300.0 / aspect(kind)),
        ArtKind::Hero => Vec2::new(340.0, 340.0 / aspect(kind)),
        ArtKind::Logo => Vec2::new(300.0, 150.0),
        ArtKind::Icon => Vec2::new(104.0, 104.0),
    }
}

fn fit_for(kind: ArtKind) -> Fit {
    match kind {
        ArtKind::Logo | ArtKind::Icon => Fit::Contain(Align2::CENTER_CENTER),
        _ => Fit::Cover,
    }
}

fn is_contain(kind: ArtKind) -> bool {
    matches!(fit_for(kind), Fit::Contain(_))
}

/// SGDB serves animated thumbnails as .webm, which egui can't decode.
fn thumb_unrenderable(asset: &Asset) -> bool {
    let t = asset.thumb.to_ascii_lowercase();
    let path = t.split(['?', '#']).next().unwrap_or(&t);
    path.ends_with(".webm") || (asset.animated && asset.mime.contains("webm") && !path.ends_with(".png"))
}

fn mtime(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// Picker state that app.rs doesn't need, kept in egui memory.
#[derive(Clone, Default)]
struct PickerMem {
    /// Clicked asset per slot while its download runs: (asset id, click time).
    pending: HashMap<(u32, ArtKind), (u64, SystemTime)>,
    /// Asset last applied from the gallery per slot, with the saved file's mtime (so a later
    /// auto-art run, removal or external change invalidates it).
    applied: HashMap<(u32, ArtKind), (u64, Option<SystemTime>)>,
    /// Search results unfolded ("Show all").
    show_all_results: bool,
}

fn mem_id() -> egui::Id {
    egui::Id::new("frostshelf.artwork_picker")
}

fn load_mem(ctx: &egui::Context) -> PickerMem {
    ctx.data(|d| d.get_temp::<PickerMem>(mem_id())).unwrap_or_default()
}

fn store_mem(ctx: &egui::Context, mem: PickerMem) {
    ctx.data_mut(|d| d.insert_temp(mem_id(), mem));
}

/// Single-line text truncated with an ellipsis.
fn paint_line(p: &egui::Painter, pos: egui::Pos2, text: &str, font: FontId, color: Color32, max_w: f32) {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(max_w.max(10.0));
    let galley = p.layout_job(job);
    p.galley(pos, galley, color);
}

/// Subtle surface with a faint checkerboard (behind transparent logos / icons).
fn paint_checker(ui: &egui::Ui, rect: egui::Rect, rounding: f32) {
    let t = theme::is_translucent(ui.ctx());
    let p = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    p.rect_filled(rect, Rounding::same(rounding), theme::card_fill(t));
    let s = 10.0;
    let (cols, rows) = ((rect.width() / s).ceil() as i32, (rect.height() / s).ceil() as i32);
    let inner = rect.shrink(rounding * 0.4);
    let p = p.with_clip_rect(inner.intersect(ui.clip_rect()));
    for y in 0..rows {
        for x in 0..cols {
            if (x + y) % 2 == 0 {
                let r = egui::Rect::from_min_size(rect.min + Vec2::new(x as f32 * s, y as f32 * s), Vec2::splat(s));
                p.rect_filled(r, Rounding::ZERO, theme::white(5));
            }
        }
    }
}

/// Pulsing surface rect for skeletons.
fn paint_skeleton(ui: &egui::Ui, rect: egui::Rect, rounding: f32, phase: f32) {
    let t = ui.ctx().input(|i| i.time) as f32;
    let a = (11.0 + 7.0 * (t * 2.6 + phase).sin()).max(0.0) as u8;
    ui.painter().rect_filled(rect, Rounding::same(rounding), theme::white(a));
}

/// Columns and tile image size so `cols` tiles plus `cols - 1` `GRID_GAP.x` gutters span exactly `avail`
/// (first tile on the left page edge, last tile on the right one, no trailing gap).
fn grid_layout(avail: f32, kind: ArtKind) -> (usize, Vec2) {
    let gap = theme::GRID_GAP.x;
    let target = tile_target_w(kind);
    let cols = (((avail + gap) / (target + gap)).floor() as usize).max(1);
    let w = ((avail - gap * (cols as f32 - 1.0)) / cols as f32).max(40.0);
    (cols, Vec2::new(w, (w / aspect(kind)).round()))
}

/// Full tile size (image + caption block).
fn tile_size(img: Vec2) -> Vec2 {
    Vec2::new(img.x, img.y + TILE_TEXT_H)
}

/// Lay out `count` cells in rows of `cols`, `theme::GRID_GAP` apart, no gap after the last row/column.
/// Shared by the gallery and its skeleton so both have identical geometry.
fn grid_rows(ui: &mut egui::Ui, cols: usize, count: usize, mut cell: impl FnMut(&mut egui::Ui, usize)) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = theme::GRID_GAP;
        for start in (0..count).step_by(cols.max(1)) {
            ui.horizontal_top(|ui| {
                for i in start..(start + cols).min(count) {
                    cell(ui, i);
                }
            });
        }
    });
}

/// "N results · click one to apply" — also mirrored (same height) by the skeleton.
fn gallery_header(ui: &mut egui::Ui, add_contents: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = space::S;
        add_contents(ui);
    });
    vgap(ui, theme::HEADER_GAP);
}

fn caption_title_font() -> FontId {
    FontId::new(13.5, theme::semibold())
}

fn caption_sub_font() -> FontId {
    FontId::proportional(12.0)
}

/// One gallery tile: artwork on top, author + "style · WxH" below. Returns the click response.
fn gallery_tile(ui: &mut egui::Ui, img: Vec2, kind: ArtKind, asset: &Asset, applied: bool, busy: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(tile_size(img), Sense::click());
    if ui.is_rect_visible(rect) {
        let rr = theme::SMALL_ROUNDING;
        let img_rect = egui::Rect::from_min_size(rect.min, img);
        let fit = fit_for(kind);
        if is_contain(kind) {
            paint_checker(ui, img_rect, rr);
        }
        if thumb_unrenderable(asset) {
            theme::paint_frost_placeholder(ui, img_rect, rr);
            ui.painter().text(
                img_rect.center(),
                Align2::CENTER_CENTER,
                "▶",
                FontId::new((img.y * 0.18).clamp(14.0, 30.0), FontFamily::Proportional),
                theme::white(150),
            );
        } else {
            let inner = if is_contain(kind) {
                img_rect.shrink((img.y * 0.08).clamp(TILE_CONTAIN_INSET_MIN, TILE_CONTAIN_INSET_MAX))
            } else {
                img_rect
            };
            if theme::paint_image(ui, inner, &asset.thumb, fit, rr) == ImgState::Failed {
                theme::paint_frost_placeholder(ui, img_rect, rr);
                ui.painter().text(img_rect.center(), Align2::CENTER_CENTER, "⚠", FontId::proportional(16.0), theme::TEXT_WEAK);
            }
        }
        if asset.animated {
            // paint_badge anchors its top-right corner; place it so its bottom-right sits BADGE_INSET from the corner.
            let badge_h = ui.fonts(|f| f.row_height(&FontId::new(BADGE_FONT, theme::semibold()))) + BADGE_PAD_Y;
            let anchor = img_rect.right_bottom() - Vec2::new(BADGE_INSET.x, BADGE_INSET.y + badge_h);
            theme::paint_badge(ui, anchor, "ANIMATED", theme::TEXT);
        }
        if resp.hovered() && !busy {
            ui.painter().rect_filled(img_rect, Rounding::same(rr), theme::white(18));
        }
        if busy {
            ui.painter().rect_filled(img_rect, Rounding::same(rr), Color32::from_black_alpha(150));
            let spin = egui::Rect::from_center_size(img_rect.center(), Vec2::splat(TILE_SPINNER));
            egui::Spinner::new().color(Color32::WHITE).paint_at(ui, spin);
        }
        if applied {
            theme::paint_selected_ring(ui, img_rect, rr);
        }

        let p = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        let tx = egui::pos2(rect.left() + CAPTION_NUDGE_X, img_rect.bottom() + CAPTION_GAP);
        let text_w = img.x - 2.0 * CAPTION_NUDGE_X;
        let title = if asset.author.is_empty() { "Unknown author" } else { asset.author.as_str() };
        paint_line(&p, tx, title, caption_title_font(), theme::TEXT, text_w);
        let sub = format!("{}  ·  {}×{}", asset.style.replace('_', " "), asset.width, asset.height);
        paint_line(&p, tx + Vec2::new(0.0, CAPTION_LINE), &sub, caption_sub_font(), theme::TEXT_WEAK, text_w);
    }
    resp
}

/// Everything the auto-art worker needs from the settings.
struct AutoPrefs {
    styles: Vec<(ArtKind, Vec<String>)>,
    animated: bool,
    nsfw: bool,
    humor: bool,
    pin: LogoPin,
    width: f32,
}

impl AutoPrefs {
    fn from(s: &Settings) -> Self {
        Self {
            styles: ArtKind::ALL.iter().map(|k| (*k, s.styles_for(*k).clone())).collect(),
            animated: s.animated,
            nsfw: s.nsfw,
            humor: s.humor,
            pin: s.logo_pin,
            width: s.logo_width_pct,
        }
    }
    fn styles(&self, kind: ArtKind) -> &[String] {
        self.styles.iter().find(|(k, _)| *k == kind).map(|(_, v)| v.as_slice()).unwrap_or(&[])
    }
}

struct AutoJob {
    appid: u32,
    name: String,
    game: Option<u64>,
}

impl App {
    /// Artwork picker for one game, rendered flat into the game page (no frame, title or scroll area).
    pub(crate) fn artwork_card(&mut self, ui: &mut egui::Ui, appid: u32) {
        self.settle_pending(ui.ctx(), appid);

        let Some(key) = self.api_key() else {
            self.missing_key_note(ui);
            vgap(ui, space::L);
            self.slot_tabs(ui, appid);
            vgap(ui, space::L);
            self.current_slot(ui, appid);
            return;
        };

        // Prefill the search with the game name and auto-search once per game.
        if self.sgdb.term_for != Some(appid) {
            self.sgdb.term = self.name_of(appid);
            self.sgdb.term_for = Some(appid);
            self.sgdb.show_results = !self.sgdb.chosen.contains_key(&appid);
            if self.sgdb.results_for != Some(appid) {
                self.sgdb.results.clear();
            }
            if !self.sgdb.chosen.contains_key(&appid) && self.sgdb.auto_searched.insert(appid) && !self.sgdb.term.trim().is_empty() {
                self.search(appid, key.clone(), true);
            }
        }

        // --- 1. matched game / search
        self.match_line(ui, appid, &key);
        vgap(ui, space::L);

        // --- 2. slot chips
        self.slot_tabs(ui, appid);
        vgap(ui, space::L);

        // --- 3. current slot + filters (side by side, COLUMN_GAP apart; stacked L apart when narrow)
        let kind = self.sgdb.tab;
        if ui.available_width() >= NARROW_W {
            let left_w = Self::left_col_w(kind);
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(left_w);
                    self.current_slot(ui, appid);
                });
                hgap(ui, COLUMN_GAP);
                ui.vertical(|ui| {
                    self.filters(ui, kind);
                });
            });
        } else {
            self.current_slot(ui, appid);
            vgap(ui, space::L);
            self.filters(ui, kind);
        }
        vgap(ui, space::XL);

        // --- 4. gallery
        let Some((game_id, _)) = self.sgdb.chosen.get(&appid).cloned() else {
            if self.sgdb.searching {
                self.skeleton_grid(ui, kind);
            } else {
                self.gallery_empty(ui, "Pick a game to see artwork", "Search SteamGridDB above and choose the matching game.", None);
            }
            return;
        };
        let wanted = AssetsKey {
            game_id,
            kind,
            styles: self.settings.styles_for(kind).clone(),
            animated: self.settings.animated,
            nsfw: self.settings.nsfw,
            humor: self.settings.humor,
        };
        if self.sgdb.assets_key.as_ref() != Some(&wanted) {
            self.fetch_assets(wanted, key);
        }
        self.gallery(ui, appid, kind);
    }

    fn left_col_w(kind: ArtKind) -> f32 {
        let w = preview_size(kind).x;
        if kind == ArtKind::Logo {
            w.max(LOGO_COL_MIN_W)
        } else {
            w
        }
    }

    /// Resolve finished downloads into "applied" markers (success = the slot's file was rewritten).
    fn settle_pending(&mut self, ctx: &egui::Context, appid: u32) {
        let mut mem = load_mem(ctx);
        if mem.pending.is_empty() {
            return;
        }
        let done: Vec<(u32, ArtKind)> =
            mem.pending.keys().copied().filter(|k| k.0 == appid && !self.sgdb.downloading.contains(k)).collect();
        if done.is_empty() {
            return;
        }
        for slot in done {
            let Some((id, clicked)) = mem.pending.remove(&slot) else { continue };
            let saved = self.art.get(&slot).and_then(|p| mtime(p));
            let fresh = saved.is_some_and(|m| m.duration_since(clicked).is_ok() || clicked.duration_since(m).is_ok_and(|d| d.as_secs() < 1));
            if fresh {
                mem.applied.insert(slot, (id, saved));
            }
        }
        store_mem(ctx, mem);
    }

    /// The asset (id) currently applied to the slot, if it came from the gallery this session.
    fn applied_asset(&self, ctx: &egui::Context, appid: u32, kind: ArtKind) -> Option<u64> {
        let (id, when) = load_mem(ctx).applied.get(&(appid, kind)).copied()?;
        let path = self.art.get(&(appid, kind))?;
        (mtime(path) == when).then_some(id)
    }

    fn missing_key_note(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = space::S;
            ui.label(RichText::new("").size(16.0).color(theme::ACCENT));
            ui.label(
                RichText::new("Connect SteamGridDB to browse and apply artwork — it only needs a free API key.")
                    .color(theme::TEXT_WEAK),
            );
        });
        vgap(ui, space::M);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = space::M;
            if theme::pill_button(ui, Some("⚙"), "Open Settings", PillKind::Secondary).clicked() {
                self.go(Page::Settings);
            }
            ui.hyperlink_to(RichText::new("Get a key ↗").size(13.0), crate::app::SGDB_KEY_URL);
        });
    }

    /// "SteamGridDB match  Name  2019  ✔ verified   [Change…]" — or the search field + results.
    fn match_line(&mut self, ui: &mut egui::Ui, appid: u32, key: &str) {
        let chosen = self.sgdb.chosen.get(&appid).cloned();
        let changing = self.sgdb.show_results || chosen.is_none();

        if let Some((id, name)) = &chosen {
            let hit = if self.sgdb.results_for == Some(appid) { self.sgdb.results.iter().find(|h| h.id == *id) } else { None };
            let (year, verified) = hit.map(|h| (h.year, h.verified)).unwrap_or((None, false));
            let mut toggle = false;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = space::S;
                ui.label(theme::caption("SteamGridDB match"));
                ui.label(RichText::new(name).font(FontId::new(15.0, theme::bold())).color(theme::TEXT));
                if let Some(y) = year {
                    ui.label(RichText::new(y.to_string()).color(theme::TEXT_WEAK));
                }
                if verified {
                    ui.label(RichText::new("✔ verified").size(12.5).color(theme::GOOD));
                }
                hgap(ui, space::M);
                let label = if changing { "Done" } else { "Change…" };
                if theme::pill_button(ui, None, label, PillKind::Ghost).clicked() {
                    toggle = true;
                }
            });
            if toggle {
                self.sgdb.show_results = !changing;
                if self.sgdb.show_results && self.sgdb.results_for != Some(appid) && !self.sgdb.searching {
                    if self.sgdb.term.trim().is_empty() {
                        self.sgdb.term = self.name_of(appid);
                    }
                    if !self.sgdb.term.trim().is_empty() {
                        self.search(appid, key.to_owned(), false);
                    }
                }
                return;
            }
        }
        if !changing {
            return;
        }

        if chosen.is_some() {
            vgap(ui, space::M);
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = theme::ROW_GAP;
            let w = (ui.available_width() - SEARCH_RESERVE_W).clamp(SEARCH_MIN_W, SEARCH_MAX_W);
            let resp = theme::search_field(ui, &mut self.sgdb.term, "Search SteamGridDB…", w);
            let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let clicked = ui
                .add_enabled_ui(!self.sgdb.searching, |ui| theme::pill_button(ui, None, "Search", PillKind::Secondary))
                .inner
                .clicked();
            if (enter || clicked) && !self.sgdb.term.trim().is_empty() && !self.sgdb.searching {
                self.search(appid, key.to_owned(), false);
            }
            if self.sgdb.searching {
                ui.spinner();
            }
        });

        if self.sgdb.results_for != Some(appid) || self.sgdb.results.is_empty() {
            if !self.sgdb.searching && self.sgdb.results_for == Some(appid) {
                vgap(ui, space::S);
                ui.label(theme::caption("No matches — try a shorter or different name."));
            }
            return;
        }

        vgap(ui, space::S);
        let mut mem = load_mem(ui.ctx());
        let chosen_id = chosen.as_ref().map(|c| c.0);
        let total = self.sgdb.results.len();
        let shown = if mem.show_all_results { total } else { total.min(RESULTS_FOLDED) };
        let row_w = ui.available_width().min(RESULTS_MAX_W);
        // Rows: L horizontal padding, S vertical (baked into RESULT_ROW_H), XS apart; S between inline parts.
        let pad_x = space::L;
        let mut pick = None;
        let t = theme::is_translucent(ui.ctx());
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = space::XS;
            for hit in self.sgdb.results.iter().take(shown) {
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(row_w, RESULT_ROW_H), Sense::click());
                if ui.is_rect_visible(rect) {
                    let p = ui.painter();
                    let selected = chosen_id == Some(hit.id);
                    if selected {
                        p.rect_filled(rect, Rounding::same(RESULT_ROUNDING), theme::surface(t));
                    } else if resp.hovered() {
                        p.rect_filled(rect, Rounding::same(RESULT_ROUNDING), theme::white(10));
                    }
                    let mut x = rect.left() + pad_x;
                    let cy = rect.center().y;
                    let name_g = p.layout_no_wrap(hit.name.clone(), FontId::new(14.0, theme::semibold()), theme::TEXT);
                    let name_w = name_g.size().x.min(row_w - RESULT_META_W);
                    let clipped = p.with_clip_rect(egui::Rect::from_min_max(rect.min, egui::pos2(x + name_w, rect.bottom())));
                    clipped.galley(egui::pos2(x, cy - name_g.size().y / 2.0), name_g, theme::TEXT);
                    x += name_w + space::S;
                    if let Some(y) = hit.year {
                        let r = p.text(egui::pos2(x, cy), Align2::LEFT_CENTER, y.to_string(), FontId::proportional(13.0), theme::TEXT_WEAK);
                        x = r.right() + space::S;
                    }
                    if hit.verified {
                        p.text(egui::pos2(x, cy), Align2::LEFT_CENTER, "✔ verified", FontId::proportional(12.0), theme::GOOD);
                    }
                    if selected {
                        p.text(egui::pos2(rect.right() - pad_x, cy), Align2::RIGHT_CENTER, "✔", FontId::proportional(13.0), theme::TEXT);
                    }
                }
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    pick = Some((hit.id, hit.name.clone()));
                }
            }
        });
        if total > RESULTS_FOLDED {
            vgap(ui, space::S);
            let label = if mem.show_all_results { "Show fewer".to_owned() } else { format!("Show all {total}") };
            if theme::pill_button(ui, None, &label, PillKind::Ghost).clicked() {
                mem.show_all_results = !mem.show_all_results;
                store_mem(ui.ctx(), mem);
            }
        }
        if let Some(game) = pick {
            self.sgdb.chosen.insert(appid, game);
            self.sgdb.show_results = false;
        }
    }

    fn slot_tabs(&mut self, ui: &mut egui::Ui, appid: u32) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(theme::ROW_GAP);
            for kind in ArtKind::ALL {
                let has = self.art.contains_key(&(appid, kind));
                let resp = theme::tab(ui, self.sgdb.tab == kind, kind.label(), has);
                let resp = if has { resp.on_hover_text("Has local artwork") } else { resp };
                if resp.clicked() {
                    self.sgdb.tab = kind;
                }
                if self.sgdb.downloading.contains(&(appid, kind)) {
                    ui.add(egui::Spinner::new().size(CHIP_SPINNER).color(theme::ACCENT));
                }
            }
        });
    }

    fn current_slot(&mut self, ui: &mut egui::Ui, appid: u32) {
        let kind = self.sgdb.tab;
        let current = self.art.get(&(appid, kind)).cloned();
        let rr = theme::SMALL_ROUNDING;

        theme::overline(ui, &format!("Current {}", kind.label()));
        vgap(ui, space::S);
        let size = preview_size(kind);
        let (rect, resp) = ui.allocate_exact_size(size, Sense::hover());
        if ui.is_rect_visible(rect) {
            if is_contain(kind) {
                paint_checker(ui, rect, rr);
            }
            let shown = match &current {
                Some(path) => {
                    let inner = if is_contain(kind) { rect.shrink(PREVIEW_CONTAIN_INSET) } else { rect };
                    theme::paint_image(ui, inner, &file_uri(path), fit_for(kind), rr) != ImgState::Failed
                }
                None => false,
            };
            if !shown {
                if !is_contain(kind) {
                    theme::paint_frost_placeholder(ui, rect, rr);
                }
                let msg = if current.is_some() { "Can't preview" } else { "Empty" };
                ui.painter().text(rect.center(), Align2::CENTER_CENTER, msg, FontId::proportional(12.5), theme::TEXT_WEAK);
            }
        }
        if let Some(path) = &current {
            resp.on_hover_text(path.display().to_string());
        }

        vgap(ui, space::S);
        match current.clone() {
            Some(path) => {
                if theme::pill_button(ui, None, "Remove", PillKind::Secondary).clicked() {
                    self.remove_art(appid, kind, path);
                }
            }
            None => {
                ui.label(theme::caption("Nothing set — Steam shows its default."));
            }
        }

        if kind == ArtKind::Logo {
            vgap(ui, space::L);
            self.logo_settings(ui, appid, current.is_some());
        }
    }

    /// Pin + width for the logo, stacked to fit the left column (overline → rows S, rows M apart).
    fn logo_settings(&mut self, ui: &mut egui::Ui, appid: u32, has_logo: bool) {
        theme::overline(ui, "Logo placement");
        vgap(ui, space::S);
        let s = &mut self.settings;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = space::S;
            ui.label(RichText::new("Position").color(theme::TEXT_WEAK));
            egui::ComboBox::from_id_salt(ui.id().with("logo_pin")).selected_text(pin_label(s.logo_pin)).width(LOGO_PIN_COMBO_W).show_ui(
                ui,
                |ui| {
                    for p in [LogoPin::BottomLeft, LogoPin::UpperLeft, LogoPin::CenterCenter, LogoPin::UpperCenter, LogoPin::BottomCenter] {
                        ui.selectable_value(&mut s.logo_pin, p, pin_label(p));
                    }
                },
            );
        });
        vgap(ui, space::M);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = space::S;
            ui.label(RichText::new("Width").color(theme::TEXT_WEAK));
            ui.spacing_mut().slider_width = LOGO_WIDTH_SLIDER_W;
            ui.add(egui::Slider::new(&mut s.logo_width_pct, 10.0..=100.0).suffix(" %").fixed_decimals(0));
        });
        vgap(ui, space::M);
        let resp = ui
            .add_enabled_ui(has_logo, |ui| theme::pill_button(ui, None, "Apply position", PillKind::Secondary))
            .inner
            .on_hover_text("Write the logo placement for this game's library page");
        if resp.clicked() {
            self.write_logo_position(appid);
        }
    }

    /// Style chips + include toggles, bound to the settings (overline → row S, rows M apart).
    fn filters(&mut self, ui: &mut egui::Ui, kind: ArtKind) {
        theme::overline(ui, &format!("{} styles", kind.label()));
        vgap(ui, space::S);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(theme::ROW_GAP);
            style_chips(ui, &mut self.settings, kind);
        });
        vgap(ui, space::M);
        theme::overline(ui, "Include");
        vgap(ui, space::S);
        ui.horizontal_wrapped(|ui| {
            // Toggles carry no fill, so they sit one step further apart than chips (still more x than y).
            ui.spacing_mut().item_spacing = Vec2::new(space::L, theme::ROW_GAP);
            theme::toggle(ui, &mut self.settings.animated, "Animated");
            theme::toggle(ui, &mut self.settings.nsfw, "NSFW");
            theme::toggle(ui, &mut self.settings.humor, "Humor");
        });
    }

    /// Loading placeholder with exactly the gallery's geometry (header row, HEADER_GAP, same columns, tile
    /// size and GRID_GAP), so nothing moves when the results arrive.
    fn skeleton_grid(&self, ui: &mut egui::Ui, kind: ArtKind) {
        const HEADER_BAR: Vec2 = Vec2::new(120.0, 12.0);
        const LINE_BAR_H: (f32, f32) = (10.0, 8.0);
        const LINE_BAR_W: (f32, f32) = (0.55, 0.35);
        const BAR_ROUNDING: f32 = 4.0;

        gallery_header(ui, |ui| {
            let (rect, _) = ui.allocate_exact_size(HEADER_BAR, Sense::hover());
            paint_skeleton(ui, rect, BAR_ROUNDING, 0.0);
        });
        let (cols, img) = grid_layout(ui.available_width(), kind);
        let rows = match kind {
            ArtKind::Grid | ArtKind::Icon => 2,
            _ => 3,
        };
        // Bars sit vertically centred on the caption lines that gallery_tile paints.
        let (title_h, sub_h) = ui.fonts(|f| (f.row_height(&caption_title_font()), f.row_height(&caption_sub_font())));
        let title_cy = img.y + CAPTION_GAP + title_h / 2.0;
        let sub_cy = img.y + CAPTION_GAP + CAPTION_LINE + sub_h / 2.0;
        grid_rows(ui, cols, rows * cols, |ui, i| {
            let (rect, _) = ui.allocate_exact_size(tile_size(img), Sense::hover());
            if ui.is_rect_visible(rect) {
                let phase = i as f32 * 0.35;
                paint_skeleton(ui, egui::Rect::from_min_size(rect.min, img), theme::SMALL_ROUNDING, phase);
                let x = rect.left() + CAPTION_NUDGE_X;
                let l1 = egui::Rect::from_min_size(
                    egui::pos2(x, rect.top() + title_cy - LINE_BAR_H.0 / 2.0),
                    Vec2::new(img.x * LINE_BAR_W.0, LINE_BAR_H.0),
                );
                let l2 = egui::Rect::from_min_size(
                    egui::pos2(x, rect.top() + sub_cy - LINE_BAR_H.1 / 2.0),
                    Vec2::new(img.x * LINE_BAR_W.1, LINE_BAR_H.1),
                );
                paint_skeleton(ui, l1, BAR_ROUNDING, phase);
                paint_skeleton(ui, l2, BAR_ROUNDING, phase);
            }
        });
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(40));
    }

    /// Centred, quiet empty state for the gallery; returns true if the optional pill was clicked.
    /// XL above/below; icon → title S, title → body XS, body → pill L.
    fn gallery_empty(&self, ui: &mut egui::Ui, title: &str, body: &str, button: Option<&str>) -> bool {
        let mut clicked = false;
        ui.vertical_centered(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.add_space(space::XL);
            ui.label(RichText::new("▦").size(30.0).color(theme::TEXT_FAINT));
            ui.add_space(space::S);
            ui.label(RichText::new(title).font(FontId::new(16.0, theme::semibold())).color(theme::TEXT));
            ui.add_space(space::XS);
            ui.label(RichText::new(body).color(theme::TEXT_WEAK));
            if let Some(b) = button {
                ui.add_space(space::L);
                clicked = theme::pill_button(ui, None, b, PillKind::Secondary).clicked();
            }
            ui.add_space(space::XL);
        });
        clicked
    }

    fn gallery(&mut self, ui: &mut egui::Ui, appid: u32, kind: ArtKind) {
        if self.sgdb.assets_loading {
            self.skeleton_grid(ui, kind);
            return;
        }
        if let Some(e) = self.sgdb.assets_error.clone() {
            if self.gallery_empty(ui, "Couldn't load artwork", &e, Some("⟳  Retry")) {
                self.sgdb.assets_key = None;
            }
            return;
        }
        if self.sgdb.assets.is_empty() {
            let filtered = !self.settings.styles_for(kind).is_empty();
            let (title, body, btn) = if filtered {
                ("No matches", "Nothing on SteamGridDB matches these styles.", Some("Clear style filters"))
            } else {
                ("No artwork yet", "SteamGridDB has no artwork of this kind for this game.", None)
            };
            if self.gallery_empty(ui, title, body, btn) {
                self.settings.styles_for_mut(kind).clear();
            }
            return;
        }

        let count = self.sgdb.assets.len();
        gallery_header(ui, |ui| {
            ui.label(RichText::new(format!("{count} results")).font(FontId::new(14.0, theme::semibold())));
            ui.label(theme::caption("·  click one to apply"));
        });

        let applied = self.applied_asset(ui.ctx(), appid, kind);
        let (cols, img) = grid_layout(ui.available_width(), kind);
        let mut clicked: Option<Asset> = None;
        let assets = &self.sgdb.assets;
        let downloading = &self.sgdb.downloading_asset;
        grid_rows(ui, cols, count, |ui, i| {
            let asset = &assets[i];
            let busy = downloading.contains(&asset.id);
            let resp = gallery_tile(ui, img, kind, asset, applied == Some(asset.id), busy);
            let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_ui(|ui| {
                ui.label(RichText::new(asset.style.replace('_', " ")).font(FontId::new(13.5, theme::semibold())));
                ui.label(theme::caption(format!("{} × {}  ·  {}", asset.width, asset.height, asset.mime)));
                if !asset.author.is_empty() {
                    ui.label(theme::caption(format!("by {}", asset.author)));
                }
                ui.label(theme::caption(format!("score {}", asset.score)));
                if thumb_unrenderable(asset) {
                    ui.label(theme::caption("Animated — no preview available"));
                }
            });
            if resp.clicked() && !busy {
                clicked = Some(asset.clone());
            }
        });
        if let Some(asset) = clicked {
            let before = self.sgdb.downloading_asset.contains(&asset.id);
            self.download_asset(appid, kind, &asset);
            if !before && self.sgdb.downloading_asset.contains(&asset.id) {
                let mut mem = load_mem(ui.ctx());
                mem.pending.insert((appid, kind), (asset.id, SystemTime::now()));
                store_mem(ui.ctx(), mem);
            }
        }
    }

    // ------------------------------------------------------------------ workers

    fn search(&mut self, appid: u32, key: String, auto: bool) {
        let term = self.sgdb.term.trim().to_owned();
        self.sgdb.searching = true;
        self.spawn(move || {
            let result = sgdb::Client::new(&key).search(&term).map_err(err_str);
            Msg::Search { appid, auto, result }
        });
    }

    fn fetch_assets(&mut self, key_req: AssetsKey, api_key: String) {
        self.sgdb.assets_key = Some(key_req.clone());
        self.sgdb.assets.clear();
        self.sgdb.assets_error = None;
        self.sgdb.assets_loading = true;
        self.spawn(move || {
            let q = Query { styles: &key_req.styles, animated: key_req.animated, nsfw: key_req.nsfw, humor: key_req.humor };
            let result = sgdb::Client::new(&api_key).assets(key_req.game_id, key_req.kind, &q).map_err(err_str);
            Msg::Assets { key: key_req, result }
        });
    }

    fn download_asset(&mut self, appid: u32, kind: ArtKind, asset: &Asset) {
        let (Some(grid), Some(key)) = (self.grid_dir.clone(), self.api_key()) else { return };
        if !self.sgdb.downloading.insert((appid, kind)) {
            self.toast(crate::app::ToastKind::Info, "Already downloading this slot…");
            return;
        }
        self.sgdb.downloading_asset.insert(asset.id);
        let old = self.art.get(&(appid, kind)).cloned();
        let (url, mime, animated, id) = (asset.url.clone(), asset.mime.clone(), asset.animated, asset.id);
        let (pin, width) = (self.settings.logo_pin, self.settings.logo_width_pct);
        self.spawn(move || {
            let result = (|| -> anyhow::Result<PathBuf> {
                let bytes = sgdb::Client::new(&key).download(&url)?;
                let path = artwork::save(&grid, appid, kind, &bytes, &mime, animated)?;
                if kind == ArtKind::Logo {
                    artwork::write_logo_position(&grid, appid, pin, width)?;
                }
                Ok(path)
            })()
            .map_err(err_str);
            Msg::ArtSaved { appid, kind, asset_id: Some(id), old, result }
        });
    }

    fn remove_art(&mut self, appid: u32, kind: ArtKind, old: PathBuf) {
        let Some(grid) = self.grid_dir.clone() else { return };
        self.spawn(move || {
            let result = artwork::remove(&grid, appid, kind).map_err(err_str);
            Msg::ArtRemoved { appid, kind, old, result }
        });
    }

    fn write_logo_position(&mut self, appid: u32) {
        let Some(grid) = self.grid_dir.clone() else { return };
        let (pin, width) = (self.settings.logo_pin, self.settings.logo_width_pct);
        self.spawn(move || Msg::LogoPositioned(artwork::write_logo_position(&grid, appid, pin, width).map_err(err_str)));
    }

    /// Fill empty artwork slots for the given games on a worker (cancellable).
    pub(crate) fn start_auto_art(&mut self, appids: Vec<u32>) {
        if self.auto.is_some() {
            return;
        }
        let Some(key) = self.api_key() else {
            self.toast_err("Add a SteamGridDB API key in Settings first");
            return;
        };
        let Some(grid) = self.grid_dir.clone() else { return };
        let jobs: Vec<AutoJob> = appids
            .iter()
            .filter_map(|id| self.shortcuts.iter().find(|s| s.appid == *id))
            .filter(|s| ArtKind::ALL.iter().any(|k| !self.art.contains_key(&(s.appid, *k))))
            .map(|s| AutoJob { appid: s.appid, name: s.app_name.clone(), game: self.sgdb.chosen.get(&s.appid).map(|c| c.0) })
            .collect();
        if jobs.is_empty() {
            self.toast(crate::app::ToastKind::Info, "Nothing to do — all artwork slots are filled");
            return;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        self.auto = Some(AutoState { cancel: cancel.clone(), done: 0, total: jobs.len(), current: String::new() });
        let prefs = AutoPrefs::from(&self.settings);
        let courier = self.courier();
        std::thread::spawn(move || auto_worker(jobs, grid, key, prefs, cancel, courier));
    }
}

fn auto_worker(jobs: Vec<AutoJob>, grid: PathBuf, key: String, prefs: AutoPrefs, cancel: Arc<AtomicBool>, c: Courier) {
    let client = sgdb::Client::new(&key);
    let total = jobs.len();
    let mut saved = 0;
    let mut failures = vec![];
    let mut cancelled = false;
    for (i, job) in jobs.into_iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            cancelled = true;
            break;
        }
        c.send(Msg::AutoProgress { done: i, total, current: job.name.clone() });

        let game = match job.game {
            Some(id) => id,
            None => match client.search(&job.name) {
                Ok(hits) => match best_hit(&hits) {
                    Some(h) => {
                        c.send(Msg::Matched { appid: job.appid, game: (h.id, h.name.clone()) });
                        h.id
                    }
                    None => {
                        failures.push(format!("{}: no match", job.name));
                        continue;
                    }
                },
                Err(e) => {
                    failures.push(format!("{}: {}", job.name, err_str(e)));
                    continue;
                }
            },
        };

        for kind in ArtKind::ALL {
            if cancel.load(Ordering::Relaxed) {
                cancelled = true;
                break;
            }
            if artwork::existing(&grid, job.appid, kind).is_some() {
                continue;
            }
            match auto_one(&client, &grid, job.appid, game, kind, &prefs) {
                Ok(Some(path)) => {
                    saved += 1;
                    c.send(Msg::ArtSaved { appid: job.appid, kind, asset_id: None, old: None, result: Ok(path) });
                }
                Ok(None) => {}
                Err(e) => failures.push(format!("{} {}: {}", job.name, kind.label().to_lowercase(), err_str(e))),
            }
        }
        if cancelled {
            break;
        }
    }
    c.send(Msg::AutoProgress { done: total, total, current: String::new() });
    c.send(Msg::AutoDone { saved, failures, cancelled });
}

/// Pick the top asset of `kind` (preferred styles first, any style as fallback) and save it.
fn auto_one(
    client: &sgdb::Client,
    grid: &std::path::Path,
    appid: u32,
    game: u64,
    kind: ArtKind,
    prefs: &AutoPrefs,
) -> anyhow::Result<Option<PathBuf>> {
    let styles = prefs.styles(kind);
    let q = Query { styles, animated: prefs.animated, nsfw: prefs.nsfw, humor: prefs.humor };
    let mut assets = client.assets(game, kind, &q)?;
    if assets.is_empty() && !styles.is_empty() {
        let any = Query { styles: &[], ..q };
        assets = client.assets(game, kind, &any)?;
    }
    let Some(asset) = assets.into_iter().next() else { return Ok(None) };
    let bytes = client.download(&asset.url)?;
    let path = artwork::save(grid, appid, kind, &bytes, &asset.mime, asset.animated)?;
    if kind == ArtKind::Logo {
        artwork::write_logo_position(grid, appid, prefs.pin, prefs.width)?;
    }
    Ok(Some(path))
}
