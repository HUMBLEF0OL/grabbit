//! The painters of a download's details (plan 13b's structure, 14e's look), a child module of
//! progress.rs: the details dock (dock.rs) draws with them, the left part's and the right part's
//! each in a column whose place and width the dock works out. What they show comes from
//! progress.rs (`status_word`, `finishing_fraction`, the torrent details), so upstream fixes there
//! still apply as they are.
//!
//! The look is the mockup canvas's (the boards Expanded to ExpandedVideo): one large reading with
//! its detail beside it and the time left at the row's end, a 6 px strip drawn from the real data
//! (a file's segments, a torrent's pieces, else one plain fill), the reason under it and the speed
//! graph. Coordinates are English client points from a column's top left corner.

use std::collections::VecDeque;

use egui::{Color32, FontFamily, FontId, Pos2, Rect, Response, Sense, Stroke, Ui, pos2, vec2};
use mdm_engine::Snapshot;
use mdm_engine::download::ConnStatus;

// The details dock, drawn with this module's painters (crates/app/src/dock.rs).
#[path = "dock.rs"]
pub(crate) mod dock;

use super::{Action, Draft, Progress, Samples, TTab, TorrentCmd};
use crate::model::{Item, Status};
use crate::queue::{TurnOff, WhenDone};
use crate::torrents::Details;
use crate::winui::{self, ButtonKind, r};

/// The strip's height, its ends round.
const STRIP_H: f32 = 6.0;
const STRIP_R: f32 = 3.0;
/// The left part: the reading's baseline (28/500, a line as high as it), the strip's top and end.
const READ_BASE: f32 = 24.0;
const STRIP_Y: f32 = 38.0;
const STRIP_END: f32 = STRIP_Y + STRIP_H;
/// Between the left part's rows.
const ROW_GAP: f32 = 10.0;
/// A reason's lines (12.5/18).
const REASON_LINE: f32 = 18.0;
/// The speed graph, and the room over it for its caption.
const GRAPH_H: f32 = 70.0;
const GRAPH_TOP: f32 = ROW_GAP + 14.0;
/// Info's keys: a column of 96, the values 12 after it.
const KEY_W: f32 = 96.0;
const VALUE_X: f32 = KEY_W + 12.0;
/// A row of Info, of a table, of a table's commands; the tabs' height too.
const ROW_H: f32 = 26.0;
/// Between Info's rows.
const FACT_GAP: f32 = 6.0;
const GAP: f32 = 8.0;
/// Between two commands of a row, and the room a quiet button keeps either side of its label.
const COMMAND_GAP: f32 = 14.0;
const QUIET_PAD: f32 = 6.0;
/// A table's frame, its rows shown at once under its header row: 134 high at most.
const FRAME: f32 = 1.0;
const ROWS: usize = 4;
const TABLE_H: f32 = 2.0 * FRAME + (1 + ROWS) as f32 * ROW_H;
const _: () = assert!(TABLE_H <= 134.0);

/// What a download is, for the details dock's tabs and rows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    /// A file the engine downloads: its segments, Server, Can resume, the connections.
    File,
    Torrent,
    /// A video or a gallery, one progress for the whole job: Format and Downloaded by.
    Video,
}

impl Kind {
    pub fn of(item: &Item) -> Kind {
        if item.torrent.is_some() {
            Kind::Torrent
        } else if item.video.is_some() || item.gallery.is_some() {
            Kind::Video
        } else {
            Kind::File
        }
    }
}

/// The rows of the dock's Info (dock.rs' `info_rows`), each [`ROW_H`] high.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fact {
    Saved,
    Source,
    Server,
    CanResume,
    Format,
    By,
    Peers,
    Sent,
    Ratio,
    Pieces,
    /// A file's or a video's with Remember for this file after it; a torrent's Down and Up.
    Limit,
    /// A sharing torrent's: its upload limit alone.
    UpLimit,
    /// A torrent's, whose two limits leave no room for it on their row.
    Remember,
    WhenDone,
}

/// `phrase` as a sentence: its first letter upper case ("the server answered 404" → "The
/// server answered 404").
fn sentence(phrase: &str) -> String {
    let mut chars = phrase.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// How high `n` of Info's rows are.
fn rows_h(n: usize) -> f32 {
    (n as f32 * (ROW_H + FACT_GAP) - FACT_GAP).max(0.0)
}

/// When done (plan 13b): one list for every download, torrents too.
pub const WHEN_DONE: [&str; 6] = [
    // i18n: a download's When done list: a Windows notification says that the download finished
    crate::i18n::mark("Notify me"),
    // i18n: a download's When done list: nothing happens when the download finishes
    crate::i18n::mark("Do nothing"),
    // i18n: a download's When done list: Grabbit closes when the download finishes
    crate::i18n::mark("Exit Grabbit"),
    TurnOff::LABELS[0],
    TurnOff::LABELS[1],
    TurnOff::LABELS[2],
];

/// When done's choice for a download without one chosen by hand: Notify me when Options'
/// "Notify me when a download completes" is on, else nothing.
pub fn when_done_index(notify_complete: bool) -> usize {
    if notify_complete { 0 } else { 1 }
}

/// Whether a download that finishes with When done's `choice` is notified: all but Do nothing
/// (the system actions notify first).
pub fn when_done_notifies(choice: usize) -> bool {
    choice != 1
}

/// What the app does for When done's `choice` (exit, or shut down, sleep or hibernate, `force`
/// closing the apps for those three only); None for the first two.
pub fn when_done_of(choice: usize, force: bool) -> Option<WhenDone> {
    match choice {
        2 => Some(WhenDone {
            exit: true,
            ..Default::default()
        }),
        3..=5 => Some(WhenDone {
            turn_off: Some(TurnOff::ALL[choice - 3]),
            force,
            ..Default::default()
        }),
        _ => None,
    }
}

/// The state a download is drawn in ([`state_view`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Running,
    /// A live stream being recorded, its recording being saved.
    Recording,
    Saving,
    Stopped,
    /// Failed; `new_address`: its link expired or was refused (plan 12's E2).
    Failed {
        new_address: bool,
    },
    /// The site sent a web page instead of the file (upstream issue 701).
    WebPage,
    Waiting,
    /// After the last byte: the file written out, checked, a video joined.
    Finishing,
    /// A torrent checking its files.
    Checking,
    /// A torrent at a debrid service (#44).
    Service,
    /// A finished torrent still shared.
    Sharing,
    Done,
}

/// A running torrent checking its files (`checking`; its snapshot then says Verifying too, so
/// it is asked first, as `Item::status_text` does), or a download past its last byte
/// (`finishing`: written out, checked, a video joined; `merging`: a made-up download's join). A
/// stopped torrent being checked stays Stopped (Resume): only a running one stops.
fn after_the_bytes(running: bool, merging: bool, checking: bool, finishing: bool) -> Option<Phase> {
    if merging {
        Some(Phase::Finishing)
    } else if running && checking {
        Some(Phase::Checking)
    } else if running && finishing {
        Some(Phase::Finishing)
    } else {
        None
    }
}

/// What a download's [`Phase`] is told from ([`phase`]), as `phase_of` reads it.
#[derive(Clone, Copy)]
struct PhaseFacts {
    status: Status,
    live: Option<mdm_tools::video::LiveState>,
    /// A step after the bytes ([`after_the_bytes`]).
    after: Option<Phase>,
    at_service: bool,
    web_page: bool,
    new_address: bool,
    sharing: bool,
}

/// The download's state as it is drawn, from its facts.
fn phase(f: PhaseFacts) -> Phase {
    use mdm_tools::video::LiveState;
    match f.live {
        Some(LiveState::Recording) => return Phase::Recording,
        Some(LiveState::Saving) => return Phase::Saving,
        None => {}
    }
    if let Some(phase) = f.after {
        return phase;
    }
    match f.status {
        Status::Downloading if f.at_service => Phase::Service,
        Status::Downloading => Phase::Running,
        Status::Stopped => Phase::Stopped,
        Status::Queued => Phase::Waiting,
        Status::Error if f.web_page => Phase::WebPage,
        Status::Error => Phase::Failed {
            new_address: f.new_address,
        },
        Status::Complete if f.sharing => Phase::Sharing,
        Status::Complete => Phase::Done,
    }
}

/// The download's state as it is drawn.
fn phase_of(item: &Item, snap: Option<&Snapshot>, pr: &Progress, sharing: bool) -> Phase {
    phase(PhaseFacts {
        status: item.status,
        live: item.live_state(),
        after: after_the_bytes(
            item.status == Status::Downloading,
            pr.sample_merging.is_some(),
            item.torrent_checking().is_some(),
            super::finishing_fraction(snap).is_some()
                || item.finishing(false).is_some()
                || item.past_last_byte(),
        ),
        at_service: item.at_service().is_some(),
        web_page: item.got_web_page(),
        new_address: item.wants_new_address(),
        sharing,
    })
}

/// The states a made-up download can't say by its item (`/show dock:<state>`, listscene.rs):
/// looks only.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    UnknownSize,
    Finishing,
    Checking,
    Sharing,
    Service,
}

impl Look {
    const ALL: [(&'static str, Look); 5] = [
        ("unknown-size", Look::UnknownSize),
        ("finishing", Look::Finishing),
        ("checking", Look::Checking),
        ("sharing", Look::Sharing),
        ("service", Look::Service),
    ];

    pub fn named(name: &str) -> Option<Look> {
        Self::ALL.iter().find(|(n, _)| *n == name).map(|(_, l)| *l)
    }

    fn phase(self) -> Phase {
        match self {
            Look::UnknownSize => Phase::Running,
            Look::Finishing => Phase::Finishing,
            Look::Checking => Phase::Checking,
            Look::Sharing => Phase::Sharing,
            Look::Service => Phase::Service,
        }
    }

    /// Its status word, as the download's would say it.
    fn word(self) -> String {
        let t = |s: &str| crate::i18n::t(s).to_owned();
        match self {
            Look::UnknownSize => t("Receiving data..."),
            Look::Finishing => t("Finishing..."),
            // i18n: a torrent's status while it reads its files and checks every piece
            Look::Checking => t("Checking files"),
            // i18n: a finished torrent's status: it is all downloaded and shared with other peers
            Look::Sharing => t("Complete, sharing"),
            Look::Service => crate::i18n::fmt(
                crate::i18n::t("{percent} at {service}"),
                &[
                    ("service", "Real-Debrid"),
                    ("percent", &crate::i18n::percent(0.62, 0)),
                ],
            ),
        }
    }
}

/// The state as the dock shows it this frame: what the left part shows in it. `note`: the row's
/// note, a waiting download's detail. `sharing`: the list has it as a sharing torrent.
fn shown(
    pr: &Progress,
    item: &Item,
    snap: Option<&Snapshot>,
    sharing: bool,
    d: Option<&Details>,
    note: &str,
) -> StateView {
    let look = pr.sample_look;
    let phase = look.map_or_else(|| phase_of(item, snap, pr, sharing), Look::phase);
    let look_word = look.map(Look::word);
    let status = super::status_word(
        item,
        snap,
        Samples {
            merging: pr.sample_merging,
            word: look_word.as_deref(),
        },
    );
    let mut f = facts_of(pr, item, snap, d, status);
    f.note = note.to_owned();
    state_view(phase, &f)
}

/// What a state's look is drawn from ([`state_view`]): the download's figures as they
/// are shown, each read from what the app already has (plan 13: no new engine states).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Facts {
    pub kind: Kind,
    /// The file's name ("Naming it ..." while it is written out).
    pub name: String,
    /// Where a finished download is.
    pub path: String,
    /// The row's note: the queue a download waits in.
    pub note: String,
    /// How far, with a size to take a share of.
    pub frac: Option<f64>,
    pub downloaded: u64,
    pub size: Option<u64>,
    /// The time left ("22m"), empty when there is none.
    pub left: String,
    /// The speed while bytes come, and what a torrent sends meanwhile.
    pub speed: Option<String>,
    pub up: Option<String>,
    /// How many parts a file is split into.
    pub parts: usize,
    /// A torrent's pieces that are in, of all.
    pub pieces: Option<(u64, u64)>,
    /// The download's status word ("Connecting...", "Receiving data...").
    pub word: String,
    /// Stopped, it goes on where it stopped (its server said so, or a torrent).
    pub resumes: bool,
    /// Why it failed, as `errors::describe` says it.
    pub reason: Option<String>,
    /// After the last byte: which step, and how far it is when known.
    pub after: After,
    pub after_frac: Option<f64>,
    /// A torrent checking its files: bytes checked, of all.
    pub checked: Option<(u64, u64)>,
    /// At a debrid service: its name, how far it is when it says.
    pub service: Option<(String, Option<f64>)>,
    /// A torrent's sharing.
    pub sharing: Option<Sharing>,
}

/// A finished torrent's sharing: what it sent in all its runs, its ratio, the peers connected now
/// (when the session says), and how long it has been shared (`TorrentSpec::seeded_secs`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sharing {
    pub sent: String,
    pub ratio: String,
    pub peers: Option<usize>,
    pub secs: u64,
}

/// The step after the last byte ([`Phase::Finishing`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum After {
    /// A video's picture and sound joined (ffmpeg).
    Join,
    /// The file checked against its checksum.
    Check,
    /// The file written out and named.
    #[default]
    Write,
}

/// The facts of this download for its state's look; a made-up one's state (`/show dock:`)
/// gets the figures its board shows where the download has none of its own.
fn facts_of(
    pr: &Progress,
    item: &Item,
    snap: Option<&Snapshot>,
    d: Option<&Details>,
    word: String,
) -> Facts {
    use mdm_engine::download::State;
    let look = pr.sample_look;
    let no_size = look == Some(Look::UnknownSize);
    let bytes_come = item.status == Status::Downloading && !item.past_last_byte();
    let bytes_a_second = pr.rate_of(item);
    let speed = bytes_come.then(|| crate::model::rate(bytes_a_second));
    // As the list's Time left column has it (`views::seconds_left`).
    let left = item
        .size
        .filter(|_| bytes_come && !no_size && bytes_a_second > 1.0)
        .filter(|_| item.torrent_checking().is_none())
        .map(|size| size.saturating_sub(item.downloaded) as f64 / bytes_a_second)
        .map_or(String::new(), crate::views::short_duration);
    let state = snap.map(|s| s.state);
    let after = if pr.sample_merging.is_some() {
        After::Join
    } else if look.is_some() {
        After::Write
    } else if state == Some(State::Merging) {
        After::Join
    } else if state == Some(State::Verifying) {
        After::Check
    } else {
        After::Write
    };
    let checked = if look == Some(Look::Checking) {
        let total = item.size.filter(|s| *s > 0).unwrap_or(1 << 30);
        Some((total / 100 * 37, total))
    } else {
        snap.filter(|s| item.torrent.is_some() && s.state == State::Verifying)
            .map(|s| (s.downloaded, s.size.unwrap_or(0)))
    };
    let service = if look == Some(Look::Service) {
        Some(("Real-Debrid".to_owned(), Some(0.62)))
    } else {
        match &item.live {
            Some(crate::model::Live {
                dl: crate::model::Job::Remote(r),
                ..
            }) => r
                .at_service()
                .map(|(s, p)| (s.to_owned(), p.map(f64::from))),
            _ => None,
        }
    };
    let stats = d.and_then(|d| d.stats.as_ref());
    let sample = (look == Some(Look::Sharing)).then(|| Sharing {
        sent: crate::model::size(308 * 1024 * 1024),
        ratio: "0.42".to_owned(), // not translated: a number
        peers: Some(6),
        secs: 4320,
    });
    let sharing = sample.or_else(|| {
        item.torrent.as_ref().map(|spec| {
            let done = stats.map_or(item.downloaded, |s| s.done);
            Sharing {
                sent: crate::model::size(spec.uploaded),
                ratio: crate::torrents::share_ratio_text(spec.uploaded, done),
                peers: stats.map(|s| s.peers_live),
                secs: spec.seeded_secs,
            }
        })
    });
    Facts {
        kind: Kind::of(item),
        name: item.file_name.clone(),
        path: crate::dialogs::display_path(&item.dest),
        note: String::new(),
        frac: if no_size { None } else { item.fraction() },
        downloaded: item.downloaded,
        size: if no_size { None } else { item.size },
        left,
        up: speed
            .is_some()
            .then(|| stats.map_or(0.0, |s| s.up_speed))
            .map(crate::model::rate),
        speed,
        parts: snap.map_or(1, |s| s.segments.len().max(1)),
        pieces: d.filter(|d| !d.pieces.is_empty()).map(|d| {
            let have = d.pieces.iter().filter(|p| **p).count();
            (have as u64, d.pieces.len() as u64)
        }),
        word,
        resumes: resumes(item),
        reason: item.error.clone(),
        after,
        after_frac: pr.sample_merging.or(super::finishing_fraction(snap)),
        checked,
        service,
        sharing,
    }
}

/// Resume goes on where it stopped: its server said so, or it is a torrent.
fn resumes(item: &Item) -> bool {
    item.resumable == Some(true) || item.torrent.is_some()
}

/// Text under the strip, in lines of [`REASON_LINE`]: a failure's reason, in the error colour, and
/// what to do about it after it; another state's line, in the secondary ink.
#[derive(Clone, Debug, PartialEq)]
pub struct Reason {
    pub text: String,
    pub advice: Option<String>,
    pub error: bool,
}

