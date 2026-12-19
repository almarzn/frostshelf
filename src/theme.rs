//! Neutral dark, ytm-rs-inspired look over a Windows 11 backdrop: palette, visuals, reusable frames and widgets,
//! and the native backdrop (acrylic / mica / tabbed) via window-vibrancy.
use crate::model::Backdrop;
use eframe::egui::{
    self, Color32, FontFamily, FontId, Margin, Response, RichText, Rounding, Sense, Shadow, Stroke, TextStyle, Ui,
    Vec2, WidgetText,
};

/// Icy accent (#7cc4ff), used sparingly: progress, focus, status dots.
pub const ACCENT: Color32 = Color32::from_rgb(0x7c, 0xc4, 0xff);
/// Dark text used on top of light (white / accent) fills.
pub const ON_ACCENT: Color32 = Color32::from_rgb(0x0f, 0x0f, 0x10);
pub const TEXT: Color32 = Color32::from_rgb(0xf4, 0xf4, 0xf5);
pub const TEXT_WEAK: Color32 = Color32::from_rgb(0xa1, 0xa1, 0xaa);
pub const TEXT_FAINT: Color32 = Color32::from_rgb(0x71, 0x71, 0x7a);
pub const GOOD: Color32 = Color32::from_rgb(0x7d, 0xe0, 0xb0);
pub const WARN: Color32 = Color32::from_rgb(0xff, 0xc8, 0x6e);
pub const BAD: Color32 = Color32::from_rgb(0xff, 0x8a, 0x8a);

pub const ROUNDING: f32 = 10.0;
pub const SMALL_ROUNDING: f32 = 6.0;
/// Spacing scale (px). Use ONLY these values for margins, gaps and paddings.
/// Rule of thumb: horizontal padding is one step larger than vertical padding.
pub mod space {
    pub const XS: f32 = 4.0;
    pub const S: f32 = 8.0;
    pub const M: f32 = 12.0;
    pub const L: f32 = 16.0;
    pub const XL: f32 = 24.0;
    pub const XXL: f32 = 32.0;
    pub const XXXL: f32 = 48.0;
}

/// Width of the left navigation sidebar.
pub const SIDEBAR_W: f32 = 232.0;
/// Sidebar inner padding: x / y.
pub const SIDEBAR_PAD: egui::Vec2 = egui::Vec2::new(space::L, space::M);
/// Horizontal padding of page content (top row, pages, bottom bar all align to this).
pub const PAGE_PAD: f32 = space::XXL;
/// Vertical gap between major page sections.
pub const SECTION_GAP: f32 = space::XXL;
/// Gap between a section header and its content.
pub const HEADER_GAP: f32 = space::M;
/// Grid gaps: horizontal / vertical (cards carry their own caption, so rows need less).
pub const GRID_GAP: egui::Vec2 = egui::Vec2::new(space::L, space::XL);
/// Pill buttons: height and horizontal padding.
pub const PILL_H: f32 = 32.0;
pub const PILL_PAD_X: f32 = space::L;
/// Chips: height and horizontal padding.
pub const CHIP_H: f32 = 28.0;
pub const CHIP_PAD_X: f32 = space::M;
/// Gap between buttons/chips in a row.
pub const ROW_GAP: f32 = space::S;

/// Name of the semibold font family registered in main.rs (falls back to proportional).
pub const SEMIBOLD: &str = "semibold";
/// Name of the bold font family registered in main.rs (falls back to semibold).
pub const BOLD: &str = "bold";

fn translucent_id() -> egui::Id {
    egui::Id::new("frostshelf.translucent")
}

/// Whether the current theme is see-through (a backdrop is active).
pub fn is_translucent(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(translucent_id())).unwrap_or(true)
}

fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

/// White with the given alpha (unmultiplied).
pub fn white(a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(255, 255, 255, a)
}

/// Page/content background.
pub fn panel_fill(translucent: bool) -> Color32 {
    if translucent {
        rgba(16, 16, 18, 232)
    } else {
        Color32::from_rgb(24, 24, 27)
    }
}

