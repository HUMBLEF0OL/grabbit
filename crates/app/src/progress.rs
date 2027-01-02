//! One download's state and data as the details dock shows them ([`Progress`]; until plan 14d
//! also a progress window's); its layout in `progress_view.rs` and `dock.rs` (plan 13's "Upstream
//! merge cost": upstream fixes to the data side still apply here as they are). Coordinates are
//! client points.

use egui::{Color32, Pos2, Ui};
use mdm_engine::Snapshot;
use mdm_engine::download::ConnStatus;

use crate::model::{Item, Status};

// The layout, a child module so it reads this state as its own (crates/app/src/
// progress_view.rs).
#[path = "progress_view.rs"]
pub(crate) mod view;
pub(crate) use view::{dock, when_done_index, when_done_notifies, when_done_of};
// Laid out in English pixels: `fill` makes each one where it is on screen (a right-to-left
// interface mirrors it), `text` starts at an English pen.
use crate::winui::{self, fill_l as fill, r, text};

/// The dock's frames while its bar glides ([`Glide`]): as often as the bar moves a pixel, 12.5 a
/// second at most (each draws the whole main window; measured: 25 a second took twice as much of
/// a core), only while its download runs and its figures move ([`glide_frame`]).
const GLIDE_FRAME: std::time::Duration = std::time::Duration::from_millis(80);
/// The app's own frames while a download runs (app.rs): a bar slower than a pixel in this long
/// needs no frames of its own.
const APP_FRAME: f64 = 0.25;
/// A figure reached in about the time the last one took to come, a quarter more (seconds): the
/// next one comes before the bar has stopped, so it never halts between figures that keep
/// coming. Within these bounds (a figure after a long pause glides in half a second).
const GLIDE_SLACK: f64 = 1.25;
const GLIDE_MIN: f64 = 0.05;
const GLIDE_MAX: f64 = 0.5;
/// Figures that moved this recently (seconds) keep the frames coming, so the next one is drawn
/// as it comes, not at the app's next quarter second.
const GLIDE_HOLD: f64 = 1.0;
/// The bar's fill and the segment map between the download's figures, which come about four
/// times a second: each part moves from where it was drawn to its new figure over about the
/// time between figures, so the bar glides where it jumped (the text keeps the figures as they
/// are). Never past a figure, never back: a figure lower than what is drawn (a download started
/// over) is drawn at once. The bar and the map move on the same clock, so they agree as their
/// figures do.
#[derive(Default)]
struct Glide {
    /// The figures last read: bytes done, each segment's start and bytes done.
    done: u64,
    segments: Vec<(u64, u64)>,
    /// Where the drawing set off from towards them (the same segments, in order).
    from_done: f64,
    from_segments: Vec<f64>,
    /// When they were read (egui's clock, seconds) and how long it takes to reach them.
    at: f64,
    span: f64,
    seen: bool,
    /// The bar's speed on its way to them (bytes a second).
    rate: f64,
}

/// What a frame draws ([`Glide::step`]).
struct Drawn {
    done: f64,
    segments: Vec<(u64, f64)>,
    /// How fast the bar moves (bytes a second), while it is on its way to the figures or they
    /// moved lately; else 0: no frames of its own wanted.
    rate: f64,
}

/// When the dock wants its next frame while its bar, `width` points wide, moves at `rate` bytes a
/// second of `total`, on a screen of `ppp` pixels a point: when the bar has moved a pixel, 12.5
/// frames a second at most; none when it moves less than a pixel between the app's own frames (a
/// slow download, an unknown size, a bar standing still).
fn glide_frame(rate: f64, total: Option<u64>, ppp: f32, width: f32) -> Option<std::time::Duration> {
    let total = total.filter(|t| *t > 0)? as f64;
    let pixels = rate / total * f64::from(width) * f64::from(ppp);
    let every = 1.0 / pixels;
    (pixels > 0.0 && every < APP_FRAME)
        .then(|| std::time::Duration::from_secs_f64(every).max(GLIDE_FRAME))
}

impl Glide {
    /// How far the drawing is from `from` to the figures at `now` (0 to 1).
    fn part(&self, now: f64) -> f64 {
        if self.span <= 0.0 {
            1.0
        } else {
            ((now - self.at) / self.span).clamp(0.0, 1.0)
        }
    }

