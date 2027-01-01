//! The two optional parts of the main window (Graphite phase 06): the paste bar under the
//! toolbar, which adds a download from an address as Add URL's OK does, and the details pane
//! beside the list. `app.rs` and `chrome.rs` are large, so they get a module of their own.
//!
//! - [`PasteBar`]: the paste bar's state, kept by `App` across frames.
//! - [`PasteEvent`]: what the paste bar reports to `App` in a frame.
//! - [`paste_field_id`]: the address field's egui id (Tab rotation, the typing gate, tests).
//! - [`paste_bar`]: the band's painter; [`paste_geometry`]: where its parts go in a width.
//! - [`submit`]: what a submit does to the field, and the address it hands on.
//! - [`ctrl_v`]: whether this frame's Ctrl+V is the paste bar's, and its text.
//! - [`Stop`], [`next_stop`], [`current_stop`], [`tab_keys`]: the main window's Tab rotation
//!   and F6 between the paste bar, the list pane's stops, the title bar and the toolbar.
//! - [`segment_cells`]: the details pane's 8 segment cells, from the byte ranges that have come.
//! - [`details_width`]: the details pane's drawn width, its saved width limited (D11).
//! - [`DetailsView`], [`OneDownload`], [`Primary`], [`DetailsAction`]: what the details pane
//!   shows and asks for; [`shown`], [`one_download`] and their helpers build it without `App`.

use egui::{Pos2, Rect, Ui, pos2, vec2};

use crate::chrome::Layout;
use crate::list::StatusKind;
use crate::model::{self, Item, Status};
use crate::winui::{self, ButtonKind};

/// The paste bar's state, kept by `App` across frames.
#[derive(Debug, Default)]
pub struct PasteBar {
    /// The address field's text: always one line (`fill`, and the field's own paste).
    pub text: String,
    /// "Invalid address" after a rejected submit, until the field is edited (D2).
    pub error: Option<String>,
    /// The history drop list is open.
    pub list_open: bool,
    /// Ask the field to take the focus on the next frame (Tab, Ctrl+V).
    pub focus_next: bool,
    /// A menu or a popup menu of the main window is open (set each frame, as the list's): its
    /// keys (Enter, Escape, the arrows) are the menu's, not the field's.
    pub menu_open: bool,
    /// The text a submit of several links handed on (the Add window lists them).
    pub pending: String,
}

/// What the paste bar reports in a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PasteEvent {
    /// Enter in the field (its list closed) or the Download button.
    Submit,
    /// Escape in the field (its list closed): it gave up the keys.
    Left,
}

/// The paste bar's sizes, in points at 100 % (the mockup's `.paste`, `.fld`, `.btn`).
/// Padding at both ends of the band.
const SIDE: f32 = 10.0;
/// Between the field, the hint and the button.
const GAP: f32 = 8.0;
/// The field's top inside the band, and its height (the mock's `.paste .fld`).
const FIELD_TOP: f32 = 8.0;
const FIELD_H: f32 = 32.0;
/// The button's height (the mock's `.btn`), centred on the field's row.
const BUTTON_H: f32 = 30.0;
/// The narrowest field beside the hint: narrower, the hint is left out.
const FIELD_WITH_HINT: f32 = 160.0;
/// The narrowest field ever: past it the button's label gives way.
const FIELD_MIN: f32 = 120.0;
/// The narrowest button: its icon alone (the label all "...").
const BUTTON_MIN: f32 = BUTTON_H;

/// Where the paste bar's parts go in a band `w` wide, from its widths whole: the hint's (or the
/// error's) `hint_w` and the Download button's `button_w`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PasteGeometry {
    /// The field's width.
    pub field: f32,
    /// The hint (or the error) is drawn, between the field and the button.
    pub hint: bool,
    /// The button's width: under `button_w`, its label ends in "..." (whole on hover).
    pub button: f32,
}

/// The narrow-window rules (C8): the hint goes first (not drawn when the field would be under
/// 160 beside it), then the button's label cuts; the field never goes under 120.
pub fn paste_geometry(w: f32, hint_w: f32, button_w: f32) -> PasteGeometry {
    let inner = (w - 2.0 * SIDE).max(0.0);
    let beside_hint = (inner - button_w - GAP - hint_w - GAP).floor();
    if beside_hint >= FIELD_WITH_HINT {
        return PasteGeometry {
            field: beside_hint,
            hint: true,
            button: button_w,
        };
    }
    let alone = (inner - button_w - GAP).floor();
    if alone >= FIELD_MIN {
        return PasteGeometry {
            field: alone,
            hint: false,
            button: button_w,
        };
    }
    PasteGeometry {
        field: FIELD_MIN,
        hint: false,
        button: (inner - FIELD_MIN - GAP)
            .floor()
            .clamp(BUTTON_MIN, button_w.max(BUTTON_MIN)),
    }
}

/// Paint the band from `layout.paste_top()`, `w` wide from `o.x`: on `panel` with its bottom
/// rule; the address field (the `gx-link` icon, the placeholder, the history arrow), the chip
/// naming what it holds (or the error, in the error colours), and the accent button whose
/// label says what Enter does (`bar_button`; greyed while the field holds no address).
/// The field takes the focus asked for (`focus_next`); an edit clears the error.
///
/// The field's keys: Up / Down step through `history` (its list closed); Alt+Down or F4, or a
/// click on the arrow, open or close the history drop list, and a pick puts the address in the
/// field (nothing submitted). Escape closes an open list first, then leaves the field (`Left`).
/// `Submit` on Enter in the field (its list closed) or a click on Download. While a menu is
/// open (`menu_open`) the field answers none of these keys.
pub fn paste_bar(
    ui: &mut Ui,
    layout: &Layout,
    o: Pos2,
    w: f32,
    st: &mut PasteBar,
    history: &[String],
) -> Option<PasteEvent> {
    let p = ui.painter().clone();
    let c = crate::theme::colors();
    let top = o.y + layout.paste_top();
    let band = Rect::from_min_size(pos2(o.x, top), vec2(w, layout.paste_h));
    p.rect_filled(winui::rect(band), 0.0, c.panel);
    p.rect_filled(
        Rect::from_min_max(
            pos2(band.left(), band.bottom() - 1.0),
            pos2(band.right(), band.bottom()),
        ),
        0.0,
        c.menubar_line,
    );
    // What the field holds, as the frame starts (an edit below shows from the next): the chip
    // between the field and the button says what it is, and the button what it does (Enter
    // presses it: no hint needed).
    let bar = bar_of(st);
    let chip = bar_chip(st, &bar);
    let chip_font = egui::FontId::new(
        crate::theme::metrics().font_small,
        egui::FontFamily::Name("geist-medium".into()),
    );
    let slot_w = chip.as_ref().map_or(0.0, |(t, icon, ..)| {
        (winui::text_width_font(&p, chip_font.clone(), t).round()
            + if icon.is_some() { 17.0 } else { 0.0 }
            + 16.0)
            .ceil()
    });
    let label = bar_button(&bar);
    let g = paste_geometry(w, slot_w, winui::icon_label_button_width(&p, &label));
    let y = top + FIELD_TOP;

    let id = paste_field_id();
    let asked = std::mem::take(&mut st.focus_next);
    if asked {
        ui.memory_mut(|m| m.request_focus(id));
    }
    let field_rc = winui::rect(Rect::from_min_size(
        pos2(o.x + SIDE, y),
        vec2(g.field, FIELD_H),
    ));
    // i18n: the paste bar's address field while it is empty
    let placeholder = crate::i18n::t("Paste an address, a magnet link or a video page");
    let field = winui::icon_combo_edit(ui, field_rc, &mut st.text, id, "gx-link", placeholder);
    // An error about the address goes once it is edited.
    if field.changed() {
        st.edited();
    }
    // Named for screen readers, with its placeholder; its chip ("Link · example.org", "3
    // links", "Not an address", or the error once Enter is refused) is its description, read
    // even when the bar is too narrow to draw the chip.
    // i18n: noun: the web address (URL); the paste bar's field, to screen readers
    let name = crate::i18n::t("Address");
    let said = chip.as_ref().map(|(text, ..)| text.clone());
    ui.ctx().accesskit_node_builder(id, |node| {
        node.set_label(name);
        node.set_placeholder(placeholder);
        if let Some(said) = said {
            node.set_description(said);
        }
    });
    let event = field_keys(ui, &field, field_rc, st, history);

    if g.hint
        && let Some((text, icon, fill, ink)) = &chip
    {
        crate::adddlg::chip(
            ui,
            &p,
            (o.x + SIDE + g.field + GAP, y + FIELD_H / 2.0),
            text,
            *icon,
            (*fill, *ink),
        );
    }
    // At the band's end, never over the field (a window narrower than the narrowest parts).
    let left = (o.x + w - SIDE - g.button).max(o.x + SIDE + g.field + GAP);
    let button_rc = winui::rect(Rect::from_min_size(
        pos2(left, y + (FIELD_H - BUTTON_H) / 2.0),
        vec2(g.button, BUTTON_H),
    ));
    // A click leaves no widget focused (a main-window button), so Enter after it is not a
    // second submit; a screen reader's Focus, or egui's order from another focused widget,
    // still reaches it. From the keyboard, Enter in the field submits as it does.
    let kind = if bar.enabled() {
        ButtonKind::Accent
    } else {
        ButtonKind::Disabled
    };
    let download = winui::icon_label_button(ui, button_rc, "gx-download", &label, kind);
    event.or(download.clicked().then_some(PasteEvent::Submit))
}

/// One of the main window's Tab stops (Tab_Stop), in the Tab order of plan 14's Keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    /// The paste bar's address field.
    Paste,
    /// The list pane's view tabs (one stop, arrows move).
    Header,
    /// The Type button.
    Type,
    /// Display options.
    Display,
    /// The column heads, a Sort toolbar (one stop, arrows move).
    Sort,
    /// The download list (or an empty state's buttons).
    List,
    /// The selection bar, while two or more rows are selected (one stop, arrows move).
    Bar,
    /// The title bar's menus (F6 only, not in the Tab order; arrows move).
    Title,
    /// The toolbar (F6 only, not in the Tab order; arrows move).
    Toolbar,
}

/// The stops in Tab order.
pub const ORDER: [Stop; 7] = [
    Stop::Paste,
    Stop::Header,
    Stop::Type,
    Stop::Display,
    Stop::Sort,
    Stop::List,
    Stop::Bar,
];

/// Is `s` shown: the paste field with the paste bar (`paste`), the selection bar while it is
/// (`bar`), the list pane's own stops always.
fn stop_shown(s: Stop, paste: bool, bar: bool) -> bool {
    match s {
        Stop::Paste => paste,
        Stop::Bar => bar,
        _ => true,
    }
}

/// The next Tab stop from `from` (`back`: Shift+Tab) among the shown ones, in [`ORDER`] round;
/// a hidden stop is skipped. The title bar and the toolbar are above them all: Tab goes on to
/// the first, Shift+Tab to the last.
pub fn next_stop(from: Stop, back: bool, paste: bool, bar: bool) -> Option<Stop> {
    let n = ORDER.len();
    let above = if back { 0 } else { n - 1 };
    let at = ORDER.iter().position(|s| *s == from).unwrap_or(above);
    (1..=n)
        .map(|step| {
            if back {
                (at + n - step) % n
            } else {
                (at + step) % n
            }
        })
        .map(|k| ORDER[k])
        .find(|s| stop_shown(*s, paste, bar))
}

/// F6's parts, round: the toolbar, the paste bar, the list pane's header (its view tabs), the
/// list, the selection bar (from 14c the dock), the title bar; a part that isn't shown is
/// skipped.
pub const REGIONS: [Stop; 6] = [
    Stop::Toolbar,
    Stop::Paste,
    Stop::Header,
    Stop::List,
    Stop::Bar,
    Stop::Title,
];

/// The part `s` belongs to for F6: Type, Display options and the Sort toolbar are the header's.
fn region_of(s: Stop) -> Stop {
    match s {
        Stop::Type | Stop::Display | Stop::Sort => Stop::Header,
        s => s,
    }
}

/// F6 (Shift+F6 `back`) from `from`: the next shown part's first stop.
pub fn next_region(from: Stop, back: bool, paste: bool, bar: bool) -> Stop {
    let at = REGIONS
        .iter()
        .position(|s| *s == region_of(from))
        .unwrap_or(0);
    let n = REGIONS.len();
    (1..=n)
        .map(|step| {
            if back {
                (at + n - step) % n
            } else {
                (at + step) % n
            }
        })
        .map(|k| REGIONS[k])
        .find(|s| stop_shown(*s, paste, bar))
        .unwrap_or(Stop::List)
}

/// What the main window's Tab rotation reads from `App` in a frame.
#[derive(Clone, Copy, Debug)]
pub struct TabState {
    /// The paste bar is shown.
    pub paste: bool,
    /// The selection bar is shown (two or more rows selected).
    pub bar: bool,
    /// The list pane's stop that has the keys when the paste field hasn't (`App::list_stop`).
    pub stop: Stop,
    /// A menu or a popup menu of the main window is open.
    pub menu_open: bool,
    /// Find's dropdown is open.
    pub filter_open: bool,
    /// The open dropdown's first and last controls, from its last frame drawn: Tab goes round
    /// between them.
    pub filter_ends: Option<(egui::Id, egui::Id)>,
}

impl Default for TabState {
    fn default() -> Self {
        TabState {
            paste: false,
            bar: false,
            stop: Stop::List,
            menu_open: false,
            filter_open: false,
            filter_ends: None,
        }
    }
}

/// The stop that has the keys now: the paste field when it has egui's focus (the bar shown),
/// else the list pane's stop that has them (the list when that one isn't shown).
pub fn current_stop(ctx: &egui::Context, s: &TabState) -> Stop {
    if s.paste && ctx.memory(|m| m.has_focus(paste_field_id())) {
        Stop::Paste
    } else if s.stop == Stop::Paste || !stop_shown(s.stop, s.paste, s.bar) {
        Stop::List
    } else {
        s.stop
    }
}

/// Tab and Shift+Tab (and F6, Shift+F6: [`next_region`]) in the main window, before any of its
/// widgets is laid out: the stop the keys moved to from `from` ([`current_stop`]). Moving to the
/// paste field asks it to take the focus (`focus_next`); moving to another stop takes the focus
/// from it. The caller gives that stop the keys.
///
/// - Find's dropdown is open (no menu): Tab goes round its controls ([`filter_box_tab`]); no
///   stop moves.
/// - Another widget has egui's focus (a dropdown's control, a button from a screen reader): Tab
///   is egui's.
/// - A menu, a popup menu or the history list is open: no move. With nothing focused, egui's
///   own move is cancelled, so the field does not take the focus behind it.
/// - Else the key is consumed and egui's own move is cancelled: with nothing focused it would
///   give the first focusable widget (the field) the focus.
pub fn tab_keys(ctx: &egui::Context, st: &mut PasteBar, s: TabState, from: Stop) -> Option<Stop> {
    let field = paste_field_id();
    let focused = ctx.memory(|m| m.focused());
    let cancel = || ctx.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
    if s.filter_open && !s.menu_open && !st.list_open && filter_box_tab(ctx, s, focused) {
        cancel();
        return None;
    }
    // F6 leaves the search field too (in the title bar); its Tab stays egui's.
    let find = focused == Some(crate::find::field_id()) && !s.menu_open && !s.filter_open;
    if focused.is_some_and(|id| id != field) && !find {
        return None;
    }
    if s.menu_open || st.list_open {
        if focused.is_none() {
            cancel();
        }
        return None;
    }
    if s.filter_open {
        return None;
    }
    let (tab, back, f6, f6_back) = ctx.input_mut(|i| {
        // Shift first: the plain pattern (no modifiers) matches Shift too.
        let back = !find && i.consume_key(egui::Modifiers::SHIFT, egui::Key::Tab);
        let fwd = !find && i.consume_key(egui::Modifiers::NONE, egui::Key::Tab);
        let f6_back = i.consume_key(egui::Modifiers::SHIFT, egui::Key::F6);
        let f6 = i.consume_key(egui::Modifiers::NONE, egui::Key::F6);
        (fwd || back, back, f6 || f6_back, f6_back)
    });
    let to = if f6 {
        let from = if find { Stop::Title } else { from };
        next_region(from, f6_back, s.paste, s.bar)
    } else if tab {
        next_stop(from, back, s.paste, s.bar)?
    } else {
        return None;
    };
    cancel();
    if find {
        ctx.memory_mut(|m| m.surrender_focus(crate::find::field_id()));
    }
    match to {
        Stop::Paste => st.focus_next = true,
        _ => st.leave(ctx),
    }
    Some(to)
}
/// Tab at an end of Find's open dropdown (`s.filter_ends`): Tab on its last control gives
/// its first the focus, Shift+Tab on its first gives its last; with nothing (or the paste
/// field) focused, Tab enters the box at its first control and Shift+Tab at its last. Between
/// its controls egui's own order moves the focus, which stays in the box. Without this, egui's
/// order runs on to the controls drawn before or after the box (the paste bar's, the details
/// pane's buttons). The key is consumed and the focus given; the caller cancels egui's own
/// move. Whether it did so.
fn filter_box_tab(ctx: &egui::Context, s: TabState, focused: Option<egui::Id>) -> bool {
    let Some((first, last)) = s.filter_ends else {
        return false;
    };
    let outside = focused.is_none_or(|id| id == paste_field_id());
    // The key's own modifiers, as egui reads them for its focus move.
    let tab = ctx.input(|i| {
        i.events.iter().find_map(|e| match e {
            egui::Event::Key {
                key: egui::Key::Tab,
                pressed: true,
                modifiers,
                ..
            } => Some(*modifiers),
            _ => None,
        })
    });
    let fwd = tab.is_some_and(|m| m.is_none());
    let back = tab.is_some_and(|m| m.shift_only());
    let to = if fwd && (outside || focused == Some(last)) {
        first
    } else if back && (outside || focused == Some(first)) {
        last
    } else {
        return false;
    };
    ctx.input_mut(|i| {
        let mods = if back {
            egui::Modifiers::SHIFT
        } else {
            egui::Modifiers::NONE
        };
        i.consume_key(mods, egui::Key::Tab)
    });
    ctx.memory_mut(|m| m.request_focus(to));
    true
}