impl Reason {
    fn line(text: String) -> Reason {
        Reason {
            text,
            advice: None,
            error: false,
        }
    }

    /// As it is read: one sentence after the other.
    pub fn whole(&self) -> String {
        match &self.advice {
            Some(advice) => format!("{} {advice}", self.text), // not translated: two sentences
            None => self.text.clone(),
        }
    }
}

/// What the left part shows in a state (plan 14's Left part table): the reading and its ink, the
/// detail beside it, what is at the row's end, the strip (the download's own, or the state's) drawn
/// grey or in the accent, and the reason under it.
#[derive(Clone, Debug, PartialEq)]
pub struct StateView {
    pub reading: Reading,
    pub tone: Tone,
    pub detail: String,
    /// The detail is a path: cut in its middle.
    pub path: bool,
    pub side: String,
    /// None: the download's own strip ([`strip_of`]).
    pub strip: Option<Strip>,
    pub grey: bool,
    pub reason: Option<Reason>,
    /// What the strip says to a screen reader.
    pub label: String,
    /// The strip's value for screen readers, 0 to 1; None: none to say.
    pub value: Option<f64>,
}

/// The reading's ink.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Ink,
    /// A download that isn't moving, or is done.
    Quiet,
    Error,
}

/// Why a download failed and what to do about it (plan 14's Left part): an expired or refused
/// link's new address carries it on from where it is, where it can resume and something shows as
/// in; else it starts over. `web`: the site sent a page instead of the file.
fn failure(
    web: bool,
    new_address: bool,
    reason: Option<&str>,
    frac: Option<f64>,
    resumes: bool,
) -> Reason {
    let t = |s: &str| crate::i18n::t(s).to_owned();
    if web {
        return Reason {
            // i18n: a download's reason line when the site sent a web page instead of the file
            text: t(
                "The site sent a web page instead of the file, such as a waiting page or a check.",
            ),
            // i18n: a download's line after the reason when the site sent a web page instead of the file
            advice: Some(t(
                "Open it in your browser. When the file starts, it comes back to Grabbit.",
            )),
            error: true,
        };
    }
    let advice = new_address.then(|| {
        let figure = frac
            .filter(|_| resumes)
            .map(reading_figure)
            .filter(|n| n != "0" && n != "0.0");
        match figure {
            Some(n) => crate::i18n::fmt(
                // i18n: a download's line after the reason when the download's link expired: {percent} how far it is, as "63%"
                crate::i18n::t("Refresh the download address and it carries on from {percent}."),
                &[("percent", &format!("{n}%"))], // not translated: a percentage
            ),
            // i18n: a download's line after the reason when the download's link expired and it starts over (nothing in yet, or its server can't resume)
            None => t("Refresh the download address to start it again."),
        }
    });
    // The engine's reasons are phrases written to follow "Error: " (lower case, no full stop); on
    // a line of their own they are a sentence.
    let mut text = reason
        .filter(|r| !r.trim().is_empty())
        .map(sentence)
        // i18n: a failed download's line when it wasn't told why
        .unwrap_or_else(|| t("It stopped, and Grabbit wasn't told why."));
    if advice.is_some() && !text.ends_with(['.', '!', '?', '…']) {
        text.push('.');
    }
    Reason {
        text,
        advice,
        error: true,
    }
}

/// "2 h 12 min", "12 min": how long a torrent has been shared.
fn shared_for(secs: u64) -> String {
    let (h, m) = (secs / 3600, (secs % 3600) / 60);
    if h > 0 {
        crate::i18n::fmt(
            // i18n: how long a torrent has been shared, in hours and minutes: "2 h 12 min"
            crate::i18n::t("{h} h {m} min"),
            &[("h", &crate::i18n::grouped(h)), ("m", &m.to_string())],
        )
    } else {
        crate::i18n::fmt(
            // i18n: how long a torrent has been shared, in minutes: "12 min"
            crate::i18n::t("{m} min"),
            &[("m", &m.to_string())],
        )
    }
}

/// `parts` that say something, one after the other.
fn listed(parts: &[&str]) -> String {
    let said: Vec<&str> = parts.iter().copied().filter(|s| !s.is_empty()).collect();
    said.join(", ") // not translated: a list
}

/// A state's look (plan 14's Left part table; plan 13's boards for the states it has no row for)
/// from its facts.
pub fn state_view(phase: Phase, f: &Facts) -> StateView {
    let t = |s: &str| crate::i18n::t(s).to_owned();
    let fmt = |s: &str, args: &[(&str, &str)]| crate::i18n::fmt(crate::i18n::t(s), args);
    let percent = |x: f64| format!("{}%", reading_figure(x)); // not translated: a percentage
    let amount = so_far(f.downloaded, f.size);
    let known = f.size.is_some_and(|s| s > 0);
    let far = f.frac.map(percent).unwrap_or_default();
    let (reading, tone) = match f.frac {
        Some(x) => (Reading::Percent(x), Tone::Ink),
        None if f.downloaded > 0 => (Reading::Amount(f.downloaded), Tone::Ink),
        None => (Reading::Word(f.word.clone()), Tone::Quiet),
    };
    let plain = |fraction: f32| {
        Some(Strip::Plain {
            fraction,
            after: false,
        })
    };
    let mut v = StateView {
        reading,
        tone,
        detail: String::new(),
        path: false,
        side: String::new(),
        strip: None,
        grey: false,
        reason: None,
        label: String::new(),
        value: None,
    };
    let word = |v: &mut StateView, word: String, tone: Tone| {
        (v.reading, v.tone) = (Reading::Word(word), tone);
    };
    match phase {
        // Size not known: the amount received, its speed beside it, an empty strip.
        Phase::Running if !known && f.downloaded > 0 => {
            v.detail = f.speed.clone().unwrap_or_default();
            // i18n: a download's line when the file's size isn't known: no time left can be worked out
            v.side = t("No time estimate");
            v.strip = Some(Strip::Empty);
            // i18n: a download's line when the server didn't say the file's size
            v.reason = Some(Reason::line(t("The server didn't say how big it is.")));
            // i18n: a download's progress to screen readers, after how much has come: the server didn't say the file's size
            v.label = listed(&[&amount, &t("size not known")]);
        }
        Phase::Running | Phase::Recording | Phase::Saving => {
            let so_far = if known { amount.as_str() } else { "" };
            let speed = f.speed.clone().unwrap_or_default();
            v.detail = match (f.kind, &f.up) {
                // Nothing in yet and no size: its word alone (Connecting...).
                _ if !known && f.downloaded == 0 => String::new(),
                (Kind::Torrent, Some(up)) if !speed.is_empty() => listed(&[
                    so_far,
                    &fmt(
                        // i18n: a downloading torrent's line: {down} what it receives and {up} what it sends, "1.10 MB/s down, 240.00 KB/s up"
                        "{down} down, {up} up",
                        &[("down", &speed), ("up", up)],
                    ),
                ]),
                _ => listed(&[so_far, &speed]),
            };
            if !f.left.is_empty() {
                // i18n: a download's time left in its details: {time} is "22m" or "3h 40m"
                v.side = fmt("{time} left", &[("time", &f.left)]);
            }
            // A live stream's word, which the reading doesn't say.
            if phase != Phase::Running && !matches!(v.reading, Reading::Word(_)) {
                v.reason = Some(Reason::line(f.word.clone()));
            }
            let parts = f.parts.max(1) as u64;
            v.label = match (f.frac, f.kind, f.pieces) {
                (Some(_), Kind::Torrent, Some((have, total))) => fmt(
                    // i18n: a torrent's progress to screen readers: {percent} how far, {have} of {total} pieces are in
                    "{percent}, {have} of {total} pieces",
                    &[
                        ("percent", &far),
                        ("have", &crate::i18n::grouped(have)),
                        ("total", &crate::i18n::grouped(total)),
                    ],
                ),
                (Some(_), Kind::File, _) => listed(&[
                    &far,
                    &amount,
                    // i18n: a download's progress to screen readers, last: how many parts of the file download side by side
                    &crate::i18n::tn(parts, "in one part", "in {n} parts"),
                ]),
                (Some(_), ..) => listed(&[&far, &amount]),
                (None, ..) => match &v.reading {
                    Reading::Word(w) => w.clone(),
                    _ => listed(&[&amount, v.reason.as_ref().map_or("", |r| &r.text)]),
                },
            };
        }
        Phase::Stopped => {
            // i18n: a stopped download's reading in its details
            word(&mut v, t("Stopped"), Tone::Quiet);
            v.grey = true;
            v.detail = match (known, f.downloaded) {
                (false, 0) => String::new(),
                _ => listed(&[&amount, &far]),
            };
            v.label = match f.frac {
                // i18n: a stopped download's progress to screen readers; {percent} how far it came
                Some(_) => fmt("Stopped at {percent}", &[("percent", &far)]),
                None => t("Stopped"),
            };
            v.value = f.frac;
        }
        Phase::Waiting => {
            // i18n: a waiting download's reading in its details
            word(&mut v, t("Waiting"), Tone::Quiet);
            v.detail = f.note.clone();
            v.side = f
                .size
                .filter(|s| *s > 0)
                .map(crate::model::size)
                .unwrap_or_default();
            v.grey = true;
            if f.downloaded > 0 {
                v.value = f.frac;
                // Stopped part way, then put in a queue: what is in stays in sight.
                v.label = match f.frac {
                    // i18n: a waiting download's progress to screen readers; {percent} how far it came before
                    Some(_) => fmt("Waiting at {percent}", &[("percent", &far)]),
                    None => listed(&[&t("Waiting"), &amount]),
                };
            } else {
                v.value = Some(0.0);
                v.strip = Some(Strip::Empty);
                // i18n: a waiting download's progress to screen readers: nothing of it is in yet
                v.label = t("Waiting, not started");
            }
        }
        Phase::Failed { .. } | Phase::WebPage => {
            let web = phase == Phase::WebPage;
            let new_address = phase == Phase::Failed { new_address: true };
            v.strip = Some(Strip::Broken(f.frac.unwrap_or(0.0) as f32));
            v.grey = true;
            v.value = f.frac;
            v.reason = Some(failure(
                web,
                new_address,
                f.reason.as_deref(),
                f.frac,
                f.resumes,
            ));
            if web {
                // i18n: a download's reading: the site sent a web page instead of the file
                word(&mut v, t("Got a web page"), Tone::Error);
                v.label = t("Got a web page");
            } else {
                word(&mut v, t("Error"), Tone::Error);
                if f.downloaded > 0 {
                    // i18n: a failed download's line: {amount} what is in, as "2.38 of 5.80 GB", stays on the disk
                    v.detail = fmt("{amount} kept", &[("amount", &amount)]);
                }
                v.label = match f.frac {
                    // i18n: a failed download's progress to screen readers; {percent} how far it came
                    Some(_) => fmt("Stopped by an error at {percent}", &[("percent", &far)]),
                    // i18n: a failed download's progress to screen readers, how far it came not known
                    None => t("Stopped by an error"),
                };
            }
        }
        Phase::Finishing => {
            v.tone = Tone::Ink;
            v.detail = fmt(
                // i18n: a download's line once every byte is in: {size} the whole size, as "All 5.80 GB received"
                "All {size} received",
                &[("size", &crate::model::size(f.size.unwrap_or(f.downloaded)))],
            );
            v.side = match f.after {
                // i18n: a download's step at the end: a video's picture and sound are joined into one file
                After::Join => t("Joining picture and sound"),
                // i18n: a download's step at the end: the finished file is checked against its checksum
                After::Check => t("Checking the file"),
                // i18n: a download's step at the end, every byte in: the file is being written out
                After::Write => t("Writing the file"),
            };
            if f.after == After::Write {
                v.reading = Reading::Percent(1.0);
                v.strip = plain(1.0);
                v.reason = Some(Reason::line(fmt(
                    // i18n: a download's line while the finished file is written out: {file} its name
                    "Naming it {file}",
                    &[("file", &crate::i18n::isolate(&f.name))],
                )));
            } else {
                // A join's or a check's percent only when it is known (a dash before that, not
                // the download's own 100%).
                v.reading = f.after_frac.map_or(Reading::Dash, Reading::Percent);
            }
        }
        Phase::Checking => {
            let (done, total) = f.checked.unwrap_or((0, 0));
            let x = if total > 0 {
                (done as f64 / total as f64).clamp(0.0, 1.0)
            } else {
                0.0
            };
            (v.reading, v.tone) = (Reading::Percent(x), Tone::Ink);
            v.detail = fmt(
                // i18n: a torrent's line while it checks its files: {amount} how much is checked, as "272 of 734.60 MB checked"
                "{amount} checked",
                &[("amount", &so_far(done, Some(total)))],
            );
            // i18n: a torrent's status while it reads its files and checks every piece
            v.side = t("Checking files");
            v.strip = plain(x as f32);
            v.grey = true;
            v.reason = Some(Reason::line(
                // i18n: a torrent's line while it checks its files: after the check it downloads the pieces it lacks
                t("Then it downloads what's missing."),
            ));
        }
        Phase::Service => {
            let (service, x) = f.service.clone().unwrap_or_default();
            v.tone = Tone::Ink;
            v.reading = x.map_or(Reading::Dash, Reading::Percent);
            v.detail = fmt(
                // i18n: beside the percent while a debrid service downloads the torrent: "62% at Real-Debrid"
                "at {service}",
                &[("service", &crate::i18n::isolate(&service))],
            );
            v.strip = Some(Strip::Striped(x.unwrap_or(0.0) as f32));
            v.reason = Some(Reason::line(t(
                // i18n: a download's line while a debrid service downloads the torrent: then Grabbit gets the files from it, fast
                "The service downloads it first, then it comes here at full speed.",
            )));
        }
        Phase::Sharing => {
            // i18n: a finished torrent's reading in its details: it is shared with other peers
            word(&mut v, t("Sharing"), Tone::Quiet);
            let s = f.sharing.clone().unwrap_or_default();
            if !s.ratio.is_empty() {
                // i18n: a sharing torrent's details: {ratio} what it sent against what it took, "1.40"
                v.side = fmt("{ratio} ratio", &[("ratio", &s.ratio)]);
            }
            v.strip = plain(1.0);
            v.value = Some(1.0);
            v.detail = match s.peers {
                Some(n) => fmt(
                    // i18n: a sharing torrent's line: {size} what it sent to other peers in all; {peers} how many are connected now, as "6 peers connected"
                    "Sent {size}, {peers}",
                    &[
                        ("size", &s.sent),
                        // i18n: how many peers a finished torrent is connected to now
                        (
                            "peers",
                            &crate::i18n::tn(n as u64, "{n} peer connected", "{n} peers connected"),
                        ),
                    ],
                ),
                // i18n: a sharing torrent's line: {size} what it sent to other peers in all
                None => fmt("Sent {size}", &[("size", &s.sent)]),
            };
            if s.secs >= 60 {
                v.reason = Some(Reason::line(fmt(
                    // i18n: a sharing torrent's line: {time} how long it has been shared, as "Shared for 2 h 12 min"
                    "Shared for {time}",
                    &[("time", &shared_for(s.secs))],
                )));
            }
            v.label = t("Complete, sharing");
        }
        Phase::Done => {
            // i18n: a finished download's reading: the download finished
            word(&mut v, t("Done"), Tone::Quiet);
            v.detail = f.path.clone();
            v.path = true;
            v.side = crate::model::size(f.size.unwrap_or(f.downloaded));
            v.strip = plain(1.0);
            v.grey = true;
            v.value = Some(1.0);
            // i18n: a finished download's progress to screen readers
            v.label = t("Complete");
        }
    }
    if v.label.is_empty() {
        let reading = spoken_reading(&v.reading).unwrap_or_default();
        v.label = listed(&[&reading, &v.detail, &v.side]);
    }
    if v.value.is_none()
        && let Reading::Percent(x) = v.reading
    {
        v.value = Some(x);
    }
    v
}

// ---- the look's parts ------------------------------------------------------------------------

fn font(size: f32, family: &str) -> FontId {
    FontId::new(size, FontFamily::Name(family.into()))
}

/// The interface's face (Geist under Graphite), at `size`.
fn face(size: f32) -> FontId {
    font(size, "tahoma")
}

/// The details' small text.
const SMALL: f32 = 12.5;

fn small() -> FontId {
    face(SMALL)
}

/// Its Medium: the name, the tabs.
fn medium(size: f32) -> FontId {
    font(size, "geist-medium")
}

/// Figures that line up as they change (plan 05's `numbers` family).
fn figures(size: f32) -> FontId {
    font(size, crate::theme::NUMBERS)
}

fn ink() -> Color32 {
    winui::TEXT()
}

fn muted() -> Color32 {
    crate::theme::colors().muted
}

fn secondary() -> Color32 {
    crate::theme::colors().text_secondary
}

/// `s` with its ink ending at English x `right`.
fn draw_right(p: &egui::Painter, f: FontId, right: f32, base: f32, s: &str, c: Color32) -> Rect {
    let w = winui::text_width_font(p, f.clone(), s);
    winui::text_font(p, f, right - w, base, s, c)
}

