//! The download list (plan 14's model and look): a ring glyph for each row's state (`glyph.rs`),
//! five columns (Name with the row's note, Transfer rate, Time left, Size, Added), their heads a
//! Sort toolbar (a click sorts, again reverses), and each row's hover commands at its end. The
//! views and the Type menu (`views.rs`) choose the rows; All's groups are set apart by a rule.

use egui::{Color32, Pos2, Rect, Ui, pos2};

use crate::scrollbar;
use crate::selection::Pick;
use crate::theme::themed;
use crate::views::{ListSort, SortCol};
// The list is laid out in English pixels; `fill` makes each one where it is on screen (the
// first column at the right in a right-to-left interface).
use crate::winui::{self, fill_l as fill, text_font};

/// The column headers' height (the theme's size).
pub fn header_h() -> f32 {
    crate::theme::metrics().list_header
}

/// A row's height in each Display options → Rows choice.
pub fn row_height(density: crate::views::Density) -> f32 {
    match density {
        crate::views::Density::Comfortable => 38.0,
        crate::views::Density::Compact => 30.0,
    }
}

// The active theme's colours (crate::palette, #45).
themed! {
    BG => list;
    HEADER_BG => header;
    /// Selected row (list focused), ringed in the accent.
    SELECTED => selection;
    TEXT => text;
}

/// The columns, by their data slot in [`Row::cells`]: [`SortCol::ALL`]'s order.
pub const COLS: usize = 5;
pub const NAME: usize = 0;
pub const RATE: usize = 1;
pub const LEFT: usize = 2;
pub const SIZE: usize = 3;
pub const ADDED: usize = 4;
/// The columns' least widths but Name's, which takes the rest ([`value_widths`]), and the room
/// between two of them.
const WIDTHS: [f32; COLS] = [0.0, 92.0, 70.0, 74.0, 64.0];
const COL_GAP: f32 = 14.0;
/// A row's inset from the list's sides, and its contents' from its own.
const ROW_IN: f32 = 8.0;
const ROW_PAD_L: f32 = 12.0;
const ROW_PAD_R: f32 = 8.0;
/// The hover commands' column and the room before it; each command's side and the gap between.
const COMMANDS_W: f32 = 96.0;
const COMMANDS_GAP: f32 = 10.0;
const COMMAND: f32 = 28.0;
const COMMAND_GAP: f32 = 2.0;
/// A name's size, its note's and the values', and the room between name and note.
const NAME_SIZE: f32 = 13.0;
const NOTE_SIZE: f32 = 12.5;
const NOTE_GAP: f32 = 10.0;
/// A sorted head's arrow with the gap before it.
const ARROW_W: f32 = 15.0;
/// The room over the first row and, with nothing floating there, under the last.
const TOP_ROOM: f32 = 6.0;
pub const END_ROOM: f32 = 6.0;
/// Between two groups of All: 14 over the rule, the rule, 6 under it.
const RULE_ABOVE: f32 = 14.0;
const RULE_BELOW: f32 = 6.0;

/// What a download is doing, as the details pane's segments colour it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatusKind {
    Downloading,
    Stopped,
    Waiting,
    Complete,
    Error,
}

impl StatusKind {
    /// The kind of a download in `status` (the details pane).
    pub fn of(status: crate::model::Status) -> StatusKind {
        use crate::model::Status;
        match status {
            Status::Downloading => StatusKind::Downloading,
            Status::Stopped => StatusKind::Stopped,
            Status::Queued => StatusKind::Waiting,
            Status::Complete => StatusKind::Complete,
            Status::Error => StatusKind::Error,
        }
    }

    /// Its word (the details pane's state).
    pub fn group(self) -> &'static str {
        match self {
            // i18n: a download's status (state it is in, not a command): being downloaded now
            StatusKind::Downloading => "Downloading",
            // i18n: a download's status (state it is in, not a command): stopped by the user
            StatusKind::Stopped => "Stopped",
            // i18n: a download's status (state it is in, not a command): waiting in a queue for its turn
            StatusKind::Waiting => "Waiting",
            // i18n: a download's status (state it is in, not a command): finished, the whole file is there
            StatusKind::Complete => "Complete",
            // i18n: a download's status (state it is in, not a command): it failed
            StatusKind::Error => "Error",
        }
    }

    /// The fill of its progress (the details pane's segment cells): the bar's colour while it
    /// moves, the error colour for an error, else muted.
    pub fn bar_color(self) -> Color32 {
        match self {
            StatusKind::Downloading => crate::theme::colors().progress_bar,
            StatusKind::Error => winui::ERROR(),
            _ => winui::MUTED(),
        }
    }
}

/// A row's hover command: its icon and its label, translated.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Command {
    pub icon: &'static str,
    pub label: String,
}

/// One row as drawn.
pub struct Row {
    /// Its state's ring.
    pub glyph: crate::glyph::Glyph,
    /// The cells, by slot: the name, then the four values (empty where nothing shows).
    pub cells: [String; COLS],
    /// The row's note ("Torrent, 12 peers", "Error: <reason>"), shown on hover, selection or
    /// focus.
    pub note: String,
    /// The note shows always: an error's reason, an archive being extracted.
    pub note_stays: bool,
    /// The note is in the error colour.
    pub error: bool,
    /// The speed limit holding the download back (upstream issue 1191): the rate cell's tip.
    pub rate_tip: Option<String>,
    /// Its hover commands (More follows them).
    pub commands: Vec<Command>,
    /// The first row of All's next group: a rule goes before it.
    pub rule_before: bool,
    /// What a screen reader says for the row ("a.zip, 38% downloading, 2.9 MB/s, ...").
    pub spoken: String,
}

#[derive(Default)]
pub struct ListResponse {
    /// The rows' area (under the header), English: where an empty list's message goes.
    pub body: Option<Rect>,
    /// How the selection changes (a click, a key, a selection box).
    pub pick: Option<Pick>,
    /// Double-click on this row.
    pub double_clicked: Option<usize>,
    /// Enter on the focused row.
    pub enter: Option<usize>,
    /// Alt+Enter: the focused row's Properties.
    pub properties: Option<usize>,
    /// Right-click, Shift+F10, the Menu key or a row's More: the row and where it is on screen
    /// (its menu opens at it), or None for blank space and the point pressed.
    pub context: Option<(Option<usize>, Rect)>,
    /// A row's hover command: (row, its index in [`Row::commands`]).
    pub command: Option<(usize, usize)>,
    /// A column head was clicked (or pressed from the keyboard on the Sort toolbar).
    pub sort: Option<SortCol>,
    /// The list scrolled this frame (its row menu closes).
    pub scrolled: bool,
}