/// Sidebar and bottom bar background (a touch darker than content).
pub fn chrome_fill(translucent: bool) -> Color32 {
    if translucent {
        rgba(6, 6, 8, 240)
    } else {
        Color32::from_rgb(16, 16, 18)
    }
}

/// Subtle raised surface (search field, chips, secondary pills, list hover).
pub fn surface(translucent: bool) -> Color32 {
    if translucent {
        white(20)
    } else {
        Color32::from_rgb(39, 39, 42)
    }
}

/// Card background (used only where a grouped block really helps).
pub fn card_fill(translucent: bool) -> Color32 {
    if translucent {
        white(9)
    } else {
        Color32::from_rgb(30, 30, 33)
    }
}

/// Apply dark frosty visuals and spacing. Call again when the backdrop changes.
pub fn apply(ctx: &egui::Context, backdrop: Backdrop) {
    let translucent = backdrop != Backdrop::None;
    ctx.data_mut(|d| d.insert_temp(translucent_id(), translucent));

    let mut style = (*ctx.style()).clone();
    let mut v = egui::Visuals::dark();

    v.override_text_color = None;
    v.panel_fill = panel_fill(translucent);
    v.window_fill = if translucent { rgba(30, 30, 33, 238) } else { Color32::from_rgb(30, 30, 33) };
    v.window_stroke = stroke(1.0, white(18));
    v.window_rounding = Rounding::same(ROUNDING);
    v.menu_rounding = Rounding::same(SMALL_ROUNDING);
    v.window_shadow = Shadow { offset: Vec2::new(0.0, 10.0), blur: 32.0, spread: 0.0, color: Color32::from_black_alpha(110) };
    v.popup_shadow = Shadow { offset: Vec2::new(0.0, 6.0), blur: 18.0, spread: 0.0, color: Color32::from_black_alpha(90) };
    v.extreme_bg_color = if translucent { white(16) } else { Color32::from_rgb(39, 39, 42) };
    v.faint_bg_color = white(6);
    v.code_bg_color = white(10);
    v.hyperlink_color = ACCENT;
    v.warn_fg_color = WARN;
    v.error_fg_color = BAD;
    v.selection.bg_fill = Color32::from_rgba_unmultiplied(0x7c, 0xc4, 0xff, 60);
    v.selection.stroke = stroke(1.0, ACCENT);
    v.window_highlight_topmost = false;
    v.slider_trailing_fill = true;
    v.striped = false;

    let r = Rounding::same(SMALL_ROUNDING);
    let w = &mut v.widgets;
    w.noninteractive.bg_fill = card_fill(translucent);
    w.noninteractive.weak_bg_fill = card_fill(translucent);
    w.noninteractive.bg_stroke = stroke(1.0, white(14));
    w.noninteractive.fg_stroke = stroke(1.0, TEXT);
    w.noninteractive.rounding = r;

    w.inactive.bg_fill = surface(translucent);
    w.inactive.weak_bg_fill = surface(translucent);
    w.inactive.bg_stroke = Stroke::NONE;
    w.inactive.fg_stroke = stroke(1.0, TEXT);
    w.inactive.rounding = r;

    w.hovered.bg_fill = white(34);
    w.hovered.weak_bg_fill = white(30);
    w.hovered.bg_stroke = Stroke::NONE;
    w.hovered.fg_stroke = stroke(1.5, Color32::WHITE);
    w.hovered.rounding = r;
    w.hovered.expansion = 0.0;

    w.active.bg_fill = white(44);
    w.active.weak_bg_fill = white(40);
    w.active.bg_stroke = Stroke::NONE;
    w.active.fg_stroke = stroke(1.5, Color32::WHITE);
    w.active.rounding = r;
    w.active.expansion = 0.0;

    w.open.bg_fill = white(26);
    w.open.weak_bg_fill = white(22);
    w.open.bg_stroke = Stroke::NONE;
    w.open.fg_stroke = stroke(1.0, TEXT);
    w.open.rounding = r;

    style.visuals = v;

    let s = &mut style.spacing;
    s.item_spacing = Vec2::new(space::S, space::S);
    s.button_padding = Vec2::new(space::L, space::XS + 2.0);
    s.interact_size = Vec2::new(40.0, 28.0);
    s.window_margin = Margin::symmetric(space::XL, space::L);
    s.menu_margin = Margin::symmetric(space::M, space::S);
    s.combo_width = 180.0;
    s.text_edit_width = 280.0;
    s.icon_width = 16.0;
    s.icon_width_inner = 9.0;
    s.scroll = egui::style::ScrollStyle::floating();

    style.text_styles = [
        (TextStyle::Heading, FontId::new(22.0, bold())),
        (TextStyle::Body, FontId::new(14.0, FontFamily::Proportional)),
        (TextStyle::Button, FontId::new(13.5, semibold())),
        (TextStyle::Small, FontId::new(11.5, FontFamily::Proportional)),
        (TextStyle::Monospace, FontId::new(13.0, FontFamily::Monospace)),
    ]
    .into();

    ctx.set_style(style);
}

