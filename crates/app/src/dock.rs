//! The details dock's painter (plan 14c), a child module of progress_view.rs: the download
//! chosen in the list, at the bottom of its pane. It draws one [`Progress`] with that module's
//! painters at their own widths: the header (the name, its command, Close details), the
//! reading, the strip, the reason and the speed graph at the left, and at the right the tabs
//! (Info, Connections, a torrent's Files, Peers and Trackers). The app holds the `Progress` and
//! runs what the dock asks for (app.rs).

use super::*;
use crate::views::{MainFile, RowCmd, State};

/// The header's height, its top rule included.
pub const HEADER_H: f32 = 44.0;
/// The body's width: the left part, then the right one from the right column's place.
const BODY_W: f32 = RIGHT_X + LEFT_W + EDGE;
/// The most of the list pane's height the dock takes.
const SHARE: f32 = 0.62;
/// The body's left part starts this much above the left block's origin: its name is the
/// header's.
const LIFT: f32 = 36.0;
/// Where the left part's rows end, under two lines of a message, and where the graph starts.
const MESSAGE_END: f32 = DETAIL_BASE - LIFT + 2.0 + MESSAGE_LINE + 4.0 + 8.0;
// Without a reading (board 9) the reason and the advice, two lines each, end above it too.
const _: () = assert!(
    DETAIL_BASE - LIFT - NO_READING_LIFT + 2.0 + 3.0 * MESSAGE_LINE + 4.0 + 8.0 <= MESSAGE_END
);
const GRAPH_Y: f32 = MESSAGE_END + GAP;
const GRAPH_END: f32 = GRAPH_Y + HEAD + GAP + GRAPH_H;
/// The tables' rows shown at once.
const ROWS: usize = 4;
/// Where a tab's content starts, under the tabs; where Info's does without them.
const TAB_Y: f32 = TOP + HEAD;
/// The header's arrow button.
const MORE_W: f32 = 28.0;

/// The right part's tabs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Info,
    Connections,
    Files,
    Peers,
    Trackers,
}

impl Tab {
    /// By its name in `/show dock:<state>:<tab>`.
    pub fn named(name: &str) -> Option<Tab> {
        Some(match name {
            "info" => Tab::Info,
            "connections" => Tab::Connections,
            "files" => Tab::Files,
            "peers" => Tab::Peers,
            "trackers" => Tab::Trackers,
            _ => return None,
        })
    }

    fn label(self) -> &'static str {
        match self {
            // i18n: tab title in a download's details: where it is saved, where it comes from, its limit
            Tab::Info => crate::i18n::mark("Info"),
            Tab::Connections => crate::i18n::mark("Connections"),
            Tab::Files => crate::i18n::mark("Files"),
            Tab::Peers => crate::i18n::mark("Peers"),
            Tab::Trackers => crate::i18n::mark("Trackers"),
        }
    }

    fn torrent(self) -> Option<TTab> {
        match self {
            Tab::Files => Some(TTab::Files),
            Tab::Peers => Some(TTab::Peers),
            Tab::Trackers => Some(TTab::Trackers),
            Tab::Info | Tab::Connections => None,
        }
    }
}

/// The tabs of a download of `kind` in `state`: Info first, Connections for a running file,
/// Files, Peers and Trackers for a torrent in every state.
pub fn tab_set(kind: Kind, state: State) -> &'static [Tab] {
    match kind {
        Kind::Torrent => &[Tab::Info, Tab::Files, Tab::Peers, Tab::Trackers],
        Kind::File if state == State::Downloading => &[Tab::Info, Tab::Connections],
        Kind::File | Kind::Video => &[Tab::Info],
    }
}

/// The tab shown for the `chosen` one: Info where it doesn't exist (the choice stays).
pub fn shown_tab(chosen: Tab, set: &[Tab]) -> Tab {
    if set.contains(&chosen) {
        chosen
    } else {
        Tab::Info
    }
}

