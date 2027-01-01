//! IDM's small dialogs as separate OS windows, laid out to the pixel from
//! notes/ui-spec/dialogs.md: "Enter new address to download", "Download File Info",
//! "Download complete". All coordinates below are client pixels from the spec.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use egui::{Pos2, Ui, ViewportBuilder, ViewportId, vec2};
use mdm_engine::ProbeInfo;
use url::Url;

use crate::model::{self, Category};
use crate::winui::{self, ButtonKind, FooterButton, FooterItem, r};

pub enum Outcome<T> {
    Open,
    Done(T),
    Closed,
}

const MAIN_RECT: &str = "mdm-main-rect";
const MAIN_RECT_PX: &str = "mdm-main-rect-px";

/// The main window publishes its outer rect each frame so dialogs can centre on it, with the
/// zoom it is measured at (not in the frame the interface size changes: its rect is still
/// measured at the old one then, scale::settled); and in screen pixels, which mean the same on
/// every screen whatever its scale (#1311).
pub fn publish_main_rect(ctx: &egui::Context) {
    if let Some(rc) = ctx.input(|i| i.viewport().outer_rect) {
        let zoom = ctx.zoom_factor();
        let px = rc * ctx.pixels_per_point();
        ctx.data_mut(|d| {
            d.insert_temp(egui::Id::unique(MAIN_RECT), (rc, zoom));
            d.insert_temp(egui::Id::unique(MAIN_RECT_PX), px);
        });
    }
}

/// The main window's outer rect as last published, in screen pixels.
fn main_rect_px(ctx: &egui::Context) -> Option<egui::Rect> {
    ctx.data(|d| d.get_temp::<egui::Rect>(egui::Id::unique(MAIN_RECT_PX)))
}

/// The main window's outer rect as last published, in points at the zoom drawn now (#262: the
/// same place on the screen is fewer points at a larger interface size).
fn main_rect(ctx: &egui::Context) -> Option<egui::Rect> {
    let (rc, zoom) = ctx.data(|d| d.get_temp::<(egui::Rect, f32)>(egui::Id::unique(MAIN_RECT)))?;
    let k = zoom / ctx.zoom_factor();
    Some(egui::Rect::from_min_max(
        (rc.min.to_vec2() * k).to_pos2(),
        (rc.max.to_vec2() * k).to_pos2(),
    ))
}

/// Where a dialog opens: centred over the main window (as IDM's are), inside the screen's work
/// area (its title bar first, for one larger than the screen), decided once when the dialog
/// first shows and kept until `forget_place` — so the user can still move it. Placed again when
/// the interface size changes (#262): the place is in points, which that changes.
///
/// The place in points goes to the new window's builder. On Windows the window is then put
/// where it belongs in screen pixels (`keep_placed`): winit reads the points at the scale of the
/// screen a new window opens on (the primary), not the main window's, which put a dialog of a
/// main window on a screen of another scale out of sight (#1311).
pub fn place(ctx: &egui::Context, key: egui::Id, client: [f32; 2]) -> Option<Pos2> {
    let zoom = ctx.zoom_factor();
    if let Some((p, z)) = ctx.data(|d| d.get_temp::<(Pos2, f32)>(key))
        && z == zoom
    {
        return Some(p);
    }
    // Where the main window is as the dialog opens, for keep_placed.
    if let Some(px) = main_rect_px(ctx) {
        ctx.data_mut(|d| d.insert_temp(key.with("main-px"), px));
    }
    let main = main_rect(ctx)?;
    // A fixed-frame dialog's outer size is client + (6, 29) (spec "Conventions").
    let outer = vec2(client[0] + 6.0, client[1] + 29.0);
    let mut p = (main.center() - outer / 2.0).round();
    if let Some(area) = crate::scale::work_area(ctx, main.center()) {
        let whole = vec2(client[0], client[1]) + crate::scale::frame(ctx);
        p = crate::scale::keep_inside(p, whole, area).round();
    }
    ctx.data_mut(|d| d.insert_temp(key, (p, zoom)));
    Some(p)
}

pub fn forget_place(ctx: &egui::Context, key: egui::Id) {
    ctx.data_mut(|d| {
        d.remove::<(Pos2, f32)>(key);
        d.remove::<egui::Rect>(key.with("main-px"));
    });
}

/// How many passes after it is shown a window is still kept where [`place`] put it: its new
/// screen's scale, given as it is shown, resizes it (follow_scale), and it is centred again.
#[cfg(windows)]
const PLACED_AFTER_SHOWN: u32 = 4;

/// Windows: the window `title` (opened at `key`'s [`place`]) put there in screen pixels, centred
/// on the main window at its actual size, on the main window's screen, whatever the scales of
/// the screens (#1311): before it is shown, and in its first passes when a new scale resized it.
/// The safety net under it: a window on no screen is brought onto the main window's.
///
/// Elsewhere the builder's place is kept: macOS has one coordinate space in points for every
/// screen; a Wayland compositor places windows itself; X11 has mostly one scale for every screen
/// (Xft.dpi).
#[cfg(windows)]
fn keep_placed(ctx: &egui::Context, key: egui::Id, title: &str, shown: bool) {
    // Off-screen test runs keep their windows off the screens.
    if crate::offscreen() {
        return;
    }
    let after_key = key.with("placed-after");
    let size_key = key.with("placed-size");
    let after = ctx.data(|d| d.get_temp::<u32>(after_key).unwrap_or(0));
    if after >= PLACED_AFTER_SHOWN {
        return;
    }
    if shown {
        ctx.data_mut(|d| d.insert_temp(after_key, after + 1));
        ctx.request_repaint();
    }
    let Some(([l, t, r, b], visible)) = crate::win32::window_rect(title) else {
        return;
    };
    let at = egui::Rect::from_min_max(
        egui::pos2(l as f32, t as f32),
        egui::pos2(r as f32, b as f32),
    );
    let placed = ctx.data(|d| d.get_temp::<egui::Vec2>(size_key));
    // Not shown yet, the window found by the title is ours only while hidden (a progress window
    // may share its title with one on the screen). Shown, it is moved again only when a new
    // scale resized it; not when the user moved it.
    if (!shown && visible) || (shown && placed.is_some_and(|s| s == at.size())) {
        return;
    }
    let screens: Vec<crate::scale::Screen> = crate::win32::screens()
        .into_iter()
        .map(|(s, w)| crate::scale::Screen {
            rect: egui::Rect::from_min_max(
                egui::pos2(s[0] as f32, s[1] as f32),
                egui::pos2(s[2] as f32, s[3] as f32),
            ),
            work: egui::Rect::from_min_max(
                egui::pos2(w[0] as f32, w[1] as f32),
                egui::pos2(w[2] as f32, w[3] as f32),
            ),
        })
        .collect();
    let main = ctx.data(|d| d.get_temp::<egui::Rect>(key.with("main-px")));
    let want = main.map_or(at.min, |m| crate::scale::centred_on(m, at.size(), &screens));
    let want =
        crate::scale::onto_screens(egui::Rect::from_min_size(want, at.size()), main, &screens)
            .unwrap_or(want);
    ctx.data_mut(|d| d.insert_temp(size_key, at.size()));
    if (want - at.min).length() < 1.0 {
        return;
    }
    // Far from where the builder's place put it: what the screens were, for a report.
    if (want - at.min).length() > 64.0 {
        tracing::info!(
            "window {title:?} at {:?} put at {want:?} (main window {main:?}, screens {:?})",
            at.min,
            screens.iter().map(|s| s.rect).collect::<Vec<_>>()
        );
    }
    crate::win32::move_window(title, want.x as i32, want.y as i32);
}

/// A fixed-size window's client of `size` points as it can be shown on the screen around the
/// main window: no larger than the work area at the interface size (#262), [`scroll`]ed where
/// it is smaller.
pub fn shown_size(ctx: &egui::Context, size: [f32; 2]) -> [f32; 2] {
    let at = main_rect(ctx).map_or(Pos2::ZERO, |m| m.center());
    let fit = crate::scale::shown(vec2(size[0], size[1]), crate::scale::room(ctx, at));
    [fit.x, fit.y]
}

/// A window's whole client, `size` points laid out from the origin `body` gets, drawn in what
/// the window has: scrolled when that is smaller ([`shown_size`]; scale::pane). Interface size
/// keys (Ctrl + / Ctrl − / Ctrl 0) pressed in the window are taken here too.
pub fn scroll<R>(
    ui: &mut Ui,
    id: egui::Id,
    size: [f32; 2],
    body: impl FnOnce(&mut Ui, Pos2) -> R,
) -> R {
    crate::scale::keys(ui.ctx());
    crate::scale::pane(ui, id, vec2(size[0], size[1]), body)
}

/// The interface size changed while window `vid` is open (#262): its size, `shown` points, at
/// the new scale. Windows' fixed frames are sized again by their owner from the new scale
/// (`dialog_frame`, `thin_frame`); elsewhere the window manager is asked. True when it changed
/// since the last call (the caller frames it again).
pub fn follow_scale(ctx: &egui::Context, vid: ViewportId, key: egui::Id, shown: [f32; 2]) -> bool {
    let scale = ctx.input_for(vid, |i| i.pixels_per_point);
    let k = key.with("scale-seen");
    let seen = ctx.data(|d| d.get_temp::<f32>(k));
    ctx.data_mut(|d| d.insert_temp(k, scale));
    let changed = seen.is_some_and(|s| s != scale);
    let _ = shown;
    changed
}

/// Window chrome shared by every dialog and the progress window: the caption's theme, and when
/// the window may be seen. winit gives a new window the *system* theme, so windows are created
/// hidden (`hidden_builder`), get their theme on the first frame and are shown on the next,
/// already right — no dark flash. The theme is re-sent whenever the wish changes. Call every
/// frame with `open` = false once the window is gone.
pub fn keep_theme(
    ctx: &egui::Context,
    vid: ViewportId,
    key: egui::Id,
    title: &str,
    dark: bool,
    open: bool,
) {
    let theme_key = key.with("theme");
    let shown_key = key.with("shown");
    let front_key = key.with("front");
    let caption_key = key.with("caption");
    // Not drawn in the last pass, the window is gone and this is a new one, hidden until it is
    // told otherwise, whatever the last one was told (#440).
    if !open || window_was_gone(ctx, key.with("theme-pass")) {
        ctx.data_mut(|d| {
            d.remove::<bool>(theme_key);
            d.remove::<bool>(shown_key);
            d.remove::<u32>(front_key);
            d.remove::<bool>(caption_key);
            d.remove::<u32>(key.with("placed-after"));
            d.remove::<egui::Vec2>(key.with("placed-size"));
        });
    }
    if !open {
        return;
    }
    let sent = ctx.data(|d| d.get_temp::<bool>(theme_key));
    if sent != Some(dark) {
        ctx.send_viewport_cmd_to(
            vid,
            egui::ViewportCommand::SetTheme(crate::theme::system_theme(dark)),
        );
        ctx.data_mut(|d| d.insert_temp(theme_key, dark));
        // The window is revealed on the next frame: make sure there is one.
        ctx.request_repaint();
    }
    // The theme went out in an earlier frame: show the window now.
    let shown = ctx.data(|d| d.get_temp::<bool>(shown_key).unwrap_or(false));
    // Where it belongs on the screens before it is seen (#1311).
    #[cfg(windows)]
    keep_placed(ctx, key, title, shown);
    if sent.is_some() && !shown {
        ctx.send_viewport_cmd_to(vid, egui::ViewportCommand::Visible(true));
        ctx.data_mut(|d| d.insert_temp(shown_key, true));
        // The next frame sees where it went (below).
        ctx.request_repaint();
    }
    // Shown (in an earlier frame), once: in front of the other programs' windows, where Windows
    // didn't give it the foreground (#208: Download File Info behind the browser that asked for
    // it). Not in off-screen test runs, whose windows stay out of the way. Elsewhere the window
    // manager places a new window and decides on its focus; an app has no say there.
    // Looked for in a few frames at most (its title may change meanwhile: a progress window's).
    {
        const TRIES: u32 = 30;
        let tries = ctx.data(|d| d.get_temp::<u32>(front_key).unwrap_or(0));
        if shown && !crate::offscreen() && tries < TRIES {
            let tries = match crate::win32::come_forward(title) {
                Some(lifted) => {
                    if lifted {
                        tracing::info!("window {title:?} shown behind another program's: lifted");
                    }
                    TRIES
                }
                None => {
                    ctx.request_repaint();
                    tries + 1
                }
            };
            ctx.data_mut(|d| d.insert_temp(front_key, tries));
        }
    }
    // Belt and braces, once per window and theme (until the window is found): asked every frame,
    // the window's thread waited on DWM, or on a busy window of this process while looking for
    // its own, in a stalled system (upstream issues 633 and 583).
    if ctx.data(|d| d.get_temp::<bool>(caption_key)) != Some(dark)
        && crate::win32::caption_dark(title, dark)
    {
        ctx.data_mut(|d| d.insert_temp(caption_key, dark));
    }
}

/// Whether the window `key` is drawn again after a pass that didn't draw it: egui destroys a
/// viewport a pass doesn't draw, so what was kept about its window went with it (a dialog that
/// ended without a closing pass, as Download File Info behind the Create folder question, #440).
/// False while it is drawn pass after pass, whatever the time between them (a minimized main
/// window runs its passes seconds apart). `key` is this caller's alone.
fn window_was_gone(ctx: &egui::Context, key: egui::Id) -> bool {
    let pass = ctx.cumulative_pass_nr();
    let last = ctx.data(|d| d.get_temp::<u64>(key));
    ctx.data_mut(|d| d.insert_temp(key, pass));
    last.is_none_or(|l| pass.saturating_sub(l) > 1)
}

/// The dialogs later downloads wait behind (`Download File Info`, the duplicate question): they
/// must be on the screen, even while the main window is minimized (Windows hides a window's owned
/// windows with it, leaving the downloads waiting behind one nobody can see, #440).
const QUEUE_GATES: [&str; 2] = ["file-info", "duplicate"];

/// A window that must be on the screen and isn't (hidden, not minimized): shown again after a
/// moment, however it got that way, directly: winit believes it is still visible and ignores
/// `Visible(true)`. The other platforms have nothing to ask: MDM's windows have no owner there,
/// and the window manager doesn't say whether it shows a window.
fn keep_on_screen(ctx: &egui::Context, key: egui::Id, title: &str) {
    const AFTER_SECONDS: f64 = 1.5;
    let since_key = key.with("hidden-since");
    let shown = ctx.data(|d| d.get_temp::<bool>(key.with("shown")).unwrap_or(false));
    if !shown || !crate::win32::window_hidden(title) {
        ctx.data_mut(|d| d.remove::<f64>(since_key));
        return;
    }
    let now = ctx.input(|i| i.time);
    let since = ctx.data(|d| d.get_temp::<f64>(since_key));
    if since.is_some_and(|s| now - s >= AFTER_SECONDS) {
        tracing::warn!("window {title:?} was hidden: shown again");
        crate::win32::show_hidden(title);
        ctx.data_mut(|d| d.remove::<f64>(since_key));
    } else if since.is_none() {
        ctx.data_mut(|d| d.insert_temp(since_key, now));
    }
    ctx.request_repaint_after(std::time::Duration::from_millis(500));
}

/// A fixed-size dialog window whose client area is exactly `client` pixels; `body` gets the
/// client origin and paints at absolute spec coordinates.
pub(crate) fn window<T>(
    ctx: &egui::Context,
    id: &str,
    title: &str,
    client: [f32; 2],
    minimize: bool,
    bg: egui::Color32,
    body: impl FnMut(&mut Ui, Pos2) -> Outcome<T>,
) -> Outcome<T> {
    dialog_window(ctx, id, title, client, minimize, bg, Kind::Plain, body)
}

/// A dialog's layout drawn in place, in a section of Options' page in the main window (plan
/// 11b): `client` points from `o` filled with `bg`, `body` given `o` as [`window`] gives it its
/// client origin, painting at the same coordinates. What `body` answers.
pub(crate) fn inline<R>(
    ui: &mut Ui,
    o: Pos2,
    client: [f32; 2],
    bg: egui::Color32,
    body: impl FnOnce(&mut Ui, Pos2) -> R,
) -> R {
    let rect = egui::Rect::from_min_size(o, egui::vec2(client[0], client[1]));
    ui.painter().rect_filled(rect, 0.0, bg);
    let _surface = winui::Surface::enter(o.x, o.x + client[0]);
    body(ui, o)
}

/// A question that must be answered (Yes / No, a countdown): a `window` that stays above the
/// app's other windows and takes the focus when it opens, so a click on the dialog that asked
/// it, or on the main window, never hides it behind them (it is also owned by the main window).
pub(crate) fn question<T>(
    ctx: &egui::Context,
    id: &str,
    title: &str,
    client: [f32; 2],
    minimize: bool,
    bg: egui::Color32,
    body: impl FnMut(&mut Ui, Pos2) -> Outcome<T>,
) -> Outcome<T> {
    dialog_window(ctx, id, title, client, minimize, bg, Kind::Question, body)
}

/// News that must not go unseen (Download complete, as IDM shows it): a `window` shown above
/// every other program's while `on_top`, without taking the keyboard focus from the one being
/// typed in. The caller drops `on_top` once it has been clicked (`notice_seen`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn notice<T>(
    ctx: &egui::Context,
    id: &str,
    title: &str,
    client: [f32; 2],
    minimize: bool,
    bg: egui::Color32,
    on_top: bool,
    body: impl FnMut(&mut Ui, Pos2) -> Outcome<T>,
) -> Outcome<T> {
    dialog_window(
        ctx,
        id,
        title,
        client,
        minimize,
        bg,
        Kind::Notice { on_top },
        body,
    )
}

/// Whether notice `id` has the keyboard focus (it was clicked, or activated): seen.
pub(crate) fn notice_seen(ctx: &egui::Context, id: &str) -> bool {
    ctx.input_for(ViewportId::from_hash_of(id), |i| i.viewport().focused) == Some(true)
}

/// How a dialog's window behaves towards the others.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Plain,
    /// Above the app's windows, taking the focus when it opens (`question`).
    Question,
    /// Never takes the focus by itself; above every program's windows while `on_top` (`notice`).
    Notice {
        on_top: bool,
    },
}

#[allow(clippy::too_many_arguments)]
fn dialog_window<T>(
    ctx: &egui::Context,
    id: &str,
    title: &str,
    client: [f32; 2],
    minimize: bool,
    bg: egui::Color32,
    kind: Kind,
    mut body: impl FnMut(&mut Ui, Pos2) -> Outcome<T>,
) -> Outcome<T> {
    let modal = kind == Kind::Question;
    let key = egui::Id::unique(("dialog-pos", id));
    // The title in the interface language (Win32 finds the window by it, so it is used as is
    // from here on).
    let title = crate::i18n::t(title);
    // A style theme's title bar is ours (Windows, #45): drawn above the layout, which keeps its
    // size; the frame (win32::thin_frame) gives the caption to the client.
    let drawn = drawn_captions();
    let caption_h = if drawn {
        crate::winui::caption::CAPTION_H
    } else {
        0.0
    };
    let outer = [client[0], client[1] + caption_h];
    // As large as the screen allows at the interface size (#262): the rest scrolls.
    let shown = shown_size(ctx, outer);
    let vid = ViewportId::from_hash_of(id);
    // A new window: nothing kept about the last one applies to it (#440).
    if window_was_gone(ctx, key.with("window-pass")) {
        forget_window(ctx, vid, key);
    }
    // Hidden until `keep_theme` has given it its theme (see there).
    let mut builder = ViewportBuilder::default()
        .with_visible(false)
        .with_title(crate::i18n::os_text(title))
        .with_inner_size(shown)
        // The thin frame trims the sizing borders and keeps the size fixed.
        .with_resizable(drawn)
        .with_minimize_button(minimize)
        .with_maximize_button(false);
    // Every dialog carries the app icon: without one Windows draws its generic placeholder.
    builder = crate::quiet(builder.with_icon(crate::app_icon()));
    if modal {
        builder = builder.with_always_on_top();
    }
    if let Kind::Notice { on_top } = kind {
        // Shown without activating it (winit: SW_SHOWNOACTIVATE), and the level always given,
        // so that dropping `on_top` turns topmost off (a missing level changes nothing).
        builder = builder.with_active(false).with_window_level(if on_top {
            egui::WindowLevel::AlwaysOnTop
        } else {
            egui::WindowLevel::Normal
        });
    }
    if let Some(p) = place(ctx, key, shown) {
        builder = builder.with_position(p);
    }
    crate::crash::window(id);
    let out = ctx.show_viewport_immediate(vid, builder, |ui, _| {
        // Painted in the pass that closes it too (see close_requested).
        let close = close_requested(ui);
        let out = egui::CentralPanel::no_frame()
            .frame(egui::Frame::new().fill(bg))
            .show(ui, |ui| {
                let origin = ui.max_rect().min;
                // The window's width, laid out from the right in a right-to-left interface (the
                // title bar; the layout under it has its own, scrolled with it).
                let _surface = winui::Surface::enter(origin.x, origin.x + shown[0]);
                // Our title bar's ×: like the window manager's, the window is painted in its
                // closing pass too (#207), then closes.
                let mut caption_close = false;
                if drawn {
                    use crate::winui::caption::CaptionButton;
                    let mut buttons = vec![(CaptionButton::Close, true)];
                    if minimize {
                        buttons.push((CaptionButton::Minimize, true));
                    }
                    let hwnd = ui.ctx().data(|d| d.get_temp::<isize>(key.with("hwnd")));
                    match drawn_title(ui, origin, shown[0], title, &buttons, hwnd) {
                        Some(CaptionButton::Close) => caption_close = true,
                        Some(CaptionButton::Minimize) => self::minimize(ui.ctx(), hwnd),
                        _ => {}
                    }
                }
                // The layout under the title bar, scrolled when the window is smaller.
                let below = egui::Rect::from_min_max(
                    origin + egui::vec2(0.0, caption_h),
                    ui.max_rect().max,
                );
                let mut rest = ui.new_child(egui::UiBuilder::new().max_rect(below));
                let out = scroll(&mut rest, key, client, |ui, o| {
                    let _surface = winui::Surface::enter(o.x, o.x + client[0]);
                    body(ui, o)
                });
                if caption_close { Outcome::Closed } else { out }
            })
            .inner;
        if close { Outcome::Closed } else { out }
    });
    let rescaled = follow_scale(ctx, vid, key, shown);
    // Give the window IDM's modal-dialog frame (3 px borders, 26 px caption) once it exists,
    // and again at a new size (a dialog that grows: the frame is sized from the client).
    {
        let framed = key.with("framed");
        let scale = ctx.input_for(vid, |i| i.pixels_per_point);
        // The size and whose title bar it is: either changing frames it again, as does a new
        // scale (the interface size, #262; another monitor's).
        let want = [shown[0], shown[1] + if drawn { 1e6 } else { 0.0 }];
        if rescaled || ctx.data(|d| d.get_temp::<[f32; 2]>(framed)) != Some(want) {
            if drawn {
                if let Some(h) = crate::win32::thin_frame(title, shown, scale, None) {
                    ctx.data_mut(|d| {
                        d.insert_temp(framed, want);
                        d.insert_temp(key.with("hwnd"), h);
                    });
                }
            } else if crate::win32::dialog_frame(title, shown, !crate::theme::dark_surface(), scale)
            {
                ctx.data_mut(|d| d.insert_temp(framed, want));
            }
        }
    }
    keep_theme(
        ctx,
        ViewportId::from_hash_of(id),
        key,
        title,
        // Every dialog follows the mode (the light dialogs too), its caption the theme's surface.
        crate::theme::dark_surface(),
        matches!(out, Outcome::Open),
    );
    // A question takes the focus once it is shown (not while hidden for its theme). Download File
    // Info is lifted in keep_theme instead.
    let focused = key.with("focus-sent");
    if modal && matches!(out, Outcome::Open) && !crate::offscreen() {
        let shown = ctx.data(|d| d.get_temp::<bool>(key.with("shown")).unwrap_or(false));
        if shown && !ctx.data(|d| d.get_temp::<bool>(focused).unwrap_or(false)) {
            ctx.send_viewport_cmd_to(ViewportId::from_hash_of(id), egui::ViewportCommand::Focus);
            ctx.data_mut(|d| d.insert_temp(focused, true));
        }
    }
    if matches!(out, Outcome::Open) && QUEUE_GATES.contains(&id) {
        keep_on_screen(ctx, key, title);
    }
    if !matches!(out, Outcome::Open) {
        forget_window(ctx, vid, key);
    }
    out
}