/// The semibold family if it was registered, otherwise proportional.
pub fn semibold() -> FontFamily {
    FontFamily::Name(SEMIBOLD.into())
}

/// The bold family if it was registered, otherwise semibold.
pub fn bold() -> FontFamily {
    FontFamily::Name(BOLD.into())
}

// ---------------------------------------------------------------------------- frames

/// Frame for the sidebar and bottom bar.
pub fn chrome_frame(ctx: &egui::Context, margin: Margin) -> egui::Frame {
    egui::Frame::none().fill(chrome_fill(is_translucent(ctx))).inner_margin(margin)
}

/// Frame for the central (page) panel.
pub fn central_frame(ctx: &egui::Context) -> egui::Frame {
    egui::Frame::none().fill(panel_fill(is_translucent(ctx))).inner_margin(Margin::ZERO)
}

/// Inner page padding to use inside a ScrollArea of the central panel.
pub fn page_frame() -> egui::Frame {
    egui::Frame::none().inner_margin(Margin { left: PAGE_PAD, right: PAGE_PAD, top: space::S, bottom: space::XXL })
}

// ---------------------------------------------------------------------------- type

/// Large bold page title ("Library", a game name, "Settings").
pub fn page_title(ui: &mut Ui, text: &str) -> Response {
    ui.label(RichText::new(text).font(FontId::new(30.0, bold())).color(TEXT))
}

/// Small uppercase, letter-spaced label shown above a title ("NON-STEAM GAMES").
pub fn overline(ui: &mut Ui, text: &str) -> Response {
    ui.label(RichText::new(text.to_uppercase()).font(FontId::new(11.0, semibold())).color(TEXT_WEAK).extra_letter_spacing(0.6))
}

/// Bold section header ("Details", "Artwork").
pub fn section_header(ui: &mut Ui, text: &str) -> Response {
    ui.label(RichText::new(text).font(FontId::new(20.0, bold())).color(TEXT))
}

/// Small, weak caption.
pub fn caption(text: impl Into<String>) -> RichText {
    RichText::new(text.into()).size(12.5).color(TEXT_WEAK)
}

// ---------------------------------------------------------------------------- buttons

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PillKind {
    /// White fill, dark text — the one main action on screen (ytm-rs "Play").
    Primary,
    /// Grey translucent fill, white text.
    Secondary,
    /// No fill until hovered.
    Ghost,
    /// Red-tinted text.
    Danger,
}

/// Fully rounded pill button. `icon` is an optional leading glyph.
pub fn pill_button(ui: &mut Ui, icon: Option<&str>, text: &str, kind: PillKind) -> Response {
    let t = is_translucent(ui.ctx());
    let label = match icon {
        Some("") | None => text.to_owned(),
        Some(i) if !text.is_empty() => format!("{i}  {text}"),
        Some(i) => i.to_owned(),
    };
    let (fill, color) = match kind {
        PillKind::Primary => (Color32::WHITE, ON_ACCENT),
        PillKind::Secondary => (surface(t), TEXT),
        PillKind::Ghost => (Color32::TRANSPARENT, TEXT),
        PillKind::Danger => (Color32::from_rgba_unmultiplied(255, 120, 120, 22), BAD),
    };
    let h = PILL_H;
    ui.spacing_mut().button_padding = Vec2::new(PILL_PAD_X, space::XS);
    let btn = egui::Button::new(RichText::new(label).font(FontId::new(13.5, semibold())).color(color))
        .fill(fill)
        .stroke(Stroke::NONE)
        .rounding(Rounding::same(h / 2.0))
        .min_size(Vec2::new(0.0, h));
    let resp = ui.add(btn);
    if resp.hovered() && ui.is_enabled() {
        let overlay = match kind {
            PillKind::Primary => Color32::from_black_alpha(26),
            _ => white(14),
        };
        ui.painter().rect_filled(resp.rect, Rounding::same(h / 2.0), overlay);
    }
    resp
}