/// A text drawn by hand, whole, for screen readers.
fn said_text(resp: &Response, text: &str) {
    if !text.is_empty() {
        winui::expose(resp, egui::Role::Label, &winui::literal(text), true, None);
    }
}

/// `s` from `x` to at most `right` (English x), cut with "..." and then whole on hover; its
/// right-click menu copies it, and screen readers read it whole.
#[allow(clippy::too_many_arguments)]
fn cell(
    ui: &Ui,
    p: &egui::Painter,
    f: FontId,
    x: f32,
    base: f32,
    right: f32,
    s: &str,
    c: Color32,
    salt: impl std::hash::Hash + std::fmt::Debug,
) -> Rect {
    let shown = winui::ellipsize(p, &f, s, (right - x).max(0.0));
    let rc = winui::text_font(p, f, x, base, &shown, c);
    said_text(&winui::copyable(ui, rc, salt, s, shown != s), s);
    rc
}

/// [`cell`] with its ink ending at `right`, starting no further out than `left`.
#[allow(clippy::too_many_arguments)]
fn cell_right(
    ui: &Ui,
    p: &egui::Painter,
    f: FontId,
    left: f32,
    base: f32,
    right: f32,
    s: &str,
    c: Color32,
    salt: impl std::hash::Hash + std::fmt::Debug,
) -> Rect {
    let shown = winui::ellipsize(p, &f, s, (right - left).max(0.0));
    let rc = draw_right(p, f, right, base, &shown, c);
    said_text(&winui::copyable(ui, rc, salt, s, shown != s), s);
    rc
}

/// A flat 28-point button showing only Graphite's `icon` in the secondary ink, its face under the
/// pointer (the hover token); `tip` (English) its name and its tooltip, under the pointer and on
/// keyboard focus.
fn icon_button(ui: &mut Ui, rc: Rect, icon: &str, tip: &str) -> Response {
    let id = egui::Id::unique(("progress-icon-button", ui.ctx().viewport_id(), icon));
    icon_button_as(ui, rc, id, icon, tip, false)
}

/// [`icon_button`] known as `id`: one of several with the same icon (the flyout's rows). `lit`: on
/// a row that is washed under the pointer itself, so its face is a step further, its icon in the
/// text's ink.
pub(crate) fn icon_button_as(
    ui: &mut Ui,
    rc: Rect,
    id: egui::Id,
    icon: &str,
    tip: &str,
    lit: bool,
) -> Response {
    let resp = ui.interact(rc, id, Sense::click());
    winui::focus_on_press(&resp);
    let tip = crate::i18n::t(tip);
    winui::expose(&resp, egui::Role::Button, tip, true, None);
    let p = ui.painter();
    let c = crate::theme::colors();
    let (face, hot_ink) = if lit {
        (c.button_pressed, ink())
    } else {
        (c.button_hot, secondary())
    };
    let hot = resp.hovered() || resp.has_focus();
    if hot {
        p.rect_filled(rc, WASH_R, face);
    }
    let glyph = Rect::from_center_size(rc.center(), vec2(14.0, 14.0));
    let ink = if hot { hot_ink } else { secondary() };
    crate::themeicons::paint_graphite_in(ui, p, icon, glyph, ink);
    winui::show_focus(ui, &resp, rc);
    winui::tip(resp, tip)
}

/// A quiet part's corners under the pointer.
const WASH_R: f32 = 7.0;

/// An Info value that is a button (the folder, the address): `icon` and `text` (`shown` of it)
/// from English `x`, its face under the pointer starting 6 before them. `name`: for screen
/// readers; `tip`: its tooltip.
#[allow(clippy::too_many_arguments)]
fn value_button(
    ui: &mut Ui,
    x: f32,
    y: f32,
    right: f32,
    icon: &str,
    text: &str,
    middle: bool,
    name: &str,
    tip: &str,
) -> Response {
    let p = ui.painter().clone();
    let at = x + 13.0 + QUIET_PAD;
    let f = small();
    let room = (right - QUIET_PAD - at).max(0.0);
    let shown = if middle {
        winui::ellipsize_middle(&p, &f, text, room)
    } else {
        winui::ellipsize(&p, &f, text, room)
    };
    let w = winui::text_width_font(&p, f.clone(), &shown);
    let rc = winui::rect(Rect::from_min_max(
        pos2(x - QUIET_PAD, y),
        pos2(at + w + QUIET_PAD, y + ROW_H),
    ));
    let id = egui::Id::unique(("progress-value-button", ui.ctx().viewport_id(), icon));
    let resp = ui.interact(rc, id, Sense::click());
    winui::focus_on_press(&resp);
    winui::expose(&resp, egui::Role::Button, &winui::literal(name), true, None);
    if tip != name {
        let described = tip.to_owned();
        resp.ctx
            .accesskit_node_builder(resp.id, |n| n.set_description(described));
    }
    if resp.hovered() || resp.has_focus() {
        p.rect_filled(rc, WASH_R, crate::theme::colors().button_hot);
    }
    let glyph = winui::rect(Rect::from_min_size(
        pos2(x, y + (ROW_H - 13.0) / 2.0),
        vec2(13.0, 13.0),
    ));
    crate::themeicons::paint_graphite_in(ui, &p, icon, glyph, muted());
    winui::text_font(&p, f, at, y + TEXT_BASE, &shown, ink());
    winui::show_focus(ui, &resp, rc);
    winui::tip(resp, tip)
}

/// A 12.5-point text's baseline in a [`ROW_H`] row.
const TEXT_BASE: f32 = 17.0;

// ---- the reading and the strip ---------------------------------------------------------------

/// The large reading.
#[derive(Clone, Debug, PartialEq)]
pub enum Reading {
    /// How far, with a size to take a share of.
    Percent(f64),
    /// No size: how much has come.
    Amount(u64),
    /// Nothing yet: the status word; or the state's own ("Sharing", "Done").
    Word(String),
    /// A step whose percent isn't known yet (a join, a check, a debrid service): a dash, not
    /// read out.
    Dash,
}

/// The reading's figure for a fraction: whole percents, one decimal below 10 (a torrent's 6.7),
/// rounded down so 100 shows only when it is all there.
pub fn reading_figure(frac: f64) -> String {
    // A hair over, so 0.29 × 100 (28.999...) reads 29.
    let pct = (frac * 100.0).clamp(0.0, 100.0) + 1e-9;
    if frac <= 0.0 {
        "0".to_owned()
    } else if pct < 10.0 {
        format!("{:.1}", (pct * 10.0).floor() / 10.0) // not translated: a number
    } else {
        format!("{}", pct.floor().min(100.0) as u32) // not translated: a number
    }
}

/// "2.38 of 5.80 GB": the amount so far and the size (the app's sizes), the unit said once when
/// both have it; the amount alone without a size.
pub fn so_far(done: u64, total: Option<u64>) -> String {
    let d = crate::model::size(done);
    let Some(t) = total.filter(|t| *t > 0).map(crate::model::size) else {
        return d;
    };
    let d = match (d.rsplit_once(' '), t.rsplit_once(' ')) {
        (Some((n, u)), Some((_, v))) if u == v => n.to_owned(),
        _ => d,
    };
    crate::i18n::fmt(
        // i18n: a download's detail line: {done} so far of {total}, as "2.38 of 5.80 GB"
        crate::i18n::t("{done} of {total}"),
        &[("done", &d), ("total", &t)],
    )
}

/// One segment of a file's strip, from the strip's start: its room from `x0` to `x1`, filled
/// to `fill`, with a tick there while it is still being written.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Part {
    pub x0: f32,
    pub x1: f32,
    pub fill: f32,
    pub tick: bool,
}

/// What the strip shows.
#[derive(Clone, Debug, PartialEq)]
pub enum Strip {
    /// A failed download (board 4): what came this far, the part missing hatched in the error
    /// colours.
    Broken(f32),
    /// At a debrid service (board 9): its progress this far, striped (it comes later).
    Striped(f32),
    /// Nothing known to show (a size not known).
    Empty,
    /// One fill this far: a video, a gallery, more than 48 segments; `after`: a
    /// step after the bytes (a check, a join) on its accent track.
    Plain { fraction: f32, after: bool },
    /// A file's segments.
    Segments(Vec<Part>),
    /// A torrent's pieces in columns, each lit by how much of it is in (0 to 1).
    Pieces(Vec<f32>),
}

/// A segment narrower than this has no gap and no tick: it runs on from its neighbour.
const MIN_PART: f32 = 5.0;
/// More segments than this make the strip one plain fill.
const MAX_PARTS: usize = 48;
/// The gap between segments, and the cursor's tick.
const PART_GAP: f32 = 2.0;
const TICK_W: f32 = 2.0;
/// A torrent's pieces: a column and the gap after it, at the least, and the gap.
const PIECE_W: f32 = 4.0;
const PIECE_GAP: f32 = 1.0;

/// A file's segments (`segments`: each one's start and bytes done, as drawn) across `width`
/// points of a file of `total` bytes: each as wide as its share of the file (from its start to
/// the next one's, as the engine splits the file), filled from its start as far as it has
/// come, a tick at its cursor while it is still being written. One narrower than `MIN_PART` (the
/// planner splits the last range near the end) has no gap on either side and no tick: it runs
/// on from its neighbour. None for more than 48: one plain fill then.
pub fn segment_parts(segments: &[(u64, f64)], total: u64, width: f32) -> Option<Vec<Part>> {
    if total == 0 || segments.is_empty() || segments.len() > MAX_PARTS {
        return None;
    }
    let mut s = segments.to_vec();
    s.sort_by_key(|g| g.0);
    let x = |b: u64| (b.min(total) as f64 / total as f64 * f64::from(width)) as f32;
    let end = |i: usize| s.get(i + 1).map_or(total, |n| n.0);
    let narrow = |i: usize| x(end(i)) - x(s[i].0) < MIN_PART;
    let parts = s
        .iter()
        .enumerate()
        .map(|(i, &(start, done))| {
            let (a, b) = (x(start), x(end(i)));
            let gap = i + 1 < s.len() && !narrow(i) && !narrow(i + 1);
            let x1 = if gap { b - PART_GAP } else { b };
            let share = (done / end(i).saturating_sub(start).max(1) as f64).clamp(0.0, 1.0) as f32;
            Part {
                x0: a,
                x1,
                fill: a + (x1 - a) * share,
                tick: share < 1.0 && !narrow(i),
            }
        })
        .collect();
    Some(parts)
}

/// What the strip, `width` wide, shows for this download (`drawn`: the fraction and the segments
/// as they glide, progress.rs's `Glide`).
fn strip_of(
    item: &Item,
    snap: Option<&Snapshot>,
    merging: Option<f64>,
    d: Option<&Details>,
    drawn: (f64, &[(u64, f64)]),
    no_size: bool,
    width: f32,
) -> Strip {
    if no_size {
        return Strip::Empty;
    }
    if let Some(f) = merging.or(super::finishing_fraction(snap)) {
        return Strip::Plain {
            fraction: f as f32,
            after: true,
        };
    }
    if let Some(d) = d.filter(|d| !d.pieces.is_empty()) {
        let cols = d.pieces.len().min((width / PIECE_W).max(1.0) as usize);
        return Strip::Pieces(
            (0..cols)
                .map(|c| super::piece_column(&d.pieces, c, cols))
                .collect(),
        );
    }
    if Kind::of(item) == Kind::File
        && let Some(total) = item.size.filter(|s| *s > 0)
        && let Some(parts) = segment_parts(drawn.1, total, width)
    {
        return Strip::Segments(parts);
    }
    Strip::Plain {
        fraction: drawn.0 as f32,
        after: false,
    }
}

/// The strip in `rc` (English), filled in the accent, or `grey` (stopped, waiting, failed,
/// done, a torrent's check: nothing moving, or nothing downloaded yet). Its ends are round.
fn paint_strip(p: &egui::Painter, rc: Rect, strip: &Strip, grey: bool) {
    let c = crate::theme::colors();
    let track = c.meter_track;
    let fill = if grey { muted() } else { c.progress_bar };
    let width = rc.width();
    let at = |x0: f32, x1: f32| {
        winui::rect(Rect::from_min_max(
            pos2(rc.left() + x0, rc.top()),
            pos2(rc.left() + x1.max(x0), rc.bottom()),
        ))
    };
    // From `x0` to `x1`, round where it is the strip's own end.
    let bar = |x0: f32, x1: f32, color: Color32| {
        if x1 - x0 < 0.25 {
            return;
        }
        let end = |on: bool| if on { STRIP_R as u8 } else { 0 };
        let (mut a, mut b) = (end(x0 <= 0.0), end(x1 >= width - 0.5));
        if winui::rtl() {
            std::mem::swap(&mut a, &mut b);
        }
        let round = egui::CornerRadius {
            nw: a,
            sw: a,
            ne: b,
            se: b,
        };
        p.rect_filled(at(x0, x1), round, color);
    };
    match strip {
        Strip::Broken(fraction) => {
            let x = width * fraction.clamp(0.0, 1.0);
            bar(0.0, x, fill);
            // The missing part: the error track, hatched at 135° (8 points a stripe, 4 of them
            // the hatch's), as the board's repeating gradient; short of the round end.
            bar(x, width, c.strip_error);
            let missing = at(x, (width - 1.0).max(x));
            let clip = p.with_clip_rect(missing.intersect(p.clip_rect()));
            let ink = Stroke::new(3.0, c.strip_error_hatch);
            let mut sx = missing.left() - STRIP_H;
            while sx < missing.right() {
                clip.line_segment(
                    [
                        pos2(sx, missing.bottom()),
                        pos2(sx + STRIP_H, missing.top()),
                    ],
                    ink,
                );
                sx += 8.0;
            }
        }
        Strip::Striped(fraction) => {
            bar(0.0, width, track);
            // 4 points of the accent, 2 of its track, as far as the service has come.
            let end = width * fraction.clamp(0.0, 1.0);
            let mut x = 0.0;
            while x < end {
                bar(x, (x + 4.0).min(end), fill);
                bar(x + 4.0, (x + 6.0).min(end), c.strip_accent);
                x += 6.0;
            }
        }
        Strip::Empty => bar(0.0, width, track),
        Strip::Plain { fraction, after } => {
            bar(0.0, width, if *after { c.strip_accent } else { track });
            bar(0.0, width * fraction.clamp(0.0, 1.0), fill);
        }
        Strip::Segments(parts) => {
            for part in parts {
                bar(part.x0, part.x1, track);
                bar(part.x0, part.fill, fill);
            }
            // The ticks over the fills, as high as the strip (the boards clip them to it).
            for part in parts.iter().filter(|g| g.tick) {
                let x = part.fill.min(part.x1 - TICK_W).max(part.x0);
                winui::solid(p, at(x, x + TICK_W), ink());
            }
        }
        Strip::Pieces(cols) => {
            let w = width / cols.len().max(1) as f32;
            for (i, lit) in cols.iter().enumerate() {
                let x = i as f32 * w;
                let end = if i + 1 == cols.len() {
                    width
                } else {
                    x + w - PIECE_GAP
                };
                // A column with nothing in still shows faintly (the board's 0.12).
                bar(x, end, fill.gamma_multiply(0.12 + 0.88 * lit));
            }
        }
    }
}

/// The reading as it is read out: "41%", "214.00 MB", a word; nothing for a dash.
fn spoken_reading(reading: &Reading) -> Option<String> {
    match reading {
        Reading::Percent(f) => Some(format!("{}%", reading_figure(*f))), // not translated: a percentage
        Reading::Amount(b) => Some(crate::model::size(*b)),
        Reading::Word(w) => Some(w.clone()),
        Reading::Dash => None,
    }
}

/// A reason's lines `w` wide: run together in up to three; longer, its text in two and its advice
/// in two (each cut with "..." when drawn, whole on hover), so what to do always shows.
fn reason_lines(p: &egui::Painter, reason: &Reason, w: f32) -> Vec<String> {
    let wrap = |s: &str| winui::wrap_lines_font(p, small(), s, w);
    let lines = wrap(&reason.whole());
    match &reason.advice {
        _ if lines.len() <= 3 => lines,
        Some(advice) => {
            let mut v = at_most(wrap(&reason.text), 2);
            v.extend(at_most(wrap(advice), 2));
            v
        }
        None => at_most(lines, 3),
    }
}

/// `lines` as a message shows them: as they are when they are few enough; else the first ones
/// and the rest joined in the last (cut with "..." when drawn, whole on hover).
pub fn at_most(mut lines: Vec<String>, n: usize) -> Vec<String> {
    if lines.len() > n && n > 0 {
        let rest = lines.split_off(n - 1).join(" ");
        lines.push(rest);
    }
    lines
}

/// How high the left part is to the end of what is said under its strip (`said`: how many lines
/// each reason takes), its graph under that.
fn left_height(said: &[usize], graph: bool) -> f32 {
    let end = said
        .iter()
        .fold(STRIP_END, |y, n| y + ROW_GAP + *n as f32 * REASON_LINE);
    if graph {
        end + GRAPH_TOP + GRAPH_H
    } else {
        end
    }
}

