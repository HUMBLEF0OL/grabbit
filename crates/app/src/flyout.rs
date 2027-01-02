//! The flyout (plan 14f): a small window over the notification area with the downloads started
//! while the main window is hidden there. It opens by itself on such a start, never taking the
//! keys from the program in front, and from the tray menu's "Downloads" with them.
//!
//! [`Flyout`] keeps which downloads it shows and how it is open; `App::flyout` gives it what to
//! draw ([`View`]) and carries out what was pressed ([`Event`]). Drawn plainly with the widgets
//! every window shares: its look is plan 14g's.

use std::collections::HashSet;

use egui::{Pos2, Rect, Response, Sense, Ui, ViewportId, pos2, vec2};

use crate::glyph::Glyph;
use crate::progress::dock::{named, say_name};
use crate::views::{MainFile, RowCmd, State};
use crate::winui::{self, ButtonKind};

/// Its width, and the height the screen's work area keeps free of it.
pub const W: f32 = 384.0;
const SPARE: f32 = 96.0;
/// How far it stays from the work area's edges.
const MARGIN: f32 = 12.0;
const PAD: f32 = 14.0;
const HEADER_H: f32 = 44.0;
const TEXT_X: f32 = PAD + crate::glyph::SIDE + 10.0;
/// A row's room over and under what it says, its name's line and the others'.
const ROW_PAD: f32 = 9.0;
const NAME_H: f32 = 18.0;
const LINE_H: f32 = 17.0;
const BUTTON_H: f32 = 26.0;
/// A command on a line of its own under the row's text, and the question's answers.
const UNDER_H: f32 = BUTTON_H + 8.0;
const EMPTY_H: f32 = 56.0;
const LINK_H: f32 = 38.0;
const CHECK_H: f32 = 32.0;

/// What one row shows.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub id: u64,
    pub name: String,
    pub state: State,
    pub glyph: Glyph,
    /// The line under its name.
    pub text: String,
    /// The row to screen readers, "<name>, <state>".
    pub spoken: String,
    /// The download's file, as last looked for.
    pub main: Option<MainFile>,
    /// Why Open folder opened nothing.
    pub told: Option<String>,
    /// Stop's question, asked in the row: the server can't resume this download.
    pub ask: Option<String>,
}

/// Everything the flyout shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct View {
    pub rows: Vec<Row>,
    /// The rows' download rates together, none when nothing comes.
    pub rate: Option<String>,
    /// The footer's "2 waiting in Main download queue".
    pub waiting: Option<String>,
    /// "Show this when a download starts".
    pub by_itself: bool,
}

/// What was pressed in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Close,
    /// Open the list: the main window as it was left.
    OpenList,
    /// A row's name: the download in the list.
    Show(u64),
    Command(u64, RowCmd),
    /// Stop's question answered: Stop anyway, or (false) Keep downloading.
    Answer(u64, bool),
    ByItself(bool),
}

/// The flyout while it is open.
#[derive(Default)]
struct Open {
    /// Opened from the tray: it shows every running download too.
    all: bool,
    /// The downloads `all` brought in, kept until it closes.
    extra: HashSet<u64>,
    /// It has had the keys: losing them closes it, and Escape is its own.
    active: bool,
    /// It is to take the keys once it is on the screen.
    take_keys: bool,
    /// Its window was made to take the keys as it is shown (a window keeps how it was made).
    made_active: Option<bool>,
    /// The download whose Stop asks.
    ask: Option<u64>,
    /// Keep downloading takes the keys as the question comes.
    ask_new: bool,
    scroll: f32,
    /// How high it was last drawn.
    height: f32,
    /// The row whose command has the keys, and that command: another in its place keeps them.
    keys: Option<(u64, egui::Id)>,
    /// The row control with the keys in the last pass: another one is scrolled into sight.
    seen: Option<egui::Id>,
}

impl Open {
    /// Did it lose the keys it had, `focused` as its window says now?
    fn loses(&mut self, focused: Option<bool>) -> bool {
        self.active |= focused == Some(true);
        self.active && focused == Some(false)
    }
}

/// Which downloads the flyout shows, and how it is open.
#[derive(Default)]
pub struct Flyout {
    open: Option<Open>,
    /// Downloads in the order they started.
    started: Vec<u64>,
    /// The ones started while the main window was hidden, until the flyout closes on them.
    set: HashSet<u64>,
    /// Open folder was pressed for these: a folder gone is said in their row.
    pub told: Vec<u64>,
    /// Made-up downloads (`/show flyout:`).
    pub scene: Option<crate::listscene::FlyoutScene>,
}

impl Flyout {
    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    /// Download `id` started; `joins`: by the user, with the main window hidden. One started
    /// again keeps its place while it is a row.
    pub fn started(&mut self, id: u64, joins: bool) {
        let row =
            self.set.contains(&id) || self.open.as_ref().is_some_and(|o| o.extra.contains(&id));
        if !(row && self.started.contains(&id)) {
            self.started.retain(|x| *x != id);
            self.started.push(id);
        }
        if joins {
            self.set.insert(id);
        }
    }

    /// Opened by a start: without the keys. One that is open stays as it is.
    pub fn open_by_itself(&mut self) {
        self.scene = None;
        self.open.get_or_insert_default();
    }