/// The address field's arrow, keys and history drop list (AddUrl's address box, C8): what they
/// report this frame.
fn field_keys(
    ui: &mut Ui,
    field: &egui::Response,
    field_rc: Rect,
    st: &mut PasteBar,
    history: &[String],
) -> Option<PasteEvent> {
    // The arrow: the addresses added before. A click on it gives the field the keys, so the
    // list's keys and Escape work from there.
    let arrow = winui::combo_arrow(ui, field_rc, "paste-bar", st.list_open);
    if arrow.clicked() {
        field.request_focus();
    }
    // An open menu (drawn after the bar: a context menu) takes the keys the field would.
    let keys = !st.menu_open;
    if arrow.clicked() || (keys && winui::combo_keys(ui, field)) {
        st.list_open = !st.list_open;
    }
    // Up / Down step through the addresses added before.
    let at = history.iter().position(|h| *h == st.text.trim());
    if keys
        && !st.list_open
        && let Some(i) = winui::history_keys(ui, field, history.len(), at)
    {
        st.text = history[i].clone();
        st.edited();
    }
    // The field keeps Tab (the main window's rotation moves the keys), the arrows and Escape
    // (it answers them below, or its list does), so egui's own focus moves never take them.
    winui::keep_keys_and_tab(ui, field, true, true, true);
    let list_was_open = st.list_open;
    // The open list takes the keys first: Escape closes it, Enter picks; the field keeps the
    // keys (8.4).
    if st.list_open
        && let Some(i) = winui::drop_list(
            ui,
            "paste-bar-history",
            field_rc,
            history,
            // i18n: the address history drop list while no address was added yet
            crate::i18n::t("No addresses yet"),
            &mut st.list_open,
        )
        && let Some(picked) = history.get(i)
    {
        st.text = picked.clone();
        st.edited();
        field.request_focus();
    }
    if list_was_open || !keys || !field.has_focus() {
        return None;
    }
    if winui::take_key(ui, egui::Key::Escape) {
        st.leave(ui.ctx());
        return Some(PasteEvent::Left);
    }
    winui::take_key(ui, egui::Key::Enter).then_some(PasteEvent::Submit)
}

/// Ctrl+V into the paste bar (D13): the text of this frame's paste when it is the bar's, for
/// [`PasteBar::fill`]. It is the bar's while the bar is `shown`, no widget has the keys (a text
/// box with them, the Find box or the field itself, pastes into itself) and no menu or popup is
/// `busy`. egui-winit turns Ctrl+V into `Event::Paste` whatever has the keys, and sends none
/// for a clipboard without text; an empty paste leaves the field as it is too.
pub fn ctrl_v(shown: bool, focused: bool, busy: bool, events: &[egui::Event]) -> Option<&str> {
    if !shown || focused || busy {
        return None;
    }
    events.iter().find_map(|e| match e {
        egui::Event::Paste(t) if !t.is_empty() => Some(t.as_str()),
        _ => None,
    })
}

/// The address field's egui id (Tab rotation, the typing gate, tests).
pub fn paste_field_id() -> egui::Id {
    egui::Id::unique("graphite-paste-field")
}

/// What the field holds, read by `addkind`'s rules (no disk asked: a .torrent path named is
/// taken as there, and Add torrent says if it isn't).
pub fn bar_of(st: &PasteBar) -> crate::addkind::Bar {
    crate::addkind::bar_kind(&st.text, &|_| true)
}

/// A submit's outcome (Enter or the button) from what the field holds ([`bar_of`]). One
/// address or several: the field empties and they go on (one into its flow as Add URL's OK
/// sent it, without a login: Site logins still applies, D3; several, their text kept in
/// `pending`, to the Add window). Nothing: the text stays, "Invalid address" takes the chip's
/// place (D2) and the field keeps the keys.
pub fn submit(st: &mut PasteBar) -> Option<crate::addkind::Bar> {
    let bar = bar_of(st);
    if bar.enabled() {
        st.pending = std::mem::take(&mut st.text);
        st.error = None;
        Some(bar)
    } else {
        st.error = Some(crate::i18n::t("Invalid address").to_owned());
        st.focus_next = true;
        None
    }
}

/// A chip as drawn: its text, icon, fill (None: the error's outline) and ink.
type Chip = (
    String,
    Option<&'static str>,
    Option<egui::Color32>,
    egui::Color32,
);

/// The paste bar's chip for what the field holds. None while the field is empty.
fn bar_chip(st: &PasteBar, bar: &crate::addkind::Bar) -> Option<Chip> {
    use crate::addkind::{Bar, Kind, site};
    let c = crate::theme::colors();
    if let Some(e) = &st.error {
        return Some((e.clone(), None, None, c.error));
    }
    Some(match bar {
        Bar::Empty => return None,
        // i18n: the paste bar's chip when the field holds no address
        Bar::Invalid => (
            crate::i18n::t("Not an address").to_owned(),
            None,
            None,
            c.error,
        ),
        // i18n: the paste bar's chip for several addresses; {n} is how many
        Bar::Many(n) => (
            crate::i18n::tn(*n as u64, "{n} link", "{n} links"),
            Some("gx-link"),
            Some(c.chip_web),
            c.chip_text,
        ),
        Bar::One(kind) => {
            let word = crate::i18n::t(kind.chip());
            let label = match kind {
                // "Link · example.org", "Video · youtube.com"
                Kind::Link(u) | Kind::Video(u) => crate::i18n::fmt(
                    // i18n: the paste bar's chip for one link or video page: {kind} is "Link" or "Video", {site} the address's site
                    crate::i18n::t("{kind} · {site}"),
                    &[("kind", word), ("site", &crate::i18n::ltr(&site(u)))],
                ),
                _ => word.to_owned(),
            };
            let fill = if kind.web() {
                c.chip_web
            } else {
                c.chip_torrent
            };
            (label, Some(kind.icon()), Some(fill), c.chip_text)
        }
    })
}

/// The paste bar's button label for what the field holds: Download, Add torrent, Choose
/// quality, "Add N…" (several, the Add window lists them).
pub fn bar_button(bar: &crate::addkind::Bar) -> String {
    match bar {
        // i18n: the paste bar's button for several addresses: the Add window lists them
        crate::addkind::Bar::Many(n) => crate::i18n::fmt(
            crate::i18n::t("Add {n}..."),
            &[("n", &crate::i18n::integer(*n as u64))],
        ),
        other => crate::i18n::t(other.button()).to_owned(),
    }
}

impl PasteBar {
    /// The field's text was edited (typed, stepped to or picked from the history): an
    /// "Invalid address" about the text before goes (D2).
    pub fn edited(&mut self) {
        self.error = None;
    }

    /// Put text in the field (Ctrl+V): its lines on one, a space between them, without control
    /// characters and trimmed (several links read as "N links"); any "Invalid address" goes
    /// and the field takes the focus on the next frame. Nothing is submitted: Enter or the
    /// button does that (D13).
    pub fn fill(&mut self, clip: &str) {
        let lines: Vec<&str> = clip
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .collect();
        self.text = crate::winui::single_line(&lines.join(" "))
            .trim()
            .to_owned();
        self.error = None;
        self.focus_next = true;
    }

    /// Give up the keyboard focus (Escape, the bar hidden): the field loses egui's focus, its
    /// drop list closes and a focus asked for the next frame is dropped.
    pub fn leave(&mut self, ctx: &egui::Context) {
        let id = paste_field_id();
        ctx.memory_mut(|m| m.surrender_focus(id));
        self.list_open = false;
        self.focus_next = false;
    }
}

/// The details pane's 8 segment cells (C11): cell k is the share, `0..=1`, of the k-th eighth of
/// `size` that has come. `done` holds `(start, end)` byte ranges from the data the progress
/// window's segment bar reads: the engine snapshot's segments `start..cursor`, else
/// `0..downloaded`. Overlapping or unsorted ranges are merged, so no byte counts twice; bytes
/// past `size` and empty ranges (`start >= end`) are left out. All 0 without a size or with a
/// size of 0 (Requirement 13.2).
///
/// A size under 8 bytes has empty parts (no bytes). An empty part is full when the byte just
/// before its edge has come (byte 0 for a part at 0), else 0: it adds no bytes to
/// Σ cellₖ × partₖ, and one range `0..d` still fills the cells in order.
pub fn segment_cells(size: Option<u64>, done: &[(u64, u64)]) -> [f32; 8] {
    let mut cells = [0.0f32; 8];
    let Some(total) = size.filter(|t| *t > 0) else {
        return cells;
    };
    let merged = merged_ranges(done, total);
    for (k, cell) in (0u64..).zip(cells.iter_mut()) {
        let (a, b) = (part_edge(total, k), part_edge(total, k + 1));
        if b <= a {
            let byte = a.saturating_sub(1);
            if merged.iter().any(|&(s, e)| s <= byte && byte < e) {
                *cell = 1.0;
            }
            continue;
        }
        // The merged ranges are disjoint, so `covered <= b - a`.
        let covered: u64 = merged
            .iter()
            .map(|&(s, e)| e.min(b).saturating_sub(s.max(a)))
            .sum();
        *cell = (covered as f64 / (b - a) as f64).clamp(0.0, 1.0) as f32;
    }
    cells
}

/// Where part `k` of 8 starts in `total` bytes (part 8 starts at `total`). In `u128`, as
/// `total * k` overflows `u64` for a size near its top; the result is at most `total`.
fn part_edge(total: u64, k: u64) -> u64 {
    (u128::from(total) * u128::from(k) / 8) as u64
}

/// `done`'s ranges cut to `0..total`, the empty ones dropped, sorted and with overlapping or
/// touching ones joined: disjoint ranges in order.
fn merged_ranges(done: &[(u64, u64)], total: u64) -> Vec<(u64, u64)> {
    let mut ranges: Vec<(u64, u64)> = done
        .iter()
        .map(|&(s, e)| (s, e.min(total)))
        .filter(|(s, e)| s < e)
        .collect();
    ranges.sort_unstable();
    let mut out: Vec<(u64, u64)> = Vec::with_capacity(ranges.len());
    for (s, e) in ranges {
        match out.last_mut() {
            Some(last) if s <= last.1 => last.1 = last.1.max(e),
            _ => out.push((s, e)),
        }
    }
    out
}

/// The details pane's drawn width (D11): the `saved` width limited to
/// `[200, max(200, min(w / 2, w - list_left - 200))]` points, so the list keeps 200 points from
/// its leading edge `list_left` when a `w`-wide client area allows it. Whole points: the upper
/// bound is taken down to a whole point, so the result stays inside the range and a second call
/// on it gives it back. The saved value is not changed here (Requirement 17.4).
pub fn details_width(saved: u32, w: f32, list_left: f32) -> f32 {
    /// The pane's narrowest.
    const MIN: f32 = 200.0;
    /// What the list keeps beside the pane when the window allows it.
    const LIST_MIN: f32 = 200.0;
    let max = (w * 0.5).min(w - list_left - LIST_MIN).max(MIN).floor();
    (saved as f32).clamp(MIN, max).round()
}

/// The details pane's width while its splitter is dragged (`App::details`): the pointer at
/// English x `pointer`, taken `grab` points inside the pane's leading edge, in a client area
/// whose trailing edge is at English x `right`, `w` wide, the list's leading edge at
/// `list_left`. The pane keeps the point where it was taken under the pointer, as far as
/// [`details_width`] lets it.
pub fn dragged_width(right: f32, pointer: f32, grab: f32, w: f32, list_left: f32) -> u32 {
    let nw = (right - (pointer - grab)).round().max(0.0);
    details_width(nw as u32, w, list_left) as u32
}

/// What the details pane shows this frame (C10), built from the downloads the list draws in the
/// same frame (`App::details_view`).
#[derive(Debug, PartialEq)]
pub enum DetailsView {
    /// Nothing selected, or the one selected download is gone: a muted "Select a download to
    /// see its details".
    Empty,
    /// Several selected: their count and the sum of their known sizes (D9).
    Many { count: usize, total: u64 },
    /// One download.
    One(Box<OneDownload>),
}

/// The one download the details pane shows: every text as drawn (the list's and the progress
/// window's words and formats).
#[derive(Debug, PartialEq)]
pub struct OneDownload {
    pub id: u64,
    /// As the list's Name column has it.
    pub file_name: String,
    /// The file type's 32-point icon key (`IconKey::ExtLarge`): the file name's extension.
    pub icon_ext: String,
    /// "Stopped, 63.00%" ([`status_line`], D8).
    pub status_line: String,
    /// "8 connections" ([`connections_label`], D7), or None.
    pub connections: Option<String>,
    /// "57.96 MB of 92.00 MB" ([`bytes_label`]), or None without a size.
    pub bytes: Option<String>,
    /// The 8 segment cells, each `0..=1` ([`segment_cells`]).
    pub cells: [f32; 8],
    /// The cells' colour, as the list's Status cell has it.
    pub kind: crate::list::StatusKind,
    /// The label/value rows in [`ROWS`]' order, a row without a value left out
    /// ([`detail_rows`]).
    pub rows: Vec<(&'static str, String)>,
    /// Resume (it can start) or Stop (running): the default, filled button.
    pub primary: Option<Primary>,
    /// "Show progress window" is greyed for a finished download (D10).
    pub can_show_progress: bool,
    /// "Open folder" is greyed without a folder to open ([`can_open_folder`]).
    pub can_open_folder: bool,
    /// Its address no longer works (`Item::wants_new_address`): "Refresh download address..."
    /// shows above the other buttons.
    pub can_refresh_address: bool,
}

/// The details pane's default, filled button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Primary {
    Resume,
    Stop,
}

/// What a details pane button asks for. `Cmd` is `app.rs`'s, so `App` maps it, each for the
/// shown download: Resume → `Cmd::Resume`, Stop → `Cmd::Stop`, Open folder → `Cmd::OpenFolder`,
/// Show progress window → `Cmd::Open` (D10).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DetailsAction {
    Resume,
    Stop,
    OpenFolder,
    ShowProgress,
    /// Refresh download address... (plan 12b, E2) → `Cmd::RefreshAddress`.
    RefreshAddress,
}

/// The Details pane's Open folder has a folder to open (plan 12b, C4; the row menu always
/// offers it, and the pane goes in 14c): the download is finished, or a torrent, whose folder
/// is there while it downloads (#354).
pub fn can_open_folder(item: &Item) -> bool {
    item.status == Status::Complete || item.torrent.is_some()
}

/// What a selection shows, before its download's details are looked at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shown {
    /// Nothing selected, or the one selected download is gone.
    Empty,
    /// The one selected download.
    One(u64),
    /// Several selected: their count and the sum of their known sizes (D9).
    Many { count: usize, total: u64 },
}

/// What the selected `ids` show (D9), from the `(id, size)` of the downloads there are: one id
/// is that download while it is there (Requirement 14.3), several are their count and the sum
/// of the sizes known (a download without a size, or gone, adds nothing).
pub fn shown(ids: &[u64], sizes: &[(u64, Option<u64>)]) -> Shown {
    match ids {
        [] => Shown::Empty,
        [id] if sizes.iter().any(|(i, _)| i == id) => Shown::One(*id),
        [_] => Shown::Empty,
        _ => {
            let known: std::collections::HashMap<u64, u64> = sizes
                .iter()
                .filter_map(|&(i, s)| s.map(|s| (i, s)))
                .collect();
            Shown::Many {
                count: ids.len(),
                total: ids
                    .iter()
                    .filter_map(|id| known.get(id))
                    .fold(0, |sum, s| sum.saturating_add(*s)),
            }
        }
    }
}

/// The details pane's rows, in their order (the mockup's, with the code's wording: "Save to",
/// D6).
pub const ROWS: [&str; 8] = [
    // i18n: noun: label before the download's state
    crate::i18n::mark("Status"),
    crate::i18n::mark("Transfer rate"),
    crate::i18n::mark("Time left"),
    // i18n: label: whether the server lets a stopped download continue (Yes / No)
    crate::i18n::mark("Can resume"),
    // i18n: the details pane: label before the folder the download is saved in
    crate::i18n::mark("Save to"),
    // i18n: noun: the web address (URL) the download comes from
    crate::i18n::mark("Address"),
    // i18n: the details pane: label before the download queue the download is in
    crate::i18n::mark("Queue"),
    crate::i18n::mark("Last try date"),
];

/// The rows with a value, in [`ROWS`]' order: `values` holds each row's value at its place; a
/// missing or blank one leaves its row out.
pub fn detail_rows(values: [Option<String>; 8]) -> Vec<(&'static str, String)> {
    ROWS.into_iter()
        .zip(values)
        .filter_map(|(label, v)| v.filter(|v| !v.trim().is_empty()).map(|v| (label, v)))
        .collect()
}

/// A row whose value is cut in the middle when it does not fit (its start and its end stay in
/// sight): the Address (Requirement 12.9) and, as the progress window cuts it, the Save to
/// folder. Every other value is cut at its end.
pub fn cuts_in_middle(label: &str) -> bool {
    label == ROWS[4] || label == ROWS[5]
}

/// A download's state in a word (D8): the Status filter's words (Waiting, Downloading,
/// Stopped, Complete, Error).
pub fn status_word(status: Status) -> &'static str {
    crate::i18n::t(StatusKind::of(status).group())
}

/// The status line under the file's name (D8): its state in a word, then ", {percent}" while
/// the share that has come is known (`fraction`, as the list's Status column reads it) and the
/// download is not complete: "Stopped, 63.00%", the percent as left-to-right data.
pub fn status_line(status: Status, fraction: Option<f64>) -> String {
    let word = status_word(status);
    match fraction {
        Some(f) if status != Status::Complete => crate::i18n::fmt(
            // i18n: the details pane, under the file's name: {status} is the download's state ("Stopped", "Downloading"), {percent} how much has come ("63.00%")
            crate::i18n::t("{status}, {percent}"),
            &[
                ("status", word),
                ("percent", &crate::i18n::ltr(&model::percent(f))),
            ],
        ),
        _ => word.to_owned(),
    }
}

/// The segment cells' label (D7): while it runs (`running`), the connections working now (the
/// progress window's table: connecting, receiving or waiting to retry); else the segments of
/// the engine's last view of it in this session (`snap`). None without a view (after a
/// restart) or with no connection or segment to count (a video, a torrent).
pub fn connections_label(running: bool, snap: Option<&mdm_engine::Snapshot>) -> Option<String> {
    use mdm_engine::download::ConnStatus;
    let snap = snap?;
    let n = if running {
        snap.connections
            .iter()
            .filter(|c| {
                matches!(
                    c.status,
                    ConnStatus::Connecting | ConnStatus::Receiving | ConnStatus::Retrying(_)
                )
            })
            .count()
    } else {
        snap.segments.len()
    };
    (n > 0).then(|| {
        // i18n: the details pane, over the segment cells: how many connections the download has
        crate::i18n::tn(n as u64, "{n} connection", "{n} connections")
    })
}

/// The segment cells' bytes label (Requirement 13.7): "57.96 MB of 92.00 MB" in the list's size
/// format (each size as left-to-right data), whenever the size is known.
pub fn bytes_label(downloaded: u64, size: Option<u64>) -> Option<String> {
    let total = size?;
    Some(crate::i18n::fmt(
        // i18n: the details pane, over the segment cells: {done} is how much has come of the whole {total}, e.g. "57.96 MB of 92.00 MB"
        crate::i18n::t("{done} of {total}"),
        &[
            ("done", &crate::i18n::ltr(&model::size(downloaded))),
            ("total", &crate::i18n::ltr(&model::size(total))),
        ],
    ))
}

/// The Address row's value: the address without its password (a user name stays, as the
/// address shows elsewhere; "Use authorization"'s login, `Item::login`, is never shown), as
/// left-to-right data.
pub fn address_text(url: &url::Url) -> String {
    crate::i18n::ltr(without_password(url).as_str())
}