/// The left part in a column `w` wide from `o` (but the graph): the reading with its detail beside
/// it and what is at the row's end, the strip (one progress value for screen readers, its parts
/// hidden from them), and `said` under it, each read out at once where it is an error.
fn paint_state(
    ui: &Ui,
    p: &egui::Painter,
    o: Pos2,
    w: f32,
    view: &StateView,
    strip: &Strip,
    said: &[Reason],
) {
    let (x, right) = (o.x, o.x + w);
    let base = o.y + READ_BASE;
    // What is at the row's end first, then the reading: the detail has the room between.
    let end = if view.side.is_empty() {
        right
    } else {
        let f = figures(13.0);
        let left = x + w / 2.0;
        cell_right(
            ui,
            p,
            f,
            left,
            base,
            right,
            &view.side,
            secondary(),
            "progress-side",
        )
        .left()
            - 14.0
    };
    let number = match view.tone {
        Tone::Ink => ink(),
        Tone::Quiet => secondary(),
        Tone::Error => winui::ERROR(),
    };
    let reading = match &view.reading {
        Reading::Word(s) => cell(
            ui,
            p,
            medium(28.0),
            x,
            base,
            end,
            s,
            number,
            "progress-reading",
        ),
        Reading::Dash => winui::text_font(p, figures(28.0), x, base, "-", muted()), // not translated: a dash
        number_of => {
            let s = spoken_reading(number_of).unwrap_or_default();
            cell(
                ui,
                p,
                figures(28.0),
                x,
                base,
                end,
                &s,
                number,
                "progress-reading",
            )
        }
    };
    let from = winui::rect(reading).right() + 14.0;
    if !view.detail.is_empty() && end - from > 12.0 {
        let f = figures(SMALL);
        let shown = if view.path {
            winui::ellipsize_middle(p, &f, &view.detail, end - from)
        } else {
            winui::ellipsize(p, &f, &view.detail, end - from)
        };
        let rc = winui::text_font(p, f, from, base, &shown, secondary());
        let cut = shown != view.detail;
        let resp = winui::copyable(ui, rc, "progress-detail", &view.detail, cut);
        said_text(&resp, &view.detail);
    }

    let rc = Rect::from_min_size(pos2(x, o.y + STRIP_Y), vec2(w, STRIP_H));
    paint_strip(p, rc, strip, view.grey);
    let id = egui::Id::unique(("progress-strip", ui.ctx().viewport_id()));
    let resp = ui.interact(winui::rect(rc), id, Sense::hover());
    winui::expose_value(&resp, egui::Role::ProgressIndicator, &view.label, true);
    // i18n: a download's progress strip, for screen readers
    let name = crate::i18n::t("Progress").to_owned();
    let value = view.value;
    resp.ctx.accesskit_node_builder(resp.id, |n| {
        n.set_label(name);
        if let Some(f) = value {
            n.set_numeric_value((f * 100.0).clamp(0.0, 100.0));
            n.set_min_numeric_value(0.0);
            n.set_max_numeric_value(100.0);
        }
    });

    let mut y = o.y + STRIP_END;
    for (k, reason) in said.iter().enumerate() {
        y += ROW_GAP;
        let whole = reason.whole();
        let color = if reason.error {
            winui::ERROR()
        } else {
            secondary()
        };
        let lines = reason_lines(p, reason, w);
        let (mut rc, mut cut) = (Rect::NOTHING, false);
        for (n, line) in lines.iter().enumerate() {
            let base = y + n as f32 * REASON_LINE + 13.0;
            let shown = winui::ellipsize(p, &small(), line, w);
            rc = rc.union(winui::text_font(p, small(), x, base, &shown, color));
            cut |= shown != *line;
        }
        let read = winui::copyable(ui, rc, ("progress-reason", k), &whole, cut);
        let role = if reason.error {
            egui::Role::Alert
        } else {
            egui::Role::Label
        };
        winui::expose(&read, role, &winui::literal(&whole), true, None);
        y += lines.len() as f32 * REASON_LINE;
    }
}

/// A fact's key at the start of its row, naming the box or list after it.
fn key(ui: &Ui, p: &egui::Painter, o: Pos2, y: f32, label: &str) {
    let text = crate::i18n::t(label);
    winui::caption_font(p, small(), o.x, o.y + y + TEXT_BASE, text, muted());
    let rc = Rect::from_min_size(o + vec2(0.0, y), vec2(KEY_W, ROW_H));
    winui::readable(ui, winui::rect(rc), ("dock-key", label), text);
}

/// `url` as the From row shows it: without its scheme and its query.
fn short_address(url: &url::Url) -> String {
    let s = url.as_str();
    let s = s.split_once("://").map_or(s, |(_, rest)| rest);
    s.split(['?', '#']).next().unwrap_or(s).to_owned()
}

/// The dock's Info, `w` wide from `o`: the facts `rows`. The action asked for (the folder or copy
/// buttons).
#[allow(clippy::too_many_arguments)]
fn fact_rows(
    pr: &mut Progress,
    ui: &mut Ui,
    p: &egui::Painter,
    o: Pos2,
    w: f32,
    item: &Item,
    d: Option<&Details>,
    rows: &[Fact],
) -> Action {
    let mut action = Action::None;
    let right = o.x + w;
    let x = o.x + VALUE_X;
    let snap = item.snap.as_ref();
    let st = d.and_then(|d| d.stats.as_ref());
    for (k, &fact) in rows.iter().enumerate() {
        let y = k as f32 * (ROW_H + FACT_GAP);
        let base = o.y + y + TEXT_BASE;
        let text = |s: &str, numbers: bool, salt: &str| {
            let f = if numbers { figures(SMALL) } else { small() };
            cell(ui, p, f, x, base, right, s, ink(), salt);
        };
        match fact {
            Fact::Saved => {
                // i18n: label in a download's details: the folder the download is saved in
                key(ui, p, o, y, crate::i18n::mark("Saved to"));
                let folder = match &item.torrent {
                    Some(spec) => spec.folder.clone(),
                    None => item
                        .dest
                        .parent()
                        .map(|f| f.to_path_buf())
                        .unwrap_or_default(),
                };
                let path = crate::dialogs::display_path(&folder);
                let name = crate::i18n::fmt(
                    // i18n: a download's folder in its details, a button: shows the download in its folder; {folder} the folder's path
                    crate::i18n::t("Open folder: {folder}"),
                    &[("folder", &crate::i18n::ltr(&path))],
                );
                let icon = "cat-folder-open";
                let resp = value_button(ui, x, o.y + y, right, icon, &path, true, &name, &name);
                if resp.clicked() {
                    action = Action::OpenFolder;
                }
                winui::copy_menu_only(&resp, &path);
            }
            Fact::Source => {
                // i18n: label in a download's details: where the download comes from (its address)
                key(ui, p, o, y, crate::i18n::mark("From"));
                if let Some(spec) = &item.torrent {
                    // i18n: a torrent's From row in its details, a button: it comes from a magnet link, which the button copies
                    let label = crate::i18n::t("Magnet link");
                    let tip = crate::i18n::fmt(
                        // i18n: tooltip on a torrent's From row: {hash} = the torrent's info hash
                        crate::i18n::t("Info hash {hash}"),
                        &[("hash", &crate::i18n::ltr(&spec.hash))],
                    );
                    let name = crate::i18n::t("Copy magnet link");
                    let at = o.y + y;
                    if value_button(ui, x, at, right, "gx-copy", label, false, name, &tip).clicked()
                    {
                        action = Action::Torrent(TorrentCmd::CopyMagnet);
                    }
                } else if item.remote.is_some() {
                    // Its files come from a debrid service: no address of its own to copy.
                    let service = pr.service.as_deref().unwrap_or_else(|| {
                        // i18n: the From row of a download whose debrid account was removed from Options
                        crate::i18n::t("A debrid service")
                    });
                    text(service, false, "from-service");
                } else {
                    let shown = crate::i18n::ltr(&short_address(&item.url));
                    let whole = crate::i18n::ltr(item.url.as_str());
                    let name = crate::i18n::t("Copy address");
                    let at = o.y + y;
                    if value_button(ui, x, at, right, "gx-copy", &shown, false, name, &whole)
                        .clicked()
                    {
                        action = Action::CopyAddress;
                    }
                }
            }
            Fact::Server => {
                // i18n: label before where a download's server is (its country and round trip)
                key(ui, p, o, y, crate::i18n::mark("Server"));
                // Where its server is (#140), as the running download sees it, else as its
                // last run did.
                let seen = snap
                    .and_then(|s| s.server.as_ref())
                    .map(crate::whereis::Seen::from)
                    .or_else(|| item.server.clone());
                crate::whereis::line(
                    ui,
                    x,
                    base,
                    right,
                    seen.as_ref(),
                    &format!("progress-{}", item.id),
                );
            }
            Fact::CanResume => {
                // i18n: label in a download's details: whether the server lets a stopped download continue (Yes / No)
                key(ui, p, o, y, crate::i18n::mark("Can resume"));
                let v = match item.resumable {
                    Some(true) => crate::i18n::t("Yes"),
                    Some(false) => crate::i18n::t("No"),
                    None => "",
                };
                text(v, false, "can-resume");
            }
            Fact::Format => {
                // i18n: label in a video's details: the kind of file it makes
                key(ui, p, o, y, crate::i18n::mark("Format"));
                text(&format_of(item), false, "format");
            }
            Fact::By => {
                // i18n: label in a video's details: the program that downloads it
                key(ui, p, o, y, crate::i18n::mark("Downloaded by"));
                let why = pr.sample_helper.clone().or_else(|| item.video_helper());
                let by = match (&why, item.gallery.is_some()) {
                    (Some(why), _) => super::helper_line(why),
                    // i18n: a gallery's "Downloaded by" row: the helper program that downloads it
                    (None, true) => crate::i18n::t("gallery-dl").to_owned(),
                    // i18n: a video's "Downloaded by" row: Grabbit downloads its streams itself
                    (None, false) => crate::i18n::t("Grabbit").to_owned(),
                };
                text(&by, false, "by");
            }
            Fact::Peers => {
                key(ui, p, o, y, crate::i18n::mark("Peers"));
                let peers = st.map_or(String::new(), |s| {
                    crate::i18n::fmt(
                        // i18n: {live} = peers connected now; {known} = peers heard of
                        crate::i18n::t("{live} connected, {known} known"),
                        &[
                            ("live", &crate::i18n::grouped(s.peers_live as u64)),
                            ("known", &crate::i18n::grouped(s.peers_seen as u64)),
                        ],
                    )
                });
                text(&peers, true, "peers");
            }
            Fact::Sent => {
                // What it sent in all its runs (#39; librqbit counts only this one).
                // i18n: how much was sent to other peers
                key(ui, p, o, y, crate::i18n::mark("Sent"));
                let sent = item.torrent.as_ref().map_or(0, |t| t.uploaded);
                text(&crate::model::size(sent), true, "sent");
            }
            Fact::Ratio => {
                // i18n: label in a torrent's details: sent divided by received
                key(ui, p, o, y, crate::i18n::mark("Ratio"));
                let sent = item.torrent.as_ref().map_or(0, |t| t.uploaded);
                let done = st.map_or(item.downloaded, |s| s.done);
                text(
                    &crate::torrents::share_ratio_text(sent, done),
                    true,
                    "ratio",
                );
            }
            Fact::Pieces => {
                key(ui, p, o, y, crate::i18n::mark("Pieces"));
                let pieces = d.map_or(String::new(), |d| pieces_line(&d.pieces, d.piece_length));
                text(&pieces, true, "pieces");
            }
            Fact::Limit if item.torrent.is_some() => limits(pr, ui, p, o, w, Limits::Both, y),
            Fact::Limit => limits(pr, ui, p, o, w, Limits::Down, y),
            Fact::UpLimit => limits(pr, ui, p, o, w, Limits::Up, y),
            Fact::Remember => remember(pr, ui, x, o.y + y, right),
            Fact::WhenDone => when_done(pr, ui, p, o, w, item.torrent.is_some(), y),
        }
    }
    action
}

/// The Pieces row: "98 of 1,470, 512.00 KB each", the exact count the strip can't show (a
/// torrent stuck on its last piece shows it).
pub fn pieces_line(pieces: &[bool], piece_length: u32) -> String {
    crate::i18n::fmt(
        // i18n: a torrent's Pieces row: {have} and {total} = numbers of pieces; {size} = one piece's size
        crate::i18n::t("{have} of {total}, {size} each"),
        &[
            (
                "have",
                &crate::i18n::grouped(pieces.iter().filter(|b| **b).count() as u64),
            ),
            ("total", &crate::i18n::grouped(pieces.len() as u64)),
            ("size", &crate::model::size(u64::from(piece_length))),
        ],
    )
}

/// A video's Format row: its file's kind, and whether its picture and sound are joined at the
/// end (a selector of two streams); a gallery's pictures.
fn format_of(item: &Item) -> String {
    let Some(video) = &item.video else {
        // i18n: a gallery's Format row in its details
        return crate::i18n::t("Pictures").to_owned();
    };
    let kind = std::path::Path::new(&item.file_name)
        .extension()
        .map(|e| e.to_string_lossy().to_uppercase())
        .unwrap_or_default();
    if video.selector.contains('+') && kind.is_empty() {
        // i18n: a video's Format row when its file's kind isn't known yet: its picture and sound come apart and are joined when both are in
        crate::i18n::t("Picture and sound joined at the end").to_owned()
    } else if video.selector.contains('+') {
        crate::i18n::fmt(
            // i18n: a video's Format row: {kind} = its file's kind (MP4); its picture and sound come apart and are joined when both are in
            crate::i18n::t("{kind}, picture and sound joined at the end"),
            &[("kind", &kind)],
        )
    } else {
        kind
    }
}

/// Which limits a Limit row sets.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Limits {
    /// The download's.
    Down,
    /// A torrent's, and what it sends to others.
    Both,
    /// A sharing torrent's: only what it sends.
    Up,
}

/// A check box in an Info row, its caption (English) from `x`: up to `right`.
fn row_checkbox(
    ui: &mut Ui,
    x: f32,
    y: f32,
    right: f32,
    on: &mut bool,
    label: &str,
    enabled: bool,
) -> Response {
    winui::checkbox_until(ui, pos2(x, y + 7.0), on, label, enabled, Some(right))
}

/// Remember for this file at `x`, `y`: with the limit it is about, so greyed while that is off. A
/// change is reported to the app.
fn remember(pr: &mut Progress, ui: &mut Ui, x: f32, y: f32, right: f32) {
    let was = pr.remember;
    // i18n: a download's check box beside its speed limit: keep the limit when the download stops and resumes
    let label = crate::i18n::mark("Remember for this file");
    let resp = row_checkbox(ui, x, y, right, &mut pr.remember, label, pr.limiter);
    // i18n: tooltip of "Remember for this file" in a download's details
    let tip = crate::i18n::t("Keeps this limit when the download stops and resumes.");
    winui::tip(resp, tip);
    if was != pr.remember {
        report_limit(pr);
    }
}

/// The download's limit as its row has it, for the app. An empty or zero rate isn't "unlimited"
/// while the box is ticked: the limit stays as it was until a rate is typed.
fn report_limit(pr: &mut Progress) {
    let kb: u64 = pr.limit_kb.parse().unwrap_or(0);
    if !(pr.limiter && kb == 0) {
        pr.pending_limit = Some((pr.limiter.then_some(kb * 1024), pr.remember));
    }
}

/// A limit's text box, and its height.
const LIMIT_W: f32 = 52.0;
const LIMIT_H: f32 = 24.0;

