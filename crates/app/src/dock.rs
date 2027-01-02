//! The details dock's painter (plan 14c, its look 14e), a child module of progress_view.rs: the
//! download chosen in the list, at the bottom of its pane. It draws one [`Progress`] with that
//! module's painters in the columns it works out ([`Geo`]): the header (the name, its note, its
//! command, Close details), the reading, the strip, the reason and the speed graph at the left,
//! and at the right the tabs (Info, Connections, a torrent's Files, Peers and Trackers), or all in
//! one column where the list pane is narrow. The app holds the `Progress` and runs what the dock
//! asks for (app.rs).

use super::*;
use crate::views::{MainFile, RowCmd, State};

/// The header's height, its top rule included; its text's baseline.
pub const HEADER_H: f32 = 40.0;
const HEADER_BASE: f32 = 23.0;
/// The header's buttons' height (Close details as wide), the room between its parts.
const BUTTON_H: f32 = 28.0;
const HEADER_GAP: f32 = 10.0;
/// The most of the list pane's height the dock takes.
const SHARE: f32 = 0.62;
/// The body's edges: either side, over it and under it.
const EDGE: f32 = 20.0;
const BODY_TOP: f32 = 2.0;
const BODY_END: f32 = 18.0;
/// The right part's width, and the room before it; stacked, the room over it.
const RIGHT_W: f32 = 440.0;
const PARTS_GAP: f32 = 36.0;
const STACK_GAP: f32 = 18.0;
/// The body's least width: narrower, it scrolls sideways.
const MIN_W: f32 = 400.0;
/// The header's arrow button.
const MORE_W: f32 = 24.0;
/// The dock comes up from this far below, in this long (seconds).
const RISE: f32 = 28.0;
const RISE_TIME: f64 = 0.26;

/// Where the body's two parts are, from the body's top left corner: side by side, or the right
/// one under the left where the list pane is narrow.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Geo {
    /// The body's width.
    w: f32,
    left_w: f32,
    right_x: f32,
    right_w: f32,
    stacked: bool,
}

impl Geo {
    /// For a body `w` wide, `stacked` or not.
    fn new(w: f32, stacked: bool) -> Geo {
        let w = w.max(MIN_W);
        let inner = w - 2.0 * EDGE;
        if stacked {
            Geo {
                w,
                left_w: inner,
                right_x: EDGE,
                right_w: inner,
                stacked,
            }
        } else {
            let left_w = inner - PARTS_GAP - RIGHT_W;
            Geo {
                w,
                left_w,
                right_x: EDGE + left_w + PARTS_GAP,
                right_w: RIGHT_W,
                stacked,
            }
        }
    }

    /// For a dock `w` wide, `bar` of it its scroll bar's: stacked by the pane's own width, so
    /// the bar's coming and going doesn't change it.
    fn of(w: f32, bar: f32) -> Geo {
        Geo::new(w - bar, crate::views::folded(w))
    }

    /// Where the right part starts under the body's top, the left one `left_h` high.
    fn right_y(&self, left_h: f32) -> f32 {
        if self.stacked {
            BODY_TOP + left_h + STACK_GAP
        } else {
            BODY_TOP
        }
    }