    /// The figures read at `now` (`done` bytes; the segments' starts and bytes done): what to
    /// draw. `finished`: the download is done, its figures drawn as they are at once, not a
    /// glide behind.
    fn step(&mut self, now: f64, done: u64, segments: &[(u64, u64)], finished: bool) -> Drawn {
        if !self.seen || finished {
            self.seen = true;
            self.at = now;
            self.span = 0.0;
            self.rate = 0.0;
            self.from_done = done as f64;
            self.from_segments = segments.iter().map(|&(_, d)| d as f64).collect();
            self.done = done;
            self.segments = segments.to_vec();
        } else if done != self.done || segments != self.segments.as_slice() {
            // Off from where it is drawn now; a part whose figure went below that, at once.
            let u = self.part(now);
            let at = |from: f64, to: u64| from + (to as f64 - from) * u;
            let drawn = at(self.from_done, self.done);
            let drawn_segments: Vec<(u64, f64)> = self
                .segments
                .iter()
                .zip(&self.from_segments)
                .map(|(&(start, d), &from)| (start, at(from, d)))
                .collect();
            // A segment that comes (a connection split one) grows from nothing, as the bar's
            // part of it does: the map's segments together stay what the bar shows.
            self.from_segments = segments
                .iter()
                .map(|&(start, d)| {
                    drawn_segments
                        .iter()
                        .find(|(s, _)| *s == start)
                        .map_or(0.0, |&(_, x)| x.min(d as f64))
                })
                .collect();
            let done_f = done as f64;
            self.from_done = drawn.min(done_f);
            self.span = ((now - self.at) * GLIDE_SLACK).clamp(GLIDE_MIN, GLIDE_MAX);
            self.rate = (done_f - self.from_done) / self.span;
            self.at = now;
            self.done = done;
            self.segments = segments.to_vec();
        }
        let u = self.part(now);
        let at = |from: f64, to: u64| from + (to as f64 - from) * u;
        let busy = u < 1.0 || now - self.at < GLIDE_HOLD;
        Drawn {
            done: at(self.from_done, self.done),
            segments: self
                .segments
                .iter()
                .zip(&self.from_segments)
                .map(|(&(start, d), &from)| (start, at(from, d)))
                .collect(),
            rate: if busy { self.rate } else { 0.0 },
        }
    }
}

/// A greyed label (the limits' captions while off).
fn disabled() -> Color32 {
    crate::theme::colors().progress_label_disabled
}

impl Progress {
    /// A state's look for a made-up download (`/show dock:<state>`, listscene.rs), where the
    /// item's own isn't enough: "merging" a video's picture and sound being joined (45 %),
    /// "helper" the "Downloaded by" row saying why yt-dlp downloads it itself, and
    /// [`view::Look`]'s ("unknown-size", "finishing", "checking", "sharing", "service"…).
    /// Unknown names change nothing.
    pub fn show_look(&mut self, name: &str) {
        match name {
            "merging" => self.sample_merging = Some(0.45),
            "helper" => {
                self.sample_helper = Some(mdm_tools::streams::Helper::Protocol("rtmp".into()));
            }
            _ => self.sample_look = view::Look::named(name).or(self.sample_look),
        }
    }
}

/// A torrent's tabs in the dock's right part (M15, D-014; plan 13b drops Pieces and General: the
/// strip is the piece map).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TTab {
    Files,
    Peers,
    Trackers,
}

/// A torrent's own commands in the dock (plan 13b): the app runs the
/// `Cmd::Torrent*` ones.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TorrentCmd {
    AddTrackers,
    AskTrackersAgain,
    Recheck,
    InOrder,
    EndsFirst,
    CopyMagnet,
}

pub struct Progress {
    pub id: u64,
    limiter: bool,
    /// KB/s typed in the Limit row.
    limit_kb: String,
    /// The Limit row has been initialised from the download's current limit.
    limit_init: bool,
    /// A limit change to report to the app (`Action::Limit`), and whether to remember it.
    pending_limit: Option<(Option<u64>, bool)>,
    remember: bool,
    /// A torrent's own upload limit in the Limit row: on, and its KB/s box.
    up_on: bool,
    up_kb: String,
    /// An upload limit change to report (`Action::UploadLimit`).
    pending_upload: Option<Option<u64>>,
    /// A limit being typed: its box, and what it asks for. Reported once the box has lost the keys
    /// without being drawn again (another tab, another download in the dock).
    draft: Option<(egui::Id, Draft)>,
    /// The pass that last drew that box.
    draft_pass: u64,
    /// Files ticked or unticked in a torrent's Files tab, to report (`Action::Choose`).
    pending_choose: Option<Action>,
    /// When done's choice as the app has it (set each frame, plan 14c: its map, by download):
    /// an index into [`view::WHEN_DONE`], and "Force apps to close".
    pub when: (usize, bool),
    /// When done chosen here, to report (`Action::WhenDone`).
    pending_when: Option<Action>,
    /// It goes on sharing once it finishes (When done says "Then keeps sharing"): Torrent
    /// settings' "Keep sharing torrents after they finish", and its sharing wasn't stopped.
    pub keep_sharing: bool,
    /// A debrid download's service by name, its From row (set by the app each frame).
    pub service: Option<String>,
    /// The torrent session (the app's), for a finished torrent still shared without a `Run`:
    /// its tabs read the session directly.
    pub host: Option<crate::torrents::Host>,
    /// The speed limit holding the download back (set by the app each frame, upstream issue
    /// 1191): the speed graph names it and draws it dashed.
    pub limit: Option<crate::model::Limit>,
    /// The bar and the segment map between figures.
    glide: Glide,
    /// The last minute of its speed for the graph (plan 13c): kept while the dock is on it, gone
    /// with it, never saved.
    speed: view::Sampler,
    /// `/show dock:merging`: the strip and the words as while a video's streams are joined, this
    /// far (a made-up download's).
    sample_merging: Option<f64>,
    /// `/show dock:helper`: the "Downloaded by" row as for a video yt-dlp downloads itself, for
    /// this reason (a made-up download's).
    sample_helper: Option<mdm_tools::streams::Helper>,
    /// `/show dock:checking` and the other states its item can't say (a made-up download's).
    sample_look: Option<view::Look>,
    /// A made-up download's figures (`/show dock:<state>`), which a real one's job says.
    sample_figures: Option<Figures>,
}