/// What a dialog's window keeps while it is open, forgotten: the next opening is a new one (its
/// text boxes start afresh).
fn forget_window(ctx: &egui::Context, vid: ViewportId, key: egui::Id) {
    let opened = opening_key_of(vid);
    ctx.data_mut(|d| {
        let n = d.get_temp::<u64>(opened).unwrap_or(0);
        d.insert_temp(opened, n + 1);
        d.remove::<bool>(key.with("focus-sent"));
    });
    forget_place(ctx, key);
    ctx.data_mut(|d| {
        d.remove::<[f32; 2]>(key.with("framed"));
        d.remove::<isize>(key.with("hwnd"));
    });
}

/// Whether the windows' title bars are ours: a style theme's (#45).
pub fn drawn_captions() -> bool {
    crate::theme::current().controls.caption != crate::palette::CaptionLook::System
}

/// A title bar we draw (where the window's frame is ours: win32::thin_frame), `width` points
/// wide at `o`, with `buttons` from the window's end; the button pressed. Where its buttons and
/// icon are goes to the window's hit test (win32::set_caption_hits), in client pixels, each
/// frame (`hwnd`: the window, once its frame is applied).
pub fn drawn_title(
    ui: &mut Ui,
    o: Pos2,
    width: f32,
    title: &str,
    buttons: &[(crate::winui::caption::CaptionButton, bool)],
    hwnd: Option<isize>,
) -> Option<crate::winui::caption::CaptionButton> {
    use crate::winui::caption::CAPTION_H;
    let rect = egui::Rect::from_min_size(o, egui::vec2(width, CAPTION_H));
    let bar = crate::winui::caption::title_bar(ui, rect, title, buttons);
    if let Some(hwnd) = hwnd {
        let ppp = ui.ctx().pixels_per_point();
        let px = |r: egui::Rect| {
            let (a, b) = ((r.min - o) * ppp, (r.max - o) * ppp);
            [
                a.x.round() as i32,
                a.y.round() as i32,
                b.x.round() as i32,
                b.y.round() as i32,
            ]
        };
        crate::win32::set_caption_hits(
            hwnd,
            crate::win32::CaptionHits {
                strip_h: (CAPTION_H * ppp).round() as i32,
                icon: px(bar.icon),
                buttons: bar.buttons.iter().map(|r| px(*r)).collect(),
                max_button: None,
            },
        );
    }
    bar.pressed
}

/// Whether the window manager asked this window to close (its title bar's ×, Alt+F4, a
/// `WM_DELETE_WINDOW`). The window must still be painted in that pass, and the request honoured
/// after it: egui clears a dialog's window to transparent black before each pass, so a pass that
/// paints nothing leaves a black window on screen until the window is destroyed (#207).
pub(crate) fn close_requested(ui: &Ui) -> bool {
    ui.ctx().input(|i| i.viewport().close_requested())
}

/// Bring dialog `id` to the front with the keyboard focus once it shows (a window that opens by
/// itself with news, such as a new version found at start, as apps announce theirs). Call every
/// frame while it should; true once done. Off-screen test runs never take the focus.
pub fn focus_when_shown(ctx: &egui::Context, id: &str) -> bool {
    let key = egui::Id::unique(("dialog-pos", id));
    let shown = ctx.data(|d| d.get_temp::<bool>(key.with("shown")).unwrap_or(false));
    if !shown {
        return false;
    }
    if !crate::offscreen() {
        raise(ctx, ViewportId::from_hash_of(id));
    }
    true
}

/// How many times the current window has closed (its text boxes' ids include it).
pub fn opening_key(ctx: &egui::Context) -> egui::Id {
    opening_key_of(ctx.viewport_id())
}

fn opening_key_of(viewport: ViewportId) -> egui::Id {
    egui::Id::unique(("dialog-opening", viewport))
}

/// IDM shows paths under the user profile relative to it: `Downloads\Compressed\a.zip`.
pub fn display_path(p: &Path) -> String {
    match dirs::home_dir().and_then(|h| p.strip_prefix(h).ok().map(Path::to_owned)) {
        Some(rel) => rel.display().to_string(),
        None => p.display().to_string(),
    }
}

/// The inverse of `display_path`: relative paths are under the user profile.
pub fn resolve_path(s: &str) -> PathBuf {
    let p = PathBuf::from(s.trim());
    if p.is_absolute() {
        p
    } else {
        dirs::home_dir().map_or(p.clone(), |h| h.join(p))
    }
}

/// The dialogs' size text, e.g. `60.00 MB`: as the list writes it.
pub fn dialog_size(b: u64) -> String {
    model::size(b)
}

// ---- An address added (the Add window, the paste bar: `crate::adddlg`) ----------------------

pub struct NewUrl {
    pub url: Url,
    pub login: Option<(String, String)>,
}

/// An address Add URL's OK and the paste bar accept: as typed (`parse_address`: no scheme reads as
/// https), and one MDM downloads or a magnet link. None: "Invalid address".
pub fn accept_address(typed: &str) -> Option<Url> {
    crate::model::parse_address(typed)
        .ok()
        .filter(|url| mdm_engine::supported(url) || url.scheme() == "magnet")
}

// ---- Download File Info (client 570 × 208) -------------------------------------------------

/// What Download File Info asks the disk about Save As (#743).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PlaceAsk {
    pub dir: PathBuf,
    pub name: String,
    /// A name MDM gave: numbered on when it is taken there (`naming::destination`). A typed one
    /// only has its folder looked at (its download is numbered as it starts if it is taken).
    pub number: bool,
}

/// The disk's answer: where the download goes, and whether its folder is there.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Found {
    pub dest: PathBuf,
    pub folder: bool,
}

/// How the disk is looked at: [`look`], or a test's slow one.
pub(crate) type Look = Arc<dyn Fn(&PlaceAsk) -> Found + Send + Sync>;

/// The engine's naming rules on the disk as it is now; on a thread of its own (it may wait).
/// Once the old files being deleted in that folder for a new start are gone (a duplicate
/// overwritten: its new copy takes its name, `naming::clear`).
fn look(ask: &PlaceAsk) -> Found {
    mdm_engine::naming::wait_cleared(&ask.dir);
    Found {
        dest: if ask.number {
            mdm_engine::naming::destination(&ask.dir, &ask.name)
        } else {
            ask.dir.join(&ask.name)
        },
        folder: ask.dir.is_dir(),
    }
}

/// Save As's place, looked at off the window's thread (#743, #751): a sleeping hard disk, a USB
/// drive or a network folder can take seconds to answer whether a name is taken, and the window
/// waited for it (the freeze report caught 8 s). Save As shows the name as given meanwhile
/// (fitted, without " (1)"), and takes the numbered one when the answer comes, unless it was
/// typed over. A download started before the answer is numbered as it starts
/// (`Destination::Free`, `Item::number_at_start`): nothing is overwritten either way.
pub(crate) struct SaveAsPlace {
    look: Look,
    repaint: Option<egui::Context>,
    /// The last question, Save As's text it is for (as the answer set it, once taken), and its
    /// answer to come. A new question asks on a thread of its own: one that hangs on a dead
    /// share holds up nothing else.
    asking: Option<(PlaceAsk, String, crate::launch::Asked<PlaceAsk, Found>)>,
}

impl SaveAsPlace {
    /// Looked at on the disk; `repaint` shows the answer when it comes.
    pub fn new(repaint: Option<&egui::Context>) -> Self {
        Self::with(Arc::new(look), repaint)
    }

    /// Looked at with `look` (a test's).
    pub fn with(look: Look, repaint: Option<&egui::Context>) -> Self {
        SaveAsPlace {
            look,
            repaint: repaint.cloned(),
            asking: None,
        }
    }

    /// `name` in `dir` as MDM names it: Save As's text for now (fitted, not numbered: no wait
    /// for the disk), its free numbered name asked for.
    pub fn name_in(&mut self, dir: &Path, name: &str) -> String {
        let shown = display_path(&mdm_engine::naming::guess(dir, name));
        let ask = PlaceAsk {
            dir: dir.to_owned(),
            name: name.to_owned(),
            number: true,
        };
        self.ask(ask, &shown);
        shown
    }

    fn ask(&mut self, ask: PlaceAsk, shown: &str) {
        if self
            .asking
            .as_ref()
            .is_some_and(|(a, s, _)| *a == ask && s == shown)
        {
            return;
        }
        let asked = crate::launch::Asked::default();
        let look = self.look.clone();
        // Never waits: the answer is taken on a later frame (`follow`).
        let _ = asked.get(
            &ask,
            std::time::Duration::MAX,
            std::time::Duration::ZERO,
            self.repaint.as_ref(),
            move |a| look(a),
        );
        self.asking = Some((ask, shown.to_owned(), asked));
    }

    /// Each frame, never waiting: once the answer has come for what Save As (`save_as`) still
    /// shows, a name MDM gave takes its free numbered name; whether its folder is there. None
    /// while it hasn't come, or when Save As was typed over since.
    pub fn follow(&mut self, save_as: &mut String) -> Option<bool> {
        let (ask, shown, asked) = self.asking.as_mut()?;
        if shown != save_as {
            return None;
        }
        let found = asked.answer(ask)?;
        if ask.number {
            *save_as = display_path(&found.dest);
            shown.clone_from(save_as);
        }
        Some(found.folder)
    }

    /// Whether Save As's folder is there, as looked at for the text it shows (None: not known
    /// yet). A path typed in Save As is asked about here, as it is (its folder only).
    pub fn folder(&mut self, save_as: &mut String) -> Option<bool> {
        if let Some(there) = self.follow(save_as) {
            return Some(there);
        }
        if self.asking.as_ref().is_some_and(|(_, s, _)| s == save_as) {
            return None; // asked: the answer is on its way
        }
        let dest = resolve_path(save_as);
        let (Some(dir), Some(name)) = (dest.parent(), dest.file_name()) else {
            return None;
        };
        let ask = PlaceAsk {
            dir: dir.to_owned(),
            name: name.to_string_lossy().into_owned(),
            number: false,
        };
        self.ask(ask, &save_as.clone());
        self.follow(save_as)
    }
}

pub struct FileInfo {
    pub url: Url,
    pub login: Option<(String, String)>,
    /// Shown relative to the user profile, like IDM (`Downloads\Video\a.mp4`).
    pub save_as: String,
    pub category: Category,
    pub description: String,
    /// "Remember this path for … category"; starts as Options → Save to → "Change folder for
    /// … category on last selected" says.
    pub remember: bool,
    url_text: String,
    /// The URL box holds no address MDM downloads: Start and Later wait.
    url_bad: bool,
    /// Save As has been given the focus (once, when the dialog opens).
    focused: bool,
    /// To look an edited address up again, with the headers and options the download's own
    /// requests carry (app::RequestParts).
    rt: tokio::runtime::Handle,
    request: crate::app::RequestParts,
    probe: Arc<Mutex<Option<Probed>>>,
    info: Option<Result<ProbeInfo, String>>,
    /// The look's open answer, for the download to read instead of asking again (#28).
    kept: Option<mdm_engine::KeptAnswer>,
    edited: bool,
    downloads: PathBuf,
    /// Options → Save to folders per category (label, folder).
    dirs: Vec<(String, String)>,
    category_open: bool,
    /// Browser request context for the download this dialog adds.
    pub context: mdm_ipc::Command,
    /// Start or Later held while the folder is looked at, and asked to be created when missing.
    asking: FolderGate<Start>,
    /// The download already running while the dialog shows (Options → Downloads → "Start
    /// downloading immediately while displaying Download File Info dialog").
    pub early: Option<u64>,
    /// The folders downloads were saved to before, newest first (the Save As drop list).
    pub folders: Vec<String>,
    folders_open: bool,
    /// "+" was clicked: the app opens the new-category window.
    pub new_category: bool,
    /// The downloads waiting their turn behind this one (a browser selection's arrive one by
    /// one): Cancel asks whether they are cancelled too (#394). The app sets it each frame.
    pub waiting: usize,
    /// Cancel was pressed while some waited: the question is up, this dialog waits for it.
    cancel_ask: bool,
    /// The question's answer was Yes: the waiting ones are cancelled with this one (`Closed`
    /// comes with it; the app clears the waiting ones).
    pub cancel_all: bool,
    /// The debrid accounts (#44): which one this address goes through, if any.
    route: crate::debrid::Route,
    /// The account that takes the address ("Real-Debrid (labuser)"), as last looked at: the
    /// "Download through" line shows while there is one.
    through: Option<String>,
    /// "Download through …" unticked: downloaded directly instead (`Item::direct`). Unticked
    /// from the start when the browser had already started the download.
    pub direct: bool,
    /// Whether Save As names a folder, looked at off the window's thread: it is asked every
    /// frame, and a folder on a network share that doesn't answer would freeze the window.
    dest_dir: crate::launch::Asked<PathBuf, bool>,
    /// Save As's name numbered in its folder, and whether the folder is there, looked at off the
    /// window's thread (#743).
    place: SaveAsPlace,
}

pub enum Start {
    Now,
    Later,
}

