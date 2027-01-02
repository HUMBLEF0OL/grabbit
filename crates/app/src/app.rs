//! The main window (notes/ui-spec/main-window.md): menu bar, toolbar, the download list with its
//! view tabs and Type menu (plan 14a), plus the download actions behind them.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use base64::Engine as _;
use egui::{Pos2, Ui, pos2};
use mdm_engine::state::state_path;
use mdm_engine::{Destination, Download, Options, Request};
use reqwest::header::{AUTHORIZATION, HeaderMap, HeaderValue};

use crate::adddlg::AddWindow;
use crate::chrome::{
    self, MenuBarEvent, MenuEntry, MenuKind, PopupResult, ShellIcons, ToolbarEvent,
};
use crate::dialogs::{self, FileInfo, Outcome, Start};
use crate::icons::Icon;
use crate::list;
use crate::model::{self, Category, Item, Live, Status};
use crate::progress::{self, Progress};
use crate::queue::{self, Member, Queue};
use crate::settings::Settings;
use crate::store;
use crate::views::{self, ListSort, SortCol, State, TypeFilter, View};
use crate::winui;
use mdm_ipc as ipc;

/// Why a download starts (`App::start`): a new one (its caller shows its row and opens its dock,
/// `App::reveal`), a Resume (the list and the dock stay as they are), or quietly (a queue, the
/// Scheduler, a restart, several added at once). While the main window is hidden in the tray, a
/// new one and a Resume join the flyout, which opens by itself (plan 14f); a quiet one doesn't.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Show {
    New,
    Resume,
    None,
}

impl Show {
    /// For one just added: an unattended one (a paired device's, an RSS rule's) shows nothing.
    fn added(quiet: bool) -> Show {
        if quiet { Show::None } else { Show::New }
    }
}

/// A finished download's look still running: what it found, once it comes.
type MainLook = std::sync::Arc<std::sync::Mutex<Option<(views::MainFile, dialogs::Opens)>>>;

/// How the details dock is shown (plan 14c).
#[derive(Default)]
struct Dock {
    /// The right part's tab chosen: kept as the subject changes.
    tab: progress::dock::Tab,
    /// The keys go to one of its controls as it is next drawn.
    focus: Option<progress::dock::Focus>,
    /// Opened or moved by a click: it keeps its height (none when closed) until then, once the
    /// click can't be a double-click's first (the row under the pointer doesn't move between
    /// the two).
    from: Option<f64>,
    /// Its height last frame: the subject's row is scrolled clear when it grows.
    height: f32,
    /// When it opened (egui's clock, seconds), while it comes up; none once it is there.
    opened: Option<f64>,
    /// Where it was drawn, and its primary command, on screen.
    at: Option<egui::Rect>,
    primary: Option<egui::Rect>,
    /// Its controls Tab stops at, in order, as last drawn.
    ids: Vec<egui::Id>,
}

/// What was being added when its address turned out to be in the list already.
enum Pending {
    /// From the browser or the command line.
    Command(Box<ipc::Command>),
    /// From Add URL.
    Url(dialogs::NewUrl),
    /// A video from Download video from a page, or the browser's quality menu (`true`), with
    /// the menu's look-up: it goes with the new download only, never to the one already there.
    Video(Box<crate::videodlg::VideoAdd>, bool),
}

/// A click that can't be a double-click's first any more: egui's own time between the two.
const DOUBLE_CLICK: f64 = 0.3;

/// The list pane's header band (its view tabs, Type, the pill, Display options).
const LIST_HEADER_H: f32 = crate::listbars::HEADER_H;

/// Where a popup menu opens, on screen.
#[derive(Clone, Copy, Debug, PartialEq)]
enum MenuAt {
    /// At a point (a right-click on blank space, a toolbar arrow).
    Point(Pos2),
    /// Under a button, from its leading edge.
    Under(egui::Rect),
    /// Over a button of the selection bar.
    Over(egui::Rect),
    /// At a row, to its trailing edge: under it, or over it where the screen ends.
    Row(egui::Rect),
}

/// Stop asked about downloads whose server can't resume, until it is answered.
struct StopAsk {
    /// The ones that can't resume, and the others (stopped either way).
    ask: Vec<u64>,
    rest: Vec<u64>,
    text: String,
    /// It was for a selection of several: asked at the selection bar's Stop, else at its row's.
    at_bar: bool,
    /// The stop that had the keys: they go back to it.
    from: crate::panes::Stop,
    /// The question at the Stop pressed, in the list (plan 14b)...
    at: crate::listbars::Popover,
    /// ...or a window, while Options' page is in the list's place.
    window: dialogs::Confirm,
}

/// How long a passing note stays in the status strip (plan 12a, E3).
const STRIP_NOTE: Duration = Duration::from_secs(6);

/// The status strip's passing note at `now`, with how long it has left; None once its time is
/// up.
fn strip_note_now(note: &Option<(String, Instant)>, now: Instant) -> Option<(&str, Duration)> {
    let (text, until) = note.as_ref()?;
    let left = until.checked_duration_since(now).filter(|d| !d.is_zero())?;
    Some((text.as_str(), left))
}

/// A video already in the list as `page` in quality `selector` (another quality of the same page
/// is another download, not a duplicate).
fn same_video(item: &Item, page: &url::Url, selector: &str) -> bool {
    item.url == *page && item.video.as_ref().is_some_and(|v| v.selector == selector)
}

/// The quality menu's answer for its choice after the duplicate check (`added`: it went on as a
/// new download): started or queued; else `sent` (the one already there was opened or resumed,
/// or the app asks what to do in its Duplicate window, or looks at its finished file first),
/// which the extension shows as sent to the app.
fn menu_state(added: bool, start_now: bool) -> &'static str {
    use ipc::api::lookup;
    match (added, start_now) {
        (true, true) => lookup::STARTED,
        (true, false) => lookup::QUEUED,
        (false, _) => lookup::SENT,
    }
}

/// The menu's look-up for a video being added: it goes with a download started now only, and
/// only while fresh ([`crate::videolookup::TTL`], as at its start): a question answered long
/// after, or a download queued, looks the page up afresh.
fn kept_lookup(
    preloaded: Option<mdm_tools::video::Preloaded>,
    goes: VideoGoes,
    now: Instant,
) -> Option<mdm_tools::video::Preloaded> {
    preloaded.filter(|p| {
        goes == VideoGoes::Start
            && now.saturating_duration_since(p.slot.born()) < crate::videolookup::TTL
    })
}

/// Where a video just added goes ([`video_goes`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum VideoGoes {
    /// Downloading now, its details open.
    Start,
    /// Into the queue the selection panel asks for (Options → Downloads).
    AskQueue,
    /// Into the main queue, nothing asked.
    MainQueue,
}

/// Where a video added goes: Download Now (`start_now`) starts it; Later asks which queue when
/// Options say so (`queue_panel`). A choice made in the browser's quality menu (`from_menu`,
/// with Options' "only add to the queue") asks nothing in the app's window, which the browser's
/// choice doesn't open: it goes into the main queue, as the browser's own downloads do then.
/// Never in no queue at all, which a cancelled panel would leave it.
fn video_goes(start_now: bool, from_menu: bool, queue_panel: bool) -> VideoGoes {
    if start_now {
        VideoGoes::Start
    } else if queue_panel && !from_menu {
        VideoGoes::AskQueue
    } else {
        VideoGoes::MainQueue
    }
}

/// A finished download's file looked at beside the window for the duplicate check (#342): a
/// file on a network share that doesn't answer, or a sleeping drive, held the window for as long
/// as it took (21 s for a share that is off, upstream issue 1229). The adds of its address wait
/// for the answer, then go through the check again with it.
struct GoneLook {
    dup: u64,
    dest: PathBuf,
    answer: std::sync::mpsc::Receiver<bool>,
    waiting: Vec<Pending>,
}

/// How a finished file is looked at for [`GoneLook`] (`model::finished_file_gone`; a test's).
type GoneCheck = std::sync::Arc<dyn Fn(&std::path::Path) -> bool + Send + Sync>;

/// Menu, toolbar and context-menu commands.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Cmd {
    /// Add: the Add window, the clipboard's links in it (the toolbar's Add, Ctrl+N).
    AddUrl,
    /// Add ▾ → Add from the clipboard (Ctrl+V with nothing focused): the copied text in the
    /// paste bar, or in the Add window when it holds several links or the bar is hidden.
    AddFromClipboard,
    /// Help → a page of the website (`""` = home).
    HelpPage(&'static str),
    Shortcuts,
    ReportProblem,
    CheckUpdates,
    About,
    TellFriend,
    /// Help → Support MDM: `help::SPONSORS` in the browser.
    Support,
    Exit,
    Stop,
    Remove,
    /// Shift+Delete: Remove with its files box ("Also move the file to the Recycle Bin") ticked.
    RemoveWithFiles,
    Resume,
    StopAll,
    DeleteCompleted,
    /// Start / stop a queue (index into `App::queues`).
    StartQueue(usize),
    StopQueue(usize),
    /// Tasks → Show drop target (shown / hidden); the drop target's Show main window.
    ToggleDropTarget,
    ShowMain,
    /// Tasks → Export / Import (D-021): IDM's export file (.ef2) or a text file.
    Export {
        ef2: bool,
    },
    Import {
        ef2: bool,
    },
    /// Download again from the start (File menu, right-click), after asking.
    Redownload,
    /// Move the file or rename it (right-click, Ctrl+M).
    MoveRename,
    /// Add category (D-021); Delete, from Options → Save to (plan 14a) and `/show
    /// category-delete`.
    AddCategory,
    DeleteCategory(Category),
    /// The chosen downloads in no queue, into this one.
    AddToQueue(usize),
    /// The chosen downloads in a queue, out of it and into this one.
    MoveToQueue(usize),
    RemoveFromQueue,
    /// The list's view tabs and Type menu (plan 14a).
    SetView(View),
    SetType(TypeFilter),
    /// A column head (the Sort toolbar) or View → Arrange files: sort by it (again: reversed).
    SortBy(SortCol),
    /// Display options: Rows, a column shown or not (by slot), Show finished downloads.
    Density(views::Density),
    ToggleListColumn(usize),
    ToggleShowFinished,
    /// An empty view's Show everything: All, All types.
    ShowEverything,
    /// A web page error's Open in browser: its address in the browser.
    OpenInBrowser,
    /// The first start's Get the browser extension: Options → Browser extension.
    GetExtension,
    /// The selection bar's ×: nothing selected.
    ClearSelection,
    /// The status bar's light/dark button (1.0.1; was View → Dark Mode support and Always dark).
    ToggleMode,
    /// View → Paste bar (plan 06).
    TogglePasteBar,
    /// View → Theme → a theme (#45): a built-in's id or a theme file's name.
    Theme(&'static str),
    /// View → Theme → Open themes folder.
    OpenThemesFolder,
    /// View → Theme → Add a theme file: a theme or a Base16 or pywal colour scheme, copied
    /// into the themes folder and picked.
    AddThemeFile,
    /// View → Draw with → OpenGL / Direct3D, Vulkan or Metal (#89, #206), from the next start.
    DrawWith(crate::renderer::Api),
    /// View → Interface size → a size in percent (#262).
    InterfaceSize(u16),
    Open,
    OpenWith,
    OpenFolder,
    Properties,

    /// Downloads → Speed Limiter.
    LimiterOn,
    LimiterOff,
    LimiterSettings,
    /// Downloads → Scheduler (also the toolbar button).
    Scheduler,
    /// Downloads → Options (also the toolbar button).
    Options,
    /// File → Add batch download (true: from the clipboard).
    Batch(bool),
    /// Tasks → Download video from a page… (yt-dlp, M9).
    VideoPage,
    /// Add torrent → Add magnet link… (M15): the Add torrent dialog, empty or with the
    /// clipboard's magnet.
    AddMagnet,
    /// Add torrent → Open torrent file…: pick a .torrent, then the Add torrent dialog.
    OpenTorrentFile,
    /// A torrent's details, Files and Trackers (#39): read every piece again; ask the trackers again; add
    /// trackers (a window); right-click: copy its magnet link.
    TorrentRecheck,
    TorrentReannounce,
    /// The details' Files tab: Download in order, and its first and last pieces first (#39).
    TorrentInOrder,
    TorrentEndsFirst,
    TorrentAddTrackers,
    TorrentCopyMagnet,
    /// The dock's Open menu (plan 14c): one of the files it lists, and its Open with....
    OpenListed(usize),
    OpenListedWith,
    /// Right-click → Stop sharing / Start sharing (plan 13b): a finished torrent's
    /// sharing, kept for it (Settings' `torrent_unshared`).
    TorrentSharing(bool),
    /// Tasks → RSS feeds… (also the Add Torrent button's arrow), #39: true opens it on its
    /// Download rules tab.
    RssFeeds(bool),
    /// Right-click → Refresh download address: open the source page, edit the address.
    RefreshAddress,
    /// Right-click → Copy address (Ctrl+C with nothing focused): the chosen downloads'
    /// addresses, torrents left out (they have Copy magnet link).
    CopyAddress,
    /// Right-click → Verify checksum… (beyond IDM).
    VerifyChecksum,
    /// Right-click → Extract (beyond IDM, #37): a finished archive, into its folder.
    Extract,
    /// Tasks → Link grabber… (#37): the window, empty (links pasted in) or as it is.
    LinkGrabber,
    /// Downloads → Find (Ctrl-F) / Find next (F3).
    Find,
    FindNext,
    /// Shift+F3: the match before the selection.
    FindPrevious,
    /// An empty list's "Clear search": the title bar's Find field emptied.
    ClearSearch,
    /// Every download the list shows (Ctrl+A).
    SelectAll,
    None,
}

/// What an RSS fetch or look-up sends back to the app (`App::rss_tick`).
enum RssEvent {
    Fetched(u64, Result<crate::rss::Parsed, String>),
    /// An article a rule took, looked up: what its torrent holds.
    Looked {
        rule: u64,
        feed: u64,
        title: String,
        res: Result<mdm_torrent::Meta, String>,
    },
}

/// A download's standing (a gone one counts as complete: nothing to start).
fn member_in(members: &std::collections::HashMap<u64, Member>, id: u64) -> Member {
    members.get(&id).copied().unwrap_or(Member::Complete)
}

/// What Stop All stops (#1164): every queue that runs (the main queue, synchronization queues,
/// the user's: one left running would start its next download as soon as this one stopped),
/// with its downloads; then, by hand, the other downloads that run (`live`) or would start
/// again by themselves (`pending`), each once. A running queue's downloads aren't stopped by
/// hand: starting the queue again, by hand or on its schedule, goes on with them.
fn stop_all_plan(
    queues: &[Queue],
    live: impl IntoIterator<Item = u64>,
    pending: impl IntoIterator<Item = u64>,
) -> (Vec<usize>, Vec<u64>) {
    let running: Vec<usize> = (0..queues.len()).filter(|q| queues[*q].running).collect();
    let in_running = |id: &u64| running.iter().any(|q| queues[*q].items.contains(id));
    let mut ids: Vec<u64> = Vec::new();
    for id in live.into_iter().chain(pending) {
        if !in_running(&id) && !ids.contains(&id) {
            ids.push(id);
        }
    }
    (running, ids)
}

/// Why the app stops a running download by itself, to start it again later.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AutoStop {
    /// The network adapter changed or went away (#35).
    Adapter,
    /// The download limit was reached (Scheduler).
    Quota,
    /// A new speed limit for a helper program, taken only as it starts (#708).
    SpeedLimit,
}

/// The app's own stop (`why`) leaves this download running: a live stream's recording being
/// saved (a stop does nothing to it, and a start after a save that failed would record over what
/// is left of it), and, for a new speed limit, a live stream being recorded (starting it again
/// would end its recording: the limit applies from its next start). A recording counts from the
/// moment its recorder opens its file, before its first block is written (0 bytes recorded):
/// ffmpeg is connected and holds what it has read, which a restart would drop. A network adapter
/// change still restarts a recording (its next start sets the recording so far aside).
fn auto_stop_spares(why: AutoStop, live: Option<mdm_tools::video::LiveState>) -> bool {
    use mdm_tools::video::LiveState;
    match live {
        Some(LiveState::Saving) => true,
        Some(LiveState::Recording) => why == AutoStop::SpeedLimit,
        None => false,
    }
}

/// `halt`'s stop began to save a live stream's recording: it was recording as it was stopped
/// (`before`), or is being saved now (`after`: its recording had begun in between).
fn halt_saved(
    before: Option<mdm_tools::video::LiveState>,
    after: Option<mdm_tools::video::LiveState>,
) -> bool {
    use mdm_tools::video::LiveState;
    before == Some(LiveState::Recording) || after == Some(LiveState::Saving)
}

/// A file move's answer, from its thread.
type MoveDone = std::sync::mpsc::Receiver<Result<(), String>>;

/// Move a file: a rename, else a copy and the original deleted (a copy whose original can't go,
/// in use, is taken back: the file stays in one place).
fn move_file(from: &std::path::Path, to: &std::path::Path) -> Result<(), String> {
    if std::fs::rename(from, to).is_ok() {
        return Ok(());
    }
    std::fs::copy(from, to).map_err(|e| e.to_string())?;
    std::fs::remove_file(from).map_err(|e| {
        let _ = std::fs::remove_file(to);
        e.to_string()
    })
}

/// Whether Move/Rename can take a download now: a finished file, or nothing of it come in yet.
fn can_move(i: &Item) -> bool {
    i.live.is_none() && (i.status == Status::Complete || i.downloaded == 0)
}

/// What is said when a download can't move, or stays while the others of a selection move.
fn cant_move_notice() -> (&'static str, String) {
    (
        crate::i18n::mark("Move/Rename"),
        crate::i18n::t(
            "Only a finished download, or one not started yet, can be moved. Stop it and finish it first.",
        )
        .to_owned(),
    )
}

/// Where one download of a selection goes in `dir`: a name free there (on disk, what
/// `naming::destination` checks) and not one the selection has taken (two not started under one
/// name have no file yet to be seen).
fn place_in(
    dir: &std::path::Path,
    name: &str,
    taken: &mut std::collections::HashSet<PathBuf>,
) -> PathBuf {
    let (stem, ext) = match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i..]),
        _ => (name, ""),
    };
    let mut at = mdm_engine::naming::destination(dir, name);
    let mut n = 1u32;
    while !taken.insert(at.clone()) {
        at = mdm_engine::naming::destination(dir, &format!("{stem} ({n}){ext}"));
        n += 1;
    }
    at
}

/// A download's new place (its name from it). A name the user gave is no longer the address's
/// guess (`Item::name_from_url`); another folder alone keeps the server's say.
fn take_place(item: &mut Item, target: PathBuf) {
    if let Some(name) = target.file_name() {
        let name = name.to_string_lossy().into_owned();
        if name != item.file_name {
            item.name_from_url = false;
        }
        item.file_name = name;
    }
    item.dest = target;
    item.moved_away = false;
}

/// What lists a download's files for its main file and Open menu (plan 13a), run off the
/// window's thread (`App::look_main_file`): a torrent's from its kept .torrent, a gallery's
/// or a debrid torrent's folder walked. Its None: the download's place is its one file.
fn done_files(i: &Item) -> impl FnOnce() -> Option<Vec<(PathBuf, u64)>> + Send + use<> {
    let dest = i.dest.clone();
    let torrent = i
        .torrent
        .as_ref()
        .map(|t| (t.hash.clone(), t.files.clone()));
    let (gallery, own_folder) = (i.gallery.is_some(), i.owns_folder());
    move || {
        let Some((hash, chosen)) = torrent else {
            // A debrid torrent of one file has it straight in the download folder: a file.
            return (gallery || (own_folder && dest.is_dir())).then(|| walk_files(&dest));
        };
        let list = crate::torrents::torrent_file(&hash)
            .and_then(|f| mdm_torrent::read_file(&f).ok())
            .and_then(|b| mdm_torrent::files_from_bytes(&b).ok());
        match list {
            Some(list) => folder_files(&list, chosen.as_deref(), &dest),
            // Not readable: a folder is a folder (whatever a drag-out made of its name).
            None => dest.is_dir().then(|| walk_files(&dest)),
        }
    }
}

/// The files under `dir` (path, size), its subfolders' too: at most [`WALK_MAX`] of them.
fn walk_files(dir: &std::path::Path) -> Vec<(PathBuf, u64)> {
    let (mut out, mut dirs) = (Vec::new(), vec![dir.to_owned()]);
    while let Some(d) = dirs.pop() {
        let Ok(entries) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in entries.flatten() {
            match e.file_type() {
                Ok(t) if t.is_dir() => dirs.push(e.path()),
                Ok(t) if t.is_file() => {
                    out.push((e.path(), e.metadata().map_or(0, |m| m.len())));
                    if out.len() >= WALK_MAX {
                        return out;
                    }
                }
                _ => {}
            }
        }
    }
    out
}

/// How many files a finished download's look goes through in a folder it walks.
// ponytail: past it, "N more in the folder" counts only these; a full count if a bigger
// gallery ever shows.
const WALK_MAX: usize = 5_000;

/// A torrent's files (`list`, padding included) as the Open menu takes them, saved at `dest`
/// with the `chosen` ones (None: all): None when it has one file (its place is that file), else
/// each chosen file's path and size.
fn folder_files(
    list: &[mdm_torrent::FileEntry],
    chosen: Option<&[usize]>,
    dest: &std::path::Path,
) -> Option<Vec<(PathBuf, u64)>> {
    if list.iter().filter(|f| !f.padding).count() <= 1 {
        return None;
    }
    let chosen: Option<std::collections::HashSet<usize>> =
        chosen.map(|c| c.iter().copied().collect());
    Some(
        list.iter()
            .enumerate()
            .filter(|(n, f)| !f.padding && chosen.as_ref().is_none_or(|c| c.contains(n)))
            .map(|(_, f)| (dest.join(&f.path), f.size))
            .collect(),
    )
}

/// The place a download about to start takes instead of its own, when its own belongs to
/// another row (#442): two can wait under one name (nothing was on the disk when each was added,
/// and they can start in the same moment, before the engine has reserved anything). None: it
/// stays. A row with data of its own never moves, so a resume finds its pieces.
fn place_to_take(item: &Item, items: &[Item]) -> Option<PathBuf> {
    if item.downloaded > 0 || item.owns_resume_state() {
        return None;
    }
    let dir = item.dest.parent()?;
    let others = || {
        items
            .iter()
            .filter(|o| o.id != item.id && o.dest.parent() == Some(dir))
    };
    let lower = |p: &std::path::Path| p.to_string_lossy().to_lowercase();
    let stem = |o: &Item| {
        o.dest
            .file_stem()
            .map(|s| s.to_string_lossy().to_lowercase())
    };
    if item.video.is_some() {
        // yt-dlp takes any `<stem>.*` there as its own (#32): the stem has to be free.
        others()
            .any(|o| stem(o) == stem(item) && o.holds_place())
            .then(|| {
                mdm_engine::naming::stem_destination(dir, &item.file_name, |s| {
                    let s = s.to_lowercase();
                    others().any(|o| stem(o).as_ref() == Some(&s) && o.holds_place())
                })
            })
    } else {
        others()
            .any(|o| lower(&o.dest) == lower(&item.dest) && o.holds_place())
            .then(|| {
                let mut taken: std::collections::HashSet<PathBuf> = others()
                    .filter(|o| o.holds_place())
                    .map(|o| o.dest.clone())
                    .collect();
                taken.insert(item.dest.clone());
                place_in(dir, &item.file_name, &mut taken)
            })
    }
}

impl Cmd {
    /// It changes what the list or the window shows, no download, queue or file: what a scene
    /// (`/show list:`) still answers.
    fn only_looks(&self) -> bool {
        matches!(
            self,
            Cmd::SetView(_)
                | Cmd::SetType(_)
                | Cmd::SortBy(_)
                | Cmd::Density(_)
                | Cmd::ToggleListColumn(_)
                | Cmd::ToggleShowFinished
                | Cmd::ShowEverything
                | Cmd::ClearSearch
                | Cmd::ClearSelection
                | Cmd::SelectAll
                | Cmd::ToggleMode
                | Cmd::Theme(_)
                | Cmd::InterfaceSize(_)
                | Cmd::Exit
        )
    }

    /// The icon a Graphite menu draws at this command's item (plan 05b, the mockup's menus), by
    /// what it does; `label` names a greyed placeholder's (no command: [`chrome::menu_icon`]).
    fn menu_icon(&self, label: &str) -> Option<&'static str> {
        Some(match self {
            Cmd::None => return chrome::menu_icon(label),
            Cmd::AddUrl => "tb-add-url",
            Cmd::OpenTorrentFile => "tb-add-torrent",
            Cmd::AddFromClipboard => "gx-clipboard",
            Cmd::AddMagnet | Cmd::LinkGrabber | Cmd::TogglePasteBar => "gx-link",
            Cmd::RefreshAddress => "gx-refresh",
            Cmd::Options => "tb-options",
            Cmd::Batch(false) => "gx-list-numbers",
            Cmd::Batch(true) | Cmd::CopyAddress => "gx-copy",
            Cmd::Density(_) | Cmd::ToggleListColumn(_) | Cmd::ToggleShowFinished => {
                return None;
            }
            Cmd::VideoPage => "ft-video",
            Cmd::RssFeeds(_) => "gx-rss",
            Cmd::Exit => "ui-close",
            Cmd::Stop => "tb-stop",
            Cmd::StopAll => "tb-stop-all",
            Cmd::Remove | Cmd::RemoveWithFiles | Cmd::DeleteCategory(_) => "tb-delete",
            Cmd::Resume => "tb-resume",
            Cmd::Redownload => "gx-refresh",
            Cmd::DeleteCompleted => "tb-delete-completed",
            Cmd::Find | Cmd::FindNext | Cmd::FindPrevious => "gx-search",
            Cmd::Scheduler => "tb-scheduler",
            Cmd::StartQueue(_) => "tb-start-queue",
            Cmd::StopQueue(_) => "tb-stop-queue",
            Cmd::HelpPage("README.md") | Cmd::Properties => "gx-info",
            Cmd::HelpPage("") => "gx-world",
            Cmd::Shortcuts => "gx-keyboard",
            Cmd::ReportProblem => "gx-bug",
            Cmd::CheckUpdates => "gx-download",
            Cmd::TellFriend => "gx-send",
            Cmd::Support => "gx-gift",
            Cmd::Open | Cmd::OpenInBrowser => "gx-external",
            Cmd::OpenWith | Cmd::OpenListedWith => "gx-apps",
            Cmd::OpenFolder => "cat-folder-open",
            Cmd::MoveRename => "gx-edit",
            Cmd::TorrentSharing(false) => "tb-stop",
            Cmd::TorrentSharing(true) => "tb-resume",
            Cmd::TorrentCopyMagnet => "gx-copy",
            Cmd::AddToQueue(_) | Cmd::MoveToQueue(_) => "cat-queues",
            Cmd::SetType(t) => t.icon(),
            Cmd::VerifyChecksum => "gx-shield",
            Cmd::Extract => "ft-archive",
            Cmd::RemoveFromQueue => "cat-queues",
            Cmd::AddCategory => "gx-plus",
            _ => return None,
        })
    }

    /// The key that runs this command anywhere in the main window, as the shortcuts list writes
    /// it (Help → Keyboard shortcuts); menus show it beside the item.
    fn hint(&self) -> Option<&'static str> {
        Some(match self {
            Cmd::AddUrl => "Ctrl+N",
            Cmd::OpenTorrentFile => "Ctrl+O",
            Cmd::AddFromClipboard => "Ctrl+V",
            Cmd::Find => "Ctrl+F",
            Cmd::FindNext => "F3",
            Cmd::FindPrevious => "Shift+F3",
            Cmd::MoveRename => "Ctrl+M",
            Cmd::Remove => "Delete",
            Cmd::RemoveWithFiles => "Shift+Delete",
            Cmd::CopyAddress => "Ctrl+C",
            Cmd::Open => "Enter",
            Cmd::SelectAll => "Ctrl+A",
            Cmd::Properties => "Alt+Enter",
            Cmd::InterfaceSize(100) => "Ctrl+0",
            _ => return None,
        })
    }
}

/// The open popup menu (other than the menu bar's); notes/ui-spec/menus.md "Context menus".
#[derive(Clone, Copy, PartialEq, Debug)]
enum Popup {
    /// List right-click on a row, or on blank space (None).
    Item(Option<u64>),
    /// The list's Type menu, and the selection bar's Add to queue.
    Type,
    BarQueues,
    /// The Start Queue (true) / Stop Queue drop-down arrows.
    QueueDrop(bool),
    /// The Add button's drop-down arrow.
    AddDrop,
    /// Right-click on the drop target.
    DropTarget,
    /// The dock's Open menu: a finished download's files, and Open with... (plan 14c).
    OpenFile(u64),
}

/// What an empty list says (`listbars::Empty`), and its buttons' commands.
struct EmptyMessage {
    first: bool,
    title: String,
    why: Option<&'static str>,
    buttons: Vec<(&'static str, Cmd)>,
}

/// What a popup menu says beside its items.
#[derive(Default)]
struct MenuFacts {
    /// Its name for screen readers.
    name: String,
    /// The Type menu's counts.
    types: Option<[usize; 4]>,
    /// Why Delete is greyed, in its key's place.
    undeletable: Option<&'static str>,
    /// Enter opens the folder: the finished download has no main file to open.
    enter_opens_folder: bool,
    /// The Open menu's files' sizes.
    sizes: Vec<Option<&'static str>>,
}

impl MenuFacts {
    /// What [`Self::hint`] gives for `c`.
    fn hint_is(&self, c: &Cmd) -> chrome::HintIs {
        match c {
            Cmd::SetType(_) | Cmd::OpenListed(_) => chrome::HintIs::Count,
            Cmd::Remove | Cmd::RemoveWithFiles if self.undeletable.is_some() => {
                chrome::HintIs::Reason
            }
            _ => chrome::HintIs::Key,
        }
    }

    fn hint(&self, c: &Cmd) -> Option<&'static str> {
        match c {
            Cmd::SetType(t) => self
                .types
                .map(|n| chrome::label(&crate::i18n::integer(n[t.index()] as u64))),
            Cmd::Remove | Cmd::RemoveWithFiles if self.undeletable.is_some() => self.undeletable,
            Cmd::OpenListed(n) => self.sizes.get(*n).copied().flatten(),
            Cmd::Open if self.enter_opens_folder => None,
            Cmd::OpenFolder if self.enter_opens_folder => Cmd::Open.hint(),
            c => c.hint(),
        }
    }
}

/// Hidden to the tray, the window's memory is given back 2 s after it hid (its last frames done),
/// again 2 minutes after it hid (the clock's ticks page some back in, about 5 MB in the first
/// minute, and the process takes 4 MB more once, about 2 minutes after start), then every
/// 10 minutes while it stays hidden. `done` is how many times it was given back since hiding.
fn next_trim(done: u32) -> Duration {
    match done {
        0 => Duration::from_secs(2),
        1 => Duration::from_secs(118),
        _ => Duration::from_secs(600),
    }
}

/// Started with the session (#226), the window waits hidden until the notification area is
/// known: MDM's own tray icon created and a tray there to show it. The taskbar can come after
/// MDM at sign-in, and MDM's icon after its own first look: this long they are waited for,
/// counted from MDM's icon (from the start while it has none), the window still hidden,
/// before it shows minimized.
const TRAY_GRACE: Duration = Duration::from_secs(30);

/// How long after the main window loses the focus a tray click still counts it as in front
/// (upstream issue 520): clicking the icon makes the taskbar the foreground window first, so the
/// window reads as unfocused by the time Toggle runs.
const TRAY_TOGGLE_GRACE: Duration = Duration::from_millis(500);

/// Whether a left click on the tray icon hides the window instead of showing it. Hidden or
/// minimized never hides. In front hides: focused, focused until just now (the click took the
/// focus), or nothing of another program over it as Windows says (`in_front`,
/// `win32::main_window_in_front`; upstream issue 640: with the icon under the taskbar's ^ the
/// flyout took the focus well before the click). Otherwise it is behind other windows and comes
/// forward. Unknown means show, never hide.
fn tray_toggle_hide(
    hidden: bool,
    minimized: bool,
    focused: Option<bool>,
    since_focused: Option<Duration>,
    in_front: Option<bool>,
) -> bool {
    if hidden || minimized {
        return false;
    }
    focused == Some(true)
        || (focused == Some(false) && since_focused.is_some_and(|d| d < TRAY_TOGGLE_GRACE))
        || in_front == Some(true)
}

/// Where a start with the session (#226) leaves the window, decided here alone.
#[derive(Debug, PartialEq)]
enum AtLogin {
    /// Not known yet: hidden, looked at again in a second.
    Wait,
    /// MDM's icon is in a notification area: the window stays hidden there.
    Tray,
    /// No notification area within [`TRAY_GRACE`]: shown, minimized.
    Minimize,
}

/// `since` the start, and since MDM's tray `icon` was created (None: not yet): whether a tray
/// `host` shows it. The
/// grace counts from the icon, so a slow start of MDM's own doesn't eat the desktop's time.
fn at_login(since: Duration, icon: Option<Duration>, host: bool) -> AtLogin {
    if icon.is_some() && host {
        AtLogin::Tray
    } else if icon.unwrap_or(since) >= TRAY_GRACE {
        AtLogin::Minimize
    } else {
        AtLogin::Wait
    }
}

/// Hand the memory the process isn't using now back to the system (#72).
fn trim_memory() {
    crate::win32::trim_working_set();
}

pub struct App {
    rt: tokio::runtime::Handle,
    items: Vec<Item>,
    next_id: u64,
    /// The list's selection (several downloads, Ctrl / Shift).
    selection: crate::selection::Selection,
    /// The view and type the list was last drawn for (another starts at the top).
    list_view: (View, TypeFilter),
    /// The list pane's Tab stop that has the keys while the paste field hasn't (plan 14a).
    list_stop: crate::panes::Stop,
    /// The details dock's subject (plan 14c): the row last opened by a plain click, Enter, or a
    /// move of the keys while it is open. None: closed.
    dock: Option<u64>,
    /// The dock's `Progress` (its speed graph, typed limits).
    dock_view: Option<Progress>,
    /// How the dock is shown (its tab, its keys, where it was last drawn).
    dock_now: Dock,
    /// When done chosen by hand (plan 14c), by download: a choice ([`progress::WHEN_DONE`]'s)
    /// and "Force apps to close". Not saved. One without follows Options' "Notify me when a
    /// download completes".
    when_done: HashMap<u64, (usize, bool)>,
    /// That choice of a download that finished behind Download File Info, until its answer.
    early_hand: Option<(u64, (usize, bool))>,
    /// A hover command runs on its own row only, also inside a selection (`targets`).
    one_row: bool,
    /// The main-file cache (plan 14a): what each finished download's look found (its main
    /// file, a folder without one, its file or folder gone), and the looks still running.
    main_files: HashMap<u64, views::MainFile>,
    /// The looks under way, each with the place it looks at.
    main_looks: Vec<(u64, PathBuf, MainLook)>,
    /// The same looks' files, for the dock's Open menu and Open's file (plan 14c).
    opens: HashMap<u64, dialogs::Opens>,
    /// Open folder in the dock or the flyout waits for its look: a folder gone is said there.
    folder_asked: Vec<u64>,
    /// What `start` was asked to show, for the tests.
    #[cfg(test)]
    shows: Vec<(u64, Show)>,
    /// The downloads started while the main window is hidden in the tray, in a window over it
    /// (plan 14f).
    flyout: crate::flyout::Flyout,
    /// When the last notification was handed to the tray, and the system actions ("when done")
    /// that wait for it to show: a notification goes with its icon as Grabbit exits.
    notified_at: Option<Instant>,
    after_notice: Vec<crate::queue::WhenDone>,
    /// The notifications asked for, for the tests, and whether a tray took them.
    #[cfg(test)]
    notices: Vec<crate::tray::Balloon>,
    #[cfg(test)]
    notices_taken: bool,
    /// Finished torrents the tests say are shared, without a session.
    #[cfg(test)]
    shared: std::collections::HashSet<u64>,
    /// Stop on downloads whose server can't resume asks first (Keep downloading, Stop anyway):
    /// the downloads to stop anyway, the ones to stop either way, and the question.
    confirm_stop: Option<StopAsk>,
    /// Display options is open.
    display: Option<crate::listbars::Popover>,
    /// The selection bar's buttons as last drawn, with their commands (on screen).
    bar_places: Vec<(Cmd, egui::Rect)>,
    /// The Display options button (on screen): a press on it isn't outside its popover.
    display_at: egui::Rect,
    /// A scene's row menu opens once its row is drawn.
    scene_menu: bool,
    /// Made-up downloads the list shows in place of the real ones (`/show list:<scene>`).
    scene: Option<crate::listscene::Scene>,
    /// The selection bar's focused command (its roving Tab stop) and the empty state's.
    bar_focus: usize,
    /// The toolbar's button and the title bar's menu that have the keys at their F6 stops.
    toolbar_focus: usize,
    title_focus: usize,
    empty_focus: usize,
    /// The list pane's width last drawn (the 900-point fold).
    list_width: f32,
    /// The download Move/Rename's dialog is for (winui::start_pick answers later).
    move_rename_for: Option<u64>,
    /// The downloads Move/Rename's folder dialog is for, several selected (#333).
    move_many_for: Vec<u64>,
    /// The paste bar's address field, its error and its drop list (plan 06a).
    paste: crate::panes::PasteBar,
    /// The app's context, to reach its windows from anywhere (bring one to the front).
    ui_ctx: egui::Context,
    /// The language screen readers were last told.
    a11y_lang: &'static str,
    /// Maximized as last seen (the saved size is the restored window's, not the screen's).
    maximized: Option<bool>,
    /// The pass the window's place and size are the user's from again, after a narrow scene.
    layout_from: u64,
    /// The Add window (the toolbar's Add, Ctrl+N, a drop, the paste bar's several links).
    add_url: Option<AddWindow>,
    /// Video and gallery pages added while their window was open, waiting their turn, and
    /// whether that window closed this frame (the next opens a frame later, as Add torrent's).
    pages_waiting: std::collections::VecDeque<dialogs::NewUrl>,
    pages_closed: bool,
    /// Batch patterns added while Batch download was open, waiting their turn (the same way).
    batch_waiting: std::collections::VecDeque<String>,
    batch_closed: bool,
    /// Add ▾ → Add from the clipboard: the clipboard, asked off the window's thread.
    clip_paste: crate::clipboard::Prefill,
    file_info: Option<FileInfo>,
    /// Addresses (and their browser context) waiting for Download File Info to close.
    file_info_waiting: std::collections::VecDeque<(dialogs::NewUrl, ipc::Command)>,
    /// Download File Info's open answers, for the download each was given to (by id) to start
    /// from (#28: a one-time link refuses a second request).
    kept_answers: std::collections::HashMap<u64, mdm_engine::KeptAnswer>,
    /// Help menu windows.
    about: Option<crate::help::About>,
    updates: Option<crate::help::Updates>,
    shortcuts: Option<crate::help::Shortcuts>,
    tell_friend: Option<crate::help::TellFriend>,
    /// The video helpers' offer (the first start's).
    helpers: Option<crate::helpers::Helpers>,
    /// "Files already there", opened on its own by `/show existing-files` (screenshots and the
    /// translations' fit check); Add torrent asks it itself.
    shown_existing: Option<crate::dialogs::ExistingFiles>,
    /// "Create folder", opened on its own by `/show create-folder` (plan 09a's screenshots):
    /// Yes makes no folder.
    shown_create_folder: Option<crate::dialogs::CreateFolder>,
    /// The drop target shown by `/show drop-target` (the screenshots') while the setting is
    /// off: shown this run only, the setting left as it is.
    drop_target_sample: bool,
    /// The browser extension's offer (extension.rs), and whether this run has weighed it.
    extension: Option<crate::extension::Extension>,
    extension_weighed: bool,
    /// The weekly update check, while it runs.
    auto_update: Option<crate::help::Slot>,
    /// The automatic check found a new version: its window comes to the front once shown.
    raise_updates: bool,
    /// When MDM started (the update check waits a few seconds after it).
    started: Instant,
    /// When this run last checked for updates by itself (seconds since the epoch).
    update_checked_this_run: Option<i64>,
    settings: Settings,
    /// Options, shown in the main window in the panes' place (plan 11a), with the Scheduler
    /// (11b1), Speed Limiter settings, Torrent settings and the browser extension (11b2) as
    /// sections of it.
    settings_page: Option<crate::settingspage::SettingsPage>,
    /// Downloads to finish off once stopped: Download File Info was cancelled after an early
    /// start (`None`: the download and its data go), or its file was given another place
    /// (`Some((dest, start))`: the data so far goes, it starts over there when `start`).
    after_stop: Vec<(u64, Option<(PathBuf, bool)>)>,
    /// Tasks → Show drop target: the floating box links are dragged onto.
    drop_target: Option<crate::droptarget::DropTarget>,
    /// Links and files dropped on the main window.
    drops: crate::droptarget::Drops,
    /// The queue selection panel after Download Later / a batch: the downloads waiting for it.
    queue_pick: Option<(Vec<u64>, dialogs::QueuePick)>,
    /// Link grabber (#37): links from the browser, Tasks → Import, drops and pastes, in
    /// packages to tick before adding.
    grabber: Option<crate::grabber::Grabber>,
    /// When `follow_assistive_technology` last asked (#131).
    assistive_checked: Option<Instant>,
    /// Archives extracted when their download completes (#37).
    extracts: crate::extractq::Extracts,
    /// Deleted downloads' files, deleted beside the window (upstream issue 1170).
    deleter: crate::deleter::Deleter,
    /// Finished files looked at beside the window for the duplicate check, the adds waiting.
    gone_looks: Vec<GoneLook>,
    /// How they are looked at.
    gone_check: GoneCheck,
    /// A look's answer while the adds that waited for it are checked again: (row, place, gone).
    gone_known: Option<(u64, PathBuf, bool)>,
    /// Downloads started again from scratch at their own place (Redownload): their old state
    /// is being deleted beside the window, so their next start neither looks for it nor
    /// resumes from it (upstream issue 1229).
    restarting: std::collections::HashSet<u64>,
    /// The unfinished downloads' resume states, read beside the window at start
    /// (`read_resume_states`).
    state_reads: crate::resumeread::StateReads,
    /// Add category / Properties.
    category_dlg: Option<crate::categories::CategoryDialog>,
    /// The category dialog was opened by Download File Info's "+" (its result is picked there).
    category_for_file_info: bool,
    /// Delete a category of the user's, asking first.
    confirm_category_delete: Option<dialogs::DeleteCategory>,
    /// File Properties windows, one per download.
    properties: Vec<crate::properties::Properties>,
    /// Verify checksum windows, one per download.
    checksums: Vec<crate::checksum::ChecksumDialog>,
    batch: Option<crate::batch::Batch>,
    video_dlg: Option<crate::videodlg::VideoDialog>,
    /// The browser's quality menu's look-ups (videolookup.rs).
    lookups: crate::videolookup::Lookups,
    /// Download a gallery (#58).
    gallery_dlg: Option<crate::gallerydlg::GalleryDialog>,
    torrent_dlg: Option<crate::torrentdlg::TorrentDialog>,
    /// Magnet links and .torrents handed over while Add torrent was open (#507), oldest first:
    /// each opens in Add torrent when the one before it closes.
    torrent_waiting: std::collections::VecDeque<(String, Option<crate::torrents::Remote>)>,
    /// Add torrent closed this frame: the next waiting one opens after a frame without it.
    torrent_closed: bool,
    /// The details' Trackers tab → Add trackers… (#39).
    add_trackers: Option<crate::torrentdlg::AddTrackers>,
    torrent_files: Option<crate::torrentfiles::TorrentFiles>,
    /// RSS feeds and their download rules (#39, rss.rs), kept in rss.json; the window; the
    /// feeds being fetched; what the fetches and look-ups sent back (`rss_tick`).
    rss: crate::rss::Store,
    rss_dlg: Option<crate::rssdlg::RssWindow>,
    rss_busy: std::collections::HashSet<u64>,
    rss_events: std::sync::Arc<std::sync::Mutex<Vec<RssEvent>>>,
    /// Torrents whose list numbers wait for the session after an action (Recheck, files
    /// chosen; `torrent_resync`), by info hash: true when what the check found goes in the
    /// event log.
    torrent_resync: HashMap<String, bool>,
    /// Since when no torrent has needed the torrent engine (`torrent_tick`).
    torrent_idle_since: Option<Instant>,
    /// What each torrent sent, run after run (`torrent_accounts`), when last counted (whole
    /// seconds), and when its totals last made the list be saved.
    accountant: crate::torrents::Accountant,
    account_at: Instant,
    account_saved: Instant,
    /// Each running torrent's bytes from peers as last seen (by item id), and the torrents'
    /// smoothed speed with when it was measured (`torrent_speed`, for the global cap).
    torrent_fetched: HashMap<u64, u64>,
    torrent_speed: (f64, Instant),
    /// The torrents' share of the global cap as last set, and when (`apply_global_limit`).
    torrent_cap: (Option<u64>, Instant),
    /// The limit for all downloads together while it applies now (bytes/s; off, or "only while
    /// I'm at the computer" and the user away: None), as `apply_global_limit` last worked it out:
    /// what the Transfer rates and the status strip name (upstream issue 1191).
    global_cap: Option<u64>,
    /// File downloads' smoothed speed, when measured, and the global limiter's byte count
    /// then (`file_speed`).
    file_speed: (f64, Instant, u64),
    /// A blocklist is being fetched (torrents::refresh_blocklist).
    blocklist_busy: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// Startup work for torrents done (associations refreshed, sharing resumed).
    torrents_started: bool,
    /// The torrent session, started on first use (D-014).
    torrent_host: crate::torrents::Host,
    /// The remote control (#141): paired phones and computers on the local network.
    pub remote: Option<mdm_remote::Remote>,
    /// Torrents a paired device sent, their files being looked up (`remote::poll_torrents`).
    pub remote_torrents: Vec<crate::remote::Lookup>,
    /// Free space where downloads go, and when it was last looked up (`free_space`).
    free_space: std::sync::Arc<std::sync::Mutex<(Option<Instant>, Option<u64>)>>,
    /// Options → Proxy / SOCKS → Network adapter (#35): the watch, the route seen last frame, and
    /// the downloads stopped because it changed, to start again when it allows.
    netwatch: crate::netwatch::NetWatch,
    /// Options → Accounts (#44): the debrid accounts downloads go through, and what they were
    /// set up from (so they are set up again only when that changes).
    debrid: mdm_debrid::Debrid,
    debrid_from: u64,
    route: mdm_engine::Route,
    adapter_paused: Vec<u64>,
    /// Videos and galleries (#708): yt-dlp and gallery-dl take a speed limit only as they start
    /// (`--limit-rate`). The limits each running one was started under (`helper_limits`), the limit
    /// set in its details without Remember (it lasts until it is stopped), and the ones
    /// stopped to start again at a new limit, started once their jobs have ended
    /// (`limit_restart_tick`). #769 moves their downloads to the engine, whose limits follow a
    /// change by themselves.
    helper_rates: HashMap<u64, (Option<u64>, Option<u64>)>,
    /// The rate each running video and gallery was started with (`helper_rate`).
    helper_started: HashMap<u64, Option<u64>>,
    helper_own: HashMap<u64, Option<u64>>,
    limit_restarts: Vec<u64>,
    /// The title bar's search (1.0.1): what it filters the list by, kept for Find Next.
    find: crate::find::Query,
    /// The search field's dropdown and Ctrl+F's request.
    find_bar: crate::find::Bar,
    /// A message with OK: its window title and message: "Cannot find …", an export that failed…
    notice: Option<(&'static str, String)>,
    /// A passing note in the status strip, shown until its time (plan 12a, E3: what Delete
    /// kept while the question is off): no window to close.
    strip_note: Option<(String, Instant)>,
    /// The list files Import is reading, beside the window (upstream issue 805).
    importing: crate::transfer::Importing,
    /// Why the last save of the download list failed (told once per reason).
    save_failed: Option<String>,
    /// Finished files being moved (Move/Rename, Properties → Move): where to, and the answer.
    moving: Vec<(u64, PathBuf, MoveDone)>,
    /// A finished queue asked to turn the computer off: the countdown, cancellable.
    turn_off: Option<dialogs::TurnOffCountdown>,
    /// The global speed cap shared by every download (Speed Limiter settings).
    global: std::sync::Arc<mdm_engine::limiter::Limiter>,
    /// Connection caps learned per host, shared by every download.
    host_limits: std::sync::Arc<mdm_engine::hosts::HostLimits>,
    /// Scheduler → Download limits: traffic in the window, and what the limit holds back.
    quota: crate::quota::Quota,
    /// "Show warning before stopping downloads": the notice, while open.
    limit_notice: Option<dialogs::LimitNotice>,
    /// The notification-area icon (created on the first frame), the window hidden in it, and
    /// a real exit under way (closing the window otherwise only hides it, as IDM does).
    tray: Option<crate::tray::Tray>,
    tray_limiter: Option<bool>,
    /// When the main window was last seen focused, for a tray click ([`tray_toggle_hide`]).
    tray_last_focused: Option<Instant>,
    hidden: bool,
    /// Hidden to the tray: when to hand the window's memory back to the system next (#72), and
    /// how many times it was since the window hid.
    trim_when_hidden: Option<Instant>,
    trims_since_hidden: u32,
    /// Started with the session, the window hidden until the notification area is known
    /// (#226, [`at_login`]): when, when MDM's tray icon was first seen, and when it was last
    /// looked at.
    at_login: Option<Instant>,
    at_login_icon: Option<Instant>,
    at_login_checked: Option<Instant>,
    exiting: bool,
    /// Run without a window (`--headless`, #157): nothing is shown or asked; what arrives is
    /// added as the remote control adds it.
    headless: bool,
    confirm_delete: Option<dialogs::ConfirmDelete>,
    /// Redownload, asking first: the download and the question.
    confirm_redownload: Option<(u64, dialogs::Confirm)>,
    /// A duplicate address asking what to do: the download already there, what was being added.
    duplicate: Option<(u64, Pending, dialogs::Duplicate)>,
    /// Duplicates that came while one was being asked about, next in turn.
    duplicates_waiting: std::collections::VecDeque<(u64, Pending, dialogs::Duplicate)>,
    /// The next duplicate check is passed (the user chose to add it anyway).
    duplicate_cleared: bool,
    downloads: PathBuf,
    dirty: bool,
    /// `secrets::Vault::confirmed` when last seen.
    secrets_confirmed: u64,
    last_save: Instant,
    /// Writes the list off the window's thread.
    saver: store::Saver,
    /// Writes `rss.json` off the window's thread: the feeds' timer saves it by itself (#513).
    rss_saver: store::Saver,
    /// When the light/dark mode was last checked against Windows' app mode.
    theme_checked: Option<Instant>,
    /// The zoom (View → Interface size, #262) the windows were last drawn at: a change is saved,
    /// and the windows that don't follow by themselves are made to (`follow_zoom`).
    zoom: f32,
    /// The main window was brought inside the screen after the start (scale::fit_window).
    fitted: bool,
    /// View → Theme's choices (#45), and the number of the theme watcher's answer they come from
    /// (`lookwatch::theme_files`: taken again when it changes).
    theme_list: Vec<crate::themefile::Entry>,
    theme_files_seen: u64,
    /// When `logic`'s every-2-seconds work last ran (crash state, torrents, #174).
    ticked: Option<Instant>,
    /// The main window's caption matches the mode.
    caption_set: bool,
    /// Whether the main window's title bar is ours (a style theme's, #45), as applied to its
    /// frame; None until the window exists. And the window, once it is.
    drawn_frame: Option<bool>,
    main_hwnd: Option<isize>,
    list: list::ListState,
    icons: ShellIcons,
    /// Open top-level menu (index into `chrome::menus()`).
    open_menu: Option<usize>,
    /// Alt is down, and was pressed alone so far (releasing it opens the menu bar).
    alt_down: bool,
    alt_alone: bool,
    /// The open context / drop-down menu, and its top-left.
    popup: Option<(Popup, MenuAt, u64)>,
    /// Counts menu opens: each open is a new menu window, even at the same place.
    popup_serial: u64,

    /// Main download queue (0), synchronization queue (1).
    queues: Vec<Queue>,
    /// Failure time and count per download, for queue retries.
    failures: HashMap<u64, (Instant, u32)>,
    /// Stopped by hand while they could have run: a running queue leaves them alone until
    /// they are started again or the queue is started anew (#341).
    stopped_by_hand: std::collections::HashSet<u64>,
    /// Live streams whose recording a stop (`halt`: by hand, Stop All, a queue's stop, the
    /// Scheduler's) began to save: one whose saving failed is never started again by a queue,
    /// even one started anew (a start would record over what is left of it), only by the user's
    /// own start of it. Memory only: after a restart the app's next start of it sets the
    /// recording aside (never over it).
    saved_by_hand: std::collections::HashSet<u64>,
    /// Seconds since local midnight at the last scheduler tick (`None` until the clock's first
    /// answer, #536).
    clock: Option<u32>,
    /// Scheduler → "Wake the computer to run this queue": the wake set with the system (#142).
    wake: crate::wake::Waker,
    /// Commands from ipc.rs (command line, second launch, browser).
    commands: std::sync::mpsc::Receiver<ipc::Incoming>,
}

use crate::addkind::{Route, route_of};

/// `/show paste:<address>`'s address (plan 06, requirement 21.2): what follows `paste:`,
/// trimmed. None for another name or an empty address. The address comes in lower case
/// (`mdm_ipc::parse_args` lowers every `/show` argument).
fn show_paste_arg(name: &str) -> Option<&str> {
    let address = name.strip_prefix("paste:")?.trim();
    (!address.is_empty()).then_some(address)
}
/// `/show mode[:light|:dark]`: does the light/dark button's switch run, the windows showing
/// `dark` now? `mode` alone always (a click); `mode:light` / `mode:dark` only to reach that side.
fn show_mode_switches(arg: &str, dark: bool) -> bool {
    match arg {
        "light" => dark,
        "dark" => !dark,
        _ => true,
    }
}
/// `/show dock:<state>[:<tab>]` (plan 14c): the state and the tab (Info without one).
fn show_dock_arg(arg: &str) -> Option<(crate::listscene::Docked, progress::dock::Tab)> {
    let (state, tab) = arg.split_once(':').unwrap_or((arg, "info"));
    Some((
        crate::listscene::Docked::named(state)?,
        progress::dock::Tab::named(tab)?,
    ))
}

/// The typing gate before the menu bar's keys (Alt, F10, Alt+letter) in `App::paint`: a focused
/// text box keeps them, as on dev, except the paste bar's field while it is empty (D12).
fn menu_keys_blocked(text_edit_focused: bool, is_paste_field: bool, paste_empty: bool) -> bool {
    text_edit_focused && !(is_paste_field && paste_empty)
}

/// A dropped file Import reads: a list of addresses (.txt, .ef2, .htm, .csv).
fn is_list_file(s: &str) -> bool {
    let p = std::path::Path::new(s);
    p.extension().is_some_and(|e| {
        ["txt", "ef2", "htm", "html", "csv"]
            .contains(&e.to_string_lossy().to_ascii_lowercase().as_str())
    }) && p.is_file()
}

/// The toolbar's Add ▾ menu: the Add window, a .torrent file, the clipboard, Batch download.
/// RSS feeds, on the old Add Torrent arrow, stays in the Tasks menu; Torrent settings, also
/// there once, are Options → Torrents only.
fn add_drop_entries() -> Vec<MenuEntry<Cmd>> {
    use MenuEntry::{Item as I, Sep};
    vec![
        // i18n: Add ▾: the Add window (links, magnets, video pages)
        I("&Add links or a magnet...", Cmd::AddUrl, true, false),
        // i18n: Add ▾: pick a .torrent file on this computer
        I(
            "Open a .&torrent file...",
            Cmd::OpenTorrentFile,
            true,
            false,
        ),
        // i18n: Add ▾: what was copied, into the paste bar
        I(
            "Add from the &clipboard",
            Cmd::AddFromClipboard,
            true,
            false,
        ),
        Sep,
        // i18n: Add ▾: File → Add batch download
        I("&Batch download...", Cmd::Batch(false), true, false),
    ]
}

/// A row's own command (its hover command, the menu's first item) as the app runs it.
fn row_cmd(c: views::RowCmd) -> Cmd {
    use views::RowCmd as R;
    match c {
        R::Stop => Cmd::Stop,
        R::Resume | R::Retry => Cmd::Resume,
        R::RefreshAddress => Cmd::RefreshAddress,
        R::OpenInBrowser => Cmd::OpenInBrowser,
        R::StopSharing => Cmd::TorrentSharing(false),
        R::Open => Cmd::Open,
        R::OpenFolder => Cmd::OpenFolder,
    }
}

/// Stop's question about a download whose server can't resume it.
fn cant_resume_text(name: &str) -> String {
    crate::i18n::fmt(
        // i18n: Stop on a download whose server can't resume; {name} is the download
        crate::i18n::t(
            "The server of {name} can't resume it: stopped now, it starts over from the beginning next time.",
        ),
        &[("name", &crate::i18n::isolate(name))],
    )
}

/// How long a notification has before Grabbit exits or the computer is turned off: it goes with
/// the tray's icon.
const NOTICE_TIME: Duration = Duration::from_secs(2);

/// What a finished download's look found (`dialogs::look_done`), for the main-file cache: its
/// folder gone (Open folder then says so), its file gone, a folder without a main file, or a
/// main file to open.
fn main_file_of(looked: &dialogs::Looked) -> views::MainFile {
    if looked.folder_gone {
        let dir = looked.at.parent().unwrap_or(&looked.at);
        views::MainFile::FolderGone(dialogs::folder_gone_text(dir))
    } else if let Some(why) = &looked.gone {
        views::MainFile::Gone(why.clone())
    } else if looked
        .files
        .as_deref()
        .is_some_and(|f| dialogs::main_file(f).is_none())
    {
        views::MainFile::FolderOnly
    } else {
        views::MainFile::Main
    }
}

/// The keys of a bar that is one stop (the title bar's menus, the toolbar, the selection bar):
/// Left / Right (mirrored in a right-to-left interface), Home and End move among its `n` parts
/// from `at`.
fn bar_step(ui: &Ui, at: usize, n: usize) -> usize {
    let last = n.saturating_sub(1);
    let at = at.min(last);
    let (next, prev) = if winui::rtl() {
        (egui::Key::ArrowLeft, egui::Key::ArrowRight)
    } else {
        (egui::Key::ArrowRight, egui::Key::ArrowLeft)
    };
    let key = |k| ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, k));
    if key(next) {
        (at + 1).min(last)
    } else if key(prev) {
        at.saturating_sub(1)
    } else if key(egui::Key::Home) {
        0
    } else if key(egui::Key::End) {
        last
    } else {
        at
    }
}

/// For the empty paste field with the focus, which leaves the menu keys to the menu bar: the
/// letter typed with Alt held (it comes as a key, which opens a menu, and as text), and while a
/// menu is open its items' letters, are taken from the input before the field is drawn, so the
/// field doesn't type them too. A plain letter with no menu open stays the field's.
fn take_menu_text(ctx: &egui::Context, menu_open: bool) {
    ctx.input_mut(|i| {
        if menu_open || (i.modifiers.alt && !i.modifiers.ctrl) {
            i.events.retain(|e| !matches!(e, egui::Event::Text(_)));
        }
    });
}

/// The main window's shortcut keys at the end of `App::paint` (no menu or popup open, no command
/// chosen yet), the command they run. The full list: Help → Keyboard shortcuts (`help.rs`).
///
/// - Ctrl+F finds, F3 finds the next match (Downloads menu); Ctrl+N opens Add and Ctrl+O
///   Open a .torrent file (not in IDM); Ctrl+M as IDM and F2 as renaming in Explorer move or
///   rename. These are consumed
///   whatever has the focus (no text box answers them); of several in one frame Find wins, then
///   Find next, Add, Move/rename (Ctrl+M first: F2 is then left in the input).
/// - Else, while no widget is `focused` (a text box, Find, a filter or the paste field, has the
///   keys: Delete deletes its text), Delete removes the selected downloads and Shift+Delete
///   with their files (both ask first). They are read, not consumed. On Windows egui reports
///   Shift+Delete as Cut (Ctrl+X is Cut too, without Shift). Ctrl+C (egui-winit's Copy event;
///   Ctrl+Insert too) copies the selected downloads' addresses (Copy address, plan 12b).
fn shortcut_cmd(i: &mut egui::InputState, focused: bool) -> Option<Cmd> {
    let find = i.consume_key(egui::Modifiers::COMMAND, egui::Key::F);
    // Shift+F3 first: F3's pattern (no modifiers) matches Shift+F3 too.
    let previous = i.consume_key(egui::Modifiers::SHIFT, egui::Key::F3);
    let next = i.consume_key(egui::Modifiers::NONE, egui::Key::F3);
    let add = i.consume_key(egui::Modifiers::COMMAND, egui::Key::N);
    let torrent = i.consume_key(egui::Modifiers::COMMAND, egui::Key::O);
    let rename = i.consume_key(egui::Modifiers::COMMAND, egui::Key::M)
        || i.consume_key(egui::Modifiers::NONE, egui::Key::F2);
    if find {
        return Some(Cmd::Find);
    } else if previous {
        return Some(Cmd::FindPrevious);
    } else if next {
        return Some(Cmd::FindNext);
    } else if add {
        return Some(Cmd::AddUrl);
    } else if torrent {
        return Some(Cmd::OpenTorrentFile);
    } else if rename {
        return Some(Cmd::MoveRename);
    }
    if focused {
        return None;
    }
    let del = i.key_pressed(egui::Key::Delete) && !i.modifiers.shift;
    // Windows reports it as Cut.
    let shift_del = i.modifiers.shift
        && !i.modifiers.command
        && (i.events.iter().any(|e| matches!(e, egui::Event::Cut))
            || i.key_pressed(egui::Key::Delete));
    // Windows reports Ctrl+C (and Ctrl+Insert) as Copy.
    let copy = i.events.iter().any(|e| matches!(e, egui::Event::Copy));
    if shift_del {
        Some(Cmd::RemoveWithFiles)
    } else if del {
        Some(Cmd::Remove)
    } else if copy {
        Some(Cmd::CopyAddress)
    } else {
        None
    }
}

/// Whether the torrent session keeps or restores a torrent at its start: one not finished
/// always; a finished one while Keep sharing is on, under its seeding limits, and not stopped
/// sharing by hand (`unshared`, plan 13b).
fn kept_in_session(
    complete: bool,
    keep_sharing: bool,
    limit_reached: bool,
    unshared: bool,
) -> bool {
    !complete || (keep_sharing && !limit_reached && !unshared)
}

/// Copy address (plan 12b, B4): the addresses of the chosen downloads that aren't torrents
/// (a torrent's, local or through a debrid account, is Copy magnet link's), one a line,
/// without a password written in them; None when none has
/// one to copy.
fn addresses(chosen: &[&Item]) -> Option<String> {
    let lines: Vec<String> = chosen
        .iter()
        .filter(|i| has_address(i))
        .map(|i| crate::panes::without_password(&i.url).into())
        .collect();
    (!lines.is_empty()).then(|| lines.join("\r\n"))
}

/// Whether Copy address has an address of this download's to copy (not a torrent's).
fn has_address(i: &Item) -> bool {
    i.torrent.is_none() && i.remote.is_none()
}

/// The login written in an address (`ftp://user:pass@host/…`), decoded.
fn url_login(url: &url::Url) -> Option<(String, String)> {
    let password = url.password()?;
    let decode = |s: &str| {
        percent_encoding::percent_decode_str(s)
            .decode_utf8_lossy()
            .into_owned()
    };
    Some((decode(url.username()), decode(password)))
}

/// `Authorization: Basic …` for "Use authorization".
/// What a download's requests carry: its headers (a login, the browser's Referer and Cookie, a
/// form's Content-Type) and the options its requests go with (User-Agent, proxy, a form's body).
/// Download File Info's look-up asks with the same as the download, so both get one answer.
#[derive(Clone)]
pub struct RequestParts {
    pub headers: HeaderMap,
    pub opts: Options,
}

/// The Referer a browser would send for `url` from page `referrer` (its default policy,
/// strict-origin-when-cross-origin): the whole address on the same site, only the site's origin
/// to another, nothing from https to http.
fn sent_referrer(url: &url::Url, referrer: &str) -> Option<String> {
    let from = url::Url::parse(referrer).ok()?;
    if !matches!(from.scheme(), "http" | "https") {
        return None;
    }
    if from.scheme() == "https" && url.scheme() == "http" {
        return None;
    }
    if from.origin() == url.origin() {
        let mut full = from.clone();
        full.set_fragment(None);
        let _ = full.set_username("");
        let _ = full.set_password(None);
        return Some(full.to_string());
    }
    Some(format!("{}/", from.origin().ascii_serialization()))
}

/// What a link found on a page takes along from that page.
fn page_data_for(link: &str, page: Option<&str>, data: Option<&str>) -> Option<String> {
    let (link, page) = (url::Url::parse(link).ok()?, url::Url::parse(page?).ok()?);
    let same_host = link.host_str().is_some()
        && link
            .host_str()
            .map(str::to_ascii_lowercase)
            .eq(&page.host_str().map(str::to_ascii_lowercase));
    let downgrade = page.scheme() == "https" && link.scheme() != "https";
    (same_host && !downgrade)
        .then(|| data.map(str::to_owned))
        .flatten()
}

/// Marks finished files (a video's and its subtitles, a gallery's pictures) as downloaded from the
/// web, as `mark_hook` does for the engine's, on a thread of their own: writing the mark has the
/// antivirus read the whole file again, and on a big video that kept the window waiting (#510). A
/// file moved or removed meanwhile is left alone: marking its old path would create an empty
/// file there.
pub(crate) fn mark_finished(
    files: Vec<std::path::PathBuf>,
    url: String,
    referrer: Option<String>,
) -> Option<std::thread::JoinHandle<()>> {
    std::thread::Builder::new()
        .name("mark-downloaded".into())
        .spawn(move || {
            for f in files.iter().filter(|f| f.is_file()) {
                crate::webmark::mark(f, &url, referrer.as_deref());
            }
        })
        .ok()
}

/// Marks each file the engine starts writing as downloaded from the web (Mark-of-the-Web:
/// `webmark::mark`, as the option and Windows' policy say), as browsers mark theirs. Only
/// http(s) addresses (an FTP address may carry its login).
pub(crate) fn mark_hook(url: &url::Url, referrer: Option<&str>) -> mdm_engine::FileHook {
    let web = matches!(url.scheme(), "http" | "https");
    let (url, referrer) = (url.to_string(), referrer.map(str::to_owned));
    mdm_engine::FileHook::new(move |path: &std::path::Path| {
        if web {
            crate::webmark::mark(path, &url, referrer.as_deref());
        }
    })
}

/// The Google Drive file whose player the browser's video button was clicked over (#34): the
/// page itself when it is a Drive file's (`video_page`), or, when the button sent the player's
/// own stream (on Google's hosts), the page it came from (`referer`). None for any other video.
fn drive_file_behind_player(cmd: &ipc::Command) -> Option<String> {
    use mdm_engine::sites::gdrive;
    let drive_file = |s: &str| {
        url::Url::parse(s)
            .ok()
            .and_then(|u| gdrive::parse(&u))
            .is_some_and(|l| l.kind == gdrive::Kind::File)
    };
    let page = cmd.video_page.as_deref()?;
    if drive_file(page) {
        return Some(page.to_owned());
    }
    let googles = url::Url::parse(page).ok().and_then(|u| {
        u.host_str().map(|h| {
            let h = h.to_ascii_lowercase();
            [
                ".google.com",
                ".googleapis.com",
                ".googlevideo.com",
                ".googleusercontent.com",
            ]
            .iter()
            .any(|d| h.ends_with(d))
        })
    });
    cmd.referer
        .as_deref()
        .filter(|r| googles == Some(true) && drive_file(r))
        .map(str::to_owned)
}

/// What the browser's quality menu leaves to the Download video window (the button's click, as
/// before it): everything in a run without a window, a Google Drive file's player (#34: the
/// file itself, as uploaded, which the click's command downloads), and an address not on the
/// web (the browser's host sends none).
fn menu_needs_window(cmd: &ipc::Command, headless: bool) -> bool {
    headless
        || cmd.video_lookup.as_ref().is_some_and(|ask| {
            !(ask.address.starts_with("http://") || ask.address.starts_with("https://"))
                || drive_file_behind_player(&ipc::Command {
                    video_page: Some(ask.address.clone()),
                    referer: cmd.referer.clone(),
                    ..Default::default()
                })
                .is_some()
        })
}

pub fn auth_headers(login: Option<&(String, String)>) -> HeaderMap {
    let mut h = HeaderMap::new();
    if let Some((user, pass)) = login {
        let token = base64::engine::general_purpose::STANDARD.encode(format!("{user}:{pass}"));
        if let Ok(v) = HeaderValue::from_str(&format!("Basic {token}")) {
            h.insert(AUTHORIZATION, v);
        }
    }
    h
}

/// What yt-dlp and the engine left beside video download `id`'s file
/// (`mdm_tools::video::own_files`, without the finished file): the streams of an unfinished run
/// or a failed merge, their part files, the merge's file. Never a file another download in that
/// folder may own: one named after its name or stem and a dot, letter case aside. Nothing for a
/// download that isn't a video. Ported from upstream `6196f9ad`.
#[cfg(test)]
fn video_leftovers(items: &[Item], id: u64) -> Vec<PathBuf> {
    LeftoverSearch::of(items, id).map_or_else(Vec::new, LeftoverSearch::find)
}

/// [`video_leftovers`] in two steps: what to look for, from the list (no disk), then the look in
/// the folder, which is made beside the window (a deleted video's, upstream issue 1170).
struct LeftoverSearch {
    dir: PathBuf,
    stem: String,
    /// Lowercase `name.` and `stem.` of the other downloads in that folder: their files.
    named: Vec<String>,
    /// Lowercase: the other downloads' own places in that folder.
    others: Vec<String>,
    /// The parts its failed merge kept, by name (yt-dlp names some, `Talk.faud-English.mp4`, as
    /// no other leftover is named), in its folder and named after its stem.
    kept: Vec<PathBuf>,
}

impl LeftoverSearch {
    fn of(items: &[Item], id: u64) -> Option<LeftoverSearch> {
        let low = |p: &std::path::Path| p.to_string_lossy().to_lowercase();
        let item = items.iter().find(|i| i.id == id && i.video.is_some())?;
        let (dir, stem) = (item.dest.parent()?, item.dest.file_stem()?);
        let folder = low(dir);
        let stem = stem.to_string_lossy().into_owned();
        // The other downloads in that folder (one elsewhere has no file there).
        let others: Vec<&Item> = items
            .iter()
            .filter(|i| i.id != id && i.dest.parent().is_some_and(|p| low(p) == folder))
            .collect();
        let named = others
            .iter()
            .flat_map(|o| [o.dest.file_name(), o.dest.file_stem()])
            .flatten()
            .map(|n| format!("{}.", n.to_string_lossy().to_lowercase()))
            .collect();
        let prefix = format!("{}.", stem.to_lowercase());
        let kept = item
            .video
            .iter()
            .flat_map(|v| &v.parts)
            .filter(|p| {
                p.parent().is_some_and(|p| low(p) == folder)
                    && p.file_name()
                        .is_some_and(|n| n.to_string_lossy().to_lowercase().starts_with(&prefix))
            })
            .cloned()
            .collect();
        Some(LeftoverSearch {
            dir: dir.to_owned(),
            stem,
            named,
            others: others.iter().map(|o| low(&o.dest)).collect(),
            kept,
        })
    }

    /// The look in the folder (the disk).
    fn find(self) -> Vec<PathBuf> {
        let low = |p: &std::path::Path| p.to_string_lossy().to_lowercase();
        let mut found = mdm_tools::video::own_files(&self.dir, &self.stem, false);
        for p in self.kept {
            if p.is_file() && !found.iter().any(|f| low(f) == low(&p)) {
                found.push(p);
            }
        }
        found
            .into_iter()
            .filter(|f| {
                let name = f
                    .file_name()
                    .map(|n| n.to_string_lossy().to_lowercase())
                    .unwrap_or_default();
                !self.named.iter().any(|n| name.starts_with(n))
                    && !self.others.iter().any(|o| *o == low(f))
            })
            .collect()
    }
}

impl App {
    /// For a run without a window (#157): downloads go to `downloads` when given (a server's
    /// share), and nothing waits for an answer from someone at the computer.
    pub fn headless(mut self, downloads: Option<PathBuf>) -> Self {
        self.headless = true;
        if let Some(d) = downloads {
            self.downloads = d;
        }
        self
    }

    /// Asked to quit (File → Exit, `/exit`, the Scheduler's "Exit when done"): [`App::quit`].
    pub fn wants_exit(&self) -> bool {
        self.exiting
    }

    /// Every way MDM is asked to quit comes here: File → Exit, the tray's Exit, `/exit` (the
    /// command line, a second launch), Update now, and a queue's or a download's "Exit when done".
    /// The close that follows quits whatever Options' "Keep running when closing the window" says
    /// (`tray::on_close`); only closing the window itself follows that setting. As the app goes
    /// (`Drop`: `finish`) the downloads stop where they are and the list and the settings are
    /// saved, and the crash monitor is told it's a clean exit (main.rs). A headless run stops at
    /// its next pass (`wants_exit`). The session's end does the same at once (`end_session`).
    fn quit(&mut self, ctx: &egui::Context) {
        tracing::info!("quitting");
        self.exiting = true;
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    pub fn new(
        ctx: &egui::Context,
        rt: tokio::runtime::Handle,
        commands: std::sync::mpsc::Receiver<ipc::Incoming>,
        sink: ipc::Sink,
        loaded: store::Loaded,
        start: crate::Start,
    ) -> Self {
        // The look (#45): the chosen theme before anything is drawn.
        let theme_id = crate::theme::startup_id(&loaded.settings.theme);
        crate::theme::select(&theme_id);
        crate::theme::apply(ctx);
        // The zoom main.rs started at (View → Interface size, #262).
        let zoom = crate::scale::startup(loaded.settings.interface_size);
        let mut settings = loaded.settings;
        // A theme MDM no longer has is Graphite now, and saved so (plan 05.5c); not when
        // MDM_THEME chose another theme for this run (tests, screenshots).
        if theme_id == settings.theme {
            settings.theme = crate::theme::saved_id(&settings.theme, &crate::theme::current().id);
        }
        if settings.limiter_on_startup {
            settings.speed_limit_on = true;
        }
        crate::regional::set(&settings.regional);
        crate::webmark::set(settings.mark_downloads);
        if settings.proxy_mode == 2 {
            crate::pacfetch::refresh(&settings.proxy_script, &rt);
        }
        // "Launch on startup" is whatever the Run key says (the installer may have set it).
        // An entry written before #226 (by versions before 0.5.0, or by their installer) starts MDM
        // with its window in front: written again, with the argument that starts it in the
        // notification area. Only an entry for this very program (not one a copy elsewhere
        // wrote), and never by a portable copy, which writes nothing outside its folder.
        settings.launch_on_startup = crate::win32::run_at_startup();
        if settings.launch_on_startup && mdm_ipc::portable_dir().is_none() {
            crate::win32::update_run_at_startup();
        }
        // Browser integration: a registration that leads nowhere is repaired (upstream issue 818).
        crate::extension::repair_at_start();
        // The categories, for code that only has a `Category` (the list's own too).
        settings.publish_categories();
        // The remote control (#141): off unless Options → Remote turned it on.
        let remote = crate::remote::start(&rt, sink, &settings);
        let mut app = Self::assemble(
            ctx,
            rt,
            commands,
            store::Loaded { settings, ..loaded },
            start,
        );
        app.zoom = zoom;
        // The unfinished downloads' resume states: beside the window, which opens with the list
        // as saved (a folder that doesn't answer held its first frame for 21 s).
        let repaint = ctx.clone();
        app.read_resume_states(
            std::sync::Arc::new(crate::resumeread::from_disk),
            move || repaint.request_repaint(),
        );
        app.remote = remote;
        app.rss = crate::rss::Store::path()
            .map(|p| crate::rss::Store::load(&p))
            .unwrap_or_default();
        app
    }

    /// The window's state from `loaded`, setting nothing outside it: no global, nothing of the
    /// system's, no file read ([`App::new`] does those first). The menus' test builds one.
    fn assemble(
        ctx: &egui::Context,
        rt: tokio::runtime::Handle,
        commands: std::sync::mpsc::Receiver<ipc::Incoming>,
        loaded: store::Loaded,
        start: crate::Start,
    ) -> Self {
        let settings = loaded.settings;
        let mut queues = loaded.queues;
        if queues.len() < 2 {
            // The built-in queues' names are saved in English and translated where shown
            // (`t(&queue.name)`; a name the user typed is not in the catalog and stays).
            queues = vec![
                Queue::new(crate::i18n::mark("Main download queue"), false),
                Queue::new(crate::i18n::mark("Synchronization queue"), true),
            ];
        }
        for q in &mut queues {
            q.running = q.schedule.start_on_startup;
        }
        let (next_id, mut items) = (loaded.next_id, loaded.items);
        // D-021: torrents are a category of their own (lists from before had them by file
        // type); their files stay where they are.
        for i in &mut items {
            if i.torrent.is_some() {
                i.category = Category::Torrents;
            }
            // A user's category that is gone: General.
            if let Category::Custom(id) = i.category
                && crate::model::custom(id).is_none()
            {
                i.category = Category::General;
            }
        }
        let list = list::ListState::default();
        let downloads = dirs::download_dir()
            .or_else(|| dirs::home_dir().map(|h| h.join("Downloads")))
            .unwrap_or_else(|| PathBuf::from("."));
        let list_view = (settings.saved_view, settings.type_filter);
        App {
            rt,
            items,
            next_id,
            selection: Default::default(),
            list_stop: crate::panes::Stop::List,
            dock: None,
            dock_view: None,
            dock_now: Dock::default(),
            when_done: HashMap::new(),
            early_hand: None,
            one_row: false,
            main_files: HashMap::new(),
            main_looks: Vec::new(),
            opens: HashMap::new(),
            folder_asked: Vec::new(),
            #[cfg(test)]
            shows: Vec::new(),
            flyout: Default::default(),
            notified_at: None,
            after_notice: Vec::new(),
            #[cfg(test)]
            notices: Vec::new(),
            #[cfg(test)]
            notices_taken: false,
            #[cfg(test)]
            shared: Default::default(),
            confirm_stop: None,
            display: None,
            bar_places: Vec::new(),
            display_at: egui::Rect::NOTHING,
            scene_menu: false,
            scene: None,
            bar_focus: 0,
            toolbar_focus: 0,
            title_focus: 0,
            empty_focus: 0,
            list_width: 1240.0,
            maximized: None,
            layout_from: 0,
            a11y_lang: "",
            ui_ctx: ctx.clone(),

            paste: Default::default(),
            move_rename_for: None,
            move_many_for: Vec::new(),
            list_view,
            add_url: None,
            pages_waiting: Default::default(),
            pages_closed: false,
            batch_waiting: Default::default(),
            batch_closed: false,
            clip_paste: Default::default(),
            about: None,
            updates: None,
            shortcuts: None,
            tell_friend: None,
            helpers: None,
            shown_existing: None,
            shown_create_folder: None,
            drop_target_sample: false,
            extension: None,
            extension_weighed: false,
            auto_update: None,
            raise_updates: false,
            started: Instant::now(),
            update_checked_this_run: None,
            file_info: None,
            file_info_waiting: Default::default(),
            kept_answers: Default::default(),
            settings,
            settings_page: None,
            category_dlg: None,
            category_for_file_info: false,
            grabber: None,
            assistive_checked: None,
            extracts: Default::default(),
            deleter: {
                // A file that couldn't go is said in the notice: drawn when it is told.
                let ctx = ctx.clone();
                crate::deleter::Deleter::new(move || ctx.request_repaint())
            },
            gone_looks: Vec::new(),
            gone_check: std::sync::Arc::new(|dest: &std::path::Path| {
                model::finished_file_gone(Status::Complete, dest)
            }),
            gone_known: None,
            restarting: Default::default(),
            state_reads: Default::default(),
            queue_pick: None,
            drop_target: None,
            drops: Default::default(),
            after_stop: Vec::new(),
            confirm_category_delete: None,
            properties: Vec::new(),
            checksums: Vec::new(),
            batch: None,
            video_dlg: None,
            lookups: Default::default(),
            gallery_dlg: None,
            torrent_dlg: None,
            torrent_waiting: Default::default(),
            torrent_closed: false,
            add_trackers: None,
            torrent_files: None,
            rss: Default::default(),
            rss_dlg: None,
            rss_busy: Default::default(),
            rss_events: Default::default(),
            torrent_resync: HashMap::new(),
            torrent_idle_since: None,
            accountant: Default::default(),
            account_at: Instant::now(),
            account_saved: Instant::now(),
            torrent_fetched: HashMap::new(),
            torrent_speed: (0.0, Instant::now()),
            torrent_cap: (None, Instant::now()),
            global_cap: None,
            file_speed: (0.0, Instant::now(), 0),
            blocklist_busy: Default::default(),
            torrents_started: false,
            torrent_host: crate::torrents::Host::new(),
            remote: None,
            remote_torrents: Vec::new(),
            free_space: Default::default(),
            netwatch: Default::default(),
            debrid: Default::default(),
            debrid_from: 0,
            route: mdm_engine::Route::Any,
            adapter_paused: Vec::new(),
            helper_rates: HashMap::new(),
            helper_started: HashMap::new(),
            helper_own: HashMap::new(),
            limit_restarts: Vec::new(),
            find: crate::find::Query::default(),
            find_bar: crate::find::Bar::default(),
            notice: None,
            strip_note: None,
            importing: Default::default(),
            save_failed: None,
            moving: Vec::new(),
            turn_off: None,
            global: std::sync::Arc::new(mdm_engine::limiter::Limiter::new(None)),
            host_limits: Default::default(),
            quota: Default::default(),
            limit_notice: None,
            tray: None,
            tray_limiter: None,
            tray_last_focused: None,
            // Started with the session (#226): hidden from the first frame.
            hidden: start == crate::Start::Session,
            trim_when_hidden: (start == crate::Start::Session)
                .then(|| Instant::now() + next_trim(0)),
            trims_since_hidden: 0,
            at_login: (start == crate::Start::Session).then(Instant::now),
            at_login_icon: None,
            at_login_checked: None,
            exiting: false,
            headless: false,
            confirm_delete: None,

            confirm_redownload: None,
            duplicate: None,
            duplicates_waiting: Default::default(),
            duplicate_cleared: false,
            downloads,
            dirty: false,
            secrets_confirmed: 0,
            last_save: Instant::now(),
            saver: store::Saver::new(),
            rss_saver: store::Saver::writing("rss saver", crate::rss::write),
            theme_checked: None,
            zoom: 1.0,
            fitted: false,
            // The built-ins until the watcher's first look at the themes folder (#719).
            theme_list: crate::themefile::list_in(None, None),
            theme_files_seen: 0,
            ticked: None,
            caption_set: false,
            // The system's title bar is the frame's own: nothing to apply for it.
            drawn_frame: Some(false),
            main_hwnd: None,
            list,
            icons: ShellIcons,
            open_menu: None,
            alt_down: false,
            alt_alone: false,
            popup: None,
            popup_serial: 0,

            queues,
            failures: HashMap::new(),
            stopped_by_hand: Default::default(),
            saved_by_hand: Default::default(),
            clock: None,
            wake: Default::default(),
            commands,
        }
    }

    fn item(&mut self, id: u64) -> Option<&mut Item> {
        self.items.iter_mut().find(|i| i.id == id)
    }

    /// The one download single-download commands act on (Properties, Open…).
    fn selected_item(&self) -> Option<&Item> {
        self.selection
            .one()
            .and_then(|id| self.items.iter().find(|i| i.id == id))
    }

    /// The downloads a command acts on: those selected, in list order; a right-clicked one
    /// outside the selection alone.
    fn targets(&self, target: Option<u64>) -> Vec<u64> {
        match target {
            Some(t) if !self.selection.contains(t) => vec![t],
            _ => self.selection.ids().to_vec(),
        }
    }

    /// The downloads the selection-wide commands would act on.
    fn chosen(&self, target: Option<u64>) -> Vec<&Item> {
        self.targets(target)
            .into_iter()
            .filter_map(|id| self.listed_items().find(|i| i.id == id))
            .collect()
    }

    /// What an empty list shows (plan 14, in precedence): the first start, a search that hides
    /// every row of the view, Show finished hiding them all, or nothing in this view and type.
    fn empty_message(&self) -> EmptyMessage {
        let before_find = self.find.active() && !self.view_ids().is_empty();
        let finished_hidden = !self.settings.show_finished && {
            let (view, ty) = (self.shown_view(), self.settings.type_filter);
            self.listed_items().any(|i| {
                let s = self.state(i);
                s == State::Complete && views::listed(view, ty, true, views::kind_of(i), s)
            })
        };
        let any = self.listed_items().next().is_some();
        let empty = views::empty(any, before_find, finished_hidden);
        let title = views::empty_title(empty, self.settings.type_filter);
        let first = empty == views::Empty::FirstStart;
        match empty {
            views::Empty::FirstStart => EmptyMessage {
                first,
                title,
                // i18n: in the empty download list at the first start, under its title
                why: Some(
                    "Paste a link anywhere in this window, drop one here, or click a download in your browser with the Grabbit extension on.",
                ),
                buttons: vec![
                    // i18n: button in the empty download list: adds the copied link (Ctrl+V, beside it)
                    ("Paste a link", Cmd::AddFromClipboard),
                    // i18n: button in the empty download list: opens Options → Browser extension
                    ("Get the browser extension", Cmd::GetExtension),
                ],
            },
            views::Empty::NoMatch => EmptyMessage {
                first,
                title: crate::i18n::fmt(
                    // i18n: title in the empty download list when the search finds nothing; {text} is what was typed in Find
                    crate::i18n::t("No downloads match \u{201c}{text}\u{201d}"),
                    &[("text", &crate::i18n::isolate(self.find.text.trim()))],
                ),
                // i18n: in the empty download list, under its title
                why: Some("The search hides every download in this view."),
                // i18n: button in the empty download list: empties the Find field
                buttons: vec![("Clear search", Cmd::ClearSearch)],
            },
            views::Empty::OnlyFinished => EmptyMessage {
                first,
                title,
                why: None,
                // i18n: button in the empty download list: turns Show finished downloads on
                buttons: vec![("Show finished downloads", Cmd::ToggleShowFinished)],
            },
            views::Empty::Nothing => EmptyMessage {
                first,
                title,
                why: None,
                // i18n: button in the empty download list: the All view and All types
                buttons: vec![("Show everything", Cmd::ShowEverything)],
            },
        }
    }

    /// An empty list's state, centred in its rows' area `body` (English): its title, the reason
    /// and its buttons (listbars::empty); `keys`: the list's Tab stop holds them (Left / Right
    /// move, Enter or Space press). The command of a button pressed.
    fn empty_state(&mut self, ui: &mut Ui, body: egui::Rect, keys: bool) -> Option<Cmd> {
        let e = self.empty_message();
        self.empty_focus = self.empty_focus.min(e.buttons.len().saturating_sub(1));
        let buttons: Vec<_> = e.buttons.iter().map(|(l, c)| (*l, c.hint())).collect();
        let shown = crate::listbars::Empty {
            first: e.first,
            title: &e.title,
            why: e.why,
            buttons: &buttons,
        };
        let focus = keys.then_some(self.empty_focus);
        let mut pressed = crate::listbars::empty(ui, body, &shown, focus);
        if keys && !buttons.is_empty() {
            self.empty_focus = bar_step(ui, self.empty_focus, buttons.len());
            let key = |k| ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, k));
            if key(egui::Key::Enter) || key(egui::Key::Space) {
                pressed = Some(self.empty_focus);
            }
        }
        pressed.map(|k| e.buttons[k].1)
    }

    /// The strip under the list: how many downloads are shown and selected, how many run and
    /// how fast in all (beyond IDM, which has no status bar), and at its end the light/dark
    /// button (1.0.1): true when it was clicked.
    fn status_strip(
        &self,
        ui: &mut Ui,
        layout: &chrome::Layout,
        o: Pos2,
        w: f32,
        h: f32,
        shown: usize,
    ) -> bool {
        let p = &ui.painter().clone();
        let top = o.y + layout.strip_top(h);
        let n = shown as u64;
        // While the search narrows the list: how many of the view's it shows.
        let mut left = if self.find.active() {
            let all = self.view_ids().len() as u64;
            crate::i18n::fmt(
                // i18n: the status strip while a search narrows the list: {shown} downloads shown of {n}
                &crate::i18n::tn(all, "{shown} of {n} download", "{shown} of {n} downloads"),
                &[("shown", &n.to_string())],
            )
        } else {
            crate::i18n::tn(n, "{n} download", "{n} downloads")
        };
        let selected = self.selection.ids().len() as u64;
        if selected > 1 {
            left += "   ";
            left += &crate::i18n::tn(selected, "{n} selected", "{n} selected");
        }
        // A passing note (E3), after the counts, until its time; drawn again when it ends.
        if let Some((note, left_for)) = strip_note_now(&self.strip_note, Instant::now()) {
            left += "   ";
            left += note;
            ui.ctx().request_repaint_after(left_for);
        }
        // The status bar (plan 05b): on `panel` with a rule above it, 12-point muted text 12 in
        // from each side.
        let c = crate::theme::colors();
        let band = egui::Rect::from_min_max(pos2(o.x, top), pos2(o.x + w, o.y + h));
        p.rect_filled(winui::rect(band), 0.0, c.panel);
        winui::fill_l(p, o.x, top, o.x + w - 1.0, top, c.menubar_line);
        let font = winui::segoe();
        let baseline = top + 1.0 + ((layout.strip_h - 1.0) / 2.0).floor() + 4.0;
        // A list file Import is reading (upstream issue 805), before what runs.
        let reading = self.importing.pending().next().map(|path| {
            let file = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            crate::i18n::fmt(
                // i18n: the status strip while Tasks → Import reads a file; {file} is its name
                crate::i18n::t("Reading {file}..."),
                &[("file", &crate::i18n::isolate(&file))],
            )
        });
        // The Speed Limiter while on (upstream issue 1191), left of what runs: forgotten on, it
        // is why downloads are slow. Left out where the right half (before the light/dark
        // button) has no room for it; the tray's tip still says it.
        let join = |parts: [Option<String>; 3]| {
            let parts: Vec<String> = parts.into_iter().flatten().collect();
            (!parts.is_empty()).then(|| parts.join("   "))
        };
        let activity = self.activity();
        // Where the strip's text ends, before the light/dark button.
        let end = w - 8.0 - chrome::MODE_BUTTON.x;
        let half = end / 2.0 - 18.0;
        let right = match join([reading.clone(), self.limiter_hint(), activity.clone()]) {
            Some(all) if winui::text_width_font(p, font.clone(), &all) <= half => Some(all),
            _ => join([reading, None, activity]),
        };
        let right_w = right
            .as_ref()
            .map_or(0.0, |r| winui::text_width_font(p, font.clone(), r).ceil());
        // The light/dark button at the trailing end, 4 in, centred in the strip.
        let mode = egui::Rect::from_min_size(
            pos2(
                o.x + w - 4.0 - chrome::MODE_BUTTON.x,
                (top + 1.0 + (layout.strip_h - 1.0 - chrome::MODE_BUTTON.y) / 2.0).round(),
            ),
            chrome::MODE_BUTTON,
        );
        let shown = winui::ellipsize(p, &font, &left, (end - 24.0 - right_w).max(0.0));
        // The mockup's secondary ink.
        let ink = c.text_secondary;
        let drawn = winui::text_font(p, font.clone(), o.x + 12.0, baseline, &shown, ink);
        if shown != left {
            winui::full_on_hover(ui, drawn, "strip-left", &left);
        }
        if let Some(right) = right {
            let x = o.x + end - right_w;
            winui::text_font(p, font, x, baseline, &right, ink);
        }
        chrome::mode_button(
            ui,
            mode,
            crate::theme::dark(),
            ink,
            !crate::theme::one_sided(),
        )
    }

    /// "2 downloading, 1.25 MB/s" while downloads run (the status strip, the tray's tip).
    fn activity(&self) -> Option<String> {
        let running: Vec<&Item> = self.items.iter().filter(|i| i.live.is_some()).collect();
        if running.is_empty() {
            return None;
        }
        let speed: f64 = running.iter().map(|i| i.rate()).sum();
        Some(crate::i18n::fmt(
            // i18n: {count} = "2 downloading"; {speed} = all of them together, like "1.25 MB/s"
            crate::i18n::t("{count}, {speed}"),
            &[
                (
                    "count",
                    &crate::i18n::tn(running.len() as u64, "{n} downloading", "{n} downloading"),
                ),
                ("speed", &model::rate(speed)),
            ],
        ))
    }

    /// The list's rows as drawn: the view's downloads in the list's order that Find lets
    /// through (Find, Select all and scrolling count these, so they match what is shown).
    fn shown_ids(&self) -> Vec<u64> {
        if !self.find.active() {
            return self.view_ids();
        }
        self.list_rows().0
    }

    /// The rows the list draws ([`Self::shown_ids`]) with their cells.
    fn list_rows(&self) -> (Vec<u64>, Vec<list::Row>) {
        self.list_rows_in(self.shown_view())
    }

    /// [`Self::list_rows`] in `view`, the one shown (a frame works it out once): All's groups
    /// each after a rule.
    fn list_rows_in(&self, view: View) -> (Vec<u64>, Vec<list::Row>) {
        let running = self.running();
        let mut group = None;
        self.view_items_in(view)
            .into_iter()
            .filter(|(it, _)| !self.find.active() || self.find.matches(it))
            .map(|(it, state)| {
                let mut row = self.row(it, state, running);
                let g = (view == View::All).then(|| views::group(state));
                row.rule_before = group.is_some_and(|last| last != g);
                group = Some(g);
                (it.id, row)
            })
            .unzip()
    }

    /// The downloads the list is about: the app's, or a scene's made-up ones.
    fn listed_items(&self) -> impl Iterator<Item = &Item> {
        let made_up = self.scene.as_ref().map(|s| s.items());
        let real = if made_up.is_some() {
            &[]
        } else {
            self.items.as_slice()
        };
        real.iter().chain(made_up.into_iter().flatten())
    }

    /// Is `i` a finished torrent the session shares now (its phase Finished, as the row menu's
    /// `going` reads it)?
    fn is_sharing(&self, i: &Item) -> bool {
        #[cfg(test)]
        if i.status == Status::Complete && self.shared.contains(&i.id) {
            return true;
        }
        i.status == Status::Complete
            && i.torrent.as_ref().is_some_and(|spec| {
                self.torrent_host
                    .get()
                    .and_then(|t| t.seen(&spec.hash))
                    .is_some_and(|s| s.phase == mdm_torrent::Phase::Finished)
            })
    }

    /// Was `i`, a finished torrent, stopped sharing by hand (while Keep sharing is on)?
    fn unshared(&self, i: &Item) -> bool {
        i.status == Status::Complete
            && self.settings.torrent_keep_sharing
            && i.torrent
                .as_ref()
                .is_some_and(|t| self.settings.torrent_unshared.contains(&t.hash))
    }

    /// Start (`on`) or Stop sharing changes `i` now: it is the other way, and no action on it
    /// is under way.
    fn can_share(&self, i: &Item, on: bool) -> bool {
        // A scene's (`/show list:`): drawn as a sharing torrent's are.
        if self.scene.is_some() {
            return !on && self.state(i) == State::Sharing;
        }
        (if on {
            self.unshared(i)
        } else {
            self.is_sharing(i)
        }) && i
            .torrent
            .as_ref()
            .is_some_and(|t| !self.torrent_host.busy(&t.hash))
    }

    /// `i`'s state as the list shows it (plan 14's state table).
    fn state(&self, i: &Item) -> State {
        if let Some(now) = self.scene.as_ref().and_then(|s| s.now(i.id)) {
            return now.state;
        }
        views::state_of(i, self.is_sharing(i))
    }

    /// Does `i` run now?
    fn runs(&self, i: &Item) -> bool {
        match self.scene.as_ref().and_then(|s| s.now(i.id)) {
            Some(now) => matches!(now.state, State::Downloading | State::Checking),
            None => i.live.is_some(),
        }
    }

    /// The settings as saved: the user's own choices for the list while a scene shows it with
    /// others.
    fn settings_to_save(&self) -> std::borrow::Cow<'_, Settings> {
        let Some(scene) = &self.scene else {
            return std::borrow::Cow::Borrowed(&self.settings);
        };
        let mut s = self.settings.clone();
        s.saved_view = scene.kept.view;
        s.type_filter = scene.kept.kind;
        s.show_finished = scene.kept.show_finished;
        s.list_sort = scene.kept.sort;
        s.row_density = scene.kept.density;
        s.list_columns = scene.kept.columns;
        std::borrow::Cow::Owned(s)
    }

    /// `/show list:<scene>`: the list with made-up downloads (listscene.rs).
    /// `dock`: `+dock:<state>[:<tab>]`, a made-up download of that state in the dock (plan 14c).
    fn show_scene(
        &mut self,
        board: crate::listscene::Board,
        dock: Option<(crate::listscene::Docked, progress::dock::Tab)>,
        ctx: &egui::Context,
    ) {
        use crate::listscene::{self, Board, Kept, Scene};
        // The narrow scene's own window may still be there: the user's size is the one it kept.
        let kept = self.scene.as_ref().map(|s| (s.kept.size, s.kept.maximized));
        let (size, maximized) = match kept {
            Some((Some(size), maximized)) => (size, maximized),
            _ if self.maximized == Some(true) => {
                let normal = self
                    .settings
                    .window
                    .map(|[_, _, w, h]| egui::vec2(w as f32, h as f32) / ctx.zoom_factor());
                (normal.unwrap_or(ctx.content_rect().size()), true)
            }
            _ => (ctx.content_rect().size(), false),
        };
        self.end_scene(ctx);
        let kept = Kept {
            view: self.settings.saved_view,
            kind: self.settings.type_filter,
            show_finished: self.settings.show_finished,
            sort: self.settings.list_sort,
            density: self.settings.row_density,
            columns: self.settings.list_columns,
            find: std::mem::take(&mut self.find.text),
            selection: self.selection.clone(),
            scroll: self.list.scroll,
            dock: self.dock.take(),
            dock_tab: self.dock_now.tab,
            size: (board == Board::Narrow).then_some(size),
            maximized,
        };
        let mut scene = Scene::new(board, kept);
        self.dock_view = None;
        if let Some((state, tab)) = dock {
            self.dock = Some(scene.add_docked(state));
            self.dock_now.tab = tab;
        }
        self.settings.saved_view = View::All;
        self.settings.type_filter = match board {
            Board::Torrents => TypeFilter::Torrent,
            Board::Nothing => TypeFilter::Video,
            _ => TypeFilter::All,
        };
        if dock.is_some() {
            self.settings.type_filter = TypeFilter::All;
        }
        self.settings.show_finished = board != Board::OnlyFinished;
        if board == Board::NoMatch {
            self.find.text = "quarterly".to_owned();
        }
        let mut rows: Vec<u64> = listscene::selected(board)
            .iter()
            .filter_map(|name| scene.id(name))
            .collect();
        if let Some(id) = self.dock
            && rows.len() < 2
        {
            rows = vec![id];
        }
        let asks = scene.id(listscene::CANT_RESUME);
        let docked_asks = dock.is_some_and(|(state, _)| state == listscene::Docked::CantResume);
        self.scene = Some(scene);
        self.selection.set_all(&rows);
        self.list.scroll = 0.0;
        // The dock's row in sight, as `reveal` shows a download's.
        let docked = self.dock;
        self.list.scroll_to = self.shown_ids().iter().position(|id| Some(*id) == docked);
        self.list.set_keys(!rows.is_empty());
        if board == Board::Narrow {
            let size = egui::vec2(860.0, size.y);
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
        }
        match board {
            Board::Options => self.display = Some(Default::default()),
            Board::Menu => self.scene_menu = true,
            Board::Confirm => {
                self.confirm_stop = asks.map(|id| self.stop_ask(vec![id], Vec::new(), false))
            }
            _ => {}
        }
        if docked_asks && let Some(id) = self.dock {
            self.confirm_stop = Some(self.stop_ask(vec![id], Vec::new(), false));
        }
        ctx.request_repaint();
    }

    /// Stop's question about `ask`, which can't resume; `rest` can. `at_bar`: Stop was for
    /// a selection of several.
    fn stop_ask(&self, ask: Vec<u64>, rest: Vec<u64>, at_bar: bool) -> StopAsk {
        let names: Vec<&Item> = ask
            .iter()
            .filter_map(|id| self.listed_items().find(|i| i.id == *id))
            .collect();
        let text = match names.as_slice() {
            [one] => cant_resume_text(&one.file_name),
            _ => crate::i18n::tn(
                ask.len() as u64,
                "{n} of them can't resume: stopped now, it starts over from the beginning next time.",
                "{n} of them can't resume: stopped now, they start over from the beginning next time.",
            ),
        };
        let question = dialogs::Confirm::new(
            // i18n: window title: Stop on a download that can't resume
            crate::i18n::mark("Can't resume"),
            text.clone(),
        )
        .answers(
            // i18n: button after Stop on a download its server can't resume: stop it all the same
            crate::i18n::mark("Stop anyway"),
            // i18n: button after Stop on a download its server can't resume: go on downloading
            crate::i18n::mark("Keep downloading"),
        );
        StopAsk {
            ask,
            rest,
            text,
            at_bar,
            from: self.list_stop,
            at: Default::default(),
            window: question,
        }
    }

    /// The user's own list again, after a scene.
    fn end_scene(&mut self, ctx: &egui::Context) {
        let Some(scene) = self.scene.take() else {
            return;
        };
        let kept = scene.kept;
        self.settings.saved_view = kept.view;
        self.settings.type_filter = kept.kind;
        self.settings.show_finished = kept.show_finished;
        self.settings.list_sort = kept.sort;
        self.settings.row_density = kept.density;
        self.settings.list_columns = kept.columns;
        self.find.text = kept.find;
        self.selection = kept.selection;
        self.list_view = (self.shown_view(), kept.kind);
        self.list.scroll = kept.scroll;
        if let Some(size) = kept.size {
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
            if kept.maximized {
                ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(true));
            }
            // Until the window is that size again it isn't the user's.
            self.layout_from = ctx.cumulative_pass_nr() + 3;
        }
        self.dock = kept.dock;
        self.dock_view = None;
        self.dock_now = Dock {
            tab: kept.dock_tab,
            ..Dock::default()
        };
        self.popup = None;
        self.display = None;
        self.confirm_stop = None;
        self.scene_menu = false;
    }

    /// `i`'s transfer rate and seconds left as its row shows them.
    fn pace(&self, i: &Item, state: State) -> (Option<f64>, Option<f64>) {
        match self.scene.as_ref().and_then(|s| s.now(i.id)) {
            Some(now) => (now.rate, now.left),
            None => (views::shown_rate(i, state), views::seconds_left(i)),
        }
    }

    /// The header's counts this frame (views::counts: one pass).
    fn counts(&self) -> views::Counts {
        views::counts(
            self.listed_items()
                .map(|i| (views::kind_of(i), self.state(i))),
            self.settings.type_filter,
            self.settings.show_finished,
        )
    }

    /// The view the list shows: the saved one, All while it is Sharing and nothing shares.
    fn shown_view(&self) -> View {
        views::shown_view(self.settings.saved_view, &self.counts())
    }

    /// The sort in use: the chosen one, Name while its column is hidden.
    fn sort_in_use(&self) -> ListSort {
        self.settings.list_sort.in_use(self.list.shown)
    }

    /// The row note (plan 14's rows): the host, "Video, <host>", "Torrent, 12 peers", "<host>,
    /// stopped at 64%", "Sharing, 1.40 ratio", the queue's name, the folder, "Error: <reason>".
    fn note(&self, it: &Item, state: State) -> String {
        let host = it.url.host_str().unwrap_or_default().to_owned();
        let kind = views::kind_of(it);
        let what = match kind {
            // i18n: a row's note: what the download is, before its state ("Torrent, 12 peers")
            TypeFilter::Torrent => crate::i18n::t("Torrent").to_owned(),
            // i18n: a row's note: what the download is ("Video, youtube.com")
            TypeFilter::Video => crate::i18n::fmt(
                crate::i18n::t("Video, {host}"),
                &[("host", &crate::i18n::ltr(&host))],
            ),
            _ => crate::i18n::ltr(&host),
        };
        let service = it.remote.as_ref().and_then(|r| {
            self.settings
                .debrid_accounts
                .iter()
                .find(|a| a.id == r.account)
                .map(|a| a.service.name().to_owned())
        });
        match state {
            State::Error | State::ExpiredLink | State::WebPage => crate::i18n::fmt(
                // i18n: a failed row's note; {reason} is why it failed
                crate::i18n::t("Error: {reason}"),
                &[(
                    "reason",
                    it.error.as_deref().unwrap_or(crate::i18n::t("Error")),
                )],
            ),
            // i18n: a torrent's note while it reads its files to check them
            State::Checking => crate::i18n::t("Torrent, checking files").to_owned(),
            State::Stopped | State::Waiting if it.torrent_checking().is_some() => {
                crate::i18n::t("Torrent, checking files").to_owned()
            }
            State::Waiting => self
                .queues
                .iter()
                .find(|q| q.items.contains(&it.id))
                .map(|q| crate::i18n::t(&q.name).to_owned())
                .or_else(|| {
                    self.quota.held.contains(&it.id).then(|| {
                        crate::i18n::t("Waiting: the download limit is reached (Scheduler)")
                            .to_owned()
                    })
                })
                .unwrap_or_default(),
            State::Complete => {
                crate::i18n::isolate(&dialogs::display_path(it.dest.parent().unwrap_or(&it.dest)))
            }
            State::Sharing => crate::i18n::fmt(
                // i18n: a sharing torrent's note; {ratio} is what it sent against what it took, "1.40"
                crate::i18n::t("Sharing, {ratio} ratio"),
                &[(
                    "ratio",
                    &it.torrent.as_ref().map_or(String::new(), |t| {
                        crate::torrents::share_ratio_text(t.uploaded, it.downloaded)
                    }),
                )],
            ),
            State::Stopped => match it.fraction() {
                Some(f) => crate::i18n::fmt(
                    // i18n: a stopped row's note; {what} is the host or "Torrent", {percent} how far it came, "64%"
                    crate::i18n::t("{what}, stopped at {percent}"),
                    &[("what", &what), ("percent", &crate::i18n::percent(f, 0))],
                ),
                None => what,
            },
            State::Downloading => match (kind, service) {
                (_, Some(service)) => crate::i18n::fmt(
                    // i18n: a debrid download's note; {host} where it comes from, {service} the account's service, "Real-Debrid"
                    crate::i18n::t("{host} via {service}"),
                    &[("host", &crate::i18n::ltr(&host)), ("service", &service)],
                ),
                (TypeFilter::Torrent, None) => crate::i18n::fmt(
                    // i18n: a downloading torrent's note: {peers} is "12 peers"
                    crate::i18n::t("Torrent, {peers}"),
                    &[(
                        "peers",
                        &crate::i18n::tn(
                            it.torrent.as_ref().map_or(0, |t| t.peers as u64),
                            "{n} peer",
                            "{n} peers",
                        ),
                    )],
                ),
                _ => what,
            },
        }
    }

    /// What a screen reader says for a row (plan 14's row accessible name).
    fn spoken(&self, it: &Item, state: State, cells: &[String; list::COLS]) -> String {
        let pct = it.fraction().map(|f| crate::i18n::percent(f, 0));
        let pct_or = |s: &str| pct.clone().unwrap_or_else(|| s.to_owned());
        let what = match state {
            State::Downloading => match (it.at_service(), &pct, it.finishing(true)) {
                (Some(at), ..) => at,
                (None, Some(p), Some(_)) => crate::i18n::fmt(
                    // i18n: a row to screen readers while the file is checked or joined; {percent} how far, "38%"
                    crate::i18n::t("{percent} downloading, finishing"),
                    &[("percent", p)],
                ),
                (None, Some(p), None) => crate::i18n::fmt(
                    // i18n: a row to screen readers while it downloads; {percent} how far, "38%"
                    crate::i18n::t("{percent} downloading"),
                    &[("percent", p)],
                ),
                (None, None, _) => crate::i18n::fmt(
                    // i18n: a row of unknown size to screen readers; {received} how much came, "12.0 MB"
                    crate::i18n::t("downloading, {received}"),
                    &[("received", &model::size_list(it.downloaded))],
                ),
            },
            State::Checking => crate::i18n::fmt(
                // i18n: a torrent's row to screen readers while it checks its files; {percent} how far
                crate::i18n::t("checking files, {percent}"),
                &[("percent", &pct_or("0%"))],
            ),
            State::Stopped => crate::i18n::fmt(
                // i18n: a stopped row to screen readers; {percent} how far it came
                crate::i18n::t("stopped at {percent}"),
                &[("percent", &pct_or("0%"))],
            ),
            State::Error | State::ExpiredLink | State::WebPage => crate::i18n::fmt(
                // i18n: a failed row to screen readers; {percent} how far it came, {reason} why it failed
                crate::i18n::t("error at {percent}, {reason}"),
                &[
                    ("percent", &pct_or("0%")),
                    ("reason", it.error.as_deref().unwrap_or_default()),
                ],
            ),
            // i18n: a waiting row to screen readers
            State::Waiting => crate::i18n::t("waiting").to_owned(),
            State::Sharing => crate::i18n::fmt(
                // i18n: a sharing torrent's row to screen readers; {rate} what it sends, "310 KB/s"
                crate::i18n::t("sharing, {rate} sending"),
                &[(
                    "rate",
                    &it.torrent
                        .as_ref()
                        .map_or(String::new(), |t| model::rate(t.up_speed)),
                )],
            ),
            // i18n: a finished row to screen readers
            State::Complete => crate::i18n::t("complete").to_owned(),
        };
        let mut parts = vec![cells[list::NAME].clone(), what];
        if state != State::Sharing && !cells[list::RATE].is_empty() {
            parts.push(cells[list::RATE].clone());
        }
        if !cells[list::LEFT].is_empty() {
            // i18n: a row to screen readers: how long it still takes, "22m left"
            parts.push(crate::i18n::fmt(
                crate::i18n::t("{time} left"),
                &[("time", &cells[list::LEFT])],
            ));
        }
        if !cells[list::SIZE].is_empty() {
            parts.push(cells[list::SIZE].clone());
        }
        if !cells[list::ADDED].is_empty() {
            // i18n: a row to screen readers: when it was added, "08:31" or "Nov 19"
            parts.push(crate::i18n::fmt(
                crate::i18n::t("added {when}"),
                &[("when", &cells[list::ADDED])],
            ));
        }
        parts.join(", ")
    }

    /// One download's row in the list, in `state`.
    fn row(&self, it: &Item, state: State, running: usize) -> list::Row {
        let (rate, left) = self.pace(it, state);
        let rate = rate.map(|r| {
            if state == State::Sharing {
                crate::i18n::fmt(
                    // i18n: a sharing torrent's transfer rate: what it sends, "310 KB/s up"
                    crate::i18n::t("{rate} up"),
                    &[("rate", &model::rate(r))],
                )
            } else {
                model::rate(r)
            }
        });
        let added = it
            .added
            .as_deref()
            .and_then(model::stamp_time)
            .map_or(String::new(), |t| {
                views::added_text(t, crate::clock::now().naive_local())
            });
        let cells = [
            it.file_name.clone(),
            rate.unwrap_or_default(),
            left.map_or(String::new(), views::short_duration),
            it.size.map_or(String::new(), model::size_list),
            added,
        ];
        let main = self.main_files.get(&it.id);
        // The dock's own row drops its primary: the dock has it.
        let docked = self.dock == Some(it.id);
        let commands = views::hover_commands(state, main, docked)
            .into_iter()
            .map(|c| list::Command {
                icon: c.icon(),
                label: crate::i18n::t(c.label()).to_owned(),
            })
            .collect();
        let extracting = self.extracts.extracting(it.id);
        let receiving = it.live.is_some() && !it.past_last_byte();
        list::Row {
            glyph: if extracting {
                crate::glyph::Glyph::Running(None)
            } else {
                crate::glyph::Glyph::of(state, it.ring_share())
            },
            spoken: self.spoken(it, state, &cells),
            cells,
            note: if extracting {
                // i18n: a download's state: its archive is being extracted (#37)
                crate::i18n::t("Extracting...").to_owned()
            } else {
                self.note(it, state)
            },
            note_stays: extracting || state.is_error(),
            error: state.is_error(),
            rule_before: false,
            commands,
            // The limit holding it back (upstream issue 1191), in the Transfer rate cell's tip.
            rate_tip: receiving
                .then(|| self.limit_of(it, running))
                .flatten()
                .map(model::Limit::tip),
        }
    }
    /// How many downloads run now: the ones sharing the limit for all downloads together.
    fn running(&self) -> usize {
        self.items.iter().filter(|i| i.live.is_some()).count()
    }

    /// The speed limit holding a running download back (upstream issue 1191,
    /// `model::Limit::binding`): its own as its job has it now (a video's or a gallery's as it
    /// was started with, `helper_limits`), against the limit for all downloads together while
    /// that applies, shared by `running` downloads ([`Self::running`]).
    fn limit_of(&self, it: &Item, running: usize) -> Option<model::Limit> {
        let live = it.live.as_ref()?;
        let one = if live.dl.is_helper() {
            self.helper_limits(it.id).0
        } else {
            live.dl.speed_limit()
        };
        model::Limit::binding(one, self.global_cap, running)
    }

    /// The Speed Limiter's word for the status strip and the tray's tip (upstream issue 1191),
    /// while either of its limits is on (`model::limiter_hint`).
    fn limiter_hint(&self) -> Option<String> {
        model::limiter_hint(self.settings.speed_limit(), self.global_cap)
    }

    /// The view's downloads in the list's order, before Find.
    fn view_ids(&self) -> Vec<u64> {
        self.view_items().iter().map(|(i, _)| i.id).collect()
    }

    /// [`Self::view_ids`]'s downloads themselves with their states: the view and the type's,
    /// Show finished applied, sorted by the sort in use (All in its groups; each key worked out
    /// once, not at every comparison).
    fn view_items(&self) -> Vec<(&Item, State)> {
        self.view_items_in(self.shown_view())
    }

    fn view_items_in(&self, view: View) -> Vec<(&Item, State)> {
        let (ty, show_finished) = (self.settings.type_filter, self.settings.show_finished);
        let mut rows: Vec<(State, views::SortKey, &Item)> = self
            .listed_items()
            .map(|i| (self.state(i), i))
            .filter(|(s, i)| views::listed(view, ty, show_finished, views::kind_of(i), *s))
            .map(|(s, i)| {
                let (rate, time_left) = self.pace(i, s);
                let mut key = views::sort_key(i, s);
                (key.rate, key.time_left) = (rate, time_left);
                (s, key, i)
            })
            .collect();
        views::sort_rows(&mut rows, view, self.sort_in_use());
        rows.into_iter().map(|(s, _, i)| (i, s)).collect()
    }
    // ---- actions ---------------------------------------------------------------------------

    fn add(&mut self, fi: &mut FileInfo, start: Start) {
        // Only a folder other than the category's becomes its new one (an unchanged folder
        // stays "the default", following Downloads).
        if let Some((cat, dir)) = fi.remembered() {
            self.settings
                .keep_category_dir(cat, std::path::Path::new(&dir), &self.downloads);
        }
        let id = self.push_item(
            fi.url.clone(),
            fi.dest(),
            fi.category,
            fi.description.clone(),
            fi.size(),
            fi.login.clone(),
            fi.context.clone(),
            if fi.context.referer.is_some() || fi.context.cookies.is_some() {
                crate::i18n::mark("from the browser")
            } else {
                crate::i18n::mark("with Add URL")
            },
        );
        self.name_guessed(id, fi.name_guessed());
        self.set_direct(id, fi.direct);
        self.number_at_start(id);
        if matches!(start, Start::Now) {
            // Later: the answer is closed (its download starts some other time).
            if let Some(k) = fi.take_kept() {
                self.kept_answers.insert(id, k);
            }
            self.start(id, Show::New);
        } else {
            // "Download Later": the main download queue (IDM's default), or the one picked.
            self.queue_later(vec![id], self.settings.queue_panel_later);
        }
        self.reveal(id);
        self.dirty = true;
    }

    /// Options → Downloads → "Start downloading immediately while displaying Download File
    /// Info": once the address answered (name and size known) and its folder exists, the
    /// download starts behind the dialog; the dialog's answer then keeps, moves or drops it.
    fn start_early(&mut self, fi: &mut FileInfo) {
        if !self.settings.start_immediately || fi.early.is_some() || !fi.probed() {
            return;
        }
        // Once Save As has been looked at off the window's thread (#743): its name numbered in
        // its folder, and the folder there. A folder still to be created waits for the dialog's
        // question; a look still under way, for its answer.
        if fi.folder_found() != Some(true) {
            return;
        }
        let dest = fi.dest();
        let id = self.push_item(
            fi.url.clone(),
            dest,
            fi.category,
            fi.description.clone(),
            fi.size(),
            fi.login.clone(),
            fi.context.clone(),
            if fi.context.referer.is_some() || fi.context.cookies.is_some() {
                crate::i18n::mark("from the browser")
            } else {
                crate::i18n::mark("with Add URL")
            },
        );
        self.set_direct(id, fi.direct);
        self.number_at_start(id);
        fi.early = Some(id);
        if let Some(k) = fi.take_kept() {
            self.kept_answers.insert(id, k);
        }
        // Quiet until the dialog's answer, a failure too.
        self.start_failed(id, Show::None);
    }

    /// Download File Info closed with Start / Later on a download that started early.
    fn adopt_early(&mut self, fi: &FileInfo, id: u64, start: Start) {
        if let Some((cat, dir)) = fi.remembered() {
            self.settings
                .keep_category_dir(cat, std::path::Path::new(&dir), &self.downloads);
        }
        let dest = fi.dest();
        let now = matches!(start, Start::Now);
        let Some(item) = self.item(id) else { return };
        item.category = fi.category;
        item.description = fi.description.clone();
        let moved = item.dest != dest;
        if moved {
            // Another name or folder than the one it started at: the data so far goes and it
            // starts over there.
            self.stop(id);
            self.after_stop.push((id, Some((dest, now))));
            // Finished already, its When done chosen by hand is for its second finish; but for
            // what was done at the first (Exit, Shut down…).
            if let Some((_, hand)) = self.early_hand.take_if(|h| h.0 == id)
                && progress::when_done_of(hand.0, hand.1).is_none()
            {
                self.when_done.insert(id, hand);
            }
        } else if now {
            let (live, complete) = self
                .items
                .iter()
                .find(|i| i.id == id)
                .map_or((false, false), |i| {
                    (i.live.is_some(), i.status == Status::Complete)
                });
            if complete {
                // It finished behind the dialog.
                self.show_start(id, Show::New);
                self.notify_early(id);
            } else if live {
                self.show_start(id, Show::New);
            } else {
                self.start(id, Show::New);
            }
        } else {
            // Later: paused, its data kept for the queue to resume.
            self.notify_early(id);
            self.stop(id);
        }
        if !now {
            // Later: for its queue to start, not the end of a limit it was held by.
            let waits = self.item(id).is_some_and(|i| {
                i.live.is_none() && i.status == Status::Queued && i.downloaded == 0
            });
            self.let_go(id);
            // One that never ran still waits, as any left for later.
            if waits && let Some(item) = self.item(id) {
                item.status = Status::Queued;
            }
            self.queue_later(vec![id], self.settings.queue_panel_later);
        }
        self.reveal(id);
        self.dirty = true;
    }

    /// Download `id` ended behind Download File Info, if it did: its notification waited for the
    /// dialog's answer, but for one a system action followed (`close_finished`). Its When done
    /// was used up then.
    fn notify_early(&mut self, id: u64) {
        let hand = self.early_hand.take_if(|h| h.0 == id).map(|h| h.1);
        match self.item(id).map(|i| i.status) {
            Some(Status::Complete)
                if hand.is_none_or(|(c, f)| progress::when_done_of(c, f).is_none()) =>
            {
                self.notify_complete(id, hand.map(|h| h.0));
            }
            Some(Status::Error) => self.notify_failed(id),
            _ => {}
        }
    }

    /// Carry out `after_stop` for downloads that have stopped.
    fn finish_stopped(&mut self) {
        if self.after_stop.is_empty() {
            return;
        }
        let pending = std::mem::take(&mut self.after_stop);
        for (id, then) in pending {
            if self.item(id).is_some_and(|i| i.live.is_some()) {
                self.after_stop.push((id, then));
                continue;
            }
            let Some(item) = self.item(id) else { continue };
            let old = item.dest.clone();
            match then {
                None => {
                    // Cancelled: a file that finished meanwhile goes too, beside the window, as
                    // Delete's (#423, upstream issue 1170).
                    self.remove_downloads(&[id], true);
                }
                Some((dest, start)) => {
                    // A restart under another name: the old files go beside the window (#423,
                    // upstream issue 1170), their name held until they are gone. Under the same
                    // name the new start waits for them on its own task (`Doomed::clearing`,
                    // upstream issue 1229).
                    // A gallery's folder stays (#58): the deleter takes only a file.
                    let complete = item.status == Status::Complete && item.gallery.is_none();
                    let name = item.file_name.clone();
                    let own = item.owns_folder();
                    let doomed = if dest == old {
                        crate::deleter::Doomed::clearing(name, old, complete, None)
                    } else {
                        crate::deleter::Doomed::new(name, old, complete, None)
                    }
                    .own_folder(own);
                    self.deleter.delete(vec![doomed]);
                    let item = self.item(id).expect("the download just found");
                    if let Some(name) = dest.file_name() {
                        item.file_name = name.to_string_lossy().into_owned();
                    }
                    item.dest = dest;
                    item.downloaded = 0;
                    // Left for later, with nothing of it yet: it waits, as any other.
                    item.status = if start {
                        Status::Stopped
                    } else {
                        Status::Queued
                    };
                    // Download File Info's place, given without waiting for the disk (#743).
                    item.number_at_start = true;
                    if start {
                        self.start(id, Show::New);
                    }
                    // Shown when its answer was given (`adopt_early`): still, now that it
                    // starts over, unless the dock is on another one since.
                    if self.dock == Some(id) {
                        self.reveal(id);
                    }
                }
            }
            self.dirty = true;
        }
    }

    /// Downloads added with Later (or by a batch): into the main queue, or the queue chosen in
    /// the selection panel when `ask` (Options → Downloads).
    fn queue_later(&mut self, ids: Vec<u64>, ask: bool) {
        if ids.is_empty() {
            return;
        }
        if ask && self.queue_pick.is_none() {
            let names = self.queues.iter().map(|q| q.name.clone()).collect();
            self.queue_pick = Some((ids, dialogs::QueuePick::new(names)));
        } else {
            self.queues[0].items.extend(ids);
        }
        self.dirty = true;
    }

    #[allow(clippy::too_many_arguments)]
    fn push_item(
        &mut self,
        url: url::Url,
        dest: PathBuf,
        category: Category,
        description: String,
        size: Option<u64>,
        login: Option<(String, String)>,
        context: ipc::Command,
        source: &str,
    ) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        let mut item = Item::new(id, url, dest, category);
        item.note(crate::i18n::fmt(
            crate::i18n::t("Added {source}"),
            &[("source", crate::i18n::t(source))],
        ));
        item.size = size;
        item.description = description;
        item.login = login;
        // The browser had started it: the host is already sending the file (#44).
        item.direct = crate::debrid::browser_started(&context);
        item.referer = context.referer.clone().filter(|r| !r.is_empty());
        item.context = context;
        self.items.push(item);
        self.dirty = true;
        id
    }

    /// Download `id` skips the debrid accounts, or goes through them again (#44).
    fn set_direct(&mut self, id: u64, direct: bool) {
        if let Some(item) = self.item(id) {
            item.direct = direct;
        }
    }

    /// Download `id`'s name was given without waiting for its folder to be looked at (Download
    /// File Info, #743): it starts under it, or the next free numbered name if it is taken by
    /// then (`Item::number_at_start`).
    fn number_at_start(&mut self, id: u64) {
        if let Some(item) = self.item(id) {
            item.number_at_start = true;
        }
    }

    /// Download `id`'s name is only its address's guess (`guessed`): the server names it when
    /// it starts (`Item::name_from_url`).
    fn name_guessed(&mut self, id: u64, guessed: bool) {
        if guessed && let Some(item) = self.item(id) {
            item.name_from_url = true;
        }
    }

    /// Each frame (#35): the route connections take, from the adapter watch. When it changes,
    /// everything running stops (its connections were held to the route before, or to none;
    /// sockets that are bound can't leak, this is so they don't wait for a timeout) and the
    /// torrent session with it; what was stopped so starts again once the route lets it.
    /// Each frame (#44): the debrid accounts set up again when they, or MDM's network settings
    /// (the API calls take the same proxy, DNS and adapter), changed; then the services' host
    /// lists read, off the window's thread. No account: no request at all.
    fn debrid_tick(&mut self) {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        for a in self.settings.debrid_accounts.iter().filter(|a| a.enabled) {
            (a.id, a.service, &a.secret).hash(&mut h);
        }
        format!("{:?}", crate::settings::own_net().proxy).hash(&mut h);
        self.settings.dns().hash(&mut h);
        self.route.hash(&mut h);
        let from = h.finish();
        if from == self.debrid_from {
            return;
        }
        self.debrid_from = from;
        let accounts: Vec<mdm_debrid::Account> = self
            .settings
            .debrid_accounts
            .iter()
            .filter(|a| a.enabled)
            .filter_map(crate::settings::DebridAccount::account)
            .collect();
        let Ok(http) = crate::debrid::http() else {
            return;
        };
        let any = !accounts.is_empty();
        self.debrid.set_accounts(accounts, http);
        if any {
            let debrid = self.debrid.clone();
            self.rt.spawn(async move {
                if let Err(e) = debrid.refresh_hosts().await {
                    tracing::warn!("debrid host lists: {e:?}");
                }
            });
        }
    }

    /// Which account downloads go through (#44), for the windows that show and change it.
    pub fn debrid_route(&self) -> crate::debrid::Route {
        crate::debrid::Route::new(&self.debrid, &self.settings)
    }

    fn network_adapter_tick(&mut self, ctx: &egui::Context) {
        let route = self.netwatch.route(&self.settings.net_adapter, ctx);
        crate::settings::share_route(route.clone());
        if route != self.route {
            let before = std::mem::replace(&mut self.route, route.clone());
            self.route_changed(&before);
        }
        if matches!(self.route, mdm_engine::Route::Down { .. }) || self.adapter_paused.is_empty() {
            return;
        }
        // Started again once their jobs have ended.
        let ready: Vec<u64> = self
            .adapter_paused
            .iter()
            .copied()
            .filter(|id| self.items.iter().any(|i| i.id == *id && i.live.is_none()))
            .collect();
        self.adapter_paused
            .retain(|id| self.items.iter().any(|i| i.id == *id) && !ready.contains(id));
        for id in ready {
            self.start(id, Show::None);
        }
    }

    fn route_changed(&mut self, before: &mdm_engine::Route) {
        let note = match &self.route {
            mdm_engine::Route::Down { label } => crate::i18n::fmt(
                // i18n: event log entry: the download stopped because the chosen network adapter (a VPN's, usually) went away; {adapter} its name
                crate::i18n::t("Stopped: {adapter} is not connected; it goes on when it is back"),
                &[("adapter", label)],
            ),
            // i18n: event log entry: the download stopped to start again through the network adapter as it is now (a VPN reconnected, another adapter chosen)
            _ => crate::i18n::t("Stopped: the network adapter changed; starting again").to_owned(),
        };
        let mut stopped = Vec::new();
        for i in &mut self.items {
            if let Some(l) = &i.live
                && !auto_stop_spares(AutoStop::Adapter, l.dl.live_state())
            {
                l.dl.cancel();
                i.note(note.clone());
                stopped.push(i.id);
            }
        }
        for id in stopped {
            if !self.adapter_paused.contains(&id) {
                self.adapter_paused.push(id);
            }
        }
        // The torrent session's sockets were bound as things were.
        if !before.is_any() || !self.route.is_any() {
            self.torrent_host.stop_now(&self.rt);
        }
        self.dirty = true;
    }

    /// Every 2 s (#40): Torrent settings for the next torrent session, and the running one stopped
    /// once no torrent has needed it for a minute (none running or sharing, no Add torrent open),
    /// when Torrent settings say so or their network settings changed.
    /// What each torrent sent and how long it shared, added to its `TorrentSpec` (librqbit
    /// counts only the current run); and the own upload limit of those sharing without a `Run`
    /// (a `Run` sets its own). Saved with the list at most every 10 s.
    fn torrent_accounts(&mut self) {
        let now = Instant::now();
        let dt = now.duration_since(self.account_at).as_secs();
        // Whole seconds only: the rest carries to the next tick.
        if dt > 0 {
            self.account_at += Duration::from_secs(dt);
        }
        let Some(t) = self.torrent_host.get() else {
            // No session: no check is running, whatever the last numbers said.
            self.torrent_resync.clear();
            for i in self.items.iter_mut() {
                i.torrent_check = None;
            }
            crate::torrents::clear_live(self.items.iter_mut().filter_map(|i| i.torrent.as_mut()));
            return;
        };
        let limits = self.settings.sharing_limits();
        let mut changed = false;
        let mut hashes = std::collections::HashSet::new();
        for i in self.items.iter_mut() {
            let Some(spec) = i.torrent.as_mut() else {
                continue;
            };
            hashes.insert(spec.hash.clone());
            // As last read: the window's thread never waits on librqbit (#693).
            let Some(st) = t.seen(&spec.hash) else {
                // Out of the session (released when it finished): no check is running.
                i.torrent_check = None;
                spec.peers = 0;
                spec.up_speed = 0.0;
                continue;
            };
            // Keep the session's in-memory checking progress visible for stopped/complete
            // torrents too; normal download progress is restored when initialization ends.
            i.torrent_check = (st.phase == mdm_torrent::Phase::Checking)
                .then_some((st.checked.unwrap_or(st.done), st.total));
            let sent = self.accountant.sent(&spec.hash, st.uploaded);
            if sent > 0 {
                spec.uploaded += sent;
                changed = true;
            }
            // The peers it has now, for the list's "Peers" column (#357). Not a reason to save:
            // it changes as peers come and go, and the next tick brings the list up to date.
            spec.peers = st.peers_live;
            spec.up_speed = st.up_speed;
            if st.phase == mdm_torrent::Phase::Finished && dt > 0 {
                spec.seeded_secs += dt;
                changed = true;
            }
            // Torrent settings' seeding limits: a finished torrent over one stops being shared
            // (paused; it stays so after a restart, `complete_torrents`), with or without a Run.
            let mut stopped = None;
            if st.phase == mdm_torrent::Phase::Finished
                && let Some(why) = crate::torrents::sharing_limit_reached(spec, st.done, limits)
            {
                let (t2, hash) = (t.clone(), spec.hash.clone());
                self.rt.spawn(async move {
                    let _ = t2.remove(&hash, false).await;
                });
                stopped = Some(why);
                changed = true;
            }
            let (hash, up) = (spec.hash.clone(), spec.upload_limit);
            let stop_after_recheck = !self.settings.torrent_keep_sharing
                || self.settings.torrent_unshared.contains(&spec.hash)
                || crate::torrents::sharing_limit_reached(spec, st.done, limits).is_some();
            if i.live.is_none() {
                let _ = t.set_torrent_limits(&hash, None, up);
            }
            if let Some(why) = stopped {
                i.note(sharing_stopped_note(why));
            }
            // After a Recheck or a change of files (`torrent_outcomes`), once the session has
            // checked it: the list's numbers are the session's. One not running in the list
            // takes its standing from them; one no longer complete is held paused (shared, it
            // would fetch what is missing out of sight).
            if st.phase != mdm_torrent::Phase::Checking
                && !self.torrent_host.busy(&hash)
                && let Some(report) = self.torrent_resync.remove(&hash)
            {
                if report {
                    i.note(crate::i18n::fmt(
                        // i18n: event log entry after Recheck: {have} and {total} are sizes ("1.2 GB of 4 GB there")
                        crate::i18n::t("Checked: {have} of {total} there"),
                        &[
                            ("have", &model::size(st.done)),
                            ("total", &model::size(st.total)),
                        ],
                    ));
                }
                if i.live.is_none() {
                    i.downloaded = st.done;
                    i.size = Some(st.total);
                    let whole = st.total > 0 && st.done >= st.total;
                    if whole {
                        i.status = Status::Complete;
                        if report && i.live.is_none() && stop_after_recheck {
                            let t2 = t.clone();
                            self.rt.spawn(async move {
                                let _ = t2.remove(&hash, false).await;
                            });
                        }
                    } else if i.status == Status::Complete {
                        i.status = Status::Stopped;
                        let t2 = t.clone();
                        self.rt.spawn(async move {
                            let _ = t2.pause(&hash).await;
                        });
                    }
                }
                self.dirty = true;
            }
        }
        self.accountant.keep(&hashes);
        if changed && self.account_saved.elapsed() >= Duration::from_secs(10) {
            self.account_saved = now;
            self.dirty = true;
        }
    }

    fn torrent_tick(&mut self) {
        let cfg = crate::torrents::state_dir().and_then(|d| self.settings.torrent_config(d));
        self.torrent_host.set_config(cfg);
        self.torrent_host
            .set_upload(self.settings.torrent_upload_limit());
        self.torrent_outcomes();
        self.torrent_accounts();
        self.rss_tick();
        if !self.settings.torrent_blocklist.trim().is_empty() {
            crate::torrents::refresh_blocklist(
                &self.rt,
                &self.settings.torrent_blocklist,
                &self.blocklist_busy,
            );
        }
        // Finished torrents to share (not the ones stopped sharing by hand).
        let unshared = &self.settings.torrent_unshared;
        let sharing = self.settings.torrent_keep_sharing
            && self.items.iter().any(|i| {
                i.status == Status::Complete
                    && i.torrent
                        .as_ref()
                        .is_some_and(|t| !unshared.contains(&t.hash))
            });
        // A torrent being checked (a Recheck of one that isn't running, its action still going,
        // or its result not read yet) needs the session too: stopped as idle after a minute,
        // the check died where it was and the list said "Checking 17%" for good.
        let checking = !self.torrent_resync.is_empty()
            || self.items.iter().any(|i| {
                i.torrent_check.is_some()
                    || i.torrent
                        .as_ref()
                        .is_some_and(|t| self.torrent_host.busy(&t.hash))
            });
        let busy = sharing
            || checking
            || self.torrent_dlg.is_some()
            || self
                .items
                .iter()
                .any(|i| i.torrent.is_some() && i.live.is_some());
        if busy {
            self.torrent_idle_since = None;
            return;
        }
        let since = *self.torrent_idle_since.get_or_insert_with(Instant::now);
        if since.elapsed() >= Duration::from_secs(60) {
            self.torrent_host
                .stop_if_idle(&self.rt, true, self.settings.torrent_stop_idle);
        }
    }

    /// `/show <window>` (mdm_ipc::Command::show): open one of the windows by name, as its menu
    /// command does. Unknown names do nothing.
    fn show_named(&mut self, name: &str, ctx: &egui::Context) {
        // MDM_CRASH_TEST=1 only (crash.rs): a stall in a later tick of the window hidden in the
        // notification area (#1126), which this hides rather than shows; or of the window
        // minimized to the taskbar (#1481), which this minimizes (as its title bar's button does).
        if crate::crash::testing()
            && let Some(test) = name.strip_prefix("crash-test:")
        {
            if test.starts_with("hidden-") {
                self.hide_to_tray(ctx);
                crate::crash::test(test);
                return;
            }
            if test.starts_with("minimized-") {
                crate::dialogs::minimize(ctx, self.main_hwnd);
                crate::crash::test(test);
                return;
            }
        }
        // The flyout with made-up downloads (plan 14f's pictures): the main window stays as it is.
        if let Some(state) = name.strip_prefix("flyout:") {
            if let Some((scene, ask)) = crate::listscene::FlyoutScene::named(state) {
                if self.flyout.is_open() {
                    self.close_flyout();
                }
                self.flyout.open_scene(scene, ask);
                self.ask_ui_pass();
            }
            return;
        }
        self.show_window(ctx);
        let first = self.items.first().map(|i| i.id);
        let (window, tab) = name.split_once(':').unwrap_or((name, ""));
        // Options is a page of the main window (plan 11a), the Scheduler one of its sections
        // (11b1): every other name shows the downloads again first, the page's changes dropped
        // (`downloads` does only that). The look's names (mode, theme, zoom, size) leave it
        // open, for its pictures in either mode.
        if !matches!(
            window,
            "options"
                | "scheduler"
                | "speedlimit"
                | "torrent-settings"
                | "mode"
                | "theme"
                | "zoom"
                | "size"
        ) {
            self.close_settings_page();
        }
        // A scene stays for the look's own names (its pictures in either mode, at each size);
        // any other shows the user's downloads again.
        if !matches!(window, "list" | "dock" | "mode" | "theme" | "zoom" | "size") {
            self.end_scene(ctx);
        }
        match window {
            "downloads" => {}
            // The list's boards with made-up downloads (plan 14b's pictures).
            "list" => {
                // `<scene>+dock:<state>[:<tab>]`: with the dock open on a made-up download.
                let (board, dock) = match tab.split_once("+dock:") {
                    Some((board, dock)) => (board, Some(show_dock_arg(dock))),
                    None => (tab, None),
                };
                if let Some(board) = crate::listscene::Board::named(board)
                    && dock.is_none_or(|d| d.is_some())
                {
                    self.open_menu = None;
                    self.popup = None;
                    self.show_scene(board, dock.flatten(), ctx);
                }
            }
            // The details dock in each of its states (plan 14c's pictures), under the full list, its row
            // alone selected.
            "dock" => {
                if let Some(dock) = show_dock_arg(tab) {
                    self.open_menu = None;
                    self.popup = None;
                    self.show_scene(crate::listscene::Board::Many, Some(dock), ctx);
                }
            }
            "addurl" => self.run(Cmd::AddUrl, None, ctx),
            // The Add window holding the text after `add:` instead of the clipboard's links (the
            // screenshots': `add:https://downloads.example/a.zip`), so a picture never shows
            // what the user copied and the clipboard is never touched. The text arrives
            // lower-cased, as every /show argument does (`mdm_ipc::parse_args`, as `paste:`).
            "add" => {
                if let Some(text) = name.strip_prefix("add:").map(str::trim)
                    && !text.is_empty()
                {
                    self.open_add_with(text);
                }
            }
            // Download Later's queue selection panel, for no download (the screenshots').
            "later" if self.queue_pick.is_none() => {
                let names = self.queues.iter().map(|q| q.name.clone()).collect();
                self.queue_pick = Some((Vec::new(), dialogs::QueuePick::new(names)));
            }
            // The paste bar with an address put in and submitted, as its Enter does (plan 06's
            // "Adding a download" screenshots): `paste:https://example.org/a.zip` opens Download
            // File Info, a rejected one shows "Invalid address". The bar is turned on as View →
            // Paste bar does, so the next settings save keeps it on (an accepted address asks
            // for that save at once: its history entry, as Enter's).
            "paste" => {
                if let Some(address) = show_paste_arg(name) {
                    self.settings.show_paste_bar = true;
                    self.paste.fill(address);
                    match crate::panes::submit(&mut self.paste) {
                        Some(crate::addkind::Bar::One(kind)) => self.add_kind(kind, None, ctx),
                        Some(crate::addkind::Bar::Many(_)) => {
                            let text = std::mem::take(&mut self.paste.pending);
                            self.open_add_with(&text);
                        }
                        _ => {}
                    }
                }
            }
            // MDM_CRASH_TEST=1 only (crash.rs): the crash reports' own check.
            "crash-test" => crate::crash::test(tab),
            "batch" => self.run(Cmd::Batch(false), None, ctx),
            // The title bar's search with text typed (find:<text>; empty clears it), and its
            // dropdown open (find-options): screenshots. There is no Find window any more.
            "find" => {
                self.find.text = tab.to_owned();
                self.list.set_keys(false);
            }
            // The status bar's light/dark button, as clicked (mode), or to one side whatever the
            // mode shown (mode:light, mode:dark: tools/lab/showcase.ps1).
            "mode" => {
                if show_mode_switches(tab, crate::theme::dark()) {
                    self.run(Cmd::ToggleMode, None, ctx);
                }
            }
            "find-options" => {
                self.open_menu = None;
                self.popup = None;
                self.find_bar.open = true;
            }
            // The Scheduler's section of Options' page (plan 11b1); scheduler:files,
            // scheduler:limits and scheduler:name open it on its main queue's Files in the
            // queue, on Download limits, or asking a new queue's name (plan 07e's screenshots).
            "scheduler" => {
                self.run(Cmd::Scheduler, None, ctx);
                if let Some(s) = self
                    .settings_page
                    .as_mut()
                    .filter(|p| !p.modal())
                    .and_then(|p| p.scheduler.as_mut())
                {
                    match tab {
                        "files" => s.show_queue(0, true),
                        "limits" => s.show_limits(),
                        "name" => s.new_queue(),
                        _ => {}
                    }
                }
            }
            // The first download's Redownload question, as its right-click menu asks it.
            "redownload" if first.is_some() => self.run(Cmd::Redownload, first, ctx),
            // The notices that open by themselves (plan 07e's screenshots): the download limit
            // reached, a generic notice, 7-Zip needed.
            "limit-notice" => {
                self.limit_notice = Some(dialogs::LimitNotice::new(
                    self.settings.limits_mb,
                    self.settings.limits_hours,
                    Duration::from_secs(5 * 3600),
                ));
            }
            "notice" => dialogs::tell(
                crate::i18n::mark("Grabbit"),
                crate::i18n::t("Invalid address").to_owned(),
            ),
            "7zip" => {
                self.extracts.needs_7zip = Some(crate::extractq::ToolDialog::new(
                    "photos-2026.rar".to_owned(),
                ));
            }
            "about" => self.run(Cmd::About, None, ctx),
            // Update now's end-to-end tests (feature `test-update`, never in a release): Update
            // now pressed in the window `/show updates` opened (against MDM_UPDATE_FEED).
            #[cfg(feature = "test-update")]
            "update-now" => {
                if let Some(u) = &mut self.updates {
                    u.press_update_now();
                }
            }
            // The main window into the tray, as closing it does (tests and #72's measurements).
            "tray" => self.hide_to_tray(ctx),
            // Off-screen test copies: the drop target's menu, as a right-click on it opens it
            // (#208's checks; a posted click has no pointer position by the time it is seen).
            "drop-target-menu" if crate::offscreen() => {
                if let Some(at) = self.drop_target.as_ref().map(|d| d.center()) {
                    self.drop_target_menu(at, ctx);
                }
            }
            // The main window minimized, not to the tray (tests of #162).
            "minimized" => ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true)),
            // The main window at `<w>x<h>` points (plan 11a's screenshot of Options in the
            // smallest window, 600x300): off-screen runs only, which ignore the saved size.
            "size" if crate::offscreen() => {
                if let Some((w, h)) = tab.split_once('x')
                    && let (Ok(w), Ok(h)) = (w.parse::<f32>(), h.parse::<f32>())
                    && w >= 600.0
                    && h >= 300.0
                {
                    ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(w, h)));
                }
            }
            // Off-screen test copies: the interface zoomed (`zoom:1.5`) while running, as a
            // display's scale changing does to every window (#89's checks).
            "zoom" if crate::offscreen() => {
                if let Ok(z) = tab.parse::<f32>()
                    && (0.5..=4.0).contains(&z)
                {
                    ctx.set_zoom_factor(z);
                }
            }
            // The system's graphics API's device lost on purpose (Direct3D, Vulkan, Metal); MDM
            // starts again (renderer.rs).
            "renderer-lost" if crate::offscreen() => crate::renderer::test_device_lost(),
            "helpers" => self.helpers = Some(crate::helpers::Helpers::new()),
            // Torrent settings' notice that Windows' Default apps keeps another program (upstream
            // issue 1091), as turning the switch on shows it: off-screen runs only (the
            // screenshots'), with the names in MDM_TEST_TORRENT_DEFAULTS; nothing is changed.
            "torrent-defaults" if crate::offscreen() => self.tell_torrent_defaults(),
            "torrent-settings" => self.open_section(crate::options::TORRENTS_PAGE, ctx),
            // The first download's: Add trackers (a torrent), its right-click menu.
            "add-trackers" if first.is_some() => self.run(Cmd::TorrentAddTrackers, first, ctx),
            // rss:rules opens it on its Download rules tab.
            "rss" => self.run(Cmd::RssFeeds(tab == "rules"), None, ctx),
            // A number (menu:3) is the menu bar's, below, with downloads in the list or not; any
            // other tab is refused (menu:torrent went with its submenu, plan 14c).
            "menu" if first.is_some() && tab.is_empty() => {
                if let Some(id) = first {
                    self.selection.set(id);
                }
                self.open_popup(Popup::Item(first), Pos2::new(240.0, 150.0));
            }
            // category-delete:Music — Options → Save to's Delete for a category by name (#93;
            // the docs' shots and checks); category-remove:Music opens it with "Remove its
            // downloads" chosen. (`category:<c>`, the tree's Properties, went with it, plan 14a.)
            "category-delete" | "category-remove" => {
                if let Some(c) = Category::all()
                    .into_iter()
                    // `/show` arrives in lower case (mdm_ipc::parse_args).
                    .find(|c| c.key().eq_ignore_ascii_case(tab) || c.shown().to_lowercase() == tab)
                {
                    self.run(Cmd::DeleteCategory(c), None, ctx);
                    if window == "category-remove" {
                        self.confirm_category_delete =
                            self.confirm_category_delete.take().map(|d| d.removing());
                    }
                }
            }
            "video-page" => self.run(Cmd::VideoPage, None, ctx),
            // Download video from a page → Helpers... (#51).
            "video-helpers" => {
                self.run(Cmd::VideoPage, None, ctx);
                if let Some(v) = &mut self.video_dlg {
                    v.open_helpers();
                }
            }
            // Download video from a page with a sample video's subtitles (#68).
            // `video-subs:flac`: with that choice picked (screenshots of the lower choices).
            "video-subs" => {
                self.run(Cmd::VideoPage, None, ctx);
                if let Some(v) = &mut self.video_dlg {
                    v.show_sample();
                    if !tab.is_empty() {
                        v.pick(tab);
                    }
                }
            }
            // A page whose videos need ffmpeg (#351): without it the list has only the sound.
            // `video-adaptive:runtime`: yt-dlp said it had no JavaScript runtime (upstream issue 852).
            "video-adaptive" => {
                self.run(Cmd::VideoPage, None, ctx);
                if let Some(v) = &mut self.video_dlg {
                    v.show_sample_adaptive(tab == "runtime");
                }
            }
            // A sample playlist (#69), its quality by its place in the list: `video-playlist:7`.
            "video-playlist" => {
                self.run(Cmd::VideoPage, None, ctx);
                if let Some(v) = &mut self.video_dlg {
                    v.show_sample_list(tab);
                }
            }
            "existing-files" => {
                // In General's folder (a test's own, set in its data folder), not the system's
                // Downloads, whose path names the user.
                let dir = self
                    .settings
                    .category_dir(Category::General, &self.downloads)
                    .join("Big Buck Bunny");
                self.shown_existing = Some(crate::dialogs::ExistingFiles::new(&[
                    dir.join("big_buck_bunny_1080p.mkv"),
                    dir.join("subtitles.srt"),
                    dir.join("poster.jpg"),
                ]));
            }
            "extension" => self.extension = Some(crate::extension::Extension::new()),
            // Plan 09a's screenshots of 07's dialogs, each a look only: Create folder for a
            // folder in General's (Yes makes nothing), Archive password for an archive that is
            // nowhere (its answer extracts nothing), Add category (nothing is made until OK),
            // the drop target shown this run with its setting left as it is.
            "create-folder" => {
                let dir = self
                    .settings
                    .category_dir(Category::General, &self.downloads)
                    .join("Holiday photos");
                self.shown_create_folder = Some(crate::dialogs::CreateFolder::sample(dir));
            }
            "archive-password" if self.extracts.ask.is_none() => {
                self.extracts.ask =
                    Some(crate::extractq::PasswordDialog::sample("photos-2026.zip"));
            }
            "add-category" => self.run(Cmd::AddCategory, None, ctx),
            "drop-target" => self.drop_target_sample = !self.settings.drop_target,
            "move-rename" => self.run(Cmd::MoveRename, None, ctx),
            "shortcuts" => self.run(Cmd::Shortcuts, None, ctx),
            // The Help menu's windows and Download a gallery, for screenshots (#192). updates
            // asks GitHub, as Help → Check for updates does.
            "tell-friend" => self.run(Cmd::TellFriend, None, ctx),
            "updates" => self.run(Cmd::CheckUpdates, None, ctx),
            "checksum" if first.is_some() => self.run(Cmd::VerifyChecksum, first, ctx),
            "gallery" => {
                let dir = self
                    .settings
                    .category_dir(Category::General, &self.downloads);
                self.gallery_dlg = Some(crate::gallerydlg::GalleryDialog::new(
                    dir,
                    "https://commons.wikimedia.org/wiki/Category:Sunsets",
                ));
            }
            "speedlimit" => self.run(Cmd::LimiterSettings, None, ctx),
            "properties" if first.is_some() => self.run(Cmd::Properties, first, ctx),
            // A finished download where there is one: its box reads "Also move the file to the
            // Recycle Bin" (the help's delete-confirm shot, plan 12a).
            "delete" if first.is_some() => {
                let done = self
                    .items
                    .iter()
                    .find(|i| i.status == Status::Complete && i.torrent.is_none())
                    .map(|i| i.id);
                self.run(Cmd::Remove, done.or(first), ctx);
            }
            // Remove with files on every download (screenshots: the finished files it counts).
            "delete-files" => {
                let all = self.items.iter().map(|i| i.id).collect();
                self.ask_delete(all, true);
            }
            // View → Theme → Add a theme file, as its dialog answers (#45):
            // `theme-add:<path>` (tests of a scheme's import without the system's dialog).
            "theme-add" => {
                self.add_theme_file(std::path::Path::new(tab), ctx);
            }
            // Tasks → Import, as its dialog answers: `import:<path>` (tests of a large or wrong
            // file without the system's dialog, upstream issue 805).
            "import" => self.import_file(std::path::Path::new(tab)),
            // View → Theme → a theme, as the menu picks it (#45): `theme:graphite` (tests of the
            // live switch without a click).
            "theme" => {
                let id = crate::chrome::label(tab);
                self.run(Cmd::Theme(id), None, ctx);
            }
            // A menu of the menu bar open (menu:0 is Tasks), for screenshots; menu:3:draw opens
            // View with its Draw with submenu (#89).
            "menu" => {
                self.popup = None;
                let (index, sub) = tab.split_once(':').unwrap_or((tab, ""));
                let index = index.parse().unwrap_or(0).min(chrome::menus().len() - 1);
                self.open_menu = Some(index);
                // menu:3:theme opens View → Theme (#45), menu:3:size View → Interface size (#262).
                let wanted = match sub {
                    "draw" => "Draw with",
                    "theme" => "Theme",
                    "size" => "&Interface size",
                    _ => "",
                };
                let at = self
                    .menu_entries(index)
                    .iter()
                    .position(|e| matches!(e, MenuEntry::Sub(name, ..) if *name == wanted));
                if let Some(at) = at {
                    chrome::open_sub_at(ctx, &format!("menu-{index}"), at);
                }
            }
            // The main window's other menus, for its screenshots (plan 05b): the list's blank
            // space's. (`node`, `category`, `columns`, `filter`, `filtered` and `unfiltered`
            // went with the tree and the column filters, plan 14a: refused, as any unknown name.)
            "context" if tab == "blank" => {
                self.open_menu = None;
                self.selection.retain(&[]);
                self.open_popup(Popup::Item(None), egui::pos2(560.0, 420.0));
            }
            // Every download selected and the right-click menu open on them (Move/Rename, #333).
            "context" if tab == "all" => {
                self.run(Cmd::SelectAll, None, ctx);
                self.open_menu = None;
                if let Some(id) = self.shown_ids().first().copied() {
                    self.open_popup(Popup::Item(Some(id)), egui::pos2(360.0, 220.0));
                }
            }
            // A finished archive's right-click menu (Extract, #37), for screenshots.
            "context" => {
                let archive = self
                    .items
                    .iter()
                    .rev()
                    .find(|i| {
                        i.status == Status::Complete
                            && crate::extractq::archive_name(&i.file_name)
                            && mdm_extract::volume_key(&i.file_name).is_none_or(|v| v.is_first())
                    })
                    .or(self.items.last())
                    .map(|i| i.id);
                self.open_menu = None;
                if let Some(id) = archive {
                    self.reveal(id);
                    self.open_popup(Popup::Item(Some(id)), egui::pos2(360.0, 220.0));
                }
            }
            // Link grabber with a page's links, looked up (the docs' screenshots, #37).
            "grabber" => {
                self.show_import(Vec::new(), String::new());
                if let Some(g) = &mut self.grabber {
                    g.sample();
                }
            }
            "options" => {
                let page = match tab {
                    "types" => 1,
                    "saveto" => 2,
                    "downloads" => 3,
                    "connection" => 4,
                    "proxy" => 5,
                    "logins" => 6,
                    "accounts" => 7,
                    "archives" => 10,
                    "sounds" => 8,
                    "regional" => 9,
                    "remote" | "pair" => 11,
                    // The sections that were windows (plan 11b): `scheduler` also opens it.
                    "scheduler" => crate::options::SCHEDULER_PAGE,
                    "speed" => crate::options::SPEED_PAGE,
                    "torrents" => crate::options::TORRENTS_PAGE,
                    "extension" => crate::options::EXTENSION_PAGE,
                    _ => 0,
                };
                self.run(Cmd::Options, None, ctx);
                if let Some(mut p) = self.settings_page.take() {
                    p.options = p.options.on_page(page);
                    // General → Download panels → Edit... (the video button's settings).
                    if tab == "panels" {
                        p.options = p.options.with_panels();
                    }
                    // A window over a page (screenshots, #192): options:test, options:account.
                    p.options = p.options.with_window(tab);
                    // Remote → Pair a device... (the docs' screenshots, #141).
                    if tab == "pair" {
                        p.options = p.options.with_pairing();
                    }
                    // General with a change in the draft (Confirm before deleting downloads
                    // flipped), its save bar live, and Back's question over it (plan 11a's
                    // screenshots): options:changed, options:back. Nothing is saved.
                    if matches!(tab, "changed" | "back") && !p.dirty() {
                        let mut s = p.options.result();
                        s.confirm_delete = !s.confirm_delete;
                        p.options.set_draft(s);
                    }
                    if tab == "back" {
                        p.back();
                    }
                    self.settings_page = Some(p);
                }
            }
            _ => {}
        }
    }

    /// A command from the command line, a second launch, or the browser (ipc.rs).
    fn handle_command(&mut self, cmd: ipc::Command, ctx: &egui::Context) {
        if cmd.exit {
            self.run(Cmd::Exit, None, ctx);
            return;
        }
        // Without a window (#157): an address, magnet or .torrent is added as a paired device's
        // is (no Download File Info, no Add torrent); nothing else opens anything.
        if self.headless {
            if cmd.start_queue {
                self.start_queue(0);
            }
            if cmd.url.is_some() {
                let answer = self.remote_add(cmd);
                tracing::info!("headless: added: {answer}");
            }
            return;
        }
        // The startup entry's (#226): this start began in the tray (main.rs), or MDM already
        // ran; either way the window stays where it is.
        if cmd.startup {
            return;
        }
        if let Some(name) = cmd.show.as_deref() {
            // The flyout's pictures leave the main window where it is.
            if !name.starts_with("flyout:") {
                self.show_window(ctx);
            }
            self.show_named(name, ctx);
            return;
        }
        // The download button over a Google Drive file's player: the file itself, as it was
        // uploaded (segmented and resumable), not the player's re-encoded streams (#34).
        let mut cmd = cmd;
        if let Some(file) = drive_file_behind_player(&cmd) {
            cmd.video_page = None;
            cmd.url = Some(file);
            // Drive names its file itself; its page's title ("… - Google Drive") doesn't.
            cmd.video_title = None;
        }
        // The browser's download button over a video: the Download video window, looking the
        // page up at once. Only the dialog opens (upstream issue 520): it is a window of its own.
        if let Some(page) = cmd.video_page.as_deref() {
            self.show_for_dialog(ctx);
            let page = page.to_owned();
            self.video_dlg = Some(self.video_dialog(Some((&page, cmd))));
            return;
        }
        // Its menu: never on this site.
        if let Some(host) = cmd.panel_hide_site.as_deref() {
            self.settings.video_panel_sites =
                mdm_ipc::capture::add_site(&self.settings.video_panel_sites, host);
            self.dirty = true;
            return;
        }
        // The browser's right-click menu: a page's (or a selection's) links, to tick in Import.
        if !cmd.links.is_empty() {
            self.show_for_dialog(ctx);
            let found = cmd
                .links
                .iter()
                .map(|url| crate::transfer::Imported {
                    url: url.clone(),
                    referer: cmd.referer.clone(),
                    cookies: page_data_for(url, cmd.referer.as_deref(), cmd.cookies.as_deref()),
                    user_agent: cmd.user_agent.clone(),
                    private: cmd.private,
                })
                .collect();
            // i18n: in Import, where the addresses came from: a page in the browser
            let source = crate::i18n::t("Links from the browser").to_owned();
            self.show_import(found, source);
            return;
        }
        // The browser's toolbar button: this site's downloads stay with the browser.
        if let Some(host) = cmd.exclude_site.as_deref() {
            self.settings.excluded_sites =
                mdm_ipc::capture::add_site(&self.settings.excluded_sites, host);
            self.dirty = true;
            return;
        }
        if cmd.start_queue {
            self.start_queue(0);
        }
        // A magnet link or a .torrent file (browser, command line, file association): Add
        // torrent shows what it holds.
        if let Some(m) = cmd.url.as_deref().filter(|u| {
            mdm_torrent::Source::magnet(u).is_some()
                || (u.to_ascii_lowercase().ends_with(".torrent")
                    && std::path::Path::new(u.trim_matches('"')).is_file())
        }) {
            let m = m.trim().to_owned();
            self.show_for_dialog(ctx);
            self.open_torrent_dialog(Some(m), ctx);
            return;
        }
        let url = cmd
            .url
            .as_deref()
            .and_then(|u| url::Url::parse(u.trim()).ok())
            .filter(mdm_engine::supported);
        let Some(url) = url else {
            if !cmd.start_queue {
                // A plain second launch brings the window to the front, as IDM does.
                self.show_window(ctx);
            }
            return;
        };
        // A .torrent on the web (#39; the browser's download of one): Add torrent fetches it with
        // the browser's request (its cookies) and shows what it holds. Silent (`/n`, a script's
        // command line) asks nothing: the .torrent itself is downloaded, as any file.
        let final_url = cmd
            .final_url
            .as_deref()
            .and_then(|u| url::Url::parse(u).ok());
        let torrent = |u: &url::Url| {
            crate::torrents::is_torrent_url(u, cmd.name.as_deref(), cmd.mime.as_deref())
        };
        if !cmd.silent && (torrent(&url) || final_url.as_ref().is_some_and(torrent)) {
            let parts = self.request_parts(&url, None, &cmd, crate::debrid::browser_started(&cmd));
            self.show_for_dialog(ctx);
            self.open_torrent_dialog_with(
                Some(url.to_string()),
                Some(crate::torrents::Remote { url, parts }),
                ctx,
            );
            return;
        }
        if !self.duplicate_gate(&url, || Pending::Command(Box::new(cmd.clone()))) {
            return;
        }
        // Options → Downloads → "Show start download dialog" off: start (or only queue) at once.
        let skip_dialog = !self.settings.show_start_dialog;
        if cmd.later || cmd.silent || skip_dialog {
            let guessed = cmd.name.is_none();
            let name = cmd
                .name
                .clone()
                .unwrap_or_else(|| crate::model::browser_guess(&url, &cmd));
            let name = mdm_engine::naming::sanitize(&name);
            // The automation API's `category` (by its key) and `queue` (by name), when given.
            let category = cmd
                .category
                .as_deref()
                .and_then(|k| Category::all().into_iter().find(|c| c.key() == k))
                .unwrap_or_else(|| Category::of(&name));
            let queue = cmd
                .queue
                .as_deref()
                .and_then(|n| self.queues.iter().position(|q| q.name == n))
                .unwrap_or(0);
            let dir = cmd
                .dir
                .clone()
                .map(PathBuf::from)
                .unwrap_or_else(|| self.settings.category_dir(category, &self.downloads));
            // Its name as given, numbered on as it starts if it is taken then (#743): the window
            // doesn't wait for the folder, and a duplicate overwritten just before leaves its name
            // to it once its files are gone (`naming::clear`, upstream issue 1229).
            let dest = mdm_engine::naming::guess(&dir, &name);
            let later = cmd.later || (skip_dialog && self.settings.only_add_to_queue);
            let source = if cmd.referer.is_some() || cmd.cookies.is_some() {
                crate::i18n::mark("from the browser")
            } else {
                crate::i18n::mark("from the command line")
            };
            let size = cmd.size;
            let id = self.push_item(url, dest, category, String::new(), size, None, cmd, source);
            self.name_guessed(id, guessed);
            self.number_at_start(id);
            if later {
                self.queues[queue].items.push(id);
            } else {
                self.start(id, Show::New);
                self.reveal(id);
            }
        } else {
            self.open_file_info(dialogs::NewUrl { url, login: None }, cmd, ctx);
        }
    }

    /// The headers and options `url`'s requests go with: the download's own `login`, else the
    /// one Options → Site logins has for its address, else an FTP address's own (its resume
    /// state keeps the address without the password); the browser's Referer, Cookie,
    /// User-Agent and form (`context`); Options' connections, proxy and User-Agent.
    ///
    /// Through the first debrid account whose service takes its host (#44), unless turned off
    /// or `direct` (`Item::direct`).
    pub fn request_parts(
        &self,
        url: &url::Url,
        login: Option<&(String, String)>,
        context: &ipc::Command,
        direct: bool,
    ) -> RequestParts {
        let site_login = self.settings.site_login(url);
        let url_login = mdm_engine::ftp::is_ftp(url)
            .then(|| url_login(url))
            .flatten();
        let mut headers = auth_headers(login.or(site_login.as_ref()).or(url_login.as_ref()));
        let post_type = context.post.as_ref().and(context.post_type.as_ref());
        let referer = context
            .referer
            .as_deref()
            .and_then(|r| sent_referrer(url, r));
        for (name, v) in [
            (reqwest::header::REFERER, &referer),
            // A video's file or stream, with the Origin its page's player sent (upstream issue 900).
            (reqwest::header::ORIGIN, &context.origin),
            (reqwest::header::COOKIE, &context.cookies),
            (reqwest::header::CONTENT_TYPE, &post_type.cloned()),
        ] {
            if let Some(v) = v.as_deref().and_then(|v| HeaderValue::from_str(v).ok()) {
                headers.insert(name, v);
            }
        }
        // The browser's own User-Agent when it handed the download over, else the one set in
        // Options, else the automatic one (the default browser's, upstream issue 668).
        let own = self.settings.own_user_agent();
        let given = context.user_agent.as_deref().or(own);
        let opts = Options {
            max_connections: self.settings.connections_for(url),
            proxy: self.settings.proxy_for(context),
            dns: self.settings.dns(),
            route: self.route.clone(),
            // Through a debrid account when one takes this host (#44).
            unlocker: self.debrid_route().unlocker(url, direct),
            global: Some(self.global.clone()),
            host_limits: Some(self.host_limits.clone()),
            ignore_mtime: self.settings.ignore_mtime,
            server_time: self.settings.set_creation_date,
            ftp_passive: self.settings.ftp_passive,
            user_agent: given.map_or_else(mdm_engine::agent::automatic, str::to_owned),
            automatic_agent: given.is_none(),
            // A browser's User-Agent (handed over, or the automatic one) may be refused on this
            // connection (#372): the one set in Options, else MDM's former one (Internet
            // Explorer 11's, which such bot checks let through), is tried once then. One the
            // user set is the user's choice: no other.
            agent_fallback: match (context.user_agent.is_some(), own) {
                (true, Some(own)) => Some(own.to_owned()),
                (_, None) => Some(mdm_engine::agent::IE11_USER_AGENT.to_owned()),
                (false, Some(_)) => None,
            },
            // A site whose bot check refuses the browser's User-Agent and the browser-like
            // connection too (upstream issue 1422, SourceForge's): asked once more under
            // Grabbit's own name, or the one set in Options when a browser handed the download
            // over. Again, one the user set for every download is the user's choice: no other.
            own_agent: match (context.user_agent.is_some(), own) {
                (true, Some(own)) => Some(own.to_owned()),
                (_, None) => Some(mdm_engine::agent::OWN_USER_AGENT.to_owned()),
                (false, Some(_)) => None,
            },
            // Where the browser's own download of it ended: asked when the link itself is
            // refused (#630, a one-time or session-bound token the browser already used).
            browser_final: context
                .final_url
                .as_deref()
                .and_then(|u| url::Url::parse(u).ok())
                .filter(|f| f != url && mdm_engine::supported(f)),
            post: context.post.clone().map(|body| body.into_bytes().into()),
            on_file_created: Some(mark_hook(url, context.referer.as_deref())),
            // The browser's own download's type: a web page instead is an error (#533).
            expected_type: context.mime.clone(),
            // And the size it announced: larger than any waiting page, a page in its place is
            // the site's (upstream issue 701).
            expected_size: context.size,
            // The page a media file was played on (upstream issue 800): a file whose address
            // names nothing (a script, a bare id) is named by its title when the engine names it.
            page_title: context.video_title.clone(),
            ..Options::default()
        };
        RequestParts { headers, opts }
    }

    /// Before a download starts: into a free place of its own if its own is another row's
    /// (`place_to_take`). The name stays the address's guess if it was one.
    fn claim_place(&mut self, id: u64) {
        let target = self
            .items
            .iter()
            .find(|i| i.id == id)
            .and_then(|i| place_to_take(i, &self.items));
        if let (Some(target), Some(item)) = (target, self.item(id)) {
            let guessed = item.name_from_url;
            take_place(item, target);
            item.name_from_url = guessed;
            self.dirty = true;
        }
    }

    /// At start: the unfinished downloads' resume states read with `load` beside the window, one
    /// row at a time and a thread per place (resumeread.rs); `wake` as each comes. Until its read
    /// comes a row shows what the list saved, and is taken as owning its state (it keeps its
    /// place, and no other row takes it). A video's and a gallery's are yt-dlp's and gallery-dl's
    /// (no state of the engine's at their place: a playlist's thousands cost a second at start,
    /// #69), a torrent's the torrent session's.
    fn read_resume_states(
        &mut self,
        load: crate::resumeread::Loader,
        wake: impl Fn() + Send + Sync + 'static,
    ) {
        let rows: Vec<(u64, PathBuf)> = self
            .items
            .iter_mut()
            .filter(|i| {
                i.status != Status::Complete
                    && i.live.is_none()
                    && i.video.is_none()
                    && i.gallery.is_none()
                    && i.torrent.is_none()
                    && i.remote.is_none()
            })
            .map(|i| {
                i.state_here = Some((i.dest.clone(), true));
                (i.id, i.dest.clone())
            })
            .collect();
        self.state_reads = crate::resumeread::StateReads::start(rows, load, wake);
    }

    /// Each frame: the resume states read since (`read_resume_states`), each into its row while
    /// it is where it was read and not running: its size and bytes so far as on the disk. A state
    /// under its name for another address is another row's (#442).
    fn apply_state_reads(&mut self) {
        for read in self.state_reads.take() {
            let Some(item) = self.items.iter_mut().find(|i| i.id == read.id) else {
                continue;
            };
            // Still as it was when the read began: not running, not finished, not moved, its
            // state not rewritten or removed since (each of those forgets what was read).
            let waiting = Some((read.dest.clone(), true));
            if item.state_here != waiting || item.live.is_some() || item.status == Status::Complete
            {
                continue;
            }
            let own = read.state.filter(|s| s.url == item.url);
            item.state_here = Some((read.dest, own.is_some()));
            if let Some(s) = own {
                let (downloaded, size) = (s.downloaded(), Some(s.size));
                if (item.downloaded, item.size) != (downloaded, size) {
                    item.downloaded = downloaded;
                    item.size = size;
                    self.dirty = true;
                }
            }
        }
    }

    /// Start or resume a download. The list and the dock show it, as `show` says (its callers'
    /// [`App::reveal`]); while the main window is hidden in the tray the flyout does, by itself
    /// for a start that isn't quiet (plan 14f).
    fn start(&mut self, id: u64, show: Show) {
        if self.start_failed(id, show) {
            self.notify_failed(id);
        }
    }

    /// [`Self::start`] without its notification: did it fail before it ran (no yt-dlp, a proxy
    /// it can't use)? A failure as any: a queue tries it again after its delay, so many times.
    fn start_failed(&mut self, id: u64, show: Show) -> bool {
        // To be dropped, or to start over in another place: `finish_stopped` does it, whoever
        // asks (the download limit's end, the network adapter back, the automation API). Started
        // here, under its old name, it would finish a file that is then deleted.
        if self.after_stop.iter().any(|(a, _)| *a == id) {
            return false;
        }
        #[cfg(test)]
        self.shows.push((id, show));
        let idle = self.item(id).is_some_and(|i| {
            i.live.is_none() && (i.status != Status::Complete || i.gallery.is_some())
        });
        self.begin(id);
        if !idle {
            return false;
        }
        self.show_start(id, show);
        let failed = self
            .item(id)
            .is_some_and(|i| i.live.is_none() && i.status == Status::Error);
        if failed {
            self.count_failure(id, Instant::now());
        }
        failed
    }

    /// A try of download `id` failed: a queue waits before the next, and takes the others first.
    fn count_failure(&mut self, id: u64, now: Instant) {
        let e = self.failures.entry(id).or_insert((now, 0));
        *e = (now, e.1 + 1);
        for q in &mut self.queues {
            queue::requeue_failed(q, id);
        }
    }

    /// Download `id` just started, or waits to: one the user started while the main window is
    /// hidden in the tray is a row of the flyout, which opens by itself (its check box on).
    fn show_start(&mut self, id: u64, show: Show) {
        let joins = self.hidden && !self.headless && show != Show::None;
        self.flyout.started(id, joins);
        if joins && self.settings.show_flyout {
            self.flyout.open_by_itself();
            self.ask_ui_pass();
        }
    }

    /// Hidden, the main window draws nothing, nor the windows it would open: one pass asked for.
    fn ask_ui_pass(&self) {
        self.ui_ctx.request_ui_pass(egui::ViewportId::ROOT);
        self.ui_ctx.request_repaint();
    }

    /// [`Self::start`]'s work.
    fn begin(&mut self, id: u64) {
        self.stopped_by_hand.remove(&id);
        // Queues never start one whose saving failed (`member_of`): this is the user's start.
        self.saved_by_hand.remove(&id);
        let rt = self.rt.clone();
        let Some(item) = self.item(id) else { return };
        // A finished gallery may start again: it fetches the files not there yet (#58).
        if item.live.is_some() || (item.status == Status::Complete && item.gallery.is_none()) {
            return;
        }
        // The download limit is reached: it starts when the window has room again (a video or a
        // gallery too, #708: their bytes count toward it).
        if self.settings.limits_on && self.quota.blocked {
            if !self.quota.held.contains(&id) {
                self.quota.held.push(id);
            }
            if let Some(item) = self.item(id) {
                item.status = Status::Queued;
                item.note(crate::i18n::t(
                    "Waiting: the download limit is reached (Scheduler)",
                ));
            }
            self.dirty = true;
            return;
        }
        // A video from a page: yt-dlp, not the engine.
        if self.item(id).is_some_and(|i| i.video.is_some()) {
            self.start_video(id);
            self.share_with_new_helper(id);
            return;
        }
        // An image gallery: gallery-dl.
        if self.item(id).is_some_and(|i| i.gallery.is_some()) {
            self.start_gallery(id);
            self.share_with_new_helper(id);
            return;
        }
        if self.item(id).is_some_and(|i| i.torrent.is_some()) {
            self.start_torrent(id);
            return;
        }
        // A torrent through a debrid account (#44).
        if self.item(id).is_some_and(|i| i.remote.is_some()) {
            self.start_remote(id);
            return;
        }
        let Some((url, login, context, own_limit, checksum, direct)) = self.item(id).map(|i| {
            (
                i.url.clone(),
                i.login.clone(),
                i.context.clone(),
                i.own_limit,
                i.checksum.clone(),
                i.direct,
            )
        }) else {
            return;
        };
        // The browser's proxy needs its VPN extension's own login (#42): said, never bypassed.
        if let Some(why) = self.settings.browser_proxy_refused(&context) {
            if let Some(item) = self.item(id) {
                item.status = Status::Error;
                item.error = Some(why);
                item.last_try = Some(model::now_stamp());
                // A failure of its own, not the last run's (`Item::got_web_page`).
                item.snap = None;
            }
            self.dirty = true;
            return;
        }
        let RequestParts { headers, mut opts } =
            self.request_parts(&url, login.as_ref(), &context, direct);
        // Download File Info's open answer for it, if it has one (#28); used once.
        let kept = self.kept_answers.remove(&id);
        // The file's own remembered limit, else the Speed Limiter's.
        opts.speed_limit = own_limit.or(self.settings.speed_limit());
        opts.checksum = checksum;
        // A new download from Download File Info has nothing of its own on the disk yet: nothing
        // to resume, and no place to claim from another row (the engine takes the next free
        // name as it starts). Its start never waits for the disk on the window's thread (#743).
        let fresh = self.item(id).is_some_and(|i| i.number_at_start);
        if !fresh {
            self.claim_place(id);
        }
        // Redownload: its old state is being deleted beside the window, and the engine waits
        // for that before it looks at the folder (`naming::clear`): never resumed from it.
        let restart = self.restarting.remove(&id);
        let Some(item) = self.item(id) else { return };
        // Its run makes or removes its state: what was read at start no longer holds, and the
        // read still to come isn't wanted (the engine reads the state itself, just below). A row
        // stopped part-way whose read hasn't come yet is taken as resuming (its log says so).
        let resumes = !restart
            && item.status != Status::Queued
            && matches!(&item.state_here, Some((at, true)) if *at == item.dest);
        item.state_here = None;
        self.state_reads.forget(id);
        let Some(item) = self.item(id) else { return };
        let _guard = rt.enter();
        // A name nobody gave (the address's guess) is the server's to give: into the folder,
        // under its Content-Disposition name (#28); the row follows the file made. A name given
        // before its folder was looked at is numbered on there if it is taken (#743).
        let dest = match item.dest.parent() {
            Some(dir) if item.name_from_url => Destination::Dir(dir.to_owned()),
            _ if fresh => Destination::Free(item.dest.clone()),
            _ => Destination::File(item.dest.clone()),
        };
        let request = Request {
            url: item.url.clone(),
            headers,
            dest,
        };
        let dl = if fresh || restart {
            item.downloaded = 0;
            Download::start_with(request, opts, kept)
        } else {
            // Resume whenever there is something to resume, as the engine finds on its own task:
            // the window never waits for the disk (a folder on a network share that doesn't
            // answer held it for 21 s). If the resume fails, it says why and keeps the data:
            // starting over would overwrite it, and that is only ever the user's choice. Nothing
            // to resume: from the start (a missing folder is made by the engine; a removed drive
            // is reported without touching the progress shown for the data on it).
            let state = state_path(&item.dest);
            Download::resume_or_start(state, request, opts, kept, item.downloaded)
        };
        item.note(if item.downloaded > 0 || (resumes && !fresh) {
            // i18n: event log entry, past tense: the download resumed (just now)
            crate::i18n::t("Resumed")
        } else {
            // i18n: event log entry, past tense: the download started (just now)
            crate::i18n::t("Started")
        });
        item.live = Some(Live::new(model::Job::File(dl), item.downloaded));
        item.status = Status::Downloading;
        item.error = None;
        item.last_try = Some(model::now_stamp());
        self.dirty = true;
    }

    /// Apply the Speed Limiter's "for one file" setting to every running download, file or
    /// torrent; one with a remembered limit of its own keeps it, as when it starts. Videos and
    /// galleries start again at their new limit (`reapply_helper_limits`).
    fn apply_speed_limit(&mut self) {
        let limit = self.settings.speed_limit();
        for i in &self.items {
            if let Some(l) = &i.live {
                l.dl.set_speed_limit(i.own_limit.or(limit));
            }
        }
        self.reapply_helper_limits();
    }

    /// The limits a video or a gallery (#708) is under, as a file download's are set: its own
    /// limit (set in its details, else remembered), else the Speed Limiter's for one
    /// file; and the limit for all downloads together, when on. A change of these starts it
    /// again (`reapply_helper_limits`).
    fn helper_limits(&self, id: u64) -> (Option<u64>, Option<u64>) {
        let own = self
            .helper_own
            .get(&id)
            .copied()
            .unwrap_or_else(|| self.items.iter().find(|i| i.id == id)?.own_limit);
        let s = &self.settings;
        (
            own.or(s.speed_limit()),
            s.global_limit_on.then(|| s.global_limit_kb.max(1) * 1024),
        )
    }

    /// The speed limit a video or a gallery (#708) starts with, bytes/s: the lower of its limit
    /// for one file (`helper_limits`) and an even share, with the other videos and galleries
    /// running, of the limit for all downloads together as file downloads have it now
    /// (`apply_global_limit`: what torrents leave of it).
    fn helper_rate(&self, id: u64) -> Option<u64> {
        let (one, _) = self.helper_limits(id);
        let others = self
            .items
            .iter()
            .filter(|i| i.id != id && i.live.as_ref().is_some_and(|l| l.dl.is_helper()))
            .count() as u64;
        helper_rate(one, self.global.get(), others)
    }

    /// The speed limits changed (the Speed Limiter turned on or off, its settings, a download's
    /// own limit): every running video and gallery whose limit is now another is stopped and
    /// started again with it (#708). yt-dlp continues its partial file, gallery-dl skips the
    /// files already saved, as when the network adapter changes.
    fn reapply_helper_limits(&mut self) {
        let changed: Vec<u64> = self
            .items
            .iter()
            .filter(|i| i.live.as_ref().is_some_and(|l| l.dl.is_helper()))
            .filter(|i| self.helper_rates.get(&i.id).copied() != Some(self.helper_limits(i.id)))
            .map(|i| i.id)
            .collect();
        self.restart_helpers(changed);
    }

    /// A video or a gallery `id` has started under the limit for all downloads (#708): the
    /// others running that were started with more than their even share now are started again
    /// with it, so together they keep to the limit. Starting several at once (a queue, a
    /// playlist) restarts only the ones started a moment before, still looking their page up;
    /// one that ends leaves the others as they are (under the limit).
    fn share_with_new_helper(&mut self, id: u64) {
        if self.global.get().is_none() || !self.item(id).is_some_and(|i| i.live.is_some()) {
            return;
        }
        let over: Vec<u64> = self
            .items
            .iter()
            .filter(|i| i.id != id && i.live.as_ref().is_some_and(|l| l.dl.is_helper()))
            .filter(|i| {
                let now = self.helper_rate(i.id);
                match (self.helper_started.get(&i.id).copied().flatten(), now) {
                    (Some(had), Some(now)) => had > now,
                    (None, Some(_)) => true,
                    _ => false,
                }
            })
            .map(|i| i.id)
            .collect();
        self.restart_helpers(over);
    }

    /// Stop the videos and galleries `ids` to start them again with their speed limit now
    /// (`limit_restart_tick`).
    fn restart_helpers(&mut self, ids: Vec<u64>) {
        for id in ids {
            if let Some(i) = self.items.iter_mut().find(|i| i.id == id)
                && let Some(l) = &i.live
            {
                if auto_stop_spares(AutoStop::SpeedLimit, l.dl.live_state()) {
                    continue;
                }
                l.dl.cancel();
                i.note(
                    // i18n: event log entry: a video or gallery download stopped to start again at the new speed limit (its helper program takes a limit only as it starts)
                    crate::i18n::t("Stopped: the speed limit changed; starting again with it")
                        .to_owned(),
                );
            }
            if !self.limit_restarts.contains(&id) {
                self.limit_restarts.push(id);
            }
        }
    }

    /// Videos and galleries stopped for a new speed limit, started again once their jobs have
    /// ended (#708).
    fn limit_restart_tick(&mut self) {
        if self.limit_restarts.is_empty() {
            return;
        }
        let ready: Vec<u64> = self
            .limit_restarts
            .iter()
            .copied()
            .filter(|id| self.items.iter().any(|i| i.id == *id && i.live.is_none()))
            .collect();
        for &id in &ready {
            self.start(id, Show::None);
        }
        self.limit_restarts
            .retain(|id| self.items.iter().any(|i| i.id == *id) && !ready.contains(id));
    }

    fn stop(&mut self, id: u64) {
        if let Some(l) = self.item(id).and_then(|i| i.live.as_ref()) {
            l.dl.cancel();
        }
    }

    /// The user's Stop (or Pause): it stays stopped, even in a queue that is running (#341).
    fn stop_by_hand(&mut self, id: u64) {
        self.halt(id);
        self.stopped_by_hand.insert(id);
    }

    /// Stop, and not start again by itself for a network adapter, a speed limit or the
    /// download limit (#1164): the user's Stop, Stop All and a queue's stop. A live stream being
    /// recorded is stopped and saved (`Job::save`): what it recorded is kept as a video, the
    /// download then done, as one that ended by itself. The app's own stops (`stop`)
    /// kill it (a later start sets its recording aside, never over it).
    fn halt(&mut self, id: u64) {
        // Every other download stops here as `stop` stops it.
        let saved = self.item(id).and_then(|i| i.live.as_ref()).map(|l| {
            let before = l.dl.live_state();
            l.dl.save();
            halt_saved(before, l.dl.live_state())
        });
        if saved == Some(true) {
            self.saved_by_hand.insert(id);
        }
        self.let_go(id);
    }

    /// Download `id` no longer waits to start again by itself (the network adapter, a new speed
    /// limit, the download limit).
    fn let_go(&mut self, id: u64) {
        self.adapter_paused.retain(|x| *x != id);
        self.limit_restarts.retain(|x| *x != id);
        if let Some(at) = self.quota.held.iter().position(|x| *x == id) {
            self.quota.held.remove(at);
            if let Some(item) = self.item(id)
                && item.live.is_none()
                && item.status == Status::Queued
            {
                item.status = Status::Stopped;
            }
            self.dirty = true;
        }
    }

    /// Downloads waiting to start again by themselves: for the network adapter (#35), a new
    /// speed limit (#708) or room under the download limit.
    fn restarts_pending(&self) -> Vec<u64> {
        let mut ids = self.adapter_paused.clone();
        ids.extend(&self.limit_restarts);
        ids.extend(&self.quota.held);
        ids
    }

    /// Stop All has something to stop: a download, a queue, or a download that
    /// would start again by itself.
    fn can_stop_all(&self) -> bool {
        self.items.iter().any(|i| i.live.is_some())
            || self.queues.iter().any(|q| q.running)
            || !self.restarts_pending().is_empty()
    }

    /// Stop All: everything stops, the queues too (#1164), and nothing starts again by itself.
    /// A running queue's downloads stop with it (not by hand), so starting it again, or its
    /// schedule, goes on with them.
    fn stop_all(&mut self) {
        let live = self.items.iter().filter(|i| i.live.is_some()).map(|i| i.id);
        let (queues, ids) = stop_all_plan(&self.queues, live, self.restarts_pending());
        for q in queues {
            self.stop_queue(q);
        }
        for id in ids {
            self.stop_by_hand(id);
        }
    }

    /// Stop's can't-resume question answered: Stop anyway stops all of them, Keep downloading
    /// (Escape too) only the others.
    fn stop_answered(&mut self, anyway: bool) {
        let Some(StopAsk { ask, rest, .. }) = self.confirm_stop.take() else {
            return;
        };
        let asked = ask.into_iter().filter(|_| anyway);
        for id in asked.chain(rest) {
            if self.item(id).is_some_and(|i| i.live.is_some()) {
                self.stop_by_hand(id);
            }
        }
    }

    /// Save to → Delete answered: the category goes, its downloads to General, or off the list
    /// with `remove`.
    fn delete_category(&mut self, cat: Category, remove: bool) {
        // Off the list first (not their files); the running ones can't go, so they move to
        // General with the rest.
        if remove {
            let ids: Vec<u64> = self
                .items
                .iter()
                .filter(|i| i.category == cat && i.live.is_none())
                .map(|i| i.id)
                .collect();
            self.remove_downloads(&ids, false);
        }
        crate::categories::delete(&mut self.settings, cat, &mut self.items);
        // Options' draft takes the new list of categories only, its other unsaved edits kept,
        // so its Save can't bring the category back (plan 14a).
        if let Some(p) = &mut self.settings_page {
            p.options.categories_from(cat, &self.downloads);
        }
        self.dirty = true;
    }

    /// Take a download off the list; its files stay.
    fn delete(&mut self, id: u64) {
        self.remove_downloads(&[id], false);
    }

    /// Take downloads off the list (not while they run; see [`Self::take_off_list`]). When
    /// the selection goes with them, the row that comes after them is selected, as in Explorer,
    /// so Delete can be pressed again. With `files`, their files go too, together, beside the
    /// window (upstream issue 1170).
    fn remove_downloads(&mut self, ids: &[u64], files: bool) {
        let before = self.shown_ids();
        self.extracts.forget(ids);
        let doomed = ids
            .iter()
            .filter_map(|id| self.take_off_list(*id, files))
            .collect();
        self.deleter.delete(doomed);
        let after = self.shown_ids();
        self.selection.after_removal(&before, &after);
    }

    /// Take a download off the list (not while it runs); with `files`, what of it goes from the
    /// disk: a finished file, or the data so far (a torrent's: the files Grabbit made for it,
    /// beside the window, `Host::forget`). No disk here: the files are handed back, for [`crate::deleter`],
    /// their place held from now on.
    fn take_off_list(&mut self, id: u64, files: bool) -> Option<crate::deleter::Doomed> {
        if !self.item(id).is_some_and(|i| i.live.is_none()) {
            return None;
        }
        let mut doomed = None;
        if let Some(spec) = self.item(id).and_then(|i| i.torrent.clone()) {
            let name = self
                .item(id)
                .map(|i| i.file_name.clone())
                .unwrap_or_default();
            self.torrent_host.forget(&self.rt, &spec, files, &name);
            // A torrent stopped sharing by hand, gone from the list: its choice goes too.
            self.settings.torrent_unshared.retain(|h| *h != spec.hash);
            self.dirty = true;
        } else if files
            && let Some(i) = self.items.iter().find(|i| i.id == id)
            // A gallery's folder stays (it may hold other files; #58).
            && i.gallery.is_none()
        {
            // Its state and part file; a video's streams and their parts, kept for Resume (an
            // unfinished run, a failed merge, the engine's pieces, upstream 6196f9ad), looked
            // for in its turn; its finished file, which is said if it can't go (open in a
            // player); the row leaves the list all the same.
            let later = LeftoverSearch::of(&self.items, id)
                .map(|s| Box::new(move || s.find()) as crate::deleter::Later);
            // A debrid torrent's folder (its files) is Grabbit's own: it goes whole.
            doomed = Some(
                crate::deleter::Doomed::new(
                    i.file_name.clone(),
                    i.dest.clone(),
                    i.status == Status::Complete,
                    later,
                )
                .own_folder(i.owns_folder()),
            );
        }
        self.items.retain(|i| i.id != id);
        for q in &mut self.queues {
            q.items.retain(|i| *i != id);
        }
        self.when_done.remove(&id);
        if self.dock == Some(id) {
            self.close_dock();
        }
        self.selection.forget(id);
        self.dirty = true;
        doomed
    }

    /// Delete / Remove / Delete All Completed: asks first whether only the list entries go or
    /// the files too. The box starts unticked every time; `files` ticks it for this once
    /// (Shift+Delete, Remove with files). With "Don't show this dialog again" ticked, a plain
    /// Delete only takes the downloads off the list, never their files; Shift+Delete still asks,
    /// as nothing leaves the disk unasked (upstream #1563). Running downloads are left alone,
    /// and said: under the question, or in a notice when it isn't asked (plan 12a).
    fn ask_delete(&mut self, ids: Vec<u64>, files: bool) {
        let kept = ids
            .iter()
            .filter(|id| self.items.iter().any(|i| i.id == **id && i.live.is_some()))
            .count() as u64;
        let gone: Vec<&Item> = ids
            .iter()
            .filter_map(|id| self.items.iter().find(|i| i.id == *id && i.live.is_none()))
            .collect();
        let Some(first) = gone.first() else {
            // Every one of them runs: refused, and said (plan 14a).
            if kept > 0 {
                let why = if kept == 1 {
                    // i18n: the status strip after Delete on a running download
                    crate::i18n::t("Stop it first")
                } else {
                    // i18n: the status strip after Delete on running downloads only
                    crate::i18n::t("Stop them first")
                };
                self.strip_note = Some((why.to_owned(), Instant::now() + STRIP_NOTE));
            }
            return;
        };
        if self.settings.confirm_delete || files {
            let one = gone.len() == 1;
            // A finished file goes with a ticked box: the window says how many (upstream #1563).
            // A torrent's files are deleted by its engine, not moved (plan 12, DA1t): counted
            // apart, each said in red.
            let done = |torrent: bool| {
                gone.iter()
                    .filter(|i| {
                        i.status == Status::Complete
                            && i.gallery.is_none()
                            && i.torrent.is_some() == torrent
                    })
                    .count() as u64
            };
            let (finished, torrents) = (done(false), done(true));
            let mut ask = dialogs::ConfirmDelete::new(
                gone.iter().map(|i| i.id).collect(),
                first.file_name.clone(),
                one && first.status != Status::Complete,
                files,
                finished,
            );
            (ask.torrents, ask.kept) = (torrents, kept);
            self.confirm_delete = Some(ask);
        } else {
            let ids: Vec<u64> = gone.into_iter().map(|i| i.id).collect();
            self.remove_downloads(&ids, false);
            if kept > 0 {
                // In the status strip, as the question would have said it (E3).
                self.strip_note = Some((dialogs::kept_text(kept), Instant::now() + STRIP_NOTE));
            }
        }
    }

    /// The delete question answered Yes: the downloads go, with their files if its box was
    /// ticked this time (never remembered, upstream #1563); "Don't show this dialog again" turns
    /// the question off.
    fn confirmed_delete(&mut self, ids: &[u64], files: bool, dont_show: bool) {
        self.remove_downloads(ids, files);
        if dont_show {
            self.settings.confirm_delete = false;
        }
        self.dirty = true;
    }

    fn delete_completed(&mut self) {
        let done = self
            .items
            .iter()
            .filter(|i| i.status == Status::Complete)
            .map(|i| i.id)
            .collect();
        self.ask_delete(done, false);
    }

    /// The global cap's rate now: on, and (if asked) only while the user is active (input in
    /// the last minute).
    ///
    /// Torrents share it with file downloads (D-012, "one limit for all downloads together"),
    /// evenly: each side may take half of it, and more when the other uses less (`share`).
    /// Both sides' speeds are measured each frame: the torrents' as the torrent session's
    /// download limit, file downloads' as the global limiter they wait on.
    fn apply_global_limit(&mut self) {
        let s = &self.settings;
        let active = crate::win32::idle_seconds() < 60;
        let rate = (s.global_limit_on && (!s.global_only_active || active))
            .then(|| s.global_limit_kb.max(1) * 1024);
        self.global_cap = rate;
        let torrents = self.torrent_speed();
        let files = self.file_speed();
        // The torrents' limit moves in eighths of the cap, at most every 3 s: librqbit starts
        // each new limit with a second's burst, so following the other side's speed closely
        // let torrents run far past their share (measured: 773 KB/s for a 400 KB/s half).
        let want = rate.map(|cap| {
            let step = (cap / 8).max(1);
            (share(cap, files) / step * step).max(1024)
        });
        let (had, when) = self.torrent_cap;
        // Down at once (the other side has started: give way now), up only 3 s after the last
        // change.
        let moved = match (had, want) {
            (Some(a), Some(b)) => b < a || (b > a && when.elapsed() >= Duration::from_secs(3)),
            (a, b) => a != b,
        };
        if moved {
            self.torrent_cap = (want, Instant::now());
        }
        self.torrent_host.set_cap(self.torrent_cap.0);
        let for_files = rate.map(|cap| share(cap, torrents));
        if self.global.get() != for_files {
            self.global.set(for_files);
        }
    }

    /// File downloads' speed together, bytes/s, smoothed over about two seconds: the bytes that
    /// went through the global limiter, which every file download waits on. (Their progress
    /// rates read high and low by a quarter, which tipped the split.)
    fn file_speed(&mut self) -> f64 {
        let now = Instant::now();
        let taken = self.global.taken();
        let (speed, at, before) = self.file_speed;
        let dt = now.duration_since(at).as_secs_f64();
        if dt <= 0.0 {
            return speed;
        }
        let new = taken.saturating_sub(before) as f64;
        let k = 1.0 - (-dt / 2.0).exp();
        let mut speed = speed + (new / dt - speed) * k;
        // None running: 0 at once, so the torrents take the whole cap back in one step.
        if !self
            .items
            .iter()
            .any(|i| matches!(i.live.as_ref().map(|l| &l.dl), Some(model::Job::File(_))))
        {
            speed = 0.0;
        }
        self.file_speed = (speed, now, taken);
        speed
    }

    /// The torrents' download speed together, bytes/s, smoothed over about two seconds (from
    /// the bytes librqbit says each fetched; it counts from 0 again each time a torrent
    /// resumes, so a smaller count is all new).
    fn torrent_speed(&mut self) -> f64 {
        let now = Instant::now();
        let mut seen = HashMap::new();
        let mut new = 0u64;
        for i in &self.items {
            let Some(model::Job::Torrent(run)) = i.live.as_ref().map(|l| &l.dl) else {
                continue;
            };
            let Some(fetched) = run.fetched() else {
                continue;
            };
            if let Some(&before) = self.torrent_fetched.get(&i.id) {
                new += fetched.checked_sub(before).unwrap_or(fetched);
            }
            seen.insert(i.id, fetched);
        }
        self.torrent_fetched = seen;
        let dt = now.duration_since(self.torrent_speed.1).as_secs_f64();
        self.torrent_speed.1 = now;
        if dt > 0.0 {
            let k = 1.0 - (-dt / 2.0).exp();
            self.torrent_speed.0 += (new as f64 / dt - self.torrent_speed.0) * k;
        }
        if self.torrent_fetched.is_empty() {
            self.torrent_speed.0 = 0.0;
        }
        self.torrent_speed.0
    }

    /// Progress of all running downloads together (bytes done / bytes in all), None when
    /// nothing runs or no size is known. For the taskbar button's progress.
    fn overall_progress(&self) -> Option<f64> {
        let (done, total) = self
            .items
            .iter()
            .filter(|i| i.live.is_some())
            .filter_map(|i| i.size.map(|s| (i.downloaded, s)))
            .fold((0u64, 0u64), |(d, t), (di, si)| (d + di.min(si), t + si));
        (total > 0).then(|| done as f64 / total as f64)
    }

    /// The main window into the tray: downloads, queues and schedules go on.
    fn hide_to_tray(&mut self, ctx: &egui::Context) {
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        self.hidden = true;
        // What ended while the main window showed it is no row of the flyout's next opening; one
        // opened from the tray meanwhile stays.
        if !self.flyout.is_open() {
            self.close_flyout();
        }
        self.start_trimming();
    }

    /// Hidden, the window's memory sits unused until it shows again: give it back to the system
    /// (#72), on the schedule of `next_trim`. Windows pages it back in from RAM when it's touched
    /// again. Both ways into the tray (closing the window, and Minimize when it goes there).
    fn start_trimming(&mut self) {
        self.trims_since_hidden = 0;
        self.trim_when_hidden = Some(Instant::now() + next_trim(0));
    }

    /// The window back from the tray (or from minimized), in front.
    fn show_window(&mut self, ctx: &egui::Context) {
        self.close_flyout();
        // Asked for (a second launch, the tray icon): no start with the session to settle.
        self.at_login = None;
        self.trim_when_hidden = None;
        self.hidden = false;
        // The freeze watchdog: from here a stall is seen (no longer the computer's, #1126).
        crate::crash::hidden(false);
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        if !crate::offscreen() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }
    }

    /// Before a browser handoff's dialog (upstream issue 520): the main window stays where it is
    /// (hidden, minimized) and only the dialog opens, as dialogs are windows of their own.
    fn show_for_dialog(&mut self, ctx: &egui::Context) {
        let minimized = ctx.input(|i| i.viewport().minimized == Some(true));
        if !self.hidden && !minimized {
            self.show_window(ctx);
        }
    }

    /// What the shell last said of the tray icon: the shell can accept it and still show
    /// nothing, and a window hidden with no icon to click has no way back. The answer comes from
    /// the tray's watcher thread and is never waited for (upstream issue 747).
    fn tray_icon(&self) -> crate::tray::Icon {
        self.tray
            .as_ref()
            .map_or(crate::tray::Icon::There, |tray| tray.icon())
    }

    /// [`tray_icon`] for the close decision.
    fn tray_icon_now(&self) -> crate::tray::Icon {
        self.tray
            .as_ref()
            .map_or(crate::tray::Icon::There, |tray| tray.icon_now())
    }

    /// Started with the session (#226): once a second, until it is known, where the window goes
    /// ([`at_login`]): it stays hidden in the notification area, or shows minimized.
    fn settle_at_login(&mut self, ctx: &egui::Context) {
        let Some(started) = self.at_login else {
            return;
        };
        ctx.request_repaint_after(Duration::from_secs(1));
        if self
            .at_login_checked
            .is_some_and(|t| t.elapsed() < Duration::from_secs(1))
        {
            return;
        }
        self.at_login_checked = Some(Instant::now());
        if self.tray.is_some() && self.at_login_icon.is_none() {
            self.at_login_icon = Some(Instant::now());
        }
        let icon = self.at_login_icon.map(|t| t.elapsed());
        let since = started.elapsed();
        let shown = icon.is_some() && self.tray_icon() == crate::tray::Icon::There;
        match at_login(since, icon, shown) {
            AtLogin::Wait => {}
            AtLogin::Tray => {
                tracing::info!(
                    "started with the session: in the notification area ({} ms on)",
                    since.as_millis()
                );
                self.at_login = None;
            }
            AtLogin::Minimize => {
                tracing::info!(
                    "started with the session: no notification area within {} s of the icon: minimized ({} ms on)",
                    TRAY_GRACE.as_secs(),
                    since.as_millis()
                );
                self.at_login = None;
                self.trim_when_hidden = None;
                self.hidden = false;
                self.close_flyout();
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
            }
        }
    }

    /// The tray icon: created once, its commands run, and closing the window hides it there.
    fn tray(&mut self, ctx: &egui::Context) {
        // Off-screen test copies have none, but for MDM_TEST_TRAY=1 (#226's check: a start with
        // the session shows the icon, and no window).
        let wanted =
            !crate::offscreen() || std::env::var_os("MDM_TEST_TRAY").is_some_and(|v| v == "1");
        if self.tray.is_none() && self.tray_limiter.is_none() && wanted {
            self.tray = crate::tray::Tray::new(ctx, self.settings.speed_limit_on);
            self.tray_limiter = Some(self.settings.speed_limit_on);
            if self.tray.is_some() {
                tracing::info!("tray icon shown");
            }
        }
        if let Some(t) = &self.tray
            && self.tray_limiter != Some(self.settings.speed_limit_on)
        {
            t.set_limiter(self.settings.speed_limit_on);
            self.tray_limiter = Some(self.settings.speed_limit_on);
        }
        if let (Some(t), Some(q)) = (&self.tray, self.queues.first()) {
            t.set_queue(q.running);
        }
        if let Some(t) = &self.tray {
            let mut tip = match self.activity() {
                Some(a) => format!("{}\n{a}", crate::MAIN_TITLE),
                None => crate::MAIN_TITLE.to_owned(),
            };
            // Hidden, there is no taskbar button to turn red.
            if let Some(errors) = self.errors_hint() {
                tip.push('\n');
                tip.push_str(&errors);
            }
            // The Speed Limiter while on (upstream issue 1191).
            if let Some(hint) = self.limiter_hint() {
                tip.push('\n');
                tip.push_str(&hint);
            }
            t.set_tooltip(&tip);
            // "Downloads in progress": each running download, to show it in the main window (#63).
            let running: Vec<(u64, String)> = self
                .items
                .iter()
                .filter(|i| i.live.is_some())
                .map(|i| (i.id, i.file_name.clone()))
                .collect();
            t.set_downloads(&running);
        }
        self.settle_at_login(ctx);
        // Hidden in the notification area, and the shell, running and answering, has said for
        // some seconds that it has no icon of MDM's (lost, and not added back): the window comes
        // back to the taskbar, minimized. Never on no answer, or while Explorer isn't running
        // (it gives the icon back as it starts again).
        if self.hidden && self.at_login.is_none() && self.tray.as_ref().is_some_and(|t| t.rescue())
        {
            tracing::info!(
                "hidden, and the shell has no tray icon of Grabbit's: back in the taskbar, minimized"
            );
            self.hidden = false;
            self.trim_when_hidden = None;
            self.close_flyout();
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
        }
        // Kept every frame: by the time a tray click arrives the taskbar has the focus.
        if ctx.input(|i| i.viewport().focused) == Some(true) {
            self.tray_last_focused = Some(Instant::now());
        }
        let cmds = self.tray.as_ref().map(|t| t.poll()).unwrap_or_default();
        for c in cmds {
            use crate::tray::TrayCmd;
            tracing::info!("tray: {c:?}");
            let cmd = match c {
                TrayCmd::Show => {
                    self.show_window(ctx);
                    continue;
                }
                TrayCmd::Toggle => {
                    let minimized = ctx.input(|i| i.viewport().minimized == Some(true));
                    let focused = ctx.input(|i| i.viewport().focused);
                    let since_focused = self.tray_last_focused.map(|t| t.elapsed());
                    let in_front = crate::win32::main_window_in_front();
                    if tray_toggle_hide(self.hidden, minimized, focused, since_focused, in_front) {
                        self.hide_to_tray(ctx);
                    } else {
                        self.show_window(ctx);
                    }
                    continue;
                }
                TrayCmd::AddUrl => Cmd::AddUrl,
                TrayCmd::Batch => Cmd::Batch(false),
                TrayCmd::LimiterOn => Cmd::LimiterOn,
                TrayCmd::LimiterOff => Cmd::LimiterOff,
                // A section of the main window's page now (plan 11b1): the window comes back.
                TrayCmd::Scheduler => {
                    self.show_window(ctx);
                    Cmd::Scheduler
                }
                TrayCmd::StartQueue => Cmd::StartQueue(0),
                TrayCmd::StopQueue => Cmd::StopQueue(0),
                // A page of the main window now (plan 11a): the window comes back with it.
                TrayCmd::Options => {
                    self.show_window(ctx);
                    Cmd::Options
                }
                TrayCmd::Exit => Cmd::Exit,
                // The window comes back with its row selected and its dock open; from Options with
                // unsaved changes, asked about first as ← Downloads does.
                TrayCmd::ShowDownload(id) => {
                    self.show_download(id, ctx);
                    continue;
                }
                TrayCmd::Notification => {
                    match self.tray.as_ref().and_then(|t| t.notified()) {
                        Some(id) => self.show_download(id, ctx),
                        None => self.show_window(ctx),
                    }
                    continue;
                }
                TrayCmd::Downloads => {
                    self.flyout.open_from_tray();
                    self.ask_ui_pass();
                    continue;
                }
            };
            self.run(cmd, None, ctx);
        }
        // Closing hides the window in the tray; downloads and queues go on. When the shell says it
        // has no icon (a tray that exists, and the shell says it has none) the window goes to the
        // taskbar instead: still reachable, downloads still going. No answer from the shell is
        // not such a "no" (upstream issue 750, `tray::on_close`). Otherwise closing closes, as
        // any window's does: Options' "Keep running when closing the window" off, or no tray.
        // Asked to quit (`quit`: File → Exit, Exit when done…), the close quits whatever the option.
        if ctx.input(|i| i.viewport().close_requested()) {
            use crate::tray::OnClose;
            let quitting = self.exiting;
            let keep = self.settings.close_to_tray;
            let tray = self.tray.is_some();
            // The shell's answer, only when it matters.
            let icon = if keep && tray && !quitting {
                self.tray_icon_now()
            } else {
                crate::tray::Icon::Gone
            };
            match crate::tray::on_close(quitting, keep, tray, icon) {
                OnClose::Hide => {
                    tracing::info!("close: hidden to the notification area (tray icon: {icon:?})");
                    ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                    self.hide_to_tray(ctx);
                }
                OnClose::Minimize => {
                    tracing::info!("close: no visible tray icon; minimizing to the taskbar");
                    ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                    crate::dialogs::minimize(ctx, self.main_hwnd);
                }
                OnClose::Quit => {
                    tracing::info!("close: quitting");
                    self.exiting = true;
                }
            }
        }
        // Options → General → "Minimize to the notification area" (#63): Minimize hides the
        // window there too, where a tray shows the icon.
        let wanted = self.tray.is_some()
            && self.settings.minimize_to_tray
            && !self.exiting
            && self.tray_icon() != crate::tray::Icon::Gone;
        // The minimize command itself is caught (win32), so the window goes straight to the tray,
        // never minimized (an idle app runs no frame while minimized: it wouldn't see).
        let minimize = crate::win32::main_minimize_to_tray(ctx, wanted);
        if minimize && !self.hidden {
            tracing::info!("minimized to the notification area");
            self.hide_to_tray(ctx);
        }
        // Hidden, the window gets no paint messages: keep the clock (queues, scheduler,
        // download limits) running.
        if self.hidden {
            ctx.request_repaint_after(Duration::from_secs(1));
            if self.trim_when_hidden.is_some_and(|t| Instant::now() >= t) {
                trim_memory();
                self.trims_since_hidden += 1;
                self.trim_when_hidden = Some(Instant::now() + next_trim(self.trims_since_hidden));
            }
        }
    }

    /// The main window in front with download `id` selected, its dock open; from Options with
    /// unsaved changes, asked about first as ← Downloads does.
    fn show_download(&mut self, id: u64, ctx: &egui::Context) {
        self.show_window(ctx);
        self.reveal(id);
        if let Some(ev) = self.settings_page.as_mut().and_then(|p| p.back()) {
            self.settings_page_event(ev);
        }
    }

    /// "1 download has an error", for the tray icon's tip while the main window is hidden.
    fn errors_hint(&self) -> Option<String> {
        let errors = self.items.iter().filter(|i| i.status == Status::Error);
        let n = errors.count() as u64;
        (self.hidden && n > 0).then(|| {
            // i18n: the notification-area icon's tooltip: how many downloads failed
            crate::i18n::tn(n, "{n} download has an error", "{n} downloads have errors")
        })
    }

    /// What the main window's taskbar button shows: everything running, as one bar; red while
    /// any download is in error, full when nothing runs.
    fn taskbar_shows(&self) -> crate::win32::TaskbarShows {
        use crate::win32::TaskbarShows;
        let progress = self.overall_progress();
        if self.items.iter().any(|i| i.status == Status::Error) {
            TaskbarShows::Error(progress.unwrap_or(1.0))
        } else {
            progress.map_or(TaskbarShows::Nothing, TaskbarShows::Progress)
        }
    }

    // ---- notifications and the flyout (plan 14f) -------------------------------------------

    /// A notification from the tray icon about download `id`, `why` the reason it failed: shown
    /// whether the main window is or not. None without an icon the shell holds.
    fn notify(&mut self, id: u64, kind: crate::win32::BalloonKind, why: Option<String>) {
        let Some(item) = self.items.iter().find(|i| i.id == id) else {
            return;
        };
        let title = match kind {
            // i18n: a notification's title; the download's name is under it
            crate::win32::BalloonKind::Info => crate::i18n::t("Download complete"),
            // i18n: a notification's title; the download's name and why it failed are under it
            crate::win32::BalloonKind::Error => crate::i18n::t("Download failed"),
        };
        let balloon = crate::tray::Balloon {
            download: id,
            kind,
            title: title.to_owned(),
            text: match why {
                Some(why) => crate::tray::failure_text(&item.file_name, &why),
                None => crate::i18n::isolate(&item.file_name),
            },
        };
        #[cfg(test)]
        {
            self.notices.push(balloon.clone());
            if self.notices_taken {
                self.notified_at = Some(Instant::now());
            }
        }
        if self.tray.as_ref().is_some_and(|t| t.notify(balloon)) {
            self.notified_at = Some(Instant::now());
        }
    }

    /// Download `id` finished: notified unless its When done (`hand`, chosen by hand, else
    /// Options') is Do nothing.
    fn notify_complete(&mut self, id: u64, hand: Option<usize>) {
        let choice =
            hand.unwrap_or_else(|| progress::when_done_index(self.settings.notify_complete));
        if progress::when_done_notifies(choice) {
            self.notify(id, crate::win32::BalloonKind::Info, None);
        }
    }

    fn notify_failed(&mut self, id: u64) {
        let why = self.item(id).and_then(|i| i.error.clone());
        self.notify(id, crate::win32::BalloonKind::Error, why);
    }

    /// The system actions that waited for a notification, once it had its time.
    fn after_notices(&mut self, ctx: &egui::Context) {
        if self.after_notice.is_empty() {
            return;
        }
        let left = self
            .notified_at
            .map_or(Duration::ZERO, |t| NOTICE_TIME.saturating_sub(t.elapsed()));
        if !left.is_zero() {
            ctx.request_repaint_after(left);
            return;
        }
        for w in std::mem::take(&mut self.after_notice) {
            self.leave(w);
        }
    }

    fn close_flyout(&mut self) {
        let items = &self.items;
        self.flyout.close(|id| {
            items
                .iter()
                .any(|i| i.id == id && (i.live.is_some() || i.status == Status::Queued))
        });
    }

    /// What the flyout shows now.
    fn flyout_view(&mut self) -> crate::flyout::View {
        let running: Vec<u64> = self
            .items
            .iter()
            .filter(|i| i.live.is_some())
            .map(|i| i.id)
            .collect();
        let known = self.items.iter().map(|i| i.id).collect();
        let ids = self.flyout.ids(&running, &known);
        let mut rate = 0.0;
        let mut rows = Vec::new();
        let scene = self.flyout.scene.as_ref();
        let shown: Vec<&Item> = match scene {
            Some(s) => s.items.iter().collect(),
            None => ids
                .iter()
                .filter_map(|id| self.items.iter().find(|i| i.id == *id))
                .collect(),
        };
        for it in shown {
            let now = scene.and_then(|s| s.now(it.id));
            let state =
                now.map_or_else(|| views::state_of(it, self.is_sharing(it)), |now| now.state);
            // One that waits is counted in the footer.
            if state == State::Waiting {
                continue;
            }
            let (speed, left) = match now {
                Some(now) => (now.rate, now.left),
                None => (views::shown_rate(it, state), views::seconds_left(it)),
            };
            if state == State::Downloading {
                rate += speed.unwrap_or_default();
            }
            let main = match scene {
                Some(s) => s.main(it.id),
                None => self.main_files.get(&it.id),
            };
            rows.push(self.flyout_row(it, state, (speed, left), main));
        }
        crate::flyout::order(&mut rows);
        let queues: Vec<Option<&str>> = match scene {
            Some(s) => vec![Some(crate::i18n::t("Main download queue")); s.waiting],
            None => self
                .items
                .iter()
                .filter(|i| i.status == Status::Queued)
                .map(|i| {
                    let q = self.queues.iter().find(|q| q.items.contains(&i.id));
                    q.map(|q| crate::i18n::t(&q.name))
                })
                .collect(),
        };
        crate::flyout::View {
            rows,
            rate: (rate > 0.0).then(|| model::rate(rate)),
            waiting: crate::flyout::waiting(&queues),
            by_itself: self.settings.show_flyout,
        }
    }

    fn flyout_row(
        &self,
        it: &Item,
        state: State,
        (speed, left): (Option<f64>, Option<f64>),
        main: Option<&views::MainFile>,
    ) -> crate::flyout::Row {
        use crate::i18n::{fmt, t};
        let percent = it.fraction().map(|f| crate::i18n::percent(f, 0));
        let size = it.size.map(model::size_list);
        let speed_text = speed.map(model::rate);
        let left_text = left.map(views::short_duration);
        let text = match state {
            State::Downloading => {
                let far = it
                    .at_service()
                    .or_else(|| it.finishing(true))
                    .or_else(|| percent.clone())
                    .unwrap_or_else(|| model::size_list(it.downloaded));
                let left = left_text
                    .as_ref()
                    .map(|l| fmt(t("{time} left"), &[("time", l)]));
                let parts = [Some(far), speed_text.clone(), left];
                parts.into_iter().flatten().collect::<Vec<_>>().join(", ")
            }
            State::Checking => it
                .torrent_checking()
                .unwrap_or_else(|| t("Torrent, checking files").to_owned()),
            State::Stopped | State::Waiting => match &percent {
                // i18n: a stopped download in the small downloads window; {percent} how far it came
                Some(p) => fmt(t("Stopped at {percent}"), &[("percent", p)]),
                None => t("Stopped").to_owned(),
            },
            State::Complete => match &size {
                // i18n: a finished download in the small downloads window; {size} the file's, "220 MB"
                Some(s) => fmt(t("Complete, {size}"), &[("size", s)]),
                None => t("Complete").to_owned(),
            },
            State::Sharing => fmt(
                // i18n: a finished torrent in the small downloads window; {rate} what it sends, "310 KB/s"
                t("Sharing, {rate} up"),
                &[("rate", &model::rate(speed.unwrap_or_default()))],
            ),
            State::Error | State::ExpiredLink | State::WebPage => fmt(
                t("Error: {reason}"),
                &[("reason", it.error.as_deref().unwrap_or(t("Error")))],
            ),
        };
        let mut cells: [String; list::COLS] = Default::default();
        cells[list::NAME] = it.file_name.clone();
        if state == State::Downloading {
            cells[list::RATE] = speed_text.unwrap_or_default();
            cells[list::LEFT] = left_text.unwrap_or_default();
        } else if state == State::Complete {
            cells[list::SIZE] = size.unwrap_or_default();
        }
        let told = match main {
            Some(views::MainFile::FolderGone(why))
                if self.flyout.told.contains(&it.id) && !self.folder_asked.contains(&it.id) =>
            {
                Some(why.clone())
            }
            _ => None,
        };
        // Ended meanwhile, there is nothing to ask.
        let asks = self.flyout.asking() == Some(it.id) && state == State::Downloading;
        crate::flyout::Row {
            id: it.id,
            name: it.file_name.clone(),
            state,
            glyph: crate::glyph::Glyph::of(state, it.ring_share()),
            text,
            spoken: self.spoken(it, state, &cells),
            main: main.cloned(),
            told,
            ask: asks.then(|| cant_resume_text(&it.file_name)),
        }
    }

    /// The flyout while it is open, and what was pressed in it.
    fn flyout(&mut self, ctx: &egui::Context) {
        if !self.flyout.is_open() {
            return;
        }
        crate::crash::window("flyout");
        let view = self.flyout_view();
        // Its download ended meanwhile: the question went with it.
        if self.flyout.asking().is_some() && view.rows.iter().all(|r| r.ask.is_none()) {
            self.flyout.answered();
        }
        if let Some(event) = self.flyout.show(ctx, &view) {
            self.flyout_event(event, ctx);
            self.ask_ui_pass();
        }
    }

    fn flyout_event(&mut self, event: crate::flyout::Event, ctx: &egui::Context) {
        use crate::flyout::Event;
        // A picture's downloads aren't ones: it only closes.
        let scene = self.flyout.scene.is_some();
        match event {
            Event::Close => self.close_flyout(),
            Event::Answer(..) if scene => self.flyout.answered(),
            _ if scene => {}
            Event::OpenList => self.show_window(ctx),
            Event::Show(id) => self.show_download(id, ctx),
            Event::ByItself(on) => {
                self.settings.show_flyout = on;
                self.dirty = true;
            }
            Event::Answer(id, anyway) => {
                self.flyout.answered();
                if anyway && self.item(id).is_some_and(|i| i.live.is_some()) {
                    self.stop_by_hand(id);
                }
            }
            Event::Command(id, cmd) => {
                let asks = cmd == views::RowCmd::Stop
                    && self
                        .items
                        .iter()
                        .any(|i| i.id == id && views::cant_resume(i));
                if asks {
                    self.flyout.ask(id);
                    return;
                }
                if cmd == views::RowCmd::OpenFolder && !self.flyout.told.contains(&id) {
                    self.flyout.told.push(id);
                }
                // The list's picture, out of sight, doesn't hold back a real download's command.
                self.end_scene(ctx);
                self.one_row = true;
                self.run(row_cmd(cmd), Some(id), ctx);
            }
        }
    }

    /// While an assistive technology is listening (a screen reader running, #131), every window
    /// builds its accessibility tree with each frame, so the first time one is read it answers
    /// with its contents rather than an empty window (egui keeps the last tree for that). Asked
    /// once a second; never turned off here (the platform says when nobody listens any more).
    fn follow_assistive_technology(&mut self, ctx: &egui::Context) {
        if self
            .assistive_checked
            .is_some_and(|t| t.elapsed() < Duration::from_secs(1))
        {
            return;
        }
        self.assistive_checked = Some(Instant::now());
        let listening = crate::win32::assistive_technology_listening();
        if listening {
            ctx.enable_accesskit();
        }
    }

    /// Options → General → "Offer to download links copied to the clipboard": a newly copied
    /// link to a listed file type (Options → File types) is handled as if a browser had sent
    /// it, so Download File Info opens with it (unless that window is turned off). Only read,
    /// never written; on by default.
    fn watch_clipboard(&mut self, ctx: &egui::Context) {
        // Looked at off the window's thread (clipboard.rs): the program that owns the clipboard
        // may hang, and a read that waits for it took the window with it (#418). The watch wakes
        // the window only for a newly copied text: an idle MDM draws no frame for it (#847).
        let on = self.settings.clipboard_autostart;
        crate::clipboard::watch(on);
        let Some(text) = crate::clipboard::copied().filter(|_| on) else {
            return;
        };
        let Ok(url) = url::Url::parse(&text) else {
            return;
        };
        let name = mdm_engine::naming::file_name(None, &url);
        if mdm_engine::supported(&url) && self.settings.clipboard_type(&name) {
            let cmd = ipc::Command {
                url: Some(text),
                ..Default::default()
            };
            self.handle_command(cmd, ctx);
        }
    }

    /// Open (or bring back) the File Properties of a download.
    fn properties(&mut self, id: u64) {
        if self.properties.iter().any(|p| p.id == id) {
            dialogs::raise(
                &self.ui_ctx,
                dialogs::dialog_viewport(&format!("properties-{id}")),
            );
            return;
        }
        let route = self.debrid_route();
        if let Some(item) = self.items.iter().find(|i| i.id == id) {
            self.properties
                .push(crate::properties::Properties::new(item, route));
        }
    }

    /// File Properties → OK.
    fn apply_properties(&mut self, c: crate::properties::Changes) {
        let Some(item) = self.item(c.id) else { return };
        item.description = c.description;
        item.login = c.login;
        item.set_referer(c.referer);
        // Paused a moment before and still writing to a slow disk (upstream issue 1328): its
        // last save comes first, so it doesn't write over the state rewritten below. At once
        // when nothing settles there (the usual case); upstream moved these rewrites off the
        // window's thread (its `Deleter::rewrite`), which the fork hasn't taken yet.
        if c.direct.is_some() || c.address.is_some() {
            mdm_engine::naming::wait_settled(&item.dest);
        }
        // "Through …" changed (#44): the next start goes the new way. The service's link is
        // dropped from the resume state: directly, it continues from the host's own address;
        // through the account, from a new link the service gives. The size and validators
        // still have to match.
        if let Some(direct) = c.direct {
            item.direct = direct;
            let state = mdm_engine::state::state_path(&item.dest);
            if let Ok(mut saved) = mdm_engine::state::ResumeState::load(&state) {
                saved.final_url = saved.url.clone();
                let _ = saved.write(&state);
            }
            item.note(if direct {
                // i18n: event log: File Properties: the download no longer goes through the debrid account
                crate::i18n::t("Set to download directly, not through the debrid account")
                    .to_owned()
            } else {
                // i18n: event log: File Properties: the download goes through the debrid account again
                crate::i18n::t("Set to download through the debrid account").to_owned()
            });
        }
        if let Some(url) = c.address {
            // Refresh download address: the resume state follows, so the download continues
            // from the new address (its size and validators still have to match).
            let state = mdm_engine::state::state_path(&item.dest);
            if let Ok(mut saved) = mdm_engine::state::ResumeState::load(&state) {
                saved.url = url.clone();
                saved.final_url = url.clone();
                let _ = saved.write(&state);
            }
            // Where the browser's download of the old address ended isn't this one's (#630).
            item.context.final_url = None;
            // Its state names the new address now: what was read at start (or is still to come)
            // doesn't hold.
            item.state_here = None;
            item.note(crate::i18n::fmt(
                crate::i18n::t("Address changed to {host}"),
                &[("host", &crate::i18n::ltr(url.host_str().unwrap_or("?")))],
            ));
            item.url = url;
            item.error = None;
            if item.status == Status::Error {
                item.status = Status::Stopped;
            }
        }
        // Moved into the folder it is already in: nothing to do (it became "a (1).zip").
        let move_to = c
            .move_to
            .filter(|dir| item.dest.parent() != Some(dir.as_path()))
            .map(|dir| mdm_engine::naming::destination(&dir, &item.file_name));
        self.dirty = true;
        if let Some(target) = move_to {
            self.start_move(c.id, target);
        }
    }

    /// Move a download to `target` (its name too): a finished file moves on a thread of its
    /// own (a copy to another drive takes a while), one not started just takes the new place.
    /// A failure says why.
    fn start_move(&mut self, id: u64, target: PathBuf) {
        let Some(item) = self.item(id) else { return };
        if target == item.dest {
            return;
        }
        if item.status != Status::Complete {
            if item.downloaded == 0 {
                take_place(item, target);
                self.dirty = true;
            }
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let from = item.dest.clone();
        let to = target.clone();
        item.note(crate::i18n::t("Moving the file..."));
        std::thread::spawn(move || {
            let _ = tx.send(move_file(&from, &to));
        });
        self.moving.push((id, target, rx));
    }

    /// Moves that finished: the download takes its new place, or the user is told why not.
    fn poll_moves(&mut self) {
        let mut done = Vec::new();
        self.moving.retain(|(id, target, rx)| match rx.try_recv() {
            Ok(r) => {
                done.push((*id, target.clone(), r));
                false
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => true,
            Err(_) => false,
        });
        for (id, target, r) in done {
            match r {
                Ok(()) => {
                    if let Some(item) = self.item(id) {
                        let from = item.dest.clone();
                        take_place(item, target.clone());
                        // What Open opens goes with it, and is looked at again there.
                        if let Some(o) = self.opens.get_mut(&id) {
                            o.moved(&from, &target);
                        }
                        self.look_main_file(id);
                    }
                    self.dirty = true;
                }
                Err(e) => {
                    if let Some(item) = self.item(id) {
                        item.note(crate::i18n::t("The file could not be moved"));
                    }
                    self.notice = Some((
                        crate::i18n::mark("Move/Rename"),
                        crate::i18n::fmt(
                            crate::i18n::t("The file could not be moved: {error}"),
                            &[("error", &e)],
                        ),
                    ));
                }
            }
        }
    }

    /// Select the next download the search matches after the selection (the one before it when
    /// `back`), wrapping round: in the list as shown (which the search filters), else in all
    /// downloads (the view to All, or Finished, and the type to All types). None anywhere: the
    /// empty list and the status strip's "0 of N" say so.
    fn find_next(&mut self, back: bool) {
        let q = self.find.clone();
        let found = q
            .step(&self.shown_ids(), &self.items, self.selection.focus(), back)
            .or_else(|| {
                if !self.items.iter().any(|i| q.matches(i)) {
                    return None;
                }
                // No match shown: the reveal rule (plan 14's Selection), All and All types, then
                // Finished while Show finished is off; changed only when a match then shows.
                let was = (self.settings.saved_view, self.settings.type_filter);
                let mut tries = vec![View::All];
                if !self.settings.show_finished {
                    tries.push(View::Finished);
                }
                for v in tries {
                    self.settings.saved_view = v;
                    self.settings.type_filter = TypeFilter::All;
                    let found =
                        q.step(&self.shown_ids(), &self.items, self.selection.focus(), back);
                    if found.is_some() {
                        self.dirty = true;
                        return found;
                    }
                }
                (self.settings.saved_view, self.settings.type_filter) = was;
                None
            });
        if let Some(id) = found {
            self.selection.set(id);
            self.open_dock(id);
            self.list.scroll_to = self.shown_ids().iter().position(|x| *x == id);
        }
    }

    /// Show download `id` from outside the list (a new start, the duplicate-file choice, a
    /// tray item, the `/show` names): its row made visible first (the view to All and the type
    /// to All types when either hides it, Find cleared when it hides it, the Finished view
    /// while Show finished is off and it finished), then selected alone, its dock opened.
    /// Called after its start or its queue: a new download is Waiting until then.
    fn reveal(&mut self, id: u64) {
        let ctx = self.ui_ctx.clone();
        self.end_scene(&ctx);
        let Some(it) = self.items.iter().find(|i| i.id == id) else {
            return;
        };
        let state = self.state(it);
        let find_hides = self.find.active() && !self.find.matches(it);
        let (view, ty, clear) = views::reveal(
            self.shown_view(),
            self.settings.type_filter,
            find_hides,
            self.settings.show_finished,
            views::kind_of(it),
            state,
        );
        if (view, ty) != (self.shown_view(), self.settings.type_filter) {
            self.settings.saved_view = view;
            self.settings.type_filter = ty;
            self.dirty = true;
        }
        if clear {
            self.find.text.clear();
        }
        self.selection.set(id);
        self.open_dock(id);
        self.list.scroll_to = self.shown_ids().iter().position(|x| *x == id);
        self.leave_options_for(id);
    }

    /// Options' page is over the list, where download `id` was just shown: the page goes when
    /// nothing in it is unsaved; else it stays, and the status strip says where the download is.
    fn leave_options_for(&mut self, id: u64) {
        let Some(p) = self.settings_page.as_mut().filter(|_| !self.hidden) else {
            return;
        };
        if !p.dirty()
            && let Some(ev) = p.back()
        {
            self.settings_page_event(ev);
        } else if let Some(i) = self.items.iter().find(|i| i.id == id) {
            let said = crate::i18n::fmt(
                // i18n: status strip, for a few seconds: a download was started or chosen while Options, with unsaved changes, covers the list; {file} its name
                crate::i18n::t("{file} is selected in the download list"),
                &[("file", &crate::i18n::isolate(&i.file_name))],
            );
            self.strip_note = Some((said, Instant::now() + STRIP_NOTE));
        }
    }

    /// Look again, on a worker, at what a finished download's Open would open (the main-file
    /// cache, plan 14a): when its row becomes Complete, at load, and when its dock opens or
    /// Enter is pressed. Never disk work on the window's thread.
    fn look_main_file(&mut self, id: u64) {
        let Some(i) = self
            .items
            .iter()
            .find(|i| i.id == id && i.status == Status::Complete)
        else {
            return;
        };
        // One at its old place (moved or renamed meanwhile) has nothing to say any more.
        if self
            .main_looks
            .iter()
            .any(|(k, at, _)| *k == id && *at == i.dest)
        {
            return;
        }
        let looked_at = i.dest.clone();
        let slot = std::sync::Arc::new(std::sync::Mutex::new(None));
        let (put, at, moved_away, files) =
            (slot.clone(), i.dest.clone(), i.moved_away, done_files(i));
        let ctx = self.ui_ctx.clone();
        crate::launch::spawn("main file", move || {
            let looked = dialogs::look_done(at, moved_away, files);
            let found = main_file_of(&looked);
            let found = (found, dialogs::Opens::of(&looked.at, looked.files));
            *put.lock().unwrap_or_else(|e| e.into_inner()) = Some(found);
            ctx.request_repaint();
        });
        self.main_looks.retain(|(k, ..)| *k != id);
        self.main_looks.push((id, looked_at, slot));
    }

    /// The main-file looks that came back, into the cache.
    fn poll_main_files(&mut self) {
        let mut done = Vec::new();
        self.main_looks.retain(|(id, _, slot)| {
            // Read before the answer: a worker gone without one is not waited for.
            let working = std::sync::Arc::strong_count(slot) > 1;
            match slot.lock().unwrap_or_else(|e| e.into_inner()).take() {
                Some(found) => {
                    done.push((*id, found));
                    false
                }
                None => working,
            }
        });
        for (id, (found, opens)) in done {
            // Open folder asked for from the dock or the flyout: shown, or why not said there.
            if let Some(k) = self.folder_asked.iter().position(|a| *a == id) {
                self.folder_asked.remove(k);
                if !matches!(found, views::MainFile::FolderGone(_))
                    && let Some(i) = self.items.iter().find(|i| i.id == id)
                {
                    dialogs::show_download_in_folder(&i.dest, i.moved_away);
                }
            }
            self.main_files.insert(id, found);
            self.opens.insert(id, opens);
        }
        // A look that ended without an answer leaves nothing waiting for it.
        let looks = &self.main_looks;
        self.folder_asked
            .retain(|id| looks.iter().any(|(k, ..)| k == id));
        // Finished downloads not looked at yet (at load, and as each completes).
        let todo: Vec<u64> = self
            .items
            .iter()
            .filter(|i| i.status == Status::Complete && !self.main_files.contains_key(&i.id))
            .map(|i| i.id)
            .take(8)
            .collect();
        for id in todo {
            self.look_main_file(id);
        }
        // A download no longer finished (Redownload) or gone forgets its answer.
        let finished: std::collections::HashSet<u64> = self
            .items
            .iter()
            .filter(|i| i.status == Status::Complete)
            .map(|i| i.id)
            .collect();
        self.main_files.retain(|id, _| finished.contains(id));
        self.opens.retain(|id, _| finished.contains(id));
    }

    /// Download video from a page, opened for a page (looked up at once) or from the menu: Save
    /// to is the Video category's folder, the Music category's while a sound-only choice is
    /// chosen (upstream issue 611; not when the user deleted Music).
    fn video_dialog(&self, page: Option<(&str, mdm_ipc::Command)>) -> crate::videodlg::VideoDialog {
        crate::videodlg::refresh_ytdlp(&self.rt);
        let dir = self.settings.category_dir(Category::Video, &self.downloads);
        let music = (!Category::Music.deleted())
            .then(|| self.settings.category_dir(Category::Music, &self.downloads));
        match page {
            Some((page, cmd)) => crate::videodlg::VideoDialog::for_page(dir, page, cmd),
            None => crate::videodlg::VideoDialog::new(dir),
        }
        .with_subs(self.settings.video_subs.clone())
        .with_music_folder(music)
    }

    /// Download video from a page → Download Now / Later; or the browser's quality menu's
    /// choice (`from_menu`), which never asks for a queue ([`video_goes`]). Through the
    /// duplicate check first ([`Self::add_video_checked`]).
    fn add_video(&mut self, add: crate::videodlg::VideoAdd, from_menu: bool) {
        let folder = add
            .dest
            .parent()
            .map(PathBuf::from)
            .unwrap_or_else(|| self.downloads.clone());
        let name = add
            .dest
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "video".into());
        // yt-dlp takes any `<stem>.*` there as its own: a stem no file and no other download
        // in the folder has, whatever the extension (#32).
        let items = &self.items;
        let dest = mdm_engine::naming::stem_destination(&folder, &name, |stem| {
            items.iter().any(|i| {
                i.dest.parent() == Some(folder.as_path())
                    && i.dest
                        .file_stem()
                        .is_some_and(|s| s.to_string_lossy().to_lowercase() == stem.to_lowercase())
            })
        });
        let id = self.push_item(
            add.page,
            dest,
            add.category,
            String::new(),
            add.size,
            None,
            add.context,
            crate::i18n::mark("from a page (yt-dlp)"),
        );
        let goes = video_goes(add.start_now, from_menu, self.settings.queue_panel_later);
        if let Some(item) = self.item(id) {
            item.video = Some(model::VideoSpec {
                selector: add.selector,
                subs: add.subs,
                parts: Vec::new(),
            });
            // The quality menu's look-up goes with this new download only, started now and while
            // fresh: one queued for later, or added on a duplicate question answered late,
            // starts with a look-up of its own (the links will have expired).
            item.preloaded = kept_lookup(add.preloaded, goes, Instant::now());
        }
        // The Subtitles choice is offered again for the next video (#68).
        if let Some(subs) = add.remember {
            self.settings.video_subs = subs;
        }
        match goes {
            VideoGoes::Start => self.start(id, Show::New),
            VideoGoes::AskQueue => self.queue_later(vec![id], true),
            VideoGoes::MainQueue => self.queue_later(vec![id], false),
        }
        self.reveal(id);
        self.dirty = true;
    }

    /// Download video's Download Now / Later, or the browser's quality menu's choice
    /// (`from_menu`), through the same check as any other download (Options → Downloads → "If a
    /// duplicate download link is added"): the same page in the same quality is a duplicate,
    /// another quality is not. A question opens its own window (the main one stays where it
    /// is). True when it went on as a new download now.
    fn add_video_checked(&mut self, mut add: crate::videodlg::VideoAdd, from_menu: bool) -> bool {
        // The Subtitles choice is offered again for the next video (#68), whatever comes of
        // this one.
        if let Some(subs) = add.remember.take() {
            self.settings.video_subs = subs;
            self.dirty = true;
        }
        let (page, selector) = (add.page.clone(), add.selector.clone());
        // Kept here unless the check keeps it (a question, a look at the finished file): the
        // menu's look-up goes with the new download only, and is dropped with the choice when
        // the one already there is opened or resumed.
        let mut held = Some(add);
        let goes = self.duplicate_gate_by(
            |i| same_video(i, &page, &selector),
            || Pending::Video(Box::new(held.take().expect("taken once")), from_menu),
        );
        if goes && let Some(add) = held {
            self.add_video(add, from_menu);
        }
        goes
    }

    /// The browser's quality menu over a video (crates/nmhost, videolookup.rs): a look-up
    /// started (answered at once, yt-dlp on a thread of its own), a question about one, or the
    /// choice made there, added as Download video's Download Now adds it: the main window stays
    /// where it is, its row selected and its details open (Options'
    /// "only add to the queue": into the main queue instead, with no queue panel either).
    fn quality_menu(&mut self, cmd: &ipc::Command) -> ipc::api::VideoLookupAnswer {
        use ipc::api::{VideoLookupAnswer, lookup};
        if menu_needs_window(cmd, self.headless) {
            return VideoLookupAnswer::of(lookup::USE_WINDOW);
        }
        let now = Instant::now();
        if let Some(ask) = &cmd.video_lookup {
            crate::videodlg::refresh_ytdlp(&self.rt);
            let Some(tool) = mdm_tools::tools_dir()
                .as_deref()
                .and_then(mdm_tools::installed)
            else {
                return VideoLookupAnswer::failed(lookup::NO_YTDLP, None);
            };
            return self.lookups.start(ask, cmd, tool.exe, self.rt.clone(), now);
        }
        if let Some(token) = &cmd.video_poll {
            return self.lookups.poll(token, now);
        }
        let Some(pick) = &cmd.video_pick else {
            return VideoLookupAnswer::of(lookup::USE_WINDOW);
        };
        let folder = self.settings.category_dir(Category::Video, &self.downloads);
        // A sound-only choice saves in Music, as in the Download video window (upstream 611).
        let music = (!Category::Music.deleted())
            .then(|| self.settings.category_dir(Category::Music, &self.downloads));
        let start_now = !self.settings.only_add_to_queue;
        let add = self.lookups.pick(pick, cmd.private, now).and_then(|p| {
            crate::videolookup::video_add(
                p,
                &folder,
                music.as_deref(),
                start_now,
                &self.settings.video_subs,
            )
        });
        let Some(add) = add else {
            return VideoLookupAnswer::of(lookup::USE_WINDOW);
        };
        // Its category's folder, made when it isn't there yet (the window asks first; the
        // choice was made in the browser).
        if let Some(dir) = add.dest.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        // Already in the list in this quality: Options' "If a duplicate download link is added".
        let added = self.add_video_checked(add, true);
        VideoLookupAnswer::of(menu_state(added, start_now))
    }

    /// A playlist's videos (#69), one download each, into its folder: names picked with the
    /// folder read once (naming::Stems), added at once and saved once, then queued (Download
    /// Now starts the main queue, so its "N at the same time" applies).
    fn add_playlist(&mut self, add: crate::playlistdlg::PlaylistAdd) {
        let started = Instant::now();
        let folder = add.folder;
        let in_use = self
            .items
            .iter()
            .filter(|i| i.dest.parent() == Some(folder.as_path()))
            .filter_map(|i| i.dest.file_stem())
            .map(|s| s.to_string_lossy().into_owned())
            .collect::<Vec<_>>();
        let mut stems = mdm_engine::naming::Stems::new(&folder, in_use);
        self.items.reserve(add.entries.len());
        let mut ids = Vec::with_capacity(add.entries.len());
        for (page, title) in add.entries {
            let stem = mdm_engine::naming::sanitize(&title);
            let dest = stems.pick(&format!("{stem}.{}", add.ext));
            let id = self.push_item(
                page,
                dest,
                add.category,
                String::new(),
                None,
                None,
                add.context.clone(),
                // i18n: where a download came from, in its log: a playlist or channel, by yt-dlp
                crate::i18n::mark("from a playlist (yt-dlp)"),
            );
            // push_item adds at the end: no search through the list for each one.
            if let Some(item) = self.items.last_mut() {
                item.video = Some(model::VideoSpec {
                    selector: add.selector.clone(),
                    subs: Default::default(),
                    parts: Vec::new(),
                });
            }
            ids.push(id);
        }
        let Some(&first) = ids.first() else { return };
        if add.start_now {
            self.queues[0].items.extend(ids.iter().copied());
            self.start_queue(0);
        } else {
            self.queue_later(ids.clone(), self.settings.queue_panel_later);
        }
        self.reveal(first);
        self.dirty = true;
        eprintln!(
            "playlist: {} downloads added in {} ms",
            ids.len(),
            started.elapsed().as_millis()
        ); // not translated: a log line
    }

    /// The speed limit a video or gallery starts with now (`helper_rate`); the limits it is under
    /// are kept to tell a change (`reapply_helper_limits`). A limit set in its details without
    /// Remember lasts until it is stopped: a start other than for a new limit forgets it.
    fn helper_starts(&mut self, id: u64) -> Option<u64> {
        // Started again for a new limit (by `limit_restart_tick`, or its queue first): done.
        if let Some(at) = self.limit_restarts.iter().position(|x| *x == id) {
            self.limit_restarts.remove(at);
        } else {
            self.helper_own.remove(&id);
        }
        self.helper_rates.insert(id, self.helper_limits(id));
        let rate = self.helper_rate(id);
        self.helper_started.insert(id, rate);
        rate
    }

    /// Start a video item: yt-dlp (installed and verified) finds it, the engine downloads its
    /// streams (upstream issue 769).
    fn start_video(&mut self, id: u64) {
        self.claim_place(id);
        let tools = mdm_tools::tools_dir();
        let tool = tools.as_deref().and_then(mdm_tools::installed);
        let ffmpeg = tools.as_deref().and_then(mdm_tools::ffmpeg::installed);
        let rate = self.helper_starts(id);
        // A stream in pieces (HLS, DASH): as many at once as a file's connections (#531).
        let fragments = self
            .items
            .iter()
            .find(|i| i.id == id)
            .map_or(1, |i| self.settings.connections_for(&i.url));
        // The engine downloads the streams with what a file from the page gets (upstream issue
        // 769): Options' connections, proxy, network adapter and DNS, the limit for all
        // downloads (shared with every download, not a helper's share), the hosts' learned
        // limits; the video's own speed limit, else the Speed Limiter's for one file. `rate` is
        // yt-dlp's when it downloads the video itself.
        let one_file = self.helper_limits(id).0;
        let engine = self.items.iter().find(|i| i.id == id).map(|i| {
            let mut opts = self.request_parts(&i.url, None, &i.context, true).opts;
            opts.speed_limit = one_file;
            mdm_tools::streams::Engine {
                handle: self.rt.clone(),
                opts,
            }
        });
        let Some(item) = self.item(id) else { return };
        let Some(spec) = item.video.clone() else {
            return;
        };
        let Some(tool) = tool else {
            item.status = Status::Error;
            item.error = Some(
                crate::i18n::t(
                    "yt-dlp is not installed (Tasks → Download video from a page installs it)",
                )
                .into(),
            );
            self.dirty = true;
            return;
        };
        let folder = item.dest.parent().map(PathBuf::from).unwrap_or_default();
        let stem = item
            .dest
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "video".into());
        let _ = std::fs::create_dir_all(&folder);
        // The quality menu's look-up, for this first run only, while it is fresh (a run started
        // again, or later than the menu keeps its look-ups, reads the page afresh).
        let preloaded = item
            .preloaded
            .take()
            .filter(|p| p.slot.born().elapsed() < crate::videolookup::TTL);
        let started = mdm_tools::video::VideoJob::start_with(
            &tool.exe,
            item.url.as_str(),
            &spec.selector,
            &folder,
            &stem,
            rate,
            fragments,
            ffmpeg.as_ref().map(|f| f.exe.as_path()),
            item.size,
            &crate::videodlg::from_browser(&item.context),
            &spec.subs,
            engine,
            preloaded,
        );
        match started {
            Ok(job) => {
                item.note(crate::i18n::fmt(
                    crate::i18n::t("Started with yt-dlp {version} ({format})"),
                    &[("version", &tool.version), ("format", &spec.selector)],
                ));
                let url = item.url.clone();
                item.live = Some(Live::new(model::Job::Video { job, url }, item.downloaded));
                item.status = Status::Downloading;
                item.error = None;
                item.last_try = Some(model::now_stamp());
            }
            Err(e) => {
                item.status = Status::Error;
                item.error = Some(e.to_string());
            }
        }
        self.dirty = true;
    }

    /// Download a gallery → Download Now / Later (#58): one row for the gallery, its folder its
    /// own.
    fn add_gallery(&mut self, add: crate::gallerydlg::GalleryAdd) {
        let id = self.push_item(
            add.page,
            add.folder,
            Category::General,
            String::new(),
            None,
            None,
            Default::default(),
            // i18n: where a download came from, in its log: an image gallery, by gallery-dl
            crate::i18n::mark("from a gallery (gallery-dl)"),
        );
        if let Some(item) = self.items.last_mut() {
            item.file_name = add.name;
            item.gallery = Some(model::GallerySpec { limit: add.limit });
        }
        if add.start_now {
            self.start(id, Show::New);
        } else {
            self.queue_later(vec![id], self.settings.queue_panel_later);
        }
        self.reveal(id);
        self.dirty = true;
    }

    /// Start (or start again) a gallery: gallery-dl, installed and verified, or the person's.
    fn start_gallery(&mut self, id: u64) {
        let tool = mdm_tools::tools_dir()
            .as_deref()
            .and_then(mdm_tools::gallery::installed);
        let rate = self.helper_starts(id);
        // The engine downloads the files gallery-dl lists (#769), as a file from the page would
        // be (Options' connections, proxy, network adapter, DNS, the limit for all downloads),
        // under the gallery's own limit, else the Speed Limiter's for one file.
        let one_file = self.helper_limits(id).0;
        let engine = self.items.iter().find(|i| i.id == id).map(|i| {
            let mut opts = self.request_parts(&i.url, None, &i.context, true).opts;
            opts.speed_limit = one_file;
            mdm_tools::streams::Engine {
                handle: self.rt.clone(),
                opts,
            }
        });
        let Some(item) = self.item(id) else { return };
        let Some(spec) = item.gallery.clone() else {
            return;
        };
        let Some(tool) = tool else {
            item.status = Status::Error;
            item.error = Some(
                crate::i18n::t(
                    // i18n: a gallery download's error: the helper program it needs is missing
                    "gallery-dl is not installed (Add URL with a gallery's address installs it)",
                )
                .into(),
            );
            self.dirty = true;
            return;
        };
        let ask = mdm_tools::gallery::Ask {
            limit: spec.limit,
            rate,
        };
        let started = mdm_tools::gallery::GalleryJob::start(
            &tool,
            item.url.as_str(),
            &item.dest,
            &ask,
            &crate::videodlg::from_browser(&item.context),
            engine,
        );
        match started {
            Ok(job) => {
                item.note(crate::i18n::fmt(
                    // i18n: a gallery download's log: {version} = gallery-dl's version
                    crate::i18n::t("Started with gallery-dl {version}"),
                    &[("version", &tool.version)],
                ));
                let url = item.url.clone();
                // A gallery counts what it saves this run.
                item.downloaded = 0;
                item.size = None;
                item.live = Some(Live::new(model::Job::Gallery { job, url }, 0));
                item.status = Status::Downloading;
                item.error = None;
                item.last_try = Some(model::now_stamp());
            }
            Err(e) => {
                item.status = Status::Error;
                item.error = Some(e.to_string());
            }
        }
        self.dirty = true;
    }

    /// The info hashes of every torrent in the list (also used to prevent duplicate adds).
    fn torrent_hashes(&self) -> std::collections::HashSet<String> {
        self.items
            .iter()
            .filter_map(|i| i.torrent.as_ref().map(|t| t.hash.clone()))
            .collect()
    }

    /// Torrent settings' switch just turned on (upstream issue 1091): when Windows still opens
    /// magnet links or .torrent files with another program (a choice in Default apps, which no
    /// program may change), say which and open Settings at Grabbit's Default apps page, where the
    /// user picks it. An instance off the screens (a test's) never asks this computer: it takes
    /// the names in MDM_TEST_TORRENT_DEFAULTS (`;` between them), and its log says what would
    /// have opened.
    fn tell_torrent_defaults(&mut self) {
        let others: Vec<String> = if crate::offscreen() {
            std::env::var("MDM_TEST_TORRENT_DEFAULTS")
                .unwrap_or_default()
                .split(';')
                .map(str::trim)
                .filter(|n| !n.is_empty())
                .map(str::to_owned)
                .collect()
        } else {
            crate::win32::torrent_defaults_elsewhere()
        };
        if others.is_empty() {
            return;
        }
        tracing::info!(
            "torrents: Windows opens magnet links or .torrent files with {}",
            others.join(", ")
        );
        self.notice = Some((
            // i18n: the notice's title: Options → Torrents, where its switch is
            crate::i18n::mark("Torrents"),
            crate::i18n::fmt(
                // i18n: after ticking "Open magnet links and .torrent files with Grabbit", when Windows' Default apps keeps another app; {apps}: their names. "MAGNET" as Windows' Default apps lists it
                crate::i18n::t(
                    "Windows still opens magnet links or .torrent files with {apps}, chosen in Windows' Default apps, where only you can change it. Settings opens there now: pick Grabbit for MAGNET and .torrent.",
                ),
                &[("apps", &crate::i18n::isolate(&others.join(", ")))],
            ),
        ));
        // Off the screens (a test's), this computer's registrations aren't read at all.
        let page = if crate::offscreen() {
            crate::win32::default_apps_uri(false)
        } else {
            crate::win32::default_apps_page()
        };
        crate::launch::open_page(&page);
    }

    /// The hashes librqbit should keep or restore in its session.
    fn session_hashes(&self) -> std::collections::HashSet<String> {
        let limits = self.settings.sharing_limits();
        self.items
            .iter()
            .filter(|i| {
                i.torrent.as_ref().is_some_and(|spec| {
                    kept_in_session(
                        i.status == Status::Complete,
                        self.settings.torrent_keep_sharing,
                        crate::torrents::sharing_limit_reached(spec, i.downloaded, limits)
                            .is_some(),
                        self.settings.torrent_unshared.contains(&spec.hash),
                    )
                })
            })
            .filter_map(|i| i.torrent.as_ref().map(|t| t.hash.clone()))
            .collect()
    }

    /// The list's finished torrents (what "keep sharing" shares).
    /// The finished torrents to share (Torrent settings' "Keep sharing"): those that haven't
    /// reached a seeding limit.
    fn complete_torrents(&self) -> Vec<crate::torrents::TorrentSpec> {
        let limits = self.settings.sharing_limits();
        self.items
            .iter()
            .filter(|i| i.status == Status::Complete)
            .filter_map(|i| i.torrent.as_ref().map(|t| (t, i.downloaded)))
            .filter(|(t, done)| crate::torrents::sharing_limit_reached(t, *done, limits).is_none())
            .map(|(t, _)| t.clone())
            .collect()
    }

    fn open_torrent_dialog(&mut self, source: Option<String>, ctx: &egui::Context) {
        self.open_torrent_dialog_with(source, None, ctx);
    }

    /// Add torrent for a .torrent on the web (#39): fetched with `remote`'s request. A magnet
    /// link goes straight to the debrid account when torrents go through it (#44): Add torrent
    /// would ask peers for what it holds.
    fn open_torrent_dialog_with(
        &mut self,
        source: Option<String>,
        remote: Option<crate::torrents::Remote>,
        ctx: &egui::Context,
    ) {
        if remote.is_none()
            && self.torrent_account().is_some()
            && let Some(magnet) = source
                .as_deref()
                .and_then(mdm_torrent::Source::magnet)
                .and_then(|s| match s {
                    mdm_torrent::Source::Magnet(m) => url::Url::parse(&m).ok(),
                    mdm_torrent::Source::File(_) => None,
                })
        {
            let dir = self
                .settings
                .category_dir(Category::Torrents, &self.downloads);
            self.add_remote_torrent(magnet, dir, Category::Torrents, true, false);
            self.show_window(ctx);
            return;
        }
        if let Some(open) = &self.torrent_dlg {
            // One Add torrent at a time: a torrent handed over meanwhile waits its turn (#507).
            // Add torrent… from the menu with it open (no source) has nothing to wait for.
            if let Some(source) = source
                && open.source() != source
                && !self.torrent_waiting.iter().any(|(s, _)| *s == source)
            {
                tracing::info!(
                    "Add torrent is open: a torrent waits ({} waiting)",
                    self.torrent_waiting.len() + 1
                );
                self.torrent_waiting.push_back((source, remote));
            }
            return;
        }
        self.torrent_dlg = Some(crate::torrentdlg::TorrentDialog::new(
            source,
            remote,
            self.torrent_host.clone(),
            self.session_hashes(),
            self.downloads.clone(),
            self.settings.category_dirs.clone(),
            &self.rt,
            ctx,
        ));
    }

    /// The debrid account torrents go to (#44): Options → Accounts' "Torrents and magnet links
    /// through the first account", with an account there.
    fn torrent_account(&self) -> Option<(u64, mdm_debrid::ServiceKind)> {
        (self.settings.debrid_on && self.settings.debrid_torrents)
            .then(|| self.debrid.torrent_account())
            .flatten()
    }

    /// A torrent through the debrid account (#44): a row whose files come over HTTP once the
    /// service has them, into `dir` (a torrent of several files in a folder of its own there).
    fn add_remote_torrent(
        &mut self,
        magnet: url::Url,
        dir: PathBuf,
        category: Category,
        start_now: bool,
        quiet: bool,
    ) {
        let Some((account, service)) = self.torrent_account() else {
            return;
        };
        let name = magnet
            .query_pairs()
            .find(|(k, _)| k == "dn")
            .map(|(_, v)| mdm_engine::naming::sanitize(&v))
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| "torrent".to_owned());
        let id = self.push_item(
            magnet,
            dir.join(&name),
            category,
            String::new(),
            None,
            None,
            Default::default(),
            crate::i18n::mark("from a magnet link"),
        );
        if let Some(item) = self.item(id) {
            item.note(crate::i18n::fmt(
                // i18n: event log: a torrent goes through the user's debrid account, not to peers; {service} its name ("Real-Debrid")
                crate::i18n::t(
                    "Through {service}: the service downloads the torrent, then Grabbit its files",
                ),
                &[("service", service.name())],
            ));
            item.remote = Some(model::RemoteSpec {
                account,
                transfer: None,
                folder: dir,
            });
        }
        if start_now {
            self.start(id, Show::added(quiet));
        } else {
            self.queue_later(vec![id], self.settings.queue_panel_later);
        }
        if !quiet {
            self.reveal(id);
        }
        self.dirty = true;
    }

    /// Start (or continue) a torrent through its debrid account (#44).
    fn start_remote(&mut self, id: u64) {
        let limit = self.settings.speed_limit();
        let Some((url, spec, own)) = self
            .item(id)
            .and_then(|i| Some((i.url.clone(), i.remote.clone()?, i.own_limit)))
        else {
            return;
        };
        // The files' requests: Options' connections, proxy, DNS and adapter; the service's own
        // unlocking is the torrent job's (not a host's link).
        let mut net = self
            .request_parts(&url, None, &Default::default(), true)
            .opts;
        net.speed_limit = own.or(limit);
        let rt = self.rt.clone();
        let _guard = rt.enter();
        let job = mdm_debrid::torrents::RemoteTorrent::start(
            &self.debrid,
            mdm_debrid::torrents::Order {
                account: spec.account,
                magnet: url,
                transfer: spec.transfer.clone(),
                folder: spec.folder.clone(),
                net,
                poll: std::time::Duration::from_secs(5),
            },
        );
        let Some(item) = self.item(id) else { return };
        item.note(if spec.transfer.is_some() {
            crate::i18n::t("Resumed")
        } else {
            crate::i18n::t("Started")
        });
        item.live = Some(Live::new(model::Job::Remote(job), item.downloaded));
        item.status = Status::Downloading;
        item.error = None;
        item.last_try = Some(model::now_stamp());
        self.dirty = true;
    }

    /// Add torrent → Download Now / Later. Through the debrid account when torrents go there
    /// (#44): the .torrent's magnet link (its hash, name and trackers), all its files.
    fn add_torrent(&mut self, add: crate::torrentdlg::TorrentAdd) {
        if self.torrent_account().is_some()
            && let Some(magnet) =
                mdm_torrent::magnet_link(&add.meta.torrent).and_then(|m| url::Url::parse(&m).ok())
        {
            self.add_remote_torrent(
                magnet,
                add.dir.clone(),
                add.category,
                add.start_now,
                add.quiet,
            );
            return;
        }
        let meta = &add.meta;
        // The .torrent kept for it: written after the changes under way beside the window (a
        // Delete's, perhaps of this very torrent: `torrents::KeptFiles`, upstream issue 1230),
        // else now as before.
        if crate::torrents::kept_files().changing() {
            let (hash, bytes, wake) = (
                meta.info_hash.clone(),
                meta.torrent.clone(),
                self.ui_ctx.clone(),
            );
            crate::torrents::kept_files().change(&meta.info_hash, move || {
                if let Err(e) = crate::torrents::save_torrent(&hash, &bytes) {
                    crate::dialogs::tell(
                        crate::i18n::mark("Add torrent"),
                        crate::i18n::fmt(
                            crate::i18n::t("The torrent could not be saved: {error}"),
                            &[("error", &e.to_string())],
                        ),
                    );
                    wake.request_repaint();
                }
            });
        } else if let Err(e) = crate::torrents::save_torrent(&meta.info_hash, &meta.torrent) {
            self.notice = Some((
                crate::i18n::mark("Add torrent"),
                crate::i18n::fmt(
                    crate::i18n::t("The torrent could not be saved: {error}"),
                    &[("error", &e.to_string())],
                ),
            ));
            return;
        }
        let folder = meta.folder_in(&add.dir);
        // Files of its names already there were asked about (Add torrent's question; RSS and a
        // paired device add none then): the person agreed to use them. Recorded beside the
        // window, before it can start (a start reads its .torrent after this).
        {
            let (meta, folder) = (meta.clone(), folder.clone());
            crate::torrents::kept_files().change(&meta.info_hash.clone(), move || {
                crate::torrents::agree_existing(&meta, &folder);
            });
        }
        let dest = crate::torrents::dest_for(meta, &add.dir, add.files.as_deref());
        let size = meta
            .files
            .iter()
            .enumerate()
            .filter(|(i, f)| !f.padding && add.files.as_ref().is_none_or(|c| c.contains(i)))
            .map(|(_, f)| f.size)
            .sum();
        let id = self.push_item(
            crate::torrents::magnet_url(&meta.info_hash, &meta.name),
            dest,
            add.category,
            String::new(),
            Some(size),
            None,
            Default::default(),
            if add.from_magnet {
                crate::i18n::mark("from a magnet link")
            } else {
                crate::i18n::mark("from a torrent file")
            },
        );
        if let Some(item) = self.item(id) {
            item.torrent = Some(crate::torrents::TorrentSpec {
                hash: meta.info_hash.clone(),
                files: add.files.clone(),
                folder,
                owns_files: true,
                uploaded: 0,
                seeded_secs: 0,
                peers: 0,
                up_speed: 0.0,
                upload_limit: None,
                in_order: add.in_order,
                ends_first: true,
            });
        }
        if add.start_now {
            self.start(id, Show::added(add.quiet));
        } else if let Some(q) = add.queue.filter(|q| *q < self.queues.len()) {
            self.queues[q].items.push(id);
        } else {
            self.queue_later(vec![id], self.settings.queue_panel_later);
        }
        if !add.quiet {
            self.reveal(id);
        }
        self.dirty = true;
    }

    /// The details' Files tab: Download in order (`in_order`), or its first and last pieces
    /// first (#39): kept with the torrent, and applied now if it runs (the next piece each peer
    /// is asked for follows it).
    fn toggle_torrent_order(&mut self, id: u64, in_order: bool) {
        let Some(item) = self.item(id) else { return };
        let Some(spec) = item.torrent.as_mut() else {
            return;
        };
        if in_order {
            spec.in_order = !spec.in_order;
        } else {
            spec.ends_first = !spec.ends_first;
        }
        let order = spec.order();
        if let Some(model::Job::Torrent(run)) = item.live.as_ref().map(|l| &l.dl) {
            run.set_order(order);
        }
        self.dirty = true;
    }

    /// Start a torrent: the session adds or resumes it.
    fn start_torrent(&mut self, id: u64) {
        let auto_share = self.settings.torrent_keep_sharing;
        let known = self.session_hashes();
        let limit = self.settings.speed_limit();
        let (host, rt) = (self.torrent_host.clone(), self.rt.clone());
        let Some(item) = self.item(id) else { return };
        // An explicit Start on a completed download means seed it, even when automatic
        // keep sharing is off. It remains in the session until Stop or a sharing limit.
        let share = auto_share
            || item
                .size
                .is_some_and(|size| size > 0 && item.downloaded >= size);
        // Its own remembered limit first, as a file download's (#39).
        let limit = item.own_limit.or(limit);
        let Some(spec) = item.torrent.clone() else {
            return;
        };
        let run =
            crate::torrents::Run::start(&host, &rt, &spec, item.url.clone(), known, limit, share);
        item.note(if item.downloaded > 0 {
            // i18n: event log entry, past tense: the download resumed (just now)
            crate::i18n::t("Resumed")
        } else {
            // i18n: event log entry, past tense: the download started (just now)
            crate::i18n::t("Started")
        });
        item.live = Some(Live::new(model::Job::Torrent(run), item.downloaded));
        item.status = Status::Downloading;
        item.error = None;
        item.last_try = Some(model::now_stamp());
        self.dirty = true;
        // Started again by hand: it is shared as any other (Stop sharing is undone, plan 13b).
        self.settings.torrent_unshared.retain(|h| *h != spec.hash);
    }

    /// A torrent action (#39) on download `id`, in the background; what it did goes in the
    /// download's event log (`torrent_outcomes`). One at a time per torrent.
    /// RSS (#39), every 2 s: what fetches and look-ups sent back (new articles through the
    /// rules, the torrents they took added), then the feeds that are due fetched.
    fn rss_tick(&mut self) {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as i64);
        let events = std::mem::take(&mut *self.rss_events.lock().unwrap());
        let mut save = false;
        for ev in events {
            match ev {
                RssEvent::Fetched(id, res) => {
                    self.rss_busy.remove(&id);
                    save = true;
                    match res {
                        Ok(parsed) => {
                            for (rule, article) in self.rss.fetched(id, parsed, now) {
                                self.rss_look_up(rule, id, article);
                            }
                        }
                        Err(e) => {
                            tracing::warn!("rss: feed {id}: {e}");
                            self.rss.failed(id, e, now);
                        }
                    }
                }
                RssEvent::Looked {
                    rule,
                    feed,
                    title,
                    res,
                } => self.rss_add(rule, feed, &title, res),
            }
        }
        for id in self.rss.due(now) {
            self.rss_fetch(id);
        }
        if save {
            self.save_rss();
        }
        if let Some(Err(e)) = self.rss_saver.outcome() {
            tracing::warn!("rss: not saved: {e}");
        }
    }

    /// On the RSS saver's thread; how it went is logged at the next tick (`rss_tick`).
    fn save_rss(&self) {
        let Some(path) = crate::rss::Store::path() else {
            return;
        };
        match self.rss.encode() {
            Ok(json) => self.rss_saver.queue(path, json),
            Err(e) => tracing::warn!("rss: {} not saved: {e}", path.display()),
        }
    }

    /// Fetch feed `id` in the background (once at a time), with MDM's own connection settings.
    fn rss_fetch(&mut self, id: u64) {
        let Some(feed) = self.rss.feeds.iter().find(|f| f.id == id) else {
            return;
        };
        if !self.rss_busy.insert(id) {
            return;
        }
        let url = feed.url.clone();
        let out = self.rss_events.clone();
        self.rt.spawn(async move {
            let res = match url::Url::parse(&url) {
                Ok(url) => {
                    let remote = crate::torrents::Remote {
                        url,
                        parts: crate::app::RequestParts {
                            headers: Default::default(),
                            opts: crate::settings::own_net(),
                        },
                    };
                    match crate::torrents::fetch_small(remote, crate::rss::MAX_FEED).await {
                        Ok(Some(bytes)) => crate::rss::parse(&String::from_utf8_lossy(&bytes)),
                        // i18n: RSS: a feed bigger than MDM reads (5 MB)
                        Ok(None) => Err(crate::i18n::t("larger than a feed can be").to_owned()),
                        Err(e) => Err(e),
                    }
                }
                Err(e) => Err(e.to_string()),
            };
            out.lock().unwrap().push(RssEvent::Fetched(id, res));
        });
    }

    /// A rule took an article: what its torrent holds is looked up (a magnet asks the swarm, a
    /// .torrent's address is fetched), then `rss_add` adds it.
    fn rss_look_up(&mut self, rule: u64, feed: u64, article: crate::rss::Article) {
        let (host, known, out) = (
            self.torrent_host.clone(),
            self.session_hashes(),
            self.rss_events.clone(),
        );
        self.rt.spawn(async move {
            let res = async {
                let src = match mdm_torrent::Source::magnet(&article.torrent) {
                    Some(m) => m,
                    None => {
                        let url =
                            url::Url::parse(article.torrent.trim()).map_err(|e| e.to_string())?;
                        let remote = crate::torrents::Remote {
                            url,
                            parts: crate::app::RequestParts {
                                headers: Default::default(),
                                opts: crate::settings::own_net(),
                            },
                        };
                        mdm_torrent::Source::File(crate::torrents::fetch_torrent(remote).await?)
                    }
                };
                let t = host.session(known).await?;
                t.metadata(&src, std::time::Duration::from_secs(180), None)
                    .await
                    .map_err(|e| crate::errors::torrent(&e))
            }
            .await;
            out.lock().unwrap().push(RssEvent::Looked {
                rule,
                feed,
                title: article.title,
                res,
            });
        });
    }

    /// Add what a rule took, as Add torrent's Download Now (or Later) would: every file, to the
    /// rule's folder (else the Torrents category's). Not when the list has it, or files of its
    /// names are already in the folder (#40: nothing is written into them unasked).
    fn rss_add(
        &mut self,
        rule: u64,
        feed: u64,
        title: &str,
        res: Result<mdm_torrent::Meta, String>,
    ) {
        let Some(r) = self.rss.rules.iter().find(|r| r.id == rule).cloned() else {
            return;
        };
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as i64);
        let title_i = crate::i18n::isolate(title);
        let meta = match res {
            Ok(m) => m,
            Err(e) => {
                tracing::warn!("rss: rule {:?}: {title}: {e}", r.name);
                self.rss.note(
                    now,
                    crate::i18n::fmt(
                        // i18n: RSS feeds window, under the rules: a rule's article could not be added, with why
                        crate::i18n::t("{title}: not added: {error}"),
                        &[("title", &title_i), ("error", &e)],
                    ),
                );
                self.save_rss();
                return;
            }
        };
        if self.torrent_hashes().contains(&meta.info_hash) {
            self.rss.note(
                now,
                crate::i18n::fmt(
                    // i18n: RSS feeds window, under the rules: a rule's article is a torrent the list already has
                    crate::i18n::t("{title}: already in the list"),
                    &[("title", &title_i)],
                ),
            );
            self.save_rss();
            return;
        }
        let dir = if r.folder.trim().is_empty() {
            self.settings
                .category_dir(Category::Torrents, &self.downloads)
        } else {
            PathBuf::from(r.folder.trim())
        };
        if !meta.existing_in(&dir).is_empty() {
            tracing::warn!(
                "rss: rule {:?}: {title}: its files are already in {}",
                r.name,
                dir.display()
            );
            self.rss.note(
                now,
                crate::i18n::fmt(
                    // i18n: RSS feeds window, under the rules: not added, because files of its names are already in the folder (MDM never writes into them unasked)
                    crate::i18n::t(
                        "{title}: not added: files of its names are already in {folder}",
                    ),
                    &[
                        ("title", &title_i),
                        ("folder", &crate::i18n::ltr(&dir.display().to_string())),
                    ],
                ),
            );
            self.save_rss();
            return;
        }
        let hash = meta.info_hash.clone();
        let from_magnet = false;
        self.add_torrent(crate::torrentdlg::TorrentAdd {
            meta,
            dir,
            files: None,
            category: Category::Torrents,
            start_now: !r.later,
            from_magnet,
            // RSS rules download as torrents usually do: the rarest pieces first.
            in_order: false,
            queue: None,
            // Added by a rule, with no one asking: the list stays as it is.
            quiet: true,
        });
        let feed = self
            .rss
            .feeds
            .iter()
            .find(|f| f.id == feed)
            .map(|f| f.name().to_owned())
            .unwrap_or_default();
        self.rss.note(
            now,
            crate::i18n::fmt(
                // i18n: RSS feeds window, under the rules: {title} was added by the rule {rule}
                crate::i18n::t("{title}: added by {rule}"),
                &[
                    ("title", &title_i),
                    ("rule", &crate::i18n::isolate(&r.name)),
                ],
            ),
        );
        self.save_rss();
        if let Some(item) = self
            .items
            .iter_mut()
            .find(|i| i.torrent.as_ref().is_some_and(|t| t.hash == hash))
        {
            item.note(crate::i18n::fmt(
                // i18n: event log entry: an RSS download rule added this torrent; {rule} is the rule's name, {feed} the feed's
                crate::i18n::t("Added by the RSS rule {rule} from {feed}"),
                &[
                    ("rule", &crate::i18n::isolate(&r.name)),
                    ("feed", &crate::i18n::isolate(&feed)),
                ],
            ));
        }
    }

    /// Stop sharing (false) or Start sharing (true) one finished torrent (plan 13b): kept for it
    /// in the settings, so "Keep sharing" (`set_sharing`) leaves it alone across restarts too.
    fn set_torrent_sharing(&mut self, id: u64, on: bool) {
        let Some(spec) = self
            .items
            .iter()
            .find(|i| i.id == id && i.status == Status::Complete)
            .and_then(|i| i.torrent.clone())
        else {
            return;
        };
        self.settings.torrent_unshared.retain(|h| *h != spec.hash);
        if !on {
            self.settings.torrent_unshared.push(spec.hash.clone());
        }
        self.dirty = true;
        // Off it leaves the session; on it is shared again (a stop by hand is lifted first).
        self.torrent_host.set_sharing(
            &self.rt,
            self.session_hashes(),
            vec![spec],
            on,
            &self.settings.torrent_unshared,
        );
    }

    fn torrent_act(&mut self, id: u64, act: crate::torrents::Act) {
        let known = self.session_hashes();
        let Some(spec) = self
            .items
            .iter()
            .find(|i| i.id == id)
            .and_then(|i| i.torrent.clone())
        else {
            return;
        };
        if self.torrent_host.busy(&spec.hash) {
            return;
        }
        self.torrent_host.act(&self.rt, known, &spec, act);
    }

    /// Files ticked or unticked in a torrent's Files tab (#39): the torrent downloads `files`
    /// from now on (`all`: every one), `size` together. Kept with it (`TorrentSpec::files`); the
    /// session changes now. One that isn't running in the list and gains files is held paused
    /// (Resume fetches them): nothing downloads out of sight.
    fn choose_files(&mut self, id: u64, files: Vec<usize>, all: bool, size: u64) {
        let Some(item) = self.item(id) else { return };
        let live = item.live.is_some();
        let Some(spec) = item.torrent.as_mut() else {
            return;
        };
        let before: Option<Vec<usize>> = spec.files.clone();
        let gains = match &before {
            None => false,
            Some(had) => files.iter().any(|f| !had.contains(f)),
        };
        spec.files = if all { None } else { Some(files.clone()) };
        if spec.files == before {
            return;
        }
        item.size = Some(size);
        let n = files.len() as u64;
        // i18n: event log entry: the files ticked in a torrent's Files tab changed; {n} of them are ticked now
        let note = crate::i18n::tn(
            n,
            "{n} file chosen to download",
            "{n} files chosen to download",
        );
        item.note(note);
        self.dirty = true;
        self.torrent_act(
            id,
            crate::torrents::Act::Choose {
                files,
                pause: !live && gains,
            },
        );
    }

    /// The torrent actions done since the last tick, in their downloads' event logs; after a
    /// Recheck or a change of files, the list's numbers follow the session (`torrent_resync`).
    fn torrent_outcomes(&mut self) {
        use crate::torrents::{Act, Done};
        for o in self.torrent_host.take_outcomes() {
            let Some(item) = self
                .items
                .iter_mut()
                .find(|i| i.torrent.as_ref().is_some_and(|t| t.hash == o.hash))
            else {
                continue;
            };
            let note = match (&o.act, o.res) {
                (_, Ok(Done::Rechecking)) => {
                    self.torrent_resync.insert(o.hash.clone(), true);
                    // i18n: event log entry: a torrent's files are being read and checked again (Recheck)
                    crate::i18n::t("Checking every piece again").to_owned()
                }
                (_, Ok(Done::Reannounced)) => {
                    // i18n: event log entry: the torrent's trackers were asked for peers again (Reannounce)
                    crate::i18n::t("Asked the trackers for peers again").to_owned()
                }
                (_, Ok(Done::TrackersAdded(0))) => {
                    // i18n: event log entry: Add trackers changed nothing, the torrent had them all
                    crate::i18n::t("No tracker added: it has them already").to_owned()
                }
                (_, Ok(Done::TrackersAdded(n))) => {
                    // i18n: event log entry: trackers were added to the torrent
                    crate::i18n::tn(n as u64, "{n} tracker added", "{n} trackers added")
                }
                (_, Ok(Done::Chosen)) => {
                    self.torrent_resync.insert(o.hash.clone(), false);
                    continue;
                }
                (act, Err(e)) => crate::i18n::fmt(
                    match act {
                        // i18n: event log entry: Recheck failed, with the reason
                        Act::Recheck => crate::i18n::t("The files could not be checked: {error}"),
                        // i18n: event log entry: Ask trackers again failed, with the reason
                        Act::Reannounce => {
                            crate::i18n::t("The trackers could not be asked again: {error}")
                        }
                        // i18n: event log entry: Add trackers failed, with the reason
                        Act::AddTrackers(_) => {
                            crate::i18n::t("The trackers could not be added: {error}")
                        }
                        // i18n: event log entry: the files chosen in the Files tab could not be applied, with the reason
                        Act::Choose { .. } => {
                            crate::i18n::t("The files could not be chosen: {error}")
                        }
                    },
                    &[("error", &e)],
                ),
            };
            item.note(note);
            self.dirty = true;
        }
    }

    /// Batch download → OK: every address goes to the main download queue (IDM's default; its
    /// queue selection panel is not built yet).
    fn add_batch(&mut self, added: crate::batch::Added) {
        self.add_many(
            added.urls,
            added.login,
            crate::i18n::mark("by batch download"),
            false,
            self.settings.queue_panel_batch,
        );
    }

    /// Addresses added at once, without Download File Info (Batch download, Add's Later and
    /// "Ask where to save each one" off): each in its category's folder under the address's
    /// name, then started (`start`) or put in a queue, the queue selection panel shown if
    /// `panel` (Batch download's own setting, or Download Later's for Add's Later).
    fn add_many(
        &mut self,
        urls: Vec<url::Url>,
        login: Option<(String, String)>,
        source: &'static str,
        start: bool,
        panel: bool,
    ) {
        let mut ids = Vec::new();
        for url in urls {
            let name = mdm_engine::naming::file_name(None, &url);
            let category = Category::of(&name);
            let dir = self.settings.category_dir(category, &self.downloads);
            // Numbered on as it starts if the name is taken then (#743): no disk here
            // (upstream issue 1232).
            let dest = mdm_engine::naming::guess(&dir, &name);
            let id = self.push_item(
                url,
                dest,
                category,
                String::new(),
                None,
                login.clone(),
                Default::default(),
                source,
            );
            self.name_guessed(id, true);
            self.number_at_start(id);
            ids.push(id);
        }
        if start {
            let one = ids.len() == 1;
            for id in ids {
                self.start(id, if one { Show::New } else { Show::None });
                // One alone is shown as any new download; several start quietly.
                if one {
                    self.reveal(id);
                }
            }
        } else {
            self.queue_later(ids, panel);
        }
        self.dirty = true;
    }

    /// The automation API's answer (a JSON line, shaped by `ipc::api`): `api` turns it on or
    /// off; `query: "list"` gives every download and the total speed, `action` acts on
    /// downloads ([`App::act`]) — only while it is on.
    ///
    /// A paired device's command (the remote control, #141) is answered while Options → Remote
    /// is on, whatever the automation API's switch: it may list, add and act, nothing else.
    fn answer(&mut self, cmd: &ipc::Command) -> String {
        use ipc::api::{ApiAnswer, DownloadInfo, ErrorAnswer, ListAnswer, line};
        // The browser's quality menu (its native host asks): whatever the automation API's
        // switch, and never for a paired device.
        if !cmd.remote
            && (cmd.video_lookup.is_some() || cmd.video_poll.is_some() || cmd.video_pick.is_some())
        {
            return line(&self.quality_menu(cmd));
        }
        if cmd.pair && !cmd.remote {
            return self.pair_answer();
        }
        if cmd.remote {
            if !self.settings.remote_on {
                return line(&ErrorAnswer {
                    error: "the remote control is off".into(),
                    code: Some("remote-off".into()),
                });
            }
            if cmd.url.is_some() || cmd.torrent_file.is_some() {
                return self.remote_add(cmd.clone());
            }
        } else if let Some(on) = cmd.api {
            self.settings.automation_api = on;
            self.dirty = true;
            return line(&ApiAnswer { api: on });
        } else if !self.settings.automation_api {
            return line(&ErrorAnswer {
                error: "the automation API is off (grabbit-cli api on)".into(),
                code: Some(ipc::api::API_OFF.into()),
            });
        }
        if let Some(action @ ("start_queue" | "stop_queue")) = cmd.action.as_deref() {
            let at = cmd
                .queue
                .as_deref()
                .and_then(|n| self.queues.iter().position(|q| q.name == n));
            let Some(q) = at else {
                return line(&ErrorAnswer {
                    error: "no such queue".into(),
                    code: Some("unknown-queue".into()),
                });
            };
            if action == "start_queue" {
                self.start_queue(q);
            } else {
                self.stop_queue(q);
            }
            self.dirty = true;
            return line(&ipc::api::ActAnswer::default());
        }
        if let Some(action) = cmd.action.as_deref() {
            return match self.act(action, &cmd.ids) {
                Ok(done) => line(&done),
                Err(e) => line(&e),
            };
        }
        match cmd.query.as_deref() {
            Some("list") => {
                let downloads = self
                    .items
                    .iter()
                    .map(|i| DownloadInfo {
                        id: i.id,
                        file: i.file_name.clone(),
                        // A paired device sees no folder of the computer's, nor a password in
                        // an address.
                        url: if cmd.remote {
                            let mut u = i.url.clone();
                            let _ = u.set_password(None);
                            u.to_string()
                        } else {
                            i.url.to_string()
                        },
                        path: if cmd.remote {
                            String::new()
                        } else {
                            i.dest.to_string_lossy().into_owned()
                        },
                        status: format!("{:?}", i.status),
                        size: i.size,
                        downloaded: i.downloaded,
                        speed: if i.live.is_some() { i.rate() as u64 } else { 0 },
                        added: i.added.clone(),
                        category: i.category.key().into_owned(),
                        error: i.error.clone().filter(|_| i.status == Status::Error),
                    })
                    .collect();
                let speed: f64 = self
                    .items
                    .iter()
                    .filter(|i| i.live.is_some())
                    .map(|i| i.rate())
                    .sum();
                let queues = self
                    .queues
                    .iter()
                    .map(|q| ipc::api::QueueInfo {
                        name: q.name.clone(),
                        running: q.running,
                        ids: q.items.clone(),
                    })
                    .collect();
                let categories = Category::all()
                    .into_iter()
                    .map(|c| ipc::api::CategoryInfo {
                        key: c.key().into_owned(),
                        name: c.label().into_owned(),
                    })
                    .collect();
                line(&ListAnswer {
                    downloads,
                    speed: speed as u64,
                    queues,
                    categories,
                    free: self.free_space(),
                })
            }
            other => line(&ErrorAnswer {
                error: format!("unknown query {other:?}"),
                code: None,
            }),
        }
    }

    /// `{"pair": true}` (`grabbit-cli pair`, #157): a new pairing code, the
    /// page's addresses and a QR code for a terminal; an error while the remote control is off
    /// or not listening.
    pub fn pair_answer(&mut self) -> String {
        use ipc::api::{ErrorAnswer, PairAnswer, line};
        let mut urls = self.remote.as_ref().map(|r| r.urls()).unwrap_or_default();
        // A container knows only its own address: the one people open, when given.
        if let Some(public) = crate::remote::public_url()
            && !urls.is_empty()
        {
            urls.insert(0, public);
        }
        let (Some(remote), Some(first)) = (&self.remote, urls.first()) else {
            return line(&ErrorAnswer {
                error: "the remote control isn't listening (Options → Remote)".into(),
                code: Some("remote-off".into()),
            });
        };
        let code = remote.start_pairing();
        line(&PairAnswer {
            qr: crate::remote::qr_text(&format!("{first}#pair={code}")),
            code,
            minutes: (mdm_remote::pairing::VALID.as_secs() / 60) as u32,
            urls,
        })
    }

    /// Free space where downloads go (General's folder), looked up off this thread at most every
    /// 10 s (a network share can be slow to answer).
    fn free_space(&mut self) -> Option<u64> {
        let (checked, free) = *self.free_space.lock().unwrap();
        if checked.is_none_or(|t| t.elapsed() >= Duration::from_secs(10)) {
            self.free_space.lock().unwrap().0 = Some(Instant::now());
            let dir = self
                .settings
                .category_dir(Category::General, &self.downloads);
            let slot = self.free_space.clone();
            self.rt.spawn_blocking(move || {
                // The folder may not exist yet: its nearest existing parent's volume.
                let at = dir
                    .ancestors()
                    .find(|d| d.is_dir())
                    .map(std::path::Path::to_owned);
                let free = at
                    .and_then(|d| mdm_engine::disk::volume_of(&d))
                    .map(|v| v.free);
                slot.lock().unwrap().1 = free;
            });
        }
        free
    }

    /// A download a paired device sent (#141): an address added as a silent command line's is,
    /// or a magnet link or .torrent file as Add torrent's Download Now with every file, in the
    /// category and queue it chose (by file type, and started now, when it chose none). No
    /// window opens. Answered with its id, or `pending` while a torrent's files are looked up.
    fn remote_add(&mut self, mut cmd: ipc::Command) -> String {
        use ipc::api::{AddAnswer, ErrorAnswer, line};
        let fail = |code: &str, error: &str| {
            line(&ErrorAnswer {
                error: error.into(),
                code: Some(code.into()),
            })
        };
        let category = match cmd.category.as_deref() {
            None => None,
            Some(key) => match Category::all().into_iter().find(|c| c.key() == key) {
                Some(c) => Some(c),
                None => return fail("unknown-category", "no such category"),
            },
        };
        let queue = match cmd.queue.as_deref() {
            None => None,
            Some(name) => match self.queues.iter().position(|q| q.name == name) {
                Some(q) => Some(q),
                None => return fail("unknown-queue", "no such queue"),
            },
        };
        // Later: in the queue chosen, else the main queue; else started now.
        let queue = cmd.later.then(|| queue.unwrap_or(0));
        let text = cmd.url.clone().unwrap_or_default();
        let torrent = match cmd.torrent_file.take() {
            Some(bytes) => Some((mdm_torrent::Source::File(bytes), false)),
            None => mdm_torrent::Source::magnet(text.trim()).map(|m| (m, true)),
        };
        if let Some((source, from_magnet)) = torrent {
            let slot: crate::remote::Slot = Default::default();
            let (out, host, known) = (
                slot.clone(),
                self.torrent_host.clone(),
                self.session_hashes(),
            );
            self.rt.spawn(async move {
                let res = match host.session(known).await {
                    Ok(t) => t
                        .metadata(&source, crate::torrentdlg::METADATA_WAIT, None)
                        .await
                        .map_err(|e| crate::errors::torrent(&e)),
                    Err(e) => Err(e),
                };
                *out.lock().unwrap() = Some(res);
            });
            self.remote_torrents.push(crate::remote::Lookup {
                slot,
                category,
                queue,
                from_magnet,
            });
            return line(&AddAnswer {
                id: None,
                pending: true,
            });
        }
        let Some(url) = url::Url::parse(text.trim())
            .ok()
            .filter(mdm_engine::supported)
        else {
            return fail("unsupported", "not an address Grabbit downloads");
        };
        // Already in the list: no one at the computer to ask, so Options' choice, with "ask"
        // taken as "add it again" (under a numbered name).
        if let Some(dup) = self.items.iter().find(|i| i.url == url).map(|i| i.id) {
            match self.settings.duplicate_action {
                2 => self.overwrite(dup),
                3 => {
                    return line(&AddAnswer {
                        id: Some(dup),
                        pending: false,
                    });
                }
                _ => {}
            }
        }
        let name = mdm_engine::naming::sanitize(&mdm_engine::naming::file_name(None, &url));
        let category = category.unwrap_or_else(|| Category::of(&name));
        let dir = self.settings.category_dir(category, &self.downloads);
        // Numbered on as it starts if the name is taken then (#743): no disk here (upstream
        // issue 1232).
        let dest = mdm_engine::naming::guess(&dir, &name);
        cmd.remote = false;
        let id = self.push_item(
            url,
            dest,
            category,
            String::new(),
            None,
            None,
            cmd,
            // i18n: where a download came from (its Properties): a phone or computer paired in Options → Remote
            crate::i18n::mark("from a paired device"),
        );
        self.name_guessed(id, true);
        self.number_at_start(id);
        match queue {
            Some(q) => self.queues[q].items.push(id),
            None => self.start(id, Show::None),
        }
        self.dirty = true;
        line(&AddAnswer {
            id: Some(id),
            pending: false,
        })
    }

    /// The torrents a paired device sent whose files are known now: added with every file
    /// (into the category's folder), as an RSS rule adds one; never over files already there.
    fn poll_remote_torrents(&mut self) {
        let mut ready = Vec::new();
        self.remote_torrents
            .retain(|l| match l.slot.lock().unwrap().take() {
                Some(res) => {
                    ready.push((res, l.category, l.queue, l.from_magnet));
                    false
                }
                None => true,
            });
        for (res, category, queue, from_magnet) in ready {
            let meta = match res {
                Ok(meta) => meta,
                Err(e) => {
                    tracing::warn!("remote control: a torrent could not be read: {e}");
                    continue;
                }
            };
            if self.torrent_hashes().contains(&meta.info_hash) {
                continue;
            }
            let category = category.unwrap_or_else(|| crate::torrentdlg::category_of(&meta));
            let dir = crate::model::category_folder(
                category,
                &self.downloads,
                &self.settings.category_dirs,
            );
            if !meta.existing_in(&dir).is_empty() {
                tracing::warn!(
                    "remote control: {}: its files are already in {}",
                    meta.name,
                    dir.display()
                );
                continue;
            }
            self.add_torrent(crate::torrentdlg::TorrentAdd {
                meta,
                dir,
                files: None,
                category,
                start_now: queue.is_none(),
                from_magnet,
                in_order: false,
                queue,
                quiet: true,
            });
        }
    }

    /// The automation API's actions on downloads by id: pause one running, start one stopped,
    /// queued or failed (or a finished gallery), remove one (its file kept) or delete it with its file; one that runs
    /// is paused first by the caller.
    fn act(
        &mut self,
        action: &str,
        ids: &[u64],
    ) -> Result<ipc::api::ActAnswer, ipc::api::ErrorAnswer> {
        if !matches!(action, "pause" | "start" | "remove" | "delete") {
            return Err(ipc::api::ErrorAnswer {
                error: format!("unknown action {action:?}"),
                code: None,
            });
        }
        let mut answer = ipc::api::ActAnswer::default();
        // The deleted ones' files, together beside the window (upstream issue 1170).
        let mut doomed = Vec::new();
        for &id in ids {
            let Some(item) = self.item(id) else {
                answer.skipped.push(ipc::api::Skipped {
                    id,
                    why: "no such download".into(),
                });
                continue;
            };
            let running = item.live.is_some();
            // As Resume: a finished gallery may start again (#58).
            let startable = running || item.can_start();
            let why = match action {
                "pause" if !running => Some("not running"),
                "pause" => {
                    self.stop_by_hand(id);
                    None
                }
                "start" if running => Some("already running"),
                "start" if !startable => Some("complete"),
                "start" => {
                    self.start(id, Show::None);
                    None
                }
                _ if running => Some("running: pause it first"),
                _ => {
                    doomed.extend(self.take_off_list(id, action == "delete"));
                    None
                }
            };
            match why {
                Some(why) => answer.skipped.push(ipc::api::Skipped {
                    id,
                    why: why.into(),
                }),
                None => answer.done.push(id),
            }
        }
        self.deleter.delete(doomed);
        Ok(answer)
    }

    /// A fresh Options draft of the settings as they are now, on page `page`.
    fn options_draft(&self, page: usize) -> crate::options::OptionsDialog {
        crate::options::OptionsDialog::new(
            &self.settings,
            &self.downloads,
            self.host_limits.learned(),
        )
        .with_remote(self.remote.clone())
        .on_page(page)
    }

    /// Options' draft dropped (Discard, Back's Yes, another `/show`): what it did live is
    /// undone, as the Options window's Cancel did: categories it added, changed or restored are
    /// published as they are again, and the remote control listens as before Pair a device...
    /// moved it.
    fn discard_options(&self) {
        self.settings.publish_categories();
        if let Some(r) = &self.remote {
            r.apply(crate::remote::config(&self.settings));
        }
    }

    /// Options' page closed, its changes dropped; the downloads show again.
    fn close_settings_page(&mut self) {
        if let Some(p) = self.settings_page.take() {
            // Pair a device... goes with the page (another `/show`): its code no longer pairs.
            if p.options.pairing()
                && let Some(r) = &self.remote
            {
                r.stop_pairing();
            }
            self.discard_options();
        }
    }

    /// What Options' page asked for (plan 11a, D2): Save merges what the page changed into the
    /// settings and applies it, Discard drops it; either way the page stays, on a fresh draft
    /// of the same page. Close goes back to the downloads.
    fn settings_page_event(&mut self, ev: crate::settingspage::PageEvent) {
        use crate::settingspage::PageEvent;
        let Some(p) = &mut self.settings_page else {
            return;
        };
        let page = p.page();
        let saved = ev == PageEvent::Save;
        match ev {
            PageEvent::Save => {
                // The Scheduler's draft first (11b1), then only what Options' pages changed:
                // Download limits, in both, keep the Scheduler's unless Options changed them.
                let mut actions = Vec::new();
                if let Some(s) = &mut p.scheduler {
                    s.save(&self.queues, &mut actions);
                }
                for a in actions {
                    self.scheduler_action(a);
                }
                // Then the Speed Limiter's and Torrents' drafts, each only if changed (as OK
                // set them), before Options' (11b2).
                let Some(p) = &self.settings_page else {
                    return;
                };
                let speed = p.speed.as_ref().filter(|s| s.dirty()).map(|s| s.choice());
                let torrents = p
                    .torrents
                    .as_ref()
                    .filter(|t| t.dirty())
                    .map(|t| t.choice());
                if let Some(c) = speed {
                    self.apply_speed(c);
                }
                if let Some(c) = torrents {
                    self.apply_torrent_settings(c);
                }
                let Some(p) = &self.settings_page else {
                    return;
                };
                let new =
                    Settings::merge_changes(&self.settings, &p.options.from, &p.options.result());
                self.apply_options(new);
            }
            PageEvent::Discard => self.discard_options(),
            PageEvent::Close => {
                self.close_settings_page();
                return;
            }
        }
        let fresh = self.options_draft(page);
        let downloads = self.downloads.clone();
        if let Some(p) = &mut self.settings_page {
            p.options = fresh.keep_view(&p.options, saved, &downloads);
            // A fresh draft of the Scheduler, the Speed Limiter and Torrents too, once visited.
            if let Some(old) = &p.scheduler {
                p.scheduler = Some(
                    crate::scheduler::Scheduler::new(&self.queues, &self.settings).keep_view(old),
                );
            }
            if p.speed.is_some() {
                p.speed = Some(dialogs::SpeedSettings::new(&self.settings));
            }
            if p.torrents.is_some() {
                p.torrents = Some(crate::torrentdlg::TorrentSettings::new(&self.settings));
            }
        }
    }

    /// Options → Save: keep the new settings and act on what changed.
    fn apply_options(&mut self, new: Settings) {
        new.publish_categories();
        // Portable mode writes nothing outside its folder (the option is off there).
        if new.launch_on_startup != self.settings.launch_on_startup
            && mdm_ipc::portable_dir().is_none()
        {
            crate::win32::set_run_at_startup(new.launch_on_startup);
        }
        self.settings = new;
        crate::regional::set(&self.settings.regional);
        crate::webmark::set(self.settings.mark_downloads);
        // Options → Remote: listening started, stopped or moved.
        if let Some(r) = &self.remote {
            r.apply(crate::remote::config(&self.settings));
        }
        if self.settings.proxy_mode == 2 {
            crate::pacfetch::refresh(&self.settings.proxy_script, &self.rt);
        }
        self.apply_speed_limit();
        self.dirty = true;
    }

    /// Options → Sounds: play the sound for event `i` (complete, failed, queue started,
    /// queue stopped/finished) when it is on.
    fn sound(&self, i: usize) {
        if let Some((true, file)) = self.settings.sounds.get(i)
            && !file.is_empty()
        {
            crate::options::play_sound(file);
        }
    }

    /// Speed Limiter settings' Save (plan 11b2; its window's OK until then).
    fn apply_speed(&mut self, c: dialogs::SpeedChoice) {
        self.settings.speed_limit_kb = c.kb;
        self.settings.limiter_on_startup = c.on_startup;
        self.settings.global_limit_on = c.global_on;
        self.settings.global_limit_kb = c.global_kb;
        self.settings.global_only_active = c.only_active;
        self.apply_speed_limit();
        self.dirty = true;
    }

    /// Torrent settings' Save (plan 11b2; its window's OK until then).
    fn apply_torrent_settings(&mut self, c: crate::torrentdlg::TorrentChoice) {
        let crate::torrentdlg::TorrentChoice {
            share,
            assoc,
            net,
            upload,
            seeding,
        } = c;
        // The network: the next torrent session takes it (torrent_tick).
        net.apply(&mut self.settings);
        // The upload limit: at once (torrent_tick sets it on the session).
        (
            self.settings.torrent_upload_on,
            self.settings.torrent_upload_kb,
        ) = upload;
        // Seeding limits: the tick stops those over them; raised, the finished torrents now
        // under them are shared again (when sharing stays on).
        let s = &mut self.settings;
        let before = s.sharing_limits();
        s.torrent_stop_ratio_on = seeding.ratio_on;
        s.torrent_stop_ratio = seeding.ratio;
        s.torrent_stop_minutes_on = seeding.minutes_on;
        s.torrent_stop_minutes = seeding.minutes;
        if share
            && share == self.settings.torrent_keep_sharing
            && before != self.settings.sharing_limits()
        {
            self.torrent_host.set_sharing(
                &self.rt,
                self.session_hashes(),
                self.complete_torrents(),
                true,
                &self.settings.torrent_unshared,
            );
        }
        if share != self.settings.torrent_keep_sharing {
            self.settings.torrent_keep_sharing = share;
            self.torrent_host.set_sharing(
                &self.rt,
                self.session_hashes(),
                self.complete_torrents(),
                share,
                &self.settings.torrent_unshared,
            );
        }
        if Some(assoc) != self.settings.torrent_associations {
            self.settings.torrent_associations = Some(assoc);
            // Not from an instance off the screens (a test's), as at start.
            if !crate::offscreen() {
                crate::win32::set_torrent_handlers(assoc);
            }
            // A choice recorded in Windows' Default apps for another program stays first, and
            // only the user can change it (upstream issue 1091): Grabbit says so and opens its
            // page there.
            if assoc {
                self.tell_torrent_defaults();
            }
        }
        self.dirty = true;
    }

    /// Options' page on a moved window's section (plan 11b2), opened if need be; not while
    /// a small dialog of the page waits for an answer (it stays where it is).
    fn open_section(&mut self, page: usize, ctx: &egui::Context) {
        self.run(Cmd::Options, None, ctx);
        if let Some(p) = &mut self.settings_page
            && !p.modal()
        {
            p.show_section(page);
        }
    }

    /// Apply what the Scheduler asks for.
    fn scheduler_action(&mut self, a: crate::scheduler::Action) {
        use crate::scheduler::Action;
        let index = |queues: &[Queue], name: &str| queues.iter().position(|q| q.name == name);
        match a {
            Action::Apply { queues, limits } => {
                // A running queue the Scheduler deleted stops first (its downloads stay).
                for q in 0..self.queues.len() {
                    if self.queues[q].running
                        && !queues.iter().any(|n| n.name == self.queues[q].name)
                    {
                        self.stop_queue(q);
                    }
                }
                // Running state belongs to the app, not the draft.
                let running: Vec<String> = self
                    .queues
                    .iter()
                    .filter(|q| q.running)
                    .map(|q| q.name.clone())
                    .collect();
                self.queues = queues;
                for q in &mut self.queues {
                    q.running = running.contains(&q.name);
                }
                self.settings.limits_on = limits.on;
                self.settings.limits_mb = limits.mb;
                self.settings.limits_hours = limits.hours;
                self.settings.limits_warn = limits.warn;
                self.dirty = true;
            }
            Action::Start(name) => {
                if let Some(q) = index(&self.queues, &name) {
                    self.start_queue(q);
                }
            }
            Action::Stop(name) => {
                if let Some(q) = index(&self.queues, &name) {
                    self.stop_queue(q);
                }
            }
        }
    }

    fn start_queue(&mut self, q: usize) {
        if !self.queues[q].running {
            self.sound(2);
        }
        self.queues[q].running = true;
        for id in &self.queues[q].items {
            self.stopped_by_hand.remove(id);
        }
        self.tick_queues();
    }

    fn stop_queue(&mut self, q: usize) {
        self.queues[q].running = false;
        for id in self.queues[q].items.clone() {
            self.halt(id);
        }
    }

    /// How a queue sees one of its downloads.
    /// Every download's standing for the queues, by id.
    fn members(&self, now: Instant) -> std::collections::HashMap<u64, Member> {
        self.items
            .iter()
            .map(|i| (i.id, self.member_of(i, now)))
            .collect()
    }

    fn member_of(&self, i: &Item, now: Instant) -> Member {
        let id = i.id;
        // To be dropped, or to start over in another place, first (`finish_stopped`).
        if i.live.is_none() && self.after_stop.iter().any(|(a, _)| *a == id) {
            return Member::Held;
        }
        match i.status {
            Status::Stopped if self.stopped_by_hand.contains(&id) => Member::Held,
            // A live stream a stop began to save, whose saving failed (its recording left as it
            // was): stopped by the user, not failed; a retry would record over it.
            Status::Error if self.saved_by_hand.contains(&id) => Member::Held,
            Status::Queued | Status::Stopped => Member::Waiting,
            Status::Downloading => Member::Running,
            Status::Complete => Member::Complete,
            Status::Error => {
                let long_ago = now.checked_sub(queue::RETRY_DELAY).unwrap_or(now);
                let (at, tries) = self.failures.get(&id).copied().unwrap_or((long_ago, 0));
                Member::Failed { at, tries }
            }
        }
    }

    /// Scheduler times, then start what running queues allow (notes/ENGINE.md §5).
    fn tick_queues(&mut self) {
        use chrono::{Datelike, Timelike};
        // The local time with the offset the clock's thread keeps: asking Windows here held the
        // window for 8 s (#536). Until its first answer, schedules wait.
        let local = crate::clock::now_known();
        let now_s = local.map(|t| t.num_seconds_from_midnight());
        let prev = std::mem::replace(&mut self.clock, now_s).or(now_s);
        if let (Some(local), Some(now_s), Some(prev)) = (local, now_s, prev) {
            let today = local.date_naive();
            let weekday = today.weekday().num_days_from_sunday() as usize;
            let date = (today.year(), today.month(), today.day());
            for q in 0..self.queues.len() {
                let sch = self.queues[q].schedule.clone();
                if let Some(t) = sch.start_at
                    && sch.starts_on(date, weekday)
                    && queue::crossed(t, prev, now_s)
                {
                    self.queues[q].running = true;
                }
                if let Some(t) = sch.stop_at
                    && queue::crossed(t, prev, now_s)
                {
                    self.stop_queue(q);
                }
            }
        }
        let now = Instant::now();
        for q in 0..self.queues.len() {
            if !self.queues[q].running {
                continue;
            }
            // Each download's standing, looked up once (a linear search per queued id before).
            let members = self.members(now);
            let starts = queue::to_start(&self.queues[q], |id| member_in(&members, id), now);
            for id in starts {
                self.start(id, Show::None);
            }
            let members = self.members(now);
            if queue::finished(&self.queues[q], |id| member_in(&members, id)) {
                self.queues[q].running = false;
                self.queue_done(q);
            }
        }
        // The next wake follows the schedules (set again when they change). The computer is
        // kept awake while a queue that woke it runs (#142), and while anything downloads (#939):
        // its own idle sleep would stop them halfway.
        self.wake.sync(&self.queues);
        let downloading = self.items.iter().any(|i| i.status == Status::Downloading);
        let why = crate::wake::why_awake(&self.queues, downloading);
        self.wake.keep_awake(why);
    }

    /// Scheduler → Download limits: stop at the limit, go on when the window has room.
    fn check_limits(&mut self, now: Instant) {
        self.quota
            .record(now, self.items.iter().map(|i| (i.id, i.downloaded)));
        let s = &self.settings;
        let limit = u64::from(s.limits_mb.max(1)) << 20;
        let window = Duration::from_secs(u64::from(s.limits_hours.max(1)) * 3600);
        let change = if s.limits_on {
            self.quota.check(now, limit, window)
        } else if self.quota.blocked {
            self.quota.blocked = false;
            Some(false)
        } else {
            None
        };
        match change {
            Some(true) => {
                let running: Vec<u64> = self
                    .items
                    .iter()
                    .filter(|i| {
                        i.live.is_some() && !auto_stop_spares(AutoStop::Quota, i.live_state())
                    })
                    .map(|i| i.id)
                    .collect();
                for id in running {
                    self.stop(id);
                    self.quota.held.push(id);
                }
                for id in self.quota.held.clone() {
                    if let Some(item) = self.item(id) {
                        item.status = Status::Queued;
                    }
                }
                if self.settings.limits_warn {
                    let wait = self.quota.room_in(now, limit, window);
                    self.limit_notice = Some(dialogs::LimitNotice::new(
                        self.settings.limits_mb,
                        self.settings.limits_hours,
                        wait,
                    ));
                }
                self.dirty = true;
            }
            Some(false) => {
                for id in std::mem::take(&mut self.quota.held) {
                    if let Some(item) = self.item(id) {
                        item.status = Status::Stopped;
                    }
                    self.start(id, Show::None);
                }
                self.dirty = true;
            }
            None => {}
        }
    }

    /// A queue ran out of work: its "when done" actions (Scheduler).
    fn queue_done(&mut self, q: usize) {
        self.sound(3);
        let sch = self.queues[q].schedule.clone();
        if let Some(path) = &sch.open_when_done {
            crate::launch::open(path);
        }
        self.when_done(sch.when_done());
    }

    /// A queue's, or a download's (its details' When done), "when done":
    /// hang up, turn the computer off (a countdown first), or exit.
    fn when_done(&mut self, w: crate::queue::WhenDone) {
        // Ends dial-up (RAS) connections; nothing happens without one.
        if w.hang_up {
            crate::launch::spawn("rasdial", move || {
                let _ = std::process::Command::new("rasdial")
                    .arg("/disconnect")
                    .spawn();
            });
        }
        if w.turn_off.is_some() || w.exit {
            // After the notifications just shown ([`Self::after_notices`]); at once without one.
            self.after_notice.push(w);
            let ctx = self.ui_ctx.clone();
            self.after_notices(&ctx);
        }
    }

    /// The computer turned off (a countdown first), or Grabbit closed.
    fn leave(&mut self, w: crate::queue::WhenDone) {
        if let Some(mode) = w.turn_off {
            self.turn_off = Some(dialogs::TurnOffCountdown::new(mode, w.force));
            // Its window is drawn, and its time counted, with the main window hidden too.
            self.ask_ui_pass();
        } else if w.exit {
            tracing::info!("when done: exit");
            let ctx = self.ui_ctx.clone();
            self.quit(&ctx);
        }
    }

    /// Files dragged out of the details dock that the drop target moved (upstream issue 869):
    /// the download follows its file where the shell said it went, or remembers it went where
    /// MDM couldn't learn. Only while the download still points where the drag took the file
    /// from.
    fn poll_dragged_out(&mut self) {
        for (id, from, out) in dialogs::dragged_out() {
            let Some(item) = self.item(id).filter(|i| i.dest == from) else {
                continue;
            };
            match &out {
                dialogs::DraggedOut::Moved(to) => {
                    tracing::info!("drag out: download {id} moved with its file");
                    take_place(item, to.clone());
                    let folder = to.parent().unwrap_or(to).display().to_string();
                    item.note(crate::i18n::fmt(
                        crate::i18n::t("Dragged out of the details and moved to {folder}"),
                        &[("folder", &folder)],
                    ));
                }
                dialogs::DraggedOut::MovedAway => {
                    tracing::info!(
                        "drag out: download {id}'s file moved where Grabbit can't follow"
                    );
                    item.moved_away = true;
                    item.note(crate::i18n::t(
                        "Dragged out of the details and moved to a place Grabbit could not learn",
                    ));
                }
            }
            if let (Some(o), dialogs::DraggedOut::Moved(to)) = (self.opens.get_mut(&id), &out) {
                o.moved(&from, to);
            }
            self.look_main_file(id);
            self.dirty = true;
        }
    }

    /// Open a download (Enter, a double-click, Open): a finished one's file, or its folder
    /// without one; an unfinished one's dock, the keys on its command (plan 14's Keys).
    fn open_item(&mut self, id: u64) {
        let Some(i) = self.items.iter().find(|i| i.id == id) else {
            return;
        };
        if i.status == Status::Complete {
            // Its folder when it has no main file or its file is gone (the main-file cache);
            // until the look answers, Open (plan 14a).
            if views::MainFile::opens(self.main_files.get(&id)) {
                let main = self.opens.get(&id).and_then(|o| o.main.as_ref());
                crate::dialogs::open_download(main.unwrap_or(&i.dest), i.moved_away);
            } else {
                dialogs::show_download_in_folder(&i.dest, i.moved_away);
            }
            self.main_files.remove(&id);
            self.look_main_file(id);
        } else {
            self.open_dock(id);
            self.dock_now.focus = Some(progress::dock::Focus::Primary);
        }
    }

    /// `target`: the right-clicked download, if any. Stop, Resume, Remove and the queue
    /// commands act on every selected download (or the right-clicked one outside the
    /// selection); the others on one download.
    fn run(&mut self, cmd: Cmd, target: Option<u64>, ctx: &egui::Context) {
        // The log a crash report quotes: what was asked for (commands carry no addresses).
        tracing::info!("command {cmd:?}");
        let one_row = std::mem::take(&mut self.one_row);
        // A scene is only looked at: its rows aren't downloads, and the user's own ones, out of
        // sight, aren't to be stopped or deleted from it.
        if self.scene.is_some() && !cmd.only_looks() {
            return;
        }
        // A hover command acts on its own row only, also inside a selection (plan 14a).
        let many = if one_row {
            target.into_iter().collect()
        } else {
            self.targets(target)
        };
        let target = target.or(self.selection.one());
        let dest = target
            .and_then(|id| self.items.iter().find(|i| i.id == id))
            .map(|i| i.dest.clone());
        // Its file dragged out of the details dock to a place MDM couldn't learn (upstream
        // issue 869).
        let moved_away = target
            .and_then(|id| self.items.iter().find(|i| i.id == id))
            .is_some_and(|i| i.moved_away);
        match cmd {
            Cmd::AddUrl => {
                if self.add_url.is_none() {
                    let mut w = AddWindow::from_clipboard();
                    w.ask = self.settings.add_ask_where;
                    self.add_url = Some(w);
                }
            }
            Cmd::AddFromClipboard => self.clip_paste = crate::clipboard::Prefill::ask(),
            Cmd::Exit => self.quit(ctx),
            Cmd::Stop => {
                // A server that can't resume: asked first, at the Stop pressed. Stop anyway stops
                // them all, Keep downloading only the others.
                let running: Vec<&Item> = many
                    .iter()
                    .filter_map(|id| self.items.iter().find(|i| i.id == *id && i.live.is_some()))
                    .collect();
                let (ask, rest): (Vec<&Item>, Vec<&Item>) =
                    running.into_iter().partition(|i| views::cant_resume(i));
                let rest: Vec<u64> = rest.iter().map(|i| i.id).collect();
                if ask.is_empty() {
                    for id in rest {
                        self.stop_by_hand(id);
                    }
                } else {
                    let ask: Vec<u64> = ask.iter().map(|i| i.id).collect();
                    self.close_popovers();
                    self.popup = None;
                    self.open_menu = None;
                    self.confirm_stop = Some(self.stop_ask(ask, rest, many.len() > 1));
                }
            }
            Cmd::Remove => self.ask_delete(many, false),
            Cmd::RemoveWithFiles => self.ask_delete(many, true),
            Cmd::Resume => {
                for id in many {
                    if self.item(id).is_some_and(|i| i.can_start()) {
                        self.start(id, Show::Resume);
                    }
                }
            }
            Cmd::SetView(v) => {
                self.settings.saved_view = v;
                self.dirty = true;
            }
            Cmd::SetType(t) => {
                self.settings.type_filter = t;
                self.dirty = true;
            }
            Cmd::SortBy(c) => {
                self.settings.list_sort = self.sort_in_use().clicked(c);
                self.dirty = true;
            }
            Cmd::Density(d) => {
                self.settings.row_density = d;
                self.dirty = true;
            }
            Cmd::ToggleListColumn(slot) => {
                let c = &mut self.settings.list_columns;
                match slot {
                    list::RATE => c.rate = !c.rate,
                    list::LEFT => c.time_left = !c.time_left,
                    list::SIZE => c.size = !c.size,
                    list::ADDED => c.added = !c.added,
                    _ => {}
                }
                self.dirty = true;
            }
            Cmd::ToggleShowFinished => {
                self.settings.show_finished = !self.settings.show_finished;
                self.dirty = true;
            }
            Cmd::ShowEverything => {
                self.settings.saved_view = View::All;
                self.settings.type_filter = TypeFilter::All;
                self.dirty = true;
            }
            Cmd::OpenInBrowser => {
                if let Some(i) = target.and_then(|id| self.items.iter().find(|i| i.id == id)) {
                    crate::launch::open_page(i.url.as_str());
                }
            }
            Cmd::GetExtension => self.open_section(crate::options::EXTENSION_PAGE, ctx),
            Cmd::ClearSelection => self.selection.retain(&[]),
            Cmd::StopAll => self.stop_all(),
            Cmd::DeleteCompleted => self.delete_completed(),
            Cmd::StartQueue(q) => self.start_queue(q),
            Cmd::StopQueue(q) => self.stop_queue(q),

            Cmd::AddToQueue(q) | Cmd::MoveToQueue(q) => {
                // Add: the ones in no queue. Move: the ones in one, which they leave.
                let moving = matches!(cmd, Cmd::MoveToQueue(_));
                let many: Vec<u64> = many
                    .into_iter()
                    .filter(|id| self.queues.iter().any(|q| q.items.contains(id)) == moving)
                    .collect();
                let done: Vec<u64> = many
                    .iter()
                    .copied()
                    .filter(|id| {
                        self.items
                            .iter()
                            .any(|i| i.id == *id && i.status == Status::Complete)
                    })
                    .collect();
                for id in many {
                    // Finished files go only to synchronization queues.
                    if done.contains(&id) && !self.queues[q].sync {
                        continue;
                    }
                    for (k, other) in self.queues.iter_mut().enumerate() {
                        if k != q {
                            other.items.retain(|x| *x != id);
                        }
                    }
                    if !self.queues[q].items.contains(&id) {
                        self.queues[q].items.push(id);
                    }
                }
                self.dirty = true;
            }
            Cmd::RemoveFromQueue => {
                for id in many {
                    for q in &mut self.queues {
                        q.items.retain(|x| *x != id);
                    }
                }
                self.dirty = true;
            }

            Cmd::ToggleMode => {
                let (support, always) = crate::theme::toggled(crate::theme::dark());
                self.settings.dark_mode_support = support;
                self.settings.always_dark = always;
                self.theme_checked = None;
                self.dirty = true;
            }
            Cmd::TogglePasteBar => {
                self.settings.show_paste_bar = !self.settings.show_paste_bar;
                // Hidden, the paste field also gives up the keys. When it had them (or was
                // about to take them after Ctrl+V), the list takes them, as after Escape.
                if !self.settings.show_paste_bar {
                    let had = self.paste.focus_next
                        || ctx.memory(|m| m.has_focus(crate::panes::paste_field_id()));
                    self.paste.leave(ctx);
                    if had {
                        self.list_stop = crate::panes::Stop::List;
                        self.list.set_keys(true);
                    }
                }
                self.dirty = true;
            }
            Cmd::Theme(id) => {
                self.settings.theme = id.to_owned();
                crate::theme::select(id);
                // Live: egui's own visuals, the glyph rendering and the captions follow at once;
                // every painter reads the new theme from its next frame.
                crate::theme::apply_theme(ctx);
                crate::theme::apply_mode(ctx);
                self.caption_set = false;
                self.theme_checked = None;
                self.dirty = true;
                ctx.request_repaint();
            }
            Cmd::OpenThemesFolder => {
                if let Some(dir) = crate::themefile::dir() {
                    let _ = std::fs::create_dir_all(&dir);
                    crate::launch::open(dir);
                }
            }
            Cmd::AddThemeFile => {
                // i18n: title of the file dialog of View → Theme → Add a theme file
                let title = crate::i18n::t("Add a theme file").to_owned();
                // i18n: the kind of file View → Theme → Add a theme file lists: MDM's themes (TOML, JSON), Base16 schemes (YAML) and pywal's colors.json
                let kinds = crate::i18n::t("Themes and colour schemes").to_owned();
                let all = crate::i18n::t("All files").to_owned();
                // Where pywal writes its colours, when it has: the first place to look.
                let start = crate::themefile::pywal_file()
                    .filter(|p| p.is_file())
                    .and_then(|p| p.parent().map(std::path::Path::to_path_buf));
                winui::start_pick(&self.ui_ctx, "app-theme-file", move || {
                    let dialog = rfd::FileDialog::new().set_title(title);
                    let dialog = match start {
                        Some(dir) => dialog.set_directory(dir),
                        None => dialog,
                    };
                    dialog
                        .add_filter(kinds, &["toml", "json", "yaml", "yml"])
                        .add_filter(all, &["*"])
                        .pick_file()
                });
            }
            // Every window at once (the frames after this one); saved by `follow_zoom`.
            Cmd::InterfaceSize(percent) => crate::scale::set(ctx, percent),
            Cmd::DrawWith(api) => {
                // Chosen again after it failed here: its next start is tried.
                if Some(api) == crate::renderer::GPU {
                    crate::renderer::forget_failure();
                } else {
                    // OpenGL chosen again after it couldn't draw MDM (#835, #847): tried and
                    // checked again.
                    crate::renderer::forget_gl_failure();
                }
                tracing::info!("draw with {api:?} from the next start");
                self.settings.renderer = Some(api);
                self.dirty = true;
            }
            Cmd::Open => {
                if let Some(id) = target {
                    self.open_item(id);
                }
            }
            Cmd::Properties => {
                if let Some(id) = target {
                    self.properties(id);
                }
            }
            Cmd::Extract => {
                // Every chosen archive (a split one once, from whichever volume).
                for id in self.targets(target) {
                    if let Some(i) = self.items.iter().find(|i| i.id == id) {
                        self.extracts.offer(i, &self.items, &self.settings, true);
                    }
                }
            }
            Cmd::VerifyChecksum => {
                if let Some(id) = target
                    && !self.checksums.iter().any(|c| c.id == id)
                    && let Some(i) = self.items.iter().find(|i| i.id == id)
                {
                    let file = (i.status == Status::Complete).then(|| i.dest.clone());
                    self.checksums.push(crate::checksum::ChecksumDialog::new(
                        id,
                        i.checksum.as_ref(),
                        file,
                    ));
                }
            }
            Cmd::RefreshAddress => {
                // As IDM: the page the link came from opens, so a fresh link can be taken
                // there; Properties takes the new address and the download resumes from it.
                if let Some(id) = target {
                    let page = self
                        .items
                        .iter()
                        .find(|i| i.id == id)
                        .and_then(|i| i.context.referer.clone());
                    if let Some(page) = page {
                        crate::launch::open(page);
                    }
                    self.properties(id);
                }
            }
            Cmd::CopyAddress => {
                let chosen: Vec<&Item> = many
                    .iter()
                    .filter_map(|id| self.items.iter().find(|i| i.id == *id))
                    .collect();
                if let Some(text) = addresses(&chosen) {
                    crate::copy_text(ctx, text);
                }
            }
            Cmd::OpenWith => {
                if let Some(d) = dest {
                    dialogs::open_download_with(&d, moved_away);
                }
            }
            Cmd::OpenFolder => {
                // The first row's on several. Its folder gone is said there (looked at on a
                // worker, never on the window's thread), and the row's look is made again.
                if let Some(i) = many
                    .first()
                    .and_then(|id| self.items.iter().find(|i| i.id == *id))
                {
                    let id = i.id;
                    let said = self.dock == Some(id) || self.flyout.is_open();
                    if said && i.status == Status::Complete {
                        // Looked for first: a folder gone is said on the dock's line, or in the
                        // flyout's row.
                        if !self.folder_asked.contains(&id) {
                            self.folder_asked.push(id);
                        }
                    } else {
                        dialogs::show_download_in_folder(&i.dest, i.moved_away);
                    }
                    self.look_main_file(id);
                }
            }
            Cmd::OpenListed(n) => {
                if let Some(id) = target {
                    let file = self.opens.get(&id).and_then(|o| o.largest.get(n));
                    if let Some((file, _)) = file {
                        dialogs::open_download(file, moved_away);
                    }
                    self.look_main_file(id);
                }
            }
            Cmd::OpenListedWith => {
                let opens = target.and_then(|id| self.opens.get(&id));
                if let Some(file) = opens.and_then(|o| o.with_target().cloned()).or(dest) {
                    dialogs::open_download_with(&file, moved_away);
                }
            }

            Cmd::LimiterOn | Cmd::LimiterOff => {
                self.settings.speed_limit_on = cmd == Cmd::LimiterOn;
                self.apply_speed_limit();
                self.dirty = true;
            }
            // A section of Options' page (plan 11b2), as the Scheduler's.
            Cmd::LimiterSettings => self.open_section(crate::options::SPEED_PAGE, ctx),
            // The title bar's search field takes the keys, its text selected.
            // Not while the title bar has no room for it: nothing to give the keys to.
            Cmd::Find => {
                if self.find_bar.ask_focus() {
                    self.list.set_keys(false);
                }
            }
            Cmd::FindNext | Cmd::FindPrevious if !self.find.active() => {
                if self.find_bar.ask_focus() {
                    self.list.set_keys(false);
                }
            }
            Cmd::FindNext => self.find_next(false),
            Cmd::FindPrevious => self.find_next(true),
            Cmd::VideoPage => {
                if self.video_dlg.is_none() {
                    self.video_dlg = Some(self.video_dialog(None));
                }
            }
            Cmd::AddMagnet => self.open_torrent_dialog(None, ctx),
            Cmd::HelpPage(page) => crate::help::open_page(page),
            Cmd::Shortcuts => self.shortcuts = Some(crate::help::Shortcuts),
            Cmd::ReportProblem => crate::help::report_problem(),
            Cmd::CheckUpdates => {
                if self.updates.is_none() {
                    self.updates = Some(crate::help::Updates::check(&self.rt, ctx));
                }
            }
            Cmd::About => self.about = Some(crate::help::About),
            Cmd::Support => crate::help::support(),
            Cmd::TellFriend => {
                if self.tell_friend.is_none() {
                    self.tell_friend = Some(crate::help::TellFriend::new());
                }
            }
            Cmd::RssFeeds(rules) => {
                if self.rss_dlg.is_none() {
                    self.rss_dlg = Some(crate::rssdlg::RssWindow::new(&self.rss, rules));
                }
            }
            Cmd::TorrentRecheck => {
                if let Some(id) = target {
                    self.torrent_act(id, crate::torrents::Act::Recheck);
                }
            }
            Cmd::TorrentReannounce => {
                if let Some(id) = target {
                    self.torrent_act(id, crate::torrents::Act::Reannounce);
                }
            }
            Cmd::TorrentInOrder | Cmd::TorrentEndsFirst => {
                if let Some(id) = target {
                    self.toggle_torrent_order(id, matches!(cmd, Cmd::TorrentInOrder));
                }
            }
            Cmd::TorrentAddTrackers => {
                let torrent = |i: &&Item| i.torrent.is_some();
                if let Some(i) = target
                    .and_then(|id| self.items.iter().find(|i| i.id == id))
                    .filter(torrent)
                {
                    self.add_trackers =
                        Some(crate::torrentdlg::AddTrackers::new(i.id, &i.file_name));
                }
            }
            Cmd::TorrentCopyMagnet => {
                // With its trackers, from the .torrent kept for it; else the list's address.
                let found = target.and_then(|id| self.items.iter().find(|i| i.id == id));
                if let Some((spec, url)) = found.and_then(|i| i.torrent.as_ref().zip(Some(&i.url)))
                {
                    let link =
                        crate::torrents::magnet_of(&spec.hash).unwrap_or_else(|| url.to_string());
                    crate::copy_text(ctx, link);
                }
            }
            Cmd::TorrentSharing(on) => {
                // Every chosen torrent it applies to (the selection bar, the menu on several).
                let ids: Vec<u64> = self
                    .items
                    .iter()
                    .filter(|i| many.contains(&i.id) && self.can_share(i, on))
                    .map(|i| i.id)
                    .collect();
                for id in ids {
                    self.set_torrent_sharing(id, on);
                }
            }
            Cmd::OpenTorrentFile => {
                let kind = crate::i18n::t("Torrent files").to_owned();
                let title = crate::i18n::t("Open torrent file").to_owned();
                winui::start_pick(ctx, "app-torrent-file", move || {
                    rfd::FileDialog::new()
                        .add_filter(kind, &["torrent"])
                        .set_title(title)
                        .pick_file()
                });
            }
            Cmd::Batch(clipboard) => {
                if self.batch.is_none() {
                    self.batch = Some(crate::batch::Batch::new(clipboard));
                }
            }
            // A page of the main window in the panes' place (plan 11a); open already, it stays
            // as it is.
            Cmd::Options => {
                self.open_menu = None;
                self.popup = None;
                if self.settings_page.is_none() {
                    self.settings_page = Some(crate::settingspage::SettingsPage::new(
                        self.options_draft(0),
                    ));
                }
            }
            // A section of Options' page (plan 11b1): the page opens on it (or goes to it), its
            // draft made on its first visit and kept while the page is open.
            Cmd::Scheduler => {
                self.run(Cmd::Options, None, ctx);
                // Not while a small dialog of the page waits for an answer (Enter queue
                // name, Delete's question, an Options page's): it stays on its section.
                if let Some(p) = &mut self.settings_page
                    && !p.modal()
                {
                    p.show_scheduler(&self.queues, &self.settings);
                }
            }
            // A dialog already open (half filled in) stays.
            Cmd::AddCategory => {
                if self.category_dlg.is_none() {
                    self.category_dlg = Some(crate::categories::CategoryDialog::new());
                }
            }

            // The user's categories and the built-in ones by file type (#93); not General nor
            // Torrents.
            Cmd::DeleteCategory(c) if c.editable() => {
                self.confirm_category_delete = Some(dialogs::DeleteCategory::new(c));
            }
            Cmd::DeleteCategory(_) => {}
            // A screenshot's drop target (`/show drop-target`) is hidden, the setting untouched.
            Cmd::ToggleDropTarget if self.drop_target_sample => self.drop_target_sample = false,
            Cmd::ToggleDropTarget => {
                self.settings.drop_target = !self.settings.drop_target;
                self.dirty = true;
            }
            Cmd::ShowMain => self.show_window(ctx),
            Cmd::Export { ef2 } => self.export(ef2),
            Cmd::Import { ef2 } => self.import(ef2),
            Cmd::LinkGrabber => {
                self.show_import(Vec::new(), String::new());
                dialogs::raise(ctx, dialogs::dialog_viewport("grabber"));
            }
            Cmd::Redownload => {
                if let Some(id) = target
                    && self.can_redownload(id)
                    && let Some(item) = self.items.iter().find(|i| i.id == id)
                {
                    let text = crate::i18n::fmt(
                        crate::i18n::t(
                            "Download \"{name}\" again from the start? A finished file is replaced when the new download completes.",
                        ),
                        &[("name", &item.file_name)],
                    );
                    // i18n: window title, verb: download the file again from the start
                    let title = crate::i18n::mark("Redownload");
                    self.confirm_redownload =
                        Some((id, dialogs::Confirm::new(title, text).icon("gx-refresh")));
                }
            }
            Cmd::MoveRename => {
                if many.len() > 1 {
                    self.move_many(many);
                } else if let Some(id) = target {
                    self.move_rename(id);
                }
            }
            Cmd::ClearSearch => self.find.text.clear(),
            Cmd::SelectAll => {
                let ids = self.shown_ids();
                self.selection.apply(crate::selection::Pick::All, &ids);
            }
            Cmd::None => {}
        }
    }

    /// Pull engine progress into the rows; log and act on the ones that finish.
    fn poll(&mut self, ctx: &egui::Context) {
        self.poll_moves();
        self.poll_main_files();
        self.poll_dragged_out();
        if !self.moving.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(200));
        }
        let mut finished = Vec::new();
        let mut failed = Vec::new();
        let mut any_live = false;
        for i in &mut self.items {
            if i.poll() {
                self.dirty = true;
                match i.status {
                    Status::Complete => {
                        // Downloaded again: its file is where MDM saved it.
                        i.moved_away = false;
                        finished.push(i.id);
                    }
                    Status::Error => failed.push(i.id),
                    _ => {}
                }
            }
            any_live |= i.live.is_some();
        }
        // Cancelled, or to start over under another name (Download File Info's answer), it ended
        // as it was being stopped: that end is nobody's (`finish_stopped`).
        for ended in [&mut finished, &mut failed] {
            ended.retain(|id| self.after_stop.iter().all(|(a, _)| a != id));
        }
        let now = Instant::now();
        self.check_limits(now);
        if !finished.is_empty() {
            self.sound(0);
        }
        if !failed.is_empty() {
            self.sound(1);
        }
        // A download started early behind Download File Info stays quiet until the dialog's
        // answer (Start shows it in the list then; Cancel drops it).
        let early = self.file_info.as_ref().and_then(|f| f.early);
        // Told before anything that follows: a queue's "when done" may exit Grabbit.
        for id in failed.iter().filter(|id| Some(**id) != early) {
            self.notify_failed(*id);
        }
        for id in finished.iter().filter(|id| Some(**id) != early) {
            let hand = self.when_done.get(id).map(|w| w.0);
            self.notify_complete(*id, hand);
        }
        for id in failed {
            self.count_failure(id, now);
        }
        for id in &finished {
            self.failures.remove(id);
            // Its archive, when it is to be extracted and its last volume is in (#37).
            self.extracts.finished(*id, &self.items, &self.settings);
            // Finished files leave download queues (synchronization queues keep them).
            for q in self.queues.iter_mut().filter(|q| !q.sync) {
                q.items.retain(|x| x != id);
            }
        }
        if self.extracts.poll(&mut self.items, ctx) {
            self.dirty = true;
        }
        self.tick_queues();
        self.after_notices(ctx);
        for id in finished {
            self.close_finished(id, early);
            tracing::info!("download complete: {id}");
        }
        if any_live {
            ctx.request_repaint_after(Duration::from_millis(250));
            // The list's progress figures, every 30 s while something runs: after a crash the
            // rows show about where each download was (torrents keep their own resume data,
            // files their state file; this is only what the list shows).
            if self.last_save.elapsed() > Duration::from_secs(30) {
                self.dirty = true;
            }
        }
        // The keychain took a secret (#44): saved again, with its reference in its place.
        let vault = crate::secrets::vault();
        if vault.pending() {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
        let confirmed = vault.confirmed();
        if confirmed != self.secrets_confirmed {
            self.secrets_confirmed = confirmed;
            self.dirty = true;
        }
        if self.dirty && self.last_save.elapsed() > Duration::from_secs(1) {
            // Written on the saver's thread (store::Saver); refused at once when the list
            // couldn't be read at start.
            if let Err(e) = self.saver.save(
                self.next_id,
                &self.items,
                &self.settings_to_save(),
                &self.queues,
            ) {
                self.report_save(Err(e.to_string()));
            }
            self.dirty = false;
            self.last_save = Instant::now();
        }
        if let Some(outcome) = self.saver.outcome() {
            self.report_save(outcome);
        }
    }

    /// What a finished download's When done asks for is done (`early`: the download Download File
    /// Info started early: the choice is kept for the dialog's answer, `adopt_early`).
    fn close_finished(&mut self, id: u64, early: Option<u64>) {
        // Chosen by hand in the dock: used up.
        let Some((choice, force)) = self.when_done.remove(&id) else {
            return;
        };
        if let Some(w) = progress::when_done_of(choice, force) {
            // Behind the dialog its notification would come after: Grabbit may be gone by then.
            if Some(id) == early {
                self.notify_complete(id, Some(choice));
            }
            self.when_done(w);
        }
        if Some(id) == early {
            self.early_hand = Some((id, (choice, force)));
        }
    }

    /// A list that can't be saved says so, once for each reason (not every second); it was
    /// silent and a restart lost the changes.
    fn report_save(&mut self, outcome: Result<(), String>) {
        {
            match outcome {
                Ok(()) => self.save_failed = None,
                Err(e) => {
                    if self.save_failed.as_ref() != Some(&e) {
                        self.notice = Some((
                            crate::i18n::mark("Grabbit"),
                            crate::i18n::fmt(
                                crate::i18n::t(
                                    "The download list could not be saved: {error}. Changes are kept while Grabbit runs.",
                                ),
                                &[("error", &e)],
                            ),
                        ));
                    }
                    self.save_failed = Some(e);
                }
            }
        }
    }

    // ---- menus -----------------------------------------------------------------------------

    /// IDM 6.42's menus (notes/ui-spec/menus.md); unbuilt features are greyed out.
    fn menu_entries(&self, index: usize) -> Vec<MenuEntry<Cmd>> {
        use MenuEntry::{Item as I, Sep, Sub};
        let sel = self.selected_item();
        let picked = self.chosen(None);
        let running = picked.iter().any(|i| self.runs(i));
        let resumable = picked.iter().any(|i| i.can_start());
        let deletable = picked.iter().any(|i| !self.runs(i));
        let can_stop_all = self.can_stop_all();
        match index {
            0 => vec![
                I("&Add new download...", Cmd::AddUrl, true, false),
                I(
                    "Open a .&torrent file...",
                    Cmd::OpenTorrentFile,
                    true,
                    false,
                ),
                I("Add &magnet link...", Cmd::AddMagnet, true, false),
                // Torrent settings: Options → Torrents only (Tasks adds things).
                I("Add &batch download...", Cmd::Batch(false), true, false),
                I(
                    "Add batch download from &clipboard...",
                    Cmd::Batch(true),
                    true,
                    false,
                ),
                I(
                    "Download &video from a page...",
                    Cmd::VideoPage,
                    true,
                    false,
                ),
                // i18n: Tasks menu: open Link grabber (links in packages, to tick before adding)
                I("&Link grabber...", Cmd::LinkGrabber, true, false),
                // i18n: Tasks menu: the RSS feeds window (feeds of torrents, and rules that add them)
                I("&RSS feeds...", Cmd::RssFeeds(false), true, false),
                Sep,
                I(
                    "Show &drop target",
                    Cmd::ToggleDropTarget,
                    true,
                    // Checked while it shows, a screenshot's sample too: choosing it hides it.
                    self.settings.drop_target || self.drop_target_sample,
                ),
                Sep,
                // i18n: verb: save the download list to a file
                Sub(
                    "E&xport",
                    !self.items.is_empty(),
                    vec![
                        I(
                            "To &IDM export file...",
                            Cmd::Export { ef2: true },
                            true,
                            false,
                        ),
                        I("To &text file...", Cmd::Export { ef2: false }, true, false),
                    ],
                ),
                // i18n: verb: load downloads from a file
                Sub(
                    "&Import",
                    true,
                    vec![
                        I(
                            "From &IDM export file...",
                            Cmd::Import { ef2: true },
                            true,
                            false,
                        ),
                        I(
                            "From &text file...",
                            Cmd::Import { ef2: false },
                            true,
                            false,
                        ),
                    ],
                ),
                Sep,
                I("&Exit", Cmd::Exit, true, false),
            ],
            1 => vec![
                I("&Stop", Cmd::Stop, running, false),
                // i18n: verb: removes the selected download from the list
                I("&Delete", Cmd::Remove, deletable, false),
                // i18n: verb: removes the selected download from the list and its file from the disk
                I("Delete with &files", Cmd::RemoveWithFiles, deletable, false),
                I("&Resume", Cmd::Resume, resumable, false),
                // i18n: verb: download the file again from the start
                I(
                    "R&edownload",
                    Cmd::Redownload,
                    sel.is_some_and(|i| self.can_redownload(i.id)),
                    false,
                ),
            ],
            2 => vec![
                I("&Stop all", Cmd::StopAll, can_stop_all, false),
                Sep,
                I(
                    "&Delete completed",
                    Cmd::DeleteCompleted,
                    self.items.iter().any(|i| i.status == Status::Complete),
                    false,
                ),
                Sep,
                I("Find (Ctrl-F)", Cmd::Find, true, false),
                I("Find next (F3)", Cmd::FindNext, true, false),
                // i18n: Downloads menu: select the match before the selection (Shift+F3)
                I("Find previous (Shift+F3)", Cmd::FindPrevious, true, false),
                I(
                    "Select &all",
                    Cmd::SelectAll,
                    !self.shown_ids().is_empty(),
                    false,
                ),
                Sep,
                // The menus' ways into Options' page: Options itself, and a shortcut only
                // beside a tool's own commands (the queues', the Speed Limiter's switches).
                I("S&cheduler", Cmd::Scheduler, true, false),
                Sub("Start &queue", true, self.queue_drop(true)),
                Sub("S&top queue", true, self.queue_drop(false)),
                Sep,
                Sub(
                    "Speed &Limiter",
                    true,
                    vec![
                        I(
                            "Turn o&n",
                            Cmd::LimiterOn,
                            true,
                            self.settings.speed_limit_on,
                        ),
                        I(
                            "Turn of&f",
                            Cmd::LimiterOff,
                            true,
                            !self.settings.speed_limit_on,
                        ),
                        Sep,
                        // No "...": a section of Options' page, not a window, as Options itself.
                        I("S&ettings", Cmd::LimiterSettings, true, false),
                    ],
                ),
                Sep,
                I("&Options", Cmd::Options, true, false),
            ],
            3 => Self::view_entries(
                &self.settings,
                self.sort_in_use(),
                self.zoom,
                &self.theme_list,
            ),
            // IDM's Help menu, ours (D-020): pages of the user guide (docs/); "Video downloads" stands
            // where IDM has "Grabber Help"; "Report a problem" where "Contact IDM Support";
            // Keyboard shortcuts added; no Tip of the Day.
            _ => vec![
                I("H&elp contents", Cmd::HelpPage("README.md"), true, false),
                I(
                    "&Tutorials",
                    Cmd::HelpPage("README.md#tutorials"),
                    true,
                    false,
                ),
                I(
                    "&Scheduler and queues",
                    Cmd::HelpPage("queues-and-scheduler.md"),
                    true,
                    false,
                ),
                I("&Video downloads", Cmd::HelpPage("video.md"), true, false),
                I("&Keyboard shortcuts", Cmd::Shortcuts, true, false),
                Sep,
                I("Grabbit &home page", Cmd::HelpPage(""), true, false),
                I("&Report a problem", Cmd::ReportProblem, true, false),
                Sep,
                I("Check for &updates...", Cmd::CheckUpdates, true, false),
                Sep,
                I("&About Grabbit", Cmd::About, true, false),
                I("Tell a &friend", Cmd::TellFriend, true, false),
                // MDM's, not IDM's: `help::SPONSORS`, asked for only.
                I("Support &Grabbit", Cmd::Support, true, false),
            ],
        }
    }

    /// The View menu: its check items by `settings`, Arrange files by the list's sort in use
    /// (`sorted`), Theme by the theme files in its folder (`themes`), Interface size by the zoom
    /// drawn now. Built from these alone, so a test builds it too.
    fn view_entries(
        settings: &Settings,
        sorted: ListSort,
        zoom: f32,
        themes: &[crate::themefile::Entry],
    ) -> Vec<MenuEntry<Cmd>> {
        use MenuEntry::Item as I;
        vec![
            // Plan 06: the paste bar (plan 14a: Hide categories went with the tree, 14c: the
            // details pane, whose place the dock has).
            I(
                // i18n: View menu: a check item; the address band under the toolbar
                "&Paste bar",
                Cmd::TogglePasteBar,
                true,
                settings.show_paste_bar,
            ),
            Self::arrange_menu(sorted),
            // Toolbar, Tray icon, Customize URL List and Font, always greyed, are gone (plan
            // 12b, DB3): each comes back when it works.
            // Light or dark: the status bar's button (1.0.1), no longer two View items.
            // View → Theme (MDM's, #45); then Interface size (#262) and
            // Draw with (#89, renderer.rs).
            Self::theme_menu(&settings.theme, themes),
            Self::interface_size_menu(zoom),
            Self::draw_with_menu(settings.renderer),
        ]
    }

    /// View → Theme (#45): the built-in themes, the theme files in the themes folder
    /// (`themes`), and a way to that folder. Picked, a theme applies at once.
    fn theme_menu(chosen: &str, themes: &[crate::themefile::Entry]) -> MenuEntry<Cmd> {
        use MenuEntry::{Item as I, Radio, Sep, Sub};
        let mut items = Vec::new();
        let mut files = false;
        // Graphite, MDM's only built-in look: chosen too when the setting names a theme MDM no
        // longer has (plan 05.5c), which is Graphite now.
        let graphite = chosen == "graphite" || crate::theme::current().id == "graphite";
        // i18n: View → Theme: MDM's own look (rounded, grey and green), a name: keep "Graphite" as written
        items.push(Radio("Graphite", Cmd::Theme("graphite"), true, graphite));
        let wal = crate::themefile::PYWAL;
        for e in themes.iter().filter(|e| e.path.is_some()) {
            if !files {
                items.push(Sep);
                files = true;
            }
            // pywal's colours, where `wal` writes them, followed as it writes them again.
            if e.id == wal && e.name == wal {
                // i18n: View → Theme: the colours of pywal (a program making colour schemes from the wallpaper), followed as they change; a name: keep "pywal" as written
                items.push(Radio(
                    "pywal",
                    Cmd::Theme(wal),
                    true,
                    chosen == wal && !graphite,
                ));
                continue;
            }
            // A file's theme by its own name, untranslated.
            let (id, name) = (crate::chrome::label(&e.id), crate::chrome::label(&e.name));
            items.push(Radio(
                name,
                Cmd::Theme(id),
                true,
                e.id == chosen && !graphite,
            ));
        }
        items.push(Sep);
        // i18n: View → Theme: picks a theme file or a Base16 or pywal colour scheme, copies it into the themes folder and uses it
        items.push(I("Add a theme file...", Cmd::AddThemeFile, true, false));
        // i18n: View → Theme: opens the folder where theme files go (TOML or JSON)
        items.push(I("Open themes folder", Cmd::OpenThemesFolder, true, false));
        // i18n: View menu: submenu choosing MDM's look (colours, sizes, icons): Graphite or a theme file
        Sub("Theme", true, items)
    }

    /// View → Interface size (#262): every window larger, as a browser zooms (Ctrl + / Ctrl − /
    /// Ctrl 0 too). The size shown is the zoom drawn now, a test run's MDM_ZOOM too.
    fn interface_size_menu(zoom: f32) -> MenuEntry<Cmd> {
        let now = crate::scale::of_zoom(zoom);
        let items = crate::scale::STEPS
            .into_iter()
            .map(|p| {
                // As the interface language writes a percentage: 125%, 125 %, %125.
                let label = crate::chrome::label(&crate::i18n::percent(f64::from(p) / 100.0, 0));
                MenuEntry::Radio(label, Cmd::InterfaceSize(p), true, p == now)
            })
            .collect();
        // i18n: View menu: submenu choosing how large MDM draws its windows and text (100 % to 200 %), as a browser's zoom
        MenuEntry::Sub("&Interface size", true, items)
    }

    /// View → Draw with (#89): OpenGL or Direct3D, used from the next start. Greyed lines say when
    /// what draws now isn't the choice: the system's API failed here (and why), OpenGL can't draw
    /// MDM here (#835, #847), a software renderer draws, or the choice waits for the next start.
    /// `setting`: the choice saved in the settings.
    fn draw_with_menu(setting: Option<crate::renderer::Api>) -> MenuEntry<Cmd> {
        use crate::renderer::{self, Api, Why};
        use MenuEntry::{Item as I, Radio, Sep, Sub};
        let off = |label| I(label, Cmd::None, false, false);
        let chosen = renderer::chosen(setting);
        let gpu = renderer::GPU.unwrap_or(Api::OpenGl);
        let on = chosen == gpu;
        let draw = Cmd::DrawWith(gpu);
        // Its choice, the note when it failed here, the one when a software renderer draws it,
        // and the one when that is because the card has no driver for it (WARP, #847).
        let (choice, failed_note, software_note, no_driver_note) = match gpu {
            Api::Direct3D => (
                // i18n: View → Draw with: a graphics system's name (Microsoft's), usually kept as is
                Radio("Direct3D", draw, true, on),
                // i18n: View → Draw with: a greyed note; Direct3D failed on this computer, so OpenGL draws the windows
                off("Direct3D didn't start here: OpenGL draws"),
                // i18n: View → Draw with: a greyed note; Direct3D draws the windows through Windows' own software renderer (WARP) instead of a graphics card
                off("Direct3D draws with Windows' software renderer (WARP)"),
                // i18n: View → Draw with: a greyed note; what draws the windows and why: Direct3D 12 through Windows' own software renderer (WARP, keep the name), because this computer's graphics card has no Direct3D 12 driver
                Some(off(
                    "Direct3D 12 (WARP): this graphics card has no Direct3D 12 driver",
                )),
            ),
            Api::Vulkan => (
                // i18n: View → Draw with: a graphics system's name (Khronos', used on Linux), usually kept as is
                Radio("Vulkan", draw, true, on),
                // i18n: View → Draw with: a greyed note; Vulkan failed on this computer, so OpenGL draws the windows
                off("Vulkan didn't start here: OpenGL draws"),
                // i18n: View → Draw with: a greyed note; Vulkan draws the windows through a software renderer instead of a graphics card
                off("Vulkan draws with a software renderer"),
                None,
            ),
            _ => (
                // i18n: View → Draw with: a graphics system's name (Apple's), usually kept as is
                Radio("Metal", draw, true, on),
                // i18n: View → Draw with: a greyed note; Metal failed on this computer, so OpenGL draws the windows
                off("Metal didn't start here: OpenGL draws"),
                // i18n: View → Draw with: a greyed note; Metal draws the windows through a software renderer instead of a graphics card
                off("Metal draws with a software renderer"),
                None,
            ),
        };
        let mut items = vec![
            // i18n: View → Draw with: a graphics system's name, usually kept as is
            Radio(
                "OpenGL",
                Cmd::DrawWith(Api::OpenGl),
                true,
                chosen == Api::OpenGl,
            ),
            choice,
        ];
        let failed = renderer::gpu_failed().filter(|_| on);
        let active = renderer::active();
        // The system's API on a software renderer (WARP): said, with why below (no card for
        // it, an OpenGL that can't draw MDM).
        let software = active == Some(gpu) && renderer::software();
        // OpenGL can't draw MDM here (#835, #847): said, and why, where it changed what draws.
        let unfit = renderer::gl_failed().filter(|_| active == Some(gpu) && (software || !on));
        // The software renderer draws because no card here has a driver for the system's API:
        // one line says both (#847).
        let no_driver = no_driver_note.filter(|_| software && failed == Some(Why::NoAdapter));
        if active.is_some_and(|a| a != chosen) || software {
            items.push(Sep);
            let mut notes = Vec::new();
            // Since when, and when Grabbit tries it again (upstream issue 1205).
            let again = |a: Option<renderer::Again>| {
                a.map(|a| off(crate::chrome::label(&Self::again_text(a))))
            };
            match (failed, no_driver) {
                (_, Some(note)) => {
                    items.push(note);
                    notes.extend(again(renderer::gpu_again()));
                }
                (Some(why), None) => {
                    items.push(if software { software_note } else { failed_note });
                    // Why, under it ("it": Direct3D, Vulkan or Metal).
                    notes.push(match why {
                        // i18n: View → Draw with: a greyed note under "… didn't start here"; why: no graphics card here has a driver for that graphics system ("it")
                        Why::NoAdapter => off("No graphics card here has a driver for it"),
                        // i18n: View → Draw with: a greyed note under "… didn't start here"; why: the window stayed empty, so MDM started again with OpenGL
                        Why::NoFirstFrame => off("Its first frame didn't show within 10 seconds"),
                        // i18n: View → Draw with: a greyed note under "… didn't start here"; why: Grabbit's window froze inside the graphics card's driver while it drew with that graphics system ("it": Direct3D), so Grabbit draws with OpenGL now
                        Why::FrozeInDriver => {
                            off("The window froze inside the graphics driver with it")
                        }
                        // i18n: View → Draw with: a greyed note under "… didn't start here"; why: MDM crashed or was closed while starting with it
                        Why::EndedEarly => off("Its last start ended before its first frame"),
                        // i18n: View → Draw with: a greyed note under "… didn't start here"; why: the graphics card stopped working twice (a driver update or reset)
                        Why::LostTwice => off("The graphics card was lost twice in 10 minutes"),
                        // i18n: View → Draw with: a greyed note under "… didn't start here"; why: another error, written in MDM's log
                        _ => off("It could not start: the log says why"),
                    });
                    notes.extend(again(renderer::gpu_again()));
                }
                // A software renderer that draws for want of a card says only that.
                (None, None) if software => items.push(software_note),
                (None, None) if unfit.is_some() => {}
                // i18n: View → Draw with: a greyed note under the choices; the choice takes effect when MDM is started again
                (None, None) => notes.push(off("Applies the next time Grabbit starts")),
            }
            if let Some(why) = unfit {
                notes.push(match why {
                    // i18n: View → Draw with: a greyed note; this computer's OpenGL (its graphics driver) is too old, so MDM doesn't draw with it
                    Why::TooOld => off("OpenGL here is too old to draw Grabbit"),
                    // i18n: View → Draw with: a greyed note; why MDM no longer draws with OpenGL: its window froze inside the graphics card's driver while OpenGL drew
                    Why::FrozeInDriver => off("OpenGL froze inside the graphics driver here"),
                    // i18n: View → Draw with: a greyed note; why MDM no longer draws with OpenGL: its window stayed empty for 10 seconds, so MDM started again another way
                    Why::NoFirstFrame => off("OpenGL's first frame didn't show within 10 seconds"),
                    // i18n: View → Draw with: a greyed note; why MDM no longer draws with OpenGL: MDM crashed or was closed while starting with it
                    Why::EndedEarly => off("OpenGL's last start ended before its first frame"),
                    // i18n: View → Draw with: a greyed note; why MDM no longer draws with OpenGL: it couldn't start on this computer
                    _ => off("OpenGL didn't start here"),
                });
                notes.extend(again(renderer::gl_again()));
            }
            items.extend(notes);
        }
        // i18n: View menu: submenu choosing what draws MDM's windows: OpenGL, or Direct3D, Vulkan or Metal (graphics systems)
        Sub("Draw with", true, items)
    }

    /// View → Draw with's note under a way that failed here: since when it is passed over, and
    /// when Grabbit tries it again (upstream issue 1205; renderer.rs `verdict`). Dates as the
    /// interface writes them.
    fn again_text(a: crate::renderer::Again) -> String {
        use crate::i18n::{fmt, t};
        let date = |secs: u64| {
            chrono::DateTime::from_timestamp(secs.min(i64::MAX as u64) as i64, 0)
                .map(|d| {
                    let local = d.with_timezone(&chrono::Local).date_naive();
                    crate::i18n::ltr(&crate::regional::short_date(local))
                })
                .unwrap_or_default()
        };
        let template = match (a.next_start, a.at, a.on_update) {
            // i18n: View → Draw with: a greyed note under why a graphics system doesn't draw Grabbit; {date}: the day that was found; Grabbit tries that graphics system again when it next starts
            (true, ..) => t("Since {date}: tried again at the next start"),
            (false, Some(_), true) => {
                // i18n: View → Draw with: a greyed note under why a graphics system doesn't draw Grabbit; {date}: the day that was found; {retry}: the day Grabbit tries it again, unless the graphics driver is updated before
                t("Since {date}: tried again on {retry}, or after a driver update")
            }
            // i18n: View → Draw with: a greyed note under why a graphics system doesn't draw Grabbit; {date}: the day that was found; {retry}: the day Grabbit tries it again
            (false, Some(_), false) => t("Since {date}: tried again on {retry}"),
            // i18n: View → Draw with: a greyed note under why a graphics system doesn't draw Grabbit; {date}: the day that was found; Grabbit tries it again once the graphics driver is updated
            (false, None, true) => t("Since {date}: tried again after a driver update"),
            // i18n: View → Draw with: a greyed note under why a graphics system doesn't draw Grabbit; {date}: the day that was found
            (false, None, false) => t("Since {date}"),
        };
        let retry = a.at.map(date).unwrap_or_default();
        fmt(template, &[("date", &date(a.since)), ("retry", &retry)])
    }

    /// Start Queue / Stop Queue drop-downs (and the Downloads menu's submenus).
    fn queue_drop(&self, start: bool) -> Vec<MenuEntry<Cmd>> {
        let label = |q: usize| {
            let template = if start {
                crate::i18n::t("Start {queue}")
            } else {
                crate::i18n::t("Stop {queue}")
            };
            crate::chrome::label(&crate::i18n::fmt(
                template,
                // A name's "&" is text, not an access key (Tom & Jerry lost it).
                &[(
                    "queue",
                    &crate::i18n::t(&self.queues[q].name).replace('&', "&&"),
                )],
            ))
        };
        (0..self.queues.len())
            .map(|q| {
                let running = self.queues[q].running;
                if start {
                    MenuEntry::Item(label(q), Cmd::StartQueue(q), !running, false)
                } else {
                    MenuEntry::Item(label(q), Cmd::StopQueue(q), running, false)
                }
            })
            .collect()
    }

    /// View → Arrange files, also on the list's blank space (plan 14a): the five columns, the
    /// sort in use checked; one picked sorts by it as its head's click does.
    fn arrange_menu(sorted: ListSort) -> MenuEntry<Cmd> {
        use MenuEntry::{Radio, Sub};
        Sub("Arrange files", true, {
            let by = |label, col: SortCol| Radio(label, Cmd::SortBy(col), true, sorted.col == col);
            vec![
                by("By &name", SortCol::Name),
                by("By transfer &rate", SortCol::Rate),
                by("By &time left", SortCol::TimeLeft),
                by("By &size", SortCol::Size),
                by("By date &added", SortCol::Added),
            ]
        })
    }
    /// The entries of the popup menu `kind`, and the download it acts on.
    fn popup_entries(&self, kind: Popup) -> (Vec<MenuEntry<Cmd>>, Option<u64>) {
        match kind {
            Popup::Type => (self.type_entries(), None),
            Popup::BarQueues => {
                let mut free = self.chosen(None);
                free.retain(|i| !self.in_queue(i));
                (self.queue_targets(&free, Cmd::AddToQueue), None)
            }
            Popup::Item(None) => (self.blank_entries(), None),
            Popup::Item(id) => (self.item_entries(id), id),
            Popup::QueueDrop(start) => (self.queue_drop(start), None),
            Popup::AddDrop => (add_drop_entries(), None),
            Popup::OpenFile(id) => (self.open_file_entries(id), Some(id)),

            Popup::DropTarget => (
                vec![
                    MenuEntry::Item("Show Grabbit", Cmd::ShowMain, true, false),
                    MenuEntry::Item("&Add new download...", Cmd::AddUrl, true, false),
                    MenuEntry::Sep,
                    MenuEntry::Item("Hide drop target", Cmd::ToggleDropTarget, true, false),
                ],
                None,
            ),
        }
    }

    /// The dock's Open menu of finished download `id` (plan 13a's, `dialogs::Opens::menu`).
    fn open_file_entries(&self, id: u64) -> Vec<MenuEntry<Cmd>> {
        let (Some(i), Some(opens)) = (
            self.listed_items().find(|i| i.id == id),
            self.docked_opens(id),
        ) else {
            // Not looked at yet: a file is there to open with a program.
            return vec![MenuEntry::Item(
                "Open &with...",
                Cmd::OpenListedWith,
                true,
                false,
            )];
        };
        let there = !matches!(
            self.docked_main(id),
            Some(views::MainFile::Gone(_) | views::MainFile::FolderGone(_))
        );
        let p = self.ui_ctx.layer_painter(egui::LayerId::background());
        opens.menu(
            &p,
            &i.dest,
            (there, there),
            Cmd::OpenListed,
            (Cmd::OpenListedWith, Cmd::None),
        )
    }

    /// Right-click on the list's blank space: what applies to the whole list (IDM greys the
    /// download menu there).
    fn blank_entries(&self) -> Vec<MenuEntry<Cmd>> {
        use MenuEntry::{Item as I, Sep};
        vec![
            I("Add &new download...", Cmd::AddUrl, true, false),
            Sep,
            I(
                "Select &all",
                Cmd::SelectAll,
                !self.shown_ids().is_empty(),
                false,
            ),
            Self::arrange_menu(self.sort_in_use()),
            Sep,
            I(
                "&Delete completed",
                Cmd::DeleteCompleted,
                self.items.iter().any(|i| i.status == Status::Complete),
                false,
            ),
        ]
    }

    /// The row menu (plan 14a). On one row: its state's first command (Stop, Resume, its error's
    /// primary with Retry after it, Stop sharing, Open, or Open folder without a main file),
    /// Open folder, Start sharing for a finished torrent stopped by hand, the queue items, Copy
    /// address or Copy magnet link, the app's other commands where they apply, Delete and Delete
    /// with files (greyed while it runs). On a selection of several: what the rows allow,
    /// together (the selection bar's union), the commands for one greyed. A torrent's
    /// own commands are in the dock's Files and Trackers tabs (14c).
    fn item_entries(&self, id: Option<u64>) -> Vec<MenuEntry<Cmd>> {
        use MenuEntry::{Item as I, Sep, Sub};
        let chosen = if id.is_some() {
            self.chosen(id)
        } else {
            Vec::new()
        };
        let any_idle = chosen.iter().any(|i| !self.runs(i));
        let share = |on: bool| chosen.iter().any(|i| self.can_share(i, on));
        let movable = chosen.iter().any(|i| can_move(i));
        let extractable = chosen.iter().any(|i| {
            i.status == Status::Complete
                && i.torrent.is_none()
                && i.video.is_none()
                && crate::extractq::archive_name(&i.file_name)
        });
        let queue_items = |entries: &mut Vec<MenuEntry<Cmd>>| {
            let (queued, free): (Vec<&Item>, Vec<&Item>) =
                chosen.iter().partition(|i| self.in_queue(i));
            if !queued.is_empty() {
                let to = self.queue_targets(&queued, Cmd::MoveToQueue);
                entries.push(Sub(crate::i18n::mark("Move to queue"), !to.is_empty(), to));
                entries.push(I("Remove from queue", Cmd::RemoveFromQueue, true, false));
            }
            if !free.is_empty() {
                let to = self.queue_targets(&free, Cmd::AddToQueue);
                entries.push(Sub(crate::i18n::mark("Add to queue"), !to.is_empty(), to));
            }
        };
        if chosen.len() > 1 {
            let bar = views::bar_cmds(&self.picked(&chosen));
            let mut e = vec![
                I("Stop", Cmd::Stop, bar.stop, false),
                I("Resume", Cmd::Resume, bar.resume, false),
            ];
            if bar.stop_sharing {
                e.push(I(
                    "Stop sharing",
                    Cmd::TorrentSharing(false),
                    share(false),
                    false,
                ));
            }
            if chosen.iter().any(|i| self.unshared(i)) {
                e.push(I(
                    "Start sharing",
                    Cmd::TorrentSharing(true),
                    share(true),
                    false,
                ));
            }
            e.push(I("Open folder", Cmd::OpenFolder, true, false));
            e.push(Sep);
            queue_items(&mut e);
            e.extend([
                I(
                    "Copy address",
                    Cmd::CopyAddress,
                    chosen.iter().any(|i| has_address(i)),
                    false,
                ),
                Sep,
                // i18n: verb: opens the downloaded file
                I("Open", Cmd::Open, false, false),
                I("Open with...", Cmd::OpenWith, false, false),
                I("Move/Rename... (Ctrl-M)", Cmd::MoveRename, movable, false),
                // i18n: verb: download the file again from the start
                I("Redownload", Cmd::Redownload, false, false),
                I("Verify checksum...", Cmd::VerifyChecksum, false, false),
                // i18n: verb: unpack the downloaded archive (zip, 7z, rar) into its folder
                I("Extract", Cmd::Extract, extractable, false),
                I(
                    "Refresh download address...",
                    Cmd::RefreshAddress,
                    false,
                    false,
                ),
                // i18n: noun: opens the download's Properties window
                I("Properties", Cmd::Properties, false, false),
                Sep,
                // i18n: verb: removes the downloads from the list (the idle ones)
                I("Delete", Cmd::Remove, bar.delete, false),
                // i18n: verb: removes the downloads from the list and their files from the disk
                I("Delete with files", Cmd::RemoveWithFiles, bar.delete, false),
            ]);
            return e;
        }
        let Some(&it) = chosen.first() else {
            return Vec::new();
        };
        let state = self.state(it);
        let main = self.main_files.get(&it.id);
        let first = views::primary(state, main);
        let cmd_of = |c: views::RowCmd| row_cmd(c);
        let label_of = |c: views::RowCmd| match c {
            views::RowCmd::Retry => crate::i18n::mark("Retry"),
            c => c.label(),
        };
        let gone = matches!(
            main,
            Some(views::MainFile::Gone(_) | views::MainFile::FolderGone(_))
        );
        let first_on = first != views::RowCmd::StopSharing || share(false);
        let mut e = vec![I(label_of(first), cmd_of(first), first_on, false)];
        // An error whose primary isn't Retry: Retry second (today's Resume).
        if state.is_error() && first != views::RowCmd::Retry && it.can_start() {
            e.push(I("Retry", Cmd::Resume, true, false));
        }
        // A file moved or deleted: Open stays, greyed.
        if state == State::Complete && gone {
            e.push(I("Open", Cmd::Open, false, false));
        }
        // A finished gallery fetches the files not there yet (#58).
        if state == State::Complete && it.gallery.is_some() {
            e.push(I("Resume", Cmd::Resume, true, false));
        }
        if first != views::RowCmd::OpenFolder {
            e.push(I("Open folder", Cmd::OpenFolder, true, false));
        }
        if self.unshared(it) {
            // i18n: a finished torrent stopped sharing by hand: share it with other peers again
            e.push(I(
                "Start sharing",
                Cmd::TorrentSharing(true),
                share(true),
                false,
            ));
        }
        e.push(Sep);
        queue_items(&mut e);
        if it.torrent.is_some() {
            e.push(I("Copy magnet link", Cmd::TorrentCopyMagnet, true, false));
        } else if has_address(it) {
            // i18n: right-click menu: copy the selected downloads' web addresses
            e.push(I("Copy address", Cmd::CopyAddress, true, false));
        }
        e.push(Sep);
        let waiting_or_failed =
            matches!(state, State::Stopped | State::Waiting) || state.is_error();
        if waiting_or_failed && first != views::RowCmd::RefreshAddress {
            e.push(I(
                "Refresh download address...",
                Cmd::RefreshAddress,
                true,
                false,
            ));
        }
        if state == State::Complete || state == State::Sharing {
            e.push(I("Open with...", Cmd::OpenWith, !gone, false));
        }
        e.push(I(
            "Move/Rename... (Ctrl-M)",
            Cmd::MoveRename,
            movable,
            false,
        ));
        if self.can_redownload(it.id) {
            e.push(I("Redownload", Cmd::Redownload, true, false));
        }
        e.push(I("Verify checksum...", Cmd::VerifyChecksum, true, false));
        if extractable {
            e.push(I("Extract", Cmd::Extract, true, false));
        }
        e.push(I("Properties", Cmd::Properties, true, false));
        e.push(Sep);
        // A running download can't be deleted ("Stop it first"); a sharing torrent can.
        e.push(I("Delete", Cmd::Remove, any_idle, false));
        e.push(I(
            "Delete with files",
            Cmd::RemoveWithFiles,
            any_idle,
            false,
        ));
        e
    }

    fn in_queue(&self, i: &Item) -> bool {
        self.queues.iter().any(|q| q.items.contains(&i.id))
    }

    /// The queues `chosen` can go to: each one they aren't all in already; finished files (and
    /// sharing torrents) only to synchronization queues. `cmd` takes them there. No New queue...
    /// (the Scheduler's).
    fn queue_targets(&self, chosen: &[&Item], cmd: fn(usize) -> Cmd) -> Vec<MenuEntry<Cmd>> {
        let any = !chosen.is_empty();
        let all_done = any && chosen.iter().all(|i| i.status == Status::Complete);
        let queue_of = |q: &Queue| any && chosen.iter().all(|i| q.items.contains(&i.id));
        self.queues
            .iter()
            .enumerate()
            .filter(|(_, q)| !queue_of(q) && (!all_done || q.sync))
            .map(|(q, queue)| {
                MenuEntry::Item(
                    crate::chrome::label(&crate::i18n::t(&queue.name).replace('&', "&&")),
                    cmd(q),
                    true,
                    false,
                )
            })
            .collect()
    }

    /// The selection bar's and the multi-row menu's view of each of `chosen`.
    fn picked(&self, chosen: &[&Item]) -> Vec<views::Picked> {
        chosen
            .iter()
            .map(|i| {
                let state = self.state(i);
                views::Picked {
                    running: self.runs(i),
                    can_start: i.can_start(),
                    sharing: state == State::Sharing,
                    in_queue: self.in_queue(i),
                    unfinished: !matches!(state, State::Complete | State::Sharing),
                    cant_resume: views::cant_resume(i),
                }
            })
            .collect()
    }

    /// The Type menu: its four radio items ([`MenuFacts::hint`] gives each its count).
    fn type_entries(&self) -> Vec<MenuEntry<Cmd>> {
        TypeFilter::ALL
            .iter()
            .map(|t| {
                MenuEntry::Radio(
                    t.label(),
                    Cmd::SetType(*t),
                    true,
                    self.settings.type_filter == *t,
                )
            })
            .collect()
    }

    // ---- painting --------------------------------------------------------------------------

    fn open_popup(&mut self, kind: Popup, at: Pos2) {
        self.open_popup_at(kind, MenuAt::Point(at));
    }

    /// Display options, the search's dropdown and Stop's question closed, as another menu or popover opens (one is open
    /// at a time; a screen reader's click has no press to close them). The question's answer is
    /// Keep downloading.
    fn close_popovers(&mut self) {
        let ctx = self.ui_ctx.clone();
        self.close_popover(&ctx, self.display);
        self.display = None;
        self.find_bar.open = false;
        self.close_popover(&ctx, self.confirm_stop.as_ref().map(|a| a.at));
        self.stop_answered(false);
    }

    /// Opens a popup menu; what else was open closes.
    fn open_popup_at(&mut self, kind: Popup, at: MenuAt) {
        self.close_popovers();
        self.open_menu = None;
        self.popup_serial += 1;
        self.popup = Some((kind, at, self.popup_serial));
    }

    /// Something floats over the list with the keys: a menu, Display options, Stop's question.
    fn floating(&self) -> bool {
        self.popup.is_some()
            || self.open_menu.is_some()
            || self.display.is_some()
            || self.confirm_stop.is_some()
    }

    /// Whether the main window's title bar is ours this frame (Windows: a style theme's, #45):
    /// the frame is switched to ours or back as the theme changes.
    fn sync_frame(&mut self, ui: &Ui) -> bool {
        let want = crate::dialogs::drawn_captions();
        if self.drawn_frame != Some(want)
            && let Some(h) = crate::win32::drawn_frame(crate::MAIN_TITLE, want)
        {
            self.drawn_frame = Some(want);
            self.main_hwnd = Some(h);
            ui.ctx().request_repaint();
        }
        want && self.drawn_frame == Some(true)
    }

    /// The main window's drawn title bar (`drawn`: [`Self::sync_frame`]) at the top of `full`;
    /// returns what is left for the layout, and the bar (its parts, for
    /// [`Self::publish_caption`]). Graphite's keeps `reserve` after its title for the menus and
    /// Find (plan 05b).
    fn drawn_caption(
        &mut self,
        ui: &mut Ui,
        layout: &chrome::Layout,
        full: egui::Rect,
        drawn: bool,
        reserve: f32,
    ) -> (egui::Rect, Option<crate::winui::caption::TitleBar>) {
        use crate::winui::caption::{self, CaptionButton};
        if !drawn {
            return (full, None);
        }
        let caption_h = layout.caption_h;
        let rect = egui::Rect::from_min_size(full.min, egui::vec2(full.width(), caption_h));
        if let Some(h) = self.main_hwnd {
            let m = crate::win32::max_button_state(h);
            caption::frame_maximize(m.hot, m.pressed);
        }
        let buttons = [
            (CaptionButton::Close, true),
            (CaptionButton::Maximize, true),
            (CaptionButton::Minimize, true),
        ];
        let bar = if layout.menus_in_caption {
            caption::main_bar(ui, rect, crate::MAIN_TITLE, &buttons, reserve)
        } else {
            caption::title_bar(ui, rect, crate::MAIN_TITLE, &buttons)
        };
        if let Some(h) = self.main_hwnd {
            // The sizing frame above the bar (Windows 11, #208) in the bar's colour.
            crate::win32::caption_colour(h, [bar.top.r(), bar.top.g(), bar.top.b()]);
        }
        let ctx = ui.ctx();
        match bar.pressed {
            Some(CaptionButton::Close) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Some(CaptionButton::Minimize) => crate::dialogs::minimize(ctx, self.main_hwnd),
            Some(CaptionButton::Maximize) => match self.main_hwnd {
                // The system's command, as the frame's own Maximize sends it (upstream 874).
                Some(h) => crate::win32::toggle_maximized(h),
                None => {
                    let max = ctx.input(|i| i.viewport().maximized) == Some(true);
                    ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!max));
                }
            },
            _ => {}
        }
        let rest =
            egui::Rect::from_min_max(egui::pos2(full.min.x, full.min.y + caption_h), full.max);
        (rest, Some(bar))
    }

    /// Tell the window's hit test where the drawn bar's parts are (client pixels from `origin`,
    /// the window's top-left): its icon, its buttons, and `more` (screen rects in points) that
    /// are the client's too, Graphite's menu titles and Find. The rest of the bar drags the
    /// window. Maximize stays the second button, answered as the system's.
    fn publish_caption(
        &self,
        ui: &Ui,
        layout: &chrome::Layout,
        origin: Pos2,
        bar: &crate::winui::caption::TitleBar,
        more: &[egui::Rect],
    ) {
        let Some(h) = self.main_hwnd else { return };
        let ppp = ui.ctx().pixels_per_point();
        let px = |r: egui::Rect| {
            let (a, b) = ((r.min - origin) * ppp, (r.max - origin) * ppp);
            [
                a.x.round() as i32,
                a.y.round() as i32,
                b.x.round() as i32,
                b.y.round() as i32,
            ]
        };
        crate::win32::set_caption_hits(
            h,
            crate::win32::CaptionHits {
                strip_h: (layout.caption_h * ppp).round() as i32,
                icon: px(bar.icon),
                buttons: bar.buttons.iter().chain(more).map(|r| px(*r)).collect(),
                max_button: Some(1),
            },
        );
    }
    /// The title bar's search field (`field`, English), where it fits: what it asks goes in
    /// `chosen`, or happens here (Escape gives the list the keys).
    fn find_field(
        &mut self,
        ui: &mut Ui,
        field: Option<egui::Rect>,
        key: &str,
        chosen: &mut Option<(Cmd, Option<u64>)>,
    ) {
        if let Some(rc) = field {
            let was_open = self.find_bar.open;
            match crate::find::field(ui, rc, key, &mut self.find_bar, &mut self.find) {
                Some(crate::find::Event::Next) => *chosen = Some((Cmd::FindNext, None)),
                Some(crate::find::Event::Previous) => *chosen = Some((Cmd::FindPrevious, None)),
                Some(crate::find::Event::Leave) => {
                    self.list_stop = crate::panes::Stop::List;
                    self.list.set_keys(true);
                }
                None => {}
            }
            if self.find_bar.open && !was_open {
                self.close_popovers();
                self.popup = None;
                self.open_menu = None;
                self.find_bar.open = true;
            }
            // A click in the field takes the keys from the list (its selection goes grey).
            if ui.ctx().memory(|m| m.has_focus(crate::find::field_id())) {
                self.list.set_keys(false);
            }
        } else if self.find_bar.hidden(&mut self.find) {
            // It had the keys: the list takes them back (arrows, Delete, Enter).
            ui.ctx()
                .memory_mut(|m| m.surrender_focus(crate::find::field_id()));
            self.list_stop = crate::panes::Stop::List;
            self.list.set_keys(true);
        }
    }

    /// The list's popover that is open.
    fn popover(&self) -> Option<crate::listbars::Popover> {
        let asked = self.confirm_stop.as_ref().map(|a| a.at);
        asked
            .filter(|_| self.settings_page.is_none())
            .or(self.display)
    }

    /// What the Tab rotation reads this frame (`panes::tab_keys`).
    fn tab_state(&self) -> crate::panes::TabState {
        crate::panes::TabState {
            paste: self.settings.show_paste_bar,
            bar: self.selection.ids().len() > 1,
            stop: self.list_stop,
            menu_open: self.popup.is_some() || self.open_menu.is_some(),
            // The search's dropdown, Display options and Stop's question go round their controls.
            filter_open: self.find_bar.open || self.popover().is_some(),
            filter_ends: self.popover().map_or(self.find_bar.ends, |p| p.ends),
            dock: self.dock_now.at.is_some() && self.settings_page.is_none(),
            dock_ends: self
                .dock_now
                .ids
                .first()
                .copied()
                .zip(self.dock_now.ids.last().copied()),
            in_dock: self.in_dock(&self.ui_ctx),
        }
    }

    /// The Tab stop that has the keys now: the paste field when it has egui's focus, else the
    /// list pane's stop that has them.
    fn current_stop(&self, ctx: &egui::Context) -> crate::panes::Stop {
        crate::panes::current_stop(ctx, &self.tab_state())
    }

    /// `stop` (the toolbar or the title bar, drawn on Options' page too) has the keys: F6 went
    /// there, the list is shown, no menu is open and no widget has egui's focus.
    fn bar_has_keys(&self, ctx: &egui::Context, stop: crate::panes::Stop) -> bool {
        self.list_stop == stop
            && self.settings_page.is_none()
            && !self.floating()
            && ctx.memory(|m| m.focused().is_none())
    }

    /// Tab and Shift+Tab, F6 and Shift+F6 in the main window (no menu, popup or history list
    /// open): consumed, egui's own focus move cancelled, the next shown stop given the keys
    /// (`panes::tab_keys`): paste field, view tabs, Type, Display options, Sort, list,
    /// selection bar, the dock (its controls in egui's own order); F6 by parts, the toolbar and the title bar among them (plan 14a).
    fn tab_keys(&mut self, ctx: &egui::Context) {
        use crate::panes::Stop;
        let from = self.current_stop(ctx);
        let state = self.tab_state();
        // Shift+Tab goes into the dock at its end.
        let back = ctx.input(|i| i.modifiers.shift && i.key_pressed(egui::Key::Tab));
        let Some(to) = crate::panes::tab_keys(ctx, &mut self.paste, state, from) else {
            return;
        };
        if to != Stop::Paste {
            self.list_stop = to;
        }
        self.list.set_keys(to == Stop::List);
        if to == Stop::Dock {
            use progress::dock::Focus;
            let last = self.dock_now.ids.last().filter(|_| back);
            self.dock_now.focus = Some(last.map_or(Focus::First, |id| Focus::Last(*id)));
        }
        // The keyboard is in use: access letters show (light mode too).
        crate::chrome::show_cues(ctx);
    }

    /// The dock on download `id` (plan 14c): what it looks like is kept from another subject
    /// (its tab), not the other's graph and typed limits. A finished one's files are looked at.
    fn open_dock(&mut self, id: u64) {
        if self.dock != Some(id) {
            self.set_docked_typing();
            self.dock_view = None;
        }
        self.dock = Some(id);
        self.dock_now.from = None;
        self.look_main_file(id);
    }

    /// The dock leaves its download, or isn't drawn: what was typed in it and not reported yet
    /// (a limit, the click that left it being on another row) is set.
    fn set_docked_typing(&mut self) {
        let Some(id) = self.dock else { return };
        let shown = self.dock_view.as_mut().filter(|p| p.id == id);
        let left = shown.map_or(Vec::new(), Progress::left_over);
        // A scene's download isn't one.
        if self.scene.is_none() {
            let ctx = self.ui_ctx.clone();
            for action in left {
                self.progress_action(id, action, &ctx);
            }
        }
    }

    /// The dock closed (Escape, its ×, its row gone): the list takes the keys it had.
    fn close_dock(&mut self) {
        let ctx = self.ui_ctx.clone();
        let had = self.in_dock(&ctx) || self.list_stop == crate::panes::Stop::Dock;
        if had {
            ctx.memory_mut(|m| {
                if let Some(id) = m.focused() {
                    m.surrender_focus(id);
                }
            });
            self.list_stop = crate::panes::Stop::List;
            self.list.set_keys(true);
        }
        self.set_docked_typing();
        (self.dock, self.dock_view) = (None, None);
        self.dock_now = Dock {
            tab: self.dock_now.tab,
            ..Dock::default()
        };
    }

    /// The dock closed by the user (Escape, its ×): the keys go back to its row (plan 14's
    /// Selection), whatever part of the window had them.
    fn close_dock_to_row(&mut self) {
        if let Some(id) = self.dock {
            self.selection.focus_on(id);
        }
        self.close_dock();
        // A text field's too (the paste bar's, Find's): a screen reader closes the dock without
        // moving the keys first. A question open keeps them for its answer.
        if self.confirm_stop.is_none() {
            let ctx = self.ui_ctx.clone();
            self.paste.leave(&ctx);
            ctx.memory_mut(|m| {
                if let Some(id) = m.focused() {
                    m.surrender_focus(id);
                }
            });
        }
        self.list_stop = crate::panes::Stop::List;
        self.list.set_keys(true);
    }

    /// Escape in the main window, nothing else taking it: it closes the dock, then clears the
    /// selection. While a file is `dragged` out of the dock (or was a moment ago) it is the
    /// drag's, which it cancels (#561).
    fn escaped(&mut self, dragged: bool) {
        if dragged {
            return;
        }
        if self.dock.is_some() {
            self.close_dock_to_row();
        } else {
            self.selection.retain(&[]);
        }
    }

    /// One of the dock's controls has egui's focus.
    fn in_dock(&self, ctx: &egui::Context) -> bool {
        self.settings_page.is_none()
            && ctx
                .memory(|m| m.focused())
                .is_some_and(|id| self.dock_now.ids.contains(&id))
    }

    /// A widget has the keys the main window's shortcuts (Delete, Ctrl+C, Ctrl+V) would take:
    /// any but the dock's buttons and tabs.
    fn keys_taken(&self, ctx: &egui::Context) -> bool {
        ctx.memory(|m| m.focused())
            .is_some_and(|id| !self.in_dock(ctx) || egui::TextEdit::load_state(ctx, id).is_some())
    }

    /// A reading at `now` (seconds) for the dock's speed graph.
    fn sample_speed(&mut self, now: f64) {
        if let Some(p) = &mut self.dock_view
            && let Some(i) = self.items.iter().find(|i| i.id == p.id)
        {
            p.sample_speed(now, i);
        }
    }

    /// Download `id`'s `Progress`, for the dock to open on it.
    fn new_dock_view(&self, id: u64) -> Progress {
        let mut pr = Progress::new(id);
        if let Some(scene) = &self.scene {
            scene.dress(&mut pr);
        }
        pr
    }

    /// What the dock's `Progress` is told each frame: the limit its download is under
    /// (upstream issue 1191; `running` downloads share the one for all), its When done,
    /// its debrid service, the torrent session.
    fn feed(&self, p: &mut Progress, running: usize) {
        let item = self.items.iter().find(|i| i.id == p.id);
        p.limit = item.and_then(|i| self.limit_of(i, running));
        p.keep_sharing = self.settings.torrent_keep_sharing
            && item
                .and_then(|i| i.torrent.as_ref())
                .is_some_and(|t| !self.settings.torrent_unshared.contains(&t.hash));
        p.service = item.and_then(|i| i.remote.as_ref()).and_then(|r| {
            let accounts = &self.settings.debrid_accounts;
            let account = accounts.iter().find(|a| a.id == r.account)?;
            Some(account.service.name().to_owned())
        });
        p.when = self.when_done.get(&p.id).copied().unwrap_or((
            progress::when_done_index(self.settings.notify_complete),
            false,
        ));
        if p.host.is_none() {
            p.host = Some(self.torrent_host.clone());
        }
    }

    /// What the dock asked for download `id`, but what closes it.
    fn progress_action(&mut self, id: u64, a: progress::Action, ctx: &egui::Context) {
        // The row menu's commands on this download only, also inside a selection.
        let mut run = |cmd| {
            self.one_row = true;
            self.run(cmd, Some(id), ctx);
        };
        match a {
            progress::Action::None => {}
            progress::Action::WhenDone { choice, force } => {
                self.when_done.insert(id, (choice, force));
            }
            progress::Action::Limit(limit, remember) => {
                let mut helper = false;
                if let Some(item) = self.item(id) {
                    if let Some(l) = item.live.as_ref() {
                        l.dl.set_speed_limit(limit);
                        helper = l.dl.is_helper();
                    }
                    // Remembered, it applies again after a stop or a restart.
                    item.own_limit = if remember { limit } else { None };
                    self.dirty = true;
                }
                // A video or a gallery starts again with it (#708).
                if helper {
                    self.helper_own.insert(id, limit);
                    self.reapply_helper_limits();
                }
            }
            progress::Action::UploadLimit(limit) => {
                if let Some(item) = self.item(id)
                    && let Some(spec) = item.torrent.as_mut()
                {
                    // Kept with the torrent; a Run sets it now, a torrent sharing without
                    // one gets it at the next torrent_tick (torrent_accounts).
                    spec.upload_limit = limit;
                    if let Some(model::Job::Torrent(run)) = item.live.as_ref().map(|l| &l.dl) {
                        run.set_upload_limit(limit);
                    }
                    self.dirty = true;
                }
            }
            progress::Action::Choose { files, all, size } => {
                self.choose_files(id, files, all, size)
            }
            progress::Action::OpenFolder => run(Cmd::OpenFolder),
            progress::Action::CopyAddress => {
                let item = self.items.iter().find(|i| i.id == id);
                if let Some(text) = item.and_then(|i| addresses(&[i])) {
                    crate::copy_text(ctx, text);
                }
            }
            progress::Action::Torrent(c) => {
                use progress::TorrentCmd as T;
                run(match c {
                    T::AddTrackers => Cmd::TorrentAddTrackers,
                    T::AskTrackersAgain => Cmd::TorrentReannounce,
                    T::Recheck => Cmd::TorrentRecheck,
                    T::InOrder => Cmd::TorrentInOrder,
                    T::EndsFirst => Cmd::TorrentEndsFirst,
                    T::CopyMagnet => Cmd::TorrentCopyMagnet,
                });
            }
        }
    }

    /// A scene's own look of the download in its dock (`/show dock:`).
    fn scene_dock(&self, id: u64) -> Option<&crate::listscene::DockLook> {
        self.scene.as_ref()?.docked.as_ref().filter(|d| d.id == id)
    }

    /// What finished download `id`'s look found: its main file or why it can't open, and its
    /// files.
    fn docked_main(&self, id: u64) -> Option<&views::MainFile> {
        match self.scene_dock(id) {
            Some(d) => d.main.as_ref(),
            None => self.main_files.get(&id),
        }
    }

    fn docked_opens(&self, id: u64) -> Option<&dialogs::Opens> {
        match self.scene_dock(id) {
            Some(d) => d.opens.as_ref(),
            None => self.opens.get(&id),
        }
    }

    /// The dock's lines under a finished download's strip: why its file can't open (not while
    /// Open folder looks again: said anew when it is still gone), then its notices.
    fn dock_lines(&self, it: &Item, state: State) -> Vec<String> {
        if !matches!(state, State::Complete | State::Sharing) {
            return Vec::new();
        }
        let why = match self.docked_main(it.id) {
            Some(views::MainFile::Gone(why) | views::MainFile::FolderGone(why))
                if !self.folder_asked.contains(&it.id) =>
            {
                Some(why.clone())
            }
            _ => None,
        };
        why.into_iter().chain(it.notices.iter().cloned()).collect()
    }

    /// The dock's height in a list pane `pane` in size (its width lays the parts out); 0
    /// while it is closed, or a click opened it and may become a double-click ([`Dock::from`]).
    fn dock_height(&mut self, ctx: &egui::Context, pane: egui::Vec2) -> f32 {
        let now = ctx.input(|i| i.time);
        if let Some(wait) = self.dock_now.from.map(|from| from - now)
            && wait > 0.0
        {
            ctx.request_repaint_after(Duration::from_secs_f64(wait));
            return self.dock_now.height.min(pane.y);
        }
        self.dock_now.from = None;
        let Some(it) = self
            .dock
            .and_then(|id| self.listed_items().find(|i| i.id == id))
        else {
            return 0.0;
        };
        let state = self.state(it);
        // Its `Progress` is here before the dock is drawn: what it says takes room.
        let new;
        let pr = match self.dock_view.as_ref().filter(|p| p.id == it.id) {
            Some(pr) => pr,
            None => {
                new = self.new_dock_view(it.id);
                &new
            }
        };
        progress::dock::height(ctx, it, state, &self.dock_lines(it, state), pr, pane)
    }

    /// The dock header's note, a waiting download's detail too: the row's, but where an error
    /// comes from (its reason is under the strip).
    fn dock_note(&self, it: &Item, state: State) -> String {
        if !state.is_error() {
            return self.note(it, state);
        }
        if it.torrent.is_some() {
            return crate::i18n::t("Torrent").to_owned();
        }
        // A debrid download's address is the service's, not where it came from.
        match it.remote {
            Some(_) => String::new(),
            None => crate::i18n::ltr(it.url.host_str().unwrap_or_default()),
        }
    }

    /// The details dock in `rc` (plan 14c): download `self.dock` with the
    /// painters of progress_view.rs (progress::dock). Drawn after the list and the selection bar, so it comes after
    /// them for a screen reader as on screen. Its command goes in `chosen`, for that download
    /// only; the rest of what it asks for is done here.
    fn paint_dock(&mut self, ui: &mut Ui, rc: egui::Rect, chosen: &mut Option<(Cmd, Option<u64>)>) {
        use progress::dock;
        let closed = self.dock_now.at.is_none();
        (self.dock_now.at, self.dock_now.primary) = (None, None);
        let ctx = ui.ctx().clone();
        let Some(id) = self.dock.filter(|_| rc.height() > 0.0) else {
            self.dock_now.ids.clear();
            // Kept for a dock about to be drawn.
            self.dock_now.focus = self.dock_now.focus.filter(|_| self.dock.is_some());
            return;
        };
        let mut pr = self
            .dock_view
            .take_if(|p| p.id == id)
            .unwrap_or_else(|| self.new_dock_view(id));
        self.feed(&mut pr, self.running());
        if let Some(d) = self.scene_dock(id) {
            (pr.limit, pr.service) = (d.limit, d.service.clone());
        }
        // The Enter that opened the dock on its command, held: its repeats don't press the
        // command, and the next one in its place (Resume, Stop, Resume…).
        if self.in_dock(&ctx) {
            crate::chrome::drop_repeats(&ctx);
        }
        // It comes up as it opens (a picture's scene has it there at once).
        let now = ctx.input(|i| i.time);
        if closed && self.scene.is_none() {
            self.dock_now.opened = Some(now);
        }
        let rise = self
            .dock_now
            .opened
            .filter(|_| self.scene.is_none())
            .and_then(|at| dock::rise(&ctx, rc, now - at));
        let mut rising = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("details-dock")
                .max_rect(ui.max_rect()),
        );
        // The same `Ui` once it is there: what is in it keeps its ids.
        let drawn = match rise {
            Some((at, solid)) => {
                // Over the dock's own place only: what is below the pane isn't drawn on.
                let clip = ui
                    .clip_rect()
                    .intersect(winui::rect(rc.with_min_y(rc.top() - 64.0)));
                rising.set_clip_rect(clip);
                rising.multiply_opacity(solid);
                ctx.request_repaint();
                at
            }
            None => {
                self.dock_now.opened = None;
                rc
            }
        };
        let ui = &mut rising;
        // What is drawn after this in the window's layer is the dock's.
        let layer = ui.layer_id();
        let before = ctx.viewport(|v| v.this_pass.widgets.get_layer(layer).count());
        let out = self.listed_items().find(|i| i.id == id).map(|item| {
            let state = self.state(item);
            let input = dock::Input {
                item,
                state,
                note: &self.dock_note(item, state),
                main: self.docked_main(id),
                opens: self.docked_opens(id),
                lines: &self.dock_lines(item, state),
                enabled: state != State::Sharing || self.can_share(item, false),
                tab: self.dock_now.tab,
                focus: self.dock_now.focus,
                menu_open: matches!(self.popup, Some((Popup::OpenFile(_), ..))),
            };
            let out = dock::show(&mut pr, ui, drawn, &input);
            if out.drag && self.scene.is_none() {
                dialogs::drag_out(&ctx, crate::MAIN_TITLE, id, &item.dest);
            }
            out
        });
        self.dock_view = Some(pr);
        self.dock_now.focus = None;
        let Some(out) = out else { return };
        self.dock_now.ids = ctx.viewport(|v| {
            v.this_pass
                .widgets
                .get_layer(layer)
                .skip(before)
                .filter(|w| w.enabled && w.sense.is_focusable())
                .map(|w| w.id)
                .collect()
        });
        self.dock_now.at = Some(winui::rect(rc));
        self.dock_now.primary = Some(out.primary);
        self.dock_now.tab = out.tab;
        if let Some(c) = out.command {
            self.one_row = true;
            *chosen = Some((row_cmd(c), Some(id)));
        }
        if let Some(at) = out.menu {
            self.open_popup_at(Popup::OpenFile(id), MenuAt::Under(at));
        }
        if out.close {
            self.close_dock_to_row();
        }
        // A press in the dock took the keys from the list; its download is the list's. Only with
        // nothing focused (the pointer on a button or an empty part): a control that keeps egui's
        // focus keeps the keys.
        let at = winui::rect(rc);
        let pressed = ctx.input(|i| {
            i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| at.contains(p))
        });
        if pressed
            && ctx.memory(|m| m.focused().is_none())
            && self.list_stop != crate::panes::Stop::Dock
        {
            self.list_stop = crate::panes::Stop::List;
            self.list.set_keys(true);
        }
        // A scene's download isn't one: nothing it asks for is done.
        if self.scene.is_none() {
            self.progress_action(id, out.action, &ctx);
        }
    }

    /// The list pane's header in `pane`'s top band (`listbars::header`): the view tabs with
    /// their counts (one Tab stop: Left / Right go to the next tab and show it), the Type button
    /// (its menu), the pill and Display options. `free`: nothing floats and no widget has the
    /// keys. A command it asks for.
    fn list_header(
        &mut self,
        ui: &mut Ui,
        pane: egui::Rect,
        counts: &views::Counts,
        view: View,
        free: bool,
    ) -> Option<(Cmd, Option<u64>)> {
        use crate::listbars::HeaderEvent;
        use crate::panes::Stop;
        let band = egui::Rect::from_min_size(pane.min, egui::vec2(pane.width(), LIST_HEADER_H));
        let tabs: Vec<(View, usize)> = views::tabs(counts)
            .into_iter()
            .map(|v| (v, counts.tabs[v.index()]))
            .collect();
        let narrow = views::folded(pane.width());
        let mut out = None;
        // The header's keys while it has them.
        let key = |ui: &Ui, k| ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, k));
        let (next, prev) = if winui::rtl() {
            (egui::Key::ArrowLeft, egui::Key::ArrowRight)
        } else {
            (egui::Key::ArrowRight, egui::Key::ArrowLeft)
        };
        let at = tabs.iter().position(|(v, _)| *v == view).unwrap_or(0);
        if free && self.list_stop == Stop::Header {
            let to = if key(ui, next) {
                Some((at + 1).min(tabs.len() - 1))
            } else if key(ui, prev) {
                Some(at.saturating_sub(1))
            } else if key(ui, egui::Key::Home) {
                Some(0)
            } else if key(ui, egui::Key::End) {
                Some(tabs.len() - 1)
            } else {
                None
            };
            if let Some(to) = to.filter(|to| *to != at) {
                out = Some((Cmd::SetView(tabs[to].0), None));
            }
        }
        let running: Vec<(f64, Option<f64>)> = self
            .listed_items()
            .filter(|i| i.status == Status::Downloading && self.runs(i))
            .map(|i| {
                let (rate, left) = self.pace(i, self.state(i));
                (rate.unwrap_or(0.0), left)
            })
            .collect();
        let pill = views::pill(&running, narrow);
        let on_button = free && matches!(self.list_stop, Stop::Type | Stop::Display);
        let press = on_button && (key(ui, egui::Key::Enter) || key(ui, egui::Key::Space));
        let keys_in_use = winui::keyboard_in_use(ui.ctx());
        // Every frame: a press on it isn't one outside its popover, wherever the width puts it.
        let (display_at, ev) = crate::listbars::header(
            ui,
            band,
            &crate::listbars::Header {
                tabs: &tabs,
                view,
                kind: self.settings.type_filter,
                pill: &pill,
                narrow,
                keys: (free && keys_in_use).then_some(self.list_stop),
                press: press.then_some(self.list_stop),
                type_open: matches!(self.popup, Some((Popup::Type, ..))),
                display_open: self.display.is_some(),
            },
        );
        self.display_at = display_at;
        match ev {
            Some(HeaderEvent::Tab(v)) => {
                self.list_stop = Stop::Header;
                out = Some((Cmd::SetView(v), None));
            }
            Some(HeaderEvent::Type(rc)) => {
                self.list_stop = Stop::Type;
                self.open_popup_at(Popup::Type, MenuAt::Under(rc));
            }
            Some(HeaderEvent::Display) => {
                self.list_stop = Stop::Display;
                // Its own press closes it, as a menu's title does.
                let opens = self.display.is_none();
                self.close_popovers();
                self.display = opens.then(Default::default);
                self.popup = None;
                self.open_menu = None;
            }
            None => {}
        }
        out
    }

    /// The selection bar floating over the bottom of `area`, two or more rows selected
    /// (`listbars::selection_bar`): "N selected", then what the rows allow together
    /// (views::bar_cmds), Delete (the idle ones; greyed "Stop them first" while all of them run)
    /// and Clear the selection. One Tab stop: Left / Right move, Enter or Space press.
    fn selection_bar(
        &mut self,
        ui: &mut Ui,
        area: egui::Rect,
        free: bool,
    ) -> Option<(Cmd, Option<u64>)> {
        use crate::listbars::BarButton;
        let chosen = self.chosen(None);
        let n = chosen.len();
        let queues_open = matches!(self.popup, Some((Popup::BarQueues, ..)));
        let can = views::bar_cmds(&self.picked(&chosen));
        let mut cmds: Vec<Cmd> = Vec::new();
        let mut buttons: Vec<BarButton> = Vec::new();
        let mut add = |cmd: Cmd, icon, label, on| {
            cmds.push(cmd);
            buttons.push(BarButton {
                icon,
                label,
                on,
                tip: None,
                danger: false,
                menu: None,
            });
        };
        if can.stop {
            add(Cmd::Stop, "tb-stop", "Stop", true);
        }
        if can.resume {
            add(Cmd::Resume, "tb-resume", "Resume", true);
        }
        if can.stop_sharing {
            let on = chosen.iter().any(|i| self.can_share(i, false));
            let cmd = Cmd::TorrentSharing(false);
            add(cmd, "tb-stop", "Stop sharing", on);
        }
        if can.remove_from_queue {
            let cmd = Cmd::RemoveFromQueue;
            add(cmd, "cat-queues", "Remove from queue", true);
        }
        if can.add_to_queue {
            // i18n: the selection bar: a menu of the queues the selected downloads can go to
            add(Cmd::None, "cat-queues", "Add to queue...", true);
        }
        add(Cmd::Remove, "tb-delete", "Delete", can.delete);
        // i18n: the selection bar's last button: nothing selected any more
        let clear = Cmd::ClearSelection;
        add(clear, "ui-close", "Clear the selection", true);
        for (cmd, b) in cmds.iter().zip(&mut buttons) {
            b.menu = (*cmd == Cmd::None).then_some(queues_open);
            b.danger = *cmd == Cmd::Remove;
            if b.danger {
                b.tip = Some(if b.on {
                    // i18n: the selection bar's Delete: what it deletes
                    crate::i18n::mark("Deletes the ones not downloading")
                } else {
                    // i18n: why Delete is greyed: every selected download runs
                    crate::i18n::mark("Stop them first")
                });
            }
        }
        self.bar_focus = self.bar_focus.min(buttons.len() - 1);
        let keys = free && self.list_stop == crate::panes::Stop::Bar;
        let mut pressed = None;
        if keys {
            self.bar_focus = bar_step(ui, self.bar_focus, buttons.len());
            let key = |k| ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, k));
            if (key(egui::Key::Enter) || key(egui::Key::Space)) && buttons[self.bar_focus].on {
                pressed = Some(self.bar_focus);
            }
        }
        let ring = (keys && winui::keyboard_in_use(ui.ctx())).then_some(self.bar_focus);
        let bar = crate::listbars::selection_bar(ui, area, n, &buttons, ring);
        self.list.covered.push(bar.rc);
        self.bar_places = cmds
            .iter()
            .copied()
            .zip(bar.buttons.iter().copied())
            .collect();
        let k = pressed.or(bar.pressed)?;
        self.list_stop = crate::panes::Stop::Bar;
        self.bar_focus = k;
        match cmds[k] {
            Cmd::None => {
                self.open_popup_at(Popup::BarQueues, MenuAt::Over(bar.buttons[k]));
                None
            }
            cmd => Some((cmd, None)),
        }
    }

    /// Display options while they are open, over the list in `pane`.
    fn display_popover(&mut self, ctx: &egui::Context, pane: egui::Rect) -> Option<Cmd> {
        use crate::listbars::{Display, DisplayCmd, display_options};
        let now = Display {
            density: self.settings.row_density,
            columns: self.settings.list_columns,
            room: views::room_for(pane.width()),
            show_finished: self.settings.show_finished,
        };
        let opener = self.display_at;
        let (cmd, close) = display_options(ctx, self.display.as_mut()?, opener, pane, now);
        self.list
            .covered
            .extend(self.display.and_then(|pop| pop.rc));
        if let Some(how) = close {
            self.close_popover(ctx, self.display);
            self.display = None;
            if how == crate::listbars::Close::Back {
                self.list_stop = crate::panes::Stop::Display;
                self.list.set_keys(false);
            }
        }
        cmd.map(|c| match c {
            DisplayCmd::Density(d) => Cmd::Density(d),
            DisplayCmd::Column(slot) => Cmd::ToggleListColumn(slot),
            DisplayCmd::ShowFinished => Cmd::ToggleShowFinished,
        })
    }

    /// egui's focus off a popover's controls as it closes: the stop that opened it has the keys.
    fn close_popover(&self, ctx: &egui::Context, pop: Option<crate::listbars::Popover>) {
        if let Some(keys) = pop.and_then(|p| p.keys) {
            ctx.memory_mut(|m| m.surrender_focus(keys));
        }
    }

    /// The can't-resume question at the Stop that was pressed: its row's, the selection bar's,
    /// or the middle of the list for a row out of sight. Gone when nothing it asks about runs
    /// any more.
    fn stop_question(
        &mut self,
        ctx: &egui::Context,
        pane: egui::Rect,
        ids: &[u64],
        rows: &[list::Row],
    ) {
        let Some(mut asked) = self.confirm_stop.take() else {
            return;
        };
        let runs = |id: &u64| self.listed_items().any(|i| i.id == *id && self.runs(i));
        if !asked.ask.iter().any(runs) {
            self.close_popover(ctx, Some(asked.at));
            // The others were to stop whatever the answer.
            self.confirm_stop = Some(asked);
            self.stop_answered(false);
            return;
        }
        let one = (!asked.at_bar).then(|| asked.ask[0]);
        // In the dock, at its command.
        let docked = one
            .filter(|id| self.dock == Some(*id))
            .and(self.dock_now.primary);
        let stop = match one {
            Some(_) if docked.is_some() => docked,
            Some(id) => ids.iter().position(|x| *x == id).and_then(|k| {
                let n = rows[k].commands.len();
                self.list.first_command(k, n).map(winui::rect)
            }),
            None => self
                .bar_places
                .iter()
                .find(|(c, _)| *c == Cmd::Stop)
                .map(|(_, rc)| *rc),
        };
        let stop = stop.unwrap_or_else(|| {
            egui::Rect::from_center_size(winui::rect(pane).center(), egui::Vec2::ZERO)
        });
        let answer = crate::listbars::cant_resume(ctx, &mut asked.at, stop, pane, &asked.text);
        let pop = asked.at;
        self.list.covered.extend(pop.rc);
        self.confirm_stop = Some(asked);
        if let Some((anyway, how)) = answer {
            self.close_popover(ctx, Some(pop));
            if let (crate::listbars::Close::Back, Some(asked)) = (how, &self.confirm_stop) {
                use crate::panes::Stop;
                // The dock closed or on another download meanwhile (a screen reader's): the list.
                let from = match asked.from {
                    Stop::Dock if self.dock != asked.ask.first().copied() => Stop::List,
                    from => from,
                };
                self.list_stop = from;
                self.list.set_keys(from == Stop::List);
                if from == Stop::Dock {
                    self.dock_now.focus = Some(progress::dock::Focus::Primary);
                }
            }
            self.stop_answered(anyway);
        }
    }

    fn paint(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let full = ui.max_rect();
        // The client area, laid out from the right in a right-to-left interface (winui).
        let _surface = winui::Surface::enter(full.min.x, full.max.x);
        // Where every band and pane goes this frame (chrome::Layout).
        let drawn = self.sync_frame(ui);
        // The paste bar's band under the toolbar (plan 06).
        let layout = chrome::Layout::current(drawn).with_panes(self.settings.show_paste_bar);
        let window_min = full.min;
        // Graphite's title bar keeps room after its title for the menus and Find (plan 05b).
        let find_key = chrome::key_label(Cmd::Find.hint().unwrap_or("Ctrl+F"));
        // The menu titles' places once a frame (measured at 0, 0; moved where they go).
        let rel_titles = if layout.menus_in_caption {
            chrome::caption_titles(ui.painter(), 0.0, 0.0)
        } else {
            Vec::new()
        };
        let reserve = if layout.menus_in_caption {
            chrome::caption_menus_width(&rel_titles) + crate::find::FIELD_MIN + 32.0
        } else {
            0.0
        };
        // A style theme's title bar, drawn above the layout (Windows; #45), mirrored right to
        // left as the dialogs'.
        let (full, bar) = self.drawn_caption(ui, &layout, full, drawn, reserve);
        let o = full.min;
        let (w, h) = (full.width(), full.height());
        let mut chosen: Option<(Cmd, Option<u64>)> = None;

        // The menu bar from the keyboard: F10 or Alt pressed alone opens its first menu, Alt and a
        // menu's underlined letter that menu.
        // A focused button or list (Tab, a screen reader, #328) leaves these keys to the menu bar;
        // only a text box keeps them, but for the paste field while it is empty (plan 06).
        let focused = ctx.memory(|m| m.focused());
        let on_paste = focused == Some(crate::panes::paste_field_id());
        let typing = menu_keys_blocked(
            focused.is_some_and(|id| egui::TextEdit::load_state(&ctx, id).is_some()),
            on_paste,
            self.paste.text.is_empty(),
        );
        // Options' page has the list's place: what was open over the list isn't there.
        if self.settings_page.is_some() && self.display.is_some() {
            self.close_popover(&ctx, self.display);
            self.display = None;
        }
        if !self.floating() && !typing {
            let labels: Vec<String> = chrome::menus()
                .iter()
                .map(|(l, ..)| chrome::menu_letter(l))
                .collect();
            let (alt, other, f10, letter) = ctx.input(|i| {
                let mut letter = None;
                let mut other = false;
                for e in &i.events {
                    match e {
                        egui::Event::Key {
                            key,
                            pressed: true,
                            modifiers,
                            ..
                        } => {
                            other = true;
                            if modifiers.alt && !modifiers.ctrl && !modifiers.command {
                                letter = Some(key.name().to_lowercase());
                            }
                        }
                        egui::Event::PointerButton { pressed: true, .. } => other = true,
                        // A letter of another script (Cyrillic, Arabic...) typed with Alt.
                        egui::Event::Text(t) if i.modifiers.alt && !i.modifiers.ctrl => {
                            letter = Some(t.to_lowercase());
                        }
                        _ => {}
                    }
                }
                (
                    i.modifiers.alt,
                    other,
                    i.key_pressed(egui::Key::F10) && i.modifiers.is_none(),
                    letter,
                )
            });
            let mut open = None;
            if alt && !self.alt_down {
                self.alt_alone = true;
                // The keyboard is in use: access letters show (light mode too).
                crate::chrome::show_cues(&ctx);
            }
            if alt && other {
                self.alt_alone = false;
            }
            if !alt && self.alt_down && self.alt_alone {
                open = Some(0);
            }
            if f10 {
                open = Some(0);
            }
            if let Some(l) = letter {
                open = labels.iter().position(|m| *m == l).or(open);
            }
            self.alt_down = alt;
            if let Some(i) = open {
                self.alt_alone = false;
                self.open_menu = chrome::menubar_next(self.open_menu, MenuBarEvent::Open(i));
                chrome::start_keyboard(&ctx, &format!("menu-{i}"));
            }
        } else {
            self.alt_down = false;
            self.alt_alone = false;
        }
        // The empty paste field left these keys to the menus: their letters aren't typed in it.
        if on_paste && !typing {
            take_menu_text(&ctx, self.open_menu.is_some());
        }

        // Tab, F6 and their Shift between the window's stops, before any widget
        // that takes the focus is laid out (egui would give Tab's focus to the first one, the
        // paste field). After the menu keys above, which count Tab as another key (Alt+Tab).
        // Not on Options' page (plan 11a): the list isn't there; Tab goes through
        // the page's controls.
        if self.settings_page.is_none() {
            self.tab_keys(&ctx);
        }

        // Menu bar and its popups: which menu is open is chrome::menubar_next's to say.
        let (event, titles) = match &bar {
            // Graphite: the menus in the title bar after its title, then Find between them and
            // the window's buttons, centred in the room there (the mockup's); both the client's
            // in the window's hit test, the rest of the bar its caption.
            Some(bar) if layout.menus_in_caption => {
                let mid = window_min.y + (layout.caption_h - 1.0) / 2.0;
                let (event, titles) = chrome::caption_menu_bar(
                    ui,
                    &rel_titles,
                    bar.title_end + chrome::CAPTION_MENUS_GAP,
                    mid,
                    self.open_menu,
                );
                let end = titles.last().map_or(bar.title_end, |t| t.right());
                let free = bar.buttons_start - end;
                let mut more: Vec<egui::Rect> = titles.iter().map(|t| winui::rect(*t)).collect();
                let find_rc = crate::find::caption_place(end, free, mid);
                more.extend(find_rc.map(winui::rect));
                self.find_field(ui, find_rc, &find_key, &mut chosen);
                self.publish_caption(ui, &layout, window_min, bar, &more);
                (event, titles)
            }
            bar => {
                if let Some(bar) = bar {
                    self.publish_caption(ui, &layout, window_min, bar, &[]);
                }
                let shown = chrome::menu_bar(ui, &layout, o, w, self.open_menu);
                // The system's title bar: the search field at the menu row's end, as tall as it.
                let h = layout.menu_h - 1.0;
                let field = (w >= 640.0).then(|| {
                    egui::Rect::from_min_size(
                        pos2(o.x + w - 4.0 - crate::find::FIELD_MIN, o.y),
                        egui::vec2(crate::find::FIELD_MIN, h),
                    )
                });
                self.find_field(ui, field, &find_key, &mut chosen);
                shown
            }
        };
        if let Some(event) = event {
            self.open_menu = chrome::menubar_next(self.open_menu, event);
        }
        // F6's title bar stop: Left / Right between the menus, Enter, Space or Down opens one.
        if self.bar_has_keys(&ctx, crate::panes::Stop::Title) && !titles.is_empty() {
            self.title_focus = bar_step(ui, self.title_focus, titles.len());
            let i = self.title_focus;
            winui::focus_ring_round(ui.painter(), winui::rect(titles[i]), 3.0);
            let open = [egui::Key::Enter, egui::Key::Space, egui::Key::ArrowDown]
                .into_iter()
                .any(|k| ui.input_mut(|x| x.consume_key(egui::Modifiers::NONE, k)));
            if open {
                self.open_menu = chrome::menubar_next(self.open_menu, MenuBarEvent::Open(i));
                chrome::start_keyboard(&ctx, &format!("menu-{i}"));
            }
        }
        // Left or Right in an open menu moved on: the stop is at that menu when it shuts.
        if let Some(i) = self.open_menu {
            self.title_focus = i;
            self.close_popovers();
            self.popup = None;
        }
        // A menu opened by Left or Right is drawn in the same pass as the one it replaces (a
        // second turn): on X11 the bar's menus share one window (chrome::menu_viewport), which
        // a pass without a menu would close, a new window opening for the next (#277).
        for _ in 0..2 {
            let Some(i) = self.open_menu else { break };
            let entries = self.menu_entries(i);
            // Under the item's leading edge (the menu's top-right in RTL), on the bar's last row
            // (Graphite's: the title bar's rule).
            let Some(&title) = titles.get(i) else {
                self.open_menu = None;
                break;
            };
            let bottom = if layout.menus_in_caption {
                o.y
            } else {
                title.bottom()
            };
            let at = pos2(winui::mx(title.left()), bottom - 1.0);
            let face = chrome::MenuFace {
                hint: &|c: &Cmd| c.hint(),
                icon: &|c: &Cmd, l: &str| c.menu_icon(l),
                hint_is: &|_| chrome::HintIs::Key,
                danger: &|_| false,
                name: "",
            };
            let id = format!("menu-{i}");
            let event =
                match chrome::popup_with_icons(&ctx, MenuKind::Bar, &id, at, &entries, &face) {
                    PopupResult::Open => None,
                    PopupResult::Neighbor(d) => {
                        let n = chrome::menus().len() as i32;
                        let j = (i as i32 + d).rem_euclid(n) as usize;
                        chrome::start_keyboard(&ctx, &format!("menu-{j}"));
                        Some(MenuBarEvent::Open(j))
                    }
                    PopupResult::Chosen(c) => {
                        chosen = Some((c, None));
                        Some(MenuBarEvent::Chosen)
                    }
                    PopupResult::Dismissed => {
                        // Shut by a press on a title: its click (on release) is `menu_bar`'s. Not
                        // by Escape with the pointer merely resting on the bar.
                        let press = ui.input(|x| {
                            x.pointer.press_origin().filter(|_| x.pointer.any_pressed())
                        });
                        let press_on_title =
                            press.is_some_and(|at| chrome::menubar_title_at(&titles, at).is_some());
                        Some(MenuBarEvent::Dismissed { press_on_title })
                    }
                };
            let neighbor = matches!(event, Some(MenuBarEvent::Open(_)));
            if let Some(event) = event {
                self.open_menu = chrome::menubar_next(self.open_menu, event);
            }
            if !neighbor {
                break;
            }
        }

        // Toolbar — full labels (IDM truncates "Delete Co...", "Start Qu...": user decision).
        let picked = self.chosen(None);
        let running = picked.iter().any(|i| self.runs(i));
        let resumable = picked.iter().any(|i| i.can_start());
        let deletable = picked.iter().any(|i| !self.runs(i));
        let can_stop_all = self.can_stop_all();
        let any_complete = self.items.iter().any(|i| i.status == Status::Complete);
        let buttons = [
            // i18n: verb: the toolbar's Add (links, magnets, .torrent files, video pages)
            (Icon::Add, "Add", true, Cmd::AddUrl),
            // i18n: verb: continue the selected downloads
            (Icon::Resume, "Resume", resumable, Cmd::Resume),
            // i18n: verb: stop the selected downloads
            (Icon::Stop, "Stop", running, Cmd::Stop),
            (Icon::StopAll, "Stop all", can_stop_all, Cmd::StopAll),
            // i18n: verb: delete the selected downloads
            (Icon::Delete, "Delete", deletable, Cmd::Remove),
            (
                Icon::DeleteCompleted,
                "Delete completed",
                any_complete,
                Cmd::DeleteCompleted,
            ),
            // i18n: plural noun: opens Options (settings), a page of the main window
            (Icon::Options, "Options", true, Cmd::Options),
            // i18n: noun: the tool that starts and stops queues on time
            (Icon::Scheduler, "Scheduler", true, Cmd::Scheduler),
            (
                Icon::StartQueue,
                "Start queue",
                // The button acts on the main queue (the others: its arrow, the menus).
                self.queues.first().is_some_and(|q| !q.running),
                Cmd::StartQueue(0),
            ),
            (
                Icon::StopQueue,
                "Stop queue",
                self.queues.first().is_some_and(|q| q.running),
                Cmd::StopQueue(0),
            ),
        ];
        let tb: Vec<(Icon, &str, bool)> = buttons.iter().map(|(i, l, e, _)| (*i, *l, *e)).collect();
        // F6's toolbar stop: its buttons.
        let keys = self
            .bar_has_keys(&ctx, crate::panes::Stop::Toolbar)
            .then(|| bar_step(ui, self.toolbar_focus, tb.len()));
        self.toolbar_focus = keys.unwrap_or(self.toolbar_focus);
        match chrome::toolbar(ui, &layout, o, w, &tb, keys) {
            Some(ToolbarEvent::Click(k)) => chosen = Some((buttons[k].3, None)),
            Some(ToolbarEvent::Drop(k, at)) => match buttons[k].0 {
                Icon::Add => self.open_popup(Popup::AddDrop, at),
                icon => self.open_popup(Popup::QueueDrop(matches!(icon, Icon::StartQueue)), at),
            },
            None => {}
        }

        // The paste bar under the toolbar (plan 06a). An accepted address goes on as Add URL's
        // OK sends it, at the end of the frame as every other route.
        let mut pasted: Option<crate::addkind::Bar> = None;
        if self.settings.show_paste_bar {
            // An open menu's keys are the menu's, a popover's its own (the list's rule).
            self.paste.menu_open = self.floating();
            let history = &self.settings.url_history;
            match crate::panes::paste_bar(ui, &layout, o, w, &mut self.paste, history) {
                Some(crate::panes::PasteEvent::Submit) => {
                    pasted = crate::panes::submit(&mut self.paste);
                    // Added: the field gives up the keys and the list takes them, as after
                    // Escape (the new download is there). Rejected, the field keeps them.
                    if pasted.is_some() {
                        self.paste.leave(&ctx);
                        self.list_stop = crate::panes::Stop::List;
                        self.list.set_keys(true);
                    }
                }
                // Escape: the field gave up the keys; the list takes them.
                Some(crate::panes::PasteEvent::Left) => {
                    self.list_stop = crate::panes::Stop::List;
                    self.list.set_keys(true);
                }
                None => {}
            }
        }

        // Add ▾ → Add from the clipboard: the clipboard's answer goes into the paste bar (or the
        // Add window) whether the list or Options' page is shown; the bar is drawn on both.
        if let Some(clip) = self.clip_paste.take() {
            self.take_pasted(&clip);
        }

        // Options' page in the panes' place (plan 11a): the list and the dock
        // aren't drawn, and their keys aren't run (the shortcuts, Ctrl+V, the Tab
        // rotation): Delete or Ctrl+A pressed on the page can't act on a list nobody sees. The
        // toolbar and the menus still act on the selection, as they did beside the Options
        // window (Delete asks first, unless told not to).
        if self.settings_page.is_some() {
            self.set_docked_typing();
            self.paint_settings_page(ui, &layout, (o, w, h), pasted, chosen);
            return;
        }

        // The list pane from the leading edge (plan 14a: the Categories tree went; its views
        // are the header's tabs and Type menu).
        let list_left = layout.tree_left;

        // Its bottom edge is exclusive: IDM's frame's last row one under the pane frame's.
        let pane = egui::Rect::from_min_max(
            pos2(o.x + list_left, o.y + layout.panes_top()),
            pos2(o.x + layout.list_end(w), o.y + layout.list_bottom(h)),
        );
        self.list_width = pane.width();
        let free = !self.floating() && ctx.memory(|m| m.focused().is_none());
        let counts = self.counts();
        let view = views::shown_view(self.settings.saved_view, &counts);
        let header_cmd = self.list_header(ui, pane, &counts, view, free);
        if header_cmd.is_some() {
            chosen = header_cmd;
        }

        // The columns at this width, the sort in use, the rows' height (Display options).
        self.list.shown = views::shown_columns(self.settings.list_columns, pane.width());
        self.list.sort = self.sort_in_use();
        self.list.row_h = list::row_height(self.settings.row_density);
        let (ids, rows) = self.list_rows_in(view);
        // The selection is always within the rows shown: a row hidden by Find, the view, the
        // type, Show finished or a change of state leaves it, its menu closes, and the dock
        // closes when it was its row.
        self.selection.retain(&ids);
        if self.dock.is_some_and(|d| !ids.contains(&d)) {
            self.close_dock();
        }
        if let Some((Popup::OpenFile(id), ..)) = self.popup
            && self.dock != Some(id)
        {
            self.popup = None;
        }
        if let Some((Popup::Item(Some(id)), ..)) = self.popup
            && !ids.contains(&id)
        {
            self.popup = None;
        }
        let (selected, focus) = self.selection.rows(&ids);
        let bar = self.selection.ids().len() > 1;
        // The bar goes with the keys (Clear the selection, a Delete or Stop from it): the list
        // takes them.
        if !bar && self.list_stop == crate::panes::Stop::Bar {
            self.list_stop = crate::panes::Stop::List;
            self.list.set_keys(true);
        }
        // Not while a selection box is dragged: a scroll would move the box's rows, and so the
        // bar, back and forth. Once it is let go. And the bar's room outlives the bar until the
        // user scrolls out of it: the click that ended the bar, the next one and a menu just
        // opened are on rows that mustn't move.
        let room = if self.list.boxing() || (!bar && self.list.past_end()) {
            self.list.room
        } else if bar {
            crate::listbars::BAR_ROOM
        } else {
            list::END_ROOM
        };
        // The bar comes up over the row the keys just went to: the list scrolls it clear.
        let bar_up = bar && !self.list.boxing();
        if bar_up
            && !self.list.bar_up
            && let Some(row) = focus.filter(|k| self.list.row_rect(*k).is_some())
        {
            self.list.scroll_to = Some(row);
        }
        self.list.bar_up = bar_up;
        self.list.room = room;
        // The dock at the pane's bottom; the list keeps the rest. As it opens or grows, its
        // row is scrolled clear of it, unless the user had scrolled that row out of sight.
        let dock_h = self.dock_height(&ctx, pane.size());
        if dock_h > self.dock_now.height
            && let Some(row) = (self.dock)
                .and_then(|d| ids.iter().position(|x| *x == d))
                .filter(|row| self.list.row_rect(*row).is_some())
        {
            self.list.scroll_to = Some(row);
        }
        self.dock_now.height = dock_h;
        let outer = egui::Rect::from_min_max(
            pos2(pane.left(), pane.top() + LIST_HEADER_H),
            pos2(pane.right(), pane.bottom() - dock_h),
        );
        // The dock's controls have the keys while one of them has egui's focus.
        if self.in_dock(&ctx) {
            self.list_stop = crate::panes::Stop::Dock;
            self.list.set_keys(false);
        } else if self.list_stop == crate::panes::Stop::Dock
            && self.dock_now.focus.is_none()
            && !self.floating()
        {
            self.list_stop = crate::panes::Stop::List;
            self.list.set_keys(ctx.memory(|m| m.focused().is_none()));
        }
        self.list.menu_open = self.floating();
        self.list.menu_row = match self.popup {
            Some((Popup::Item(Some(id)), ..)) => ids.iter().position(|x| *x == id),
            _ => None,
        };
        // Another view or type shows from its top (its rows aren't the last one's).
        let now = (view, self.settings.type_filter);
        if self.list_view != now {
            self.list.scroll = 0.0;
            self.list_view = now;
        }
        // The state's tip, the download's recent events: made for the row under the pointer
        // only.
        let items = &self.items;
        let tip = |i: usize| {
            ids.get(i)
                .and_then(|id| items.iter().find(|it| it.id == *id))
                .map_or(String::new(), |it| it.log_lines(12))
        };
        self.list.sort_keys = self.list_stop == crate::panes::Stop::Sort;
        self.list.details = (self.dock)
            .and_then(|d| ids.iter().position(|id| *id == d))
            .map(|row| {
                let drawn = self.dock_now.at.is_some();
                (row, drawn.then(progress::dock::region_id))
            });
        let r = list::show(ui, outer, &mut self.list, &rows, &selected, focus, &tip);
        // What floats over it is drawn after it: its places are this frame's from here.
        self.list.covered.clear();
        self.bar_places.clear();
        if self.list.has_keys() {
            self.list_stop = crate::panes::Stop::List;
        }
        let clicked = ctx.input(|i| i.pointer.any_click());
        if let Some(pick) = r.pick {
            // The dock's subject (plan 14's Selection): a plain click (a screen reader's too)
            // opens it on its row; an arrow, Home, End or a Page key moves it while it is open;
            // Ctrl, Shift and Ctrl+A leave it where it is, as does opening a row's menu (a
            // right-click, More).
            if let crate::selection::Pick::Only(i) = pick
                && let Some(id) = ids.get(i).copied()
                && r.context.is_none()
                && (clicked || r.invoked || self.dock.is_some())
            {
                self.open_dock(id);
                if clicked {
                    self.dock_now.from = Some(ctx.input(|i| i.time) + DOUBLE_CLICK);
                }
            }
            self.selection.apply(pick, &ids);
        }
        if let Some(c) = r.sort {
            chosen = Some((Cmd::SortBy(c), None));
        }
        // A hover command: its own row only, also inside a selection.
        if let Some((row, k)) = r.command
            && let Some(it) = ids
                .get(row)
                .and_then(|id| self.items.iter().find(|i| i.id == *id))
        {
            let state = self.state(it);
            let docked = self.dock == Some(it.id);
            if let Some(c) = views::hover_commands(state, self.main_files.get(&it.id), docked)
                .get(k)
                .copied()
            {
                self.one_row = true;
                chosen = Some((row_cmd(c), Some(it.id)));
            }
        }
        // The row menu closes when the list scrolls (plan 14a).
        if r.scrolled && matches!(self.popup, Some((Popup::Item(_), ..))) {
            self.popup = None;
        }
        if let Some(i) = r.properties {
            self.properties(ids[i]);
        }
        // Enter, and a double-click as Enter (the "On double-click" choice went, plan 14a): a
        // finished download opens its file (its folder without a main file), an unfinished one
        // its dock; the row becomes the dock's subject.
        // With two or more selected, Enter does nothing.
        if let Some(i) = r.enter.or(r.double_clicked)
            && (r.double_clicked.is_some() || self.selection.ids().len() <= 1)
        {
            let id = ids[i];
            self.open_dock(id);
            self.open_item(id);
        }
        // Something droppable over the window: the list is where it goes.
        let dragging = self.drops.over() || ctx.input(|i| !i.raw.hovered_files.is_empty());
        if dragging {
            ui.painter().rect_stroke(
                winui::rect(outer),
                0.0,
                egui::Stroke::new(2.0, winui::accent()),
                egui::StrokeKind::Inside,
            );
        }
        if ids.is_empty() {
            let keys = free && self.list_stop == crate::panes::Stop::List && self.list.has_keys();
            if let Some(cmd) = self.empty_state(ui, r.body.unwrap_or(outer), keys) {
                chosen = Some((cmd, None));
            }
        }
        if bar {
            let area = r.body.unwrap_or(outer);
            if let Some(c) = self.selection_bar(ui, area, free) {
                chosen = Some(c);
            }
        }
        let dock_rc = egui::Rect::from_min_max(pos2(pane.left(), pane.bottom() - dock_h), pane.max);
        self.paint_dock(ui, dock_rc, &mut chosen);
        if let Some(c) = self.display_popover(&ctx, pane) {
            chosen = Some((c, None));
        }
        self.stop_question(&ctx, pane, &ids, &rows);
        if std::mem::take(&mut self.scene_menu)
            && let Some(id) = self.selection.one()
            && let Some(rc) = ids
                .iter()
                .position(|x| *x == id)
                .and_then(|k| self.list.row_rect(k))
        {
            self.open_popup_at(Popup::Item(Some(id)), MenuAt::Row(winui::rect(rc)));
        }
        if r.collapsed && self.dock.is_some() {
            self.close_dock_to_row();
        }
        // Escape (no menu open, nothing focused): the dock, then the selection (plan 14's Keys).
        if free
            && self.list_stop != crate::panes::Stop::Paste
            && chosen.is_none()
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            self.escaped(crate::win32::dragging_out());
        }
        if self.status_strip(ui, &layout, o, w, h, ids.len()) {
            chosen = Some((Cmd::ToggleMode, None));
        }
        if let Some((i, at)) = r.context {
            let to = match i {
                Some(_) => MenuAt::Row(at),
                None => MenuAt::Point(at.min),
            };
            self.open_popup_at(Popup::Item(i.map(|i| ids[i])), to);
        }
        self.popup_menu(&ctx, &mut chosen);
        // The main window's shortcut keys (Ctrl+F, F3, Ctrl+N, Ctrl+M / F2, Delete,
        // Shift+Delete, Ctrl+C), with no menu or popup open.
        if chosen.is_none() && !self.floating() {
            // One of the dock's buttons or tabs leaves them Delete and Ctrl+C: only a text box
            // there keeps those (plan 14's Keys).
            let keys_taken = self.keys_taken(&ctx);
            chosen = ctx
                .input_mut(|i| shortcut_cmd(i, keys_taken))
                .map(|c| (c, None));
        }
        // Ctrl+V with no widget focused, or one of the dock's buttons (and Add ▾ → Add from the clipboard) puts the copied
        // text in the paste bar and gives it the keys; Enter or its button adds it (D13).
        // Several links, or the bar hidden: the Add window lists them.
        let focused = self.keys_taken(&ctx);
        let busy = chosen.is_some() || self.floating();
        if let Some(clip) =
            ctx.input(|i| crate::panes::ctrl_v(true, focused, busy, &i.events).map(str::to_owned))
        {
            self.take_pasted(&clip);
        }
        self.bar_submitted(pasted, &ctx);
        if let Some((c, target)) = chosen {
            self.run(c, target, &ctx);
        }
    }

    /// What the paste bar's Enter or button gave: one address goes where it belongs, several
    /// open the Add window with them (the downloads list's frame and Options' page alike).
    fn bar_submitted(&mut self, pasted: Option<crate::addkind::Bar>, ctx: &egui::Context) {
        match pasted {
            Some(crate::addkind::Bar::One(kind)) => self.add_kind(kind, None, ctx),
            Some(crate::addkind::Bar::Many(_)) => {
                let text = std::mem::take(&mut self.paste.pending);
                self.open_add_with(&text);
            }
            _ => {}
        }
    }

    /// What the open popup menu `kind` says beside its items, and its name.
    fn popup_facts(&self, kind: Popup) -> MenuFacts {
        let mut facts = MenuFacts::default();
        match kind {
            Popup::Type => {
                // i18n: the list's Type menu, to screen readers
                facts.name = crate::i18n::t("Type").to_owned();
                facts.types = Some(self.counts().types);
            }
            Popup::Item(Some(id)) => {
                let chosen = self.chosen(Some(id));
                facts.name = match chosen.as_slice() {
                    [one] => crate::i18n::fmt(
                        // i18n: a row's menu, to screen readers; {name} is the download
                        crate::i18n::t("Actions for {name}"),
                        &[("name", &crate::i18n::isolate(&one.file_name))],
                    ),
                    _ => crate::i18n::tn(
                        chosen.len() as u64,
                        "Actions for {n} download",
                        "Actions for {n} downloads",
                    ),
                };
                if chosen.iter().all(|i| self.runs(i)) {
                    facts.undeletable = Some(match chosen.len() {
                        // i18n: why Delete is greyed in a running download's menu
                        1 => crate::i18n::t("Stop it first"),
                        _ => crate::i18n::t("Stop them first"),
                    });
                }
                // Enter does what the finished row's first item does.
                facts.enter_opens_folder = matches!(
                    chosen.as_slice(),
                    [one] if self.state(one) == State::Complete
                        && views::primary(State::Complete, self.main_files.get(&one.id))
                            == views::RowCmd::OpenFolder
                );
            }
            Popup::OpenFile(id) => {
                let opens = self.docked_opens(id);
                if let Some(i) = self.listed_items().find(|i| i.id == id) {
                    facts.name = crate::i18n::fmt(
                        // i18n: the menu of a finished download's files, to screen readers; {name} is the download
                        crate::i18n::t("More ways to open {name}"),
                        &[("name", &crate::i18n::isolate(&i.file_name))],
                    );
                }
                facts.sizes = opens.map_or(Vec::new(), |o| {
                    (0..o.largest.len()).map(|n| o.menu_size(n)).collect()
                });
            }
            _ => {}
        }
        facts
    }

    /// The context menu open (`self.popup`), if any: what was chosen in it goes to `chosen`.
    fn popup_menu(&mut self, ctx: &egui::Context, chosen: &mut Option<(Cmd, Option<u64>)>) {
        if let Some((kind, at, serial)) = self.popup {
            let (entries, target) = self.popup_entries(kind);
            let facts = self.popup_facts(kind);
            let hint = |c: &Cmd| facts.hint(c);
            let size = || chrome::menu_extent(ctx, MenuKind::Context, &entries, &hint);
            let place = |rc, end, over| chrome::place_at(ctx, rc, size(), end, over);
            let pos = match at {
                MenuAt::Point(p) => p,
                MenuAt::Under(rc) => place(rc, false, false),
                MenuAt::Over(rc) => place(rc, false, true),
                // Over its row rather than over the dock.
                MenuAt::Row(rc) => {
                    let over = self.dock_now.at.is_some_and(|d| {
                        rc.bottom() <= d.top() + 1.0 && rc.bottom() + size().y > d.top()
                    });
                    place(rc, true, over)
                }
            };
            // A menu's corner is its leading one: the right one in a right-to-left interface.
            let pos = match at {
                MenuAt::Point(_) => pos,
                _ if winui::rtl() => pos + egui::vec2(size().x, 0.0),
                _ => pos,
            };
            let face = chrome::MenuFace {
                hint: &hint,
                icon: &|c: &Cmd, l: &str| c.menu_icon(l),
                hint_is: &|c: &Cmd| facts.hint_is(c),
                danger: &|c: &Cmd| matches!(c, Cmd::Remove | Cmd::RemoveWithFiles),
                name: &facts.name,
            };
            let id = format!("popup-{serial}");
            match chrome::popup_with_icons(ctx, MenuKind::Context, &id, pos, &entries, &face) {
                PopupResult::Open | PopupResult::Neighbor(_) => {}
                PopupResult::Chosen(c) => {
                    *chosen = Some((c, target));
                    self.popup = None;
                }
                PopupResult::Dismissed => self.popup = None,
            }
        }
    }

    /// The rest of the main window's frame with Options' page open (plan 11a): the page in the
    /// panes' place, the status strip, a toolbar arrow's menu, then what the bars above asked
    /// for. The page has the keys while no menu is open and the paste and Find fields don't.
    fn paint_settings_page(
        &mut self,
        ui: &mut Ui,
        layout: &chrome::Layout,
        (o, w, h): (Pos2, f32, f32),
        pasted: Option<crate::addkind::Bar>,
        mut chosen: Option<(Cmd, Option<u64>)>,
    ) {
        let ctx = ui.ctx().clone();
        let area = egui::Rect::from_min_max(
            pos2(o.x, o.y + layout.panes_top()),
            pos2(o.x + w, o.y + layout.strip_top(h)),
        );
        let focused = ctx.memory(|m| m.focused());
        let bars = focused
            .is_some_and(|f| f == crate::panes::paste_field_id() || f == crate::find::field_id());
        // Find's dropdown open: its check boxes have the keys (Enter there isn't Save).
        let keys = self.popup.is_none() && self.open_menu.is_none() && !bars && !self.find_bar.open;
        // A text box on the page has the keys: Alt+Left moves its caret by a word, not back.
        let typing = focused.is_some_and(|id| egui::TextEdit::load_state(&ctx, id).is_some());
        let mut actions = Vec::new();
        let mut tools = crate::settingspage::Tools {
            icons: &mut self.icons,
            items: &self.items,
            queues: &self.queues,
            settings: &self.settings,
            wake_error: self.wake.error.as_deref(),
            actions: &mut actions,
        };
        let ev = self
            .settings_page
            .as_mut()
            .and_then(|p| p.show(ui, area, keys, typing, &self.downloads, &mut tools));
        // Save to → Delete (plan 14a): the app's question, its downloads; the draft follows.
        if let Some(c) = self
            .settings_page
            .as_mut()
            .and_then(|p| p.options.take_delete())
        {
            self.confirm_category_delete = Some(dialogs::DeleteCategory::new(c));
        }
        // The Scheduler's Start now and Stop, at once (11b1). Start now applied the
        // Scheduler's draft (its Download limits too): an Options draft without changes is
        // made again from the settings now in force, so Connection shows them.
        let applied = actions
            .iter()
            .any(|a| matches!(a, crate::scheduler::Action::Apply { .. }));
        for a in actions {
            self.scheduler_action(a);
        }
        if applied
            && self
                .settings_page
                .as_ref()
                .is_some_and(|p| !p.options.dirty())
        {
            let page = self.settings_page.as_ref().map_or(0, |p| p.page());
            let fresh = self.options_draft(page);
            let downloads = self.downloads.clone();
            if let Some(p) = &mut self.settings_page {
                p.options = fresh.keep_view(&p.options, true, &downloads);
            }
        }
        let shown = self.shown_ids().len();
        if self.status_strip(ui, layout, o, w, h, shown) {
            chosen = Some((Cmd::ToggleMode, None));
        }
        self.popup_menu(&ctx, &mut chosen);
        if let Some(ev) = ev {
            self.settings_page_event(ev);
        }
        self.bar_submitted(pasted, &ctx);
        if let Some((c, target)) = chosen {
            self.run(c, target, &ctx);
        }
    }

    /// An accepted address from Add URL's OK (and the paste bar, plan 06): remembered for the
    /// Address drop list, then opened where it belongs (`route_of`). A window already open
    /// keeps its own waiting queue, as before.
    fn route_new_url(&mut self, new: dialogs::NewUrl, ctx: &egui::Context) {
        // Every address that goes on is remembered for the Address drop list.
        crate::settings::remember(&mut self.settings.url_history, new.url.as_str());
        self.dirty = true;
        match route_of(&new.url) {
            Route::Magnet => self.open_torrent_dialog(Some(new.url.to_string()), ctx),
            // A .torrent's address (#39): Add torrent fetches it and shows what it holds.
            Route::TorrentUrl => {
                let parts =
                    self.request_parts(&new.url, new.login.as_ref(), &Default::default(), false);
                let remote = crate::torrents::Remote {
                    url: new.url.clone(),
                    parts,
                };
                self.open_torrent_dialog_with(Some(new.url.to_string()), Some(remote), ctx);
            }
            // One video or gallery window at a time: another page waits its turn (several
            // added at once from the Add window).
            Route::VideoPage | Route::GalleryPage
                if self.video_dlg.is_some() || self.gallery_dlg.is_some() =>
            {
                self.pages_waiting.push_back(new);
            }
            // A video's page, not a file (YouTube, Vimeo…): the video window looks it up.
            Route::VideoPage => {
                self.video_dlg =
                    Some(self.video_dialog(Some((new.url.as_str(), Default::default()))));
            }
            // An image gallery's page (Wikimedia Commons, Flickr…): gallery-dl (#58).
            Route::GalleryPage => {
                let dir = self
                    .settings
                    .category_dir(Category::General, &self.downloads);
                self.gallery_dlg =
                    Some(crate::gallerydlg::GalleryDialog::new(dir, new.url.as_str()));
            }
            Route::File => {
                let url = new.url.clone();
                if self.duplicate_gate(&url, || {
                    Pending::Url(dialogs::NewUrl {
                        url: new.url.clone(),
                        login: new.login.clone(),
                    })
                }) {
                    self.open_file_info(new, Default::default(), ctx);
                }
            }
        }
    }

    /// Copied text (Ctrl+V with nothing focused, Add ▾ → Add from the clipboard): into the
    /// Add window when it is open; else into the paste bar when it is shown and the text holds
    /// at most one address; else the Add window opens with it.
    fn take_pasted(&mut self, clip: &str) {
        if let Some(w) = &mut self.add_url {
            w.append(clip);
            return;
        }
        let many = matches!(
            crate::addkind::bar_kind(clip, &|_| true),
            crate::addkind::Bar::Many(_)
        );
        if self.settings.show_paste_bar && !many {
            self.paste.fill(clip);
            // The field takes the keys on the next frame: the list's selection goes grey.
            self.list.set_keys(false);
        } else {
            self.open_add_with(clip);
        }
    }

    /// The Add window with `text` added to it (opened when it isn't).
    fn open_add_with(&mut self, text: &str) {
        match &mut self.add_url {
            Some(w) => w.append(text),
            None => {
                let mut w = AddWindow::with_text(text);
                w.ask = self.settings.add_ask_where;
                self.add_url = Some(w);
            }
        }
    }

    /// What the Add window's Add (or Later) hands on, each item into the flow it has always
    /// had. Links go to Download File Info one after another while "Ask where to save each
    /// one" is on; off, or with Later, they are added at once to their category's folder
    /// (started, or waiting in a queue). Magnets, .torrent files, video and gallery pages and
    /// batch patterns always go to their own window: they ask what to take.
    fn add_items(&mut self, out: crate::adddlg::AddOut, ctx: &egui::Context) {
        let direct = !out.ask || out.later;
        let mut links = Vec::new();
        for kind in out.items {
            match kind {
                crate::addkind::Kind::Link(url) if direct => {
                    crate::settings::remember(&mut self.settings.url_history, url.as_str());
                    links.push(url);
                }
                other => self.add_kind(other, out.login.clone(), ctx),
            }
        }
        if !links.is_empty() {
            let panel = self.settings.queue_panel_later;
            self.add_many(
                links,
                out.login,
                crate::i18n::mark("by Add"),
                !out.later,
                panel,
            );
        }
        self.dirty = true;
    }

    /// One item of Add (or the paste bar) into its flow: an address as Add URL's OK sent it
    /// (`route_new_url`), a .torrent file to Add torrent, a pattern to Batch download.
    fn add_kind(
        &mut self,
        kind: crate::addkind::Kind,
        login: Option<(String, String)>,
        ctx: &egui::Context,
    ) {
        use crate::addkind::Kind;
        match kind {
            Kind::TorrentFile(path) => self.open_torrent_dialog(Some(path), ctx),
            // One Batch download at a time: the next pattern waits its turn.
            Kind::Batch(pattern) => {
                if self.batch.is_none() {
                    self.batch = Some(crate::batch::Batch::with_address(&pattern));
                } else {
                    self.batch_waiting.push_back(pattern);
                }
            }
            Kind::Link(url)
            | Kind::Magnet(url)
            | Kind::TorrentUrl(url)
            | Kind::Video(url)
            | Kind::Gallery(url) => self.route_new_url(dialogs::NewUrl { url, login }, ctx),
        }
    }

    /// Download File Info for an address from Add URL, the browser (`context`) or the command
    /// line. One at a time: another that arrives meanwhile waits its turn (the browser has
    /// already given its own copy up, so none may be dropped).
    fn open_file_info(&mut self, new: dialogs::NewUrl, context: ipc::Command, ctx: &egui::Context) {
        if self.file_info.is_some() {
            self.file_info_waiting.push_back((new, context));
            return;
        }
        let direct = crate::debrid::browser_started(&context);
        let request = self.request_parts(&new.url, new.login.as_ref(), &context, direct);
        let mut fi = FileInfo::new(
            new,
            context,
            request,
            self.debrid_route(),
            self.downloads.clone(),
            self.settings.category_dirs.clone(),
            &self.rt,
            ctx,
        );
        fi.remember = self.settings.change_folder_on_last;
        fi.folders = self.settings.folder_history.clone();
        self.file_info = Some(fi);
    }

    /// Options → Downloads → "If a duplicate download link is added": true when adding `url`
    /// goes on now. 0 asks (`pending` waits), 1 adds it with a numbered name, 2 replaces the
    /// download already there, 3 opens that one (finished) or resumes it.
    fn duplicate_gate(&mut self, url: &url::Url, pending: impl FnOnce() -> Pending) -> bool {
        self.duplicate_gate_by(|i| i.url == *url, pending)
    }

    /// [`Self::duplicate_gate`] for a new download that `same` tells in the list (a video: the
    /// same page in the same quality, [`same_video`]).
    fn duplicate_gate_by(
        &mut self,
        same: impl Fn(&Item) -> bool,
        pending: impl FnOnce() -> Pending,
    ) -> bool {
        if std::mem::take(&mut self.duplicate_cleared) {
            return true;
        }
        let Some((dup, name, status, dest)) = self
            .items
            .iter()
            .find(|i| same(i))
            .map(|i| (i.id, i.file_name.clone(), i.status, i.dest.clone()))
        else {
            return true;
        };
        // Whether its finished file is still there: looked at beside the window, never here
        // (upstream issue 1229); the add waits for the answer, then comes back here with it.
        let gone = match &self.gone_known {
            _ if status != Status::Complete => false,
            Some((id, at, gone)) if *id == dup && *at == dest => *gone,
            _ => {
                self.look_gone(dup, dest, pending());
                return false;
            }
        };
        // #342: its file was moved or deleted, so there is nothing to duplicate: the old row
        // goes and this is an ordinary new download (what yt-dlp left beside a video stays).
        if gone {
            self.replace(dup, false);
            return true;
        }
        match self.settings.duplicate_action {
            1 => true,
            2 => {
                self.overwrite(dup);
                true
            }
            3 => {
                self.open_or_resume(dup);
                false
            }
            _ => {
                // One question at a time; the others wait their turn (a second link while the
                // first was asked was dropped).
                let ask = (dup, pending(), dialogs::Duplicate::new(name));
                if self.duplicate.is_none() {
                    self.duplicate = Some(ask);
                } else {
                    self.duplicates_waiting.push_back(ask);
                }
                false
            }
        }
    }

    /// The user's answer to "Duplicate download link".
    fn resolve_duplicate(
        &mut self,
        dup: u64,
        pending: Pending,
        choice: usize,
        ctx: &egui::Context,
    ) {
        // The one asked about has left the list meanwhile: checked afresh, as if just added
        // (never acted on a row that isn't there).
        if !self.items.iter().any(|i| i.id == dup) {
            self.duplicate_again(pending, ctx);
            return;
        }
        match choice {
            3 => {
                // What was being added is dropped (a video's menu look-up with it).
                self.open_or_resume(dup);
                return;
            }
            2 => self.overwrite(dup),
            _ => {}
        }
        match pending {
            Pending::Command(cmd) => {
                self.duplicate_cleared = true;
                self.handle_command(*cmd, ctx);
                self.duplicate_cleared = false;
            }
            Pending::Url(new) => self.open_file_info(new, Default::default(), ctx),
            Pending::Video(add, from_menu) => self.add_video(*add, from_menu),
        }
    }

    /// Look beside the window whether finished download `dup`'s file at `dest` is gone (#342),
    /// once for all the adds that wait for it (`pending` among them).
    fn look_gone(&mut self, dup: u64, dest: PathBuf, pending: Pending) {
        if let Some(look) = self
            .gone_looks
            .iter_mut()
            .find(|l| l.dup == dup && l.dest == dest)
        {
            look.waiting.push(pending);
            return;
        }
        let (tx, answer) = std::sync::mpsc::channel();
        let (check, at, repaint) = (self.gone_check.clone(), dest.clone(), self.ui_ctx.clone());
        // No thread to look on: the answer never comes, and the adds go on as if the file
        // were there (`apply_gone_looks`).
        crate::launch::spawn("duplicate", move || {
            let began = Instant::now();
            let gone = check(&at);
            // What a disk held, for a report's log.
            if began.elapsed() >= Duration::from_secs(1) {
                tracing::info!(
                    "duplicate: a finished file took {} ms to look at, beside the window",
                    began.elapsed().as_millis()
                );
            }
            let _ = tx.send(gone);
            repaint.request_repaint();
        });
        self.gone_looks.push(GoneLook {
            dup,
            dest,
            answer,
            waiting: vec![pending],
        });
    }

    /// Each frame: the finished files looked at for the duplicate check that answered; the adds
    /// that waited go through the check again with the answer (the row may have left the list,
    /// or changed, meanwhile: then they are checked afresh).
    fn apply_gone_looks(&mut self, ctx: &egui::Context) {
        let mut came = Vec::new();
        self.gone_looks.retain_mut(|l| match l.answer.try_recv() {
            Ok(gone) => {
                came.push((l.dup, l.dest.clone(), gone, std::mem::take(&mut l.waiting)));
                false
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => true,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                came.push((l.dup, l.dest.clone(), false, std::mem::take(&mut l.waiting)));
                false
            }
        });
        for (dup, dest, gone, waiting) in came {
            for pending in waiting {
                self.gone_known = Some((dup, dest.clone(), gone));
                self.duplicate_again(pending, ctx);
            }
            self.gone_known = None;
        }
    }

    /// An add that waited for [`Self::look_gone`]: through the duplicate check again.
    fn duplicate_again(&mut self, pending: Pending, ctx: &egui::Context) {
        match pending {
            Pending::Command(cmd) => self.handle_command(*cmd, ctx),
            Pending::Url(new) => {
                let url = new.url.clone();
                let again = dialogs::NewUrl {
                    url: new.url.clone(),
                    login: new.login.clone(),
                };
                if self.duplicate_gate(&url, || Pending::Url(again)) {
                    self.open_file_info(new, Default::default(), ctx);
                }
            }
            Pending::Video(add, from_menu) => {
                self.add_video_checked(*add, from_menu);
            }
        }
    }

    /// The new copy replaces the download already there: its file and its row go (a running
    /// one is left alone; the new copy then gets a numbered name). Its files go beside the
    /// window (upstream issues 1170, 1229), in order with the other deletes; the new copy that
    /// comes under its name looks at the folder, and starts writing, once they are gone.
    fn overwrite(&mut self, id: u64) {
        self.replace(id, true);
    }

    /// [`Self::overwrite`]; `leftovers`: a video's files left by yt-dlp and the engine go too
    /// ([`LeftoverSearch`]), so that the new copy takes the same name (Options' overwrite,
    /// chosen: never #342's automatic one).
    fn replace(&mut self, id: u64, leftovers: bool) {
        let Some(item) = self.items.iter().find(|i| i.id == id) else {
            return;
        };
        if item.live.is_some() {
            return;
        }
        let later = LeftoverSearch::of(&self.items, id)
            .filter(|_| leftovers)
            .map(|s| Box::new(move || s.find()) as crate::deleter::Later);
        // A gallery's folder stays (it may hold other files; #58): only a file is replaced.
        let doomed = crate::deleter::Doomed::clearing(
            item.file_name.clone(),
            item.dest.clone(),
            item.status == Status::Complete && item.gallery.is_none(),
            later,
        )
        // A debrid torrent's folder is Grabbit's own: it goes whole.
        .own_folder(item.owns_folder());
        self.deleter.delete(vec![doomed]);
        self.delete(id);
    }

    /// The download already there: a finished one is selected in the list, its dock open;
    /// another one is resumed.
    fn open_or_resume(&mut self, id: u64) {
        let Some(i) = self.items.iter().find(|i| i.id == id) else {
            return;
        };
        if i.status != Status::Complete && i.live.is_none() {
            self.start(id, Show::New);
        }
        // After its start: a failed one leaves Errors by it.
        self.reveal(id);
    }

    /// Tasks → Show drop target: the box while it's on; what is dropped on it is added as if
    /// given on the command line (an address, a magnet link, a .torrent file).
    fn drop_target(&mut self, ctx: &egui::Context) {
        if !self.settings.drop_target && !self.drop_target_sample {
            self.drop_target = None;
            return;
        }
        // First shown: beside the main window's top-right corner, on the same screen.
        let pos = self
            .settings
            .drop_target_pos
            .map(|(x, y)| pos2(x as f32, y as f32))
            .or_else(|| {
                ctx.input(|i| i.viewport().outer_rect)
                    .map(|r| pos2(r.right() - crate::droptarget::FIRST_INSET, r.top() + 90.0))
            });
        let dt = self
            .drop_target
            .get_or_insert_with(|| crate::droptarget::DropTarget::new(pos));
        for ev in dt.show(ctx) {
            use crate::droptarget::Event;
            match ev {
                Event::Drop(s) => self.dropped(vec![s], ctx),
                Event::ShowMain => self.show_window(ctx),
                Event::Context(screen) => self.drop_target_menu(screen, ctx),
                // A screenshot's sample leaves the settings as they are.
                Event::Moved(_) if self.drop_target_sample => {}
                Event::Moved(p) => {
                    self.settings.drop_target_pos = Some((p.x.round() as i32, p.y.round() as i32));
                    self.dirty = true;
                }
            }
        }
    }

    /// The drop target's menu at `screen` (a point on the screen, logical points).
    fn drop_target_menu(&mut self, screen: Pos2, ctx: &egui::Context) {
        // Popups take a point in the main window.
        let origin = ctx
            .input(|i| i.viewport().inner_rect)
            .map_or(Pos2::ZERO, |r| r.min);
        self.open_popup(Popup::DropTarget, screen - origin.to_vec2());
    }

    /// Tasks → Export: every download's address, as an IDM export file or plain text.
    fn export(&mut self, ef2: bool) {
        let (ext, name) = if ef2 {
            ("ef2", "downloads.ef2")
        } else {
            ("txt", "downloads.txt")
        };
        let title = crate::i18n::t("Export").to_owned();
        let key = if ef2 {
            "app-export-ef2"
        } else {
            "app-export-txt"
        };
        winui::start_pick(&self.ui_ctx, key, move || {
            rfd::FileDialog::new()
                .set_title(title)
                .add_filter(ext.to_ascii_uppercase(), &[ext])
                .set_file_name(name)
                .save_file()
        });
    }

    /// Tasks → Export, the file chosen: the addresses written to it.
    fn export_to(&mut self, path: &std::path::Path, ef2: bool) {
        let text = if ef2 {
            crate::transfer::export_ef2(&self.items)
        } else {
            crate::transfer::export_text(&self.items)
        };
        if let Err(e) = std::fs::write(path, text) {
            self.notice = Some((
                crate::i18n::mark("Export"),
                crate::i18n::fmt(
                    crate::i18n::t("The list could not be saved: {error}"),
                    &[("error", &e.to_string())],
                ),
            ));
        }
    }

    /// The window's place and size, kept in the
    /// settings as they change (so they come back at the next start).
    fn remember_layout(&mut self, ctx: &egui::Context) {
        // Screen readers speak the interface's language.
        let lang = "en";
        if self.a11y_lang != lang {
            ctx.set_language(Some(lang.to_owned()));
            self.a11y_lang = lang;
        }
        let s = &mut self.settings;
        // Not a test instance's off-screen window, nor one zoomed for screenshots (MDM_ZOOM).
        if crate::offscreen() || crate::scale::test_zoom().is_some() {
            return;
        }
        // Kept at 100 % interface size (the system's logical pixels), as the window is made
        // before the zoom applies (main.rs).
        let zoom = ctx.zoom_factor();
        let (outer, inner, maximized, minimized) = ctx.input(|i| {
            let v = i.viewport();
            (v.outer_rect, v.inner_rect, v.maximized, v.minimized)
        });
        // A scene's narrow window isn't the user's.
        let ours = self.scene.is_some() || ctx.cumulative_pass_nr() < self.layout_from;
        if minimized == Some(true) || ours {
            return;
        }
        if let Some(m) = maximized {
            self.maximized = Some(m);
            if s.window_maximized != m {
                s.window_maximized = m;
                self.dirty = true;
            }
        }
        if self.maximized == Some(false)
            && let (Some(outer), Some(inner)) = (outer, inner)
        {
            let rect = [
                (outer.min.x * zoom).round() as i32,
                (outer.min.y * zoom).round() as i32,
                (inner.width() * zoom).round() as i32,
                (inner.height() * zoom).round() as i32,
            ];
            if s.window != Some(rect) {
                s.window = Some(rect);
                self.dirty = true;
            }
        }
    }

    /// View → Interface size (#262): its keys in the main window (the dialogs take them too), and
    /// a new size, from the menu or the keys in any window, saved; the windows that don't follow
    /// it by themselves are made to: the main window's minimum size, the drop target (kept where
    /// it is on the screen). The main window is brought inside the screen once after the start
    /// and after each change (a large size on a small screen), in the frame after it: egui
    /// measures the window at the old size in the frame a new one applies. False in that frame.
    fn follow_zoom(&mut self, ctx: &egui::Context) -> bool {
        const MIN: egui::Vec2 = egui::vec2(600.0, 300.0);
        crate::scale::keys(ctx);
        let zoom = ctx.zoom_factor();
        let settled = zoom == self.zoom;
        if settled && !self.fitted && ctx.input(|i| i.viewport().outer_rect).is_some() {
            self.fitted = true;
            crate::scale::fit_window(ctx, MIN, None);
        }
        // Saved whatever changed it, and kept when Options, opened before, hands back its copy
        // of the settings.
        let percent = crate::scale::of_zoom(zoom);
        if crate::scale::test_zoom().is_none() && self.settings.interface_size != percent {
            self.settings.interface_size = percent;
            self.dirty = true;
        }
        if settled {
            return true;
        }
        let ratio = self.zoom / zoom;
        self.zoom = zoom;
        self.fitted = false;
        tracing::info!("interface size {percent}%");
        ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(MIN));
        if let Some((x, y)) = self.settings.drop_target_pos {
            let at = |v: i32| (v as f32 * ratio).round() as i32;
            self.settings.drop_target_pos = Some((at(x), at(y)));
        }
        if let Some(d) = &mut self.drop_target {
            d.rescale(ctx, ratio);
        }
        false
    }

    /// What was dropped on the main window (its OLE target).
    fn main_drops(&mut self, ctx: &egui::Context) {
        let got = self.drops.poll(ctx, crate::MAIN_TITLE);
        if !got.is_empty() {
            self.dropped_on_main(got);
        }
    }

    /// Dropped on the main window: a list file (.txt, .ef2, .htm, .csv) shows in Import as
    /// before; links, magnet links, .torrent files and anything else go to the Add window,
    /// which says what each is (or why it isn't added) before anything is added.
    fn dropped_on_main(&mut self, items: Vec<String>) {
        let (lists, rest): (Vec<String>, Vec<String>) =
            items.into_iter().partition(|s| is_list_file(s));
        for file in lists {
            self.import_file(std::path::Path::new(&file));
        }
        if !rest.is_empty() {
            self.open_add_with(&rest.join("\n"));
        }
    }

    /// Links or files dropped (on the main window, on the drop target): one address, a magnet
    /// link or a .torrent file goes the usual way (Download File Info, Add torrent); several
    /// addresses, or a list file (.txt, .ef2, .htm, .csv), show in Import to tick first.
    fn dropped(&mut self, items: Vec<String>, ctx: &egui::Context) {
        let (lists, items): (Vec<String>, Vec<String>) =
            items.into_iter().partition(|s| is_list_file(s));
        for file in lists {
            self.import_file(std::path::Path::new(&file));
        }
        let (links, other): (Vec<String>, Vec<String>) = items
            .into_iter()
            .partition(|s| url::Url::parse(s.trim()).is_ok_and(|u| mdm_engine::supported(&u)));
        if links.len() > 1 {
            self.show_window(ctx);
            let found = links
                .into_iter()
                .map(|url| crate::transfer::Imported {
                    url,
                    referer: None,
                    cookies: None,
                    user_agent: None,
                    private: false,
                })
                .collect();
            // i18n: in Import, where the addresses came from: dragged onto the window
            let source = crate::i18n::t("Dropped links").to_owned();
            self.show_import(found, source);
        } else {
            for url in links {
                self.handle_command(
                    ipc::Command {
                        url: Some(url),
                        ..Default::default()
                    },
                    ctx,
                );
            }
        }
        for s in other {
            let torrent = mdm_torrent::Source::magnet(&s).is_some()
                || (s.to_ascii_lowercase().ends_with(".torrent")
                    && std::path::Path::new(&s).is_file());
            if torrent {
                self.handle_command(
                    ipc::Command {
                        url: Some(s),
                        ..Default::default()
                    },
                    ctx,
                );
            } else {
                // A file MDM can't download or import (a picture, a program).
                self.notice = Some((
                    crate::i18n::mark("Grabbit"),
                    crate::i18n::fmt(
                        crate::i18n::t(
                            "Nothing to download in {item}: drop links, a .torrent file, or a list of addresses (.txt, .ef2).",
                        ),
                        &[("item", &crate::i18n::isolate(&s))],
                    ),
                ));
            }
        }
    }

    /// Tasks → Import: read a file and show the addresses found, to check before adding.
    fn import(&mut self, ef2: bool) {
        let title = crate::i18n::t("Import").to_owned();
        // i18n: the kind of file the Import dialog lists (text files with addresses)
        let lists = crate::i18n::t("Lists of addresses").to_owned();
        let all = crate::i18n::t("All files").to_owned();
        winui::start_pick(&self.ui_ctx, "app-import", move || {
            let dialog = rfd::FileDialog::new().set_title(title);
            let dialog = if ef2 {
                dialog.add_filter("EF2", &["ef2"])
            } else {
                dialog.add_filter(lists, &["txt", "htm", "html", "csv"])
            };
            dialog.add_filter(all, &["*"]).pick_file()
        });
    }

    /// The system dialogs opened from the main window, answered (winui::start_pick): their
    /// work goes on.
    fn poll_picks(&mut self, ctx: &egui::Context) {
        if let Some(f) = winui::picked(ctx, "app-torrent-file") {
            self.open_torrent_dialog(Some(f.display().to_string()), ctx);
        }
        if let Some(path) = winui::picked(ctx, "app-export-ef2") {
            self.export_to(&path, true);
        }
        if let Some(path) = winui::picked(ctx, "app-export-txt") {
            self.export_to(&path, false);
        }
        if let Some(path) = winui::picked(ctx, "app-import") {
            self.import_file(&path);
        }
        if let Some(path) = winui::picked(ctx, "app-theme-file") {
            self.add_theme_file(&path, ctx);
        }
        if let Some(target) = winui::picked(ctx, "app-move-rename")
            && let Some(id) = self.move_rename_for.take()
        {
            self.start_move(id, target);
        }
        if let Some(dir) = winui::picked(ctx, "app-move-many") {
            let ids = std::mem::take(&mut self.move_many_for);
            self.move_many_to(ids, dir);
        }
    }

    /// View → Theme → Add a theme file, answered: the file copied into the themes folder and
    /// picked, as clicking it in View → Theme does; a file that isn't a theme says why.
    fn add_theme_file(&mut self, path: &std::path::Path, ctx: &egui::Context) {
        match crate::themefile::add(path) {
            Ok(id) => {
                // Listed at once (the watcher would at its next look).
                self.theme_list = crate::themefile::list();
                self.run(Cmd::Theme(crate::chrome::label(&id)), None, ctx);
            }
            Err(e) => {
                tracing::warn!("add a theme file: {e}");
                self.notice = Some((
                    // i18n: title of the message when View → Theme → Add a theme file fails
                    crate::i18n::mark("Add a theme file"),
                    crate::i18n::fmt(
                        // i18n: {error} is why, in English (a file that isn't a theme or a colour scheme, a colour missing)
                        crate::i18n::t("This file could not be used as a theme: {error}"),
                        &[("error", &e)],
                    ),
                ));
            }
        }
    }

    /// The addresses in a list file, shown in Import to tick before adding. The file is read and
    /// searched beside the window (upstream issue 805): a large one, or one that isn't a list (a
    /// video, an archive picked by mistake), froze it. The status strip says "Reading …"
    /// meanwhile.
    fn import_file(&mut self, path: &std::path::Path) {
        self.importing.start(path, Some(&self.ui_ctx));
    }

    /// Each frame, never waiting: the list files read since, into Import (`import_file`).
    fn poll_imports(&mut self) {
        for (path, read) in self.importing.finished() {
            self.imported(&path, read);
        }
    }

    /// A list file read: its addresses into Import, or why there are none.
    fn imported(&mut self, path: &std::path::Path, read: crate::transfer::ListRead) {
        use crate::transfer::ListRead;
        let file = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let found = match read {
            ListRead::Found(found) => found,
            ListRead::TooBig(size) => {
                self.notice = Some((
                    crate::i18n::mark("Import"),
                    crate::i18n::fmt(
                        // i18n: Import refused a file; {size} = its size and {limit} = the largest Import reads, like "4.50 GB" and "64.00 MB"
                        crate::i18n::t(
                            "{file} is too large to be a list of addresses ({size}). Import reads text files, web pages and .ef2 exports of up to {limit}.",
                        ),
                        &[
                            ("file", &crate::i18n::isolate(&file)),
                            ("size", &model::size(size)),
                            ("limit", &model::size(crate::transfer::IMPORT_LIMIT)),
                        ],
                    ),
                ));
                return;
            }
            ListRead::Failed(e) => {
                self.notice = Some((
                    crate::i18n::mark("Import"),
                    crate::i18n::fmt(
                        crate::i18n::t("The file could not be read: {error}"),
                        &[("error", &e)],
                    ),
                ));
                return;
            }
        };
        if found.is_empty() {
            self.notice = Some((
                crate::i18n::mark("Import"),
                crate::i18n::fmt(
                    crate::i18n::t("No web addresses were found in {file}."),
                    &[("file", &file)],
                ),
            ));
            return;
        }
        self.show_import(found, file);
    }

    /// Links to tick before adding (the browser's page links, Import, dropped links): into Link
    /// grabber open already (several dropped lists, a list and links), else a new one; those in
    /// the list already go unticked under "Already in the list" (imported twice, they were
    /// doubled).
    fn show_import(&mut self, found: Vec<crate::transfer::Imported>, source: String) {
        let known: std::collections::HashSet<String> =
            self.items.iter().map(|i| i.url.to_string()).collect();
        let (downloads, s) = (&self.downloads, &self.settings);
        let grabber = self.grabber.get_or_insert_with(|| {
            crate::grabber::Grabber::new(
                downloads.clone(),
                s.category_dirs.clone(),
                s.grabber_hide_pages,
                s.extract_delete,
            )
        });
        grabber.add(found, source, |u| known.contains(u.as_str()));
    }

    /// Link grabber's ticked links: each package's to its folder, tagged with the package (its
    /// archives are extracted when all are in), into the main queue; started too on Start (else
    /// only queued, as IDM's import).
    fn add_grabbed(&mut self, start: bool, packages: Vec<crate::grabber::Picked>) {
        // Package numbers after those in the list.
        let last = self
            .items
            .iter()
            .filter_map(|i| i.package.as_ref().map(|p| p.id))
            .max()
            .unwrap_or(0);
        let mut added = Vec::new();
        for (id, pk) in (last + 1..).zip(packages) {
            let tag = crate::model::PackageTag {
                id,
                name: pk.name.clone(),
                extract: pk.extract,
                delete_after: pk.delete,
                password: pk.password.clone(),
            };
            for (d, name, size) in pk.links {
                let Ok(url) = url::Url::parse(&d.url) else {
                    continue;
                };
                let category = Category::of(&name);
                let dir = if pk.folder.as_os_str().is_empty() {
                    self.settings.category_dir(category, &self.downloads)
                } else {
                    pk.folder.clone()
                };
                // Numbered on as it starts if the name is taken then (#743): no disk here, for
                // each of thousands of links (upstream issue 1232).
                let dest = mdm_engine::naming::guess(&dir, &name);
                let context = ipc::Command {
                    referer: d.referer,
                    cookies: d.cookies,
                    user_agent: d.user_agent,
                    private: d.private,
                    ..Default::default()
                };
                let id = self.push_item(
                    url,
                    dest,
                    category,
                    String::new(),
                    size,
                    None,
                    context,
                    crate::i18n::mark("by Link grabber"),
                );
                // The download just added is the list's last: not looked for among them all,
                // for each link (upstream issue 1063: 37,000 links took seconds).
                if let Some(i) = self.items.last_mut().filter(|i| i.id == id) {
                    i.package = Some(tag.clone());
                    i.number_at_start = true;
                    // A name the server didn't give (none looked up) may still change.
                    if size.is_none() {
                        i.name_from_url = true;
                    }
                }
                self.queues[0].items.push(id);
                added.push(id);
            }
        }
        self.dirty = true;
        // Start runs the main queue (its files at once, as Options → Queue sets).
        if start && !added.is_empty() {
            self.start_queue(0);
        }
    }

    /// Link grabber's look-ups (Options → Archives → "Check links"): the next links, each
    /// with its own request (the page's referer and cookies), on the runtime.
    fn grabber_checks(&mut self, ctx: &egui::Context) {
        if !self.settings.grabber_check {
            return;
        }
        let Some(g) = &self.grabber else { return };
        for (i, url, d) in g.to_check() {
            let context = ipc::Command {
                referer: d.referer.clone(),
                cookies: d.cookies.clone(),
                user_agent: d.user_agent.clone(),
                ..Default::default()
            };
            let parts = self.request_parts(&url, None, &context, false);
            let slot: std::sync::Arc<std::sync::Mutex<Option<_>>> = Default::default();
            let (out, ctx) = (slot.clone(), ctx.clone());
            self.rt.spawn(async move {
                let res = mdm_engine::probe(url, parts.headers, &parts.opts)
                    .await
                    .map_err(|e| crate::grabber::state_of(&e));
                *out.lock().unwrap() = Some(res);
                ctx.request_repaint();
            });
            if let Some(g) = &mut self.grabber {
                g.checking(i, slot);
            }
        }
    }

    /// Can this download be fetched again from the start? A file download that isn't running
    /// (torrents re-check their data instead; a video's file is yt-dlp's to replace).
    fn can_redownload(&self, id: u64) -> bool {
        self.items
            .iter()
            .find(|i| i.id == id)
            .is_some_and(|i| i.live.is_none() && i.torrent.is_none() && i.video.is_none())
    }

    /// Download again from the start: the partial state goes; a finished file is replaced when
    /// the new download completes.
    fn redownload(&mut self, id: u64) {
        if !self.can_redownload(id) {
            return;
        }
        let Some(item) = self.item(id) else { return };
        // Its state and part file go beside the window (upstream issues 1170, 1229); its start,
        // just below, waits on its own task until they are gone: it never resumes from them.
        let doomed = crate::deleter::Doomed::clearing(
            item.file_name.clone(),
            item.dest.clone(),
            false,
            None,
        );
        item.state_here = Some((item.dest.clone(), false));
        item.downloaded = 0;
        item.status = Status::Stopped;
        item.error = None;
        item.note(crate::i18n::t("Downloading again from the start"));
        self.dirty = true;
        self.deleter.delete(vec![doomed]);
        self.restarting.insert(id);
        self.start(id, Show::Resume);
    }

    /// Move/Rename: a Save As box at the file's place; a finished file is moved there, one
    /// that hasn't started gets the new name and folder.
    fn move_rename(&mut self, id: u64) {
        let Some(item) = self.items.iter().find(|i| i.id == id) else {
            return;
        };
        if !can_move(item) {
            // Said, not silently ignored (F2, Ctrl+M on a download that can't move).
            self.notice = Some(cant_move_notice());
            return;
        }
        let title = crate::i18n::t("Move/Rename").to_owned();
        let from = item
            .dest
            .parent()
            .unwrap_or(std::path::Path::new("."))
            .to_path_buf();
        let name = item.file_name.clone();
        self.move_rename_for = Some(id);
        winui::start_pick(&self.ui_ctx, "app-move-rename", move || {
            rfd::FileDialog::new()
                .set_title(title)
                .set_directory(from)
                .set_file_name(name)
                .save_file()
        });
    }

    /// Move/Rename with several downloads selected (#333): their folder is asked for, not a name
    /// each.
    fn move_many(&mut self, ids: Vec<u64>) {
        let can = ids
            .iter()
            .filter_map(|id| self.items.iter().find(|i| i.id == *id))
            .find(|i| can_move(i));
        let Some(first) = can else {
            self.notice = Some(cant_move_notice());
            return;
        };
        let title = crate::i18n::t("Move/Rename").to_owned();
        let from = first
            .dest
            .parent()
            .unwrap_or(std::path::Path::new("."))
            .to_path_buf();
        self.move_many_for = ids;
        winui::start_pick(&self.ui_ctx, "app-move-many", move || {
            // Off-screen test runs have no folder dialog to answer.
            if let Some(dir) = std::env::var_os("MDM_TEST_MOVE_TO") {
                return Some(PathBuf::from(dir));
            }
            rfd::FileDialog::new()
                .set_title(title)
                .set_directory(from)
                .pick_folder()
        });
    }

    /// The several downloads' new folder: each that can go goes there, under its own name.
    fn move_many_to(&mut self, ids: Vec<u64>, dir: PathBuf) {
        let mut taken = std::collections::HashSet::new();
        let mut stay = false;
        for id in ids {
            let Some(item) = self.items.iter().find(|i| i.id == id) else {
                continue;
            };
            if !can_move(item) {
                stay = true;
                continue;
            }
            if item.dest.parent() == Some(dir.as_path()) {
                continue;
            }
            let target = place_in(&dir, &item.file_name, &mut taken);
            self.start_move(id, target);
        }
        self.dirty = true;
        if stay {
            self.notice = Some(cant_move_notice());
        }
    }

    /// IDM looks for a new version once a week; so do we (off: the switch in Check for updates). Found: the
    /// update window says so; otherwise nothing shows.
    /// The automatic update check: a few seconds after every start, then once a day while MDM
    /// runs (it was at most once a week). A new version's window comes to the front, as apps
    /// announce theirs. Not in off-screen test runs (their windows stay as asked).
    fn auto_update_check(&mut self, ctx: &egui::Context) {
        let now = chrono::Utc::now().timestamp();
        let first = self.update_checked_this_run.is_none()
            && self.started.elapsed() >= crate::help::CHECK_AFTER_START;
        let again = self
            .update_checked_this_run
            .is_some_and(|t| now - t >= crate::help::CHECK_EVERY);
        if self.auto_update.is_none()
            && self.settings.update_check
            // Off-screen test runs check only when told where (MDM_UPDATE_FEED: their own feed).
            && (!crate::offscreen() || std::env::var_os("MDM_UPDATE_FEED").is_some())
            && (first || again)
        {
            self.update_checked_this_run = Some(now);
            self.settings.update_checked = now;
            self.dirty = true;
            self.auto_update = Some(crate::help::check(&self.rt, ctx));
        }
        if self.updates.is_some() {
            if self.raise_updates && crate::dialogs::focus_when_shown(ctx, "updates") {
                self.raise_updates = false;
            }
        } else {
            self.raise_updates = false;
        }
        // Until the check at start is due.
        if self.update_checked_this_run.is_none() && self.settings.update_check {
            ctx.request_repaint_after(crate::help::CHECK_AFTER_START);
        }
        let done = self
            .auto_update
            .as_ref()
            .and_then(|s| s.lock().unwrap().take());
        if let Some(res) = done {
            self.auto_update = None;
            if let (Ok(crate::help::Found::Newer(rel)), None) = (res, &self.updates) {
                tracing::info!("update available: {}", rel.version);
                self.updates = Some(crate::help::Updates::found(rel));
                self.raise_updates = true;
            }
        }
    }

    fn help_dialogs(&mut self, ctx: &egui::Context) {
        // The video helpers, offered once (helpers.rs).
        if !self.settings.helpers_asked {
            self.settings.helpers_asked = true;
            self.dirty = true;
            if crate::helpers::worth_asking() {
                self.helpers = Some(crate::helpers::Helpers::new());
            }
        }
        if let Some(d) = &mut self.helpers
            && !matches!(d.show(ctx, &self.rt), Outcome::Open)
        {
            self.helpers = None;
        }
        if let Some(q) = &mut self.shown_existing
            && !matches!(q.show(ctx), Outcome::Open)
        {
            self.shown_existing = None;
        }
        if let Some(q) = &mut self.shown_create_folder
            && !matches!(q.show(ctx), Outcome::Open)
        {
            self.shown_create_folder = None;
        }
        // Then the browser extension, once per start until a browser has it (extension.rs).
        if self.helpers.is_none() && !self.extension_weighed {
            self.extension_weighed = true;
            if crate::extension::worth_asking(&self.settings) {
                self.extension = Some(crate::extension::Extension::new());
            }
        }
        if let Some(d) = &mut self.extension {
            match d.show(ctx) {
                Outcome::Open => {}
                Outcome::Done(()) => {
                    self.extension = None;
                    self.settings.extension_never_ask = true;
                    self.dirty = true;
                }
                Outcome::Closed => self.extension = None,
            }
        }
        if let Some(d) = &mut self.about
            && !matches!(d.show(ctx), Outcome::Open)
        {
            self.about = None;
        }
        let mut weekly = self.settings.update_check;
        let mut close_for_update = false;
        if let Some(d) = &mut self.updates {
            match d.show(ctx, &self.rt, &mut weekly) {
                Outcome::Open => {}
                // Update now: the new copy is going in place; MDM saves and closes for it.
                Outcome::Done(true) => {
                    self.updates = None;
                    close_for_update = true;
                }
                _ => self.updates = None,
            }
        }
        if close_for_update {
            self.run(Cmd::Exit, None, ctx);
        }
        if weekly != self.settings.update_check {
            self.settings.update_check = weekly;
            self.dirty = true;
        }
        if let Some(d) = &mut self.shortcuts
            && !matches!(d.show(ctx), Outcome::Open)
        {
            self.shortcuts = None;
        }
        if let Some(d) = &mut self.tell_friend
            && !matches!(d.show(ctx), Outcome::Open)
        {
            self.tell_friend = None;
        }
    }

    fn dialogs(&mut self, ctx: &egui::Context) {
        self.flyout(ctx);
        self.help_dialogs(ctx);
        // The next question in turn; one about a download that has left the list meanwhile is
        // checked afresh instead (it may ask again, about another).
        while self.duplicate.is_none()
            && let Some((dup, pending, d)) = self.duplicates_waiting.pop_front()
        {
            if self.items.iter().any(|i| i.id == dup) {
                self.duplicate = Some((dup, pending, d));
            } else {
                self.duplicate_again(pending, ctx);
            }
        }
        if let Some((_, _, d)) = &mut self.duplicate {
            match d.show(ctx) {
                Outcome::Open => {}
                Outcome::Closed => self.duplicate = None,
                Outcome::Done(choice) => {
                    if let Some((dup, pending, _)) = self.duplicate.take() {
                        self.resolve_duplicate(dup, pending, choice, ctx);
                    }
                }
            }
        }
        if let Some((_, d)) = &mut self.queue_pick {
            match d.show(ctx) {
                Outcome::Open => {}
                // Cancel: the downloads stay in the list, in no queue.
                Outcome::Closed => self.queue_pick = None,
                Outcome::Done((q, start)) => {
                    // No downloads (`/show later`'s, for the screenshots): nothing to queue or
                    // start; queue_later never opens it without one.
                    if let Some((ids, _)) = self.queue_pick.take()
                        && q < self.queues.len()
                        && !ids.is_empty()
                    {
                        for id in ids {
                            if !self.queues[q].items.contains(&id) {
                                self.queues[q].items.push(id);
                            }
                        }
                        if start {
                            self.start_queue(q);
                        }
                        self.dirty = true;
                    }
                }
            }
        }
        self.grabber_checks(ctx);
        if let Some(d) = &mut self.grabber {
            match d.show(ctx) {
                Outcome::Open => {}
                Outcome::Closed => self.grabber = None,
                Outcome::Done((start, packages)) => {
                    self.grabber = None;
                    self.add_grabbed(start, packages);
                }
            }
        }
        if let Some(d) = &mut self.extracts.needs_7zip
            && !matches!(d.show(ctx), Outcome::Open)
        {
            self.extracts.needs_7zip = None;
        }
        if let Some(d) = &mut self.extracts.ask {
            match d.show(ctx) {
                Outcome::Open => {}
                Outcome::Closed => self.extracts.answer(None),
                Outcome::Done(pw) => self.extracts.answer(pw),
            }
        }
        if let Some(d) = &mut self.category_dlg {
            match d.show(ctx, &crate::categories::names()) {
                Outcome::Open => {}
                Outcome::Closed => self.category_dlg = None,
                Outcome::Done(e) => {
                    self.category_dlg = None;
                    let made = crate::categories::apply(&mut self.settings, e, &self.downloads);
                    // Made with Download File Info's "+": that download goes in it.
                    if std::mem::take(&mut self.category_for_file_info)
                        && let Some(fi) = &mut self.file_info
                    {
                        fi.set_category(made);
                    }
                    self.dirty = true;
                }
            }
        }
        if let Some(d) = &mut self.confirm_category_delete {
            match d.show(ctx) {
                Outcome::Open => {}
                Outcome::Closed => self.confirm_category_delete = None,
                Outcome::Done(remove) => {
                    let cat = d.category;
                    self.confirm_category_delete = None;
                    self.delete_category(cat, remove);
                }
            }
        }
        if let Some((id, d)) = &mut self.confirm_redownload {
            match d.show(ctx) {
                Outcome::Open => {}
                Outcome::Closed => self.confirm_redownload = None,
                Outcome::Done(()) => {
                    let id = *id;
                    self.confirm_redownload = None;
                    self.redownload(id);
                }
            }
        }
        // In the list it is asked at its Stop (`stop_question`).
        if self.settings_page.is_some()
            && let Some(asked) = &mut self.confirm_stop
        {
            match asked.window.show(ctx) {
                Outcome::Open => {}
                Outcome::Closed => self.stop_answered(false),
                Outcome::Done(()) => self.stop_answered(true),
            }
        }
        if let Some(d) = &mut self.add_url {
            let shown = d.show(ctx, |url| self.settings.site_login(url));
            // "Ask where to save each one" is kept as it was left, closed or added.
            if !matches!(shown, Outcome::Open) && self.settings.add_ask_where != d.ask {
                self.settings.add_ask_where = d.ask;
                self.dirty = true;
            }
            match shown {
                Outcome::Open => {}
                Outcome::Closed => self.add_url = None,
                Outcome::Done(out) => {
                    self.add_url = None;
                    self.add_items(out, ctx);
                }
            }
        }
        if let Some(d) = &mut self.confirm_delete {
            match d.show(ctx) {
                Outcome::Open => {}
                Outcome::Closed => self.confirm_delete = None,
                Outcome::Done((files, dont_show)) => {
                    let ids = std::mem::take(&mut d.ids);
                    self.confirm_delete = None;
                    self.confirmed_delete(&ids, files, dont_show);
                }
            }
        }
        if let Some(n) = &mut self.limit_notice
            && !matches!(n.show(ctx), Outcome::Open)
        {
            self.limit_notice = None;
        }
        if let Some(t) = &mut self.turn_off {
            match t.show(ctx) {
                Outcome::Open => {}
                Outcome::Closed => self.turn_off = None,
                Outcome::Done(()) => {
                    t.execute();
                    self.turn_off = None;
                }
            }
        }
        let mut changes = Vec::new();
        let mut files_requested = Vec::new();
        let items = &self.items;
        self.properties.retain_mut(|pr| {
            let Some(item) = items.iter().find(|i| i.id == pr.id) else {
                return false;
            };
            match pr.show(ctx, item) {
                Outcome::Open => {
                    if pr.take_files_requested() {
                        files_requested.push(pr.id);
                    }
                    true
                }
                Outcome::Closed => false,
                Outcome::Done(c) => {
                    changes.push(c);
                    false
                }
            }
        });
        for c in changes {
            self.apply_properties(c);
        }
        for id in files_requested {
            if let Some(item) = self.items.iter().find(|i| i.id == id) {
                self.torrent_files =
                    crate::torrentfiles::TorrentFiles::new(item, &self.torrent_host);
            }
        }
        let mut hashes = Vec::new();
        self.checksums.retain_mut(|c| match c.show(ctx) {
            Outcome::Open => true,
            Outcome::Closed => false,
            Outcome::Done(h) => {
                hashes.push((c.id, h));
                false
            }
        });
        for (id, h) in hashes {
            if let Some(item) = self.item(id) {
                item.note(crate::i18n::fmt(
                    // i18n: event log entry: the user gave the checksum the file must have
                    crate::i18n::t("Expected checksum set ({algorithm})"),
                    &[("algorithm", h.algo.name())],
                ));
                item.checksum = Some(h);
                self.dirty = true;
            }
        }
        if let Some((title, text)) = &self.notice
            && !matches!(dialogs::message(ctx, "notice", title, text), Outcome::Open)
        {
            self.notice = None;
        }
        if !self.torrents_started {
            self.torrents_started = true;
            // Torrent settings' switch never decided (a list 1.0.0 saved, a new one): settled
            // once, as the user chose (the installer's task, an earlier tick, or what Windows
            // opens .torrent files with now), and saved for the browser integration (upstream
            // issue 1058). An instance off the screens (a test's, MDM_OFFSCREEN) never reads this
            // computer's installer value or associations: off, unless its list ticked it before.
            if self.settings.torrent_associations.is_none() {
                let system = !crate::offscreen();
                let installer = (system && mdm_ipc::portable_dir().is_none())
                    .then(crate::win32::install_torrents)
                    .flatten();
                let registered = || system && crate::win32::torrent_handler_is_ours();
                if self.settings.settle_torrent_handler(installer, registered) {
                    tracing::info!(
                        "torrents: Open magnet links and .torrent files with Grabbit settled {}",
                        if self.settings.torrent_associations == Some(true) {
                            "on"
                        } else {
                            "off"
                        }
                    );
                    self.dirty = true;
                }
            }
            // The handlers follow the exe (a portable copy may have moved). Never from an
            // instance off the screens (a test's build would take this computer's associations).
            if self.settings.torrent_associations == Some(true) && !crate::offscreen() {
                crate::win32::set_torrent_handlers(true);
            }
            if self.settings.torrent_keep_sharing {
                self.torrent_host.set_sharing(
                    &self.rt,
                    self.session_hashes(),
                    self.complete_torrents(),
                    true,
                    &self.settings.torrent_unshared,
                );
            }
        }
        if let Some(w) = &mut self.rss_dlg {
            match w.show(ctx, &mut self.rss, &self.rss_busy) {
                Outcome::Open => {}
                Outcome::Closed => {
                    self.rss_dlg = None;
                    self.save_rss();
                }
                Outcome::Done(crate::rssdlg::Act::Saved) => self.save_rss(),
                Outcome::Done(crate::rssdlg::Act::Refresh(ids)) => {
                    self.save_rss();
                    let ids = if ids.is_empty() {
                        self.rss.feeds.iter().map(|f| f.id).collect()
                    } else {
                        ids
                    };
                    for id in ids {
                        self.rss_fetch(id);
                    }
                }
                // By hand: Add torrent, as for any address (a .torrent's is fetched).
                Outcome::Done(crate::rssdlg::Act::Download(link)) => {
                    let remote = url::Url::parse(&link)
                        .ok()
                        .filter(|u| matches!(u.scheme(), "http" | "https"))
                        .map(|url| crate::torrents::Remote {
                            parts: crate::app::RequestParts {
                                headers: Default::default(),
                                opts: crate::settings::own_net(),
                            },
                            url,
                        });
                    self.open_torrent_dialog_with(Some(link), remote, ctx);
                }
            }
        }
        if let Some(d) = &mut self.add_trackers {
            match d.show(ctx) {
                Outcome::Open => {}
                Outcome::Closed => self.add_trackers = None,
                Outcome::Done(list) => {
                    let id = d.id;
                    self.add_trackers = None;
                    self.torrent_act(id, crate::torrents::Act::AddTrackers(list));
                }
            }
        }
        let mut torrent_files_selection = None;
        if let Some(d) = &mut self.torrent_files {
            match d.show(ctx) {
                Outcome::Open => {
                    torrent_files_selection = d.take_selection().map(|selection| (d.id, selection));
                }
                Outcome::Closed => self.torrent_files = None,
                Outcome::Done(_) => self.torrent_files = None,
            }
        }
        if let Some((id, (files, all, size))) = torrent_files_selection {
            self.choose_files(id, files, all, size);
        }
        // The next torrent handed over while Add torrent was open (#507), a frame after it
        // closed: that frame without it closes its window, and the next one opens as a window
        // of its own (opened in the same frame, the closed window would only change its
        // contents). One that goes to the debrid account opens nothing, and the one after it
        // is next.
        if self.torrent_dlg.is_none() && !self.torrent_waiting.is_empty() {
            if std::mem::take(&mut self.torrent_closed) {
                ctx.request_repaint();
            } else {
                while self.torrent_dlg.is_none()
                    && let Some((source, remote)) = self.torrent_waiting.pop_front()
                {
                    self.open_torrent_dialog_with(Some(source), remote, ctx);
                }
            }
        }
        if let Some(t) = &mut self.torrent_dlg {
            let closed = match t.show(ctx, &self.rt) {
                Outcome::Open => false,
                Outcome::Closed => true,
                Outcome::Done(add) => {
                    if self.settings.change_folder_on_last
                        && self
                            .settings
                            .keep_category_dir(add.category, &add.dir, &self.downloads)
                    {
                        self.dirty = true;
                    }
                    self.torrent_dlg = None;
                    self.add_torrent(add);
                    true
                }
            };
            if closed {
                self.torrent_dlg = None;
                self.torrent_closed = true;
                ctx.request_repaint();
            }
        }
        // The next page added while the video or gallery window was open, a frame after it
        // closed (as Add torrent's next, above).
        let page_open = self.video_dlg.is_some() || self.gallery_dlg.is_some();
        if !page_open && !self.pages_waiting.is_empty() {
            if std::mem::take(&mut self.pages_closed) {
                ctx.request_repaint();
            } else if let Some(next) = self.pages_waiting.pop_front() {
                self.route_new_url(next, ctx);
            }
        }
        if let Some(g) = &mut self.gallery_dlg {
            match g.show(ctx, &self.rt) {
                Outcome::Open => {}
                Outcome::Closed => self.gallery_dlg = None,
                Outcome::Done(add) => {
                    self.gallery_dlg = None;
                    self.add_gallery(add);
                }
            }
        }
        if let Some(v) = &mut self.video_dlg {
            match v.show(ctx, &self.rt) {
                Outcome::Open => {}
                Outcome::Closed => self.video_dlg = None,
                Outcome::Done(out) => {
                    // Options' "Change folder for this category on last selected", which
                    // Download File Info follows through its box (#475): Music's for a
                    // sound-only choice (upstream issue 611).
                    if self.settings.change_folder_on_last
                        && self.settings.keep_category_dir(
                            v.category(),
                            &v.save_folder(),
                            &self.downloads,
                        )
                    {
                        self.dirty = true;
                    }
                    self.video_dlg = None;
                    match out {
                        crate::videodlg::VideoOut::One(add) => {
                            self.add_video_checked(add, false);
                        }
                        crate::videodlg::VideoOut::Many(add) => self.add_playlist(add),
                    }
                }
            }
        }
        if page_open && self.video_dlg.is_none() && self.gallery_dlg.is_none() {
            self.pages_closed = true;
            ctx.request_repaint();
        }
        // The next pattern a frame after Batch download closed (as Add torrent's next).
        if self.batch.is_none() && !self.batch_waiting.is_empty() {
            if std::mem::take(&mut self.batch_closed) {
                ctx.request_repaint();
            } else if let Some(next) = self.batch_waiting.pop_front() {
                self.batch = Some(crate::batch::Batch::with_address(&next));
            }
        }
        let batch_open = self.batch.is_some();
        if let Some(b) = &mut self.batch {
            match b.show(ctx) {
                Outcome::Open => {}
                Outcome::Closed => self.batch = None,
                Outcome::Done(added) => {
                    self.batch = None;
                    self.add_batch(added);
                }
            }
        }
        if batch_open && self.batch.is_none() {
            self.batch_closed = true;
            ctx.request_repaint();
        }
        // Options' page is drawn by `paint`; its small dialogs (the Scheduler's too) and the
        // discard question here.
        if let Some(p) = &mut self.settings_page
            && let Some(ev) = p.overlays(ctx, &self.downloads)
        {
            self.settings_page_event(ev);
        }
        if let Some(mut fi) = self.file_info.take() {
            self.start_early(&mut fi);
            // The downloads waiting their turn behind this one (a browser selection's arrive
            // one by one): Cancel asks whether they are cancelled too (#394).
            fi.waiting = self.file_info_waiting.len();
            let out = fi.show(ctx);
            if std::mem::take(&mut fi.new_category) {
                self.category_for_file_info = true;
                self.run(Cmd::AddCategory, None, ctx);
            }
            // The folder a download goes to is remembered for the Save As drop list.
            if matches!(out, Outcome::Done(_))
                && let Some(dir) = fi.dest().parent()
            {
                crate::settings::remember(
                    &mut self.settings.folder_history,
                    &dir.display().to_string(),
                );
                self.dirty = true;
            }
            // The address was edited after the early start, or "Download through" changed (#44):
            // that download is the old one's. It goes; the new one starts early in its turn
            // (start_early).
            if let Some(id) = fi.early
                && self
                    .item(id)
                    .is_some_and(|i| i.url != fi.url || i.direct != fi.direct)
            {
                self.stop(id);
                self.after_stop.push((id, None));
                fi.early = None;
            }
            match out {
                Outcome::Open => self.file_info = Some(fi),
                Outcome::Closed => {
                    if fi.cancel_all {
                        // #394: "Yes" to "Cancel them too?": the browser's links waiting
                        // behind this one are cancelled with it (the browser gave its own copy
                        // up, and Download File Info was their step).
                        self.file_info_waiting.clear();
                    }
                    if let Some(id) = fi.early {
                        self.stop(id);
                        self.after_stop.push((id, None));
                    }
                }
                Outcome::Done(start) => match fi.early {
                    Some(id) => self.adopt_early(&fi, id, start),
                    None => self.add(&mut fi, start),
                },
            }
        }
        // The next download that waited for Download File Info.
        if self.file_info.is_none()
            && let Some((new, context)) = self.file_info_waiting.pop_front()
        {
            self.open_file_info(new, context, ctx);
        }
    }
}

/// The titles of the windows a pass of [`App::dialogs`] draws beside the main one.
#[cfg(test)]
fn windows_drawn(a: &mut App) -> Vec<String> {
    use std::cell::RefCell;
    thread_local! {
        static DRAWN: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    }
    // The first start's offers (the video helpers, the browser extension) open only where those
    // aren't installed (a build server): not what these tests ask about.
    a.settings.helpers_asked = true;
    a.extension_weighed = true;
    DRAWN.with(|d| d.borrow_mut().clear());
    egui::Context::set_immediate_viewport_renderer(|ctx, v| {
        DRAWN.with(|d| d.borrow_mut().push(v.builder.title.unwrap_or_default()));
        let input = egui::RawInput {
            viewport_id: v.ids.this,
            viewports: std::iter::once((v.ids.this, egui::ViewportInfo::default())).collect(),
            ..Default::default()
        };
        let mut ui_cb = v.viewport_ui_cb;
        let mut out = ctx.run_ui(input, |ui| ui_cb(ui));
        out.textures_delta.clear();
    });
    let ctx = egui::Context::default();
    ctx.set_embed_viewports(false);
    let mut out = ctx.run_ui(egui::RawInput::default(), |ui| a.dialogs(ui.ctx()));
    out.textures_delta.clear();
    DRAWN.with(|d| d.borrow().clone())
}

impl eframe::App for App {
    /// What comes in from outside (a second launch, the browser's native host, the automation
    /// API) is handled here, which runs at every frame: `ui` doesn't run while the main window
    /// is minimized, and a magnet or a download handed over then waited until it was restored
    /// (#162). A command that opens a window gets the UI pass that creates it, minimized or not
    /// (no window is raised or focused for it beyond what the command itself does).
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // MDM's own work: not counted as the graphics API's time to its first frame (#280).
        crate::renderer::own_work_begin();
        self.tick(ctx);
        crate::renderer::own_work_end();
    }

    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        let back = |e: &egui::Event| matches!(e, egui::Event::WindowFocused(true));
        if ui.input(|i| i.events.iter().any(back)) {
            crate::theme::set_animations(ui.ctx(), crate::win32::animations_on());
        }
        self.paint_frame(ui, frame);
    }
}

impl App {
    /// What runs at every frame, window or not (`logic`, and a headless run's loop).
    pub fn tick(&mut self, ctx: &egui::Context) {
        // The freeze watchdog times this as it times `ui` (crash.rs): a command or the clock
        // that hangs is reported too, minimized or not (#202).
        crate::crash::logic_begin();
        // Whether a stall now could be seen: every window of MDM's out of sight (the main window
        // in the notification area or minimized to the taskbar, no other window open) is felt by
        // nobody (#1126, #1481). egui's window state says whether it is minimized, read afresh
        // each frame on Windows.
        let windows = ctx.input(|i| i.raw.viewports.len());
        let minimized =
            !self.hidden && windows <= 1 && ctx.input(|i| i.viewport().minimized == Some(true));
        crate::crash::hidden(crate::crash::out_of_sight(self.hidden, minimized, windows));
        // Out of sight (started with Windows, in the notification area, minimized) `ui` doesn't
        // run, and the tray icon's menu is all there is to see: it follows the mode from here
        // too. Both calls only read and swap what is cached (lookwatch's last look, an atomic).
        if !self.headless && (self.hidden || minimized) {
            if crate::theme::update(
                self.settings.dark_mode_support,
                self.settings.always_dark,
                ctx,
            ) {
                // `ui` applies the mode and the caption when the window shows again.
                self.caption_set = false;
            }
            crate::win32::menus_dark(crate::theme::dark_surface());
        }
        crate::crash::armed();
        crate::crash::step(crate::crash::Step::Commands);
        let mut handled = false;
        while let Ok(inc) = self.commands.try_recv() {
            handled = true;
            match inc.reply {
                Some(reply) => {
                    let _ = reply.send(self.answer(&inc.cmd));
                }
                None => self.handle_command(inc.cmd, ctx),
            }
        }
        if handled {
            ctx.request_ui_pass(egui::ViewportId::ROOT);
        }
        self.lookups.prune(Instant::now());
        crate::crash::step(crate::crash::Step::NetworkSettings);
        // The clock: what must go on whatever the main window's state (#174). Minimized, egui
        // runs no `ui`, and the queues, the Scheduler's starts and stops, the download limits,
        // the kill switch, saving the list, the clipboard monitor, the update check, the tray and
        // the taskbar's progress all stood still until the window was restored.
        if self.settings.follows_system() {
            crate::pacfetch::watch_system(&self.rt);
        }
        crate::settings::share_proxy(self.settings.proxy());
        crate::settings::share_dns(self.settings.dns());
        crate::settings::share_video_cookies(&self.settings);
        if !self.headless {
            crate::crash::step(crate::crash::Step::Accessibility);
            self.follow_assistive_technology(ctx);
        }
        crate::crash::step(crate::crash::Step::NetworkAdapter);
        self.network_adapter_tick(ctx);
        crate::crash::step(crate::crash::Step::Limits);
        self.limit_restart_tick();
        self.debrid_tick();
        crate::crash::step(crate::crash::Step::Downloads);
        // The duplicate checks' looks at finished files, made beside the window.
        self.apply_gone_looks(ctx);
        // The resume states read beside the window at start.
        self.apply_state_reads();
        self.poll(ctx);
        // Here, not with the dialogs: hidden, no pass follows the run that stopped.
        self.finish_stopped();
        crate::crash::step(crate::crash::Step::RemoteTorrents);
        self.poll_remote_torrents();
        // What failed in any window, told here (dialogs::tell).
        if let Some((title, text)) = dialogs::told().pop() {
            self.notice = Some((title, text));
        }
        crate::crash::step(crate::crash::Step::Limits);
        self.apply_global_limit();
        // The app's own clock: egui's stands still while no window is painted.
        static START: std::sync::LazyLock<Instant> = std::sync::LazyLock::new(Instant::now);
        self.sample_speed(START.elapsed().as_secs_f64());
        // A server (#157) has no screen, clipboard or tray, and is updated by its image.
        if !self.headless {
            crate::crash::step(crate::crash::Step::UpdateCheck);
            self.auto_update_check(ctx);
            crate::crash::step(crate::crash::Step::Clipboard);
            self.watch_clipboard(ctx);
            crate::crash::step(crate::crash::Step::Tray);
            self.tray(ctx);
            // The taskbar button's bar: everything running, as one; red with an error.
            crate::crash::step(crate::crash::Step::Taskbar);
            crate::win32::taskbar_progress(crate::MAIN_TITLE, self.taskbar_shows());
        }
        if self
            .ticked
            .is_none_or(|t| t.elapsed() > Duration::from_secs(2))
        {
            self.ticked = Some(Instant::now());
            // For a crash report: what MDM has open and running (sent when it changes).
            crate::crash::step(crate::crash::Step::ReportState);
            crate::crash::state(
                self.items.len(),
                self.items.iter().filter(|i| i.live.is_some()).count(),
                self.queues.len(),
                ctx.pixels_per_point(),
            );
            crate::crash::step(crate::crash::Step::Torrents);
            self.torrent_tick();
            // Minimized, the windows these open (a limit's notice, Download
            // File Info for a copied link, an update) are made by a pass of the main window's
            // UI, which egui runs then only when asked: every 2 s, as the clock repaints.
            if ctx.input(|i| i.viewport().minimized == Some(true)) {
                ctx.request_ui_pass(egui::ViewportId::ROOT);
            }
        }
        ctx.request_repaint_after(Duration::from_secs(2));
        crate::crash::logic_end();
    }

    fn paint_frame(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        // The freeze watchdog times every frame's drawing, as it times its logic (crash.rs).
        crate::crash::frame_begin();
        // A lost graphics device is noticed before this frame paints (renderer.rs).
        crate::renderer::frame_begin();
        // Off-screen test runs: no window of ours may become the foreground one (win32.rs).
        if crate::offscreen() {
            crate::win32::keep_from_foreground();
        }
        crate::crash::window("main");
        let ctx = ui.ctx().clone();
        // Not in the frame the interface size changed in: the window's rect is measured at the
        // old one then.
        if self.follow_zoom(&ctx) {
            dialogs::publish_main_rect(&ctx);
        }
        // Incoming commands and the clock (downloads, queues, Scheduler, saving…): `logic`, just
        // before, which runs minimized too.
        self.poll_picks(&ctx);
        self.poll_imports();
        self.drop_target(&ctx);
        self.main_drops(&ctx);
        self.remember_layout(&ctx);
        // Light or dark: IDM follows Windows' app mode (checked every 2 s) unless View → Dark
        // Mode support is off. Switches live (IDM asks to restart). A change the look's watchers
        // saw wakes a frame, and the check runs in it rather than at its next 2 s.
        crate::crash::step(crate::crash::Step::Theme);
        let system_changed = crate::theme::system_changed();
        if system_changed
            || self
                .theme_checked
                .is_none_or(|t| t.elapsed() > Duration::from_secs(2))
        {
            self.theme_checked = Some(Instant::now());
            // A theme file added, removed or renamed, pywal's colours written or taken away:
            // View → Theme lists it. Nothing here reads the registry or the disk: `lookwatch`'s
            // threads do, and this takes what they found last (upstream issue 719).
            let files = crate::lookwatch::theme_files(&ctx);
            if let Some((seen, found)) = &files
                && *seen != self.theme_files_seen
            {
                self.theme_files_seen = *seen;
                self.theme_list = found.list.clone();
            }
            let changed = crate::theme::update(
                self.settings.dark_mode_support,
                self.settings.always_dark,
                &ctx,
            );
            // A theme made from pywal's colours follows the colours `wal` writes for each new
            // wallpaper.
            let changed = if crate::theme::follow_pywal(files.as_ref().map(|(_, f)| f)) {
                crate::theme::apply_theme(&ctx);
                true
            } else {
                changed
            };
            // The caption follows (first check: the window may not exist yet; retried). Only
            // then: asking DWM every 2 s caught the window's thread in a stalled system (#633).
            if changed || !self.caption_set {
                crate::crash::step(crate::crash::Step::Caption);
                crate::theme::apply_mode(&ctx);
                self.caption_set =
                    crate::win32::caption_dark(crate::MAIN_TITLE, crate::theme::dark_surface());
                // The menus Windows draws (the tray icon's, the window menu) too (upstream 682).
                crate::win32::menus_dark(crate::theme::dark_surface());
            }
            if changed {
                ctx.request_repaint();
            }
        }
        crate::crash::step(crate::crash::Step::MainWindow);
        egui::CentralPanel::no_frame()
            .frame(egui::Frame::new().fill(chrome::WINDOW_BG()))
            .show(ui, |ui| self.paint(ui));
        crate::crash::step(crate::crash::Step::Dialogs);
        self.dialogs(&ctx);
        crate::crash::frame_end();
        crate::renderer::frame_done(&ctx);
    }
}

/// A download no Download File Info answered: its address, login and browser context.
type Unseen = (url::Url, Option<(String, String)>, ipc::Command);

impl App {
    /// Quitting: downloads the browser handed over that never got their Download File Info
    /// (waiting their turn, or arriving at the last moment) go to the main queue as Download
    /// Later, not lost (the browser gave its own copy up). Commands after this get "gone".
    fn keep_unseen(&mut self) {
        let mut unseen: Vec<Unseen> = self
            .file_info_waiting
            .drain(..)
            .map(|(new, context)| (new.url, new.login, context))
            .collect();
        // The one Download File Info shows, unanswered (an early download is in the list
        // already).
        if let Some(fi) = self.file_info.take()
            && fi.early.is_none()
        {
            unseen.insert(0, (fi.url.clone(), fi.login.clone(), fi.context.clone()));
        }
        while let Ok(inc) = self.commands.try_recv() {
            if inc.reply.is_none()
                && let Some(url) = inc
                    .cmd
                    .url
                    .as_deref()
                    .and_then(|u| url::Url::parse(u.trim()).ok())
                    .filter(mdm_engine::supported)
            {
                unseen.push((url, None, inc.cmd));
            }
        }
        for (url, login, context) in unseen {
            let guessed = context.name.is_none();
            let name = context
                .name
                .clone()
                .unwrap_or_else(|| crate::model::browser_guess(&url, &context));
            let name = mdm_engine::naming::sanitize(&name);
            let category = Category::of(&name);
            let dir = self.settings.category_dir(category, &self.downloads);
            // Numbered on as it starts if the name is taken then (#743): no disk here (upstream
            // issue 1232).
            let dest = mdm_engine::naming::guess(&dir, &name);
            let size = context.size;
            let id = self.push_item(
                url,
                dest,
                category,
                String::new(),
                size,
                login,
                context,
                crate::i18n::mark("from the browser"),
            );
            self.name_guessed(id, guessed);
            self.number_at_start(id);
            self.queues[0].items.push(id);
        }
        // The channel's receiver goes with it: later commands are answered "gone".
        self.commands = std::sync::mpsc::channel().1;
    }
}

impl Drop for App {
    /// Exit, a closed window that quits, a headless run's end: [`App::finish`].
    fn drop(&mut self) {
        self.finish(None);
    }
}

/// How long the session's end may take ([`App::end_session`]): Windows lists a program that
/// takes 5 s over it as one that keeps the computer from shutting down. Windows only so far
/// (main.rs says what Linux and macOS do).
#[cfg(windows)]
const SESSION_END: Duration = Duration::from_millis(4000);

/// What of [`SESSION_END`] is kept for writing the list, after the downloads' last saves.
const SESSION_END_LIST: Duration = Duration::from_millis(1200);

/// How long an Exit waits for the running downloads' last saves (its window is gone by then).
const EXIT_STOP_WAIT: Duration = Duration::from_secs(10);

impl App {
    /// The session is ending (Windows: shut down, restart, sign out, or an installer closing
    /// MDM through the Restart Manager; `win32::on_session_end`): what an Exit does at its end,
    /// now, within [`SESSION_END`], on the window's thread between two frames. Nobody is there to
    /// answer a question: nothing is asked. The process ends right after (main.rs).
    #[cfg(windows)]
    pub fn end_session(&mut self) {
        tracing::info!("the session is ending: stopping the downloads and saving the list");
        self.exiting = true;
        self.finish(Some(Instant::now() + SESSION_END));
    }

    /// The tray icon goes, as at an Exit: when only MDM is closed (the Restart Manager) and the
    /// session goes on, it would stay in the notification area until the pointer passed over it.
    /// Last, once all is saved: the shell may be slow to answer (#747).
    #[cfg(windows)]
    pub fn take_down_tray(&mut self) {
        self.tray = None;
    }

    /// Every end's last work, once (`Drop`, or [`App::end_session`] before the process ends):
    /// the downloads that run stop and save where they are, so they resume there at the next
    /// start; the feeds, the list and the settings are written. `deadline`: the session's end,
    /// which can't wait for a disk that holds its writes; an Exit waits for the list however
    /// long it takes.
    fn finish(&mut self, deadline: Option<Instant>) {
        let began = Instant::now();
        // The longest first: the downloads save while the rest is done.
        let stopping = self.stop_for_the_end();
        // An archive being extracted stops; its staging folder goes with it.
        self.extracts.stop();
        // No wake for a queue MDM won't be there to start.
        self.wake.clear();
        self.keep_unseen();
        let saves_by = deadline.map_or(began + EXIT_STOP_WAIT, |d| {
            d.checked_sub(SESSION_END_LIST).unwrap_or(d)
        });
        let unsaved = self.wait_stopped(&stopping, saves_by);
        // Those paused a moment before, still writing to a slow disk (upstream issue 1328):
        // their rows say they are stopped already.
        let settling = mdm_engine::naming::wait_all_settled(saves_by);
        if settling > 0 {
            tracing::warn!(
                "{settling} paused download(s) still saving after {} ms: those resume from their \
                 last save",
                began.elapsed().as_millis()
            );
        }
        match (stopping.len(), unsaved) {
            (0, _) => {}
            (n, 0) => tracing::info!(
                "{n} download(s) stopped, each saved where it was ({} ms)",
                began.elapsed().as_millis()
            ),
            (n, u) => tracing::warn!(
                "{n} download(s) stopped, {u} still saving after {} ms: those resume from \
                 their last save",
                began.elapsed().as_millis()
            ),
        }
        // The files of downloads deleted just before (upstream issue 1170), a little while: a
        // disk that holds them doesn't hold the end (they stay then).
        let left = deadline.map_or(Duration::from_secs(3), |d| {
            d.saturating_duration_since(Instant::now())
                .min(Duration::from_secs(3))
        });
        if !self.deleter.finish(left) {
            tracing::warn!("delete: some deleted downloads' files were still being deleted");
        }
        // The feeds as last handed to their saver.
        if !self.rss_saver.flush_until(deadline) {
            tracing::warn!("rss: the feeds weren't written in time");
        }
        // The last state, after what the saver has in hand.
        if let Err(e) = self.saver.save(
            self.next_id,
            &self.items,
            &self.settings_to_save(),
            &self.queues,
        ) {
            tracing::warn!("the list wasn't saved: {e}");
        } else if !self.saver.flush_until(deadline) {
            tracing::warn!("the list wasn't written in time (the disk held it)");
        } else if deadline.is_some() {
            tracing::info!("the list is saved ({} ms)", began.elapsed().as_millis());
        }
    }

    /// The end ([`App::finish`]): the file downloads that run are stopped as Stop stops them,
    /// which flushes what they received and saves their resume state; their ids. Torrents keep
    /// their own resume data as they go, and a video's or a gallery's helpers end with MDM.
    fn stop_for_the_end(&self) -> Vec<u64> {
        self.items
            .iter()
            .filter_map(|i| match i.live.as_ref().map(|l| &l.dl) {
                Some(model::Job::File(d)) => {
                    d.cancel();
                    Some(i.id)
                }
                _ => None,
            })
            .collect()
    }

    /// Wait until the downloads `ids` have ended (their last state saved) or `until`; how many
    /// still run then.
    fn wait_stopped(&self, ids: &[u64], until: Instant) -> usize {
        loop {
            let running = self
                .items
                .iter()
                .filter(|i| ids.contains(&i.id))
                .filter_map(|i| i.live.as_ref())
                .filter(|l| !ended(&l.dl.snapshot().state))
                .count();
            if running == 0 || Instant::now() >= until {
                return running;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

/// A download's run is over, its last state saved: done, failed or stopped.
fn ended(state: &mdm_engine::download::State) -> bool {
    use mdm_engine::download::State;
    matches!(state, State::Done | State::Failed | State::Cancelled)
}

/// The event log's line when a seeding limit stops a torrent's sharing.
fn sharing_stopped_note(why: crate::torrents::Reached) -> String {
    match why {
        crate::torrents::Reached::Ratio(r) => crate::i18n::fmt(
            // i18n: event log entry, past tense: a finished torrent stopped being shared to others because its share ratio (sent ÷ received) reached the limit set in Torrent settings; {ratio} = e.g. 2.00
            crate::i18n::t("Sharing stopped: the share ratio reached {ratio}"),
            &[("ratio", &crate::i18n::decimal(r, 2))],
        ),
        crate::torrents::Reached::Time(s) => crate::i18n::fmt(
            // i18n: event log entry, past tense: a finished torrent stopped being shared to others after the time set in Torrent settings; {time} = e.g. 1 hour(s) 15 min
            crate::i18n::t("Sharing stopped after sharing for {time}"),
            &[("time", &model::time(s as f64))],
        ),
    }
}

/// What one side (torrents, or file downloads) may take of the global cap (bytes/s) while the
/// other uses `other`: half of it at least, and what the other leaves when that is more; never
/// under 1 KB/s (the limiter takes 0 as no limit).
///
/// A video's or a gallery's speed limit as it starts (#708): the lower of `one` (its own limit,
/// else the one for one file) and an even share of `global` (the limit for all downloads as file
/// downloads have it now) with the `others` running; never under 1 KB/s.
fn helper_rate(one: Option<u64>, global: Option<u64>, others: u64) -> Option<u64> {
    let share = global.map(|g| (g / (others + 1)).max(1024));
    match (one, share) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    }
}

/// An other side within 15% of its half counts as using its half: measured speeds wobble, and
/// taking every dip as room to grow kept both sides over their halves (measured: 463 + 398
/// KB/s under an 800 KB/s cap).
fn share(cap: u64, other: f64) -> u64 {
    let half = cap / 2;
    let other = other.max(0.0);
    let rest = if other >= half as f64 * 0.85 {
        half
    } else {
        cap.saturating_sub(other as u64)
    };
    rest.max(half).max(1024)
}

#[cfg(test)]
mod move_many_tests {
    use super::place_in;

    /// #333: a selection moved to one folder keeps each its own name, or the next free one when
    /// several would land on the same name (not started: no file yet) or one is on the disk.
    #[test]
    fn a_selection_gets_a_free_name_each() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        std::fs::write(d.join("a.zip"), b"x").unwrap();
        let mut taken = std::collections::HashSet::new();
        let names: Vec<String> = ["a.zip", "a.zip", "b.bin", "b.bin"]
            .iter()
            .map(|n| {
                place_in(d, n, &mut taken)
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        assert_eq!(names, ["a (1).zip", "a (2).zip", "b.bin", "b (1).bin"]);
    }
}

#[cfg(test)]
mod same_name_tests {
    use super::{Item, place_to_take};
    use crate::model::{Category, Status};
    use std::path::Path;

    fn row(id: u64, dest: &Path, status: Status, downloaded: u64) -> Item {
        let url = format!("http://files.test/{id}/master.mp4")
            .parse()
            .unwrap();
        let mut i = Item::new(id, url, dest.to_owned(), Category::Video);
        i.status = status;
        i.downloaded = downloaded;
        i
    }

    fn name(p: Option<std::path::PathBuf>) -> Option<String> {
        p.map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
    }

    /// #442: of two rows waiting under one name the first to start keeps it; the other goes to
    /// the next free one, not to the same file. A row with its own data never moves.
    #[test]
    fn a_row_leaves_a_name_another_row_holds() {
        let dir = tempfile::tempdir().unwrap();
        let at = dir.path().join("master.mp4");
        let waiting = |id| row(id, &at, Status::Queued, 0);
        let free = Some("master (1).mp4");

        // Both only waiting: nobody has it yet, the one starting stays.
        let items = [waiting(1), waiting(2)];
        assert_eq!(place_to_take(&items[0], &items), None);

        // The other is part-way (its pieces and resume state are at that name).
        let items = [row(1, &at, Status::Stopped, 500), waiting(2)];
        assert_eq!(name(place_to_take(&items[1], &items)).as_deref(), free);
        // And the part-way one resumes where it is, whoever else waits for the name.
        assert_eq!(place_to_take(&items[0], &items), None);

        // The other finished, its file there.
        std::fs::write(&at, b"x").unwrap();
        let items = [row(1, &at, Status::Complete, 1), waiting(2)];
        assert_eq!(name(place_to_take(&items[1], &items)).as_deref(), free);
        // Finished, but its file is gone: the name is free again.
        std::fs::remove_file(&at).unwrap();
        assert_eq!(place_to_take(&items[1], &items), None);

        // A crash left the list's count at nothing, but the resume state says whose the pieces
        // are: that row stays and resumes, the other leaves.
        let state = mdm_engine::state::state_path(&at);
        let mut items = [waiting(1), waiting(2)];
        let url = items[0].url.clone();
        mdm_engine::state::ResumeState::new(url.clone(), url, at.clone(), 9, Default::default())
            .write(&state)
            .unwrap();
        assert_eq!(place_to_take(&items[0], &items), None);
        assert_eq!(name(place_to_take(&items[1], &items)).as_deref(), free);
        items[0].status = Status::Stopped;
        assert_eq!(name(place_to_take(&items[1], &items)).as_deref(), free);
        std::fs::remove_file(&state).unwrap();

        // Another folder's row of that name is no clash.
        let other = tempfile::tempdir().unwrap();
        let there = other.path().join("master.mp4");
        let items = [row(1, &there, Status::Stopped, 5), waiting(2)];
        assert_eq!(place_to_take(&items[1], &items), None);
    }

    /// A video's stem has to be free whatever the extension: yt-dlp would take another file of
    /// that stem for its own and call the video downloaded.
    #[test]
    fn a_video_leaves_a_stem_another_row_holds() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        let mut video = row(2, &d.join("master.mp4"), Status::Queued, 0);
        video.video = Some(crate::model::VideoSpec {
            selector: "b".into(),
            subs: Default::default(),
            parts: Vec::new(),
        });
        let items = [row(1, &d.join("Master.webm"), Status::Stopped, 9), video];
        assert_eq!(
            name(place_to_take(&items[1], &items)).as_deref(),
            Some("master (1).mp4")
        );
    }
}

#[cfg(test)]
mod at_login_tests {
    use super::{AtLogin, TRAY_GRACE, at_login};
    use std::time::Duration;

    /// Where a start with the session leaves the window (#226), in each order its tray icon and
    /// the desktop's tray can come in.
    #[test]
    fn the_window_waits_for_the_tray_then_stays_there_or_shows_minimized() {
        let s = Duration::from_secs;
        let icon = |d| Some(s(d));
        // The tray first (Windows, KDE): MDM's icon registered, the window stays hidden.
        assert_eq!(at_login(s(0), icon(0), true), AtLogin::Tray);
        // The decision first (XFCE: MDM looked before its own icon had registered; GNOME: the
        // AppIndicator extension's tray came 11.5 s after MDM's icon): waited for, hidden, then
        // the tray.
        assert_eq!(at_login(s(0), None, false), AtLogin::Wait);
        assert_eq!(at_login(s(0), icon(0), false), AtLogin::Wait);
        assert_eq!(at_login(s(13), icon(12), true), AtLogin::Tray);
        assert_eq!(
            at_login(s(60), TRAY_GRACE.checked_sub(s(1)), true),
            AtLogin::Tray
        );
        // The grace counts from MDM's icon: a slow start of its own leaves the desktop its time.
        assert_eq!(at_login(TRAY_GRACE + s(5), icon(5), false), AtLogin::Wait);
        // No tray within the grace period (a desktop without one, #59; Windows' taskbar not
        // there to take the icon): shown, minimized.
        assert_eq!(
            at_login(TRAY_GRACE, Some(TRAY_GRACE), false),
            AtLogin::Minimize
        );
        // No icon at all (the tray couldn't be made): the grace from the start.
        assert_eq!(at_login(TRAY_GRACE, None, false), AtLogin::Minimize);
        assert_eq!(at_login(s(60), None, true), AtLogin::Minimize);
    }
}

#[cfg(test)]
mod tray_toggle_tests {
    use super::{TRAY_TOGGLE_GRACE, tray_toggle_hide};
    use std::time::Duration;

    /// A left click on the tray icon toggles (upstream issues 520, 640): hidden or minimized
    /// shows; in front hides; behind other windows shows.
    #[test]
    fn only_a_window_in_front_hides() {
        let ms = Duration::from_millis;
        let (just_now, long_ago) = (
            Some(TRAY_TOGGLE_GRACE - ms(1)),
            Some(TRAY_TOGGLE_GRACE + ms(1)),
        );
        // Hidden or minimized: always shows, whatever else says.
        assert!(!tray_toggle_hide(
            true,
            false,
            Some(false),
            None,
            Some(true)
        ));
        assert!(!tray_toggle_hide(false, true, Some(true), None, Some(true)));
        // Focused: hides.
        assert!(tray_toggle_hide(false, false, Some(true), None, None));
        // The click took the focus just now: still in front, hides.
        assert!(tray_toggle_hide(false, false, Some(false), just_now, None));
        // Focus gone long ago (the ^ flyout took it), nothing over the window: hides.
        assert!(tray_toggle_hide(
            false,
            false,
            Some(false),
            long_ago,
            Some(true)
        ));
        // Behind other windows: shows.
        assert!(!tray_toggle_hide(
            false,
            false,
            Some(false),
            long_ago,
            Some(false)
        ));
        assert!(!tray_toggle_hide(
            false,
            false,
            Some(false),
            None,
            Some(false)
        ));
        // Unknown: show, never hide.
        assert!(!tray_toggle_hide(false, false, None, None, None));
        assert!(!tray_toggle_hide(
            false,
            false,
            None,
            Some(Duration::ZERO),
            None
        ));
    }
}

#[cfg(test)]
mod global_cap_tests {
    use super::{helper_rate, share};

    /// #708: a video's or a gallery's limit as it starts: its own (or the one for one file), and
    /// an even share of the limit for all downloads with the other helpers running.
    #[test]
    fn a_helper_starts_under_both_limits() {
        const K: u64 = 1024;
        assert_eq!(helper_rate(None, None, 0), None);
        assert_eq!(helper_rate(Some(500 * K), None, 3), Some(500 * K));
        assert_eq!(helper_rate(None, Some(500 * K), 0), Some(500 * K));
        assert_eq!(
            helper_rate(None, Some(500 * K), 1),
            Some(250 * K),
            "shared by two"
        );
        assert_eq!(helper_rate(Some(200 * K), Some(500 * K), 1), Some(200 * K));
        assert_eq!(helper_rate(Some(400 * K), Some(500 * K), 1), Some(250 * K));
        assert_eq!(
            helper_rate(None, Some(2 * K), 9),
            Some(K),
            "never under 1 KB/s"
        );
    }

    #[test]
    fn each_side_gets_half_and_what_the_other_leaves() {
        let cap = 800 * 1024;
        assert_eq!(share(cap, 0.0), cap, "the other idle: all of it");
        assert_eq!(share(cap, 100.0 * 1024.0), 700 * 1024, "a slow other side");
        assert_eq!(share(cap, 300.0 * 1024.0), 500 * 1024);
        assert_eq!(share(cap, 400.0 * 1024.0), 400 * 1024);
        assert_eq!(
            share(cap, 350.0 * 1024.0),
            400 * 1024,
            "a wobble under its half"
        );
        assert_eq!(share(cap, 800.0 * 1024.0), 400 * 1024, "half at least");
        assert_eq!(
            share(cap, 5e9),
            400 * 1024,
            "the other measured over the cap"
        );
        assert_eq!(share(1024, 0.0), 1024);
        assert_eq!(share(1500, 1500.0), 1024, "at least 1 KB/s");
    }
}

#[cfg(test)]
mod referrer_tests {
    use super::sent_referrer;

    #[test]
    fn referrers_as_browsers_send_them() {
        let url = |u: &str| url::Url::parse(u).unwrap();
        let page = "https://shop.test/orders/123?tab=2#top";
        assert_eq!(
            sent_referrer(&url("https://shop.test/invoice.pdf"), page).as_deref(),
            Some("https://shop.test/orders/123?tab=2"),
            "same site: the whole address, no fragment"
        );
        assert_eq!(
            sent_referrer(&url("https://cdn.test/a.zip"), page).as_deref(),
            Some("https://shop.test/"),
            "another site: the origin only"
        );
        assert_eq!(
            sent_referrer(&url("http://plain.test/a.zip"), page),
            None,
            "https to http: none"
        );
        assert_eq!(
            sent_referrer(&url("https://x.test/a"), "javascript:void(0)"),
            None
        );
    }

    #[test]
    fn a_drive_players_button_downloads_the_file() {
        use super::{drive_file_behind_player, ipc};
        let page = "https://drive.google.com/file/d/1s52ek_4YTDRt_EOkx1FS53u-vJa0c4nu/view";
        let cmd = |video: &str, referer: Option<&str>| ipc::Command {
            video_page: Some(video.to_owned()),
            referer: referer.map(str::to_owned),
            ..Default::default()
        };
        assert_eq!(
            drive_file_behind_player(&cmd(page, None)).as_deref(),
            Some(page)
        );
        let stream = "https://abc.c.drive.google.com/videoplayback?id=1";
        assert_eq!(
            drive_file_behind_player(&cmd(stream, Some(page))).as_deref(),
            Some(page)
        );
        // Another site's video, even when reached from a Drive page, stays a video.
        assert_eq!(
            drive_file_behind_player(&cmd("https://www.youtube.com/watch?v=x", Some(page))),
            None
        );
        let folder = "https://drive.google.com/drive/folders/1s52ek_4YTDRt_EOkx1FS53u-vJa0c4nu";
        assert_eq!(drive_file_behind_player(&cmd(folder, None)), None);
    }

    /// The quality menu leaves a Drive file's player to the window's click (the file itself),
    /// and everything to it in a run without a window.
    #[test]
    fn the_quality_menu_leaves_drive_and_headless_to_the_window() {
        use super::{ipc, menu_needs_window};
        let page = "https://drive.google.com/file/d/1s52ek_4YTDRt_EOkx1FS53u-vJa0c4nu/view";
        let look = |address: &str, referer: Option<&str>| ipc::Command {
            video_lookup: Some(ipc::VideoLookup {
                address: address.to_owned(),
                ..Default::default()
            }),
            referer: referer.map(str::to_owned),
            startup: true,
            ..Default::default()
        };
        assert!(menu_needs_window(&look(page, None), false));
        let stream = "https://abc.c.drive.google.com/videoplayback?id=1";
        assert!(menu_needs_window(&look(stream, Some(page)), false));
        let video = look("https://www.youtube.com/watch?v=x", Some(page));
        assert!(!menu_needs_window(&video, false));
        assert!(menu_needs_window(&video, true), "no window to show it");
        assert!(menu_needs_window(&look("file:///C:/v.mp4", None), false));
        assert!(menu_needs_window(&look("", None), false));
        let poll = ipc::Command {
            video_poll: Some("abc".into()),
            ..Default::default()
        };
        assert!(!menu_needs_window(&poll, false));
        assert!(menu_needs_window(&poll, true));
    }
}

#[cfg(test)]
mod video_menu_tests {
    use super::*;
    use mdm_tools::video::{InfoSlot, Preloaded};

    const SELECTOR: &str = "bv*[height=720]+ba/b[height=720]";

    fn page() -> url::Url {
        url::Url::parse("https://videos.test/watch?v=1").unwrap()
    }

    /// The browser's quality menu queues a choice (Options: only add to the queue) in the main
    /// queue, never through the queue panel, which would open in the main window and, cancelled,
    /// leave it in no queue; the Download video window's Later still asks when Options say so.
    #[test]
    fn a_choice_from_the_browser_is_queued_without_asking() {
        // The quality menu.
        assert_eq!(video_goes(false, true, true), VideoGoes::MainQueue);
        assert_eq!(video_goes(false, true, false), VideoGoes::MainQueue);
        assert_eq!(video_goes(true, true, true), VideoGoes::Start);
        // The Download video window, as before.
        assert_eq!(video_goes(false, false, true), VideoGoes::AskQueue);
        assert_eq!(video_goes(false, false, false), VideoGoes::MainQueue);
        assert_eq!(video_goes(true, false, true), VideoGoes::Start);
    }

    /// The browser hears of a new download (started or queued), or `sent`: the app asks, looks
    /// at the finished file first, or opened or resumed the one already there.
    #[test]
    fn what_the_browser_is_told_of_its_choice() {
        use ipc::api::lookup;
        assert_eq!(menu_state(true, true), lookup::STARTED);
        assert_eq!(menu_state(true, false), lookup::QUEUED);
        assert_eq!(menu_state(false, true), lookup::SENT);
        assert_eq!(menu_state(false, false), lookup::SENT);
    }

    /// A video is the same download only on the same page in the same quality; a plain download
    /// of that address is not a video's duplicate.
    #[test]
    fn a_video_is_a_duplicate_in_the_same_quality_only() {
        let mut item = Item::new(1, page(), PathBuf::from("Clip.mp4"), Category::Video);
        assert!(!same_video(&item, &page(), SELECTOR), "not a video");
        item.video = Some(model::VideoSpec {
            selector: SELECTOR.into(),
            subs: Default::default(),
            parts: Vec::new(),
        });
        assert!(same_video(&item, &page(), SELECTOR));
        assert!(!same_video(
            &item,
            &page(),
            "bv*[height=360]+ba/b[height=360]"
        ));
        let other = url::Url::parse("https://videos.test/watch?v=2").unwrap();
        assert!(!same_video(&item, &other, SELECTOR));
    }

    fn preloaded(slot: &InfoSlot) -> Option<Preloaded> {
        Some(Preloaded {
            slot: slot.clone(),
            selector: SELECTOR.into(),
            label: "720p".into(),
            merge: true,
        })
    }

    /// The menu's look-up goes with a download started now, while fresh: not with one queued,
    /// nor one added on a duplicate question answered after the look-ups are forgotten (its
    /// links will have expired; it looks the page up itself, as at its start).
    #[test]
    fn a_late_answer_drops_the_menus_look_up() {
        let born = Instant::now();
        let slot = InfoSlot::new(born);
        let ttl = crate::videolookup::TTL;
        let pre = || preloaded(&slot);
        assert!(kept_lookup(pre(), VideoGoes::Start, born).is_some());
        let just = born + ttl - Duration::from_secs(1);
        assert!(kept_lookup(pre(), VideoGoes::Start, just).is_some());
        assert!(kept_lookup(pre(), VideoGoes::Start, born + ttl).is_none());
        let hours = born + Duration::from_secs(3 * 3600);
        assert!(kept_lookup(pre(), VideoGoes::Start, hours).is_none());
        assert!(kept_lookup(pre(), VideoGoes::MainQueue, born).is_none());
        assert!(kept_lookup(pre(), VideoGoes::AskQueue, born).is_none());
        assert_eq!(slot.holders(), 1, "every one dropped");
    }
}

#[cfg(test)]
mod trim_tests {
    use super::next_trim;
    use std::time::Duration;

    /// The tray gives memory back 2 s after hiding, 2 minutes after hiding, then every
    /// 10 minutes (#72).
    #[test]
    fn hidden_memory_is_given_back_at_2_s_2_min_then_every_10_min() {
        let mut at = Duration::ZERO;
        let times: Vec<u64> = (0..4)
            .map(|done| {
                at += next_trim(done);
                at.as_secs()
            })
            .collect();
        assert_eq!(times, [2, 120, 720, 1320]);
    }
}

#[cfg(test)]
mod page_data_tests {
    use super::page_data_for;

    const PAGE: Option<&str> = Some("https://forum.example/thread/1");
    const DATA: Option<&str> = Some("a=1");

    #[test]
    fn links_take_what_belongs_to_them() {
        let got = |link| page_data_for(link, PAGE, DATA);
        assert_eq!(got("https://forum.example/files/a.zip").as_deref(), DATA);
        assert_eq!(got("https://FORUM.example/b.zip").as_deref(), DATA);
        assert_eq!(got("https://other.test/a.zip"), None);
        assert_eq!(got("https://forum.example.other.test/a.zip"), None);
        assert_eq!(got("https://cdn.forum.example/a.zip"), None);
        assert_eq!(got("http://forum.example/a.zip"), None);
        assert_eq!(got("not an address"), None);
    }

    #[test]
    fn no_page_or_nothing_to_take() {
        assert_eq!(page_data_for("https://a.test/x", None, DATA), None);
        assert_eq!(
            page_data_for("https://a.test/x", Some("https://a.test/"), None),
            None
        );
        assert_eq!(page_data_for("https://a.test/x", Some("nope"), DATA), None);
    }
}

#[cfg(test)]
mod window_thread_tests {
    //! Upstream issue 1229: a start over at the same place, and the duplicate check, never wait
    //! for the disk on the window's thread.
    use super::*;
    use std::path::Path;
    use std::sync::{Arc, Mutex};

    /// What the window does at once, whatever the disk does.
    const AT_ONCE: Duration = Duration::from_millis(500);

    /// The window's state with `items` on a runtime that runs (the downloads started run their
    /// tasks), its downloads folder `downloads`.
    fn app(items: Vec<Item>, downloads: &Path) -> std::mem::ManuallyDrop<App> {
        let rt = Box::leak(Box::new(
            tokio::runtime::Builder::new_multi_thread()
                .worker_threads(1)
                .enable_all()
                .build()
                .unwrap(),
        ));
        let loaded = store::Loaded {
            next_id: 100,
            items,
            settings: Settings::default(),
            queues: Vec::new(),
        };
        let (_, commands) = std::sync::mpsc::channel();
        // Never dropped: an App saves its list as it goes.
        let mut app = std::mem::ManuallyDrop::new(App::assemble(
            &egui::Context::default(),
            rt.handle().clone(),
            commands,
            loaded,
            crate::Start::Shown,
        ));
        app.downloads = downloads.to_owned();
        app
    }

    /// An address nothing answers.
    fn address(name: &str) -> url::Url {
        url::Url::parse(&format!("http://127.0.0.1:9/{name}")).unwrap()
    }

    fn row(id: u64, dest: &Path, status: Status) -> Item {
        let name = dest.file_name().unwrap().to_string_lossy().into_owned();
        let mut i = Item::new(id, address(&name), dest.to_owned(), Category::General);
        i.status = status;
        i
    }

    fn get(app: &App, id: u64) -> &Item {
        app.items.iter().find(|i| i.id == id).unwrap()
    }

    /// The app's deletes on a disk that answers once the returned guard is dropped (every file
    /// in `dir`); the files deleted, in order.
    fn slow_deletes(
        app: &mut App,
        dir: &Path,
    ) -> (std::sync::MutexGuard<'static, ()>, Arc<Mutex<Vec<PathBuf>>>) {
        let gate: &'static Mutex<()> = Box::leak(Box::new(Mutex::new(())));
        let held = gate.lock().unwrap();
        let seen: Arc<Mutex<Vec<PathBuf>>> = Arc::default();
        let (dir, record) = (dir.to_owned(), seen.clone());
        app.deleter = crate::deleter::Deleter::with(
            move |p| {
                if p.starts_with(&dir) {
                    drop(gate.lock().unwrap());
                }
                record.lock().unwrap().push(p.to_owned());
                std::fs::remove_file(p)
            },
            |_| {},
        );
        (held, seen)
    }

    /// Redownload, and a restart under the same name (Download File Info's early start given
    /// another answer), delete the old state and part file beside the window, and their starts
    /// wait for that on their own tasks: both calls return at once, nothing is started at the
    /// place nor resumed from the old state while the disk holds the delete (a state that doesn't
    /// read would fail them at once), and they go on once it is done.
    #[test]
    fn a_restart_at_the_same_place_waits_for_its_old_files_beside_the_window() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = (dir.path().join("a.bin"), dir.path().join("b.bin"));
        for dest in [&a, &b] {
            std::fs::write(state_path(dest), b"not a state").unwrap();
            std::fs::write(mdm_engine::naming::part_path(dest), b"old part").unwrap();
        }
        std::fs::write(&a, b"the finished file").unwrap();
        let mut app = app(
            vec![row(1, &a, Status::Complete), row(2, &b, Status::Stopped)],
            dir.path(),
        );
        let (held, seen) = slow_deletes(&mut app, dir.path());
        let at = Instant::now();
        app.redownload(1);
        app.after_stop.push((2, Some((b.clone(), true))));
        app.finish_stopped();
        assert!(at.elapsed() < AT_ONCE, "the window doesn't wait");
        assert!(get(&app, 1).live.is_some() && get(&app, 2).live.is_some());
        std::thread::sleep(Duration::from_millis(500));
        for id in [1, 2] {
            let run = get(&app, id).live.as_ref().unwrap().dl.snapshot();
            assert!(run.failure.is_none(), "{id} waits: {:?}", run.failure);
        }
        assert!(state_path(&a).exists() && state_path(&b).exists());
        assert!(
            a.exists(),
            "Redownload keeps the finished file until the new one is whole"
        );
        drop(held);
        let end = Instant::now() + Duration::from_secs(10);
        while state_path(&a).exists() || state_path(&b).exists() {
            assert!(Instant::now() < end, "the deletes never came");
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(
            *seen.lock().unwrap(),
            [
                state_path(&a),
                mdm_engine::naming::part_path(&a),
                state_path(&b),
                mdm_engine::naming::part_path(&b),
            ],
            "in order, the finished file of a Redownload kept"
        );
        // Started from scratch (failing on an address nothing answers), never from the old state.
        std::thread::sleep(Duration::from_millis(500));
        for id in [1, 2] {
            let run = get(&app, id).live.as_ref().unwrap().dl.snapshot();
            assert!(
                !matches!(run.failure, Some(mdm_engine::Error::BadState(_))),
                "{id}: {:?}",
                run.failure
            );
            app.stop(id);
        }
    }

    /// Download File Info given another name and Later on a download that started early, the
    /// main queue running with a free slot: the queue never starts it again under its old name
    /// while its move waits for it to stop. It did, and the file that run finished was deleted
    /// as the early start's.
    #[test]
    fn a_running_queue_waits_for_an_early_starts_new_name() {
        let dir = tempfile::tempdir().unwrap();
        let (old, new) = (dir.path().join("old.bin"), dir.path().join("new.bin"));
        // One stopped by hand keeps the queue running (an empty one is done), its slots free.
        let held = row(1, &dir.path().join("held.bin"), Status::Stopped);
        let mut app = app(vec![held], dir.path());
        let lab = app
            .rt
            .block_on(mdm_labserver::LabServer::start(Default::default()))
            .unwrap();
        let ctx = egui::Context::default();
        app.settings.start_immediately = true;
        // Later goes straight into the main queue.
        app.settings.queue_panel_later = false;
        app.stopped_by_hand.insert(1);
        app.queues[0].items.push(1);
        app.queues[0].running = true;
        let (gate, seen) = slow_deletes(&mut app, dir.path());
        drop(gate);
        // About a second long: still running when the dialog is answered.
        let url = url::Url::parse(&lab.url("/gen/200K/old.bin?rate=200K")).unwrap();
        let named = ipc::Command {
            name: Some("old.bin".into()),
            size: Some(200 << 10),
            ..Default::default()
        };
        app.open_file_info(dialogs::NewUrl { url, login: None }, named, &ctx);
        let mut fi = app.file_info.take().unwrap();
        fi.save_as = old.display().to_string();
        let end = Instant::now() + Duration::from_secs(10);
        while fi.early.is_none() {
            assert!(Instant::now() < end, "it never started early");
            app.start_early(&mut fi);
            std::thread::sleep(Duration::from_millis(5));
        }
        let id = fi.early.unwrap();
        while get(&app, id).downloaded == 0 {
            assert!(Instant::now() < end, "nothing came");
            app.poll(&ctx);
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(get(&app, id).live.is_some() && get(&app, id).dest == old);
        fi.save_as = new.display().to_string();
        app.adopt_early(&fi, id, dialogs::Start::Later);
        // Frames, in their order: the clock, then the dialogs.
        while !(app.after_stop.is_empty() && get(&app, id).status == Status::Complete) {
            assert!(Instant::now() < end, "it never finished");
            app.poll(&ctx);
            app.finish_stopped();
            std::thread::sleep(Duration::from_millis(5));
            assert!(
                !seen.lock().unwrap().contains(&old),
                "a finished file was deleted"
            );
        }
        assert_eq!(get(&app, id).dest, new);
        assert_eq!(std::fs::metadata(&new).unwrap().len(), 200 << 10);
        assert!(!old.exists());
    }

    /// Later on a download the limit holds leaves it to its queue: the limit's end doesn't start
    /// it, its name changed or not.
    #[test]
    fn later_leaves_a_held_download_to_its_queue() {
        for renamed in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let (old, new) = (dir.path().join("old.bin"), dir.path().join("new.bin"));
            let mut app = app(vec![row(1, &old, Status::Queued)], dir.path());
            let (gate, _seen) = slow_deletes(&mut app, dir.path());
            drop(gate);
            let ctx = egui::Context::default();
            app.settings.queue_panel_later = false;
            let url = get(&app, 1).url.clone();
            app.open_file_info(
                dialogs::NewUrl { url, login: None },
                Default::default(),
                &ctx,
            );
            let mut fi = app.file_info.take().unwrap();
            let to = if renamed { &new } else { &old };
            fi.save_as = to.display().to_string();
            (app.quota.blocked, app.quota.held) = (true, vec![1]);
            app.adapter_paused.push(1);
            app.adopt_early(&fi, 1, dialogs::Start::Later);
            app.finish_stopped();
            app.settings.limits_on = false;
            app.poll(&ctx);
            assert!(app.shows.is_empty(), "renamed: {renamed}");
            assert!(app.adapter_paused.is_empty());
            assert_eq!(get(&app, 1).dest, *to);
            assert_eq!(get(&app, 1).status, Status::Queued);
        }
    }

    /// No start goes ahead for one that waits to start over, whoever asks.
    #[test]
    fn nothing_starts_what_waits_for_its_new_name() {
        let dir = tempfile::tempdir().unwrap();
        let (old, new) = (dir.path().join("old.bin"), dir.path().join("new.bin"));
        let mut app = app(vec![row(1, &old, Status::Stopped)], dir.path());
        app.after_stop.push((1, Some((new, false))));
        app.adapter_paused.push(1);
        app.network_adapter_tick(&egui::Context::default());
        app.start(1, Show::None);
        assert!(app.shows.is_empty() && get(&app, 1).live.is_none());
    }

    /// The download limit's end starts again what it held, but not one that waits to start over
    /// under another name (Download File Info's answer): never under its old one.
    #[test]
    fn the_limits_end_waits_for_an_early_starts_new_name() {
        let dir = tempfile::tempdir().unwrap();
        let (old, new) = (dir.path().join("old.bin"), dir.path().join("new.bin"));
        let other = row(2, &dir.path().join("other.bin"), Status::Queued);
        let mut app = app(vec![row(1, &old, Status::Queued), other], dir.path());
        let (gate, _seen) = slow_deletes(&mut app, dir.path());
        drop(gate);
        app.settings.limits_on = false;
        (app.quota.blocked, app.quota.held) = (true, vec![1, 2]);
        app.after_stop.push((1, Some((new.clone(), true))));
        app.poll(&egui::Context::default());
        let started = |a: &App| a.shows.iter().map(|(id, _)| *id).collect::<Vec<_>>();
        assert_eq!(started(&app), [2]);
        app.finish_stopped();
        assert!(app.after_stop.is_empty());
        assert_eq!(get(&app, 1).dest, new);
        assert_eq!(started(&app), [2, 1]);
    }

    /// Adding an address already in the list as a finished download doesn't look at its file on
    /// the window's thread (#342's check, 21 s for a share that is off): the add waits for the
    /// look beside the window, then goes on with its answer; here Options' overwrite: the old row
    /// goes, its file beside the window, and the new copy takes its name.
    #[test]
    fn a_duplicates_finished_file_is_looked_at_beside_the_window() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("a.bin");
        std::fs::write(&a, b"the old copy").unwrap();
        let mut app = app(vec![row(1, &a, Status::Complete)], dir.path());
        app.settings.duplicate_action = 2;
        let gate = Arc::new(Mutex::new(()));
        let held = gate.lock().unwrap();
        app.gone_check = {
            let gate = gate.clone();
            Arc::new(move |dest: &Path| {
                drop(gate.lock().unwrap());
                model::finished_file_gone(Status::Complete, dest)
            })
        };
        let add = || ipc::Command {
            url: Some(address("a.bin").to_string()),
            silent: true,
            later: true,
            ..Default::default()
        };
        let ctx = egui::Context::default();
        let at = Instant::now();
        app.handle_command(add(), &ctx);
        app.handle_command(add(), &ctx);
        assert!(at.elapsed() < AT_ONCE, "the window doesn't wait");
        assert_eq!(app.items.len(), 1, "the adds wait for the look");
        assert_eq!(app.gone_looks.len(), 1, "one look for both");
        app.apply_gone_looks(&ctx);
        assert_eq!(app.items.len(), 1);
        drop(held);
        let end = Instant::now() + Duration::from_secs(10);
        while !app.gone_looks.is_empty() {
            assert!(Instant::now() < end, "the look never answered");
            std::thread::sleep(Duration::from_millis(5));
            app.apply_gone_looks(&ctx);
        }
        assert!(
            app.items.iter().all(|i| i.id != 1),
            "the old one overwritten"
        );
        let names: Vec<&str> = app.items.iter().map(|i| i.file_name.as_str()).collect();
        assert_eq!(
            names,
            ["a.bin"],
            "the second add overwrote the first one's new copy"
        );
        assert!(app.deleter.finish(Duration::from_secs(10)));
        assert!(!a.exists());
    }

    /// A video added again (the quality menu's choice, or Download video's) follows Options'
    /// "If a duplicate download link is added" for the same page in the same quality: asked,
    /// the choice and the menu's look-up wait for the answer; a numbered name adds it, the
    /// look-up going with it only when it starts now. Another quality is no duplicate.
    #[test]
    fn a_video_chosen_again_follows_options_duplicate_answer() {
        use mdm_tools::video::{InfoSlot, Preloaded};
        let dir = tempfile::tempdir().unwrap();
        let page = url::Url::parse("https://videos.test/watch?v=1").unwrap();
        const SELECTOR: &str = "b[height=720]";
        let mut there = Item::new(
            1,
            page.clone(),
            dir.path().join("Clip.mp4"),
            Category::Video,
        );
        there.status = Status::Stopped;
        there.video = Some(model::VideoSpec {
            selector: SELECTOR.into(),
            subs: Default::default(),
            parts: Vec::new(),
        });
        let mut app = app(vec![there], dir.path());
        let slot = InfoSlot::new(Instant::now());
        let choice = |selector: &str| crate::videodlg::VideoAdd {
            page: page.clone(),
            selector: selector.into(),
            dest: dir.path().join("Clip.mp4"),
            category: Category::Video,
            size: None,
            start_now: false,
            context: Default::default(),
            subs: Default::default(),
            remember: None,
            preloaded: Some(Preloaded {
                slot: slot.clone(),
                selector: selector.into(),
                label: "720p MP4".into(),
                merge: false,
            }),
        };
        // Asked: nothing added yet, the choice and its look-up kept for the answer.
        app.settings.duplicate_action = 0;
        assert!(!app.add_video_checked(choice(SELECTOR), true));
        assert_eq!(app.items.len(), 1);
        assert!(matches!(
            app.duplicate,
            Some((1, Pending::Video(_, true), _))
        ));
        assert_eq!(slot.holders(), 2, "kept for the answer");
        app.duplicate = None;
        assert_eq!(slot.holders(), 1);
        // A numbered name: added, queued (not started now), its look-up let go.
        app.settings.duplicate_action = 1;
        assert!(app.add_video_checked(choice(SELECTOR), true));
        assert_eq!(app.items.len(), 2);
        assert_eq!(
            slot.holders(),
            1,
            "a queued download looks the page up itself"
        );
        assert_ne!(app.items[1].dest, app.items[0].dest, "a name of its own");
        // Another quality of the same page: no question.
        app.settings.duplicate_action = 0;
        assert!(app.add_video_checked(choice("b[height=360]"), true));
        assert_eq!(app.items.len(), 3);
        assert!(app.duplicate.is_none());
    }

    /// Upstream issue 1232: Add batch download's links take their names as given, without
    /// looking at the folder on the window's thread; each is numbered on as it starts
    /// (`Item::number_at_start`) if the name is taken then.
    #[test]
    fn batch_links_leave_their_names_to_their_starts() {
        let downloads = tempfile::tempdir().unwrap();
        let mut app = app(Vec::new(), downloads.path());
        let dir = app
            .settings
            .category_dir(Category::of("a.zip"), &app.downloads);
        assert!(dir.starts_with(downloads.path()), "{}", dir.display());
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.zip"), b"someone's").unwrap();
        app.add_batch(crate::batch::Added {
            urls: vec![address("a.zip")],
            login: None,
        });
        let item = app.items.last().unwrap();
        assert_eq!(item.dest, dir.join("a.zip"));
        assert!(item.number_at_start);
    }

    /// Overwriting a duplicate deletes its files beside the window: the call returns at once,
    /// and the new copy's Save As, looked at meanwhile, takes the old name (not a numbered one)
    /// once its files are gone.
    #[test]
    fn an_overwritten_duplicates_name_goes_to_the_new_copy() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("a.bin");
        std::fs::write(&a, b"the old copy").unwrap();
        let mut app = app(vec![row(1, &a, Status::Complete)], dir.path());
        let (held, seen) = slow_deletes(&mut app, dir.path());
        let at = Instant::now();
        app.overwrite(1);
        assert!(at.elapsed() < AT_ONCE, "the window doesn't wait");
        assert!(app.items.is_empty() && a.exists());
        let mut place = crate::dialogs::SaveAsPlace::new(None);
        let mut save_as = place.name_in(dir.path(), "a.bin");
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(
            place.follow(&mut save_as),
            None,
            "looked at once the delete is done"
        );
        drop(held);
        let end = Instant::now() + Duration::from_secs(10);
        while place.follow(&mut save_as).is_none() {
            assert!(Instant::now() < end, "the answer never came");
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(
            save_as.ends_with("a.bin") && !save_as.contains("(1)"),
            "{save_as}"
        );
        assert!(!a.exists());
        assert_eq!(
            seen.lock().unwrap().last(),
            Some(&a),
            "the finished file last"
        );
    }
}

#[cfg(test)]
mod mark_finished_tests {
    /// #510: finished files are marked away from the window's thread; a file gone from its path
    /// meanwhile (moved, deleted) isn't created again by the mark.
    #[test]
    fn a_finished_file_is_marked_and_a_gone_one_is_not_created() {
        let dir = tempfile::tempdir().unwrap();
        let here = dir.path().join("video.mp4");
        std::fs::write(&here, b"x").unwrap();
        let gone = dir.path().join("moved.mp4");
        super::mark_finished(
            vec![here.clone(), gone.clone()],
            "https://videos.test/v".into(),
            None,
        )
        .unwrap()
        .join()
        .unwrap();
        assert!(!gone.exists(), "a moved file's old path stays empty");
        {
            let mut stream = here.as_os_str().to_owned();
            stream.push(":Zone.Identifier");
            let zone = std::fs::read_to_string(stream).unwrap();
            assert!(zone.contains("ZoneId=3"), "{zone}");
            assert!(zone.contains("HostUrl=https://videos.test/v"), "{zone}");
        }
    }
}
#[cfg(test)]
mod route_tests {
    use super::route_new_url_tests::app;
    use super::{Cmd, MenuEntry, Route, add_drop_entries, route_of};
    fn route(s: &str) -> Route {
        route_of(&url::Url::parse(s).unwrap())
    }
    #[test]
    fn each_kind_of_address_has_its_route() {
        assert_eq!(
            route("magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567"),
            Route::Magnet
        );
        assert_eq!(route("https://example.org/a.torrent"), Route::TorrentUrl);
        assert_eq!(
            route("https://www.youtube.com/watch?v=Tg6byXUo8RU"),
            Route::VideoPage
        );
        // From mdm_tools::pages' gallery_pages_are_recognised.
        assert_eq!(
            route("https://commons.wikimedia.org/wiki/Category:Featured_pictures_of_birds"),
            Route::GalleryPage
        );
        assert_eq!(route("https://example.org/file.zip"), Route::File);
    }
    #[test]
    fn a_magnet_wins_over_a_torrent_looking_name() {
        assert_eq!(
            route("magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567&dn=ubuntu.torrent"),
            Route::Magnet
        );
    }
    /// No address is both a video page and a gallery page: `mdm_tools::pages` lists disjoint
    /// hosts for the two. The closest real overlap is a .torrent's address on a video or a
    /// gallery site, which the torrent check, earlier in the order, wins.
    #[test]
    fn an_earlier_check_wins_over_a_later_one() {
        let video = url::Url::parse("https://www.youtube.com/shorts/clip.torrent").unwrap();
        assert!(mdm_tools::pages::is_video_page(&video));
        assert_eq!(route_of(&video), Route::TorrentUrl);
        let gallery =
            url::Url::parse("https://www.flickr.com/photos/nasawebbtelescope/a.torrent").unwrap();
        assert!(mdm_tools::pages::is_gallery_page(&gallery));
        assert_eq!(route_of(&gallery), Route::TorrentUrl);
    }

    /// `dev`'s inline match of the Add URL outcome, guard by guard, in its order.
    fn dev_route(url: &url::Url) -> Route {
        match url {
            u if u.scheme() == "magnet" => Route::Magnet,
            u if crate::torrents::is_torrent_url(u, None, None) => Route::TorrentUrl,
            u if mdm_tools::pages::is_video_page(u) => Route::VideoPage,
            u if mdm_tools::pages::is_gallery_page(u) => Route::GalleryPage,
            _ => Route::File,
        }
    }

    /// Addresses from a small grammar (scheme × host × path × ending × query): video and
    /// gallery hosts with paths of their page shapes, and endings such as `.torrent`, so
    /// addresses that more than one check accepts come up often.
    fn routed_address() -> impl proptest::strategy::Strategy<Value = url::Url> {
        use proptest::prelude::*;
        let scheme = prop::sample::select(vec!["https", "http", "ftp", "magnet"]);
        let host = prop::sample::select(vec![
            "www.youtube.com",
            "youtu.be",
            "vimeo.com",
            "x.com",
            "www.flickr.com",
            "imgur.com",
            "commons.wikimedia.org",
            "someone.tumblr.com",
            "bsky.app",
            "example.org",
        ]);
        let path = prop::sample::select(vec![
            "",
            "/watch",
            "/shorts/clip",
            "/123456",
            "/someone/status/1",
            "/photos/nasawebbtelescope",
            "/a/abc123",
            "/wiki/Category:Birds",
            "/profile/nasa.gov",
            "/dir/file",
        ]);
        let ending = prop::sample::select(vec!["", "/", ".torrent", ".TORRENT", ".zip", ".jpg"]);
        let query = prop::sample::select(vec!["", "?v=abc", "?list=PL1&tags=landscape"]);
        (scheme, host, path, ending, query).prop_map(|(s, h, p, e, q)| {
            let text = if s == "magnet" {
                format!("magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567&dn={h}{p}{e}")
            } else {
                format!("{s}://{h}{p}{e}{q}")
            };
            url::Url::parse(&text).unwrap()
        })
    }

    // Feature: paste-bar-details-pane, Property 1: Route priority.
    // **Validates: Requirements 1.3, 1.4, 1.5, 1.6, 1.7, 1.9**
    proptest::proptest! {
        #![proptest_config(proptest::prelude::ProptestConfig::with_cases(256))]
        #[test]
        fn route_of_takes_the_first_check_that_holds(url in routed_address()) {
            proptest::prop_assert_eq!(route_of(&url), dev_route(&url));
        }
    }

    /// What the Add window's Add hands on for `typed`: the real window, its box holding
    /// `typed` and Enter pressed in it (Add, the default button), drawn in its own window
    /// rendered headlessly as dialogs.rs's tests do, and handled as `App` handles its outcome
    /// (the window goes with the first `Done`). No Site logins entry and nothing typed under
    /// "Use authorization".
    fn add_url_ok(typed: &str) -> Vec<crate::adddlg::AddOut> {
        use crate::dialogs::Outcome;
        thread_local! {
            static ENTER: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
        }
        egui::Context::set_immediate_viewport_renderer(|ctx, viewport| {
            let events = if ENTER.with(|e| e.take()) {
                vec![egui::Event::Key {
                    key: egui::Key::Enter,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::default(),
                }]
            } else {
                vec![]
            };
            let input = egui::RawInput {
                viewport_id: viewport.ids.this,
                events,
                viewports: std::iter::once((viewport.ids.this, egui::ViewportInfo::default()))
                    .collect(),
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(600.0, 480.0),
                )),
                ..Default::default()
            };
            let mut ui_cb = viewport.viewport_ui_cb;
            let mut out = ctx.run_ui(input, |ui| ui_cb(ui));
            out.textures_delta.clear();
        });
        let ctx = egui::Context::default();
        ctx.set_embed_viewports(false);
        let mut dlg = Some(crate::adddlg::AddWindow::with_text(typed));
        let mut handed = Vec::new();
        // Two frames (the box takes the focus), Enter, then two frames more.
        for enter in [false, false, true, false, false] {
            ENTER.with(|e| e.set(enter));
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                if let Some(d) = &mut dlg {
                    match d.show(ui.ctx(), |_| None) {
                        Outcome::Open => {}
                        Outcome::Closed => dlg = None,
                        Outcome::Done(new) => {
                            dlg = None;
                            handed.push(new);
                        }
                    }
                }
            });
            out.textures_delta.clear();
        }
        handed
    }

    // Feature: paste-bar-details-pane, Property 3: Same route.
    // **Validates: Requirements 1.1, 7.2**
    /// An accepted address submitted in the paste bar goes on as Add URL's OK sends it: the
    /// same url, once, without a login, and so the same route.
    #[test]
    fn the_paste_bar_and_add_url_send_an_address_the_same_way() {
        for (typed, route) in [
            ("https://example.org/file.zip", Route::File),
            // Typed without a scheme: both read it as https.
            ("www.example.org/a.zip", Route::File),
            (
                "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567",
                Route::Magnet,
            ),
            ("https://example.org/a.torrent", Route::TorrentUrl),
            (
                "https://www.youtube.com/watch?v=Tg6byXUo8RU",
                Route::VideoPage,
            ),
            (
                "https://commons.wikimedia.org/wiki/Category:Featured_pictures_of_birds",
                Route::GalleryPage,
            ),
        ] {
            // The paste bar: Enter or its button, as `App::paint` handles it.
            let mut bar = crate::panes::PasteBar {
                text: typed.to_owned(),
                ..Default::default()
            };
            let Some(crate::addkind::Bar::One(pasted)) = crate::panes::submit(&mut bar) else {
                panic!("the paste bar takes {typed}");
            };
            // Once: the field emptied, so a second Enter hands nothing on.
            assert!(
                crate::panes::submit(&mut bar).is_none(),
                "{typed}: handed on once"
            );

            let ok = add_url_ok(typed);
            assert_eq!(ok.len(), 1, "{typed}: Add hands it on once");
            let added = &ok[0];
            assert_eq!(added.items, vec![pasted.clone()], "{typed}: the same item");
            assert!(added.ask && !added.later, "{typed}: into its flow, asking");
            assert!(added.login.is_none(), "{typed}: nothing typed in Add");
            let url = pasted.url().expect("an address");
            assert_eq!(route_of(url), route, "{typed}");
        }
    }

    /// Add's routing: each kind goes into the flow it had (the App's dialogs, opened as
    /// `add_items` hands them on), a link with "Ask where to save each one" to Download File
    /// Info, without it straight into the list.
    #[test]
    fn add_sends_each_kind_into_its_flow() {
        use crate::addkind::Kind;
        let ctx = egui::Context::default();
        let mut app = app(Vec::new());
        let u = |s: &str| url::Url::parse(s).unwrap();
        let out = |items, ask, later| crate::adddlg::AddOut {
            items,
            login: None,
            ask,
            later,
        };
        app.add_items(
            out(
                vec![
                    Kind::Batch("https://a.example/p*.jpg".into()),
                    Kind::Batch("https://b.example/q*.jpg".into()),
                ],
                true,
                false,
            ),
            &ctx,
        );
        assert!(app.batch.is_some(), "a pattern: Batch download");
        assert_eq!(
            app.batch_waiting,
            ["https://b.example/q*.jpg".to_owned()],
            "the next pattern waits its turn"
        );
        app.add_items(
            out(
                vec![
                    Kind::Video(u("https://www.youtube.com/watch?v=a")),
                    Kind::Video(u("https://www.youtube.com/watch?v=b")),
                ],
                true,
                false,
            ),
            &ctx,
        );
        assert!(app.video_dlg.is_some(), "a video page: the video window");
        assert_eq!(app.pages_waiting.len(), 1, "the second waits its turn");
        let before = app.items.len();
        app.add_items(
            out(
                vec![
                    Kind::Link(u("https://a.example/1.zip")),
                    Kind::Link(u("https://a.example/2.zip")),
                ],
                true,
                true,
            ),
            &ctx,
        );
        assert_eq!(app.items.len(), before + 2, "Later: both in the list");
        assert!(app.items.iter().all(|i| i.live.is_none()), "none started");
        assert!(app.file_info.is_none(), "Later asks nothing");
        app.add_items(
            out(vec![Kind::Link(u("https://a.example/3.zip"))], true, false),
            &ctx,
        );
        assert!(app.file_info.is_some(), "asking: Download File Info");
    }

    /// PR 76's audit: "Ask where to save each one" off adds a link and starts it at once (the
    /// one way Add starts a download without asking first), and Later shows Download Later's
    /// queue panel setting, not Batch download's; a .torrent file on the disk opens Add torrent.
    #[test]
    fn ask_off_starts_later_follows_download_later_a_torrent_file_opens_add_torrent() {
        use crate::addkind::Kind;
        let ctx = egui::Context::default();
        let mut app = app(Vec::new());
        let u = |s: &str| url::Url::parse(s).unwrap();
        let out = |items, ask, later| crate::adddlg::AddOut {
            items,
            login: None,
            ask,
            later,
        };
        let before = app.items.len();
        app.add_items(
            out(vec![Kind::Link(u("https://a.example/9.zip"))], false, false),
            &ctx,
        );
        assert_eq!(app.items.len(), before + 1, "added at once");
        assert!(app.file_info.is_none(), "nothing asked");
        assert!(app.items.last().unwrap().live.is_some(), "started");
        // Later: Download Later's "show the queue panel" decides, Batch download's doesn't.
        app.settings.queue_panel_later = false;
        app.settings.queue_panel_batch = true;
        app.add_items(
            out(vec![Kind::Link(u("https://a.example/10.zip"))], true, true),
            &ctx,
        );
        assert!(
            app.queue_pick.is_none(),
            "Download Later's setting: no panel"
        );
        app.settings.queue_panel_later = true;
        app.settings.queue_panel_batch = false;
        app.add_items(
            out(vec![Kind::Link(u("https://a.example/11.zip"))], true, true),
            &ctx,
        );
        assert!(
            app.queue_pick.is_some(),
            "Download Later's setting: the panel"
        );
        app.add_items(
            out(
                vec![Kind::TorrentFile(r"C:\t\Open Movie Night.torrent".into())],
                true,
                false,
            ),
            &ctx,
        );
        assert!(app.torrent_dlg.is_some(), "a .torrent file: Add torrent");
    }

    /// PR 76's audit: copied text (Ctrl+V, Add ▾ → Add from the clipboard) goes into the
    /// paste bar when it is one address and the bar is shown; several, or the bar hidden, open
    /// the Add window; an open Add window takes whatever is copied.
    #[test]
    fn copied_text_goes_to_the_bar_or_the_add_window() {
        let mut app = app(Vec::new());
        app.settings.show_paste_bar = true;
        app.take_pasted("https://a.example/1.zip");
        assert_eq!(app.paste.text, "https://a.example/1.zip", "one: the bar");
        assert!(app.add_url.is_none());
        app.take_pasted("https://a.example/2.zip\nhttps://a.example/3.zip");
        let add = app.add_url.as_ref().expect("several: the Add window");
        assert!(add.address.contains("2.zip") && add.address.contains("3.zip"));
        app.take_pasted("https://a.example/4.zip");
        let add = app.add_url.as_ref().expect("still open");
        assert!(add.address.contains("4.zip"), "an open Add window takes it");
        app.add_url = None;
        app.settings.show_paste_bar = false;
        app.take_pasted("https://a.example/5.zip");
        assert!(app.add_url.is_some(), "the bar hidden: the Add window");
        // The screenshots' `/show add:<text>`: the Add window with that text, the clipboard
        // never read.
        app.add_url = None;
        let ctx = egui::Context::default();
        app.show_named("add:https://downloads.example/a.zip", &ctx);
        let add = app.add_url.as_ref().expect("add: opens the Add window");
        assert_eq!(add.address.trim(), "https://downloads.example/a.zip");
    }

    /// PR 76's audit: a page or a pattern that waited its turn opens a frame after the window
    /// before it closed, not in the same frame (as Add torrent's next).
    #[test]
    fn the_next_page_and_pattern_open_a_frame_after_the_window_closes() {
        let ctx = egui::Context::default();
        let mut app = app(Vec::new());
        let new_url = |s: &str| crate::dialogs::NewUrl {
            url: url::Url::parse(s).unwrap(),
            login: None,
        };
        app.pages_waiting
            .push_back(new_url("https://commons.wikimedia.org/wiki/Category:Cats"));
        app.batch_waiting
            .push_back("https://a.example/p*.jpg".into());
        // The windows before them just closed.
        app.pages_closed = true;
        app.batch_closed = true;
        let pass = |app: &mut super::App| {
            let mut out = ctx.run_ui(Default::default(), |ui| app.dialogs(ui.ctx()));
            out.textures_delta.clear();
        };
        pass(&mut app);
        assert!(
            app.gallery_dlg.is_none() && app.batch.is_none(),
            "not the same frame"
        );
        assert_eq!((app.pages_waiting.len(), app.batch_waiting.len()), (1, 1));
        pass(&mut app);
        assert!(app.gallery_dlg.is_some(), "the next page opens");
        assert!(app.batch.is_some(), "the next pattern opens");
        assert!(app.pages_waiting.is_empty() && app.batch_waiting.is_empty());
    }

    /// The toolbar's Add ▾ menu: the Add window, a .torrent file, the clipboard, then Batch
    /// download, with their keys.
    #[test]
    fn the_add_menu_holds_its_four_commands() {
        let entries = add_drop_entries();
        let cmds: Vec<Cmd> = entries
            .iter()
            .filter_map(|e| match e {
                MenuEntry::Item(_, c, true, false) => Some(*c),
                _ => None,
            })
            .collect();
        assert_eq!(
            cmds,
            vec![
                Cmd::AddUrl,
                Cmd::OpenTorrentFile,
                Cmd::AddFromClipboard,
                Cmd::Batch(false)
            ]
        );
        assert!(matches!(entries[3], MenuEntry::Sep));
        assert_eq!(Cmd::AddUrl.hint(), Some("Ctrl+N"));
        assert_eq!(Cmd::OpenTorrentFile.hint(), Some("Ctrl+O"));
        assert_eq!(Cmd::AddFromClipboard.hint(), Some("Ctrl+V"));
        assert_eq!(Cmd::AddFromClipboard.menu_icon(""), Some("gx-clipboard"));
        assert_eq!(Cmd::Batch(false).menu_icon(""), Some("gx-list-numbers"));
    }

    /// A drop on the main window: links, magnets and .torrent files go to the Add window
    /// (one opened, or the open one), nothing added before it is confirmed.
    #[test]
    fn a_drop_on_the_main_window_opens_add_with_it() {
        let mut app = app(Vec::new());
        let before = app.items.len();
        app.dropped_on_main(vec![
            "https://a.example/1.zip".into(),
            "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567".into(),
        ]);
        let w = app.add_url.as_ref().expect("the Add window");
        assert_eq!(
            w.address,
            "https://a.example/1.zip\nmagnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567"
        );
        app.dropped_on_main(vec!["https://a.example/2.zip".into()]);
        assert!(
            app.add_url
                .as_ref()
                .unwrap()
                .address
                .ends_with("\nhttps://a.example/2.zip")
        );
        assert_eq!(app.items.len(), before, "nothing added yet");
    }
}

#[cfg(test)]
mod show_paste_tests {
    use super::show_paste_arg;

    /// `/show paste:<address>` (requirement 21.2): the address after `paste:`, colons and all;
    /// nothing for other names or an empty address.
    #[test]
    fn show_paste_takes_the_address_after_its_name() {
        assert_eq!(
            show_paste_arg("paste:https://example.org/a.zip"),
            Some("https://example.org/a.zip")
        );
        assert_eq!(
            show_paste_arg("paste:magnet:?xt=urn:btih:0123"),
            Some("magnet:?xt=urn:btih:0123")
        );
        assert_eq!(
            show_paste_arg("paste: www.example.org/a.zip "),
            Some("www.example.org/a.zip")
        );
        for name in [
            "paste:",
            "paste:  ",
            "paste",
            "addurl",
            "pastes:x",
            "options:paste:x",
        ] {
            assert_eq!(show_paste_arg(name), None, "{name}");
        }
    }
}
#[cfg(test)]
mod sharing_and_done_tests {
    use super::kept_in_session;

    /// Plan 13b: at start the session keeps a finished torrent only while Keep sharing is on, it
    /// is under its limits and it wasn't stopped sharing by hand; one not finished always.
    #[test]
    fn the_session_leaves_out_a_torrent_stopped_sharing_by_hand() {
        assert!(kept_in_session(true, true, false, false));
        assert!(!kept_in_session(true, true, false, true), "stopped by hand");
        assert!(
            !kept_in_session(true, false, false, false),
            "Keep sharing off"
        );
        assert!(!kept_in_session(true, true, true, false), "limit reached");
        assert!(
            kept_in_session(false, false, true, true),
            "still downloading"
        );
    }
}

#[cfg(test)]
mod view_menu_tests {
    use super::{App, Cmd, MenuEntry, Settings};

    /// The View menu, the paste bar on or off as given.
    fn view(paste: bool) -> Vec<MenuEntry<Cmd>> {
        let settings = Settings {
            show_paste_bar: paste,
            ..Default::default()
        };
        App::view_entries(&settings, crate::views::ListSort::default(), 1.0, &[])
    }

    /// Plan 06 (requirements 4.1, 4.2), plans 14a and 14c: "Paste bar" first, checked while its
    /// setting is on (Hide categories went with the tree, Details pane with the pane).
    #[test]
    fn the_paste_bar_comes_first_checked_by_its_setting() {
        for paste in [false, true] {
            let menu = view(paste);
            assert!(matches!(
                &menu[0],
                MenuEntry::Item("&Paste bar", Cmd::TogglePasteBar, true, on) if *on == paste
            ));
            let gone = |l: &str| l.contains("categories") || l.contains("Details");
            assert!(
                !menu
                    .iter()
                    .any(|e| matches!(e, MenuEntry::Item(l, ..) if gone(l)))
            );
        }
    }

    /// Plan 14a: View → Arrange files lists the five columns, the sorted one checked, and
    /// sets the list's sort.
    #[test]
    fn arrange_files_lists_the_five_columns() {
        use crate::views::{ListSort, SortCol};
        let MenuEntry::Sub("Arrange files", true, items) = App::arrange_menu(ListSort::default())
        else {
            panic!("Arrange files");
        };
        let cols: Vec<(Cmd, bool)> = items
            .iter()
            .filter_map(|e| match e {
                MenuEntry::Radio(_, c, true, on) => Some((*c, *on)),
                _ => None,
            })
            .collect();
        assert_eq!(
            cols,
            SortCol::ALL
                .iter()
                .map(|c| (Cmd::SortBy(*c), *c == SortCol::Added))
                .collect::<Vec<_>>()
        );
    }

    /// Requirement 4.3: no two items of the View menu share an access letter (the one after
    /// "&": an item without one has none, as the menus' keys go).
    #[test]
    fn every_view_menu_access_letter_is_unique() {
        let mut seen = std::collections::HashMap::new();
        for e in view(true) {
            let (MenuEntry::Item(l, ..) | MenuEntry::Radio(l, ..) | MenuEntry::Sub(l, ..)) = e
            else {
                continue;
            };
            let label = crate::i18n::tc("menu", l);
            if !label.replace("&&", "").contains('&') {
                continue;
            }
            let letter = crate::chrome::menu_letter(label);
            if let Some(other) = seen.insert(letter.clone(), label) {
                panic!("{other:?} and {label:?} share the access letter {letter:?}");
            }
        }
        assert_eq!(seen.get("p"), Some(&"&Paste bar"));
    }

    /// Plan 12b, DB3: no item of the View menu is always greyed (Toolbar, Tray icon,
    /// Customize URL List and Font are gone until they work).
    #[test]
    fn the_view_menu_has_no_dead_items() {
        for e in view(true) {
            match e {
                MenuEntry::Item(l, _, on, _) | MenuEntry::Radio(l, _, on, _) => {
                    assert!(on, "{l:?} is greyed")
                }
                MenuEntry::Sub(l, on, items) => assert!(on && !items.is_empty(), "{l:?} is dead"),
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod typing_gate_tests {
    use super::{menu_keys_blocked, take_menu_text};

    // Feature: paste-bar-details-pane, Property 14: Typing gate.
    // **Validates: Requirements 10.8, 10.9**
    /// Every focus state: the menu keys are skipped exactly when a text box has the focus and
    /// it isn't the paste field while empty.
    #[test]
    fn a_focused_text_box_keeps_the_menu_keys_but_the_empty_paste_field() {
        // (a text box focused, it is the paste field, the paste field empty) -> skipped
        for (focused, paste, empty, blocked) in [
            // Nothing or a button or list focused: the menu bar has the keys (#328).
            (false, false, false, false),
            (false, false, true, false),
            (false, true, false, false),
            (false, true, true, false),
            // Another text box (the list's filter, a dialog's box): it keeps them, as on dev.
            (true, false, false, true),
            (true, false, true, true),
            // The paste field holding text keeps them (10.9); empty, the menus have them (10.8).
            (true, true, false, true),
            (true, true, true, false),
        ] {
            assert_eq!(
                menu_keys_blocked(focused, paste, empty),
                blocked,
                "focused {focused}, paste field {paste}, empty {empty}"
            );
        }
    }

    /// The empty paste field focused, a frame of `events` with `modifiers` held: what the
    /// field holds once `take_menu_text` ran before it was drawn (as `App::paint` does).
    fn typed(modifiers: egui::Modifiers, events: Vec<egui::Event>, menu_open: bool) -> String {
        let ctx = egui::Context::default();
        let id = crate::panes::paste_field_id();
        let mut text = String::new();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 100.0));
        // The modifiers held come as egui-winit sends them, before the keys.
        let held = std::iter::once(egui::Event::ModifiersChanged(modifiers));
        let frames = [vec![], held.chain(events).collect()];
        for (n, events) in frames.into_iter().enumerate() {
            let input = egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| {
                if n == 0 {
                    ui.memory_mut(|m| m.request_focus(id));
                } else {
                    assert!(ui.memory(|m| m.has_focus(id)), "the field has the focus");
                    take_menu_text(ui.ctx(), menu_open);
                }
                ui.add(egui::TextEdit::singleline(&mut text).id(id));
            });
            out.textures_delta.clear();
        }
        text
    }

    fn key(key: egui::Key, modifiers: egui::Modifiers) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }

    /// Alt+F (File) in the empty paste field opens the menu and types no "f"; a plain "f"
    /// opens nothing and is typed; with a menu open, an item's letter isn't typed either.
    #[test]
    fn the_menus_letters_are_not_typed_in_the_empty_paste_field() {
        let alt = egui::Modifiers::ALT;
        let alt_f = vec![key(egui::Key::F, alt), egui::Event::Text("f".into())];
        assert_eq!(typed(alt, alt_f, false), "", "Alt+F");
        let plain = egui::Modifiers::NONE;
        let f = vec![key(egui::Key::F, plain), egui::Event::Text("f".into())];
        assert_eq!(typed(plain, f, false), "f", "a plain letter");
        let x = vec![key(egui::Key::X, plain), egui::Event::Text("x".into())];
        assert_eq!(typed(plain, x, true), "", "an item's letter, a menu open");
    }
}

/// Plan 12b: the empty list's search branch (A5) and Copy address (B4).
#[cfg(test)]
mod states_routes_tests {
    use super::*;

    fn item(id: u64, name: &str) -> Item {
        let url = url::Url::parse(&format!("https://example.com/{name}")).unwrap();
        let mut i = Item::new(id, url, PathBuf::from(name), Category::Compressed);
        i.status = Status::Stopped;
        i
    }

    /// Plan 14a's empty states, in precedence: the first start; a search that hides every row
    /// of the view (it quotes the text, Clear search); Show finished hiding them all; else
    /// nothing in this view and type (Show everything, which resets the view and the type).
    #[test]
    fn the_empty_states_in_precedence() {
        let cmds = |app: &App| {
            app.empty_message()
                .buttons
                .iter()
                .map(|b| b.1)
                .collect::<Vec<_>>()
        };
        let first = super::route_new_url_tests::app(Vec::new());
        assert_eq!(first.empty_message().title, "No downloads yet");
        assert_eq!(
            cmds(&first),
            [Cmd::AddFromClipboard, Cmd::GetExtension],
            "Paste a link, Get the browser extension"
        );
        let mut app = super::route_new_url_tests::app(vec![item(1, "a.zip")]);
        app.find.text = "nothing".into();
        let said = app.empty_message();
        assert!(said.title.contains("nothing"), "{}", said.title);
        assert_eq!(cmds(&app), [Cmd::ClearSearch]);
        // A view with no downloads: there is nothing for the search to hide.
        app.settings.saved_view = View::Finished;
        assert_eq!(cmds(&app), [Cmd::ShowEverything], "an empty view, searched");
        app.settings.type_filter = TypeFilter::Video;
        assert_eq!(app.empty_message().title, "Nothing here among videos");
        let ctx = egui::Context::default();
        app.run(Cmd::ShowEverything, None, &ctx);
        assert_eq!(
            (app.settings.saved_view, app.settings.type_filter),
            (View::All, TypeFilter::All)
        );
        app.run(Cmd::ClearSearch, None, &ctx);
        assert!(!app.find.active());
        // Only finished downloads, Show finished off.
        let mut done = item(2, "b.zip");
        done.status = Status::Complete;
        let mut app = super::route_new_url_tests::app(vec![done]);
        app.settings.show_finished = false;
        assert!(app.shown_ids().is_empty());
        assert_eq!(app.empty_message().title, "Only finished downloads");
        assert_eq!(cmds(&app), [Cmd::ToggleShowFinished]);
        app.settings.saved_view = View::Finished;
        assert_eq!(app.shown_ids(), [2], "Finished still lists them");
    }
    /// Copy address copies the addresses of the downloads that aren't torrents, one a line.
    #[test]
    fn copy_address_leaves_torrents_out() {
        let (a, b) = (item(1, "a.zip"), item(2, "b.iso"));
        let mut t = item(3, "c.torrent");
        t.torrent = Some(crate::torrents::TorrentSpec {
            hash: "0".repeat(40),
            files: None,
            folder: PathBuf::from("c"),
            owns_files: true,
            uploaded: 0,
            seeded_secs: 0,
            peers: 0,
            up_speed: 0.0,
            upload_limit: None,
            in_order: false,
            ends_first: true,
        });
        assert_eq!(
            addresses(&[&a, &t, &b]).as_deref(),
            Some("https://example.com/a.zip\r\nhttps://example.com/b.iso")
        );
        assert_eq!(addresses(&[&t]), None);
        assert!(has_address(&a) && !has_address(&t));
        // A password written in the address stays out, as in the dock; the user stays.
        let mut login = item(4, "d.zip");
        login.url = url::Url::parse("ftp://user:secret@example.com/d.zip").unwrap();
        assert_eq!(
            addresses(&[&login]).as_deref(),
            Some("ftp://user@example.com/d.zip")
        );
    }
}

/// `App::route_new_url`'s side effects and the refused `/show` names, on an `App`
/// built as the menus' test builds one (09r1, from 06's audit). Nothing runs: the runtime is
/// never driven, so no dialog's look-up goes out.
#[cfg(test)]
mod route_new_url_tests {
    use super::*;

    /// The window's state with `items`, its downloads folder a test path.
    pub(super) fn app(items: Vec<Item>) -> std::mem::ManuallyDrop<App> {
        let rt = Box::leak(Box::new(
            tokio::runtime::Builder::new_current_thread()
                .build()
                .unwrap(),
        ));
        let loaded = store::Loaded {
            next_id: 10,
            items,
            settings: Settings::default(),
            queues: Vec::new(),
        };
        let (_, commands) = std::sync::mpsc::channel();
        // Never dropped: an App saves its list as it goes.
        let mut app = std::mem::ManuallyDrop::new(App::assemble(
            &egui::Context::default(),
            rt.handle().clone(),
            commands,
            loaded,
            crate::Start::Shown,
        ));
        app.downloads = PathBuf::from(r"C:\mdm-route-test\Downloads");
        app
    }

    fn item(id: u64, name: &str, status: Status) -> Item {
        let url = url::Url::parse(&format!("https://example.com/{name}")).unwrap();
        let mut i = Item::new(id, url, PathBuf::from(name), Category::Compressed);
        i.status = status;
        i
    }

    fn new_url(url: &str, login: Option<(&str, &str)>) -> dialogs::NewUrl {
        dialogs::NewUrl {
            url: url::Url::parse(url).unwrap(),
            login: login.map(|(u, p)| (u.to_owned(), p.to_owned())),
        }
    }

    const MAGNET: &str = "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567";
    const TORRENT: &str = "https://example.org/linux.torrent";
    const VIDEO: &str = "https://www.youtube.com/watch?v=abc";
    const GALLERY: &str = "https://commons.wikimedia.org/wiki/Category:Cats";
    const FILE: &str = "https://example.org/a.zip";

    /// Every kind of address goes first in the Address drop list and asks for a save, and
    /// opens the window it belongs in.
    #[test]
    fn every_address_is_remembered_and_opens_its_window() {
        for address in [MAGNET, TORRENT, VIDEO, GALLERY, FILE] {
            let mut app = app(Vec::new());
            let ctx = egui::Context::default();
            app.settings.url_history = vec!["https://example.org/older".into()];
            let new = new_url(address, None);
            let want = new.url.to_string();
            app.route_new_url(new, &ctx);
            assert_eq!(app.settings.url_history[0], want, "{address}");
            assert_eq!(app.settings.url_history.len(), 2, "{address}");
            assert!(app.dirty, "{address}: a save asked for");
            let opened = [
                app.torrent_dlg.is_some(),
                app.video_dlg.is_some(),
                app.gallery_dlg.is_some(),
                app.file_info.is_some(),
            ];
            let want = match address {
                MAGNET | TORRENT => [true, false, false, false],
                VIDEO => [false, true, false, false],
                GALLERY => [false, false, true, false],
                _ => [false, false, false, true],
            };
            assert_eq!(opened, want, "{address}");
        }
    }

    /// A .torrent's address: Add torrent opens on it and fetches it with the download's own
    /// request (`request_parts`), the login typed in Add URL with it.
    #[test]
    fn a_torrents_address_is_fetched_with_its_request() {
        let mut app = app(Vec::new());
        let ctx = egui::Context::default();
        app.route_new_url(new_url(TORRENT, Some(("user", "secret"))), &ctx);
        let dlg = app.torrent_dlg.as_ref().expect("Add torrent");
        assert_eq!(dlg.source(), TORRENT);
        let remote = dlg.remote().expect("fetched from the web");
        assert_eq!(remote.url.as_str(), TORRENT);
        let auth = remote
            .parts
            .headers
            .get(reqwest::header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok());
        // "user:secret" in base64.
        assert_eq!(auth, Some("Basic dXNlcjpzZWNyZXQ="));
        // A magnet link has no request: it is looked up among peers.
        let mut app = self::app(Vec::new());
        app.route_new_url(new_url(MAGNET, None), &ctx);
        let dlg = app.torrent_dlg.as_ref().expect("Add torrent");
        assert_eq!(dlg.source(), MAGNET);
        assert!(dlg.remote().is_none());
    }

    /// A video's page opens the video window on the Video category's folder; a gallery's page
    /// the gallery window on General's.
    #[test]
    fn video_and_gallery_pages_open_in_their_categories_folders() {
        let ctx = egui::Context::default();
        let mut app = app(Vec::new());
        let video = app.settings.category_dir(Category::Video, &app.downloads);
        let general = app.settings.category_dir(Category::General, &app.downloads);
        assert_ne!(video, general);
        app.route_new_url(new_url(VIDEO, None), &ctx);
        let dlg = app.video_dlg.as_ref().expect("Download video");
        assert_eq!(dlg.save_folder(), video);
        // One page window at a time: the gallery waits for the video window.
        app.route_new_url(new_url(GALLERY, None), &ctx);
        assert!(app.gallery_dlg.is_none() && app.pages_waiting.len() == 1);
        app.video_dlg = None;
        let next = app.pages_waiting.pop_front().unwrap();
        app.route_new_url(next, &ctx);
        let dlg = app.gallery_dlg.as_ref().expect("Download a gallery");
        assert_eq!(dlg.folder(), general.display().to_string());
    }

    /// A file's address already in the list: "Duplicate download link" is asked (Options'
    /// default) and Download File Info waits for the answer; with "add it with a numbered
    /// name" it opens at once, as it does for a new address.
    #[test]
    fn a_files_address_goes_through_the_duplicate_check() {
        let ctx = egui::Context::default();
        let mut app = app(vec![item(1, "a.zip", Status::Stopped)]);
        app.settings.duplicate_action = 0;
        let dup = "https://example.com/a.zip";
        app.route_new_url(new_url(dup, None), &ctx);
        let (id, pending, _) = app.duplicate.as_ref().expect("asked");
        assert_eq!(*id, 1);
        assert!(matches!(pending, Pending::Url(n) if n.url.as_str() == dup));
        assert!(app.file_info.is_none(), "waits for the answer");

        let mut app = self::app(vec![item(1, "a.zip", Status::Stopped)]);
        app.settings.duplicate_action = 1;
        app.route_new_url(new_url(dup, None), &ctx);
        assert!(app.duplicate.is_none());
        assert_eq!(app.file_info.as_ref().map(|f| f.url.as_str()), Some(dup));

        let mut app = self::app(vec![item(1, "a.zip", Status::Stopped)]);
        app.settings.duplicate_action = 0;
        app.route_new_url(new_url(FILE, None), &ctx);
        assert!(app.duplicate.is_none(), "not in the list");
        assert_eq!(app.file_info.as_ref().map(|f| f.url.as_str()), Some(FILE));
    }

    /// The names that went with the tree, the column filters, the Details pane and the Torrent
    /// submenu are refused (do nothing).
    #[test]
    fn the_trees_and_the_filters_show_names_are_refused() {
        let ctx = egui::Context::default();
        let mut app = app(vec![item(1, "a.zip", Status::Stopped)]);
        for name in [
            "node:all",
            "node:queue",
            "category:music",
            "columns",
            "filter:3",
            "filtered",
            "unfiltered",
            "details",
            "menu:torrent",
            "dock:other",
            "dock:running:other",
            "list:main+dock:other",
        ] {
            app.show_named(name, &ctx);
            assert!(app.popup.is_none() && app.dock.is_none(), "{name}");
            assert_eq!(app.shown_ids(), [1], "{name}");
        }
    }
}
#[cfg(test)]
mod old_keys_tests {
    use super::{Cmd, menu_keys_blocked, shortcut_cmd};
    use crate::panes::{Stop, next_stop};
    use egui::{Event, Key, Modifiers};

    /// Who has egui's focus in the frame the keys come in.
    #[derive(Clone, Copy, Debug)]
    enum Focus {
        Nothing,
        /// The paste bar's address field, holding "abc".
        PasteField,
        /// Another widget: a text box (the Find box, a filter); in the list's test a button.
        OtherBox,
    }

    /// The end of `App::paint` on `dev` (85df4c43), copied as it was: the oracle. No menu or
    /// popup open, no command chosen before it. 1.0.1 adds Shift+F3 (Find previous), read
    /// before F3 (whose pattern matches it too).
    fn dev_keys(ctx: &egui::Context) -> Option<Cmd> {
        let mut chosen = None;
        let (find, previous, next, add) = ctx.input_mut(|i| {
            (
                i.consume_key(egui::Modifiers::COMMAND, egui::Key::F),
                i.consume_key(egui::Modifiers::SHIFT, egui::Key::F3),
                i.consume_key(egui::Modifiers::NONE, egui::Key::F3),
                i.consume_key(egui::Modifiers::COMMAND, egui::Key::N),
            )
        });
        if ctx.input_mut(|i| {
            i.consume_key(egui::Modifiers::COMMAND, egui::Key::M)
                || i.consume_key(egui::Modifiers::NONE, egui::Key::F2)
        }) {
            chosen = Some(Cmd::MoveRename);
        }
        if find {
            chosen = Some(Cmd::Find);
        } else if previous {
            chosen = Some(Cmd::FindPrevious);
        } else if next {
            chosen = Some(Cmd::FindNext);
        } else if add {
            chosen = Some(Cmd::AddUrl);
        }
        if chosen.is_none() && ctx.memory(|m| m.focused().is_none()) {
            let (del, shift_del) = ctx.input(|i| {
                (
                    i.key_pressed(egui::Key::Delete) && !i.modifiers.shift,
                    i.modifiers.shift
                        && !i.modifiers.command
                        && (i.events.iter().any(|e| matches!(e, egui::Event::Cut))
                            || i.key_pressed(egui::Key::Delete)),
                )
            });
            if shift_del {
                chosen = Some(Cmd::RemoveWithFiles);
            } else if del {
                chosen = Some(Cmd::Remove);
            }
        }
        chosen
    }

    /// Today's: `App::paint`'s call of `shortcut_cmd`.
    fn new_keys(ctx: &egui::Context) -> Option<Cmd> {
        let focused = ctx.memory(|m| m.focused().is_some());
        ctx.input_mut(|i| shortcut_cmd(i, focused))
    }

    /// What a frame's keys did: the command, the events left for what is drawn after, the
    /// paste field's text.
    type Outcome = (Option<Cmd>, Vec<Event>, String);

    /// Two frames of a window with the paste field (holding "abc") and another text box drawn
    /// before the keys are read, as in `App::paint`: the first gives `focus` the focus, the
    /// second brings `events` with `modifiers` held and runs `keys` after the boxes.
    fn frame(
        modifiers: Modifiers,
        events: &[Event],
        focus: Focus,
        keys: fn(&egui::Context) -> Option<Cmd>,
    ) -> Outcome {
        let ctx = egui::Context::default();
        let field = crate::panes::paste_field_id();
        let other = egui::Id::unique("old-keys-find-box");
        let mut text = "abc".to_owned();
        let mut find = String::new();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 200.0));
        let mut result = (None, Vec::new());
        let held = std::iter::once(Event::ModifiersChanged(modifiers));
        let frames = [vec![], held.chain(events.iter().cloned()).collect()];
        for (n, events) in frames.into_iter().enumerate() {
            let input = egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| {
                if n == 0 {
                    match focus {
                        Focus::Nothing => {}
                        Focus::PasteField => ui.memory_mut(|m| m.request_focus(field)),
                        Focus::OtherBox => ui.memory_mut(|m| m.request_focus(other)),
                    }
                }
                ui.add(egui::TextEdit::singleline(&mut text).id(field));
                ui.add(egui::TextEdit::singleline(&mut find).id(other));
                if n == 1 {
                    let cmd = keys(ui.ctx());
                    result = (cmd, ui.input(|i| i.events.clone()));
                }
            });
            out.textures_delta.clear();
        }
        (result.0, result.1, text)
    }

    fn key(key: Key, modifiers: Modifiers) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }

    /// Today's main-window shortcuts with the command each runs on `dev` with nothing focused.
    /// Enter, Alt+Enter, Ctrl+A, the arrows and Shift+F10 are the list's (`list::keyboard`,
    /// below), Tab the rotation's, Alt and F10 the menu bar's, Ctrl++ / Ctrl+- / Ctrl+0
    /// `scale::keys`' (any window, unchanged): `shortcut_cmd` leaves them all.
    fn shortcuts() -> Vec<(&'static str, Modifiers, Vec<Event>, Option<Cmd>)> {
        let (none, ctrl, shift) = (Modifiers::NONE, Modifiers::COMMAND, Modifiers::SHIFT);
        let ctrl_shift = ctrl | shift;
        vec![
            ("Ctrl+F", ctrl, vec![key(Key::F, ctrl)], Some(Cmd::Find)),
            ("F3", none, vec![key(Key::F3, none)], Some(Cmd::FindNext)),
            (
                "Shift+F3",
                shift,
                vec![key(Key::F3, shift)],
                Some(Cmd::FindPrevious),
            ),
            ("Ctrl+N", ctrl, vec![key(Key::N, ctrl)], Some(Cmd::AddUrl)),
            (
                "Ctrl+O",
                ctrl,
                vec![key(Key::O, ctrl)],
                Some(Cmd::OpenTorrentFile),
            ),
            (
                "Ctrl+M",
                ctrl,
                vec![key(Key::M, ctrl)],
                Some(Cmd::MoveRename),
            ),
            ("F2", none, vec![key(Key::F2, none)], Some(Cmd::MoveRename)),
            (
                "Delete",
                none,
                vec![key(Key::Delete, none)],
                Some(Cmd::Remove),
            ),
            (
                "Shift+Delete",
                shift,
                vec![key(Key::Delete, shift)],
                Some(Cmd::RemoveWithFiles),
            ),
            // Windows: Shift+Delete arrives as Cut.
            (
                "Shift+Delete as Cut",
                shift,
                vec![Event::Cut],
                Some(Cmd::RemoveWithFiles),
            ),
            ("Ctrl+X", ctrl, vec![key(Key::X, ctrl), Event::Cut], None),
            // Windows: Ctrl+C arrives as Copy (plan 12b: Copy address).
            (
                "Ctrl+C as Copy",
                ctrl,
                vec![Event::Copy],
                Some(Cmd::CopyAddress),
            ),
            (
                "Ctrl+Shift+Delete",
                ctrl_shift,
                vec![key(Key::Delete, ctrl_shift)],
                None,
            ),
            // Ctrl+M and F2 at once: Ctrl+M runs it, F2 is left in the input.
            (
                "Ctrl+M and F2",
                ctrl,
                vec![key(Key::M, ctrl), key(Key::F2, none)],
                Some(Cmd::MoveRename),
            ),
            // Find wins over the others in one frame; Delete is not read then.
            (
                "Ctrl+F and Delete",
                ctrl,
                vec![key(Key::F, ctrl), key(Key::Delete, ctrl)],
                Some(Cmd::Find),
            ),
            (
                "F3 and Ctrl+N",
                ctrl,
                vec![key(Key::F3, none), key(Key::N, ctrl)],
                Some(Cmd::FindNext),
            ),
            (
                "plain F",
                none,
                vec![key(Key::F, none), Event::Text("f".into())],
                None,
            ),
            (
                "plain N",
                none,
                vec![key(Key::N, none), Event::Text("n".into())],
                None,
            ),
            (
                "plain M",
                none,
                vec![key(Key::M, none), Event::Text("m".into())],
                None,
            ),
            // The list's, the rotation's, the menu bar's, the interface size's: none here.
            ("Enter", none, vec![key(Key::Enter, none)], None),
            (
                "Alt+Enter",
                Modifiers::ALT,
                vec![key(Key::Enter, Modifiers::ALT)],
                None,
            ),
            ("Ctrl+A", ctrl, vec![key(Key::A, ctrl)], None),
            ("Shift+F10", shift, vec![key(Key::F10, shift)], None),
            ("F10", none, vec![key(Key::F10, none)], None),
            ("Tab", none, vec![key(Key::Tab, none)], None),
            ("Ctrl+0", ctrl, vec![key(Key::Num0, ctrl)], None),
            // Ctrl+V is the paste bar's (`panes::ctrl_v`), no command.
            (
                "Ctrl+V",
                ctrl,
                vec![Event::Paste("https://example.com/a.zip".into())],
                None,
            ),
        ]
    }

    // Feature: paste-bar-details-pane, Property 16: Old keys.
    // **Validates: Requirements 10.10**
    /// Every shortcut of the table, the paste field not focused: the command of `dev`, the same
    /// keys consumed; and for every focus (the paste field too) the same as `dev`'s code with
    /// a text box focused.
    #[test]
    fn the_old_keys_run_the_commands_of_dev() {
        for (name, mods, events, expected) in shortcuts() {
            let (cmd, left, text) = frame(mods, &events, Focus::Nothing, new_keys);
            assert_eq!(cmd, expected, "{name}, nothing focused");
            assert_eq!(text, "abc", "{name}: the unfocused field is untouched");
            // Ctrl+O is new with the universal Add (Open a .torrent file), Ctrl+C with Copy
            // address (plan 12b): dev had none. A text box focused keeps Ctrl+C.
            if name.starts_with("Ctrl+C") {
                for focus in [Focus::PasteField, Focus::OtherBox] {
                    let (cmd, ..) = frame(mods, &events, focus, new_keys);
                    assert_eq!(cmd, None, "{name}, {focus:?}: the box's");
                }
                continue;
            }
            if name == "Ctrl+O" {
                continue;
            }
            for focus in [Focus::Nothing, Focus::PasteField, Focus::OtherBox] {
                let now = frame(mods, &events, focus, new_keys);
                let dev = frame(mods, &events, focus, dev_keys);
                assert_eq!(now, dev, "{name}, {focus:?}: as dev");
            }
            let (_, dev_left, _) = frame(mods, &events, Focus::Nothing, dev_keys);
            assert_eq!(left, dev_left, "{name}: the same keys consumed");
        }
    }

    /// The paste field focused with text keeps Delete and Shift+Delete: Delete deletes its
    /// text, not downloads; Ctrl+V with nothing focused fills the paste bar, no command.
    #[test]
    fn the_paste_field_keeps_delete_and_ctrl_v_goes_to_the_bar() {
        let none = Modifiers::NONE;
        let del = [key(Key::Home, none), key(Key::Delete, none)];
        let (cmd, _, text) = frame(none, &del, Focus::PasteField, new_keys);
        assert_eq!(cmd, None, "Delete in the field");
        assert_eq!(text, "bc", "Delete deleted the field's text");
        let shift = Modifiers::SHIFT;
        for events in [vec![key(Key::Delete, shift)], vec![Event::Cut]] {
            let (cmd, ..) = frame(shift, &events, Focus::PasteField, new_keys);
            assert_eq!(cmd, None, "Shift+Delete in the field: {events:?}");
        }
        // Nothing focused: Delete is the list's command and the field keeps its text.
        let (cmd, _, text) = frame(none, &del, Focus::Nothing, new_keys);
        assert_eq!((cmd, text.as_str()), (Some(Cmd::Remove), "abc"));
        // Ctrl+V with nothing focused: no command, the bar's text.
        let paste = [Event::Paste("https://example.com/a.zip".into())];
        let ctrl = Modifiers::COMMAND;
        let (cmd, left, _) = frame(ctrl, &paste, Focus::Nothing, new_keys);
        assert_eq!(cmd, None, "Ctrl+V runs no command");
        assert_eq!(
            crate::panes::ctrl_v(true, false, false, &left),
            Some("https://example.com/a.zip"),
            "Ctrl+V goes to the paste bar"
        );
    }

    /// The menu bar's keys (Alt, F10, Alt+letter) and Tab, the paste field not focused: as on
    /// dev. Dev's gate was "a text box has the focus"; dev's Tab, the paste bar hidden, toggled
    /// the keys between the tree and the list, and did nothing without the tree.
    #[test]
    fn the_menu_keys_and_tab_work_as_on_dev_without_the_paste_field() {
        for text_box in [false, true] {
            for empty in [false, true] {
                assert_eq!(menu_keys_blocked(text_box, false, empty), text_box);
            }
        }
        // Plan 14a: without the paste field and the selection bar, Tab goes round the list
        // pane's stops (the tree went).
        for back in [false, true] {
            let to = next_stop(Stop::List, back, (false, false, false)).unwrap();
            assert!(to != Stop::Paste && to != Stop::Bar && to != Stop::List);
        }
    }

    /// The list's own keys (`list::keyboard`, unchanged since dev): Ctrl+A selects all, Enter
    /// opens the focused row, Alt+Enter its Properties, while no widget has the focus; with a
    /// widget focused (the paste field, the Download button) the list leaves them.
    #[test]
    fn the_lists_keys_wait_while_a_widget_has_the_focus() {
        let _fonts = crate::theme::font_tests();
        let (none, alt, ctrl) = (Modifiers::NONE, Modifiers::ALT, Modifiers::COMMAND);
        let row = |name: &str| {
            let mut cells: [String; crate::list::COLS] = Default::default();
            cells[0] = name.into();
            crate::list::Row {
                glyph: crate::glyph::Glyph::Stopped(Some(0.5)),
                cells,
                note: String::new(),
                note_stays: false,
                rule_before: false,
                error: false,
                rate_tip: None,
                commands: Vec::new(),
                spoken: name.into(),
            }
        };
        let rows = [row("a.zip"), row("b.iso")];
        type Got = (Option<crate::selection::Pick>, Option<usize>, Option<usize>);
        let list = |events: Vec<Event>, focus: Focus| -> Got {
            let ctx = egui::Context::default();
            let field = crate::panes::paste_field_id();
            let mut text = "abc".to_owned();
            let mut st = crate::list::ListState::default();
            st.set_keys(true);
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 400.0));
            let mut got = (None, None, None);
            for n in 0..2 {
                let input = egui::RawInput {
                    screen_rect: Some(screen),
                    events: if n == 1 { events.clone() } else { vec![] },
                    ..Default::default()
                };
                let mut out = ctx.run_ui(input, |ui| {
                    ui.add(egui::TextEdit::singleline(&mut text).id(field));
                    let button = ui.button("Download");
                    if n == 0 {
                        match focus {
                            Focus::Nothing => {}
                            Focus::PasteField => ui.memory_mut(|m| m.request_focus(field)),
                            Focus::OtherBox => button.request_focus(),
                        }
                    }
                    let outer =
                        egui::Rect::from_min_size(egui::pos2(0.0, 40.0), egui::vec2(900.0, 360.0));
                    let r = crate::list::show(
                        ui,
                        outer,
                        &mut st,
                        &rows,
                        &[true, false],
                        Some(0),
                        &|_| String::new(),
                    );
                    if n == 1 {
                        got = (r.pick, r.enter, r.properties);
                    }
                });
                out.textures_delta.clear();
            }
            got
        };
        use crate::selection::Pick;
        let keys = [
            (
                "Ctrl+A",
                ctrl,
                key(Key::A, ctrl),
                (Some(Pick::All), None, None),
            ),
            ("Enter", none, key(Key::Enter, none), (None, Some(0), None)),
            (
                "Alt+Enter",
                alt,
                key(Key::Enter, alt),
                (None, None, Some(0)),
            ),
        ];
        for (name, mods, event, expected) in keys {
            let held = Event::ModifiersChanged(mods);
            let events = vec![held, event];
            assert_eq!(
                list(events.clone(), Focus::Nothing),
                expected,
                "{name}, nothing focused"
            );
            assert_eq!(
                list(events.clone(), Focus::OtherBox),
                (None, None, None),
                "{name}, a button focused"
            );
            // A single-line box gives its focus up on Enter and Alt+Enter, as on dev (the
            // paste field takes Enter itself first: Submit), so only Ctrl+A is tried with it.
            if !name.contains("Enter") {
                assert_eq!(
                    list(events, Focus::PasteField),
                    (None, None, None),
                    "{name}, the paste field focused"
                );
            }
        }
    }
}

#[cfg(test)]
mod access_key_tests {
    use super::*;
    use crate::chrome::access_key;

    /// One level of a menu: where it is, and its labels.
    type Level = (String, Vec<&'static str>);

    /// `entries` and each of their submenus, as levels.
    fn levels<C>(name: String, entries: &[MenuEntry<C>], out: &mut Vec<Level>) {
        let mut labels = Vec::new();
        for e in entries {
            match e {
                MenuEntry::Item(l, ..) | MenuEntry::Radio(l, ..) => labels.push(*l),
                MenuEntry::Sub(l, _, children) => {
                    labels.push(*l);
                    levels(format!("{name} > {l}"), children, out);
                }
                MenuEntry::Sep => {}
            }
        }
        out.push((name, labels));
    }

    /// The window's state with three downloads to build the menus of: one unfinished (in the
    /// main queue), one finished, one torrent.
    fn app() -> std::mem::ManuallyDrop<App> {
        let rt = Box::leak(Box::new(
            tokio::runtime::Builder::new_current_thread()
                .build()
                .unwrap(),
        ));
        let url = |n: &str| url::Url::parse(&format!("https://example.com/{n}")).unwrap();
        let item = |id, name: &str, category, status| {
            let mut i = Item::new(id, url(name), PathBuf::from(name), category);
            i.status = status;
            i
        };
        let mut torrent = item(3, "c", Category::Torrents, Status::Stopped);
        torrent.torrent = Some(
            serde_json::from_value(serde_json::json!({
                "hash": "0123456789abcdef0123456789abcdef01234567",
                "folder": "c",
            }))
            .unwrap(),
        );
        let mut main = Queue::new("Main download queue", false);
        main.items.push(1);
        let loaded = store::Loaded {
            next_id: 4,
            items: vec![
                item(1, "a.zip", Category::Compressed, Status::Stopped),
                item(2, "b.zip", Category::Compressed, Status::Complete),
                torrent,
            ],
            settings: Settings::default(),
            queues: vec![main, Queue::new("Synchronization queue", true)],
        };
        let (_, commands) = std::sync::mpsc::channel();
        // Never dropped: an App saves its list as it goes.
        std::mem::ManuallyDrop::new(App::assemble(
            &egui::Context::default(),
            rt.handle().clone(),
            commands,
            loaded,
            crate::Start::Shown,
        ))
    }

    /// Every menu MDM builds, in the states that change them: the menu bar, its menus, the
    /// right-click and drop-down menus, a text box's, and their submenus.
    fn every_menu() -> Vec<Level> {
        let mut app = app();
        let mut out = vec![(
            "menu bar".to_string(),
            crate::chrome::menus().iter().map(|m| m.0).collect(),
        )];
        let mut popups = vec![
            Popup::QueueDrop(true),
            Popup::QueueDrop(false),
            Popup::AddDrop,
            Popup::DropTarget,
            Popup::Item(None),
            Popup::Type,
            Popup::BarQueues,
        ];
        popups.extend([1, 2, 3].map(|id| Popup::Item(Some(id))));
        for finished in [false, true] {
            app.settings.show_finished = finished;
            // The menu on several rows too (plan 14a's multi-row menu).
            app.selection.set(1);
            if finished {
                app.selection.apply(crate::selection::Pick::All, &[1, 2, 3]);
            }
            for (i, (title, ..)) in crate::chrome::menus().into_iter().enumerate() {
                levels(title.into(), &app.menu_entries(i), &mut out);
            }
            for p in &popups {
                levels(format!("{p:?}"), &app.popup_entries(*p).0, &mut out);
            }
        }
        levels("text box".into(), &crate::winui::text_box_menu(), &mut out);
        out
    }

    /// Upstream issue 926: two items of one menu had the same access key (View → Arrange files:
    /// By Status and By Date Added, A; the list's blank-space menu: Add new download and Select
    /// all, A), and an open menu runs the first item with the key pressed, so the other was out
    /// of the keyboard's reach. No menu MDM builds has two.
    #[test]
    fn no_two_items_of_a_menu_share_an_access_key() {
        let mut found = Vec::new();
        for (name, labels) in every_menu() {
            let mut by_key: Vec<(String, Vec<&str>)> = Vec::new();
            for l in labels {
                let Some(key) = access_key(crate::i18n::tc("menu", l)) else {
                    continue;
                };
                match by_key.iter_mut().find(|(k, _)| *k == key) {
                    Some((_, same)) => same.push(l),
                    None => by_key.push((key, vec![l])),
                }
            }
            for (key, same) in by_key.into_iter().filter(|(_, s)| s.len() > 1) {
                found.push(format!("{name}: {key} in {same:?}"));
            }
        }
        found.sort();
        found.dedup();
        assert!(found.is_empty(), "{}", found.join(", "));
    }
}

#[cfg(test)]
mod video_leftover_tests {
    use super::{Item, video_leftovers};
    use crate::model::{Category, VideoSpec};

    /// Deleting a video of one stream (saved straight as `Clip.mp4`) takes what yt-dlp and the
    /// engine left for it: its `.mdm` files and its pieces' folder; never a file another row in
    /// that folder is named after.
    #[test]
    fn a_single_stream_videos_leftovers_go_and_no_others() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        let url: url::Url = "https://videos.test/watch?v=1".parse().unwrap();
        let mut video = Item::new(1, url.clone(), d.join("Clip.mp4"), Category::Video);
        video.video = Some(VideoSpec {
            selector: "18".into(),
            subs: Default::default(),
            parts: Vec::new(),
        });
        // Another row: a plain download named alike, with its own part file.
        let other = Item::new(2, url, d.join("Clip.v2.zip"), Category::General);
        for f in [
            "Clip.mp4.mdm.part",
            "Clip.mp4.mdm.json",
            "Clip.mp4.part",
            "Clip.v2.zip.mdm.part",
            "Clip.notes.txt",
        ] {
            std::fs::write(d.join(f), b"x").unwrap();
        }
        std::fs::create_dir(d.join("Clip.ts.mdm.pieces")).unwrap();
        let mut names: Vec<String> = video_leftovers(&[video, other], 1)
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(
            names,
            [
                "Clip.mp4.mdm.json",
                "Clip.mp4.mdm.part",
                "Clip.mp4.part",
                "Clip.ts.mdm.pieces"
            ]
        );
    }
}

#[cfg(test)]
mod stop_all_tests {
    use super::*;

    fn queue(name: &str, sync: bool, items: &[u64], running: bool) -> Queue {
        Queue {
            items: items.to_vec(),
            running,
            ..Queue::new(name, sync)
        }
    }

    /// #1164: Stop All turns off every running queue (the main one, a synchronization queue, the
    /// user's), so none starts its next download; their downloads stop with them, not by hand
    /// (the queue goes on with them when started again); the rest stop by hand, once each.
    #[test]
    fn stop_all_stops_every_running_queue_too() {
        let queues = [
            queue("Main download queue", false, &[1, 2, 3], true),
            queue("Synchronization queue", true, &[4], true),
            queue("Queue # 3", false, &[5, 6], false),
            queue("Queue # 4", false, &[7], true),
        ];
        // 1 and 4 run in their queues, 5 was started by hand in a queue that is off, 8 is in no
        // queue; 9 waits to start again by itself (a new speed limit), 8 too (listed twice).
        let (stop, by_hand) = stop_all_plan(&queues, [1, 4, 5, 8], [9, 8, 2]);
        assert_eq!(stop, [0, 1, 3]);
        assert_eq!(by_hand, [5, 8, 9]);
    }

    #[test]
    fn nothing_running_stops_nothing() {
        let queues = [queue("Main download queue", false, &[1], false)];
        let (stop, by_hand) = stop_all_plan(&queues, [], []);
        assert!(stop.is_empty() && by_hand.is_empty());
    }
}

/// A live stream stopped and saved by hand: the app's own stops never fight its saving nor end
/// its recording for a speed limit, and a queue never starts again one whose saving failed.
#[cfg(test)]
mod live_save_tests {
    use super::*;
    use mdm_tools::video::LiveState;

    /// A recording being saved is left alone by every stop of the app's own (none would stop it,
    /// and a start after would record over it); a recording is left alone by a new speed limit
    /// only (it applies from its next start), while a network adapter change or the download
    /// limit still stop it; every other download is stopped as before.
    #[test]
    fn the_apps_own_stops_spare_a_saving_and_a_speed_limit_spares_a_recording() {
        for why in [AutoStop::Adapter, AutoStop::Quota, AutoStop::SpeedLimit] {
            assert!(auto_stop_spares(why, Some(LiveState::Saving)), "{why:?}");
            assert!(!auto_stop_spares(why, None), "{why:?}");
        }
        assert!(auto_stop_spares(
            AutoStop::SpeedLimit,
            Some(LiveState::Recording)
        ));
        assert!(!auto_stop_spares(
            AutoStop::Adapter,
            Some(LiveState::Recording)
        ));
        assert!(!auto_stop_spares(
            AutoStop::Quota,
            Some(LiveState::Recording)
        ));
    }

    /// A stop of a live stream being recorded saves it and remembers that it did; a stop of
    /// anything else (a live stream not recording yet, one already over, any other download)
    /// stops it only.
    #[test]
    fn a_stop_of_a_recording_marks_it_saved() {
        let (rec, saving) = (Some(LiveState::Recording), Some(LiveState::Saving));
        assert!(halt_saved(rec, saving));
        // Its run ended just then: the save was a Stop, which leaves nothing to hold.
        assert!(halt_saved(rec, None));
        // Its recording began between the look and the stop.
        assert!(halt_saved(None, saving));
        // Saved already (a second Stop): still saved by hand.
        assert!(halt_saved(saving, saving));
        assert!(!halt_saved(None, None));
    }

    /// A live stream a stop began to save, whose saving failed (its recording left as it was), is
    /// held in a running queue, and in one started anew, never retried; one that failed by itself
    /// is retried as before; the user's own start of it is a start like any other.
    #[test]
    fn a_running_queue_never_retries_a_download_that_failed_after_its_stop() {
        let address = |n: &str| url::Url::parse(&format!("http://127.0.0.1:9/{n}")).unwrap();
        let mut saved = Item::new(
            1,
            address("live.mp4"),
            PathBuf::from("live.mp4"),
            Category::Video,
        );
        saved.status = Status::Error;
        let mut failed = Item::new(
            2,
            address("file.bin"),
            PathBuf::from("file.bin"),
            Category::General,
        );
        failed.status = Status::Error;
        let mut app = super::start_disk_tests::app_with(vec![saved, failed]);
        // A queue's stop: not stopped by hand, saved all the same.
        app.saved_by_hand.insert(1);
        let now = Instant::now();
        assert_eq!(app.member_of(&app.items[0], now), Member::Held);
        assert!(matches!(
            app.member_of(&app.items[1], now),
            Member::Failed { .. }
        ));
        let q = Queue {
            items: vec![1, 2],
            running: true,
            ..Queue::new("Main download queue", false)
        };
        let members = app.members(now + queue::RETRY_DELAY);
        assert_eq!(
            queue::to_start(&q, |id| member_in(&members, id), now + queue::RETRY_DELAY),
            [2]
        );
        // The queue started anew (by hand, its start time, at login): still held.
        for q in &mut app.queues {
            q.items.retain(|id| *id == 1);
            q.running = false;
        }
        app.queues[0].items = vec![1];
        app.start_queue(0);
        assert!(app.queues[0].running);
        assert!(app.items[0].live.is_none());
        assert_eq!(app.member_of(&app.items[0], now), Member::Held);
        // The user's own start of it (held back by the download limit here, so that nothing
        // downloads in the test).
        app.settings.limits_on = true;
        app.quota.blocked = true;
        app.start(1, Show::None);
        assert!(!app.saved_by_hand.contains(&1));
        assert!(app.quota.held.contains(&1));
    }
}

/// The window never waits for the downloads' disk as it starts (found with #1170): the resume
/// states are read beside it.
#[cfg(test)]
mod start_disk_tests {
    use super::*;
    use crate::resumeread::Loader;
    use mdm_engine::state::ResumeState;
    use std::path::Path;
    use std::sync::{Arc, Mutex};

    /// Far less than a share's 21 s. The fake disk stays held throughout each call timed with
    /// it, so a call that waited for it would never return; the bound only leaves room for a
    /// slow machine's first use of what is loaded once (the interface's catalogs).
    const AT_ONCE: Duration = Duration::from_secs(5);

    pub(super) fn app_with(items: Vec<Item>) -> std::mem::ManuallyDrop<App> {
        let rt = Box::leak(Box::new(
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap(),
        ));
        let loaded = store::Loaded {
            next_id: 100,
            items,
            settings: Settings::default(),
            queues: Vec::new(),
        };
        let (_, commands) = std::sync::mpsc::channel();
        // Never dropped: an App saves its list as it goes.
        std::mem::ManuallyDrop::new(App::assemble(
            &egui::Context::default(),
            rt.handle().clone(),
            commands,
            loaded,
            crate::Start::Shown,
        ))
    }

    fn address(name: &str) -> url::Url {
        url::Url::parse(&format!("http://127.0.0.1:9/{name}")).unwrap()
    }

    fn row(id: u64, dest: PathBuf, status: Status) -> Item {
        let name = dest.file_name().unwrap().to_string_lossy().into_owned();
        let mut i = Item::new(id, address(&name), dest, Category::General);
        i.status = status;
        i
    }

    fn state_of(url: url::Url, dest: &Path, done: u64) -> ResumeState {
        let mut s = ResumeState::new(url.clone(), url, dest.to_owned(), 100, Default::default());
        s.segments = vec![mdm_engine::planner::SavedSegment {
            start: 0,
            cursor: done,
            end: 100,
        }];
        s
    }

    fn get(app: &App, id: u64) -> &Item {
        app.items.iter().find(|i| i.id == id).unwrap()
    }

    /// Calls `step` until `done` says so (10 s at most).
    fn until(app: &mut App, step: fn(&mut App), done: impl Fn(&App) -> bool) {
        let end = Instant::now() + Duration::from_secs(10);
        loop {
            step(app);
            if done(app) {
                return;
            }
            assert!(Instant::now() < end, "it never came");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// A row on a place that doesn't answer (a network share; here a loader held back).
    fn dead_place() -> PathBuf {
        PathBuf::from(if cfg!(windows) {
            r"\\192.0.2.1\share\x.bin"
        } else {
            "/mnt/gone/share/x.bin"
        })
    }

    /// A loader that answers at once, but for `dead_place`, which waits for `gate`. States: 40 of
    /// 100 bytes for a.bin, 60 for x.bin, and b.bin's is another address's.
    fn loader(gate: Arc<Mutex<()>>, asked: Arc<Mutex<Vec<PathBuf>>>) -> Loader {
        Arc::new(move |dest: &Path| {
            asked.lock().unwrap().push(dest.to_owned());
            let name = dest.file_name()?.to_string_lossy().into_owned();
            match name.as_str() {
                "x.bin" => {
                    drop(gate.lock().unwrap());
                    Some(state_of(address("x.bin"), dest, 60))
                }
                "a.bin" => Some(state_of(address("a.bin"), dest, 40)),
                "b.bin" => Some(state_of(address("elsewhere/b.bin"), dest, 90)),
                _ => None,
            }
        })
    }

    /// At start the window opens with the list as saved: reading the states returns at once,
    /// each row takes its own when it comes (a place that hangs holds only its own row), a
    /// state under a row's name for another address isn't its (#442), and only the engine's
    /// unfinished downloads are read.
    #[test]
    fn resume_states_are_read_beside_the_window() {
        let dir = tempfile::tempdir().unwrap();
        let mut dead = row(2, dead_place(), Status::Stopped);
        (dead.downloaded, dead.size) = (7, Some(10));
        let mut b = row(3, dir.path().join("b.bin"), Status::Stopped);
        b.size = Some(5);
        let mut video = row(5, dir.path().join("v.mp4"), Status::Stopped);
        video.video = Some(model::VideoSpec {
            selector: "b".into(),
            subs: Default::default(),
            parts: Vec::new(),
        });
        let mut app = app_with(vec![
            row(1, dir.path().join("a.bin"), Status::Queued),
            dead,
            b,
            row(4, dir.path().join("c.bin"), Status::Complete),
            video,
        ]);
        let gate = Arc::new(Mutex::new(()));
        let held = gate.lock().unwrap();
        let asked = Arc::new(Mutex::new(Vec::new()));
        let at = Instant::now();
        app.read_resume_states(loader(gate.clone(), asked.clone()), || {});
        assert!(at.elapsed() < AT_ONCE, "the window doesn't wait");
        // Until its read comes, a row is as the list saved it, and owns its state (asked of no
        // disk: its place is kept, and no other row takes it).
        assert_eq!((get(&app, 2).downloaded, get(&app, 2).size), (7, Some(10)));
        assert!(get(&app, 2).owns_resume_state() && get(&app, 2).holds_place());
        until(&mut app, App::apply_state_reads, |app| {
            !app.state_reads.pending(1) && !app.state_reads.pending(3)
        });
        assert_eq!(
            (get(&app, 1).downloaded, get(&app, 1).size),
            (40, Some(100))
        );
        assert!(get(&app, 1).owns_resume_state());
        assert_eq!((get(&app, 3).downloaded, get(&app, 3).size), (0, Some(5)));
        assert!(!get(&app, 3).owns_resume_state(), "another address's state");
        // The place that hangs holds its own row only.
        assert!(app.state_reads.pending(2));
        assert_eq!(get(&app, 2).downloaded, 7);
        drop(held);
        until(&mut app, App::apply_state_reads, |app| {
            get(app, 2).downloaded == 60
        });
        let mut read = asked.lock().unwrap().clone();
        read.sort();
        let mut want = vec![
            dir.path().join("a.bin"),
            dir.path().join("b.bin"),
            dead_place(),
        ];
        want.sort();
        assert_eq!(read, want, "the finished one and the video aren't read");
    }

    /// A row started before its state has come starts at once: the engine reads the state on
    /// its own task. The read that comes later is dropped (it would undo the run's progress), and
    /// the run shows what the row showed until the engine knows.
    #[test]
    fn a_row_started_before_its_state_comes_doesnt_wait_for_it() {
        let mut dead = row(2, dead_place(), Status::Stopped);
        (dead.downloaded, dead.size) = (7, Some(10));
        let mut app = app_with(vec![dead]);
        let gate = Arc::new(Mutex::new(()));
        let held = gate.lock().unwrap();
        let asked = Arc::new(Mutex::new(Vec::new()));
        app.read_resume_states(loader(gate.clone(), asked), || {});
        let at = Instant::now();
        app.start(2, Show::None);
        assert!(
            at.elapsed() < AT_ONCE,
            "the start doesn't wait for the disk"
        );
        let item = get(&app, 2);
        assert!(item.live.is_some() && item.status == Status::Downloading);
        assert_eq!(item.live.as_ref().unwrap().dl.snapshot().downloaded, 7);
        assert!(item.state_here.is_none() && !app.state_reads.pending(2));
        drop(held);
        std::thread::sleep(Duration::from_millis(200));
        app.apply_state_reads();
        assert_eq!(get(&app, 2).downloaded, 7, "the late read is dropped");
    }

    /// A download that finishes as the app runs (`poll`) does what its When done asks for, once.
    #[test]
    fn a_finish_runs_its_when_done() {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let server = rt
            .block_on(mdm_labserver::LabServer::start(Default::default()))
            .unwrap();
        let dir = tempfile::tempdir().unwrap();
        let mut i = row(3, dir.path().join("a.bin"), Status::Stopped);
        i.url = url::Url::parse(&server.url("/gen/64K/a.bin")).unwrap();
        (i.size, i.downloaded) = (None, 0);
        // Two more: Do nothing, and no choice.
        let more = [(4, "b.bin"), (5, "c.bin")].map(|(id, name)| {
            let mut i = row(id, dir.path().join(name), Status::Stopped);
            i.url = url::Url::parse(&server.url(&format!("/gen/64K/{name}"))).unwrap();
            (i.size, i.downloaded) = (None, 0);
            i
        });
        let loaded = store::Loaded {
            next_id: 100,
            items: std::iter::once(i).chain(more).collect(),
            settings: Settings::default(),
            queues: Vec::new(),
        };
        let (_, commands) = std::sync::mpsc::channel();
        let ctx = egui::Context::default();
        let mut app = std::mem::ManuallyDrop::new(App::assemble(
            &ctx,
            rt.handle().clone(),
            commands,
            loaded,
            crate::Start::Shown,
        ));
        app.notices_taken = true;
        app.when_done.insert(4, (1, false));
        app.start(4, Show::New);
        app.start(5, Show::New);
        let until = Instant::now() + Duration::from_secs(30);
        while [4, 5]
            .iter()
            .any(|id| get(&app, *id).status != Status::Complete)
        {
            assert!(Instant::now() < until, "{:?}", get(&app, 4).error);
            std::thread::sleep(Duration::from_millis(20));
            app.poll(&ctx);
        }
        let told = |app: &App| -> Vec<u64> { app.notices.iter().map(|b| b.download).collect() };
        assert_eq!(told(&app), [5], "Do nothing for 4");
        app.notified_at = None;
        // One that ends as Download File Info drops it, or starts it over: no end of its own.
        for then in [None, Some((dir.path().join("d.bin"), true))] {
            let i = app.item(5).unwrap();
            (i.status, i.downloaded) = (Status::Stopped, 0);
            app.when_done.insert(5, (4, false));
            app.start(5, Show::New);
            app.after_stop.push((5, then));
            while get(&app, 5).status != Status::Complete {
                assert!(Instant::now() < until, "{:?}", get(&app, 5).error);
                std::thread::sleep(Duration::from_millis(20));
                app.poll(&ctx);
            }
            app.after_stop.clear();
            assert_eq!(told(&app), [5], "not told");
            assert!(app.turn_off.is_none() && app.when_done.remove(&5).is_some());
        }
        // Sleep: its countdown is asked for, and nothing more here.
        app.when_done.insert(3, (4, false));
        app.start(3, Show::New);
        let until = Instant::now() + Duration::from_secs(30);
        while get(&app, 3).status != Status::Complete {
            assert!(app.turn_off.is_none(), "not before it is done");
            assert!(Instant::now() < until, "{:?}", get(&app, 3).error);
            std::thread::sleep(Duration::from_millis(20));
            app.poll(&ctx);
        }
        assert_eq!(told(&app), [5, 3]);
        assert!(app.turn_off.is_none(), "its notification first");
        app.notified_at = Instant::now().checked_sub(NOTICE_TIME);
        app.poll(&ctx);
        assert!(app.turn_off.take().is_some() && app.when_done.is_empty());
        app.poll(&ctx);
        assert!(app.turn_off.is_none(), "once");
        assert_eq!(told(&app), [5, 3], "once");
    }

    /// No finish opens a window, and a start only the flyout: by itself for one that isn't quiet
    /// while the main window is hidden and its check box is on (plan 14f). A finish adds none.
    #[test]
    fn a_start_opens_only_the_flyout() {
        let dir = tempfile::tempdir().unwrap();
        for hidden in [false, true] {
            for setting in [false, true] {
                for show in [Show::New, Show::Resume, Show::None] {
                    let at = dir.path().join("a.zip");
                    let mut app = app_with(vec![row(3, at, Status::Stopped)]);
                    app.hidden = hidden;
                    (app.settings.show_flyout, app.settings.notify_complete) = (setting, setting);
                    let case = format!("{show:?}, hidden: {hidden}, setting: {setting}");
                    let opens = hidden && setting && show != Show::None;
                    let want = vec!["Downloads".to_owned(); usize::from(opens)];
                    app.start(3, show);
                    assert!(get(&app, 3).live.is_some(), "{case}");
                    assert_eq!(windows_drawn(&mut app), want, "{case}: started");
                    // Done: When done not chosen, then "Notify me".
                    for choice in [None, Some((0, false))] {
                        app.item(3).unwrap().status = Status::Complete;
                        app.when_done.extend(choice.map(|c| (3, c)));
                        app.close_finished(3, None);
                        assert_eq!(windows_drawn(&mut app), want, "{case}: done");
                    }
                }
            }
        }
        // The check sees a window that does open.
        let mut app = app_with(Vec::new());
        app.show_named("add:https://example.org/a.zip", &egui::Context::default());
        assert_eq!(windows_drawn(&mut app).len(), 1);
    }
}

#[cfg(test)]
mod find_and_columns_tests {
    //! PR 69's audit: Find Next across views, and the columns that can't be hidden.
    use super::*;

    fn app(items: Vec<Item>) -> std::mem::ManuallyDrop<App> {
        let rt = Box::leak(Box::new(
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap(),
        ));
        let loaded = store::Loaded {
            next_id: 100,
            items,
            settings: Settings::default(),
            queues: Vec::new(),
        };
        let (_, commands) = std::sync::mpsc::channel();
        // Never dropped: an App saves its list as it goes.
        std::mem::ManuallyDrop::new(App::assemble(
            &egui::Context::default(),
            rt.handle().clone(),
            commands,
            loaded,
            crate::Start::Shown,
        ))
    }

    fn item(id: u64, name: &str, status: Status) -> Item {
        let url = url::Url::parse(&format!("http://127.0.0.1:9/{name}")).unwrap();
        let mut i = Item::new(id, url, PathBuf::from(name), Category::General);
        i.status = status;
        i
    }

    /// Audit 69-8, plan 14a: a match the view or the type hides goes to All and All types and is
    /// selected; a finished match Show finished hides goes to Finished; with no match anywhere,
    /// the view, the type and the selection stay.
    #[test]
    fn find_next_switches_views_only_to_select_a_match() {
        let mut a = app(vec![
            item(1, "a.zip", Status::Complete),
            item(2, "b.iso", Status::Stopped),
        ]);
        a.settings.saved_view = View::Finished;
        a.settings.type_filter = TypeFilter::Video;
        a.find.text = "nothing".into();
        a.find_next(false);
        assert_eq!(
            (a.settings.saved_view, a.settings.type_filter),
            (View::Finished, TypeFilter::Video),
            "no match: nothing moves"
        );
        assert_eq!(a.selection.focus(), None);
        a.find.text = "b.iso".into();
        a.find_next(false);
        assert_eq!(
            (a.settings.saved_view, a.settings.type_filter),
            (View::All, TypeFilter::All)
        );
        assert_eq!(a.selection.focus(), Some(2));
        assert_eq!(a.dock, Some(2), "and opens its dock");
        // Shift+F3 wraps round to it too.
        a.find_next(true);
        assert_eq!(a.selection.focus(), Some(2));
        // A finished match with Show finished off: the Finished view.
        a.settings.show_finished = false;
        a.settings.saved_view = View::Active;
        a.find.text = "a.zip".into();
        a.find_next(false);
        assert_eq!(a.settings.saved_view, View::Finished);
        assert_eq!(a.selection.focus(), Some(1));
    }

    /// Audit 69-r2-2: `/show mode` switches; `mode:light` and `mode:dark` only to reach that side.
    #[test]
    fn show_mode_reaches_the_side_asked() {
        for dark in [false, true] {
            assert!(show_mode_switches("", dark));
            assert_eq!(show_mode_switches("light", dark), dark);
            assert_eq!(show_mode_switches("dark", dark), !dark);
        }
    }

    /// Plan 14a's Display options: each column and Show finished toggle, saved; Name has no
    /// switch; a head's sort goes through a hidden column's fallback.
    #[test]
    fn display_options_toggle_the_columns_and_show_finished() {
        let mut a = app(Vec::new());
        let ctx = egui::Context::default();
        a.run(Cmd::ToggleListColumn(list::NAME), None, &ctx);
        assert_eq!(a.settings.list_columns, views::ListColumns::default());
        a.run(Cmd::ToggleListColumn(list::SIZE), None, &ctx);
        assert!(!a.settings.list_columns.size);
        a.run(Cmd::ToggleShowFinished, None, &ctx);
        assert!(!a.settings.show_finished);
        a.run(Cmd::Density(views::Density::Compact), None, &ctx);
        assert_eq!(a.settings.row_density, views::Density::Compact);
        // Sorted by Size while it is hidden: Name, ascending, in use; the choice kept.
        a.settings.list_sort = ListSort {
            col: SortCol::Size,
            ascending: false,
        };
        a.list.shown = views::shown_columns(a.settings.list_columns, 1200.0);
        assert_eq!(a.sort_in_use().col, SortCol::Name);
        a.run(Cmd::SortBy(SortCol::Added), None, &ctx);
        assert_eq!(
            a.settings.list_sort,
            ListSort {
                col: SortCol::Added,
                ascending: false
            }
        );
        a.run(Cmd::SortBy(SortCol::Added), None, &ctx);
        assert!(a.settings.list_sort.ascending, "again: reversed");
    }
}

/// Plan 11a: Options as a page of the main window, on an `App` built as the menus' test builds
/// one. Nothing runs: the runtime is never driven.
#[cfg(test)]
mod settings_page_tests {
    use super::*;
    use crate::settingspage::PageEvent;

    fn app(items: Vec<Item>) -> std::mem::ManuallyDrop<App> {
        let rt = Box::leak(Box::new(
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap(),
        ));
        let loaded = store::Loaded {
            next_id: 100,
            items,
            settings: Settings::default(),
            queues: Vec::new(),
        };
        let (_, commands) = std::sync::mpsc::channel();
        // Never dropped: an App saves its list as it goes.
        let mut app = std::mem::ManuallyDrop::new(App::assemble(
            &egui::Context::default(),
            rt.handle().clone(),
            commands,
            loaded,
            crate::Start::Shown,
        ));
        app.downloads = PathBuf::from(r"C:\mdm-settings-page-test\Downloads");
        app
    }

    fn item(id: u64, name: &str) -> Item {
        let url = url::Url::parse(&format!("http://127.0.0.1:9/{name}")).unwrap();
        let mut i = Item::new(id, url, PathBuf::from(name), Category::General);
        i.status = Status::Stopped;
        i
    }

    /// The draft changed as a page's control changes it.
    fn change(a: &mut App, f: impl FnOnce(&mut Settings)) {
        let p = a.settings_page.as_mut().expect("the page is open");
        let mut s = p.options.result();
        f(&mut s);
        p.options.set_draft(s);
    }

    /// One frame of the main window (its client `size`), with `events`.
    fn frame(a: &mut App, ctx: &egui::Context, events: Vec<egui::Event>) {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                Pos2::ZERO,
                egui::vec2(1080.0, 560.0),
            )),
            events,
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| a.paint(ui));
        out.textures_delta.clear();
    }

    fn key(key: egui::Key, modifiers: egui::Modifiers) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }

    /// The screenshots' names: `options:changed` opens General with a change in its draft
    /// (Save live), `options:back` asks the question over it; nothing is saved.
    #[test]
    fn show_names_for_the_changed_page_and_its_question() {
        let mut a = app(Vec::new());
        let ctx = egui::Context::default();
        let saved = a.settings.clone();
        a.show_named("options:changed", &ctx);
        let p = a.settings_page.as_ref().expect("the page");
        assert!(p.dirty() && !p.modal(), "changed");
        a.show_named("options:back", &ctx);
        let p = a.settings_page.as_ref().expect("the page");
        assert!(p.dirty() && p.modal(), "asked");
        assert_eq!(a.settings, saved, "nothing saved");
    }

    /// PR 76's audit: Add ▾ → Add from the clipboard with Options' page open puts the copied
    /// address in the paste bar (drawn on the page too), not later when the page closes.
    #[test]
    fn add_from_the_clipboard_works_on_the_page() {
        let mut a = app(Vec::new());
        let ctx = egui::Context::default();
        a.settings.show_paste_bar = true;
        a.run(Cmd::Options, None, &ctx);
        assert!(a.settings_page.is_some());
        let reader: &'static crate::clipboard::Reader = Box::leak(Box::new(
            crate::clipboard::Reader::new(|| Some("https://a.example/c.zip".to_owned()), || {}),
        ));
        a.clip_paste = crate::clipboard::Prefill::ask_of(reader);
        let started = std::time::Instant::now();
        while a.paste.text.is_empty() && started.elapsed() < std::time::Duration::from_secs(5) {
            frame(&mut a, &ctx, vec![]);
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(a.paste.text, "https://a.example/c.zip");
        assert!(a.settings_page.is_some(), "the page stays");
    }

    /// `/show options:<page>` opens the page there (the toolbar's, the menu's and the tray's
    /// Options open it on General); every other name shows the downloads again, `downloads`
    /// doing only that.
    #[test]
    fn show_names_open_their_section() {
        let mut a = app(Vec::new());
        let ctx = egui::Context::default();
        a.run(Cmd::Options, None, &ctx);
        assert_eq!(a.settings_page.as_ref().map(|p| p.page()), Some(0));
        for (name, page) in [
            ("options:proxy", 5),
            ("options:remote", 11),
            ("options:downloads", 3),
            ("options:sounds", 8),
            ("options", 0),
        ] {
            a.show_named(name, &ctx);
            assert_eq!(
                a.settings_page.as_ref().map(|p| p.page()),
                Some(page),
                "{name}"
            );
        }
        a.show_named("downloads", &ctx);
        assert!(a.settings_page.is_none(), "downloads");
        a.show_named("options:archives", &ctx);
        a.show_named("about", &ctx);
        assert!(a.settings_page.is_none(), "another name closes it");
        // The toolbar's Options with the page open leaves it as it is.
        a.show_named("options:regional", &ctx);
        a.run(Cmd::Options, None, &ctx);
        assert_eq!(a.settings_page.as_ref().map(|p| p.page()), Some(9));
    }

    /// D2: Save puts in only what the page changed: a setting changed elsewhere while it was
    /// open (the paste bar, here) stays as it is now. The page stays, on a clean draft.
    #[test]
    fn save_merges_only_what_options_changed() {
        let mut a = app(Vec::new());
        let ctx = egui::Context::default();
        a.show_named("options:downloads", &ctx);
        let before = a.settings.show_finished;
        change(&mut a, |s| s.show_finished = !s.show_finished);
        a.settings.show_paste_bar = !a.settings.show_paste_bar;
        let paste = a.settings.show_paste_bar;
        assert!(a.settings_page.as_ref().unwrap().dirty());
        a.settings_page_event(PageEvent::Save);
        assert_eq!(a.settings.show_finished, !before, "the page's change");
        assert_eq!(
            a.settings.show_paste_bar, paste,
            "the change made elsewhere"
        );
        let p = a.settings_page.as_ref().expect("the page stays");
        assert_eq!(p.page(), 3, "on its page");
        assert!(!p.dirty(), "a fresh draft");
    }

    /// Discard (and Back's Yes) undo what the draft did live: its categories are published as
    /// the settings hold them again. Discard keeps the page on a fresh draft; Close shuts it.
    #[test]
    fn discard_restores_categories_and_remote() {
        let mut a = app(Vec::new());
        let ctx = egui::Context::default();
        a.show_named("options:saveto", &ctx);
        const ID: u32 = 987_654_321;
        let mut draft = None;
        change(&mut a, |s| {
            s.custom_categories.push(crate::model::CustomCategory {
                id: ID,
                name: "Page test".into(),
                types: "xyz".into(),
                folder: None,
            });
            // As the category editor's OK does: shown at once, in the draft.
            s.publish_categories();
            draft = Some(s.clone());
        });
        let saved = a.settings.clone();
        a.settings_page_event(PageEvent::Discard);
        assert!(
            crate::model::custom(ID).is_none(),
            "the draft's category undone"
        );
        assert_eq!(a.settings, saved, "nothing kept");
        let p = a.settings_page.as_ref().expect("Discard keeps the page");
        assert_eq!(p.page(), 2);
        assert!(!p.dirty());
        change(&mut a, |s| {
            *s = draft.clone().unwrap();
            s.publish_categories();
        });
        a.settings_page_event(PageEvent::Close);
        assert!(a.settings_page.is_none());
        assert!(crate::model::custom(ID).is_none(), "Close undoes it too");
        assert_eq!(a.settings, saved);
    }

    /// Audit r1: Escape in the title bar's Find field clears and leaves the field, and the
    /// page stays (it isn't Back too).
    #[test]
    fn escape_in_find_leaves_the_page_open() {
        let mut a = app(Vec::new());
        let ctx = egui::Context::default();
        a.run(Cmd::Options, None, &ctx);
        a.find.text = "zip".into();
        frame(&mut a, &ctx, vec![]);
        ctx.memory_mut(|m| m.request_focus(crate::find::field_id()));
        frame(&mut a, &ctx, vec![]);
        frame(&mut a, &ctx, vec![]);
        assert!(
            ctx.memory(|m| m.has_focus(crate::find::field_id())),
            "Find has the keys"
        );
        frame(
            &mut a,
            &ctx,
            vec![key(egui::Key::Escape, egui::Modifiers::NONE)],
        );
        frame(&mut a, &ctx, vec![]);
        assert!(a.find.text.is_empty(), "Escape cleared Find");
        assert!(a.settings_page.is_some(), "the page stays");
    }

    /// Audit r1: another `/show` drops the page with Remote → Pair a device... open: the
    /// remote control stops showing the code, as closing the pairing window does.
    #[test]
    fn closing_the_page_stops_pairing() {
        let mut a = app(Vec::new());
        let ctx = egui::Context::default();
        // The app's remote control, off (Options → Remote), as emote::start makes it.
        let dir = tempfile::tempdir().unwrap();
        let (tx, _rx) = std::sync::mpsc::channel();
        let texts: mdm_remote::Texts = std::sync::Arc::new(|_: &str| Default::default());
        let remote = mdm_remote::Remote::new(
            a.rt.clone(),
            dir.path().to_owned(),
            mdm_ipc::Sink::new(tx, std::sync::Arc::new(|| {})),
            texts,
        );
        a.remote = Some(remote.clone());
        a.show_named("options:pair", &ctx);
        assert!(a.settings_page.as_ref().unwrap().options.pairing());
        assert!(remote.pairing().0.is_some(), "a code shown");
        a.show_named("downloads", &ctx);
        assert!(a.settings_page.is_none());
        assert!(remote.pairing().0.is_none(), "the code is gone");
    }

    /// The downloads list's keys aren't the page's: with the page open, Delete and Ctrl+A act
    /// on nothing (the selection stays, no deletion is asked), and the page has the panes'
    /// place in the frame.
    #[test]
    fn the_list_takes_no_keys_while_the_page_is_open() {
        let mut a = app(vec![item(1, "a.zip"), item(2, "b.zip")]);
        let ctx = egui::Context::default();
        a.selection.set(1);
        a.run(Cmd::Options, None, &ctx);
        frame(&mut a, &ctx, vec![]);
        frame(
            &mut a,
            &ctx,
            vec![
                key(egui::Key::A, egui::Modifiers::COMMAND),
                key(egui::Key::Delete, egui::Modifiers::NONE),
            ],
        );
        frame(&mut a, &ctx, vec![]);
        assert_eq!(a.selection.ids(), &[1], "Ctrl+A selected nothing more");
        assert!(a.confirm_delete.is_none(), "Delete asked nothing");
        assert!(a.settings_page.is_some());
        // Escape goes back (nothing changed); the list has its keys again.
        frame(
            &mut a,
            &ctx,
            vec![key(egui::Key::Escape, egui::Modifiers::NONE)],
        );
        assert!(a.settings_page.is_none(), "Escape: back to the downloads");
        frame(&mut a, &ctx, vec![]);
        frame(
            &mut a,
            &ctx,
            vec![key(egui::Key::Delete, egui::Modifiers::NONE)],
        );
        assert!(a.confirm_delete.is_some(), "Delete asks again");
    }

    /// Plan 11b1: the Scheduler opens as a section of the page from its commands (the toolbar's
    /// and menus' Scheduler, a queue's Edit, Schedule and Create new queue) and its `/show`
    /// names; another name shows the downloads again. No Scheduler window is left.
    #[test]
    fn the_scheduler_opens_as_a_section() {
        let mut a = app(Vec::new());
        let ctx = egui::Context::default();
        let shown = |a: &App| {
            let p = a.settings_page.as_ref().expect("the page");
            assert_eq!(p.page(), crate::options::SCHEDULER_PAGE, "on the Scheduler");
            p.scheduler.as_ref().expect("its draft").shown()
        };
        a.run(Cmd::Scheduler, None, &ctx);
        assert_eq!(shown(&a), (Some((0, false)), false));
        // Plan 14a: the tree's Edit queue, Schedule and New queue went; the Scheduler's own
        // controls do them.
        fn sched(a: &mut App) -> &mut crate::scheduler::Scheduler {
            let (queues, settings) = (a.queues.clone(), a.settings.clone());
            a.settings_page
                .as_mut()
                .unwrap()
                .show_scheduler(&queues, &settings)
        }
        sched(&mut a).show_queue(1, true);
        assert_eq!(shown(&a), (Some((1, true)), false), "Edit: its files");
        sched(&mut a).show_queue(0, false);
        assert_eq!(shown(&a), (Some((0, false)), false), "Schedule: when");
        sched(&mut a).new_queue();
        assert!(shown(&a).1, "New queue... asks its name");
        assert!(a.settings_page.as_ref().unwrap().modal());
        // Audit r1: while it asks, the Scheduler's commands and names leave it as it is.
        a.run(Cmd::Scheduler, None, &ctx);
        a.show_named("scheduler:limits", &ctx);
        assert_eq!(shown(&a), (Some((0, false)), true), "held while it asks");
        a.show_named("downloads", &ctx);
        assert!(a.settings_page.is_none());
        a.show_named("scheduler:limits", &ctx);
        assert_eq!(shown(&a), (None, false), "Download limits");
        a.show_named("scheduler:files", &ctx);
        assert_eq!(shown(&a), (Some((0, true)), false));
        a.show_named("options:scheduler", &ctx);
        assert_eq!(
            a.settings_page.as_ref().map(|p| p.page()),
            Some(crate::options::SCHEDULER_PAGE)
        );
        // From another page of Options, the Scheduler goes to its section.
        a.show_named("options:sounds", &ctx);
        a.run(Cmd::Scheduler, None, &ctx);
        assert_eq!(shown(&a).0, Some((0, true)), "its draft kept its view");
        a.show_named("about", &ctx);
        assert!(a.settings_page.is_none(), "another name closes it");
    }

    /// Plan 11b1: Save saves the Scheduler first, then only what Options' pages changed: the
    /// Download limits set in the Scheduler stay unless Options' Connection changed them too
    /// (then Options' are kept, as saved last). Both drafts are fresh after.
    #[test]
    fn scheduler_save_then_options_save_order() {
        let mut a = app(Vec::new());
        let ctx = egui::Context::default();
        let before = a.settings.clone();
        a.run(Cmd::Scheduler, None, &ctx);
        let p = a.settings_page.as_mut().unwrap();
        p.scheduler.as_mut().unwrap().set_limits(true, 999);
        assert!(p.dirty(), "the Scheduler's change is the page's");
        change(&mut a, |s| s.show_finished = !s.show_finished);
        a.settings_page_event(PageEvent::Save);
        assert!(
            a.settings.limits_on && a.settings.limits_mb == 999,
            "the Scheduler's"
        );
        assert_eq!(a.settings.show_finished, !before.show_finished, "Options'");
        let p = a.settings_page.as_ref().expect("the page stays");
        assert!(!p.dirty(), "fresh drafts");
        assert_eq!(p.page(), crate::options::SCHEDULER_PAGE);
        // Both change Download limits: Options' Connection is saved last, and only what it
        // changed (the check box, not the size the Scheduler set).
        a.settings_page
            .as_mut()
            .unwrap()
            .scheduler
            .as_mut()
            .unwrap()
            .set_limits(true, 500);
        change(&mut a, |s| s.limits_on = false);
        a.settings_page_event(PageEvent::Save);
        assert!(!a.settings.limits_on, "Options' change, saved last");
        assert_eq!(
            a.settings.limits_mb, 500,
            "the Scheduler's, which Options didn't change"
        );
    }

    /// Plan 11b1 (D3): the Scheduler's changes are the page's: Back asks, Discard drops them
    /// (the queues as they were, the page on a fresh draft), and nothing is applied by leaving.
    #[test]
    fn the_schedulers_changes_wait_for_save() {
        let mut a = app(Vec::new());
        let ctx = egui::Context::default();
        let saved = a.settings.clone();
        let queues = a.queues.clone();
        a.run(Cmd::Scheduler, None, &ctx);
        let p = a.settings_page.as_mut().unwrap();
        p.scheduler.as_mut().unwrap().set_limits(true, 777);
        assert_eq!(p.back(), None, "Back asks");
        assert!(p.modal());
        // No: the page stays with its changes, its buttons live again.
        p.answer_no();
        assert!(!p.modal() && p.dirty());
        a.settings_page_event(PageEvent::Discard);
        assert_eq!(a.settings, saved, "nothing applied");
        assert_eq!(a.queues, queues);
        let p = a.settings_page.as_ref().expect("Discard keeps the page");
        assert!(!p.dirty());
        a.settings_page
            .as_mut()
            .unwrap()
            .scheduler
            .as_mut()
            .unwrap()
            .set_limits(true, 777);
        a.settings_page_event(PageEvent::Close);
        assert!(a.settings_page.is_none());
        assert_eq!(a.settings, saved, "Close drops it too");
    }

    /// Audit r2: Start now applies the Scheduler's draft at once, its Download limits too: an
    /// Options draft without changes is made again from them (Connection shows what is in
    /// force, nothing to save); one with changes is left as it is.
    #[test]
    fn start_now_refreshes_an_untouched_options_draft() {
        let mut a = app(Vec::new());
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let click_start = |a: &mut App| {
            let input = |events| egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    Pos2::ZERO,
                    egui::vec2(1080.0, 560.0),
                )),
                events,
                ..Default::default()
            };
            let mut at = None;
            for _ in 0..2 {
                let mut out = ctx.run_ui(input(vec![]), |ui| a.paint(ui));
                out.textures_delta.clear();
                let tree = out
                    .platform_output
                    .accesskit_update
                    .expect("AccessKit is on");
                at = tree
                    .nodes
                    .iter()
                    .find(|(_, n)| {
                        n.role() == egui::accesskit::Role::Button
                            && n.label().map(|l| l.replace('&', "")).as_deref() == Some("Start now")
                    })
                    .and_then(|(_, n)| n.bounds())
                    .map(|b| pos2(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32));
            }
            let at = at.expect("Start now");
            for down in [None, Some(true), Some(false)] {
                let mut events = vec![egui::Event::PointerMoved(at)];
                if let Some(pressed) = down {
                    events.push(egui::Event::PointerButton {
                        pos: at,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    });
                }
                let mut out = ctx.run_ui(input(events), |ui| a.paint(ui));
                out.textures_delta.clear();
            }
        };
        a.run(Cmd::Scheduler, None, &ctx);
        let s = a
            .settings_page
            .as_mut()
            .unwrap()
            .scheduler
            .as_mut()
            .unwrap();
        s.set_limits(true, 4321);
        click_start(&mut a);
        // (An empty queue stops again at once: the Start itself is scheduler.rs's test.)
        assert!(
            a.settings.limits_on && a.settings.limits_mb == 4321,
            "applied"
        );
        let p = a.settings_page.as_ref().unwrap();
        assert!(!p.dirty(), "nothing left to save");
        assert_eq!(p.options.result().limits_mb, 4321, "Options shows it");
        assert_eq!(p.page(), crate::options::SCHEDULER_PAGE);
        // Options has a change of its own: its draft stays as it is (Save merges it).
        a.run(Cmd::Scheduler, None, &ctx);
        change(&mut a, |s| s.show_finished = !s.show_finished);
        let s = a
            .settings_page
            .as_mut()
            .unwrap()
            .scheduler
            .as_mut()
            .unwrap();
        s.set_limits(true, 55);
        click_start(&mut a);
        assert_eq!(a.settings.limits_mb, 55, "applied");
        let p = a.settings_page.as_ref().unwrap();
        assert!(p.options.dirty(), "Options' change kept");
        assert_eq!(p.options.result().limits_mb, 4321, "its draft as it was");
    }

    /// Plan 11b2: the Speed Limiter's, Torrents' and the browser extension's sections open from
    /// their commands and `/show` names; `/show extension` is still the offer's window (the
    /// page closes for it, as for any other name).
    #[test]
    fn the_moved_windows_open_as_sections() {
        use crate::options::{EXTENSION_PAGE, SPEED_PAGE, TORRENTS_PAGE};
        let mut a = app(Vec::new());
        let ctx = egui::Context::default();
        let page = |a: &App| a.settings_page.as_ref().map(|p| p.page());
        a.run(Cmd::LimiterSettings, None, &ctx);
        assert_eq!(page(&a), Some(SPEED_PAGE), "Speed Limiter → Settings");
        for (name, want) in [
            ("speedlimit", SPEED_PAGE),
            ("torrent-settings", TORRENTS_PAGE),
            ("options:speed", SPEED_PAGE),
            ("options:torrents", TORRENTS_PAGE),
            ("options:extension", EXTENSION_PAGE),
        ] {
            a.show_named(name, &ctx);
            assert_eq!(page(&a), Some(want), "{name}");
        }
        // Audit r1: while a small dialog of the page waits (Enter queue name), their commands
        // and names leave the page where it is.
        a.run(Cmd::Scheduler, None, &ctx);
        let (queues, settings) = (a.queues.clone(), a.settings.clone());
        a.settings_page
            .as_mut()
            .unwrap()
            .show_scheduler(&queues, &settings)
            .new_queue();
        assert!(a.settings_page.as_ref().unwrap().modal());
        a.run(Cmd::LimiterSettings, None, &ctx);
        a.show_named("speedlimit", &ctx);
        a.show_named("torrent-settings", &ctx);
        assert_eq!(
            page(&a),
            Some(crate::options::SCHEDULER_PAGE),
            "held while it asks"
        );
        a.show_named("extension", &ctx);
        assert!(a.settings_page.is_none(), "the offer's window instead");
        assert!(a.extension.is_some());
    }

    /// The menus' ways into Options' page: no "..." (a page, not a window), and none in Tasks
    /// (adding things); Downloads keeps Options and the shortcuts beside the tools' switches.
    #[test]
    fn menu_shortcuts_into_options_agree() {
        use crate::chrome::MenuEntry;
        fn walk(e: &[MenuEntry<Cmd>], out: &mut Vec<(&'static str, bool)>) {
            for e in e {
                match e {
                    MenuEntry::Item(l, c, ..) | MenuEntry::Radio(l, c, ..) => {
                        let opens_page =
                            matches!(c, Cmd::Options | Cmd::Scheduler | Cmd::LimiterSettings);
                        out.push((l, opens_page));
                    }
                    MenuEntry::Sub(_, _, kids) => walk(kids, out),
                    MenuEntry::Sep => {}
                }
            }
        }
        let a = app(Vec::new());
        let items = |i| {
            let mut out = Vec::new();
            walk(&a.menu_entries(i), &mut out);
            out
        };
        assert!(
            !items(0).iter().any(|(_, page)| *page),
            "Tasks has no way into Options"
        );
        let downloads: Vec<_> = items(2).into_iter().filter(|(_, p)| *p).collect();
        assert_eq!(
            downloads.iter().map(|(l, _)| *l).collect::<Vec<_>>(),
            ["S&cheduler", "S&ettings", "&Options"]
        );
        for i in 0..5 {
            for (l, page) in items(i) {
                assert!(!(page && l.ends_with("...")), "{l}: a page, no \"...\"");
            }
        }
    }

    /// Plan 11b2: Save sets the Speed Limiter's and Torrents' changes (as their OK did), then
    /// Options'; Discard drops them. A draft only looked at sets nothing: a speed changed
    /// elsewhere meanwhile stays.
    #[test]
    fn save_sets_speed_and_torrents_then_options() {
        let mut a = app(Vec::new());
        let ctx = egui::Context::default();
        let before = a.settings.clone();
        a.run(Cmd::LimiterSettings, None, &ctx);
        let edit = |a: &mut App| {
            let p = a.settings_page.as_mut().unwrap();
            let s = p
                .speed
                .get_or_insert_with(|| dialogs::SpeedSettings::new(&before));
            s.kb = "321".into();
            let t = p
                .torrents
                .get_or_insert_with(|| crate::torrentdlg::TorrentSettings::new(&before));
            t.set_share(!before.torrent_keep_sharing);
            assert!(p.dirty());
        };
        edit(&mut a);
        change(&mut a, |s| s.show_finished = !s.show_finished);
        a.settings_page_event(PageEvent::Discard);
        assert_eq!(a.settings, before, "Discard: nothing set");
        assert!(!a.settings_page.as_ref().unwrap().dirty(), "fresh drafts");
        edit(&mut a);
        change(&mut a, |s| s.show_finished = !s.show_finished);
        a.settings_page_event(PageEvent::Save);
        assert_eq!(a.settings.speed_limit_kb, 321, "the Speed Limiter's");
        assert_eq!(
            a.settings.torrent_keep_sharing, !before.torrent_keep_sharing,
            "Torrents'"
        );
        assert_eq!(a.settings.show_finished, !before.show_finished, "Options'");
        let p = a.settings_page.as_ref().expect("the page stays");
        assert!(!p.dirty(), "fresh drafts");
        assert_eq!(p.page(), crate::options::SPEED_PAGE);
        // Untouched drafts: a speed set elsewhere meanwhile isn't put back by Save.
        a.settings.speed_limit_kb = 777;
        change(&mut a, |s| s.show_finished = !s.show_finished);
        a.settings_page_event(PageEvent::Save);
        assert_eq!(a.settings.speed_limit_kb, 777);
    }
}

/// Upstream #1563: the files box ("Also move the files to the Recycle Bin") is never
/// remembered, and nothing leaves the disk without the question: a list that remembered the box
/// ticked, with the question turned off, deleted finished files with every Delete All Completed.
#[cfg(test)]
mod delete_tests {
    use super::*;
    use std::path::Path;

    /// An App over `items` with the settings an older list saved: the box remembered ticked,
    /// the question on or off.
    fn app_with_saved_tick(items: Vec<Item>, confirm: bool) -> std::mem::ManuallyDrop<App> {
        let rt = Box::leak(Box::new(
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap(),
        ));
        let settings: Settings = serde_json::from_value(serde_json::json!({
            "confirm_delete": confirm,
            "delete_files_too": true,
        }))
        .unwrap();
        let loaded = store::Loaded {
            next_id: 100,
            items,
            settings,
            queues: Vec::new(),
        };
        let (_, commands) = std::sync::mpsc::channel();
        // Never dropped: an App saves its list as it goes.
        std::mem::ManuallyDrop::new(App::assemble(
            &egui::Context::default(),
            rt.handle().clone(),
            commands,
            loaded,
            crate::Start::Shown,
        ))
    }

    /// Two finished downloads and a stopped one, each with its file on the disk.
    fn three(dir: &Path) -> (Vec<Item>, [PathBuf; 3]) {
        let paths = ["a.bin", "b.bin", "c.bin"].map(|n| dir.join(n));
        let items = paths
            .iter()
            .zip([Status::Complete, Status::Complete, Status::Stopped])
            .enumerate()
            .map(|(n, (dest, status))| {
                std::fs::write(dest, b"finished").unwrap();
                let name = dest.file_name().unwrap().to_string_lossy().into_owned();
                let url = url::Url::parse(&format!("http://127.0.0.1:9/{name}")).unwrap();
                let mut i = Item::new(n as u64 + 1, url, dest.clone(), Category::General);
                i.status = status;
                i
            })
            .collect();
        (items, paths)
    }

    fn ids(app: &App) -> Vec<u64> {
        app.items.iter().map(|i| i.id).collect()
    }

    fn asked(app: &App) -> &dialogs::ConfirmDelete {
        app.confirm_delete.as_ref().expect("the question is shown")
    }

    #[test]
    fn without_the_question_deleting_only_takes_rows_off_the_list() {
        let dir = tempfile::tempdir().unwrap();
        let (items, files) = three(dir.path());
        let mut app = app_with_saved_tick(items, false);
        let ctx = egui::Context::default();
        app.run(Cmd::DeleteCompleted, None, &ctx);
        assert!(app.confirm_delete.is_none(), "not asked");
        assert_eq!(ids(&app), [3], "the finished rows went");
        app.run(Cmd::Remove, Some(3), &ctx);
        assert!(app.confirm_delete.is_none());
        assert!(app.items.is_empty());
        assert!(app.deleter.finish(Duration::from_secs(10)));
        for f in &files {
            assert!(f.exists(), "{} kept", f.display());
        }
    }

    #[test]
    fn the_box_starts_unticked_and_a_tick_is_not_remembered() {
        let dir = tempfile::tempdir().unwrap();
        let (items, files) = three(dir.path());
        let mut app = app_with_saved_tick(items, true);
        let ctx = egui::Context::default();
        app.run(Cmd::DeleteCompleted, None, &ctx);
        let ask = asked(&app);
        assert!(!ask.files, "Delete completed starts unticked");
        assert_eq!((ask.ids.clone(), ask.finished), (vec![1, 2], 2));
        // Yes with the box ticked this time: those files go.
        let chosen = app.confirm_delete.take().unwrap().ids;
        app.confirmed_delete(&chosen, true, false);
        assert!(app.deleter.finish(Duration::from_secs(10)));
        assert!(!files[0].exists() && !files[1].exists());
        // The next Delete starts unticked again.
        app.run(Cmd::Remove, Some(3), &ctx);
        assert!(!asked(&app).files, "the tick was not remembered");
        app.confirm_delete = None;
        assert!(files[2].exists());
    }

    #[test]
    fn remove_with_files_asks_even_without_the_question() {
        let dir = tempfile::tempdir().unwrap();
        let (items, files) = three(dir.path());
        let mut app = app_with_saved_tick(items, false);
        let ctx = egui::Context::default();
        app.selection.apply(crate::selection::Pick::All, &[1, 2, 3]);
        app.run(Cmd::RemoveWithFiles, None, &ctx);
        let ask = asked(&app);
        assert!(ask.files, "Shift+Delete ticks it, this once");
        assert_eq!(ask.ids, [1, 2, 3]);
        assert_eq!(ask.finished, 2, "the window counts the finished files");
        assert_eq!(app.items.len(), 3, "nothing gone before Yes");
        app.confirm_delete = None; // No
        // Its tick is not remembered either: a plain Delete after it asks nothing and keeps
        // the file.
        app.selection.set(1);
        app.run(Cmd::Remove, None, &ctx);
        assert!(app.confirm_delete.is_none());
        assert_eq!(ids(&app), [2, 3]);
        assert!(app.deleter.finish(Duration::from_secs(10)));
        assert!(files.iter().all(|f| f.exists()));
    }

    /// Plan 12a (E3): Delete leaves a running download in the list and says so: counted under
    /// the question, or in the status strip for a few seconds when the question is off.
    #[test]
    fn delete_says_how_many_running_downloads_it_kept() {
        let dir = tempfile::tempdir().unwrap();
        let (items, _) = three(dir.path());
        let mut app = app_with_saved_tick(items, true);
        let ctx = egui::Context::default();
        app.start(3, Show::None);
        assert!(app.items[2].live.is_some(), "running");
        app.selection.apply(crate::selection::Pick::All, &[1, 2, 3]);
        app.run(Cmd::Remove, None, &ctx);
        let ask = asked(&app);
        assert_eq!((ask.ids.clone(), ask.kept), (vec![1, 2], 1));
        app.confirm_delete = None; // No
        app.settings.confirm_delete = false;
        app.run(Cmd::Remove, None, &ctx);
        assert!(app.confirm_delete.is_none(), "not asked");
        assert_eq!(ids(&app), [3], "the running one stays");
        assert!(app.notice.is_none(), "no window to close");
        let now = Instant::now();
        let (text, left) = strip_note_now(&app.strip_note, now).expect("in the status strip");
        assert!(text.starts_with("1 running download is kept"), "{text}");
        assert!(left <= STRIP_NOTE, "{left:?}");
        // Gone once its time is up.
        assert!(strip_note_now(&app.strip_note, now + STRIP_NOTE).is_none());
        assert!(strip_note_now(&None, now).is_none());
    }

    /// Plan 12a: a finished torrent's files are deleted by its engine, never moved to the
    /// Recycle Bin (DA1t), so the question doesn't count them as finished files that move.
    #[test]
    fn a_finished_torrent_is_not_counted_as_a_file_that_moves() {
        let dir = tempfile::tempdir().unwrap();
        let (mut items, _) = three(dir.path());
        items[0].torrent = Some(
            serde_json::from_value(serde_json::json!({
                "hash": "0123456789abcdef0123456789abcdef01234567",
                "folder": "a",
            }))
            .unwrap(),
        );
        let mut app = app_with_saved_tick(items, true);
        let ctx = egui::Context::default();
        app.selection.set(1);
        app.run(Cmd::RemoveWithFiles, None, &ctx);
        let ask = asked(&app);
        assert_eq!((ask.ids.clone(), ask.finished), (vec![1], 0));
        assert_eq!(ask.torrents, 1, "said in red: its engine deletes its files");
    }
}

#[cfg(test)]
mod done_files_tests {
    use super::*;

    fn entry(path: &str, size: u64, padding: bool) -> mdm_torrent::FileEntry {
        mdm_torrent::FileEntry {
            path: PathBuf::from(path),
            size,
            padding,
        }
    }

    /// Plan 13a: a finished torrent's files: padding left out with the chosen
    /// indexes still the torrent's, deselected files left out, a torrent of one file a file.
    #[test]
    fn a_torrents_files_for_its_details() {
        let dest = PathBuf::from(r"C:\Demo\Album");
        // Padding between two real files: index 2 is still the second real file.
        let list = [
            entry("a.mp4", 700, false),
            entry(".pad/1", 12, true),
            entry("b.jpg", 3, false),
        ];
        assert_eq!(
            folder_files(&list, None, &dest),
            Some(vec![(dest.join("a.mp4"), 700), (dest.join("b.jpg"), 3)])
        );
        assert_eq!(
            folder_files(&list, Some(&[2]), &dest),
            Some(vec![(dest.join("b.jpg"), 3)]),
            "only one chosen: still a folder, that file selected in it"
        );
        let (main, act) = dialogs::done_targets(&dest, Some(&[(dest.join("b.jpg"), 3)]));
        assert_eq!(main, Some(dest.join("b.jpg")));
        assert_eq!(act, dialogs::FolderAct::Select(dest.join("b.jpg")));
        // A deselected file is left out.
        let three = [
            entry("1.flac", 30, false),
            entry("2.flac", 30, false),
            entry("3.flac", 30, false),
        ];
        assert_eq!(
            folder_files(&three, Some(&[0, 2]), &dest),
            Some(vec![(dest.join("1.flac"), 30), (dest.join("3.flac"), 30)])
        );
        // One real file and padding: the place is the file.
        let one = [entry("only.iso", 5, false), entry(".pad/0", 1, true)];
        assert_eq!(folder_files(&one, None, &dest), None);
    }

    /// Audit 13a r1: a debrid torrent of one file has it in the download folder itself: a file,
    /// not a folder of unknown files; its own folder (several files) is one.
    #[test]
    fn a_debrid_downloads_one_file_is_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("only.iso");
        std::fs::write(&file, b"x").unwrap();
        let url = url::Url::parse("https://example.com/only.iso").unwrap();
        let mut i = Item::new(1, url, file.clone(), Category::Programs);
        i.remote = Some(model::RemoteSpec {
            account: 1,
            transfer: None,
            folder: dir.path().to_owned(),
        });
        assert!(i.owns_folder());
        assert_eq!(done_files(&i)(), None);
        let own = dir.path().join("Pack");
        std::fs::create_dir(&own).unwrap();
        i.dest = own.clone();
        assert_eq!(done_files(&i)(), Some(Vec::new()));
        // Its files are walked (plan 13 audit): subfolders too, with their sizes.
        std::fs::create_dir(own.join("CD2")).unwrap();
        std::fs::write(own.join("a.bin"), b"abc").unwrap();
        std::fs::write(own.join("CD2").join("b.bin"), b"x").unwrap();
        let mut found = done_files(&i)().unwrap();
        found.sort();
        assert_eq!(
            found,
            vec![(own.join("CD2").join("b.bin"), 1), (own.join("a.bin"), 3)]
        );
    }
}

/// Plan 14a's rules for the rows on an `App`: the dock's subject, the selection, the row menus,
/// the bar's commands. Where the keys or the pointer decide, through the window's own frames.
/// The runtime is never driven: nothing goes out.
#[cfg(test)]
mod row_rules_tests {
    use super::start_disk_tests::app_with;
    use super::*;
    use crate::selection::Pick;
    use egui::{Event, Key, Modifiers, PointerButton};

    const HASH: &str = "0123456789abcdef0123456789abcdef01234567";

    fn item(id: u64, name: &str, status: Status) -> Item {
        let url = url::Url::parse(&format!("http://127.0.0.1:9/{name}")).unwrap();
        // A folder that isn't there: a finished row's look finds nothing, and writes nothing.
        let dest = std::env::temp_dir()
            .join("grabbit-row-rules-none")
            .join(name);
        let mut i = Item::new(id, url, dest, Category::General);
        i.status = status;
        i
    }

    fn torrent(id: u64, name: &str, status: Status) -> Item {
        let mut i = item(id, name, status);
        i.torrent = Some(
            serde_json::from_value(serde_json::json!({ "hash": HASH, "folder": name })).unwrap(),
        );
        i
    }

    /// A download that failed with `why`.
    fn failed(id: u64, name: &str, why: mdm_engine::Error) -> Item {
        let mut i = item(id, name, Status::Error);
        i.snap = Some(mdm_engine::Snapshot {
            state: mdm_engine::download::State::Failed,
            url: i.url.clone(),
            file: None,
            size: None,
            downloaded: 0,
            resumable: None,
            segments: Vec::new(),
            connections: Vec::new(),
            error: None,
            failure: Some(why),
            events: Vec::new(),
            server: None,
            finishing: None,
        });
        i
    }

    /// The main window, a frame at a time, on a clock of its own (no click is a double one).
    struct Win {
        a: std::mem::ManuallyDrop<App>,
        ctx: egui::Context,
        now: f64,
        width: f32,
        height: f32,
        /// Grabbit's window is in front.
        front: bool,
    }

    impl Win {
        fn new(items: Vec<Item>) -> Win {
            let mut a = app_with(items);
            // Name, ascending: the rows as their ids.
            a.settings.list_sort = ListSort {
                col: SortCol::Name,
                ascending: true,
            };
            let ctx = egui::Context::default();
            a.ui_ctx = ctx.clone();
            let mut w = Win {
                a,
                ctx,
                now: 0.0,
                width: 1240.0,
                height: 700.0,
                front: true,
            };
            w.frame(vec![], Modifiers::NONE);
            w
        }

        fn frame(&mut self, events: Vec<Event>, modifiers: Modifiers) {
            self.now += 0.02;
            let held = std::iter::once(Event::ModifiersChanged(modifiers));
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    Pos2::ZERO,
                    egui::vec2(self.width, self.height),
                )),
                focused: self.front,
                time: Some(self.now),
                events: held.chain(events).collect(),
                ..Default::default()
            };
            let a = &mut self.a;
            let mut out = self.ctx.run_ui(input, |ui| a.paint(ui));
            out.textures_delta.clear();
        }

        fn key(&mut self, key: Key, modifiers: Modifiers) {
            self.frame(
                vec![Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers,
                }],
                modifiers,
            );
            self.frame(vec![], Modifiers::NONE);
        }

        fn click(&mut self, at: Pos2, button: PointerButton, modifiers: Modifiers) {
            self.now += 2.0;
            let press = |pressed| Event::PointerButton {
                pos: at,
                button,
                pressed,
                modifiers,
            };
            self.frame(vec![Event::PointerMoved(at)], modifiers);
            self.frame(vec![press(true)], modifiers);
            self.frame(vec![press(false)], modifiers);
            self.frame(vec![], Modifiers::NONE);
        }

        /// A place in the middle of row `id` as the list shows it, away from its commands.
        fn row(&mut self, id: u64) -> Pos2 {
            let k = self.a.shown_ids().iter().position(|x| *x == id).unwrap();
            let rc = self.a.list.row_rect(k).expect("in view");
            pos2(rc.left() + 60.0, rc.center().y)
        }

        /// Each scene's frames draw: as `/show list:<name>`, then another name ends it.
        fn scene(&mut self, name: &str) {
            let ctx = self.ctx.clone();
            self.a.show_named(&format!("list:{name}"), &ctx);
            for _ in 0..3 {
                self.frame(vec![], Modifiers::NONE);
            }
        }

        fn click_row(&mut self, id: u64, button: PointerButton, modifiers: Modifiers) {
            let at = self.row(id);
            self.click(at, button, modifiers);
        }
    }

    fn three() -> Vec<Item> {
        vec![
            item(1, "a.zip", Status::Stopped),
            item(2, "b.zip", Status::Stopped),
            item(3, "c.zip", Status::Stopped),
        ]
    }

    /// `/show list:<scene>` (plan 14b): every scene draws with its own rows, writes nothing of
    /// its view or type into the saved settings, and leaves the user's list as it was.
    #[test]
    fn the_scenes_draw_and_leave_the_users_list_alone() {
        let mut w = Win::new(three());
        w.a.settings.saved_view = View::Active;
        w.a.selection.set(2);
        w.key(Key::ArrowDown, Modifiers::SHIFT);
        assert_eq!(w.a.selection.focus(), Some(3));
        let before = (w.a.shown_ids(), w.a.settings.clone());
        let queues: Vec<_> = w.a.queues.iter().map(|q| q.items.clone()).collect();
        for name in [
            "main",
            "many",
            "torrents",
            "empty",
            "nomatch",
            "narrow",
            "options",
            "menu",
            "confirm",
            "nothing",
            "onlyfinished",
        ] {
            w.scene(name);
            let shown = w.a.shown_ids();
            let none = matches!(name, "empty" | "nomatch" | "nothing" | "onlyfinished");
            assert_eq!(shown.is_empty(), none, "{name}");
            assert!(shown.iter().all(|id| *id > 3), "{name}: made up");
            assert_eq!(w.a.items.len(), 3, "{name}: never the app's own");
            let saved = w.a.settings_to_save();
            assert_eq!(saved.saved_view, View::Active, "{name}");
            assert_eq!(saved.type_filter, TypeFilter::All, "{name}");
            assert!(saved.show_finished, "{name}");
            let picked = w.a.selection.ids().len();
            let want = match name {
                "main" => 3,
                "torrents" => 2,
                "menu" | "confirm" => 1,
                _ => 0,
            };
            assert_eq!(picked, want, "{name}");
            assert_eq!(w.a.display.is_some(), name == "options", "{name}");
            assert_eq!(w.a.confirm_stop.is_some(), name == "confirm", "{name}");
            let menu = matches!(w.a.popup, Some((Popup::Item(Some(_)), MenuAt::Row(_), _)));
            assert_eq!(menu, name == "menu", "{name}");
            // Its commands reach neither its rows nor the user's.
            let ctx = w.ctx.clone();
            w.a.popup = None;
            w.a.run(Cmd::SelectAll, None, &ctx);
            for cmd in [
                Cmd::AddToQueue(0),
                Cmd::StopAll,
                Cmd::DeleteCompleted,
                Cmd::Remove,
            ] {
                w.a.run(cmd, None, &ctx);
            }
            w.a.run(Cmd::Density(views::Density::Compact), None, &ctx);
            assert_eq!(w.a.settings_to_save().row_density, before.1.row_density);
            let now: Vec<_> = w.a.queues.iter().map(|q| q.items.clone()).collect();
            assert_eq!((now, w.a.items.len()), (queues.clone(), 3), "{name}");
        }
        let ctx = w.ctx.clone();
        w.a.show_named("downloads", &ctx);
        assert!(w.a.scene.is_none() && w.a.find.text.is_empty());
        assert_eq!(w.a.selection.ids(), [2, 3]);
        assert_eq!(w.a.selection.focus(), Some(3), "the focus too");
        assert_eq!((w.a.shown_ids(), w.a.settings.clone()), before);
    }

    /// Stop's question at its Stop: Escape and a press elsewhere keep the download going, Tab
    /// stays in it, and it goes once nothing it asks about runs.
    #[test]
    fn stops_question_floats_at_the_stop_and_escape_keeps_it_going() {
        let mut w = Win::new(three());
        w.scene("confirm");
        let ends = w.a.confirm_stop.as_ref().unwrap().at.ends.expect("drawn");
        let focused = |w: &Win| w.ctx.memory(|m| m.focused());
        assert_eq!(focused(&w), Some(ends.0), "Keep downloading has the keys");
        w.key(Key::Tab, Modifiers::NONE);
        assert_eq!(focused(&w), Some(ends.1), "Stop anyway");
        w.key(Key::Tab, Modifiers::NONE);
        assert_eq!(focused(&w), Some(ends.0), "round");
        w.key(Key::Escape, Modifiers::NONE);
        assert!(w.a.confirm_stop.is_none());
        assert_eq!(focused(&w), None);
        assert_eq!(w.a.selection.ids().len(), 1, "Escape was the question's");
        // Arrows go between its two answers and no further, from its first frame on.
        w.scene("confirm");
        let ends = w.a.confirm_stop.as_ref().unwrap().at.ends.expect("drawn");
        for (key, to) in [
            (Key::ArrowUp, ends.0),
            (Key::ArrowRight, ends.1),
            (Key::ArrowDown, ends.1),
            (Key::ArrowLeft, ends.0),
        ] {
            for _ in 0..2 {
                w.key(key, Modifiers::NONE);
            }
            w.frame(vec![], Modifiers::NONE);
            assert_eq!(focused(&w), Some(to), "{key:?}");
        }
        // Opened from the selection bar, Escape gives the bar its keys back; a press on a view
        // tab, the tabs theirs.
        for press in [false, true] {
            w.scene("main");
            w.a.list_stop = crate::panes::Stop::Bar;
            w.a.list.set_keys(false);
            let id = crate::listscene::CANT_RESUME;
            let asks = w.a.scene.as_ref().unwrap().id(id).unwrap();
            w.a.confirm_stop = Some(w.a.stop_ask(vec![asks], Vec::new(), true));
            w.frame(vec![], Modifiers::NONE);
            w.frame(vec![], Modifiers::NONE);
            let stop = if press {
                // Active, over the heads over the first row.
                let top = w.a.list.row_rect(0).expect("drawn").top();
                let tab = pos2(108.0, top - 60.0);
                w.click(tab, PointerButton::Primary, Modifiers::NONE);
                crate::panes::Stop::Header
            } else {
                w.key(Key::Escape, Modifiers::NONE);
                crate::panes::Stop::Bar
            };
            w.frame(vec![], Modifiers::NONE);
            assert!(w.a.confirm_stop.is_none());
            assert_eq!((w.a.list_stop, w.a.list.has_keys()), (stop, false));
            assert_eq!(w.a.settings.saved_view == View::Active, press);
        }
        // For a selection of several it is at the bar's Stop, though one row alone is asked about.
        w.scene("main");
        let asks =
            w.a.scene
                .as_ref()
                .unwrap()
                .id(crate::listscene::CANT_RESUME)
                .unwrap();
        w.a.confirm_stop = Some(w.a.stop_ask(vec![asks], Vec::new(), true));
        w.frame(vec![], Modifiers::NONE);
        w.frame(vec![], Modifiers::NONE);
        let q = w.a.confirm_stop.as_ref().unwrap().at.rc.expect("drawn");
        let stop =
            w.a.bar_places
                .iter()
                .find(|(c, _)| *c == Cmd::Stop)
                .unwrap()
                .1;
        assert!(
            q.bottom() <= stop.top() && stop.top() - q.bottom() < 10.0,
            "{q:?} {stop:?}"
        );
        // A press elsewhere is Keep downloading too.
        w.scene("confirm");
        w.click(pos2(300.0, 660.0), PointerButton::Primary, Modifiers::NONE);
        assert!(w.a.confirm_stop.is_none());
        // None of them runs any more: there is nothing to ask.
        w.scene("confirm");
        w.a.confirm_stop.as_mut().unwrap().ask = vec![1];
        w.frame(vec![], Modifiers::NONE);
        assert!(w.a.confirm_stop.is_none());
    }

    /// A screen reader's click has no press that closes the question: what it opens does, as
    /// Keep downloading.
    #[test]
    fn what_opens_closes_stops_question() {
        let mut w = Win::new(three());
        w.ctx.enable_accesskit();
        let click = |w: &mut Win, name: &str| {
            let click = Event::AccessKitActionRequest(egui::accesskit::ActionRequest {
                action: egui::accesskit::Action::Click,
                target_tree: egui::accesskit::TreeId::ROOT,
                target_node: egui::Id::unique(name).accesskit_id(),
                data: None,
            });
            w.frame(vec![click], Modifiers::NONE);
            w.frame(vec![], Modifiers::NONE);
        };
        for name in ["list-display", "list-type", "find-funnel"] {
            w.scene("confirm");
            assert!(w.a.confirm_stop.is_some());
            click(&mut w, name);
            assert_eq!(w.a.find_bar.open, name == "find-funnel");
            assert!(w.a.confirm_stop.is_none(), "{name}");
            assert_eq!(w.a.display.is_some(), name == "list-display");
            assert_eq!(w.a.popup.is_some(), name == "list-type");
        }
        // Display options and the search's dropdown, in both orders.
        for (name, other) in [
            ("list-display", "find-funnel"),
            ("find-funnel", "list-display"),
        ] {
            w.a.close_popovers();
            click(&mut w, name);
            click(&mut w, other);
            let open = (w.a.display.is_some(), w.a.find_bar.open);
            assert_eq!(open, (other == "list-display", other == "find-funnel"));
        }
        w.scene("confirm");
        w.a.open_menu = Some(0);
        w.frame(vec![], Modifiers::NONE);
        assert!(w.a.confirm_stop.is_none(), "the menu bar");
    }

    /// The download asked about ends before the answer: the ones that were to stop whatever the
    /// answer still do.
    #[test]
    fn a_question_that_goes_away_still_stops_the_others() {
        let dir = std::env::temp_dir().join("grabbit-stop-the-others");
        let mut items = three();
        items[1].dest = dir.join("b.zip");
        let mut w = Win::new(items);
        w.a.start(2, Show::None);
        assert!(w.a.item(2).unwrap().live.is_some());
        w.a.confirm_stop = Some(w.a.stop_ask(vec![1], vec![2], true));
        w.frame(vec![], Modifiers::NONE);
        assert!(w.a.confirm_stop.is_none());
        assert!(w.a.stopped_by_hand.contains(&2));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The narrow scene shown twice: the window's size that comes back is the user's, not the
    /// first one's.
    #[test]
    fn the_narrow_scene_twice_keeps_the_users_size() {
        let mut w = Win::new(three());
        w.scene("narrow");
        let users = Some(egui::vec2(1000.0, 600.0));
        w.a.scene.as_mut().unwrap().kept.size = users;
        w.scene("narrow");
        assert_eq!(w.a.scene.as_ref().unwrap().kept.size, users);
        // Maximized: the size under that, then maximized again.
        let ctx = w.ctx.clone();
        w.a.show_named("downloads", &ctx);
        w.a.maximized = Some(true);
        w.a.settings.window = Some([10, 10, 900, 500]);
        w.scene("narrow");
        let kept = &w.a.scene.as_ref().unwrap().kept;
        assert_eq!(
            (kept.size, kept.maximized),
            (Some(egui::vec2(900.0, 500.0)), true)
        );
        w.a.show_named("downloads", &ctx);
        assert!(
            w.a.layout_from > ctx.cumulative_pass_nr(),
            "not saved on its way back"
        );
    }

    /// Display options: Enter on its stop opens it, its choices apply at once and keep it open,
    /// Escape closes it and its button has the keys again; opening a menu closes it.
    #[test]
    fn display_options_open_from_the_keyboard_and_close_with_escape() {
        let mut w = Win::new(three());
        w.a.list_stop = crate::panes::Stop::Display;
        w.a.list.set_keys(false);
        w.key(Key::Enter, Modifiers::NONE);
        let first = w.a.display.expect("open").ends.expect("drawn").0;
        assert_eq!(w.ctx.memory(|m| m.focused()), Some(first));
        assert_eq!(w.a.settings.row_density, views::Density::Comfortable);
        w.key(Key::Tab, Modifiers::NONE);
        w.key(Key::Space, Modifiers::NONE);
        assert_eq!(w.a.settings.row_density, views::Density::Compact);
        assert!(w.a.display.is_some());
        // An arrow goes to the next control, and never out to the paste field over it.
        let keys = |w: &Win| w.ctx.memory(|m| m.focused());
        for _ in 0..3 {
            w.key(Key::ArrowUp, Modifiers::NONE);
        }
        assert_eq!(keys(&w), Some(first));
        let last = w.a.display.unwrap().ends.unwrap().1;
        for _ in 0..9 {
            w.key(Key::ArrowDown, Modifiers::NONE);
        }
        assert_eq!(keys(&w), Some(last));
        // Keys of the list and the window wait.
        w.a.selection.set(1);
        w.key(Key::A, Modifiers::COMMAND);
        assert_eq!(w.a.selection.ids(), [1]);
        w.key(Key::Escape, Modifiers::NONE);
        assert!(w.a.display.is_none());
        assert_eq!(w.a.list_stop, crate::panes::Stop::Display);
        assert_eq!(w.ctx.memory(|m| m.focused()), None);
        assert_eq!(w.a.selection.ids(), [1], "Escape was the popover's");
        // The same after the mouse: a press in it isn't the list's, which has the keys only once
        // it is pressed itself.
        w.key(Key::Enter, Modifiers::NONE);
        let rc = w.a.display.expect("open").rc.expect("drawn");
        w.click(rc.center(), PointerButton::Primary, Modifiers::NONE);
        assert!(w.a.display.is_some());
        w.key(Key::Escape, Modifiers::NONE);
        assert_eq!(w.a.list_stop, crate::panes::Stop::Display, "after a click");
        w.key(Key::Enter, Modifiers::NONE);
        assert!(w.a.display.is_some(), "its button has the keys");
        w.click_row(2, PointerButton::Primary, Modifiers::NONE);
        assert!(w.a.display.is_none());
        assert_eq!(w.a.list_stop, crate::panes::Stop::List, "a row was pressed");
        w.a.list_stop = crate::panes::Stop::Display;
        w.a.list.set_keys(false);
        w.key(Key::Enter, Modifiers::NONE);
        assert!(w.a.display.is_some());
        w.a.open_popup_at(Popup::Type, MenuAt::Point(Pos2::ZERO));
        assert!(w.a.display.is_none());
        // Options' page over the list: it closes, and the menus have their keys.
        w.a.popup = None;
        w.a.display = Some(Default::default());
        let ctx = w.ctx.clone();
        w.a.run(Cmd::Options, None, &ctx);
        w.frame(vec![], Modifiers::NONE);
        assert!(w.a.display.is_none() && !w.a.floating());
    }

    /// Display options' own button closes its popover, also where the window's width moved it
    /// since it opened, and in a scene that opened it.
    #[test]
    fn display_options_button_closes_it_wherever_it_is() {
        let mut w = Win::new(three());
        let press = |w: &mut Win| {
            let at = w.a.display_at.center();
            w.click(at, PointerButton::Primary, Modifiers::NONE);
            w.frame(vec![], Modifiers::NONE);
        };
        press(&mut w);
        assert!(w.a.display.is_some());
        let before = w.a.display_at;
        w.width = 1000.0;
        w.frame(vec![], Modifiers::NONE);
        assert!(!w.a.display_at.intersects(before), "it moved");
        press(&mut w);
        assert!(w.a.display.is_none());
        w.scene("options");
        assert!(w.a.display.is_some());
        press(&mut w);
        assert!(w.a.display.is_none());
    }

    /// A press on the floating selection bar is the bar's: no row under it is picked, and no
    /// selection box starts.
    #[test]
    fn the_selection_bar_keeps_its_presses_from_the_rows() {
        let mut w = Win::new(
            (1..=40)
                .map(|i| item(i, &format!("{i:02}.zip"), Status::Stopped))
                .collect(),
        );
        w.a.selection.set_all(&[1, 2]);
        w.frame(vec![], Modifiers::NONE);
        w.frame(vec![], Modifiers::NONE);
        let (_, stop) = w.a.bar_places[0];
        let gap = pos2(stop.left() - 20.0, stop.center().y);
        w.click(gap, PointerButton::Primary, Modifiers::NONE);
        assert_eq!(w.a.selection.ids(), [1, 2]);
        // Nor does a drag on it start a selection box, over blank space or not.
        for rows in [40, 3] {
            w.a.items.truncate(rows);
            w.frame(vec![], Modifiers::NONE);
            w.frame(vec![], Modifiers::NONE);
            let button = |pos, pressed| Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            let to = gap + egui::vec2(0.0, -40.0);
            w.now += 2.0;
            w.frame(vec![Event::PointerMoved(gap)], Modifiers::NONE);
            w.frame(vec![button(gap, true)], Modifiers::NONE);
            w.frame(vec![Event::PointerMoved(to)], Modifiers::NONE);
            w.frame(vec![Event::PointerMoved(to)], Modifiers::NONE);
            assert_eq!(w.a.selection.ids(), [1, 2], "{rows} rows, dragging");
            w.frame(vec![button(to, false)], Modifiers::NONE);
            assert_eq!(w.a.selection.ids(), [1, 2], "{rows} rows");
        }
    }

    /// Shift+Down from the last row in view: the bar that comes up doesn't cover the new one.
    #[test]
    fn the_bar_comes_up_clear_of_the_row_with_the_keys() {
        let mut w = Win::new(
            (1..=40)
                .map(|i| item(i, &format!("{i:02}.zip"), Status::Stopped))
                .collect(),
        );
        w.a.list.scroll_to = Some(20);
        w.frame(vec![], Modifiers::NONE);
        w.a.selection.set(21);
        w.a.list.set_keys(true);
        w.key(Key::ArrowDown, Modifiers::SHIFT);
        assert_eq!(w.a.selection.ids(), [21, 22]);
        w.frame(vec![], Modifiers::NONE);
        let (_, stop) = w.a.bar_places[0];
        let row = w.a.list.row_rect(21).expect("in view");
        assert!(row.bottom() < stop.top(), "{row:?} above {stop:?}");
    }

    /// A selection box over the last rows keeps them while it is dragged, the bar up or not; let
    /// go, the list scrolls the last one clear of the bar.
    #[test]
    fn a_selection_box_over_the_last_rows_is_steady() {
        // As many rows as leave the last one under the bar's place, blank space below it.
        let w = Win::new(three());
        let (bottom, first) = (w.a.list.body_bottom(), w.a.list.row_rect(0).unwrap());
        let n = ((bottom - 20.0 - first.top()) / first.height()).floor() as u64;
        let mut w = Win::new(
            (1..=n)
                .map(|i| item(i, &format!("{i:02}.zip"), Status::Stopped))
                .collect(),
        );
        let rc = |w: &Win, k: u64| w.a.list.row_rect(k as usize).expect("in view");
        let last = rc(&w, n - 1);
        let from = pos2(600.0, last.bottom() + 8.0);
        let to = pos2(600.0, last.top() - 10.0);
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        w.now += 2.0;
        w.frame(vec![Event::PointerMoved(from)], Modifiers::NONE);
        w.frame(vec![button(from, true)], Modifiers::NONE);
        w.frame(vec![Event::PointerMoved(to)], Modifiers::NONE);
        for k in 0..8 {
            let to = to + egui::vec2((k % 2) as f32, 0.0);
            w.frame(vec![Event::PointerMoved(to)], Modifiers::NONE);
            assert!(w.a.list.boxing());
            assert_eq!(w.a.selection.ids(), [n - 1, n], "move {k}");
            assert_eq!(w.a.list.scroll, 0.0, "move {k}");
        }
        w.frame(vec![button(to, false)], Modifiers::NONE);
        for _ in 0..3 {
            w.frame(vec![], Modifiers::NONE);
            assert_eq!(w.a.selection.ids(), [n - 1, n], "let go");
        }
        let (_, stop) = w.a.bar_places[0];
        assert!(rc(&w, n - 1).bottom() < stop.top());
    }

    /// A right-click at the list's very end that ends the selection bar keeps its menu, and the
    /// clicks after it are on the rows they were made on; the bar's room goes as the list
    /// scrolls away.
    #[test]
    fn a_menu_at_the_end_of_the_list_stays_open() {
        let mut w = Win::new(
            (1..=40)
                .map(|i| item(i, &format!("{i:02}.zip"), Status::Stopped))
                .collect(),
        );
        w.a.selection.set_all(&[1, 2]);
        w.frame(vec![], Modifiers::NONE);
        w.a.list.scroll_to = Some(39);
        w.frame(vec![], Modifiers::NONE);
        w.a.list.scroll = 1e6;
        w.frame(vec![], Modifiers::NONE);
        let end = w.a.list.scroll;
        w.click_row(38, PointerButton::Secondary, Modifiers::NONE);
        for _ in 0..3 {
            w.frame(vec![], Modifiers::NONE);
        }
        assert_eq!(w.a.selection.ids(), [38]);
        assert!(w.a.popup.is_some());
        assert_eq!(w.a.list.scroll, end);
        // The press that closes the menu is the list's too: on the row it was made on.
        let at = w.row(40);
        // Each click opens the dock, which isn't what this is about.
        w.click(at, PointerButton::Primary, Modifiers::NONE);
        assert_eq!(w.a.selection.ids(), [40]);
        w.a.close_dock();
        w.click(at, PointerButton::Primary, Modifiers::NONE);
        w.a.close_dock();
        assert_eq!((w.a.selection.ids(), w.a.list.scroll), (&[40][..], end));
        // The bar comes up again while its room is still there: clear of the row all the same.
        w.click_row(39, PointerButton::Primary, Modifiers::NONE);
        w.a.close_dock();
        w.a.list.scroll = end - 38.0;
        w.frame(vec![], Modifiers::NONE);
        w.click_row(40, PointerButton::Primary, Modifiers::COMMAND);
        w.frame(vec![], Modifiers::NONE);
        assert_eq!(w.a.selection.ids(), [39, 40]);
        let (_, stop) = w.a.bar_places[0];
        let row = w.a.list.row_rect(39).expect("in view");
        assert!(row.bottom() < stop.top(), "{row:?} above {stop:?}");
        w.click_row(39, PointerButton::Primary, Modifiers::NONE);
        w.a.close_dock();
        // Scrolled up and to the end again: the end is the last row's.
        w.a.list.scroll = end - 200.0;
        w.frame(vec![], Modifiers::NONE);
        w.frame(vec![], Modifiers::NONE);
        w.a.list.scroll = 1e6;
        w.frame(vec![], Modifiers::NONE);
        w.frame(vec![], Modifiers::NONE);
        let last = w.a.list.row_rect(39).expect("in view");
        assert_eq!(w.a.list.body_bottom() - last.bottom(), list::END_ROOM);
    }

    /// The list scrolls its last row above the selection bar.
    #[test]
    fn the_last_row_has_room_above_the_selection_bar() {
        let mut w = Win::new(
            (1..=40)
                .map(|i| item(i, &format!("{i:02}.zip"), Status::Stopped))
                .collect(),
        );
        w.a.selection.set_all(&[1, 2]);
        w.frame(vec![], Modifiers::NONE);
        w.frame(vec![], Modifiers::NONE);
        let (_, stop) = w.a.bar_places[0];
        w.a.list.scroll_to = Some(39);
        w.frame(vec![], Modifiers::NONE);
        let last = w.a.list.row_rect(39).expect("in view");
        assert!(last.bottom() < stop.top(), "{last:?} above {stop:?}");
    }

    /// The row menu's greyed Delete says why, and Enter is shown at what Enter does.
    #[test]
    fn a_row_menus_hints() {
        let mut w = Win::new(three());
        w.scene("many");
        let id = |w: &Win, name: &str| w.a.scene.as_ref().unwrap().id(name).unwrap();
        let running = id(&w, "linux-desktop.iso");
        let facts = w.a.popup_facts(Popup::Item(Some(running)));
        assert!(facts.name.contains("linux-desktop.iso"), "{}", facts.name);
        assert_eq!(facts.hint(&Cmd::Remove), Some("Stop it first"));
        assert_eq!(facts.hint_is(&Cmd::Remove), chrome::HintIs::Reason);
        assert_eq!(facts.hint_is(&Cmd::Properties), chrome::HintIs::Key);
        // A radio item's may be a key too (Interface size's 100 %).
        assert_eq!(facts.hint_is(&Cmd::InterfaceSize(100)), chrome::HintIs::Key);
        let all = Cmd::SetType(TypeFilter::All);
        assert_eq!(facts.hint_is(&all), chrome::HintIs::Count);
        let stopped = id(&w, "project-archive.zip");
        let facts = w.a.popup_facts(Popup::Item(Some(stopped)));
        assert_eq!(facts.hint(&Cmd::Remove), Some("Delete"));
        let other = id(&w, "nature-sounds");
        w.a.selection.set_all(&[running, other]);
        let facts = w.a.popup_facts(Popup::Item(Some(running)));
        assert_eq!(facts.name, "Actions for 2 downloads");
        assert_eq!(facts.hint(&Cmd::RemoveWithFiles), Some("Stop them first"));
        // The Type menu's counts are in the hints.
        let facts = w.a.popup_facts(Popup::Type);
        assert_eq!(facts.hint(&Cmd::SetType(TypeFilter::Torrent)), Some("4"));
        // A finished file that is gone: Enter opens its folder.
        let done = id(&w, "annual-report.pdf");
        let gone = views::MainFile::Gone(Default::default());
        w.a.main_files.insert(done, gone);
        let facts = w.a.popup_facts(Popup::Item(Some(done)));
        assert_eq!(facts.hint(&Cmd::OpenFolder), Some("Enter"));
        assert_eq!(facts.hint(&Cmd::Open), None);
    }

    /// The dock shows the row last opened by a plain click, or by an arrow while it is open.
    /// Ctrl and Shift gestures, Ctrl+A and a row's menu leave it where it is (also when
    /// Ctrl+click deselects its row), and the keys don't open it. Escape closes it, then clears
    /// the selection.
    #[test]
    fn the_docks_subject_under_each_gesture() {
        let mut w = Win::new(three());
        let (none, ctrl, shift) = (Modifiers::NONE, Modifiers::COMMAND, Modifiers::SHIFT);
        let (left, right) = (PointerButton::Primary, PointerButton::Secondary);
        // Closed: a right-click, Ctrl+click and the arrows select, and open nothing.
        w.click_row(2, right, none);
        assert_eq!((w.a.selection.ids(), w.a.dock), (&[2][..], None));
        assert!(matches!(w.a.popup, Some((Popup::Item(Some(2)), ..))));
        w.a.popup = None;
        w.click_row(1, left, ctrl);
        assert_eq!((w.a.selection.ids(), w.a.dock), (&[1, 2][..], None));
        w.key(Key::ArrowDown, none);
        assert_eq!((w.a.selection.ids(), w.a.dock), (&[2][..], None));
        // A plain click opens it; each of the others leaves it there.
        w.click_row(1, left, none);
        assert_eq!((w.a.selection.ids(), w.a.dock), (&[1][..], Some(1)));
        w.click_row(2, left, ctrl);
        assert_eq!((w.a.selection.ids(), w.a.dock), (&[1, 2][..], Some(1)));
        w.click_row(1, left, ctrl);
        assert_eq!((w.a.selection.ids(), w.a.dock), (&[2][..], Some(1)));
        w.click_row(3, left, shift);
        assert_eq!(w.a.dock, Some(1), "Shift+click");
        w.key(Key::ArrowUp, shift);
        assert_eq!(w.a.dock, Some(1), "Shift+arrow");
        w.key(Key::A, ctrl);
        assert_eq!(w.a.selection.ids(), &[1, 2, 3]);
        assert_eq!(w.a.dock, Some(1), "Ctrl+A");
        w.key(Key::Space, ctrl);
        assert_eq!(w.a.dock, Some(1), "Ctrl+Space");
        w.click_row(1, left, none);
        w.click_row(3, right, none);
        assert_eq!((w.a.selection.ids(), w.a.dock), (&[3][..], Some(1)));
        w.a.popup = None;
        // Open, the plain keys move it.
        for (key, want) in [(Key::Home, 1), (Key::ArrowDown, 2), (Key::End, 3)] {
            w.key(key, none);
            assert_eq!(w.a.dock, Some(want), "{key:?}");
        }
        // Escape closes the dock, then clears the selection.
        w.key(Key::Escape, none);
        assert_eq!((w.a.selection.ids(), w.a.dock), (&[3][..], None));
        w.key(Key::Escape, none);
        assert!(w.a.selection.ids().is_empty());
    }

    /// The dock drawn on `id` after a click, past the time of a double-click.
    fn docked(w: &mut Win, id: u64) {
        w.click_row(id, PointerButton::Primary, Modifiers::NONE);
        // Past the double-click's wait, then past its rise.
        for _ in 0..2 {
            w.now += 1.0;
            w.frame(vec![], Modifiers::NONE);
            w.frame(vec![], Modifiers::NONE);
        }
        assert!(w.a.dock == Some(id) && w.a.dock_now.at.is_some());
    }

    /// A screen reader's click on the dock's button named `name` (`Resume a.zip`).
    fn press(w: &mut Win, name: &str) {
        w.ctx.enable_accesskit();
        w.frame(vec![], Modifiers::NONE);
        let node = node(w, name);
        let click = Event::AccessKitActionRequest(egui::accesskit::ActionRequest {
            action: egui::accesskit::Action::Click,
            target_tree: egui::accesskit::TreeId::ROOT,
            target_node: node.unwrap_or_else(|| panic!("no {name}")),
            data: None,
        });
        w.frame(vec![click], Modifiers::NONE);
        w.frame(vec![], Modifiers::NONE);
    }

    /// The node named `name` in the next frame.
    fn node(w: &mut Win, name: &str) -> Option<egui::accesskit::NodeId> {
        nodes(w)
            .into_iter()
            .find(|(_, n)| {
                // Not the box named as the check box before it.
                n.role() != egui::accesskit::Role::TextInput
                    && n.label()
                        .is_some_and(|l| craft_i18n::strip_isolates(l) == name)
            })
            .map(|(id, _)| id)
    }

    /// Everything the next frame tells a screen reader.
    fn nodes(w: &mut Win) -> Vec<(egui::accesskit::NodeId, egui::accesskit::Node)> {
        w.now += 0.02;
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                Pos2::ZERO,
                egui::vec2(w.width, w.height),
            )),
            time: Some(w.now),
            ..Default::default()
        };
        let a = &mut w.a;
        let mut out = w.ctx.run_ui(input, |ui| a.paint(ui));
        out.textures_delta.clear();
        out.platform_output.accesskit_update.expect("a tree").nodes
    }

    /// Plan 14c: the dock opens at the pane's bottom, at most 62 % of it, once a click can't
    /// become a double-click: a double-click on the last row is that row's both times.
    #[test]
    fn the_dock_waits_for_a_double_click_and_leaves_the_list_its_room() {
        let many = (1..=40).map(|i| item(i, &format!("{i:02}.zip"), Status::Stopped));
        let mut w = Win::new(many.collect());
        let low =
            w.a.shown_ids()
                .into_iter()
                .rfind(|id| {
                    w.a.list
                        .row_rect(*id as usize - 1)
                        .is_some_and(|r| r.bottom() < 650.0)
                })
                .unwrap();
        let at = w.row(low);
        w.click(at, PointerButton::Primary, Modifiers::NONE);
        assert_eq!(w.a.dock, Some(low));
        assert!(w.a.dock_now.at.is_none(), "not drawn yet");
        assert_eq!(w.row(low), at, "its row hasn't moved");
        w.now += 1.0;
        w.frame(vec![], Modifiers::NONE);
        w.frame(vec![], Modifiers::NONE);
        let dock = w.a.dock_now.at.expect("drawn");
        let top = w.a.list.row_rect(low as usize - 1).expect("still in view");
        assert!(top.bottom() <= dock.top(), "its row is over the dock");
        let pane = 700.0 - dock.top();
        assert!(pane < 700.0 * 0.62, "{pane}");
        // Another row while it is open: at once.
        w.click_row(low - 1, PointerButton::Primary, Modifiers::NONE);
        assert!(w.a.dock == Some(low - 1) && w.a.dock_now.at.is_some());
    }

    /// Enter on an unfinished download opens its dock with the keys on its command, and no
    /// window; Escape closes the dock and gives the list its keys, then clears the selection.
    #[test]
    fn enter_opens_the_dock_on_its_command() {
        let mut w = Win::new(three());
        w.a.selection.set(2);
        w.a.list.set_keys(true);
        w.key(Key::Enter, Modifiers::NONE);
        w.frame(vec![], Modifiers::NONE);
        assert_eq!(w.a.dock, Some(2));
        let focused = |w: &Win| w.ctx.memory(|m| m.focused());
        let primary = focused(&w).expect("the dock's command");
        assert!(w.a.dock_now.ids.contains(&primary));
        assert!(w.a.list_stop == crate::panes::Stop::Dock && !w.a.list.has_keys());
        assert!(w.a.items[1].live.is_none(), "Enter was the list's");
        w.key(Key::Escape, Modifiers::NONE);
        assert!(w.a.dock.is_none() && focused(&w).is_none());
        assert!(w.a.list.has_keys() && w.a.selection.ids() == [2]);
        w.key(Key::Escape, Modifiers::NONE);
        assert!(w.a.selection.ids().is_empty());
    }

    /// The dock closed gives the keys back to its row, also after a Ctrl+click on another; the
    /// selection stays.
    #[test]
    fn closing_the_dock_returns_to_its_row() {
        use crate::panes::Stop;
        let others = [Stop::Sort, Stop::Bar, Stop::Header].map(|stop| (false, Some(stop)));
        for (cross, keys) in [(false, None), (true, None)].into_iter().chain(others) {
            let mut w = Win::new(three());
            docked(&mut w, 1);
            w.click_row(3, PointerButton::Primary, Modifiers::COMMAND);
            assert_eq!((w.a.dock, w.a.selection.ids()), (Some(1), &[1, 3][..]));
            // Another part of the window has the keys.
            if let Some(stop) = keys {
                w.a.list_stop = stop;
                w.a.list.set_keys(false);
                w.frame(vec![], Modifiers::NONE);
                assert!(!w.a.list.has_keys());
            }
            if cross {
                press(&mut w, "Close details");
            } else {
                w.key(Key::Escape, Modifiers::NONE);
            }
            assert_eq!((w.a.dock, w.a.selection.ids()), (None, &[1, 3][..]));
            w.key(Key::ArrowDown, Modifiers::NONE);
            assert_eq!(w.a.selection.ids(), [2], "the row after the dock's");
        }
    }

    /// A screen reader's request on the list's row `row`.
    fn ask(action: egui::accesskit::Action, row: usize) -> Event {
        Event::AccessKitActionRequest(egui::accesskit::ActionRequest {
            action,
            target_tree: egui::accesskit::TreeId::ROOT,
            target_node: egui::Id::unique(("download-row", row)).accesskit_id(),
            data: None,
        })
    }

    /// The same by a screen reader while the paste field has the keys, which its Click and
    /// Collapse don't move.
    #[test]
    fn closing_the_dock_takes_the_keys_from_a_text_field() {
        for collapse in [false, true] {
            let mut w = Win::new(three());
            w.a.settings.show_paste_bar = true;
            w.ctx.enable_accesskit();
            docked(&mut w, 1);
            let field = crate::panes::paste_field_id();
            w.ctx.memory_mut(|m| m.request_focus(field));
            w.frame(vec![], Modifiers::NONE);
            w.frame(vec![], Modifiers::NONE);
            assert_eq!(w.ctx.memory(|m| m.focused()), Some(field));
            if collapse {
                let close = ask(egui::accesskit::Action::Collapse, 0);
                w.frame(vec![close], Modifiers::NONE);
            } else {
                press(&mut w, "Close details");
            }
            w.frame(vec![], Modifiers::NONE);
            assert!(w.a.dock.is_none() && w.ctx.memory(|m| m.focused()).is_none());
            w.key(Key::ArrowDown, Modifiers::NONE);
            assert_eq!(w.a.selection.ids(), [2]);
        }
    }

    /// The dock closed by a screen reader while its Stop asks: the answer gives the keys to the
    /// list, and the next dock doesn't take them.
    #[test]
    fn a_stop_question_outlives_its_dock() {
        let mut w = Win::new(three());
        w.ctx.enable_accesskit();
        w.a.start(1, Show::None);
        w.a.item(1).unwrap().resumable = Some(false);
        w.a.selection.set(1);
        w.a.list.set_keys(true);
        w.key(Key::Enter, Modifiers::NONE);
        w.frame(vec![], Modifiers::NONE);
        press(&mut w, "Stop a.zip");
        let asked = w.a.confirm_stop.as_ref().expect("asked");
        assert!(asked.from == crate::panes::Stop::Dock);
        let close = ask(egui::accesskit::Action::Collapse, 0);
        w.frame(vec![close], Modifiers::NONE);
        assert!(w.a.dock.is_none() && w.a.confirm_stop.is_some());
        w.key(Key::Escape, Modifiers::NONE);
        w.frame(vec![], Modifiers::NONE);
        assert!(w.a.confirm_stop.is_none() && w.a.items[0].live.is_some());
        assert!(w.a.list.has_keys() && w.a.dock_now.focus.is_none());
        w.key(Key::ArrowDown, Modifiers::NONE);
        assert_eq!(w.a.selection.ids(), [2]);
    }

    /// A screen reader's click on a row opens its dock, as a pointer's.
    #[test]
    fn a_screen_readers_click_opens_the_dock() {
        let mut w = Win::new(three());
        w.ctx.enable_accesskit();
        w.frame(vec![], Modifiers::NONE);
        use egui::accesskit::Action;
        w.frame(vec![ask(Action::Click, 1)], Modifiers::NONE);
        w.frame(vec![], Modifiers::NONE);
        assert_eq!((w.a.dock, w.a.selection.ids()), (Some(2), &[2][..]));
        assert!(w.a.dock_now.at.is_some());
        // Its row, and no other, says so, and which region it is.
        let nodes = nodes(&mut w);
        let row = |k: usize| {
            let id = egui::Id::unique(("download-row", k)).accesskit_id();
            &nodes.iter().find(|(at, _)| *at == id).expect("a row").1
        };
        let region = progress::dock::region_id().accesskit_id();
        assert!(nodes.iter().any(|(at, _)| *at == region));
        assert_eq!(row(1).is_expanded(), Some(true));
        assert_eq!(row(1).controls(), [region]);
        assert_eq!(row(0).is_expanded(), Some(false));
        assert!(row(0).controls().is_empty());
        assert!(row(1).supports_action(Action::Collapse));
        assert!(row(0).supports_action(Action::Expand));
        // Expanding another moves the dock to it; collapsing closes it.
        w.frame(vec![ask(Action::Expand, 0)], Modifiers::NONE);
        w.frame(vec![], Modifiers::NONE);
        assert_eq!((w.a.dock, w.a.selection.ids()), (Some(1), &[1][..]));
        w.frame(vec![ask(Action::Collapse, 1)], Modifiers::NONE);
        assert_eq!(w.a.dock, Some(1), "not its row");
        w.frame(vec![ask(Action::Collapse, 0)], Modifiers::NONE);
        assert_eq!((w.a.dock, w.a.selection.ids()), (None, &[1][..]));
    }

    /// Enter held on a row opens its dock, and doesn't press the command there, whose place the
    /// next one takes.
    #[test]
    fn enter_held_only_opens_the_dock() {
        for status in [Status::Stopped, Status::Downloading] {
            let mut w = Win::new(vec![item(1, "a.zip", status)]);
            w.a.selection.set(1);
            w.a.list.set_keys(true);
            w.key(Key::Enter, Modifiers::NONE);
            let ctx = w.ctx.clone();
            assert!(w.a.in_dock(&ctx));
            // egui tells a repeat by the key not let go since.
            let enter = |pressed| Event::Key {
                key: Key::Enter,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: Modifiers::NONE,
            };
            for _ in 0..4 {
                w.frame(vec![enter(true)], Modifiers::NONE);
            }
            assert!(w.a.shows.is_empty() && w.a.items[0].status == status);
            // Pressed anew, it is the command's.
            if status == Status::Stopped {
                w.frame(vec![enter(false)], Modifiers::NONE);
                w.frame(vec![enter(true)], Modifiers::NONE);
                w.frame(vec![], Modifiers::NONE);
                assert_eq!(w.a.shows.len(), 1);
            }
        }
    }

    /// F6 goes list, dock, title bar, toolbar; Tab walks the dock's controls and leaves it at
    /// its end, Shift+Tab at its start, and comes back in at the end it left.
    #[test]
    fn the_keys_go_through_the_dock() {
        use crate::panes::Stop;
        let (none, shift) = (Modifiers::NONE, Modifiers::SHIFT);
        let mut w = Win::new(three());
        docked(&mut w, 1);
        w.a.list.set_keys(true);
        let focused = |w: &Win| w.ctx.memory(|m| m.focused());
        w.key(Key::F6, none);
        let ids = w.a.dock_now.ids.clone();
        assert!(ids.len() > 4, "{}", ids.len());
        assert_eq!(focused(&w), ids.first().copied());
        w.key(Key::F6, none);
        assert_eq!((w.a.list_stop, focused(&w)), (Stop::Title, None));
        w.key(Key::F6, shift);
        assert_eq!(focused(&w), ids.first().copied());
        for id in &ids[1..] {
            w.key(Key::Tab, none);
            assert_eq!(focused(&w), Some(*id));
        }
        w.key(Key::Tab, none);
        assert_eq!(focused(&w), Some(crate::panes::paste_field_id()));
        w.key(Key::Tab, shift);
        assert_eq!(focused(&w), ids.last().copied());
        for id in ids.iter().rev().skip(1) {
            w.key(Key::Tab, shift);
            assert_eq!(focused(&w), Some(*id));
        }
        w.key(Key::Tab, shift);
        assert_eq!((w.a.list_stop, focused(&w)), (Stop::List, None));
    }

    /// The dock's command acts on its download, not on the whole selection; its row has no
    /// hover command of the same.
    #[test]
    fn the_docks_command_is_for_its_download() {
        let mut w = Win::new(three());
        w.a.queues = queues(&[1, 2]);
        w.a.start(1, Show::None);
        w.a.start(2, Show::None);
        w.a.selection.apply(Pick::All, &[1, 2]);
        w.a.open_dock(1);
        w.frame(vec![], Modifiers::NONE);
        press(&mut w, "Stop a.zip");
        assert!(w.a.stopped_by_hand.contains(&1), "its Stop");
        assert!(!w.a.stopped_by_hand.contains(&2));
        assert!(!w.a.one_row, "used up");
        let stop = crate::i18n::t("Stop");
        let has = |w: &Win, k: usize| {
            let it = &w.a.items[k];
            let row = w.a.row(it, w.a.state(it), 0);
            row.commands.iter().any(|c| c.label == stop)
        };
        assert!(has(&w, 1) && !has(&w, 0));
    }

    /// Stop in the dock on a download its server can't resume asks there.
    #[test]
    fn the_docks_stop_asks_when_it_cant_resume() {
        let mut w = Win::new(three());
        w.a.start(1, Show::None);
        w.a.item(1).unwrap().resumable = Some(false);
        w.a.open_dock(1);
        press(&mut w, "Stop a.zip");
        w.frame(vec![], Modifiers::NONE);
        let at =
            w.a.confirm_stop
                .as_ref()
                .expect("asked")
                .at
                .rc
                .expect("drawn");
        let stop = w.a.dock_now.primary.expect("drawn");
        assert!(
            (at.bottom() - stop.top()).abs() < 12.0 || (at.top() - stop.bottom()).abs() < 12.0,
            "{at:?} at {stop:?}"
        );
        assert!(w.a.stopped_by_hand.is_empty(), "before the answer");
    }

    /// When done is the app's, by download: it stays as the dock moves, and is used up as its
    /// download finishes; not chosen, it follows Options' setting.
    #[test]
    fn when_done_is_kept_by_download() {
        let ctx = egui::Context::default();
        let mut w = Win::new(vec![
            item(1, "a.zip", Status::Complete),
            item(2, "b.zip", Status::Complete),
            item(3, "c.zip", Status::Stopped),
        ]);
        w.a.settings.notify_complete = true;
        w.a.open_dock(3);
        let choose = |choice, force| progress::Action::WhenDone { choice, force };
        w.a.progress_action(1, choose(1, false), &ctx);
        w.a.progress_action(3, choose(4, true), &ctx);
        w.a.open_dock(1);
        w.a.open_dock(3);
        let when = |w: &Win, id| {
            let mut p = Progress::new(id);
            w.a.feed(&mut p, 0);
            p.when
        };
        assert_eq!(when(&w, 3), (4, true));
        assert_eq!(when(&w, 1), (1, false));
        assert_eq!(when(&w, 2), (0, false), "Options'");
        w.a.settings.notify_complete = false;
        assert_eq!(when(&w, 2), (1, false), "follows it");
        assert_eq!(when(&w, 3), (4, true), "the hand's choice stays");
        w.a.settings.notify_complete = true;
        w.a.close_finished(1, None);
        assert!(w.a.turn_off.is_none(), "Do nothing");
        assert!(!w.a.when_done.contains_key(&1), "used up");
        w.a.close_finished(2, None);
        assert!(w.a.turn_off.is_none(), "none chosen");
        w.a.item(3).unwrap().status = Status::Complete;
        w.a.close_finished(3, None);
        assert!(w.a.turn_off.is_some(), "Sleep");
        assert_eq!(w.a.dock, Some(3), "the dock stays");
    }

    /// The Escape that cancels a drag out of the dock is the drag's: the dock and the selection
    /// stay; the next one closes the dock, and the one after clears the selection.
    #[test]
    fn escape_during_a_drag_out_is_the_drags() {
        let mut a = app_with(three());
        a.selection.set(1);
        a.open_dock(1);
        a.escaped(true);
        assert_eq!((a.selection.ids(), a.dock), (&[1][..], Some(1)));
        a.escaped(false);
        assert_eq!((a.selection.ids(), a.dock), (&[1][..], None));
        a.escaped(true);
        assert_eq!(a.selection.ids(), [1]);
        a.escaped(false);
        assert!(a.selection.ids().is_empty());
    }

    /// The dock has one `Progress`, its subject's.
    #[test]
    fn the_dock_has_its_subjects_progress() {
        let mut w = Win::new(three());
        docked(&mut w, 1);
        let of = |w: &Win| w.a.dock_view.as_ref().map(|p| p.id);
        assert_eq!(of(&w), Some(1));
        docked(&mut w, 2);
        assert_eq!(of(&w), Some(2));
        w.a.close_dock();
        assert_eq!(of(&w), None);
    }

    /// Resume over several selected rows keeps the selection and the dock;
    /// a new download started is selected, its dock open.
    #[test]
    fn a_resume_keeps_the_selection_and_a_new_start_takes_it() {
        let ctx = egui::Context::default();
        let mut w = Win::new(three());
        w.a.open_dock(3);
        w.a.selection.set_all(&[1, 2]);
        w.a.run(Cmd::Resume, None, &ctx);
        assert!(w.a.items[..2].iter().all(|i| i.live.is_some()));
        assert_eq!((w.a.selection.ids(), w.a.dock), (&[1, 2][..], Some(3)));
        let url = |n: u32| {
            format!("https://files.example.com/{n}.zip")
                .parse()
                .unwrap()
        };
        w.a.add_many(vec![url(1), url(2)], None, "", true, false);
        assert_eq!(w.a.dock, Some(3), "several start quietly");
        w.a.add_many(vec![url(3)], None, "", true, false);
        let new = w.a.items.last().unwrap().id;
        assert_eq!((w.a.selection.ids(), w.a.dock), (&[new][..], Some(new)));
    }

    /// A double-click on a download whose dock is taller than the one open: neither the rows nor
    /// the dock move between its two clicks, so the second is on the same row.
    #[test]
    fn the_dock_keeps_its_height_between_the_clicks_of_a_double_click() {
        let of = |i: u64| match i {
            1 => Status::Complete,
            _ => Status::Stopped,
        };
        let many = (1..=40).map(|i| item(i, &format!("{i:02}.zip"), of(i)));
        let mut w = Win::new(many.collect());
        w.a.list.scroll = 1e6;
        w.frame(vec![], Modifiers::NONE);
        w.frame(vec![], Modifiers::NONE);
        docked(&mut w, 1);
        let short = w.a.dock_now.at.unwrap();
        // The finished one is the last row: the one over it, the list scrolled to its end.
        let low = 40;
        assert!(w.row(low).y < short.top());
        let at = w.row(low);
        w.click(at, PointerButton::Primary, Modifiers::NONE);
        assert_eq!(w.a.dock, Some(low), "at once");
        assert_eq!((w.a.dock_now.at, w.row(low)), (Some(short), at));
        w.now += 1.0;
        w.frame(vec![], Modifiers::NONE);
        w.frame(vec![], Modifiers::NONE);
        let tall = w.a.dock_now.at.unwrap();
        assert!(tall.height() > short.height() + 50.0, "{tall:?} {short:?}");
        assert!(w.row(low).y < tall.top(), "its row clear of it");
    }

    /// A finished file moved or renamed: Open has its new place at once, and a look begun at the
    /// old one is dropped.
    #[test]
    fn open_follows_a_moved_file() {
        let dir = tempfile::tempdir().unwrap();
        let (old, new) = (dir.path().join("a.zip"), dir.path().join("b.zip"));
        std::fs::write(&new, b"x").unwrap();
        let mut i = item(1, "a.zip", Status::Complete);
        i.dest = old.clone();
        let mut a = app_with(vec![i]);
        a.opens.insert(1, dialogs::Opens::of(&old, None));
        let gone = views::MainFile::Gone("gone".into());
        let late = std::sync::Arc::new(std::sync::Mutex::new(Some((
            gone,
            dialogs::Opens::of(&old, None),
        ))));
        a.main_looks.push((1, old, late));
        let (tx, rx) = std::sync::mpsc::channel();
        tx.send(Ok(())).unwrap();
        a.moving.push((1, new.clone(), rx));
        a.poll_moves();
        assert_eq!(a.opens[&1].main.as_ref(), Some(&new), "before the look");
        for _ in 0..200 {
            a.poll_main_files();
            if a.main_looks.is_empty() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(matches!(a.main_files.get(&1), Some(views::MainFile::Main)));
        assert_eq!(a.opens[&1].main.as_ref(), Some(&new));
    }

    /// Options' page over the list: a download shown from outside closes it when nothing in it
    /// is unsaved; else the page stays and the status strip says where the download is.
    #[test]
    fn a_download_shown_leaves_options_unless_unsaved() {
        for dirty in [false, true] {
            let mut w = Win::new(three());
            let ctx = w.ctx.clone();
            w.a.show_named("options:downloads", &ctx);
            if dirty {
                let p = w.a.settings_page.as_mut().unwrap();
                let mut draft = p.options.result();
                draft.show_finished = !draft.show_finished;
                p.options.set_draft(draft);
            }
            w.a.reveal(2);
            w.frame(vec![], Modifiers::NONE);
            assert_eq!(w.a.settings_page.is_some(), dirty);
            assert_eq!(w.a.strip_note.is_some(), dirty);
            assert_eq!(w.a.dock, Some(2));
        }
    }

    /// A download that finished behind Download File Info is selected in the list when its answer
    /// comes, its dock open, with the main window shown or not.
    #[test]
    fn an_early_finish_is_shown_in_the_list() {
        let ctx = egui::Context::default();
        for hidden in [false, true] {
            let mut a = app_with(vec![item(1, "a.zip", Status::Complete)]);
            a.hidden = hidden;
            let url = a.items[0].url.clone();
            a.open_file_info(
                dialogs::NewUrl { url, login: None },
                Default::default(),
                &ctx,
            );
            let fi = a.file_info.take().unwrap();
            a.item(1).unwrap().dest = fi.dest();
            a.adopt_early(&fi, 1, dialogs::Start::Now);
            assert_eq!((a.selection.ids(), a.dock), (&[1][..], Some(1)));
            assert!(a.shows.is_empty(), "not started again");
        }
    }

    /// What each kind added starts with: new for the user's own, none for an unattended one. The
    /// download limit is reached, so nothing runs (no helper program of this computer's).
    #[test]
    fn what_each_kind_added_starts_with() {
        let dir = std::env::temp_dir().join("grabbit-row-rules-none");
        let page = || url::Url::parse("http://127.0.0.1:9/page").unwrap();
        let started = |add: &dyn Fn(&mut App)| {
            let mut a = app_with(Vec::new());
            (a.settings.limits_on, a.quota.blocked) = (true, true);
            add(&mut a);
            assert!(a.items.len() == 1 && a.items[0].live.is_none());
            assert_eq!(a.shows.len(), 1);
            a.shows[0].1 == Show::New
        };
        let video = |a: &mut App| {
            a.add_video(
                crate::videodlg::VideoAdd {
                    page: page(),
                    selector: "b".into(),
                    dest: dir.join("v.mp4"),
                    category: Category::Video,
                    size: None,
                    start_now: true,
                    context: Default::default(),
                    subs: Default::default(),
                    remember: None,
                    preloaded: None,
                },
                false,
            );
        };
        let gallery = |a: &mut App| {
            a.add_gallery(crate::gallerydlg::GalleryAdd {
                page: page(),
                folder: dir.join("g"),
                name: "g".into(),
                limit: None,
                start_now: true,
            });
        };
        assert!(started(&video), "a video");
        assert!(started(&gallery), "a gallery");
        // A torrent, here through a debrid account; one of the app's own takes the same value.
        assert!(started(&|a| add_debrid(a, true, false)), "a torrent");
        assert!(!started(&|a| add_debrid(a, true, true)), "unattended");
        assert!(Show::added(true) == Show::None && Show::added(false) == Show::New);
    }

    /// The dock's command pressed with the pointer leaves the list its keys: the arrows go on.
    #[test]
    fn a_press_in_the_dock_leaves_the_list_its_keys() {
        let mut w = Win::new(three());
        docked(&mut w, 1);
        let at = w.a.dock_now.primary.unwrap().center();
        w.click(at, PointerButton::Primary, Modifiers::NONE);
        assert!(w.a.items[0].live.is_some(), "resumed");
        assert!(w.a.list.has_keys());
        // An empty part of it too.
        let dock = w.a.dock_now.at.unwrap();
        let empty = pos2(dock.center().x, dock.top() + 8.0);
        w.click(empty, PointerButton::Primary, Modifiers::NONE);
        w.key(Key::End, Modifiers::NONE);
        assert_eq!((w.a.selection.ids(), w.a.dock), (&[3][..], Some(3)));
    }

    /// Delete works from the dock's buttons, as from the list; a text box of it keeps the key.
    #[test]
    fn delete_works_from_the_docks_buttons() {
        let mut w = Win::new(three());
        w.a.selection.set(2);
        w.a.list.set_keys(true);
        w.key(Key::Enter, Modifiers::NONE);
        w.frame(vec![], Modifiers::NONE);
        let ctx = w.ctx.clone();
        assert!(w.a.in_dock(&ctx));
        w.key(Key::Delete, Modifiers::NONE);
        assert!(w.a.confirm_delete.is_some(), "asked");
        w.a.confirm_delete = None;
        let mut w = Win::new(three());
        docked(&mut w, 2);
        let text = limit_box(&mut w);
        let ctx = w.ctx.clone();
        ctx.memory_mut(|m| m.request_focus(text));
        w.frame(vec![], Modifiers::NONE);
        w.key(Key::Delete, Modifiers::NONE);
        assert!(w.a.confirm_delete.is_none(), "the box's");
    }

    /// The text box of the dock that `Limit to` turns on.
    fn limit_box(w: &mut Win) -> egui::Id {
        press(w, "Limit to");
        let ctx = w.ctx.clone();
        (w.a.dock_now.ids.iter().copied())
            .find(|id| egui::TextEdit::load_state(&ctx, *id).is_some())
            .expect("the limit's box")
    }

    /// A limit typed in the dock is set when its box is left, the dock scrolled meanwhile.
    #[test]
    fn a_limit_typed_in_the_dock_survives_its_scrolling() {
        let mut w = Win::new(three());
        (w.width, w.height) = (1080.0, 370.0);
        docked(&mut w, 1);
        let text = limit_box(&mut w);
        press(&mut w, "Remember for this file");
        let ctx = w.ctx.clone();
        ctx.memory_mut(|m| m.request_focus(text));
        w.frame(vec![], Modifiers::NONE);
        w.key(Key::End, Modifiers::NONE);
        w.frame(vec![Event::Text("77".into())], Modifiers::NONE);
        let top = ctx.read_response(text).unwrap().rect.top();
        let over = w.a.dock_now.at.unwrap().center() + egui::vec2(0.0, 30.0);
        let wheel = Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line,
            delta: egui::vec2(0.0, -1.0),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
            modifiers: Modifiers::NONE,
        };
        w.frame(vec![Event::PointerMoved(over), wheel], Modifiers::NONE);
        // Drawn there, then read there.
        w.frame(vec![], Modifiers::NONE);
        w.frame(vec![], Modifiers::NONE);
        assert!(
            ctx.read_response(text).unwrap().rect.top() < top,
            "scrolled"
        );
        assert!(ctx.memory(|m| m.has_focus(text)), "still its keys");
        w.key(Key::Tab, Modifiers::NONE);
        let limit = w.a.items[0].own_limit.expect("set");
        assert!((limit / 1024).to_string().ends_with("77"), "{limit}");
    }

    /// A limit typed in the dock is set by what takes its box away too: a click straight on
    /// another row, the dock closed, another download started from the browser behind it,
    /// Options opened from the tray.
    #[test]
    fn a_limit_typed_in_the_dock_is_set_when_the_dock_goes() {
        for (dock, go) in [
            (
                Some(2),
                (|w| w.click_row(2, PointerButton::Primary, Modifiers::NONE)) as fn(&mut Win),
            ),
            (None, |w| w.a.close_dock()),
            (Some(3), |w| {
                w.front = false;
                w.frame(vec![Event::WindowFocused(false)], Modifiers::NONE);
                w.frame(vec![], Modifiers::NONE);
                w.a.reveal(3);
            }),
            (Some(1), |w| {
                let ctx = w.ctx.clone();
                w.a.run(Cmd::Options, None, &ctx);
                w.frame(vec![], Modifiers::NONE);
            }),
        ] {
            a_typed_limit_is_set(dock, go);
        }
    }

    fn a_typed_limit_is_set(dock: Option<u64>, go: fn(&mut Win)) {
        let mut w = Win::new(three());
        docked(&mut w, 1);
        let text = limit_box(&mut w);
        press(&mut w, "Remember for this file");
        w.ctx.memory_mut(|m| m.request_focus(text));
        w.frame(vec![], Modifiers::NONE);
        w.key(Key::End, Modifiers::NONE);
        w.frame(vec![Event::Text("77".into())], Modifiers::NONE);
        assert_eq!(w.a.items[0].own_limit, Some(10 << 10), "not while typed");
        go(&mut w);
        assert_eq!(w.a.dock, dock);
        let limit = w.a.items[0].own_limit.expect("set");
        assert!((limit / 1024).to_string().ends_with("77"), "{limit}");
        assert!(w.a.items[1].own_limit.is_none());
    }

    /// When done's open list goes with its download's row: it isn't open for the next download.
    #[test]
    fn an_open_when_done_list_goes_with_its_download() {
        let mut w = Win::new(three());
        docked(&mut w, 1);
        let key = winui::combo_light_key("progress-when-done-1");
        let button = w.ctx.read_response(key.with("button")).expect("When done");
        let expanded = |w: &Win| w.ctx.data(|d| d.get_temp::<u64>(key).is_some());
        w.click(
            button.rect.center(),
            PointerButton::Primary,
            Modifiers::NONE,
        );
        assert!(expanded(&w), "open");
        // It finishes: no When done row; then it is started again.
        w.a.item(1).unwrap().status = Status::Complete;
        for _ in 0..3 {
            w.frame(vec![], Modifiers::NONE);
        }
        w.a.item(1).unwrap().status = Status::Stopped;
        for _ in 0..3 {
            w.frame(vec![], Modifiers::NONE);
        }
        assert!(!expanded(&w), "gone with its row");
    }

    /// The dock growing by itself (its download starts) leaves the list where the user scrolled
    /// it; with its row in sight, the row is kept clear of the dock.
    #[test]
    fn a_growing_dock_leaves_a_scrolled_list() {
        for away in [true, false] {
            let items = (1..=60).map(|k| item(k, &format!("{k:03}.zip"), Status::Queued));
            let mut w = Win::new(items.collect());
            docked(&mut w, 2);
            let small = w.a.dock_now.height;
            if away {
                w.a.list.scroll = 900.0;
                w.frame(vec![], Modifiers::NONE);
            }
            let before = w.a.list.scroll;
            assert_eq!(w.a.list.row_rect(1).is_none(), away);
            w.a.item(2).unwrap().status = Status::Downloading;
            for _ in 0..3 {
                w.frame(vec![], Modifiers::NONE);
            }
            assert!(w.a.dock_now.height > small, "grew");
            if away {
                assert_eq!(w.a.list.scroll, before);
            } else {
                let k = w.a.shown_ids().iter().position(|x| *x == 2).unwrap();
                let row = w.a.list.row_rect(k).expect("in sight");
                assert!(row.bottom() <= w.a.dock_now.at.unwrap().top() + 1.0);
            }
        }
    }

    /// Ctrl+V works from the dock's buttons too: the paste bar takes the text and the keys.
    #[test]
    fn ctrl_v_works_from_the_docks_buttons() {
        let mut w = Win::new(three());
        w.a.settings.show_paste_bar = true;
        w.a.selection.set(2);
        w.a.list.set_keys(true);
        w.key(Key::Enter, Modifiers::NONE);
        w.frame(vec![], Modifiers::NONE);
        let ctx = w.ctx.clone();
        assert!(w.a.in_dock(&ctx));
        let link = "https://a.example/c.zip";
        w.frame(vec![Event::Paste(link.into())], Modifiers::NONE);
        w.frame(vec![], Modifiers::NONE);
        w.frame(vec![], Modifiers::NONE);
        assert_eq!(w.a.paste.text, link);
        let focused = ctx.memory(|m| m.focused());
        assert_eq!(focused, Some(crate::panes::paste_field_id()));
    }

    /// The dock comes up once as it opens: not again for another row, nor in a picture's scene;
    /// what is pressed has its place from the first frame.
    #[test]
    fn the_dock_rises_once() {
        let mut w = Win::new(three());
        // Whatever this computer's Windows says.
        crate::theme::set_animations(&w.ctx, true);
        w.a.open_dock(1);
        w.frame(vec![], Modifiers::NONE);
        let first = w.a.dock_now.primary.unwrap();
        assert!(w.a.dock_now.opened.is_some());
        let place = w.a.dock_now.at.unwrap();
        let ids = w.a.dock_now.ids.clone();
        w.now += 1.0;
        w.frame(vec![], Modifiers::NONE);
        let there = w.a.dock_now.primary.unwrap();
        assert_eq!(w.a.dock_now.at, Some(place), "its place from the start");
        assert_eq!(ids, w.a.dock_now.ids, "its controls are the same ones");
        assert!(there.top() < first.top() && w.a.dock_now.opened.is_none());
        docked(&mut w, 2);
        w.a.open_dock(1);
        w.frame(vec![], Modifiers::NONE);
        assert!(w.a.dock_now.opened.is_none(), "already up");
        w.a.close_dock();
        w.frame(vec![], Modifiers::NONE);
        w.a.open_dock(1);
        w.frame(vec![], Modifiers::NONE);
        assert!(w.a.dock_now.opened.is_some(), "opened again");
        // Windows' animations off: there at once.
        w.a.close_dock();
        w.frame(vec![], Modifiers::NONE);
        crate::theme::set_animations(&w.ctx, false);
        w.a.open_dock(1);
        w.frame(vec![], Modifiers::NONE);
        assert!(w.a.dock_now.opened.is_none(), "no animations");
        w.a.close_dock();
        crate::theme::set_animations(&w.ctx, true);
        w.frame(vec![], Modifiers::NONE);
        let ctx = w.ctx.clone();
        w.a.show_named("dock:running", &ctx);
        w.frame(vec![], Modifiers::NONE);
        assert!(w.a.dock_now.opened.is_none(), "a picture has it there");
    }

    /// What the dock is to a screen reader (plan 14e): tabs in a tab list, a table with its heads,
    /// rows and cells, Info alone a group, its controls named for what they do.
    #[test]
    fn the_dock_reads_as_its_parts() {
        use egui::accesskit::Role;
        let mut w = Win::new(three());
        w.ctx.enable_accesskit();
        let ctx = w.ctx.clone();
        let has = |w: &mut Win, role: Role, name: &str| {
            nodes(w).iter().any(|(_, n)| {
                n.role() == role
                    && n.label().map(craft_i18n::strip_isolates).as_deref() == Some(name)
            })
        };
        let show = |w: &mut Win, name: &str| {
            w.a.show_named(name, &ctx);
            w.frame(vec![], Modifiers::NONE);
            w.frame(vec![], Modifiers::NONE);
        };
        show(&mut w, "dock:running:connections");
        for (role, name) in [
            (Role::TabList, "Details"),
            (Role::Tab, "Connections"),
            (Role::Table, "Connections"),
            (Role::ColumnHeader, "Received"),
            (Role::Cell, "1"),
            (Role::ProgressIndicator, "Progress"),
            (Role::Button, "Close details"),
        ] {
            assert!(has(&mut w, role, name), "{role:?} {name}");
        }
        show(&mut w, "dock:running");
        // What is painted beside the strip and in Info: the amount and speed, the time left, the note.
        let said: Vec<String> = (nodes(&mut w).iter())
            .filter(|(_, n)| n.role() == Role::Label)
            .filter_map(|(_, n)| n.label().or(n.value()).map(craft_i18n::strip_isolates))
            .collect();
        for text in [
            "2.28 of 6.00 GB, 2.900 MB/s",
            "21m left",
            "downloads.example.org",
            "unknown, about 80 ms (medium)",
            "Can resume",
            "Yes",
        ] {
            assert!(said.iter().any(|s| s == text), "{text}: {said:?}");
        }
        let all = nodes(&mut w);
        let named = |start: &str| {
            all.iter().any(|(_, n)| {
                n.label()
                    .is_some_and(|l| craft_i18n::strip_isolates(l).starts_with(start))
            })
        };
        assert!(named("Open folder: ") && named("Copy address") && named("When done: "));
        assert!(named("Limit in KB/s") && !named("Saved to"));
        show(&mut w, "dock:video");
        assert!(has(&mut w, Role::Group, "Info"));
        assert!(!has(&mut w, Role::TabList, "Details"));
    }

    /// A folder's or a file's own "&" is in its name for screen readers.
    #[test]
    fn names_keep_their_ampersands_for_screen_readers() {
        let mut items = three();
        items[0].file_name = "R&D.zip".into();
        items[0].dest = r"D:\R&D\R&D.zip".into();
        let mut w = Win::new(items);
        w.ctx.enable_accesskit();
        docked(&mut w, 1);
        let all = nodes(&mut w);
        let named = |name: &str| {
            all.iter()
                .any(|(_, n)| n.label().map(craft_i18n::strip_isolates).as_deref() == Some(name))
        };
        assert!(named(r"Open folder: D:\R&D") && named("Details for R&D.zip"));
    }

    /// Below 900 points the right part goes under the left one, and what is typed in it stays.
    #[test]
    fn the_dock_stacks_in_a_narrow_window_and_keeps_its_box() {
        let mut w = Win::new(three());
        (w.width, w.height) = (1000.0, 900.0);
        docked(&mut w, 1);
        let text = limit_box(&mut w);
        let ctx = w.ctx.clone();
        ctx.memory_mut(|m| m.request_focus(text));
        let wide = w.a.dock_now.height;
        let x = ctx.read_response(text).unwrap().rect.left();
        w.width = 800.0;
        for _ in 0..3 {
            w.frame(vec![], Modifiers::NONE);
        }
        let now = ctx.read_response(text).expect("the same box").rect.left();
        assert!(now < x - 200.0 && w.a.dock_now.height > wide, "{x} {now}");
        assert!(ctx.memory(|m| m.has_focus(text)), "still its keys");
    }

    /// What is said under the strip has its room from the first frame: the list over the dock
    /// doesn't jump as its download changes.
    #[test]
    fn the_dock_has_its_height_at_once() {
        for scene in ["dock:unknown-size", "dock:sharing", "dock:finishing"] {
            let mut w = Win::new(three());
            (w.width, w.height) = (800.0, 1400.0);
            let ctx = w.ctx.clone();
            w.a.show_named(scene, &ctx);
            w.frame(vec![], Modifiers::NONE);
            let first = w.a.dock_now.height;
            for _ in 0..3 {
                w.frame(vec![], Modifiers::NONE);
            }
            assert_eq!(w.a.dock_now.height, first, "{scene}");
        }
    }

    /// The dock's graph goes on while the dock is out of sight.
    #[test]
    fn the_docks_graph_goes_on_out_of_sight() {
        let mut i = item(1, "a.zip", Status::Downloading);
        i.size = Some(100);
        let mut a = app_with(vec![i]);
        a.dock = Some(1);
        a.dock_view = Some(Progress::new(1));
        for now in [0.0, 2.0, 4.0, 6.0] {
            a.sample_speed(now);
        }
        assert_eq!(a.dock_view.as_ref().unwrap().readings(), 7);
    }

    /// When done chosen for a download that finishes behind Download File Info: what it asks for
    /// is done once, at its first finish; one that asks for nothing is kept for the second, when
    /// it starts over under another name, and used up by an answer that keeps the file.
    #[test]
    fn an_early_finish_keeps_its_when_done() {
        let ctx = egui::Context::default();
        // Do nothing, then Sleep.
        for (choice, kept) in [(1, true), (4, false)] {
            let mut a = app_with(vec![item(1, "a.zip", Status::Complete)]);
            a.when_done.insert(1, (choice, false));
            a.close_finished(1, Some(1));
            assert_eq!(a.turn_off.is_some(), !kept);
            let url = a.items[0].url.clone();
            let new = dialogs::NewUrl { url, login: None };
            a.open_file_info(new, Default::default(), &ctx);
            let fi = a.file_info.take().unwrap();
            // Under another name it starts over.
            a.adopt_early(&fi, 1, dialogs::Start::Now);
            assert_eq!(a.when_done.remove(&1), kept.then_some((choice, false)));
            a.after_stop.clear();
            a.early_hand = Some((1, (choice, false)));
            a.item(1).unwrap().dest = fi.dest();
            a.adopt_early(&fi, 1, dialogs::Start::Now);
            assert!(a.when_done.is_empty() && a.early_hand.is_none());
        }
    }

    /// The arrow beside Open opens its menu, and closes it when clicked again.
    #[test]
    fn the_docks_open_menu_closes_from_its_arrow() {
        let mut w = Win::new(vec![item(1, "a.zip", Status::Complete)]);
        docked(&mut w, 1);
        w.a.main_looks.clear();
        w.a.main_files.insert(1, views::MainFile::Main);
        w.frame(vec![], Modifiers::NONE);
        let at = w.a.dock_now.primary.unwrap();
        let arrow = pos2(at.right() + 20.0, at.center().y);
        let open = |w: &Win| matches!(w.a.popup, Some((Popup::OpenFile(1), ..)));
        w.click(arrow, PointerButton::Primary, Modifiers::NONE);
        w.frame(vec![], Modifiers::NONE);
        assert!(open(&w));
        w.click(arrow, PointerButton::Primary, Modifiers::NONE);
        w.frame(vec![], Modifiers::NONE);
        assert!(!open(&w), "closed");
        w.click(arrow, PointerButton::Primary, Modifiers::NONE);
        assert!(open(&w), "and open again");
    }

    /// What every other caller of `start` asks it to show (plan 14c's Starts). The download
    /// limit is reached, so nothing runs.
    #[test]
    fn what_each_start_shows() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        let url = |n: &str| url::Url::parse(&format!("http://127.0.0.1:9/{n}")).unwrap();
        let info = |a: &mut App| {
            let asked = ipc::Command {
                name: Some("a.zip".into()),
                ..Default::default()
            };
            let login = None;
            a.open_file_info(
                dialogs::NewUrl {
                    url: url("a.zip"),
                    login,
                },
                asked,
                &ctx,
            );
            a.file_info.take().unwrap()
        };
        let cmd = |n: &str| ipc::Command {
            url: Some(url(n).to_string()),
            dir: Some(dir.path().display().to_string()),
            ..Default::default()
        };
        type Act<'a> = &'a dyn Fn(&mut App);
        let calls: [(&str, Show, Act); 14] = [
            ("Download File Info", Show::New, &|a| {
                let mut fi = info(a);
                a.add(&mut fi, dialogs::Start::Now);
            }),
            ("adopt_early", Show::New, &|a| {
                let fi = info(a);
                a.item(1).unwrap().dest = fi.dest();
                a.adopt_early(&fi, 1, dialogs::Start::Now);
            }),
            ("finish_stopped", Show::New, &|a| {
                let to = dir.path().join("other.zip");
                a.after_stop.push((1, Some((to, true))));
                a.finish_stopped();
            }),
            ("handle_command", Show::New, &|a| {
                a.settings.show_start_dialog = false;
                a.handle_command(cmd("b.zip"), &ctx);
            }),
            ("one link", Show::New, &|a| {
                a.add_many(vec![url("c.zip")], None, "", true, false);
            }),
            ("several links", Show::None, &|a| {
                a.add_many(vec![url("c.zip"), url("d.zip")], None, "", true, false);
            }),
            ("open_or_resume", Show::New, &|a| a.open_or_resume(1)),
            ("Cmd::Resume", Show::Resume, &|a| {
                a.run(Cmd::Resume, Some(1), &ctx)
            }),
            ("redownload", Show::Resume, &|a| a.redownload(1)),
            ("a queue", Show::None, &|a| {
                a.queues = queues(&[1]);
                a.item(1).unwrap().status = Status::Queued;
                a.start_queue(0);
            }),
            ("a paired device's add", Show::None, &|a| {
                a.remote_add(cmd("e.zip"));
            }),
            ("a paired device's start", Show::None, &|a| {
                assert!(a.act("start", &[1]).is_ok());
            }),
            ("a changed limit", Show::None, &|a| {
                a.limit_restarts.push(1);
                a.limit_restart_tick();
            }),
            ("the limit's room again", Show::None, &|a| {
                a.quota.held.push(1);
                a.settings.limits_on = false;
                a.check_limits(Instant::now());
            }),
        ];
        for (name, want, act) in calls {
            let mut i = item(1, "a.zip", Status::Stopped);
            i.dest = dir.path().join("a.zip");
            let mut a = app_with(vec![i]);
            a.downloads = dir.path().into();
            (a.settings.limits_on, a.quota.blocked) = (true, true);
            act(&mut a);
            assert!(!a.shows.is_empty(), "{name}: started");
            assert!(a.shows.iter().all(|s| s.1 == want), "{name}: {:?}", a.shows);
            a.hidden = true;
            assert_eq!(windows_drawn(&mut a), Vec::<String>::new(), "{name}");
        }
    }

    /// The list's choice for a duplicate that is finished: selected, its dock open.
    #[test]
    fn a_finished_duplicate_is_selected_in_the_list() {
        let mut w = Win::new(vec![
            item(1, "a.zip", Status::Complete),
            item(2, "b.zip", Status::Stopped),
        ]);
        w.a.open_or_resume(1);
        assert_eq!((w.a.selection.ids(), w.a.dock), (&[1][..], Some(1)));
    }

    /// The right part's tab stays as the dock moves, and a torrent's limits set what it sends.
    #[test]
    fn a_torrents_dock_keeps_its_tab_and_limits_what_it_sends() {
        let mut w = Win::new(vec![
            torrent(1, "a", Status::Stopped),
            item(2, "b.zip", Status::Stopped),
        ]);
        w.a.open_dock(1);
        press(&mut w, "Peers");
        assert_eq!(w.a.dock_now.tab, progress::dock::Tab::Peers);
        docked(&mut w, 2);
        assert_eq!(w.a.dock_now.tab, progress::dock::Tab::Peers, "kept");
        w.a.open_dock(1);
        press(&mut w, "Info");
        let limit = |w: &Win| w.a.items[0].torrent.as_ref().unwrap().upload_limit;
        assert_eq!(limit(&w), None);
        press(&mut w, "Up");
        assert_eq!(limit(&w), Some(50 * 1024));
        press(&mut w, "Up");
        assert_eq!(limit(&w), None);
    }

    /// A finished download whose folder is gone: Open folder looks again and says it on the
    /// dock's line; nothing else opens.
    #[test]
    fn open_folder_in_the_dock_says_a_gone_folder() {
        let ctx = egui::Context::default();
        let mut i = item(1, "a.zip", Status::Complete);
        i.dest = std::env::temp_dir().join("grabbit-no-such").join("a.zip");
        let mut w = Win::new(vec![i]);
        w.a.open_dock(1);
        let looked = |w: &mut Win| {
            for _ in 0..200 {
                w.a.poll_main_files();
                if w.a.main_looks.is_empty() && w.a.main_files.contains_key(&1) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            panic!("no answer");
        };
        looked(&mut w);
        let line = |w: &Win| w.a.dock_lines(&w.a.items[0], State::Complete);
        assert_eq!(line(&w).len(), 1);
        let first = w.a.docked_main(1).cloned();
        assert!(matches!(first, Some(views::MainFile::FolderGone(_))));
        w.a.run(Cmd::OpenFolder, Some(1), &ctx);
        assert!(line(&w).is_empty(), "said anew once looked at again");
        looked(&mut w);
        assert!(w.a.folder_asked.is_empty());
        assert_eq!(line(&w).len(), 1);
    }

    /// The row's menu goes over its row where it would cover the dock.
    #[test]
    fn a_row_menu_keeps_off_the_dock() {
        let many = (1..=40).map(|i| item(i, &format!("{i:02}.zip"), Status::Stopped));
        let mut w = Win::new(many.collect());
        docked(&mut w, 1);
        let dock = w.a.dock_now.at.unwrap();
        let row = (1..=40)
            .rev()
            .find(|k| {
                w.a.list
                    .row_rect(*k - 1)
                    .is_some_and(|r| r.bottom() <= dock.top())
            })
            .unwrap();
        w.click_row(row as u64, PointerButton::Secondary, Modifiers::NONE);
        w.frame(vec![], Modifiers::NONE);
        assert!(w.a.popup.is_some());
        let layer = w.ctx.memory(|m| {
            m.areas()
                .visible_layer_ids()
                .into_iter()
                .filter(|l| l.order == egui::Order::Foreground || l.order == egui::Order::Tooltip)
                .filter_map(|l| m.area_rect(l.id))
                .collect::<Vec<_>>()
        });
        assert!(
            layer.iter().all(|r| !r.intersects(dock.shrink(1.0))),
            "{layer:?} over {dock:?}"
        );
    }

    /// Plan 14d: the progress window's names are refused with it: nothing opens, whatever the tab.
    #[test]
    fn the_progress_windows_show_names_are_refused() {
        for status in [Status::Downloading, Status::Stopped, Status::Complete] {
            let mut w = Win::new(vec![item(1, "a.zip", status)]);
            let ctx = w.ctx.clone();
            for tab in [
                "", ":status", ":details", ":limit", ":done", ":menu", ":error", ":files",
                ":running",
            ] {
                w.a.show_named(&format!("progress{tab}"), &ctx);
                w.frame(vec![], egui::Modifiers::NONE);
                assert!(w.a.popup.is_none() && w.a.dock.is_none(), "progress{tab}");
                assert!(w.a.scene.is_none(), "progress{tab}");
                assert_eq!(
                    windows_drawn(&mut w.a),
                    Vec::<String>::new(),
                    "progress{tab}"
                );
                assert_eq!(w.a.shown_ids(), [1], "progress{tab}");
            }
        }
    }

    /// `/show dock:<state>[:<tab>]` (plan 14c): every state draws in every tab, the list keeps
    /// its room, nothing of it is the app's own, and the user's dock comes back.
    #[test]
    fn the_docks_scenes_draw() {
        use crate::listscene::Docked;
        let mut w = Win::new(three());
        let ctx = w.ctx.clone();
        w.a.open_dock(2);
        w.a.selection.set(2);
        for (state, kind) in Docked::ALL {
            for tab in ["", ":info", ":connections", ":files", ":peers", ":trackers"] {
                let name = format!("dock:{state}{tab}");
                w.a.show_named(&name, &ctx);
                for _ in 0..3 {
                    w.frame(vec![], Modifiers::NONE);
                }
                let at = w.a.dock_now.at.unwrap_or_else(|| panic!("{name}: drawn"));
                assert!(at.height() > 120.0 && at.top() > 200.0, "{name}: {at:?}");
                assert_eq!(w.a.confirm_stop.is_some(), kind == Docked::CantResume);
                assert!(w.a.items.len() == 3 && w.a.dock != Some(2), "{name}");
                let k = w.a.shown_ids().iter().position(|id| Some(*id) == w.a.dock);
                let row = w.a.list.row_rect(k.unwrap()).expect("its row in sight");
                assert!(row.bottom() <= at.top() + 1.0, "{name}: {row:?}");
                w.a.confirm_stop = None;
            }
        }
        for board in ["main", "many", "torrents", "narrow"] {
            w.a.show_named(&format!("list:{board}+dock:video"), &ctx);
            w.frame(vec![], Modifiers::NONE);
            w.frame(vec![], Modifiers::NONE);
            assert!(w.a.dock_now.at.is_some(), "{board}");
        }
        w.a.show_named("downloads", &ctx);
        assert!(w.a.scene.is_none() && w.a.dock == Some(2));
        assert_eq!(w.a.dock_now.tab, progress::dock::Tab::Info);
    }

    /// The selection bar gone while it has the keys (Clear the selection on it), the list has
    /// them.
    #[test]
    fn the_list_takes_the_keys_when_the_bar_goes() {
        use crate::panes::Stop;
        let mut w = Win::new(three());
        w.a.selection.apply(Pick::All, &[1, 2, 3]);
        w.a.list.set_keys(true);
        w.key(Key::F6, Modifiers::NONE);
        assert_eq!(w.a.list_stop, Stop::Bar);
        w.key(Key::End, Modifiers::NONE);
        w.key(Key::Enter, Modifiers::NONE);
        assert!(w.a.selection.ids().is_empty(), "cleared");
        assert_eq!(w.a.list_stop, Stop::List);
        w.key(Key::Home, Modifiers::NONE);
        assert_eq!(w.a.selection.ids(), &[1]);
    }

    /// A failed download the list already has, resumed from its duplicate question while Errors
    /// is shown: it leaves Errors, so the view goes where it is, selected, its dock open.
    #[test]
    fn a_duplicate_resumed_stays_in_sight() {
        let mut w = Win::new(vec![
            item(1, "a.zip", Status::Error),
            item(2, "b.zip", Status::Error),
        ]);
        w.a.settings.saved_view = View::Errors;
        w.frame(vec![], Modifiers::NONE);
        w.a.open_or_resume(1);
        w.frame(vec![], Modifiers::NONE);
        assert_eq!(w.a.settings.saved_view, View::All);
        assert_eq!((w.a.selection.ids(), w.a.dock), (&[1][..], Some(1)));
    }

    /// The Sort toolbar has the keys at its own stop only, however the stop changed.
    #[test]
    fn the_sort_toolbars_keys_follow_the_stop() {
        use crate::panes::Stop;
        let mut w = Win::new(three());
        w.a.list_stop = Stop::Sort;
        w.frame(vec![], Modifiers::NONE);
        assert!(w.a.list.sort_keys);
        let sort = w.a.settings.list_sort;
        w.a.list_stop = Stop::Bar;
        w.key(Key::Enter, Modifiers::NONE);
        assert!(!w.a.list.sort_keys);
        assert_eq!(w.a.settings.list_sort, sort, "Enter is the other stop's");
    }

    /// Start and Stop sharing leave the torrents they don't apply to as they are: one that isn't
    /// shared is not kept from sharing later, one not stopped by hand isn't started.
    #[test]
    fn sharing_changes_only_what_it_applies_to() {
        let ctx = egui::Context::default();
        let mut a = app_with(vec![
            torrent(1, "a", Status::Complete),
            torrent(2, "b", Status::Complete),
        ]);
        let other = "f".repeat(40);
        a.items[1].torrent.as_mut().unwrap().hash = other.clone();
        a.settings.torrent_keep_sharing = true;
        a.selection.apply(Pick::All, &[1, 2]);
        a.run(Cmd::TorrentSharing(false), None, &ctx);
        assert!(a.settings.torrent_unshared.is_empty(), "neither shares");
        a.settings.torrent_unshared = vec![other];
        assert!(!a.can_share(&a.items[0], true) && a.can_share(&a.items[1], true));
    }

    /// A torrent added through a debrid account (made up; never asked).
    fn add_debrid(a: &mut App, start_now: bool, quiet: bool) {
        a.settings.debrid_on = true;
        a.settings.debrid_torrents = true;
        let account = mdm_debrid::Account {
            id: 1,
            service: mdm_debrid::ServiceKind::RealDebrid,
            credential: mdm_debrid::Credential::Token { token: "t".into() },
        };
        a.debrid
            .set_accounts(vec![account], crate::debrid::http().unwrap());
        assert!(a.torrent_account().is_some());
        let magnet = url::Url::parse(&format!("magnet:?xt=urn:btih:{HASH}&dn=z")).unwrap();
        let dir = std::env::temp_dir().join("grabbit-row-rules-none");
        a.add_remote_torrent(magnet, dir, Category::Torrents, start_now, quiet);
    }

    /// A download started as it is added leaves Waiting, where it was made: shown while that view
    /// is, the view goes where it is, selected, its dock open.
    #[test]
    fn a_new_start_stays_in_sight() {
        let mut w = Win::new(vec![item(1, "a.zip", Status::Queued)]);
        w.a.settings.saved_view = View::Waiting;
        w.frame(vec![], Modifiers::NONE);
        add_debrid(&mut w.a, true, false);
        let id = w.a.items.iter().map(|i| i.id).max().unwrap();
        w.frame(vec![], Modifiers::NONE);
        assert_ne!(w.a.item(id).unwrap().status, Status::Queued);
        assert_eq!((w.a.selection.ids(), w.a.dock), (&[id][..], Some(id)));
        assert_eq!(w.a.settings.saved_view, View::All);
    }

    /// A download started behind Download File Info, answered Download now: one that failed
    /// meanwhile leaves Errors by its new start, one that finished and is renamed leaves
    /// Finished; each stays in sight, selected, its dock open.
    #[test]
    fn an_early_start_answered_stays_in_sight() {
        let ctx = egui::Context::default();
        let mut w = Win::new(vec![
            item(1, "a.zip", Status::Error),
            item(2, "b.zip", Status::Complete),
        ]);
        let url = w.a.items[0].url.clone();
        let asked = ipc::Command {
            name: Some("a.zip".into()),
            ..Default::default()
        };
        w.a.open_file_info(dialogs::NewUrl { url, login: None }, asked, &ctx);
        let fi = w.a.file_info.take().unwrap();
        w.a.item(1).unwrap().dest = fi.dest();
        let seen = |w: &mut Win, id: u64, case: &str| {
            w.frame(vec![], Modifiers::NONE);
            assert!(w.a.item(id).unwrap().live.is_some(), "{case}: started");
            assert_eq!(w.a.settings.saved_view, View::All, "{case}");
            assert_eq!(
                (w.a.selection.ids(), w.a.dock),
                (&[id][..], Some(id)),
                "{case}"
            );
        };
        w.a.settings.saved_view = View::Errors;
        w.a.adopt_early(&fi, 1, dialogs::Start::Now);
        seen(&mut w, 1, "failed");
        // Given another name: it starts over there once it has stopped.
        w.a.settings.saved_view = View::Finished;
        w.a.adopt_early(&fi, 2, dialogs::Start::Now);
        assert_eq!(w.a.settings.saved_view, View::Finished);
        w.a.finish_stopped();
        seen(&mut w, 2, "finished, renamed");
    }

    /// A torrent added unattended (a paired device, an RSS rule) leaves the view, the search, the
    /// selection and the dock as they are; one added in the window is shown.
    #[test]
    fn a_quiet_add_leaves_the_list_as_it_is() {
        for quiet in [true, false] {
            let mut a = app_with(three());
            a.settings.saved_view = View::Active;
            a.find.text = "a.zip".into();
            a.selection.set(1);
            a.settings.queue_panel_later = false;
            add_debrid(&mut a, false, quiet);
            let id = a.items.iter().map(|i| i.id).max().unwrap();
            assert!(id > 3, "added");
            let (view, find) = (a.settings.saved_view, a.find.text.as_str());
            if quiet {
                assert_eq!((view, find), (View::Active, "a.zip"));
                assert_eq!((a.selection.ids(), a.dock), (&[1][..], None));
            } else {
                assert_eq!((view, find), (View::All, ""));
                assert_eq!((a.selection.ids(), a.dock), (&[id][..], Some(id)));
            }
        }
    }

    /// A row that leaves the list (Find, the view, the type, Show finished, its state changing)
    /// leaves the selection, and closes its menu and its dock; the others stay.
    #[test]
    fn a_row_hidden_leaves_the_selection_its_menu_and_its_dock() {
        type Hide = (&'static str, fn(&mut App));
        let hide: [Hide; 5] = [
            ("Find", |a| a.find.text = "a.zip".into()),
            ("the view", |a| {
                a.item(2).unwrap().status = Status::Queued;
                a.settings.saved_view = View::Active;
            }),
            ("the type", |a| {
                a.item(2).unwrap().gallery = Some(crate::model::GallerySpec { limit: None });
                a.settings.type_filter = TypeFilter::Web;
            }),
            ("Show finished", |a| {
                a.item(2).unwrap().status = Status::Complete;
                a.settings.show_finished = false;
            }),
            ("its state", |a| {
                a.settings.saved_view = View::Active;
                a.item(2).unwrap().status = Status::Complete;
            }),
        ];
        for (by, hide) in hide {
            let mut w = Win::new(three());
            w.a.selection.apply(Pick::All, &[1, 2, 3]);
            w.a.dock = Some(2);
            w.a.open_popup(Popup::Item(Some(2)), pos2(300.0, 300.0));
            hide(&mut w.a);
            w.frame(vec![], Modifiers::NONE);
            let left: Vec<u64> = w.a.shown_ids();
            assert!(!left.contains(&2) && left.contains(&1), "{by}: {left:?}");
            assert_eq!(w.a.selection.ids(), left, "{by}");
            assert_eq!(w.a.dock, None, "{by}");
            assert!(w.a.popup.is_none(), "{by}");
        }
        // Another row's dock stays.
        let mut w = Win::new(three());
        w.a.dock = Some(1);
        w.a.find.text = "a.zip".into();
        w.frame(vec![], Modifiers::NONE);
        assert_eq!(w.a.dock, Some(1));
    }

    /// F6 reaches the toolbar and the title bar, whose arrows and Enter then work; on Options'
    /// page, which the toolbar opens, they don't.
    #[test]
    fn f6_gives_the_toolbar_and_the_title_bar_the_keys() {
        use crate::panes::Stop;
        let none = Modifiers::NONE;
        let mut w = Win::new(three());
        w.key(Key::F6, none);
        assert_eq!(w.a.list_stop, Stop::Title);
        w.key(Key::ArrowRight, none);
        w.key(Key::Enter, none);
        assert_eq!(w.a.open_menu, Some(1), "the second menu");
        w.a.open_menu = None;
        w.key(Key::F6, none);
        assert_eq!(w.a.list_stop, Stop::Toolbar);
        // Add, Resume, Stop, Stop all, Delete, Delete completed, Options.
        for _ in 0..6 {
            w.key(Key::ArrowRight, none);
        }
        w.key(Key::Enter, none);
        assert!(w.a.settings_page.is_some(), "Options");
        assert!(!w.a.bar_has_keys(&w.ctx, Stop::Toolbar));
        assert!(w.a.selection.ids().is_empty(), "the list had no keys");
        // The search field is in the title bar: F6 goes on from there, its focus given up.
        let mut w = Win::new(three());
        let ctx = w.ctx.clone();
        w.a.run(Cmd::Find, None, &ctx);
        w.frame(vec![], none);
        w.frame(vec![], none);
        let find = crate::find::field_id();
        assert!(ctx.memory(|m| m.has_focus(find)));
        w.key(Key::F6, none);
        assert_eq!(w.a.list_stop, Stop::Toolbar);
        assert!(!ctx.memory(|m| m.has_focus(find)));
    }

    /// A menu as its labels, "-" a separator, a greyed item in brackets, a submenu with its own.
    fn labels(entries: &[MenuEntry<Cmd>]) -> Vec<String> {
        let shown = |l: &str, on: bool| if on { l.to_owned() } else { format!("[{l}]") };
        entries
            .iter()
            .map(|e| match e {
                MenuEntry::Item(l, _, on, _) | MenuEntry::Radio(l, _, on, _) => shown(l, *on),
                MenuEntry::Sub(l, on, sub) => {
                    format!("{}: {}", shown(l, *on), labels(sub).join(", "))
                }
                MenuEntry::Sep => "-".into(),
            })
            .collect()
    }

    fn menu(a: &App, id: u64) -> Vec<String> {
        labels(&a.item_entries(Some(id)))
    }

    fn queues(main: &[u64]) -> Vec<Queue> {
        let mut q = Queue::new("Main", false);
        q.items = main.to_vec();
        vec![q, Queue::new("Night", false), Queue::new("Sync", true)]
    }

    /// The menu on several rows, item by item: what they allow together, the commands for one
    /// greyed, Delete for the idle ones.
    #[test]
    fn the_multi_row_menu_item_by_item() {
        let mut a = app_with(vec![
            item(1, "a.zip", Status::Stopped),
            item(2, "b.zip", Status::Complete),
            item(3, "c.zip", Status::Stopped),
        ]);
        a.queues = queues(&[]);
        a.selection.apply(Pick::All, &[1, 2, 3]);
        let want = |stop: &str, resume: &str, delete: [&str; 2]| {
            [
                stop,
                resume,
                "Open folder",
                "-",
                "Add to queue: Main, Night, Sync",
                "Copy address",
                "-",
                "[Open]",
                "[Open with...]",
                "Move/Rename... (Ctrl-M)",
                "[Redownload]",
                "[Verify checksum...]",
                "Extract",
                "[Refresh download address...]",
                "[Properties]",
                "-",
                delete[0],
                delete[1],
            ]
            .map(str::to_owned)
        };
        assert_eq!(
            menu(&a, 2),
            want("[Stop]", "Resume", ["Delete", "Delete with files"])
        );
        // One of them runs: Stop too; Delete stays for the others.
        a.start(3, Show::None);
        assert_eq!(
            menu(&a, 2),
            want("Stop", "Resume", ["Delete", "Delete with files"])
        );
        // All of them run: nothing to resume or delete.
        a.start(1, Show::None);
        a.selection.apply(Pick::All, &[1, 3]);
        let all = menu(&a, 1);
        assert_eq!(all[..2], ["Stop", "[Resume]"]);
        assert_eq!(all[all.len() - 2..], ["[Delete]", "[Delete with files]"]);
        // Torrents only: no address to copy.
        let a_torrents = {
            let mut a = app_with(vec![
                torrent(1, "a", Status::Stopped),
                torrent(2, "b", Status::Stopped),
            ]);
            a.selection.apply(Pick::All, &[1, 2]);
            menu(&a, 1)
        };
        assert!(a_torrents.contains(&"[Copy address]".to_owned()));
    }

    /// A menu's command acts on the whole selection from a row inside it, on its own row from one
    /// outside; a hover command on its own row only.
    #[test]
    fn a_row_in_the_selection_acts_for_all_of_it() {
        let ctx = egui::Context::default();
        let mut a = app_with(three());
        a.queues = queues(&[1, 2, 3]);
        a.selection.apply(Pick::All, &[1, 2]);
        assert!(
            menu(&a, 3).contains(&"Properties".to_owned()),
            "outside: one"
        );
        assert!(
            menu(&a, 2).contains(&"[Properties]".to_owned()),
            "inside: two"
        );
        a.run(Cmd::RemoveFromQueue, Some(3), &ctx);
        assert_eq!(a.queues[0].items, [1, 2], "outside: that row");
        a.run(Cmd::RemoveFromQueue, Some(2), &ctx);
        assert!(a.queues[0].items.is_empty(), "inside: all of them");
        a.queues = queues(&[1, 2, 3]);
        a.one_row = true;
        a.run(Cmd::RemoveFromQueue, Some(2), &ctx);
        assert_eq!(a.queues[0].items, [1, 3], "a hover command: its own");
        a.run(Cmd::RemoveFromQueue, Some(1), &ctx);
        assert_eq!(a.queues[0].items, [3], "only that once");
    }

    /// Delete and Shift+Delete by their keys: one running download, or only running ones, are
    /// refused and said; of several, the idle ones go; a finished torrent can go.
    #[test]
    fn delete_keys_take_the_idle_rows_only() {
        for (shift, files) in [(Modifiers::NONE, false), (Modifiers::SHIFT, true)] {
            let mut w = Win::new(vec![
                item(1, "a.zip", Status::Stopped),
                item(2, "b.zip", Status::Stopped),
                torrent(3, "c", Status::Complete),
            ]);
            w.a.start(1, Show::None);
            w.a.start(2, Show::None);
            let said = |w: &Win| w.a.strip_note.as_ref().map(|n| n.0.clone());
            w.a.selection.set(1);
            w.key(Key::Delete, shift);
            assert!(w.a.confirm_delete.is_none(), "nothing to ask about");
            assert_eq!(said(&w).as_deref(), Some("Stop it first"));
            w.a.selection.apply(Pick::All, &[1, 2]);
            w.key(Key::Delete, shift);
            assert!(w.a.confirm_delete.is_none());
            assert_eq!(said(&w).as_deref(), Some("Stop them first"));
            w.a.selection.apply(Pick::All, &[1, 2, 3]);
            w.key(Key::Delete, shift);
            let ask = w.a.confirm_delete.take().expect("asked");
            assert_eq!((ask.ids.clone(), ask.kept, ask.files), (vec![3], 2, files));
        }
    }

    /// The queue items by membership: Add to queue for a row in none, Move to and Remove from
    /// queue for one in a queue (without that queue); a finished one goes only to
    /// synchronization queues, by the command too. No New queue...
    #[test]
    fn the_queue_items_follow_membership() {
        let ctx = egui::Context::default();
        let mut a = app_with(vec![
            item(1, "a.zip", Status::Stopped),
            item(2, "b.zip", Status::Queued),
            item(3, "c.zip", Status::Complete),
        ]);
        a.queues = queues(&[2]);
        let queue = |a: &App, id| {
            menu(a, id)
                .into_iter()
                .filter(|l| l.contains("queue"))
                .collect::<Vec<_>>()
        };
        assert_eq!(queue(&a, 1), ["Add to queue: Main, Night, Sync"]);
        assert_eq!(
            queue(&a, 2),
            ["Move to queue: Night, Sync", "Remove from queue"]
        );
        assert_eq!(queue(&a, 3), ["Add to queue: Sync"]);
        a.selection.apply(Pick::All, &[1, 2, 3]);
        // Some in a queue, some in none: both, each for its own rows.
        assert_eq!(
            queue(&a, 1),
            [
                "Move to queue: Night, Sync",
                "Remove from queue",
                "Add to queue: Main, Night, Sync"
            ]
        );
        a.run(Cmd::AddToQueue(1), None, &ctx);
        assert_eq!(a.queues[1].items, [1], "the finished one stays out");
        assert_eq!(a.queues[0].items, [2], "Add leaves the queued one");
        a.run(Cmd::MoveToQueue(2), None, &ctx);
        assert_eq!(a.queues[2].items, [1, 2], "Move leaves the one in none");
        assert!(a.queues[0].items.is_empty() && a.queues[1].items.is_empty());
        a.run(Cmd::AddToQueue(2), None, &ctx);
        assert_eq!(a.queues[2].items, [1, 2, 3]);
    }

    /// Start sharing: only for a finished torrent stopped by hand, while Keep sharing is on.
    #[test]
    fn start_sharing_is_for_a_torrent_stopped_by_hand() {
        for (status, keep, by_hand) in [
            (Status::Complete, true, true),
            (Status::Complete, true, false),
            (Status::Complete, false, true),
            (Status::Stopped, true, true),
        ] {
            let mut a = app_with(vec![
                torrent(1, "a", status),
                item(2, "b.zip", Status::Complete),
            ]);
            a.settings.torrent_keep_sharing = keep;
            a.settings.torrent_unshared = by_hand.then(|| HASH.to_owned()).into_iter().collect();
            let want = status == Status::Complete && keep && by_hand;
            let has = |a: &App| menu(a, 1).contains(&"Start sharing".to_owned());
            assert_eq!(has(&a), want, "{status:?} {keep} {by_hand}");
            a.selection.apply(Pick::All, &[1, 2]);
            assert_eq!(has(&a), want, "several: {status:?} {keep} {by_hand}");
        }
    }

    /// A finished gallery keeps Resume after its first command; an ordinary finished download
    /// has none.
    #[test]
    fn a_finished_gallery_can_resume() {
        let mut gallery = item(1, "a", Status::Complete);
        gallery.gallery = Some(crate::model::GallerySpec { limit: None });
        let mut a = app_with(vec![gallery, item(2, "b.zip", Status::Complete)]);
        a.main_files.insert(1, views::MainFile::Main);
        a.main_files.insert(2, views::MainFile::Main);
        assert_eq!(menu(&a, 1)[..2], ["Open", "Resume"]);
        assert!(!menu(&a, 2).iter().any(|l| l == "Resume"));
        // Without a main file: the folder first, and once.
        a.main_files.insert(1, views::MainFile::FolderOnly);
        assert_eq!(menu(&a, 1)[..3], ["Open folder", "Resume", "-"]);
        a.main_files
            .insert(2, views::MainFile::Gone("moved".into()));
        assert_eq!(menu(&a, 2)[..3], ["Open folder", "[Open]", "-"]);
    }

    /// Refresh download address... where the old menu had it (stopped, waiting, failed), first
    /// for an expired link; an error's own command comes first, Retry after it.
    #[test]
    fn refresh_address_and_retry_by_state() {
        const REFRESH: &str = "Refresh download address...";
        let mut a = app_with(vec![
            item(1, "a.zip", Status::Stopped),
            item(2, "b.zip", Status::Queued),
            item(3, "c.zip", Status::Error),
            failed(4, "d.zip", mdm_engine::Error::LinkExpired),
            failed(5, "e.zip", mdm_engine::Error::GotWebPage),
            item(6, "f.zip", Status::Complete),
            item(7, "g.zip", Status::Stopped),
        ]);
        a.start(7, Show::None);
        let first = [
            "Resume",
            "Resume",
            "Retry",
            REFRESH,
            "Open in browser",
            "Open",
            "Stop",
        ];
        for (id, first) in (1..).zip(first) {
            let m = menu(&a, id);
            assert_eq!(m[0], first, "{id}");
            let refresh = m.iter().filter(|l| *l == REFRESH).count();
            assert_eq!(refresh, usize::from(id <= 5), "{id}: once, or not at all");
            assert_eq!(m[1] == "Retry", id == 4 || id == 5, "{id}");
        }
    }

    /// Stop on downloads whose server can't resume asks first and stops none until answered:
    /// Keep downloading stops only the others, Stop anyway all of them. Without one of them it
    /// doesn't ask.
    #[test]
    fn stop_asks_when_the_server_cant_resume() {
        let ctx = egui::Context::default();
        for (anyway, want) in [(false, vec![2]), (true, vec![1, 2, 3])] {
            let mut a = app_with(three());
            for id in 1..=3 {
                a.start(id, Show::None);
            }
            a.item(1).unwrap().resumable = Some(false);
            a.item(3).unwrap().resumable = Some(false);
            a.selection.apply(Pick::All, &[1, 2, 3]);
            a.run(Cmd::Stop, None, &ctx);
            let asked = a.confirm_stop.as_ref().expect("asked");
            assert_eq!((&asked.ask[..], &asked.rest[..]), (&[1, 3][..], &[2][..]));
            assert!(a.stopped_by_hand.is_empty(), "none before the answer");
            a.stop_answered(anyway);
            assert!(a.confirm_stop.is_none());
            let mut stopped: Vec<u64> = a.stopped_by_hand.iter().copied().collect();
            stopped.sort_unstable();
            assert_eq!(stopped, want, "anyway: {anyway}");
        }
        let mut a = app_with(three());
        a.start(2, Show::None);
        a.run(Cmd::Stop, Some(2), &ctx);
        assert!(a.confirm_stop.is_none() && a.stopped_by_hand.contains(&2));
    }

    /// A category deleted from Save to stays deleted after the page's Save, which keeps its other
    /// unsaved edits; its downloads go to General, or off the list when that is chosen.
    #[test]
    fn a_category_deleted_from_save_to_stays_deleted() {
        const ID: u32 = 987_654_322;
        let ctx = egui::Context::default();
        for remove in [false, true] {
            // Given after the load, which puts a category it does not know in General.
            let mut a = app_with(vec![item(1, "a.xyz", Status::Stopped)]);
            a.items[0].category = Category::Custom(ID);
            a.settings.custom_categories.push(model::CustomCategory {
                id: ID,
                name: "Rows test".into(),
                types: "xyz".into(),
                folder: None,
            });
            a.show_named("options:saveto", &ctx);
            let finished = a.settings.show_finished;
            let p = a.settings_page.as_mut().expect("the page");
            let mut draft = p.options.result();
            draft.show_finished = !finished;
            p.options.set_draft(draft);
            a.delete_category(Category::Custom(ID), remove);
            let p = a.settings_page.as_mut().expect("the page");
            let edited = p.options.result();
            let mut draft = edited.clone();
            draft.show_finished = finished;
            p.options.set_draft(draft);
            assert!(!p.options.dirty(), "the deletion isn't an edit");
            p.options.set_draft(edited);
            a.settings_page_event(crate::settingspage::PageEvent::Save);
            let kept = a.settings.custom_categories.iter().any(|c| c.id == ID);
            assert!(!kept, "Save doesn't bring it back");
            assert_eq!(a.settings.show_finished, !finished, "the other edit");
            let left: Vec<Category> = a.items.iter().map(|i| i.category).collect();
            let want: &[Category] = if remove { &[] } else { &[Category::General] };
            assert_eq!(left, want);
        }
    }
}

#[cfg(test)]
mod flyout_tests {
    //! Plan 14f: the flyout's rows and commands, the notifications, the taskbar.
    use super::*;
    use crate::flyout::Event;
    use crate::win32::{BalloonKind, TaskbarShows};
    use start_disk_tests::app_with;

    fn item(id: u64, status: Status) -> Item {
        let name = format!("{id}.zip");
        let url = url::Url::parse(&format!("http://127.0.0.1:9/{name}")).unwrap();
        let mut i = Item::new(id, url, PathBuf::from(&name), Category::General);
        i.status = status;
        i
    }

    fn app(items: Vec<Item>) -> std::mem::ManuallyDrop<App> {
        let mut a = app_with(items);
        a.hidden = true;
        a
    }

    fn ids(a: &mut App) -> Vec<u64> {
        a.flyout_view().rows.iter().map(|r| r.id).collect()
    }

    /// A download running in the list's eyes.
    fn run(a: &mut App, id: u64, resumable: Option<bool>) {
        let _in = a.rt.enter();
        let url = a.item(id).unwrap().url.clone();
        let dl = Download::start(
            Request {
                url,
                headers: Default::default(),
                dest: Destination::Dir(std::env::temp_dir().join("grabbit-no-such-folder")),
            },
            Default::default(),
        );
        let i = a.item(id).unwrap();
        i.live = Some(Live::new(model::Job::File(dl), 0));
        (i.status, i.resumable) = (Status::Downloading, resumable);
    }

    fn told(a: &App) -> Vec<(u64, BalloonKind)> {
        a.notices.iter().map(|b| (b.download, b.kind)).collect()
    }

    /// A start that waits is no row but counts in the footer, and becomes one as it runs; a quiet
    /// start never is.
    #[test]
    fn a_waiting_start_counts_in_the_footer() {
        let mut a = app(vec![
            item(1, Status::Stopped),
            item(2, Status::Stopped),
            item(3, Status::Queued),
        ]);
        (a.settings.limits_on, a.quota.blocked) = (true, true);
        a.start(1, Show::New);
        a.start(2, Show::None);
        assert!(a.flyout.is_open());
        let v = a.flyout_view();
        assert!(v.rows.is_empty());
        assert_eq!(v.waiting.as_deref(), Some("3 waiting"));
        run(&mut a, 1, None);
        run(&mut a, 2, None);
        assert_eq!(ids(&mut a), [1], "the quiet one isn't");
        // The main window shown: closed; what runs is a row the next time.
        let ctx = a.ui_ctx.clone();
        a.show_window(&ctx);
        assert!(!a.flyout.is_open());
        a.flyout.open_by_itself();
        assert_eq!(ids(&mut a), [1]);
        // From the tray, every running one.
        a.flyout.open_from_tray();
        assert_eq!(ids(&mut a), [1, 2]);
    }

    /// What finished, failed or stopped stays until the flyout closes, and leaves as it does.
    #[test]
    fn ended_rows_leave_as_it_closes() {
        let mut a = app((1..=4).map(|n| item(n, Status::Downloading)).collect());
        for id in 1..=4 {
            a.show_start(id, Show::New);
        }
        run(&mut a, 4, None);
        for (id, status) in [
            (1, Status::Stopped),
            (2, Status::Complete),
            (3, Status::Error),
        ] {
            a.item(id).unwrap().status = status;
        }
        assert_eq!(ids(&mut a), [3, 2, 1, 4]);
        let ctx = a.ui_ctx.clone();
        a.flyout_event(Event::Close, &ctx);
        assert!(!a.flyout.is_open());
        a.flyout.open_by_itself();
        assert_eq!(ids(&mut a), [4]);
    }

    /// A torrent that finishes and shares stays a row, as complete, until the flyout closes.
    #[test]
    fn a_torrent_that_shares_stays_a_row() {
        let mut a = app(vec![item(1, Status::Stopped)]);
        a.show_start(1, Show::New);
        run(&mut a, 1, None);
        assert_eq!(a.flyout_view().rows[0].state, State::Downloading);
        let i = a.item(1).unwrap();
        i.torrent = Some(crate::torrents::TorrentSpec {
            hash: "0".repeat(40),
            files: None,
            folder: PathBuf::from("c"),
            owns_files: true,
            uploaded: 0,
            seeded_secs: 0,
            peers: 0,
            up_speed: 0.0,
            upload_limit: None,
            in_order: false,
            ends_first: true,
        });
        (i.live, i.status) = (None, Status::Complete);
        a.shared.insert(1);
        let states: Vec<State> = a.flyout_view().rows.iter().map(|r| r.state).collect();
        assert_eq!(states, [State::Sharing]);
        assert_eq!(crate::flyout::title(&states), "1 complete");
        a.close_flyout();
        a.flyout.open_from_tray();
        assert!(ids(&mut a).is_empty());
    }

    /// Ended while the flyout was closed, a download is none of its rows once the main window
    /// was shown.
    #[test]
    fn the_main_window_clears_what_ended() {
        let mut a = app(vec![item(1, Status::Downloading), item(2, Status::Queued)]);
        a.settings.show_flyout = false;
        a.show_start(1, Show::New);
        a.show_start(2, Show::New);
        a.item(1).unwrap().status = Status::Complete;
        let ctx = a.ui_ctx.clone();
        a.show_window(&ctx);
        a.hidden = true;
        a.flyout.open_from_tray();
        a.item(2).unwrap().status = Status::Stopped;
        assert_eq!(ids(&mut a), [2], "the one that waited stays");
        // One that runs as the main window comes back, and ends before it is hidden again.
        a.item(2).unwrap().status = Status::Downloading;
        run(&mut a, 2, None);
        a.show_window(&ctx);
        let i = a.item(2).unwrap();
        (i.live, i.status) = (None, Status::Complete);
        a.hide_to_tray(&ctx);
        a.flyout.open_by_itself();
        assert!(ids(&mut a).is_empty(), "seen in the list");
        // A flyout open as the window is hidden stays open.
        a.hide_to_tray(&ctx);
        assert!(a.flyout.is_open());
    }

    /// The check box off, a start opens nothing; its download is a row once the flyout is opened.
    #[test]
    fn the_check_box_off_keeps_it_closed_but_collects() {
        let mut a = app(vec![item(1, Status::Downloading)]);
        a.settings.show_flyout = false;
        a.show_start(1, Show::New);
        assert!(!a.flyout.is_open());
        assert_eq!(ids(&mut a), [1], "a row once opened from the tray");
        let ctx = a.ui_ctx.clone();
        a.flyout.open_from_tray();
        a.flyout_event(Event::ByItself(true), &ctx);
        assert!(a.settings.show_flyout && a.dirty);
    }

    /// A start behind Download File Info, already running or finished as the dialog is answered
    /// with Download now, joins the flyout as any start; its finish is notified then.
    #[test]
    fn an_early_start_joins_as_it_is_answered() {
        for status in [Status::Downloading, Status::Complete] {
            let mut a = app(vec![item(1, status)]);
            let ctx = a.ui_ctx.clone();
            if status == Status::Downloading {
                run(&mut a, 1, None);
            }
            let url = a.item(1).unwrap().url.clone();
            let new = dialogs::NewUrl { url, login: None };
            a.open_file_info(new, Default::default(), &ctx);
            let fi = a.file_info.take().unwrap();
            a.item(1).unwrap().dest = fi.dest();
            assert!(!a.flyout.is_open());
            a.adopt_early(&fi, 1, dialogs::Start::Now);
            assert!(a.flyout.is_open(), "{status:?}");
            assert_eq!(ids(&mut a), [1]);
            let done = usize::from(status == Status::Complete);
            assert_eq!(told(&a).len(), done);
        }
    }

    /// Stop asks in the flyout when the server can't resume, and stops at once when it can.
    #[test]
    fn stop_asks_in_the_flyout_when_it_cant_resume() {
        let mut a = app(vec![item(1, Status::Stopped), item(2, Status::Stopped)]);
        let ctx = a.ui_ctx.clone();
        run(&mut a, 1, Some(false));
        run(&mut a, 2, Some(true));
        a.flyout.open_from_tray();
        let stop = |id| Event::Command(id, views::RowCmd::Stop);
        a.flyout_event(stop(2), &ctx);
        assert!(a.stopped_by_hand.contains(&2));
        a.flyout_event(stop(1), &ctx);
        assert!(a.confirm_stop.is_none(), "not the list's question");
        let asks = |a: &mut App| a.flyout_view().rows.iter().any(|r| r.ask.is_some());
        assert!(asks(&mut a) && !a.stopped_by_hand.contains(&1));
        a.flyout_event(Event::Answer(1, false), &ctx);
        assert!(!asks(&mut a) && !a.stopped_by_hand.contains(&1));
        a.flyout_event(stop(1), &ctx);
        a.flyout_event(Event::Answer(1, true), &ctx);
        assert!(!asks(&mut a) && a.stopped_by_hand.contains(&1));
    }

    /// A row's name brings the main window back with its download selected and its dock open; Open
    /// the list leaves the view as it was.
    #[test]
    fn a_rows_name_shows_it_in_the_list() {
        let mut a = app(vec![item(1, Status::Error), item(2, Status::Complete)]);
        let ctx = a.ui_ctx.clone();
        a.settings.saved_view = View::Finished;
        a.flyout.open_from_tray();
        a.flyout_event(Event::OpenList, &ctx);
        assert!(!a.hidden && !a.flyout.is_open() && a.dock.is_none());
        assert_eq!(a.settings.saved_view, View::Finished);
        a.hidden = true;
        a.flyout.open_from_tray();
        a.flyout_event(Event::Show(1), &ctx);
        assert!(!a.hidden && !a.flyout.is_open());
        assert_eq!((a.dock, a.selection.ids()), (Some(1), &[1][..]));
    }

    /// Open folder in the flyout looks first: a folder gone is said in the row.
    #[test]
    fn open_folder_says_a_gone_folder_in_the_row() {
        let mut i = item(1, Status::Complete);
        i.dest = std::env::temp_dir().join("grabbit-no-such").join("a.zip");
        let mut a = app(vec![i]);
        let ctx = a.ui_ctx.clone();
        a.show_start(1, Show::New);
        let looked = |a: &mut App| {
            for _ in 0..500 {
                a.poll_main_files();
                if a.main_looks.is_empty() && a.main_files.contains_key(&1) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            panic!("no answer");
        };
        looked(&mut a);
        assert_eq!(a.flyout_view().rows[0].told, None, "not asked yet");
        a.flyout_event(Event::Command(1, views::RowCmd::OpenFolder), &ctx);
        assert_eq!(a.folder_asked, [1], "looked for, not opened");
        looked(&mut a);
        let told = a.flyout_view().rows[0].told.clone().expect("said");
        assert!(told.contains("isn't there any more"), "{told}");
    }

    /// Each finish and each failure is notified once, for its download, whether the main window
    /// is hidden or not; Do nothing is silent about a finish only.
    #[test]
    fn every_finish_and_failure_is_notified_once() {
        for hidden in [false, true] {
            let mut a = app(vec![item(1, Status::Complete), item(2, Status::Complete)]);
            a.hidden = hidden;
            a.notify_complete(1, None);
            a.notify_complete(2, Some(1));
            assert_eq!(told(&a), [(1, BalloonKind::Info)], "Do nothing for 2");
            a.settings.notify_complete = false;
            a.notify_complete(1, None);
            assert_eq!(told(&a).len(), 1, "Options'");
            a.notify_complete(2, Some(0));
            assert_eq!(told(&a)[1..], [(2, BalloonKind::Info)]);
            assert_eq!(a.notices[1].title, "Download complete");
            // One that fails as it runs: the port answers nobody.
            let rt = tokio::runtime::Builder::new_multi_thread()
                .worker_threads(1)
                .enable_all()
                .build()
                .unwrap();
            a.rt = rt.handle().clone();
            a.notices.clear();
            a.items.push(item(3, Status::Stopped));
            run(&mut a, 3, None);
            let ctx = a.ui_ctx.clone();
            let until = Instant::now() + Duration::from_secs(60);
            while a.item(3).unwrap().status != Status::Error {
                assert!(Instant::now() < until, "never failed");
                a.poll(&ctx);
                std::thread::sleep(Duration::from_millis(5));
            }
            a.poll(&ctx);
            assert_eq!(told(&a), [(3, BalloonKind::Error)], "once");
            let why = a.item(3).unwrap().error.clone().unwrap();
            assert!(a.notices[0].text.ends_with(&why));
        }
    }

    /// A system action comes after its notification had time to show; at once without one.
    #[test]
    fn a_system_action_waits_for_its_notification() {
        let ctx = egui::Context::default();
        for taken in [false, true] {
            let mut a = app(vec![item(1, Status::Complete)]);
            a.notices_taken = taken;
            a.when_done.insert(1, (4, false));
            a.notify_complete(1, Some(4));
            assert_eq!(told(&a), [(1, BalloonKind::Info)]);
            a.close_finished(1, None);
            assert_eq!(a.turn_off.is_none(), taken);
            if taken {
                a.after_notices(&ctx);
                assert!(a.turn_off.is_none(), "still shown");
                a.notified_at = Instant::now().checked_sub(NOTICE_TIME);
                a.after_notices(&ctx);
                assert!(a.turn_off.take().is_some());
                a.after_notices(&ctx);
                assert!(a.turn_off.is_none(), "once");
            }
        }
    }

    /// The countdown is drawn with the main window hidden: a pass is asked for.
    #[test]
    fn a_countdown_shows_while_hidden() {
        let mut a = app(Vec::new());
        a.ui_ctx.take_ui_pass_request(egui::ViewportId::ROOT);
        a.when_done(progress::when_done_of(4, false).unwrap());
        assert!(a.turn_off.is_some());
        assert!(a.ui_ctx.take_ui_pass_request(egui::ViewportId::ROOT));
    }

    /// A start that fails before it runs is a failure a queue counts: told once, and tried again
    /// after the delay, not at each look.
    #[test]
    fn a_start_that_fails_at_once_is_told_once() {
        let mut a = app(vec![item(1, Status::Stopped), item(2, Status::Complete)]);
        a.settings.proxy_from_browser = true;
        a.item(1).unwrap().context.proxy_login = true;
        a.queues[0].items = vec![1, 2];
        a.queues[0].running = true;
        a.queues[0].schedule.retries = Some(2);
        a.tick_queues();
        a.tick_queues();
        assert_eq!(told(&a), [(1, BalloonKind::Error)]);
        assert!(a.queues[0].running, "one more try");
        let past = Instant::now().checked_sub(queue::RETRY_DELAY).unwrap();
        a.failures.get_mut(&1).unwrap().0 = past;
        a.tick_queues();
        assert_eq!(told(&a).len(), 2);
        assert!(!a.queues[0].running, "its tries used up");
    }

    /// Ended behind Download File Info: told at its answer, Later too; before a system action,
    /// and then not again.
    #[test]
    fn an_early_end_is_told_once() {
        for start in [dialogs::Start::Now, dialogs::Start::Later] {
            for (status, hand, want) in [
                (Status::Complete, None, Some(BalloonKind::Info)),
                (Status::Complete, Some((1, false)), None),
                (Status::Complete, Some((4, false)), Some(BalloonKind::Info)),
                (Status::Error, None, Some(BalloonKind::Error)),
            ] {
                let mut a = app(vec![item(1, status)]);
                a.settings.queue_panel_later = false;
                let ctx = a.ui_ctx.clone();
                a.when_done.extend(hand.map(|h| (1, h)));
                if status == Status::Complete {
                    a.close_finished(1, Some(1));
                }
                let action = hand.is_some_and(|h| h.0 == 4);
                assert_eq!(a.notices.len(), usize::from(action));
                let url = a.item(1).unwrap().url.clone();
                let new = dialogs::NewUrl { url, login: None };
                a.open_file_info(new, Default::default(), &ctx);
                let fi = a.file_info.take().unwrap();
                a.item(1).unwrap().dest = fi.dest();
                let now = matches!(start, dialogs::Start::Now);
                a.adopt_early(
                    &fi,
                    1,
                    if now {
                        dialogs::Start::Now
                    } else {
                        dialogs::Start::Later
                    },
                );
                // Now starts a failed one again.
                let want = want.filter(|_| !(now && status == Status::Error));
                let want: Vec<_> = want.map(|k| (1, k)).into_iter().collect();
                assert_eq!(told(&a), want, "{status:?}, {hand:?}, now: {now}");
                assert!(a.early_hand.is_none());
            }
        }
    }

    /// Download File Info's answer under another name starts the download over once its run has
    /// stopped, and the flyout opens for it, with no pass of the hidden main window's own.
    #[test]
    fn a_start_over_while_hidden_opens_the_flyout() {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .unwrap();
        let dir = tempfile::tempdir().unwrap();
        let mut a = app(vec![item(1, Status::Stopped)]);
        a.rt = rt.handle().clone();
        let ctx = a.ui_ctx.clone();
        run(&mut a, 1, None);
        a.stop(1);
        a.after_stop
            .push((1, Some((dir.path().join("b.zip"), true))));
        let until = Instant::now() + Duration::from_secs(30);
        while !a.after_stop.is_empty() {
            assert!(Instant::now() < until, "never started over");
            a.tick(&ctx);
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(a.flyout.is_open());
        assert_eq!(ids(&mut a), [1]);
        assert!(a.ui_ctx.take_ui_pass_request(egui::ViewportId::ROOT));
    }

    /// A queue starts no download that waits for its new name: not at its old one.
    #[test]
    fn a_queue_waits_for_the_new_name() {
        for status in [Status::Error, Status::Stopped] {
            let dir = tempfile::tempdir().unwrap();
            let new = dir.path().join("b.zip");
            let mut a = app(vec![item(1, status)]);
            let ctx = a.ui_ctx.clone();
            a.queues[0].items = vec![1];
            a.queues[0].running = true;
            a.after_stop.push((1, Some((new.clone(), false))));
            a.tick(&ctx);
            assert!(a.after_stop.is_empty() && a.shows.is_empty());
            assert_eq!(a.item(1).unwrap().dest, new);
            assert!(a.queues[0].running, "not done yet");
            a.tick(&ctx);
            assert_eq!(a.shows, [(1, Show::None)], "then it starts");
        }
    }

    /// Stop's question goes with its download's run: it isn't back when it runs again.
    #[test]
    fn stops_question_ends_with_the_run() {
        let mut a = app(vec![item(1, Status::Stopped)]);
        let ctx = a.ui_ctx.clone();
        run(&mut a, 1, Some(false));
        a.flyout.open_from_tray();
        a.flyout_event(Event::Command(1, views::RowCmd::Stop), &ctx);
        windows_drawn(&mut a);
        assert_eq!(a.flyout.asking(), Some(1));
        let i = a.item(1).unwrap();
        (i.live, i.status) = (None, Status::Error);
        windows_drawn(&mut a);
        assert_eq!(a.flyout.asking(), None, "Escape closes again");
        run(&mut a, 1, Some(false));
        assert!(a.flyout_view().rows[0].ask.is_none());
    }

    /// The taskbar button is red while any download is in error, one loaded at start too: full
    /// when nothing runs, else as far as what runs.
    #[test]
    fn the_taskbar_turns_red_with_an_error() {
        let mut a = app(vec![item(1, Status::Stopped), item(2, Status::Stopped)]);
        assert_eq!(a.taskbar_shows(), TaskbarShows::Nothing);
        assert_eq!(a.errors_hint(), None);
        a.item(1).unwrap().status = Status::Error;
        assert_eq!(a.taskbar_shows(), TaskbarShows::Error(1.0));
        assert_eq!(a.errors_hint().as_deref(), Some("1 download has an error"));
        run(&mut a, 2, None);
        let i = a.item(2).unwrap();
        (i.size, i.downloaded) = (Some(200), 50);
        assert_eq!(a.taskbar_shows(), TaskbarShows::Error(0.25));
        a.item(1).unwrap().status = Status::Stopped;
        assert_eq!(a.taskbar_shows(), TaskbarShows::Progress(0.25));
        a.hidden = false;
        a.item(1).unwrap().status = Status::Error;
        assert_eq!(a.errors_hint(), None, "its button says it");
    }

    /// `/show flyout:<state>`: each of its pictures, the user's downloads untouched and the main
    /// window as it was; an unknown one does nothing.
    #[test]
    fn show_pictures_the_flyout() {
        let ctx = egui::Context::default();
        let titles = [
            ("running", "3 downloading"),
            ("finished", "1 complete, 2 downloading"),
            ("failed", "1 error, 1 complete, 2 downloading, 1 stopped"),
            ("stopped", "1 downloading, 1 stopped"),
            ("sharing", "1 complete, 1 downloading"),
            ("empty", "Downloads"),
            ("cant-resume", "2 downloading"),
            ("done-nomain", "1 complete"),
            ("moved", "1 complete"),
        ];
        let mut a = app(vec![item(7, Status::Stopped)]);
        a.show_named("flyout:other", &ctx);
        assert!(!a.flyout.is_open());
        for (name, title) in titles {
            // As `grabbit /show` hands it over.
            let cmd = ipc::Command {
                show: Some(format!("flyout:{name}")),
                ..Default::default()
            };
            a.handle_command(cmd, &ctx);
            let v = a.flyout_view();
            let states: Vec<State> = v.rows.iter().map(|r| r.state).collect();
            assert_eq!(crate::flyout::title(&states), title, "{name}");
            assert_eq!(
                v.rows.iter().any(|r| r.ask.is_some()),
                name == "cant-resume"
            );
            assert!(a.hidden, "{name}");
            assert_eq!(windows_drawn(&mut a), ["Downloads"], "{name}");
            for r in v.rows {
                let cmd = crate::flyout::commands(r.state, r.main.as_ref())[0].0;
                a.flyout_event(Event::Command(r.id, cmd), &ctx);
            }
            assert!(a.flyout.is_open(), "{name}: nothing in it runs");
        }
        a.flyout_event(Event::Close, &ctx);
        assert!(!a.flyout.is_open() && ids(&mut a).is_empty());
    }
}