/// A made-up download's figures: its speed, a torrent's files, peers and pieces.
#[derive(Clone, Default)]
pub struct Figures {
    pub rate: f64,
    pub torrent: Option<crate::torrents::Details>,
}

/// A limit being typed (bytes/s): the download's (as `Action::Limit`), a torrent's upload.
#[derive(Clone, Copy)]
enum Draft {
    Down(u64, bool),
    Up(u64),
}

pub enum Action {
    None,
    /// This download's limit (None: unlimited); `true`: remember it for the file.
    Limit(Option<u64>, bool),
    /// A torrent's own upload limit (bytes/s, None: off), kept with it (`TorrentSpec`).
    UploadLimit(Option<u64>),
    /// A torrent's files to download from now on (#39, its Files tab): indexes into its list,
    /// whether that is every file, and their size together.
    Choose {
        files: Vec<usize>,
        all: bool,
        size: u64,
    },
    /// The From row's address pressed: copies it (a torrent's: `Torrent(CopyMagnet)`).
    CopyAddress,
    /// Saved to's folder pressed: shows the download in it.
    OpenFolder,
    /// A torrent's command from the dock (plan 13b).
    Torrent(TorrentCmd),
    /// When done chosen for this download: an index into [`view::WHEN_DONE`], and "Force apps to
    /// close" (the app keeps it, plan 14c).
    WhenDone {
        choice: usize,
        force: bool,
    },
}

impl Progress {
    pub fn new(id: u64) -> Self {
        Progress {
            id,
            limiter: false,
            limit_kb: "10".into(),
            limit_init: false,
            pending_limit: None,
            draft: None,
            draft_pass: 0,
            remember: false,
            up_on: false,
            up_kb: "50".into(),
            pending_upload: None,
            pending_choose: None,
            when: (view::when_done_index(true), false),
            pending_when: None,
            keep_sharing: false,
            service: None,
            host: None,
            limit: None,
            glide: Glide::default(),
            speed: view::Sampler::default(),
            sample_merging: None,
            sample_helper: None,
            sample_look: None,
            sample_figures: None,
        }
    }

    /// Draw `figures` as the download's (a scene's made-up one), its graph filled.
    pub fn sample(&mut self, figures: Figures) {
        self.speed = view::Sampler::sample(figures.rate);
        self.sample_figures = Some(figures);
    }

    /// The download's speed now (a made-up one's its own).
    fn rate_of(&self, item: &Item) -> f64 {
        self.sample_figures
            .as_ref()
            .map_or_else(|| item.rate(), |f| f.rate)
    }

    /// The bar's fill and the segments for this frame.
    fn drawn(&mut self, ctx: &egui::Context, item: &Item, snap: Option<&Snapshot>) -> (f64, Drawn) {
        // The bar and the segment map glide between the figures (the text shows them as they
        // are): frames come faster for that only while the download runs and its figures move.
        let segments: Vec<(u64, u64)> = match snap {
            Some(s) if !s.segments.is_empty() => s
                .segments
                .iter()
                .map(|g| (g.start, g.cursor.saturating_sub(g.start)))
                .collect(),
            _ => vec![(0, item.downloaded)],
        };
        let now = ctx.input(|i| i.time);
        let done = item.status == Status::Complete;
        let drawn = self.glide.step(now, item.downloaded, &segments, done);
        // Never past the fraction: a video's bar holds short of the end until it is finished,
        // as its percentage does ([`Item::fraction`]); no size, no fill.
        let bar = match (item.fraction(), item.size.filter(|t| *t > 0)) {
            (Some(f), Some(t)) => (drawn.done / t as f64).clamp(0.0, 1.0).min(f),
            _ => 0.0,
        };
        (bar, drawn)
    }

    /// How many readings the speed graph has.
    #[cfg(test)]
    pub fn readings(&self) -> usize {
        self.speed.readings().len()
    }

    /// The speed graph's reading at `now` (seconds), one a second (0 while it doesn't download):
    /// taken by the app's clock, so also while the dock is out of sight.
    pub fn sample_speed(&mut self, now: f64, item: &Item) {
        let rate = if item.status == Status::Downloading {
            self.rate_of(item)
        } else {
            0.0
        };
        self.speed.feed(now, rate);
    }

    /// Once the dock's controls are drawn: a limit typed in it whose box has lost the keys without
    /// being drawn is one to report (drawn, it reports itself).
    fn judge_draft(&mut self, ctx: &egui::Context) {
        if let Some((id, _)) = self.draft
            && self.draft_pass != ctx.cumulative_pass_nr()
            && !ctx.memory(|m| m.has_focus(id))
        {
            self.take_draft();
        }
    }

    /// The limit being typed is one to report.
    fn take_draft(&mut self) {
        match self.draft.take() {
            Some((_, Draft::Down(rate, remember))) => {
                self.pending_limit = Some((Some(rate), remember));
            }
            Some((_, Draft::Up(rate))) => self.pending_upload = Some(Some(rate)),
            None => {}
        }
    }