pub struct ListState {
    /// Vertical scroll in points.
    pub scroll: f32,
    /// Each row's top in the scrolled content, and the content's height: laid out by [`show`].
    tops: Vec<f32>,
    total: f32,
    /// The room kept under the last row: more while the selection bar floats there.
    pub room: f32,
    /// The rows' area (English) as last drawn.
    body: Rect,
    /// What floats over the list (on screen): a press there isn't the list's.
    pub covered: Vec<Rect>,
    /// The list has the keys: the selection in its colour (grey while it hasn't).
    focused: bool,
    /// Bring this row into view on the next frame (Find).
    pub scroll_to: Option<usize>,
    /// A selection box being dragged: where it started (x in content, y in rows' space) and
    /// whether Ctrl adds it to the selection.
    marquee: Option<(Pos2, bool)>,
    /// The selection bar was up, no selection box being dragged: its coming up is seen.
    pub bar_up: bool,
    /// Type-ahead: the letters typed so far and when the last one came (seconds).
    typed: String,
    typed_at: f64,
    /// A menu is open: its keys (and letters) are its own, not the list's.
    pub menu_open: bool,
    /// The row whose menu is open (its hover commands stay shown).
    pub menu_row: Option<usize>,
    /// The columns shown this frame (`views::shown_columns`), by slot.
    pub shown: [bool; COLS],
    /// The sort in use (`ListSort::in_use`): the heads' arrow.
    pub sort: ListSort,
    /// The rows' height (Display options → Rows).
    pub row_h: f32,
    /// The Sort toolbar's focused head (its roving Tab stop), by slot.
    pub sort_focus: usize,
    /// The Sort toolbar has the keys (arrows move, Enter or Space sort).
    pub sort_keys: bool,
}

impl Default for ListState {
    fn default() -> Self {
        ListState {
            scroll: 0.0,
            tops: Vec::new(),
            total: 0.0,
            room: END_ROOM,
            body: Rect::NOTHING,
            covered: Vec::new(),
            // The list has the keys from the start (as Explorer's does), not after a click.
            focused: true,
            scroll_to: None,
            marquee: None,
            bar_up: false,
            typed: String::new(),
            typed_at: 0.0,
            menu_open: false,
            menu_row: None,
            shown: [true; COLS],
            sort: ListSort::default(),
            row_h: row_height(crate::views::Density::Comfortable),
            sort_focus: 0,
            sort_keys: false,
        }
    }
}

impl ListState {
    /// Does the list have the keys? (A click elsewhere, or Tab to another stop, takes them.)
    pub fn has_keys(&self) -> bool {
        self.focused
    }

    /// Give the list the keys, or take them.
    pub fn set_keys(&mut self, on: bool) {
        self.focused = on;
    }

    /// Each row's place: [`TOP_ROOM`], the rows, a rule's room before each new group, the room
    /// under the last one.
    fn lay_out(&mut self, rows: &[Row]) {
        self.tops.clear();
        let mut y = TOP_ROOM;
        for row in rows {
            if row.rule_before {
                y += RULE_ABOVE + RULE_BELOW;
            }
            self.tops.push(y);
            y += self.row_h;
        }
        self.total = if rows.is_empty() { 0.0 } else { y + self.room };
    }

    /// The first row whose bottom is below `y` in the content (one past the last: none is).
    fn first_at(&self, y: f32) -> usize {
        self.tops.partition_point(|t| t + self.row_h <= y)
    }

    #[cfg(test)]
    pub fn body_bottom(&self) -> f32 {
        self.body.bottom()
    }

    /// Scrolled into the room under the last row, further than [`END_ROOM`] alone would let it.
    pub fn past_end(&self) -> bool {
        let end = self.total - self.room + END_ROOM;
        self.scroll > (end - self.body.height()).max(0.0) + 0.5
    }

    /// A selection box is being dragged.
    pub fn boxing(&self) -> bool {
        self.marquee.is_some()
    }

    /// Row `idx` (English) as last drawn; None while it is scrolled out of sight.
    pub fn row_rect(&self, idx: usize) -> Option<Rect> {
        let top = self.body.top() + self.tops.get(idx)? - self.scroll.round();
        let rc = Rect::from_min_max(
            pos2(self.body.left() + ROW_IN, top),
            pos2(self.body.right() - ROW_IN, top + self.row_h),
        );
        (rc.bottom() > self.body.top() && rc.top() < self.body.bottom()).then_some(rc)
    }

    /// Where row `idx`'s first hover command is, of `n` and More (English): its Stop's place.
    pub fn first_command(&self, idx: usize, n: usize) -> Option<Rect> {
        let rc = self.row_rect(idx)?;
        Some(command_rect(rc, rc.right() - ROW_PAD_R, n + 1, 0))
    }

    /// The shown columns' slots, in order.
    fn columns(&self) -> Vec<usize> {
        (0..COLS).filter(|c| self.shown[*c]).collect()
    }
}

/// A Windows list view's keys while the list has the focus (and no text box does), with its
/// multiple selection. Up / Down, Page Up / Page Down and Home / End move the focus: alone they
/// select that row, with Shift they select from the anchor to it, with Ctrl they only move the
/// focus, with Ctrl+Shift they add that range. Space selects the focused row, Ctrl+Space puts it
/// in or out, Ctrl+A selects all. Enter opens the focused row, Alt+Enter its Properties. Typing
/// selects the next name starting with the letters typed. Returns true for Shift+F10 / the Menu
/// key: the focused row's menu.
fn keyboard(
    ui: &Ui,
    st: &mut ListState,
    rows: &[Row],
    focus: Option<usize>,
    body_h: f32,
    out: &mut ListResponse,
) -> bool {
    let n = rows.len();
    let row_h = st.row_h;
    if n == 0 || st.menu_open || ui.ctx().memory(|m| m.focused().is_some()) {
        return false;
    }
    if !st.focused {
        return false;
    }
    if ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::A)) {
        out.pick = Some(Pick::All);
        return false;
    }
    let page = ((body_h - st.room) / row_h).floor().max(1.0) as isize;
    // The first row wholly in view.
    let top = st.tops.partition_point(|t| *t < st.scroll) as isize;
    let last = n as isize - 1;
    let cur = focus.map(|s| s as isize);
    let (to, mods) = ui.input(|i| {
        let k = |key| i.key_pressed(key) && !i.modifiers.alt;
        let to = if k(egui::Key::ArrowDown) {
            Some(cur.map_or(0, |c| c + 1))
        } else if k(egui::Key::ArrowUp) {
            Some(cur.map_or(0, |c| c - 1))
        // As Explorer: first to the last (first) row in view, then a page on.
        } else if k(egui::Key::PageDown) {
            let bottom = top + page - 1;
            Some(cur.map_or(0, |c| if c < bottom { bottom } else { c + page }))
        } else if k(egui::Key::PageUp) {
            Some(cur.map_or(0, |c| if c > top { top } else { c - page }))
        } else if k(egui::Key::Home) {
            Some(0)
        } else if k(egui::Key::End) {
            Some(last)
        } else {
            None
        };
        (to, i.modifiers)
    });
    if let Some(to) = to {
        let to = to.clamp(0, last) as usize;
        out.pick = Some(match (mods.command, mods.shift) {
            (false, false) => Pick::Only(to),
            (true, false) => Pick::Focus(to),
            (ctrl, true) => Pick::Range { to, add: ctrl },
        });
        st.scroll_to = Some(to);
        st.typed.clear();
        return false;
    }
    let (menu, enter, alt_enter, space) = ui.input(|i| {
        (
            i.key_pressed(egui::Key::Menu)
                || (i.key_pressed(egui::Key::F10) && i.modifiers.shift_only()),
            i.key_pressed(egui::Key::Enter) && i.modifiers.is_none(),
            i.key_pressed(egui::Key::Enter) && i.modifiers.alt,
            i.key_pressed(egui::Key::Space),
        )
    });
    if let Some(f) = focus {
        if enter {
            out.enter = Some(f);
        } else if alt_enter {
            out.properties = Some(f);
        }
    }
    // Type-ahead (a Space while typing is part of the name).
    let now = ui.input(|i| i.time);
    if now - st.typed_at > 1.0 {
        st.typed.clear();
    }
    let typed: String = ui.input(|i| {
        if i.modifiers.command || i.modifiers.alt {
            return String::new();
        }
        i.events
            .iter()
            .filter_map(|e| match e {
                egui::Event::Text(t) => Some(t.as_str()),
                _ => None,
            })
            .collect()
    });
    let typing = !typed.is_empty() && !(typed == " " && st.typed.is_empty());
    if typing {
        st.typed.push_str(&typed.to_lowercase());
        st.typed_at = now;
        let one_letter = st.typed.chars().all(|c| st.typed.starts_with(c));
        let (prefix, from) = if one_letter {
            // The same letter again: the next name starting with it.
            (
                st.typed.chars().take(1).collect::<String>(),
                focus.map_or(0, |f| f + 1),
            )
        } else {
            (st.typed.clone(), focus.unwrap_or(0))
        };
        if let Some(i) = (0..n)
            .map(|k| (from + k) % n)
            .find(|i| rows[*i].cells[NAME].to_lowercase().starts_with(&prefix))
        {
            out.pick = Some(Pick::Only(i));
            st.scroll_to = Some(i);
        }
    } else if space && let Some(f) = focus {
        out.pick = Some(match (mods.command, mods.shift) {
            (true, _) => Pick::Toggle(f),
            (false, true) => Pick::Range { to: f, add: false },
            (false, false) => Pick::Only(f),
        });
    }
    menu
}

