//! The download list (plan 14a's model): five columns (Name, Transfer rate, Time left, Size,
//! Added), their heads a Sort toolbar (a click sorts, again reverses), the rows' state word and
//! note in the Name cell, and each row's hover commands. The column chooser, the drag, resize
//! and filters of IDM's header went with plan 14a; the views and the Type menu (`views.rs`)
//! choose the rows. Plan 14b gives the rows, their glyph and the heads their look.

use egui::{Color32, Pos2, Rect, Ui, pos2};

use crate::chrome::{IconKey, ShellIcons};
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
    /// Light: the one grid colour, 1 px lines (light-main.md).
    GRID_H => list_grid;
    /// Selected row (list focused): Windows' accent, with white text and a dotted focus outline
    /// in its inverse.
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
/// The columns' widths but Name's, which takes the rest (at least [`NAME_MIN`]).
const WIDTHS: [f32; COLS] = [0.0, 120.0, 100.0, 100.0, 110.0];
const NAME_MIN: f32 = 200.0;
/// The hover commands' height and the room between them.
const COMMAND_H: f32 = 24.0;
const COMMAND_GAP: f32 = 4.0;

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

/// One row as drawn.
pub struct Row {
    /// The file-type icon (14b replaces it with the state's ring glyph).
    pub icon: IconKey,
    /// The cells, by slot: the name, then the four values (empty where nothing shows).
    pub cells: [String; COLS],
    /// The state as a plain word ("Downloading", "Error"), until 14b draws its glyph.
    pub state: String,
    /// The row's note ("Torrent, 12 peers", "Error: <reason>"), shown on hover, selection or
    /// focus; an error's always, in the error colour.
    pub note: String,
    pub error: bool,
    /// The speed limit holding the download back (upstream issue 1191): the rate cell's tip.
    pub rate_tip: Option<String>,
    /// Its hover commands' labels, translated (More follows them).
    pub commands: Vec<String>,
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
    /// Right-click, Shift+F10, the Menu key or a row's More: the row (None = blank space) and
    /// where its menu opens.
    pub context: Option<(Option<usize>, Pos2)>,
    /// A row's hover command: (row, its index in [`Row::commands`]).
    pub command: Option<(usize, usize)>,
    /// A column head was clicked (or pressed from the keyboard on the Sort toolbar).
    pub sort: Option<SortCol>,
    /// The list scrolled this frame (its row menu closes).
    pub scrolled: bool,
}

