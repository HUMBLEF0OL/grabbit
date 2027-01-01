//! The painters of a download's details (plan 13b's structure, 13c's look), a child module of
//! progress.rs: the details dock (dock.rs) draws with them, the left part in a column of 400, the
//! right part's tables in one of 288. What they show comes from progress.rs (`status_word`,
//! `finishing_fraction`, the torrent details), so upstream fixes there still apply as they are.
//!
//! The look is the mockup canvas's (boards 1, 2, 3, 6, 10-12): steps of the 4 px scale; the name,
//! one large reading with the time left, a 6 px strip drawn from the real data (a file's
//! segments, a torrent's pieces, else one plain fill) and a detail line. Coordinates are English
//! client points from the block's origin.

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

/// The edges, either side.
const EDGE: f32 = 20.0;
/// The left column and the right one, 32 apart.
const LEFT_W: f32 = 400.0;
const RIGHT_X: f32 = EDGE + LEFT_W + 32.0;
const RIGHT_W: f32 = 288.0;
/// The strip: as wide as the left column, 6 high.
pub const STRIP_W: f32 = LEFT_W;
const STRIP_H: f32 = 6.0;
/// The left block (boards 1, 6): the name's baseline (13/500), the reading's (28/500), the
/// strip's top, the detail line's baseline (12).
const NAME_BASE: f32 = 21.0;
const READ_BASE: f32 = 64.0;
const STRIP_Y: f32 = 80.0;
const DETAIL_BASE: f32 = 106.0;
/// The facts: a key column of 88, then the values.
const VALUE_X: f32 = EDGE + 88.0;
/// The dock's buttons' height.
const BUTTON_H: f32 = 28.0;
const GAP: f32 = 8.0;
/// The right column's top, a header's height (its text, 8 and its line), the speed graph's.
const TOP: f32 = 8.0;
const HEAD: f32 = 25.0;
const GRAPH_H: f32 = 44.0;
/// A table's rows (each with its line under it), its column titles' row.
const ROW_H: f32 = 26.0;
const TITLES_H: f32 = 24.0;
/// An icon-only button.
const ICON_BUTTON: f32 = 24.0;

/// What a download is, for the details dock's tabs and rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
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

/// The rows of the dock's Info (dock.rs' `info_rows`).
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
    Pieces,
    Limit,
    /// A sharing torrent's: its upload limit alone.
    UpLimit,
    Remember,
    Note,
    WhenDone,
    Force,
}

impl Fact {
    /// A row of text is 16 high; one with a text box or a drop-down 26.
    fn height(self) -> f32 {
        match self {
            Fact::Limit | Fact::UpLimit | Fact::WhenDone => ROW_H,
            _ => 16.0,
        }
    }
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

/// Where `rows` from `top` end.
fn rows_end(rows: &[Fact], top: f32) -> f32 {
    rows.iter().fold(top, |y, f| y + f.height() + GAP) - GAP
}

/// What a torrent's commands take under its table: 12, then two rows of check boxes.
const COMMANDS_H: f32 = 12.0 + 16.0 + GAP + 16.0;

/// When done (plan 13b): one list for every download, torrents too.
pub const WHEN_DONE: [&str; 6] = [
    // ponytail: does nothing until plan 14f renames it Notify me (no release between).
    // i18n: a download's When done list: show that the download finished
    crate::i18n::mark("Show the Done window"),
    // i18n: a download's When done list: nothing happens when the download finishes
    crate::i18n::mark("Do nothing"),
    // i18n: a download's When done list: Grabbit closes when the download finishes
    crate::i18n::mark("Exit Grabbit"),
    TurnOff::LABELS[0],
    TurnOff::LABELS[1],
    TurnOff::LABELS[2],
];

/// When done's choice for a download without one chosen by hand: the first when Options show that
/// downloads complete, else nothing.
pub fn when_done_index(show_complete: bool) -> usize {
    if show_complete { 0 } else { 1 }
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

/// The state as the dock shows it this frame: what the left block shows in it (plan 13d).
fn shown(pr: &Progress, item: &Item, snap: Option<&Snapshot>, d: Option<&Details>) -> StateView {
    let sharing = item.status == Status::Complete
        && d.and_then(|d| d.stats.as_ref())
            .is_some_and(|s| s.phase == mdm_torrent::Phase::Finished);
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
    state_view(phase, &facts_of(pr, item, snap, d, status))
}

/// What a state's look is drawn from ([`state_view`]): the download's figures as they
/// are shown, each read from what the app already has (plan 13: no new engine states).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Facts {
    /// The file's name ("Naming it ..." while it is written out).
    pub name: String,
    /// How far, with a size to take a share of.
    pub frac: Option<f64>,
    pub downloaded: u64,
    pub size: Option<u64>,
    /// The time left ("3 min 10 sec"), empty when there is none.
    pub left: String,
    /// The detail line's speed while bytes come (the limit holding it back beside it), and the
    /// speed alone (a size not known reads it beside the amount).
    pub rate: Option<String>,
    pub speed: Option<String>,
    /// The download's status word ("Stopped", "Receiving data...").
    pub word: String,
    /// The queue it waits in, by name.
    pub queue: Option<String>,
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

/// A finished torrent's sharing (board 9): what it sent in all its runs, its ratio, the peers
/// connected now (when the session says), and how long it has been shared
/// (`TorrentSpec::seeded_secs`).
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
    // The limit holding it back beside the speed (upstream issue 1191).
    let rate = speed.clone().map(|rate| match pr.limit {
        Some(limit) => limit.after(&rate),
        None => rate,
    });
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
        name: item.file_name.clone(),
        frac: if no_size { None } else { item.fraction() },
        downloaded: item.downloaded,
        size: if no_size { None } else { item.size },
        left: if no_size {
            String::new()
        } else {
            item.time_left_at(bytes_a_second)
        },
        rate,
        speed,
        word,
        queue: pr.queue.clone(),
        resumes: item.resumable == Some(true) || item.torrent.is_some(),
        reason: item.error.clone(),
        after,
        after_frac: pr.sample_merging.or(super::finishing_fraction(snap)),
        checked,
        service,
        sharing,
    }
}

/// What is beside the reading, at the row's end.
#[derive(Clone, Debug, PartialEq)]
pub enum Side {
    None,
    /// A figure (in the numbers face) and its unit after it, smaller: "3 min 10 sec left".
    Figure(String, Option<String>),
    /// A few words: "Resumes where it stopped".
    Text(String),
    /// Words before a name in the ink: "in" and "Main queue".
    Named(String, String),
}

/// The row under the strip.
#[derive(Clone, Debug, PartialEq)]
pub enum Under {
    /// Two small texts, at the start and at the end: "2.38 of 5.80 GB", "18.4 MB/s".
    Detail(String, String),
    /// The state's message in its place, read out at once (an alert), in two lines at most;
    /// `error`: in the error colour (a failed download's reason); `advice`: a line of what to do
    /// under it, in the secondary ink (a web page's, board 9).
    Message {
        text: String,
        error: bool,
        advice: Option<String>,
    },
}

/// What the left block shows in a state (plan 13d, boards 1, 4, 8, 9): the word beside the
/// name (in the error colour, or not), the reading greyed or not, what is beside it, the strip
/// (the download's own, or the state's) drawn grey or in the accent, the row under it.
#[derive(Clone, Debug, PartialEq)]
pub struct StateView {
    pub word: Option<(String, bool)>,
    pub reading: Reading,
    pub dim: bool,
    pub side: Side,
    /// None: the download's own strip ([`strip_of`]).
    pub strip: Option<Strip>,
    pub grey: bool,
    pub under: Under,
    /// The strip's value for screen readers, 0 to 1 (a percent's, or the state's own: whole
    /// once done or sharing); None: none to say.
    pub value: Option<f64>,
}

/// `s` as a figure and its unit: "6.10 MB/s" is 6.10 and MB/s.
fn figure(s: &str) -> Side {
    match s.rsplit_once(' ') {
        Some((n, unit)) => Side::Figure(n.to_owned(), Some(unit.to_owned())),
        None => Side::Figure(s.to_owned(), None),
    }
}