    /// Opened from the tray: with every running download, and the keys.
    pub fn open_from_tray(&mut self) {
        self.scene = None;
        let o = self.open.get_or_insert_default();
        (o.all, o.take_keys) = (true, true);
        // Open already, it lost the keys to the tray's menu: that is no click elsewhere.
        o.active = false;
    }

    /// Made-up downloads shown, `ask` the one whose Stop asks.
    pub fn open_scene(&mut self, scene: crate::listscene::FlyoutScene, ask: Option<u64>) {
        self.scene = Some(scene);
        self.open = Some(Open {
            ask,
            ask_new: true,
            ..Open::default()
        });
    }

    /// Closed: of its rows only those `stays` names (running, or waiting to run) are kept for the
    /// next time. Closed already, the ones that ended since go (the main window shows them).
    pub fn close(&mut self, stays: impl Fn(u64) -> bool) {
        self.open = None;
        self.told.clear();
        // A picture's rows are none of the user's.
        if self.scene.take().is_none() {
            self.set.retain(|id| stays(*id));
        }
    }

    /// The downloads it shows now, in start order; `running` are the ones that run, `known` every
    /// one in the list (the others are forgotten).
    pub fn ids(&mut self, running: &[u64], known: &HashSet<u64>) -> Vec<u64> {
        for id in running {
            if !self.started.contains(id) {
                self.started.push(*id);
            }
        }
        self.started.retain(|id| known.contains(id));
        self.set.retain(|id| known.contains(id));
        let none = HashSet::new();
        let extra = match &mut self.open {
            Some(o) => {
                if o.all {
                    o.extra.extend(running);
                }
                &o.extra
            }
            None => &none,
        };
        self.started
            .iter()
            .copied()
            .filter(|id| self.set.contains(id) || extra.contains(id))
            .collect()
    }

    /// Stop was pressed on `id`, whose server can't resume it: asked in its row.
    pub fn ask(&mut self, id: u64) {
        if let Some(o) = &mut self.open {
            (o.ask, o.ask_new) = (Some(id), true);
        }
    }

    pub fn answered(&mut self) {
        if let Some(o) = &mut self.open {
            o.ask = None;
        }
    }

    /// The download Stop asks about.
    pub fn asking(&self) -> Option<u64> {
        self.open.as_ref().and_then(|o| o.ask)
    }

    /// Its window, drawn; what was pressed in it.
    pub fn show(&mut self, ctx: &egui::Context, view: &View) -> Option<Event> {
        let open = self.open.as_mut()?;
        // i18n: window title: the small window over the notification area with the downloads now running
        let title = crate::i18n::t("Downloads");
        let vid = ViewportId::from_hash_of("flyout");
        // Where it goes, in pixels: [`place`] has the last word once its window is there.
        let area = (!crate::offscreen())
            .then(|| crate::win32::screens().first().map(|(_, work)| *work))
            .flatten();
        let ppp = ctx.pixels_per_point();
        let height = if open.height > 0.0 {
            open.height
        } else {
            HEADER_H + LINK_H + CHECK_H
        };
        let at = match area {
            Some([_, _, r, b]) => pos2(
                r as f32 / ppp - MARGIN - W,
                b as f32 / ppp - MARGIN - height,
            ),
            // Off-screen test copies: beside the main window, off the screens too.
            None => crate::dialogs::main_rect(ctx).map_or(pos2(0.0, 0.0), |m| m.min),
        };
        let keys = open.take_keys && !crate::offscreen();
        let builder = crate::quiet(
            crate::chrome::popup_viewport(title)
                .with_active(*open.made_active.get_or_insert(keys))
                .with_position(at)
                .with_inner_size(vec2(W, height)),
        );
        let (mut styled, mut event, mut lost) = (false, None, false);
        ctx.show_viewport_immediate(vid, builder, |ui, _| {
            styled = crate::chrome::style_popup(title, crate::chrome::PopupLook::Floating);
            let focused = ui.input(|i| i.viewport().focused);
            lost = open.loses(focused);
            let max = area.map_or(f32::INFINITY, |[_, t, _, b]| {
                (b - t) as f32 / ui.ctx().pixels_per_point() - SPARE
            });
            let close = ui.input(|i| i.viewport().close_requested());
            event = draw(ui, open, view, max);
            if close {
                event = Some(Event::Close);
            }
        });
        if open.height != height {
            ctx.request_repaint();
        }
        if let Some(area) = area {
            place(title, area, ctx.input_for(vid, |i| i.pixels_per_point));
        }
        if styled {
            crate::chrome::show_popup(ctx, vid);
        }
        if keys {
            open.take_keys = false;
            ctx.send_viewport_cmd_to(vid, egui::ViewportCommand::Focus);
        }
        event.or(lost.then_some(Event::Close))
    }
}

/// The window put at the bottom right of work area `area`, in pixels, whatever the scales of the
/// screens; where it is already, nothing is asked of Windows.
fn place(title: &str, area: [i32; 4], ppp: f32) {
    let Some(([l, t, r, b], _)) = crate::win32::window_rect(title) else {
        return;
    };
    let (x, y) = corner(area, [r - l, b - t], (MARGIN * ppp).round() as i32);
    if (x, y) != (l, t) {
        crate::win32::move_window(title, x, y);
    }
}