impl FileInfo {
    /// Opens the dialog and looks the URL up in the background (name, size), like IDM, with
    /// `request`'s headers (the download's own). A download from the browser needs no look-up:
    /// the browser has had the answer, and its name (a link's `download` name, a Unicode
    /// `filename*`) is the one it checked; asking again could get another.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        new: NewUrl,
        context: mdm_ipc::Command,
        request: crate::app::RequestParts,
        route: crate::debrid::Route,
        downloads: PathBuf,
        dirs: Vec<(String, String)>,
        rt: &tokio::runtime::Handle,
        ctx: &egui::Context,
    ) -> Self {
        let direct = crate::debrid::browser_started(&context);
        let through = route.through(&new.url);
        let from_browser = context
            .name
            .as_deref()
            .map(mdm_engine::naming::sanitize)
            .filter(|n| !n.is_empty());
        let name = from_browser
            .clone()
            .unwrap_or_else(|| crate::model::browser_guess(&new.url, &context));
        let category = Category::of(&name);
        let folder = crate::model::category_folder(category, &downloads, &dirs);
        let mut place = SaveAsPlace::new(Some(ctx));
        let save_as = place.name_in(&folder, &name);
        let (probe, info) = match from_browser {
            Some(file_name) => (
                Arc::new(Mutex::new(None)),
                Some(Ok(ProbeInfo {
                    final_url: context
                        .final_url
                        .as_deref()
                        .and_then(|u| Url::parse(u).ok())
                        .unwrap_or_else(|| new.url.clone()),
                    size: context.size,
                    file_name,
                    // The browser had the answer: nothing was asked of the server here.
                    server: None,
                })),
            ),
            None => (start_probe(rt, ctx, &new.url, &request), None),
        };
        FileInfo {
            dest_dir: Default::default(),
            place,
            url_text: new.url.to_string(),
            url_bad: false,
            focused: false,
            rt: rt.clone(),
            request,
            url: new.url,
            login: new.login,
            save_as,
            category,
            description: String::new(),
            remember: false,
            probe,
            info,
            kept: None,
            edited: false,
            downloads,
            dirs,
            category_open: false,
            context,
            asking: FolderGate::default(),
            early: None,
            folders: Vec::new(),
            folders_open: false,
            new_category: false,
            waiting: 0,
            cancel_ask: false,
            cancel_all: false,
            route,
            through,
            direct,
        }
    }

    /// Look the address up again as it will now be downloaded: through the debrid account
    /// or directly (#44), its name and size can differ.
    fn look_again(&mut self, ctx: &egui::Context) {
        self.request.opts.unlocker = self.route.unlocker(&self.url, self.direct);
        self.through = self.route.through(&self.url);
        self.probe = start_probe(&self.rt, ctx, &self.url, &self.request);
        self.info = None;
        // The old way's answer is closed.
        self.kept = None;
    }

    /// The account that takes the address appeared or changed (the services' host lists are
    /// read when MDM starts, and Options may change them while the dialog is open): looked up
    /// again its way. A download the browser had started keeps the browser's answer, and goes
    /// directly unless the line is ticked.
    fn follow_route(&mut self, ctx: &egui::Context) {
        let through = self.route.through(&self.url);
        if through == self.through {
            return;
        }
        if self.direct {
            self.through = through;
        } else {
            self.look_again(ctx);
        }
    }

    /// The URL box changed: a new address MDM downloads is the one to download (looked up
    /// again; its file name too, unless Save As was edited); anything else holds Start and
    /// Later back.
    fn url_edited(&mut self, ctx: &egui::Context) {
        match crate::model::parse_address(&self.url_text) {
            Ok(url) if mdm_engine::supported(&url) => {
                self.url_bad = false;
                if url == self.url {
                    return;
                }
                let from_browser = crate::debrid::browser_started(&self.context);
                if !self.edited {
                    let name = mdm_engine::naming::file_name(None, &url);
                    self.category = Category::of(&name);
                    let dir =
                        crate::model::category_folder(self.category, &self.downloads, &self.dirs);
                    self.save_as = self.place.name_in(&dir, &name);
                }
                // Another address: the browser's name, size and form are not its own, and on
                // another site neither are its cookies and page (never sent there).
                if url.origin() != self.url.origin() {
                    self.context.cookies = None;
                    self.context.referer = None;
                    self.request.headers.remove(reqwest::header::COOKIE);
                    self.request.headers.remove(reqwest::header::REFERER);
                }
                self.context.name = None;
                self.context.size = None;
                self.context.mime = None;
                self.context.final_url = None;
                self.context.post = None;
                self.context.post_type = None;
                self.request.opts.post = None;
                self.request.opts.browser_final = None;
                self.request.headers.remove(reqwest::header::CONTENT_TYPE);
                // Another address isn't the download the browser had started: it goes through
                // the debrid account that takes its host (#44), unless the user unticked it.
                if from_browser {
                    self.direct = false;
                }
                self.url = url;
                self.look_again(ctx);
            }
            _ => self.url_bad = true,
        }
    }

    /// Save As keeps its file name in `folder`.
    fn set_folder(&mut self, folder: &Path) {
        let name = Path::new(&self.save_as)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        // Fitted to the new folder too (#28): a deeper one leaves a long name less room.
        self.save_as = self.place.name_in(folder, &name);
        self.edited = true;
    }

    /// "Remember this path for … category": the category and the folder to keep for it.
    pub fn remembered(&self) -> Option<(Category, String)> {
        self.remember.then(|| {
            let dir = Path::new(&self.save_as)
                .parent()
                .map(|d| d.display().to_string())
                .unwrap_or_default();
            (self.category, dir)
        })
    }

    /// The look's open answer, for the download of this address to start from (#28); taken
    /// once.
    pub fn take_kept(&mut self) -> Option<mdm_engine::KeptAnswer> {
        self.kept.take()
    }

    /// The address was looked up and answered (name and size known): the moment IDM starts an
    /// early download.
    pub fn probed(&self) -> bool {
        matches!(self.info, Some(Ok(_)))
    }

    /// The name in Save As is only the address's guess: not edited, and no answer (the
    /// browser's, the look-up's) gave one. The server names the file when it starts (#28).
    pub fn name_guessed(&self) -> bool {
        !self.edited && !self.probed()
    }

    pub fn size(&self) -> Option<u64> {
        self.info
            .as_ref()
            .and_then(|i| i.as_ref().ok())
            .and_then(|i| i.size)
    }

    /// The chosen destination as an absolute path.
    pub fn dest(&self) -> PathBuf {
        resolve_path(&self.save_as)
    }

    pub(crate) fn set_category(&mut self, c: Category) {
        self.category = c;
        let name = Path::new(&self.save_as)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let folder = crate::model::category_folder(c, &self.downloads, &self.dirs);
        self.save_as = self.place.name_in(&folder, &name);
    }

    /// Whether Save As's folder is there, as looked at off the window's thread for the name it
    /// shows now (None: not known yet). A name MDM gave has its free numbered name by then.
    pub fn folder_found(&mut self) -> Option<bool> {
        self.place.folder(&mut self.save_as)
    }

    /// The dialog; Start (or Download Later) waits for a missing folder to be created.
    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<Start> {
        let folder = self
            .dest()
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_default();
        let out = self.dialog(ctx);
        let out = ensure_folder(ctx, &mut self.asking, out, &folder);
        // #394: more downloads wait their turn behind this one (the browser's selected links):
        // Cancel (the button, Escape, the window's ×) asks whether they are cancelled too.
        if matches!(out, Outcome::Closed) && self.waiting > 0 && !self.cancel_ask {
            self.cancel_ask = true;
        }
        if self.cancel_ask {
            // The question answers for the dialog: a Start pressed meanwhile waits for it, as
            // with the Create folder question.
            return match cancel_waiting(ctx, self.waiting) {
                Outcome::Done(all) => {
                    self.cancel_ask = false;
                    self.cancel_all = all;
                    Outcome::Closed
                }
                // The question's own ×: as No, this one alone is skipped.
                Outcome::Closed => {
                    self.cancel_ask = false;
                    Outcome::Closed
                }
                Outcome::Open => Outcome::Open,
            };
        }
        out
    }

    fn dialog(&mut self, ctx: &egui::Context) -> Outcome<Start> {
        if self.info.is_none()
            && let Some(res) = self.probe.lock().unwrap().take()
        {
            let res = res
                .map(|(pi, kept)| {
                    self.kept = kept;
                    pi
                })
                // Worded to follow "Error: "; this window shows it alone (the Server row, the
                // size's hover), so it starts upper case.
                .map_err(|e| {
                    let mut chars = e.chars();
                    chars
                        .next()
                        .map(|c| c.to_uppercase().chain(chars).collect())
                        .unwrap_or_default()
                });
            if let (Ok(pi), false) = (&res, self.edited) {
                self.category = Category::of(&pi.file_name);
                let dir = crate::model::category_folder(self.category, &self.downloads, &self.dirs);
                self.save_as = self.place.name_in(&dir, &pi.file_name);
            }
            self.info = Some(res);
        }
        // The name numbered in its folder, once the disk has answered (#743).
        self.place.follow(&mut self.save_as);
        self.follow_route(ctx);
        // The "Download through" line (#44) takes a row of its own while an account takes the
        // address: the window grows by it.
        let dy = if self.through.is_some() { 30.0 } else { 0.0 };
        // The mockup's layout: the file's card, a label column, rows 30 high and 10 apart.
        const W: f32 = 640.0;
        let body = 362.0 + dy;
        window(
            ctx,
            "file-info",
            "Download file info",
            [W, body + winui::FOOTER_H],
            true,
            winui::BG(),
            |ui, o| {
                let p = ui.painter().clone();
                let lx = winui::EDGE;
                let fx = winui::form(
                    &p,
                    lx,
                    &["URL", "Category", "Save as", "Description", "Server"],
                    false,
                );
                let right = W - winui::EDGE;
                let h = winui::CONTROL_H;
                // A field from the label column to the edge, less `end` (a button after it).
                let field = |y: f32, end: f32| r(o, fx, y, right - fx - end, h);
                let side_button = |y: f32| r(o, right - h, y, h, h);

                // The file's card: its kind's icon, its name, its size (or why there is none),
                // and the greyed Preview.
                let (size, reason) = match &self.info {
                    None => (String::new(), None),
                    Some(Ok(pi)) => (
                        // i18n: a download's size is not known (the server didn't say)
                        pi.size
                            .map_or(crate::i18n::t("unknown").to_owned(), dialog_size),
                        None,
                    ),
                    // i18n: in Download File Info, where the size goes: the address didn't answer
                    Some(Err(e)) => (crate::i18n::t("Error").to_owned(), Some(e.clone())),
                };
                let name = Path::new(&self.save_as)
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let card = r(o, lx, 16.0, right - lx, 66.0);
                let (preview, size_at) = winui::file_card(
                    ui,
                    card,
                    crate::fileicons::Kind::File(&name),
                    &name,
                    &size,
                    // i18n: verb: open the part already downloaded
                    Some(("Preview", ButtonKind::Disabled)),
                );
                // Still asking: the one loading look (plan 12 E4) where the size goes, the
                // spinner alone, ending before Preview.
                if self.info.is_none() {
                    // The card's sub line: 14 under its middle (file_card).
                    let base = card.center().y + 14.0;
                    let end = preview
                        .as_ref()
                        .map_or(card.right() - 12.0, |b| b.rect.left() - 12.0);
                    crate::torrentdlg::loading(ui, size_at.left(), base, "", winui::MUTED(), end);
                }
                if let Some(preview) = preview {
                    preview.on_hover_text(crate::i18n::t(
                        // i18n: tooltip of the greyed Preview button in Download File Info
                        "Preview isn't available yet",
                    ));
                }
                // Why the address didn't answer (not found, sign-in needed…): on hover, copyable.
                if let Some(reason) = reason {
                    winui::copyable(ui, size_at, "file-info-error", &reason, true);
                }

                winui::form_label(&p, o, lx, 96.0, h, "URL", true);
                let url_rc = field(96.0, 0.0);
                let url_box = winui::edit(ui, url_rc, &mut self.url_text, true, false);
                // An edited address is the one downloaded (it was ignored before).
                if url_box.changed() {
                    self.url_edited(ui.ctx());
                }
                if self.url_bad {
                    winui::error_frame(&p, url_rc);
                }

                // i18n: noun: label before the list of categories
                winui::form_label(&p, o, lx, 136.0, h, "Category", true);
                let cat_rect = field(136.0, h + 8.0);
                let shown = self.category.shown();
                let cat = winui::combo(ui, cat_rect, &shown, "category");
                if cat.clicked() || winui::combo_keys(ui, &cat) {
                    self.category_open = !self.category_open;
                }
                let category_was_open = self.category_open;
                // "+": a new category (the app's category window).
                // i18n: tooltip of the "+" after the category in Download File Info
                if winui::icon_only_button(ui, side_button(136.0), "gx-plus", "Add category", true)
                    .clicked()
                {
                    self.new_category = true;
                }

                winui::form_label(&p, o, lx, 176.0, h, "Save as", true);
                let save_rc = field(176.0, h + 8.0);
                let save = winui::combo_edit(ui, save_rc, &mut self.save_as);
                // Opened, the keys are in Save As (its name is what one changes here).
                if !self.focused {
                    save.request_focus();
                    self.focused = true;
                }
                if save.changed() {
                    self.edited = true;
                }
                // The arrow: the folders saved to before.
                if winui::combo_arrow(ui, save_rc, "save-as", self.folders_open).clicked()
                    || winui::combo_keys(ui, &save)
                {
                    self.folders_open = !self.folders_open;
                }
                // Up / Down step through the folders saved to before (the file name stays).
                let dir = Path::new(&self.save_as).parent().map(|d| d.to_path_buf());
                let at = self
                    .folders
                    .iter()
                    .position(|f| dir.as_deref() == Some(resolve_path(f).as_path()));
                if !self.folders_open
                    && let Some(i) = winui::history_keys(ui, &save, self.folders.len(), at)
                {
                    let folder = resolve_path(&self.folders[i]);
                    self.set_folder(&folder);
                    self.edited = true;
                }
                // Left / Right move its caret, not the focus to "..." beside it (#812).
                winui::keep_edit_keys(ui, &save, self.folders_open);
                let folders_were_open = self.folders_open;
                if self.folders_open {
                    let shown: Vec<String> = self
                        .folders
                        .iter()
                        .map(|f| display_path(Path::new(f)))
                        .collect();
                    if let Some(i) = winui::drop_list(
                        ui,
                        "save-as-history",
                        save_rc,
                        &shown,
                        crate::i18n::t("No folders yet"),
                        &mut self.folders_open,
                    ) {
                        let folder = PathBuf::from(&self.folders[i]);
                        self.set_folder(&folder);
                    }
                }
                // "...": choose the folder.
                // i18n: tooltip of the "..." after Save As: choose the folder
                if winui::icon_only_button(ui, side_button(176.0), "gx-dots", "Browse", true)
                    .clicked()
                {
                    let now = self
                        .dest()
                        .parent()
                        .map(Path::to_path_buf)
                        .unwrap_or_default();
                    // i18n: title of the folder picker
                    let title = crate::i18n::t("Select a folder").to_owned();
                    winui::start_pick(ui.ctx(), "file-info-folder", move || {
                        let mut pick = rfd::FileDialog::new().set_title(title);
                        if now.is_dir() {
                            pick = pick.set_directory(&now);
                        }
                        pick.pick_folder()
                    });
                }
                if let Some(dir) = winui::picked(ui.ctx(), "file-info-folder") {
                    self.set_folder(&dir);
                }

                let caption = crate::i18n::fmt(
                    crate::i18n::t("Remember this path for \"{category}\" category"),
                    &[("category", &self.category.shown())],
                );
                winui::checkbox_until(
                    ui,
                    o + vec2(fx, 219.0),
                    &mut self.remember,
                    &caption,
                    true,
                    Some(o.x + right),
                );
                let mut folder = format!(
                    "{}\\",
                    display_path(&crate::model::category_folder(
                        self.category,
                        &self.downloads,
                        &self.dirs
                    ))
                    .trim_end_matches('\\')
                );
                // The category's folder under its check box: greyed, and still copyable.
                let folder_rc = field(246.0, 0.0);
                winui::edit(ui, folder_rc, &mut folder, false, false);
                winui::copyable(ui, folder_rc, "remembered-folder", &folder, false);

                // i18n: noun: label before a free-text box describing the file
                winui::form_label(&p, o, lx, 286.0, h, "Description", true);
                winui::edit(ui, field(286.0, 0.0), &mut self.description, true, false);

                // Through a debrid account (#44): ticked, the service unlocks the link; unticked,
                // the address is downloaded directly. Either way it is looked up again.
                if let Some(through) = &self.through {
                    let mut on = !self.direct;
                    let caption = crate::i18n::fmt(
                        // i18n: Download File Info: a check box, ticked when the download goes through the user's debrid account; {service} the service and the account, "Real-Debrid (labuser)". Unticked: downloaded directly
                        crate::i18n::t("Download through {service}"),
                        &[("service", through)],
                    );
                    winui::checkbox_until(
                        ui,
                        o + vec2(fx, 329.0),
                        &mut on,
                        &caption,
                        true,
                        Some(o.x + right),
                    );
                    if on == self.direct {
                        self.direct = !on;
                        self.look_again(ui.ctx());
                    }
                }

                // Where the server is (#140), as the look saw it: "..." while it looks; blank when
                // nothing was asked (the browser had the answer). When the look failed, why, in
                // words (#762: a refused certificate said so), where the size says "Error".
                // i18n: label before where a download's server is (its country and round trip)
                winui::form_label(&p, o, lx, 326.0 + dy, 20.0, "Server", true);
                let server_baseline = o.y + winui::baseline_in(326.0 + dy, 20.0);
                match &self.info {
                    None => crate::whereis::line(
                        ui,
                        o.x + fx,
                        server_baseline,
                        o.x + right,
                        None,
                        "file-info",
                    ),
                    Some(Ok(pi)) => {
                        if let Some(server) = &pi.server {
                            let seen = crate::whereis::Seen::from(server);
                            crate::whereis::line(
                                ui,
                                o.x + fx,
                                server_baseline,
                                o.x + right,
                                Some(&seen),
                                "file-info",
                            );
                        }
                    }
                    Some(Err(reason)) => {
                        // On the Server row, where the server shows when the look succeeds.
                        let (rect, cut) = winui::text_fit(
                            &p,
                            o.x + fx,
                            server_baseline,
                            reason,
                            winui::ERROR(),
                            o.x + right,
                        );
                        winui::copyable(ui, rect, "file-info-failed", reason, cut);
                    }
                }

                // Held back while the address or the file's name can't be downloaded to (an
                // empty Save As, or a folder, made it the profile folder).
                let name_bad = {
                    let typed = self.save_as.trim();
                    let dest = self.dest();
                    // A local disk answers within the wait; a share that doesn't reads as no
                    // folder meanwhile (the download says so if it can't write there).
                    let folder = || {
                        self.dest_dir
                            .get(
                                &dest,
                                std::time::Duration::from_secs(1),
                                std::time::Duration::from_millis(50),
                                Some(ui.ctx()),
                                |d| d.is_dir(),
                            )
                            .unwrap_or(false)
                    };
                    typed.is_empty()
                        || typed.ends_with(['\\', '/'])
                        || dest.file_name().is_none()
                        || folder()
                };
                let blocked = if self.url_bad {
                    Some("Invalid address")
                } else if name_bad {
                    // i18n: why Download now is greyed in Download file info
                    Some(crate::i18n::mark("Type the file's name in Save as"))
                } else {
                    None
                };
                let later_kind = if blocked.is_some() {
                    ButtonKind::Disabled
                } else {
                    ButtonKind::Normal
                };
                let start_kind = if blocked.is_some() {
                    ButtonKind::Disabled
                } else {
                    ButtonKind::Default
                };
                let why = blocked.unwrap_or("");
                // Enter starts and Escape cancels, as in IDM, while no drop list is open (Escape
                // closes an open list first); a greyed Start ignores Enter.
                let lists_closed = !folders_were_open && !category_was_open;
                let pressed = winui::footer(
                    ui,
                    o,
                    W,
                    body,
                    &mut [
                        FooterItem::Button(
                            FooterButton::new("Later", later_kind)
                                .mnemonic(0)
                                .tip(blocked.is_some(), why),
                        ),
                        FooterItem::Button(
                            FooterButton::new("Download now", start_kind)
                                .primary()
                                .ring(true)
                                .mnemonic(0)
                                .enter(lists_closed)
                                .tip(blocked.is_some(), why),
                        ),
                        FooterItem::Button(
                            FooterButton::new("Cancel", ButtonKind::Normal)
                                .mnemonic(0)
                                .escape(lists_closed),
                        ),
                    ],
                );

                // The categories in a list window of their own (the shared drop list: keys,
                // Escape, never cut off by this short window).
                if self.category_open {
                    let all = Category::all();
                    let labels: Vec<String> = all.iter().map(|c| c.shown()).collect();
                    if let Some(i) = winui::drop_list(
                        ui,
                        "file-info-category",
                        cat_rect,
                        &labels,
                        "",
                        &mut self.category_open,
                    ) && let Some(c) = all.get(i)
                    {
                        self.set_category(*c);
                    }
                }

                match pressed {
                    Some(2) => Outcome::Closed,
                    _ if blocked.is_some() => Outcome::Open,
                    Some(1) => Outcome::Done(Start::Now),
                    Some(0) => Outcome::Done(Start::Later),
                    _ => Outcome::Open,
                }
            },
        )
    }
}

/// Cancel in Download File Info while more downloads wait their turn behind it (#394): are
/// those cancelled too? `Done(true)`: yes; `Done(false)`: this one alone is skipped.
fn cancel_waiting(ctx: &egui::Context, n: usize) -> Outcome<bool> {
    let extra = grow_extra(ctx, "cancel-waiting");
    question(
        ctx,
        "cancel-waiting",
        "Grabbit",
        [374.0, 100.0 + extra],
        false,
        winui::BG(),
        |ui, o| {
            let p = ui.painter().clone();
            let text = crate::i18n::fmt(
                // i18n: Cancel in Download File Info with downloads waiting behind it
                &crate::i18n::tn(
                    n as u64,
                    "There is {n} more download waiting. Cancel it too?",
                    "There are {n} more downloads waiting. Cancel them too?",
                ),
                &[("n", &crate::i18n::integer(n as u64))],
            );
            let lines = winui::paragraph(
                &p,
                o.x + 11.0,
                o.y + 21.0,
                &text,
                winui::TEXT(),
                o.x + 362.0,
                crate::theme::metrics().line_paragraph,
            );
            grow_to(ui.ctx(), "cancel-waiting", lines, 2);
            let o = o + vec2(0.0, extra);
            let yes = winui::button(
                ui,
                r(o, 94.0, 63.0, 73.0, 21.0),
                "Yes",
                ButtonKind::Default,
                false,
                None,
            )
            .clicked();
            let no = winui::button(
                ui,
                r(o, 207.0, 63.0, 73.0, 21.0),
                "No",
                ButtonKind::Normal,
                false,
                None,
            )
            .clicked();
            if no || winui::escape_pressed(ui) {
                Outcome::Done(false)
            } else if yes || winui::enter_pressed(ui) {
                Outcome::Done(true)
            } else {
                Outcome::Open
            }
        },
    )
}

/// Look `url` up in the background (name, size) as the download will ask it (`request`), the
/// answer landing in the slot returned.
/// A look's result: what it learned, and its open answer when the download can read it.
type Probed = Result<(ProbeInfo, Option<mdm_engine::KeptAnswer>), String>;

fn start_probe(
    rt: &tokio::runtime::Handle,
    ctx: &egui::Context,
    url: &Url,
    request: &crate::app::RequestParts,
) -> Arc<Mutex<Option<Probed>>> {
    let probe = Arc::new(Mutex::new(None));
    let (slot, url, ctx) = (probe.clone(), url.clone(), ctx.clone());
    let (headers, opts) = (request.headers.clone(), request.opts.clone());
    rt.spawn(async move {
        // In the interface language (the engine's own words are English).
        let res = mdm_engine::probe_kept(url, headers, &opts)
            .await
            .map_err(|e| crate::errors::describe(&e));
        *slot.lock().unwrap() = Some(res);
        ctx.request_repaint();
    });
    probe
}

// ---- Download complete: the Done window (plan 13; its layout in progress_view.rs) -----------

pub struct Complete {
    pub id: u64,
    pub path: PathBuf,
    pub size: u64,
    pub dont_show: bool,
    /// What went wrong besides, in the interface language (a video's subtitles, #68): one line
    /// under the size.
    pub notices: Vec<String>,
    /// Clicked (or activated) once: from then on a window like any other, no longer above every
    /// program's (it shows above them until then, as IDM's does: #77).
    pub seen: bool,
    /// Open was pressed (or a file chosen in its menu): that file is looked for and handed to its
    /// program off the window's thread (#743); the box closes when it opened, says why under the
    /// card when the file is gone, and stays (for Open folder) when it didn't open.
    opening: Option<(PathBuf, crate::launch::Asked<PathBuf, Opened>)>,
    /// The file was dragged out of the box to a place MDM couldn't learn (upstream issue 869):
    /// Open and Open folder say so.
    pub moved_away: bool,
    /// What Open and its menu offer.
    opens: Opens,
    /// What Open folder does.
    folder_act: FolderAct,
    /// Why Open found nothing (the main file was moved or deleted): said under the card, Open
    /// greyed and Open folder the default (plan 13a, board 14).
    gone: Option<String>,
    /// Why a file chosen in the menu couldn't open (gone): said, Open left as it is.
    picked_gone: Option<String>,
    /// What is looked for off the window's thread once the box is made (its files, whether its
    /// main file and folder are there); None once it came.
    looking: Option<Arc<Mutex<Option<Looked>>>>,
    /// The folder Open folder shows wasn't there when the box was made: Open folder keeps the
    /// box (it looks again, and says so when it is still gone).
    folder_gone: bool,
    /// When the box was made: it stays hidden a moment for its look ([`done_shown`]).
    made: std::time::Instant,
}

/// How long the Done window waits for its look before it shows without it.
const DONE_LOOK_WAIT: std::time::Duration = std::time::Duration::from_millis(300);

/// Whether the Done window shows, and whether Enter presses its filled button, while its look
/// is still `looking` after `waited`: hidden until the look came or [`DONE_LOOK_WAIT`] passed
/// (its stand-in, a file alone, could be the wrong layout); shown without it, Enter waits for it
/// (it could open the wrong thing).
fn done_shown(looking: bool, waited: std::time::Duration) -> (bool, bool) {
    (!looking || waited >= DONE_LOOK_WAIT, !looking)
}

/// What the Done window learns off its thread once it is made (plan 13a); the list's main-file
/// cache too (plan 14a).
pub(crate) struct Looked {
    /// Where it looked (the download's place then: a drag out may have moved it since).
    pub(crate) at: PathBuf,
    /// A folder download's files (None: `at` is the file).
    pub(crate) files: Option<Vec<(PathBuf, u64)>>,
    /// Why the main file (a folder without one: the folder) can't open: it isn't there.
    pub(crate) gone: Option<String>,
    /// The folder Open folder would show isn't there either.
    pub(crate) folder_gone: bool,
}

/// [`Looked`] for a download at `path` (`files` lists a folder download's files, reading the
/// disk; None: `path` is the file). On a thread other than the window's.
pub(crate) fn look_done(
    path: PathBuf,
    moved_away: bool,
    files: impl FnOnce() -> Option<Vec<(PathBuf, u64)>>,
) -> Looked {
    let files = files();
    let (main, act) = done_targets(&path, files.as_deref());
    // Only a file surely not there is gone; one that can't be looked at is left to Open.
    let opens = main.unwrap_or_else(|| path.clone());
    let gone = matches!(opens.try_exists(), Ok(false)).then(|| {
        if moved_away {
            moved_away_here(&opens)
        } else {
            gone_text(&opens)
        }
    });
    let (FolderAct::Select(shown) | FolderAct::Open(shown)) = &act;
    // As `show_in_folder_now` goes: the file, else its folder.
    let folder_gone = !shown.exists() && shown.parent().is_none_or(|d| !d.is_dir());
    Looked {
        at: path,
        files,
        gone,
        folder_gone,
    }
}

/// `f`, when it is `from` or under it, moved with it to `to`.
fn follow(f: &mut PathBuf, from: &Path, to: &Path) {
    if let Ok(rest) = f.strip_prefix(from) {
        *f = if rest.as_os_str().is_empty() {
            to.to_owned()
        } else {
            to.join(rest)
        };
    }
}

/// Why Open folder can't show a download: its folder `dir` isn't there any more.
pub(crate) fn folder_gone_text(dir: &Path) -> String {
    crate::i18n::fmt(
        // i18n: Open folder of a download whose folder is gone; {folder} = the folder
        crate::i18n::t("{folder} isn't there any more. It was moved, renamed or deleted."),
        &[("folder", &crate::i18n::isolate(&display_path(dir)))],
    )
}

/// How a Download complete's Open went, on the thread that looked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Opened {
    Yes,
    /// The file isn't where it was saved: why, in the interface language.
    Gone(String),
    /// It is there but didn't open (the reason was told).
    Failed,
}

/// What Open folder does (plan 13a).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FolderAct {
    /// The file shown selected in its folder.
    Select(PathBuf),
    /// The folder itself opened.
    Open(PathBuf),
}

/// Of a folder download's files (path, size), the one it is mostly made of (plan 13a): the
/// largest, when it is at least half the total and at least 4 times the second largest.
pub fn main_file(files: &[(PathBuf, u64)]) -> Option<&PathBuf> {
    let (mut big, mut second): (Option<&(PathBuf, u64)>, u64) = (None, 0);
    for f in files {
        match big {
            Some(b) if f.1 <= b.1 => second = second.max(f.1),
            _ => {
                second = big.map_or(0, |b| b.1);
                big = Some(f);
            }
        }
    }
    let (path, size) = big?;
    let total: u128 = files.iter().map(|f| u128::from(f.1)).sum();
    let (size, second) = (u128::from(*size), u128::from(second));
    // ponytail: size only; a folder of empty files has none.
    (2 * size >= total && size >= 4 * second && (size > 0 || files.len() == 1)).then_some(path)
}

/// What Open and Open folder act on for a download saved at `path` (`files`: a folder
/// download's, [`Complete::files`]): the main file, opened by Open, and Open folder's act. A file
/// alone is its own main file; a folder without one opens itself (not its parent, plan 13a).
pub fn done_targets(path: &Path, files: Option<&[(PathBuf, u64)]>) -> (Option<PathBuf>, FolderAct) {
    let main = match files {
        None => Some(path.to_owned()),
        Some(files) => main_file(files).cloned(),
    };
    let act = match &main {
        Some(m) => FolderAct::Select(m.clone()),
        None => FolderAct::Open(path.to_owned()),
    };
    (main, act)
}

/// Why a download's file can't open in Download complete: it isn't where it was saved (plan 13a,
/// board 14).
pub(crate) fn gone_text(path: &Path) -> String {
    let name = crate::i18n::isolate(&path.file_name().unwrap_or_default().to_string_lossy());
    let folder = crate::i18n::isolate(&display_path(path.parent().unwrap_or(path)));
    crate::i18n::fmt(
        // i18n: Download complete, under the folder: the downloaded file is gone; {file} = its name, {folder} = where it was saved
        crate::i18n::t("{file} isn't in {folder} any more. It was moved, renamed or deleted."),
        &[("file", &name), ("folder", &folder)],
    )
}

/// How the Done window's Open menu names file `f` of a download saved at `dir`: its name, or
/// its path inside `dir` when another of `listed` has the same name (CD1\01.flac, CD2\01.flac).
fn menu_name(f: &Path, dir: &Path, listed: &[(PathBuf, u64)]) -> String {
    let twins = listed
        .iter()
        .filter(|(g, _)| g.file_name() == f.file_name())
        .count();
    match f.strip_prefix(dir) {
        Ok(inside) if twins > 1 => inside.display().to_string(),
        _ => f
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
    }
}

/// What a finished download's Open and its menu offer, from its files: what Open opens, the
/// largest ones, how many more (the Done window, and the dock: plan 14c).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Opens {
    /// Saved as a folder (a torrent of several files, a gallery): the menu lists files.
    pub folder: bool,
    /// What Open opens: the main file (a file alone is its own); None: a folder without one.
    pub main: Option<PathBuf>,
    /// A folder's 6 largest files (path, size), largest first, and how many more it has.
    pub largest: Vec<(PathBuf, u64)>,
    pub more: usize,
}

impl Opens {
    /// Of the download saved at `path` (`files`: a folder download's; None: `path` is the file).
    pub fn of(path: &Path, files: Option<Vec<(PathBuf, u64)>>) -> Opens {
        let (main, _) = done_targets(path, files.as_deref());
        let folder = files.is_some();
        let mut largest = files.unwrap_or_default();
        largest.sort_by_key(|f| std::cmp::Reverse(f.1));
        let more = largest.len().saturating_sub(6);
        largest.truncate(6);
        Opens {
            folder,
            main,
            largest,
            more,
        }
    }

    /// How many files the download is.
    pub fn count(&self) -> usize {
        if self.folder {
            self.largest.len() + self.more
        } else {
            1
        }
    }