/// The Sort toolbar's keys while it has them: Left / Right (mirrored in a right-to-left
/// interface), Home / End move between the shown heads; Enter or Space sorts by the focused one.
fn sort_keys(ui: &Ui, st: &mut ListState, out: &mut ListResponse) {
    if !st.sort_keys || st.menu_open || ui.ctx().memory(|m| m.focused().is_some()) {
        return;
    }
    let cols = st.columns();
    let at = cols.iter().position(|c| *c == st.sort_focus).unwrap_or(0);
    let (next, prev) = if winui::rtl() {
        (egui::Key::ArrowLeft, egui::Key::ArrowRight)
    } else {
        (egui::Key::ArrowRight, egui::Key::ArrowLeft)
    };
    let key = |k| ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, k));
    let to = if key(next) {
        Some((at + 1).min(cols.len() - 1))
    } else if key(prev) {
        Some(at.saturating_sub(1))
    } else if key(egui::Key::Home) {
        Some(0)
    } else if key(egui::Key::End) {
        Some(cols.len() - 1)
    } else {
        None
    };
    if let Some(to) = to {
        st.sort_focus = cols[to];
    }
    if key(egui::Key::Enter) || key(egui::Key::Space) {
        out.sort = Some(SortCol::ALL[cols[at.min(cols.len() - 1)]]);
    }
}

/// A selected, hovered or plain row's inks: each kept readable on the selection.
fn on_ground(ink: Color32, ground: Color32, ratio: f32) -> Color32 {
    crate::derive::readable(ink, ground, ratio)
}

/// The same text but for which digits it has: "Nov 19, 2025" and "Nov 20, 2024".
fn same_shape(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .all(|(a, b)| a == b || (a.is_ascii_digit() && b.is_ascii_digit()))
}

/// The value columns' widths: as the design has them, wider where a shown value or the head
/// (with its arrow) is, so neither is cut ("Nov 19, 2025"). One text of each shape is measured
/// (the digits are equally wide, the months' names aren't), and the width goes up in steps, so a rate that changes doesn't move the columns.
fn value_widths(p: &egui::Painter, rows: &[Row], shown: &[usize]) -> [f32; COLS] {
    let mut out = WIDTHS;
    for c in shown.iter().copied().filter(|c| *c != NAME) {
        let mut shapes: Vec<&str> = Vec::new();
        for text in rows.iter().map(|r| r.cells[c].as_str()) {
            if !shapes.iter().any(|s| same_shape(s, text)) {
                shapes.push(text);
            }
        }
        let value = shapes
            .iter()
            .map(|s| winui::text_width_font(p, numbers_font(), s))
            .fold(0.0, f32::max);
        let title = crate::i18n::tc("column", SortCol::ALL[c].title());
        let head = winui::text_width_font(p, head_font(true), title) + ARROW_W;
        let need = value.max(head).ceil();
        if need > out[c] {
            out[c] = out[c] + ((need - out[c]) / 8.0).ceil() * 8.0;
        }
    }
    out
}