/// White primary pill.
pub fn primary_button(ui: &mut Ui, text: &str) -> Response {
    pill_button(ui, None, text, PillKind::Primary)
}

/// Grey secondary pill.
pub fn button(ui: &mut Ui, text: impl Into<WidgetText>) -> Response {
    let text: WidgetText = text.into();
    pill_button(ui, None, text.text(), PillKind::Secondary)
}

/// Round ghost icon button (chevrons, ⋮, refresh…). `size` is the diameter.
pub fn icon_button(ui: &mut Ui, glyph: &str, size: f32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        if resp.hovered() && ui.is_enabled() {
            p.circle_filled(rect.center(), size / 2.0, white(22));
        }
        let color = if ui.is_enabled() { TEXT } else { TEXT_FAINT };
        p.text(rect.center(), egui::Align2::CENTER_CENTER, glyph, FontId::new(size * 0.5, FontFamily::Proportional), color);
    }
    resp
}

/// Grey rounded chip (filters, styles). Selected chips turn white with dark text.
pub fn chip(ui: &mut Ui, selected: bool, text: &str) -> Response {
    let t = is_translucent(ui.ctx());
    let (fill, color) = if selected { (Color32::WHITE, ON_ACCENT) } else { (surface(t), TEXT) };
    ui.spacing_mut().button_padding = Vec2::new(CHIP_PAD_X, space::XS);
    let resp = ui.add(
        egui::Button::new(RichText::new(text).font(FontId::new(12.5, semibold())).color(color))
            .fill(fill)
            .stroke(Stroke::NONE)
            .rounding(Rounding::same(SMALL_ROUNDING))
            .min_size(Vec2::new(0.0, CHIP_H)),
    );
    if resp.hovered() && !selected {
        ui.painter().rect_filled(resp.rect, Rounding::same(SMALL_ROUNDING), white(12));
    }
    resp
}

/// Tab used for the artwork slots — same look as a chip; a dot marks slots with art.
pub fn tab(ui: &mut Ui, selected: bool, text: &str, has_dot: bool) -> Response {
    let label = if has_dot { format!("{text}  \u{2022}") } else { text.to_owned() };
    chip(ui, selected, &label)
}

/// Left-nav row: icon + label, full width, rounded fill when selected (ytm-rs sidebar).
pub fn nav_item(ui: &mut Ui, icon: &str, text: &str, selected: bool) -> Response {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 36.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let t = is_translucent(ui.ctx());
        if selected {
            p.rect_filled(rect, Rounding::same(8.0), surface(t));
        } else if resp.hovered() {
            p.rect_filled(rect, Rounding::same(8.0), white(10));
        }
        let color = if selected { TEXT } else { Color32::from_gray(205) };
        p.text(
            egui::pos2(rect.left() + space::M + 8.0, rect.center().y),
            egui::Align2::CENTER_CENTER,
            icon,
            FontId::new(15.0, FontFamily::Proportional),
            color,
        );
        let font = if selected { FontId::new(13.5, semibold()) } else { FontId::new(13.5, FontFamily::Proportional) };
        p.text(egui::pos2(rect.left() + space::M + 16.0 + space::M, rect.center().y), egui::Align2::LEFT_CENTER, text, font, color);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Pill-shaped search field with a leading magnifier. Returns the TextEdit response.
pub fn search_field(ui: &mut Ui, text: &mut String, hint: &str, width: f32) -> Response {
    let t = is_translucent(ui.ctx());
    let h = 34.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, h), Sense::hover());
    ui.painter().rect_filled(rect, Rounding::same(h / 2.0), surface(t));
    ui.painter().text(
        egui::pos2(rect.left() + space::L + 6.0, rect.center().y),
        egui::Align2::CENTER_CENTER,
        "🔍",
        FontId::new(12.5, FontFamily::Proportional),
        TEXT_WEAK,
    );
    let inner = egui::Rect::from_min_max(egui::pos2(rect.left() + space::L + 12.0 + space::M, rect.top()), egui::pos2(rect.right() - space::L, rect.bottom()));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::left_to_right(egui::Align::Center)));
    child.add(
        egui::TextEdit::singleline(text)
            .hint_text(RichText::new(hint).color(TEXT_FAINT))
            .frame(false)
            .desired_width(inner.width())
            .vertical_align(egui::Align::Center)
            .font(FontId::new(13.5, FontFamily::Proportional)),
    )
}

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_premultiplied(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()), l(a.a(), b.a()))
}