/// Info's rows for a download of `kind` in `state` (plan 14's Info rows).
fn info_rows(kind: Kind, state: State) -> Vec<Fact> {
    const LIMIT: [Fact; 3] = [Fact::Limit, Fact::Remember, Fact::Note];
    const WHEN: [Fact; 2] = [Fact::WhenDone, Fact::Force];
    let mut v = vec![Fact::Saved];
    if kind == Kind::Torrent {
        v.push(Fact::Source);
        match state {
            State::Sharing => v.extend([Fact::Peers, Fact::Sent, Fact::UpLimit]),
            State::Complete => v.push(Fact::Sent),
            _ => {
                v.extend([Fact::Peers, Fact::Sent, Fact::Pieces]);
                v.extend(LIMIT);
                v.extend(WHEN);
            }
        }
        return v;
    }
    let file = kind == Kind::File;
    match state {
        State::Downloading | State::Checking | State::Stopped => {
            if file {
                v.extend([Fact::Server, Fact::CanResume, Fact::Source]);
            } else {
                v.extend([Fact::Source, Fact::Format, Fact::By]);
            }
            v.extend(LIMIT);
            v.extend(WHEN);
        }
        State::Error | State::ExpiredLink | State::WebPage => {
            if file {
                v.extend([Fact::Server, Fact::CanResume]);
            }
            v.push(Fact::Source);
            v.extend(WHEN);
        }
        State::Waiting => {
            v.push(Fact::Source);
            v.extend(WHEN);
        }
        State::Complete | State::Sharing => {
            if file {
                v.push(Fact::Server);
            }
            v.push(Fact::Source);
        }
    }
    v
}

/// A button of the header.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    /// The state's primary command, or a finished download's greyed Open beside it.
    Cmd(RowCmd),
    /// "More ways to open": the Open menu, under its arrow.
    More,
    /// "Open file": the same menu, of a folder without a main file.
    OpenFile,
}

/// The header's buttons after the name, the primary first, each enabled or not: the state's
/// command; a finished download's Open with its menu beside it, Open folder first where it has
/// no main file (`files`: some to list) or its file is gone.
pub fn buttons(state: State, main: Option<&MainFile>, files: bool) -> Vec<(Button, bool)> {
    let primary = crate::views::primary(state, main);
    let mut v = vec![(Button::Cmd(primary), true)];
    if state == State::Complete {
        match main {
            None | Some(MainFile::Main) => v.push((Button::More, true)),
            Some(MainFile::FolderOnly) => v.push((Button::OpenFile, files)),
            Some(MainFile::Gone(_) | MainFile::FolderGone(_)) => {
                v.push((Button::Cmd(RowCmd::Open), false));
                v.push((Button::More, false));
            }
        }
    }
    v
}

/// What the dock draws besides its `Progress`.
pub struct Input<'a> {
    pub item: &'a Item,
    pub state: State,
    /// A finished download's look (the app's main-file cache) and its files.
    pub main: Option<&'a MainFile>,
    pub opens: Option<&'a crate::dialogs::Opens>,
    /// Said under a finished download's strip: why its file can't open, its notices.
    pub lines: &'a [String],
    /// Its primary command can run now (Stop sharing: not while the session works on it).
    pub enabled: bool,
    /// The right part's tab chosen.
    pub tab: Tab,
    /// Give the primary command the keys (Enter on its row), or the header's first control (F6,
    /// Tab).
    pub focus: Option<Focus>,
    /// Its Open menu is open.
    pub menu_open: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Focus {
    Primary,
    First,
    /// The last control (Shift+Tab into the dock): as drawn last.
    Last(egui::Id),
}

