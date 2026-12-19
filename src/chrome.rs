//! Borderless window chrome: caption buttons, drag strip, edge resizing, rounded corners.
use crate::theme;
use eframe::egui::{self, Color32, CursorIcon, Id, Pos2, Rect, ResizeDirection, Sense, Stroke, Vec2, ViewportCommand};

/// Width of one caption button (Windows 11 uses 46).
pub const BUTTON_W: f32 = 46.0;
pub const BUTTON_H: f32 = 34.0;
/// Horizontal space the caption buttons occupy at the top-right.
pub const CONTROLS_W: f32 = BUTTON_W * 3.0;
/// Thickness of the invisible resize border.
const EDGE: f32 = 6.0;

fn maximized(ctx: &egui::Context) -> bool {
    ctx.input(|i| i.viewport().maximized.unwrap_or(false))
}

/// Make `rect` a window-drag area: drag moves the window, double-click toggles maximize.
/// Call it BEFORE adding the widgets that sit on top of the area, so they keep their clicks.
pub fn drag_region(ui: &egui::Ui, rect: Rect, id: impl std::hash::Hash) {
    let resp = ui.interact(rect, Id::new(("drag_region", id)), Sense::click_and_drag());
    if resp.double_clicked() {
        let m = maximized(ui.ctx());
        ui.ctx().send_viewport_cmd(ViewportCommand::Maximized(!m));
    } else if resp.drag_started_by(egui::PointerButton::Primary) {
        ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
    }
}

/// Minimize / maximize / close, flush with the window's top-right corner.
pub fn caption_buttons(ctx: &egui::Context) {
    let screen = ctx.screen_rect();
    let origin = Pos2::new(screen.right() - CONTROLS_W, screen.top());
    egui::Area::new(Id::new("caption_buttons"))
        .order(egui::Order::Foreground)
        .fixed_pos(origin)
        .show(ctx, |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            ui.horizontal(|ui| {
                let max = maximized(ctx);
                if caption_button(ui, Glyph::Minimize, false).on_hover_text("Minimize").clicked() {
                    ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
                }
                let (g, tip) = if max { (Glyph::Restore, "Restore") } else { (Glyph::Maximize, "Maximize") };
                if caption_button(ui, g, false).on_hover_text(tip).clicked() {
                    ctx.send_viewport_cmd(ViewportCommand::Maximized(!max));
                }
                if caption_button(ui, Glyph::Close, true).on_hover_text("Close").clicked() {
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
            });
        });
}

#[derive(Clone, Copy)]
enum Glyph {
    Minimize,
    Maximize,
    Restore,
    Close,
}

fn caption_button(ui: &mut egui::Ui, glyph: Glyph, is_close: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(BUTTON_W, BUTTON_H), Sense::click());
    let p = ui.painter();
    let mut color = theme::TEXT;
    if resp.hovered() {
        if is_close {
            p.rect_filled(rect, 0.0, Color32::from_rgb(0xc4, 0x2b, 0x1c));
            color = Color32::WHITE;
        } else {
            p.rect_filled(rect, 0.0, theme::white(18));
        }
    }
    let c = rect.center();
    let s = Stroke::new(1.0_f32, color);
    let h = 5.0; // half size of the 10px glyph
    match glyph {
        Glyph::Minimize => {
            p.hline((c.x - h)..=(c.x + h), c.y, s);
        }
        Glyph::Maximize => {
            p.rect_stroke(Rect::from_center_size(c, Vec2::splat(h * 2.0)), 1.5, s);
        }
        Glyph::Restore => {
            let front = Rect::from_center_size(c + Vec2::new(-1.0, 1.0), Vec2::splat(h * 2.0 - 2.0));
            p.rect_stroke(front, 1.5, s);
            // Back square: only the parts not hidden by the front one.
            let b = front.translate(Vec2::new(2.0, -2.0));
            p.line_segment([Pos2::new(b.left(), b.top()), Pos2::new(b.right(), b.top())], s);
            p.line_segment([Pos2::new(b.right(), b.top()), Pos2::new(b.right(), b.bottom())], s);
        }
        Glyph::Close => {
            p.line_segment([c + Vec2::new(-h, -h), c + Vec2::new(h, h)], s);
            p.line_segment([c + Vec2::new(-h, h), c + Vec2::new(h, -h)], s);
        }
    }
    resp
}

/// Resize from the window edges (a borderless window has no native resize frame).
pub fn edge_resize(ctx: &egui::Context) {
    if maximized(ctx) {
        return;
    }
    let screen = ctx.screen_rect();
    let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) else { return };
    let (l, r, t, b) = (
        pos.x - screen.left() < EDGE,
        screen.right() - pos.x < EDGE,
        pos.y - screen.top() < EDGE,
        screen.bottom() - pos.y < EDGE,
    );
    let dir = match (l, r, t, b) {
        (true, _, true, _) => Some((ResizeDirection::NorthWest, CursorIcon::ResizeNorthWest)),
        (_, true, true, _) => Some((ResizeDirection::NorthEast, CursorIcon::ResizeNorthEast)),
        (true, _, _, true) => Some((ResizeDirection::SouthWest, CursorIcon::ResizeSouthWest)),
        (_, true, _, true) => Some((ResizeDirection::SouthEast, CursorIcon::ResizeSouthEast)),
        (true, ..) => Some((ResizeDirection::West, CursorIcon::ResizeWest)),
        (_, true, ..) => Some((ResizeDirection::East, CursorIcon::ResizeEast)),
        (_, _, true, _) => Some((ResizeDirection::North, CursorIcon::ResizeNorth)),
        (.., true) => Some((ResizeDirection::South, CursorIcon::ResizeSouth)),
        _ => None,
    };
    if let Some((dir, icon)) = dir {
        ctx.set_cursor_icon(icon);
        if ctx.input(|i| i.pointer.primary_pressed()) {
            ctx.send_viewport_cmd(ViewportCommand::BeginResize(dir));
        }
    }
}

/// Ask DWM for Windows 11 rounded corners (and the soft shadow that comes with them).
#[cfg(windows)]
pub fn round_corners(window: &impl raw_window_handle::HasWindowHandle) {
    use raw_window_handle::RawWindowHandle;
    #[link(name = "dwmapi")]
    extern "system" {
        fn DwmSetWindowAttribute(hwnd: isize, attr: u32, value: *const core::ffi::c_void, size: u32) -> i32;
    }
    const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
    const DWMWCP_ROUND: u32 = 2;
    if let Ok(h) = window.window_handle() {
        if let RawWindowHandle::Win32(w) = h.as_raw() {
            let pref = DWMWCP_ROUND;
            // SAFETY: valid HWND from winit; attribute value is a u32 as documented.
            unsafe {
                DwmSetWindowAttribute(w.hwnd.get(), DWMWA_WINDOW_CORNER_PREFERENCE, &pref as *const u32 as _, 4);
            }
        }
    }
}

#[cfg(not(windows))]
pub fn round_corners<T>(_window: &T) {}