/// Toggle switch with a label (white knob track when on, like the rest of the mono UI).
pub fn toggle(ui: &mut Ui, on: &mut bool, text: &str) -> Response {
    let galley = WidgetText::from(text).into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, TextStyle::Body);
    let sw = Vec2::new(34.0, 18.0);
    let size = Vec2::new(sw.x + 10.0 + galley.size().x, sw.y.max(galley.size().y).max(26.0));
    let (rect, mut resp) = ui.allocate_exact_size(size, Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, ui.is_enabled(), *on, text));
    if ui.is_rect_visible(rect) {
        let t = ui.ctx().animate_bool(resp.id, *on);
        let track = egui::Rect::from_min_size(egui::pos2(rect.left(), rect.center().y - sw.y / 2.0), sw);
        let hovered = resp.hovered();
        let off_fill = if hovered { white(40) } else { white(28) };
        let p = ui.painter();
        p.rect_filled(track, Rounding::same(sw.y / 2.0), mix(off_fill, Color32::WHITE, t));
        let r = sw.y / 2.0 - 3.0;
        let cx = egui::lerp((track.left() + sw.y / 2.0)..=(track.right() - sw.y / 2.0), t);
        let knob = mix(Color32::from_gray(225), ON_ACCENT, t);
        p.circle_filled(egui::pos2(cx, track.center().y), r, knob);
        let tp = egui::pos2(track.right() + 10.0, rect.center().y - galley.size().y / 2.0);
        let color = if ui.is_enabled() { TEXT } else { TEXT_WEAK };
        p.galley(tp, galley, color);
    }
    resp
}

/// Paint a small rounded badge whose right/top edge is anchored at `anchor`; returns its rect.
pub fn paint_badge(ui: &Ui, anchor: egui::Pos2, text: &str, color: Color32) -> egui::Rect {
    let p = ui.painter();
    let galley = p.layout_no_wrap(text.to_owned(), FontId::new(10.5, semibold()), color);
    let size = galley.size() + Vec2::new(12.0, 4.0);
    let rect = egui::Rect::from_min_size(egui::pos2(anchor.x - size.x, anchor.y), size);
    p.rect_filled(rect, Rounding::same(size.y / 2.0), Color32::from_rgba_unmultiplied(10, 10, 12, 200));
    p.galley(rect.min + Vec2::new(6.0, 2.0), galley, color);
    rect
}

/// White selection ring around a card (ytm-rs theme picker), with a check bubble.
pub fn paint_selected_ring(ui: &Ui, rect: egui::Rect, rounding: f32) {
    let p = ui.painter();
    p.rect_stroke(rect.expand(3.0), Rounding::same(rounding + 3.0), stroke(2.0, Color32::WHITE));
    let c = egui::pos2(rect.right() - 14.0, rect.top() + 14.0);
    p.circle_filled(c, 10.0, Color32::WHITE);
    p.text(c, egui::Align2::CENTER_CENTER, "✔", FontId::new(11.0, FontFamily::Proportional), ON_ACCENT);
}