/// A state's look (plan 13d, boards 1, 4, 8, 9) from its facts.
pub fn state_view(phase: Phase, f: &Facts) -> StateView {
    let t = |s: &str| crate::i18n::t(s).to_owned();
    let fmt = |s: &str, args: &[(&str, &str)]| crate::i18n::fmt(crate::i18n::t(s), args);
    let amount = so_far(f.downloaded, f.size);
    let known = f.size.is_some_and(|s| s > 0);
    let reading = match f.frac {
        Some(x) => Reading::Percent(x),
        None if f.downloaded > 0 => Reading::Amount(f.downloaded),
        None => Reading::Word(f.word.clone()),
    };
    let left = if f.left.is_empty() {
        Side::None
    } else {
        // i18n: after the time left in a download's details, smaller: "3 min 10 sec left"
        Side::Figure(f.left.clone(), Some(t("left")))
    };
    let mut v = StateView {
        word: Some((f.word.clone(), false)),
        reading,
        dim: false,
        side: Side::None,
        strip: None,
        grey: false,
        under: Under::Detail(amount.clone(), String::new()),
        value: None,
    };
    match phase {
        // Size not known (board 8): the amount received, its speed beside it, an empty strip.
        Phase::Running if !known && f.downloaded > 0 => {
            // i18n: a download's word beside the name: the server didn't say the file's size
            v.word = Some((t("Size not known"), false));
            v.side = f.speed.as_deref().map_or(Side::None, figure);
            v.strip = Some(Strip::Empty);
            v.under = Under::Detail(
                // i18n: a download's line when the server didn't say the file's size
                t("The server didn't say how big it is"),
                // i18n: a download's line when the file's size isn't known: no time left can be worked out
                t("No time estimate"),
            );
        }
        Phase::Running | Phase::Recording | Phase::Saving | Phase::Done => {
            if phase == Phase::Running {
                v.word = None;
            }
            v.side = left;
            v.under = Under::Detail(amount, f.rate.clone().unwrap_or_default());
        }
        Phase::Stopped => {
            v.dim = true;
            v.grey = true;
            // Nothing in yet: a dash, not the word beside the name again.
            if f.frac.is_none() && f.downloaded == 0 {
                v.reading = Reading::Dash;
            }
            if f.resumes {
                // i18n: beside a stopped download's percent: Resume goes on from there
                v.side = Side::Text(t("Resumes where it stopped"));
            }
        }
        Phase::Waiting => {
            v.reading = Reading::Dash;
            v.grey = true;
            v.value = Some(f.frac.unwrap_or(0.0));
            if let Some(q) = &f.queue {
                // i18n: beside a waiting download's dash, before the name of the queue it waits in (in the ink): "in Main queue"
                let before = t("in {queue}");
                let before = before
                    .split("{queue}")
                    .next()
                    .unwrap_or_default()
                    .trim_end();
                v.side = Side::Named(before.to_owned(), crate::i18n::isolate(q));
            }
        }
        Phase::Failed { .. } | Phase::WebPage => {
            let web = phase == Phase::WebPage;
            v.word = Some(if web {
                // i18n: a download's word beside the name: the site sent a web page instead of the file
                (t("Got a web page"), true)
            } else {
                // i18n: a download's word beside the name: the download failed
                (t("Stopped by an error"), true)
            });
            v.dim = true;
            if web {
                // Board 9: no reading, the strip, the reason and the advice.
                v.reading = Reading::None;
            } else if f.frac.is_none() && f.downloaded == 0 {
                v.reading = Reading::Dash;
            } else if known {
                v.side = Side::Figure(amount, None);
            }
            v.strip = Some(Strip::Broken(f.frac.unwrap_or(0.0) as f32));
            v.under = if web {
                Under::Message {
                    // i18n: a download's reason line when the site sent a web page instead of the file
                    text: t(
                        "The site sent a web page instead of the file, such as a waiting page or a check.",
                    ),
                    error: true,
                    // i18n: a download's line under the reason when the site sent a web page instead of the file
                    advice: Some(t(
                        "Open it in your browser. When the file starts, it comes back to Grabbit.",
                    )),
                }
            } else {
                Under::Message {
                    // The engine's reasons are phrases written to follow "Error: " (lower case);
                    // on a line of their own they start a sentence (board 4).
                    text: f.reason.as_deref().map(sentence).unwrap_or_else(|| {
                        // i18n: a failed download's line when it wasn't told why
                        t("It stopped, and Grabbit wasn't told why.")
                    }),
                    error: true,
                    // The link expired (board 4): a new address carries it on where it can
                    // resume and something shows as in; else it starts over.
                    advice: (phase == Phase::Failed { new_address: true }).then(|| {
                        let figure = f
                            .frac
                            .filter(|_| f.resumes)
                            .map(reading_figure)
                            .filter(|n| n != "0" && n != "0.0");
                        match figure {
                            Some(n) => fmt(
                                // i18n: a download's line under the reason when the download's link expired: {percent} how far it is, as "63%"
                                "Refresh the download address and it carries on from {percent}.",
                                &[("percent", &format!("{n}%"))], // not translated: a percentage
                            ),
                            // i18n: a download's line under the reason when the download's link expired and it starts over (nothing in yet, or its server can't resume)
                            None => t("Refresh the download address to start it again."),
                        }
                    }),
                }
            };
        }
        Phase::Finishing => {
            let all = fmt(
                // i18n: a download's line once every byte is in: {size} the whole size, as "All 5.80 GB received"
                "All {size} received",
                &[("size", &crate::model::size(f.size.unwrap_or(f.downloaded)))],
            );
            let (side, naming) = match f.after {
                After::Join => {
                    // i18n: a download's word beside the name while a video's picture and sound are joined into one file
                    v.word = Some((t("Joining picture and sound"), false));
                    // i18n: beside the percent while a video's picture and sound are joined: "45% joined"
                    (t("joined"), String::new())
                }
                After::Check => {
                    // i18n: a download's word beside the name while the finished file is checked against its checksum
                    v.word = Some((t("Checking the file"), false));
                    // i18n: beside the percent while the finished file is checked against its checksum: "45% checked"
                    (t("checked"), String::new())
                }
                After::Write => {
                    // i18n: a download's word beside the name once every byte is in: the file is written out and named
                    v.word = Some((t("Finishing"), false));
                    v.reading = Reading::Percent(1.0);
                    v.strip = Some(Strip::Plain {
                        fraction: 1.0,
                        after: false,
                    });
                    (
                        // i18n: beside "100%" once every byte is in: the file is being written out
                        t("Writing the file"),
                        fmt(
                            // i18n: a download's line while the finished file is written out: {file} its name
                            "Naming it {file}",
                            &[("file", &crate::i18n::isolate(&f.name))],
                        ),
                    )
                }
            };
            // A join's or a check's percent only when it is known (a dash before that, not the
            // download's own 100%).
            v.side = Side::Text(side);
            if f.after != After::Write {
                match f.after_frac {
                    Some(x) => v.reading = Reading::Percent(x),
                    None => {
                        v.reading = Reading::Dash;
                        v.side = Side::None;
                    }
                }
            }
            v.under = Under::Detail(all, naming);
        }
        Phase::Checking => {
            // i18n: a torrent's status while it reads its files and checks every piece
            v.word = Some((t("Checking files"), false));
            let (done, total) = f.checked.unwrap_or((0, 0));
            let x = if total > 0 {
                (done as f64 / total as f64).clamp(0.0, 1.0)
            } else {
                0.0
            };
            v.reading = Reading::Percent(x);
            v.side = Side::Text(t("checked"));
            v.strip = Some(Strip::Plain {
                fraction: x as f32,
                after: false,
            });
            v.grey = true;
            v.under = Under::Detail(
                fmt(
                    // i18n: a torrent's line while it checks its files: {amount} how much is checked, as "272 of 734.60 MB checked"
                    "{amount} checked",
                    &[("amount", &so_far(done, Some(total)))],
                ),
                // i18n: a torrent's line while it checks its files: after the check it downloads the pieces it lacks
                t("Then it downloads what's missing"),
            );
        }
        Phase::Service => {
            let (service, x) = f.service.clone().unwrap_or_default();
            let service = crate::i18n::isolate(&service);
            v.word = Some((
                // i18n: a download's word beside the name: {service} the debrid service downloading the torrent first ("At Real-Debrid")
                fmt("At {service}", &[("service", &service)]),
                false,
            ));
            v.reading = x.map_or(Reading::Dash, Reading::Percent);
            v.side = Side::Text(fmt(
                // i18n: beside the percent while a debrid service downloads the torrent: "62% at Real-Debrid"
                "at {service}",
                &[("service", &service)],
            ));
            v.strip = Some(Strip::Striped(x.unwrap_or(0.0) as f32));
            v.under = Under::Detail(
                // i18n: a download's line while a debrid service downloads the torrent first
                t("The service downloads it first"),
                // i18n: a download's line while a debrid service downloads the torrent: then Grabbit gets the files from it, fast
                t("Then it comes here at full speed"),
            );
        }
        Phase::Sharing => {
            v.word = None;
            // i18n: a finished torrent's reading in its details: it is shared with other peers
            v.reading = Reading::Word(t("Sharing"));
            let s = f.sharing.clone().unwrap_or_default();
            // i18n: after a torrent's share ratio in its details, smaller: "0.42 ratio"
            v.side = Side::Figure(s.ratio, Some(t("ratio")));
            v.strip = Some(Strip::Plain {
                fraction: 1.0,
                after: false,
            });
            v.value = Some(1.0);
            let sent = match s.peers {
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
            let shared = if s.secs > 0 {
                fmt(
                    // i18n: a sharing torrent's line: {time} how long it has been shared, as "shared for 1 hour(s) 12 min"
                    "shared for {time}",
                    &[("time", &crate::model::time(s.secs as f64))],
                )
            } else {
                String::new()
            };
            v.under = Under::Detail(sent, shared);
        }
    }
    if v.value.is_none()
        && let Reading::Percent(x) = v.reading
    {
        v.value = Some(x);
    }
    v
}

/// The words before the name in the finishing line ("Naming it "), which the detail line cuts in
/// the middle so the name's end shows; never empty (nothing else is cut that way).
fn naming_lead() -> &'static str {
    // i18n: a download's line while the finished file is written out: {file} its name
    let s = crate::i18n::t("Naming it {file}");
    s.split("{file}")
        .next()
        .filter(|l| !l.is_empty())
        .unwrap_or("\u{0}")
}

/// A finished download's look (plan 13d, boards 5, 7): "Done" with the size at the row's end, the
/// strip whole, the number of files under it (nothing for one file).
pub fn done_view(size: u64, files: usize) -> StateView {
    let count = if files > 1 {
        // i18n: under a finished download's strip: how many files the download saved
        crate::i18n::tn(files as u64, "{n} file", "{n} files")
    } else {
        String::new()
    };
    StateView {
        word: None,
        // i18n: a finished download's reading: the download finished
        reading: Reading::Word(crate::i18n::t("Done").to_owned()),
        dim: false,
        side: Side::Figure(crate::model::size(size), None),
        strip: Some(Strip::Plain {
            fraction: 1.0,
            after: false,
        }),
        grey: false,
        under: Under::Detail(count, String::new()),
        value: Some(1.0),
    }
}

// ---- the look's parts ------------------------------------------------------------------------

fn font(size: f32, family: &str) -> FontId {
    FontId::new(size, FontFamily::Name(family.into()))
}

/// The interface's face (Geist under Graphite), at `size`.
fn face(size: f32) -> FontId {
    font(size, "tahoma")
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

/// `s` from `x` to at most `right` (English x), cut with "..." and then whole on hover; its
/// right-click menu copies it.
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
    winui::copyable(ui, rc, salt, s, shown != s);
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
    winui::copyable(ui, rc, salt, s, shown != s);
    rc
}

/// A flat 24-point button showing only Graphite's `icon` in the muted ink, its face under the
/// pointer (the hover token); `tip` (English) its name and its tooltip, under the pointer and on
/// keyboard focus.
fn icon_button(ui: &mut Ui, rc: Rect, icon: &str, tip: &str) -> Response {
    let id = egui::Id::unique(("progress-icon-button", ui.ctx().viewport_id(), icon));
    let resp = ui.interact(rc, id, Sense::click());
    winui::focus_on_press(&resp);
    let tip = crate::i18n::t(tip);
    winui::expose(&resp, egui::Role::Button, tip, true, None);
    let p = ui.painter();
    if resp.hovered() || resp.has_focus() {
        p.rect_filled(rc, 4.0, crate::theme::colors().button_hot);
    }
    let glyph = Rect::from_center_size(rc.center(), vec2(13.0, 13.0));
    crate::themeicons::paint_graphite_in(ui, p, icon, glyph, muted());
    winui::show_focus(ui, &resp, rc);
    winui::tip(resp, tip)
}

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
    /// Nothing to say yet (a download waiting its turn): a dash, not read out.
    Dash,
    /// No reading at all (a web page instead of the file, board 9): its row left empty.
    None,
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
const MIN_PART: f32 = 3.0;
/// More segments than this make the strip one plain fill.
const MAX_PARTS: usize = 48;
/// The gap between segments, and the cursor's tick.
const PART_GAP: f32 = 1.0;
const TICK_W: f32 = 2.0;

