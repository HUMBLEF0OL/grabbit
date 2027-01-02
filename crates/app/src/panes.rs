//! The paste bar under the toolbar (Graphite phase 06), which adds a download from an address
//! as Add URL's OK does, and the main window's Tab stops. `app.rs` and `chrome.rs` are large, so
//! they get a module of their own.
//!
//! - [`PasteBar`]: the paste bar's state, kept by `App` across frames.
//! - [`PasteEvent`]: what the paste bar reports to `App` in a frame.
//! - [`paste_field_id`]: the address field's egui id (Tab rotation, the typing gate, tests).
//! - [`paste_bar`]: the band's painter; [`paste_geometry`]: where its parts go in a width.
//! - [`submit`]: what a submit does to the field, and the address it hands on.
//! - [`ctrl_v`]: whether this frame's Ctrl+V is the paste bar's, and its text.
//! - [`Stop`], [`next_stop`], [`current_stop`], [`tab_keys`]: the main window's Tab rotation
//!   and F6 between the paste bar, the list pane's stops, the dock, the title bar and the toolbar.

use egui::{Pos2, Rect, Ui, pos2, vec2};

use crate::chrome::Layout;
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
    /// The details dock, while it is open: its controls are Tab stops of their own (egui's
    /// order), entered at the first one.
    Dock,
    /// The title bar's menus (F6 only, not in the Tab order; arrows move).
    Title,
    /// The toolbar (F6 only, not in the Tab order; arrows move).
    Toolbar,
}

/// The stops in Tab order.
pub const ORDER: [Stop; 8] = [
    Stop::Paste,
    Stop::Header,
    Stop::Type,
    Stop::Display,
    Stop::Sort,
    Stop::List,
    Stop::Bar,
    Stop::Dock,
];

/// The parts that come and go: the paste bar, the selection bar, the dock.
pub type Parts = (bool, bool, bool);

/// Is `s` shown: the paste field with the paste bar (`paste`), the selection bar while it is
/// (`bar`), the dock while it is open (`dock`), the list pane's own stops always.
fn stop_shown(s: Stop, (paste, bar, dock): Parts) -> bool {
    match s {
        Stop::Paste => paste,
        Stop::Bar => bar,
        Stop::Dock => dock,
        _ => true,
    }
}

/// The next Tab stop from `from` (`back`: Shift+Tab) among the shown ones, in [`ORDER`] round;
/// a hidden stop is skipped. The title bar and the toolbar are above them all: Tab goes on to
/// the first, Shift+Tab to the last.
pub fn next_stop(from: Stop, back: bool, parts: Parts) -> Option<Stop> {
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
        .find(|s| stop_shown(*s, parts))
}

/// F6's parts, round: the toolbar, the paste bar, the list pane's header (its view tabs), the
/// list, the selection bar, the dock, the title bar; a part that isn't shown is
/// skipped.
pub const REGIONS: [Stop; 7] = [
    Stop::Toolbar,
    Stop::Paste,
    Stop::Header,
    Stop::List,
    Stop::Bar,
    Stop::Dock,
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
pub fn next_region(from: Stop, back: bool, parts: Parts) -> Stop {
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
        .find(|s| stop_shown(*s, parts))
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
    /// The details dock is shown, one of its controls has egui's focus, and its first and last
    /// controls, from its last frame drawn: Tab past them leaves it.
    pub dock: bool,
    pub in_dock: bool,
    pub dock_ends: Option<(egui::Id, egui::Id)>,
}

impl TabState {
    fn parts(&self) -> Parts {
        (self.paste, self.bar, self.dock)
    }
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
            dock: false,
            in_dock: false,
            dock_ends: None,
        }
    }
}