/// The address without its password (a user name stays): what the Address row shows and Copy
/// address copies (plan 12b, B4).
pub fn without_password(url: &url::Url) -> url::Url {
    let mut shown = url.clone();
    // An address without a host (a magnet link) has no password to take out.
    let _ = shown.set_password(None);
    shown
}

/// The byte ranges that have come, as the progress window's segment bar reads them: the engine
/// snapshot's segments `start..cursor`, else `0..downloaded`.
pub fn done_ranges(item: &Item) -> Vec<(u64, u64)> {
    match &item.snap {
        Some(s) if !s.segments.is_empty() => {
            s.segments.iter().map(|g| (g.start, g.cursor)).collect()
        }
        _ => vec![(0, item.downloaded)],
    }
}

/// The details of one download (`App::one_download`): `live_rate` is its live transfer's rate
/// while it runs (`Item::rate`; None: not running), `queue` the name of the queue it is in.
/// The rows (Requirement 12.3): Status always; Transfer rate while it runs (the list's
/// column); Time left while it runs and is known; Can resume while known ("Yes" /
/// "No"); Save to (the folder, as the progress window writes it); the Address; Queue in a
/// queue (its name); Last Try Date when it was tried (the list's column).
pub fn one_download(item: &Item, live_rate: Option<f64>, queue: Option<&str>) -> OneDownload {
    let running = live_rate.is_some();
    let save_to = item
        .dest
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .map(|dir| {
            let shown = crate::dialogs::display_path(dir);
            // The user's own folder is "" under it: written whole.
            crate::i18n::ltr(&if shown.is_empty() {
                dir.display().to_string()
            } else {
                shown
            })
        });
    let rows = detail_rows([
        Some(status_word(item.status).to_owned()),
        live_rate.map(model::rate),
        live_rate.map(|r| item.time_left_at(r)),
        item.resumable.map(|r| {
            if r {
                crate::i18n::t("Yes")
            } else {
                crate::i18n::t("No")
            }
            .to_owned()
        }),
        save_to,
        Some(address_text(&item.url)),
        queue.map(|q| crate::i18n::t(q).to_owned()),
        item.last_try.as_deref().map(model::date_text),
    ]);
    let primary = if running {
        Some(Primary::Stop)
    } else {
        item.can_start().then_some(Primary::Resume)
    };
    OneDownload {
        id: item.id,
        file_name: item.file_name.clone(),
        icon_ext: std::path::Path::new(&item.file_name)
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default(),
        status_line: status_line(item.status, item.fraction()),
        connections: connections_label(running, item.snap.as_ref()),
        bytes: bytes_label(item.downloaded, item.size),
        cells: segment_cells(item.size, &done_ranges(item)),
        kind: StatusKind::of(item.status),
        rows,
        primary,
        can_show_progress: item.status != Status::Complete,
        can_open_folder: can_open_folder(item),
        can_refresh_address: item.wants_new_address(),
    }
}

/// The details pane's sizes, in points at 100 % (the mockup's `.details`).
/// Inside the pane's edges, and between its blocks.
const PANE_PAD: f32 = 14.0;
/// The file type's icon, and the room after it before the name.
const PANE_ICON: f32 = 32.0;
const PANE_ICON_GAP: f32 = 10.0;
/// The rows' label column, and the room after it before the value.
const LABEL_W: f32 = 96.0;
const LABEL_GAP: f32 = 12.0;
/// A row's line (its text 12.5 points), and the room between two rows.
const ROW_LINE: f32 = 16.0;
const ROW_GAP: f32 = 7.0;
/// A line of the name (SemiBold 13).
const NAME_LINE: f32 = 17.0;
/// The buttons' height (the mock's `.btn`), and the room between two.
const PANE_BUTTON_H: f32 = 30.0;
const PANE_BUTTON_GAP: f32 = 6.0;

/// Where the details pane's buttons go in its English rect `rc`, at its bottom: the primary
/// (Resume or Stop) and Open folder side by side, Show progress window under them across both.
pub(crate) fn details_buttons(rc: Rect) -> [Rect; 3] {
    let (l, r) = (rc.left() + 1.0 + PANE_PAD, rc.right() - PANE_PAD);
    let low = rc.bottom() - PANE_PAD - PANE_BUTTON_H;
    let high = low - PANE_BUTTON_GAP - PANE_BUTTON_H;
    let half = ((r - l - PANE_BUTTON_GAP) / 2.0).floor().max(0.0);
    [
        Rect::from_min_size(pos2(l, high), vec2(half, PANE_BUTTON_H)),
        Rect::from_min_size(pos2(r - half, high), vec2(half, PANE_BUTTON_H)),
        Rect::from_min_size(pos2(l, low), vec2((r - l).max(0.0), PANE_BUTTON_H)),
    ]
}

/// The details pane's scroll offset `off` kept inside its content: `total` high in a `page` it
/// shows; 0 when it fits.
fn pane_scroll(off: f32, total: f32, page: f32) -> f32 {
    off.clamp(0.0, (total - page).max(0.0))
}

/// The pane's fonts: its rows' (12.5), its small labels' (12) and the name's (SemiBold 13).
fn row_font() -> egui::FontId {
    egui::FontId::proportional(12.5)
}
fn small_font() -> egui::FontId {
    egui::FontId::proportional(12.0)
}
fn name_font() -> egui::FontId {
    egui::FontId::new(13.0, egui::FontFamily::Name("tahoma-bold".into()))
}

/// Text the pane painted in English rect `rc`, readable to screen readers as `text` (keyed by
/// `salt`) and shown whole on hover while it is `cut`.
fn pane_text(
    ui: &Ui,
    rc: Rect,
    salt: impl std::hash::Hash + std::fmt::Debug,
    text: &str,
    cut: bool,
) {
    let id = egui::Id::unique((ui.ctx().viewport_id(), "details-text", salt));
    let resp = ui.interact(winui::rect(rc), id, egui::Sense::hover());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, text));
    if cut {
        resp.on_hover_text(text);
    }
}

/// `s` on at most 2 lines `room` wide: [`winui::fit_lines`]'s; where its first line is too
/// wide, the latest space, slash or hyphen break ([`name_breaks`]) whose first line fits, its
/// second line cut; where none fits (a file name without such a break, or a first word longer
/// than the room), broken inside it by [`break_inside`], so it takes its second line before it
/// is cut. As the mock's `overflow-wrap:anywhere`, which breaks inside a word only where nothing
/// else fits.
fn pane_lines(p: &egui::Painter, font: &egui::FontId, s: &str, room: f32) -> Vec<String> {
    let lines = winui::fit_lines(p, font.clone(), s, room);
    let width = |t: &str| winui::text_width_font(p, font.clone(), t);
    if width(&lines[0]) <= room {
        return lines;
    }
    if let Some((a, b)) = name_breaks(s)
        .into_iter()
        .rev()
        .find(|(a, _)| width(a) <= room)
    {
        return vec![a.to_owned(), b.to_owned()];
    }
    break_inside(width, s, room).map_or(lines, |(a, b)| vec![a, b])
}

/// Every way `s` breaks in two at a space or after a slash or a hyphen, first lines shortest
/// first; each line trimmed and never empty. (The pane's own list, kept out of the shared
/// `winui` kit.)
fn name_breaks(s: &str) -> Vec<(&str, &str)> {
    s.char_indices()
        .filter(|&(_, c)| matches!(c, ' ' | '/' | '-'))
        .map(|(i, c)| {
            let a = if c == ' ' { &s[..i] } else { &s[..=i] };
            (a.trim_end(), s[i + 1..].trim_start())
        })
        .filter(|(a, b)| !a.is_empty() && !b.is_empty())
        .collect()
}