/// A file's segments (`segments`: each one's start and bytes done, as drawn) across `width`
/// points of a file of `total` bytes: each as wide as its share of the file (from its start to
/// the next one's, as the engine splits the file), filled from its start as far as it has
/// come, a tick at its cursor while it is still being written. One narrower than 3 points (the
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

/// What the strip shows for this download (`drawn`: the fraction and the segments as they
/// glide, progress.rs's `Glide`).
fn strip_of(
    item: &Item,
    snap: Option<&Snapshot>,
    merging: Option<f64>,
    d: Option<&Details>,
    drawn: (f64, &[(u64, f64)]),
    no_size: bool,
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
        let cols = d.pieces.len().min(STRIP_W as usize);
        return Strip::Pieces(
            (0..cols)
                .map(|c| super::piece_column(&d.pieces, c, cols))
                .collect(),
        );
    }
    if Kind::of(item) == Kind::File
        && let Some(total) = item.size.filter(|s| *s > 0)
        && let Some(parts) = segment_parts(drawn.1, total, STRIP_W)
    {
        return Strip::Segments(parts);
    }
    Strip::Plain {
        fraction: drawn.0 as f32,
        after: false,
    }
}

/// The strip at the left block's place, filled in the accent, or `grey` (stopped, waiting, a
/// torrent's check: nothing moving, or nothing downloaded yet).
fn paint_strip(p: &egui::Painter, o: Pos2, strip: &Strip, grey: bool) {
    let c = crate::theme::colors();
    let track = c.meter_track;
    let fill = if grey { muted() } else { c.progress_bar };
    let at = |x0: f32, x1: f32| r(o, EDGE + x0, STRIP_Y, (x1 - x0).max(0.0), STRIP_H);
    match strip {
        Strip::Broken(fraction) => {
            let x = STRIP_W * fraction.clamp(0.0, 1.0);
            winui::solid(p, at(0.0, x), fill);
            // The missing part: the error track, hatched at 135° (5 points a stripe, 2 of them
            // the hatch's), as the board's repeating gradient.
            let missing = at(x, STRIP_W);
            winui::solid(p, missing, c.strip_error);
            let clip = p.with_clip_rect(missing.intersect(p.clip_rect()));
            let ink = Stroke::new(2.0, c.strip_error_hatch);
            let mut sx = missing.left() - STRIP_H;
            while sx < missing.right() {
                clip.line_segment(
                    [
                        pos2(sx, missing.bottom()),
                        pos2(sx + STRIP_H, missing.top()),
                    ],
                    ink,
                );
                sx += 7.0;
            }
        }
        Strip::Striped(fraction) => {
            winui::solid(p, at(0.0, STRIP_W), track);
            // 4 points of the accent, 2 of its track, as far as the service has come.
            let end = STRIP_W * fraction.clamp(0.0, 1.0);
            let mut x = 0.0;
            while x < end {
                winui::solid(p, at(x, (x + 4.0).min(end)), fill);
                winui::solid(p, at(x + 4.0, (x + 6.0).min(end)), c.strip_accent);
                x += 6.0;
            }
        }
        Strip::Empty => winui::solid(p, at(0.0, STRIP_W), track),
        Strip::Plain { fraction, after } => {
            let back = if *after { c.strip_accent } else { track };
            winui::solid(p, at(0.0, STRIP_W), back);
            winui::solid(p, at(0.0, STRIP_W * fraction.clamp(0.0, 1.0)), fill);
        }
        Strip::Segments(parts) => {
            for part in parts {
                winui::solid(p, at(part.x0, part.x1), track);
                winui::solid(p, at(part.x0, part.fill), fill);
            }
            // The ticks over the fills, as high as the strip (the boards clip them to it).
            for part in parts.iter().filter(|g| g.tick) {
                let x = part.fill.min(part.x1 - TICK_W).max(part.x0);
                winui::solid(p, at(x, x + TICK_W), ink());
            }
        }
        Strip::Pieces(cols) => {
            winui::solid(p, at(0.0, STRIP_W), track);
            let w = STRIP_W / cols.len().max(1) as f32;
            for (i, lit) in cols.iter().enumerate().filter(|(_, l)| **l > 0.0) {
                let x = i as f32 * w;
                winui::solid(p, at(x, x + w), fill.gamma_multiply(*lit));
            }
        }
    }
}

/// The name (13/500) at the top, the state's `word` at the row's end (in the error colour for
/// a failure), `width` wide.
fn paint_name(
    ui: &Ui,
    p: &egui::Painter,
    o: Pos2,
    width: f32,
    name: &str,
    word: Option<&(String, bool)>,
) {
    let right = o.x + EDGE + width;
    let mut name_right = right;
    if let Some((word, error)) = word {
        let c = if *error { winui::ERROR() } else { muted() };
        let room = width / 2.0;
        let rc = cell_right(
            ui,
            p,
            face(12.0),
            right - room,
            o.y + NAME_BASE,
            right,
            word,
            c,
            "progress-word",
        );
        name_right = rc.left() - 16.0;
    }
    cell(
        ui,
        p,
        medium(13.0),
        o.x + EDGE,
        o.y + NAME_BASE,
        name_right,
        name,
        ink(),
        "progress-name",
    );
}

/// The reading as it is read out: "41%", "214.00 MB", a word; nothing for a dash.
fn spoken_reading(reading: &Reading) -> Option<String> {
    match reading {
        Reading::Percent(f) => Some(format!("{}%", reading_figure(*f))), // not translated: a percentage
        Reading::Amount(b) => Some(crate::model::size(*b)),
        Reading::Word(w) => Some(w.clone()),
        Reading::Dash | Reading::None => None,
    }
}

/// What the strip says to a screen reader in a state: its word, the reading, what is beside it
/// and the row under it (a message is read out on its own, as an alert).
pub fn spoken(view: &StateView) -> String {
    let mut parts: Vec<String> = Vec::new();
    if let Some((w, _)) = &view.word {
        parts.push(w.clone());
    }
    parts.extend(spoken_reading(&view.reading));
    match &view.side {
        Side::Figure(v, Some(unit)) => parts.push(format!("{v} {unit}")), // not translated: a figure and its unit
        Side::Figure(v, None) | Side::Text(v) => parts.push(v.clone()),
        Side::Named(before, name) => parts.push(format!("{before} {name}")), // not translated: words and a name
        Side::None => {}
    }
    if let Under::Detail(start, end) = &view.under {
        parts.extend([start, end].into_iter().filter(|s| !s.is_empty()).cloned());
    }
    parts.join(", ") // not translated: a list
}

/// A state's look under the name (plan 13d): the reading (greyed for a
/// download that isn't moving) with what is beside it at the row's end, the strip (one progress
/// value for screen readers, its parts hidden from them) and the row under it, a detail line or
/// the state's message in its place.
pub(crate) fn paint_state(ui: &Ui, p: &egui::Painter, o: Pos2, view: &StateView, strip: &Strip) {
    let right = o.x + EDGE + LEFT_W;
    let base = o.y + READ_BASE;
    let x = o.x + EDGE;
    // What is beside the reading first: the reading ends before it.
    let side_left = match &view.side {
        Side::None => right,
        Side::Figure(v, unit) => {
            let end = match unit {
                Some(u) => draw_right(p, face(12.0), right, base, u, muted()).left() - 4.0,
                None => right,
            };
            draw_right(p, figures(15.0), end, base, v, secondary()).left()
        }
        Side::Text(s) => cell_right(
            ui,
            p,
            face(15.0),
            x + LEFT_W / 2.0,
            base,
            right,
            s,
            secondary(),
            "progress-side",
        )
        .left(),
        // The name in the ink, the words before it in the secondary ink (board 8).
        Side::Named(before, name) => {
            let rc = cell_right(
                ui,
                p,
                face(15.0),
                x + LEFT_W / 2.0,
                base,
                right,
                name,
                ink(),
                "progress-side",
            );
            draw_right(p, face(15.0), rc.left() - 4.0, base, before, secondary()).left()
        }
    };
    let (number, unit_ink) = if view.dim {
        (secondary(), secondary())
    } else {
        (ink(), secondary())
    };
    match &view.reading {
        Reading::Percent(f) => {
            let n = reading_figure(*f);
            let rc = winui::text_font(p, figures(28.0), x, base, &n, number);
            winui::text_font(p, figures(16.0), rc.right(), base, "%", unit_ink);
        }
        Reading::Amount(b) => {
            let s = crate::model::size(*b);
            let (n, unit) = s.rsplit_once(' ').unwrap_or((&s, ""));
            let rc = winui::text_font(p, figures(28.0), x, base, n, number);
            winui::text_font(p, figures(16.0), rc.right() + 4.0, base, unit, unit_ink);
        }
        Reading::Word(w) => {
            cell(
                ui,
                p,
                medium(28.0),
                x,
                base,
                side_left - 16.0,
                w,
                number,
                "progress-reading",
            );
        }
        Reading::Dash => {
            winui::text_font(p, figures(28.0), x, base, "-", muted()); // not translated: a dash
        }
        Reading::None => {}
    }

    // No reading (board 9): the strip and the lines under it go up into its row's place.
    let o = if view.reading == Reading::None {
        o - vec2(0.0, NO_READING_LIFT)
    } else {
        o
    };
    paint_strip(p, o, strip, view.grey);
    let id = egui::Id::unique(("progress-strip", ui.ctx().viewport_id()));
    let resp = ui.interact(r(o, EDGE, STRIP_Y, STRIP_W, STRIP_H), id, Sense::hover());
    winui::expose_value(&resp, egui::Role::ProgressIndicator, &spoken(view), true);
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

    // The row under the strip.
    let detail = o.y + DETAIL_BASE;
    match &view.under {
        Under::Detail(start, end) => {
            let mut start_right = right;
            if !end.is_empty() {
                // A file's name cut in the middle, so its end shows ("Naming it ubuntu-...iso");
                // the rest (a speed and its limit) from the end.
                let f = figures(12.0);
                let shown = if end.starts_with(naming_lead()) {
                    winui::ellipsize_middle(p, &f, end, LEFT_W / 2.0)
                } else {
                    winui::ellipsize(p, &f, end, LEFT_W / 2.0)
                };
                let rc = draw_right(p, f, right, detail, &shown, muted());
                winui::copyable(ui, rc, "progress-rate", end, shown != *end);
                start_right = rc.left() - 16.0;
            }
            cell(
                ui,
                p,
                figures(12.0),
                x,
                detail,
                start_right,
                start,
                muted(),
                "progress-amount",
            );
        }
        Under::Message {
            text,
            error,
            advice,
        } => {
            let c = if *error { winui::ERROR() } else { ink() };
            let base = detail + 2.0;
            // Under a reading, a reason with advice and the advice take a line each (an
            // expired link, board 4); without one, two each (board 9).
            let max = if advice.is_some() && view.reading != Reading::None {
                1
            } else {
                MESSAGE_LINES
            };
            let (rc, n) = message_lines(ui, p, x, base, right, text, c, max, "progress-reason");
            let id = egui::Id::unique(("progress-reason", ui.ctx().viewport_id()));
            let resp = ui.interact(rc, id, Sense::hover());
            winui::expose(&resp, egui::Role::Alert, text, true, None);
            if let Some(advice) = advice {
                // 4 under the reason (board 9).
                let base = base + n as f32 * MESSAGE_LINE + 4.0;
                let (rc, _) = message_lines(
                    ui,
                    p,
                    x,
                    base,
                    right,
                    advice,
                    secondary(),
                    max,
                    "progress-advice",
                );
                let id = egui::Id::unique(("progress-advice", ui.ctx().viewport_id()));
                let resp = ui.interact(rc, id, Sense::hover());
                winui::expose(&resp, egui::Role::Label, advice, true, None);
            }
        }
    }
}