/// The stop that has the keys now: the paste field when it has egui's focus (the bar shown),
/// the dock while one of its controls has it, else the list pane's stop that has them (the list
/// when that one isn't shown).
pub fn current_stop(ctx: &egui::Context, s: &TabState) -> Stop {
    if s.paste && ctx.memory(|m| m.has_focus(paste_field_id())) {
        Stop::Paste
    } else if s.in_dock {
        Stop::Dock
    } else if matches!(s.stop, Stop::Paste | Stop::Dock) || !stop_shown(s.stop, s.parts()) {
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
/// - One of the dock's controls has egui's focus: Tab is egui's between them, and goes on to the
///   next stop past the last one (Shift+Tab to the one before, past the first); F6 leaves it.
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
    let docked = s.in_dock && !s.menu_open && !s.filter_open;
    if focused.is_some_and(|id| id != field) && !find && !docked {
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
    // Between the dock's controls Tab is egui's.
    let at_end = |last: bool| {
        !docked
            || s.dock_ends
                .is_none_or(|(a, b)| focused == Some(if last { b } else { a }))
    };
    let (may_back, may_fwd) = (!find && at_end(false), !find && at_end(true));
    let (tab, back, f6, f6_back) = ctx.input_mut(|i| {
        // Shift first: the plain pattern (no modifiers) matches Shift too.
        let shift = i.modifiers.shift;
        let back = may_back && i.consume_key(egui::Modifiers::SHIFT, egui::Key::Tab);
        let fwd = may_fwd && !shift && i.consume_key(egui::Modifiers::NONE, egui::Key::Tab);
        let f6_back = i.consume_key(egui::Modifiers::SHIFT, egui::Key::F6);
        let f6 = i.consume_key(egui::Modifiers::NONE, egui::Key::F6);
        (fwd || back, back, f6 || f6_back, f6_back)
    });
    let to = if f6 {
        let from = if find { Stop::Title } else { from };
        next_region(from, f6_back, s.parts())
    } else if tab {
        next_stop(from, back, s.parts())?
    } else {
        return None;
    };
    cancel();
    if find {
        ctx.memory_mut(|m| m.surrender_focus(crate::find::field_id()));
    }
    if docked && let Some(id) = focused {
        ctx.memory_mut(|m| m.surrender_focus(id));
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
/// order runs on to the controls drawn before or after the box (the paste bar's, the dock's
/// controls). The key is consumed and the focus given; the caller cancels egui's own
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

/// The address without its password (a user name stays), as Copy address copies it (plan 12b,
/// B4).
pub fn without_password(url: &url::Url) -> url::Url {
    let mut shown = url.clone();
    // An address without a host (a magnet link) has no password to take out.
    let _ = shown.set_password(None);
    shown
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
        let layout = Layout::GRAPHITE.with_panes(true);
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
        let round = |paste, bar, dock, back| {
            let mut at = List;
            let mut seen = vec![at];
            loop {
                at = next_stop(at, back, (paste, bar, dock)).expect("a stop to go to");
                if at == List {
                    break;
                }
                seen.push(at);
            }
            seen
        };
        assert_eq!(
            round(true, true, true, false),
            [List, Bar, Dock, Paste, Header, Type, Display, Sort]
        );
        assert_eq!(
            round(true, true, true, true),
            [List, Sort, Display, Type, Header, Paste, Dock, Bar]
        );
        assert_eq!(
            round(false, false, false, false),
            [List, Header, Type, Display, Sort]
        );
        // There and back again, from every shown stop.
        for n in 0..8 {
            let parts = (n & 1 != 0, n & 2 != 0, n & 4 != 0);
            for from in ORDER.into_iter().filter(|s| stop_shown(*s, parts)) {
                for back in [false, true] {
                    let to = next_stop(from, back, parts).unwrap();
                    assert!(stop_shown(to, parts));
                    assert_eq!(next_stop(to, !back, parts), Some(from));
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
        assert_eq!(next_region(Paste, false, (true, true, false)), Header);
        assert_eq!(next_region(Header, false, (true, true, false)), List);
        assert_eq!(next_region(Sort, false, (true, true, false)), List);
        assert_eq!(next_region(List, false, (true, true, false)), Bar);
        assert_eq!(next_region(Bar, false, (true, true, false)), Title);
        assert_eq!(next_region(Title, false, (true, true, false)), Toolbar);
        assert_eq!(next_region(Toolbar, false, (true, true, false)), Paste);
        assert_eq!(next_region(List, false, (false, false, false)), Title);
        assert_eq!(next_region(Toolbar, false, (false, false, false)), Header);
        assert_eq!(next_region(Header, true, (false, false, false)), Toolbar);
        assert_eq!(next_region(Toolbar, true, (false, false, false)), Title);
        for above in [Title, Toolbar] {
            assert_eq!(next_stop(above, false, (true, true, false)), Some(Paste));
            assert_eq!(next_stop(above, false, (false, false, false)), Some(Header));
            assert_eq!(next_stop(above, true, (true, true, false)), Some(Bar));
            assert_eq!(next_stop(above, true, (true, false, false)), Some(List));
        }
        assert_eq!(next_region(Type, true, (true, false, false)), Paste);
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
        /// A button drawn after the list, as the dock's are.
        after: Option<egui::Id>,
    }

    fn filter_id() -> egui::Id {
        egui::Id::unique("test-filter-box")
    }

    /// One frame of the window: the Tab rotation before any widget (when `rotate`, as
    /// `App::tab_keys` gives a list pane stop the keys), the band while shown, then the
    /// filter box's text box and Close while open (their ids kept as the list keeps them), then
    /// a button as the dock's. Where Tab moved the keys.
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
        let layout = Layout::GRAPHITE.with_panes(true);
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
                winui::icon_label_button(ui, rc, "gx-external", open_label, ButtonKind::Normal);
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
    /// shown or not and a button of the dock drawn after the box: Tab past its last control
    /// (Close) reaches its first again, Shift+Tab before its first reaches Close (as on `dev`),
    /// and with nothing focused Tab enters it at its first control and Shift+Tab at Close. No
    /// stop moves, and neither the paste field, the Download button nor the dock's button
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
}