    /// Every change not reported yet, a limit still being typed too: the dock leaves this
    /// download.
    pub fn left_over(&mut self) -> Vec<Action> {
        self.take_draft();
        std::iter::from_fn(|| match self.or_pending(Action::None) {
            Action::None => None,
            a => Some(a),
        })
        .collect()
    }

    /// `action`, or the next change a control of the layout left to report: one a frame (an
    /// upload limit waits for a download one, a change of files for both).
    fn or_pending(&mut self, action: Action) -> Action {
        if !matches!(action, Action::None) {
            return action;
        }
        if let Some((limit, remember)) = self.pending_limit.take() {
            return Action::Limit(limit, remember);
        }
        if let Some(limit) = self.pending_upload.take() {
            return Action::UploadLimit(limit);
        }
        self.pending_choose
            .take()
            .or_else(|| self.pending_when.take())
            .unwrap_or(Action::None)
    }

    /// The torrent's details as the session has them (its files, peers, trackers, pieces,
    /// numbers): from its `Run`, or for a finished torrent still shared without one, from the
    /// session all the same.
    fn torrent_data(&self, item: &Item) -> Option<crate::torrents::Details> {
        if let Some(figures) = &self.sample_figures {
            return figures.torrent.clone();
        }
        match &item.live {
            Some(crate::model::Live {
                dl: crate::model::Job::Torrent(run),
                ..
            }) => Some(run.details()),
            // Finished and still shared (no Run): the session has it all the same, so the
            // tabs stay.
            _ => self
                .host
                .as_ref()
                .and_then(|h| h.get())
                .zip(item.torrent.as_ref())
                .and_then(|(t, spec)| crate::torrents::details_of(&t, &spec.hash)),
        }
    }
}

impl Progress {
    /// The Limit row from the download's limits as they are, once: its own (a remembered
    /// one ticks Remember for this file), and a torrent's upload limit.
    fn init_limits(&mut self, item: &Item) {
        if !self.limit_init {
            if let Some(rate) = item.torrent.as_ref().and_then(|t| t.upload_limit) {
                self.up_on = true;
                self.up_kb = (rate / 1024).max(1).to_string();
            }
            if let Some(rate) = item.live.as_ref().and_then(|l| l.dl.speed_limit()) {
                self.limiter = true;
                self.limit_kb = (rate / 1024).max(1).to_string();
            }
            // A remembered limit: the box is ticked (and the limit shows even while stopped).
            if let Some(rate) = item.own_limit {
                self.limiter = true;
                self.limit_kb = (rate / 1024).max(1).to_string();
                self.remember = true;
            }
            self.limit_init = true;
        }
    }
}

/// A made-up download's state for the status word (`/show dock:<state>`, looks only): a video's
/// streams joined this far; another state as its status word says it (`word`).
#[derive(Clone, Copy, Default)]
struct Samples<'a> {
    merging: Option<f64>,
    word: Option<&'a str>,
}

/// The download's status word ("Receiving data...", "Stopped", "Error: {error}"): its
/// reading while nothing is in yet, a live stream's line under the strip (progress_view.rs).
/// `samples`: a made-up download's state said instead of the
/// download's own.
fn status_word(item: &Item, snap: Option<&Snapshot>, samples: Samples) -> String {
    match item.status {
        // A made-up download's state, as its status word says it.
        _ if let Some(word) = samples.word => word.to_owned(),
        // A live stream being recorded or saved shows no progress of its own: said first.
        _ if let Some(live) = live_status(item.live_state()) => live.to_owned(),
        // A torrent reading and checking its files says so, not "Receiving data" (#39).
        _ if let Some(checking) = item.torrent_checking() => checking,
        // After the last byte: the file checked, a video's streams joined (upstream issue 736),
        // as the list says, not "Connecting...".
        _ if let Some(f) = samples.merging => crate::i18n::fmt(
            // i18n: a video's status while its picture and sound are joined into one file (ffmpeg); {percent} how far, e.g. "45%"
            crate::i18n::t("Merging... ({percent})"),
            &[("percent", &crate::i18n::percent(f, 0))],
        ),
        _ if let Some(finishing) = item.finishing(false) => finishing,
        // A torrent its debrid service is downloading (#44).
        Status::Downloading if item.at_service().is_some() => item.at_service().unwrap_or_default(),
        Status::Downloading => {
            // A video (yt-dlp) has no engine connections: data arriving is the sign.
            let receiving = snap.is_some_and(|s| {
                s.connections
                    .iter()
                    .any(|c| matches!(c.status, ConnStatus::Receiving))
            }) || ((item.video.is_some() || item.torrent.is_some())
                && item.rate() > 0.0);
            // Every byte in and none on its way (upstream issue 736): the last of it written
            // out, the file named; nothing is connecting.
            let completing = item.torrent.is_none()
                && snap.is_some_and(|s| {
                    s.state == mdm_engine::download::State::Completing
                        || (s.size.is_some_and(|t| t > 0 && s.downloaded >= t)
                            && !s
                                .connections
                                .iter()
                                .any(|c| matches!(c.status, ConnStatus::Connecting)))
                });
            if completing {
                // i18n: a download's status: every byte is in, the file is being written out and given its name
                crate::i18n::t("Finishing...")
            } else if receiving {
                crate::i18n::t("Receiving data...")
            } else {
                crate::i18n::t("Connecting...")
            }
            .to_owned()
        }
        // i18n: a download's status (state it is in, not a command): finished
        Status::Complete => crate::i18n::t("Complete").to_owned(),
        // i18n: a download's status (state it is in, not a command): stopped for now (plan 12's A4: the list's word)
        Status::Stopped => crate::i18n::t("Stopped").to_owned(),
        // i18n: a download's status (state it is in, not a command): waiting in a queue
        Status::Queued => crate::i18n::t("Waiting").to_owned(),
        Status::Error => crate::i18n::fmt(
            // i18n: a download's status: it failed, with the reason
            crate::i18n::t("Error: {error}"),
            &[(
                "error",
                // i18n: the reason a download failed is not known
                item.error.as_deref().unwrap_or(crate::i18n::t("unknown")),
            )],
        ),
    }
}