/// How far up the strip and the lines under it go without a reading: its row and the room
/// above it (board 9: the strip 12 under the name).
const NO_READING_LIFT: f32 = 44.0;
/// A message's lines (13/20, the boards' `.msg`), two at most.
const MESSAGE_LINE: f32 = 20.0;
const MESSAGE_LINES: usize = 2;
/// `lines` as a message shows them: as they are when they are few enough; else the first ones
/// and the rest joined in the last (cut with "..." when drawn, whole on hover).
pub fn at_most(mut lines: Vec<String>, n: usize) -> Vec<String> {
    if lines.len() > n && n > 0 {
        let rest = lines.split_off(n - 1).join(" ");
        lines.push(rest);
    }
    lines
}

/// A state's message from English `x` to `right`, its first baseline at `base`: wrapped in at
/// most `max` lines (the last cut with "..." when it is longer, whole on hover). The rect it
/// takes and its lines.
#[allow(clippy::too_many_arguments)]
fn message_lines(
    ui: &Ui,
    p: &egui::Painter,
    x: f32,
    base: f32,
    right: f32,
    text: &str,
    c: Color32,
    max: usize,
    salt: &str,
) -> (Rect, usize) {
    let f = face(13.0);
    let lines = at_most(winui::wrap_lines_font(p, f.clone(), text, right - x), max);
    let mut rc = Rect::NOTHING;
    for (k, line) in lines.iter().enumerate() {
        let y = base + k as f32 * MESSAGE_LINE;
        let shown = winui::ellipsize(p, &f, line, right - x);
        rc = rc.union(winui::text_font(p, f.clone(), x, y, &shown, c));
        if shown != *line {
            winui::copyable(ui, rc, (salt, k), text, true);
        }
    }
    (rc, lines.len())
}

/// A fact's key at the start of its row (12, muted), naming the box or list after it.
fn key(p: &egui::Painter, o: Pos2, y: f32, tall: bool, label: &str) {
    let base = if tall { 17.0 } else { 12.0 };
    winui::caption_font(
        p,
        face(12.0),
        o.x + EDGE,
        o.y + y + base,
        crate::i18n::t(label),
        muted(),
    );
}

