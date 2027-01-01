//! The download list's model (plan 14a): its view tabs (All, Active, Sharing, Waiting, Errors,
//! Finished) and Type menu (All types, Web files, Videos, Torrents) in place of the Categories
//! tree, each download's state as the list shows it, the counts, the sort and its groups, the
//! columns the list shows at a width, the pill's total, the hover commands, the selection bar's
//! commands and the empty states. What is drawn is `list.rs`' and `app.rs`'; what decides is
//! here, from plain facts, so each rule has its test.

use serde::{Deserialize, Serialize};

use crate::model::{Item, Status};

/// The list's view tabs, in the header's order (saved: `Settings::saved_view`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum View {
    #[default]
    All,
    Active,
    /// Shown only while something shares.
    Sharing,
    Waiting,
    Errors,
    Finished,
}

impl View {
    pub const TABS: [View; 6] = [
        View::All,
        View::Active,
        View::Sharing,
        View::Waiting,
        View::Errors,
        View::Finished,
    ];

    /// Its place in [`View::TABS`] (and in [`Counts::tabs`]).
    pub fn index(self) -> usize {
        View::TABS.iter().position(|v| *v == self).unwrap_or(0)
    }

    /// The tab's name (English: translated where drawn).
    pub fn label(self) -> &'static str {
        match self {
            // i18n: a view tab of the download list: every download
            View::All => "All",
            // i18n: a view tab of the download list: downloading and stopped downloads
            View::Active => "Active",
            // i18n: a view tab of the download list: finished torrents still sent to other peers
            View::Sharing => "Sharing",
            // i18n: a view tab of the download list: downloads waiting for their turn
            View::Waiting => "Waiting",
            // i18n: a view tab of the download list: downloads that failed
            View::Errors => "Errors",
            // i18n: a view tab of the download list: finished downloads
            View::Finished => "Finished",
        }
    }
}

/// The Type menu: which kinds of download the list shows.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum TypeFilter {
    #[default]
    All,
    Web,
    Video,
    Torrent,
}

impl TypeFilter {
    pub const ALL: [TypeFilter; 4] = [
        TypeFilter::All,
        TypeFilter::Web,
        TypeFilter::Video,
        TypeFilter::Torrent,
    ];

    pub fn index(self) -> usize {
        TypeFilter::ALL.iter().position(|t| *t == self).unwrap_or(0)
    }

    /// The menu item's name (English).
    pub fn label(self) -> &'static str {
        match self {
            // i18n: the list's Type menu: downloads of every kind
            TypeFilter::All => "All types",
            // i18n: the list's Type menu: files from web and FTP servers
            TypeFilter::Web => "Web files",
            // i18n: the list's Type menu: videos from pages
            TypeFilter::Video => "Videos",
            // i18n: the list's Type menu: BitTorrent downloads
            TypeFilter::Torrent => "Torrents",
        }
    }

    /// Its icon (shipped ones only: plan 14's Icons).
    pub fn icon(self) -> &'static str {
        match self {
            TypeFilter::All => "cat-all",
            TypeFilter::Web => "gx-world",
            TypeFilter::Video => "cat-video",
            TypeFilter::Torrent => "cat-torrents",
        }
    }

    /// "among videos" in the empty views (None for All types).
    fn among(self) -> Option<&'static str> {
        match self {
            TypeFilter::All => None,
            TypeFilter::Web => Some("web files"),
            TypeFilter::Video => Some("videos"),
            TypeFilter::Torrent => Some("torrents"),
        }
    }
}

/// A download's kind, from the item, whatever its state: a torrent (magnet or .torrent file),
/// a video (a page's video or a gallery), else a web file (debrid and remote downloads too).
pub fn kind_of(i: &Item) -> TypeFilter {
    if i.torrent.is_some() {
        TypeFilter::Torrent
    } else if i.video.is_some() || i.gallery.is_some() {
        TypeFilter::Video
    } else {
        TypeFilter::Web
    }
}

/// The list's five columns, in their order.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum SortCol {
    Name,
    Rate,
    TimeLeft,
    Size,
    #[default]
    Added,
}

impl SortCol {
    pub const ALL: [SortCol; 5] = [
        SortCol::Name,
        SortCol::Rate,
        SortCol::TimeLeft,
        SortCol::Size,
        SortCol::Added,
    ];

    pub fn index(self) -> usize {
        SortCol::ALL.iter().position(|c| *c == self).unwrap_or(0)
    }

    /// Its head's title (English).
    pub fn title(self) -> &'static str {
        match self {
            // i18n: column title: the download's name
            SortCol::Name => "Name",
            // i18n: column title: how fast it downloads (or a sharing torrent sends)
            SortCol::Rate => "Transfer rate",
            // i18n: column title: how long the download still takes
            SortCol::TimeLeft => "Time left",
            // i18n: noun: the file's size
            SortCol::Size => "Size",
            // i18n: past participle: when the download was added
            SortCol::Added => "Added",
        }
    }

    /// A first click sorts Name and Time left ascending, the others descending.
    pub fn starts_ascending(self) -> bool {
        matches!(self, SortCol::Name | SortCol::TimeLeft)
    }
}

/// The list's sort: a column and its direction.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct ListSort {
    pub col: SortCol,
    pub ascending: bool,
}

