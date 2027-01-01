//! What is around the download list (plan 14b): its header (the view tabs, the Type button, the
//! pill, Display options), the Display options popover, the bar that floats over the list while
//! several rows are selected, the can't-resume question at its Stop, and the empty views. Each
//! is painted from plain facts and answers with what was pressed; `app.rs` decides and keeps
//! the keys.

use egui::{Color32, Painter, Pos2, Rect, Response, Ui, pos2, vec2};

use crate::list::{chevron, medium, numbers_font};
use crate::views::{self, TypeFilter, View};
use crate::winui::{self, fill_l, text_font};

/// The header band's height, its line included.
pub const HEADER_H: f32 = 48.0;
/// The selection bar's height and its room from the list's bottom.
const BAR_H: f32 = 44.0;
const BAR_UP: f32 = 12.0;
/// The room the list keeps under its last row while the bar floats there.
pub const BAR_ROOM: f32 = BAR_UP + BAR_H + 12.0;
/// A tab's, the Type button's height; an icon button's and the pill's.
const TAB_H: f32 = 30.0;
const TOOL: f32 = 28.0;
const TEXT_SIZE: f32 = 13.0;
const SMALL: f32 = 12.0;
const COUNT: f32 = 11.5;

fn regular(size: f32) -> egui::FontId {
    egui::FontId::proportional(size)
}

fn numbers(size: f32) -> egui::FontId {
    egui::FontId::new(size, numbers_font().family)
}

fn width(p: &Painter, font: &egui::FontId, s: &str) -> f32 {
    winui::text_width_font(p, font.clone(), s).ceil()
}

/// The baseline of a 13-point text centred on `mid`.
fn base(mid: f32) -> f32 {
    (mid + 4.5).round()
}

fn radius() -> f32 {
    crate::theme::metrics().button_radius
}

/// A flat part's wash under the pointer and while pressed or open.
fn wash(p: &Painter, rc: Rect, resp: &Response, open: bool) {
    let state = if open || (resp.is_pointer_button_down_on() && resp.hovered()) {
        winui::State::Pressed
    } else if resp.hovered() {
        winui::State::Hot
    } else {
        winui::State::Normal
    };
    if let Some(f) = winui::subtle_fill(state, crate::theme::colors()) {
        p.rect_filled(winui::rect(rc), radius(), f);
    }
}

fn icon(ui: &Ui, p: &Painter, need: &str, c: Pos2, side: f32, ink: Color32, on: bool) {
    let rc = Rect::from_center_size(pos2(c.x.round(), c.y.round()), vec2(side, side));
    crate::themeicons::paint_in(ui, p, need, winui::rect(rc), ink, on);
}

/// A surface floating over the window: the menus' colours and border, on a soft shadow.
fn float(p: &Painter, rc: Rect) {
    let dark = crate::theme::dark();
    let shadow = egui::epaint::Shadow {
        offset: [0, 8],
        blur: 28,
        spread: 0,
        color: Color32::from_black_alpha(if dark { 110 } else { 36 }),
    };
    p.add(shadow.as_shape(rc, FLOAT_R));
    let c = crate::theme::colors();
    p.rect_filled(rc, FLOAT_R, c.menu);
    p.rect_stroke(
        rc,
        FLOAT_R,
        egui::Stroke::new(1.0, c.menu_border),
        egui::StrokeKind::Inside,
    );
}
const FLOAT_R: f32 = 12.0;

// ---- the header ------------------------------------------------------------------------------

/// What the header shows.
pub struct Header<'a> {
    /// The tabs shown, each with its count.
    pub tabs: &'a [(View, usize)],
    pub view: View,
    pub kind: TypeFilter,
    pub pill: &'a views::Pill,
    /// Too narrow for the Type button's words.
    pub narrow: bool,
    /// The part that has the keys, ringed.
    pub keys: Option<crate::panes::Stop>,
    /// The button Enter or Space presses now.
    pub press: Option<crate::panes::Stop>,
    pub type_open: bool,
    pub display_open: bool,
}

/// What was pressed in the header, Type with where its menu opens (on screen).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum HeaderEvent {
    Tab(View),
    Type(Rect),
    Display,
}

/// "Type: Videos": the Type button's name.
pub fn type_name(kind: TypeFilter) -> String {
    crate::i18n::fmt(
        // i18n: the list's Type button to screen readers: {type} is the type shown, "All types", "Videos"
        crate::i18n::t("Type: {type}"),
        &[("type", crate::i18n::t(kind.label()))],
    )
}

/// A tab's name for screen readers: "Errors, 3 downloads".
pub fn tab_name(view: View, n: usize) -> String {
    crate::i18n::fmt(
        // i18n: a view tab to screen readers: {view} "Errors", {count} "3 downloads"
        crate::i18n::t("{view}, {count}"),
        &[
            ("view", crate::i18n::t(view.label())),
            (
                "count",
                &crate::i18n::tn(n as u64, "{n} download", "{n} downloads"),
            ),
        ],
    )
}

/// The pill's measures: its width and its painting agree.
struct PillParts {
    rate_w: f32,
    left_w: Option<f32>,
}

const PILL_PAD: f32 = 12.0;
const PILL_GAP: f32 = 10.0;

impl PillParts {
    fn of(p: &Painter, pill: &views::Pill) -> PillParts {
        let w = |s: &str| width(p, &numbers_font(), s);
        PillParts {
            rate_w: w(&pill.rate),
            left_w: pill.left.as_deref().map(w),
        }
    }

    fn width(&self) -> f32 {
        let left = self.left_w.map_or(0.0, |w| 2.0 * PILL_GAP + 1.0 + w);
        2.0 * PILL_PAD + self.rate_w + left
    }

    fn paint(&self, p: &Painter, rc: Rect, pill: &views::Pill) {
        let c = crate::theme::colors();
        p.rect_filled(winui::rect(rc), radius(), c.panel);
        p.rect_stroke(
            winui::rect(rc),
            radius(),
            egui::Stroke::new(1.0, c.menubar_line),
            egui::StrokeKind::Inside,
        );
        let y = base(rc.center().y);
        let x = rc.left() + PILL_PAD;
        let ink = if pill.idle {
            winui::MUTED()
        } else {
            winui::TEXT()
        };
        text_font(p, numbers_font(), x, y, &pill.rate, ink);
        if let Some(left) = &pill.left {
            let rule = x + self.rate_w + PILL_GAP;
            let top = rc.center().y - 7.0;
            fill_l(p, rule, top, rule, top + 13.0, c.list_grid);
            let x = rule + 1.0 + PILL_GAP;
            text_font(p, numbers_font(), x, y, left, c.text_secondary);
        }
    }
}