/// Paint the list inside `outer`. `selected`: each row's selection; `focus`: the focused row
/// (ringed while the keyboard is in use, where keys move from).
pub fn show(
    ui: &mut Ui,
    outer: Rect,
    st: &mut ListState,
    rows: &[Row],
    selected: &[bool],
    focus: Option<usize>,
    // The state's tip for row `i` (asked for the row under the pointer only).
    status_tip: &dyn Fn(usize) -> String,
) -> ListResponse {
    let mut out = ListResponse::default();
    let row_h = st.row_h;
    // `outer` and everything below are English (the main window's layout): each part is made
    // where it is on screen (`screen`, `fill`, `text_font`), and the pointer is read in English.
    let screen = winui::rect;
    let english = |q: Pos2| pos2(winui::mx(q.x), q.y);
    // Focus follows the last press: inside the list focuses it, anywhere else unfocuses it (the
    // selection bar and a popover float over it: a press there isn't the list's).
    let covered = |st: &ListState, p: Pos2| st.covered.iter().any(|rc| rc.contains(p));
    if ui.input(|i| i.pointer.any_pressed()) {
        st.focused = ui
            .ctx()
            .pointer_interact_pos()
            .is_some_and(|p| screen(outer).contains(p) && !covered(st, p));
        if st.focused {
            st.sort_keys = false;
        }
    }
    let c = crate::theme::colors();
    let p = ui.painter_at(screen(outer));
    let (cl, ct, cr, cb) = (
        outer.left(),
        outer.top(),
        outer.right() - 1.0,
        outer.bottom() - 1.0,
    );
    fill(&p, cl, ct, cr, cb, BG());
    st.lay_out(rows);
    let body_h = (cb - ct + 1.0 - header_h()).max(0.0);
    let menu_key = keyboard(ui, st, rows, focus, body_h, &mut out);
    sort_keys(ui, st, &mut out);
    let need_v = st.total > body_h;
    // Inclusive right edge of the header and rows.
    let rr = cr - if need_v { scrollbar::THICK } else { 0.0 };
    let rb = cb;

    // Column spans: (slot, x, right edge). The glyph, then Name, which takes what the others
    // leave, then the values, then the hover commands' own column.
    let shown = st.columns();
    let widths = value_widths(&p, rows, &shown);
    let inner_l = cl + ROW_IN + ROW_PAD_L;
    let inner_r = rr + 1.0 - ROW_IN - ROW_PAD_R;
    let commands_w = if rr - cl < crate::views::TIGHT_W {
        COMMAND
    } else {
        COMMANDS_W
    };
    let commands_l = inner_r - commands_w;
    let cols: Vec<(usize, f32, f32)> = {
        let mut v = Vec::new();
        let mut x = commands_l - COMMANDS_GAP;
        for c in shown.iter().rev().filter(|c| **c != NAME) {
            v.push((*c, x - widths[*c], x));
            x -= widths[*c] + COL_GAP;
        }
        let name_l = inner_l + crate::glyph::SIDE + COL_GAP;
        v.push((NAME, name_l, x.max(name_l)));
        v.reverse();
        v
    };

    // ---- header: the Sort toolbar ----------------------------------------------------------
    let header = Rect::from_min_max(pos2(cl, ct), pos2(rr + 1.0, ct + header_h()));
    let hresp = ui.interact(
        screen(header),
        egui::Id::unique("list-header"),
        winui::pointer_only(),
    );
    // i18n: the list's column heads, to screen readers: a toolbar that sorts the list
    winui::expose(
        &hresp,
        egui::Role::Toolbar,
        crate::i18n::t("Sort"),
        true,
        None,
    );
    let pointer = ui.ctx().pointer_interact_pos().map(english);
    {
        let p = p.with_clip_rect(screen(header));
        let (ht, hb) = (ct, ct + header_h() - 1.0);
        fill(&p, cl, ht, rr, hb, HEADER_BG());
        fill(&p, cl, hb, rr, hb, c.menubar_line);
        if let Some(col) = heads(ui, &p, st, &hresp, &cols, header) {
            out.sort = Some(SortCol::ALL[col]);
            st.sort_focus = col;
        }
    }

    // ---- body ------------------------------------------------------------------------------
    let body_top = ct + header_h();
    let body = Rect::from_min_max(pos2(cl, body_top), pos2(rr + 1.0, rb + 1.0));
    out.body = Some(body);
    st.body = body;
    let resp = ui.interact(
        screen(body),
        egui::Id::unique("download-list"),
        winui::pointer_drag(),
    );
    winui::expose(
        &resp,
        egui::Role::Grid,
        crate::i18n::t("Downloads"),
        true,
        None,
    );
    let row_id = |idx: usize| egui::Id::unique(("download-row", idx));
    if let Some(f) = focus {
        ui.ctx().accesskit_node_builder(resp.id, |n| {
            n.set_active_descendant(row_id(f).accesskit_id())
        });
    }
    let a11y = ui
        .ctx()
        .accesskit_node_builder(resp.id, |n| {
            n.set_row_count(rows.len());
            n.set_multiselectable();
        })
        .is_some();
    let bp = p.with_clip_rect(screen(body));
    // The rows in a page, and how far the list scrolls: to the last one and the room under it.
    let page = (body_h / row_h).floor().max(1.0) as usize;
    let max_scroll = (st.total - body_h).max(0.0);
    let scroll_before = st.scroll;
    if resp.hovered() {
        st.scroll += winui::wheel_rows(ui, row_h, page as f32) * row_h;
    }
    let reach = winui::reachable_rows(rows.len(), st.first_at(st.scroll), page);
    if a11y && let Some(idx) = winui::row_asked_for(ui, reach, row_id) {
        st.scroll_to = Some(idx);
        // Invoked or selected (not only brought into view): the row alone, as a click.
        if ui.input(|i| i.has_accesskit_action_request(row_id(idx), egui::accesskit::Action::Click))
        {
            out.pick = Some(Pick::Only(idx));
        }
    }
    if let Some(top) = st
        .scroll_to
        .take()
        .and_then(|row| st.tops.get(row).copied())
    {
        // The last row's room belongs to what floats over it: a row goes above that.
        let view = (body_h - st.room).max(row_h);
        if top - TOP_ROOM < st.scroll {
            st.scroll = top - TOP_ROOM;
        } else if top + row_h > st.scroll + view {
            st.scroll = top + row_h - view;
        }
    }
    st.scroll = st.scroll.clamp(0.0, max_scroll);
    out.scrolled = (st.scroll - scroll_before).abs() > 0.5;
    // Drawn on whole points: the text stays sharp.
    let offset = st.scroll.round();
    let first = st.first_at(offset);
    let end = st.tops.partition_point(|t| *t < offset + body_h).max(first);
    let row_rect = |idx: usize| {
        Rect::from_min_max(
            pos2(cl + ROW_IN, body_top + st.tops[idx] - offset),
            pos2(rr + 1.0 - ROW_IN, body_top + st.tops[idx] - offset + row_h),
        )
    };
    let mut tip_under_pointer = None;
    let keys_in_use = winui::keyboard_in_use(ui.ctx());
    let ppp = ui.ctx().pixels_per_point();
    let mut rows_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(screen(body))
            .accessibility_parent(resp.id),
    );
    rows_ui.set_clip_rect(Rect::NOTHING);
    let bounds_of = |rc: Rect| egui::accesskit::Rect {
        x0: (rc.left() * ppp) as f64,
        y0: (rc.top() * ppp) as f64,
        x1: (rc.right() * ppp) as f64,
        y1: (rc.bottom() * ppp) as f64,
    };
    let rows_hidden = rows_ui.new_child(egui::UiBuilder::new().accessibility_parent(resp.id));
    let expose_row = |idx: usize, row: &Row, picked: bool| {
        let bounds = screen(row_rect(idx));
        rows_hidden.interact(bounds, row_id(idx), egui::Sense::hover());
        ui.ctx().accesskit_node_builder(row_id(idx), |n| {
            n.set_role(egui::Role::Row);
            n.set_label(row.spoken.clone());
            n.set_selected(picked);
            // AccessKit counts from 0 (UI Automation and AT-SPI say idx + 1).
            n.set_row_index(idx);
            n.set_position_in_set(idx);
            n.set_size_of_set(rows.len());
            n.set_has_popup(egui::accesskit::HasPopup::Menu);
            // The glyph's ring: how far it is.
            if let Some(percent) = row.glyph.percent() {
                n.set_numeric_value(percent);
                n.set_min_numeric_value(0.0);
                n.set_max_numeric_value(100.0);
            }
            n.add_action(egui::accesskit::Action::ScrollIntoView);
            n.add_action(egui::accesskit::Action::Click);
            n.set_bounds(bounds_of(bounds));
        });
    };
    let reach = if a11y {
        winui::reachable_rows(rows.len(), first, page)
    } else {
        0..0
    };
    let expose_out_of_view = |range: std::ops::Range<usize>| {
        for idx in range {
            if let Some(row) = rows.get(idx) {
                expose_row(idx, row, selected.get(idx).copied().unwrap_or(false));
            }
        }
    };
    expose_out_of_view(reach.start..reach.end.min(first));
    let row_at = |pos: Pos2| -> Option<usize> {
        let idx = st.first_at(pos.y - body_top + offset);
        (body.contains(pos) && idx < rows.len() && row_rect(idx).contains(pos)).then_some(idx)
    };
    // What floats over the list only takes clicks: egui still gives the list the hover and a drag.
    let hover = resp.hover_pos().filter(|q| !covered(st, *q)).map(english);
    let hover_row = hover.and_then(row_at);
    // The hover commands drawn this frame: (row, command or None for More, English rect).
    let mut buttons: Vec<(usize, Option<usize>, Rect)> = Vec::new();
    for (idx, row) in rows.iter().enumerate().take(end).skip(first) {
        let rc = row_rect(idx);
        let picked = selected.get(idx).copied().unwrap_or(false);
        expose_row(idx, row, picked);
        // All's next group: a rule above its first row.
        if row.rule_before {
            let y = rc.top() - RULE_BELOW - 1.0;
            fill(
                &bp,
                rc.left() + 10.0,
                y,
                rc.right() - 11.0,
                y,
                c.menubar_line,
            );
        }
        let sel = picked && st.focused;
        let hovered = hover_row == Some(idx);
        let menu = st.menu_row == Some(idx);
        let lit = hovered || picked || focus == Some(idx) || menu;
        let radius = crate::theme::metrics().button_radius;
        let ground = if sel {
            SELECTED()
        } else if picked {
            // Unfocused: still shown, in the inactive selection grey, as Explorer shows it.
            winui::SELECTED_INACTIVE()
        } else if hovered || menu {
            winui::SELECTED_INACTIVE()
        } else {
            BG()
        };
        if ground != BG() {
            bp.rect_filled(screen(rc), radius, ground);
        }
        if sel {
            bp.rect_stroke(
                screen(rc),
                radius,
                egui::Stroke::new(1.0, c.accent),
                egui::StrokeKind::Inside,
            );
        }
        if focus == Some(idx) && st.focused && keys_in_use {
            winui::focus_ring_round(&bp, screen(rc), radius);
        }
        let ink = |want: Color32| on_ground(want, ground, 4.5);
        let text_ink = if sel { winui::SELECTION_TEXT() } else { TEXT() };
        let secondary = ink(c.text_secondary);
        let muted = ink(winui::MUTED());
        let mid = rc.center().y;
        let baseline = (mid + 4.5).round();
        crate::glyph::paint(
            ui,
            &bp,
            screen(crate::glyph::place(inner_l, mid)),
            row.glyph,
            crate::glyph::Inks {
                track: c.list_grid,
                accent: on_ground(c.accent, ground, 3.0),
                error: on_ground(winui::ERROR(), ground, 3.0),
                quiet: on_ground(winui::MUTED(), ground, 3.0),
                mark: secondary,
                ground,
            },
        );
        for (col, x0, x1) in &cols {
            let cell = Rect::from_min_max(pos2(*x0, rc.top()), pos2(*x1, rc.bottom()));
            let clip = bp.with_clip_rect(screen(cell.intersect(body)));
            let over = hover.filter(|h| cell.contains(*h));
            if *col == NAME {
                let done = row.glyph == crate::glyph::Glyph::Done;
                let (font, name_ink) = if done {
                    (egui::FontId::proportional(NAME_SIZE), secondary)
                } else {
                    (medium(NAME_SIZE), text_ink)
                };
                let name = cell_text(NAME, &row.cells[NAME]);
                // The name takes at most 62% of the cell; its note the rest.
                let cut = winui::ellipsize(&bp, &font, &name, (x1 - x0) * 0.62);
                text_font(&clip, font.clone(), *x0, baseline, &cut, name_ink);
                let name_r = x0 + winui::text_width_font(&bp, font, &cut).ceil();
                let note_x = name_r + NOTE_GAP;
                let note = if lit || row.note_stays {
                    row.note.as_str()
                } else {
                    ""
                };
                let note_font = egui::FontId::proportional(NOTE_SIZE);
                let note_cut = winui::ellipsize(&bp, &note_font, note, (x1 - note_x).max(0.0));
                let note_ink = if row.error {
                    ink(winui::ERROR())
                } else {
                    muted
                };
                text_font(&clip, note_font, note_x, baseline, &note_cut, note_ink);
                if let Some(h) = over {
                    // What was cut, whole, under the pointer; an error's reason always; else
                    // what the download did last.
                    tip_under_pointer = if h.x <= name_r && cut != name {
                        Some(row.cells[NAME].clone())
                    } else if h.x >= note_x && !note.is_empty() && (row.error || note_cut != note) {
                        Some(note.to_owned())
                    } else {
                        Some(status_tip(idx)).filter(|t| !t.is_empty())
                    };
                }
                continue;
            }
            let value = cell_text(*col, &row.cells[*col]);
            let cut = winui::ellipsize(&bp, &numbers_font(), &value, x1 - x0);
            if over.is_some() {
                if *col == RATE && !row.cells[*col].is_empty() {
                    tip_under_pointer = row.rate_tip.clone().or(tip_under_pointer.take());
                } else if cut != value {
                    tip_under_pointer = Some(row.cells[*col].clone());
                }
            }
            // The numbers in tabular figures, to the column's end: what moves before what rests.
            let w = winui::text_width_font(&bp, numbers_font(), &cut).ceil();
            let value_ink = if matches!(*col, RATE | LEFT) {
                secondary
            } else {
                muted
            };
            text_font(&clip, numbers_font(), x1 - w, baseline, &cut, value_ink);
        }
        if !lit {
            continue;
        }
        // The row's commands at its end, More last; in a tight list More alone.
        let mut row_ui = rows_ui.new_child(
            egui::UiBuilder::new()
                .max_rect(screen(rc))
                .accessibility_parent(row_id(idx)),
        );
        row_ui.set_clip_rect(Rect::NOTHING);
        // i18n: a row's last hover command: its menu of every command
        let more = crate::i18n::t("More");
        let commands = row
            .commands
            .iter()
            .enumerate()
            .map(|(k, c)| (Some(k), c.icon, c.label.as_str()))
            .filter(|_| commands_w > COMMAND)
            .chain([(None, "gx-dots", more)]);
        let n = commands.clone().count();
        for (place, (k, need, label)) in commands.enumerate() {
            let brc = command_rect(rc, inner_r, n, place);
            let down = resp.is_pointer_button_down_on()
                && resp
                    .interact_pointer_pos()
                    .is_some_and(|q| brc.contains(english(q)));
            let over = hover.is_some_and(|h| brc.contains(h));
            let open = k.is_none() && menu;
            let state = match (open || (over && down), over) {
                (true, _) => winui::State::Pressed,
                (_, true) => winui::State::Hot,
                _ => winui::State::Normal,
            };
            if let Some(f) = winui::subtle_fill(state, c) {
                bp.rect_filled(screen(brc), crate::theme::metrics().button_radius, f);
            }
            let glyph = Rect::from_center_size(brc.center(), egui::vec2(16.0, 16.0));
            crate::themeicons::paint_in(ui, &bp, need, screen(glyph), secondary, true);
            if over {
                tip_under_pointer = Some(label.to_owned());
            }
            buttons.push((idx, k, brc));
            // For screen readers, which reach it as the row's child: "Stop a.zip".
            let id = egui::Id::unique(("row-command", idx, place));
            row_ui.interact(screen(brc), id, egui::Sense::hover());
            let name = command_name(label, &row.cells[NAME]);
            ui.ctx().accesskit_node_builder(id, |n| {
                n.set_role(egui::Role::Button);
                n.set_label(name);
                n.add_action(egui::accesskit::Action::Click);
                n.set_bounds(bounds_of(screen(brc)));
                if k.is_none() {
                    n.set_has_popup(egui::accesskit::HasPopup::Menu);
                    n.set_expanded(menu);
                }
            });
            if ui.input(|i| i.has_accesskit_action_request(id, egui::accesskit::Action::Click)) {
                match k {
                    Some(k) => out.command = Some((idx, k)),
                    None => out.context = Some((Some(idx), screen(rc))),
                }
            }
        }
    }
    expose_out_of_view(reach.start.max(end)..reach.end);
    if let Some(full) = tip_under_pointer {
        resp.clone().on_hover_text_at_pointer(full);
    }

    // ---- row hit testing -------------------------------------------------------------------
    let mods = ui.input(|i| i.modifiers);
    if let Some(on_screen) = resp.interact_pointer_pos()
        && let pos = english(on_screen)
        && body.contains(pos)
    {
        let button = buttons.iter().find(|(_, _, rc)| rc.contains(pos));
        let keep = |row: usize| match selected.get(row).copied().unwrap_or(false) {
            true => Pick::Focus(row),
            false => Pick::Only(row),
        };
        if resp.clicked()
            && let Some((row, k, _)) = button
        {
            // A hover command acts on its own row only; More opens the row's menu.
            match k {
                Some(k) => out.command = Some((*row, *k)),
                None => {
                    out.pick = Some(keep(*row));
                    out.context = Some((Some(*row), screen(row_rect(*row))));
                }
            }
        } else if resp.clicked() {
            // Windows: Ctrl+click puts a row in or out, Shift+click selects from the anchor,
            // Ctrl+Shift+click adds that range; a click on blank space clears (not with Ctrl).
            out.pick = match (row_at(pos), mods.command, mods.shift) {
                (Some(i), false, false) => Some(Pick::Only(i)),
                (Some(i), true, false) => Some(Pick::Toggle(i)),
                (Some(to), ctrl, true) => Some(Pick::Range { to, add: ctrl }),
                (None, false, _) => Some(Pick::Clear),
                (None, true, _) => None,
            };
        }
        if resp.double_clicked() && button.is_none() {
            out.double_clicked = row_at(pos);
        }
        if resp.secondary_clicked() {
            // A right-click inside the selection keeps it (the menu acts on all of it); outside,
            // the row alone is selected; on blank space the selection is cleared. A row's menu
            // opens at its row, blank space's at the pointer.
            let row = row_at(pos);
            out.pick = Some(row.map_or(Pick::Clear, keep));
            let at = row.map_or(Rect::from_min_max(on_screen, on_screen), |i| {
                screen(row_rect(i))
            });
            out.context = Some((row, at));
        }
    }
    // Shift+F10 / the Menu key: the focused row's menu, at it.
    if menu_key {
        let blank = screen(Rect::from_min_size(
            body.left_top() + egui::vec2(20.0, 4.0),
            egui::Vec2::ZERO,
        ));
        let at = focus.map_or(blank, |f| screen(row_rect(f).intersect(body)));
        // Scrolled out of sight (the wheel): the menu where the list is.
        let at = if at.is_negative() { blank } else { at };
        out.context = Some((focus, at));
    }

    // ---- scroll bar ------------------------------------------------------------------------
    if need_v {
        let track = screen(Rect::from_min_max(
            pos2(rr + 1.0, body_top),
            pos2(cr + 1.0, rb + 1.0),
        ));
        fill(&p, rr + 1.0, ct, cr, body_top - 1.0, HEADER_BG());
        fill(
            &p,
            rr + 1.0,
            body_top - 1.0,
            cr,
            body_top - 1.0,
            c.menubar_line,
        );
        let mut pos = offset;
        if scrollbar::bar(
            ui,
            egui::Id::unique("list-vbar"),
            track,
            true,
            st.total,
            body_h,
            row_h,
            &mut pos,
        ) {
            st.scroll = pos;
            out.scrolled = true;
            ui.ctx().request_repaint();
        }
    }

    // A selection box, dragged from blank space (between the groups, below the rows), as in
    // Explorer: the rows it touches are selected, Ctrl adds them; dragging past the top or
    // bottom scrolls.
    if resp.drag_started()
        && let Some(origin) = ui.input(|i| i.pointer.press_origin())
        && !covered(st, origin)
        && let origin = english(origin)
        && body.contains(origin)
        && (st.first_at(origin.y - body_top + offset) >= rows.len()
            || !row_rect(st.first_at(origin.y - body_top + offset)).contains(origin))
    {
        st.marquee = Some((pos2(origin.x, origin.y - body_top + offset), mods.command));
    }
    if let Some((start, add)) = st.marquee {
        if let Some(pp) = pointer {
            let dt = ui.input(|i| i.stable_dt).min(0.1);
            let step = 30.0 * row_h * dt;
            if pp.y < body.top() {
                st.scroll = (st.scroll - step).max(0.0);
                ui.ctx().request_repaint();
            } else if pp.y > body.bottom() {
                st.scroll = (st.scroll + step).min(max_scroll);
                ui.ctx().request_repaint();
            }
            let now = pos2(pp.x, pp.y - body_top + st.scroll);
            let (y0, y1) = (start.y.min(now.y), start.y.max(now.y));
            let (x0, x1) = (start.x.min(now.x), start.x.max(now.x));
            let touches_columns = x0 <= rr - ROW_IN && x1 >= cl + ROW_IN;
            let picked: Vec<usize> = if touches_columns {
                let end = st.tops.partition_point(|t| *t <= y1);
                (st.first_at(y0)..end).collect()
            } else {
                Vec::new()
            };
            out.pick = Some(Pick::Rows { rows: picked, add });
            let shown = Rect::from_min_max(
                pos2(x0, y0 + body_top - st.scroll),
                pos2(x1, y1 + body_top - st.scroll),
            );
            let shown = winui::rect(shown);
            bp.rect_filled(shown, 0.0, c.marquee);
            bp.rect_stroke(
                shown,
                0.0,
                egui::Stroke::new(1.0, c.marquee_border),
                egui::StrokeKind::Inside,
            );
        }
        if resp.drag_stopped() || !ui.input(|i| i.pointer.primary_down()) {
            st.marquee = None;
            out.pick = Some(Pick::BoxDone);
        }
    }
    out
}