/// The top left of a window of `size` in the bottom right corner of `area`, `margin` from its
/// edges, never above or left of it.
fn corner([l, t, r, b]: [i32; 4], [w, h]: [i32; 2], margin: i32) -> (i32, i32) {
    ((r - margin - w).max(l), (b - margin - h).max(t))
}

/// The rows' order: what failed, what finished (and shares), then the rest; each as they started.
pub fn order(rows: &mut [Row]) {
    rows.sort_by_key(|r| match r.state {
        s if s.is_error() => 0,
        State::Complete | State::Sharing => 1,
        _ => 2,
    });
}

/// Its title: "1 error, 1 complete, 2 downloading, 1 stopped", or "Downloads" with no rows.
pub fn title(states: &[State]) -> String {
    let n = |f: &dyn Fn(State) -> bool| states.iter().filter(|s| f(**s)).count() as u64;
    let parts = [
        // i18n: the downloads window's title: how many failed
        (n(&|s| s.is_error()), ("{n} error", "{n} errors")),
        (
            n(&|s| matches!(s, State::Complete | State::Sharing)),
            // i18n: the downloads window's title: how many finished
            ("{n} complete", "{n} complete"),
        ),
        (
            n(&|s| matches!(s, State::Downloading | State::Checking)),
            ("{n} downloading", "{n} downloading"),
        ),
        // i18n: the downloads window's title: how many are stopped
        (n(&|s| s == State::Stopped), ("{n} stopped", "{n} stopped")),
    ];
    let said: Vec<String> = parts
        .into_iter()
        .filter(|(n, _)| *n > 0)
        .map(|(n, (one, many))| crate::i18n::tn(n, one, many))
        .collect();
    if said.is_empty() {
        crate::i18n::t("Downloads").to_owned()
    } else {
        said.join(", ")
    }
}

/// The footer's count of the waiting downloads, each with its queue if it is in one: "2 waiting in
/// <queue>", "3 waiting in queues", "3 waiting" when one is in none; None when nothing waits.
pub fn waiting(queues: &[Option<&str>]) -> Option<String> {
    let first = queues.first()?;
    let n = queues.len() as u64;
    Some(if queues.contains(&None) {
        // i18n: the downloads window's footer: how many downloads wait to start
        crate::i18n::tn(n, "{n} waiting", "{n} waiting")
    } else if queues.iter().all(|q| q == first) {
        crate::i18n::fmt(
            // i18n: the downloads window's footer: {n} downloads wait in the queue named {queue}
            crate::i18n::t("{n} waiting in {queue}"),
            &[
                ("n", &n.to_string()),
                ("queue", &crate::i18n::isolate(first.unwrap_or_default())),
            ],
        )
    } else {
        // i18n: the downloads window's footer: how many downloads wait in several queues
        crate::i18n::tn(n, "{n} waiting in queues", "{n} waiting in queues")
    })
}

/// A row's commands in order; true: shown as its icon alone. The first is the named one. A
/// finished download's are Open and Open folder (a sharing one's too), Open folder alone when it
/// has no file to open.
pub fn commands(state: State, main: Option<&MainFile>) -> Vec<(RowCmd, bool)> {
    match state {
        State::Complete | State::Sharing if MainFile::opens(main) => {
            vec![(RowCmd::Open, false), (RowCmd::OpenFolder, true)]
        }
        State::Complete | State::Sharing => vec![(RowCmd::OpenFolder, false)],
        _ => vec![(crate::views::primary(state, main), false)],
    }
}

/// How a row is laid out: its wrapped lines and its height.
struct Laid {
    text: Vec<String>,
    told: Vec<String>,
    ask: Vec<String>,
    /// Its commands, each with its width, and whether they are on a line of their own.
    buttons: Vec<(RowCmd, bool, f32)>,
    under: bool,
    h: f32,
}

fn lay(p: &egui::Painter, row: &Row, right: f32) -> Laid {
    let buttons: Vec<(RowCmd, bool, f32)> = commands(row.state, row.main.as_ref())
        .into_iter()
        .map(|(c, icon)| {
            let w = if icon {
                BUTTON_H
            } else {
                winui::icon_label_button_width(p, c.label())
            };
            (c, icon, w)
        })
        .collect();
    let under = row.state.is_error();
    let whole = right - TEXT_X - 4.0;
    let lines = |s: &Option<String>| {
        s.as_ref()
            .map_or(Vec::new(), |s| winui::wrap_lines(p, s, whole))
    };
    let text = if under {
        winui::wrap_lines(p, &row.text, whole)
    } else {
        vec![row.text.clone()]
    };
    let (told, ask) = (lines(&row.told), lines(&row.ask));
    let mut h = 2.0 * ROW_PAD + NAME_H + LINE_H * (text.len() + told.len() + ask.len()) as f32;
    if under {
        h += UNDER_H;
    }
    if !ask.is_empty() {
        h += UNDER_H;
    }
    Laid {
        text,
        told,
        ask,
        buttons,
        under,
        h,
    }
}