/// How much of the pieces under column `c` of `cols` are there (a torrent's strip, plan 13c: the
/// column lit that much), 0 to 1.
fn piece_column(pieces: &[bool], c: usize, cols: usize) -> f32 {
    if pieces.is_empty() || cols == 0 {
        return 0.0;
    }
    let a = c * pieces.len() / cols;
    let b = ((c + 1) * pieces.len() / cols).max(a + 1).min(pieces.len());
    pieces[a..b].iter().filter(|x| **x).count() as f32 / (b - a) as f32
}

/// The Files tab's table of a torrent's files, ticked or not: the Files window's (torrentfiles.rs,
/// `shown` rows, 513 wide). The row whose box was clicked.
pub(crate) fn files_table(
    ui: &mut Ui,
    p: &egui::Painter,
    o: Pos2,
    id: &str,
    rows: &[Vec<String>],
    checks: &[bool],
    shown: usize,
) -> Option<usize> {
    let (size_x, done_x) = (335.0, 430.0);
    table_sized(
        ui,
        p,
        o,
        id,
        &[
            (25.0, crate::i18n::mark("File")),
            (size_x, crate::i18n::mark("Size")),
            (done_x, crate::i18n::mark("Done")),
        ],
        &[size_x - 5.0, done_x - 5.0],
        rows,
        true,
        Some(checks),
        shown,
        FILES_WINDOW_TABLE_W,
    )
}

/// The Files window's table width: x 17..530.
const FILES_WINDOW_TABLE_W: f32 = 513.0;

/// The height of a [`table_sized`] of `shown` rows' body (6: 100 px).
pub(crate) fn table_body_height(shown: usize) -> f32 {
    17.0 * shown as f32 - 2.0
}

/// A table in the Files window's frame (torrentfiles.rs), `w` wide from x 17, showing `shown`
/// rows: headers at x, column lines at `seps`, rows of text cut to their column (whole on hover),
/// scrolled by the wheel. `checks`: a check box before each row's icon, ticked or not; the row
/// whose box was clicked.
#[allow(clippy::too_many_arguments)]
fn table_sized(
    ui: &mut Ui,
    p: &egui::Painter,
    o: Pos2,
    id: &str,
    heads: &[(f32, &str)],
    seps: &[f32],
    rows: &[Vec<String>],
    icons: bool,
    checks: Option<&[bool]>,
    shown: usize,
    w: f32,
) -> Option<usize> {
    let mut clicked = None;
    let body_h = table_body_height(shown);
    // Its right edge (530 for the Files window's 513).
    let re = 17.0 + w;
    let outer = r(o, 17.0, 273.0, w, body_h + 28.0);
    winui::solid(p, outer, winui::FIELD_EDGE());
    let (bg, head, line) = (
        winui::FIELD(),
        winui::LIST_HEADER(),
        crate::theme::colors().header_sep,
    );
    fill(
        p,
        o.x + 18.0,
        o.y + 274.0,
        o.x + re - 2.0,
        o.y + 299.0 + body_h,
        bg,
    );
    fill(
        p,
        o.x + 19.0,
        o.y + 275.0,
        o.x + re - 3.0,
        o.y + 298.0,
        head,
    );
    for x in seps {
        fill(p, o.x + x, o.y + 275.0, o.x + x, o.y + 298.0, line);
    }
    for (x, h) in heads {
        text(p, o.x + x, o.y + 290.0, crate::i18n::t(h), winui::TEXT());
    }
    let visible = shown;
    // Per window: each scrolls its own table.
    let key = egui::Id::unique(("torrent-table", id, ui.ctx().viewport_id()));
    let body = r(o, 19.0, 299.0, w - 5.0, body_h);
    let first = first_row(ui, key, body, rows.len(), visible);
    let clip = p.with_clip_rect(body);
    let right_of = |c: usize| seps.get(c).map_or(o.x + re - 10.0, |x| o.x + x - 4.0);
    for (k, row) in rows.iter().skip(first).take(visible + 1).enumerate() {
        let top = o.y + 299.0 + 17.0 * k as f32;
        for (c, cell) in row.iter().enumerate() {
            let mut x = heads.get(c).map_or(o.x + 25.0, |h| o.x + h.0);
            // A table of files (the Files tab): each name after its type's icon, and its
            // check box first when files can be chosen (#39). Only rows wholly shown take a
            // click (the one cut off under the frame doesn't).
            if icons
                && c == 0
                && let Some(&ticked) = checks.and_then(|t| t.get(first + k))
            {
                let mut on = ticked;
                let at = egui::pos2(x - 4.0, top + 2.0);
                if k < visible && winui::row_check(ui, &clip, at, &mut on, cell, (id, first + k)) {
                    clicked = Some(first + k);
                }
                x += 17.0;
            }
            if icons && c == 0 {
                crate::fileicons::paint_at(
                    ui,
                    &clip,
                    crate::fileicons::Kind::File(cell),
                    egui::pos2(x - 4.0, top),
                    16.0,
                );
                x += crate::fileicons::INDENT - 4.0;
            }
            let (rect, cut) =
                winui::text_fit(&clip, x, top + 12.0, cell, winui::TEXT(), right_of(c));
            // Cells hold info hashes, folders, trackers, peers: copyable (whole on hover).
            winui::copyable(ui, rect.intersect(body), (id, first + k, c), cell, cut);
        }
    }
    let track = r(o, re - 19.0, 275.0, 17.0, body_h + 24.0);
    rows_bar(ui, key, track, rows.len(), visible, first);
    clicked
}