/// Draws the header in `band` (English). The pill is read between Type and Display options.
/// Display options' place on screen, and what was pressed.
pub fn header(ui: &mut Ui, band: Rect, h: &Header) -> (Rect, Option<HeaderEvent>) {
    use crate::panes::Stop;
    let p = ui.painter().clone();
    let c = crate::theme::colors();
    p.rect_filled(winui::rect(band), 0.0, c.list);
    let (bl, br) = (band.left(), band.right());
    let line = band.bottom() - 1.0;
    fill_l(&p, bl, line, br - 1.0, line, c.menubar_line);
    let mid = (band.center().y - 0.5).round();
    let mut out = None;

    // From the trailing end: Display options, the pill; the Type button's width.
    let display = Rect::from_min_size(pos2(br - 12.0 - TOOL, mid - TOOL / 2.0), vec2(TOOL, TOOL));
    let parts = PillParts::of(&p, h.pill);
    let pill = Rect::from_min_size(
        pos2(display.left() - 4.0 - parts.width(), mid - TOOL / 2.0),
        vec2(parts.width(), TOOL),
    );
    let kind_label = crate::i18n::t(h.kind.label());
    let words = if h.narrow {
        0.0
    } else {
        7.0 + width(&p, &regular(TEXT_SIZE), kind_label)
    };
    let type_w = 10.0 + 15.0 + words + 7.0 + 11.0 + 9.0;

    // The tabs, from the leading edge to the Type button after them; where they have no room,
    // moved sideways so the selected one is in view.
    const TAB_PAD: f32 = 11.0;
    let counts: Vec<String> = h
        .tabs
        .iter()
        .map(|(_, n)| crate::i18n::integer(*n as u64))
        .collect();
    let widths: Vec<f32> = h
        .tabs
        .iter()
        .zip(&counts)
        .map(|((v, _), n)| {
            // As wide selected (medium) as not: a tab picked doesn't move the others.
            let name = crate::i18n::t(v.label());
            let name_w = width(&p, &medium(TEXT_SIZE), name);
            2.0 * TAB_PAD + name_w + 7.0 + width(&p, &numbers(COUNT), n)
        })
        .collect();
    let all: f32 = widths.iter().sum::<f32>() + 4.0 * (widths.len() as f32 - 1.0).max(0.0);
    let start = bl + 16.0;
    const RULE: f32 = 4.0 + 6.0 + 1.0 + 6.0 + 4.0;
    let room = (pill.left() - 8.0 - type_w - RULE - start).max(0.0);
    let at = h.tabs.iter().position(|(v, _)| *v == h.view).unwrap_or(0);
    let sel_end: f32 = widths.iter().take(at + 1).sum::<f32>() + 4.0 * at as f32;
    let shift = (sel_end - room).max(0.0);
    let tabs_w = all.min(room);
    let clip = winui::rect(Rect::from_min_max(
        pos2(start, band.top()),
        pos2(start + tabs_w, band.bottom()),
    ));
    let list = ui.interact(clip, egui::Id::unique("list-tabs"), egui::Sense::hover());
    // i18n: the list's view tabs, to screen readers: the group of them
    winui::expose(
        &list,
        egui::Role::TabList,
        crate::i18n::t("View"),
        true,
        None,
    );
    let mut tabs_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(clip)
            .accessibility_parent(list.id),
    );
    tabs_ui.set_clip_rect(clip.intersect(ui.clip_rect()));
    let tp = tabs_ui.painter().clone();
    let mut x = start - shift;
    for (k, (view, n)) in h.tabs.iter().enumerate() {
        let rc = Rect::from_min_size(pos2(x, mid - TAB_H / 2.0), vec2(widths[k], TAB_H));
        x += widths[k] + 4.0;
        let on = *view == h.view;
        let b = tabs_ui.interact(
            winui::rect(rc),
            egui::Id::unique(("list-tab", view.index())),
            winui::pointer_only(),
        );
        winui::expose(&b, egui::Role::Tab, &tab_name(*view, *n), true, None);
        ui.ctx()
            .accesskit_node_builder(b.id, |n| n.set_selected(on));
        wash(&tp, rc, &b, false);
        let (font, ink) = if on {
            (medium(TEXT_SIZE), winui::TEXT())
        } else {
            (regular(TEXT_SIZE), c.text_secondary)
        };
        let name = crate::i18n::t(view.label());
        let tx = rc.left() + TAB_PAD;
        text_font(&tp, font, tx, base(mid), name, ink);
        // Errors waiting to be seen: their count in red.
        let count_ink = if *view == View::Errors && *n > 0 {
            winui::ERROR()
        } else {
            c.text_secondary
        };
        let cx = rc.right() - TAB_PAD - width(&p, &numbers(COUNT), &counts[k]);
        text_font(&tp, numbers(COUNT), cx, base(mid), &counts[k], count_ink);
        if on {
            let y = rc.bottom() - 2.0;
            fill_l(&tp, rc.left(), y, rc.right() - 1.0, y + 1.0, c.accent);
            if h.keys == Some(Stop::Header) {
                winui::focus_ring_round(&tp, winui::rect(rc), radius());
            }
        }
        if b.clicked() {
            out = Some(HeaderEvent::Tab(*view));
        }
    }

    // The rule, then the Type button: filled and ringed while a type is set.
    let rule = start + tabs_w + 4.0 + 6.0;
    fill_l(&p, rule, mid - 9.0, rule, mid + 8.0, c.list_grid);
    let kind = Rect::from_min_size(
        pos2(rule + 1.0 + 6.0 + 4.0, mid - TAB_H / 2.0),
        vec2(type_w, TAB_H),
    );
    let set = h.kind != TypeFilter::All;
    let b = ui.interact(
        winui::rect(kind),
        egui::Id::unique("list-type"),
        winui::pointer_only(),
    );
    winui::expose(&b, egui::Role::Button, &type_name(h.kind), true, None);
    opens(ui, &b, egui::accesskit::HasPopup::Menu, h.type_open);
    let ink = if set {
        p.rect_filled(winui::rect(kind), radius(), c.selection);
        p.rect_stroke(
            winui::rect(kind),
            radius(),
            egui::Stroke::new(1.0, c.accent),
            egui::StrokeKind::Inside,
        );
        winui::SELECTION_TEXT()
    } else {
        wash(&p, kind, &b, h.type_open);
        c.text_secondary
    };
    icon(
        ui,
        &p,
        h.kind.icon(),
        pos2(kind.left() + 10.0 + 7.5, mid),
        16.0,
        ink,
        true,
    );
    if !h.narrow {
        let tx = kind.left() + 10.0 + 15.0 + 7.0;
        text_font(&p, regular(TEXT_SIZE), tx, base(mid), kind_label, ink);
    }
    chevron(&p, pos2(kind.right() - 9.0 - 5.5, mid), false, ink);
    if h.keys == Some(Stop::Type) {
        winui::focus_ring_round(&p, winui::rect(kind), radius());
    }
    let b = winui::opener_click(ui, b);
    if b.clicked() || h.press == Some(Stop::Type) {
        out = Some(HeaderEvent::Type(winui::rect(kind)));
    }
    if h.narrow {
        b.on_hover_text(type_name(h.kind));
    }

    // The pill: what runs, its sentence for screen readers and on hover (not a Tab stop).
    let pr = ui.interact(
        winui::rect(pill),
        egui::Id::unique("list-pill"),
        egui::Sense::hover(),
    );
    winui::expose(&pr, egui::Role::Status, &h.pill.tip, true, None);
    parts.paint(&p, pill, h.pill);
    pr.on_hover_text(h.pill.tip.as_str());

    // i18n: the list's button at its header's end: the rows' height, the columns, finished downloads
    let name = crate::i18n::t("Display options");
    let b = ui.interact(
        winui::rect(display),
        egui::Id::unique("list-display"),
        winui::pointer_only(),
    );
    winui::expose(&b, egui::Role::Button, name, true, None);
    opens(ui, &b, egui::accesskit::HasPopup::Dialog, h.display_open);
    wash(&p, display, &b, h.display_open);
    let ink = c.text_secondary;
    icon(ui, &p, "gx-adjust", display.center(), 16.0, ink, true);
    if h.keys == Some(Stop::Display) {
        winui::focus_ring_round(&p, winui::rect(display), radius());
    }
    if b.clicked() || h.press == Some(Stop::Display) {
        out = Some(HeaderEvent::Display);
    }
    if !h.display_open {
        b.on_hover_text(name);
    }
    (winui::rect(display), out)
}