    /// Open with...'s file: the main one, else the largest.
    pub fn with_target(&self) -> Option<&PathBuf> {
        self.main
            .as_ref()
            .or_else(|| self.largest.first().map(|f| &f.0))
    }

    /// Its files moved with the download from `from` to `to`.
    pub fn moved(&mut self, from: &Path, to: &Path) {
        self.largest
            .iter_mut()
            .for_each(|(f, _)| follow(f, from, to));
        if let Some(m) = &mut self.main {
            follow(m, from, to);
        }
    }

    /// The Open menu of the download at `dir`: a folder's largest files (the main one ticked,
    /// enabled while `can_pick`) and "N more in the folder", then Open with... (`can_open`: what
    /// it opens is there). `file`, `with`, `info`: each line's command.
    pub fn menu<C>(
        &self,
        p: &egui::Painter,
        dir: &Path,
        (can_pick, can_open): (bool, bool),
        file: impl Fn(usize) -> C,
        (with, info): (C, C),
    ) -> Vec<crate::chrome::MenuEntry<C>> {
        use crate::chrome::MenuEntry;
        let mut entries = Vec::new();
        // A file alone has only Open with....
        if self.folder {
            for (n, (f, _)) in self.largest.iter().enumerate() {
                let name = menu_name(f, dir, &self.largest);
                // Cut in the middle (board 5), so its start and its kind show: the menu stays
                // about 228 wide.
                let shown = winui::ellipsize_middle(p, &winui::tahoma(), &name, DONE_MENU_NAME_W);
                // ponytail: `label` keeps each distinct name for the app's life (`MenuEntry`
                // takes `&'static str`): six names a download, deduplicated.
                entries.push(MenuEntry::Item(
                    crate::chrome::label(&shown.replace('&', "&&")),
                    file(n),
                    can_pick,
                    self.main.as_ref() == Some(f),
                ));
            }
            if self.more > 0 {
                let line = crate::i18n::fmt(
                    // i18n: Download complete's Open file menu: the files not listed; {count} = how many
                    crate::i18n::t("{count} more in the folder"),
                    &[("count", &crate::i18n::integer(self.more as u64))],
                );
                entries.push(MenuEntry::Item(
                    crate::chrome::label(&line.replace('&', "&&")),
                    info,
                    false,
                    false,
                ));
            }
            if !entries.is_empty() {
                entries.push(MenuEntry::Sep);
            }
        }
        entries.push(MenuEntry::Item(
            "Open &with...",
            with,
            can_open && self.with_target().is_some(),
            false,
        ));
        entries
    }

    /// The menu's file `n`'s size, at its line's end.
    pub fn menu_size(&self, n: usize) -> Option<&'static str> {
        self.largest
            .get(n)
            .map(|f| crate::chrome::label(&dialog_size(f.1)))
    }
}

/// Starts dragging download `id`'s file at `path` out of the window titled `title` (IDM 5.05,
/// through OLE): dropped into Explorer, a mail or a chat. The drop target decides, as for a file
/// dragged in Explorer: moved on the same drive (or with Shift), copied to another (or with
/// Ctrl), and the download follows a move (upstream issue 869). The file is looked for beside the
/// window, with the drag (#743); where a move took it comes back to the app ([`dragged_out`]),
/// however late.
pub(crate) fn drag_out(ctx: &egui::Context, title: &str, id: u64, path: &Path) {
    let (from, wake) = (path.to_owned(), ctx.clone());
    let followed = move |out| {
        DRAGGED_OUT
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push((id, from, out));
        wake.request_repaint();
    };
    if let Err(e) = crate::win32::drag_file_out(title, path, followed) {
        tracing::warn!("drag out: {e}");
    }
}

/// What a press of Download complete's menu opener (the ▾, or Open file) does: None nothing,
/// Some(by_keys) opens the menu. A pointer click opens it, unless that press just closed it
/// (`closed_it`: it toggles off); keys (Alt+O, Enter, Space) open it only while it is closed
/// (an open menu's keys are its own).
fn opener_press(menu_open: bool, by_pointer: bool, closed_it: bool) -> Option<bool> {
    if by_pointer {
        (!closed_it).then_some(false)
    } else {
        (!menu_open).then_some(true)
    }
}

/// A footer button's job in Download complete.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DoneAct {
    Open,
    Menu,
    Folder,
    Close,
}

/// The ▾ part of a split button: 28 wide (board 5: 8, the 10-point chevron, 8 and its borders),
/// its chevron centred.
const DONE_CARET_W: f32 = 28.0;
/// How wide a file's name may be in the Open menu before it is cut in the middle: the menu
/// then stays about 228 wide with the sizes (board 5).
const DONE_MENU_NAME_W: f32 = 120.0;

/// A part of the Done window's footer, left to right (plan 13d, boards 5, 7, 13, 14): its label
/// (empty: the ▾, named by `tip`), look and job; `joined`: drawn against the part before it, one
/// split button; `enter`: Enter presses it; its access letter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct DonePart {
    label: &'static str,
    kind: ButtonKind,
    act: DoneAct,
    joined: bool,
    enter: bool,
    mnemonic: Option<usize>,
    tip: &'static str,
}

/// The Done window's footer (plan 13a's three cases, 13d's look): with a main file (or one
/// file), Open | ▾ filled, Open folder, Close; the file gone, Open greyed and Open folder filled;
/// a folder without a main file, Open folder filled, Open file | ▾ (greyed without `files`),
/// Close. The filled one takes Enter.
fn done_footer(main: bool, can_open: bool, files: bool) -> Vec<DonePart> {
    use ButtonKind::{Accent, Disabled, Normal};
    let on = |yes: bool, kind| if yes { kind } else { Disabled };
    let part = |label, kind, act| DonePart {
        label,
        kind,
        act,
        joined: false,
        enter: false,
        mnemonic: None,
        tip: "",
    };
    let caret = |kind, tip| DonePart {
        joined: true,
        tip,
        ..part("", kind, DoneAct::Menu)
    };
    let folder = |filled: bool| DonePart {
        enter: filled,
        mnemonic: Some(5),
        // i18n: verb: shows the downloaded file in its folder
        ..part(
            crate::i18n::mark("Open folder"),
            if filled { Accent } else { Normal },
            DoneAct::Folder,
        )
    };
    // i18n: verb: closes this window
    let close = part(crate::i18n::mark("Close"), Normal, DoneAct::Close);
    if main {
        let open = DonePart {
            enter: can_open,
            mnemonic: Some(0),
            // i18n: verb: opens the downloaded file
            ..part(
                crate::i18n::mark("Open"),
                on(can_open, Accent),
                DoneAct::Open,
            )
        };
        if !can_open {
            // The file gone (board 14): Open greyed alone, no arrow beside it.
            return vec![open, folder(true), close];
        }
        // i18n: Download complete: the arrow beside Open: the largest files and Open with...
        let more = crate::i18n::mark("More ways to open");
        vec![open, caret(Accent, more), folder(false), close]
    } else {
        let file = DonePart {
            mnemonic: Some(0),
            // i18n: Download complete of a folder without a main file: a menu of its largest files
            ..part(
                crate::i18n::mark("Open file"),
                on(files, Normal),
                DoneAct::Menu,
            )
        };
        // i18n: the Done window, the arrow beside Open file: a menu of the folder's largest files
        let choose = crate::i18n::mark("Choose a file to open");
        vec![folder(true), file, caret(on(files, Normal), choose), close]
    }
}

/// A line of Download complete's Open menu: one of the largest files, Open with..., or the
/// greyed "N more in the folder".
#[derive(Clone, Copy, PartialEq, Eq)]
enum DonePick {
    File(usize),
    With,
    Info,
}

impl Complete {
    /// `files` lists a folder download's (path, size) and returns None when `path` is the file;
    /// it may read the disk, so it runs off the window's thread, with the look at whether the
    /// main file is there: the box shows a file gone from its first frames (plan 13a, board 14).
    pub fn new(
        id: u64,
        path: PathBuf,
        size: u64,
        notices: Vec<String>,
        moved_away: bool,
        files: impl FnOnce() -> Option<Vec<(PathBuf, u64)>> + Send + 'static,
    ) -> Self {
        let slot = Arc::new(Mutex::new(None));
        let (put, at) = (slot.clone(), path.clone());
        crate::launch::spawn("done window", move || {
            let looked = look_done(at, moved_away, files);
            *put.lock().unwrap_or_else(|e| e.into_inner()) = Some(looked);
        });
        let mut c = Complete {
            id,
            path: path.clone(),
            size,
            dont_show: false,
            notices,
            seen: false,
            opening: None,
            moved_away,
            opens: Opens::default(),
            folder_act: FolderAct::Select(path),
            gone: None,
            picked_gone: None,
            looking: Some(slot),
            folder_gone: false,
            made: std::time::Instant::now(),
        };
        // Until the look comes: a file alone (the box is hidden its first frame anyway).
        c.set_files(None);
        c
    }

    /// Its files known (`files`: a folder download's; None: `path` is the file): what Open and
    /// Open folder act on, and the menu's largest files.
    fn set_files(&mut self, files: Option<Vec<(PathBuf, u64)>>) {
        self.folder_act = done_targets(&self.path, files.as_deref()).1;
        self.opens = Opens::of(&self.path, files);
    }

    /// The look started by [`Complete::new`] taken in once it came: true then.
    fn take_look(&mut self) -> bool {
        let Some(slot) = &self.looking else {
            return false;
        };
        // Counted before the take: alone with the slot, the thread is over (it put its answer
        // there first, or never will: no thread, or it panicked).
        let over = Arc::strong_count(slot) == 1;
        let got = slot.lock().unwrap_or_else(|e| e.into_inner()).take();
        let Some(got) = got else {
            if over {
                // Nothing will come: the file-alone stand-in stays.
                self.looking = None;
            }
            return false;
        };
        self.looking = None;
        let mut files = got.files;
        if got.at == self.path {
            self.gone = self.gone.take().or(got.gone);
            self.folder_gone = got.folder_gone;
        } else if let Some(files) = &mut files {
            // Dragged out and moved meanwhile: its files went with it (what was there or not
            // is stale).
            for (f, _) in files.iter_mut() {
                follow(f, &got.at, &self.path);
            }
        }
        self.set_files(files);
        true
    }

    /// Its file (or folder) was dragged out and moved to `to`: the box follows it.
    pub fn moved_to(&mut self, to: PathBuf) {
        let from = std::mem::replace(&mut self.path, to.clone());
        self.opens.moved(&from, &to);
        match &mut self.folder_act {
            FolderAct::Select(f) | FolderAct::Open(f) => follow(f, &from, &to),
        }
        self.moved_away = false;
        self.gone = None;
        self.picked_gone = None;
        self.folder_gone = false;
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<()> {
        use crate::progress::view;
        let id = format!("complete-{}", self.id);
        self.seen |= notice_seen(ctx, &id);
        // ponytail: polled, as the look has no window to wake when it is made.
        if !self.take_look() && self.looking.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }
        let (shown, enter_ok) = done_shown(self.looking.is_some(), self.made.elapsed());
        if !shown {
            return Outcome::Open;
        }
        // Plan 13d (boards 5, 7, 13, 14): the progress window's layout language. The name row
        // (dragged out, Ctrl+C), "Done" with the size, the strip whole, the number of files, the
        // facts (Saved to, Main file), the check box, the footer.
        // A file gone since (Open found nothing, or it was dragged out to a place Grabbit can't
        // follow): why, under Saved to before the notices, and Open greyed (plan 13a, board 14).
        let reason = self
            .gone
            .clone()
            .or_else(|| self.moved_away.then(|| moved_away_here(&self.path)));
        let can_open = reason.is_none();
        let lines: Vec<String> = reason
            .iter()
            .chain(
                self.picked_gone
                    .iter()
                    .filter(|g| Some(*g) != reason.as_ref()),
            )
            .chain(&self.notices)
            .cloned()
            .collect();
        let main = self.opens.main.clone();
        // A folder's Main file row (a file alone is its own main file: no row).
        let main_name = main.as_ref().filter(|_| self.opens.folder).map(|m| {
            m.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        });
        let files = self.opens.count();
        // The reason and the notices wrap in up to two lines each; the window grows for them.
        let top = view::done_facts_top(files);
        let (check_y, footer_y, body) = view::done_layout(
            top,
            main_name.is_some(),
            &view::done_line_counts(ctx, &lines),
        );
        let name = self
            .path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        // The title Win32 finds the window by (its frame, the drag out, the copy).
        let title = crate::i18n::fmt(
            // i18n: the Done window's title: {name} the download's file (or folder) name
            crate::i18n::t("Done: {name}"),
            &[("name", &crate::i18n::isolate(&name))],
        );
        // Where it is: a folder download's own folder, a file's folder.
        let saved = display_path(if self.opens.folder {
            &self.path
        } else {
            self.path.parent().unwrap_or(&self.path)
        });
        // Open with...: the main file, else the largest.
        let with_target = self.opens.with_target().cloned();
        let menu_key = egui::Id::unique(("complete-menu", self.id));
        let out = notice(
            ctx,
            &id,
            &title,
            [view::DONE_W, body],
            true,
            winui::BG(),
            !self.seen,
            |ui, o| {
                let h = view::DONE_BUTTON_H;
                // Enter: the filled button (Open, or Open folder); Escape: Close. The keys of a
                // drag out of the name row are the drag's (Escape cancels it), not this window's
                // (#561: the drag runs beside the window, which sees them too). The footer comes
                // first so Tab keeps its order: the buttons, the name row, Saved to, the check
                // box.
                //
                // Plan 13a, three cases ([`done_footer`]). A main file (or one file): Open | ▾
                // (filled), Open folder, Close. No main file: Open folder (filled), Open file | ▾,
                // Close. A file gone: Open greyed, Open folder filled. Alt+O opens (or opens the
                // menu), Alt+F opens the folder.
                // While the menu is open, Enter and Escape are its (they'd also press the
                // footer's buttons: the footer reads them before the menu takes them).
                // Tab moves the keys to the window's controls (egui moved them as the frame
                // began): the menu closes, as nothing in it answers Tab.
                if ui.input(|i| i.key_pressed(egui::Key::Tab))
                    && ui.ctx().data(|d| d.get_temp::<Pos2>(menu_key)).is_some()
                {
                    ui.ctx().data_mut(|d| d.remove::<Pos2>(menu_key));
                    crate::chrome::forget(ui.ctx(), &format!("complete-menu-{}", self.id));
                }
                let menu_open = ui.ctx().data(|d| d.get_temp::<Pos2>(menu_key)).is_some();
                let dragging = crate::win32::dragging_out() || menu_open;
                // The Saved to link takes Enter while it has the keys (it shows the folder): the
                // footer's filled button doesn't run as well.
                let link_id = egui::Id::unique(("complete-saved", self.id));
                let link_enter = ui.ctx().memory(|m| m.has_focus(link_id))
                    && winui::take_key(ui, egui::Key::Enter);
                let p = ui.painter().clone();
                let parts = done_footer(main.is_some(), can_open, !self.opens.largest.is_empty());
                let widths: Vec<(f32, bool)> = parts
                    .iter()
                    .map(|b| {
                        let w = if b.label.is_empty() {
                            DONE_CARET_W
                        } else {
                            winui::footer_button_width(&p, b.label, false)
                        };
                        (w, b.joined)
                    })
                    .collect();
                let xs = view::row_from_right(&widths);
                let buttons: Vec<(FooterButton, egui::Rect)> = parts
                    .iter()
                    .zip(xs.iter().zip(&widths))
                    .map(|(b, (x, (w, _)))| {
                        let mut button = FooterButton::new(b.label, b.kind)
                            .enter(b.enter && enter_ok && !dragging)
                            .escape(b.act == DoneAct::Close && !dragging);
                        if b.label.is_empty() {
                            // The ▾: its menu (screen readers read its tip as its name).
                            button = button.tip(true, b.tip);
                        }
                        // An open menu's letters are its own (Alt+W: Open with...): the
                        // footer's Alt+O and Alt+F wait until it closes.
                        // Its look still pending (after the short wait): held as Enter is.
                        if let Some(at) = b.mnemonic.filter(|_| !menu_open && enter_ok) {
                            button = button.mnemonic(at);
                        }
                        (button, r(o, *x, footer_y, *w, h))
                    })
                    .collect();
                let (pressed, resps) = winui::buttons_at(ui, &buttons);
                for (i, part) in parts.iter().enumerate().skip(1) {
                    if part.joined {
                        winui::join_buttons(
                            ui,
                            (&resps[i - 1], parts[i - 1].kind),
                            (&resps[i], part.kind),
                        );
                    }
                    if part.label.is_empty() {
                        winui::button_chevron(ui, &resps[i], part.kind);
                        resps[i].ctx.accesskit_node_builder(resps[i].id, |n| {
                            n.set_has_popup(egui::accesskit::HasPopup::Menu);
                            n.set_expanded(menu_open);
                        });
                    }
                }
                let pressed = pressed.map(|i| parts[i].act);
                let (mut open, mut folder, close) = (
                    pressed == Some(DoneAct::Open),
                    pressed == Some(DoneAct::Folder),
                    pressed == Some(DoneAct::Close),
                );
                let mut with = false;
                let mut picked: Option<PathBuf> = None;

                // The Open menu (a window of its own: it runs past this one): under the split
                // button that opens it (the ▾, or Open file | ▾).
                let menu_id = format!("complete-menu-{}", self.id);
                let opener = parts
                    .iter()
                    .zip(&resps)
                    .filter(|(b, _)| b.act == DoneAct::Menu)
                    .map(|(_, resp)| resp.rect)
                    .reduce(|a, b| a.union(b))
                    .unwrap_or(egui::Rect::NOTHING);
                // Where a press closed a menu (`chrome::popup`): a click on the opener that just
                // closed its menu leaves it closed; between presses the point is forgotten, as
                // `winui::opener_click` does.
                let dismissed = crate::chrome::dismissed_at_key(ui.ctx());
                let (down, released) =
                    ui.input(|i| (i.pointer.any_down(), i.pointer.any_released()));
                let dismissed_at = ui.ctx().data(|d| d.get_temp::<Pos2>(dismissed));
                let closed_it = released && dismissed_at.is_some_and(|at| opener.contains(at));
                if closed_it || (dismissed_at.is_some() && !down && !released) {
                    ui.ctx().data_mut(|d| d.remove::<Pos2>(dismissed));
                }
                let opened_by_keys = (pressed == Some(DoneAct::Menu))
                    .then(|| opener_press(menu_open, released, closed_it))
                    .flatten();
                if let Some(by_keys) = opened_by_keys {
                    ui.ctx()
                        .data_mut(|d| d.insert_temp(menu_key, opener.right_bottom()));
                    if by_keys {
                        // Its first item highlighted; the Space that opened it (egui clicks a
                        // focused button on Space) isn't also the menu's, which would run it.
                        crate::chrome::start_keyboard(ui.ctx(), &menu_id);
                        winui::take_key(ui, egui::Key::Space);
                    }
                }
                if let Some(at) = ui.ctx().data(|d| d.get_temp::<Pos2>(menu_key)) {
                    use crate::chrome::PopupResult;
                    // A file is picked once the last one opened (or didn't).
                    let can_pick = self.opening.is_none();
                    let entries = self.opens.menu(
                        &p,
                        &self.path,
                        (can_pick, can_open),
                        DonePick::File,
                        (DonePick::With, DonePick::Info),
                    );
                    let hint = |c: &DonePick| match c {
                        DonePick::File(n) => self.opens.menu_size(*n),
                        DonePick::With | DonePick::Info => None,
                    };
                    // Its right edge under the split button's, 4 below it (board 5): `at` is
                    // the opener's bottom-right.
                    let kind = crate::chrome::MenuKind::Context;
                    let width = crate::chrome::popup_width(ui.ctx(), kind, &entries, &hint);
                    let at = egui::pos2(at.x - width, at.y + 4.0);
                    let done =
                        match crate::chrome::popup(ui.ctx(), kind, &menu_id, at, &entries, &hint) {
                            PopupResult::Open | PopupResult::Neighbor(_) => false,
                            PopupResult::Chosen(DonePick::File(n)) => {
                                picked = self.opens.largest.get(n).map(|f| f.0.clone());
                                true
                            }
                            PopupResult::Chosen(DonePick::With) => {
                                with = true;
                                true
                            }
                            PopupResult::Chosen(DonePick::Info) | PopupResult::Dismissed => true,
                        };
                    if done {
                        ui.ctx().data_mut(|d| d.remove::<Pos2>(menu_key));
                    } else if opened_by_keys.is_some() {
                        // The opener lets go of the keys while its menu is open: Enter, Space
                        // and the arrows are the menu's (a focused button would take Enter and
                        // click again on Space). The popup noted it above and gives it back on
                        // Escape.
                        ui.ctx().memory_mut(|m| {
                            if let Some(f) = m.focused() {
                                m.surrender_focus(f);
                            }
                        });
                    }
                }
                if open && picked.is_none() {
                    picked = main.clone();
                }
                open |= picked.is_some();

                // The name row (board 13): the file is dragged out of it ([`drag_out`]). With the
                // keys, Ctrl+C copies the file as Explorer's Copy does.
                let row = view::name_row(
                    ui,
                    o,
                    view::NAME_W,
                    (&name, self.opens.folder, true),
                    egui::Id::unique(("drag-out", self.id)),
                );
                if row.drag_started() {
                    drag_out(ui.ctx(), &title, self.id, &self.path);
                }
                // Windows reports Ctrl+C (and Ctrl+Insert) as Copy. Beside the window: the
                // clipboard may wait for its owner.
                if row.has_focus()
                    && ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Copy)))
                {
                    let (title, file, wake) = (title.clone(), self.path.clone(), ui.ctx().clone());
                    crate::launch::spawn("copy file", move || {
                        if let Err(e) = crate::win32::copy_file_to_clipboard(&title, &file) {
                            // The reason for the log; the person gets one sentence of ours.
                            tracing::warn!("copy file: {}", e.why);
                            let name = crate::i18n::isolate(
                                &file.file_name().unwrap_or_default().to_string_lossy(),
                            );
                            let template = if e.in_use {
                                // i18n: Ctrl+C in the Done window failed: another program kept the clipboard; {file} the file's name
                                crate::i18n::t(
                                    "{file} could not be copied: another program is using the clipboard.",
                                )
                            } else {
                                // i18n: Ctrl+C in the Done window failed; {file} the file's name
                                crate::i18n::t("{file} could not be copied to the clipboard.")
                            };
                            tell(
                                // i18n: title of the message when Ctrl+C in the Done window could not copy the file
                                crate::i18n::mark("Copy"),
                                crate::i18n::fmt(template, &[("file", &name)]),
                            );
                            wake.request_repaint();
                        }
                    });
                }
                let look = view::done_view(self.size, files);
                if let Some(strip) = &look.strip {
                    view::paint_state(ui, &p, o, &look, strip);
                }
                // Saved to shows the download in its folder, as Open folder does.
                let link =
                    view::done_facts(ui, o, top, &saved, &lines, main_name.as_deref(), link_id);
                folder |= link.clicked() || link_enter;
                winui::checkbox(
                    ui,
                    o + vec2(view::DONE_EDGE, check_y + 1.0),
                    &mut self.dont_show,
                    // i18n: the Done window's check box: don't show it when the next download finishes
                    "Don't show this window again",
                    true,
                );