/// The Limit row (the old Speed Limiter tab's, plan 13b) at `y`, `w` wide from `o`: this
/// download's limit with Remember for this file after it; a torrent's limit and its upload
/// limit (a sharing one's alone). Reported to the app as typed.
fn limits(
    pr: &mut Progress,
    ui: &mut Ui,
    p: &egui::Painter,
    o: Pos2,
    w: f32,
    which: Limits,
    y: f32,
) {
    // i18n: label in a download's details: its speed limit
    key(ui, p, o, y, crate::i18n::mark("Limit"));
    // A typed rate applies once typed (focus leaves, Enter), not at each digit (typing 100 would
    // throttle to 1, then 10 KB/s on the way). A rate a screen reader or UI Automation sets (Set
    // value) applies at once: there is no typing to wait for, and often no focus to leave.
    let typed = |ui: &Ui, rate_box: &egui::Response| {
        rate_box.lost_focus()
            || (rate_box.has_focus() && winui::enter_pressed(ui))
            || winui::value_set_by_assistive(rate_box)
    };
    // A box's name: what its check box says isn't enough on its own.
    let called = |b: &Response, name: &str| {
        let name = crate::i18n::t(name).to_owned();
        b.ctx.accesskit_node_builder(b.id, |n| n.set_label(name));
    };
    let top = o.y + y;
    let right = o.x + w;
    let edit = |x: f32| {
        winui::rect(Rect::from_min_size(
            pos2(x, top + (ROW_H - LIMIT_H) / 2.0),
            vec2(LIMIT_W, LIMIT_H),
        ))
    };
    let unit = |x: f32, on: bool| {
        // i18n: unit after a speed limit box: kilobytes per second
        let kbs = crate::i18n::t("KB/s");
        let color = if on { secondary() } else { super::disabled() };
        winui::text_font(p, small(), x, top + TEXT_BASE, kbs, color);
        x + winui::text_width_font(p, small(), kbs).ceil()
    };
    // A check box, its text box after it: where that is.
    let after = |x: f32, label: &str| winui::checkbox_caption_end(p, x, label).ceil() + FACT_GAP;
    let mut x = o.x + VALUE_X;
    if which != Limits::Up {
        let was_on = pr.limiter;
        let label = if which == Limits::Both {
            // i18n: a torrent's Limit row: the download limit's check box (then the upload one, "Up")
            crate::i18n::mark("Down")
        } else {
            // i18n: a download's Limit row: the check box before its speed limit box
            crate::i18n::mark("Limit to")
        };
        let box_x = after(x, label);
        row_checkbox(ui, x, top, box_x, &mut pr.limiter, label, true);
        let b = winui::edit_right(ui, edit(box_x), &mut pr.limit_kb, pr.limiter);
        called(
            &b,
            if which == Limits::Both {
                // i18n: a torrent's download limit box, for screen readers
                crate::i18n::mark("Download limit in KB/s")
            } else {
                // i18n: a download's speed limit box, for screen readers
                crate::i18n::mark("Limit in KB/s")
            },
        );
        pr.limit_kb.retain(|c| c.is_ascii_digit());
        if was_on != pr.limiter || (pr.limiter && typed(ui, &b)) {
            report_limit(pr);
        }
        let kb: u64 = pr.limit_kb.parse().unwrap_or(0);
        let now = (pr.limiter && kb > 0).then_some(Draft::Down(kb * 1024, pr.remember));
        draft(pr, &b, now);
        x = box_x + LIMIT_W;
        if which == Limits::Down {
            let end = unit(x + FACT_GAP, pr.limiter);
            remember(pr, ui, end + COMMAND_GAP, top, right);
            return;
        }
        x += COMMAND_GAP;
    }
    let was_up = pr.up_on;
    // i18n: a torrent's Limit row: the upload limit's check box (a limit for what it sends to others)
    let label = crate::i18n::mark("Up");
    let box_x = after(x, label);
    row_checkbox(ui, x, top, box_x, &mut pr.up_on, label, true);
    let b = winui::edit_right(ui, edit(box_x), &mut pr.up_kb, pr.up_on);
    // i18n: a torrent's upload limit box, for screen readers
    called(&b, crate::i18n::mark("Upload limit in KB/s"));
    pr.up_kb.retain(|c| c.is_ascii_digit());
    let kb: u64 = pr.up_kb.parse().unwrap_or(0);
    if (was_up != pr.up_on || (pr.up_on && typed(ui, &b))) && !(pr.up_on && kb == 0) {
        pr.pending_upload = Some(pr.up_on.then_some(kb * 1024));
    }
    let now = (pr.up_on && kb > 0).then_some(Draft::Up(kb * 1024));
    draft(pr, &b, now);
    let on = pr.up_on || (which == Limits::Both && pr.limiter);
    unit(box_x + LIMIT_W + FACT_GAP, on);
}

/// What limit box `b` holds while it is typed in (`now`, None for no rate); nothing once it is
/// left, where it is reported.
fn draft(pr: &mut Progress, b: &Response, now: Option<Draft>) {
    // egui's focus, which outlives Grabbit's window being in front (`Response::has_focus` is
    // false behind another program's).
    if b.ctx.memory(|m| m.has_focus(b.id)) {
        pr.draft = now.map(|d| (b.id, d));
        pr.draft_pass = b.ctx.cumulative_pass_nr();
    } else if pr.draft.is_some_and(|(id, _)| id == b.id) {
        pr.draft = None;
    }
}

/// When done's list at `y`; after it "Then keeps sharing" with its first two choices for a torrent
/// that will, or "Force apps to close" with Shut down, Sleep and Hibernate.
fn when_done(
    pr: &mut Progress,
    ui: &mut Ui,
    p: &egui::Painter,
    o: Pos2,
    w: f32,
    torrent: bool,
    y: f32,
) {
    // i18n: label in a download's details: what happens when the download finishes
    let caption = crate::i18n::mark("When done");
    key(ui, p, o, y, caption);
    let (x, top, right) = (o.x + VALUE_X, o.y + y, o.x + w);
    // As wide as its widest choice, the check box after it whole.
    let list_w = winui::combo_fit_width(p, &WHEN_DONE, 120.0, 190.0);
    let (mut choice, mut force) = pr.when;
    // The download's own: the dock shows one after another.
    let id = format!("progress-when-done-{}", pr.id);
    let rc = winui::rect(Rect::from_min_size(pos2(x, top), vec2(list_w, ROW_H)));
    if let Some(i) = winui::combo_light(ui, rc, &WHEN_DONE, choice, true, &id) {
        choice = i;
        pr.pending_when = Some(Action::WhenDone { choice, force });
    }
    let name = crate::i18n::fmt(
        // i18n: a drop-down list's name for screen readers: {name} its label ("When done"), {value} the choice
        crate::i18n::t("{name}: {value}"),
        &[
            ("name", crate::i18n::t(caption)),
            ("value", crate::i18n::t(WHEN_DONE[choice.min(5)])),
        ],
    );
    let button = winui::combo_light_focus(ui, &id);
    ui.ctx()
        .accesskit_node_builder(button, |n| n.set_label(name));
    let after = x + list_w + 12.0;
    if torrent && pr.keep_sharing && choice <= 1 {
        // i18n: beside a torrent's When done choice: it goes on sharing after it finishes
        let text = crate::i18n::t("Then keeps sharing");
        let base = top + TEXT_BASE;
        cell(
            ui,
            p,
            small(),
            after,
            base,
            right,
            text,
            muted(),
            "keeps-sharing",
        );
    }
    // i18n: after When done's Shut down, Sleep or Hibernate: don't let other programs delay it
    let label = crate::i18n::mark("Force apps to close");
    if choice >= 3 && row_checkbox(ui, after, top, right, &mut force, label, true).clicked() {
        pr.pending_when = Some(Action::WhenDone { choice, force });
    }
}

// ---- the speed graph --------------------------------------------------------------------------

/// The last minute of a download's speed for the dock's graph (plan 13): one reading a second, 60
/// at most, kept while the dock is on it and never saved.
#[derive(Default)]
pub struct Sampler {
    readings: VecDeque<f64>,
    /// When the last reading was taken (egui's clock, seconds).
    last: Option<f64>,
}

impl Sampler {
    pub const KEPT: usize = 60;

    /// The longest gap between readings (seconds) filled with the next one's rate: out of sight
    /// the app's clock runs every 2 s.
    const SPAN: f64 = 3.0;

    /// The download's `rate` (bytes a second) at `now` (seconds): kept when a second has gone
    /// since the last reading. The seconds missed in between read as this one, or 0 after a
    /// longer gap (the computer slept); the clock moves by whole seconds, so the readings don't
    /// drift.
    pub fn feed(&mut self, now: f64, rate: f64) {
        if let Some(last) = self.last {
            let gone = (now - last).floor();
            if gone < 1.0 {
                return;
            }
            let missed = if gone <= Self::SPAN {
                rate.max(0.0)
            } else {
                0.0
            };
            for _ in 0..((gone as usize) - 1).min(Self::KEPT) {
                self.push(missed);
            }
            self.last = Some(last + gone);
        } else {
            self.last = Some(now);
        }
        self.push(rate.max(0.0));
    }

    fn push(&mut self, rate: f64) {
        if self.readings.len() == Self::KEPT {
            self.readings.pop_front();
        }
        self.readings.push_back(rate);
    }

    /// A minute of readings round `rate`, for a made-up download's picture.
    pub fn sample(rate: f64) -> Sampler {
        let wave = |k: usize| 1.0 + 0.12 * ((k as f64) * 0.7).sin() - 0.08 * ((k % 7) as f64 / 7.0);
        Sampler {
            readings: (0..Self::KEPT).map(|k| rate * wave(k)).collect(),
            last: None,
        }
    }

    /// Oldest first.
    pub fn readings(&self) -> &VecDeque<f64> {
        &self.readings
    }
}

/// The speed graph, `w` wide from `o`: the last 60 s as an area in the accent on a baseline, the
/// limit holding it back as a dashed line, its caption and the limit over it; its summary for
/// screen readers.
fn graph(ui: &Ui, p: &egui::Painter, o: Pos2, w: f32, pr: &Progress) {
    let c = crate::theme::colors();
    let limit = pr.limit;
    let cap = limit.map(|l| l.rate() as f64);
    let f = figures(11.5);
    let base = o.y - 4.0;
    // i18n: the speed graph's caption in a download's details
    let title = crate::i18n::t("Speed, last 60 s");
    let from = winui::text_font(p, f.clone(), o.x, base, title, muted());
    if let Some(l) = limit {
        let text = crate::i18n::fmt(
            // i18n: at the end of the speed graph's caption: {rate} = the speed limit
            crate::i18n::t("limit {rate}"),
            &[("rate", &limit_text(l))],
        );
        let left = winui::rect(from).right() + 12.0;
        let rc = cell_right(ui, p, f, left, base, o.x + w, &text, muted(), "graph-limit");
        // Whose limit it is: this download's, or the one all downloads share.
        let id = egui::Id::unique(("graph-limit-tip", ui.ctx().viewport_id()));
        ui.interact(rc, id, Sense::hover()).on_hover_text(l.tip());
    }
    let rc = winui::rect(Rect::from_min_size(o, vec2(w, GRAPH_H)));
    let floor = Rect::from_min_max(pos2(rc.left(), rc.bottom() - 1.0), rc.max);
    winui::solid(p, floor, c.grid);
    let readings = pr.speed.readings();
    let peak = readings.iter().copied().fold(0.0, f64::max);
    // The higher of the peak and the limit 4 points under the graph's top.
    let scale = peak.max(cap.unwrap_or(0.0));
    let y_of = |v: f64| {
        if scale > 0.0 {
            rc.bottom() - 1.0 - (v / scale) as f32 * (GRAPH_H - 5.0)
        } else {
            rc.bottom() - 1.0
        }
    };
    if let Some(l) = cap {
        let y = y_of(l);
        p.extend(egui::Shape::dashed_line(
            &[pos2(rc.left(), y), pos2(rc.right(), y)],
            Stroke::new(1.0, muted()),
            4.0,
            4.0,
        ));
    }
    let n = readings.len();
    if n > 1 {
        let step = w / (Sampler::KEPT - 1) as f32;
        let points: Vec<Pos2> = readings
            .iter()
            .enumerate()
            .map(|(k, v)| pos2(rc.right() - (n - 1 - k) as f32 * step, y_of(*v)))
            .collect();
        let mut area = egui::Mesh::default();
        for (k, q) in points.iter().enumerate() {
            area.colored_vertex(*q, c.strip_accent);
            area.colored_vertex(pos2(q.x, rc.bottom() - 1.0), c.strip_accent);
            if k > 0 {
                let i = 2 * k as u32;
                area.add_triangle(i - 2, i - 1, i);
                area.add_triangle(i - 1, i, i + 1);
            }
        }
        p.add(egui::Shape::mesh(area));
        p.add(egui::Shape::line(points, Stroke::new(1.6, c.progress_bar)));
    }
    let id = egui::Id::unique(("progress-graph", ui.ctx().viewport_id()));
    let resp = ui.interact(rc, id, Sense::hover());
    let summary = graph_summary(readings, limit);
    winui::expose(&resp, egui::Role::Image, &summary, true, None);
}

/// A limit as the graph says it: "3.50 MB/s", "512.00 KB/s".
fn limit_text(l: crate::model::Limit) -> String {
    format!("{}/s", crate::model::size(l.rate())) // not translated: as `size` writes it
}

/// What the speed graph says to a screen reader: about how fast the last minute was.
fn graph_summary(readings: &VecDeque<f64>, limit: Option<crate::model::Limit>) -> String {
    let mean = readings.iter().sum::<f64>() / readings.len().max(1) as f64;
    let rate = crate::model::rate(mean);
    match limit {
        Some(l) => crate::i18n::fmt(
            // i18n: the speed graph for screen readers: {rate} the speed over the last minute, {limit} the speed limit
            crate::i18n::t("Speed over the last 60 seconds, about {rate}, under the {limit} limit"),
            &[("rate", &rate), ("limit", &limit_text(l))],
        ),
        None => crate::i18n::fmt(
            // i18n: the speed graph for screen readers: {rate} the speed over the last minute
            crate::i18n::t("Speed over the last 60 seconds, about {rate}"),
            &[("rate", &rate)],
        ),
    }
}

// ---- the right part's tables and tabs ----------------------------------------------------------

/// A table's column: its title (English), its width (0: the room left), its text at its end.
struct Col {
    title: &'static str,
    w: f32,
    end: bool,
}

/// A table's cell: its text, its colour, in figures or not.
type Cell = (String, Color32, bool);

/// The room between a table's columns, and either side of them in its frame.
const COL_GAP: f32 = 10.0;
const TABLE_PAD: f32 = 10.0;
/// What a table's scroll bar takes from its columns.
const TABLE_BAR: f32 = 6.0;

/// A table of the right part, `w` wide from `o`: a frame, its column titles' row, then its rows,
/// [`ROWS`] at once, scrolled by the wheel and a thin bar at its end under the titles. `name`
/// (English): what it is to screen readers, its rows and cells with it. `checks`: a box before
/// each row (a torrent's Files, the first column's); the row whose box was clicked. And where the
/// table ends.
#[allow(clippy::too_many_arguments)]
fn table(
    ui: &mut Ui,
    o: Pos2,
    w: f32,
    name: &str,
    cols: &[Col],
    rows: &[Vec<Cell>],
    checks: Option<&[bool]>,
) -> (Option<usize>, f32) {
    let shown = rows.len().clamp(1, ROWS);
    let frame = Rect::from_min_size(o, vec2(w, 2.0 * FRAME + (1 + shown) as f32 * ROW_H));
    // Where it is scrolled to is its download's (the dock's pane is).
    let key = ("progress-table", name, winui::pane_id());
    let key = egui::Id::unique((key, ui.ctx().viewport_id()));
    let whole = ui.interact(winui::rect(frame), key.with("table"), Sense::hover());
    winui::expose(&whole, egui::Role::Table, crate::i18n::t(name), true, None);
    whole.ctx.accesskit_node_builder(whole.id, |n| {
        n.set_row_count(rows.len() + 1);
        n.set_column_count(cols.len());
    });
    let mut table_ui = ui.new_child(
        egui::UiBuilder::new()
            .id_salt(key)
            .max_rect(winui::rect(frame))
            .accessibility_parent(whole.id),
    );
    let p = ui.painter().clone();
    let line = crate::theme::colors().header_line;
    p.rect_stroke(
        winui::rect(frame),
        8.0,
        Stroke::new(FRAME, line),
        egui::StrokeKind::Inside,
    );

    // The scroll bar's room, where there is one: it is never over the last column.
    let bar = if rows.len() > shown { TABLE_BAR } else { 0.0 };
    let inner = w - 2.0 * TABLE_PAD - bar;
    let fixed: f32 = cols.iter().map(|c| c.w).sum::<f32>() + COL_GAP * (cols.len() - 1) as f32;
    let mut x = o.x + TABLE_PAD;
    let spans: Vec<(f32, f32)> = cols
        .iter()
        .map(|c| {
            let w = if c.w > 0.0 { c.w } else { inner - fixed };
            let span = (x, x + w);
            x += w + COL_GAP;
            span
        })
        .collect();
    // A row's node (`n`: its place, the titles' row first), its cells' parent.
    let row_ui = |table_ui: &mut Ui, n: usize, top: f32, said: String| {
        let rc = winui::rect(Rect::from_min_size(pos2(o.x, top), vec2(w, ROW_H)));
        let id = key.with(("row", n));
        table_ui.interact(rc, id, Sense::hover());
        table_ui.ctx().accesskit_node_builder(id, |node| {
            node.set_role(egui::Role::Row);
            node.set_label(said);
            node.set_row_index(n);
        });
        let mut row = table_ui.new_child(
            egui::UiBuilder::new()
                .id_salt(id)
                .max_rect(rc)
                .accessibility_parent(id),
        );
        row.set_clip_rect(rc.intersect(table_ui.clip_rect()));
        row
    };
    // One cell: its text cut with "...", whole on hover, its menu copies it.
    let paint_cell = |row: &Ui, k: usize, top: f32, cell: &Cell, role: egui::Role| {
        let ((a, b), (s, color, nums)) = (spans[k], cell);
        let f = if *nums { figures(12.0) } else { face(12.0) };
        let p = row.painter();
        let fitted = winui::ellipsize(p, &f, s, (b - a).max(0.0));
        let base = top + TEXT_BASE;
        if cols[k].end {
            draw_right(p, f, b, base, &fitted, *color);
        } else {
            winui::text_font(p, f, a, base, &fitted, *color);
        }
        let rc = winui::rect(Rect::from_min_max(pos2(a, top), pos2(b, top + ROW_H)));
        let resp = winui::copyable(row, rc, ("cell", k), s, fitted != *s);
        let said = s.clone();
        row.ctx().accesskit_node_builder(resp.id, |n| {
            n.set_role(role);
            n.set_label(said);
            n.set_column_index(k);
        });
    };

    let head = o.y + FRAME;
    let titles: Vec<&str> = cols.iter().map(|c| crate::i18n::t(c.title)).collect();
    let row = row_ui(&mut table_ui, 0, head, listed(&titles));
    for (k, title) in titles.iter().enumerate().filter(|(_, t)| !t.is_empty()) {
        let cell = ((*title).to_owned(), muted(), false);
        paint_cell(&row, k, head, &cell, egui::Role::ColumnHeader);
    }
    let rule = Rect::from_min_size(
        pos2(o.x + FRAME, head + ROW_H - 1.0),
        vec2(w - 2.0 * FRAME, 1.0),
    );
    winui::solid(&p, winui::rect(rule), line);

    let top = head + ROW_H;
    let body = Rect::from_min_size(
        pos2(o.x + FRAME, top),
        vec2(w - 2.0 * FRAME, shown as f32 * ROW_H),
    );
    let first = super::first_row(ui, key, winui::rect(body), rows.len(), shown);
    let mut clicked = None;
    for (k, cells) in rows.iter().enumerate().skip(first).take(shown) {
        let row_top = top + (k - first) as f32 * ROW_H;
        let said: Vec<&str> = cells.iter().map(|c| c.0.as_str()).collect();
        let row = row_ui(&mut table_ui, k + 1, row_top, listed(&said));
        let mut cells = cells.iter();
        for (c, col) in cols.iter().enumerate() {
            if col.title.is_empty()
                && let Some(&ticked) = checks.and_then(|t| t.get(k))
            {
                // The box, named by its row's first text.
                let mut on = ticked;
                let at = pos2(spans[c].0, row_top + 7.0);
                let label = winui::literal(said.first().copied().unwrap_or_default());
                if winui::row_check(&row, row.painter(), at, &mut on, &label, (name, k)) {
                    clicked = Some(k);
                }
                continue;
            }
            let Some(cell) = cells.next() else {
                break;
            };
            paint_cell(&row, c, row_top, cell, egui::Role::Cell);
        }
    }
    // A thin bar in the room at the frame's end.
    if rows.len() > shown {
        let track = winui::rect(Rect::from_min_size(
            pos2(o.x + w - 8.0, top + 2.0),
            vec2(6.0, body.height() - 4.0),
        ));
        let mut pos = first as f32;
        let (total, page) = (rows.len() as f32, shown as f32);
        if crate::scrollbar::thin(ui, key.with("bar"), track, total, page, &mut pos) {
            let last = super::last_first_row(rows.len(), shown);
            let first = (pos.round().max(0.0) as usize).min(last);
            ui.ctx().data_mut(|d| d.insert_temp(key, first));
        }
    }
    (clicked, frame.bottom())
}