/// `resp`'s button opens `what`, open now or not.
fn opens(ui: &Ui, resp: &Response, what: egui::accesskit::HasPopup, open: bool) {
    ui.ctx().accesskit_node_builder(resp.id, |n| {
        n.set_has_popup(what);
        n.set_expanded(open);
    });
}

// ---- popovers --------------------------------------------------------------------------------

/// A popover of the list pane that is open: its controls have egui's focus, and Tab goes round
/// them.
#[derive(Clone, Copy, Debug, Default)]
pub struct Popover {
    /// Its first and last controls, as last drawn.
    pub ends: Option<(egui::Id, egui::Id)>,
    /// The one of them with the keys, as last drawn.
    pub keys: Option<egui::Id>,
    /// Where it is on screen, as last drawn: a press there isn't the list's.
    pub rc: Option<Rect>,
}

/// How a popover closes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Close {
    /// Escape, or one of its answers: the keys go back to what opened it.
    Back,
    /// What was pressed takes them.
    Outside,
}

/// A popover of `size` at `at`, moved into the window where it would run past its edge (a low
/// window: over the header).
fn in_window(ctx: &egui::Context, at: Pos2, size: egui::Vec2) -> Rect {
    const EDGE: f32 = 4.0;
    let w = ctx.content_rect();
    let keep = |v: f32, lo: f32, hi: f32| v.min(hi - EDGE).max(lo + EDGE).round();
    let min = pos2(
        keep(at.x, w.left(), w.right() - size.x),
        keep(at.y, w.top(), w.bottom() - size.y),
    );
    Rect::from_min_size(min, size)
}

impl Popover {
    /// Draws a floating surface of `size` at `rc` (on screen) named `name`, `inside` its
    /// controls in order; the first takes the keys as it opens, and they stay in here: an
    /// arrow goes to the next or the one before. It closes with Escape or a press outside it
    /// and off `opener`.
    fn show(
        &mut self,
        ctx: &egui::Context,
        (id, role, name): (&str, egui::Role, &str),
        rc: Rect,
        opener: Option<Rect>,
        inside: impl FnOnce(&mut Ui) -> Vec<egui::Id>,
    ) -> Option<Close> {
        // egui gives up the focus on Escape by itself: the key is read, and taken, here.
        let escape = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        let out = ctx.input(|i| i.pointer.any_pressed())
            && ctx
                .pointer_interact_pos()
                .is_some_and(|q| !rc.contains(q) && !opener.is_some_and(|o| o.contains(q)));
        let arrow = |k| ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, k));
        let on = arrow(egui::Key::ArrowDown) | arrow(egui::Key::ArrowRight);
        let back = arrow(egui::Key::ArrowUp) | arrow(egui::Key::ArrowLeft);
        let area = egui::Area::new(egui::Id::unique(("list-popover", id)))
            .order(egui::Order::Foreground)
            .fixed_pos(rc.min)
            .constrain(false)
            .fade_in(false);
        let ids = area
            .show(ctx, |ui| {
                // The surface takes the pointer: nothing under it is hovered or clicked.
                let face = ui.allocate_rect(rc, winui::pointer_only());
                winui::expose(&face, role, name, true, None);
                float(ui.painter(), rc);
                let mut ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(rc)
                        .accessibility_parent(face.id),
                );
                inside(&mut ui)
            })
            .inner;
        let at = |id: Option<egui::Id>| id.and_then(|id| ids.iter().position(|x| *x == id));
        let focused = at(ctx.memory(|m| m.focused()));
        if escape || out {
            // What was pressed may have the focus by now.
            self.keys = focused.map(|k| ids[k]);
        } else {
            // A press on the surface itself drops egui's focus, and its own arrows look for the
            // nearest control anywhere in the window: the keys stay in here.
            let k = focused.or(at(self.keys)).unwrap_or(0);
            let k = match (on, back) {
                (true, false) => (k + 1).min(ids.len() - 1),
                (false, true) => k.saturating_sub(1),
                _ => k,
            };
            let keep = egui::EventFilter {
                horizontal_arrows: true,
                vertical_arrows: true,
                ..Default::default()
            };
            ctx.memory_mut(|m| {
                if focused != Some(k) {
                    m.request_focus(ids[k]);
                }
                m.set_focus_lock_filter(ids[k], keep);
            });
            self.keys = Some(ids[k]);
        }
        self.ends = ids.first().copied().zip(ids.last().copied());
        self.rc = Some(rc);
        match (escape, out) {
            (true, _) => Some(Close::Back),
            (_, true) => Some(Close::Outside),
            _ => None,
        }
    }
}