/// The flyout in its window, no higher than `max` (its rows scroll).
fn draw(ui: &mut Ui, open: &mut Open, view: &View, max: f32) -> Option<Event> {
    let c = crate::theme::colors();
    let p = ui.painter().clone();
    let o = ui.max_rect().min;
    let _surface = winui::Surface::enter(o.x, o.x + W);
    p.rect_filled(ui.max_rect(), 0.0, winui::BG());
    let mut event = None;
    // egui gives up the focus on Escape by itself: the key is read, and taken, here.
    if winui::take_key(ui, egui::Key::Escape) {
        event = Some(match open.ask {
            Some(id) => Event::Answer(id, false),
            None => Event::Close,
        });
    }

    // The header: its title, the rate, Close (the first Tab stop).
    let at = winui::rect(Rect::from_min_size(
        pos2(o.x + W - 8.0 - 28.0, o.y + 8.0),
        vec2(28.0, 28.0),
    ));
    // i18n: a button that closes the small downloads window
    let close = crate::i18n::mark("Close");
    if winui::icon_only_button(ui, at, "ui-close", close, true).clicked() {
        event = Some(Event::Close);
    }
    let states: Vec<State> = view.rows.iter().map(|r| r.state).collect();
    let said = title(&states);
    let mut end = o.x + W - 44.0;
    if let Some(rate) = &view.rate {
        let w = winui::text_width(&p, rate);
        let drawn = winui::text(&p, end - w, o.y + 27.0, rate, c.text_secondary);
        winui::readable(ui, drawn, "flyout-rate", rate);
        end -= w + 10.0;
    }
    one_line(
        ui,
        "flyout-title",
        winui::tahoma_bold(),
        pos2(o.x + PAD, o.y + 27.0),
        end,
        &said,
        winui::TEXT(),
    );
    winui::rule(&p, o, 0.0, HEADER_H - 1.0, W);

    // The rows, scrolled when the screen has no room for them all.
    let footer = CHECK_H + LINK_H;
    let room = (max - HEADER_H - footer).max(ROW_PAD + NAME_H);
    let mut right = W - PAD;
    let mut laid: Vec<Laid> = view.rows.iter().map(|r| lay(&p, r, right)).collect();
    let mut total: f32 = laid.iter().map(|l| l.h).sum();
    if view.rows.is_empty() {
        total = EMPTY_H;
    }
    let scrolls = total > room;
    if scrolls {
        right -= crate::scrollbar::THICK;
        laid = view.rows.iter().map(|r| lay(&p, r, right)).collect();
        total = laid.iter().map(|l| l.h).sum::<f32>().max(total);
    }
    let shown = total.min(room).round();
    let body = Rect::from_min_size(o + vec2(0.0, HEADER_H), vec2(W, shown));
    if scrolls && ui.rect_contains_pointer(winui::rect(body)) {
        open.scroll += winui::wheel_rows(ui, LINE_H, shown / LINE_H) * LINE_H;
    }
    open.scroll = open.scroll.clamp(0.0, (total - shown).max(0.0)).round();
    if view.rows.is_empty() {
        // i18n: the small downloads window with no downloads in it
        let none = crate::i18n::t("Nothing is downloading");
        let x = o.x + (W - winui::text_width(&p, none)) / 2.0;
        let drawn = winui::text(&p, x, body.center().y + 4.0, none, c.text_secondary);
        winui::readable(ui, drawn, "flyout-empty", none);
    }
    let mut rows = ui.new_child(egui::UiBuilder::new().max_rect(ui.max_rect()));
    rows.set_clip_rect(ui.clip_rect().intersect(winui::rect(body)));
    let mut y = body.top() - open.scroll;
    let mut focused = None;
    for (row, l) in view.rows.iter().zip(&laid) {
        let rc = Rect::from_min_size(pos2(o.x, y), vec2(right + PAD, l.h));
        let (pressed, ids) = draw_row(&mut rows, open, row, l, rc, right);
        event = pressed.or(event);
        if let Some(id) = ids.iter().find(|id| ui.memory(|m| m.has_focus(**id))) {
            focused = Some((*id, rc));
        }
        y += l.h;
    }
    open.ask_new = false;
    // A row's control that got the keys out of sight is scrolled to.
    if let Some((id, rc)) = focused
        && open.seen != Some(id)
    {
        let (over, under) = (body.top() - rc.top(), rc.bottom() - body.bottom());
        if over > 0.0 {
            open.scroll -= over;
        } else if under > 0.0 {
            open.scroll += under;
        }
        if over > 0.0 || under > 0.0 {
            ui.ctx().request_repaint();
        }
    }
    open.seen = focused.map(|(id, _)| id);
    if scrolls {
        let track = Rect::from_min_max(
            pos2(body.right() - crate::scrollbar::THICK, body.top()),
            body.max,
        );
        let id = egui::Id::unique("flyout-scroll");
        let track = winui::rect(track);
        if crate::scrollbar::bar(ui, id, track, true, total, shown, LINE_H, &mut open.scroll) {
            ui.ctx().request_repaint();
        }
    }

    // The footer: what waits, Open the list, whether it opens by itself.
    let top = HEADER_H + shown;
    // Its controls keep the keys as the rows above change.
    let pane = winui::rect(Rect::from_min_size(o + vec2(0.0, top), vec2(W, footer)));
    let _place = winui::Place::enter(egui::Id::unique("flyout-footer"), pane.min);
    winui::rule(&p, o, 0.0, top, W);
    // i18n: a button of the small downloads window: shows Grabbit's main window, with its list
    let list = crate::i18n::mark("Open the list");
    let w = winui::button_width(&p, list, 96.0);
    let at = winui::r(o, W - PAD - w, top + 8.0, w, BUTTON_H);
    if let Some(said) = &view.waiting {
        one_line(
            ui,
            "flyout-waiting",
            winui::tahoma(),
            pos2(o.x + PAD, o.y + top + 8.0 + 17.0),
            o.x + W - PAD - w - 10.0,
            said,
            c.text_secondary,
        );
    }
    if winui::button(ui, at, list, ButtonKind::Normal, false, None).clicked() {
        event = Some(Event::OpenList);
    }
    let mut on = view.by_itself;
    winui::checkbox_light(
        ui,
        o + vec2(PAD, top + LINK_H + 6.0),
        &mut on,
        // i18n: check box of the small downloads window over the notification area: whether it opens by itself
        crate::i18n::mark("Show this when a download starts"),
        true,
    );
    if on != view.by_itself {
        event = Some(Event::ByItself(on));
    }
    open.height = top + footer;
    event
}