impl Default for ListSort {
    /// Added, newest first.
    fn default() -> Self {
        ListSort {
            col: SortCol::Added,
            ascending: false,
        }
    }
}

impl ListSort {
    /// A head click (or Enter on it): by that column in its first direction, again reverses.
    pub fn clicked(self, col: SortCol) -> ListSort {
        if self.col == col {
            ListSort {
                col,
                ascending: !self.ascending,
            }
        } else {
            ListSort {
                col,
                ascending: col.starts_ascending(),
            }
        }
    }

    /// The sort in use while `shown` says which columns are shown: one hidden (by choice or by
    /// the width) falls back to Name, ascending; the chosen sort is kept for when it shows.
    pub fn in_use(self, shown: [bool; 5]) -> ListSort {
        if shown[self.col.index()] {
            self
        } else {
            ListSort {
                col: SortCol::Name,
                ascending: true,
            }
        }
    }
}

/// Display options → Rows.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Density {
    /// 38-point rows.
    #[default]
    Comfortable,
    /// 30-point rows.
    Compact,
}

/// Display options → Columns: the four besides Name.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct ListColumns {
    pub rate: bool,
    pub time_left: bool,
    pub size: bool,
    pub added: bool,
}

impl Default for ListColumns {
    fn default() -> Self {
        ListColumns {
            rate: true,
            time_left: true,
            size: true,
            added: true,
        }
    }
}

/// Below this list-pane width (points), Size and Added fold away (plan 14's Narrow).
pub const FOLD_W: f32 = 900.0;

/// Below these, beside a wide details pane, Time left folds too, then Transfer rate, and a row
/// keeps only its More button: the name keeps its room.
pub const TIGHT_LEFT_W: f32 = 540.0;
pub const TIGHT_RATE_W: f32 = 440.0;
pub const TIGHT_W: f32 = 360.0;

/// The width folds Size and Added away.
pub fn folded(width: f32) -> bool {
    width < FOLD_W
}

/// The columns a list this wide has room for, by [`SortCol::index`] (Display options says of
/// the others "hidden at this width").
pub fn room_for(width: f32) -> [bool; 5] {
    let wide = !folded(width);
    [
        true,
        width >= TIGHT_RATE_W,
        width >= TIGHT_LEFT_W,
        wide,
        wide,
    ]
}

/// The columns shown, by [`SortCol::index`]: Name always, the others as chosen, where there is
/// [`room_for`] them.
pub fn shown_columns(c: ListColumns, width: f32) -> [bool; 5] {
    let chosen = [true, c.rate, c.time_left, c.size, c.added];
    let room = room_for(width);
    std::array::from_fn(|k| chosen[k] && room[k])
}

/// A download's state as the list shows it (plan 14's state table).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    /// Running: downloading, joining, finishing, at a debrid service, or of unknown size.
    Downloading,
    /// A running torrent checking its files.
    Checking,
    Stopped,
    Waiting,
    /// An error whose address no longer works.
    ExpiredLink,
    Error,
    /// An error where the site sent a web page (wins over an expired link).
    WebPage,
    /// A finished torrent the session shares now.
    Sharing,
    Complete,
}

impl State {
    pub fn is_error(self) -> bool {
        matches!(self, State::Error | State::ExpiredLink | State::WebPage)
    }
}

/// `i`'s state; `sharing`: it is a finished torrent the session shares now (the torrent host's
/// phase Finished, as the row menu's `going` reads it).
pub fn state_of(i: &Item, sharing: bool) -> State {
    match i.status {
        Status::Downloading if i.live.is_some() && i.torrent_checking().is_some() => {
            State::Checking
        }
        Status::Downloading => State::Downloading,
        Status::Stopped => State::Stopped,
        Status::Queued => State::Waiting,
        Status::Error if i.got_web_page() => State::WebPage,
        Status::Error if i.wants_new_address() => State::ExpiredLink,
        Status::Error => State::Error,
        Status::Complete if sharing && i.torrent.is_some() => State::Sharing,
        Status::Complete => State::Complete,
    }
}

/// Does `view` hold a download in `state`?
pub fn in_view(view: View, state: State) -> bool {
    match view {
        View::All => true,
        View::Active => matches!(state, State::Downloading | State::Checking | State::Stopped),
        View::Sharing => state == State::Sharing,
        View::Waiting => state == State::Waiting,
        View::Errors => state.is_error(),
        View::Finished => state == State::Complete,
    }
}

/// Is a download of `kind` in `state` listed under `view` and `ty`? With Show finished off,
/// finished downloads are left out everywhere but the Finished tab (a sharing torrent is not
/// finished for this).
pub fn listed(
    view: View,
    ty: TypeFilter,
    show_finished: bool,
    kind: TypeFilter,
    state: State,
) -> bool {
    in_view(view, state)
        && (ty == TypeFilter::All || ty == kind)
        && (show_finished || view == View::Finished || state != State::Complete)
}

/// The header's counts: each tab's within the type set, each Type menu item's in every view,
/// before the type applies; both leave out finished downloads while Show finished is off (the
/// Finished tab keeps its count). Find doesn't change them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub tabs: [usize; 6],
    pub types: [usize; 4],
}