/// What the dock asks for this frame, and where its parts are.
pub struct Output {
    /// What its controls ask for (limits, a torrent's commands, the row buttons).
    pub action: Action,
    /// The header's command pressed.
    pub command: Option<RowCmd>,
    /// The Open menu's opener pressed: where it is on screen.
    pub menu: Option<Rect>,
    /// The name is being dragged out.
    pub drag: bool,
    /// Close details was pressed.
    pub close: bool,
    /// The right part's tab chosen now.
    pub tab: Tab,
    /// The primary command's place on screen (Stop's question goes there).
    pub primary: Rect,
}

/// The body's height for a download of `kind` in `state` (`lines`: how many lines each of a
/// finished one's messages takes): the taller of its left part and of its tallest tab, so a
/// change of tab doesn't move the list.
fn body_height(kind: Kind, state: State, graph: bool, lines: &[usize]) -> f32 {
    let said: f32 = lines.iter().map(|n| *n as f32 * DONE_LINE + GAP).sum();
    let left = if graph {
        GRAPH_END
    } else {
        MESSAGE_END.max(DETAIL_BASE - LIFT + GAP + said)
    };
    let set = tab_set(kind, state);
    let table = TITLES_H + ROWS as f32 * ROW_H;
    let right = set
        .iter()
        .map(|tab| match tab {
            Tab::Info => rows_end(&info_rows(kind, state), info_top(set)),
            Tab::Connections => TAB_Y + GAP + HEAD + table,
            Tab::Files | Tab::Peers | Tab::Trackers => TAB_Y + table + COMMANDS_H,
        })
        .fold(0.0, f32::max);
    left.max(right) + 16.0
}

/// Where Info's rows start: under the tabs, or at the top without them.
fn info_top(set: &[Tab]) -> f32 {
    if set.len() > 1 {
        TAB_Y + 12.0
    } else {
        TOP + 4.0
    }
}

/// The speed graph shows: a file or a video that runs.
fn has_graph(kind: Kind, state: State) -> bool {
    kind != Kind::Torrent && state == State::Downloading
}

/// The dock's height in a list pane `pane` high: as its content needs, at most 62 % of the pane
/// (the rest scrolls).
pub fn height(ctx: &egui::Context, item: &Item, state: State, lines: &[String], pane: f32) -> f32 {
    let kind = Kind::of(item);
    let counts = done_line_counts(ctx, lines);
    let whole = HEADER_H + body_height(kind, state, has_graph(kind, state), &counts);
    whole.min((pane * SHARE).floor())
}

/// "<command> <name>": a header button's name for screen readers.
fn named(command: &str, name: &str) -> String {
    crate::i18n::fmt(
        // i18n: a button of a download's details, for screen readers: {command} what it does ("Resume", "More ways to open"), {name} the download
        crate::i18n::t("{command} {name}"),
        &[
            ("command", crate::i18n::t(command)),
            ("name", &crate::i18n::isolate(name)),
        ],
    )
}

/// The dock's region, to egui and screen readers.
pub(crate) fn region_id() -> egui::Id {
    egui::Id::unique("details-dock")
}

fn say_name(resp: &Response, name: String) {
    resp.ctx
        .accesskit_node_builder(resp.id, |n| n.set_label(name));
}

/// The primary's look: filled for what gets the download going or opens it, plain for what
/// stops it (plan 13's filled-button rule).
fn look(cmd: RowCmd, primary: bool, enabled: bool) -> ButtonKind {
    match cmd {
        _ if !enabled => ButtonKind::Disabled,
        RowCmd::Stop | RowCmd::StopSharing => ButtonKind::Normal,
        _ if primary => ButtonKind::Accent,
        _ => ButtonKind::Normal,
    }
}