                // A file that can't open says why (the box stays for Open folder). Looked for and
                // handed over off the window's thread (upstream issue 743): the box closes once it
                // opened.
                let opened = self
                    .opening
                    .as_ref()
                    .and_then(|(k, a)| a.answer(k).map(|v| (k.clone(), v)));
                if opened.is_some() {
                    self.opening = None;
                }
                // The main file gone greys Open; another file of the menu gone is only said.
                if let Some((k, Opened::Gone(why))) = &opened {
                    if main.as_ref() == Some(k) {
                        self.gone = Some(why.clone());
                    } else {
                        self.picked_gone = Some(why.clone());
                    }
                }
                let opened = opened.map(|(_, v)| v);
                if let Some(target) = picked.filter(|_| open && self.opening.is_none()) {
                    let opening = crate::launch::Asked::default();
                    let moved_away = self.moved_away;
                    let _ = opening.get(
                        &target,
                        std::time::Duration::MAX,
                        std::time::Duration::ZERO,
                        Some(ui.ctx()),
                        move |p: &PathBuf| {
                            // Only a file surely not there is "gone"; one that can't be looked at
                            // (access denied, a share that dropped) says why.
                            match p.try_exists() {
                                Ok(false) => {
                                    return Opened::Gone(if moved_away {
                                        moved_away_here(p)
                                    } else {
                                        gone_text(p)
                                    });
                                }
                                Err(e) => {
                                    let name = crate::i18n::isolate(
                                        &p.file_name().unwrap_or_default().to_string_lossy(),
                                    );
                                    tell(
                                        crate::i18n::mark("Open"),
                                        crate::i18n::fmt(
                                            crate::i18n::t("{file} could not be opened: {error}"),
                                            &[("file", &name), ("error", &e.to_string())],
                                        ),
                                    );
                                    return Opened::Failed;
                                }
                                Ok(true) => {}
                            }
                            if open_download_now(p, moved_away) {
                                Opened::Yes
                            } else {
                                Opened::Failed
                            }
                        },
                    );
                    self.opening = Some((target, opening));
                    self.picked_gone = None;
                }
                if opened == Some(Opened::Yes) {
                    Outcome::Done(())
                } else if let Some(target) = with_target.as_ref().filter(|_| with) {
                    open_download_with(target, self.moved_away);
                    Outcome::Done(())
                } else if folder {
                    // Looked at again beside the window (`show_in_folder_now` says when it is
                    // still gone).
                    match &self.folder_act {
                        FolderAct::Select(f) => show_download_in_folder(f, self.moved_away),
                        // Looked at beside the window: a folder opens, anything else (a file
                        // after all) is shown selected in its own.
                        FolderAct::Open(dir) => {
                            let (dir, moved_away) = (dir.clone(), self.moved_away);
                            crate::launch::spawn("open folder", move || {
                                if dir.is_dir() {
                                    crate::launch::open(dir);
                                } else {
                                    show_download_in_folder(&dir, moved_away);
                                }
                            });
                        }
                    }
                    // A folder gone when the box was made: the box stays, in case it still is.
                    if self.folder_gone {
                        Outcome::Open
                    } else {
                        Outcome::Done(())
                    }
                } else if close {
                    Outcome::Done(())
                } else {
                    Outcome::Open
                }
            },
        );
        // A menu left open isn't there when the box opens again (closed any way: a button, the
        // title bar's ×, Alt+F4).
        if !matches!(out, Outcome::Open) && ctx.data(|d| d.get_temp::<Pos2>(menu_key)).is_some() {
            ctx.data_mut(|d| d.remove::<Pos2>(menu_key));
            crate::chrome::forget(ctx, &format!("complete-menu-{}", self.id));
        }
        out
    }
}

// ---- Speed Limiter settings (client 453 × 145, light) --------------------------------------

/// Downloads → Speed Limiter → Settings (notes/ui-spec/scheduler-and-misc.md §2).
pub struct SpeedSettings {
    pub kb: String,
    pub on_startup: bool,
    /// Beyond IDM (D-012): one limit for all downloads together.
    pub global_on: bool,
    pub global_kb: String,
    pub only_active: bool,
    /// How much taller the note is than IDM's three lines (a longer translation): the rows
    /// below it and the section move down by this much (from the frame before).
    note_extra: f32,
    /// [`SpeedSettings::choice`] as it opened: changed from it, the draft is dirty.
    opened: SpeedChoice,
}

/// The Speed Limiter section's width (the window's mockup width) and its rows' height.
const SPEED_W: f32 = 480.0;
const SPEED_BODY: f32 = 172.0;

/// What Speed Limiter settings' Save sets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpeedChoice {
    pub kb: u64,
    pub on_startup: bool,
    pub global_on: bool,
    pub global_kb: u64,
    pub only_active: bool,
}

impl SpeedSettings {
    pub fn new(s: &crate::settings::Settings) -> Self {
        let mut d = SpeedSettings {
            kb: s.speed_limit_kb.to_string(),
            on_startup: s.limiter_on_startup,
            global_on: s.global_limit_on,
            global_kb: s.global_limit_kb.to_string(),
            only_active: s.global_only_active,
            note_extra: 0.0,
            opened: SpeedChoice {
                kb: 0,
                on_startup: false,
                global_on: false,
                global_kb: 0,
                only_active: false,
            },
        };
        // Its boxes as read back untouched (a value they clamp differs from the settings).
        d.opened = d.choice();
        d
    }

    /// The Speed Limiter as a section of Options' page (plan 11b2): its rows at `o`, as the
    /// window's client had them, [`SpeedSettings::size`] points; OK and Cancel are the page's
    /// Save and Discard.
    #[rustfmt::skip]
    pub fn section(&mut self, ui: &mut Ui, o: Pos2) {
        // The mockup's width; the rows as they were.
        const W: f32 = SPEED_W;
        inline(
            ui,
            o,
            self.size(),
            winui::LIGHT_BG(),
            |ui, o| {
                let p = ui.painter().clone();
                let black = winui::LIGHT_TEXT();
                // The label ends where `text_right(265)` ended it: at 266.
                let kb_box = winui::sentence(
                    ui,
                    &p,
                    // i18n: {kb} is an input box (kilobytes per second), drawn where it stands in the translation
                    crate::i18n::t("Maximum download speed for one file {kb} KB/s"),
                    &[winui::SentenceLine {
                        lead: winui::Lead::Right(o.x + 266.0),
                        lead_baseline: o.y + 21.0,
                        boxes: o + vec2(275.0, 7.0),
                        gap: 11.0,
                        baseline: o.y + 21.0,
                    }],
                    &[("kb", vec2(50.0, 23.0))],
                    |p, x, baseline, s| {
                        winui::text(p, x, baseline, s, black);
                    },
                );
                let kb = winui::number_field(
                    ui,
                    kb_box[0],
                    &mut self.kb,
                    1,
                    9_999_999,
                    true,
                    winui::LIGHT_BG(),
                );
                // Inside its sentence, so no caption names it: named here for screen readers.
                // i18n: what a screen reader calls the Speed Limiter's box for one file's speed
                let name = crate::i18n::t("Maximum download speed for one file");
                ui.ctx()
                    .accesskit_node_builder(kb.id, |n| n.set_label(name));
                let note = crate::i18n::t(
                    "Note: Internet servers may break connection when the speed is too limited! Thus it's not\nrecommended to use Speed Limiter to download from servers that do not support\n\"resume\" feature.",
                );
                // Wrapped inside the window (IDM's English runs to x 440); a translation longer than three
                // lines pushes the rest down and the window grows.
                let lines = winui::paragraph(
                    &p,
                    o.x + 11.0,
                    o.y + 47.0,
                    note,
                    black,
                    o.x + W - winui::EDGE,
                    crate::theme::metrics().line_paragraph,
                );
                self.note_extra =
                    lines.saturating_sub(3) as f32 * crate::theme::metrics().line_paragraph;
                let o = o + vec2(0.0, self.note_extra);
                winui::checkbox_light(
                    ui,
                    o + vec2(11.0, 86.0),
                    &mut self.on_startup,
                    "Turn on the Speed Limiter when Grabbit starts",
                    true,
                );
                // Beyond IDM: a limit for all downloads together.
                // Across to the window's text edge (464 of its 480).
                winui::etched_h(&p, o.x + 11.0, o.y + 108.0, 453.0);
                winui::checkbox_light_until(
                    ui,
                    o + vec2(11.0, 121.0),
                    &mut self.global_on,
                    "Limit all downloads together to",
                    true,
                    Some(o.x + 196.0),
                );
                let on = self.global_on;
                winui::number_field(
                    ui,
                    r(o, 196.0, 116.0, 60.0, 23.0),
                    &mut self.global_kb,
                    1,
                    9_999_999,
                    on,
                    winui::LIGHT_BG(),
                );
                let c = if on { black } else { winui::LIGHT_DISABLED() };
                // i18n: unit after an input box: kilobytes per second
                winui::text(
                    &p,
                    o.x + 264.0,
                    o.y + 131.0,
                    crate::i18n::t("KB/s"),
                    c,
                );
                winui::checkbox_light(
                    ui,
                    o + vec2(29.0, 143.0),
                    &mut self.only_active,
                    "Only while I'm using the computer",
                    on,
                );
            },
        );
    }

    /// The section's layout size: the window's client without its footer.
    pub fn size(&self) -> [f32; 2] {
        [SPEED_W, SPEED_BODY + self.note_extra]
    }

    /// What Save sets: the boxes read (a box that doesn't parse keeps its bounds, as OK did).
    pub fn choice(&self) -> SpeedChoice {
        SpeedChoice {
            kb: winui::number_in(&self.kb, 1, 9_999_999),
            on_startup: self.on_startup,
            global_on: self.global_on,
            global_kb: winui::number_in(&self.global_kb, 1, 9_999_999),
            only_active: self.only_active,
        }
    }

    /// Whether Save would change anything: the choice differs from the one it opened with.
    pub fn dirty(&self) -> bool {
        self.choice() != self.opened
    }
}

// ---- Paragraphs that grow their dialog -------------------------------------------------------

/// The height a dialog adds for its paragraph `key` (13 px a line beyond the lines its layout
/// planned), as the paragraph measured it last frame ([`grow_to`]): a long translation or name
/// moves what is under it down and the window grows, instead of running over the controls.
pub fn grow_extra(ctx: &egui::Context, key: &str) -> f32 {
    ctx.data(|d| d.get_temp::<f32>(egui::Id::unique(("grow", key))))
        .unwrap_or(0.0)
}

/// Records that dialog `key` needs `extra` px more than its layout planned ([`grow_extra`]):
/// for what grows by other steps than whole lines (a row of links that wraps).
pub fn grow_px(ctx: &egui::Context, key: &str, extra: f32) {
    let extra = extra.max(0.0).ceil();
    if extra != grow_extra(ctx, key) {
        ctx.data_mut(|d| d.insert_temp(egui::Id::unique(("grow", key)), extra));
        ctx.request_repaint();
    }
}

/// Records that paragraph `key` took `lines` lines where `planned` fit (see [`grow_extra`]); a
/// change draws again at once, at the new size.
pub fn grow_to(ctx: &egui::Context, key: &str, lines: usize, planned: usize) {
    let extra = lines.saturating_sub(planned) as f32 * 13.0;
    if extra != grow_extra(ctx, key) {
        ctx.data_mut(|d| d.insert_temp(egui::Id::unique(("grow", key)), extra));
        ctx.request_repaint();
    }
}

// ---- Message (light) --------------------------------------------------------------------------

/// A notice with OK, sized to its text (crate::i18n::t("Cannot find …")): one line when it
/// fits, wrapped and taller when it doesn't (a long path or reason is never cut off).
pub fn message(ctx: &egui::Context, id: &str, title: &str, text: &str) -> Outcome<()> {
    // Tahoma −11 averages about 5.5 px a character; the box is kept between the mockup's 340 and
    // 480 px.
    let width = (text.chars().count() as f32 * 5.6 + 40.0).clamp(340.0, 480.0);
    let extra = grow_extra(ctx, id);
    let body = 45.0 + extra;
    window(
        ctx,
        id,
        title,
        [width, body + winui::FOOTER_H],
        false,
        winui::LIGHT_BG(),
        |ui, o| {
            let p = ui.painter().clone();
            let lines = winui::paragraph(
                &p,
                o.x + winui::EDGE,
                o.y + 29.0,
                text,
                winui::LIGHT_TEXT(),
                o.x + width - winui::EDGE,
                crate::theme::metrics().line_paragraph,
            );
            grow_to(ui.ctx(), id, lines, 1);
            // The one centred footer (the mockup's generic notice): the band, then OK in its
            // middle, filled as the default.
            winui::footer(ui, o, width, body, &mut []);
            let w = winui::footer_button_width(&p, "OK", false);
            let top = body + 1.0 + ((winui::FOOTER_H - 1.0 - winui::CONTROL_H) / 2.0).floor();
            let ok = winui::button(
                ui,
                r(o, ((width - w) / 2.0).round(), top, w, winui::CONTROL_H),
                "OK",
                ButtonKind::Accent,
                false,
                None,
            )
            .clicked();
            // Enter and Escape close it (with a modifier held too), as before.
            let keys =
                ui.input(|i| i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Escape));
            if ok || keys {
                Outcome::Closed
            } else {
                Outcome::Open
            }
        },
    )
}

// ---- Download limit reached (light) ---------------------------------------------------------

/// "Show warning before stopping downloads" (Scheduler → Download limits): says the limit was
/// reached and when downloads go on. IDM's own wording is [unknown] (lab).
pub struct LimitNotice {
    lines: [String; 2],
}

impl LimitNotice {
    pub fn new(mb: u32, hours: u32, wait: std::time::Duration) -> Self {
        let at = crate::clock::now()
            + chrono::Duration::from_std(wait).unwrap_or_else(|_| chrono::Duration::zero());
        LimitNotice {
            lines: [
                crate::i18n::fmt(
                    crate::i18n::t(
                        "The download limit ({mb} MB every {hours} hours) has been reached.",
                    ),
                    &[
                        ("mb", &crate::i18n::integer(u64::from(mb))),
                        ("hours", &crate::i18n::integer(u64::from(hours))),
                    ],
                ),
                crate::i18n::fmt(
                    crate::i18n::t("Downloads stopped and will resume automatically at {time}."),
                    &[("time", &at.format("%-I:%M %p").to_string())],
                ),
            ],
        }
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<()> {
        const W: f32 = 440.0;
        const BODY: f32 = 66.0;
        window(
            ctx,
            "limit-notice",
            "Download limits",
            [W, BODY + winui::FOOTER_H],
            false,
            winui::LIGHT_BG(),
            |ui, o| {
                let p = ui.painter().clone();
                // The limit, then (muted) when downloads go on.
                for (i, line) in self.lines.iter().enumerate() {
                    winui::fit(
                        ui,
                        &p,
                        o.x + winui::EDGE,
                        o.y + 29.0 + 18.0 * i as f32,
                        line,
                        if i == 0 {
                            winui::LIGHT_TEXT()
                        } else {
                            winui::MUTED()
                        },
                        o.x + W - winui::EDGE,
                        ("notice-line", i),
                    );
                }
                // Enter and Escape close it (with a modifier held too), as before.
                let keys = ui
                    .input(|i| i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Escape));
                let ok = winui::footer(
                    ui,
                    o,
                    W,
                    BODY,
                    &mut [FooterItem::Button(FooterButton::new(
                        "OK",
                        ButtonKind::Default,
                    ))],
                )
                .is_some();
                if ok || keys {
                    Outcome::Closed
                } else {
                    Outcome::Open
                }
            },
        )
    }
}

// ---- Turn off computer countdown (light) ---------------------------------------------------

/// After a queue with "Turn off computer when done": a 30 s countdown that can be cancelled
/// (or skipped) before the computer shuts down, sleeps or hibernates. IDM's own prompt is
/// [unknown] (lab); turning a computer off unannounced is not acceptable.
pub struct TurnOffCountdown {
    mode: crate::queue::TurnOff,
    force: bool,
    deadline: std::time::Instant,
}

impl TurnOffCountdown {
    pub const SECONDS: u64 = 30;

    pub fn new(mode: crate::queue::TurnOff, force: bool) -> Self {
        TurnOffCountdown {
            mode,
            force,
            deadline: std::time::Instant::now() + std::time::Duration::from_secs(Self::SECONDS),
        }
    }

    /// `Done` when the time is up or "Turn off now" was pressed; `Closed` on Cancel.
    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<()> {
        use crate::queue::TurnOff;
        let left = self
            .deadline
            .saturating_duration_since(std::time::Instant::now());
        ctx.request_repaint_after(std::time::Duration::from_millis(250));
        // Whole sentences: the verb's form and place differ between languages.
        let sentence = match self.mode {
            TurnOff::ShutDown => crate::i18n::t("The computer will shut down in {n} seconds."),
            TurnOff::Sleep => crate::i18n::t("The computer will go to sleep in {n} seconds."),
            TurnOff::Hibernate => crate::i18n::t("The computer will hibernate in {n} seconds."),
        };
        // The mockup's layout: a power tile, the two lines beside it, the time left as a bar.
        const W: f32 = 400.0;
        const BODY: f32 = 92.0;
        question(
            ctx,
            "turn-off",
            "Grabbit",
            [W, BODY + winui::FOOTER_H],
            false,
            winui::LIGHT_BG(),
            |ui, o| {
                let p = ui.painter().clone();
                let e = winui::EDGE;
                let c = crate::theme::colors();
                winui::icon_tile(ui, r(o, e, 16.0, 40.0, 40.0), "gx-power", c.text, 8.0);
                let tx = o.x + e + 40.0 + 12.0;
                let right = o.x + W - e;
                winui::fit(
                    ui,
                    &p,
                    tx,
                    o.y + 31.0,
                    crate::i18n::t("The download queue is done."),
                    winui::LIGHT_TEXT(),
                    right,
                    "turn-off-done",
                );
                let line = crate::i18n::fmt(
                    sentence,
                    &[(
                        "n",
                        &crate::i18n::integer(left.as_secs() + u64::from(left.subsec_millis() > 0)),
                    )],
                );
                winui::fit(
                    ui,
                    &p,
                    tx,
                    o.y + 49.0,
                    &line,
                    winui::MUTED(),
                    right,
                    "turn-off-left",
                );
                let gone = 1.0 - left.as_secs_f32() / Self::SECONDS as f32;
                winui::progress_bar(
                    &p,
                    r(o, e, 70.0, W - 2.0 * e, 6.0),
                    Some(gone.clamp(0.0, 1.0)),
                    ui.input(|i| i.time),
                );
                // Cancel stays the default (Enter, Escape), as before: the mockup fills Turn
                // off now, but Enter must not look like it turns the computer off.
                let pressed = winui::footer(
                    ui,
                    o,
                    W,
                    BODY,
                    &mut [
                        FooterItem::Button(FooterButton::new("Turn off now", ButtonKind::Normal)),
                        FooterItem::Button(
                            FooterButton::new("Cancel", ButtonKind::Default)
                                .enter(true)
                                .escape(true),
                        ),
                    ],
                );
                let now = pressed == Some(0);
                if pressed == Some(1) {
                    Outcome::Closed
                } else if now || left.is_zero() {
                    Outcome::Done(())
                } else {
                    Outcome::Open
                }
            },
        )
    }

    /// Shut down, sleep or hibernate now.
    pub fn execute(&self) {
        use crate::queue::TurnOff;
        {
            use std::os::windows::process::CommandExt;
            let mut cmd = std::process::Command::new("shutdown");
            match self.mode {
                TurnOff::ShutDown => cmd.args(["/s", "/t", "0"]),
                TurnOff::Hibernate => cmd.arg("/h"),
                TurnOff::Sleep => {
                    if !crate::win32::sleep(self.force) {
                        // i18n: why the computer could not be put to sleep (fills {error})
                        tell_turn_off_failed(crate::i18n::t("Windows refused").to_owned());
                    }
                    return;
                }
            };
            // "Force processes to terminate": don't wait for programs that hold it up.
            if self.force {
                cmd.arg("/f");
            }
            // No console window flashing up (CREATE_NO_WINDOW).
            cmd.creation_flags(0x0800_0000);
            run_or_tell(cmd);
        }
    }
}

// ---- Confirm deletion of downloads (client 374 × 120, light) ----------------------------------

/// "Confirm deletion of downloads": Delete / Remove / Delete All Completed. Asks whether the
/// files go too (user, 2026-10-29: IDM's checkbox; for an unfinished download its data so far),
/// for one download or several. `Done((files, dont_show_again))` on Yes. The box is never
/// remembered (upstream #1563): unticked, or ticked by Shift+Delete for this once; ticked, the
/// window says how many finished files go with it.
pub struct ConfirmDelete {
    pub ids: Vec<u64>,
    /// The file name when there is one download.
    name: String,
    /// One download, not complete (IDM's wording).
    unfinished: bool,
    /// The files box ([`files_label`]: "Also move the file to the Recycle Bin", or "Also delete
    /// the file from disk" for unfinished data).
    pub files: bool,
    /// How many of the downloads are finished, torrents and galleries aside: their files go to
    /// the Recycle Bin when `files` is ticked.
    pub finished: u64,
    /// How many of the downloads are finished torrents: their files are deleted outright by
    /// the torrent engine when `files` is ticked (plan 12, DA1t), said in red.
    pub torrents: u64,
    /// How many running downloads of the selection stay (said under the box; plan 12a).
    pub kept: u64,
    dont_show: bool,
}

/// "1 running download is kept…": what Delete left out of a selection (plan 12a, E3), under
/// the question, or in a notice when it isn't asked.
pub fn kept_text(n: u64) -> String {
    crate::i18n::fmt(
        // i18n: Delete with running downloads among the selected ones: those stay in the list
        &crate::i18n::tn(
            n,
            "{n} running download is kept: stop it to delete it.",
            "{n} running downloads are kept: stop them to delete them.",
        ),
        &[("n", &crate::i18n::integer(n))],
    )
}

/// The Confirm deletion box's label for `n` downloads, `finished` of them finished: a finished
/// file goes to the Recycle Bin (plan 12a), other data is deleted outright, and the label says
/// which.
pub fn files_label(n: u64, finished: u64) -> String {
    let n_is = |s: &str| crate::i18n::fmt(s, &[("n", &crate::i18n::integer(n))]);
    match (n, finished) {
        (1, 0) => crate::i18n::t("Also delete the file from disk").to_owned(),
        // i18n: the Confirm deletion box for one finished download: its file goes to the Recycle Bin
        (1, _) => crate::i18n::t("Also move the file to the Recycle Bin").to_owned(),
        // i18n: never shown for a single file; none of them is finished
        (_, 0) => n_is(&crate::i18n::tn(
            n,
            "Also delete the {n} file from disk",
            "Also delete the {n} files from disk",
        )),
        // i18n: never shown for a single file; all of them are finished, their files go to the Recycle Bin
        _ if finished >= n => n_is(&crate::i18n::tn(
            n,
            "Also move the {n} file to the Recycle Bin",
            "Also move the {n} files to the Recycle Bin",
        )),
        // i18n: never shown for a single file; some are finished (their files go to the Recycle Bin), the others' data is deleted
        _ => n_is(&crate::i18n::tn(
            n,
            "Also delete the {n} file (finished ones go to the Recycle Bin)",
            "Also delete the {n} files (finished ones go to the Recycle Bin)",
        )),
    }
}