    /// The body's height with parts that high.
    fn height(&self, left_h: f32, right_h: f32) -> f32 {
        let right = self.right_y(left_h) + right_h;
        ((BODY_TOP + left_h).max(right) + BODY_END).ceil()
    }
}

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
    let mut v = vec![Fact::Saved];
    if kind == Kind::Torrent {
        v.push(Fact::Source);
        match state {
            State::Sharing => v.extend([Fact::Peers, Fact::Sent, Fact::Ratio, Fact::UpLimit]),
            State::Complete => v.extend([Fact::Sent, Fact::Ratio]),
            _ => v.extend([
                Fact::Peers,
                Fact::Sent,
                Fact::Ratio,
                Fact::Pieces,
                Fact::Limit,
                Fact::Remember,
                Fact::WhenDone,
            ]),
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
            v.extend([Fact::Limit, Fact::WhenDone]);
        }
        State::Error | State::ExpiredLink | State::WebPage => {
            if file {
                v.extend([Fact::Server, Fact::CanResume]);
            }
            v.extend([Fact::Source, Fact::WhenDone]);
        }
        State::Waiting => v.extend([Fact::Source, Fact::WhenDone]),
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
    /// Its row's note, the header's too (an error's: where it comes from); a waiting download's
    /// detail.
    pub note: &'a str,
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

/// What is said under the strip: the state's reason, then a finished download's `lines` (why its
/// file can't open, its notices), in the error colour.
fn said(reason: Option<&Reason>, lines: &[String]) -> Vec<Reason> {
    let lines = lines.iter().map(|line| Reason {
        text: line.clone(),
        advice: None,
        error: true,
    });
    reason.cloned().into_iter().chain(lines).collect()
}

/// How many lines each of `said` takes `w` wide.
fn line_counts(p: &egui::Painter, said: &[Reason], w: f32) -> Vec<usize> {
    said.iter().map(|r| reason_lines(p, r, w).len()).collect()
}

/// The right part's height for a download of `kind` in `state`: its tallest tab's, so a
/// change of tab doesn't move the list. `commands`: how high a torrent tab's commands are.
fn right_height(kind: Kind, state: State, commands: impl Fn(TTab) -> f32) -> f32 {
    let set = tab_set(kind, state);
    let top = tabs_height(set);
    set.iter()
        .map(|tab| match tab.torrent() {
            Some(part) => TABLE_H + commands(part),
            None if *tab == Tab::Info => rows_h(info_rows(kind, state).len()),
            None => TABLE_H,
        })
        .fold(0.0, f32::max)
        + top
}

/// What the tabs take over the open one's content: nothing with Info alone.
fn tabs_height(set: &[Tab]) -> f32 {
    if set.len() > 1 { ROW_H + ROW_GAP } else { 0.0 }
}

/// The speed graph shows: a file or a video that runs.
fn has_graph(kind: Kind, state: State) -> bool {
    kind != Kind::Torrent && state == State::Downloading
}

/// The dock's height in a list pane `pane` in size: as its content needs, at most 62 % of the
/// pane (the rest scrolls). `pr`: the download's.
pub fn height(
    ctx: &egui::Context,
    item: &Item,
    state: State,
    lines: &[String],
    pr: &Progress,
    pane: egui::Vec2,
) -> f32 {
    let reason = shown(
        pr,
        item,
        item.snap.as_ref(),
        state == State::Sharing,
        None,
        "",
    )
    .reason;
    let p = ctx.layer_painter(egui::LayerId::background());
    let most = (pane.y * SHARE).floor();
    let (_, _, whole) = laid_out(
        &p,
        item,
        state,
        &said(reason.as_ref(), lines),
        pane.x,
        most - HEADER_H,
    );
    (HEADER_H + whole).min(most)
}

/// The body of `item`'s dock `width` wide with `room` under its header: where its parts are (what
/// a scroll bar takes left out when it needs one), the left part's height and its own.
fn laid_out(
    p: &egui::Painter,
    item: &Item,
    state: State,
    said: &[Reason],
    width: f32,
    room: f32,
) -> (Geo, f32, f32) {
    let kind = Kind::of(item);
    let at = |bar: f32| {
        let geo = Geo::of(width, bar);
        let left = left_height(&line_counts(p, said, geo.left_w), has_graph(kind, state));
        let right = right_height(kind, state, |tab| {
            extras_height(p, &extras_of(tab, item), geo.right_w)
        });
        (geo, left, geo.height(left, right))
    };
    let whole = at(0.0);
    // As the pane they are in decides it (`scale::pane`).
    if crate::scale::over(whole.2, room, p.pixels_per_point()) {
        at(crate::scrollbar::THICK)
    } else {
        whole
    }
}

/// "<command> <name>": a header button's name for screen readers.
pub(crate) fn named(command: &str, name: &str) -> String {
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

pub(crate) fn say_name(resp: &Response, name: String) {
    resp.ctx
        .accesskit_node_builder(resp.id, |n| n.set_label(name));
}

/// A command's look (plan 14's primary-command rule): never filled; what gets the download going
/// or opens it in the accent, what stops it in the secondary ink; one that can't be pressed greyed.
fn look(cmd: RowCmd, enabled: bool) -> ButtonKind {
    match cmd {
        _ if !enabled => ButtonKind::QuietDisabled,
        RowCmd::Stop | RowCmd::StopSharing => ButtonKind::Quiet,
        _ => ButtonKind::QuietAccent,
    }
}

/// How far up the dock is `gone` seconds after it opened, 0 to 1 (fast, then slowing).
fn risen(gone: f64) -> f32 {
    let left = 1.0 - (gone / RISE_TIME).clamp(0.0, 1.0);
    (1.0 - left * left * left) as f32
}

/// The dock on its way up `gone` seconds after it opened: where it is drawn for its place `rc`,
/// and how solid. None once it is there, or where Windows' animations are off.
pub fn rise(ctx: &egui::Context, rc: Rect, gone: f64) -> Option<(Rect, f32)> {
    let moves = ctx.global_style().animation_time > 0.0;
    (moves && gone < RISE_TIME).then(|| {
        let up = risen(gone.max(0.0));
        (rc.translate(vec2(0.0, (RISE * (1.0 - up)).round())), up)
    })
}

/// The dock in `rc` (English points), at the bottom of the list pane.
pub(crate) fn show(pr: &mut Progress, ui: &mut Ui, rc: Rect, input: &Input) -> Output {
    let p = ui.painter().clone();
    let c = crate::theme::colors();
    // A soft shadow over the list's end (the board's `0 -14px 32px -20px`).
    let shadow = egui::epaint::Shadow {
        offset: [0, -14],
        blur: 32,
        spread: 0,
        color: Color32::from_black_alpha(115),
    };
    p.add(shadow.as_shape(winui::rect(rc.shrink(20.0)), 0.0));
    p.rect_filled(winui::rect(rc), 0.0, c.panel);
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
            &[(
                "name",
                &winui::literal(&crate::i18n::isolate(&item.file_name)),
            )],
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
    let sharing = input.state == State::Sharing;
    let shown = shown(pr, item, snap, sharing, d.as_ref(), input.note);
    let said = said(shown.reason.as_ref(), input.lines);
    let room = rc.height() - HEADER_H;
    let laid = laid_out(&p, item, input.state, &said, rc.width(), room);
    let ppp = ctx.pixels_per_point();
    if item.live.is_some()
        && let Some(every) = super::super::glide_frame(drawn.rate, item.size, ppp, laid.0.left_w)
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
        header_row(ui, &p, rc, input, &mut out);
    }
    body(
        pr,
        ui,
        rc,
        input,
        laid,
        (&shown, &said),
        (bar, &drawn.segments),
        d.as_ref(),
        &mut out,
    );
    pr.judge_draft(&ctx);
    out.action = pr.or_pending(std::mem::replace(&mut out.action, Action::None));
    out
}

/// The room for the name of the `room` up to the commands: what its note, `note_w` wide, leaves,
/// and never less than 60 % of it.
fn name_room(room: f32, note_w: f32) -> f32 {
    let note = if note_w > 0.0 {
        (note_w.ceil() + HEADER_GAP + 1.0).min(room * 0.4)
    } else {
        0.0
    };
    (room - note).max(0.0)
}

/// The header: the name (a finished download's file is dragged out of it) and its note, the
/// commands, Close details.
fn header_row(ui: &mut Ui, p: &egui::Painter, rc: Rect, input: &Input, out: &mut Output) {
    let item = input.item;
    let name = item.file_name.as_str();
    let set = buttons(
        input.state,
        input.main,
        input.opens.is_some_and(|o| !o.largest.is_empty()),
    );
    let width = |b: Button| match b {
        Button::Cmd(c) => winui::quiet_button_width(p, c.label()),
        Button::More => MORE_W,
        Button::OpenFile => {
            let text = winui::text_width(p, crate::i18n::t("Open file"));
            (text + 8.0 + MORE_W).ceil()
        }
    };
    // Open and its arrow are one button, in two parts.
    let gap = |b: Button| if b == Button::More { 0.0 } else { 2.0 };
    let y = rc.top() + (HEADER_H - BUTTON_H) / 2.0;
    let close_x = rc.right() - 12.0 - BUTTON_H;
    let all: f32 = set.iter().map(|(b, _)| width(*b) + gap(*b)).sum();
    let mut x = (close_x - HEADER_GAP - all).max(rc.left() + EDGE);

    // The name, then its note in the room left up to the commands.
    let (from, to) = (rc.left() + EDGE, x - HEADER_GAP);
    let base = rc.top() + HEADER_BASE;
    // A long name leaves the note its room.
    let note_w = winui::text_width_font(p, small(), input.note);
    let room = name_room(to - from, note_w);
    let gone = matches!(
        input.main,
        Some(MainFile::Gone(_) | MainFile::FolderGone(_))
    );
    let finished = matches!(input.state, State::Complete | State::Sharing);
    let mut first = None;
    let mut note = input.note;
    let end = if finished && !gone {
        let folder = input.opens.is_some_and(|o| o.folder);
        let id = egui::Id::unique(("dock-name", item.id));
        let (resp, end) = name_row(ui, from, base, room, (name, folder), id);
        out.drag = resp.drag_started();
        if resp.hovered() || resp.has_focus() {
            // i18n: a finished download's name in its details, under the pointer or with the keys: what it does
            note = crate::i18n::t("Drag out");
        }
        first = Some(resp);
        end
    } else {
        let f = medium(13.0);
        let at = cell(ui, p, f, from, base, from + room, name, ink(), "dock-name");
        winui::rect(at).right()
    };
    let from = end + HEADER_GAP;
    if to - from > 24.0 {
        cell(ui, p, small(), from, base, to, note, muted(), "dock-note");
    }

    // The commands. The primary keeps the keys when it becomes another one (Resume, then Stop)
    // as wide as its label: a button is known by its place.
    let had_keys = ui
        .ctx()
        .data(|d| d.get_temp::<egui::Id>(primary_key()))
        .is_some_and(|id| ui.ctx().memory(|m| m.has_focus(id)));
    let mut opens: Option<(Response, ButtonKind)> = None;
    for (k, &(button, on)) in set.iter().enumerate() {
        let w = width(button);
        x += gap(button);
        let at = winui::rect(Rect::from_min_size(pos2(x, y), vec2(w, BUTTON_H)));
        x += w;
        match button {
            Button::Cmd(cmd) => {
                let on = on && (k > 0 || input.enabled);
                let kind = look(cmd, on);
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
                    first.get_or_insert(resp.clone());
                }
                opens = Some((resp, kind));
            }
            Button::More | Button::OpenFile => {
                let kind = match button {
                    _ if !on => ButtonKind::QuietDisabled,
                    Button::More => ButtonKind::QuietAccent,
                    _ => ButtonKind::Quiet,
                };
                let label = if button == Button::More {
                    ""
                } else {
                    crate::i18n::mark("Open file")
                };
                // Its label before its arrow, not centred in it.
                let resp = winui::button(ui, at, "", kind, false, None);
                if button == Button::OpenFile {
                    let color = if on {
                        secondary()
                    } else {
                        super::super::disabled()
                    };
                    let (text_x, base) = (x - w + 8.0, rc.top() + HEADER_BASE);
                    let text = crate::i18n::t(label);
                    let drawn = winui::text(p, text_x, base, text, color);
                    // Underlined under the pointer, as the other commands.
                    if on && resp.hovered() && !resp.is_pointer_button_down_on() {
                        let y = base + 2.0;
                        winui::fill(p, drawn.left(), y, drawn.right(), y, color);
                    }
                }
                let arrow = if winui::rtl() {
                    Rect::from_min_size(at.min, vec2(MORE_W, at.height()))
                } else {
                    Rect::from_min_size(
                        pos2(at.right() - MORE_W, at.top()),
                        vec2(MORE_W, at.height()),
                    )
                };
                if button == Button::More
                    && let Some((open, its)) = &opens
                {
                    winui::join_buttons(ui, (open, *its), (&resp, kind));
                }
                winui::button_chevron(ui, &resp.clone().with_new_rect(arrow), kind);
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
        pos2(close_x, y),
        vec2(BUTTON_H, BUTTON_H),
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
/// the tabs, where `laid` puts them.
#[allow(clippy::too_many_arguments)]
fn body(
    pr: &mut Progress,
    ui: &mut Ui,
    rc: Rect,
    input: &Input,
    (geo, left_h, whole): (Geo, f32, f32),
    (shown, said): (&StateView, &[Reason]),
    drawn: (f64, &[(u64, f64)]),
    d: Option<&Details>,
    out: &mut Output,
) {
    let (item, state) = (input.item, input.state);
    let below = winui::rect(Rect::from_min_max(
        pos2(rc.left(), rc.top() + HEADER_H),
        rc.max,
    ));
    let mut rest = ui.new_child(egui::UiBuilder::new().max_rect(below));
    rest.set_clip_rect(below.intersect(ui.clip_rect()));
    pr.init_limits(item);
    // Scrolled from its top for another download.
    let id = egui::Id::unique(("dock-body", item.id));
    crate::scale::pane(&mut rest, id, vec2(geo.w, whole), |ui, o| {
        let _surface = winui::Surface::enter(o.x, o.x + geo.w);
        let p = ui.painter().clone();
        let at = o + vec2(EDGE, BODY_TOP);
        let w = geo.left_w;
        let strip = shown.strip.clone().unwrap_or_else(|| {
            let no_size = pr.sample_look == Some(Look::UnknownSize);
            let (snap, merging) = (item.snap.as_ref(), pr.sample_merging);
            strip_of(item, snap, merging, d, drawn, no_size, w)
        });
        paint_state(ui, &p, at, w, shown, &strip, said);
        if has_graph(Kind::of(item), state) {
            graph(ui, &p, at + vec2(0.0, left_h - GRAPH_H), w, pr);
        }
        // Its controls are known by their place in it: they keep the keys and what is typed in
        // them as the window is resized, also across the width where it goes under the left part.
        let at = o + vec2(geo.right_x, geo.right_y(left_h));
        let _place = winui::Place::enter(egui::Id::unique(("dock-right", item.id)), at);
        out.action = right_part(pr, ui, &p, at, geo.right_w, input, d, &mut out.tab);
    });
}

/// The commands under `tab`'s table of `item`, for their room: as they are whatever runs.
fn extras_of(tab: TTab, item: &Item) -> Vec<Extra> {
    extras(None, tab, item, None)
}

/// The tabs (none with Info alone) and the open one's content, `w` wide from `o`. What it asks
/// for.
#[allow(clippy::too_many_arguments)]
fn right_part(
    pr: &mut Progress,
    ui: &mut Ui,
    p: &egui::Painter,
    o: Pos2,
    w: f32,
    input: &Input,
    d: Option<&Details>,
    chosen: &mut Tab,
) -> Action {
    let (item, state) = (input.item, input.state);
    let kind = Kind::of(item);
    let set = tab_set(kind, state);
    let tab = shown_tab(input.tab, set);
    let current = set.iter().position(|t| *t == tab).unwrap_or(0);
    if set.len() > 1 {
        let labels: Vec<&str> = set.iter().map(|t| t.label()).collect();
        if let Some(i) = tabs(ui, p, o, w, &labels, current) {
            *chosen = set[i];
        }
    }
    let at = o + vec2(0.0, tabs_height(set));
    // The open tab's panel, named by its tab; Info alone: a group of that name.
    let panel = Rect::from_min_size(
        at,
        vec2(w, rows_h(info_rows(kind, state).len()).max(TABLE_H)),
    );
    let id = egui::Id::unique(("progress-panel", ui.ctx().viewport_id()));
    let panel = ui.interact(winui::rect(panel), id, Sense::hover());
    if set.len() > 1 {
        winui::expose(&panel, egui::Role::TabPanel, "", true, None);
        let tab = tab_id(ui.ctx(), current).accesskit_id();
        ui.ctx()
            .accesskit_node_builder(id, |n| n.set_labelled_by(vec![tab]));
    } else {
        let name = crate::i18n::t(Tab::Info.label());
        winui::expose(&panel, egui::Role::Group, name, true, None);
    }
    let mut inside = ui.new_child(
        egui::UiBuilder::new()
            .id_salt("progress-panel")
            .max_rect(panel.rect)
            .accessibility_parent(id),
    );
    inside.set_clip_rect(ui.clip_rect());
    let ui = &mut inside;
    match (tab, tab.torrent()) {
        (Tab::Connections, _) => {
            connections(ui, p, at, w, item.snap.as_ref());
            Action::None
        }
        (_, Some(part)) => {
            let end = tab_table(pr, part, ui, p, at, w, d);
            let commands = extras(Some(pr), part, item, d);
            // They keep the keys as the table over them grows.
            let at = pos2(at.x, end + GAP);
            let id = egui::Id::unique(("dock-commands", item.id, tab.label()));
            let _place =
                winui::Place::enter(id, winui::rect(Rect::from_min_size(at, vec2(w, 0.0))).min);
            torrent_commands(ui, at, w, &commands)
        }
        _ => fact_rows(pr, ui, p, at, w, item, d, &info_rows(kind, state)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A long name is cut before its note goes.
    #[test]
    fn a_long_name_leaves_its_note_room() {
        assert_eq!(name_room(400.0, 0.0), 400.0);
        assert_eq!(name_room(400.0, 99.0), 400.0 - 100.0 - HEADER_GAP);
        assert_eq!(name_room(400.0, 900.0), 240.0, "a long note is cut too");
        assert_eq!(name_room(-5.0, 0.0), 0.0);
    }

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

    /// Plan 14's primary-command rule (it replaces plan 13's filled-button one): no command is
    /// filled; what gets the download going or opens it is in the accent, what stops it isn't.
    #[test]
    fn a_primary_command_is_quiet_and_in_the_accent_unless_it_stops() {
        for state in STATES {
            for main in [None, Some(MainFile::FolderOnly)] {
                let cmd = crate::views::primary(state, main.as_ref());
                let stops = matches!(state, State::Downloading | State::Checking | State::Sharing);
                let want = if stops {
                    ButtonKind::Quiet
                } else {
                    ButtonKind::QuietAccent
                };
                assert_eq!(look(cmd, true), want, "{state:?}");
                assert_eq!(look(cmd, false), ButtonKind::QuietDisabled);
            }
        }
    }

    /// Side by side from 900 points of the list pane's width, the right part 440 wide and 36 after
    /// the left one; stacked below, each as wide as the dock between its edges.
    #[test]
    fn the_parts_stack_below_900_points() {
        let wide = Geo::of(900.0, 0.0);
        assert!(!wide.stacked);
        assert_eq!((wide.left_w, wide.right_w), (384.0, RIGHT_W));
        assert_eq!(wide.right_x, EDGE + 384.0 + PARTS_GAP);
        assert_eq!(wide.right_y(100.0), BODY_TOP);
        assert_eq!(wide.height(100.0, 200.0), BODY_TOP + 200.0 + BODY_END);
        let narrow = Geo::of(899.0, 0.0);
        assert!(narrow.stacked);
        assert_eq!((narrow.left_w, narrow.right_w), (859.0, 859.0));
        assert_eq!(narrow.right_x, EDGE);
        assert_eq!(narrow.right_y(100.0), BODY_TOP + 100.0 + STACK_GAP);
        assert_eq!(
            narrow.height(100.0, 200.0),
            BODY_TOP + 100.0 + STACK_GAP + 200.0 + BODY_END
        );
        // A scroll bar takes its room from the left part and doesn't stack them.
        let barred = Geo::of(900.0, 14.0);
        assert!(!barred.stacked);
        assert_eq!((barred.left_w, barred.right_w), (370.0, RIGHT_W));
        assert_eq!(Geo::of(300.0, 0.0).w, MIN_W, "scrolled sideways");
    }

    /// A file's parts have their place in the strip at the dock's own widths: as wide as their
    /// share of the file, the last one to the strip's end.
    #[test]
    fn segments_fill_the_strip_at_the_docks_widths() {
        for pane in [600.0, 760.0, 899.0, 900.0, 1080.0, 1920.0] {
            let w = Geo::of(pane, 0.0).left_w;
            let parts = segment_parts(&[(0, 250.0), (250, 375.0)], 1000, w).unwrap();
            assert_eq!(parts[0].x0, 0.0);
            assert!((parts[0].x1 + PART_GAP - w / 4.0).abs() < 0.01, "{pane}");
            assert!((parts[1].x0 - w / 4.0).abs() < 0.01);
            assert!((parts[1].x1 - w).abs() < 0.01);
            assert!((parts[1].fill - w * 0.625).abs() < 0.01);
        }
    }

    /// It comes up from below and fades in within 0.26 s; at once where Windows' animations are
    /// off.
    #[test]
    fn the_dock_rises_unless_motion_is_reduced() {
        let ctx = egui::Context::default();
        let rc = Rect::from_min_size(pos2(0.0, 300.0), vec2(900.0, 260.0));
        let (at, solid) = rise(&ctx, rc, 0.0).unwrap();
        assert_eq!((at.top(), solid), (300.0 + RISE, 0.0));
        let (mid, half) = rise(&ctx, rc, 0.1).unwrap();
        assert!(mid.top() < at.top() && mid.top() >= 300.0 && half > 0.5);
        assert_eq!(rise(&ctx, rc, RISE_TIME), None);
        ctx.all_styles_mut(|s| s.animation_time = 0.0);
        assert_eq!(rise(&ctx, rc, 0.0), None);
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
        for state in [State::Downloading, State::Stopped] {
            assert_eq!(
                info_rows(Kind::File, state),
                [Saved, Server, CanResume, Source, Limit, WhenDone]
            );
            assert_eq!(
                info_rows(Kind::Video, state),
                [Saved, Source, Format, By, Limit, WhenDone]
            );
        }
        for state in [State::Error, State::ExpiredLink, State::WebPage] {
            assert_eq!(
                info_rows(Kind::File, state),
                [Saved, Server, CanResume, Source, WhenDone]
            );
            assert_eq!(info_rows(Kind::Video, state), [Saved, Source, WhenDone]);
        }
        for kind in [Kind::File, Kind::Video] {
            assert_eq!(info_rows(kind, State::Waiting), [Saved, Source, WhenDone]);
        }
        assert_eq!(
            info_rows(Kind::File, State::Complete),
            [Saved, Server, Source]
        );
        assert_eq!(info_rows(Kind::Video, State::Complete), [Saved, Source]);
        for state in STATES {
            let rows = info_rows(Kind::Torrent, state);
            match state {
                State::Sharing => {
                    assert_eq!(rows, [Saved, Source, Peers, Sent, Ratio, UpLimit])
                }
                State::Complete => assert_eq!(rows, [Saved, Source, Sent, Ratio]),
                _ => assert_eq!(
                    rows,
                    [
                        Saved, Source, Peers, Sent, Ratio, Pieces, Limit, Remember, WhenDone
                    ],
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
    }

    /// Every tab fits the right part's height, whatever the state.
    #[test]
    fn the_right_part_is_as_high_as_its_tallest_tab() {
        for kind in [Kind::File, Kind::Video, Kind::Torrent] {
            for state in STATES {
                let h = right_height(kind, state, |_| 34.0);
                let set = tab_set(kind, state);
                let top = tabs_height(set);
                assert!(h >= top + rows_h(info_rows(kind, state).len()));
                assert!(!set.contains(&Tab::Connections) || h >= top + TABLE_H);
                assert!(kind != Kind::Torrent || h >= top + TABLE_H + 34.0);
            }
        }
    }
}