/// The dock in `rc` (English points), at the bottom of the list pane.
pub(crate) fn show(pr: &mut Progress, ui: &mut Ui, rc: Rect, input: &Input) -> Output {
    let p = ui.painter().clone();
    let c = crate::theme::colors();
    p.rect_filled(winui::rect(rc), 0.0, winui::BG());
    winui::solid(
        &p,
        winui::rect(Rect::from_min_size(rc.min, vec2(rc.width(), 1.0))),
        c.menubar_line,
    );
    let item = input.item;
    // A region named for its download; the controls drawn in it come after its name.
    let region = ui.interact(winui::rect(rc), region_id(), Sense::hover());
    winui::expose(
        &region,
        egui::Role::Region,
        &crate::i18n::fmt(
            // i18n: the region at the bottom of the list with the chosen download's details, for screen readers; {name} the download
            crate::i18n::t("Details for {name}"),
            &[("name", &crate::i18n::isolate(&item.file_name))],
        ),
        true,
        None,
    );

    let snap = item.snap.as_ref();
    let ctx = ui.ctx().clone();
    let (bar, drawn) = pr.drawn(&ctx, item, snap);
    let d = item
        .torrent
        .is_some()
        .then(|| pr.torrent_data(item))
        .flatten();
    let shown = shown(pr, item, snap, d.as_ref());
    let ppp = ctx.pixels_per_point();
    if item.live.is_some()
        && let Some(every) = super::super::glide_frame(drawn.rate, item.size, ppp)
    {
        ctx.request_repaint_after(every);
    }

    let mut out = Output {
        action: Action::None,
        command: None,
        menu: None,
        drag: false,
        close: false,
        tab: input.tab,
        primary: Rect::NOTHING,
    };
    {
        // From its trailing end, where its buttons are: they keep the keys as the dock's height
        // or the window's width changes.
        let id = egui::Id::unique("dock-header");
        let _place = winui::Place::enter(id, pos2(rc.right(), rc.top()));
        header_row(ui, &p, rc, input, &shown, &mut out);
    }
    body(
        pr,
        ui,
        rc,
        input,
        &shown,
        (bar, &drawn.segments),
        d.as_ref(),
        &mut out,
    );
    pr.judge_draft(&ctx);
    out.action = pr.or_pending(std::mem::replace(&mut out.action, Action::None));
    out
}