/// `s` in two at a character: as many characters as fit in `room` (by `width`) on the first
/// line, at least one, the rest on the second. None for a single character.
fn break_inside(width: impl Fn(&str) -> f32, s: &str, room: f32) -> Option<(String, String)> {
    use unicode_segmentation::UnicodeSegmentation;
    // Where a line may end: before each character but the first.
    let ends: Vec<usize> = s.grapheme_indices(true).skip(1).map(|(i, _)| i).collect();
    if ends.is_empty() {
        return None;
    }
    // The most characters that fit, by binary search (widths grow with the prefix).
    let (mut lo, mut hi) = (1, ends.len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        if width(&s[..ends[mid - 1]]) <= room {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    // Never a second line that starts with closing punctuation (Chinese and Japanese: 、。」）):
    // the cut moves back before the character that would end up first.
    let starts_badly = |at: usize| s[at..].chars().next().is_some_and(winui::no_line_start);
    while lo > 1 && starts_badly(ends[lo - 1]) {
        lo -= 1;
    }
    let at = ends[lo - 1];
    Some((s[..at].to_owned(), s[at..].to_owned()))
}

/// `s` on at most 2 lines `room` wide from English `x`, the first baseline at `baseline`, each
/// line ending in "..." when it is still too wide ([`pane_lines`]). Its lines' count and
/// whether it was cut.
fn two_lines(
    p: &egui::Painter,
    font: &egui::FontId,
    (x, baseline, line): (f32, f32, f32),
    s: &str,
    room: f32,
    ink: egui::Color32,
) -> (usize, bool) {
    let lines = pane_lines(p, font, s, room);
    let mut cut = false;
    for (k, l) in lines.iter().enumerate() {
        let shown = winui::ellipsize(p, font, l, room);
        cut |= shown != *l;
        winui::text_font(p, font.clone(), x, baseline + line * k as f32, &shown, ink);
    }
    (lines.len(), cut)
}

/// One label/value row at `y` between English `l` and `r`: the label muted in its 96-point
/// column (on 2 lines where it needs them), the value cut with "..." (in its middle for the
/// Address and Save to, [`cuts_in_middle`]) and whole on hover. Its height.
fn detail_row(ui: &Ui, p: &egui::Painter, (l, r): (f32, f32), y: f32, row: (&str, &str)) -> f32 {
    let (label, value) = row;
    let c = crate::theme::colors();
    let font = row_font();
    let name = crate::i18n::t(label);
    let (n, label_cut) = two_lines(p, &font, (l, y + 12.0, ROW_LINE), name, LABEL_W, c.muted);
    let h = ROW_LINE * n as f32;
    pane_text(
        ui,
        Rect::from_min_size(pos2(l, y), vec2(LABEL_W, h)),
        ("label", label),
        name,
        label_cut,
    );
    let x = l + LABEL_W + LABEL_GAP;
    let room = (r - x).max(0.0);
    let shown = if cuts_in_middle(label) {
        winui::ellipsize_middle(p, &font, value, room)
    } else {
        winui::ellipsize(p, &font, value, room)
    };
    winui::text_font(p, font, x, y + 12.0, &shown, c.text);
    pane_text(
        ui,
        Rect::from_min_size(pos2(x, y), vec2(room, ROW_LINE)),
        ("value", label),
        value,
        shown != value,
    );
    h
}

/// Paint the details pane in English rect `rc` (C10): on `panel` with its leading rule, its
/// content 14 inside. One download: the header (the file type's 32-point icon, the name on at
/// most 2 lines, the status line), the segment cells under their label row coloured by
/// [`StatusKind`] as the list's Status cell, the label/value rows, and at the bottom the
/// buttons (Resume or Stop filled with the accent, Open folder, Show progress window greyed for
/// a finished download). A short pane scrolls its content above the buttons, and cuts
/// everything at its own edges. Nothing selected: a muted line in the middle; several: their count and total
/// size. Exposed as a group named "Details" holding its texts. What was pressed.
pub fn details_pane(
    ui: &mut Ui,
    rc: Rect,
    view: &DetailsView,
    icons: &mut crate::chrome::ShellIcons,
) -> Option<DetailsAction> {
    let c = crate::theme::colors();
    let screen = winui::rect(rc);
    let group = ui.interact(
        screen,
        egui::Id::unique((ui.ctx().viewport_id(), "details-pane")),
        egui::Sense::hover(),
    );
    // i18n: the details pane beside the download list, to screen readers
    winui::expose(
        &group,
        egui::Role::Group,
        crate::i18n::t("Details"),
        true,
        None,
    );
    let clip = screen.intersect(ui.clip_rect());
    let mut pane = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(screen)
            .accessibility_parent(group.id),
    );
    pane.set_clip_rect(clip);
    let p = pane.painter().clone();
    p.rect_filled(screen, 0.0, c.panel);
    let rule = Rect::from_min_size(rc.min, vec2(1.0, rc.height()));
    p.rect_filled(winui::rect(rule), 0.0, c.menubar_line);
    let (l, r) = (rc.left() + 1.0 + PANE_PAD, rc.right() - PANE_PAD);
    let top = rc.top() + PANE_PAD;
    let one = match view {
        DetailsView::Empty => {
            // i18n: the details pane while no download is selected
            let text = crate::i18n::t("Select a download to see its details");
            let font = row_font();
            let lines = winui::fit_lines(&p, font.clone(), text, r - l);
            let y = (rc.center().y - ROW_LINE * lines.len() as f32 / 2.0).round();
            for (k, line) in lines.iter().enumerate() {
                let shown = winui::ellipsize(&p, &font, line, r - l);
                let w = winui::text_width_font(&p, font.clone(), &shown);
                let x = ((l + r - w) / 2.0).round();
                let baseline = y + 12.0 + ROW_LINE * k as f32;
                winui::text_font(&p, font.clone(), x, baseline, &shown, c.muted);
            }
            let h = ROW_LINE * lines.len() as f32;
            let at = Rect::from_min_max(pos2(l, y), pos2(r, y + h));
            pane_text(&pane, at, "empty", text, false);
            return None;
        }
        DetailsView::Many { count, total } => {
            // i18n: the details pane's title while several downloads are selected
            let title = crate::i18n::tn(
                *count as u64,
                "{n} download selected",
                "{n} downloads selected",
            );
            let font = name_font();
            let at = (l, top + 13.0, NAME_LINE);
            let (n, cut) = two_lines(&p, &font, at, &title, r - l, c.text);
            let h = NAME_LINE * n as f32;
            let title_rc = Rect::from_min_size(pos2(l, top), vec2(r - l, h));
            pane_text(&pane, title_rc, "many", &title, cut);
            let size = crate::i18n::ltr(&model::size(*total));
            // i18n: the details pane: label before the sum of the selected downloads' sizes
            let row = (crate::i18n::mark("Total size"), size.as_str());
            detail_row(&pane, &p, (l, r), top + h + PANE_PAD, row);
            return None;
        }
        DetailsView::One(one) => one,
    };

    let [first, second, third] = details_buttons(rc);
    // A failed download whose address no longer works (plan 12b, E2): Refresh download
    // address across the pane, above the other buttons.
    let refresh = one.can_refresh_address.then(|| {
        Rect::from_min_size(
            pos2(third.left(), first.top() - PANE_BUTTON_GAP - PANE_BUTTON_H),
            third.size(),
        )
    });
    let buttons_top = refresh.map_or(first.top(), |b| b.top());
    // The content above the buttons. A pane too short for it (200 %, a low window) scrolls it
    // there, by the wheel and the shared bar at its end: no row ever sits under the buttons.
    let content_bottom = (buttons_top - PANE_BUTTON_GAP).max(rc.top());
    let content = Rect::from_min_max(rc.min, pos2(rc.right(), content_bottom));
    let page = content.height();
    // Per download: another one selected opens at its top, not where the last was scrolled.
    let scroll_key = egui::Id::unique((ui.ctx().viewport_id(), "details-scroll", one.id));
    // The offset, and the content's height as last painted (it decides the bar before painting).
    let (off, total_was): (f32, f32) = pane.data(|d| d.get_temp(scroll_key)).unwrap_or_default();
    let off = pane_scroll(off, total_was, page);
    let track = Rect::from_min_max(
        pos2(rc.right() - crate::scrollbar::THICK, rc.top()),
        content.max,
    );
    let r = if total_was > page {
        track.left() - 4.0
    } else {
        r
    };
    let top = top - off;
    // A child of `pane` made before the buttons: a screen reader reads the content, then them.
    let mut body = pane.new_child(egui::UiBuilder::new().max_rect(screen));
    body.set_clip_rect(winui::rect(content).intersect(clip));
    let bp = body.painter().clone();
    let id = one.id;

    // The header: the icon, the name on at most 2 lines, the status line under it.
    let key = crate::chrome::IconKey::ExtLarge(one.icon_ext.clone());
    icons.paint_in(&body, &bp, key, pos2(l, top));
    let nx = l + PANE_ICON + PANE_ICON_GAP;
    let room = (r - nx).max(0.0);
    let at = (nx, top + 13.0, NAME_LINE);
    let (n, cut) = two_lines(&bp, &name_font(), at, &one.file_name, room, c.text);
    let name_h = NAME_LINE * n as f32;
    let name_rc = Rect::from_min_size(pos2(nx, top), vec2(room, name_h));
    pane_text(&body, name_rc, ("name", id), &one.file_name, cut);
    let status_top = top + name_h + 2.0;
    let small = small_font();
    let shown = winui::ellipsize(&bp, &small, &one.status_line, room);
    winui::text_font(
        &bp,
        small.clone(),
        nx,
        status_top + 12.0,
        &shown,
        c.text_secondary,
    );
    let status_rc = Rect::from_min_size(pos2(nx, status_top), vec2(room, 15.0));
    let status_cut = shown != one.status_line;
    pane_text(
        &body,
        status_rc,
        ("status", id),
        &one.status_line,
        status_cut,
    );
    let mut y = top + PANE_ICON.max(name_h + 2.0 + 15.0) + PANE_PAD;

    // The segment cells under their label row: the connections at its start, the bytes at
    // its end, read in that order (the connections' room is what the bytes leave).
    if one.connections.is_some() || one.bytes.is_some() {
        let bytes_w = one
            .bytes
            .as_ref()
            .map(|b| winui::text_width_font(&bp, small.clone(), b).ceil());
        if let Some(conns) = &one.connections {
            let room = (r - l - bytes_w.map_or(0.0, |w| w + 8.0)).max(0.0);
            let shown = winui::ellipsize(&bp, &small, conns, room);
            winui::text_font(&bp, small.clone(), l, y + 12.0, &shown, c.muted);
            let at = Rect::from_min_size(pos2(l, y), vec2(room, 15.0));
            pane_text(&body, at, ("connections", id), conns, shown != *conns);
        }
        if let (Some(bytes), Some(w)) = (&one.bytes, bytes_w) {
            winui::text_font(&bp, small.clone(), r - w, y + 12.0, bytes, c.muted);
            let at = Rect::from_min_size(pos2(r - w, y), vec2(w, 15.0));
            pane_text(&body, at, ("bytes", id), bytes, false);
        }
        y += 15.0 + 6.0;
    }
    let fill = one.kind.bar_color();
    let cell_w = ((r - l - 7.0 * 2.0) / 8.0).max(0.0);
    for (k, share) in one.cells.iter().enumerate() {
        let cell = Rect::from_min_size(pos2(l + k as f32 * (cell_w + 2.0), y), vec2(cell_w, 8.0));
        bp.rect_filled(winui::rect(cell), 2.0, c.progress_track);
        let done = cell_w * share.clamp(0.0, 1.0);
        if done > 0.5 {
            let part = Rect::from_min_size(cell.min, vec2(done, 8.0));
            bp.rect_filled(winui::rect(part), 2.0, fill);
        }
    }
    y += 8.0 + PANE_PAD;

    // The label/value rows.
    for (label, value) in &one.rows {
        y += detail_row(&body, &bp, (l, r), y, (*label, value.as_str())) + ROW_GAP;
    }
    // The content's height from the pane's top (the last row's gap kept as room under it).
    let total = y + off - rc.top();
    let line = ROW_LINE + ROW_GAP;
    let mut moved = off;
    if pane.rect_contains_pointer(winui::rect(content)) {
        moved += winui::wheel_rows(&pane, line, (page / line).floor().max(1.0)) * line;
    }
    if total > page {
        crate::scrollbar::bar(
            &mut pane,
            scroll_key.with("bar"),
            winui::rect(track),
            true,
            total,
            page,
            line,
            &mut moved,
        );
    }
    let moved = pane_scroll(moved, total, page);
    if moved != off || (total > page) != (total_was > page) {
        ui.ctx().request_repaint();
    }
    pane.data_mut(|d| d.insert_temp(scroll_key, (moved, total)));

    // The buttons at the bottom.
    let refresh = refresh.map(|b| {
        winui::icon_label_button(
            &mut pane,
            winui::rect(b),
            "gx-refresh",
            // i18n: the details pane's button on a failed download whose link expired or was refused: opens the page it came from and Properties, to give it a new address
            "Refresh download address...",
            ButtonKind::Normal,
        )
    });
    let (label, need, primary) = match one.primary {
        Some(Primary::Stop) => (
            // i18n: the details pane's button: stop the shown download
            "Stop",
            "tb-stop",
            Some(DetailsAction::Stop),
        ),
        // Greyed when it can do neither (a finished download).
        resume => (
            // i18n: the details pane's button: continue the shown download
            "Resume",
            "tb-resume",
            resume.map(|_| DetailsAction::Resume),
        ),
    };
    let kind = if primary.is_some() {
        ButtonKind::Accent
    } else {
        ButtonKind::Disabled
    };
    let first = winui::icon_label_button(&mut pane, winui::rect(first), need, label, kind);
    let second = winui::icon_label_button(
        &mut pane,
        winui::rect(second),
        "cat-folder-open",
        // i18n: the details pane's button: open the folder the shown download is saved in
        "Open folder",
        if one.can_open_folder {
            ButtonKind::Normal
        } else {
            ButtonKind::Disabled
        },
    );
    let progress = if one.can_show_progress {
        ButtonKind::Normal
    } else {
        ButtonKind::Disabled
    };
    let third = winui::icon_label_button(
        &mut pane,
        winui::rect(third),
        "gx-window",
        // i18n: the details pane's button: show the shown download's progress window
        "Show progress window",
        progress,
    );
    if refresh.is_some_and(|b| b.clicked()) {
        Some(DetailsAction::RefreshAddress)
    } else if first.clicked() {
        primary
    } else if second.clicked() && one.can_open_folder {
        Some(DetailsAction::OpenFolder)
    } else {
        third.clicked().then_some(DetailsAction::ShowProgress)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fill_puts_the_lines_on_one_trimmed_without_control_characters() {
        let mut bar = PasteBar {
            text: "typed before".into(),
            error: Some("Invalid address".into()),
            ..Default::default()
        };
        bar.fill("  \thttps://example.com/a\u{7}b.zip \r\nhttps://example.com/second\n");
        assert_eq!(
            bar.text,
            "https://example.com/ab.zip https://example.com/second"
        );
        assert_eq!(bar_of(&bar), crate::addkind::Bar::Many(2));
        assert_eq!(bar.error, None);
        assert!(bar.focus_next);
        // Tabs inside the line are spaces; a lone carriage return is no line break of its own.
        bar.fill("one\ttwo\rthree");
        assert_eq!(bar.text, "one two three");
        // Only spaces: an empty field, still focused next frame.
        bar.fill("   \n");
        assert_eq!(bar.text, "");
        assert!(bar.focus_next);
    }

    /// A wide band has room for everything: the hint beside the field, the button whole.
    #[test]
    fn a_wide_band_shows_the_hint_and_the_whole_button() {
        let g = paste_geometry(1240.0, 80.0, 110.0);
        assert!(g.hint);
        assert_eq!(g.button, 110.0);
        assert_eq!(g.field, 1240.0 - 2.0 * SIDE - 110.0 - 80.0 - 2.0 * GAP);
    }

    /// The hint goes first: left out once the field would be under 160 beside it, the field
    /// then taking its room, the button still whole.
    #[test]
    fn the_hint_is_left_out_before_the_field_goes_under_160() {
        // 20 + 160 + 8 + 80 + 8 + 110 = 386: just room for the field at 160.
        let fits = paste_geometry(386.0, 80.0, 110.0);
        assert!(fits.hint);
        assert_eq!(fits.field, 160.0);
        let narrow = paste_geometry(385.0, 80.0, 110.0);
        assert!(!narrow.hint);
        assert_eq!(narrow.field, 385.0 - 2.0 * SIDE - 110.0 - GAP);
        assert_eq!(narrow.button, 110.0);
    }

    /// Then the button's label gives way (its label ends in "..."): the field stays at 120.
    #[test]
    fn the_field_never_goes_under_120_the_button_cuts_instead() {
        // 20 + 120 + 8 + 110 = 258: the field at 120 with the button whole.
        let whole = paste_geometry(258.0, 80.0, 110.0);
        assert_eq!(
            (whole.field, whole.hint, whole.button),
            (120.0, false, 110.0)
        );
        let cut = paste_geometry(220.0, 80.0, 110.0);
        assert_eq!(cut.field, 120.0);
        assert!(!cut.hint);
        assert_eq!(cut.button, 220.0 - 2.0 * SIDE - 120.0 - GAP);
        assert!(cut.button < 110.0, "the label is cut");
        // Narrower than the narrowest parts: the field still 120, the button its icon alone.
        let tiny = paste_geometry(100.0, 80.0, 110.0);
        assert_eq!((tiny.field, tiny.button), (120.0, BUTTON_MIN));
    }

    /// One frame of the band at the top of a 1240-wide window, AccessKit on: the nodes, what
    /// `paste_bar` returned.
    fn band(
        ctx: &egui::Context,
        bar: &mut PasteBar,
        events: Vec<egui::Event>,
    ) -> (
        std::collections::HashMap<egui::accesskit::NodeId, egui::accesskit::Node>,
        Option<PasteEvent>,
    ) {
        band_with(ctx, bar, &[], events)
    }

    /// [`band`] with the addresses added before.
    fn band_with(
        ctx: &egui::Context,
        bar: &mut PasteBar,
        history: &[String],
        events: Vec<egui::Event>,
    ) -> (
        std::collections::HashMap<egui::accesskit::NodeId, egui::accesskit::Node>,
        Option<PasteEvent>,
    ) {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1240.0, 700.0))),
            events,
            ..Default::default()
        };
        let layout = Layout::GRAPHITE.with_panes(true, None);
        let mut event = None;
        let mut out = ctx.run_ui(input, |ui| {
            event = paste_bar(ui, &layout, Pos2::ZERO, 1240.0, bar, history);
        });
        out.textures_delta.clear();
        let update = out
            .platform_output
            .accesskit_update
            .expect("AccessKit is on");
        (update.nodes.into_iter().collect(), event)
    }

    /// The field takes the focus asked for; the Download button is an accent button a screen
    /// reader presses, and pressing it submits; the field is "Address", the error its
    /// description, and an edit clears the error.
    #[test]
    fn the_band_focuses_its_field_and_download_submits() {
        use egui::accesskit::{Action, ActionRequest, Role, TreeId};
        let _fonts = crate::theme::font_tests();
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut bar = PasteBar {
            error: Some("Invalid address".into()),
            focus_next: true,
            ..Default::default()
        };
        let (_, event) = band(&ctx, &mut bar, vec![]);
        assert_eq!(event, None);
        assert!(!bar.focus_next, "the focus asked for is taken");
        assert!(ctx.memory(|m| m.has_focus(paste_field_id())));
        let (nodes, _) = band(&ctx, &mut bar, vec![]);
        let field = nodes
            .values()
            .find(|n| n.role() == Role::TextInput)
            .expect("the field");
        assert_eq!(field.label(), Some("Address"));
        assert_eq!(field.description(), Some("Invalid address"));
        let (&download, _) = nodes
            .iter()
            .find(|(_, n)| n.role() == Role::Button && n.label() == Some("Download"))
            .expect("the Download button");
        let click = egui::Event::AccessKitActionRequest(ActionRequest {
            action: Action::Click,
            target_tree: TreeId::ROOT,
            target_node: download,
            data: None,
        });
        // Typing in the focused field clears the error.
        band(
            &ctx,
            &mut bar,
            vec![egui::Event::Text("a.example/f.zip".into())],
        );
        assert_eq!(bar.text, "a.example/f.zip");
        assert_eq!(bar.error, None);
        // An address: the button is pressable (greyed while the field holds none).
        let (_, event) = band(&ctx, &mut bar, vec![click]);
        assert_eq!(event, Some(PasteEvent::Submit));
    }

    /// A key pressed, with `modifiers`.
    fn key(key: egui::Key, modifiers: egui::Modifiers) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }

    fn press(k: egui::Key) -> egui::Event {
        key(k, egui::Modifiers::NONE)
    }

    /// A context whose paste field has had the keys for a frame (its key filter set).
    fn focused(bar: &mut PasteBar, history: &[String]) -> egui::Context {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        bar.focus_next = true;
        band_with(&ctx, bar, history, vec![]);
        band_with(&ctx, bar, history, vec![]);
        assert!(ctx.memory(|m| m.has_focus(paste_field_id())));
        ctx
    }

    fn addresses() -> Vec<String> {
        [
            "https://example.com/1",
            "https://example.com/2",
            "https://example.com/3",
        ]
        .map(String::from)
        .to_vec()
    }

    /// A pointer click on Download with an address Add URL accepts (06 audit): it submits and
    /// leaves no widget focused, the field emptied as `App::paint` empties it (`submit`, then
    /// `leave`, the list taking the keys), so the Enter after it is not a second, empty submit.
    #[test]
    fn a_click_on_download_leaves_no_focus_and_enter_does_not_submit_again() {
        let _fonts = crate::theme::font_tests();
        let mut bar = PasteBar {
            text: "https://example.org/a.zip".into(),
            ..Default::default()
        };
        let ctx = focused(&mut bar, &[]);
        let (nodes, _) = band(&ctx, &mut bar, vec![]);
        let at = nodes
            .values()
            .find(|n| n.role() == egui::accesskit::Role::Button && n.label() == Some("Download"))
            .and_then(|n| n.bounds())
            .map(|b| pos2(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32))
            .expect("the Download button");
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let mut event = None;
        for events in [
            vec![egui::Event::PointerMoved(at)],
            vec![button(true)],
            vec![button(false)],
        ] {
            event = event.or(band(&ctx, &mut bar, events).1);
        }
        assert_eq!(event, Some(PasteEvent::Submit));
        assert_eq!(ctx.memory(|m| m.focused()), None, "no widget focused");
        assert!(submit(&mut bar).is_some());
        bar.leave(&ctx);
        band(&ctx, &mut bar, vec![]);
        let (_, event) = band(&ctx, &mut bar, vec![press(egui::Key::Enter)]);
        assert_eq!(event, None, "Enter after the click");
        assert_eq!(ctx.memory(|m| m.focused()), None);
    }

    /// Enter in the field, its list closed, submits the text; the field keeps the keys (an
    /// accepted address then gives them to the list: `App::paint`).
    #[test]
    fn enter_in_the_field_submits() {
        let _fonts = crate::theme::font_tests();
        let mut bar = PasteBar {
            text: "https://example.com/a.zip".into(),
            ..Default::default()
        };
        let ctx = focused(&mut bar, &[]);
        let (_, event) = band(&ctx, &mut bar, vec![press(egui::Key::Enter)]);
        assert_eq!(event, Some(PasteEvent::Submit));
        assert_eq!(bar.text, "https://example.com/a.zip");
        assert!(ctx.memory(|m| m.has_focus(paste_field_id())));
    }

    /// While a menu of the main window is open, Enter and Escape are the menu's: the field
    /// neither submits nor leaves, and leaves the keys in the input for the menu.
    #[test]
    fn an_open_menu_keeps_enter_and_escape_from_the_field() {
        let _fonts = crate::theme::font_tests();
        let mut bar = PasteBar {
            text: "https://example.com/a.zip".into(),
            ..Default::default()
        };
        let ctx = focused(&mut bar, &[]);
        bar.menu_open = true;
        for k in [egui::Key::Enter, egui::Key::Escape] {
            let (_, event) = band(&ctx, &mut bar, vec![press(k)]);
            assert_eq!(event, None, "{k:?}");
            assert!(ctx.input(|i| i.key_pressed(k)), "{k:?} left for the menu");
        }
        assert!(ctx.memory(|m| m.has_focus(paste_field_id())), "kept");
        bar.menu_open = false;
        let (_, event) = band(&ctx, &mut bar, vec![press(egui::Key::Enter)]);
        assert_eq!(event, Some(PasteEvent::Submit));
    }

    /// Accepted, the field empties and the address goes on once; several, their text is kept
    /// for the Add window; rejected, the text stays with "Invalid address" and the field keeps
    /// the keys.
    #[test]
    fn submit_hands_on_an_accepted_address_and_keeps_a_rejected_text() {
        use crate::addkind::{Bar, Kind};
        let mut bar = PasteBar {
            text: "example.org/a.zip".into(),
            error: Some("Invalid address".into()),
            ..Default::default()
        };
        let got = submit(&mut bar).expect("accepted");
        assert_eq!(
            got,
            Bar::One(Kind::Link(
                url::Url::parse("https://example.org/a.zip").unwrap()
            ))
        );
        assert_eq!((bar.text.as_str(), bar.error.as_deref()), ("", None));
        assert!(submit(&mut bar).is_none(), "once: the field emptied");

        bar.text = "https://a.example/1.zip https://a.example/2.zip".into();
        assert_eq!(submit(&mut bar), Some(Bar::Many(2)));
        assert_eq!(
            bar.pending,
            "https://a.example/1.zip https://a.example/2.zip"
        );

        bar.text = "not an address".into();
        assert!(submit(&mut bar).is_none());
        assert_eq!(bar.text, "not an address");
        assert_eq!(bar.error.as_deref(), Some("Invalid address"));
        assert!(bar.focus_next, "the field keeps the keys");
    }

    /// Ctrl+V with nothing focused: the clipboard's first line, trimmed, replaces the field's
    /// text, the error goes and the field takes the keys; nothing is submitted.
    #[test]
    fn ctrl_v_fills_the_field_and_submits_nothing() {
        let _fonts = crate::theme::font_tests();
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut bar = PasteBar {
            text: "typed".into(),
            error: Some("Invalid address".into()),
            ..Default::default()
        };
        let events = [egui::Event::Paste(
            "  https://example.com/a.zip \nhttps://example.com/b.zip".into(),
        )];
        let clip = ctrl_v(true, false, false, &events).expect("the bar's paste");
        bar.fill(clip);
        let both = "https://example.com/a.zip https://example.com/b.zip";
        assert_eq!(bar.text, both);
        assert_eq!(bar.error, None);
        for _ in 0..2 {
            let (_, event) = band(&ctx, &mut bar, vec![]);
            assert_eq!(event, None, "nothing submitted");
        }
        assert_eq!(bar.text, both);
        assert!(ctx.memory(|m| m.has_focus(paste_field_id())));
    }

    /// No text on the clipboard (no paste, or an empty one), the bar hidden, or a menu or popup
    /// open: Ctrl+V is not the bar's and the field stays as it is.
    #[test]
    fn ctrl_v_without_text_or_with_the_bar_busy_leaves_the_field() {
        let paste = [egui::Event::Paste("https://example.com/".into())];
        assert_eq!(ctrl_v(true, false, false, &[]), None, "no paste");
        let empty = [egui::Event::Paste(String::new())];
        assert_eq!(ctrl_v(true, false, false, &empty), None, "empty");
        let v = [key(egui::Key::V, egui::Modifiers::COMMAND)];
        assert_eq!(ctrl_v(true, false, false, &v), None, "the key alone");
        assert_eq!(ctrl_v(false, false, false, &paste), None, "hidden");
        assert_eq!(ctrl_v(true, false, true, &paste), None, "a menu open");
        assert_eq!(ctrl_v(true, true, false, &paste), None, "a widget focused");
        assert_eq!(
            ctrl_v(true, false, false, &paste),
            Some("https://example.com/")
        );
    }

    /// A paste while another text box has the keys (the Find box) goes into that box, not the
    /// paste bar.
    #[test]
    fn a_paste_into_a_focused_text_box_stays_there() {
        let ctx = egui::Context::default();
        let find_id = egui::Id::unique("find-box");
        let mut find = String::new();
        let mut bar = PasteBar {
            text: "typed".into(),
            ..Default::default()
        };
        let frame = |find: &mut String, events: Vec<egui::Event>, focus: bool| {
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let mut clip = None;
            let mut out = ctx.run_ui(input, |ui| {
                let r = ui.add(egui::TextEdit::singleline(find).id(find_id));
                if focus {
                    r.request_focus();
                }
                // As at the end of `App::paint`.
                let focused = ui.memory(|m| m.focused().is_some());
                clip = ui.input(|i| ctrl_v(true, focused, false, &i.events).map(str::to_owned));
            });
            out.textures_delta.clear();
            clip
        };
        frame(&mut find, vec![], true);
        let clip = frame(
            &mut find,
            vec![egui::Event::Paste("https://example.com/".into())],
            false,
        );
        if let Some(clip) = &clip {
            bar.fill(clip);
        }
        assert_eq!(clip, None, "not the paste bar's");
        assert_eq!(find, "https://example.com/", "the Find box has it");
        assert_eq!(bar.text, "typed");
        assert!(!bar.focus_next);
    }

    /// Escape closes an open list and the field keeps the keys (no `Left`); Escape again leaves
    /// the field.
    #[test]
    fn escape_closes_the_open_list_first_then_leaves_the_field() {
        let _fonts = crate::theme::font_tests();
        let history = addresses();
        let mut bar = PasteBar::default();
        let ctx = focused(&mut bar, &history);
        bar.list_open = true;
        band_with(&ctx, &mut bar, &history, vec![]);
        assert!(bar.list_open);
        let (_, event) = band_with(&ctx, &mut bar, &history, vec![press(egui::Key::Escape)]);
        assert_eq!(event, None);
        assert!(!bar.list_open, "the list closed");
        assert!(ctx.memory(|m| m.has_focus(paste_field_id())), "kept");
        band_with(&ctx, &mut bar, &history, vec![]);
        let (_, event) = band_with(&ctx, &mut bar, &history, vec![press(egui::Key::Escape)]);
        assert_eq!(event, Some(PasteEvent::Left));
        assert!(!ctx.memory(|m| m.has_focus(paste_field_id())), "left");
    }

    /// The address field's node in a frame's AccessKit nodes.
    fn field_node(
        nodes: &std::collections::HashMap<egui::accesskit::NodeId, egui::accesskit::Node>,
    ) -> &egui::accesskit::Node {
        nodes
            .values()
            .find(|n| n.role() == egui::accesskit::Role::TextInput)
            .expect("the field")
    }

    /// Junk and Enter: `Submit`; once `App` has run [`submit`] on it, the next frame has Add
    /// URL's "Invalid address" as the field's description, the text stays and the field keeps
    /// the keys.
    #[test]
    fn junk_and_enter_submits_then_the_error_is_the_fields_description() {
        let _fonts = crate::theme::font_tests();
        let mut bar = PasteBar {
            text: "not an address".into(),
            ..Default::default()
        };
        let ctx = focused(&mut bar, &[]);
        let (nodes, event) = band(&ctx, &mut bar, vec![press(egui::Key::Enter)]);
        assert_eq!(event, Some(PasteEvent::Submit));
        // Before Enter is refused: the chip's word for it, read as the field's description.
        assert_eq!(field_node(&nodes).description(), Some("Not an address"));
        // As `App::paint` does on `Submit`.
        assert!(submit(&mut bar).is_none(), "junk is rejected");
        let (nodes, event) = band(&ctx, &mut bar, vec![]);
        assert_eq!(event, None);
        let field = field_node(&nodes);
        assert_eq!(field.label(), Some("Address"));
        assert_eq!(field.description(), Some("Invalid address"));
        assert_eq!(bar.text, "not an address");
        assert!(field_focused(&ctx), "the field keeps the keys");
    }

    /// PR 76's audit: the chip is read too, as the field's description, whatever it names.
    #[test]
    fn the_chip_is_the_fields_description() {
        let _fonts = crate::theme::font_tests();
        let cases = [
            // Screen readers get it without the direction isolates the chip draws with.
            (
                "https://example.org/f.zip".to_owned(),
                "Link · example.org".to_owned(),
            ),
            ("magnet:?xt=urn:btih:abc".to_owned(), "Magnet".to_owned()),
            (
                "https://a.example/1.zip\nhttps://b.example/2.zip".to_owned(),
                "2 links".to_owned(),
            ),
        ];
        for (text, said) in cases {
            let mut bar = PasteBar {
                text,
                ..Default::default()
            };
            let ctx = focused(&mut bar, &[]);
            let (nodes, _) = band(&ctx, &mut bar, vec![]);
            assert_eq!(field_node(&nodes).description(), Some(said.as_str()));
        }
        // Empty: nothing to say.
        let mut bar = PasteBar::default();
        let ctx = focused(&mut bar, &[]);
        let (nodes, _) = band(&ctx, &mut bar, vec![]);
        assert_eq!(field_node(&nodes).description(), None);
    }

    /// The bar hidden while its field has the keys (`Cmd::TogglePasteBar` calls `leave`): the
    /// field gives up egui's focus at once, its list closes, a focus asked for is dropped, and
    /// the bar shown again leaves the field unfocused.
    #[test]
    fn hiding_the_bar_while_focused_gives_up_the_focus() {
        let _fonts = crate::theme::font_tests();
        let history = addresses();
        let mut bar = PasteBar::default();
        let ctx = focused(&mut bar, &history);
        bar.list_open = true;
        band_with(&ctx, &mut bar, &history, vec![]);
        assert!(bar.list_open && field_focused(&ctx));
        bar.focus_next = true;
        bar.leave(&ctx);
        assert!(!field_focused(&ctx), "given up at once");
        assert!(!bar.list_open && !bar.focus_next);
        // A frame with the bar hidden, then the bar shown again.
        let mut out = ctx.run_ui(egui::RawInput::default(), |_| {});
        out.textures_delta.clear();
        assert!(!field_focused(&ctx));
        band_with(&ctx, &mut bar, &history, vec![]);
        assert!(!field_focused(&ctx), "shown again, still unfocused");
    }

    /// Up / Down, the list closed, walk the history into the field and clear an error.
    #[test]
    fn up_and_down_walk_the_history_into_the_field() {
        let _fonts = crate::theme::font_tests();
        let history = addresses();
        let mut bar = PasteBar {
            error: Some("Invalid address".into()),
            ..Default::default()
        };
        let ctx = focused(&mut bar, &history);
        let mut step = |k: egui::Key| {
            let (_, event) = band_with(&ctx, &mut bar, &history, vec![press(k)]);
            assert_eq!(event, None);
            bar.text.clone()
        };
        assert_eq!(step(egui::Key::ArrowDown), history[0]);
        assert_eq!(step(egui::Key::ArrowDown), history[1]);
        assert_eq!(step(egui::Key::ArrowDown), history[2]);
        assert_eq!(step(egui::Key::ArrowDown), history[2], "stays on the last");
        assert_eq!(step(egui::Key::ArrowUp), history[1]);
        assert_eq!(bar.error, None);
        assert!(!bar.list_open);
        assert!(ctx.memory(|m| m.has_focus(paste_field_id())), "kept");
    }

    /// Alt+Down opens the list; picking an entry puts it in the field, closes the list and
    /// submits nothing.
    #[test]
    fn alt_down_opens_the_list_and_a_pick_fills_the_field() {
        let _fonts = crate::theme::font_tests();
        let history = addresses();
        let mut bar = PasteBar {
            text: "typed".into(),
            error: Some("Invalid address".into()),
            ..Default::default()
        };
        let ctx = focused(&mut bar, &history);
        let alt_down = key(egui::Key::ArrowDown, egui::Modifiers::ALT);
        let (_, event) = band_with(&ctx, &mut bar, &history, vec![alt_down]);
        assert_eq!(event, None);
        assert!(bar.list_open, "Alt+Down opens the list");
        assert_eq!(bar.text, "typed", "the field unchanged");
        // Down highlights the first entry, Enter picks it.
        band_with(&ctx, &mut bar, &history, vec![press(egui::Key::ArrowDown)]);
        assert!(bar.list_open);
        let (_, event) = band_with(&ctx, &mut bar, &history, vec![press(egui::Key::Enter)]);
        assert_eq!(event, None, "a pick submits nothing");
        assert!(!bar.list_open);
        assert_eq!(bar.text, history[0]);
        assert_eq!(bar.error, None);
    }

    /// Field texts for the submit: addresses MDM takes (with or without a scheme, magnet
    /// links), near misses and any text at all.
    fn typed() -> impl proptest::strategy::Strategy<Value = String> {
        proptest::prop_oneof![
            "(https?://|ftp://)?[a-z]{1,8}\\.(com|org|net)(/[a-z0-9._-]{0,12})?",
            "magnet:\\?xt=urn:btih:[0-9a-f]{40}",
            "[ \\t]{0,3}[a-z:/.]{0,20}[ \\t]{0,3}",
            proptest::prelude::any::<String>(),
        ]
    }

    /// Clipboard texts: line breaks, tabs and other control characters among address
    /// characters, and any text at all.
    fn clipboard() -> impl proptest::strategy::Strategy<Value = String> {
        proptest::prop_oneof![
            "[ \\t\\r\\na-z:/.\\x00-\\x1f\\x7f\\x{85}\\x{2028}]{0,40}",
            proptest::prelude::any::<String>(),
        ]
    }

    /// Plan 14a's Tab order: paste field, view tabs, Type, Display options, Sort, list,
    /// selection bar, round; the paste bar and the selection bar skipped while hidden.
    #[test]
    fn next_stop_goes_round_the_shown_stops() {
        use Stop::*;
        let round = |paste, bar, back| {
            let mut at = List;
            let mut seen = vec![at];
            loop {
                at = next_stop(at, back, paste, bar).expect("a stop to go to");
                if at == List {
                    break;
                }
                seen.push(at);
            }
            seen
        };
        assert_eq!(
            round(true, true, false),
            [List, Bar, Paste, Header, Type, Display, Sort]
        );
        assert_eq!(
            round(true, true, true),
            [List, Sort, Display, Type, Header, Paste, Bar]
        );
        assert_eq!(
            round(false, false, false),
            [List, Header, Type, Display, Sort]
        );
        // There and back again, from every shown stop.
        for paste in [false, true] {
            for bar in [false, true] {
                for from in ORDER.into_iter().filter(|s| stop_shown(*s, paste, bar)) {
                    for back in [false, true] {
                        let to = next_stop(from, back, paste, bar).unwrap();
                        assert!(stop_shown(to, paste, bar));
                        assert_eq!(next_stop(to, !back, paste, bar), Some(from));
                    }
                }
            }
        }
    }

    /// F6 goes round the parts: toolbar, paste bar, header, list, selection bar, title bar; from
    /// Type, Display options or Sort it goes on from the header; hidden parts are skipped. Tab
    /// from the two bars goes to the first stop, Shift+Tab to the last.
    #[test]
    fn f6_goes_round_the_parts() {
        use Stop::*;
        assert_eq!(next_region(Paste, false, true, true), Header);
        assert_eq!(next_region(Header, false, true, true), List);
        assert_eq!(next_region(Sort, false, true, true), List);
        assert_eq!(next_region(List, false, true, true), Bar);
        assert_eq!(next_region(Bar, false, true, true), Title);
        assert_eq!(next_region(Title, false, true, true), Toolbar);
        assert_eq!(next_region(Toolbar, false, true, true), Paste);
        assert_eq!(next_region(List, false, false, false), Title);
        assert_eq!(next_region(Toolbar, false, false, false), Header);
        assert_eq!(next_region(Header, true, false, false), Toolbar);
        assert_eq!(next_region(Toolbar, true, false, false), Title);
        for above in [Title, Toolbar] {
            assert_eq!(next_stop(above, false, true, true), Some(Paste));
            assert_eq!(next_stop(above, false, false, false), Some(Header));
            assert_eq!(next_stop(above, true, true, true), Some(Bar));
            assert_eq!(next_stop(above, true, true, false), Some(List));
        }
        assert_eq!(next_region(Type, true, true, false), Paste);
    }
    /// The main window's parts that take the keys, as `App::paint` has them.
    #[derive(Default)]
    struct Window {
        bar: PasteBar,
        s: TabState,
        /// The open filter box's text box (drawn after the band, as the list's is).
        filter: String,
        /// Its Close button's id, as drawn.
        close: Option<egui::Id>,
        /// A button drawn after the list, as the details pane's are.
        after: Option<egui::Id>,
    }

    fn filter_id() -> egui::Id {
        egui::Id::unique("test-filter-box")
    }

    /// One frame of the window: the Tab rotation before any widget (when `rotate`, as
    /// `App::tab_keys` gives a list pane stop the keys), the band while shown, then the
    /// filter box's text box and Close while open (their ids kept as the list keeps them), then
    /// a button as the details pane's. Where Tab moved the keys.
    fn window(
        ctx: &egui::Context,
        win: &mut Window,
        events: Vec<egui::Event>,
        rotate: bool,
    ) -> Option<Stop> {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1240.0, 700.0))),
            events,
            ..Default::default()
        };
        let layout = Layout::GRAPHITE.with_panes(true, None);
        // Labels from variables: the catalog's extractor takes literal ones as texts to translate.
        let (close_label, open_label) = ("Close", "Open");
        let mut to = None;
        let mut out = ctx.run_ui(input, |ui| {
            if rotate {
                let from = current_stop(ui.ctx(), &win.s);
                to = tab_keys(ui.ctx(), &mut win.bar, win.s, from);
                if let Some(t) = to
                    && t != Stop::Paste
                {
                    win.s.stop = t;
                }
            }
            if win.s.paste {
                paste_bar(ui, &layout, Pos2::ZERO, 1240.0, &mut win.bar, &[]);
            }
            if win.s.filter_open {
                ui.add(egui::TextEdit::singleline(&mut win.filter).id(filter_id()));
                let rc = Rect::from_min_size(pos2(300.0, 200.0), vec2(80.0, 21.0));
                let close = winui::button(ui, rc, close_label, ButtonKind::Default, false, None);
                win.close = Some(close.id);
                win.s.filter_ends = Some((filter_id(), close.id));
            }
            let rc = Rect::from_min_size(pos2(1000.0, 600.0), vec2(120.0, 32.0));
            let after =
                winui::icon_label_button(ui, rc, "gx-window", open_label, ButtonKind::Normal);
            win.after = Some(after.id);
        });
        out.textures_delta.clear();
        to
    }

    fn field_focused(ctx: &egui::Context) -> bool {
        ctx.memory(|m| m.has_focus(paste_field_id()))
    }

    /// Tab from Sort with nothing focused gives the list the keys and egui's focus to no widget
    /// (egui alone gives it to the first focusable one, the paste field); Tab from the list
    /// focuses the field (the selection bar hidden), Tab from the field gives the view tabs the
    /// keys and takes the focus from the field, Shift+Tab from them focuses the field again.
    #[test]
    fn tab_rotates_and_keeps_egui_focus_off_the_field_on_the_way() {
        let _fonts = crate::theme::font_tests();
        let tab = || vec![press(egui::Key::Tab)];
        let shift_tab = || vec![key(egui::Key::Tab, egui::Modifiers::SHIFT)];
        let shown = TabState {
            paste: true,
            stop: Stop::Sort,
            ..Default::default()
        };
        // Without the rotation, egui's Tab focuses the field: the case it guards.
        let plain = egui::Context::default();
        let mut win = Window {
            s: shown,
            ..Default::default()
        };
        window(&plain, &mut win, vec![], false);
        window(&plain, &mut win, tab(), false);
        assert!(field_focused(&plain), "egui's own Tab");

        let ctx = egui::Context::default();
        let mut win = Window {
            s: shown,
            ..Default::default()
        };
        window(&ctx, &mut win, vec![], true);
        assert_eq!(window(&ctx, &mut win, tab(), true), Some(Stop::List));
        assert!(!ctx.input(|i| i.key_pressed(egui::Key::Tab)), "consumed");
        window(&ctx, &mut win, vec![], true);
        assert!(
            !field_focused(&ctx),
            "Tab to the list leaves the field alone"
        );
        assert_eq!(win.s.stop, Stop::List);

        assert_eq!(window(&ctx, &mut win, tab(), true), Some(Stop::Paste));
        assert!(field_focused(&ctx), "Tab to the field focuses it");
        window(&ctx, &mut win, vec![], true);
        assert_eq!(window(&ctx, &mut win, tab(), true), Some(Stop::Header));
        assert!(!field_focused(&ctx), "Tab from the field takes its focus");
        window(&ctx, &mut win, vec![], true);
        assert!(!field_focused(&ctx));
        assert_eq!(window(&ctx, &mut win, shift_tab(), true), Some(Stop::Paste));
        assert!(field_focused(&ctx), "Shift+Tab from the view tabs");
    }

    /// The paste bar hidden, Tab goes round the list pane's stops, the selection bar among them
    /// while it shows; F6 moves by parts; under an open menu nothing moves and no widget takes
    /// the focus.
    #[test]
    fn with_the_bar_hidden_tab_goes_round_the_list_pane() {
        let ctx = egui::Context::default();
        let mut win = Window {
            s: TabState {
                stop: Stop::List,
                bar: true,
                ..Default::default()
            },
            ..Default::default()
        };
        let tab = || vec![press(egui::Key::Tab)];
        assert_eq!(window(&ctx, &mut win, tab(), true), Some(Stop::Bar));
        assert_eq!(window(&ctx, &mut win, tab(), true), Some(Stop::Header));
        let shift_tab = vec![key(egui::Key::Tab, egui::Modifiers::SHIFT)];
        assert_eq!(window(&ctx, &mut win, shift_tab, true), Some(Stop::Bar));
        assert_eq!(
            window(&ctx, &mut win, vec![press(egui::Key::F6)], true),
            Some(Stop::Title)
        );
        for to in [Stop::Toolbar, Stop::Header, Stop::List] {
            assert_eq!(
                window(&ctx, &mut win, vec![press(egui::Key::F6)], true),
                Some(to)
            );
        }
        let focused = |ctx: &egui::Context| ctx.memory(|m| m.focused());
        // A menu open: no move.
        win.s = TabState {
            menu_open: true,
            ..Default::default()
        };
        assert_eq!(window(&ctx, &mut win, tab(), true), None);
        window(&ctx, &mut win, vec![], true);
        assert_eq!(focused(&ctx), None, "a menu open: no widget focused");
    }
    /// Find's open dropdown keeps Tab among its controls, both ways round, with the paste bar
    /// shown or not and a details pane button drawn after the box: Tab past its last control
    /// (Close) reaches its first again, Shift+Tab before its first reaches Close (as on `dev`),
    /// and with nothing focused Tab enters it at its first control and Shift+Tab at Close. No
    /// stop moves, and neither the paste field, the Download button nor the pane's button
    /// takes the focus.
    #[test]
    fn tab_in_an_open_filter_box_stays_in_the_box() {
        let _fonts = crate::theme::font_tests();
        for paste in [true, false] {
            let ctx = egui::Context::default();
            let mut win = Window {
                s: TabState {
                    paste,
                    filter_open: true,
                    ..Default::default()
                },
                ..Default::default()
            };
            let focused = |ctx: &egui::Context| ctx.memory(|m| m.focused());
            // A key, then a frame without one: egui's Shift+Tab lands a frame later.
            let step = |ctx: &egui::Context, win: &mut Window, back: bool| {
                let mods = if back {
                    egui::Modifiers::SHIFT
                } else {
                    egui::Modifiers::NONE
                };
                let to = window(ctx, win, vec![key(egui::Key::Tab, mods)], true);
                window(ctx, win, vec![], true);
                assert_eq!(to, None, "no stop moves (paste bar shown: {paste})");
            };
            window(&ctx, &mut win, vec![], true);
            let close = win.close.expect("Close drawn");
            ctx.memory_mut(|m| m.request_focus(filter_id()));
            window(&ctx, &mut win, vec![], true);
            assert_eq!(focused(&ctx), Some(filter_id()));
            step(&ctx, &mut win, false);
            assert_eq!(focused(&ctx), Some(close), "Tab: the next control");
            step(&ctx, &mut win, false);
            assert_eq!(
                focused(&ctx),
                Some(filter_id()),
                "Tab past Close: the first control, not the pane's button"
            );
            step(&ctx, &mut win, true);
            assert_eq!(
                focused(&ctx),
                Some(close),
                "Shift+Tab before the first control: Close"
            );
            step(&ctx, &mut win, true);
            assert_eq!(
                focused(&ctx),
                Some(filter_id()),
                "Shift+Tab: the one before"
            );
            for (back, want) in [(false, filter_id()), (true, close)] {
                let held = focused(&ctx).unwrap();
                ctx.memory_mut(|m| m.surrender_focus(held));
                window(&ctx, &mut win, vec![], true);
                step(&ctx, &mut win, back);
                assert_eq!(focused(&ctx), Some(want), "nothing focused, back: {back}");
            }
            assert_ne!(focused(&ctx), win.after);
            assert!(!field_focused(&ctx));
        }
    }

    // Feature: paste-bar-details-pane, Property 5: Field state.
    // **Validates: Requirements 7.3, 7.4, 7.6, 9.1, 9.3, 9.5**
    proptest::proptest! {
        #![proptest_config(proptest::prelude::ProptestConfig::with_cases(256))]
        /// Something to add (`addkind`'s rules), the field empties with no error and it goes
        /// on as it was read; nothing, the text stays with "Invalid address" and the field
        /// keeps the keys; any edit after a rejection clears the error.
        #[test]
        fn a_submit_empties_an_accepted_field_and_keeps_a_rejected_one(
            text in typed(),
            error in proptest::option::of("[a-z ]{0,12}"),
            focus_next in proptest::prelude::any::<bool>(),
            edit in proptest::prelude::any::<String>(),
        ) {
            let mut bar = PasteBar {
                text: text.clone(),
                error,
                focus_next,
                ..Default::default()
            };
            let read = bar_of(&bar);
            let new = submit(&mut bar);
            match read.enabled() {
                true => {
                    proptest::prop_assert_eq!(new, Some(read));
                    proptest::prop_assert!(bar.text.is_empty());
                    proptest::prop_assert_eq!(bar.error, None);
                }
                false => {
                    proptest::prop_assert!(new.is_none());
                    proptest::prop_assert_eq!(&bar.text, &text);
                    proptest::prop_assert_eq!(bar.error.as_deref(), Some("Invalid address"));
                    proptest::prop_assert!(bar.focus_next, "the field keeps the keys");
                    bar.text = edit.clone();
                    bar.edited();
                    proptest::prop_assert_eq!(bar.error, None);
                    proptest::prop_assert_eq!(&bar.text, &edit);
                }
            }
        }

        /// Ctrl+V's fill: the clipboard's lines on one, a space between them, tabs and carriage
        /// returns as spaces, other control characters out, trimmed; no error and the focus
        /// asked for.
        #[test]
        fn fill_gives_one_trimmed_line_without_control_characters(
            clip in clipboard(),
            text in proptest::prelude::any::<String>(),
            error in proptest::option::of("[a-z ]{0,12}"),
        ) {
            let mut bar = PasteBar { text, error, ..Default::default() };
            bar.fill(&clip);
            let lines: Vec<&str> =
                clip.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
            let want: String = lines
                .join(" ")
                .chars()
                .filter_map(|ch| match ch {
                    '\r' | '\t' => Some(' '),
                    ch if ch.is_control() => None,
                    ch => Some(ch),
                })
                .collect();
            proptest::prop_assert_eq!(bar.text.as_str(), want.trim());
            proptest::prop_assert!(!bar.text.chars().any(char::is_control));
            proptest::prop_assert_eq!(bar.text.as_str(), bar.text.trim());
            proptest::prop_assert_eq!(bar.error, None);
            proptest::prop_assert!(bar.focus_next);
        }
    }

    /// Without a size, or with a size of 0, every cell is empty, whatever has come.
    #[test]
    fn segment_cells_are_empty_without_a_size() {
        assert_eq!(segment_cells(None, &[(0, 500)]), [0.0; 8]);
        assert_eq!(segment_cells(Some(0), &[(0, 500)]), [0.0; 8]);
        assert_eq!(segment_cells(Some(800), &[]), [0.0; 8]);
    }

    /// `0..downloaded` fills the cells in order: half the file is the first 4 cells.
    #[test]
    fn segment_cells_fill_in_order_from_the_start() {
        let half = [1.0, 1.0, 1.0, 1.0, 0.0, 0.0, 0.0, 0.0];
        assert_eq!(segment_cells(Some(800), &[(0, 400)]), half);
        // A partial cell: 450 of 800 is 4 cells and half the fifth.
        let cells = segment_cells(Some(800), &[(0, 450)]);
        assert_eq!(cells, [1.0, 1.0, 1.0, 1.0, 0.5, 0.0, 0.0, 0.0]);
        // Full, and a range past the size counts no more than the size.
        assert_eq!(segment_cells(Some(800), &[(0, 800)]), [1.0; 8]);
        assert_eq!(segment_cells(Some(800), &[(0, 5_000)]), [1.0; 8]);
        // A size that 8 does not divide: the parts still cover it all.
        assert_eq!(segment_cells(Some(13), &[(0, 13)]), [1.0; 8]);
        assert_eq!(segment_cells(Some(u64::MAX), &[(0, u64::MAX)]), [1.0; 8]);
        // Under 8 bytes some parts are empty; complete is still all full.
        assert_eq!(segment_cells(Some(1), &[(0, 1)]), [1.0; 8]);
        assert_eq!(segment_cells(Some(3), &[(0, 3)]), [1.0; 8]);
        // 3 bytes are parts 2, 5 and 7 (the others are empty). With byte 0 come, part 2 and
        // the empty parts whose edge byte 0 is before are full; the rest are 0.
        let one = segment_cells(Some(3), &[(0, 1)]);
        assert_eq!(one, [1.0, 1.0, 1.0, 1.0, 1.0, 0.0, 0.0, 0.0]);
    }

    /// Two segments (`start..cursor`) fill the parts they are in; overlapping and unsorted
    /// ranges count each byte once.
    #[test]
    fn segment_cells_merge_two_segments() {
        // One segment from 0 has come to 150, another from 400 to 500 (parts are 100 bytes).
        let cells = segment_cells(Some(800), &[(400, 500), (0, 150)]);
        assert_eq!(cells, [1.0, 0.5, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0]);
        // The same bytes twice, and one range inside another, are not counted twice.
        let twice = segment_cells(Some(800), &[(0, 150), (0, 150), (20, 60), (400, 500)]);
        assert_eq!(twice, cells);
        // Overlapping ranges across cell edges join to 50..250: half of part 0, all of part 1,
        // half of part 2.
        let across = segment_cells(Some(800), &[(150, 250), (50, 200)]);
        assert_eq!(across, [0.5, 1.0, 0.5, 0.0, 0.0, 0.0, 0.0, 0.0]);
        // An empty or reversed range adds nothing.
        assert_eq!(
            segment_cells(Some(800), &[(300, 300), (500, 400)]),
            [0.0; 8]
        );
    }

    /// The saved width as it is inside the range; under 200 the pane is 200 wide; over the
    /// bound it is the bound (half the window, or what leaves the list 200 points).
    #[test]
    fn details_width_keeps_the_saved_width_inside_its_bounds() {
        // 1240 wide, Categories 224: the bound is min(620, 816) = 620.
        assert_eq!(details_width(276, 1240.0, 224.0), 276.0);
        assert_eq!(details_width(0, 1240.0, 224.0), 200.0);
        assert_eq!(details_width(199, 1240.0, 224.0), 200.0);
        assert_eq!(details_width(100_000, 1240.0, 224.0), 620.0);
        assert_eq!(details_width(u32::MAX, 1240.0, 224.0), 620.0);
        // A list that starts far in: it keeps 200, so the bound is 1000 - 500 - 200 = 300.
        assert_eq!(details_width(400, 1000.0, 500.0), 300.0);
    }

    /// Content that fits never scrolls; taller content scrolls exactly far enough for its last
    /// row to clear the buttons (the page's bottom), never past it or above its top.
    #[test]
    fn details_scroll_reaches_the_last_row_and_no_further() {
        assert_eq!(pane_scroll(50.0, 200.0, 300.0), 0.0);
        assert_eq!(pane_scroll(-5.0, 400.0, 300.0), 0.0);
        assert_eq!(pane_scroll(40.0, 400.0, 300.0), 40.0);
        assert_eq!(pane_scroll(1000.0, 400.0, 300.0), 100.0);
        // The buttons' top edge stays below the content, whatever the pane's height.
        let rc = Rect::from_min_size(pos2(0.0, 0.0), vec2(260.0, 380.0));
        let [first, ..] = details_buttons(rc);
        let page = first.top() - PANE_BUTTON_GAP - rc.top();
        let total = page + 30.0;
        assert_eq!(total - pane_scroll(f32::MAX, total, page), page);
    }

    /// A window too narrow for both minimums: the pane stays 200 wide and the list gets less.
    #[test]
    fn details_width_is_200_when_the_window_has_no_room() {
        assert_eq!(details_width(276, 500.0, 224.0), 200.0);
        assert_eq!(details_width(276, 300.0, 0.0), 200.0);
        assert_eq!(details_width(276, 0.0, 0.0), 200.0);
    }

    /// Whole points: a bound between two points is taken down, and a second call gives the
    /// same width.
    #[test]
    fn details_width_is_whole_points_and_gives_itself_back() {
        // 1241 wide: half is 620.5, drawn 620.
        let d = details_width(100_000, 1241.0, 0.0);
        assert_eq!(d, 620.0);
        assert_eq!(details_width(d as u32, 1241.0, 0.0), d);
        // A fractional `list_left`: 1640 - 824.6 - 200 = 615.4 (under half, 820), drawn 615.
        assert_eq!(details_width(700, 1640.0, 824.6), 615.0);
        assert_eq!(details_width(615, 1640.0, 824.6), 615.0);
    }

    /// The splitter dragged (09r1): the point taken stays under the pointer, so dragging toward
    /// the list widens the pane by as much; the result is [`details_width`]'s clamp.
    #[test]
    fn dragging_the_splitter_keeps_the_point_taken_under_the_pointer() {
        // 1240 wide, Categories 224: the pane 276 wide starts at 964, taken 3 inside it.
        assert_eq!(dragged_width(1240.0, 967.0, 3.0, 1240.0, 224.0), 276);
        // 50 toward the list: 50 wider; 30 away from it: 30 narrower.
        assert_eq!(dragged_width(1240.0, 917.0, 3.0, 1240.0, 224.0), 326);
        assert_eq!(dragged_width(1240.0, 997.0, 3.0, 1240.0, 224.0), 246);
        // Fractions round to the nearest whole point: 326.6 gives 327 (not floor's 326),
        // 326.4 gives 326.
        assert_eq!(dragged_width(1240.0, 916.4, 3.0, 1240.0, 224.0), 327);
        assert_eq!(dragged_width(1240.0, 916.6, 3.0, 1240.0, 224.0), 326);
        // Past the bounds: 200 at the narrowest, half the window at the widest.
        assert_eq!(dragged_width(1240.0, 1200.0, 3.0, 1240.0, 224.0), 200);
        assert_eq!(dragged_width(1240.0, 1300.0, 3.0, 1240.0, 224.0), 200);
        assert_eq!(dragged_width(1240.0, 100.0, 3.0, 1240.0, 224.0), 620);
        assert_eq!(dragged_width(1240.0, -5000.0, 3.0, 1240.0, 224.0), 620);
        // A client area not at 0 (a drawn frame's border): the same pane.
        assert_eq!(dragged_width(1248.0, 975.0, 3.0, 1240.0, 224.0), 276);
    }

    /// A name with no place to break (09r1): as much as fits on the first line, the rest on
    /// the second; never an empty line.
    #[test]
    fn a_name_without_break_points_breaks_inside_it() {
        let width = |t: &str| 10.0 * t.chars().count() as f32;
        let split = |s: &str, room| break_inside(width, s, room);
        let pair = |a: &str, b: &str| Some((a.to_owned(), b.to_owned()));
        assert_eq!(split("abcdefghij", 45.0), pair("abcd", "efghij"));
        assert_eq!(split("abcdefghij", 40.0), pair("abcd", "efghij"));
        // Room for less than a character: one on the first line all the same.
        assert_eq!(split("abcdefghij", 5.0), pair("a", "bcdefghij"));
        // Room for all of it: the last character still goes to the second line.
        assert_eq!(split("abcdefghij", 500.0), pair("abcdefghi", "j"));
        assert_eq!(split("a", 5.0), None);
        assert_eq!(split("", 5.0), None);
        // A character is never split (an accent kept on its letter).
        let accents = "e\u{301}e\u{301}e\u{301}";
        assert_eq!(split(accents, 20.0), pair("e\u{301}", "e\u{301}e\u{301}"));
        // The second line never starts with closing punctuation: the cut moves back.
        assert_eq!(split("報告書。一覧", 30.0), pair("報告", "書。一覧"));
        assert_eq!(split("報告」」一覧", 20.0), pair("報", "告」」一覧"));
    }

    /// The pane's lines with real text (09r1): a name without a space, a slash or a hyphen
    /// takes two lines, the first no wider than the room; a name with a space still breaks
    /// there; a short one stays whole.
    #[test]
    fn the_panes_lines_break_a_long_name_and_keep_a_short_one() {
        let _fonts = crate::theme::font_tests();
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let p = ui.painter();
            let font = row_font();
            let width = |t: &str| crate::winui::text_width_font(p, font.clone(), t);
            let long = "averyveryverylongfilenamewithoutanybreakpoints0123456789.zip";
            let room = 200.0;
            assert!(width(long) > room);
            let lines = pane_lines(p, &font, long, room);
            assert_eq!(lines.len(), 2, "{lines:?}");
            assert!(width(&lines[0]) <= room, "{lines:?}");
            assert_eq!(lines.concat(), long);
            assert_eq!(pane_lines(p, &font, "a.zip", room), vec!["a.zip"]);
            let spaced = "My holiday photos from the long summer.zip";
            let two = pane_lines(p, &font, spaced, width(spaced) - 1.0);
            assert_eq!(two.len(), 2);
            assert!(two[0].ends_with(|c: char| c != ' ') && !two[1].starts_with(' '));
            // A short word, then one too long for a line: the break at the space is kept
            // (the second line is cut), not a break inside the first word.
            let mixed = "Holiday averyveryverylongunbrokenname0123456789.zip";
            assert_eq!(
                pane_lines(p, &font, mixed, room),
                vec!["Holiday", "averyveryverylongunbrokenname0123456789.zip"]
            );
            // Two spaces where the balanced break (before the last word) leaves the first
            // line too wide: the break after the first word, which fits, is taken.
            let three = "01 averyveryverylongunbrokenname0123456789 track.mp3";
            assert_eq!(
                pane_lines(p, &font, three, room),
                vec!["01", "averyveryverylongunbrokenname0123456789 track.mp3"]
            );
        });
        out.textures_delta.clear();
    }

    /// The pane's breaks: at a space (trimmed), after a slash or a hyphen, never an empty line.
    #[test]
    fn the_panes_name_breaks_at_spaces_slashes_and_hyphens() {
        assert_eq!(
            name_breaks("a b/c-d"),
            vec![("a", "b/c-d"), ("a b/", "c-d"), ("a b/c-", "d")]
        );
        assert!(name_breaks(" abc-").is_empty());
        assert!(name_breaks("plain.zip").is_empty());
    }

    /// Property 8 (width clamp), over saved widths, window widths and Categories edges.
    mod details_width_props {
        use proptest::prelude::*;

        use crate::panes::details_width;

        /// Saved widths: ordinary ones, any `u32`, and the very large ones near `u32::MAX`.
        fn saved() -> impl Strategy<Value = u32> {
            prop_oneof![
                0u32..=1200,
                any::<u32>(),
                (u32::MAX - 1000)..=u32::MAX,
                Just(u32::MAX),
            ]
        }

        /// Window widths: narrower than 400 (no room for both minimums), wide, fractional or
        /// whole, and 0.
        fn width() -> impl Strategy<Value = f32> {
            prop_oneof![
                0f32..400.0,
                0f32..4000.0,
                (0u32..4000).prop_map(|w| w as f32),
                Just(0.0),
            ]
        }

        /// The list's leading edge: 0 (Categories hidden), fractional or whole.
        fn list_left() -> impl Strategy<Value = f32> {
            prop_oneof![Just(0.0), 0f32..1000.0, (0u32..1000).prop_map(|l| l as f32)]
        }

        proptest! {
            #![proptest_config(ProptestConfig::with_cases(512))]

            /// Feature: paste-bar-details-pane, Property 8: Width clamp.
            /// The drawn width is the saved one limited to
            /// `[200, max(200, min(w/2, w − list_left − 200))]` (the upper bound taken down to a
            /// whole point), a whole number, and a second call on it gives it back.
            /// **Validates: Requirements 17.1, 17.2, 17.4**
            #[test]
            fn the_width_stays_in_its_range(saved in saved(), w in width(), left in list_left()) {
                let bound = (w / 2.0).min(w - left - 200.0).max(200.0);
                let hi = f64::from(bound.floor());
                let r = details_width(saved, w, left);
                prop_assert!(r >= 200.0, "{r} under 200");
                prop_assert!(f64::from(r) <= hi, "{r} over the bound {hi} ({bound})");
                prop_assert_eq!(r.fract(), 0.0, "{} is not a whole point", r);
                // Inside the range the saved width as it is, outside it the nearer bound.
                prop_assert_eq!(f64::from(r), f64::from(saved).clamp(200.0, hi));
                prop_assert_eq!(details_width(r as u32, w, left), r);
            }
        }
    }

    /// Property 10 (segment cells), over sizes and range lists.
    mod segment_cell_props {
        use proptest::prelude::*;

        use crate::panes::{part_edge, segment_cells};

        /// The largest size whose parts (at most 16 MiB) keep the `f32` cells within one byte.
        const EXACT: u64 = 128 << 20;

        /// The bytes in each of the 8 parts of `size`.
        fn parts(size: u64) -> [u64; 8] {
            std::array::from_fn(|k| part_edge(size, k as u64 + 1) - part_edge(size, k as u64))
        }

        /// Σ cellₖ × partₖ: the bytes the cells say have come.
        fn filled(cells: &[f32; 8], size: u64) -> f64 {
            cells
                .iter()
                .zip(parts(size))
                .map(|(&c, p)| f64::from(c) * p as f64)
                .sum()
        }

        /// One byte per cell up to `EXACT`; past it, the `f32` rounding of each cell
        /// (2⁻²³ of the largest part) plus a byte, per cell.
        fn tolerance(size: u64) -> f64 {
            if size <= EXACT {
                8.0
            } else {
                let part = parts(size).into_iter().max().unwrap_or(0) as f64;
                8.0 * part * 2f64.powi(-23) + 8.0
            }
        }

        /// The bytes of `0..size` inside at least one range, found apart from `merged_ranges`:
        /// cut `0..size` at every range end and add up the pieces some range holds.
        fn covered(size: u64, done: &[(u64, u64)]) -> u64 {
            let mut points: Vec<u64> = done
                .iter()
                .flat_map(|&(s, e)| [s.min(size), e.min(size)])
                .collect();
            points.sort_unstable();
            points.dedup();
            points
                .windows(2)
                .filter(|w| done.iter().any(|&(s, e)| s <= w[0] && w[1] <= e))
                .map(|w| w[1] - w[0])
                .sum()
        }

        /// Sizes up to `EXACT`, often tiny (fewer bytes than cells).
        fn exact_size() -> impl Strategy<Value = u64> {
            prop_oneof![1u64..=64, 1u64..=EXACT]
        }

        /// Any size above 0, up to `u64::MAX`.
        fn any_size() -> impl Strategy<Value = u64> {
            prop_oneof![1u64..=64, 1u64..=EXACT, 1u64..=u64::MAX, Just(u64::MAX)]
        }

        /// A range end: mostly within a quarter past `size`, sometimes 0, `size` or anything.
        fn endpoint(size: u64) -> impl Strategy<Value = u64> {
            let past = size.saturating_add(size / 4);
            prop_oneof![
                4 => 0..=past,
                1 => Just(0),
                1 => Just(size),
                1 => any::<u64>(),
            ]
        }

        /// A size and up to 8 ranges for it (unsorted, overlapping, empty or reversed).
        fn sized_ranges() -> impl Strategy<Value = (u64, Vec<(u64, u64)>)> {
            any_size().prop_flat_map(|size| {
                (
                    Just(size),
                    prop::collection::vec((endpoint(size), endpoint(size)), 0..8),
                )
            })
        }

        proptest! {
            #![proptest_config(ProptestConfig::with_cases(256))]

            /// Every cell is a share in `[0, 1]`.
            /// **Validates: Requirements 13.1**
            #[test]
            fn every_cell_is_a_share((size, done) in sized_ranges()) {
                let cells = segment_cells(Some(size), &done);
                prop_assert!(cells.iter().all(|c| (0.0..=1.0).contains(c)), "{cells:?}");
            }

            /// `0..d` fills the cells in order and they hold `min(d, size)` bytes, within one
            /// byte per cell.
            /// **Validates: Requirements 13.1**
            #[test]
            fn one_range_fills_in_order(
                (size, d) in exact_size().prop_flat_map(|s| (Just(s), endpoint(s))),
            ) {
                let cells = segment_cells(Some(size), &[(0, d)]);
                prop_assert!(cells.windows(2).all(|w| w[0] >= w[1]), "not in order: {cells:?}");
                let (got, want) = (filled(&cells, size), d.min(size) as f64);
                prop_assert!((got - want).abs() <= 8.0, "{got} for {want}: {cells:?}");
            }

            /// The same for any size, within the `f32` cells' relative error.
            /// **Validates: Requirements 13.1**
            #[test]
            fn one_range_fills_in_order_at_any_size(
                (size, d) in any_size().prop_flat_map(|s| (Just(s), endpoint(s))),
            ) {
                let cells = segment_cells(Some(size), &[(0, d)]);
                prop_assert!(cells.windows(2).all(|w| w[0] >= w[1]), "not in order: {cells:?}");
                let (got, want) = (filled(&cells, size), d.min(size) as f64);
                let tol = tolerance(size);
                prop_assert!((got - want).abs() <= tol, "{got} for {want} (± {tol}): {cells:?}");
            }

            /// For any ranges, the cells hold the bytes the ranges cover, each byte once.
            /// **Validates: Requirements 13.1**
            #[test]
            fn cells_hold_the_covered_bytes((size, done) in sized_ranges()) {
                let cells = segment_cells(Some(size), &done);
                let (got, want) = (filled(&cells, size), covered(size, &done) as f64);
                let tol = tolerance(size);
                prop_assert!((got - want).abs() <= tol, "{got} for {want} (± {tol}): {cells:?}");
            }

            /// The order of the ranges does not change the cells.
            /// **Validates: Requirements 13.1**
            #[test]
            fn range_order_does_not_matter(
                (size, done, shuffled) in sized_ranges().prop_flat_map(|(s, v)| {
                    (Just(s), Just(v.clone()), Just(v).prop_shuffle())
                }),
            ) {
                prop_assert_eq!(
                    segment_cells(Some(size), &done),
                    segment_cells(Some(size), &shuffled)
                );
            }

            /// Without a size, or with a size of 0, every cell is empty.
            /// **Validates: Requirements 13.2**
            #[test]
            fn no_size_no_cells(
                zero in any::<bool>(),
                done in prop::collection::vec((any::<u64>(), any::<u64>()), 0..8),
            ) {
                let size = zero.then_some(0);
                prop_assert_eq!(segment_cells(size, &done), [0.0; 8]);
            }
        }
    }
}