/// The dock's Info: the facts `rows` from `top`. The action asked for (the folder or copy buttons).
#[allow(clippy::too_many_arguments)]
fn fact_rows(
    pr: &mut Progress,
    ui: &mut Ui,
    p: &egui::Painter,
    o: Pos2,
    item: &Item,
    snap: Option<&Snapshot>,
    d: Option<&Details>,
    top: f32,
    rows: &[Fact],
) -> Action {
    let mut action = Action::None;
    let right = o.x + EDGE + LEFT_W;
    let x = o.x + VALUE_X;
    let st = d.and_then(|d| d.stats.as_ref());
    // A value with a 24-point button right after it (2 apart).
    let button_after = |rc: Rect, y: f32| {
        let bx = (rc.right() + 2.0).min(right - ICON_BUTTON) - o.x;
        r(o, bx, y - 4.0, ICON_BUTTON, ICON_BUTTON)
    };
    let mut y = top;
    for &fact in rows {
        let base = o.y + y + 12.0;
        match fact {
            Fact::Saved => {
                // i18n: label in a download's details: the folder the download is saved in
                key(p, o, y, false, crate::i18n::mark("Saved to"));
                let folder = match &item.torrent {
                    Some(spec) => spec.folder.clone(),
                    None => item
                        .dest
                        .parent()
                        .map(|f| f.to_path_buf())
                        .unwrap_or_default(),
                };
                let path = crate::dialogs::display_path(&folder);
                let f = face(13.0);
                let shown = winui::ellipsize_middle(p, &f, &path, right - ICON_BUTTON - 2.0 - x);
                let rc = winui::text_font(p, f, x, base, &shown, ink());
                winui::copyable(ui, rc, "saved-to", &path, shown != path);
                // i18n: a download's button beside its folder: shows the download in its folder
                let tip = crate::i18n::mark("Open folder");
                if icon_button(ui, button_after(rc, y), "cat-folder-open", tip).clicked() {
                    action = Action::OpenFolder;
                }
            }
            Fact::Source => {
                // i18n: label in a download's details: where the download comes from (its address)
                key(p, o, y, false, crate::i18n::mark("From"));
                if let Some(spec) = &item.torrent {
                    // i18n: a torrent's From row in its details: it comes from a magnet link (the button beside it copies it)
                    let label = crate::i18n::t("Magnet link");
                    let rc = winui::text_font(p, face(13.0), x, base, label, secondary());
                    let tip = crate::i18n::fmt(
                        // i18n: tooltip on a torrent's From row: {hash} = the torrent's info hash
                        crate::i18n::t("Info hash {hash}"),
                        &[("hash", &crate::i18n::ltr(&spec.hash))],
                    );
                    // A Tab stop of its own, so the keyboard reads its info hash too.
                    let id = egui::Id::unique(("from-hash", ui.ctx().viewport_id()));
                    let resp = ui.interact(rc, id, Sense::focusable_noninteractive());
                    winui::expose(&resp, egui::Role::Label, label, true, None);
                    // Its info hash read after its name, as its tooltip shows it.
                    let described = tip.clone();
                    resp.ctx
                        .accesskit_node_builder(resp.id, |n| n.set_description(described));
                    winui::show_focus(ui, &resp, rc.expand(2.0));
                    winui::tip(resp, &tip);
                    let copy = crate::i18n::mark("Copy magnet link");
                    if icon_button(ui, button_after(rc, y), "gx-copy", copy).clicked() {
                        action = Action::Torrent(TorrentCmd::CopyMagnet);
                    }
                } else if item.remote.is_some() {
                    // Its files come from a debrid service: no address of its own to copy.
                    let service = pr.service.as_deref().unwrap_or_else(|| {
                        // i18n: the From row of a download whose debrid account was removed from Options
                        crate::i18n::t("A debrid service")
                    });
                    cell(
                        ui,
                        p,
                        face(13.0),
                        x,
                        base,
                        right,
                        service,
                        secondary(),
                        "from-service",
                    );
                } else {
                    let url = crate::i18n::ltr(item.url.as_str());
                    let rc = cell(
                        ui,
                        p,
                        figures(13.0),
                        x,
                        base,
                        right - ICON_BUTTON - 2.0,
                        &url,
                        secondary(),
                        "from-url",
                    );
                    let copy = crate::i18n::mark("Copy address");
                    if icon_button(ui, button_after(rc, y), "gx-copy", copy).clicked() {
                        action = Action::CopyAddress;
                    }
                }
            }
            Fact::Server => {
                // i18n: label before where a download's server is (its country and round trip)
                key(p, o, y, false, crate::i18n::mark("Server"));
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
                key(p, o, y, false, crate::i18n::mark("Can resume"));
                let v = match item.resumable {
                    Some(true) => crate::i18n::t("Yes"),
                    Some(false) => crate::i18n::t("No"),
                    None => "",
                };
                winui::text_font(p, face(13.0), x, base, v, ink());
            }
            Fact::Format => {
                // i18n: label in a video's details: the kind of file it makes
                key(p, o, y, false, crate::i18n::mark("Format"));
                cell(
                    ui,
                    p,
                    face(13.0),
                    x,
                    base,
                    right,
                    &format_of(item),
                    ink(),
                    "format",
                );
            }
            Fact::By => {
                // i18n: label in a video's details: the program that downloads it
                key(p, o, y, false, crate::i18n::mark("Downloaded by"));
                let why = pr.sample_helper.clone().or_else(|| item.video_helper());
                let by = match (&why, item.gallery.is_some()) {
                    (Some(why), _) => super::helper_line(why),
                    // i18n: a gallery's "Downloaded by" row: the helper program that downloads it
                    (None, true) => crate::i18n::t("gallery-dl").to_owned(),
                    // i18n: a video's "Downloaded by" row: Grabbit downloads its streams itself
                    (None, false) => crate::i18n::t("Grabbit").to_owned(),
                };
                cell(ui, p, face(13.0), x, base, right, &by, secondary(), "by");
            }
            Fact::Peers => {
                key(p, o, y, false, crate::i18n::mark("Peers"));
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
                cell(ui, p, figures(13.0), x, base, right, &peers, ink(), "peers");
            }
            Fact::Sent => {
                // What it sent in all its runs (#39; librqbit counts only this one), against
                // what it has; Ratio beside it (the boards' 88 | 1fr | 56 | 1fr).
                // i18n: how much was sent to other peers
                key(p, o, y, false, crate::i18n::mark("Sent"));
                if let Some(spec) = &item.torrent {
                    let half = (LEFT_W - 88.0 - 56.0) / 2.0;
                    let ratio_x = VALUE_X + half;
                    let sent = crate::model::size(spec.uploaded);
                    let end = o.x + ratio_x - GAP;
                    cell(ui, p, figures(13.0), x, base, end, &sent, ink(), "sent");
                    // i18n: label in a torrent's details: sent divided by received
                    let ratio_label = crate::i18n::t("Ratio");
                    winui::text_font(p, face(12.0), o.x + ratio_x, base, ratio_label, muted());
                    let done = st.map_or(item.downloaded, |s| s.done);
                    let ratio = crate::torrents::share_ratio_text(spec.uploaded, done);
                    let rx = o.x + ratio_x + 56.0;
                    cell(
                        ui,
                        p,
                        figures(13.0),
                        rx,
                        base,
                        right,
                        &ratio,
                        ink(),
                        "ratio",
                    );
                }
            }
            Fact::Pieces => {
                key(p, o, y, false, crate::i18n::mark("Pieces"));
                let pieces = d.map_or(String::new(), |d| pieces_line(&d.pieces, d.piece_length));
                cell(
                    ui,
                    p,
                    figures(13.0),
                    x,
                    base,
                    right,
                    &pieces,
                    ink(),
                    "pieces",
                );
            }
            Fact::Limit if item.torrent.is_some() => limits(pr, ui, p, o, Limits::Both, y),
            Fact::Limit => limits(pr, ui, p, o, Limits::Down, y),
            Fact::UpLimit => limits(pr, ui, p, o, Limits::Up, y),
            Fact::WhenDone => when_done(pr, ui, p, o, item.torrent.is_some(), y),
            // Drawn with Limit and with When done.
            Fact::Remember | Fact::Note | Fact::Force => {}
        }
        y += fact.height() + GAP;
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

/// The Limit row (the old Speed Limiter tab's, plan 13b) at `y`: this download's limit, a
/// torrent's upload limit beside it (alone for a sharing one); Remember for this file and its
/// note under a download limit. Reported to the app as typed.
fn limits(pr: &mut Progress, ui: &mut Ui, p: &egui::Painter, o: Pos2, which: Limits, y: f32) {
    // i18n: label in a download's details: its speed limit
    key(p, o, y, true, crate::i18n::mark("Limit"));
    // A typed rate applies once typed (focus leaves, Enter), not at each digit (typing 100 would
    // throttle to 1, then 10 KB/s on the way). A rate a screen reader or UI Automation sets (Set
    // value) applies at once: there is no typing to wait for, and often no focus to leave.
    let typed = |ui: &Ui, rate_box: &egui::Response| {
        rate_box.lost_focus()
            || (rate_box.has_focus() && winui::enter_pressed(ui))
            || winui::value_set_by_assistive(rate_box)
    };
    let was_on = pr.limiter;
    let mut down_typed = false;
    let mut down_box = None;
    // Where the upload limit starts, and where the unit goes.
    let mut up_x = VALUE_X;
    let mut unit_x = VALUE_X;
    if which != Limits::Up {
        let (down_label, box_x, box_w) = if which == Limits::Both {
            // i18n: a torrent's Limit row: the download limit's check box (then the upload one, "Up")
            (crate::i18n::mark("Down"), VALUE_X + 60.0, 56.0)
        } else {
            // i18n: a download's Limit row: the check box before its speed limit box
            (crate::i18n::mark("Limit to"), VALUE_X + 76.0, 72.0)
        };
        winui::checkbox_until(
            ui,
            o + vec2(VALUE_X, y + 7.0),
            &mut pr.limiter,
            down_label,
            true,
            Some(o.x + box_x - 6.0),
        );
        let rate_box = winui::edit_right(
            ui,
            r(o, box_x, y, box_w, ROW_H),
            &mut pr.limit_kb,
            pr.limiter,
        );
        pr.limit_kb.retain(|c| c.is_ascii_digit());
        down_typed = typed(ui, &rate_box);
        down_box = Some(rate_box);
        // Board 3: Up 16 after the Down box.
        up_x = box_x + box_w + 16.0;
        unit_x = box_x + box_w + GAP;
    }
    if which != Limits::Down {
        let was_up = pr.up_on;
        // Its box 8 after its caption (the check box's caption is 16 after the box's start,
        // winui::checkbox_light_until).
        // i18n: a torrent's Limit row: the upload limit's check box (a limit for what it sends to others)
        let up_label = crate::i18n::mark("Up");
        let up_box_x = up_x + 16.0 + winui::text_width(p, crate::i18n::t(up_label)).ceil() + GAP;
        winui::checkbox_until(
            ui,
            o + vec2(up_x, y + 7.0),
            &mut pr.up_on,
            up_label,
            true,
            // Up to its box: checkbox_until keeps 5 before `until` itself, so the caption has
            // its width and 3 to spare (6 less here cut it to nothing: its room was 3 short).
            Some(o.x + up_box_x),
        );
        let up_box = winui::edit_right(ui, r(o, up_box_x, y, 56.0, ROW_H), &mut pr.up_kb, pr.up_on);
        pr.up_kb.retain(|c| c.is_ascii_digit());
        let kb: u64 = pr.up_kb.parse().unwrap_or(0);
        if (was_up != pr.up_on || (pr.up_on && typed(ui, &up_box))) && !(pr.up_on && kb == 0) {
            pr.pending_upload = Some(pr.up_on.then_some(kb * 1024));
        }
        draft(
            pr,
            &up_box,
            (pr.up_on && kb > 0).then_some(Draft::Up(kb * 1024)),
        );
        unit_x = up_box_x + 56.0 + GAP;
    }
    let on = (which != Limits::Up && pr.limiter) || (which != Limits::Down && pr.up_on);
    winui::text_font(
        p,
        face(12.0),
        o.x + unit_x,
        o.y + y + 17.0,
        // i18n: unit after a speed limit box: kilobytes per second
        crate::i18n::t("KB/s"),
        if on { muted() } else { super::disabled() },
    );
    if which == Limits::Up {
        return;
    }
    let remembered = pr.remember;
    let y = y + ROW_H + GAP;
    winui::checkbox(
        ui,
        o + vec2(VALUE_X, y + 2.0),
        &mut pr.remember,
        // i18n: a download's check box under its speed limit: keep the limit when the download stops and resumes
        "Remember for this file",
        true,
    );
    winui::text_font(
        p,
        face(12.0),
        o.x + VALUE_X,
        o.y + y + 16.0 + GAP + 12.0,
        // i18n: the note under "Remember for this file" in a download's details
        crate::i18n::t("Keeps this limit when the download stops and resumes."),
        muted(),
    );
    // An empty or zero rate isn't "unlimited" while the box is ticked: the limit stays as it was
    // until a rate is typed.
    let kb: u64 = pr.limit_kb.parse().unwrap_or(0);
    if (was_on != pr.limiter || (pr.limiter && down_typed) || remembered != pr.remember)
        && !(pr.limiter && kb == 0)
    {
        pr.pending_limit = Some((pr.limiter.then_some(kb * 1024), pr.remember));
    }
    if let Some(b) = down_box {
        let now = (pr.limiter && kb > 0).then_some(Draft::Down(kb * 1024, pr.remember));
        draft(pr, &b, now);
    }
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

/// When done's list at `y`, "Then keeps sharing" beside its first two choices for a torrent
/// that will, and "Force apps to close" under Shut down, Sleep and Hibernate.
fn when_done(pr: &mut Progress, ui: &mut Ui, p: &egui::Painter, o: Pos2, torrent: bool, y: f32) {
    // i18n: label in a download's details: what happens when the download finishes
    key(p, o, y, true, crate::i18n::mark("When done"));
    let w = if torrent { 184.0 } else { 200.0 };
    let (mut choice, mut force) = pr.when;
    if let Some(i) = winui::combo_light(
        ui,
        r(o, VALUE_X, y, w, ROW_H),
        &WHEN_DONE,
        choice,
        true,
        // The download's own: the dock shows one after another.
        &format!("progress-when-done-{}", pr.id),
    ) {
        choice = i;
        pr.pending_when = Some(Action::WhenDone { choice, force });
    }
    if torrent && pr.keep_sharing && choice <= 1 {
        winui::fit(
            ui,
            p,
            o.x + VALUE_X + w + 12.0,
            o.y + y + 17.0,
            // i18n: beside a torrent's When done choice: it goes on sharing after it finishes
            crate::i18n::t("Then keeps sharing"),
            muted(),
            o.x + EDGE + LEFT_W,
            "keeps-sharing",
        );
    }
    if choice >= 3
        && winui::checkbox(
            ui,
            o + vec2(VALUE_X, y + ROW_H + GAP + 2.0),
            &mut force,
            // i18n: under When done's Shut down, Sleep or Hibernate: don't let other programs delay it
            "Force apps to close",
            true,
        )
        .clicked()
    {
        pr.pending_when = Some(Action::WhenDone { choice, force });
    }
}

// ---- the right column ------------------------------------------------------------------------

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

/// A header over a part of the right column at `y`: its title, a figure at its end, a line
/// under it.
fn header(p: &egui::Painter, o: Pos2, y: f32, title: &str, end: &str, end_color: Color32) {
    let base = o.y + y + 12.0;
    winui::text_font(p, face(12.0), o.x + RIGHT_X, base, title, muted());
    draw_right(
        p,
        figures(12.0),
        o.x + RIGHT_X + RIGHT_W,
        base,
        end,
        end_color,
    );
    let line = crate::theme::colors().header_line;
    winui::solid(p, r(o, RIGHT_X, y + HEAD - 1.0, RIGHT_W, 1.0), line);
}

/// The speed graph at the right column's top (boards 2, 11): the last 60 s with the limit as a
/// dashed line; its summary for screen readers. Where it ends.
fn graph(ui: &Ui, p: &egui::Painter, o: Pos2, pr: &Progress) -> f32 {
    let limit = pr.limit.map(|l| l.rate() as f64);
    let limit_text = limit.map_or(String::new(), |l| {
        crate::i18n::fmt(
            // i18n: at the end of the speed graph's header: {rate} = the speed limit
            crate::i18n::t("limit {rate}"),
            &[("rate", &crate::model::limit_rate(l as u64))],
        )
    });
    // i18n: the speed graph's header in a download's details
    header(
        p,
        o,
        TOP,
        crate::i18n::t("Speed, last 60 s"),
        &limit_text,
        muted(),
    );
    let top = TOP + HEAD + GAP;
    let rc = r(o, RIGHT_X, top, RIGHT_W, GRAPH_H);
    let readings = pr.speed.readings();
    let peak = readings.iter().copied().fold(0.0, f64::max);
    // The higher of the peak and the limit 4 points under the graph's top.
    let scale = peak.max(limit.unwrap_or(0.0));
    let y_of = |v: f64| {
        if scale > 0.0 {
            rc.bottom() - (v / scale) as f32 * (GRAPH_H - 4.0)
        } else {
            rc.bottom() - 1.0
        }
    };
    if let Some(l) = limit {
        let y = y_of(l);
        p.extend(egui::Shape::dashed_line(
            &[pos2(rc.left(), y), pos2(rc.right(), y)],
            Stroke::new(1.0, muted()),
            3.0,
            3.0,
        ));
    }
    let n = readings.len();
    if n > 1 {
        let step = RIGHT_W / (Sampler::KEPT - 1) as f32;
        let points: Vec<Pos2> = readings
            .iter()
            .enumerate()
            .map(|(k, v)| pos2(rc.right() - (n - 1 - k) as f32 * step, y_of(*v)))
            .collect();
        p.add(egui::Shape::line(points, Stroke::new(1.0, secondary())));
    }
    let now = crate::model::rate(readings.back().copied().unwrap_or(0.0));
    let peak_s = crate::model::rate(peak);
    let summary = match limit {
        Some(l) => crate::i18n::fmt(
            // i18n: the speed graph for screen readers: {now} the speed now, {peak} the fastest in the last minute, {limit} the speed limit
            crate::i18n::t("Speed, last minute: {now} now, peak {peak}, limit {limit}"),
            &[
                ("now", &now),
                ("peak", &peak_s),
                ("limit", &crate::model::limit_rate(l as u64)),
            ],
        ),
        None => crate::i18n::fmt(
            // i18n: the speed graph for screen readers: {now} the speed now, {peak} the fastest in the last minute
            crate::i18n::t("Speed, last minute: {now} now, peak {peak}"),
            &[("now", &now), ("peak", &peak_s)],
        ),
    };
    let id = egui::Id::unique(("progress-graph", ui.ctx().viewport_id()));
    let resp = ui.interact(rc, id, Sense::hover());
    winui::expose(&resp, egui::Role::Image, &summary, true, None);
    top + GRAPH_H
}

/// A table's column: its title (English), its width (0: the room left), its text at its end.
struct Col {
    title: &'static str,
    w: f32,
    end: bool,
}

/// A table's cell: its text, its colour, in figures or not.
type Cell = (String, Color32, bool);

/// The room between a table's columns, and the room its scroll bar keeps at its end.
const COL_GAP: f32 = 12.0;
const BAR: f32 = 8.0;
/// What a table's columns share.
const TABLE_W: f32 = RIGHT_W - BAR;

/// A table of the right column at `y` (boards 2, 3, 10, 12): its column titles in a 24-point
/// row, then rows 26 high each with a line under it, `shown` at once, scrolled by the wheel and
/// a thin bar at its end (room kept for it). `checks`: a box before each row (a torrent's
/// Files, the first column's); the row whose box was clicked.
#[allow(clippy::too_many_arguments)]
fn table(
    ui: &mut Ui,
    p: &egui::Painter,
    o: Pos2,
    y: f32,
    shown: usize,
    id: &str,
    cols: &[Col],
    rows: &[Vec<Cell>],
    checks: Option<&[bool]>,
) -> Option<usize> {
    let width = TABLE_W;
    let fixed: f32 = cols.iter().map(|c| c.w).sum::<f32>() + COL_GAP * (cols.len() - 1) as f32;
    let mut x = RIGHT_X;
    let spans: Vec<(f32, f32)> = cols
        .iter()
        .map(|c| {
            let w = if c.w > 0.0 { c.w } else { width - fixed };
            let span = (x, x + w);
            x += w + COL_GAP;
            span
        })
        .collect();
    let grid = crate::theme::colors().grid;
    for (c, &(a, b)) in cols.iter().zip(&spans) {
        let title = crate::i18n::t(c.title);
        let base = o.y + y + 16.0;
        if c.end {
            draw_right(p, face(12.0), o.x + b, base, title, muted());
        } else {
            winui::text_font(p, face(12.0), o.x + a, base, title, muted());
        }
    }
    winui::solid(p, r(o, RIGHT_X, y + TITLES_H - 1.0, RIGHT_W, 1.0), grid);
    let top = y + TITLES_H;
    let body_h = shown as f32 * ROW_H;
    let body = r(o, RIGHT_X, top, RIGHT_W, body_h);
    // Where it is scrolled to is its download's (the dock's pane is).
    let key = (
        "progress-table",
        id,
        winui::pane_id(),
        ui.ctx().viewport_id(),
    );
    let key = egui::Id::unique(key);
    let first = super::first_row(ui, key, body, rows.len(), shown);
    let clip = p.with_clip_rect(body);
    let mut clicked = None;
    for (k, row) in rows.iter().enumerate().skip(first).take(shown) {
        let row_top = top + (k - first) as f32 * ROW_H;
        let base = o.y + row_top + 17.0;
        let mut cells = row.iter();
        for (c, &(a, b)) in cols.iter().zip(&spans) {
            if c.title.is_empty()
                && let Some(&ticked) = checks.and_then(|t| t.get(k))
            {
                // The box, named by its row's first text.
                let mut on = ticked;
                let label = row.first().map_or("", |c| c.0.as_str());
                let at = pos2(o.x + a, o.y + row_top + 6.5);
                if winui::row_check(ui, &clip, at, &mut on, label, (id, k)) {
                    clicked = Some(k);
                }
                continue;
            }
            let Some((s, color, nums)) = cells.next() else {
                break;
            };
            let f = if *nums { figures(12.0) } else { face(12.0) };
            let salt = (id, k, a as i32);
            if c.end {
                cell_right(ui, &clip, f, o.x + a, base, o.x + b, s, *color, salt);
            } else {
                cell(ui, &clip, f, o.x + a, base, o.x + b, s, *color, salt);
            }
        }
        winui::solid(
            &clip,
            r(o, RIGHT_X, row_top + ROW_H - 1.0, RIGHT_W, 1.0),
            grid,
        );
    }
    // A thin bar inside the room kept at the column's end.
    if rows.len() > shown {
        let track = r(o, RIGHT_X + RIGHT_W - 6.0, top, 6.0, body_h);
        let mut pos = first as f32;
        let (total, page) = (rows.len() as f32, shown as f32);
        if crate::scrollbar::thin(ui, key.with("bar"), track, total, page, &mut pos) {
            let last = super::last_first_row(rows.len(), shown);
            let first = (pos.round().max(0.0) as usize).min(last);
            ui.ctx().data_mut(|d| d.insert_temp(key, first));
        }
    }
    clicked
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

/// The connections at `y` under the speed graph (boards 2, 10): number, received, speed or
/// what it is doing; receiving ones first ([`conn_rank`]), by number within each group; `shown`
/// rows at once.
fn connections(
    ui: &mut Ui,
    p: &egui::Painter,
    o: Pos2,
    y: f32,
    snap: Option<&Snapshot>,
    shown: usize,
) {
    let mut conns: Vec<_> = snap
        .map(|s| s.connections.iter().collect())
        .unwrap_or_default();
    // By number within each group: rows that don't move as speeds change.
    conns.sort_by_key(|c| (conn_rank(&c.status), c.id));
    let receiving = conns
        .iter()
        .filter(|c| matches!(c.status, ConnStatus::Receiving))
        .count();
    let count = crate::i18n::fmt(
        // i18n: at the end of the connections table's header: {n} connections, {receiving} of them receiving
        crate::i18n::t("{n}, {receiving} receiving"),
        &[
            ("n", &crate::i18n::grouped(conns.len() as u64)),
            ("receiving", &crate::i18n::grouped(receiving as u64)),
        ],
    );
    // i18n: caption over a download's connections table in its details
    header(p, o, y, crate::i18n::t("Connections"), &count, muted());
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
                    muted(),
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
            w: 116.0,
            end: true,
        },
    ];
    table(ui, p, o, y + HEAD, shown, "connections", &cols, &rows, None);
}

/// A row of tabs at the right column's `y`, underlined (board 3): the chosen one in the ink with
/// the accent under it; one Tab stop, the chosen tab; the arrows, Home and End choose. The tab
/// chosen this frame.
fn tabs(
    ui: &mut Ui,
    p: &egui::Painter,
    o: Pos2,
    y: f32,
    labels: &[&str],
    current: usize,
) -> Option<usize> {
    let line = crate::theme::colors().header_line;
    winui::solid(p, r(o, RIGHT_X, y + HEAD - 1.0, RIGHT_W, 1.0), line);
    let id_of = |ui: &Ui, k: usize| egui::Id::unique(("progress-tab", ui.ctx().viewport_id(), k));
    let mut chosen = None;
    let mut x = RIGHT_X;
    for (i, label) in labels.iter().enumerate() {
        let label = crate::i18n::t(label);
        let w = winui::text_width_font(p, medium(12.0), label).ceil();
        let rc = r(o, x, y, w, HEAD - 1.0);
        let sel = i == current;
        let sense = if sel {
            Sense::click()
        } else {
            winui::pointer_only()
        };
        let resp = ui.interact(rc, id_of(ui, i), sense);
        winui::focus_on_press(&resp);
        winui::expose(&resp, egui::Role::Tab, label, true, Some(sel));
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
                    let next = id_of(ui, to);
                    ui.memory_mut(|m| m.request_focus(next));
                }
            }
        }
        let c = if sel || resp.hovered() {
            ink()
        } else {
            muted()
        };
        winui::text_font(p, medium(12.0), o.x + x, o.y + y + 15.0, label, c);
        if sel {
            let accent = crate::theme::colors().accent;
            winui::solid(p, r(o, x, y + HEAD - 3.0, w, 2.0), accent);
        }
        winui::show_focus(ui, &resp, rc.expand(2.0));
        x += w + 20.0;
    }
    chosen
}