/// The header: the name (a finished download's file is dragged out of it) with the state's word,
/// an error's site, the commands, Close details.
fn header_row(
    ui: &mut Ui,
    p: &egui::Painter,
    rc: Rect,
    input: &Input,
    shown: &StateView,
    out: &mut Output,
) {
    let item = input.item;
    let name = item.file_name.as_str();
    let set = buttons(
        input.state,
        input.main,
        input.opens.is_some_and(|o| !o.largest.is_empty()),
    );
    let width = |b: Button| match b {
        Button::Cmd(c) => winui::icon_label_button_width(p, c.label()),
        Button::More => MORE_W,
        Button::OpenFile => {
            (winui::text_width(p, crate::i18n::t("Open file")) + 28.0 + 18.0).ceil()
        }
    };
    let y = rc.top() + (HEADER_H - BUTTON_H) / 2.0;
    let close_x = rc.right() - 12.0 - ICON_BUTTON;
    let all: f32 = set.iter().map(|(b, _)| width(*b) + GAP).sum();
    let mut x = (close_x - all).max(rc.left() + EDGE);

    // The name, up to the commands.
    let o = pos2(rc.left(), rc.top() + 5.0);
    let room = (x - 16.0 - rc.left() - EDGE).clamp(0.0, LEFT_W);
    let gone = matches!(
        input.main,
        Some(MainFile::Gone(_) | MainFile::FolderGone(_))
    );
    let finished = matches!(input.state, State::Complete | State::Sharing);
    let mut first = None;
    if finished && !gone {
        let folder = input.opens.is_some_and(|o| o.folder);
        let id = egui::Id::unique(("dock-name", item.id));
        let resp = name_row(ui, o, room, (name, folder), id);
        out.drag = resp.drag_started();
        first = Some(resp);
    } else {
        // A finished one's word is its reading.
        let word = shown.word.as_ref().filter(|_| !finished);
        paint_name(ui, p, o, room, name, word);
    }
    // An error's site, where there is room for it.
    if input.state.is_error() && item.torrent.is_none() && item.remote.is_none() {
        let host = crate::i18n::ltr(item.url.host_str().unwrap_or_default());
        let (from, to) = (rc.left() + RIGHT_X, x - 16.0);
        if to - from > 60.0 {
            let base = o.y + NAME_BASE;
            cell(
                ui,
                p,
                face(12.0),
                from,
                base,
                to,
                &host,
                muted(),
                "dock-note",
            );
        }
    }

    // The commands. The primary keeps the keys when it becomes another one (Resume, then Stop)
    // as wide as its label: a button is known by its place.
    let had_keys = ui
        .ctx()
        .data(|d| d.get_temp::<egui::Id>(primary_key()))
        .is_some_and(|id| ui.ctx().memory(|m| m.has_focus(id)));
    for (k, &(button, on)) in set.iter().enumerate() {
        let w = width(button);
        let at = winui::rect(Rect::from_min_size(pos2(x, y), vec2(w, BUTTON_H)));
        x += w + GAP;
        match button {
            Button::Cmd(cmd) => {
                let on = on && (k > 0 || input.enabled);
                let kind = look(cmd, k == 0, on);
                let resp = winui::icon_label_button(ui, at, cmd.icon(), cmd.label(), kind);
                say_name(&resp, named(cmd.label(), name));
                if resp.clicked() && on {
                    out.command = Some(cmd);
                }
                if k == 0 {
                    out.primary = at;
                    let moved = had_keys && !resp.has_focus();
                    if moved || input.focus == Some(Focus::Primary) {
                        resp.request_focus();
                    }
                    ui.ctx().data_mut(|d| d.insert_temp(primary_key(), resp.id));
                    first.get_or_insert(resp);
                }
            }
            Button::More | Button::OpenFile => {
                let kind = if on {
                    ButtonKind::Normal
                } else {
                    ButtonKind::Disabled
                };
                let label = if button == Button::More {
                    ""
                } else {
                    crate::i18n::mark("Open file")
                };
                let resp = winui::button(ui, at, label, kind, false, None);
                let chevron = resp.clone().with_new_rect(Rect::from_min_max(
                    pos2(
                        if winui::rtl() {
                            at.left()
                        } else {
                            at.right() - MORE_W
                        },
                        at.top(),
                    ),
                    pos2(
                        if winui::rtl() {
                            at.left() + MORE_W
                        } else {
                            at.right()
                        },
                        at.bottom(),
                    ),
                ));
                winui::button_chevron(ui, &chevron, kind);
                let command = if button == Button::More {
                    crate::i18n::mark("More ways to open")
                } else {
                    label
                };
                say_name(&resp, named(command, name));
                let open = input.menu_open;
                resp.ctx.accesskit_node_builder(resp.id, |n| {
                    n.set_has_popup(egui::accesskit::HasPopup::Menu);
                    n.set_expanded(open);
                });
                let resp = if button == Button::More {
                    winui::tip(resp, crate::i18n::t(command))
                } else {
                    resp
                };
                // Its menu open: the press closed it, and doesn't open it again.
                if winui::opener_click(ui, resp).clicked() && on {
                    out.menu = Some(at);
                }
            }
        }
    }
    let at = winui::rect(Rect::from_min_size(
        pos2(close_x, rc.top() + (HEADER_H - ICON_BUTTON) / 2.0),
        vec2(ICON_BUTTON, ICON_BUTTON),
    ));
    // i18n: the button that closes the details at the bottom of the list
    let tip = crate::i18n::mark("Close details");
    out.close = icon_button(ui, at, "ui-close", tip).clicked();
    match input.focus {
        Some(Focus::First) => {
            if let Some(first) = first {
                first.request_focus();
            }
        }
        Some(Focus::Last(id)) => ui.memory_mut(|m| m.request_focus(id)),
        Some(Focus::Primary) | None => {}
    }
}