/// Thin progress line (bottom bar / sync), accent on a faint track.
pub fn paint_progress_line(ui: &Ui, rect: egui::Rect, frac: f32) {
    let p = ui.painter();
    p.rect_filled(rect, Rounding::ZERO, white(14));
    let mut done = rect;
    done.set_width(rect.width() * frac.clamp(0.0, 1.0));
    p.rect_filled(done, Rounding::ZERO, ACCENT);
}

/// A cover-art card: image (or placeholder) on top, bold title + weak subtitle below,
/// borderless (ytm-rs grid cards). Returns the click response for the whole card.
/// `img_size` is the artwork size; the card is that wide.
pub fn cover_card(
    ui: &mut Ui,
    img_size: Vec2,
    uri: Option<&str>,
    fit: Fit,
    title: &str,
    subtitle: &str,
    selected: bool,
) -> Response {
    let text_h = if subtitle.is_empty() { 26.0 } else { 44.0 };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(img_size.x, img_size.y + text_h), Sense::click());
    if ui.is_rect_visible(rect) {
        let img_rect = egui::Rect::from_min_size(rect.min, img_size);
        let state = match uri {
            Some(u) => paint_image(ui, img_rect, u, fit, SMALL_ROUNDING),
            None => ImgState::Failed,
        };
        if state == ImgState::Failed {
            paint_frost_placeholder(ui, img_rect, SMALL_ROUNDING);
            let galley = ui.painter().layout(
                title.to_owned(),
                FontId::new(15.0, bold()),
                white(200),
                img_size.x - 24.0,
            );
            let pos = egui::pos2(img_rect.left() + 12.0, img_rect.bottom() - 12.0 - galley.size().y);
            ui.painter().galley(pos, galley, TEXT);
        }
        if resp.hovered() {
            ui.painter().rect_filled(img_rect, Rounding::same(SMALL_ROUNDING), white(18));
        }
        if selected {
            paint_selected_ring(ui, img_rect, SMALL_ROUNDING);
        }
        let p = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        let tx = egui::pos2(rect.left() + 1.0, img_rect.bottom() + 8.0);
        let tg = p.layout_no_wrap(title.to_owned(), FontId::new(13.5, semibold()), TEXT);
        p.galley(tx, tg, TEXT);
        if !subtitle.is_empty() {
            let sg = p.layout_no_wrap(subtitle.to_owned(), FontId::new(12.0, FontFamily::Proportional), TEXT_WEAK);
            p.galley(tx + Vec2::new(0.0, 19.0), sg, TEXT_WEAK);
        }
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Fit {
    /// Fill the rect, cropping the image.
    Cover,
    /// Fit inside the rect, aligned with the given alignment.
    Contain(egui::Align2),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ImgState {
    Ready,
    Pending,
    Failed,
}

/// Paint an image (any URI the installed loaders understand) into `rect`.
pub fn paint_image(ui: &Ui, rect: egui::Rect, uri: &str, fit: Fit, rounding: f32) -> ImgState {
    let img = egui::Image::new(uri.to_owned());
    match img.load_for_size(ui.ctx(), rect.size()) {
        Ok(egui::load::TexturePoll::Ready { texture }) => {
            let ts = texture.size;
            if ts.x <= 0.0 || ts.y <= 0.0 {
                return ImgState::Failed;
            }
            match fit {
                Fit::Cover => {
                    let ar_img = ts.x / ts.y;
                    let ar_rect = rect.width() / rect.height().max(1.0);
                    let uv = if ar_img > ar_rect {
                        let f = ar_rect / ar_img;
                        egui::Rect::from_min_max(egui::pos2((1.0 - f) / 2.0, 0.0), egui::pos2((1.0 + f) / 2.0, 1.0))
                    } else {
                        let f = ar_img / ar_rect;
                        egui::Rect::from_min_max(egui::pos2(0.0, (1.0 - f) / 2.0), egui::pos2(1.0, (1.0 + f) / 2.0))
                    };
                    egui::Image::from_texture(texture).uv(uv).rounding(rounding).paint_at(ui, rect);
                }
                Fit::Contain(align) => {
                    let scale = (rect.width() / ts.x).min(rect.height() / ts.y);
                    let r = align.align_size_within_rect(ts * scale, rect);
                    egui::Image::from_texture(texture).rounding(rounding).paint_at(ui, r);
                }
            }
            ImgState::Ready
        }
        Ok(egui::load::TexturePoll::Pending { .. }) => {
            let t = ui.ctx().input(|i| i.time) as f32;
            let a = (10.0 + 8.0 * (t * 3.0).sin()) as u8;
            ui.painter().rect_filled(rect, Rounding::same(rounding), white(a));
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(50));
            ImgState::Pending
        }
        Err(_) => ImgState::Failed,
    }
}

/// Paint a soft "frosted" gradient placeholder into `rect`.
pub fn paint_frost_placeholder(ui: &Ui, rect: egui::Rect, rounding: f32) {
    let p = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    p.rect_filled(rect, Rounding::same(rounding), Color32::from_rgba_unmultiplied(40, 40, 46, 200));
    // Vertical gradient (top light -> bottom dark), inset so the rounded corners stay clean.
    let inner = rect.shrink2(Vec2::new(0.0, rounding));
    let mut mesh = egui::Mesh::default();
    let top = Color32::from_rgba_unmultiplied(255, 255, 255, 14);
    let bottom = Color32::from_rgba_unmultiplied(6, 10, 18, 90);
    mesh.colored_vertex(inner.left_top(), top);
    mesh.colored_vertex(inner.right_top(), top);
    mesh.colored_vertex(inner.right_bottom(), bottom);
    mesh.colored_vertex(inner.left_bottom(), bottom);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    p.add(egui::Shape::mesh(mesh));
    // A few icy glows.
    let clip = rect.shrink(rounding * 0.5);
    let p = p.with_clip_rect(clip);
    let h = rect.height();
    for (fx, fy, fr, a) in [(0.18, 0.35, 0.55, 22u8), (0.72, 0.2, 0.7, 16), (0.55, 0.95, 0.5, 14)] {
        let c = egui::pos2(rect.left() + rect.width() * fx, rect.top() + h * fy);
        let r = h * fr;
        for i in 0..6 {
            let k = 1.0 - i as f32 / 6.0;
            p.circle_filled(c, r * k, Color32::from_rgba_unmultiplied(124, 196, 255, (a as f32 * 0.25) as u8));
        }
    }
}

/// Apply a native backdrop to a window (anything implementing `HasWindowHandle`, e.g.
/// `&eframe::CreationContext` or `&eframe::Frame`). Clears the other effects first.
/// Evaluates to `Result<(), String>`.
macro_rules! apply_backdrop {
    ($window:expr, $backdrop:expr, $tint:expr) => {{
        #[cfg(windows)]
        {
            let w = $window;
            let tint: [u8; 4] = $tint;
            let _ = window_vibrancy::clear_acrylic(w);
            let _ = window_vibrancy::clear_mica(w);
            let _ = window_vibrancy::clear_tabbed(w);
            match $backdrop {
                $crate::model::Backdrop::Acrylic => {
                    window_vibrancy::apply_acrylic(w, Some((tint[0], tint[1], tint[2], tint[3])))
                        .map_err(|e| e.to_string())
                }
                $crate::model::Backdrop::Mica => window_vibrancy::apply_mica(w, Some(true)).map_err(|e| e.to_string()),
                $crate::model::Backdrop::Tabbed => {
                    window_vibrancy::apply_tabbed(w, Some(true)).map_err(|e| e.to_string())
                }
                $crate::model::Backdrop::None => Ok::<(), String>(()),
            }
        }
        #[cfg(not(windows))]
        {
            let _ = (&$window, $backdrop, $tint);
            Ok::<(), String>(())
        }
    }};
}
pub(crate) use apply_backdrop;

pub fn backdrop_label(b: Backdrop) -> &'static str {
    match b {
        Backdrop::Acrylic => "Acrylic",
        Backdrop::Mica => "Mica",
        Backdrop::Tabbed => "Mica Alt (tabbed)",
        Backdrop::None => "None (opaque)",
    }
}

/// `Stroke::new` with an explicit `f32` width.
pub fn stroke(width: f32, color: Color32) -> Stroke {
    Stroke::new(width, color)
}