/// `tab`'s table of a torrent at `y`, `shown` rows (a box ticked on Files waits in
/// `pending_choose`).
#[allow(clippy::too_many_arguments)]
fn tab_table(
    pr: &mut Progress,
    tab: TTab,
    ui: &mut Ui,
    p: &egui::Painter,
    o: Pos2,
    d: Option<&Details>,
    y: f32,
    shown: usize,
) {
    let Some(d) = d else {
        winui::text_font(
            p,
            face(12.0),
            o.x + RIGHT_X,
            o.y + y + TITLES_H + 17.0,
            crate::i18n::t("Shown while the torrent is downloading."),
            muted(),
        );
        return;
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
            let clicked = table(ui, p, o, y, shown, "t-files", &cols, &rows, Some(&ticks));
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
            let rest = TABLE_W - received_w - sent_w - 3.0 * COL_GAP;
            let client_w = (rest * 0.45).min(rest - 90.0).max(24.0).floor();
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
            table(ui, p, o, y, shown, "t-peers", &cols, &rows, None);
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
            table(ui, p, o, y, shown, "t-trackers", &cols, &rows, None);
        }
    }
}

/// Recheck files (plan 13b), a torrent's Files tab's, ending at the column's right edge at `y`;
/// pressed, its command.
fn recheck_files(pr: &Progress, ui: &mut Ui, o: Pos2, item: &Item, y: f32) -> Action {
    let Some(spec) = item.torrent.as_ref() else {
        return Action::None;
    };
    let busy = pr.host.as_ref().is_some_and(|h| h.busy(&spec.hash));
    // i18n: a torrent's Files tab, a button: read every piece of the torrent's files again and check it
    let label = crate::i18n::mark("Recheck files");
    let w = (winui::text_width(ui.painter(), crate::i18n::t(label)) + 24.0).ceil();
    let on = !busy && item.status != Status::Queued;
    let rc = r(o, RIGHT_X + RIGHT_W - w, y, w, HEAD - 1.0);
    let look = if on {
        ButtonKind::Ghost
    } else {
        ButtonKind::Disabled
    };
    let resp = winui::button(ui, rc, label, look, false, None);
    let action = if on && resp.clicked() {
        Action::Torrent(TorrentCmd::Recheck)
    } else {
        Action::None
    };
    // i18n: tooltip of a torrent's Recheck files button
    winui::tip(
        resp,
        crate::i18n::t("Reads every piece again and checks it"),
    );
    action
}