pub struct ListState {
    /// Vertical scroll in px (shown snapped to whole rows, as a Win32 list view scrolls).
    pub scroll: f32,
    /// The list has the keys: the selection in its colour (grey while it hasn't).
    focused: bool,
    /// Bring this row into view on the next frame (Find).
    pub scroll_to: Option<usize>,
    /// A selection box being dragged: where it started (x in content, y in rows' space) and
    /// whether Ctrl adds it to the selection.
    marquee: Option<(Pos2, bool)>,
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
            // The list has the keys from the start (as Explorer's does), not after a click.
            focused: true,
            scroll_to: None,
            marquee: None,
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
    client_h: f32,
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
    let page = ((client_h - row_h) / row_h).floor().max(1.0) as isize;
    // The first row in view (the list scrolls by whole rows).
    let top = (st.scroll / row_h).round() as isize;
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

/// Paint the list inside `outer`. `selected`: each row's selection; `focus`: the focused row
/// (the dotted outline, where keys move from).
#[allow(clippy::too_many_arguments)]
pub fn show(
    ui: &mut Ui,
    outer: Rect,
    st: &mut ListState,
    rows: &[Row],
    selected: &[bool],
    focus: Option<usize>,
    icons: &mut ShellIcons,
    // The state's tip for row `i` (asked for the row under the pointer only).
    status_tip: &dyn Fn(usize) -> String,
) -> ListResponse {
    let mut out = ListResponse::default();
    let row_h = st.row_h;
    // `outer` and everything below are English (the main window's layout): each part is made
    // where it is on screen (`screen`, `fill`, `text_font`), and the pointer is read in English.
    let screen = winui::rect;
    let english = |q: Pos2| pos2(winui::mx(q.x), q.y);
    // Focus follows the last press: inside the list focuses it, anywhere else unfocuses it.
    if ui.input(|i| i.pointer.any_pressed()) {
        st.focused = ui
            .ctx()
            .pointer_interact_pos()
            .is_some_and(|p| screen(outer).contains(p));
        if st.focused {
            st.sort_keys = false;
        }
    }
    let p = ui.painter_at(screen(outer));
    let (cl, ct, cr, cb) = (
        outer.left(),
        outer.top(),
        outer.right() - 1.0,
        outer.bottom() - 1.0,
    );
    fill(&p, cl, ct, cr, cb, BG());
    let font = winui::segoe();
    let client_h = cb - ct + 1.0;
    let rows_h = rows.len() as f32 * row_h;
    let menu_key = keyboard(ui, st, rows, focus, client_h, &mut out);
    sort_keys(ui, st, &mut out);
    let need_v = rows_h > client_h - header_h();
    // Inclusive right edge of the header and rows.
    let rr = cr - if need_v { scrollbar::THICK } else { 0.0 };
    let rb = cb;

    // Column spans in display order: (slot, x, right) with the separator on the last pixel.
    // Name takes what the others leave.
    let others: f32 = st.columns().iter().map(|c| WIDTHS[*c]).sum();
    let name_w = (rr - cl + 1.0 - others).max(NAME_MIN).floor();
    let cols: Vec<(usize, f32, f32)> = {
        let mut v = Vec::new();
        let mut x = cl;
        for c in st.columns() {
            let w = if c == NAME { name_w } else { WIDTHS[c] };
            v.push((c, x, x + w - 1.0));
            x += w;
        }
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
    if hresp.clicked()
        && let Some(pp) = pointer
        && let Some((col, ..)) = cols.iter().find(|(_, x0, x1)| pp.x >= *x0 && pp.x <= *x1)
    {
        out.sort = Some(SortCol::ALL[*col]);
        st.sort_focus = *col;
    }
    {
        let p = p.with_clip_rect(screen(header));
        fill(&p, cl, ct, rr, ct + header_h() - 1.0, HEADER_BG());
        heads(ui, &p, st, &hresp, &cols, (cl, ct, rr));
    }

    // ---- body ------------------------------------------------------------------------------
    let body_top = ct + header_h();
    let body = Rect::from_min_max(pos2(cl, body_top), pos2(rr + 1.0, rb + 1.0));
    out.body = Some(body);
    let resp = ui.interact(
        screen(body),
        egui::Id::unique("download-list"),
        winui::pointer_drag(),
    );
    winui::expose(
        &resp,
        egui::Role::ListBox,
        crate::i18n::t("Downloads"),
        true,
        None,
    );
    if let Some(f) = focus {
        let row = egui::Id::unique(("download-row", f));
        ui.ctx()
            .accesskit_node_builder(resp.id, |n| n.set_active_descendant(row.accesskit_id()));
    }
    let bp = p.with_clip_rect(screen(body));
    // Fully visible rows; the list scrolls by whole rows until the last one is fully shown.
    let page_rows = (body.height() / row_h).floor().max(1.0);
    let max_scroll = (rows.len() as f32 - page_rows).max(0.0) * row_h;
    let scroll_before = st.scroll;
    if resp.hovered() {
        st.scroll += winui::wheel_rows(ui, row_h, page_rows) * row_h;
    }
    let row_id = |idx: usize| egui::Id::unique(("download-row", idx));
    let a11y = ui
        .ctx()
        .accesskit_node_builder(resp.id, |n| n.set_size_of_set(rows.len()))
        .is_some();
    let page = (body.height() / row_h).floor().max(1.0) as usize;
    let reach = winui::reachable_rows(rows.len(), (st.scroll / row_h).round() as usize, page);
    if a11y && let Some(idx) = winui::row_asked_for(ui, reach.clone(), row_id) {
        st.scroll_to = Some(idx);
    }
    if let Some(row) = st.scroll_to.take() {
        let top = row as f32 * row_h;
        if top < st.scroll {
            st.scroll = top;
        } else if top + row_h > st.scroll + page_rows * row_h {
            st.scroll = top + row_h - page_rows * row_h;
        }
    }
    st.scroll = st.scroll.clamp(0.0, max_scroll);
    out.scrolled = (st.scroll - scroll_before).abs() > 0.5;
    let shown_scroll = (st.scroll / row_h).round() * row_h;
    let first = (shown_scroll / row_h).floor() as usize;
    let visible = (body.height() / row_h).ceil() as usize + 1;
    let last_right = cols.last().map_or(cl, |s| s.2);
    let mut tip_under_pointer = None;
    let keys_in_use = winui::keyboard_in_use(ui.ctx());
    let ppp = ui.ctx().pixels_per_point();
    let mut rows_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(screen(body))
            .accessibility_parent(resp.id),
    );
    rows_ui.set_clip_rect(Rect::NOTHING);
    let expose_row = |idx: usize, row: &Row, picked: bool| {
        let top = body_top + (idx as f32 - first as f32) * row_h;
        let bounds = screen(Rect::from_min_size(
            pos2(cl, top),
            egui::vec2(rr - cl, row_h),
        ));
        rows_ui.interact(bounds, row_id(idx), egui::Sense::hover());
        ui.ctx().accesskit_node_builder(row_id(idx), |n| {
            n.set_role(egui::Role::ListBoxOption);
            n.set_label(row.spoken.clone());
            n.set_selected(picked);
            // AccessKit counts from 0 (UI Automation and AT-SPI say idx + 1).
            n.set_position_in_set(idx);
            n.set_size_of_set(rows.len());
            n.add_action(egui::accesskit::Action::ScrollIntoView);
            n.set_bounds(egui::accesskit::Rect {
                x0: (bounds.left() * ppp) as f64,
                y0: (bounds.top() * ppp) as f64,
                x1: (bounds.right() * ppp) as f64,
                y1: (bounds.bottom() * ppp) as f64,
            });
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
    let hover_row = resp.hover_pos().map(english).and_then(|h| {
        (body.contains(h) && h.x <= last_right)
            .then(|| ((h.y - body_top + shown_scroll) / row_h).floor() as usize)
            .filter(|i| *i < rows.len())
    });
    // The hover commands drawn this frame: (row, command or None for More, English rect).
    let mut buttons: Vec<(usize, Option<usize>, Rect)> = Vec::new();
    let inset = ((row_h - 17.0) / 2.0).max(0.0).floor();
    for k in 0..visible {
        let idx = first + k;
        let top = body_top + k as f32 * row_h;
        if let Some(row) = rows.get(idx) {
            let picked = selected.get(idx).copied().unwrap_or(false);
            expose_row(idx, row, picked);
            let sel = picked && st.focused;
            let has_focus = focus == Some(idx) && st.focused && keys_in_use;
            let (right, bottom) = (last_right - 1.0, top + row_h - 2.0);
            if sel {
                fill(&bp, cl, top, right, bottom, SELECTED());
            } else if picked {
                // Unfocused: still shown, in the inactive selection grey, as Explorer shows it.
                fill(&bp, cl, top, right, bottom, winui::SELECTED_INACTIVE());
            }
            if has_focus {
                let dot = if sel {
                    crate::theme::colors().selection_focus
                } else {
                    TEXT()
                };
                dotted(&bp, cl, top, right, bottom, dot);
            }
            let inner = top + inset;
            let lit =
                hover_row == Some(idx) || picked || focus == Some(idx) || st.menu_row == Some(idx);
            let ink = if sel { winui::SELECTION_TEXT() } else { TEXT() };
            let muted = if sel {
                winui::SELECTION_TEXT()
            } else {
                crate::theme::colors().text_secondary
            };
            for (c, x0, x1) in &cols {
                let cell = Rect::from_min_max(pos2(*x0, top), pos2(*x1 - 1.0, top + row_h));
                let clip = bp.with_clip_rect(screen(cell.intersect(body)));
                let hovered = resp
                    .hover_pos()
                    .map(english)
                    .is_some_and(|h| cell.contains(h));
                if *c == NAME {
                    let mut end = x1 - 10.0;
                    // The hover commands at the cell's end: on hover, selection, focus, or
                    // while its menu is open; More last.
                    if lit {
                        let labels: Vec<(Option<usize>, &str)> = row
                            .commands
                            .iter()
                            .enumerate()
                            .map(|(k, l)| (Some(k), l.as_str()))
                            // i18n: a row's last hover command: its menu of every command
                            .chain([(None, crate::i18n::t("More"))])
                            .collect();
                        let y = (top + (row_h - COMMAND_H) / 2.0).round();
                        for (k, label) in labels.into_iter().rev() {
                            let w = winui::text_width_font(&bp, font.clone(), label).ceil() + 16.0;
                            let rc =
                                Rect::from_min_size(pos2(end - w, y), egui::vec2(w, COMMAND_H));
                            if rc.left() < x0 + 140.0 {
                                break;
                            }
                            let over = resp
                                .hover_pos()
                                .map(english)
                                .is_some_and(|h| rc.contains(h));
                            let c = crate::theme::colors();
                            clip.rect_filled(
                                screen(rc),
                                crate::theme::metrics().part_radius,
                                if over { c.button_hot } else { c.button },
                            );
                            clip.rect_stroke(
                                screen(rc),
                                crate::theme::metrics().part_radius,
                                egui::Stroke::new(1.0, c.button_border),
                                egui::StrokeKind::Inside,
                            );
                            text_font(
                                &clip,
                                font.clone(),
                                rc.left() + 8.0,
                                y + 16.0,
                                label,
                                c.text,
                            );
                            if over {
                                tip_under_pointer = Some(label.to_owned());
                            }
                            buttons.push((idx, k, rc));
                            end = rc.left() - COMMAND_GAP;
                        }
                    }
                    icons.paint_in(ui, &bp, row.icon.clone(), pos2(x0 + 10.0, inner));
                    let tx = x0 + 10.0 + 16.0 + 8.0;
                    let room = (end - tx).max(0.0);
                    let name = cell_text(NAME, &row.cells[NAME]);
                    // The name takes at most 62% of the cell; the state and note the rest.
                    let shown = winui::ellipsize(&bp, &font, &name, room.min((x1 - x0) * 0.62));
                    let drawn = text_font(&clip, font.clone(), tx, inner + 12.0, &shown, ink);
                    let after = winui::rect(drawn).right();
                    let note = if lit || row.error {
                        format!("{}  {}", row.state, row.note)
                    } else {
                        row.state.clone()
                    };
                    let note_x = after + 12.0;
                    let note_shown =
                        winui::ellipsize(&bp, &font, note.trim_end(), (end - note_x).max(0.0));
                    let note_ink = if row.error && !sel {
                        winui::ERROR()
                    } else {
                        muted
                    };
                    text_font(
                        &clip,
                        font.clone(),
                        note_x,
                        inner + 12.0,
                        &note_shown,
                        note_ink,
                    );
                    if hovered && tip_under_pointer.is_none() {
                        let tip = status_tip(idx);
                        if shown != name || note_shown != note.trim_end() {
                            tip_under_pointer =
                                Some(format!("{}\n{}", row.cells[NAME], note.trim_end()));
                        } else if !tip.is_empty() {
                            tip_under_pointer = Some(tip);
                        }
                    }
                    continue;
                }
                let value = cell_text(*c, &row.cells[*c]);
                let s = winui::ellipsize(&bp, &numbers_font(), &value, (x1 - x0 - 19.0).max(0.0));
                if hovered {
                    if *c == RATE && !row.cells[*c].is_empty() {
                        tip_under_pointer = row.rate_tip.clone().or(tip_under_pointer.take());
                    } else if s != value {
                        tip_under_pointer = Some(row.cells[*c].clone());
                    }
                }
                // The numbers in tabular figures, to the column's end.
                let w = winui::text_width_font(&bp, numbers_font(), &s).ceil();
                let tx = (x1 - 10.0 - w).max(x0 + 10.0);
                text_font(&clip, numbers_font(), tx, inner + 12.0, &s, ink);
            }
        }
        let gy = top + row_h - 1.0;
        if idx < rows.len() {
            fill(&bp, cl, gy, rr, gy, GRID_H());
        }
    }
    expose_out_of_view(reach.start.max(first + visible)..reach.end);
    if let Some(full) = tip_under_pointer {
        resp.clone().on_hover_text_at_pointer(full);
    }

    // ---- scroll bar ------------------------------------------------------------------------
    if need_v {
        let track = screen(Rect::from_min_max(
            pos2(rr + 1.0, ct),
            pos2(cr + 1.0, rb + 1.0),
        ));
        let mut pos_rows = shown_scroll / row_h;
        if scrollbar::bar(
            ui,
            egui::Id::unique("list-vbar"),
            track,
            true,
            rows.len() as f32,
            page_rows,
            1.0,
            &mut pos_rows,
        ) {
            st.scroll = pos_rows.round() * row_h;
            out.scrolled = true;
            ui.ctx().request_repaint();
        }
    }

    // ---- row hit testing -------------------------------------------------------------------
    let row_at = |pos: Pos2| -> Option<usize> {
        if !body.contains(pos) || pos.x > last_right {
            return None;
        }
        let idx = ((pos.y - body_top + shown_scroll) / row_h).floor() as usize;
        (idx < rows.len()).then_some(idx)
    };
    let mods = ui.input(|i| i.modifiers);
    if let Some(on_screen) = resp.interact_pointer_pos()
        && let pos = english(on_screen)
        && body.contains(pos)
    {
        let button = buttons.iter().find(|(_, _, rc)| rc.contains(pos));
        if resp.clicked()
            && let Some((row, k, rc)) = button
        {
            // A hover command acts on its own row only; More opens its menu at it.
            match k {
                Some(k) => out.command = Some((*row, *k)),
                None => {
                    out.pick = Some(match selected.get(*row).copied().unwrap_or(false) {
                        true => Pick::Focus(*row),
                        false => Pick::Only(*row),
                    });
                    let at = pos2(winui::mx(rc.right()), rc.bottom());
                    out.context = Some((Some(*row), at));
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
            // the row alone is selected; on blank space the selection is cleared.
            let row = row_at(pos);
            out.pick = Some(match row {
                Some(i) if selected.get(i).copied().unwrap_or(false) => Pick::Focus(i),
                Some(i) => Pick::Only(i),
                None => Pick::Clear,
            });
            out.context = Some((row, on_screen));
        }
    }
    // Shift+F10 / the Menu key: the focused row's menu, under it.
    if menu_key {
        let at = focus.map_or(body.left_top() + egui::vec2(20.0, 4.0), |f| {
            pos2(
                cl + 20.0,
                (body_top + (f as f32 + 1.0) * row_h - shown_scroll)
                    .clamp(body.top(), body.bottom()),
            )
        });
        out.context = Some((focus, pos2(winui::mx(at.x), at.y)));
    }

    // A selection box, dragged from blank space (below the rows), as in Explorer: the rows it
    // touches are selected, Ctrl adds them; dragging past the top or bottom scrolls.
    if resp.drag_started()
        && let Some(origin) = ui.input(|i| i.pointer.press_origin()).map(english)
        && body.contains(origin)
        && row_at(origin).is_none()
    {
        st.marquee = Some((
            pos2(origin.x, origin.y - body_top + shown_scroll),
            mods.command,
        ));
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
            let touches_columns = x0 <= last_right && x1 >= cl;
            let picked: Vec<usize> = if touches_columns {
                let first = (y0.max(0.0) / row_h).floor() as usize;
                let last = (y1.max(0.0) / row_h).floor() as usize;
                (first..=last.min(rows.len().saturating_sub(1)))
                    .filter(|i| *i < rows.len())
                    .collect()
            } else {
                Vec::new()
            };
            out.pick = Some(Pick::Rows { rows: picked, add });
            let shown = Rect::from_min_max(
                pos2(x0, y0 + body_top - st.scroll),
                pos2(x1, y1 + body_top - st.scroll),
            );
            let bp = p.with_clip_rect(winui::rect(body));
            let shown = winui::rect(shown);
            bp.rect_filled(shown, 0.0, crate::theme::colors().marquee);
            bp.rect_stroke(
                shown,
                0.0,
                egui::Stroke::new(1.0, crate::theme::colors().marquee_border),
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

/// A cell's text as drawn in column `col`: a name keeps its own direction (a first-strong
/// isolate); the values read left to right. The cut happens inside the isolate.
fn cell_text(col: usize, s: &str) -> String {
    match col {
        NAME => crate::i18n::isolate(s),
        _ if s.is_empty() => String::new(),
        _ => crate::i18n::ltr(s),
    }
}

/// A focus outline: every other pixel of the rectangle's edge (inclusive pixel bounds).
fn dotted(p: &egui::Painter, l: f32, t: f32, r: f32, b: f32, color: Color32) {
    let mut x = l;
    while x <= r {
        fill(p, x, t, x, t, color);
        fill(p, x, b, x, b, color);
        x += 2.0;
    }
    let mut y = t;
    while y <= b {
        fill(p, l, y, l, y, color);
        fill(p, r, y, r, y, color);
        y += 2.0;
    }
}

fn numbers_font() -> egui::FontId {
    egui::FontId::new(
        crate::theme::metrics().font_ui,
        egui::FontFamily::Name(crate::theme::NUMBERS.into()),
    )
}

/// The heads: each title in the muted ink, 10 in from the column's start (its end for a value
/// column), the sort chevron after it; the Sort toolbar's focused head ringed while it has the
/// keys. Each head is a button for screen readers, "Sort by <column>", pressed when sorted.
fn heads(
    ui: &mut Ui,
    p: &egui::Painter,
    st: &ListState,
    hresp: &egui::Response,
    cols: &[(usize, f32, f32)],
    (cl, ct, rr): (f32, f32, f32),
) {
    let english = |q: Pos2| pos2(winui::mx(q.x), q.y);
    let hh = header_h();
    let c = crate::theme::colors();
    fill(p, cl, ct + hh - 1.0, rr, ct + hh - 1.0, c.header_line);
    let font = egui::FontId::new(
        crate::theme::metrics().font_ui,
        egui::FontFamily::Name("geist-medium".into()),
    );
    let baseline = ct + (hh / 2.0).floor() + 3.0;
    let mut heads_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(winui::rect(Rect::from_min_max(
                pos2(cl, ct),
                pos2(rr, ct + hh),
            )))
            .accessibility_parent(hresp.id),
    );
    heads_ui.set_clip_rect(Rect::NOTHING);
    for (col, x0, x1) in cols {
        let hovered = hresp
            .hover_pos()
            .map(english)
            .is_some_and(|h| h.x >= *x0 && h.x <= *x1);
        let state = match (hovered, hresp.is_pointer_button_down_on()) {
            (false, _) => winui::State::Normal,
            (true, false) => winui::State::Hot,
            (true, true) => winui::State::Pressed,
        };
        if let Some(t) = winui::subtle_fill(state, c) {
            fill(p, *x0, ct, x1 - 1.0, ct + hh - 2.0, t);
        }
        let sortcol = SortCol::ALL[*col];
        let sorted = (st.sort.col == sortcol).then_some(st.sort.ascending);
        let title = crate::i18n::tc("column", sortcol.title());
        let marks = sorted.map_or(0.0, |_| 16.0);
        let label = winui::ellipsize(p, &font, title, (x1 - x0 - 20.0 - marks).max(0.0));
        let w = winui::text_width_font(p, font.clone(), &label).ceil();
        let tx = if *col == NAME {
            x0 + 10.0
        } else {
            (x1 - 10.0 - w - marks).max(x0 + 10.0)
        };
        let clip = p.with_clip_rect(winui::rect(Rect::from_x_y_ranges(*x0..=*x1, ct..=ct + hh)));
        text_font(&clip, font.clone(), tx, baseline, &label, winui::MUTED());
        let mid = ct + (hh / 2.0).floor();
        if let Some(asc) = sorted {
            // Down for descending, up for ascending.
            let cx = tx + w + 4.0 + 6.0;
            let d = if asc { -1.0 } else { 1.0 };
            clip.line(
                vec![
                    pos2(winui::mx(cx - 3.5), mid - 1.75 * d),
                    pos2(winui::mx(cx), mid + 1.75 * d),
                    pos2(winui::mx(cx + 3.5), mid - 1.75 * d),
                ],
                egui::Stroke::new(1.5, winui::MUTED()),
            );
        }
        let rc = Rect::from_min_max(pos2(*x0, ct), pos2(*x1, ct + hh - 1.0));
        if st.sort_keys && st.sort_focus == *col && winui::keyboard_in_use(ui.ctx()) {
            winui::focus_ring_round(p, winui::rect(rc.shrink(2.0)), 3.0);
        }
        let id = egui::Id::unique(("sort-head", *col));
        heads_ui.interact(winui::rect(rc), id, egui::Sense::hover());
        let name = sort_name(sortcol, sorted);
        ui.ctx().accesskit_node_builder(id, |n| {
            n.set_role(egui::Role::Button);
            n.set_label(name);
            n.set_toggled(if sorted.is_some() {
                egui::accesskit::Toggled::True
            } else {
                egui::accesskit::Toggled::False
            });
        });
    }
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
            icon: IconKey::Ext(String::new()),
            cells,
            state: "Stopped".into(),
            note: String::new(),
            error: false,
            rate_tip: None,
            commands: vec!["Resume".into()],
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
                    last = show(
                        ui,
                        outer,
                        st,
                        rows,
                        selected,
                        Some(1),
                        &mut ShellIcons,
                        &|_| String::new(),
                    );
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
            .filter(|(_, n)| n.role() == egui::accesskit::Role::ListBoxOption)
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