/// Display options' choices as they are, and which columns the width leaves room for.
#[derive(Clone, Copy, Debug)]
pub struct Display {
    pub density: views::Density,
    pub columns: views::ListColumns,
    pub room: [bool; 5],
    pub show_finished: bool,
}

/// What Display options changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DisplayCmd {
    Density(views::Density),
    /// A column's slot, shown or not.
    Column(usize),
    ShowFinished,
}

const DISPLAY_W: f32 = 288.0;
const DISPLAY_H: f32 =
    14.0 + 16.0 + 8.0 + 30.0 + 14.0 + 16.0 + 8.0 + 4.0 * 28.0 + 10.0 + 1.0 + 10.0 + 36.0 + 12.0;

/// A control of a popover: a Tab stop, ringed while it has the keys.
fn control(ui: &mut Ui, rc: Rect, id: impl std::hash::Hash + std::fmt::Debug) -> Response {
    let resp = ui.interact(
        winui::rect(rc),
        egui::Id::unique(("list-control", id)),
        egui::Sense::click(),
    );
    winui::focus_on_press(&resp);
    resp
}

/// The Display options popover under `opener` (on screen), inside `pane` (English): what was
/// changed, and how it closes.
pub fn display_options(
    ctx: &egui::Context,
    pop: &mut Popover,
    opener: Rect,
    pane: Rect,
    d: Display,
) -> (Option<DisplayCmd>, Option<Close>) {
    let mut cmd = None;
    let rc = Rect::from_min_size(
        pos2(pane.right() - 12.0 - DISPLAY_W, pane.top() + 44.0),
        vec2(DISPLAY_W, DISPLAY_H),
    );
    let at = winui::rect(rc);
    let shown = in_window(ctx, at.min, at.size());
    // Its contents are laid out in English where it is shown.
    let rc = winui::rect(shown);
    let name = crate::i18n::t("Display options");
    let close = pop.show(
        ctx,
        ("display", egui::Role::Dialog, name),
        shown,
        Some(opener),
        |ui| {
            let p = ui.painter().clone();
            let c = crate::theme::colors();
            let (x0, x1) = (rc.left() + 14.0, rc.right() - 14.0);
            let heading = |y: f32, s: &str| {
                text_font(&p, medium(SMALL), x0, y + 12.0, s, winui::MUTED());
            };
            let mut y = rc.top() + 14.0;
            // i18n: Display options: the heading over the rows' height
            heading(y, crate::i18n::t("Rows"));
            y += 16.0 + 8.0;
            let track = Rect::from_min_max(pos2(x0, y), pos2(x1, y + 30.0));
            p.rect_filled(winui::rect(track), 8.0, c.tile);
            let group = ui.interact(
                winui::rect(track),
                egui::Id::unique("row-height"),
                egui::Sense::hover(),
            );
            // i18n: Display options, to screen readers: the choice between Comfortable and Compact
            winui::expose(
                &group,
                egui::Role::Group,
                crate::i18n::t("Row height"),
                true,
                None,
            );
            let half = (track.width() - 4.0) / 2.0;
            let choices = [
                // i18n: Display options → Row height: rows with room
                (views::Density::Comfortable, crate::i18n::t("Comfortable")),
                // i18n: Display options → Row height: rows close together
                (views::Density::Compact, crate::i18n::t("Compact")),
            ];
            let mut ids = Vec::new();
            let mut ups = ui.new_child(egui::UiBuilder::new().accessibility_parent(group.id));
            for (k, (density, label)) in choices.into_iter().enumerate() {
                let part = Rect::from_min_size(
                    track.min + vec2(2.0 + half * k as f32, 2.0),
                    vec2(half, 26.0),
                );
                let on = d.density == density;
                let b = control(&mut ups, part, ("density", k));
                winui::expose(&b, egui::Role::Button, label, true, None);
                ups.ctx().accesskit_node_builder(b.id, |n| {
                    n.set_toggled(if on {
                        egui::accesskit::Toggled::True
                    } else {
                        egui::accesskit::Toggled::False
                    });
                });
                let (font, ink) = if on {
                    p.rect_filled(winui::rect(part), 6.0, c.menu);
                    p.rect_stroke(
                        winui::rect(part),
                        6.0,
                        egui::Stroke::new(1.0, c.accent),
                        egui::StrokeKind::Inside,
                    );
                    (medium(TEXT_SIZE - 0.5), winui::TEXT())
                } else {
                    let ink = if b.hovered() {
                        winui::TEXT()
                    } else {
                        c.text_secondary
                    };
                    (regular(TEXT_SIZE - 0.5), ink)
                };
                let w = width(&p, &font, label);
                let tx = part.center().x - w / 2.0;
                text_font(&p, font, tx, base(part.center().y), label, ink);
                if b.has_focus() {
                    winui::focus_ring_round(&p, winui::rect(part), 6.0);
                }
                if b.clicked() && !on {
                    cmd = Some(DisplayCmd::Density(density));
                }
                ids.push(b.id);
            }
            y += 30.0 + 14.0;
            // i18n: Display options: the heading over the columns' check boxes
            heading(y, crate::i18n::t("Columns"));
            y += 16.0 + 8.0;
            // i18n: Display options → Columns: when the column has something: while the download moves
            let moving = crate::i18n::t("while moving");
            let columns = [
                (views::SortCol::Rate, d.columns.rate, moving),
                (views::SortCol::TimeLeft, d.columns.time_left, moving),
                (views::SortCol::Size, d.columns.size, ""),
                // i18n: Display options → Columns: what Added shows: today's time, else the date
                (
                    views::SortCol::Added,
                    d.columns.added,
                    crate::i18n::t("date or time"),
                ),
            ];
            for (col, on, hint) in columns {
                let hint = if d.room[col.index()] {
                    hint
                } else {
                    // i18n: Display options → Columns: chosen or not, the window is too narrow for it
                    crate::i18n::t("hidden at this width")
                };
                let row = Rect::from_min_max(pos2(x0, y), pos2(x1, y + 28.0));
                let label = crate::i18n::tc("column", col.title());
                let b = check_row(ui, &p, row, label, hint, on, false);
                ids.push(b.id);
                if b.clicked() {
                    cmd = Some(DisplayCmd::Column(col.index()));
                }
                y += 28.0;
            }
            y += 10.0;
            fill_l(&p, x0, y, x1 - 1.0, y, c.list_grid);
            y += 1.0 + 10.0;
            let row = Rect::from_min_max(pos2(x0, y), pos2(x1, y + 36.0));
            let last = check_row(
                ui,
                &p,
                row,
                // i18n: Display options: the finished downloads in the list, or only in its Finished view
                crate::i18n::t("Show finished downloads"),
                // i18n: Display options: what Show finished downloads does when it is off
                crate::i18n::t("Off keeps All to work in progress"),
                d.show_finished,
                true,
            );
            if last.clicked() {
                cmd = Some(DisplayCmd::ShowFinished);
            }
            ids.push(last.id);
            ids
        },
    );
    (cmd, close)
}