/// One row at `rc`, its text up to `right`; what was pressed, and its controls.
fn draw_row(
    ui: &mut Ui,
    open: &mut Open,
    row: &Row,
    l: &Laid,
    rc: Rect,
    right: f32,
) -> (Option<Event>, Vec<egui::Id>) {
    let c = crate::theme::colors();
    let p = ui.painter().clone();
    // Its controls are known by their row and what they do: they keep the keys as rows move, a
    // scroll bar comes or a text wraps.
    let pane = egui::Id::unique(("flyout-row", row.id));
    let (mut event, mut ids) = (None, Vec::new());
    let right = rc.left() + right;
    let beside: f32 = if l.under {
        0.0
    } else {
        l.buttons.iter().map(|(.., w)| w + 6.0).sum()
    };
    let text_end = right - beside;

    // The name and what it says: a button that shows the download in the list.
    let face = winui::rect(Rect::from_min_max(
        pos2(rc.left() + 6.0, rc.top() + 3.0),
        pos2(
            text_end - if beside > 0.0 { 2.0 } else { -6.0 },
            rc.top() + ROW_PAD + NAME_H + LINE_H * l.text.len() as f32 + 4.0,
        ),
    ));
    let name = ui.interact(face, pane.with("name"), Sense::click());
    winui::focus_on_press(&name);
    if name.hovered() {
        p.rect_filled(face, 4.0, c.button_hot);
    }
    let finished = matches!(row.state, State::Complete | State::Sharing);
    let secondary = c.text_secondary;
    let inks = crate::glyph::Inks {
        track: c.list_grid,
        accent: c.accent,
        error: winui::ERROR(),
        quiet: winui::MUTED(),
        mark: secondary,
        ground: winui::BG(),
    };
    let glyph = crate::glyph::place(rc.left() + PAD, rc.top() + ROW_PAD + NAME_H / 2.0);
    crate::glyph::paint(ui, &p, winui::rect(glyph), row.glyph, inks);
    let x = rc.left() + TEXT_X;
    let base = rc.top() + ROW_PAD + 13.0;
    let font = winui::tahoma();
    let shown = winui::ellipsize(&p, &font, &row.name, text_end - 4.0 - x);
    let ink = if finished { secondary } else { winui::TEXT() };
    winui::text(&p, x, base, &shown, ink);
    let ink = if row.state.is_error() {
        winui::ERROR()
    } else {
        secondary
    };
    let mut y = base + LINE_H;
    for line in &l.text {
        let line = winui::ellipsize(&p, &font, line, text_end - 4.0 - x);
        winui::text(&p, x, y, &line, ink);
        y += LINE_H;
    }
    let spoken = crate::i18n::fmt(
        // i18n: a row of the small downloads window, a button, to screen readers; {row} is "debian.iso, 38% downloading"
        crate::i18n::t("{row}. Show it in the list"),
        &[("row", &row.spoken)],
    );
    winui::expose(
        &name,
        egui::Role::Button,
        &winui::literal(&spoken),
        true,
        None,
    );
    winui::show_focus(ui, &name, face);
    let pressed = name.clicked();
    ids.push(name.id);
    // i18n: tooltip of a download's name in the small downloads window
    let tip = crate::i18n::t("Show it in the list");
    // A name cut short is whole in the tip.
    let whole = format!("{}\n{tip}", row.name);
    winui::tip(name, if shown == row.name { tip } else { &whole });
    if pressed {
        event = Some(Event::Show(row.id));
    }
    for line in &l.told {
        winui::text(&p, x, y, line, winui::ERROR());
        y += LINE_H;
    }
    if let Some(told) = &row.told {
        let at = Rect::from_min_max(
            pos2(x, y - LINE_H * (l.told.len() as f32 + 0.8)),
            pos2(right, y - 12.0),
        );
        announced(ui, at, pane.with("told"), told);
    }

    // Its commands: beside the text, or under a long one.
    let mut commands = Vec::new();
    let (mut bx, by) = if l.under {
        let by = y - 13.0 + 8.0;
        y += UNDER_H;
        (x, by)
    } else {
        let all: f32 = beside - 6.0;
        (right - all, rc.top() + ROW_PAD + 4.0)
    };
    for (k, &(cmd, icon, w)) in l.buttons.iter().enumerate() {
        let w = if l.under { w.min(right - x) } else { w };
        let at = winui::rect(Rect::from_min_size(pos2(bx, by), vec2(w, BUTTON_H)));
        bx += w + 6.0;
        let accent = k == 0 && (finished || row.state.is_error());
        let kind = if accent {
            ButtonKind::Accent
        } else {
            ButtonKind::Normal
        };
        let _place = winui::Place::enter(pane.with(cmd.label()), at.min);
        let resp = if icon {
            winui::icon_only_button(ui, at, cmd.icon(), cmd.label(), true)
        } else {
            winui::icon_label_button(ui, at, cmd.icon(), cmd.label(), kind)
        };
        say_name(&resp, named(cmd.label(), &row.name));
        if resp.clicked() {
            event = Some(Event::Command(row.id, cmd));
        }
        commands.push(resp);
    }

    // Stop's question, with its answers.
    if let Some(ask) = &row.ask {
        let top = y - 13.0;
        for line in &l.ask {
            winui::text(&p, x, y, line, winui::TEXT());
            y += LINE_H;
        }
        let at = Rect::from_min_max(pos2(x, top), pos2(right, y - 12.0));
        announced(ui, at, pane.with("ask"), ask);
        let by = y - 13.0 + 8.0;
        let keep = crate::i18n::mark("Keep downloading");
        let anyway = crate::i18n::mark("Stop anyway");
        let keep_w = winui::button_width(&p, keep, 120.0);
        let any_w = winui::button_width(&p, anyway, 96.0);
        let mut answer = |x: f32, w: f32, label: &str, kind| {
            let at = winui::rect(Rect::from_min_size(pos2(x, by), vec2(w, BUTTON_H)));
            let _place = winui::Place::enter(pane.with(label), at.min);
            winui::button(ui, at, label, kind, false, None)
        };
        let keep = answer(x, keep_w, keep, ButtonKind::Accent);
        let anyway = answer(x + keep_w + 8.0, any_w, anyway, ButtonKind::Normal);
        if open.ask_new {
            keep.request_focus();
        }
        if keep.clicked() {
            event = Some(Event::Answer(row.id, false));
        } else if anyway.clicked() {
            event = Some(Event::Answer(row.id, true));
        }
        commands.extend([keep, anyway]);
    }
    keep_keys(open, row.id, &commands);
    ids.extend(commands.iter().map(|r| r.id));
    (event, ids)
}