/// The connections table's "#" column: as wide as its widest number (`widest`) and its title
/// (`title`), 20 at the least, never past 60 (the Received column keeps its room).
fn number_col_w(widest: f32, title: f32) -> f32 {
    widest.max(title).max(20.0).ceil().min(60.0)
}

/// Column `k` of `rows` as wide as its title and its widest cell (each in its own face), at 12
/// points. ponytail: measures every row each frame (egui caches the text's layout); measure
/// the shown rows only if a torrent's hundreds of peers ever cost a frame.
fn fit(p: &egui::Painter, title: &str, rows: &[Vec<Cell>], k: usize) -> f32 {
    let title = winui::text_width_font(p, face(12.0), crate::i18n::t(title));
    let widest = rows
        .iter()
        .filter_map(|row| row.get(k))
        .map(|(s, _, nums)| {
            let f = if *nums { figures(12.0) } else { face(12.0) };
            winui::text_width_font(p, f, s)
        })
        .fold(title, f32::max);
    // ponytail: up to a step of 8 points, so a column doesn't shift a digit's width as its
    // values grow ("9.99 MB" to "10.00 MB").
    (widest / 8.0).ceil() * 8.0
}

/// Where a connection sorts: receiving first, then retrying (or failed), connecting, done.
fn conn_rank(s: &ConnStatus) -> u8 {
    match s {
        ConnStatus::Receiving => 0,
        ConnStatus::Retrying(_) | ConnStatus::Failed(_) => 1,
        ConnStatus::Connecting => 2,
        ConnStatus::Finished | ConnStatus::Retired { .. } => 3,
    }
}

/// The connections, `w` wide from `o`: number, received, speed or what it is doing; receiving ones
/// first ([`conn_rank`]), by number within each group.
fn connections(ui: &mut Ui, p: &egui::Painter, o: Pos2, w: f32, snap: Option<&Snapshot>) {
    let mut conns: Vec<_> = snap
        .map(|s| s.connections.iter().collect())
        .unwrap_or_default();
    // By number within each group: rows that don't move as speeds change.
    conns.sort_by_key(|c| (conn_rank(&c.status), c.id));
    let rows: Vec<Vec<Cell>> = conns
        .iter()
        .map(|c| {
            let (info, color, nums) = match &c.status {
                ConnStatus::Receiving => (crate::model::rate(c.speed as f64), secondary(), true),
                ConnStatus::Connecting => {
                    (crate::i18n::t("Connecting...").to_owned(), muted(), false)
                }
                ConnStatus::Retrying(e) => (
                    crate::i18n::fmt(
                        // i18n: a connection's state: it failed and tries again, with the reason
                        crate::i18n::t("Retrying: {error}"),
                        &[("error", &crate::errors::describe(e))],
                    ),
                    crate::theme::colors().warning,
                    false,
                ),
                // i18n: a connection's state: it has received all of its part
                ConnStatus::Finished => (crate::i18n::t("Done").to_owned(), muted(), false),
                ConnStatus::Failed(e) => (crate::errors::describe(e), winui::ERROR(), false),
                ConnStatus::Retired { host, cap } => (
                    crate::i18n::fmt(
                        // i18n: a connection closed because the server allows only that many
                        &crate::i18n::tn(
                            u64::from(*cap),
                            "{host} allows {n} connection",
                            "{host} allows {n} connections",
                        ),
                        &[("host", &crate::i18n::ltr(host))],
                    ),
                    muted(),
                    false,
                ),
            };
            vec![
                ((c.id + 1).to_string(), muted(), true),
                (crate::model::size(c.downloaded), ink(), true),
                (info, color, nums),
            ]
        })
        .collect();
    // i18n: column title: connection number
    let number = crate::i18n::mark("#");
    // As wide as the widest number shown (upstream issue 1101: "100" to "128" were cut).
    let widest = rows
        .iter()
        .filter_map(|row| row.first())
        .map(|c| winui::text_width_font(p, figures(12.0), &c.0))
        .fold(0.0, f32::max);
    let title = winui::text_width_font(p, face(12.0), crate::i18n::t(number));
    let cols = [
        Col {
            title: number,
            w: number_col_w(widest, title),
            end: false,
        },
        Col {
            title: crate::i18n::mark("Received"),
            w: 0.0,
            end: true,
        },
        // i18n: column title: how fast a connection receives, or what it is doing
        Col {
            title: crate::i18n::mark("Speed"),
            w: 150.0,
            end: true,
        },
    ];
    // i18n: a download's connections table, to screen readers
    table(
        ui,
        o,
        w,
        crate::i18n::mark("Connections"),
        &cols,
        &rows,
        None,
    );
}

/// The right part's tabs from `o`, underlined: the chosen one in the ink with the accent under it;
/// one Tab stop, the chosen tab; the arrows, Home and End choose. The tab chosen this frame.
fn tabs(
    ui: &mut Ui,
    p: &egui::Painter,
    o: Pos2,
    w: f32,
    labels: &[&str],
    current: usize,
) -> Option<usize> {
    let list = ui.interact(
        r(o, 0.0, 0.0, w, ROW_H),
        egui::Id::unique(("progress-tabs", ui.ctx().viewport_id())),
        Sense::hover(),
    );
    // i18n: a download's details' tabs, to screen readers: the group of them
    let name = crate::i18n::t("Details");
    winui::expose(&list, egui::Role::TabList, name, true, None);
    let mut tabs_ui = ui.new_child(
        egui::UiBuilder::new()
            .id_salt("progress-tabs")
            .max_rect(list.rect)
            .accessibility_parent(list.id),
    );
    let ui = &mut tabs_ui;
    let mut chosen = None;
    let mut x = 0.0;
    for (i, label) in labels.iter().enumerate() {
        let label = crate::i18n::t(label);
        let sel = i == current;
        let f = if sel { medium(SMALL) } else { small() };
        // As wide chosen as not: the others don't move.
        let text_w = winui::text_width_font(p, medium(SMALL), label).ceil();
        let w = text_w + 20.0;
        let rc = r(o, x, 0.0, w, ROW_H);
        let sense = if sel {
            Sense::click()
        } else {
            winui::pointer_only()
        };
        let resp = ui.interact(rc, tab_id(ui.ctx(), i), sense);
        winui::focus_on_press(&resp);
        winui::expose(&resp, egui::Role::Tab, label, true, None);
        resp.ctx
            .accesskit_node_builder(resp.id, |n| n.set_selected(sel));
        let resp = winui::enter_is_not_a_click(ui, resp);
        if resp.clicked() && !sel {
            chosen = Some(i);
        }
        if sel {
            winui::keep_keys(ui, &resp, true, false, false);
            if resp.has_focus() {
                let last = labels.len().saturating_sub(1) as isize;
                // The arrows go the reading way (right to left in such an interface).
                let fwd = if winui::rtl() { -1 } else { 1 };
                let to = if winui::take_key(ui, egui::Key::ArrowRight) {
                    Some(i as isize + fwd)
                } else if winui::take_key(ui, egui::Key::ArrowLeft) {
                    Some(i as isize - fwd)
                } else if winui::take_key(ui, egui::Key::Home) {
                    Some(0)
                } else if winui::take_key(ui, egui::Key::End) {
                    Some(last)
                } else {
                    None
                };
                if let Some(to) = to.map(|t| t.clamp(0, last) as usize).filter(|t| *t != i) {
                    chosen = Some(to);
                    let next = tab_id(ui.ctx(), to);
                    ui.memory_mut(|m| m.request_focus(next));
                }
            }
        }
        if !sel && resp.hovered() {
            p.rect_filled(rc, WASH_R, crate::theme::colors().button_hot);
        }
        let c = if sel || resp.hovered() {
            ink()
        } else {
            secondary()
        };
        winui::text_font(p, f, o.x + x + 10.0, o.y + TEXT_BASE, label, c);
        if sel {
            let accent = crate::theme::colors().accent;
            winui::solid(p, r(o, x, ROW_H - 2.0, w, 2.0), accent);
        }
        winui::show_focus(ui, &resp, rc);
        x += w + 2.0;
    }
    chosen
}

/// Tab `k` of [`tabs`].
fn tab_id(ctx: &egui::Context, k: usize) -> egui::Id {
    egui::Id::unique(("progress-tab", ctx.viewport_id(), k))
}

/// `tab`'s table of a torrent, `w` wide from `o` (a box ticked on Files waits in
/// `pending_choose`). Where it ends.
fn tab_table(
    pr: &mut Progress,
    tab: TTab,
    ui: &mut Ui,
    p: &egui::Painter,
    o: Pos2,
    w: f32,
    d: Option<&Details>,
) -> f32 {
    let Some(d) = d else {
        let text = crate::i18n::t("Shown while the torrent is downloading.");
        let salt = "no-details";
        cell(
            ui,
            p,
            small(),
            o.x,
            o.y + TEXT_BASE,
            o.x + w,
            text,
            muted(),
            salt,
        );
        return o.y + ROW_H;
    };
    match tab {
        TTab::Files => {
            // i18n: a torrent file the user chose not to download
            let skipped = crate::i18n::t("Skipped");
            let rows: Vec<Vec<Cell>> = d
                .files
                .iter()
                .map(|(_, f, on, done)| {
                    // A word in the plain face, a percent in the figures.
                    let pct = if !on {
                        (skipped.to_owned(), false)
                    } else if f.size == 0 {
                        (crate::i18n::percent(1.0, 0), true)
                    } else {
                        (crate::i18n::percent(*done as f64 / f.size as f64, 1), true)
                    };
                    vec![
                        (f.path.display().to_string(), ink(), false),
                        (crate::model::size(f.size), ink(), true),
                        (pct.0, secondary(), pct.1),
                    ]
                })
                .collect();
            let ticks: Vec<bool> = d.files.iter().map(|f| f.2).collect();
            let size = crate::i18n::mark("Size");
            let done = crate::i18n::mark("Done");
            let cols = [
                Col {
                    title: "",
                    w: 16.0,
                    end: false,
                },
                // i18n: column title: a torrent file's name
                Col {
                    title: crate::i18n::mark("Name"),
                    w: 0.0,
                    end: false,
                },
                // As wide as the widest size and percent (or "Skipped") shown.
                Col {
                    title: size,
                    w: fit(p, size, &rows, 1),
                    end: true,
                },
                Col {
                    title: done,
                    w: fit(p, done, &rows, 2),
                    end: true,
                },
            ];
            // A box ticked or unticked (#39): the torrent downloads those files from now on;
            // the last one ticked can't be unticked (a torrent of nothing).
            let name = crate::i18n::mark("Files");
            let (clicked, end) = table(ui, o, w, name, &cols, &rows, Some(&ticks));
            if let Some(row) = clicked {
                let mut on = ticks.clone();
                on[row] = !on[row];
                if on.iter().any(|b| *b) {
                    let chosen = d.files.iter().zip(&on).filter(|(_, b)| **b);
                    pr.pending_choose = Some(Action::Choose {
                        files: chosen.clone().map(|(f, _)| f.0).collect(),
                        all: on.iter().all(|b| *b),
                        size: chosen.map(|(f, _)| f.1.size).sum(),
                    });
                }
            }
            end
        }
        TTab::Peers => {
            let rows: Vec<Vec<Cell>> = d
                .peers
                .iter()
                .map(|q| {
                    vec![
                        (q.addr.clone(), ink(), true),
                        (q.client.clone().unwrap_or_default(), secondary(), false),
                        (crate::model::size(q.fetched), ink(), true),
                        (crate::model::size(q.uploaded), secondary(), true),
                    ]
                })
                .collect();
            // i18n: column title: how much came from the peer
            let received = crate::i18n::mark("Received");
            // i18n: column title: how much went to the peer
            let sent = crate::i18n::mark("Sent");
            // The sizes as wide as the widest one shown; Address and Client share the rest,
            // Address 90 at the least (an IPv4 address and its port).
            let received_w = fit(p, received, &rows, 2);
            let sent_w = fit(p, sent, &rows, 3);
            let rest = w - 2.0 * TABLE_PAD - received_w - sent_w - 3.0 * COL_GAP;
            let client_w = (rest / 2.15).min(rest - 90.0).max(24.0).floor();
            let cols = [
                // i18n: column title: the web address (URL)
                Col {
                    title: crate::i18n::mark("Address"),
                    w: 0.0,
                    end: false,
                },
                // i18n: column title: the peer's torrent program
                Col {
                    title: crate::i18n::mark("Client"),
                    w: client_w,
                    end: false,
                },
                Col {
                    title: received,
                    w: received_w,
                    end: true,
                },
                Col {
                    title: sent,
                    w: sent_w,
                    end: true,
                },
            ];
            table(ui, o, w, crate::i18n::mark("Peers"), &cols, &rows, None).1
        }
        TTab::Trackers => {
            let rows: Vec<Vec<Cell>> = if d.trackers.is_empty() {
                vec![vec![(
                    // i18n: a torrent's Trackers tab without trackers
                    crate::i18n::t("None. Grabbit still finds peers without trackers.").into(),
                    muted(),
                    false,
                )]]
            } else {
                d.trackers
                    .iter()
                    .map(|t| vec![(t.clone(), ink(), true)])
                    .collect()
            };
            // i18n: column title: a server that lists the peers
            let cols = [Col {
                title: crate::i18n::mark("Tracker"),
                w: 0.0,
                end: false,
            }];
            table(ui, o, w, crate::i18n::mark("Trackers"), &cols, &rows, None).1
        }
    }
}

/// A command under a torrent's table.
#[derive(Clone, Copy)]
struct Extra {
    label: &'static str,
    /// A check box, ticked or not; None: a button.
    check: Option<bool>,
    enabled: bool,
    tip: Option<&'static str>,
    cmd: TorrentCmd,
}