/// A whole row that is a check box: its box, its label and a quiet `hint` at the end; or, for
/// one with `under`, the label over the hint and the box at the end.
fn check_row(
    ui: &mut Ui,
    p: &Painter,
    row: Rect,
    label: &str,
    hint: &str,
    on: bool,
    under: bool,
) -> Response {
    let b = control(ui, row, ("check", label));
    let b = winui::enter_is_not_a_click(ui, b);
    winui::expose(&b, egui::Role::CheckBox, label, true, Some(on));
    if !hint.is_empty() {
        let hint = hint.to_owned();
        ui.ctx()
            .accesskit_node_builder(b.id, |n| n.set_description(hint));
    }
    const BOX: f32 = 13.0;
    let mid = row.center().y;
    let (box_x, text_x) = if under {
        (row.right() - 2.0 - BOX, row.left())
    } else {
        (row.left() + 2.0, row.left() + 2.0 + BOX + 11.0)
    };
    let glyph = Rect::from_min_size(pos2(box_x, (mid - BOX / 2.0).round()), vec2(BOX, BOX));
    winui::check_box_glyph(p, winui::rect(glyph), on, winui::State::of(&b, true));
    let (label_y, hint_y) = if under {
        (row.top() + 13.0, row.top() + 30.0)
    } else {
        (base(mid), base(mid))
    };
    text_font(p, regular(TEXT_SIZE), text_x, label_y, label, winui::TEXT());
    let hint_x = if under {
        text_x
    } else {
        row.right() - 2.0 - width(p, &regular(SMALL), hint)
    };
    text_font(p, regular(SMALL), hint_x, hint_y, hint, winui::MUTED());
    if b.has_focus() {
        winui::focus_ring_round(p, winui::rect(row.expand2(vec2(4.0, 0.0))), radius());
    }
    b
}

/// The can't-resume question at the Stop that was pressed (`stop`, on screen), kept inside
/// `pane` (English): Keep downloading has the keys; Escape and a press elsewhere are it too.
/// (true, _): Stop anyway; with how it closed.
pub fn cant_resume(
    ctx: &egui::Context,
    pop: &mut Popover,
    stop: Rect,
    pane: Rect,
    text: &str,
) -> Option<(bool, Close)> {
    const W: f32 = 340.0;
    const PAD: f32 = 14.0;
    // i18n: button after Stop on a download its server can't resume: go on downloading
    let keep = crate::i18n::mark("Keep downloading");
    // i18n: button after Stop on a download its server can't resume: stop it all the same
    let anyway = crate::i18n::mark("Stop anyway");
    let p = ctx.layer_painter(egui::LayerId::background());
    let lines = winui::wrap_lines(&p, text, W - 2.0 * PAD).len();
    let size = vec2(W, PAD + lines as f32 * 18.0 + 12.0 + TOOL + PAD);
    let pane = winui::rect(pane);
    let rc = in_window(ctx, question_at(stop, pane, size), size);
    let mut answer = None;
    let title = crate::i18n::t("Can't resume");
    let close = pop.show(
        ctx,
        ("cant-resume", egui::Role::AlertDialog, title),
        rc,
        None,
        |ui| {
            let p = ui.painter().clone();
            let e = winui::rect(rc);
            winui::paragraph(
                &p,
                e.left() + PAD,
                e.top() + PAD + 13.0,
                text,
                winui::TEXT(),
                e.right() - PAD,
                18.0,
            );
            let said = Rect::from_min_size(rc.min, vec2(W, PAD + lines as f32 * 18.0));
            winui::readable(ui, said, "cant-resume", text);
            let y = e.bottom() - PAD - TOOL;
            let keep_w = winui::button_fit_width(&p, keep, 120.0, 180.0);
            let any_w = winui::button_fit_width(&p, anyway, 96.0, 130.0);
            let button = |ui: &mut Ui, x: f32, w: f32, label: &str, kind| {
                let b = Rect::from_min_size(pos2(x, y), vec2(w, TOOL));
                winui::button(ui, winui::rect(b), label, kind, false, None)
            };
            let x = e.left() + PAD;
            let k = button(ui, x, keep_w, keep, winui::ButtonKind::Accent);
            let x = x + keep_w + 8.0;
            let a = button(ui, x, any_w, anyway, winui::ButtonKind::Normal);
            if k.clicked() {
                answer = Some(false);
            } else if a.clicked() {
                answer = Some(true);
            }
            vec![k.id, a.id]
        },
    );
    answer
        .map(|anyway| (anyway, Close::Back))
        .or(close.map(|how| (false, how)))
}