/// The details pane's view model (task 8.5): example tables.
#[cfg(test)]
mod details_tests {
    use super::*;
    use crate::model::Category;
    use mdm_engine::Snapshot;
    use mdm_engine::download::{ConnStatus, ConnView, SegmentView, State};

    const MB: u64 = 1024 * 1024;

    /// The engine's view of a download: `segments` segments, connections in `conns`.
    fn snap(segments: u64, conns: &[ConnStatus]) -> Snapshot {
        Snapshot {
            state: State::Cancelled,
            url: url::Url::parse("https://example.org/a.zip").unwrap(),
            file: None,
            size: Some(800),
            downloaded: 0,
            resumable: Some(true),
            segments: (0..segments)
                .map(|k| SegmentView {
                    start: k * 100,
                    cursor: k * 100 + 50,
                    end: k * 100 + 100,
                })
                .collect(),
            connections: (0u32..)
                .zip(conns)
                .map(|(id, status)| ConnView {
                    id,
                    downloaded: 0,
                    status: status.clone(),
                    speed: 0,
                })
                .collect(),
            error: None,
            failure: None,
            events: Vec::new(),
            server: None,
            finishing: None,
        }
    }

    fn item(url: &str, status: Status) -> Item {
        let dest = std::path::PathBuf::from(r"D:\Downloads\Compressed\a.zip");
        let mut it = Item::new(7, url.parse().unwrap(), dest, Category::Compressed);
        it.status = status;
        it
    }