/// Hover command `place` of `n` in row `rc` (English), the last one ending at `right`.
fn command_rect(rc: Rect, right: f32, n: usize, place: usize) -> Rect {
    let x = right - (n - place) as f32 * (COMMAND + COMMAND_GAP) + COMMAND_GAP;
    Rect::from_min_size(
        pos2(x, (rc.center().y - COMMAND / 2.0).round()),
        egui::vec2(COMMAND, COMMAND),
    )
}

/// A hover command's name for screen readers, which says whose it is: "Stop a.zip".
fn command_name(label: &str, name: &str) -> String {
    crate::i18n::fmt(
        // i18n: a row's command to screen readers; {command} is "Stop", "Open folder", {name} the download
        crate::i18n::t("{command} {name}"),
        &[
            ("command", label.trim_end_matches("...")),
            ("name", &crate::i18n::isolate(name)),
        ],
    )
}

/// A cell's text as drawn in column `col`: a name keeps its own direction (a first-strong
/// isolate); the values read left to right. The cut happens inside the isolate.
fn cell_text(col: usize, s: &str) -> String {
    match col {
        NAME => crate::i18n::isolate(s),
        _ if s.is_empty() => String::new(),
        _ => crate::i18n::ltr(s),
    }
}

/// The value columns' font: tabular figures.
pub fn numbers_font() -> egui::FontId {
    egui::FontId::new(
        NOTE_SIZE,
        egui::FontFamily::Name(crate::theme::NUMBERS.into()),
    )
}