/// Where the question of `size` goes: under `stop`, to its trailing edge, or over it where
/// there is no room below; inside `pane`.
fn question_at(stop: Rect, pane: Rect, size: egui::Vec2) -> Pos2 {
    const GAP: f32 = 4.0;
    let x = if winui::rtl() {
        stop.left()
    } else {
        stop.right() - size.x
    };
    let below = stop.bottom() + GAP;
    let y = if below + size.y > pane.bottom() - 8.0 {
        stop.top() - GAP - size.y
    } else {
        below
    };
    let keep = |v: f32, lo: f32, hi: f32| v.min(hi - 8.0).max(lo + 8.0).round();
    pos2(
        keep(x, pane.left(), pane.right() - size.x),
        keep(y, pane.top(), pane.bottom() - size.y),
    )
}

// ---- the selection bar -----------------------------------------------------------------------

/// A command of the selection bar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BarButton {
    pub icon: &'static str,
    /// English, translated where drawn.
    pub label: &'static str,
    pub on: bool,
    /// Why it is greyed, or what it does beyond its label.
    pub tip: Option<&'static str>,
    pub danger: bool,
    /// It opens a menu: whether that is open.
    pub menu: Option<bool>,
}

/// The selection bar as drawn: where it is, its buttons (on screen), the one pressed.
pub struct Bar {
    pub rc: Rect,
    pub buttons: Vec<Rect>,
    pub pressed: Option<usize>,
}

const BAR_PAD: (f32, f32) = (14.0, 6.0);
const BUTTON_H: f32 = 32.0;
const BUTTON_PAD: f32 = 10.0;

/// The bar floating at the bottom of `area` (the list, English), centred: "N selected", the
/// commands, a rule, then the last one, Clear the selection, as its ×. Where their words have
/// no room, the commands are icons. `keys`: the one that has the keys, ringed.
pub fn selection_bar(
    ui: &mut Ui,
    area: Rect,
    n: usize,
    commands: &[BarButton],
    keys: Option<usize>,
) -> Bar {
    let p = ui.painter().clone();
    let c = crate::theme::colors();
    let said = crate::i18n::tn(n as u64, "{n} selected", "{n} selected");
    let word_w = |b: &BarButton| {
        let w = width(&p, &regular(TEXT_SIZE), crate::i18n::t(b.label));
        2.0 * BUTTON_PAD + 15.0 + 7.0 + w
    };
    let last = commands.len() - 1;
    let count_w = |s: &str| width(&p, &medium(TEXT_SIZE), s);
    let total = |words: bool, count: &str| {
        let buttons: f32 = commands[..last]
            .iter()
            .map(|b| if words { word_w(b) } else { BUTTON_H } + 2.0)
            .sum();
        BAR_PAD.0 + count_w(count) + 10.0 + buttons + 6.0 + 1.0 + 6.0 + TOOL + BAR_PAD.1
    };
    let room = area.width() - 16.0;
    let words = total(true, &said) <= room;
    // Narrower still, beside a wide details pane: the number alone.
    let count = if words || total(false, &said) <= room {
        said.clone()
    } else {
        crate::i18n::integer(n as u64)
    };
    let w = total(words, &count).ceil();
    let rc = Rect::from_min_size(
        pos2(
            (area.center().x - w / 2.0).round().max(area.left() + 8.0),
            area.bottom() - BAR_UP - BAR_H,
        ),
        vec2(w, BAR_H),
    );
    // It takes the pointer: a click on it isn't the row's under it.
    let br = ui.interact(
        winui::rect(rc),
        egui::Id::unique("selection-bar"),
        winui::pointer_only(),
    );
    // i18n: the selection bar, to screen readers: a toolbar of commands for the selected downloads
    winui::expose(
        &br,
        egui::Role::Toolbar,
        crate::i18n::t("Selected downloads"),
        true,
        None,
    );
    float(&p, winui::rect(rc));
    let mid = rc.center().y;
    let x = rc.left() + BAR_PAD.0;
    text_font(&p, medium(TEXT_SIZE), x, base(mid), &count, winui::TEXT());
    let mut x = x + count_w(&count) + 10.0;
    let counted = Rect::from_min_max(rc.min, pos2(x, rc.bottom()));
    winui::readable(ui, winui::rect(counted), "selection-count", &said);
    let mut out = Bar {
        rc: winui::rect(rc),
        buttons: Vec::new(),
        pressed: None,
    };
    let bar_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(winui::rect(rc))
            .accessibility_parent(br.id),
    );
    for (k, b) in commands.iter().enumerate() {
        let (w, h) = match (k == last, words) {
            (true, _) => (TOOL, TOOL),
            (false, true) => (word_w(b), BUTTON_H),
            (false, false) => (BUTTON_H, BUTTON_H),
        };
        if k == last {
            x += 4.0;
            fill_l(&p, x, mid - 10.0, x, mid + 9.0, c.list_grid);
            x += 1.0 + 6.0;
        }
        let brc = Rect::from_min_size(pos2(x, mid - h / 2.0), vec2(w, h));
        x += w + 2.0;
        let sense = if b.on {
            winui::pointer_only()
        } else {
            egui::Sense::hover()
        };
        let id = egui::Id::unique(("selection-bar", b.label));
        let resp = bar_ui.interact(winui::rect(brc), id, sense);
        let label = crate::i18n::t(b.label);
        winui::expose(&resp, egui::Role::Button, label, b.on, None);
        if let Some(open) = b.menu {
            opens(ui, &resp, egui::accesskit::HasPopup::Menu, open);
        }
        if let Some(tip) = b.tip {
            let tip = crate::i18n::t(tip);
            ui.ctx()
                .accesskit_node_builder(resp.id, |n| n.set_description(tip));
        }
        if b.on {
            wash(&p, brc, &resp, b.menu == Some(true));
        }
        let ink = if !b.on {
            winui::TEXT_DISABLED()
        } else if b.danger {
            winui::ERROR()
        } else if k == last {
            c.text_secondary
        } else {
            winui::TEXT()
        };
        let shown = words && k != last;
        let ic = if shown {
            pos2(brc.left() + BUTTON_PAD + 7.5, mid)
        } else {
            brc.center()
        };
        icon(ui, &p, b.icon, ic, 16.0, ink, b.on);
        if shown {
            let tx = brc.left() + BUTTON_PAD + 15.0 + 7.0;
            text_font(&p, regular(TEXT_SIZE), tx, base(mid), label, ink);
        }
        if keys == Some(k) {
            winui::focus_ring_round(&p, winui::rect(brc), radius());
        }
        let resp = if b.menu.is_some() {
            winui::opener_click(ui, resp)
        } else {
            resp
        };
        if resp.clicked() {
            out.pressed = Some(k);
        }
        out.buttons.push(winui::rect(brc));
        // What the words don't say: the label where it isn't drawn, the reason or the scope.
        let tip = match (shown, b.tip) {
            (true, tip) => tip.map(|t| crate::i18n::t(t).to_owned()),
            (false, None) => Some(label.to_owned()),
            (false, Some(t)) => Some(format!("{label}\n{}", crate::i18n::t(t))),
        };
        if let Some(tip) = tip {
            resp.on_hover_text(tip);
        }
    }
    out
}