    /// The percent goes in as left-to-right data (CLAUDE.md rule 2); `i18n::fmt` keeps an
    /// isolate only in a sentence with right-to-left text, so the English line is plain.
    #[test]
    fn status_line_table() {
        let cases = [
            (Status::Stopped, Some(0.63), "Stopped, 63.00%"),
            (Status::Downloading, Some(0.1338), "Downloading, 13.38%"),
            (Status::Queued, Some(0.5), "Waiting, 50.00%"),
            (Status::Error, Some(0.25), "Error, 25.00%"),
            // Complete never adds its share; no share known, the word alone.
            (Status::Complete, Some(1.0), "Complete"),
            (Status::Stopped, None, "Stopped"),
            (Status::Queued, None, "Waiting"),
            (Status::Downloading, None, "Downloading"),
        ];
        for (status, fraction, want) in cases {
            assert_eq!(
                status_line(status, fraction),
                want,
                "{status:?} {fraction:?}"
            );
        }
    }

    #[test]
    fn connections_label_table() {
        let working = [
            ConnStatus::Receiving,
            ConnStatus::Receiving,
            ConnStatus::Connecting,
            ConnStatus::Finished,
        ];
        let cases = [
            // Running: the connections working now (a finished one is not).
            (true, Some(snap(8, &working)), Some("3 connections")),
            (
                true,
                Some(snap(1, &[ConnStatus::Receiving])),
                Some("1 connection"),
            ),
            // Running without engine connections (a video, a torrent): no label.
            (true, Some(snap(1, &[])), None),
            // Stopped with this session's view: its segments.
            (
                false,
                Some(snap(8, &[ConnStatus::Finished])),
                Some("8 connections"),
            ),
            (false, Some(snap(0, &[])), None),
            // After a restart there is no view to count.
            (false, None, None),
            (true, None, None),
        ];
        for (running, snap, want) in cases {
            assert_eq!(
                connections_label(running, snap.as_ref()).as_deref(),
                want,
                "running {running}"
            );
        }
    }