/// The medium weight (a name, a head sorted by, a selected tab) at `size`.
pub fn medium(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Name("geist-medium".into()))
}

fn head_font(sorted: bool) -> egui::FontId {
    let size = crate::theme::metrics().font_ui;
    if sorted {
        medium(size)
    } else {
        egui::FontId::proportional(size)
    }
}

/// A chevron 11 points wide, its middle at English `c`: down, or up.
pub fn chevron(p: &egui::Painter, c: Pos2, up: bool, ink: Color32) {
    let d = if up { -1.0 } else { 1.0 };
    p.line(
        vec![
            pos2(winui::mx(c.x - 3.0), c.y - 1.5 * d),
            pos2(winui::mx(c.x), c.y + 1.5 * d),
            pos2(winui::mx(c.x + 3.0), c.y - 1.5 * d),
        ],
        egui::Stroke::new(1.3, ink),
    );
}

/// The heads on the rows' own columns: the sorted one in the text's ink with its arrow (up for
/// ascending), the others muted; a click anywhere in a head's column sorts by it. The Sort
/// toolbar's focused head is ringed while it has the keys. Each is a button for screen readers,
/// "Sort by <column>", pressed when sorted. The slot of the one clicked.
fn heads(
    ui: &mut Ui,
    p: &egui::Painter,
    st: &ListState,
    hresp: &egui::Response,
    cols: &[(usize, f32, f32)],
    header: Rect,
) -> Option<usize> {
    let english = |q: Pos2| pos2(winui::mx(q.x), q.y);
    let mid = (header.center().y - 0.5).round();
    let mut heads_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(winui::rect(header))
            .accessibility_parent(hresp.id),
    );
    heads_ui.set_clip_rect(Rect::NOTHING);
    let mut clicked = None;
    let over = hresp.hover_pos().map(english);
    let click = hresp
        .clicked()
        .then(|| hresp.interact_pointer_pos())
        .flatten()
        .map(english);
    for (col, x0, x1) in cols {
        let sortcol = SortCol::ALL[*col];
        let sorted = (st.sort.col == sortcol).then_some(st.sort.ascending);
        // The click's and the ring's place: the column, a little beyond it at each side.
        let rc = Rect::from_min_max(
            pos2(x0 - COL_GAP / 2.0, mid - 12.0),
            pos2(x1 + COL_GAP / 2.0, mid + 12.0),
        );
        let hot = over.is_some_and(|h| h.x >= rc.left() && h.x < rc.right());
        let ink = if sorted.is_some() || hot {
            TEXT()
        } else {
            winui::MUTED()
        };
        let font = head_font(sorted.is_some());
        let arrow = sorted.map_or(0.0, |_| ARROW_W);
        let title = crate::i18n::tc("column", sortcol.title());
        let label = winui::ellipsize(p, &font, title, (x1 - x0 - arrow).max(0.0));
        let w = winui::text_width_font(p, font.clone(), &label).ceil();
        let x = if *col == NAME { *x0 } else { x1 - w - arrow };
        text_font(p, font, x, mid + 4.0, &label, ink);
        if let Some(asc) = sorted {
            chevron(p, pos2(x + w + ARROW_W - 5.5, mid), asc, ink);
        }
        if st.sort_keys && st.sort_focus == *col && winui::keyboard_in_use(ui.ctx()) {
            winui::focus_ring_round(p, winui::rect(rc), crate::theme::metrics().part_radius);
        }
        if click.is_some_and(|q| q.x >= rc.left() && q.x < rc.right()) {
            clicked = Some(*col);
        }
        let id = egui::Id::unique(("sort-head", *col));
        heads_ui.interact(winui::rect(rc), id, egui::Sense::hover());
        let name = sort_name(sortcol, sorted);
        ui.ctx().accesskit_node_builder(id, |n| {
            n.set_role(egui::Role::Button);
            n.set_label(name);
            n.add_action(egui::accesskit::Action::Click);
            n.set_toggled(if sorted.is_some() {
                egui::accesskit::Toggled::True
            } else {
                egui::accesskit::Toggled::False
            });
        });
        if ui.input(|i| i.has_accesskit_action_request(id, egui::accesskit::Action::Click)) {
            clicked = Some(*col);
        }
    }
    clicked
}