/// A torrent's commands (plan 13b) under its tab's table: Download in order, First and last
/// pieces first and Recheck files on Files; Add trackers... and Ask trackers again on Trackers.
fn extras(pr: Option<&Progress>, tab: TTab, item: &Item, d: Option<&Details>) -> Vec<Extra> {
    let Some(spec) = &item.torrent else {
        return Vec::new();
    };
    let host = pr.and_then(|pr| pr.host.as_ref());
    let busy = host.is_some_and(|h| h.busy(&spec.hash));
    // Running or shared now: Ask trackers again has someone to ask.
    let going = d.and_then(|d| d.stats.as_ref()).is_some_and(|s| {
        matches!(
            s.phase,
            mdm_torrent::Phase::Downloading | mdm_torrent::Phase::Finished
        )
    });
    let button = |label, enabled, cmd| Extra {
        label,
        check: None,
        enabled,
        tip: None,
        cmd,
    };
    match tab {
        TTab::Files => vec![
            // The boxes show the torrent's own choices; a click asks the app to change them.
            Extra {
                // i18n: a torrent's Files tab, a check box: download its files from their start, to watch a video while it downloads
                label: crate::i18n::mark("Download in order"),
                check: Some(spec.in_order),
                enabled: true,
                tip: None,
                cmd: TorrentCmd::InOrder,
            },
            Extra {
                // i18n: a torrent's Files tab, a check box after Download in order: each file's first and last pieces first, which a video player needs to start
                label: crate::i18n::mark("First and last pieces first"),
                check: Some(spec.in_order && spec.ends_first),
                enabled: spec.in_order,
                tip: None,
                cmd: TorrentCmd::EndsFirst,
            },
            Extra {
                // i18n: tooltip of a torrent's Recheck files button
                tip: Some(crate::i18n::mark("Reads every piece again and checks it")),
                ..button(
                    // i18n: a torrent's Files tab, a button: read every piece of the torrent's files again and check it
                    crate::i18n::mark("Recheck files"),
                    !busy && item.status != Status::Queued,
                    TorrentCmd::Recheck,
                )
            },
        ],
        TTab::Trackers => vec![
            button(
                crate::i18n::mark("Add trackers..."),
                !busy,
                TorrentCmd::AddTrackers,
            ),
            button(
                // i18n: a torrent's Trackers tab, a button: ask the torrent's trackers for peers again now
                crate::i18n::mark("Ask trackers again"),
                !busy && going,
                TorrentCmd::AskTrackersAgain,
            ),
        ],
        TTab::Peers => Vec::new(),
    }
}

/// Where each of `widths` goes on lines `w` wide, [`COMMAND_GAP`] apart: its x and its line.
fn flow(widths: &[f32], w: f32) -> Vec<(f32, usize)> {
    let (mut x, mut line) = (0.0, 0);
    widths
        .iter()
        .map(|each| {
            if x > 0.0 && x + each > w {
                (x, line) = (0.0, line + 1);
            }
            let at = (x, line);
            x += each + COMMAND_GAP;
            at
        })
        .collect()
}

/// Where a tab's commands go (`w` wide), and their widths.
fn extras_places(p: &egui::Painter, extras: &[Extra], w: f32) -> Vec<(f32, usize, f32)> {
    let widths: Vec<f32> = extras
        .iter()
        .map(|e| match e.check {
            Some(_) => winui::checkbox_caption_end(p, 0.0, e.label).ceil() + 6.0,
            None => (winui::text_width(p, crate::i18n::t(e.label)) + 2.0 * QUIET_PAD + 4.0).ceil(),
        })
        .collect();
    flow(&widths, w)
        .into_iter()
        .zip(widths)
        .map(|((x, line), each)| (x, line, each.min(w)))
        .collect()
}

/// How high a tab's commands are under its table, the room over them included.
fn extras_height(p: &egui::Painter, extras: &[Extra], w: f32) -> f32 {
    match extras_places(p, extras, w).last() {
        Some((_, line, _)) => GAP + rows_h(line + 1),
        None => 0.0,
    }
}

/// A torrent's commands ([`extras`]) from `o`, `w` wide, wrapped. The one pressed.
fn torrent_commands(ui: &mut Ui, o: Pos2, w: f32, extras: &[Extra]) -> Action {
    let p = ui.painter().clone();
    let mut action = Action::None;
    for (e, (x, line, each)) in extras.iter().zip(extras_places(&p, extras, w)) {
        let (x, y) = (o.x + x, o.y + line as f32 * (ROW_H + FACT_GAP));
        let resp = match e.check {
            Some(ticked) => {
                let mut on = ticked;
                row_checkbox(ui, x, y, x + each, &mut on, e.label, e.enabled)
            }
            None => {
                let kind = if e.enabled {
                    ButtonKind::QuietAccent
                } else {
                    ButtonKind::QuietDisabled
                };
                let rc = winui::rect(Rect::from_min_size(pos2(x, y), vec2(each, ROW_H)));
                winui::button(ui, rc, e.label, kind, false, None)
            }
        };
        if e.enabled && resp.clicked() {
            action = Action::Torrent(e.cmd);
        }
        if let Some(tip) = e.tip {
            winui::tip(resp, crate::i18n::t(tip));
        }
    }
    action
}

// ---- a finished download ----------------------------------------------------------------------

/// The name row's name and description for screen readers: "{name}, file" (a folder download's
/// "{name}, folder") and what it does.
pub fn name_row_text(name: &str, folder: bool) -> (String, String) {
    let template = if folder {
        // i18n: a finished download's name in its details, for screen readers: {file} the downloaded folder's name
        crate::i18n::t("{file}, folder")
    } else {
        // i18n: a finished download's name in its details, for screen readers: {file} the downloaded file's name
        crate::i18n::t("{file}, file")
    };
    let label = crate::i18n::fmt(template, &[("file", &crate::i18n::isolate(name))]);
    // i18n: a finished download's name in its details, for screen readers: what it does
    let described = crate::i18n::t("Drag it into a folder or an app");
    (label, described.to_owned())
}