/// [`Counts`] in one pass over the downloads' (kind, state).
pub fn counts(
    rows: impl IntoIterator<Item = (TypeFilter, State)>,
    ty: TypeFilter,
    show_finished: bool,
) -> Counts {
    let mut c = Counts::default();
    for (kind, state) in rows {
        let hidden_finished = !show_finished && state == State::Complete;
        if !hidden_finished {
            c.types[0] += 1;
            c.types[kind.index()] += 1;
        }
        if ty != TypeFilter::All && ty != kind {
            continue;
        }
        for v in View::TABS {
            if listed(v, TypeFilter::All, show_finished, kind, state) {
                c.tabs[v.index()] += 1;
            }
        }
    }
    c
}

/// The view shown for the saved one: Sharing goes back to All while nothing of the type shares
/// (the saved choice stays, and returns when something shares again).
pub fn shown_view(saved: View, counts: &Counts) -> View {
    if saved == View::Sharing && counts.tabs[View::Sharing.index()] == 0 {
        View::All
    } else {
        saved
    }
}

/// The tabs the header shows: every one, Sharing only while something of the type shares.
pub fn tabs(counts: &Counts) -> Vec<View> {
    View::TABS
        .into_iter()
        .filter(|v| *v != View::Sharing || counts.tabs[v.index()] > 0)
        .collect()
}

/// All's groups, in order: Active, Sharing, Errors, Waiting, Finished.
pub fn group(state: State) -> u8 {
    match state {
        State::Downloading | State::Checking | State::Stopped => 0,
        State::Sharing => 1,
        State::Error | State::ExpiredLink | State::WebPage => 2,
        State::Waiting => 3,
        State::Complete => 4,
    }
}

/// What a row sorts by: the values as shown (None: shown empty, sorted last either way).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SortKey {
    pub name: String,
    pub rate: Option<f64>,
    pub time_left: Option<f64>,
    pub size: Option<u64>,
    /// The order of addition (ids only grow).
    pub added: u64,
}

/// The row's transfer rate as shown: a sharing torrent's upload, a receiving download's rate;
/// None when nothing moves.
pub fn shown_rate(i: &Item, state: State) -> Option<f64> {
    match state {
        State::Sharing => i.torrent.as_ref().map(|t| t.up_speed).filter(|r| *r > 0.0),
        // What it checks was there already: nothing comes.
        State::Checking => None,
        _ if i.live.is_some() && !i.past_last_byte() => Some(i.rate()).filter(|r| *r > 0.0),
        _ => None,
    }
}

/// Seconds left while it downloads with a size and data coming (the Time left column's).
pub fn seconds_left(i: &Item) -> Option<f64> {
    let total = i.size?;
    let rate = i.rate();
    let coming = !i.past_last_byte() && i.torrent_checking().is_none();
    (i.status == Status::Downloading && rate > 1.0 && coming)
        .then(|| total.saturating_sub(i.downloaded) as f64 / rate)
}

/// `i`'s sort key in `state`.
pub fn sort_key(i: &Item, state: State) -> SortKey {
    SortKey {
        name: i.file_name.to_lowercase(),
        rate: shown_rate(i, state),
        time_left: seconds_left(i),
        size: i.size,
        added: i.id,
    }
}

/// Order `a` before `b` by `sort`; empty values last in both directions; ties by order of
/// addition, newest first.
pub fn compare(a: &SortKey, b: &SortKey, sort: ListSort) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    fn opt<T: PartialOrd>(a: Option<T>, b: Option<T>, asc: bool) -> Ordering {
        match (a, b) {
            (Some(x), Some(y)) => {
                let o = x.partial_cmp(&y).unwrap_or(Ordering::Equal);
                if asc { o } else { o.reverse() }
            }
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (None, None) => Ordering::Equal,
        }
    }
    let dir = |o: Ordering| if sort.ascending { o } else { o.reverse() };
    let by = match sort.col {
        SortCol::Name => dir(a.name.cmp(&b.name)),
        SortCol::Rate => opt(a.rate, b.rate, sort.ascending),
        SortCol::TimeLeft => opt(a.time_left, b.time_left, sort.ascending),
        SortCol::Size => opt(a.size, b.size, sort.ascending),
        SortCol::Added => dir(a.added.cmp(&b.added)),
    };
    by.then_with(|| b.added.cmp(&a.added))
}

/// Sort `rows` (state, key, id) for `view`: All in its groups, each sorted; another view
/// sorted whole.
pub fn sort_rows<T>(rows: &mut [(State, SortKey, T)], view: View, sort: ListSort) {
    rows.sort_by(|(sa, ka, _), (sb, kb, _)| {
        let g = if view == View::All {
            group(*sa).cmp(&group(*sb))
        } else {
            std::cmp::Ordering::Equal
        };
        g.then_with(|| compare(ka, kb, sort))
    });
}