/// A sort head's name: "Sort by Size", the sorted one with ", ascending" or ", descending".
pub fn sort_name(col: SortCol, sorted: Option<bool>) -> String {
    let base = crate::i18n::fmt(
        // i18n: a column head of the list, to screen readers; {column} its title
        crate::i18n::t("Sort by {column}"),
        &[("column", crate::i18n::tc("column", col.title()))],
    );
    match sorted {
        // i18n: after "Sort by Size": the list is sorted by it, smallest first
        Some(true) => format!("{base}{}", crate::i18n::t(", ascending")),
        // i18n: after "Sort by Size": the list is sorted by it, largest first
        Some(false) => format!("{base}{}", crate::i18n::t(", descending")),
        None => base,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_cells_keep_their_own_direction() {
        const FSI: char = '\u{2068}';
        const LRI: char = '\u{2066}';
        const PDI: char = '\u{2069}';
        assert_eq!(cell_text(NAME, "تقرير.pdf"), format!("{FSI}تقرير.pdf{PDI}"));
        assert_eq!(
            cell_text(NAME, "report.zip"),
            format!("{FSI}report.zip{PDI}")
        );
        // The values read left to right.
        assert_eq!(cell_text(ADDED, "Nov 19"), format!("{LRI}Nov 19{PDI}"));
        assert_eq!(cell_text(SIZE, ""), "");
        // A cut keeps the "..." inside the isolate.
        let cut: String = cell_text(NAME, "abcdef")
            .chars()
            .take(4)
            .collect::<String>()
            + "...";
        assert_eq!(cut, format!("{FSI}abc..."));
    }

    pub(crate) fn row(name: &str, spoken: &str) -> Row {
        let mut cells: [String; COLS] = Default::default();
        cells[NAME] = name.into();
        Row {
            glyph: crate::glyph::Glyph::Stopped(Some(0.63)),
            cells,
            note: String::new(),
            note_stays: false,
            rule_before: false,
            error: false,
            rate_tip: None,
            commands: vec![Command {
                icon: "tb-resume",
                label: "Resume".into(),
            }],
            spoken: spoken.into(),
        }
    }

    /// Runs the list twice in a 900 x 400 window, `input` given to the second frame; its
    /// response and the AccessKit nodes.
    fn run(
        st: &mut ListState,
        rows: &[Row],
        selected: &[bool],
        events: Vec<egui::Event>,
    ) -> (
        ListResponse,
        Vec<(egui::accesskit::NodeId, egui::accesskit::Node)>,
    ) {
        let _fonts = crate::theme::font_tests();
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut nodes = Vec::new();
        let mut last = ListResponse::default();
        for frame in 0..2 {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(900.0, 400.0))),
                    events: if frame == 1 {
                        events.clone()
                    } else {
                        Vec::new()
                    },
                    ..Default::default()
                },
                |ui| {
                    let outer = Rect::from_min_size(pos2(0.0, 0.0), egui::vec2(900.0, 400.0));
                    last = show(ui, outer, st, rows, selected, Some(1), &|_| String::new());
                },
            );
            out.textures_delta.clear();
            nodes = out
                .platform_output
                .accesskit_update
                .expect("AccessKit is on")
                .nodes;
        }
        (last, nodes)
    }

    /// The list gives screen readers its rows, each named by its spoken text, and its heads as
    /// a Sort toolbar, the sorted head pressed.
    #[test]
    fn the_list_exposes_its_rows_and_its_sort_heads() {
        let rows = vec![
            row("a.zip", "a.zip, complete"),
            row("b.iso", "b.iso, stopped at 63%"),
        ];
        let mut st = ListState::default();
        let (_, nodes) = run(&mut st, &rows, &[false, true], Vec::new());
        let mut options: Vec<(String, bool)> = nodes
            .iter()
            .filter(|(_, n)| n.role() == egui::accesskit::Role::Row)
            .map(|(_, n)| {
                (
                    n.label().unwrap_or_default().to_owned(),
                    n.is_selected() == Some(true),
                )
            })
            .collect();
        options.sort();
        assert_eq!(
            options,
            [
                ("a.zip, complete".to_owned(), false),
                ("b.iso, stopped at 63%".to_owned(), true),
            ]
        );
        let heads: Vec<String> = nodes
            .iter()
            .filter(|(_, n)| n.role() == egui::accesskit::Role::Button)
            .filter_map(|(_, n)| n.label().map(str::to_owned))
            .collect();
        assert!(
            heads.contains(&"Sort by Added, descending".to_owned()),
            "{heads:?}"
        );
        assert!(heads.contains(&"Sort by Name".to_owned()));
        assert!(
            nodes
                .iter()
                .any(|(_, n)| n.role() == egui::accesskit::Role::Toolbar
                    && n.label() == Some("Sort"))
        );
    }

    /// Where something floats over the list, a row under the pointer isn't lit.
    #[test]
    fn a_row_under_what_floats_over_it_is_not_lit() {
        let rows = vec![row("a", "a"), row("b", "b"), row("c", "c")];
        for covered in [false, true] {
            let mut st = ListState::default();
            run(&mut st, &rows, &[false; 3], Vec::new());
            let at = st.row_rect(0).expect("drawn");
            if covered {
                st.covered.push(at);
            }
            let over = vec![egui::Event::PointerMoved(at.center())];
            let (_, nodes) = run(&mut st, &rows, &[false; 3], over);
            let lit = nodes.iter().any(|(_, n)| n.label() == Some("Resume a"));
            assert_eq!(lit, !covered);
        }
    }

    /// A column is as wide as its widest date, whichever row has it: the months' names aren't
    /// equally wide.
    #[test]
    fn no_date_is_cut() {
        let _fonts = crate::theme::font_tests();
        let ctx = egui::Context::default();
        let dates = ["May 5, 2025", "Nov 19, 2025", "Jul 12, 2025"];
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            for by in 0..3 {
                let rows: Vec<Row> = (0..3)
                    .map(|k| {
                        let mut r = row("a", "a");
                        r.cells[ADDED] = dates[(k + by) % 3].into();
                        r
                    })
                    .collect();
                let w = value_widths(ui.painter(), &rows, &[NAME, ADDED])[ADDED];
                for d in dates {
                    let need = winui::text_width_font(ui.painter(), numbers_font(), d);
                    assert!(w >= need, "{d}: {need} in {w}");
                }
            }
        });
        out.textures_delta.clear();
    }

    /// The rows are a grid's: each with its ring's value, and the lit one's commands its
    /// children, named with the download ("Resume b.iso") and asked for by a screen reader.
    #[test]
    fn the_grid_gives_each_row_its_value_and_its_commands() {
        use egui::accesskit::{Action, Role};
        let rows = vec![row("a.zip", "a"), row("b.iso", "b")];
        let mut st = ListState::default();
        let (_, nodes) = run(&mut st, &rows, &[false, false], Vec::new());
        assert!(
            nodes
                .iter()
                .any(|(_, n)| n.role() == Role::Grid && n.label() == Some("Downloads"))
        );
        let values: Vec<_> = nodes
            .iter()
            .filter(|(_, n)| n.role() == Role::Row)
            .map(|(_, n)| n.numeric_value())
            .collect();
        assert_eq!(values, [Some(63.0), Some(63.0)]);
        let named = |want: &str| {
            let plain = |s: &str| s.replace(['\u{2068}', '\u{2069}'], "");
            nodes
                .iter()
                .find(|(_, n)| n.role() == Role::Button && plain(n.label().unwrap_or("")) == want)
                .map(|(id, _)| *id)
        };
        // The focused row (1) is lit; the other shows nothing.
        let (resume, more) = (named("Resume b.iso"), named("More b.iso"));
        assert!(named("Resume a.zip").is_none());
        let lit = nodes
            .iter()
            .find(|(_, n)| n.role() == Role::Row && n.label() == Some("b"))
            .expect("the lit row");
        // Under the row: in the part of it that holds them.
        let held: Vec<_> = nodes
            .iter()
            .filter(|(id, _)| lit.1.children().contains(id))
            .flat_map(|(_, n)| n.children().to_vec())
            .collect();
        assert_eq!(held, [resume.expect("named"), more.expect("named")]);
        let ask = |target| {
            egui::Event::AccessKitActionRequest(egui::accesskit::ActionRequest {
                action: Action::Click,
                target_tree: egui::accesskit::TreeId::ROOT,
                target_node: target,
                data: None,
            })
        };
        let (r, _) = run(&mut st, &rows, &[false; 2], vec![ask(resume.unwrap())]);
        assert_eq!(r.command, Some((1, 0)));
        let (r, _) = run(&mut st, &rows, &[false; 2], vec![ask(more.unwrap())]);
        let at = r.context.expect("its menu");
        assert_eq!((at.0, Some(at.1)), (Some(1), st.row_rect(1)));
    }

    /// All's groups: a rule's room before each new one, none before the first; a place in that
    /// room is no row's.
    #[test]
    fn a_new_group_makes_room_for_its_rule() {
        let mut rows = vec![row("a", "a"), row("b", "b"), row("c", "c")];
        rows[2].rule_before = true;
        let mut st = ListState::default();
        st.lay_out(&rows);
        let h = st.row_h;
        let gap = RULE_ABOVE + RULE_BELOW;
        assert_eq!(st.tops, [TOP_ROOM, TOP_ROOM + h, TOP_ROOM + 2.0 * h + gap]);
        assert_eq!(st.total, TOP_ROOM + 3.0 * h + gap + END_ROOM);
        assert_eq!(st.first_at(TOP_ROOM + h - 0.5), 0);
        assert_eq!(st.first_at(TOP_ROOM + h), 1);
        assert_eq!(st.first_at(TOP_ROOM + 2.0 * h + 1.0), 2);
        st.lay_out(&[]);
        assert_eq!((st.total, st.first_at(50.0)), (0.0, 0));
    }

    /// The Sort toolbar from the keyboard: arrows move between the shown heads, Enter sorts by
    /// the focused one. A hidden column has no head.
    #[test]
    fn the_sort_toolbar_moves_and_sorts_from_the_keyboard() {
        let rows = vec![row("a.zip", "a")];
        let mut st = ListState {
            sort_keys: true,
            shown: [true, true, true, false, false],
            ..ListState::default()
        };
        st.set_keys(false);
        let key = |k| egui::Event::Key {
            key: k,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        let (_, _) = run(&mut st, &rows, &[false], vec![key(egui::Key::End)]);
        assert_eq!(
            st.sort_focus, LEFT,
            "End: the last shown head, Size and Added folded"
        );
        let (r, _) = run(&mut st, &rows, &[false], vec![key(egui::Key::Enter)]);
        assert_eq!(r.sort, Some(SortCol::TimeLeft));
    }

    #[test]
    fn a_sort_heads_name_says_its_direction() {
        assert_eq!(sort_name(SortCol::Size, None), "Sort by Size");
        assert_eq!(
            sort_name(SortCol::Name, Some(true)),
            "Sort by Name, ascending"
        );
        assert_eq!(
            sort_name(SortCol::Added, Some(false)),
            "Sort by Added, descending"
        );
    }
}