/// A finished download's name (board 13), in the dock's header, `width` wide at the most from
/// English `x`: a Tab stop the file is dragged out of (the caller does it), the grip before it
/// under the pointer or with the keys. Its response and where its name ends.
fn name_row(
    ui: &mut Ui,
    x: f32,
    base: f32,
    width: f32,
    (name, folder): (&str, bool),
    id: egui::Id,
) -> (Response, f32) {
    let p = ui.painter().clone();
    let f = medium(13.0);
    let shown = winui::ellipsize(&p, &f, name, width);
    let end = x + winui::text_width_font(&p, f.clone(), &shown);
    let rc = winui::rect(Rect::from_min_max(
        pos2(x - 16.0, base - 18.0),
        pos2(end + 6.0, base + 10.0),
    ));
    let resp = ui.interact(rc, id, Sense::click_and_drag());
    winui::focus_on_press(&resp);
    let (label, described) = name_row_text(name, folder);
    // A group: it is no list's item, and a click does nothing of its own.
    winui::expose(
        &resp,
        egui::Role::Group,
        &winui::literal(&label),
        true,
        None,
    );
    resp.ctx
        .accesskit_node_builder(resp.id, |n| n.set_description(described));
    if resp.hovered() || resp.has_focus() {
        p.rect_filled(rc, WASH_R, crate::theme::colors().button_hot);
        let grip = winui::rect(Rect::from_min_size(
            pos2(x - 14.0, base - 10.0),
            vec2(12.0, 12.0),
        ));
        crate::themeicons::paint_graphite_in(ui, &p, "gx-grip", grip, muted());
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
    }
    winui::text_font(&p, f, x, base, &shown, ink());
    winui::show_focus(ui, &resp, rc);
    let resp = if shown != name {
        resp.on_hover_text(name)
    } else {
        resp
    };
    (resp, end)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// When done's list maps onto the app's when-done choices; Force apps to close counts only
    /// with Shut down, Sleep or Hibernate; Hang up modem is gone.
    #[test]
    fn when_done_maps_its_choices() {
        assert_eq!(when_done_of(0, true), None);
        assert_eq!(when_done_of(1, true), None);
        let exit = when_done_of(2, true).unwrap();
        assert!(exit.exit && exit.turn_off.is_none() && !exit.force && !exit.hang_up);
        for (i, mode) in TurnOff::ALL.into_iter().enumerate() {
            let w = when_done_of(3 + i, true).unwrap();
            assert!(w.turn_off == Some(mode) && w.force && !w.exit && !w.hang_up);
            assert!(!when_done_of(3 + i, false).unwrap().force);
        }
        assert_eq!(WHEN_DONE.len(), 6);
        assert_eq!(WHEN_DONE[3..], TurnOff::LABELS);
        assert_eq!(WHEN_DONE[0], "Notify me");
        // Only Do nothing says nothing.
        let quiet: Vec<usize> = (0..6).filter(|i| !when_done_notifies(*i)).collect();
        assert_eq!(quiet, [1]);
        // Not chosen by hand: Options' "Notify me when a download completes".
        assert_eq!((when_done_index(true), when_done_index(false)), (0, 1));
    }

    /// A running torrent checking its files is Checking, though its snapshot says
    /// Verifying as a file being finished does; a stopped one being checked keeps Stopped.
    #[test]
    fn a_running_torrent_checking_is_not_finishing() {
        assert_eq!(
            after_the_bytes(true, false, true, true),
            Some(Phase::Checking)
        );
        assert_eq!(
            after_the_bytes(true, false, false, true),
            Some(Phase::Finishing)
        );
        assert_eq!(after_the_bytes(false, false, true, true), None);
        assert_eq!(
            after_the_bytes(false, true, false, false),
            Some(Phase::Finishing)
        );
        assert_eq!(after_the_bytes(true, false, false, false), None);
    }

    /// The state drawn from the download's facts: an error that got a web page is WebPage, a
    /// finished torrent still shared is Sharing; a step after the bytes and a live stream go first.
    #[test]
    fn the_phase_follows_the_downloads_facts() {
        let base = PhaseFacts {
            status: Status::Downloading,
            live: None,
            after: None,
            at_service: false,
            web_page: false,
            new_address: false,
            sharing: false,
        };
        let at = |status, f: PhaseFacts| phase(PhaseFacts { status, ..f });
        assert_eq!(phase(base), Phase::Running);
        assert_eq!(at(Status::Stopped, base), Phase::Stopped);
        assert_eq!(at(Status::Queued, base), Phase::Waiting);
        assert_eq!(at(Status::Complete, base), Phase::Done);
        let web = PhaseFacts {
            web_page: true,
            ..base
        };
        assert_eq!(at(Status::Error, web), Phase::WebPage);
        let expired = PhaseFacts {
            new_address: true,
            ..base
        };
        assert_eq!(
            at(Status::Error, expired),
            Phase::Failed { new_address: true }
        );
        assert_eq!(
            at(Status::Error, base),
            Phase::Failed { new_address: false }
        );
        let shared = PhaseFacts {
            sharing: true,
            ..base
        };
        assert_eq!(at(Status::Complete, shared), Phase::Sharing);
        let service = PhaseFacts {
            at_service: true,
            ..base
        };
        assert_eq!(phase(service), Phase::Service);
        let after = PhaseFacts {
            after: Some(Phase::Finishing),
            ..base
        };
        assert_eq!(phase(after), Phase::Finishing);
        let live = PhaseFacts {
            live: Some(mdm_tools::video::LiveState::Recording),
            ..after
        };
        assert_eq!(phase(live), Phase::Recording);
    }

    /// Every look's name reads back as it.
    #[test]
    fn looks_are_named() {
        for (name, look) in Look::ALL {
            assert_eq!(Look::named(name), Some(look));
        }
        assert_eq!(Look::named("pieces"), None);
        assert_eq!(Look::named("stopped"), None, "its item says it");
    }

    /// Plan 13c: the speed graph's sampler starts empty, keeps one reading a second (fed twice
    /// within a second it keeps one) and the last 60 only.
    #[test]
    fn the_sampler_keeps_60_readings_and_starts_empty() {
        let mut s = Sampler::default();
        assert!(s.readings().is_empty());
        s.feed(10.0, 100.0);
        s.feed(10.4, 200.0);
        s.feed(10.9, 300.0);
        assert_eq!(s.readings().len(), 1, "one a second");
        assert_eq!(s.readings()[0], 100.0);
        s.feed(11.0, 400.0);
        assert_eq!(s.readings().len(), 2);
        for k in 0..100 {
            s.feed(12.0 + k as f64, k as f64);
        }
        assert_eq!(s.readings().len(), Sampler::KEPT);
        assert_eq!(s.readings().back(), Some(&99.0), "the newest last");
        assert_eq!(s.readings().front(), Some(&40.0), "the oldest dropped");
    }

    /// A second or two missed (out of sight the app's clock runs every 2 s) read as the next
    /// reading; a longer gap reads 0. The clock moves by whole seconds, not to the frame's time.
    #[test]
    fn the_sampler_fills_missed_seconds() {
        let mut s = Sampler::default();
        s.feed(0.0, 5.0);
        s.feed(3.5, 7.0);
        let got: Vec<f64> = s.readings().iter().copied().collect();
        assert_eq!(got, [5.0, 7.0, 7.0, 7.0]);
        s.feed(3.9, 9.0);
        assert_eq!(
            s.readings().len(),
            4,
            "3.5 counted as second 3: 3.9 is in it"
        );
        s.feed(4.0, 9.0);
        assert_eq!(s.readings().len(), 5, "no drift: second 4 starts at 4.0");
        // A long gap: the last minute is all zeros but the reading.
        s.feed(1000.2, 1.0);
        assert_eq!(s.readings().len(), Sampler::KEPT);
        assert_eq!(s.readings().back(), Some(&1.0));
        assert!(s.readings().iter().rev().skip(1).all(|r| *r == 0.0));
    }

    /// Plan 13c: each segment is as wide as its byte range's share of the file, filled as far
    /// as it has come with a tick at its cursor while it is written; one narrower than `MIN_PART`
    /// runs on from its neighbour (no gap, no tick); more than 48 make the strip one plain fill.
    #[test]
    fn segment_widths_follow_byte_ranges() {
        // A quarter and three quarters of 1000 bytes across 400 points, given out of order.
        let parts = segment_parts(&[(250, 375.0), (0, 250.0)], 1000, 400.0).unwrap();
        assert_eq!(parts.len(), 2);
        let (a, b) = (parts[0], parts[1]);
        assert_eq!((a.x0, a.x1), (0.0, 100.0 - PART_GAP));
        assert_eq!(a.fill, a.x1, "a finished segment fills its room");
        assert!(!a.tick, "no tick once it is all in");
        assert_eq!((b.x0, b.x1), (100.0, 400.0), "the last one reaches the end");
        assert_eq!(b.fill, 250.0, "half of its 750 bytes");
        assert!(b.tick, "still being written");
        // Nothing yet: its tick at its start.
        let parts = segment_parts(&[(0, 0.0)], 1000, 400.0).unwrap();
        assert_eq!(parts[0].fill, 0.0);
        assert!(parts[0].tick);
        // A tail of 5 bytes in 1000 is 2 points wide (the planner split the last range): the
        // strip stays segmented, the tail runs on from its neighbour, no gap, no tick.
        let parts = segment_parts(&[(0, 1000.0), (1000, 500.0), (1995, 0.0)], 2000, 400.0)
            .expect("still segmented");
        assert_eq!(parts.len(), 3);
        assert_eq!(
            parts[0].x1,
            200.0 - PART_GAP,
            "a gap between the large ones"
        );
        assert_eq!(parts[1].x1, parts[2].x0, "no gap before the tail");
        assert!(parts[1].tick, "the large one still ticks");
        assert!(!parts[2].tick, "the tail has no tick");
        assert_eq!(parts[2].x1, 400.0);
        // A tiny first segment: no gap after it; a tiny middle one: no gap on either side.
        let parts = segment_parts(&[(0, 0.0), (5, 0.0), (1000, 0.0)], 2000, 400.0).unwrap();
        assert_eq!(parts[0].x1, parts[1].x0, "no gap after the tiny first");
        assert!(!parts[0].tick && parts[1].tick);
        assert_eq!(
            parts[1].x1,
            200.0 - PART_GAP,
            "a gap between the large ones"
        );
        let parts = segment_parts(&[(0, 0.0), (1000, 0.0), (1005, 0.0)], 2000, 400.0).unwrap();
        assert_eq!(parts[0].x1, parts[1].x0, "no gap before the tiny middle");
        assert_eq!(parts[1].x1, parts[2].x0, "no gap after it");
        assert!(!parts[1].tick);
        // Exactly 48 segments: still segmented.
        let most: Vec<(u64, f64)> = (0..48).map(|k| (k * 1000, 0.0)).collect();
        assert_eq!(
            segment_parts(&most, 48_000, 400.0).map(|p| p.len()),
            Some(48)
        );
        // 49 segments: one plain fill too.
        let many: Vec<(u64, f64)> = (0..49).map(|k| (k * 1000, 0.0)).collect();
        assert_eq!(segment_parts(&many, 49_000, 400.0), None);
        assert_eq!(segment_parts(&[], 1000, 400.0), None);
        assert_eq!(segment_parts(&[(0, 0.0)], 0, 400.0), None);
    }

    /// The connections table's "#" column (upstream issue 1101) is 20 for one and two digits
    /// and widens for "100" to "128" or a longer title, never past 60.
    #[test]
    fn the_number_column_fits_its_widest_number() {
        assert_eq!(number_col_w(7.0, 8.0), 20.0, "1 to 9, \"#\"");
        assert_eq!(number_col_w(14.0, 8.0), 20.0, "10 to 99");
        assert_eq!(number_col_w(21.3, 8.0), 22.0, "100 to 128");
        assert_eq!(number_col_w(7.0, 31.0), 31.0, "a longer title");
        assert_eq!(
            number_col_w(500.0, 8.0),
            60.0,
            "the Received column keeps its room"
        );
    }

    /// Plan 13c: the Pieces row counts the pieces that are in, of all of them, with one piece's
    /// size; numbers grouped as counts are.
    #[test]
    fn the_pieces_row_counts_pieces() {
        let pieces = [true, false, true, true];
        assert_eq!(pieces_line(&pieces, 512 * 1024), "3 of 4, 512.00 KB each");
        let mut many = vec![false; 1470];
        many[..98].iter_mut().for_each(|b| *b = true);
        let line = pieces_line(&many, 512 * 1024);
        let digits: String = line.chars().filter(char::is_ascii_digit).collect();
        assert!(digits.starts_with("981470"), "{line}");
        assert!(line.ends_with("512.00 KB each"), "{line}");
    }

    /// The reading: whole percents rounded down, one decimal under 10; the detail line says the
    /// unit once when both sizes share it.
    #[test]
    fn the_reading_and_the_detail_line() {
        assert_eq!(reading_figure(0.4199), "41");
        assert_eq!(reading_figure(0.067), "6.7");
        assert_eq!(reading_figure(0.9999), "99");
        assert_eq!(reading_figure(1.0), "100");
        assert_eq!(reading_figure(0.29), "29");
        assert_eq!(reading_figure(0.0), "0");
        let gb = 1024 * 1024 * 1024;
        assert_eq!(so_far(2 * gb + gb / 2, Some(6 * gb)), "2.50 of 6.00 GB");
        assert_eq!(so_far(1024 * 1024, Some(2 * gb)), "1.00 MB of 2.00 GB");
        assert_eq!(so_far(1024 * 1024, None), "1.00 MB");
    }

    /// A download 41% in, 2.38 of 5.80 GB.
    fn facts() -> Facts {
        let mb = 1024 * 1024;
        Facts {
            name: "ubuntu.iso".into(),
            path: r"D:\Downloads\ubuntu.iso".into(),
            note: "Main queue".into(),
            frac: Some(0.41),
            downloaded: 2437 * mb,
            size: Some(5939 * mb),
            left: "3m".into(),
            speed: Some("18.40 MB/s".into()),
            parts: 8,
            word: "Receiving data...".into(),
            resumes: true,
            reason: Some("the download link has expired (HTTP 403)".into()),
            ..Facts::default()
        }
    }

    fn plain(s: &str) -> String {
        craft_i18n::strip_isolates(s)
    }

    /// Plan 14's Left part table: each state's reading, its ink, the detail, the row's end, the
    /// strip and what it says.
    #[test]
    fn each_state_reads_as_the_left_part_table_says() {
        let f = facts();
        let amount = so_far(f.downloaded, f.size);
        // A file, downloading.
        let v = state_view(Phase::Running, &f);
        assert_eq!((&v.reading, v.tone), (&Reading::Percent(0.41), Tone::Ink));
        assert_eq!(v.detail, format!("{amount}, 18.40 MB/s"));
        assert_eq!(v.side, "3m left");
        assert!(v.strip.is_none() && !v.grey && v.reason.is_none());
        assert_eq!(v.label, format!("41%, {amount}, in 8 parts"));
        assert_eq!(v.value, Some(0.41));
        let one = Facts {
            parts: 1,
            ..facts()
        };
        let v = state_view(Phase::Running, &one);
        assert_eq!(v.label, format!("41%, {amount}, in one part"));
        // A torrent: both speeds, its pieces.
        let torrent = Facts {
            kind: Kind::Torrent,
            up: Some("240.00 KB/s".into()),
            pieces: Some((1204, 2936)),
            ..facts()
        };
        let v = state_view(Phase::Running, &torrent);
        assert_eq!(
            v.detail,
            format!("{amount}, 18.40 MB/s down, 240.00 KB/s up")
        );
        assert_eq!(v.label, "41%, 1,204 of 2,936 pieces");
        // A video: no parts.
        let video = Facts {
            kind: Kind::Video,
            ..facts()
        };
        let v = state_view(Phase::Running, &video);
        assert_eq!(v.label, format!("41%, {amount}"));
        // Stopped.
        let v = state_view(Phase::Stopped, &f);
        assert_eq!(v.reading, Reading::Word("Stopped".into()));
        assert!(v.tone == Tone::Quiet && v.grey && v.strip.is_none());
        assert_eq!(v.detail, format!("{amount}, 41%"));
        assert_eq!((v.side.as_str(), v.label.as_str()), ("", "Stopped at 41%"));
        assert_eq!(v.value, Some(0.41));
        // Waiting: the row's note, the size, nothing in.
        let fresh = Facts {
            frac: Some(0.0),
            downloaded: 0,
            ..facts()
        };
        let v = state_view(Phase::Waiting, &fresh);
        assert_eq!(v.reading, Reading::Word("Waiting".into()));
        assert_eq!((v.detail.as_str(), v.tone), ("Main queue", Tone::Quiet));
        assert_eq!(v.side, crate::model::size(f.size.unwrap()));
        assert_eq!(v.strip, Some(Strip::Empty));
        assert_eq!(
            (v.label.as_str(), v.value),
            ("Waiting, not started", Some(0.0))
        );
        // Waiting again after a stop: what is in stays in sight.
        let v = state_view(Phase::Waiting, &f);
        assert!(v.strip.is_none() && v.grey);
        assert_eq!((v.label.as_str(), v.value), ("Waiting at 41%", Some(0.41)));
        // So with no size: no share of it to say.
        let unsized_ = Facts {
            frac: None,
            size: None,
            ..facts()
        };
        let v = state_view(Phase::Waiting, &unsized_);
        assert!(v.label.starts_with("Waiting, ") && v.value.is_none());
        // Done: where it is, its size, whole and grey.
        let v = state_view(Phase::Done, &f);
        assert_eq!(v.reading, Reading::Word("Done".into()));
        assert!(v.tone == Tone::Quiet && v.grey && v.path);
        assert_eq!(v.detail, f.path);
        assert_eq!(v.side, crate::model::size(f.size.unwrap()));
        assert!(matches!(v.strip, Some(Strip::Plain { fraction: 1.0, .. })));
        assert_eq!((v.label.as_str(), v.value), ("Complete", Some(1.0)));
        // Sharing: whole, in the accent.
        let sharing = |peers, secs| Facts {
            sharing: Some(Sharing {
                sent: "308.00 MB".into(),
                ratio: "1.40".into(),
                peers,
                secs,
            }),
            ..facts()
        };
        let v = state_view(Phase::Sharing, &sharing(Some(6), 132 * 60));
        assert_eq!(v.reading, Reading::Word("Sharing".into()));
        assert!(v.tone == Tone::Quiet && !v.grey);
        assert_eq!(plain(&v.detail), "Sent 308.00 MB, 6 peers connected");
        assert_eq!(v.side, "1.40 ratio");
        assert_eq!(
            (v.label.as_str(), v.value),
            ("Complete, sharing", Some(1.0))
        );
        let reason = v.reason.unwrap();
        assert!(!reason.error);
        assert_eq!(reason.whole(), "Shared for 2 h 12 min");
        // The session not asked yet, nor shared a minute: what it has only.
        let v = state_view(Phase::Sharing, &sharing(None, 20));
        assert_eq!(
            (plain(&v.detail).as_str(), v.reason),
            ("Sent 308.00 MB", None)
        );
        assert_eq!(shared_for(12 * 60), "12 min");
    }

    /// An error: what is kept, the missing part hatched, its reason and what to do about it as one
    /// text, in the error colour.
    #[test]
    fn a_failure_says_why_and_what_to_do() {
        let f = facts();
        let amount = so_far(f.downloaded, f.size);
        let v = state_view(Phase::Failed { new_address: true }, &f);
        assert_eq!(v.reading, Reading::Word("Error".into()));
        assert_eq!(v.tone, Tone::Error);
        assert_eq!(plain(&v.detail), format!("{amount} kept"));
        assert_eq!(v.side, "");
        assert_eq!(v.strip, Some(Strip::Broken(0.41)));
        assert!(v.grey, "what is in isn't moving");
        assert_eq!(v.label, "Stopped by an error at 41%");
        let reason = v.reason.unwrap();
        assert!(reason.error);
        assert_eq!(
            plain(&reason.whole()),
            "The download link has expired (HTTP 403). Refresh the download address and it carries on from 41%."
        );
        // It starts over: nothing in, a server that can't resume, a share that shows as 0.
        let none_in = Facts {
            frac: None,
            downloaded: 0,
            ..facts()
        };
        let restarts = Facts {
            resumes: false,
            ..facts()
        };
        let tiny = Facts {
            frac: Some(0.0004),
            ..facts()
        };
        for over in [none_in, restarts, tiny] {
            let v = state_view(Phase::Failed { new_address: true }, &over);
            let advice = v.reason.and_then(|r| r.advice);
            assert_eq!(
                advice.as_deref(),
                Some("Refresh the download address to start it again."),
                "{over:?}"
            );
        }
        let v = state_view(Phase::Failed { new_address: false }, &f);
        assert_eq!(v.reason.unwrap().advice, None);
        // Nothing in, not told why.
        let bare = Facts {
            frac: None,
            downloaded: 0,
            reason: None,
            ..facts()
        };
        let v = state_view(Phase::Failed { new_address: false }, &bare);
        assert_eq!((v.detail.as_str(), v.value), ("", None));
        assert_eq!(v.label, "Stopped by an error");
        assert!(v.reason.unwrap().text.starts_with("It stopped"));
        // A web page: its own sentences, not the engine's reason.
        let v = state_view(Phase::WebPage, &f);
        assert_eq!(v.reading, Reading::Word("Got a web page".into()));
        assert!(v.tone == Tone::Error && matches!(v.strip, Some(Strip::Broken(_))));
        let said = v.reason.unwrap().whole();
        assert!(said.starts_with("The site sent a web page") && said.contains("Open it in your"));
        assert_eq!(
            sentence("the server answered 404"),
            "The server answered 404"
        );
        assert_eq!(sentence(""), "");
    }

    /// The states plan 14's table has no row for keep plan 13's readings.
    #[test]
    fn the_other_states_keep_their_readings() {
        // Size not known: the amount, its speed, an empty strip.
        let unknown = Facts {
            frac: None,
            size: None,
            left: String::new(),
            ..facts()
        };
        let v = state_view(Phase::Running, &unknown);
        assert_eq!(v.reading, Reading::Amount(unknown.downloaded));
        assert_eq!(v.detail, "18.40 MB/s");
        assert_eq!(v.side, "No time estimate");
        assert_eq!((v.strip, v.value), (Some(Strip::Empty), None));
        assert!(v.label.ends_with(", size not known"), "{}", v.label);
        // Nothing in and no size yet: the status word alone.
        let connecting = Facts {
            downloaded: 0,
            word: "Connecting...".into(),
            ..unknown
        };
        let v = state_view(Phase::Running, &connecting);
        assert_eq!(v.reading, Reading::Word("Connecting...".into()));
        assert_eq!((v.detail.as_str(), v.label.as_str()), ("", "Connecting..."));
        // So is a magnet link that doesn't know its files yet.
        let magnet = Facts {
            kind: Kind::Torrent,
            up: Some("0.000 KB/s".into()),
            downloaded: 0,
            ..connecting.clone()
        };
        assert_eq!(state_view(Phase::Running, &magnet).detail, "");
        // A live stream says what it does.
        let live = Facts {
            word: "Recording".into(),
            downloaded: 9 << 20,
            ..connecting
        };
        let v = state_view(Phase::Recording, &live);
        assert_eq!(v.reason.unwrap().text, "Recording");
        // Before its first block is on the disk the reading says it, once.
        let empty = Facts {
            downloaded: 0,
            ..live
        };
        let v = state_view(Phase::Recording, &empty);
        assert_eq!(v.reading, Reading::Word("Recording".into()));
        assert_eq!(v.reason, None);
        // Finishing: every byte in, 100%, the strip whole.
        let f = facts();
        let v = state_view(Phase::Finishing, &f);
        assert_eq!(v.reading, Reading::Percent(1.0));
        assert_eq!(v.side, "Writing the file");
        assert!(matches!(v.strip, Some(Strip::Plain { fraction: 1.0, .. })));
        assert!(v.detail.starts_with("All "));
        assert_eq!(plain(&v.reason.unwrap().text), "Naming it ubuntu.iso");
        // A join or a check: its percent, its own fill; not known yet, a dash and not the
        // download's own 100%.
        for (after, says) in [
            (After::Join, "Joining picture and sound"),
            (After::Check, "Checking the file"),
        ] {
            let step = |after_frac| Facts {
                after,
                after_frac,
                frac: Some(1.0),
                ..facts()
            };
            let v = state_view(Phase::Finishing, &step(Some(0.45)));
            assert_eq!(
                (&v.reading, v.side.as_str()),
                (&Reading::Percent(0.45), says)
            );
            assert!(v.strip.is_none());
            let v = state_view(Phase::Finishing, &step(None));
            assert_eq!((v.reading, v.value), (Reading::Dash, None));
        }
        // A torrent checking its files: the bytes checked, a plain grey fill.
        let checking = Facts {
            checked: Some((37, 100)),
            ..facts()
        };
        let v = state_view(Phase::Checking, &checking);
        assert_eq!(v.reading, Reading::Percent(0.37));
        assert!(v.grey && matches!(v.strip, Some(Strip::Plain { .. })));
        assert_eq!(v.side, "Checking files");
        // At a debrid service: named, its percent, a striped fill.
        let service = |x| Facts {
            service: Some(("Real-Debrid".into(), x)),
            ..facts()
        };
        let v = state_view(Phase::Service, &service(Some(0.62)));
        assert_eq!(v.reading, Reading::Percent(0.62));
        assert_eq!(v.strip, Some(Strip::Striped(0.62)));
        assert_eq!(plain(&v.detail), "at Real-Debrid");
        let v = state_view(Phase::Service, &service(None));
        assert_eq!(v.reading, Reading::Dash);
        assert_eq!(spoken_reading(&Reading::Dash), None);
        assert_eq!(plain(&v.label), "at Real-Debrid");
    }

    /// The graph says about how fast the last minute was, under the limit where one holds it.
    #[test]
    fn the_graph_says_the_last_minute() {
        let readings: VecDeque<f64> = [2e6, 4e6].into();
        let about = crate::model::rate(3e6);
        assert_eq!(
            plain(&graph_summary(&readings, None)),
            format!("Speed over the last 60 seconds, about {about}")
        );
        let limit = crate::model::Limit::One(3584 * 1024);
        assert_eq!(
            plain(&graph_summary(&readings, Some(limit))),
            format!("Speed over the last 60 seconds, about {about}, under the 3.50 MB/s limit")
        );
    }

    /// The From row shows an address without its scheme and its query.
    #[test]
    fn an_address_is_shown_short() {
        let of = |s: &str| short_address(&url::Url::parse(s).unwrap());
        assert_eq!(
            of("https://a.example/x/b.zip?token=1#part"),
            "a.example/x/b.zip"
        );
        assert_eq!(of("ftp://a.example/b.zip"), "a.example/b.zip");
    }

    /// A torrent's commands go on one line, and wrap where they don't fit.
    #[test]
    fn commands_wrap() {
        let places = flow(&[100.0, 100.0, 50.0], 220.0);
        let second = 100.0 + COMMAND_GAP;
        assert_eq!(places, [(0.0, 0), (second, 0), (0.0, 1)]);
        assert_eq!(flow(&[300.0], 220.0), [(0.0, 0)], "alone, cut");
    }

    /// A reason's lines: its first ones, the rest joined in the last (cut when drawn).
    #[test]
    fn a_long_reason_keeps_its_lines() {
        let lines = |n: usize| (1..=n).map(|k| format!("l{k}")).collect::<Vec<_>>();
        assert_eq!(at_most(lines(1), 2), ["l1"]);
        assert_eq!(at_most(lines(4), 2), ["l1", "l2 l3 l4"]);
        assert_eq!(at_most(Vec::new(), 2), Vec::<String>::new());
    }

    /// However long why it failed is, what to do about it starts on a line of its own in sight,
    /// and the graph goes under all of it.
    #[test]
    fn what_to_do_shows_under_a_long_reason() {
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let p = ui.painter();
            let advice = "Refresh the download address to start it again.";
            let reason = |text: String| Reason {
                text,
                advice: Some(advice.to_owned()),
                error: true,
            };
            let short = reason_lines(p, &reason("It failed.".into()), 2000.0);
            assert_eq!(short, [format!("It failed. {advice}")]);
            let long = reason_lines(p, &reason("the server said no ".repeat(40)), 400.0);
            assert!((3..=4).contains(&long.len()), "{long:?}");
            assert!(long[2].starts_with("Refresh"), "{long:?}");
        });
        out.textures_delta.clear();
        let under = |said: &[usize]| left_height(said, true) - left_height(&[], true);
        assert_eq!(under(&[3]), ROW_GAP + 3.0 * REASON_LINE);
        assert_eq!(under(&[1, 2]), 2.0 * ROW_GAP + 3.0 * REASON_LINE);
    }

    /// A finished download's name for screen readers: a file, or a folder download's folder.
    #[test]
    fn a_finished_downloads_name_says_what_it_is() {
        let (file, what) = name_row_text("a.iso", false);
        assert_eq!(plain(&file), "a.iso, file");
        assert!(what.contains("Drag it"));
        assert_eq!(plain(&name_row_text("Album", true).0), "Album, folder");
    }
}