/// "45s", "22m", "3h 40m": the pill's and the rows' short durations.
pub fn short_duration(secs: f64) -> String {
    let s = secs.max(0.0).round() as u64;
    match s {
        0..60 => crate::i18n::fmt(crate::i18n::t("{n}s"), &[("n", &s.to_string())]),
        60..3600 => crate::i18n::fmt(
            // i18n: a short duration in minutes, "22m"
            crate::i18n::t("{n}m"),
            &[("n", &(s / 60).to_string())],
        ),
        _ => crate::i18n::fmt(
            // i18n: a short duration in hours and minutes, "3h 40m"
            crate::i18n::t("{h}h {m}m"),
            &[
                ("h", &(s / 3600).to_string()),
                ("m", &((s % 3600) / 60).to_string()),
            ],
        ),
    }
}

/// The same duration as said: "22 minutes", "3 hours 40 minutes".
pub fn spoken_duration(secs: f64) -> String {
    let s = secs.max(0.0).round() as u64;
    let (h, m) = (s / 3600, (s % 3600) / 60);
    let hours = crate::i18n::tn(h, "{n} hour", "{n} hours");
    let minutes = crate::i18n::tn(m, "{n} minute", "{n} minutes");
    match (h, m) {
        (0, 0) => crate::i18n::tn(s, "{n} second", "{n} seconds"),
        (0, _) => minutes,
        (_, 0) => hours,
        _ => format!("{hours} {minutes}"),
    }
}

/// The header's pill: the rate (or Idle), the time left after it, and the sentence of both, its
/// tooltip.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pill {
    pub rate: String,
    pub left: Option<String>,
    pub idle: bool,
    pub tip: String,
}

/// The pill for the running downloads' (download rate, seconds left): the total rate and the
/// longest time left; the rate alone when one of them has no time left; Idle with none.
/// Upload rates are not counted. `narrow`: the width drops the duration.
pub fn pill(running: &[(f64, Option<f64>)], narrow: bool) -> Pill {
    if running.is_empty() {
        return Pill {
            // i18n: the list's pill when nothing downloads
            rate: crate::i18n::t("Idle").to_owned(),
            left: None,
            idle: true,
            // i18n: the list's pill's tooltip when nothing downloads
            tip: crate::i18n::t("Idle: nothing is downloading").to_owned(),
        };
    }
    let total: f64 = running.iter().map(|r| r.0).sum();
    let rate = crate::model::rate(total);
    let in_total = crate::i18n::fmt(
        // i18n: the list's pill's tooltip: {rate} is every download's speed together
        crate::i18n::t("{rate} in total"),
        &[("rate", &rate)],
    );
    let longest = running
        .iter()
        .map(|r| r.1)
        .try_fold(0.0f64, |m, s| s.map(|s| m.max(s)));
    match longest {
        Some(secs) => Pill {
            rate,
            left: (!narrow).then(|| short_duration(secs)),
            idle: false,
            tip: crate::i18n::fmt(
                // i18n: the list's pill's tooltip: {total} is "8.4 MB/s in total", {time} how long until every download is done, "22 minutes"
                crate::i18n::t("{total}, everything done in about {time}"),
                &[("total", &in_total), ("time", &spoken_duration(secs))],
            ),
        },
        None => Pill {
            rate,
            left: None,
            idle: false,
            tip: in_total,
        },
    }
}

/// Stop asks first (Keep downloading, Stop anyway): a running file download whose server can't
/// resume (as the progress window's `stop_asks_first`).
pub fn cant_resume(i: &Item) -> bool {
    i.live.is_some()
        && i.resumable == Some(false)
        && i.torrent.is_none()
        && i.live_state().is_none()
        && i.finishing(false).is_none()
        && !i.past_last_byte()
}

/// What the Done window's background look found for a finished download (plan 14a's main-file
/// cache): its main file, a folder without one, its file gone, its folder gone too.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MainFile {
    Main,
    FolderOnly,
    Gone(String),
    FolderGone(String),
}

impl MainFile {
    /// Open (the file) can be offered: a main file, or not looked at yet.
    pub fn opens(main: Option<&MainFile>) -> bool {
        matches!(main, None | Some(MainFile::Main))
    }
}

/// A row's own commands (its hover commands, the dock's primary).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RowCmd {
    Stop,
    Resume,
    Retry,
    RefreshAddress,
    OpenInBrowser,
    StopSharing,
    Open,
    OpenFolder,
}

impl RowCmd {
    pub fn label(self) -> &'static str {
        match self {
            // i18n: a download's command: stop it
            RowCmd::Stop => "Stop",
            // i18n: a download's command: go on downloading it
            RowCmd::Resume => "Resume",
            // i18n: a failed download's command: try it again
            RowCmd::Retry => "Retry",
            RowCmd::RefreshAddress => "Refresh download address...",
            // i18n: a download's command: open its address in the web browser
            RowCmd::OpenInBrowser => "Open in browser",
            // i18n: a finished torrent's command: stop sending it to other peers
            RowCmd::StopSharing => "Stop sharing",
            // i18n: verb: opens the downloaded file
            RowCmd::Open => "Open",
            RowCmd::OpenFolder => "Open folder",
        }
    }

    /// Its icon (plan 14's Icons: the toolbar's and the menus' own).
    pub fn icon(self) -> &'static str {
        match self {
            RowCmd::Stop | RowCmd::StopSharing => "tb-stop",
            RowCmd::Resume => "tb-resume",
            RowCmd::Retry | RowCmd::RefreshAddress => "gx-refresh",
            RowCmd::OpenInBrowser | RowCmd::Open => "gx-external",
            RowCmd::OpenFolder => "cat-folder-open",
        }
    }
}