    #[test]
    fn bytes_label_with_and_without_size() {
        assert_eq!(
            bytes_label(60_775_000, Some(92 * MB)).as_deref(),
            Some("57.96 MB of 92.00 MB")
        );
        assert_eq!(
            bytes_label(0, Some(512)).as_deref(),
            Some("0 bytes of 512 bytes")
        );
        assert_eq!(bytes_label(60_775_000, None), None);
    }

    #[test]
    fn selection_shows_empty_one_or_many() {
        let sizes = [(1, Some(10)), (2, None), (3, Some(5))];
        assert_eq!(shown(&[], &sizes), Shown::Empty);
        assert_eq!(shown(&[2], &sizes), Shown::One(2));
        // The one selected download is gone.
        assert_eq!(shown(&[9], &sizes), Shown::Empty);
        // Several: their count, the sum of the sizes known (none for 2, 9 is gone).
        assert_eq!(
            shown(&[1, 2, 3, 9], &sizes),
            Shown::Many {
                count: 4,
                total: 15
            }
        );
    }

    #[test]
    fn the_address_never_shows_its_password() {
        let url = url::Url::parse("ftp://user:s3cret@example.org/a.zip").unwrap();
        let text = address_text(&url);
        assert!(!text.contains("s3cret"), "{text}");
        assert!(text.contains("ftp://user@example.org/a.zip"), "{text}");
        // A magnet link (no host) is left as it is.
        let magnet = url::Url::parse("magnet:?xt=urn:btih:abc").unwrap();
        assert!(address_text(&magnet).contains("magnet:?xt=urn:btih:abc"));
    }

    #[test]
    fn rows_come_in_order_and_empty_ones_are_left_out() {
        let mut it = item("https://user:s3cret@example.org/a.zip", Status::Stopped);
        it.size = Some(100 * MB);
        it.downloaded = 63 * MB;
        it.resumable = Some(true);
        it.last_try = Some("Oct 28 21:44:12 2026".into());
        // "Use authorization"'s login is never shown.
        it.login = Some(("someone".into(), "hunter2".into()));
        let one = one_download(&it, None, Some("Main download queue"));
        let labels: Vec<&str> = one.rows.iter().map(|(l, _)| *l).collect();
        assert_eq!(
            labels,
            [
                "Status",
                "Can resume",
                "Save to",
                "Address",
                "Queue",
                "Last try date"
            ]
        );
        let value = |label: &str| {
            one.rows
                .iter()
                .find(|(l, _)| *l == label)
                .map(|(_, v)| v.clone())
                .unwrap()
        };
        assert_eq!(value("Status"), "Stopped");
        assert_eq!(value("Can resume"), "Yes");
        assert!(value("Save to").contains(r"D:\Downloads\Compressed"));
        assert_eq!(value("Queue"), "Main download queue");
        for (_, v) in &one.rows {
            assert!(!v.contains("s3cret") && !v.contains("hunter2"), "{v}");
        }
        assert_eq!(one.status_line, "Stopped, 63.00%");
        assert_eq!(one.bytes.as_deref(), Some("63.00 MB of 100.00 MB"));
        assert_eq!(one.icon_ext, "zip");
        assert_eq!(one.kind, StatusKind::Stopped);
        assert_eq!(one.primary, Some(Primary::Resume));
        assert!(one.can_show_progress);
        // No view of the engine's: the cells from 0..downloaded.
        assert_eq!(one.cells[..5], [1.0; 5]);
        assert_eq!(one.cells[7], 0.0);
        assert_eq!(one.connections, None);
    }

    #[test]
    fn a_running_download_shows_its_rate_and_time_left_and_stop() {
        let mut it = item("https://example.org/a.zip", Status::Downloading);
        it.size = Some(100 * MB);
        it.downloaded = 50 * MB;
        let one = one_download(&it, Some(MB as f64), None);
        let labels: Vec<&str> = one.rows.iter().map(|(l, _)| *l).collect();
        assert_eq!(
            labels,
            ["Status", "Transfer rate", "Time left", "Save to", "Address"]
        );
        assert_eq!(one.rows[1].1, model::rate(MB as f64));
        assert_eq!(one.rows[2].1, model::time(50.0));
        assert_eq!(one.primary, Some(Primary::Stop));
        // Running with no data coming yet: no time left to say.
        let one = one_download(&it, Some(0.0), None);
        assert!(one.rows.iter().all(|(l, _)| *l != "Time left"));
    }

    #[test]
    fn a_finished_download_has_no_primary_and_no_progress_window() {
        let mut it = item("https://example.org/a.zip", Status::Complete);
        it.size = Some(10);
        it.downloaded = 10;
        let one = one_download(&it, None, None);
        assert_eq!(one.status_line, "Complete");
        assert_eq!(one.primary, None);
        assert!(!one.can_show_progress);
        assert_eq!(one.cells, [1.0; 8]);
    }

    #[test]
    fn done_ranges_read_the_snapshot_else_what_has_come() {
        let mut it = item("https://example.org/a.zip", Status::Stopped);
        it.downloaded = 42;
        assert_eq!(done_ranges(&it), [(0, 42)]);
        it.snap = Some(snap(2, &[]));
        assert_eq!(done_ranges(&it), [(0, 50), (100, 150)]);
        it.snap = Some(snap(0, &[]));
        assert_eq!(done_ranges(&it), [(0, 42)]);
    }

    #[test]
    fn the_address_and_save_to_are_cut_in_the_middle() {
        assert!(cuts_in_middle("Address"));
        assert!(cuts_in_middle("Save to"));
        assert!(!cuts_in_middle("Status"));
    }

    /// A connection's state from a number: the first three work (connecting, receiving,
    /// waiting to retry), the others do not.
    fn conn_status(k: u8) -> ConnStatus {
        use mdm_engine::download::Error;
        match k % 6 {
            0 => ConnStatus::Connecting,
            1 => ConnStatus::Receiving,
            2 => ConnStatus::Retrying(Error::BotCheck),
            3 => ConnStatus::Finished,
            4 => ConnStatus::Failed(Error::BotCheck),
            _ => ConnStatus::Retired {
                host: "example.org".into(),
                cap: 2,
            },
        }
    }

    const STATUSES: [Status; 5] = [
        Status::Queued,
        Status::Downloading,
        Status::Stopped,
        Status::Complete,
        Status::Error,
    ];

    /// A live rate: None (not running), at most 1 byte/s (no time left to say) or more.
    fn live_rate() -> impl proptest::strategy::Strategy<Value = Option<f64>> {
        use proptest::prelude::*;
        prop_oneof![
            Just(None),
            Just(Some(0.0)),
            (0.0f64..=1.0).prop_map(Some),
            (1.0f64..1e9).prop_map(Some),
        ]
    }

    proptest::proptest! {
        #![proptest_config(proptest::prelude::ProptestConfig::with_cases(256))]

        /// Feature: paste-bar-details-pane, Property 11: Details selection. Nothing selected is
        /// `Empty`; one is that download while it is there, else `Empty`; several are their
        /// count and the sum of their known sizes.
        /// **Validates: Requirements 14.1, 14.2, 14.3**
        #[test]
        fn details_selection_kind(
            there in proptest::collection::btree_map(
                0u64..24,
                proptest::option::of(0u64..1 << 40),
                0..12,
            ),
            picked in proptest::collection::btree_set(0u64..24, 0..8),
        ) {
            let ids: Vec<u64> = picked.into_iter().collect();
            let sizes: Vec<(u64, Option<u64>)> = there.iter().map(|(&i, &s)| (i, s)).collect();
            let want = match ids.as_slice() {
                [] => Shown::Empty,
                [id] if there.contains_key(id) => Shown::One(*id),
                [_] => Shown::Empty,
                _ => Shown::Many {
                    count: ids.len(),
                    total: ids.iter().filter_map(|i| there.get(i).copied().flatten()).sum(),
                },
            };
            proptest::prop_assert_eq!(shown(&ids, &sizes), want);
        }

        /// Feature: paste-bar-details-pane, Property 11: Details selection. One download's rows
        /// keep the fixed order with no empty value, each conditional row is there iff its
        /// condition holds, no value holds the address's password, and the connections label
        /// is there iff it runs with a working connection or, stopped, its snapshot has a
        /// segment (D7).
        /// **Validates: Requirements 12.3, 12.4, 12.5, 12.6, 12.7, 12.8, 12.9, 13.4, 13.5, 13.6**
        #[test]
        fn details_rows_follow_their_conditions(
            id in 0u64..1000,
            status in proptest::sample::select(STATUSES.to_vec()),
            size in proptest::option::of(0u64..1 << 40),
            downloaded in 0u64..1 << 40,
            rate in live_rate(),
            queue in proptest::option::of("[A-Z][a-z]{0,10}( [a-z]{1,8}){0,2}"),
            scheme in proptest::sample::select(vec!["http", "https", "ftp"]),
            user in proptest::option::of("[a-z]{1,8}"),
            password in proptest::option::of("Pw9[A-Za-z0-9]{4,10}"),
            host in "[a-z]{3,10}\\.(org|com)",
            file in "[a-z]{1,8}\\.(zip|iso|mp4)",
            folder in "[A-Za-z]{1,10}",
            last_try in proptest::option::of(
                "(Jan|Feb|Oct) (0[1-9]|1[0-9]|2[0-8]) ([01][0-9]|2[0-3]):[0-5][0-9]:[0-5][0-9] 20[0-9]{2}",
            ),
            resumable in proptest::option::of(proptest::prelude::any::<bool>()),
            snapshot in proptest::option::of((
                0u64..9,
                proptest::collection::vec(0u8..6, 0..6),
            )),
        ) {
            use proptest::{prop_assert, prop_assert_eq};
            let auth = match (&user, &password) {
                (None, None) => String::new(),
                (u, p) => format!(
                    "{}{}@",
                    u.as_deref().unwrap_or_default(),
                    p.as_deref().map(|p| format!(":{p}")).unwrap_or_default()
                ),
            };
            let url: url::Url = format!("{scheme}://{auth}{host}/{file}").parse().unwrap();
            let dest = std::path::PathBuf::from(format!(r"D:\Downloads\{folder}\{file}"));
            let mut it = Item::new(id, url, dest, Category::Compressed);
            it.status = status;
            it.size = size;
            it.downloaded = downloaded;
            it.resumable = resumable;
            it.last_try = last_try.clone();
            it.snap = snapshot.as_ref().map(|(segments, conns)| {
                let conns: Vec<ConnStatus> = conns.iter().map(|&k| conn_status(k)).collect();
                snap(*segments, &conns)
            });
            let one = one_download(&it, rate, queue.as_deref());
            prop_assert_eq!(one.id, id);

            // A subsequence of the fixed order, no value empty.
            let at: Vec<usize> = one
                .rows
                .iter()
                .map(|(l, _)| ROWS.iter().position(|r| r == l).unwrap())
                .collect();
            prop_assert!(at.windows(2).all(|w| w[0] < w[1]), "{:?}", one.rows);
            for (label, v) in &one.rows {
                prop_assert!(!v.trim().is_empty(), "{label} is empty");
            }

            let value = |label: &str| {
                one.rows.iter().find(|(l, _)| *l == label).map(|(_, v)| v.as_str())
            };
            let running = rate.is_some();
            prop_assert_eq!(value("Status"), Some(status_word(status)));
            prop_assert_eq!(value("Transfer rate").is_some(), running);
            prop_assert_eq!(
                value("Time left").is_some(),
                rate.is_some_and(|r| r > 1.0) && status == Status::Downloading && size.is_some()
            );
            prop_assert_eq!(
                value("Can resume"),
                resumable.map(|r| if r { "Yes" } else { "No" })
            );
            prop_assert!(value("Save to").is_some_and(|v| v.contains(folder.as_str())));
            let address = value("Address");
            prop_assert!(address.is_some_and(|v| v.contains(host.as_str())), "{address:?}");
            prop_assert_eq!(value("Queue").is_some(), queue.is_some());
            prop_assert_eq!(value("Last try date").is_some(), last_try.is_some());
            if let Some(p) = &password {
                for (label, v) in &one.rows {
                    prop_assert!(!v.contains(p.as_str()), "{label}: {v}");
                }
            }

            // The connections label (D7).
            let count = snapshot.as_ref().and_then(|(segments, conns)| {
                let n = if running {
                    conns.iter().filter(|&&k| k % 6 < 3).count() as u64
                } else {
                    *segments
                };
                (n >= 1).then_some(n)
            });
            prop_assert_eq!(one.connections.is_some(), count.is_some(), "{:?}", one.connections);
            if let (Some(label), Some(n)) = (&one.connections, count) {
                let want = format!("{n} connection");
                prop_assert!(label.starts_with(&want), "{label}");
            }
        }
    }