impl ConfirmDelete {
    /// `files`: the checkbox's first state (ticked only by Shift+Delete / Remove with files).
    pub fn new(ids: Vec<u64>, name: String, unfinished: bool, files: bool, finished: u64) -> Self {
        ConfirmDelete {
            ids,
            name,
            unfinished,
            files,
            finished,
            torrents: 0,
            kept: 0,
            dont_show: false,
        }
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<(bool, bool)> {
        let n = self.ids.len() as u64;
        let extra = grow_extra(ctx, "confirm-delete");
        // The finished files' line under the box, while it is ticked (upstream #1563).
        let warned = grow_extra(ctx, "confirm-delete-finished");
        // The mockup's layout: a delete tile, the question beside it, the files box, the
        // footer with "Don't show this dialog again" at its start.
        const W: f32 = 480.0;
        const BODY: f32 = 104.0;
        question(
            ctx,
            "confirm-delete",
            "Confirm deletion of downloads",
            [W, BODY + extra + warned + winui::FOOTER_H],
            false,
            winui::LIGHT_BG(),
            |ui, o| {
                let p = ui.painter().clone();
                let black = winui::LIGHT_TEXT();
                let e = winui::EDGE;
                winui::icon_tile(
                    ui,
                    r(o, e, 16.0, 40.0, 40.0),
                    "tb-delete",
                    crate::theme::colors().error,
                    8.0,
                );
                let text = if n == 1 && self.unfinished {
                    crate::i18n::t(
                        "The selected download is not complete. Are you sure you want to delete
it from Grabbit's list of downloads?",
                    )
                    .to_owned()
                } else if n == 1 {
                    // The whole name (two similar names must stay apart): the box grows.
                    let name = self.name.clone();
                    crate::i18n::fmt(
                        crate::i18n::t(
                            "Are you sure you want to delete \"{name}\" from Grabbit's list of downloads?",
                        ),
                        // A file name keeps its own direction (an Arabic one reads right to left).
                        &[("name", &crate::i18n::isolate(&name))],
                    )
                } else {
                    // Two or more (one download has its own sentences above); the singular form
                    // is for languages whose "one" form also counts 21, 31…
                    crate::i18n::fmt(
                        // i18n: never shown for a single download
                        &crate::i18n::tn(
                            n,
                            "Are you sure you want to delete {n} download from Grabbit's list of downloads?",
                            "Are you sure you want to delete these {n} downloads from Grabbit's list of downloads?",
                        ),
                        &[("n", &crate::i18n::integer(n))],
                    )
                };
                let lines = winui::paragraph(
                    &p,
                    o.x + e + 52.0,
                    o.y + 30.0,
                    &text,
                    black,
                    o.x + W - e,
                    crate::theme::metrics().line_paragraph,
                );
                grow_to(ui.ctx(), "confirm-delete", lines, 3);
                let o = o + vec2(0.0, extra);
                let files = files_label(n, self.finished);
                winui::checkbox_light(ui, o + vec2(e, 74.0), &mut self.files, &files, true);
                // Ticked, the finished downloads' files go too: said, so none is lost by
                // surprise (upstream #1563); under the box, beside its caption.
                let mut warn = if self.files && self.finished > 0 {
                    let text = crate::i18n::fmt(
                        // i18n: under "Also move the files to the Recycle Bin", while it is ticked: how many of the downloads being deleted are finished, whose complete files go to the Recycle Bin too
                        &crate::i18n::tn(
                            self.finished,
                            "This also moves {n} finished file to the Recycle Bin.",
                            "This also moves {n} finished files to the Recycle Bin.",
                        ),
                        &[("n", &crate::i18n::integer(self.finished))],
                    );
                    let lines = winui::paragraph(
                        &p,
                        o.x + e + 16.0,
                        o.y + 102.0,
                        &text,
                        crate::theme::colors().error_strong,
                        o.x + W - e,
                        crate::theme::metrics().line_paragraph,
                    );
                    lines as f32 * crate::theme::metrics().line_paragraph + 6.0
                } else {
                    0.0
                };
                // A finished torrent's files are deleted outright by its engine (DA1t): said in
                // red too, as upstream #1563 says every finished file that goes.
                if self.files && self.torrents > 0 {
                    let text = crate::i18n::fmt(
                        // i18n: under the delete box, while it is ticked: how many of the downloads being deleted are finished torrents, whose files are deleted from the disk (not moved to the Recycle Bin)
                        &crate::i18n::tn(
                            self.torrents,
                            "This also deletes {n} finished torrent's files.",
                            "This also deletes {n} finished torrents' files.",
                        ),
                        &[("n", &crate::i18n::integer(self.torrents))],
                    );
                    let lines = winui::paragraph(
                        &p,
                        o.x + e + 16.0,
                        o.y + 102.0 + warn,
                        &text,
                        crate::theme::colors().error_strong,
                        o.x + W - e,
                        crate::theme::metrics().line_paragraph,
                    );
                    warn += lines as f32 * crate::theme::metrics().line_paragraph + 6.0;
                }
                // The running downloads Delete leaves alone, said under it (plan 12a, E3).
                if self.kept > 0 {
                    let lines = winui::paragraph(
                        &p,
                        o.x + e + 16.0,
                        o.y + 102.0 + warn,
                        &kept_text(self.kept),
                        black,
                        o.x + W - e,
                        crate::theme::metrics().line_paragraph,
                    );
                    warn += lines as f32 * crate::theme::metrics().line_paragraph + 6.0;
                }
                grow_px(ui.ctx(), "confirm-delete-finished", warn);
                let o = o + vec2(0.0, warn);
                // Enter Yes, Escape No, as before; Tab: the files box, Yes, No, then "Don't
                // show this dialog again".
                let pressed = winui::footer(
                    ui,
                    o,
                    W,
                    BODY,
                    &mut [
                        FooterItem::Button(
                            FooterButton::new("Yes", ButtonKind::Danger).enter(true),
                        ),
                        FooterItem::Button(
                            FooterButton::new("No", ButtonKind::Normal).escape(true),
                        ),
                        FooterItem::Check(
                            "Don't show this dialog again",
                            &mut self.dont_show,
                            true,
                        ),
                    ],
                );
                if pressed == Some(1) {
                    Outcome::Closed
                } else if pressed == Some(0) {
                    Outcome::Done((self.files, self.dont_show))
                } else {
                    Outcome::Open
                }
            },
        )
    }
}

/// Minimize a window as its title bar's Minimize asks (`hwnd`: the window, once known): by the
/// system's own command, as the system's title bar sends it, so a window whose title bar is ours
/// animates down to the taskbar like any other (upstream issue 874). Not known yet: winit's.
pub fn minimize(ctx: &egui::Context, hwnd: Option<isize>) {
    match hwnd {
        Some(h) => crate::win32::minimize(h),
        None => ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true)),
    }
}

/// Select the file in Explorer. A file that is gone: its
/// folder, if that is still there.
/// Bring an open window to the front (and back from the taskbar): asked for again, it came
/// to nothing while it sat behind the main window.
pub fn raise(ctx: &egui::Context, viewport: ViewportId) {
    ctx.send_viewport_cmd_to(viewport, egui::ViewportCommand::Minimized(false));
    // Off-screen test runs never take the focus (main.rs `offscreen`), as the other paths here.
    if !crate::offscreen() {
        ctx.send_viewport_cmd_to(viewport, egui::ViewportCommand::Focus);
    }
}

/// A dialog's window ([`window`], [`question`]) by its id.
pub fn dialog_viewport(id: &str) -> ViewportId {
    ViewportId::from_hash_of(id)
}

/// Run a shut down / sleep command and say when it fails (hibernation off, a program
/// holding it up): it did nothing, silently.
fn run_or_tell(mut cmd: std::process::Command) {
    std::thread::spawn(move || match cmd.output() {
        Ok(out) if out.status.success() => {}
        Ok(out) => {
            let why = String::from_utf8_lossy(&out.stderr).trim().to_owned();
            tell_turn_off_failed(if why.is_empty() {
                out.status.to_string()
            } else {
                why
            });
        }
        Err(e) => tell_turn_off_failed(e.to_string()),
    });
}

fn tell_turn_off_failed(why: String) {
    tell(
        // i18n: title of the message when shutting down / sleep / hibernate failed
        crate::i18n::mark("Turn off computer"),
        crate::i18n::fmt(
            crate::i18n::t("The computer could not be turned off: {error}"),
            &[("error", &why)],
        ),
    );
}

/// Something that failed, to tell the user (the app shows it in its notice): from any window,
/// without a handle on the app.
static TOLD: std::sync::Mutex<Vec<(&'static str, String)>> = std::sync::Mutex::new(Vec::new());

/// Tell the user `text` under the window title `title` (English, marked; the text translated).
pub fn tell(title: &'static str, text: String) {
    TOLD.lock().unwrap().push((title, text));
}

/// What [`tell`] was given since the last call (the app shows it).
pub fn told() -> Vec<(&'static str, String)> {
    std::mem::take(&mut *TOLD.lock().unwrap())
}

/// Open a downloaded file with its program, or say why not (moved or deleted since, no
/// program for it): on a thread of its own, as the file may be on a drive slow to answer
/// (upstream issue 743). Returns at once.
pub fn open_file(path: &Path) {
    open_download(path, false);
}

/// [`open_file`] for a download: `moved_away`, its file was dragged out of Download complete to
/// a place MDM couldn't learn (upstream issue 869), which is said when it isn't there.
pub fn open_download(path: &Path, moved_away: bool) {
    let path = path.to_owned();
    crate::launch::spawn("open file", move || {
        open_download_now(&path, moved_away);
    });
}

/// What became of a file dragged out of Download complete (upstream issue 869), when the drop
/// target moved it (a copy or a link leaves it where it was: nothing to say).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DraggedOut {
    /// Moved there (the shell said where).
    Moved(PathBuf),
    /// Gone from its place, to somewhere MDM couldn't learn (a program that took it, the
    /// Recycle Bin).
    MovedAway,
}

/// Files dragged out and moved: (download, the path it was dragged from, what became of it).
static DRAGGED_OUT: Mutex<Vec<(u64, PathBuf, DraggedOut)>> = Mutex::new(Vec::new());

/// What [`DRAGGED_OUT`] was given since the last call (the app updates its downloads).
pub fn dragged_out() -> Vec<(u64, PathBuf, DraggedOut)> {
    std::mem::take(&mut *DRAGGED_OUT.lock().unwrap_or_else(|e| e.into_inner()))
}

/// Why a download's file isn't where MDM saved it, when it was dragged out of the Done window
/// to a place MDM couldn't learn (upstream issue 869).
fn moved_away_text(path: &Path) -> String {
    let name = crate::i18n::isolate(&path.file_name().unwrap_or_default().to_string_lossy());
    crate::i18n::fmt(
        crate::i18n::t(
            "{file} was moved elsewhere by dragging it out of the Done window, and Grabbit could not learn where. Look for it where you dropped it.",
        ),
        &[("file", &name)],
    )
}

/// [`moved_away_text`] as the Done window itself says it, under Saved to (board 14).
fn moved_away_here(path: &Path) -> String {
    let name = crate::i18n::isolate(&path.file_name().unwrap_or_default().to_string_lossy());
    crate::i18n::fmt(
        // i18n: the Done window, under Saved to: its file was dragged out of it to a place Grabbit can't see; {file} its name
        crate::i18n::t("{file} was dragged out of this window. Look for it where you dropped it."),
        &[("file", &name)],
    )
}

/// [`open_download`], waited for: true when the file was handed to the system. For a thread
/// other than the window's (Download complete asks it through `launch::Asked`: whether it
/// failed decides whether the box stays open).
pub fn open_download_now(path: &Path, moved_away: bool) -> bool {
    hand_over(path, moved_away, |p| {
        crate::win32::open_file_shell(p).map_err(|e| e.to_string())
    })
}

/// Hand the downloaded file `path` to `hand` (which opens it, or shows a chooser for it), or say
/// why not: moved or deleted since (dragged out of Download complete, when `moved_away`), or
/// `hand`'s error. True when it was handed over. Waits for `hand`, so it runs on a thread other
/// than the window's.
fn hand_over(
    path: &Path,
    moved_away: bool,
    hand: impl FnOnce(&Path) -> Result<(), String>,
) -> bool {
    let name = crate::i18n::isolate(&path.file_name().unwrap_or_default().to_string_lossy());
    let failed = if !path.exists() && moved_away {
        moved_away_text(path)
    } else if !path.exists() {
        crate::i18n::fmt(
            crate::i18n::t(
                "{file} is no longer where it was saved (moved or deleted). Redownload, in its right-click menu, gets it again.",
            ),
            &[("file", &name)],
        )
    } else if let Err(e) = hand(path) {
        crate::i18n::fmt(
            crate::i18n::t("{file} could not be opened: {error}"),
            &[("file", &name), ("error", &e)],
        )
    } else {
        return true;
    };
    // i18n: title of the message when a downloaded file can't be opened
    tell(crate::i18n::mark("Open"), failed);
    false
}

/// Show the file selected in the file manager (its folder, when the file is gone). Returns at
/// once: whether the file and its folder are there is looked at on a thread of its own, as a
/// sleeping hard disk, a USB drive or a network folder can take seconds to answer (#751: 8 s,
/// on the window's thread, froze it).
pub fn show_in_folder(path: &Path) {
    show_download_in_folder(path, false);
}

/// [`show_in_folder`] for a download: `moved_away`, its file was dragged out of Download
/// complete to a place MDM couldn't learn (upstream issue 869): when it isn't there, that is
/// said instead of opening the folder it left.
pub fn show_download_in_folder(path: &Path, moved_away: bool) {
    let path = path.to_owned();
    crate::launch::spawn("show in folder", move || {
        if moved_away && !path.exists() {
            // i18n: title of the message when the folder of a downloaded file can't be shown
            tell(crate::i18n::mark("Open folder"), moved_away_text(&path));
            return;
        }
        show_in_folder_now(&path)
    });
}

/// [`show_in_folder`], on the thread it runs on.
fn show_in_folder_now(path: &Path) {
    {
        use std::os::windows::process::CommandExt;
        if !path.exists() {
            match path.parent().filter(|d| d.is_dir()) {
                Some(dir) => crate::launch::open(dir),
                // i18n: title of the message when the folder of a downloaded file can't be shown
                None => tell(
                    crate::i18n::mark("Open folder"),
                    folder_gone_text(path.parent().unwrap_or(path)),
                ),
            }
            return;
        }
        // Another file manager set up to open folders (#446): Explorer's `/select` would start
        // Explorer anyway. The folder goes to the system, which runs that one; it can't be told
        // which file to select in a way every file manager reads.
        if let Some(opener) = crate::win32::folder_opener() {
            tracing::info!("show in folder: folders open with {opener}");
            if let Some(dir) = path.parent().filter(|d| d.is_dir()) {
                crate::launch::open(dir);
                return;
            }
        }
        // Explorer reads `/select,"C:\a b\c.mp4"` — quoted after the comma. Rust's own quoting
        // would wrap the whole argument ("/select,C:\a b\c.mp4"), which Explorer doesn't
        // understand: it opened its default folder for any path with a space (user report
        // 2026-10-29, a user folder with a space in its name). Windows paths can't contain a
        // quote.
        let _ = std::process::Command::new("explorer")
            .raw_arg(format!("/select,\"{}\"", path.display()))
            .spawn();
    }
}

/// "Open with": Windows' own chooser of programs for the downloaded file `path` ("How do you
/// want to open this file?", as Explorer shows it), or a message saying why not (moved or
/// deleted since; dragged out of Download complete to a place MDM couldn't learn, when
/// `moved_away`, upstream issue 869). Returns at once: the chooser is shown, and waited for, on a
/// thread of its own, as is the look at the file (upstream issues 720, 743).
pub fn open_download_with(path: &Path, moved_away: bool) {
    let path = path.to_owned();
    crate::launch::spawn("open with", move || {
        hand_over(&path, moved_away, |p| {
            crate::win32::open_with_dialog(p).map_err(|hr| {
                tracing::warn!("open with: SHOpenWithDialog failed, {hr:#010x}");
                std::io::Error::from_raw_os_error(hr).to_string()
            })
        });
    });
}

/// "Duplicate download link": the address is already in the list (Options → Downloads → "If a
/// duplicate download link is added: Show a dialog and ask what to do"). `Done` with the
/// choice, numbered as Options lists them (1 numbered name, 2 overwrite, 3 open or resume).
pub struct Duplicate {
    name: String,
    choice: usize,
}

impl Duplicate {
    pub fn new(name: String) -> Self {
        Duplicate { name, choice: 1 }
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<usize> {
        // The mockup's layout: the text, the name in bold, the choices 27 apart, the footer.
        const DUP_W: f32 = 560.0;
        const DUP_BODY: f32 = 157.0;
        question(
            ctx,
            "duplicate",
            "Duplicate download link",
            [DUP_W, DUP_BODY + winui::FOOTER_H],
            false,
            winui::LIGHT_BG(),
            |ui, o| {
                let p = ui.painter().clone();
                let ink = winui::LIGHT_TEXT();
                let right = DUP_W - winui::EDGE;
                winui::text(
                    &p,
                    o.x + winui::EDGE,
                    o.y + 29.0,
                    crate::i18n::t("This address is already in the list of downloads:"),
                    ink,
                );
                // The name in bold under it, cut with "..." (whole on hover).
                let name = crate::i18n::isolate(&self.name);
                let bold = winui::tahoma_bold();
                let shown = winui::ellipsize(&p, &bold, &name, right - winui::EDGE);
                let rect = winui::text_font(&p, bold, o.x + winui::EDGE, o.y + 49.0, &shown, ink);
                if shown != name {
                    winui::full_on_hover(ui, rect, "duplicate-name", &self.name);
                }
                let mut group = Vec::new();
                for (k, label) in crate::options::DUPLICATE.iter().enumerate().skip(1) {
                    let y = 70.0 + 27.0 * (k - 1) as f32;
                    let resp = winui::radio_light(
                        ui,
                        o + vec2(winui::EDGE, y),
                        self.choice == k,
                        label,
                        true,
                    );
                    if resp.clicked() {
                        self.choice = k;
                    }
                    group.push(resp);
                }
                if let Some(j) = winui::radio_keys(ui, &group) {
                    self.choice = j + 1;
                }
                // Enter OK, Escape Cancel, as before.
                match winui::footer(
                    ui,
                    o,
                    DUP_W,
                    DUP_BODY,
                    &mut [
                        FooterItem::Button(
                            FooterButton::new("OK", ButtonKind::Default).enter(true),
                        ),
                        FooterItem::Button(
                            FooterButton::new("Cancel", ButtonKind::Normal).escape(true),
                        ),
                    ],
                ) {
                    Some(1) => Outcome::Closed,
                    Some(_) => Outcome::Done(self.choice),
                    None => Outcome::Open,
                }
            },
        )
    }
}

/// The queue selection panel (Options → Downloads → "Show queue selection panel on pressing
/// Download Later" / "on closing batch download dialogs"): which queue the downloads join, and
/// whether it starts now. `Done((queue, start))`; Cancel leaves them in the list, in no queue.
pub struct QueuePick {
    names: Vec<String>,
    chosen: usize,
    start: bool,
}

impl QueuePick {
    pub fn new(names: Vec<String>) -> Self {
        QueuePick {
            names,
            chosen: 0,
            start: false,
        }
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<(usize, bool)> {
        // The mockup's layout: a label column, the footer.
        const W: f32 = 380.0;
        const BODY: f32 = 92.0;
        window(
            ctx,
            "queue-pick",
            "Download later",
            [W, BODY + winui::FOOTER_H],
            false,
            winui::LIGHT_BG(),
            |ui, o| {
                let p = ui.painter().clone();
                let fx = winui::form(&p, winui::EDGE, &["Add to queue:"], false);
                winui::form_label(
                    &p,
                    o,
                    winui::EDGE,
                    16.0,
                    winui::CONTROL_H,
                    "Add to queue:",
                    true,
                );
                let names: Vec<&str> = self.names.iter().map(String::as_str).collect();
                if let Some(i) = winui::combo_light(
                    ui,
                    r(o, fx, 16.0, W - winui::EDGE - fx, winui::CONTROL_H),
                    &names,
                    self.chosen,
                    true,
                    "queue-pick",
                ) {
                    self.chosen = i;
                }
                winui::checkbox_light(
                    ui,
                    o + vec2(fx, 59.0),
                    &mut self.start,
                    "Start the queue now",
                    true,
                );
                // Enter OK, Escape Cancel, as before.
                match winui::footer(
                    ui,
                    o,
                    W,
                    BODY,
                    &mut [
                        FooterItem::Button(
                            FooterButton::new("OK", ButtonKind::Default).enter(true),
                        ),
                        FooterItem::Button(
                            FooterButton::new("Cancel", ButtonKind::Normal).escape(true),
                        ),
                    ],
                ) {
                    Some(1) => Outcome::Closed,
                    Some(_) => Outcome::Done((self.chosen, self.start)),
                    None => Outcome::Open,
                }
            },
        )
    }
}

/// A question with Yes / No (deleting a queue…). `Done` on Yes.
pub struct Confirm {
    title: &'static str,
    text: String,
    /// The icon tile before the question (Redownload's `gx-refresh`), where the mockup has one.
    icon: Option<&'static str>,
    /// Its own answers instead of Yes and No: (the one that does it, the one that doesn't);
    /// the one that doesn't is then the default, Enter and Escape alike, and comes first (the
    /// list's can't-resume question: Keep downloading, Stop anyway).
    answers: Option<(&'static str, &'static str)>,
}

impl Confirm {
    pub fn new(title: &'static str, text: String) -> Self {
        Confirm {
            title,
            text,
            icon: None,
            answers: None,
        }
    }

    /// With `yes` (`Done`) and `no` (closed, the default) as its buttons.
    pub fn answers(self, yes: &'static str, no: &'static str) -> Self {
        Confirm {
            answers: Some((yes, no)),
            ..self
        }
    }

    /// With Graphite's `need` on a 40-point tile before the question.
    pub fn icon(self, need: &'static str) -> Self {
        Confirm {
            icon: Some(need),
            ..self
        }
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<()> {
        let text = self.text.clone();
        let key = format!("confirm-{}", self.title);
        let extra = grow_extra(ctx, &key);
        // The mockup's layout: the tile (if any), the question beside it, the footer.
        const W: f32 = 480.0;
        const BODY: f32 = 72.0;
        let icon = self.icon;
        let answers = self.answers;
        question(
            ctx,
            &key,
            self.title,
            [W, BODY + extra + winui::FOOTER_H],
            false,
            winui::BG(),
            |ui, o| {
                let p = ui.painter().clone();
                let e = winui::EDGE;
                let x = match icon {
                    Some(need) => {
                        winui::icon_tile(
                            ui,
                            r(o, e, 16.0, 40.0, 40.0),
                            need,
                            crate::theme::colors().text,
                            8.0,
                        );
                        e + 52.0
                    }
                    None => e,
                };
                let lines = winui::paragraph(
                    &p,
                    o.x + x,
                    o.y + 30.0,
                    &text,
                    winui::TEXT(),
                    o.x + W - e,
                    crate::theme::metrics().line_paragraph,
                );
                grow_to(ui.ctx(), &key, lines, 3);
                let o = o + vec2(0.0, extra);
                // Enter Yes, Escape No, as before; with its own answers, the one that doesn't
                // first, Enter and Escape both.
                let (yes, no) = match answers {
                    None => (0, 1),
                    Some(_) => (1, 0),
                };
                let mut buttons = match answers {
                    None => [
                        FooterItem::Button(
                            FooterButton::new("Yes", ButtonKind::Default).enter(true),
                        ),
                        FooterItem::Button(
                            FooterButton::new("No", ButtonKind::Normal).escape(true),
                        ),
                    ],
                    Some((y, n)) => [
                        FooterItem::Button(
                            FooterButton::new(n, ButtonKind::Default)
                                .enter(true)
                                .escape(true),
                        ),
                        FooterItem::Button(FooterButton::new(y, ButtonKind::Normal)),
                    ],
                };
                let pressed = winui::footer(ui, o, W, BODY, &mut buttons);
                if pressed == Some(no) {
                    Outcome::Closed
                } else if pressed == Some(yes) {
                    Outcome::Done(())
                } else {
                    Outcome::Open
                }
            },
        )
    }
}

/// Delete category (#93): what happens to its downloads is asked each time. Moving them to
/// General is the default; or they leave the list (a running one can't, so it moves). Files on
/// disk stay either way.
pub struct DeleteCategory {
    pub category: crate::model::Category,
    /// Remove its downloads from the list (else: move them to General).
    remove: bool,
}

impl DeleteCategory {
    pub fn new(category: crate::model::Category) -> Self {
        DeleteCategory {
            category,
            remove: false,
        }
    }