/// A torrent's commands (plan 13b) under its tab's table: Download in order and First and last
/// pieces first on Files; Add trackers... and Ask trackers again on Trackers; `under`: where
/// they go. The one pressed.
fn torrent_commands(
    pr: &Progress,
    tab: TTab,
    ui: &mut Ui,
    o: Pos2,
    item: &Item,
    d: Option<&Details>,
    under: f32,
) -> Action {
    let Some(spec) = &item.torrent else {
        return Action::None;
    };
    let busy = pr.host.as_ref().is_some_and(|h| h.busy(&spec.hash));
    // Running or shared now: Ask trackers again has someone to ask.
    let going = d.and_then(|d| d.stats.as_ref()).is_some_and(|s| {
        matches!(
            s.phase,
            mdm_torrent::Phase::Downloading | mdm_torrent::Phase::Finished
        )
    });
    let p = ui.painter().clone();
    let kind = |on: bool| {
        if on {
            ButtonKind::Normal
        } else {
            ButtonKind::Disabled
        }
    };
    let width = |label: &str| (winui::text_width(&p, crate::i18n::t(label)) + 24.0).ceil();
    let mut action = Action::None;
    match tab {
        TTab::Files => {
            // The boxes show the torrent's own choices; a click asks the app to change them.
            let mut in_order = spec.in_order;
            // i18n: a torrent's Files tab, a check box: download its files from their start, to watch a video while it downloads
            if winui::checkbox(
                ui,
                o + vec2(RIGHT_X, under + 2.0),
                &mut in_order,
                "Download in order",
                true,
            )
            .clicked()
            {
                action = Action::Torrent(TorrentCmd::InOrder);
            }
            let mut ends = spec.in_order && spec.ends_first;
            if winui::checkbox(
                ui,
                o + vec2(RIGHT_X + 22.0, under + 16.0 + GAP + 2.0),
                &mut ends,
                // i18n: a torrent's Files tab, a check box under Download in order: each file's first and last pieces first, which a video player needs to start
                "First and last pieces first",
                spec.in_order,
            )
            .clicked()
            {
                action = Action::Torrent(TorrentCmd::EndsFirst);
            }
        }
        TTab::Trackers => {
            let add = crate::i18n::mark("Add trackers...");
            // i18n: a torrent's Trackers tab, a button: ask the torrent's trackers for peers again now
            let again = crate::i18n::mark("Ask trackers again");
            let add_w = width(add);
            if winui::button(
                ui,
                r(o, RIGHT_X, under, add_w, BUTTON_H),
                add,
                kind(!busy),
                false,
                None,
            )
            .clicked()
            {
                action = Action::Torrent(TorrentCmd::AddTrackers);
            }
            if winui::button(
                ui,
                r(o, RIGHT_X + add_w + GAP, under, width(again), BUTTON_H),
                again,
                kind(!busy && going),
                false,
                None,
            )
            .clicked()
            {
                action = Action::Torrent(TorrentCmd::AskTrackersAgain);
            }
        }
        TTab::Peers => {}
    }
    action
}

// ---- a finished download ----------------------------------------------------------------------

/// A line under its strip (why the file can't open, a notice).
const DONE_LINE: f32 = 20.0;

/// How many lines each of a finished download's `lines` under its strip takes, wrapped as
/// [`done_lines`] draws them (at most two each).
pub fn done_line_counts(ctx: &egui::Context, lines: &[String]) -> Vec<usize> {
    let p = ctx.layer_painter(egui::LayerId::background());
    lines
        .iter()
        .map(|text| {
            at_most(
                winui::wrap_lines_font(&p, face(13.0), text, LEFT_W),
                MESSAGE_LINES,
            )
            .len()
            .max(1)
        })
        .collect()
}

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

/// A finished download's name row (board 13), in the dock's header: the name; under the pointer or
/// with the keys, the grip at its start and "Drag out" at its end. `width`: the name's room. A Tab
/// stop the file is dragged out of (the caller does it). Its response.
pub(crate) fn name_row(
    ui: &mut Ui,
    o: Pos2,
    width: f32,
    (name, folder): (&str, bool),
    id: egui::Id,
) -> Response {
    let rc = r(o, 0.0, NAME_BASE - 17.0, EDGE + width, 28.0);
    let resp = ui.interact(rc, id, Sense::click_and_drag());
    winui::focus_on_press(&resp);
    let (label, described) = name_row_text(name, folder);
    // A group: it is no list's item, and a click does nothing of its own.
    winui::expose(&resp, egui::Role::Group, &label, true, None);
    resp.ctx
        .accesskit_node_builder(resp.id, |n| n.set_description(described));
    let p = ui.painter().clone();
    let mut name_right = o.x + EDGE + width;
    if resp.hovered() || resp.has_focus() {
        p.rect_filled(rc, 4.0, crate::theme::colors().button_hot);
        let grip = Rect::from_min_size(pos2(rc.left(), rc.center().y - 6.0), vec2(12.0, 12.0));
        crate::themeicons::paint_graphite_in(ui, &p, "gx-grip", grip, muted());
        // i18n: a finished download's name in its details, under the pointer or with the keys: what it does
        let hint = crate::i18n::t("Drag out");
        let at = draw_right(
            &p,
            face(12.0),
            rc.right() - 8.0,
            o.y + NAME_BASE,
            hint,
            muted(),
        );
        name_right = at.left() - 16.0;
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
    }
    let f = medium(13.0);
    let shown = winui::ellipsize(&p, &f, name, (name_right - o.x - EDGE).max(0.0));
    winui::text_font(&p, f, o.x + EDGE, o.y + NAME_BASE, &shown, ink());
    winui::show_focus(ui, &resp, rc);
    if shown != name {
        resp.on_hover_text(name)
    } else {
        resp
    }
}