// ---- the empty views -------------------------------------------------------------------------

/// What an empty list says.
pub struct Empty<'a> {
    /// The first start: with its ring over the title.
    pub first: bool,
    pub title: &'a str,
    /// English, translated where drawn.
    pub why: Option<&'static str>,
    /// Each button's label (English) and its key; the first is the one to press.
    pub buttons: &'a [(&'static str, Option<&'static str>)],
}

/// Draws it centred in `body` (the rows' area, English); `keys`: the button that has the keys.
/// The button pressed.
pub fn empty(ui: &mut Ui, body: Rect, e: &Empty, keys: Option<usize>) -> Option<usize> {
    const MARK: f32 = 44.0;
    const LINE: f32 = 20.0;
    const BUTTON: f32 = 32.0;
    let p = ui.painter().clone();
    let c = crate::theme::colors();
    let room = (body.width() - 32.0).max(80.0);
    let gap = if e.first { 14.0 } else { 10.0 };
    let bold = |size: f32| egui::FontId::new(size, egui::FontFamily::Name("tahoma-bold".into()));
    let title_font = bold(if e.first { 16.0 } else { 15.0 });
    let title = winui::ellipsize(&p, &title_font, e.title, room);
    let lines = e.why.map_or(Vec::new(), |why| {
        let most = if e.first { 400.0 } else { 380.0 };
        winui::wrap_lines_font(&p, regular(TEXT_SIZE), crate::i18n::t(why), room.min(most))
    });
    let why_h = if lines.is_empty() {
        0.0
    } else {
        gap + lines.len() as f32 * LINE
    };
    let mark_h = if e.first { MARK + gap } else { 0.0 };
    let above_buttons = if lines.is_empty() { gap } else { gap + 6.0 };
    let h = mark_h + LINE + why_h + above_buttons + BUTTON;
    let cx = body.center().x;
    let mut y = (body.center().y - h / 2.0).max(body.top() + 16.0).round();
    if e.first {
        let rc = Rect::from_min_size(pos2((cx - MARK / 2.0).round(), y), vec2(MARK, MARK));
        crate::glyph::first_start(&p, winui::rect(rc), c.list_grid, c.accent);
        y += MARK + gap;
    }
    let tw = width(&p, &title_font, &title);
    let drawn = text_font(
        &p,
        title_font,
        cx - tw / 2.0,
        y + 15.0,
        &title,
        winui::TEXT(),
    );
    if title != e.title {
        winui::full_on_hover(ui, drawn, "list-empty", e.title);
    }
    winui::readable(ui, drawn, "list-empty-title", e.title);
    y += LINE;
    if !lines.is_empty() {
        y += gap;
        let font = regular(TEXT_SIZE);
        let top = y;
        for line in &lines {
            let w = width(&p, &font, line);
            text_font(
                &p,
                font.clone(),
                cx - w / 2.0,
                y + 14.0,
                line,
                c.text_secondary,
            );
            y += LINE;
        }
        let rc = Rect::from_min_max(pos2(cx - room / 2.0, top), pos2(cx + room / 2.0, y));
        winui::readable(ui, winui::rect(rc), "list-empty-why", &lines.join(" "));
    }
    y += above_buttons;
    let label_w = |label: &str, key: Option<&'static str>| {
        let key = key.map_or(0.0, |k| {
            8.0 + width(&p, &numbers(COUNT), &crate::chrome::key_label(k))
        });
        24.0 + width(&p, &medium(TEXT_SIZE), crate::i18n::t(label)) + key
    };
    let widths: Vec<f32> = e.buttons.iter().map(|(l, k)| label_w(l, *k)).collect();
    let total: f32 = widths.iter().sum::<f32>() + 8.0 * (widths.len() as f32 - 1.0).max(0.0);
    // Side by side where they fit, else one under the other.
    let stacked = total > room;
    let mut x = (cx - total / 2.0).round();
    let mut pressed = None;
    for (k, ((label, key), w)) in e.buttons.iter().zip(&widths).enumerate() {
        if stacked {
            x = (cx - w / 2.0).round();
        }
        let rc = Rect::from_min_size(pos2(x, y), vec2(*w, BUTTON));
        let resp = ui.interact(
            winui::rect(rc),
            egui::Id::unique(("list-empty", k)),
            winui::pointer_only(),
        );
        let label = crate::i18n::t(label);
        winui::expose(&resp, egui::Role::Button, label, true, None);
        wash(&p, rc, &resp, false);
        // The one to press in the accent, another quiet.
        let ink = if k == 0 { c.accent } else { c.text_secondary };
        let tx = rc.left() + 12.0;
        let base_y = base(rc.center().y);
        text_font(&p, medium(TEXT_SIZE), tx, base_y, label, ink);
        if let Some(key) = key {
            let said = crate::chrome::key_label(key);
            let kx = rc.right() - 12.0 - width(&p, &numbers(COUNT), &said);
            text_font(&p, numbers(COUNT), kx, base_y, &said, c.text_secondary);
            ui.ctx()
                .accesskit_node_builder(resp.id, |n| n.set_keyboard_shortcut(said));
        }
        if keys == Some(k) {
            winui::focus_ring_round(&p, winui::rect(rc), radius());
        }
        if resp.clicked() {
            pressed = Some(k);
        }
        if stacked {
            y += BUTTON + 4.0;
        } else {
            x += w + 8.0;
        }
    }
    pressed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::panes::Stop;

    /// Two frames of `draw` in a 1000 x 500 window: the texts painted with their places, and the
    /// AccessKit nodes.
    fn drawn(mut draw: impl FnMut(&mut Ui)) -> (Vec<(String, Pos2)>, Vec<egui::accesskit::Node>) {
        let _fonts = crate::theme::font_tests();
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut got = (Vec::new(), Vec::new());
        for _ in 0..2 {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 500.0))),
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| draw(ui));
            out.textures_delta.clear();
            let texts = out.shapes.iter().filter_map(|s| match &s.shape {
                egui::Shape::Text(t) => Some((t.galley.job.text.clone(), t.pos)),
                _ => None,
            });
            let nodes = out.platform_output.accesskit_update.expect("on").nodes;
            got = (texts.collect(), nodes.into_iter().map(|(_, n)| n).collect());
        }
        got
    }

    fn pill(left: Option<&str>) -> views::Pill {
        views::Pill {
            rate: "8.4 MB/s".into(),
            left: left.map(str::to_owned),
            idle: false,
            tip: "8.4 MB/s in total".into(),
        }
    }

    /// The pill paints its rate, then its time left after the rule, inside its own width; the
    /// header's parts are tabs, a status and buttons for screen readers.
    #[test]
    fn the_header_paints_the_pill_and_names_its_parts() {
        let tabs = [(View::All, 12), (View::Errors, 3)];
        for left in [None, Some("22m")] {
            let pill = pill(left);
            let (texts, nodes) = drawn(|ui| {
                let h = Header {
                    tabs: &tabs,
                    view: View::All,
                    kind: TypeFilter::Video,
                    pill: &pill,
                    narrow: false,
                    keys: Some(Stop::Header),
                    press: None,
                    type_open: false,
                    display_open: false,
                };
                let band = Rect::from_min_size(Pos2::ZERO, vec2(1000.0, HEADER_H));
                header(ui, band, &h);
            });
            let x = |s: &str| texts.iter().find(|(t, _)| t == s).map(|(_, p)| p.x);
            let rate = x("8.4 MB/s").expect("the rate");
            assert_eq!(x("22m").is_some(), left.is_some());
            if let Some(time) = x("22m") {
                assert!(time > rate + 2.0 * PILL_GAP, "{rate} {time}");
            }
            use egui::accesskit::Role;
            let find = |role: Role| -> Vec<String> {
                let of = nodes.iter().filter(|n| n.role() == role);
                let mut names: Vec<String> = of
                    .map(|n| n.label().unwrap_or_default().to_owned())
                    .collect();
                names.sort();
                names
            };
            assert_eq!(
                find(Role::Tab),
                ["All, 12 downloads", "Errors, 3 downloads"]
            );
            for n in nodes.iter().filter(|n| n.role() == Role::Tab) {
                let all = n.label() == Some("All, 12 downloads");
                assert_eq!((n.is_selected(), n.toggled()), (Some(all), None));
            }
            assert_eq!(find(Role::Status), ["8.4 MB/s in total"]);
            assert_eq!(find(Role::Button), ["Display options", "Type: Videos"]);
        }
    }

    /// Where its words have no room the selection bar keeps its commands as icons, inside the
    /// list, each still named.
    #[test]
    fn the_selection_bar_folds_to_icons() {
        let button = |icon, label, danger| BarButton {
            icon,
            label,
            on: true,
            tip: None,
            danger,
            menu: None,
        };
        let mut cmds = [
            button("tb-stop", "Stop", false),
            button("tb-resume", "Resume", false),
            button("tb-delete", "Delete", true),
            button("ui-close", "Clear the selection", false),
        ];
        cmds[1].menu = Some(true);
        for (w, words) in [(900.0, true), (260.0, false)] {
            let mut places = Vec::new();
            let (texts, nodes) = drawn(|ui| {
                let area = Rect::from_min_size(Pos2::ZERO, vec2(w, 400.0));
                let bar = selection_bar(ui, area, 2, &cmds, None);
                assert!(area.contains_rect(bar.rc), "{:?} in {w}", bar.rc);
                places = bar.buttons;
            });
            assert_eq!(texts.iter().any(|(t, _)| t == "Stop"), words, "{w}");
            let count = if words { "2 selected" } else { "2" };
            assert!(texts.iter().any(|(t, _)| t == count), "{w}");
            assert!(
                places
                    .iter()
                    .all(|b| b.width() >= 28.0 && b.height() >= 28.0)
            );
            assert!(places.windows(2).all(|p| p[0].right() <= p[1].left()));
            let menu = nodes.iter().find(|n| n.label() == Some("Resume"));
            assert_eq!(
                menu.and_then(|n| n.is_expanded()),
                Some(true),
                "its menu is open"
            );
            for name in ["Stop", "Delete", "Clear the selection"] {
                assert!(nodes.iter().any(|n| n.label() == Some(name)), "{name}");
            }
        }
    }

    /// The question stays in the pane: under its Stop, or over it at the bottom.
    #[test]
    fn the_question_keeps_inside_the_pane() {
        let pane = Rect::from_min_size(pos2(50.0, 100.0), vec2(700.0, 400.0));
        let size = vec2(340.0, 120.0);
        for y in [110.0, 250.0, 470.0] {
            for x in [60.0, 400.0, 720.0] {
                let stop = Rect::from_min_size(pos2(x, y), vec2(28.0, 28.0));
                let at = Rect::from_min_size(question_at(stop, pane, size), size);
                assert!(pane.contains_rect(at), "{at:?}");
                assert!(!at.intersects(stop), "{at:?} on {stop:?}");
            }
        }
    }
}