/// A row's command that had the keys and became another (Stop, then Resume; the question
/// answered, by Escape too, which drops egui's focus) leaves them to the row's first one.
fn keep_keys(open: &mut Open, row: u64, commands: &[Response]) {
    if let Some(r) = commands.iter().find(|r| r.has_focus()) {
        open.keys = Some((row, r.id));
        return;
    }
    let (Some((of, id)), Some(first)) = (open.keys, commands.first()) else {
        return;
    };
    if of != row {
        return;
    }
    let elsewhere = first
        .ctx
        .memory(|m| m.focused().is_some_and(|focused| focused != id));
    if elsewhere {
        open.keys = None;
    } else if !commands.iter().any(|r| r.id == id) {
        first.request_focus();
        open.keys = Some((row, first.id));
    }
}

/// `text` from `at` to English x `end` on one line: cut, it is whole on hover. To screen readers
/// it is whole either way.
fn one_line(
    ui: &Ui,
    id: &str,
    font: egui::FontId,
    at: Pos2,
    end: f32,
    text: &str,
    ink: egui::Color32,
) {
    let p = ui.painter().clone();
    let shown = winui::ellipsize(&p, &font, text, end - at.x);
    let drawn = winui::text_font(&p, font, at.x, at.y, &shown, ink);
    winui::readable(ui, drawn, id, text);
    if shown != text {
        winui::full_on_hover(ui, drawn, id, text);
    }
}