/// The first row a table of `rows` rows showing `visible` at once can start at: the last ones
/// fill its body (#1101: 16 connections in 6 rows scroll to the 11th, 32 to the 27th).
fn last_first_row(rows: usize, visible: usize) -> usize {
    rows.saturating_sub(visible)
}

/// The first row a table (`key`, the window's own) shows: where it was left, moved by the wheel
/// over its `body`, never past the last rows. The header stays where it is: only the rows below
/// it scroll.
fn first_row(ui: &Ui, key: egui::Id, body: egui::Rect, rows: usize, visible: usize) -> usize {
    let last = last_first_row(rows, visible);
    let mut first = ui
        .ctx()
        .data(|d| d.get_temp::<usize>(key))
        .unwrap_or(0)
        .min(last);
    if ui.rect_contains_pointer(body) {
        let step = winui::wheel_steps(ui, key, body.height() / visible as f32, visible as f32);
        first = first.saturating_add_signed(step).min(last);
        ui.ctx().data_mut(|d| d.insert_temp(key, first));
    }
    first
}

/// A table's scroll bar over `track` (the main list's, `scrollbar::bar`) when its rows don't
/// all fit: dragged, clicked or its arrows pressed, it moves the table's first row
/// ([`first_row`]).
fn rows_bar(
    ui: &mut Ui,
    key: egui::Id,
    track: egui::Rect,
    rows: usize,
    visible: usize,
    first: usize,
) {
    if rows <= visible {
        return;
    }
    let mut pos = first as f32;
    if crate::scrollbar::bar(
        ui,
        key.with("bar"),
        track,
        true,
        rows as f32,
        visible as f32,
        1.0,
        &mut pos,
    ) {
        let first = (pos.round().max(0.0) as usize).min(last_first_row(rows, visible));
        ui.ctx().data_mut(|d| d.insert_temp(key, first));
    }
}

/// How far the check or the merge after the last byte has come (upstream issue 736), when it
/// is under way and that is known.
fn finishing_fraction(snap: Option<&Snapshot>) -> Option<f64> {
    use mdm_engine::download::State;
    let s = snap.filter(|s| matches!(s.state, State::Verifying | State::Merging))?;
    s.finishing.map(|f| f.clamp(0.0, 1.0))
}

/// A live stream's status (yt-dlp says no progress as it records): being saved, or recording;
/// before what any other download's says ("Receiving data...", "Connecting...").
fn live_status(live: Option<mdm_tools::video::LiveState>) -> Option<&'static str> {
    use mdm_tools::video::LiveState;
    match live? {
        // i18n: a live stream's status: stopped, and what was recorded being made into the video file kept
        LiveState::Saving => Some(crate::i18n::t("Saving...")),
        // i18n: a live stream's status: yt-dlp records it (it shows no progress, only the size so far)
        LiveState::Recording => Some(crate::i18n::t("Recording...")),
    }
}