    /// Opened with the second choice made (`/show category-remove:<name>`, the checks').
    pub fn removing(mut self) -> Self {
        self.remove = true;
        self
    }

    /// Done(remove): Delete was pressed; `remove` is the second choice.
    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<bool> {
        let key = "delete-category";
        let extra = grow_extra(ctx, key);
        let text = crate::i18n::fmt(
            crate::i18n::t("Delete the category \"{category}\"? Its files stay where they are."),
            &[("category", &crate::i18n::isolate(&self.category.shown()))],
        );
        // The mockup's layout: the question, the two choices 27 apart, the footer.
        const W: f32 = 520.0;
        const BODY: f32 = 119.0;
        question(
            ctx,
            key,
            "Delete category",
            [W, BODY + extra + winui::FOOTER_H],
            false,
            winui::LIGHT_BG(),
            |ui, o| {
                let p = ui.painter().clone();
                let e = winui::EDGE;
                let lines = winui::paragraph(
                    &p,
                    o.x + e,
                    o.y + 30.0,
                    &text,
                    winui::LIGHT_TEXT(),
                    o.x + W - e,
                    crate::theme::metrics().line_paragraph,
                );
                grow_to(ui.ctx(), key, lines, 2);
                let o = o + vec2(0.0, extra);
                // i18n: choice in Delete category: what happens to the category's downloads
                let to_general = crate::i18n::mark("Move its downloads to General");
                let off_list = crate::i18n::mark(
                    // i18n: choice in Delete category: its downloads leave the list (not their files; running ones move to General)
                    "Remove its downloads from the list (running ones move to General)",
                );
                if winui::radio_light(ui, o + vec2(e, 58.0), !self.remove, to_general, true)
                    .clicked()
                {
                    self.remove = false;
                }
                if winui::radio_light(ui, o + vec2(e, 85.0), self.remove, off_list, true).clicked()
                {
                    self.remove = true;
                }
                // Enter deletes, Escape cancels, as before.
                let pressed = winui::footer(
                    ui,
                    o,
                    W,
                    BODY,
                    &mut [
                        // i18n: button: deletes the category
                        FooterItem::Button(
                            FooterButton::new("Yes", ButtonKind::Danger).enter(true),
                        ),
                        FooterItem::Button(
                            FooterButton::new("No", ButtonKind::Normal).escape(true),
                        ),
                    ],
                );
                if pressed == Some(1) {
                    Outcome::Closed
                } else if pressed == Some(0) {
                    Outcome::Done(self.remove)
                } else {
                    Outcome::Open
                }
            },
        )
    }
}

/// "This folder does not exist … Do you want to create it?" — asked when a download is about to
/// be added to a folder that isn't there (Windows' question, Yes / No). Yes creates it.
pub struct CreateFolder {
    folder: PathBuf,
    error: Option<String>,
    /// Yes was pressed: the folder is made off the window's thread (#743), its answer to come.
    making: Option<crate::launch::Asked<PathBuf, Result<(), String>>>,
    /// Opened alone for a screenshot (`/show create-folder`): Yes makes nothing, it closes.
    look_only: bool,
}

impl CreateFolder {
    pub fn new(folder: PathBuf) -> Self {
        CreateFolder {
            folder,
            error: None,
            making: None,
            look_only: false,
        }
    }

    /// The question about `folder` with no folder made by Yes (`/show create-folder`).
    pub fn sample(folder: PathBuf) -> Self {
        CreateFolder {
            look_only: true,
            ..Self::new(folder)
        }
    }

    /// `Done` once the folder exists (created on Yes); `Closed` on No, Escape or the close box.
    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<()> {
        let folder = self.folder.display().to_string();
        // The mockup's layout: the folder in bold between the two lines, the footer.
        const W: f32 = 420.0;
        const BODY: f32 = 99.0;
        question(
            ctx,
            "create-folder",
            "Create folder",
            [W, BODY + winui::FOOTER_H],
            false,
            winui::BG(),
            |ui, o| {
                let p = ui.painter().clone();
                let ink = winui::TEXT();
                let (x, right) = (o.x + winui::EDGE, o.x + W - winui::EDGE);
                winui::text(
                    &p,
                    x,
                    o.y + 29.0,
                    crate::i18n::t("This folder does not exist:"),
                    ink,
                );
                let bold = winui::tahoma_bold();
                // Cut in its middle: its end is the folder this makes.
                let shown = winui::ellipsize_middle(&p, &bold, &folder, right - x);
                let rect = winui::text_font(&p, bold, x, o.y + 47.0, &shown, ink);
                if shown != folder {
                    winui::full_on_hover(ui, rect, "create-folder-path", &folder);
                }
                winui::text(
                    &p,
                    x,
                    o.y + 65.0,
                    crate::i18n::t("Do you want to create it?"),
                    ink,
                );
                if let Some(e) = &self.error {
                    let (rect, cut) = winui::text_fit(&p, x, o.y + 83.0, e, winui::ERROR(), right);
                    if cut {
                        winui::full_on_hover(ui, rect, "create-folder-error", e);
                    }
                }
                // Enter Yes, Escape No, as before.
                let pressed = winui::footer(
                    ui,
                    o,
                    W,
                    BODY,
                    &mut [
                        FooterItem::Button(
                            FooterButton::new("Yes", ButtonKind::Default).enter(true),
                        ),
                        FooterItem::Button(
                            FooterButton::new("No", ButtonKind::Normal).escape(true),
                        ),
                    ],
                );
                let (yes, no) = (pressed == Some(0), pressed == Some(1));
                // Made beside the window (#743): a drive slow to answer doesn't hold it.
                let made = self.making.as_ref().and_then(|m| m.answer(&self.folder));
                if made.is_some() {
                    self.making = None;
                }
                if let Some(Err(e)) = &made {
                    self.error = Some(crate::i18n::fmt(
                        crate::i18n::t("The folder could not be created: {error}"),
                        &[("error", e)],
                    ));
                }
                if no || (yes && self.look_only) {
                    Outcome::Closed
                } else if made == Some(Ok(())) {
                    Outcome::Done(())
                } else {
                    if yes && self.making.is_none() {
                        let making = crate::launch::Asked::default();
                        let _ = making.get(
                            &self.folder,
                            std::time::Duration::MAX,
                            std::time::Duration::ZERO,
                            Some(ui.ctx()),
                            |f| std::fs::create_dir_all(f).map_err(|e| e.to_string()),
                        );
                        self.making = Some(making);
                    }
                    Outcome::Open
                }
            },
        )
    }
}

/// "Some of the torrent's files are already in this folder … Use them?" — asked before a torrent
/// is added where files of its names exist (#40: librqbit writes into a file that is there, so
/// an unrelated file of the same name would be overwritten). Yes keeps them for the torrent:
/// what matches it is kept, the rest replaced (how data from elsewhere is resumed or shared).
pub struct ExistingFiles {
    /// The first file found (its full path), and how many in all.
    first: String,
    count: usize,
}

impl ExistingFiles {
    pub fn new(found: &[PathBuf]) -> Self {
        ExistingFiles {
            first: found
                .first()
                .map(|p| p.display().to_string())
                .unwrap_or_default(),
            count: found.len(),
        }
    }

    /// `Done` on Yes; `Closed` on No, Escape or the close box.
    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<()> {
        let first = crate::i18n::ltr(&self.first);
        // On its own line under the path, so a long path never cuts it off.
        let more = (self.count > 1).then(|| {
            // i18n: "files already there" question, under the first path: {n} = how many more
            crate::i18n::tn(
                (self.count - 1) as u64,
                "and {n} other file",
                "and {n} other files",
            )
        });
        // The mockup's width; the footer where the old button row was.
        const W: f32 = 520.0;
        const BODY: f32 = 166.0;
        question(
            ctx,
            "existing-files",
            "Files already there",
            [W, BODY + winui::FOOTER_H],
            false,
            winui::BG(),
            |ui, o| {
                let p = ui.painter().clone();
                let ink = winui::TEXT();
                let (left, right) = (o.x + winui::EDGE, o.x + W - winui::EDGE);
                let lines = winui::paragraph(
                    &p,
                    left,
                    o.y + 21.0,
                    crate::i18n::t("Some of the torrent's files are already in this folder:"),
                    ink,
                    right,
                    18.0,
                );
                let path_y = o.y + 21.0 + lines as f32 * 18.0;
                crate::fileicons::paint_at(
                    ui,
                    &p,
                    crate::fileicons::Kind::File(&self.first),
                    egui::pos2(left, path_y - 12.0),
                    16.0,
                );
                let (rect, cut) = winui::text_fit(
                    &p,
                    left + crate::fileicons::INDENT,
                    path_y,
                    &first,
                    ink,
                    right,
                );
                if cut {
                    winui::full_on_hover(ui, rect, "existing-files-path", &first);
                }
                let mut ask_y = path_y + 24.0;
                if let Some(more) = &more {
                    winui::text(&p, left, path_y + 18.0, more, winui::MUTED());
                    ask_y += 18.0;
                }
                // The two sentences wrap (translations run longer), above the buttons.
                let asked = winui::paragraph(
                    &p,
                    left,
                    ask_y,
                    crate::i18n::t(
                        "Use them for this torrent? What matches it is kept, the rest replaced.",
                    ),
                    ink,
                    right,
                    18.0,
                );
                winui::paragraph(
                    &p,
                    left,
                    ask_y + asked as f32 * 18.0,
                    crate::i18n::t("No goes back, to choose another folder."),
                    winui::MUTED(),
                    right,
                    18.0,
                );
                // No is the default: a file the user didn't mean to give up stays as it is.
                // Enter and Escape both answer No, as before. "No, Yes" as the other
                // questions read (plan 12b, C1): No isn't moved last, and Tab goes as drawn.
                existing_files_answer(winui::footer(
                    ui,
                    o,
                    W,
                    BODY,
                    &mut [
                        FooterItem::Button(
                            FooterButton::new("No", ButtonKind::Default)
                                .not_primary()
                                .enter(true)
                                .escape(true),
                        ),
                        FooterItem::Button(FooterButton::new("Yes", ButtonKind::Normal)),
                    ],
                ))
            },
        )
    }
}

/// Files already there's answer by the footer item pressed: 1 is Yes (use them: `Done`); 0 is
/// No, which Enter and Escape press too (`Closed`); None stays open.
fn existing_files_answer(pressed: Option<usize>) -> Outcome<()> {
    match pressed {
        Some(1) => Outcome::Done(()),
        Some(_) => Outcome::Closed,
        None => Outcome::Open,
    }
}

/// A dialog's "start" (`T`) held while what it would start into is looked at on the disk, off
/// the window's thread (#743: a sleeping hard disk, a USB drive or a network folder can take
/// seconds to answer, and the window waited for it; the dialog stays as it is meanwhile), then
/// while a question about it (`Q`) is up. Lives in the dialog, across frames.
pub struct Gate<T, A, Q> {
    held: Option<T>,
    /// Where it was looked at, and the answer (`A`) to come.
    look: Option<(PathBuf, crate::launch::Asked<PathBuf, A>)>,
    question: Option<Q>,
}

/// [`ensure_folder`]'s: whether the folder is there; Create folder.
pub type FolderGate<T> = Gate<T, bool, CreateFolder>;

/// [`ensure_files_free`]'s: the torrent's files found there; Existing files.
pub type FilesGate<T> = Gate<T, Vec<PathBuf>, ExistingFiles>;

impl<T, A, Q> Default for Gate<T, A, Q> {
    fn default() -> Self {
        Gate {
            held: None,
            look: None,
            question: None,
        }
    }
}

impl<T, A: Clone + PartialEq + Send + 'static, Q> Gate<T, A, Q> {
    /// The dialog's "start", let go: the gate starts over.
    fn release(&mut self) -> Outcome<T> {
        let held = self.held.take();
        *self = Gate::default();
        held.map_or(Outcome::Open, Outcome::Done)
    }

    /// `out` held until `at` has been looked at with `look` (made only when asked; it runs on
    /// a thread of its own) and the question `ask` makes of the answer (None: nothing to ask)
    /// was answered Yes by `show`. No goes back to the dialog.
    fn pass<L: FnOnce(&PathBuf) -> A + Send + 'static>(
        &mut self,
        ctx: &egui::Context,
        out: Outcome<T>,
        at: &Path,
        look: impl FnOnce() -> L,
        ask: impl FnOnce(A) -> Option<Q>,
        show: impl FnOnce(&mut Q, &egui::Context) -> Outcome<()>,
    ) -> Outcome<T> {
        match out {
            Outcome::Closed => {
                *self = Gate::default();
                return Outcome::Closed;
            }
            Outcome::Done(v) if self.held.is_none() => self.held = Some(v),
            // While it is looked at, or the question is up, the dialog's own "start" waits.
            _ => {}
        }
        if self.held.is_none() {
            return Outcome::Open;
        }
        if self.question.is_none() {
            // Asked once for each place (the dialog's folder may change meanwhile); never waited.
            if self.look.as_ref().is_none_or(|(p, _)| p != at) {
                let asked = crate::launch::Asked::default();
                let _ = asked.get(
                    &at.to_owned(),
                    std::time::Duration::MAX,
                    std::time::Duration::ZERO,
                    Some(ctx),
                    look(),
                );
                self.look = Some((at.to_owned(), asked));
            }
            let found = self.look.as_ref().and_then(|(p, a)| a.answer(p));
            match found.map(ask) {
                None => return Outcome::Open,
                Some(None) => return self.release(),
                Some(question) => self.question = question,
            }
        }
        let Some(question) = self.question.as_mut() else {
            return Outcome::Open;
        };
        match show(question, ctx) {
            Outcome::Open => Outcome::Open,
            Outcome::Closed => {
                *self = Gate::default();
                Outcome::Open
            }
            Outcome::Done(()) => self.release(),
        }
    }
}

/// Holds a dialog's "start" (`out`) while files the torrent would write into already exist in
/// `folder` (looked for when the dialog says start, off the window's thread, by what `found`
/// makes): asks [`ExistingFiles`] and keeps the result meanwhile; No goes back to the dialog.
/// `gate` lives in the dialog, across frames.
pub fn ensure_files_free<T, F: FnOnce() -> Vec<PathBuf> + Send + 'static>(
    ctx: &egui::Context,
    gate: &mut FilesGate<T>,
    out: Outcome<T>,
    folder: &Path,
    found: impl FnOnce() -> F,
) -> Outcome<T> {
    gate.pass(
        ctx,
        out,
        folder,
        || {
            let found = found();
            move |_: &PathBuf| found()
        },
        |found| (!found.is_empty()).then(|| ExistingFiles::new(&found)),
        ExistingFiles::show,
    )
}

/// Holds a dialog's "start" (`out`) until `folder` exists: looked at off the window's thread,
/// and when it is missing, asks to create it ([`CreateFolder`]); No goes back to the dialog.
/// `gate` lives in the dialog, across frames.
pub fn ensure_folder<T>(
    ctx: &egui::Context,
    gate: &mut FolderGate<T>,
    out: Outcome<T>,
    folder: &Path,
) -> Outcome<T> {
    ensure_folder_with(ctx, gate, out, folder, |f| f.is_dir())
}