/// `text` drawn at `at`, said by a screen reader as it appears.
fn announced(ui: &Ui, at: Rect, id: egui::Id, text: &str) {
    let resp = ui.interact(winui::rect(at), id, Sense::hover());
    let said = text.to_owned();
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &said));
    resp.ctx.accesskit_node_builder(resp.id, |n| {
        n.set_live(egui::accesskit::Live::Polite);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::accesskit::{Role, TreeUpdate};
    use egui::{Event as Input, Key, Modifiers};

    fn row(id: u64, state: State) -> Row {
        Row {
            id,
            name: format!("{id}.zip"),
            state,
            glyph: Glyph::of(state, Some(0.4)),
            text: "38%".to_owned(),
            spoken: format!("{id}.zip, said"),
            main: None,
            told: None,
            ask: None,
        }
    }

    fn view(rows: Vec<Row>) -> View {
        View {
            rows,
            by_itself: true,
            ..View::default()
        }
    }

    /// The flyout drawn off a window, as the one it has.
    struct Drawn {
        ctx: egui::Context,
        open: Open,
        max: f32,
    }

    impl Drawn {
        fn new(max: f32) -> Drawn {
            let ctx = egui::Context::default();
            ctx.enable_accesskit();
            let open = Open::default();
            Drawn { ctx, open, max }
        }

        fn pass(&mut self, view: &View, events: Vec<Input>) -> (Option<Event>, TreeUpdate) {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(W, 900.0))),
                focused: true,
                events,
                ..Default::default()
            };
            let (open, max, mut out) = (&mut self.open, self.max, None);
            let mut full = self
                .ctx
                .run_ui(input, |ui| out = draw(ui, open, view, max).or(out));
            full.textures_delta.clear();
            let tree = full.platform_output.accesskit_update.expect("on");
            (out, tree)
        }

        /// A key pressed: what it did, and the name of what has the keys then.
        fn key(&mut self, view: &View, key: Key) -> (Option<Event>, Option<String>) {
            let press = Input::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            };
            let event = self.pass(view, vec![press]).0;
            let (_, tree) = self.pass(view, vec![]);
            let focused = tree.nodes.iter().find(|(id, _)| *id == tree.focus);
            let name = focused.and_then(|(_, n)| n.label()).map(str::to_owned);
            (event, name)
        }
    }

    /// Started while hidden: its rows, kept until it closes, when only what runs or waits stays.
    #[test]
    fn a_hidden_start_stays_a_row_until_it_closes() {
        let known = HashSet::from([1, 2, 3, 4]);
        let mut f = Flyout::default();
        // 1 started with the main window shown, 2 and 3 hidden.
        f.started(1, false);
        f.started(2, true);
        f.started(3, true);
        f.open_by_itself();
        assert_eq!(f.ids(&[1, 2, 3], &known), [2, 3], "by itself: its own");
        assert_eq!(f.ids(&[1], &known), [2, 3], "ended, they stay");
        f.started(2, true);
        assert_eq!(f.ids(&[1, 2], &known), [2, 3], "started again in its place");
        f.close(|id| id == 2);
        f.open_by_itself();
        assert_eq!(f.ids(&[1, 2], &known), [2], "what ended left as it closed");
        // From the tray: what runs too, kept as it ends.
        f.open_from_tray();
        assert_eq!(f.ids(&[1, 2], &known), [1, 2]);
        assert_eq!(
            f.ids(&[2, 4], &known),
            [1, 2, 4],
            "one that starts meanwhile"
        );
        f.close(|_| true);
        f.open_by_itself();
        assert_eq!(f.ids(&[1, 2, 4], &known), [2], "only its own again");
        // Off the list, it is no row.
        assert!(f.ids(&[], &HashSet::from([1])).is_empty());
    }

    /// A click elsewhere takes the keys it had; the tray's menu, as "Downloads" is picked in it,
    /// doesn't count, nor a window that never had them.
    #[test]
    fn only_lost_keys_close_it() {
        let mut f = Flyout::default();
        f.open_by_itself();
        let loses = |f: &mut Flyout, on| f.open.as_mut().unwrap().loses(Some(on));
        assert!(!loses(&mut f, false), "never had them");
        assert!(!loses(&mut f, true));
        f.open_from_tray();
        assert!(!loses(&mut f, false), "the menu had them");
        assert!(!loses(&mut f, true));
        assert!(loses(&mut f, false));
    }

    #[test]
    fn errors_come_first_then_what_finished() {
        let mut rows = vec![
            row(1, State::Downloading),
            row(2, State::Sharing),
            row(3, State::ExpiredLink),
            row(4, State::Stopped),
            row(5, State::Complete),
            row(6, State::Error),
        ];
        order(&mut rows);
        let ids: Vec<u64> = rows.iter().map(|r| r.id).collect();
        assert_eq!(ids, [3, 6, 2, 5, 1, 4]);
    }

    #[test]
    fn the_title_counts_each_state() {
        use State::*;
        assert_eq!(title(&[]), "Downloads");
        assert_eq!(
            title(&[Downloading, Checking, Downloading]),
            "3 downloading"
        );
        assert_eq!(title(&[Sharing, Complete]), "2 complete");
        assert_eq!(title(&[WebPage, Error]), "2 errors");
        assert_eq!(
            title(&[Stopped, Downloading, Complete, ExpiredLink, Downloading]),
            "1 error, 1 complete, 2 downloading, 1 stopped"
        );
    }

    #[test]
    fn the_footer_names_the_queue_all_wait_in() {
        assert_eq!(waiting(&[]), None);
        let said = |q: &[Option<&str>]| crate::i18n::os_text(&waiting(q).unwrap());
        assert_eq!(said(&[Some("Night"), Some("Night")]), "2 waiting in Night");
        assert_eq!(said(&[Some("Night"), Some("Main")]), "2 waiting in queues");
        assert_eq!(said(&[Some("Night"), None, None]), "3 waiting");
    }

    /// The named button opens the file, or the folder when there is no file to open.
    #[test]
    fn open_folder_is_the_named_button_without_a_file() {
        let none = [
            MainFile::FolderOnly,
            MainFile::Gone(String::new()),
            MainFile::FolderGone(String::new()),
        ];
        for state in [State::Complete, State::Sharing] {
            let both = [(RowCmd::Open, false), (RowCmd::OpenFolder, true)];
            assert_eq!(commands(state, None), both);
            assert_eq!(commands(state, Some(&MainFile::Main)), both);
            for main in &none {
                assert_eq!(commands(state, Some(main)), [(RowCmd::OpenFolder, false)]);
            }
        }
        for (state, cmd) in [
            (State::Downloading, RowCmd::Stop),
            (State::Stopped, RowCmd::Resume),
            (State::Error, RowCmd::Retry),
            (State::ExpiredLink, RowCmd::RefreshAddress),
            (State::WebPage, RowCmd::OpenInBrowser),
        ] {
            assert_eq!(commands(state, None), [(cmd, false)], "{state:?}");
        }
    }

    /// Tab goes Close, each row's name and commands, Open the list, the check box; Enter presses,
    /// Escape closes.
    #[test]
    fn tab_follows_the_rows() {
        let mut d = Drawn::new(900.0);
        let v = view(vec![row(1, State::Complete), row(2, State::Downloading)]);
        d.pass(&v, vec![]);
        let plain = |s: Option<String>| s.map(|s| crate::i18n::os_text(&s));
        let mut names = Vec::new();
        for _ in 0..8 {
            names.push(plain(d.key(&v, Key::Tab).1).expect("named"));
        }
        assert_eq!(
            names,
            [
                "Close",
                "1.zip, said. Show it in the list",
                "Open 1.zip",
                "Open folder 1.zip",
                "2.zip, said. Show it in the list",
                "Stop 2.zip",
                "Open the list",
                "Show this when a download starts",
            ]
        );
        assert_eq!(d.key(&v, Key::Space).0, Some(Event::ByItself(false)));
        assert_eq!(d.key(&v, Key::Escape).0, Some(Event::Close));
        let mut d = Drawn::new(900.0);
        d.pass(&v, vec![]);
        d.key(&v, Key::Tab);
        d.key(&v, Key::Tab);
        assert_eq!(d.key(&v, Key::Enter).0, Some(Event::Show(1)));
        d.key(&v, Key::Tab);
        let open = Event::Command(1, RowCmd::Open);
        assert_eq!(d.key(&v, Key::Enter).0, Some(open));
    }

    /// A row that comes, and the scroll bar with it, takes the keys from no control.
    #[test]
    fn controls_keep_the_keys_as_rows_come() {
        let few = view(vec![row(1, State::Complete)]);
        let many = view((1..=12).map(|n| row(n, State::Complete)).collect());
        // Open folder, Open the list, the check box: the 4th, 5th and 6th stops.
        for stop in 4..=6 {
            let mut d = Drawn::new(300.0);
            d.pass(&few, vec![]);
            let mut had = None;
            for _ in 0..stop {
                had = d.key(&few, Key::Tab).1;
            }
            assert!(had.is_some());
            d.pass(&many, vec![]);
            let (_, tree) = d.pass(&many, vec![]);
            let focused = tree.nodes.iter().find(|(id, _)| *id == tree.focus);
            let has = focused.and_then(|(_, n)| n.label()).map(str::to_owned);
            assert_eq!(has, had, "stop {stop}");
        }
    }

    /// Stop's question has the keys on Keep downloading, which Escape is too; answered, they go
    /// back to the row's command.
    #[test]
    fn the_question_has_the_keys_and_escape_keeps_downloading() {
        let mut d = Drawn::new(900.0);
        let plain = view(vec![row(1, State::Downloading)]);
        d.pass(&plain, vec![]);
        let mut asking = plain.clone();
        asking.rows[0].ask = Some("It can't resume.".to_owned());
        (d.open.ask, d.open.ask_new) = (Some(1), true);
        d.pass(&asking, vec![]);
        let enter = d.key(&asking, Key::Enter);
        assert_eq!(enter.0, Some(Event::Answer(1, false)));
        assert_eq!(enter.1.as_deref(), Some("Keep downloading"));
        let (_, next) = d.key(&asking, Key::Tab);
        assert_eq!(next.as_deref(), Some("Stop anyway"));
        assert_eq!(d.key(&asking, Key::Enter).0, Some(Event::Answer(1, true)));
        let escape = d.key(&asking, Key::Escape).0;
        assert_eq!(escape, Some(Event::Answer(1, false)), "not closed");
        d.open.ask = None;
        d.pass(&plain, vec![]);
        let (_, tree) = d.pass(&plain, vec![]);
        let focused = tree.nodes.iter().find(|(id, _)| *id == tree.focus);
        let name = focused.and_then(|(_, n)| n.label()).unwrap_or_default();
        assert_eq!(crate::i18n::os_text(name), "Stop 1.zip");
    }

    /// Too many rows for the screen scroll between the header and the footer, and the keys bring
    /// theirs into sight.
    #[test]
    fn rows_scroll_when_the_screen_is_too_low() {
        let v = view((1..=12).map(|n| row(n, State::Downloading)).collect());
        let mut d = Drawn::new(900.0);
        d.pass(&v, vec![]);
        let whole = d.open.height;
        let mut d = Drawn::new(300.0);
        d.pass(&v, vec![]);
        assert_eq!(d.open.height, 300.0);
        assert!(whole > 300.0);
        // Close, then eleven rows' names and commands, then the last name.
        for _ in 0..24 {
            d.key(&v, Key::Tab);
        }
        assert!(d.open.scroll > 0.0);
        let (_, tree) = d.pass(&v, vec![]);
        let (_, n) = tree
            .nodes
            .iter()
            .find(|(_, n)| {
                n.role() == Role::Button && n.label() == Some("12.zip, said. Show it in the list")
            })
            .expect("drawn");
        let at = n.bounds().unwrap();
        let foot = (300.0 - LINK_H - CHECK_H) as f64;
        assert!(at.y0 >= HEADER_H as f64 && at.y1 <= foot + 1.0, "{at:?}");
    }

    /// The window goes to the bottom right of the work area, never past its top or left.
    #[test]
    fn it_goes_to_the_work_areas_corner() {
        assert_eq!(corner([0, 0, 1920, 1040], [384, 200], 12), (1524, 828));
        assert_eq!(corner([-800, 30, 0, 500], [900, 900], 12), (-800, 30));
    }
}