/// Why yt-dlp downloads a video itself rather than the engine (upstream issue 769), as one
/// short line.
fn helper_line(why: &mdm_tools::streams::Helper) -> String {
    use mdm_tools::streams::Helper;
    match why {
        // i18n: a video's details, Downloaded by: the engine can't take a live broadcast, so the helper program yt-dlp records it
        Helper::Live => crate::i18n::t("yt-dlp downloads it itself: a live stream").to_owned(),
        Helper::Pieces(_) => {
            // i18n: a video's details, Downloaded by: a stream sent in many small pieces of a rare kind (Adobe HDS, Smooth Streaming), which the helper program yt-dlp downloads itself
            crate::i18n::t("yt-dlp downloads it itself: a stream in pieces").to_owned()
        }
        Helper::Protocol(protocol) => crate::i18n::fmt(
            // i18n: a video's details, Downloaded by: {protocol} = a streaming protocol's short name (rtmp, rtsp, mms); the engine doesn't speak it, so the helper program yt-dlp downloads it
            crate::i18n::t("yt-dlp downloads it itself: {protocol}"),
            &[(
                "protocol",
                &crate::i18n::ltr(&protocol.to_ascii_uppercase()),
            )],
        ),
        Helper::Protected => {
            // i18n: a video's details, Downloaded by: the stream is copy-protected (DRM), left to the helper program yt-dlp, which refuses it
            crate::i18n::t("yt-dlp downloads it itself: protected (DRM)").to_owned()
        }
        // i18n: a video's details, Downloaded by: the helper program yt-dlp gave no address the engine could use
        Helper::NoAddress => crate::i18n::t("yt-dlp downloads it itself").to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #1101: 16 or 32 connections in the table's 6 rows scroll as far as their last; fewer
    /// than fit don't scroll.
    #[test]
    fn a_table_scrolls_to_its_last_rows() {
        assert_eq!(last_first_row(1, 6), 0);
        assert_eq!(last_first_row(6, 6), 0);
        assert_eq!(last_first_row(8, 6), 2);
        assert_eq!(last_first_row(16, 6), 10);
        assert_eq!(last_first_row(32, 6), 26);
        assert_eq!(last_first_row(0, 6), 0);
    }

    /// A torrent's strip: a column is lit by how much of the pieces under it are there; more
    /// columns than pieces repeat a piece, none lit without pieces.
    #[test]
    fn piece_columns_bucket_the_pieces() {
        let pieces = [true, true, false, true];
        let lit: Vec<f32> = (0..2).map(|c| piece_column(&pieces, c, 2)).collect();
        assert_eq!(lit, [1.0, 0.5]);
        let lit: Vec<f32> = (0..8).map(|c| piece_column(&pieces, c, 8)).collect();
        assert_eq!(lit, [1.0, 1.0, 1.0, 1.0, 0.0, 0.0, 1.0, 1.0]);
        assert_eq!(piece_column(&[], 0, 4), 0.0);
    }

    /// `/show dock:<state>`'s looks: each sets its own, an unknown name or a progress window's
    /// (gone with it, plan 14d) none.
    #[test]
    fn a_scenes_look_is_a_sample() {
        let mut p = Progress::new(1);
        for gone in [
            "status", "details", "menu", "limit", "done", "error", "stopped",
        ] {
            p.show_look(gone);
            assert!(p.sample_look.is_none(), "{gone}");
        }
        assert!(p.sample_merging.is_none() && p.sample_helper.is_none());
        p.show_look("checking");
        assert_eq!(p.sample_look, Some(view::Look::Checking));
        p.show_look("merging");
        assert_eq!(p.sample_merging, Some(0.45));
        p.show_look("helper");
        assert!(p.sample_helper.is_some());
    }

    /// A live stream's status says it is saved, else that it records, before anything else
    /// would ("Receiving data...", "Connecting..."); any other download has none of its own.
    #[test]
    fn a_live_stream_says_it_is_saved_or_recorded_first() {
        use mdm_tools::video::LiveState;
        assert_eq!(live_status(Some(LiveState::Saving)), Some("Saving..."));
        assert_eq!(
            live_status(Some(LiveState::Recording)),
            Some("Recording...")
        );
        assert_eq!(live_status(None), None);
    }
}

#[cfg(test)]
mod glide_tests {
    use super::{GLIDE_HOLD, GLIDE_MAX, Glide, glide_frame};

    /// Figures every quarter second (`delta` bytes more each), read by frames every 40 ms that
    /// don't fall on them, as the app reads them: (time, the figure, what is drawn) a frame.
    fn run(frames: usize, delta: u64) -> Vec<(f64, u64, f64)> {
        let mut g = Glide::default();
        (0..frames)
            .map(|k| {
                let now = k as f64 * 0.04;
                let real = (now / 0.25).floor() as u64 * delta;
                (now, real, g.step(now, real, &[(0, real)], false).done)
            })
            .collect()
    }

    /// The first figures are drawn as they are.
    #[test]
    fn the_first_figures_are_drawn_as_they_are() {
        let mut g = Glide::default();
        let d = g.step(3.0, 700, &[(0, 300), (1000, 400)], false);
        assert_eq!(d.done, 700.0);
        assert_eq!(d.segments, [(0, 300.0), (1000, 400.0)]);
    }

    /// Between figures that keep coming the bar never stops, never goes back and never passes
    /// the figure read; it stays less than two figures behind.
    #[test]
    fn steady_figures_glide_without_a_stop() {
        let frames = run(200, 500_000);
        let mut last = 0.0;
        for (k, &(now, real, drawn)) in frames.iter().enumerate() {
            assert!(drawn <= real as f64 + 1e-6, "past the figure at {now}");
            assert!(drawn >= last - 1e-6, "back at {now}");
            if now > 0.3 {
                assert!(drawn > last, "stopped at frame {k} ({now:.2} s)");
                assert!(drawn >= real as f64 - 2.0 * 500_000.0, "behind at {now}");
            }
            last = drawn;
        }
    }

    /// A figure below what is drawn (the download started over) is drawn at once.
    #[test]
    fn a_figure_that_goes_back_is_drawn_at_once() {
        let mut g = Glide::default();
        g.step(0.0, 0, &[(0, 0)], false);
        g.step(0.25, 1000, &[(0, 1000)], false);
        let d = g.step(0.40, 1000, &[(0, 1000)], false);
        assert!(d.done > 0.0 && d.done < 1000.0);
        let d = g.step(0.41, 10, &[(0, 10)], false);
        assert_eq!(d.done, 10.0);
        assert_eq!(d.segments, [(0, 10.0)]);
    }

    /// A finished download is drawn whole at once, not a glide behind its last figures; no frames
    /// of its own.
    #[test]
    fn a_finished_download_is_drawn_whole_at_once() {
        let mut g = Glide::default();
        g.step(0.0, 0, &[(0, 0)], false);
        g.step(0.25, 999, &[(0, 999)], false);
        let d = g.step(0.30, 999, &[(0, 999)], false);
        assert!(d.done < 999.0, "{}", d.done);
        let d = g.step(0.31, 1000, &[(0, 1000)], true);
        assert_eq!(d.done, 1000.0);
        assert_eq!(d.segments, [(0, 1000.0)]);
        assert_eq!(d.rate, 0.0);
        let d = g.step(0.35, 1000, &[(0, 1000)], true);
        assert_eq!(d.done, 1000.0);
    }

    /// A file's bar counts what has come before it is written (the engine's map moves later):
    /// it glides on its own figure all the same.
    #[test]
    fn the_bar_glides_on_its_own_figure() {
        let mut g = Glide::default();
        g.step(0.0, 0, &[(0, 0)], false);
        let d = g.step(0.25, 1000, &[(0, 0)], false);
        assert!(d.rate > 0.0);
        let d = g.step(0.40, 1000, &[(0, 0)], false);
        assert!(d.done > 0.0 && d.done < 1000.0, "{}", d.done);
        assert_eq!(d.segments, [(0, 0.0)]);
    }

    /// The segment map moves with the bar: together its segments are always what the bar shows,
    /// and a segment that comes (a connection split one) grows from nothing.
    #[test]
    fn the_segment_map_moves_with_the_bar() {
        let mut g = Glide::default();
        let mut now = 0.0;
        let mut segs = vec![(0u64, 0u64), (5_000, 0)];
        for k in 0..60 {
            if k % 6 == 0 {
                segs[0].1 += 300;
                segs[1].1 += 100;
                if k == 30 {
                    segs.push((8_000, 50));
                }
            }
            let done: u64 = segs.iter().map(|s| s.1).sum();
            let d = g.step(now, done, &segs, false);
            let sum: f64 = d.segments.iter().map(|s| s.1).sum();
            assert!(
                (sum - d.done).abs() < 1e-6,
                "map {sum} vs bar {} at {now}",
                d.done
            );
            for ((_, shown), (_, real)) in d.segments.iter().zip(&segs) {
                assert!(*shown <= *real as f64 + 1e-6);
            }
            now += 0.04;
        }
    }

    /// Once the figures stop moving the bar reaches them and the frames stop being asked for.
    #[test]
    fn frames_are_asked_for_only_while_the_figures_move() {
        let mut g = Glide::default();
        assert_eq!(g.step(0.0, 0, &[(0, 0)], false).rate, 0.0);
        let d = g.step(0.25, 100, &[(0, 100)], false);
        assert!((d.rate - 100.0 / (0.25 * 1.25)).abs() < 1e-9, "{}", d.rate);
        let d = g.step(0.25 + GLIDE_MAX, 100, &[(0, 100)], false);
        assert_eq!(d.done, 100.0);
        assert!(d.rate > 0.0, "moved lately");
        let d = g.step(0.25 + GLIDE_HOLD + 0.01, 100, &[(0, 100)], false);
        assert_eq!(d.done, 100.0);
        assert_eq!(d.rate, 0.0, "still: the app's own pace");
    }

    /// The dock is drawn as often as its bar moves a pixel, 12.5 times a second at most; a bar
    /// that moves less than a pixel between the app's own frames asks for none.
    #[test]
    fn frames_come_as_often_as_the_bar_moves_a_pixel() {
        use std::time::Duration;
        let mb = 1024.0 * 1024.0;
        let total = Some(100 * 1024 * 1024);
        // 100 MB at 10 MB/s: 40 pixels a second of the 400-point strip, at the cap.
        assert_eq!(
            glide_frame(10.0 * mb, total, 1.0, 400.0),
            Some(Duration::from_millis(80))
        );
        // At 2 MB/s: 8 pixels a second (12 at 150 %).
        let every = glide_frame(2.0 * mb, total, 1.0, 400.0).unwrap();
        assert!((every.as_secs_f64() - 1.0 / (0.02 * 400.0)).abs() < 1e-3);
        let every = glide_frame(2.0 * mb, total, 1.5, 400.0).unwrap();
        assert!((every.as_secs_f64() - 1.0 / (0.03 * 400.0)).abs() < 1e-3);
        // At 0.5 MB/s: 2 pixels a second, the app's 4 frames do.
        assert_eq!(glide_frame(0.5 * mb, total, 1.0, 400.0), None);
        // Across a wider strip (a wide window) the same speed is more pixels.
        let wide = glide_frame(0.5 * mb, total, 1.0, 1600.0).unwrap();
        assert!((wide.as_secs_f64() - 1.0 / (0.005 * 1600.0)).abs() < 1e-3);
        assert_eq!(glide_frame(0.0, total, 1.0, 400.0), None);
        assert_eq!(glide_frame(10.0 * mb, None, 1.0, 400.0), None);
        assert_eq!(glide_frame(10.0 * mb, Some(0), 1.0, 400.0), None);
    }
}