/// [`ensure_folder`], the folder looked at with `is_dir` (a test's).
fn ensure_folder_with<T>(
    ctx: &egui::Context,
    gate: &mut FolderGate<T>,
    out: Outcome<T>,
    folder: &Path,
    is_dir: impl FnOnce(&Path) -> bool + Send + 'static,
) -> Outcome<T> {
    gate.pass(
        ctx,
        out,
        folder,
        || move |f: &PathBuf| f.as_os_str().is_empty() || is_dir(f.as_path()),
        |there| (!there).then(|| CreateFolder::new(folder.to_owned())),
        CreateFolder::show,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const MB: u64 = 1_000_000;

    fn files(sizes: &[(&str, u64)]) -> Vec<(PathBuf, u64)> {
        sizes
            .iter()
            .map(|(n, s)| (PathBuf::from(r"C:\Demo\Folder").join(n), *s))
            .collect()
    }

    /// Plan 13a: a main file is the largest, at least half the total and 4 times the second.
    #[test]
    fn the_main_file_is_the_one_a_download_is_mostly_made_of() {
        // One big file and small extras.
        let movie = files(&[
            ("cover.jpg", MB / 10),
            ("film.mp4", 734 * MB),
            ("a.srt", 80_000),
        ]);
        assert_eq!(main_file(&movie), Some(&movie[1].0));
        // An album of equal files.
        let album = files(&[
            ("1.flac", 30 * MB),
            ("2.flac", 30 * MB),
            ("3.flac", 30 * MB),
        ]);
        assert_eq!(main_file(&album), None);
        // A 60 MB + 50 MB pair: not 4 times.
        let pair = files(&[("a.bin", 60 * MB), ("b.bin", 50 * MB)]);
        assert_eq!(main_file(&pair), None);
        // One file.
        let one = files(&[("only.iso", 5 * MB)]);
        assert_eq!(main_file(&one), Some(&one[0].0));
        // Largest but under half the total (many small ones besides).
        let mut many = files(&[("big.bin", 40 * MB)]);
        many.extend(files(&[
            ("s1", 9 * MB),
            ("s2", 9 * MB),
            ("s3", 9 * MB),
            ("s4", 9 * MB),
        ]));
        many.extend(files(&[("s5", 9 * MB)]));
        assert_eq!(main_file(&many), None);
        assert_eq!(main_file(&[]), None);
    }

    /// Audit 13a r3: the Open menu's opener, as the app's other openers behave.
    #[test]
    fn the_open_menus_opener_toggles_by_pointer_and_opens_by_keys_once() {
        // A click opens it (closed, or opened another way); the click whose press closed it
        // leaves it closed.
        assert_eq!(opener_press(false, true, false), Some(false));
        assert_eq!(opener_press(true, true, true), None);
        assert_eq!(opener_press(false, true, true), None);
        // Keys open it, highlighted, only while closed: an open menu's Enter and Space choose.
        assert_eq!(opener_press(false, false, false), Some(true));
        assert_eq!(opener_press(true, false, false), None);
    }

    /// Plan 13d (boards 5, 7, 13, 14): the Done window's footer. One filled button, the one
    /// Enter presses; Open | ▾ and Open file | ▾ joined; Close takes no Enter.
    #[test]
    fn the_done_windows_footer_follows_its_three_cases() {
        let labels = |row: &[DonePart]| row.iter().map(|b| b.label).collect::<Vec<_>>();
        let filled = |row: &[DonePart]| {
            row.iter()
                .filter(|b| b.kind == ButtonKind::Accent)
                .map(|b| b.act)
                .collect::<Vec<_>>()
        };
        let entered = |row: &[DonePart]| {
            row.iter()
                .filter(|b| b.enter)
                .map(|b| b.act)
                .collect::<Vec<_>>()
        };
        // A main file (or one file): Open | ▾ filled, Open folder, Close.
        let row = done_footer(true, true, true);
        assert_eq!(labels(&row), ["Open", "", "Open folder", "Close"]);
        assert!(row[1].joined && !row[2].joined && !row[0].joined);
        assert_eq!(row[1].act, DoneAct::Menu);
        assert_eq!(filled(&row), [DoneAct::Open, DoneAct::Menu]);
        assert_eq!(entered(&row), [DoneAct::Open]);
        // The file gone (board 14): Open greyed, Open folder filled and Enter's.
        let row = done_footer(true, false, true);
        assert_eq!(labels(&row), ["Open", "Open folder", "Close"], "no arrow");
        assert_eq!(row[0].kind, ButtonKind::Disabled);
        assert_eq!(filled(&row), [DoneAct::Folder]);
        assert_eq!(entered(&row), [DoneAct::Folder]);
        // No main file (board 7): Open folder filled, Open file | ▾, Close.
        let row = done_footer(false, true, true);
        assert_eq!(labels(&row), ["Open folder", "Open file", "", "Close"]);
        assert!(row[2].joined && !row[1].joined);
        assert_eq!(row[1].act, DoneAct::Menu);
        assert_eq!(filled(&row), [DoneAct::Folder]);
        assert_eq!(entered(&row), [DoneAct::Folder]);
        // Its files not known: nothing to choose from.
        let row = done_footer(false, true, false);
        assert_eq!(row[1].kind, ButtonKind::Disabled);
        // Alt+O and Alt+F; the ▾ named for screen readers.
        for row in [
            done_footer(true, true, true),
            done_footer(false, true, true),
        ] {
            let letter = |act| {
                row.iter()
                    .find(|b| b.act == act && !b.label.is_empty())
                    .and_then(|b| b.mnemonic.map(|m| b.label.chars().nth(m)))
            };
            assert_eq!(letter(DoneAct::Folder), Some(Some('f')));
            assert!(row.iter().all(|b| !b.label.is_empty() || !b.tip.is_empty()));
            assert!(row.iter().all(|b| b.act != DoneAct::Close || !b.enter));
        }
        assert_eq!(done_footer(true, true, true)[0].mnemonic, Some(0));
        assert_eq!(done_footer(false, true, true)[1].mnemonic, Some(0));
    }

    /// Plan 13a: a folder download's Open opens its main file and Open folder selects it inside
    /// the folder; without one Open folder opens the folder itself, never its parent; a file
    /// alone is selected in its folder.
    #[test]
    fn open_and_open_folder_target_a_folder_downloads_files() {
        let folder = PathBuf::from(r"C:\Demo\Folder");
        let movie = files(&[("cover.jpg", MB / 10), ("film.mp4", 734 * MB)]);
        let (main, act) = done_targets(&folder, Some(&movie));
        assert_eq!(main.as_ref(), Some(&folder.join("film.mp4")));
        assert_eq!(act, FolderAct::Select(folder.join("film.mp4")));
        let album = files(&[("1.flac", 30 * MB), ("2.flac", 30 * MB)]);
        assert_eq!(
            done_targets(&folder, Some(&album)),
            (None, FolderAct::Open(folder.clone()))
        );
        // Files not known (a gallery): the folder itself.
        assert_eq!(
            done_targets(&folder, Some(&[])),
            (None, FolderAct::Open(folder.clone()))
        );
        let file = PathBuf::from(r"C:\Demo\only.iso");
        assert_eq!(
            done_targets(&file, None),
            (Some(file.clone()), FolderAct::Select(file.clone()))
        );
    }

    /// The box's look (`Complete::new`), waited for.
    fn looked(c: &mut Complete) {
        let start = std::time::Instant::now();
        while !c.take_look() {
            assert!(
                start.elapsed() < std::time::Duration::from_secs(10),
                "no look"
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(c.looking.is_none());
    }

    /// Plan 13 audit: the box looks off its thread, once made, whether its file is there: a
    /// file gone says why and greys Open before Open is pressed (board 14); a folder's files
    /// come with the look; a folder gone with its parent makes Open folder say so.
    #[test]
    fn the_done_window_knows_a_file_is_gone_from_the_start() {
        let dir = tempfile::tempdir().unwrap();
        let gone = dir.path().join("gone.zip");
        let mut c = Complete::new(1, gone, 3, Vec::new(), false, || None);
        looked(&mut c);
        assert!(c.gone.as_deref().is_some_and(|g| g.contains("gone.zip")));
        assert!(!c.folder_gone, "its folder is there");

        let album = dir.path().join("Album");
        std::fs::create_dir(&album).unwrap();
        std::fs::write(album.join("film.mp4"), [0u8; 64]).unwrap();
        let listed = vec![(album.join("film.mp4"), 64), (album.join("a.srt"), 1)];
        let mut c = Complete::new(2, album.clone(), 65, Vec::new(), false, move || {
            Some(listed)
        });
        looked(&mut c);
        assert_eq!(c.gone, None);
        assert!(c.opens.folder && !c.folder_gone);
        assert_eq!(c.opens.main, Some(album.join("film.mp4")));
        assert_eq!(c.opens.largest.len(), 2);

        let lost = dir.path().join("no").join("such").join("f.zip");
        let mut c = Complete::new(3, lost, 1, Vec::new(), false, || None);
        looked(&mut c);
        assert!(c.gone.is_some() && c.folder_gone);
    }

    /// Plan 13 audit: a download dragged out and moved, its box follows: the main file, Open
    /// folder's target, the menu's files; what was gone is forgotten. A look that comes after
    /// the move goes with it too.
    #[test]
    fn the_done_window_follows_its_download_moved() {
        let from = PathBuf::from(r"C:\Demo\Folder");
        let to = PathBuf::from(r"C:\Elsewhere\Folder");
        let mut c = Complete::new(1, from.clone(), 0, Vec::new(), true, || None);
        c.looking = None;
        c.set_files(Some(files(&[
            ("cover.jpg", MB / 10),
            ("film.mp4", 734 * MB),
        ])));
        c.gone = Some("gone".into());
        c.moved_to(to.clone());
        assert_eq!(c.path, to);
        assert_eq!(c.opens.main, Some(to.join("film.mp4")));
        assert_eq!(c.folder_act, FolderAct::Select(to.join("film.mp4")));
        assert!(c.opens.largest.iter().all(|(f, _)| f.starts_with(&to)));
        assert!(!c.moved_away && c.gone.is_none());

        let file = from.join("a.zip");
        let mut c = Complete::new(2, file, 1, Vec::new(), false, || None);
        c.looking = None;
        c.moved_to(to.join("b.zip"));
        assert_eq!(c.opens.main, Some(to.join("b.zip")));
        assert_eq!(c.folder_act, FolderAct::Select(to.join("b.zip")));

        let listed = files(&[("film.mp4", 734 * MB), ("a.srt", 1)]);
        let mut c = Complete::new(3, from, 0, Vec::new(), false, move || Some(listed));
        c.moved_to(to.clone());
        looked(&mut c);
        assert_eq!(c.opens.main, Some(to.join("film.mp4")));
        assert_eq!(c.gone, None, "what the look saw at the old place is stale");
    }

    /// Plan 13 audit r2: the Done window stays hidden for its look up to DONE_LOOK_WAIT, then
    /// shows without it but keeps Enter until it comes; a look that will never come (its
    /// thread gone) stops being waited for.
    #[test]
    fn the_done_window_waits_a_moment_for_its_look() {
        use std::time::Duration;
        assert_eq!(done_shown(true, Duration::ZERO), (false, false));
        assert_eq!(done_shown(true, DONE_LOOK_WAIT), (true, false));
        assert_eq!(done_shown(false, Duration::ZERO), (true, true));
        let mut c = Complete::new(
            1,
            PathBuf::from(r"C:\Demo\a.zip"),
            1,
            Vec::new(),
            false,
            || None,
        );
        c.looking = Some(Arc::new(Mutex::new(None)));
        assert!(!c.take_look());
        assert!(c.looking.is_none(), "nothing will come");
        assert_eq!(
            c.opens.main,
            Some(PathBuf::from(r"C:\Demo\a.zip")),
            "the stand-in"
        );
    }

    /// Plan 13 audit: the Open menu names a file by its path inside the download when another
    /// listed file has its name.
    #[test]
    fn the_open_menu_tells_files_of_one_name_apart() {
        let dir = PathBuf::from(r"C:\Demo\Folder");
        let listed = files(&[(r"CD1\01.flac", 30), (r"CD2\01.flac", 30), ("cover.jpg", 1)]);
        assert_eq!(menu_name(&listed[0].0, &dir, &listed), r"CD1\01.flac");
        assert_eq!(menu_name(&listed[2].0, &dir, &listed), "cover.jpg");
    }

    /// Plan 12b, C1: Files already there's Yes (item 1) uses the files; No (item 0, also
    /// Enter and Escape) never does.
    #[test]
    fn files_already_there_uses_them_only_on_yes() {
        assert!(matches!(existing_files_answer(Some(1)), Outcome::Done(())));
        assert!(matches!(existing_files_answer(Some(0)), Outcome::Closed));
        assert!(matches!(existing_files_answer(None), Outcome::Open));
    }

    /// Plan 12a: the delete box says where the files go: finished ones to the Recycle Bin,
    /// unfinished data deleted, a mix said as a mix.
    #[test]
    fn the_delete_box_says_where_the_files_go() {
        assert_eq!(files_label(1, 0), "Also delete the file from disk");
        assert_eq!(files_label(1, 1), "Also move the file to the Recycle Bin");
        assert_eq!(files_label(3, 0), "Also delete the 3 files from disk");
        assert_eq!(
            files_label(3, 3),
            "Also move the 3 files to the Recycle Bin"
        );
        assert_eq!(
            files_label(3, 2),
            "Also delete the 3 files (finished ones go to the Recycle Bin)"
        );
    }

    /// #440: Download File Info behind the Create folder question ended without a closing pass,
    /// and the next one opened as a new, hidden window that was never told to show: later
    /// downloads waited behind it for good.
    #[test]
    fn a_dialog_gone_without_a_closing_pass_shows_when_it_opens_again() {
        egui::Context::set_immediate_viewport_renderer(move |ctx, viewport| {
            let input = egui::RawInput {
                viewport_id: viewport.ids.this,
                viewports: std::iter::once((viewport.ids.this, egui::ViewportInfo::default()))
                    .collect(),
                screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, vec2(300.0, 200.0))),
                ..Default::default()
            };
            let mut ui_cb = viewport.viewport_ui_cb;
            let mut out = ctx.run_ui(input, |ui| ui_cb(ui));
            out.textures_delta.clear();
        });
        // A test-only title.
        let title = String::from("test window 440");
        let title = title.as_str();
        let id = "test-440";
        let ctx = egui::Context::default();
        ctx.set_embed_viewports(false);
        // A pass of the main window with the dialog (or not); whether it was told to show.
        let pass = |open: bool| {
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                if open {
                    let _ = window(
                        ui.ctx(),
                        id,
                        title,
                        [300.0, 200.0],
                        false,
                        egui::Color32::LIGHT_GRAY,
                        |_, _| Outcome::<()>::Open,
                    );
                }
            });
            out.textures_delta.clear();
            out.viewport_output
                .get(&ViewportId::from_hash_of(id))
                .is_some_and(|o| {
                    o.commands
                        .iter()
                        .any(|c| matches!(c, egui::ViewportCommand::Visible(true)))
                })
        };
        assert!(
            !pass(true),
            "the first frame only gives the window its theme"
        );
        assert!(pass(true), "the second frame shows it");
        assert!(!pass(true));
        // The dialog ended while its window was open (no pass with the Outcome that closes it),
        // and a pass without it: egui destroys that window.
        assert!(!pass(false));
        // Opened again: a new window.
        assert!(!pass(true), "again, first its theme");
        assert!(pass(true), "and then it is shown");
        assert!(!pass(true));
    }

    /// #394: the question's answers: Enter ("Yes", the default) cancels the waiting ones too,
    /// Escape ("No") skips this one alone, and with no answer nothing is decided.
    #[test]
    fn cancel_waiting_answers_enter_escape_and_nothing() {
        // The key a pass presses, delivered to the window that renders the question (a
        // thread-local: the renderer is global, and another test's window must see no key).
        thread_local! {
            static KEY: std::cell::Cell<Option<egui::Key>> = const { std::cell::Cell::new(None) };
        }
        egui::Context::set_immediate_viewport_renderer(move |ctx, viewport| {
            let events = KEY.with(|k| {
                k.take().map(|key| {
                    vec![egui::Event::Key {
                        key,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: egui::Modifiers::default(),
                    }]
                })
            });
            let input = egui::RawInput {
                viewport_id: viewport.ids.this,
                events: events.unwrap_or_default(),
                viewports: std::iter::once((viewport.ids.this, egui::ViewportInfo::default()))
                    .collect(),
                screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, vec2(400.0, 120.0))),
                ..Default::default()
            };
            let mut ui_cb = viewport.viewport_ui_cb;
            let mut out = ctx.run_ui(input, |ui| ui_cb(ui));
            out.textures_delta.clear();
        });
        let ctx = egui::Context::default();
        ctx.set_embed_viewports(false);
        // A pass of the question, with a key pressed in it (or not); the answer it gave.
        let pass = |key: Option<egui::Key>, answer: &std::cell::Cell<Option<Outcome<bool>>>| {
            KEY.with(|k| k.set(key));
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                answer.set(Some(cancel_waiting(ui.ctx(), 2)));
            });
            out.textures_delta.clear();
            answer.take()
        };
        let answer = std::cell::Cell::new(None);
        assert!(matches!(pass(None, &answer), Some(Outcome::Open)));
        assert!(matches!(
            pass(Some(egui::Key::Enter), &answer),
            Some(Outcome::Done(true))
        ));
        // Opened again: a new question.
        assert!(matches!(pass(None, &answer), Some(Outcome::Open)));
        assert!(matches!(
            pass(Some(egui::Key::Escape), &answer),
            Some(Outcome::Done(false))
        ));
    }

    /// #812: Left / Right in the Add window's box move its caret, and the focus stays in the
    /// box, not on a button beside it (Save As in Download File Info keeps them the same way).
    #[test]
    fn add_left_and_right_stay_in_the_address_box() {
        let ctx = egui::Context::default();
        let mut dlg = crate::adddlg::AddWindow::with_text("https://example.com/file.zip");
        let mut frame = |key: Option<egui::Key>| {
            let events = key
                .map(|key| egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::default(),
                })
                .into_iter()
                .collect();
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| {
                let _ = dlg.show(ui.ctx(), |_| None);
            });
            out.textures_delta.clear();
        };
        for _ in 0..4 {
            frame(None);
        }
        let in_box = ctx.memory(|m| m.focused());
        assert!(in_box.is_some(), "the Address box has the focus");
        for key in [
            egui::Key::ArrowRight,
            egui::Key::ArrowLeft,
            egui::Key::ArrowRight,
        ] {
            frame(Some(key));
            frame(None);
            assert_eq!(
                ctx.memory(|m| m.focused()),
                in_box,
                "{key:?} keeps the focus in the box"
            );
        }
    }

    /// Plan 06: Add URL's OK and the paste bar share one rule: as typed (no scheme reads as
    /// https), then an address MDM downloads or a magnet link.
    #[test]
    fn accept_address_takes_what_add_url_takes() {
        let ok = |t: &str| accept_address(t).map(|u| u.to_string());
        assert_eq!(
            ok("www.example.org/a.zip").as_deref(),
            Some("https://www.example.org/a.zip")
        );
        assert_eq!(
            accept_address("magnet:?xt=urn:btih:ab").map(|u| u.scheme().to_owned()),
            Some("magnet".to_owned())
        );
        assert_eq!(
            accept_address("ftp://ftp.example.org/f.iso").map(|u| u.scheme().to_owned()),
            Some("ftp".to_owned())
        );
        assert_eq!(ok("not an address"), None);
        assert_eq!(ok("file:///x"), None);
        assert_eq!(ok(""), None);
        assert_eq!(ok("   \t "), None);
    }

    /// Addresses from a small grammar (scheme × host × path, with stray spaces), so the
    /// accepted and the rejected sides both come up often; free text alongside.
    fn typed_address() -> impl proptest::strategy::Strategy<Value = String> {
        use proptest::prelude::*;
        let scheme = prop::sample::select(vec![
            "",
            "http://",
            "https://",
            "HTTPS://",
            "ftp://",
            "ftps://",
            "file:///",
            "mailto:",
            "javascript:",
            "data:",
            "magnet:?xt=urn:btih:",
            "magnet:",
            "ws://",
            "http:/",
        ]);
        let host = prop::sample::select(vec![
            "example.org",
            "www.example.org",
            "files.example.com:8080",
            "localhost",
            "127.0.0.1",
            "[::1]",
            "a",
            "",
            "exa mple.org",
            "user:pw@example.org",
            "ab12",
        ]);
        let path = prop::sample::select(vec![
            "",
            "/",
            "/a.zip",
            "/dir/f.iso?x=1&y=2",
            "#frag",
            " /x",
            "/a b.zip",
            "\\f.zip",
        ]);
        let pad = prop::sample::select(vec!["", " ", "\t", "\n"]);
        let grammar = (pad.clone(), scheme, host, path, pad)
            .prop_map(|(a, s, h, p, b)| format!("{a}{s}{h}{p}{b}"));
        prop_oneof![grammar, any::<String>(), "[ -~]{0,40}"]
    }

    // Feature: paste-bar-details-pane, Property 2: Same validity rule.
    // **Validates: Requirements 2.1, 2.2, 2.4, 2.5**
    proptest::proptest! {
        #![proptest_config(proptest::prelude::ProptestConfig::with_cases(256))]
        #[test]
        fn accept_address_is_the_one_validity_rule(t in typed_address()) {
            let model = crate::model::parse_address(&t)
                .ok()
                .filter(|u| mdm_engine::supported(u) || u.scheme() == "magnet");
            proptest::prop_assert_eq!(accept_address(&t).is_some(), model.is_some());
            // An accepted text gives the address `parse_address` read (2.1).
            proptest::prop_assert_eq!(accept_address(&t), model);
        }
    }

    /// #207: a dialog closed by the window manager (its title bar's ×) is painted in the pass
    /// that closes it. The dialog's window is rendered as eframe renders it: its own pass, after
    /// the window was cleared to transparent black. A pass that painted nothing left the window
    /// black on screen until it was destroyed.
    #[test]
    fn a_dialog_closed_by_the_window_manager_is_painted_in_its_last_pass() {
        use std::cell::{Cell, RefCell};
        use std::rc::Rc;

        let close = Rc::new(Cell::new(false));
        // How many shapes each pass of the dialog's window painted.
        let painted = Rc::new(RefCell::new(Vec::new()));
        {
            let (close, painted) = (close.clone(), painted.clone());
            egui::Context::set_immediate_viewport_renderer(move |ctx, viewport| {
                let mut info = egui::ViewportInfo::default();
                if close.get() {
                    info.events.push(egui::ViewportEvent::Close);
                }
                let input = egui::RawInput {
                    viewport_id: viewport.ids.this,
                    viewports: std::iter::once((viewport.ids.this, info)).collect(),
                    screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, vec2(300.0, 200.0))),
                    ..Default::default()
                };
                let mut ui_cb = viewport.viewport_ui_cb;
                let mut out = ctx.run_ui(input, |ui| ui_cb(ui));
                out.textures_delta.clear();
                painted.borrow_mut().push(out.shapes.len());
            });
        }
        // A test-only title.
        let title = String::from("test window");
        let title = title.as_str();
        let ctx = egui::Context::default();
        ctx.set_embed_viewports(false);
        let pass = |closing: bool| {
            close.set(closing);
            let mut outcome = None;
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                outcome = Some(window(
                    ui.ctx(),
                    "test-207",
                    title,
                    [300.0, 200.0],
                    false,
                    egui::Color32::LIGHT_GRAY,
                    |ui, origin| {
                        ui.painter().text(
                            origin + vec2(10.0, 10.0),
                            egui::Align2::LEFT_TOP,
                            "Grabbit",
                            egui::FontId::proportional(12.0),
                            egui::Color32::BLACK,
                        );
                        Outcome::<()>::Open
                    },
                ));
            });
            out.textures_delta.clear();
            outcome.unwrap()
        };
        assert!(matches!(pass(false), Outcome::Open));
        assert!(matches!(pass(true), Outcome::Closed));
        let painted = painted.borrow();
        assert_eq!(
            painted.len(),
            2,
            "the dialog's window rendered once per pass"
        );
        assert!(painted[0] > 0, "the open dialog painted nothing");
        assert_eq!(
            painted[1], painted[0],
            "the pass that closes the dialog paints it as the one before"
        );
    }

    /// A look at the disk that waits until the test lets it go (a sleeping drive, a network
    /// folder that answers late); then answers as the engine would on `taken` names.
    fn slow_look(taken: &'static [&'static str]) -> (Look, std::sync::mpsc::Sender<()>) {
        let (release, stuck) = std::sync::mpsc::channel::<()>();
        let stuck = Mutex::new(stuck);
        let look: Look = Arc::new(move |ask: &PlaceAsk| {
            // Released once: every look after it answers at once.
            let _ = stuck.lock().unwrap().recv();
            let mut name = ask.name.clone();
            if ask.number {
                let (stem, ext) = ask.name.rsplit_once('.').unwrap_or((ask.name.as_str(), ""));
                let ext = if ext.is_empty() {
                    String::new()
                } else {
                    format!(".{ext}")
                };
                let mut n = 0;
                while taken.contains(&name.as_str()) {
                    n += 1;
                    name = format!("{stem} ({n}){ext}");
                }
            }
            Found {
                dest: ask.dir.join(name),
                folder: true,
            }
        });
        (look, release)
    }

    /// Wait (at most 5 s) until `place` answers for `save_as`.
    fn answered(place: &mut SaveAsPlace, save_as: &mut String) -> Option<bool> {
        let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while std::time::Instant::now() < until {
            if let Some(there) = place.follow(save_as) {
                return Some(there);
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        None
    }

    /// #743: a disk that doesn't answer holds up no frame of Download File Info. Save As shows
    /// the name as given (no " (1)": not known yet), and takes the free numbered one when the
    /// answer comes at last.
    #[test]
    fn a_disk_that_never_answers_holds_up_no_frame() {
        let dir = std::env::temp_dir().join("mdm-743-slow");
        let (look, release) = slow_look(&["a.zip"]);
        let mut place = SaveAsPlace::with(look, None);
        let started = std::time::Instant::now();
        let mut save_as = place.name_in(&dir, "a.zip");
        assert_eq!(save_as, display_path(&dir.join("a.zip")), "the guess");
        for _ in 0..1000 {
            assert_eq!(place.follow(&mut save_as), None);
            assert_eq!(place.folder(&mut save_as), None, "not known yet");
        }
        assert!(
            started.elapsed() < std::time::Duration::from_millis(500),
            "{:?} for 1000 frames",
            started.elapsed()
        );
        assert_eq!(save_as, display_path(&dir.join("a.zip")), "still the guess");
        // The disk answers: the name is taken there.
        drop(release);
        assert_eq!(answered(&mut place, &mut save_as), Some(true));
        assert_eq!(save_as, display_path(&dir.join("a (1).zip")));
        // Asked once: the next frames keep it.
        assert_eq!(place.folder(&mut save_as), Some(true));
        assert_eq!(save_as, display_path(&dir.join("a (1).zip")));
    }

    /// An answer comes for the text it was asked for only: Save As typed over meanwhile keeps
    /// what was typed, and a new name asked for (another folder) drops the old question's.
    #[test]
    fn a_late_answer_never_replaces_what_was_typed_or_picked_since() {
        let dir = std::env::temp_dir().join("mdm-743-typed");
        let (look, release) = slow_look(&["a.zip", "b.zip"]);
        let mut place = SaveAsPlace::with(look, None);
        let _guess = place.name_in(&dir, "a.zip");
        // Typed over before the disk answered.
        let mut save_as = display_path(&dir.join("mine.zip"));
        drop(release);
        std::thread::sleep(std::time::Duration::from_millis(50));
        assert_eq!(place.follow(&mut save_as), None);
        assert_eq!(save_as, display_path(&dir.join("mine.zip")), "typed: kept");
        // Typed text has its folder looked at, as typed (never numbered here).
        let mut there = None;
        let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while there.is_none() && std::time::Instant::now() < until {
            there = place.folder(&mut save_as);
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert_eq!(there, Some(true));
        assert_eq!(save_as, display_path(&dir.join("mine.zip")));
        // Another name: its own answer, not the last one's.
        let other = dir.join("elsewhere");
        save_as = place.name_in(&other, "b.zip");
        assert_eq!(answered(&mut place, &mut save_as), Some(true));
        assert_eq!(save_as, display_path(&other.join("b (1).zip")));
    }

    /// The real look follows the engine's rules: a name taken on the disk (a file, another
    /// download's part file) is numbered on, the folder said there or not.
    #[test]
    fn the_look_numbers_as_the_engine_does() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("a.zip"), b"x").unwrap();
        std::fs::write(
            mdm_engine::naming::part_path(&d.path().join("a (1).zip")),
            b"x",
        )
        .unwrap();
        let mut place = SaveAsPlace::new(None);
        let mut save_as = place.name_in(d.path(), "a.zip");
        assert_eq!(answered(&mut place, &mut save_as), Some(true));
        assert_eq!(save_as, display_path(&d.path().join("a (2).zip")));
        assert_eq!(
            resolve_path(&save_as),
            mdm_engine::naming::destination(d.path(), "a.zip")
        );
        let gone = d.path().join("not-there");
        let mut save_as = place.name_in(&gone, "a.zip");
        assert_eq!(answered(&mut place, &mut save_as), Some(false));
        assert_eq!(save_as, display_path(&gone.join("a.zip")));
    }

    /// #743: Start in a dialog whose folder is on a disk slow to answer holds up no frame: the
    /// dialog stays as it is until the answer comes, then goes on with what Start said.
    #[test]
    fn start_waits_for_the_folder_without_holding_up_a_frame() {
        let ctx = egui::Context::default();
        let (release, stuck) = std::sync::mpsc::channel::<()>();
        let mut gate = FolderGate::<u32>::default();
        let folder = std::env::temp_dir().join("mdm-743-gate");
        let started = std::time::Instant::now();
        let is_dir = move |_: &Path| {
            let _ = stuck.recv();
            true
        };
        let first = ensure_folder_with(&ctx, &mut gate, Outcome::Done(7), &folder, is_dir);
        assert!(matches!(first, Outcome::Open));
        for _ in 0..1000 {
            // A second Start meanwhile changes nothing; nor does a frame without one.
            let again = ensure_folder_with(&ctx, &mut gate, Outcome::Done(8), &folder, |_| {
                unreachable!("looked at once")
            });
            assert!(matches!(again, Outcome::Open));
        }
        assert!(
            started.elapsed() < std::time::Duration::from_millis(500),
            "{:?}",
            started.elapsed()
        );
        drop(release);
        let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let done = loop {
            match ensure_folder_with(&ctx, &mut gate, Outcome::Open, &folder, |_| {
                unreachable!("looked at once")
            }) {
                Outcome::Done(v) => break Some(v),
                _ if std::time::Instant::now() > until => break None,
                _ => std::thread::sleep(std::time::Duration::from_millis(2)),
            }
        };
        assert_eq!(done, Some(7), "the first Start's");
        // Let go: the next Start is looked at afresh.
        let next = ensure_folder_with(&ctx, &mut gate, Outcome::Done(9), &folder, |_| true);
        let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let mut next = next;
        while !matches!(next, Outcome::Done(_)) && std::time::Instant::now() < until {
            std::thread::sleep(std::time::Duration::from_millis(2));
            next = ensure_folder_with(&ctx, &mut gate, Outcome::Open, &folder, |_| true);
        }
        assert!(matches!(next, Outcome::Done(9)));
    }
}