fn primary_key() -> egui::Id {
    egui::Id::unique("dock-primary")
}

/// Under the header, scrolled when the dock is too low or too narrow for it: the left part and
/// the tabs.
#[allow(clippy::too_many_arguments)]
fn body(
    pr: &mut Progress,
    ui: &mut Ui,
    rc: Rect,
    input: &Input,
    shown: &StateView,
    drawn: (f64, &[(u64, f64)]),
    d: Option<&Details>,
    out: &mut Output,
) {
    let (item, state) = (input.item, input.state);
    let kind = Kind::of(item);
    let graph_on = has_graph(kind, state);
    let counts = done_line_counts(ui.ctx(), input.lines);
    let size = vec2(BODY_W, body_height(kind, state, graph_on, &counts));
    let below = winui::rect(Rect::from_min_max(
        pos2(rc.left(), rc.top() + HEADER_H),
        rc.max,
    ));
    let mut rest = ui.new_child(egui::UiBuilder::new().max_rect(below));
    rest.set_clip_rect(below.intersect(ui.clip_rect()));
    pr.init_limits(item);
    // Scrolled from its top for another download.
    let id = egui::Id::unique(("dock-body", item.id));
    crate::scale::pane(&mut rest, id, size, |ui, o| {
        let _surface = winui::Surface::enter(o.x, o.x + BODY_W);
        let p = ui.painter().clone();
        left_part(pr, ui, &p, o, input, shown, drawn, d, graph_on);
        out.action = right_part(pr, ui, &p, o, input, d, &mut out.tab);
    });
}

#[allow(clippy::too_many_arguments)]
fn left_part(
    pr: &Progress,
    ui: &Ui,
    p: &egui::Painter,
    o: Pos2,
    input: &Input,
    shown: &StateView,
    drawn: (f64, &[(u64, f64)]),
    d: Option<&Details>,
    graph_on: bool,
) {
    let item = input.item;
    let at = o - vec2(0.0, LIFT);
    if input.state == State::Complete {
        let files = input.opens.map_or(1, |o| o.count());
        let view = done_view(item.size.unwrap_or(item.downloaded), files);
        if let Some(strip) = &view.strip {
            paint_state(ui, p, at, &view, strip);
        }
    } else {
        let no_size = pr.sample_look == Some(Look::UnknownSize);
        let strip = shown.strip.clone().unwrap_or_else(|| {
            strip_of(
                item,
                item.snap.as_ref(),
                pr.sample_merging,
                d,
                drawn,
                no_size,
            )
        });
        paint_state(ui, p, at, shown, &strip);
    }
    if matches!(input.state, State::Complete | State::Sharing) {
        done_lines(ui, p, at, DETAIL_BASE + GAP, input.lines);
    }
    if graph_on {
        graph(ui, p, o + vec2(EDGE - RIGHT_X, GRAPH_Y - TOP), pr);
    }
}