/// The state's primary command (the state table's last column); a finished download without a
/// main file, or whose file is gone, has Open folder.
pub fn primary(state: State, main: Option<&MainFile>) -> RowCmd {
    match state {
        State::Downloading | State::Checking => RowCmd::Stop,
        State::Stopped | State::Waiting => RowCmd::Resume,
        State::ExpiredLink => RowCmd::RefreshAddress,
        State::Error => RowCmd::Retry,
        State::WebPage => RowCmd::OpenInBrowser,
        State::Sharing => RowCmd::StopSharing,
        State::Complete if MainFile::opens(main) => RowCmd::Open,
        State::Complete => RowCmd::OpenFolder,
    }
}

/// A row's hover commands, before More: the state table's, Open folder alone for a finished
/// download that can't open its file. `docked`: its dock is open, which drops the primary
/// (from 14c).
pub fn hover_commands(state: State, main: Option<&MainFile>, docked: bool) -> Vec<RowCmd> {
    let mut v = match state {
        State::Downloading | State::Checking => vec![RowCmd::Stop, RowCmd::OpenFolder],
        State::Stopped => vec![RowCmd::Resume, RowCmd::OpenFolder],
        State::Waiting => vec![RowCmd::Resume],
        State::ExpiredLink => vec![RowCmd::RefreshAddress],
        State::Error => vec![RowCmd::Retry],
        State::WebPage => vec![RowCmd::OpenInBrowser],
        State::Sharing => vec![RowCmd::StopSharing, RowCmd::OpenFolder],
        State::Complete if MainFile::opens(main) => vec![RowCmd::Open, RowCmd::OpenFolder],
        State::Complete => vec![RowCmd::OpenFolder],
    };
    if docked {
        let p = primary(state, main);
        v.retain(|c| *c != p);
    }
    v
}

/// One selected download, as the selection bar and the multi-row menu weigh it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Picked {
    /// It runs (`Item::live`).
    pub running: bool,
    /// Resume can start it (`Item::can_start`: stopped, waiting, in error, a finished gallery).
    pub can_start: bool,
    pub sharing: bool,
    pub in_queue: bool,
    /// Running, stopped, waiting or in error.
    pub unfinished: bool,
    /// Its server can't resume (Stop asks first).
    pub cant_resume: bool,
}

/// The selection bar's commands, the union of what the rows allow.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BarCmds {
    pub stop: bool,
    pub resume: bool,
    pub stop_sharing: bool,
    pub remove_from_queue: bool,
    pub add_to_queue: bool,
    /// Delete is always there, enabled while one of them is idle (not running).
    pub delete: bool,
    /// How many of the running ones can't resume (Stop's confirm).
    pub cant_resume: usize,
}

pub fn bar_cmds(rows: &[Picked]) -> BarCmds {
    let any = |f: fn(&Picked) -> bool| rows.iter().any(f);
    BarCmds {
        stop: any(|p| p.running),
        resume: any(|p| p.can_start),
        stop_sharing: any(|p| p.sharing),
        remove_from_queue: any(|p| p.in_queue),
        add_to_queue: any(|p| p.unfinished && !p.in_queue),
        delete: any(|p| !p.running),
        cant_resume: rows.iter().filter(|p| p.running && p.cant_resume).count(),
    }
}

/// What the list shows when it has no rows, in precedence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Empty {
    /// No downloads at all.
    FirstStart,
    /// Rows of this view and type exist, Find hides them all.
    NoMatch,
    /// Rows exist, Show finished hides them all.
    OnlyFinished,
    Nothing,
}

/// The empty state: `any`: there is a download; `before_find`: the view and type list some
/// before Find; `finished_hidden`: Show finished off hides some of the view and type.
pub fn empty(any: bool, before_find: bool, finished_hidden: bool) -> Empty {
    if !any {
        Empty::FirstStart
    } else if before_find {
        Empty::NoMatch
    } else if finished_hidden {
        Empty::OnlyFinished
    } else {
        Empty::Nothing
    }
}

/// "Nothing here" / "Nothing here among videos"; "Only finished downloads" (… "among videos").
pub fn empty_title(e: Empty, ty: TypeFilter) -> String {
    let among = |plain: &str, with: &str| match ty.among() {
        None => crate::i18n::t(plain).to_owned(),
        Some(kind) => crate::i18n::fmt(crate::i18n::t(with), &[("kind", crate::i18n::t(kind))]),
    };
    match e {
        // i18n: title in the empty download list when there are no downloads at all
        Empty::FirstStart => crate::i18n::t("No downloads yet").to_owned(),
        Empty::NoMatch => String::new(),
        Empty::OnlyFinished => among(
            // i18n: title in the empty download list when Show finished downloads is off and only finished ones are here
            "Only finished downloads",
            // i18n: as "Only finished downloads", with a type set; {kind} is "videos", "torrents" or "web files"
            "Only finished downloads among {kind}",
        ),
        Empty::Nothing => among(
            // i18n: title in the empty download list when this view has no downloads
            "Nothing here",
            // i18n: as "Nothing here", with a type set; {kind} is "videos", "torrents" or "web files"
            "Nothing here among {kind}",
        ),
    }
}