    /// The pane drawn 276 × 600 at the trailing edge of a 1240-wide window: what it returned
    /// over `frames`, one frame for each event list.
    fn pane(view: &DetailsView, frames: Vec<Vec<egui::Event>>) -> Option<DetailsAction> {
        let ctx = egui::Context::default();
        frames.into_iter().fold(None, |action, events| {
            action.or(pane_frame(&ctx, view, events))
        })
    }

    /// One frame of the pane on `ctx`, as [`pane`] draws it: what it returned.
    fn pane_frame(
        ctx: &egui::Context,
        view: &DetailsView,
        events: Vec<egui::Event>,
    ) -> Option<DetailsAction> {
        let rc = Rect::from_min_size(pos2(964.0, 58.0), vec2(276.0, 600.0));
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1240.0, 700.0))),
            events,
            ..Default::default()
        };
        let mut action = None;
        let mut out = ctx.run_ui(input, |ui| {
            let mut icons = crate::chrome::ShellIcons;
            action = details_pane(ui, rc, view, &mut icons);
        });
        out.textures_delta.clear();
        action
    }

    /// A pointer click on Stop (06 audit): it asks for Stop and leaves no widget focused, so
    /// once the download has stopped and Resume is in Stop's place (the same button to egui),
    /// Enter does not press Resume: it is the list's.
    #[test]
    fn a_click_on_stop_leaves_no_focus_and_enter_does_not_resume() {
        let _fonts = crate::theme::font_tests();
        let mut it = item("https://example.org/a.zip", Status::Downloading);
        it.size = Some(92 * MB);
        it.downloaded = 58 * MB;
        let running = DetailsView::One(Box::new(one_download(&it, Some(1e6), None)));
        it.status = Status::Stopped;
        let stopped = one_download(&it, None, None);
        assert_eq!(stopped.primary, Some(Primary::Resume));
        let stopped = DetailsView::One(Box::new(stopped));
        let ctx = egui::Context::default();
        let action = click_primary()
            .into_iter()
            .fold(None, |a, events| a.or(pane_frame(&ctx, &running, events)));
        assert_eq!(action, Some(DetailsAction::Stop));
        assert_eq!(ctx.memory(|m| m.focused()), None, "no widget focused");
        pane_frame(&ctx, &stopped, vec![]);
        let enter = egui::Event::Key {
            key: egui::Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        assert_eq!(pane_frame(&ctx, &stopped, vec![enter]), None, "Enter");
        assert_eq!(ctx.memory(|m| m.focused()), None);
    }

    /// A pointer click on the pane's primary button: over it, pressed, released.
    fn click_primary() -> Vec<Vec<egui::Event>> {
        let rc = Rect::from_min_size(pos2(964.0, 58.0), vec2(276.0, 600.0));
        let at = crate::winui::rect(details_buttons(rc)[0]).center();
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        vec![
            vec![egui::Event::PointerMoved(at)],
            vec![button(true)],
            vec![button(false)],
        ]
    }

    /// Smoke test (task 8.8): every state paints in a 276 × 600 pane, long texts cut, and a
    /// click on the primary button asks for what it shows (nothing for a finished download,
    /// whose primary is greyed).
    #[test]
    fn the_pane_paints_each_state_and_its_primary_button_answers() {
        let _fonts = crate::theme::font_tests();
        assert_eq!(pane(&DetailsView::Empty, click_primary()), None);
        let many = DetailsView::Many {
            count: 3,
            total: 92 * MB,
        };
        assert_eq!(pane(&many, click_primary()), None);
        let long = "https://example.org/a/very/long/path/to/the/archive/with/many/parts/\
                    rust-1.80.0-x86_64-pc-windows-msvc-with-a-long-name.zip";
        let cases = [
            (Status::Downloading, Some(1e6), Some(DetailsAction::Stop)),
            (Status::Stopped, None, Some(DetailsAction::Resume)),
            (Status::Complete, None, None),
        ];
        for (status, rate, want) in cases {
            let mut it = item(long, status);
            it.file_name = "rust-1.80.0-x86_64-pc-windows-msvc-with-a-long-name.zip".into();
            it.size = Some(92 * MB);
            it.downloaded = if status == Status::Complete {
                92 * MB
            } else {
                58 * MB
            };
            it.resumable = Some(true);
            it.snap = Some(snap(8, &vec![ConnStatus::Receiving; 8]));
            let one = one_download(&it, rate, Some("Main download queue"));
            assert_eq!(one.primary.is_some(), want.is_some(), "{status:?}");
            let view = DetailsView::One(Box::new(one));
            assert_eq!(pane(&view, click_primary()), want, "{status:?}");
        }
    }

    /// Plan 12b, E2 and C4: a download that failed for an expired link (or 403 / 410) offers
    /// Refresh download address above the other buttons, and a click on it asks for it; other
    /// failures don't. Open folder follows the row menu's rule.
    #[test]
    fn a_failed_link_offers_refresh_download_address() {
        let _fonts = crate::theme::font_tests();
        let failed = |failure: mdm_engine::Error| {
            let mut it = item("https://example.org/a.zip", Status::Error);
            let mut s = snap(1, &[ConnStatus::Receiving]);
            s.state = State::Failed;
            s.failure = Some(failure);
            it.snap = Some(s);
            it
        };
        let expired = one_download(&failed(mdm_engine::Error::LinkExpired), None, None);
        assert!(expired.can_refresh_address);
        assert!(!expired.can_open_folder, "unfinished, not a torrent");
        let gone = mdm_engine::Error::Status(reqwest::StatusCode::GONE);
        assert!(one_download(&failed(gone), None, None).can_refresh_address);
        let other = one_download(&failed(mdm_engine::Error::ShortBody), None, None);
        assert!(!other.can_refresh_address);
        let done = one_download(
            &item("https://example.org/a.zip", Status::Complete),
            None,
            None,
        );
        assert!(done.can_open_folder && !done.can_refresh_address);

        let rc = Rect::from_min_size(pos2(964.0, 58.0), vec2(276.0, 600.0));
        let [first, _, third] = details_buttons(rc);
        let refresh = Rect::from_min_size(
            pos2(third.left(), first.top() - PANE_BUTTON_GAP - PANE_BUTTON_H),
            third.size(),
        );
        let at = crate::winui::rect(refresh).center();
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let click = vec![
            vec![egui::Event::PointerMoved(at)],
            vec![button(true)],
            vec![button(false)],
        ];
        let view = DetailsView::One(Box::new(expired));
        assert_eq!(pane(&view, click), Some(DetailsAction::RefreshAddress));
    }

    /// A short pane, 276 × 150 (09r1): its three buttons fit inside it, and everything it
    /// paints for a running download with a long name and every row is clipped to it (the
    /// content above the buttons, the rest at the pane's edges).
    #[test]
    fn a_short_pane_paints_nothing_outside_itself() {
        let _fonts = crate::theme::font_tests();
        let rc = Rect::from_min_size(pos2(964.0, 550.0), vec2(276.0, 150.0));
        for b in details_buttons(rc) {
            assert!(rc.contains_rect(b), "{b:?}");
        }
        let mut it = item(
            "https://example.org/a/very/long/path/archive.zip",
            Status::Downloading,
        );
        it.file_name = "averyveryverylongfilenamewithoutanybreakpoints0123456789.zip".into();
        it.size = Some(92 * MB);
        it.downloaded = 58 * MB;
        it.resumable = Some(true);
        it.last_try = Some("Oct 28 21:44:12 2026".into());
        it.snap = Some(snap(8, &vec![ConnStatus::Receiving; 8]));
        let view = DetailsView::One(Box::new(one_download(
            &it,
            Some(1e6),
            Some("Main download queue"),
        )));
        let ctx = egui::Context::default();
        for _ in 0..2 {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1240.0, 700.0))),
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| {
                let mut icons = crate::chrome::ShellIcons;
                details_pane(ui, rc, &view, &mut icons);
            });
            out.textures_delta.clear();
            assert!(!out.shapes.is_empty());
            for s in &out.shapes {
                assert!(
                    rc.expand(0.01).contains_rect(s.clip_rect),
                    "painted outside the pane: {:?}",
                    s.clip_rect
                );
            }
        }
    }

    /// What a screen reader finds under the pane's nodes: a text, or a button by its name and
    /// whether it is greyed.
    #[derive(Debug, PartialEq)]
    enum Read {
        Text(String),
        Button(String, bool),
    }

    /// The pane drawn 276 × 600 as in [`pane`], AccessKit on, two frames (the second has every
    /// node the first made): what a screen reader reads inside the one group named "Details",
    /// in its order, through the containers AccessKit leaves out. Every text and button of
    /// the frame is in that group.
    fn details_group(view: &DetailsView) -> Vec<Read> {
        use egui::accesskit::{Node, NodeId, Role};
        use std::collections::HashMap;
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let rc = Rect::from_min_size(pos2(964.0, 58.0), vec2(276.0, 600.0));
        let mut nodes: HashMap<NodeId, Node> = HashMap::new();
        for _ in 0..2 {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1240.0, 700.0))),
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| {
                let mut icons = crate::chrome::ShellIcons;
                details_pane(ui, rc, view, &mut icons);
            });
            out.textures_delta.clear();
            let update = out
                .platform_output
                .accesskit_update
                .expect("AccessKit is on");
            nodes = update.nodes.into_iter().collect();
        }
        let groups: Vec<&Node> = nodes
            .values()
            .filter(|n| n.role() == Role::Group && n.label() == Some("Details"))
            .collect();
        assert_eq!(groups.len(), 1, "one group named Details");
        fn walk(nodes: &HashMap<NodeId, Node>, node: &Node, out: &mut Vec<Read>) {
            for child in node.children().iter().filter_map(|c| nodes.get(c)) {
                let name = || {
                    child
                        .label()
                        .or(child.value())
                        .unwrap_or_default()
                        .to_owned()
                };
                match child.role() {
                    Role::Label => out.push(Read::Text(name())),
                    Role::Button => out.push(Read::Button(name(), child.is_disabled())),
                    _ => {}
                }
                walk(nodes, child, out);
            }
        }
        let mut reads = Vec::new();
        walk(&nodes, groups[0], &mut reads);
        let outside = nodes
            .values()
            .filter(|n| matches!(n.role(), Role::Label | Role::Button))
            .count();
        assert_eq!(
            outside,
            reads.len(),
            "every text and button is in the group"
        );
        reads
    }

    fn text(s: &str) -> Read {
        Read::Text(s.to_owned())
    }

    /// One stopped download (Requirement 18.1, 18.3): the "Details" group holds its name,
    /// status line, connections then bytes (as drawn from the row's start), then each row's
    /// label read right before its value, whole even where the value is drawn cut; then
    /// Resume, Open folder and Show progress window as buttons by their labels. Running, the
    /// primary is Stop; complete, Resume and Show progress window are greyed and Open folder is
    /// not; unfinished (not a torrent), Open folder is greyed (plan 12b, C4).
    #[test]
    fn the_details_group_reads_each_label_before_its_value_and_the_buttons() {
        let _fonts = crate::theme::font_tests();
        let long = "https://user:secret@example.org/a/very/long/path/to/the/archive/\
                    rust-1.80.0-x86_64-pc-windows-msvc.zip";
        let cases = [
            (Status::Stopped, None, ("Resume", false), false),
            (Status::Downloading, Some(1e6), ("Stop", false), false),
            (Status::Complete, None, ("Resume", true), true),
        ];
        for (status, rate, (primary, primary_greyed), progress_greyed) in cases {
            let mut it = item(long, status);
            it.file_name = "rust-1.80.0-x86_64-pc-windows-msvc.zip".into();
            it.size = Some(92 * MB);
            it.downloaded = 58 * MB;
            it.resumable = Some(true);
            it.last_try = Some("Oct 28 21:44:12 2026".into());
            it.snap = Some(snap(8, &vec![ConnStatus::Receiving; 8]));
            let one = one_download(&it, rate, Some("Main download queue"));
            let mut want = vec![text(&one.file_name), text(&one.status_line)];
            // As drawn from the row's start: the connections, then the bytes.
            want.extend(one.connections.as_deref().map(text));
            want.extend(one.bytes.as_deref().map(text));
            for (label, value) in &one.rows {
                want.extend([text(label), text(value)]);
            }
            want.extend([
                Read::Button(primary.into(), primary_greyed),
                // Plan 12b, C4: the row menu's rule, a folder only once it is finished.
                Read::Button("Open folder".into(), status != Status::Complete),
                Read::Button("Show progress window".into(), progress_greyed),
            ]);
            let labels: Vec<&str> = one.rows.iter().map(|(l, _)| *l).collect();
            for wanted in ["Status", "Can resume", "Save to", "Address", "Queue"] {
                assert!(labels.contains(&wanted), "{status:?}: {labels:?}");
            }
            let reads = details_group(&DetailsView::One(Box::new(one)));
            assert_eq!(reads, want, "{status:?}");
            let secret = reads.iter().any(|r| match r {
                Read::Text(s) | Read::Button(s, _) => s.contains("secret"),
            });
            assert!(!secret, "no password read out");
        }
    }

    /// Nothing selected, or several (Requirement 18.2): the group holds the state's text, the
    /// count and the Total size row, and no button.
    #[test]
    fn the_details_group_reads_the_empty_and_the_many_state() {
        let _fonts = crate::theme::font_tests();
        assert_eq!(
            details_group(&DetailsView::Empty),
            [text("Select a download to see its details")]
        );
        let many = DetailsView::Many {
            count: 3,
            total: 92 * MB,
        };
        let size = crate::i18n::ltr(&model::size(92 * MB));
        assert_eq!(
            details_group(&many),
            [
                text("3 downloads selected"),
                text("Total size"),
                text(&size)
            ]
        );
    }

    /// The toolbar's Stop and Resume for one selected download (`App::paint`): Stop while it
    /// runs (`live.is_some()`), Resume while it can start (`can_start()`, which is false while
    /// it runs). A test item has no live transfer, so "it runs" is the live rate given, as
    /// `App::one_download` passes it.
    fn toolbar_stop_resume(it: &Item, rate: Option<f64>) -> (bool, bool) {
        let running = rate.is_some();
        (running, !running && it.can_start())
    }

    /// The primary the toolbar's rules call for: Stop, else Resume, else none.
    fn wanted_primary(it: &Item, rate: Option<f64>) -> Option<Primary> {
        match toolbar_stop_resume(it, rate) {
            (true, _) => Some(Primary::Stop),
            (false, true) => Some(Primary::Resume),
            (false, false) => None,
        }
    }

    proptest::proptest! {
        #![proptest_config(proptest::prelude::ProptestConfig::with_cases(256))]

        /// Feature: paste-bar-details-pane, Property 12: Primary button. Stop iff it runs and
        /// Resume iff it can start, as the toolbar's Stop and Resume for the same download;
        /// no primary when neither is enabled (finished and not a gallery, or "Downloading"
        /// with no live transfer); "Show progress window" greyed iff it is complete.
        /// **Validates: Requirements 15.1, 15.2, 15.4**
        #[test]
        fn primary_button_matches_the_toolbar(
            status in proptest::sample::select(STATUSES.to_vec()),
            rate in live_rate(),
            gallery in proptest::option::of(proptest::option::of(1u64..100)),
            size in proptest::option::of(0u64..1 << 30),
            downloaded in 0u64..1 << 30,
        ) {
            use proptest::prop_assert_eq;
            let mut it = item("https://example.org/a.zip", status);
            it.gallery = gallery.map(|limit| model::GallerySpec { limit });
            it.size = size;
            it.downloaded = downloaded;
            let one = one_download(&it, rate, None);
            let (stop, resume) = toolbar_stop_resume(&it, rate);
            prop_assert_eq!(one.primary == Some(Primary::Stop), stop);
            prop_assert_eq!(one.primary == Some(Primary::Resume), resume);
            prop_assert_eq!(one.primary.is_none(), !stop && !resume);
            if rate.is_none() {
                prop_assert_eq!(one.primary == Some(Primary::Resume), it.can_start());
            }
            prop_assert_eq!(one.can_show_progress, status != Status::Complete);
        }

        /// Feature: paste-bar-details-pane, Property 12: Primary button. The same download
        /// rebuilt after its status changes shows the new status word and the matching
        /// primary; Stop then Resume swap the button each time.
        /// **Validates: Requirements 15.1, 15.2, 15.4, 16.3**
        #[test]
        fn primary_button_follows_a_status_change(
            before in (proptest::sample::select(STATUSES.to_vec()), live_rate()),
            after in (proptest::sample::select(STATUSES.to_vec()), live_rate()),
            running_rate in 0.0f64..1e9,
        ) {
            use proptest::prop_assert_eq;
            let mut it = item("https://example.org/a.zip", before.0);
            let one = one_download(&it, before.1, None);
            prop_assert_eq!(one.primary, wanted_primary(&it, before.1));
            it.status = after.0;
            let again = one_download(&it, after.1, None);
            prop_assert_eq!(again.primary, wanted_primary(&it, after.1));
            prop_assert_eq!(again.rows[0].0, "Status");
            prop_assert_eq!(again.rows[0].1.as_str(), status_word(after.0));
            prop_assert_eq!(again.can_show_progress, after.0 != Status::Complete);

            // Running, then Stop (it ends Stopped), then Resume (it runs again).
            it.status = Status::Downloading;
            let running = one_download(&it, Some(running_rate), None);
            prop_assert_eq!(running.primary, Some(Primary::Stop));
            it.status = Status::Stopped;
            let stopped = one_download(&it, None, None);
            prop_assert_eq!(stopped.primary, Some(Primary::Resume));
            prop_assert_eq!(stopped.rows[0].1.as_str(), status_word(Status::Stopped));
            it.status = Status::Downloading;
            let resumed = one_download(&it, Some(running_rate), None);
            prop_assert_eq!(resumed.primary, Some(Primary::Stop));
            prop_assert_eq!(resumed.rows[0].1.as_str(), status_word(Status::Downloading));
        }
    }
}