/// The tabs (none with Info alone) and the open one's content. What it asks for.
fn right_part(
    pr: &mut Progress,
    ui: &mut Ui,
    p: &egui::Painter,
    o: Pos2,
    input: &Input,
    d: Option<&Details>,
    chosen: &mut Tab,
) -> Action {
    let (item, state) = (input.item, input.state);
    let kind = Kind::of(item);
    let set = tab_set(kind, state);
    let tab = shown_tab(input.tab, set);
    if set.len() > 1 {
        let labels: Vec<&str> = set.iter().map(|t| t.label()).collect();
        let current = set.iter().position(|t| *t == tab).unwrap_or(0);
        if let Some(i) = tabs(ui, p, o, TOP, &labels, current) {
            *chosen = set[i];
        }
    }
    match (tab, tab.torrent()) {
        (Tab::Connections, _) => {
            connections(ui, p, o, TAB_Y + GAP, item.snap.as_ref(), ROWS);
            Action::None
        }
        (_, Some(part)) => {
            tab_table(pr, part, ui, p, o, d, TAB_Y, ROWS);
            let under = TAB_Y + TITLES_H + ROWS as f32 * ROW_H + 12.0;
            let action = torrent_commands(pr, part, ui, o, item, d, under);
            // After the boxes, for Tab: the order they are read in.
            let recheck = if part == TTab::Files {
                recheck_files(pr, ui, o, item, under - 4.0)
            } else {
                Action::None
            };
            if matches!(action, Action::None) {
                recheck
            } else {
                action
            }
        }
        _ => {
            let at = o + vec2(RIGHT_X - EDGE, 0.0);
            let rows = info_rows(kind, state);
            let snap = item.snap.as_ref();
            fact_rows(pr, ui, p, at, item, snap, d, info_top(set), &rows)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STATES: [State; 9] = [
        State::Downloading,
        State::Checking,
        State::Stopped,
        State::Waiting,
        State::ExpiredLink,
        State::Error,
        State::WebPage,
        State::Sharing,
        State::Complete,
    ];

    /// The primary is filled for what gets the download going or opens it, never for what stops
    /// it; what can't be pressed is greyed; any other command is plain.
    #[test]
    fn only_a_primary_that_does_not_stop_is_filled() {
        for stops in [RowCmd::Stop, RowCmd::StopSharing] {
            assert_eq!(look(stops, true, true), ButtonKind::Normal);
        }
        for goes in [RowCmd::Resume, RowCmd::Open, RowCmd::OpenFolder] {
            assert_eq!(look(goes, true, true), ButtonKind::Accent);
            assert_eq!(look(goes, false, true), ButtonKind::Normal);
            assert_eq!(look(goes, true, false), ButtonKind::Disabled);
        }
    }

    /// Info always, Connections for a running file only, a torrent's three in every state.
    #[test]
    fn the_tabs_follow_the_kind_and_the_state() {
        for state in STATES {
            let file = tab_set(Kind::File, state);
            assert_eq!(file[0], Tab::Info);
            assert_eq!(
                file.contains(&Tab::Connections),
                state == State::Downloading,
                "{state:?}"
            );
            assert_eq!(tab_set(Kind::Video, state), [Tab::Info]);
            assert_eq!(
                tab_set(Kind::Torrent, state),
                [Tab::Info, Tab::Files, Tab::Peers, Tab::Trackers]
            );
        }
    }

    /// The chosen tab shows where it exists, Info elsewhere.
    #[test]
    fn a_tab_that_isnt_there_falls_back_to_info() {
        let torrent = tab_set(Kind::Torrent, State::Stopped);
        let file = tab_set(Kind::File, State::Downloading);
        assert_eq!(shown_tab(Tab::Peers, torrent), Tab::Peers);
        assert_eq!(shown_tab(Tab::Peers, file), Tab::Info);
        assert_eq!(shown_tab(Tab::Connections, file), Tab::Connections);
        assert_eq!(shown_tab(Tab::Connections, torrent), Tab::Info);
    }

    /// Plan 14's Info rows table.
    #[test]
    fn info_rows_follow_the_table() {
        use Fact::*;
        let limit = [Limit, Remember, Note];
        let when = [WhenDone, Force];
        let all = |parts: &[&[Fact]]| parts.concat();
        for state in [State::Downloading, State::Stopped] {
            assert_eq!(
                info_rows(Kind::File, state),
                all(&[&[Saved, Server, CanResume, Source], &limit, &when])
            );
            assert_eq!(
                info_rows(Kind::Video, state),
                all(&[&[Saved, Source, Format, By], &limit, &when])
            );
        }
        for state in [State::Error, State::ExpiredLink, State::WebPage] {
            assert_eq!(
                info_rows(Kind::File, state),
                all(&[&[Saved, Server, CanResume, Source], &when])
            );
            assert_eq!(
                info_rows(Kind::Video, state),
                all(&[&[Saved, Source], &when])
            );
        }
        for kind in [Kind::File, Kind::Video] {
            assert_eq!(
                info_rows(kind, State::Waiting),
                all(&[&[Saved, Source], &when])
            );
        }
        assert_eq!(
            info_rows(Kind::File, State::Complete),
            [Saved, Server, Source]
        );
        assert_eq!(info_rows(Kind::Video, State::Complete), [Saved, Source]);
        for state in STATES {
            let rows = info_rows(Kind::Torrent, state);
            match state {
                State::Sharing => assert_eq!(rows, [Saved, Source, Peers, Sent, UpLimit]),
                State::Complete => assert_eq!(rows, [Saved, Source, Sent]),
                _ => assert_eq!(
                    rows,
                    all(&[&[Saved, Source, Peers, Sent, Pieces], &limit, &when]),
                    "{state:?}"
                ),
            }
        }
    }

    /// The header's buttons: the state table's primary, and a finished download's by its files.
    #[test]
    fn the_header_offers_the_states_command() {
        let first = |s, main| buttons(s, main, true)[0];
        for (state, cmd) in [
            (State::Downloading, RowCmd::Stop),
            (State::Checking, RowCmd::Stop),
            (State::Stopped, RowCmd::Resume),
            (State::Waiting, RowCmd::Resume),
            (State::ExpiredLink, RowCmd::RefreshAddress),
            (State::Error, RowCmd::Retry),
            (State::WebPage, RowCmd::OpenInBrowser),
            (State::Sharing, RowCmd::StopSharing),
            (State::Complete, RowCmd::Open),
        ] {
            assert_eq!(first(state, None), (Button::Cmd(cmd), true), "{state:?}");
            if state != State::Complete {
                assert_eq!(buttons(state, None, true).len(), 1);
            }
        }
        fn done(main: &MainFile, files: bool) -> Vec<(Button, bool)> {
            buttons(State::Complete, Some(main), files)
        }
        let folder = (Button::Cmd(RowCmd::OpenFolder), true);
        assert_eq!(
            done(&MainFile::Main, false),
            [(Button::Cmd(RowCmd::Open), true), (Button::More, true)]
        );
        assert_eq!(
            done(&MainFile::FolderOnly, true),
            [folder, (Button::OpenFile, true)]
        );
        assert!(!done(&MainFile::FolderOnly, false)[1].1);
        for gone in [
            MainFile::Gone("moved".into()),
            MainFile::FolderGone("gone".into()),
        ] {
            assert_eq!(
                done(&gone, true),
                [
                    folder,
                    (Button::Cmd(RowCmd::Open), false),
                    (Button::More, false)
                ]
            );
        }
        // What stops a download is never filled; what gets it going is.
        assert_eq!(look(RowCmd::Stop, true, true), ButtonKind::Normal);
        assert_eq!(look(RowCmd::StopSharing, true, true), ButtonKind::Normal);
        assert_eq!(look(RowCmd::Resume, true, true), ButtonKind::Accent);
        assert_eq!(look(RowCmd::Open, false, false), ButtonKind::Disabled);
    }

    /// Every tab fits the body's height, whatever the state.
    #[test]
    fn the_body_is_as_high_as_its_tallest_part() {
        for kind in [Kind::File, Kind::Video, Kind::Torrent] {
            for state in STATES {
                let h = body_height(kind, state, has_graph(kind, state), &[2, 2]);
                let set = tab_set(kind, state);
                assert!(h >= rows_end(&info_rows(kind, state), info_top(set)));
                assert!(h >= DETAIL_BASE - LIFT + GAP + 2.0 * (2.0 * DONE_LINE + GAP));
                assert!(!has_graph(kind, state) || h >= GRAPH_END);
            }
        }
    }
}