/// Where the list goes to show a download it doesn't show (a start, a tray item, Find Next):
/// the view to All and the type to All types when either hides it, and Find cleared when it
/// does; then, Show finished off and it finished, the Finished view. (view, type, clear Find).
pub fn reveal(
    view: View,
    ty: TypeFilter,
    find_hides: bool,
    show_finished: bool,
    kind: TypeFilter,
    state: State,
) -> (View, TypeFilter, bool) {
    let (mut v, mut t) = (view, ty);
    if !listed(v, t, true, kind, state) {
        v = View::All;
        t = TypeFilter::All;
    }
    if !show_finished && state == State::Complete && v != View::Finished {
        v = View::Finished;
    }
    (v, t, find_hides)
}

/// The Added column: the time for today, else a short date, with the year when it isn't this
/// year's ("08:31", "Nov 19", "Nov 19, 2025").
pub fn added_text(added: chrono::NaiveDateTime, now: chrono::NaiveDateTime) -> String {
    use chrono::Datelike;
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let month = crate::i18n::t(MONTHS[added.month0() as usize]);
    if added.date() == now.date() {
        added.format("%H:%M").to_string()
    } else if added.year() == now.year() {
        format!("{month} {}", added.day())
    } else {
        format!("{month} {}, {}", added.day(), added.year())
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

    #[test]
    fn each_state_is_in_its_view_and_all() {
        for s in STATES {
            assert!(in_view(View::All, s));
            let views: Vec<View> = View::TABS[1..]
                .iter()
                .copied()
                .filter(|v| in_view(*v, s))
                .collect();
            let want = match s {
                State::Downloading | State::Checking | State::Stopped => View::Active,
                State::Waiting => View::Waiting,
                State::ExpiredLink | State::Error | State::WebPage => View::Errors,
                State::Sharing => View::Sharing,
                State::Complete => View::Finished,
            };
            assert_eq!(views, [want], "{s:?}");
        }
    }

    #[test]
    fn each_kind_is_in_its_type_only() {
        for kind in [TypeFilter::Web, TypeFilter::Video, TypeFilter::Torrent] {
            for ty in TypeFilter::ALL {
                for s in STATES {
                    let want = ty == TypeFilter::All || ty == kind;
                    assert_eq!(listed(View::All, ty, true, kind, s), want);
                }
            }
        }
    }

    #[test]
    fn show_finished_off_leaves_finished_out_but_of_finished() {
        let k = TypeFilter::Web;
        assert!(!listed(
            View::All,
            TypeFilter::All,
            false,
            k,
            State::Complete
        ));
        assert!(listed(
            View::Finished,
            TypeFilter::All,
            false,
            k,
            State::Complete
        ));
        // A sharing torrent isn't finished for this switch.
        assert!(listed(
            View::All,
            TypeFilter::All,
            false,
            TypeFilter::Torrent,
            State::Sharing
        ));
    }

    #[test]
    fn counts_within_the_type_and_the_type_menu_before_it() {
        use TypeFilter::*;
        let rows = [
            (Web, State::Downloading),
            (Video, State::Stopped),
            (Torrent, State::Sharing),
            (Web, State::Complete),
            (Video, State::Complete),
            (Web, State::Error),
            (Torrent, State::Waiting),
        ];
        let c = counts(rows, Video, true);
        assert_eq!(c.tabs, [2, 1, 0, 0, 0, 1]);
        assert_eq!(c.types, [7, 3, 2, 2]);
        // Show finished off: finished rows leave All, the type menu's counts; Finished keeps.
        let c = counts(rows, All, false);
        assert_eq!(c.tabs, [5, 2, 1, 1, 1, 2]);
        assert_eq!(c.types, [5, 2, 1, 2]);
    }

    #[test]
    fn sharing_shows_only_while_something_shares_and_its_choice_is_kept() {
        let none = counts(
            [(TypeFilter::Web, State::Downloading)],
            TypeFilter::All,
            true,
        );
        assert_eq!(shown_view(View::Sharing, &none), View::All);
        assert!(!tabs(&none).contains(&View::Sharing));
        let one = counts(
            [(TypeFilter::Torrent, State::Sharing)],
            TypeFilter::All,
            true,
        );
        assert_eq!(shown_view(View::Sharing, &one), View::Sharing);
        assert!(tabs(&one).contains(&View::Sharing));
        // None of the type shares: hidden too.
        let video = counts(
            [(TypeFilter::Torrent, State::Sharing)],
            TypeFilter::Video,
            true,
        );
        assert_eq!(shown_view(View::Sharing, &video), View::All);
    }

    #[test]
    fn the_sort_defaults_its_first_directions_and_reverses() {
        assert_eq!(
            ListSort::default(),
            ListSort {
                col: SortCol::Added,
                ascending: false
            }
        );
        let s = ListSort::default().clicked(SortCol::Name);
        assert!(s.ascending);
        assert!(!s.clicked(SortCol::Name).ascending);
        assert!(ListSort::default().clicked(SortCol::TimeLeft).ascending);
        assert!(!ListSort::default().clicked(SortCol::Size).ascending);
        assert!(!ListSort::default().clicked(SortCol::Rate).ascending);
        // Added again: reversed, oldest first.
        assert!(ListSort::default().clicked(SortCol::Added).ascending);
    }

    #[test]
    fn a_hidden_sort_column_falls_back_to_name_and_comes_back() {
        let by_size = ListSort {
            col: SortCol::Size,
            ascending: false,
        };
        let name = ListSort {
            col: SortCol::Name,
            ascending: true,
        };
        let cols = ListColumns::default();
        assert_eq!(by_size.in_use(shown_columns(cols, 1200.0)), by_size);
        // Folded at 899, shown at 900.
        assert_eq!(by_size.in_use(shown_columns(cols, 899.0)), name);
        assert_eq!(by_size.in_use(shown_columns(cols, 900.0)), by_size);
        let off = ListColumns {
            size: false,
            ..cols
        };
        assert_eq!(by_size.in_use(shown_columns(off, 1200.0)), name);
    }

    #[test]
    fn the_fold_at_899_and_900_points() {
        let c = ListColumns::default();
        assert_eq!(shown_columns(c, 899.0), [true, true, true, false, false]);
        assert_eq!(shown_columns(c, 900.0), [true; 5]);
        assert!(folded(899.0) && !folded(900.0));
        // Beside a wide details pane: Time left goes, then the rate; the name stays.
        assert_eq!(shown_columns(c, 539.0), [true, true, false, false, false]);
        assert_eq!(shown_columns(c, 439.0), [true, false, false, false, false]);
    }

    fn key(added: u64, rate: Option<f64>, left: Option<f64>) -> SortKey {
        SortKey {
            name: format!("f{added}"),
            rate,
            time_left: left,
            size: Some(added * 10),
            added,
        }
    }

    #[test]
    fn empty_values_sort_last_both_ways() {
        let rows = || {
            vec![
                (State::Stopped, key(1, None, None), 1),
                (State::Downloading, key(2, Some(5.0), Some(30.0)), 2),
                (State::Downloading, key(3, Some(9.0), Some(10.0)), 3),
            ]
        };
        for asc in [true, false] {
            for col in [SortCol::Rate, SortCol::TimeLeft] {
                let mut r = rows();
                sort_rows(
                    &mut r,
                    View::Active,
                    ListSort {
                        col,
                        ascending: asc,
                    },
                );
                assert_eq!(r[2].2, 1, "{col:?} {asc}");
            }
        }
        let mut r = rows();
        sort_rows(
            &mut r,
            View::Active,
            ListSort {
                col: SortCol::Rate,
                ascending: false,
            },
        );
        assert_eq!(r.iter().map(|x| x.2).collect::<Vec<_>>(), [3, 2, 1]);
    }

    #[test]
    fn all_lists_its_groups_in_order_each_sorted() {
        let mut r = vec![
            (State::Complete, key(1, None, None), 1),
            (State::Waiting, key(2, None, None), 2),
            (State::Error, key(3, None, None), 3),
            (State::Sharing, key(4, None, None), 4),
            (State::Stopped, key(5, None, None), 5),
            (State::Downloading, key(6, None, None), 6),
        ];
        sort_rows(&mut r, View::All, ListSort::default());
        assert_eq!(
            r.iter().map(|x| x.2).collect::<Vec<_>>(),
            [6, 5, 4, 3, 2, 1]
        );
        // Another view: by the sort alone.
        sort_rows(
            &mut r,
            View::Finished,
            ListSort {
                col: SortCol::Added,
                ascending: true,
            },
        );
        assert_eq!(
            r.iter().map(|x| x.2).collect::<Vec<_>>(),
            [1, 2, 3, 4, 5, 6]
        );
    }

    #[test]
    fn the_pill_totals_and_takes_the_longest_time_left() {
        let mb = 1024.0 * 1024.0;
        let p = pill(&[(4.0 * mb, Some(600.0)), (4.4 * mb, Some(1320.0))], false);
        let total = crate::model::rate(8.4 * mb);
        assert_eq!((&p.rate, p.left.as_deref()), (&total, Some("22m")));
        assert_eq!(
            p.tip,
            format!("{total} in total, everything done in about 22 minutes")
        );
        let long = pill(&[(mb, Some(3.0 * 3600.0 + 40.0 * 60.0))], false);
        assert_eq!(long.left.as_deref(), Some("3h 40m"));
        assert!(long.tip.ends_with("3 hours 40 minutes"));
        // One without a time left: the rate only.
        let r = pill(&[(4.0 * mb, Some(600.0)), (4.4 * mb, None)], false);
        assert_eq!(
            (r.rate.clone(), r.left, r.tip),
            (total.clone(), None, format!("{total} in total"))
        );
        // Narrow: no duration.
        let narrow = pill(&[(mb, Some(60.0))], true);
        assert_eq!((narrow.rate, narrow.left), (crate::model::rate(mb), None));
        let idle = pill(&[], false);
        assert_eq!(
            (idle.rate.as_str(), idle.idle, idle.tip.as_str()),
            ("Idle", true, "Idle: nothing is downloading")
        );
    }

    #[test]
    fn the_primary_and_hover_commands_by_state() {
        use RowCmd::*;
        assert_eq!(
            hover_commands(State::Downloading, None, false),
            [Stop, OpenFolder]
        );
        assert_eq!(
            hover_commands(State::Checking, None, false),
            [Stop, OpenFolder]
        );
        assert_eq!(
            hover_commands(State::Stopped, None, false),
            [Resume, OpenFolder]
        );
        assert_eq!(hover_commands(State::Waiting, None, false), [Resume]);
        assert_eq!(
            hover_commands(State::ExpiredLink, None, false),
            [RefreshAddress]
        );
        assert_eq!(hover_commands(State::Error, None, false), [Retry]);
        assert_eq!(hover_commands(State::WebPage, None, false), [OpenInBrowser]);
        assert_eq!(
            hover_commands(State::Sharing, None, false),
            [StopSharing, OpenFolder]
        );
        // Not looked at yet: plain Open.
        assert_eq!(
            hover_commands(State::Complete, None, false),
            [Open, OpenFolder]
        );
        let main = MainFile::Main;
        assert_eq!(
            hover_commands(State::Complete, Some(&main), false),
            [Open, OpenFolder]
        );
        for no in [
            MainFile::FolderOnly,
            MainFile::Gone("x".into()),
            MainFile::FolderGone("y".into()),
        ] {
            assert_eq!(
                hover_commands(State::Complete, Some(&no), false),
                [OpenFolder]
            );
            assert_eq!(primary(State::Complete, Some(&no)), OpenFolder);
        }
        // Its dock open: the primary goes.
        assert_eq!(hover_commands(State::Downloading, None, true), [OpenFolder]);
        assert_eq!(primary(State::Sharing, None), StopSharing);
    }

    #[test]
    fn the_bar_offers_the_union_and_deletes_idle_rows_only() {
        let running = Picked {
            running: true,
            unfinished: true,
            cant_resume: true,
            ..Picked::default()
        };
        let stopped_queued = Picked {
            can_start: true,
            unfinished: true,
            in_queue: true,
            ..Picked::default()
        };
        let sharing = Picked {
            sharing: true,
            ..Picked::default()
        };
        let b = bar_cmds(&[running, stopped_queued, sharing]);
        assert_eq!(
            b,
            BarCmds {
                stop: true,
                resume: true,
                stop_sharing: true,
                remove_from_queue: true,
                add_to_queue: true,
                delete: true,
                cant_resume: 1,
            }
        );
        // Two running: Delete is there but disabled; no queue to leave.
        let b = bar_cmds(&[running, running]);
        assert!(b.stop && !b.delete && !b.remove_from_queue && b.add_to_queue);
        assert_eq!(b.cant_resume, 2);
        // A sharing torrent alone is idle: deletable in one step.
        assert!(bar_cmds(&[sharing]).delete);
        assert!(!bar_cmds(&[sharing]).add_to_queue);
    }

    #[test]
    fn the_empty_states_in_precedence() {
        assert_eq!(empty(false, true, true), Empty::FirstStart);
        assert_eq!(empty(true, true, true), Empty::NoMatch);
        assert_eq!(empty(true, false, true), Empty::OnlyFinished);
        assert_eq!(empty(true, false, false), Empty::Nothing);
        assert_eq!(
            empty_title(Empty::Nothing, TypeFilter::Video),
            "Nothing here among videos"
        );
        assert_eq!(empty_title(Empty::Nothing, TypeFilter::All), "Nothing here");
        assert_eq!(
            empty_title(Empty::OnlyFinished, TypeFilter::Torrent),
            "Only finished downloads among torrents"
        );
    }

    #[test]
    fn a_hidden_download_is_revealed_by_the_least_change() {
        use TypeFilter::*;
        // Shown already: nothing changes but Find.
        assert_eq!(
            reveal(View::Active, Web, false, true, Web, State::Stopped),
            (View::Active, Web, false)
        );
        // The view hides it: All, All types.
        assert_eq!(
            reveal(View::Errors, Video, true, true, Video, State::Stopped),
            (View::All, All, true)
        );
        // The type hides it.
        assert_eq!(
            reveal(View::All, Torrent, false, true, Web, State::Downloading),
            (View::All, All, false)
        );
        // Show finished off and it finished: the Finished view.
        assert_eq!(
            reveal(View::All, All, false, false, Web, State::Complete),
            (View::Finished, All, false)
        );
    }

    #[test]
    fn added_shows_the_time_today_a_date_this_year_and_the_year_before() {
        let at = |s: &str| chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").unwrap();
        let now = at("2026-11-23 12:00");
        assert_eq!(added_text(at("2026-11-23 08:31"), now), "08:31");
        assert_eq!(added_text(at("2026-11-19 08:31"), now), "Nov 19");
        assert_eq!(added_text(at("2025-11-19 08:31"), now), "Nov 19, 2025");
    }

    #[test]
    fn the_defaults() {
        let s = crate::settings::Settings::default();
        assert_eq!(s.saved_view, View::All);
        assert_eq!(s.type_filter, TypeFilter::All);
        assert_eq!(s.list_sort, ListSort::default());
        assert_eq!(s.row_density, Density::Comfortable);
        assert_eq!(s.list_columns, ListColumns::default());
        assert!(s.show_finished);
    }
}