/// A finished download's `lines` from `y` in the error colour, each read out at once (why the
/// file can't open, a notice), wrapped as [`done_line_counts`] measures them. Where they end.
fn done_lines(ui: &Ui, p: &egui::Painter, o: Pos2, mut y: f32, lines: &[String]) -> f32 {
    for (k, line) in lines.iter().enumerate() {
        let (rc, n) = message_lines(
            ui,
            p,
            o.x + EDGE,
            o.y + y + 15.0,
            o.x + EDGE + LEFT_W,
            line,
            winui::ERROR(),
            MESSAGE_LINES,
            &format!("done-line-{k}"),
        );
        let id = egui::Id::unique(("done-line", k, ui.ctx().viewport_id()));
        let read = ui.interact(rc, id, Sense::hover());
        winui::expose(&read, egui::Role::Alert, line, true, None);
        y += n.max(1) as f32 * DONE_LINE + GAP;
    }
    y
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
        // Not chosen by hand: Options' "Show download complete dialog".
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
    /// as it has come with a tick at its cursor while it is written; one narrower than 3 points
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

    /// A download 41% in, 2.38 of 5.80 GB, as the boards show it.
    fn facts() -> Facts {
        let mb = 1024 * 1024;
        Facts {
            name: "ubuntu.iso".into(),
            frac: Some(0.41),
            downloaded: 2437 * mb,
            size: Some(5939 * mb),
            left: "3 min 10 sec".into(),
            rate: Some("18.40 MB/s".into()),
            speed: Some("18.40 MB/s".into()),
            word: "Receiving data...".into(),
            queue: Some("Main queue".into()),
            resumes: true,
            reason: Some("The download link has expired (HTTP 403).".into()),
            ..Facts::default()
        }
    }

    /// Plan 13d: each state's look from the existing state data (boards 1, 4, 8, 9): the
    /// reading, greyed or not, what is beside it, the strip and the row under it.
    #[test]
    fn each_state_gets_its_boards_look() {
        let f = facts();
        let detail = |v: &StateView| match &v.under {
            Under::Detail(a, b) => (a.clone(), b.clone()),
            Under::Message { .. } => panic!("a message: {:?}", v.under),
        };
        let message = |v: &StateView| match &v.under {
            Under::Message { text, error, .. } => (text.clone(), *error),
            Under::Detail(..) => panic!("a detail row: {:?}", v.under),
        };
        // Running (board 1): no word, the percent, the time left, the download's own strip.
        let v = state_view(Phase::Running, &f);
        assert_eq!(v.word, None);
        assert_eq!(v.reading, Reading::Percent(0.41));
        assert_eq!(
            v.side,
            Side::Figure("3 min 10 sec".into(), Some("left".into()))
        );
        assert!(v.strip.is_none() && !v.grey && !v.dim);
        assert_eq!(
            detail(&v),
            (so_far(f.downloaded, f.size), "18.40 MB/s".into())
        );
        // Size not known (board 8): the amount, its speed, an empty strip.
        let unknown = Facts {
            frac: None,
            size: None,
            left: String::new(),
            ..facts()
        };
        let v = state_view(Phase::Running, &unknown);
        assert_eq!(v.word, Some(("Size not known".into(), false)));
        assert_eq!(v.reading, Reading::Amount(unknown.downloaded));
        assert_eq!(v.side, Side::Figure("18.40".into(), Some("MB/s".into())));
        assert_eq!(v.strip, Some(Strip::Empty));
        assert_eq!(detail(&v).1, "No time estimate");
        // Stopped (board 4): the percent greyed, the strip grey, Resume goes on from there.
        let v = state_view(Phase::Stopped, &f);
        assert!(v.dim && v.grey && v.strip.is_none());
        assert_eq!(v.side, Side::Text("Resumes where it stopped".into()));
        assert_eq!(detail(&v).1, "");
        let restarts = Facts {
            resumes: false,
            ..facts()
        };
        assert_eq!(state_view(Phase::Stopped, &restarts).side, Side::None);
        // Stopped before a byte came: a dash, not "Stopped" a second time.
        let nothing = Facts {
            frac: None,
            downloaded: 0,
            word: "Stopped".into(),
            ..facts()
        };
        let v = state_view(Phase::Stopped, &nothing);
        assert_eq!(v.reading, Reading::Dash);
        assert_eq!(v.word, Some(("Stopped".into(), false)));
        assert!(!spoken(&v).contains("Stopped, Stopped"), "{}", spoken(&v));
        // An error (board 4): the reason in its own line (no "Error: ..."), the missing part
        // hatched, the amount beside the greyed percent.
        let v = state_view(Phase::Failed { new_address: true }, &f);
        assert_eq!(v.word, Some(("Stopped by an error".into(), true)));
        assert_eq!(v.strip, Some(Strip::Broken(0.41)));
        assert_eq!(message(&v), (f.reason.clone().unwrap(), true));
        assert!(!message(&v).0.starts_with("Error:"));
        assert_eq!(v.side, Side::Figure(so_far(f.downloaded, f.size), None));
        assert!(v.dim);
        // The expired link's advice under its reason (board 4), from where it is.
        assert!(
            matches!(&v.under, Under::Message { advice: Some(a), .. }
                if craft_i18n::strip_isolates(a) == "Refresh the download address and it carries on from 41%."),
            "{:?}",
            v.under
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
            assert!(
                matches!(
                    &state_view(Phase::Failed { new_address: true }, &over).under,
                    Under::Message { advice: Some(a), .. } if a == "Refresh the download address to start it again."
                ),
                "{over:?}"
            );
        }
        // A web page (board 9): said beside the name in the error colour, no reading, the strip
        // hatched, the reason read out.
        let v = state_view(Phase::WebPage, &f);
        assert_eq!(v.word, Some(("Got a web page".into(), true)));
        assert_eq!(v.reading, Reading::None);
        assert_eq!(v.side, Side::None);
        assert_eq!(spoken_reading(&v.reading), None);
        assert!(matches!(v.strip, Some(Strip::Broken(_))));
        // Board 9's own sentences, not the engine's reason; the advice under it.
        assert_eq!(
            message(&v),
            (
                "The site sent a web page instead of the file, such as a waiting page or a check."
                    .into(),
                true
            )
        );
        assert!(
            matches!(&v.under, Under::Message { advice: Some(a), .. } if a.starts_with("Open it in your browser"))
        );
        let failed = state_view(Phase::Failed { new_address: false }, &f);
        assert!(matches!(failed.under, Under::Message { advice: None, .. }));
        assert_eq!(
            sentence("the server answered 404"),
            "The server answered 404"
        );
        assert_eq!(sentence(""), "");
        // Two lines at most, the rest joined in the last one (cut when drawn).
        let lines = |n: usize| (1..=n).map(|k| format!("l{k}")).collect::<Vec<_>>();
        assert_eq!(at_most(lines(1), 2), ["l1"]);
        assert_eq!(at_most(lines(2), 2), ["l1", "l2"]);
        assert_eq!(at_most(lines(4), 2), ["l1", "l2 l3 l4"]);
        assert_eq!(at_most(Vec::new(), 2), Vec::<String>::new());
        // Waiting (board 8): a dash, the queue named, the strip grey.
        let v = state_view(Phase::Waiting, &f);
        assert_eq!(v.reading, Reading::Dash);
        assert!(v.grey);
        assert!(
            matches!(&v.side, Side::Named(before, q)
                if before == "in" && craft_i18n::strip_isolates(q) == "Main queue"),
            "{:?}",
            v.side
        );
        assert_eq!(v.value, Some(0.41), "what its grey strip shows");
        let fresh = Facts {
            frac: None,
            ..facts()
        };
        assert_eq!(state_view(Phase::Waiting, &fresh).value, Some(0.0));
        // Finishing (board 8): every byte in, 100%, the strip whole.
        let v = state_view(Phase::Finishing, &f);
        assert_eq!(v.reading, Reading::Percent(1.0));
        assert_eq!(v.side, Side::Text("Writing the file".into()));
        assert!(matches!(v.strip, Some(Strip::Plain { fraction: 1.0, .. })));
        assert!(detail(&v).0.starts_with("All ") && detail(&v).1.starts_with("Naming it "));
        // Joining picture and sound (board 4): the percent joined, no time left.
        let join = Facts {
            after: After::Join,
            after_frac: Some(0.45),
            ..facts()
        };
        let v = state_view(Phase::Finishing, &join);
        assert_eq!(v.word, Some(("Joining picture and sound".into(), false)));
        assert_eq!(v.reading, Reading::Percent(0.45));
        assert_eq!(v.side, Side::Text("joined".into()));
        assert!(v.strip.is_none(), "the join's own fill on its accent track");
        // How far not known yet: a dash, not the download's own 100% "joined".
        for after in [After::Join, After::Check] {
            let unknown = Facts {
                after,
                after_frac: None,
                frac: Some(1.0),
                ..facts()
            };
            let v = state_view(Phase::Finishing, &unknown);
            assert_eq!(v.reading, Reading::Dash, "{after:?}");
            assert_eq!(v.side, Side::None, "{after:?}");
            assert_eq!(v.value, None, "{after:?}");
        }
        // The checksum's check says so, its percent only in the reading.
        let check = Facts {
            after: After::Check,
            after_frac: Some(0.3),
            ..facts()
        };
        assert_eq!(
            state_view(Phase::Finishing, &check).word,
            Some(("Checking the file".into(), false))
        );
        assert_eq!(
            state_view(Phase::Finishing, &f).word,
            Some(("Finishing".into(), false))
        );
        // A torrent checking its files (board 8): the bytes checked, a plain grey fill.
        let checking = Facts {
            checked: Some((37, 100)),
            ..facts()
        };
        let v = state_view(Phase::Checking, &checking);
        assert_eq!(v.reading, Reading::Percent(0.37));
        assert_eq!(
            v.strip,
            Some(Strip::Plain {
                fraction: 0.37,
                after: false
            })
        );
        assert!(v.grey);
        // At a debrid service (board 9): named, its percent, a striped fill.
        let service = Facts {
            service: Some(("Real-Debrid".into(), Some(0.62))),
            ..facts()
        };
        let v = state_view(Phase::Service, &service);
        assert_eq!(v.reading, Reading::Percent(0.62));
        assert_eq!(v.strip, Some(Strip::Striped(0.62)));
        assert!(matches!(&v.side, Side::Text(s) if s.contains("Real-Debrid")));
        let unsaid = Facts {
            service: Some(("Real-Debrid".into(), None)),
            ..facts()
        };
        assert_eq!(state_view(Phase::Service, &unsaid).reading, Reading::Dash);
        // Sharing (board 9): the word in the reading, the ratio beside it, the strip whole.
        let sharing = Facts {
            sharing: Some(Sharing {
                sent: "308.00 MB".into(),
                ratio: "0.42".into(),
                peers: Some(6),
                secs: 72 * 60,
            }),
            ..facts()
        };
        let v = state_view(Phase::Sharing, &sharing);
        assert_eq!(v.word, None);
        assert_eq!(v.reading, Reading::Word("Sharing".into()));
        assert_eq!(v.side, Side::Figure("0.42".into(), Some("ratio".into())));
        assert_eq!(v.value, Some(1.0), "shared whole");
        let (sent, shared) = detail(&v);
        assert_eq!(
            craft_i18n::strip_isolates(&sent),
            "Sent 308.00 MB, 6 peers connected"
        );
        assert_eq!(shared, "shared for 1 hour(s) 12 min");
        // The session not asked yet, nor shared a second: what it has only.
        let early = Facts {
            sharing: Some(Sharing {
                sent: "0 B".into(),
                ratio: "0.00".into(),
                peers: None,
                secs: 0,
            }),
            ..facts()
        };
        assert_eq!(
            detail(&state_view(Phase::Sharing, &early)),
            ("Sent 0 B".into(), String::new())
        );
        // The strip says the state too, its parts hidden.
        let said = spoken(&state_view(Phase::Stopped, &f));
        assert!(said.contains("41%"), "{said}");
        assert!(said.contains("Resumes where it stopped"), "{said}");
        assert_eq!(spoken_reading(&Reading::Dash), None);
    }

    /// Plan 13d (boards 5, 7): "Done" with the size, the strip whole, the number of files
    /// (nothing for one); its name for screen readers.
    #[test]
    fn a_finished_download_reads_done_with_its_size_and_files() {
        let v = done_view(734 * 1024 * 1024, 2);
        assert_eq!(v.reading, Reading::Word("Done".into()));
        assert_eq!(v.side, Side::Figure("734.00 MB".into(), None));
        assert!(matches!(v.strip, Some(Strip::Plain { fraction: 1.0, .. })));
        assert_eq!(v.value, Some(1.0), "its strip says 100 (board 5)");
        // The name row for screen readers: a file, or a folder download's folder.
        let (file, what) = name_row_text("a.iso", false);
        assert_eq!(craft_i18n::strip_isolates(&file), "a.iso, file");
        assert!(what.contains("Drag it"));
        let (folder, _) = name_row_text("Album", true);
        assert_eq!(craft_i18n::strip_isolates(&folder), "Album, folder");
        let count = |v: &StateView| match &v.under {
            Under::Detail(a, _) => craft_i18n::strip_isolates(a),
            Under::Message { .. } => panic!(),
        };
        assert_eq!(count(&v), "2 files");
        assert_eq!(count(&done_view(1, 248)), "248 files");
        assert_eq!(count(&done_view(1, 1)), "");
        assert_eq!(
            craft_i18n::strip_isolates(&spoken(&v)),
            "Done, 734.00 MB, 2 files"
        );
    }
}
