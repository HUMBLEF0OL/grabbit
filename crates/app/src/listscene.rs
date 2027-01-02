//! `/show list:<scene>` (plan 14b): made-up downloads the list shows in place of the user's, so
//! each of its boards and states can be pictured as drawn. They are only drawn: they are never
//! in the app's own downloads, so nothing of them is started, saved or written, and the user's
//! view, type, search and selection come back with the next `/show` of anything else.

use crate::model::{Category, Item, Status};
use crate::views::{Density, ListColumns, ListSort, State, TypeFilter, View};

/// A scene by its name after `list:`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Board {
    Main,
    Many,
    Torrents,
    Empty,
    NoMatch,
    Narrow,
    Options,
    Menu,
    Confirm,
    Nothing,
    OnlyFinished,
}

impl Board {
    pub fn named(name: &str) -> Option<Board> {
        Some(match name {
            "main" => Board::Main,
            "many" => Board::Many,
            "torrents" => Board::Torrents,
            "empty" => Board::Empty,
            "nomatch" => Board::NoMatch,
            "narrow" => Board::Narrow,
            "options" => Board::Options,
            "menu" => Board::Menu,
            "confirm" => Board::Confirm,
            "nothing" => Board::Nothing,
            "onlyfinished" => Board::OnlyFinished,
            _ => return None,
        })
    }
}

/// What a made-up download does now, which a real one's job says.
#[derive(Clone, Copy, Debug)]
pub struct Now {
    pub state: State,
    pub rate: Option<f64>,
    pub left: Option<f64>,
}

/// The user's own list, kept while a scene has its place: its choices (saved as they are here),
/// and what comes back when the scene ends.
#[derive(Clone, Debug)]
pub struct Kept {
    pub view: View,
    pub kind: TypeFilter,
    pub show_finished: bool,
    pub sort: ListSort,
    pub density: Density,
    pub columns: ListColumns,
    pub find: String,
    pub selection: crate::selection::Selection,
    pub scroll: f32,
    pub dock: Option<u64>,
    pub dock_tab: crate::progress::dock::Tab,
    /// The window's size before the scene made it narrow (maximized: the one under that).
    pub size: Option<egui::Vec2>,
    /// It was maximized then.
    pub maximized: bool,
}

pub struct Scene {
    board: Board,
    items: Vec<Item>,
    now: Vec<(u64, Now)>,
    /// The download `+dock:` opens the dock on.
    pub docked: Option<DockLook>,
    pub kept: Kept,
}

/// A state the dock is pictured in (`/show dock:<state>`, plan 14c).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Docked {
    Running,
    Torrent,
    Video,
    Error,
    Expired,
    Done,
    DoneNoMain,
    Moved,
    FolderGone,
    TorrentDone,
    Notice,
    Merging,
    Helper,
    Joining,
    Stopped,
    UnknownSize,
    Waiting,
    Finishing,
    Checking,
    Sharing,
    WebPage,
    Service,
    CantResume,
}

impl Docked {
    pub const ALL: [(&'static str, Docked); 23] = [
        ("running", Docked::Running),
        ("torrent", Docked::Torrent),
        ("video", Docked::Video),
        ("error", Docked::Error),
        ("expired", Docked::Expired),
        ("done", Docked::Done),
        ("done-nomain", Docked::DoneNoMain),
        ("moved", Docked::Moved),
        ("folder-gone", Docked::FolderGone),
        ("torrent-done", Docked::TorrentDone),
        ("notice", Docked::Notice),
        ("merging", Docked::Merging),
        ("helper", Docked::Helper),
        ("joining", Docked::Joining),
        ("stopped", Docked::Stopped),
        ("unknown-size", Docked::UnknownSize),
        ("waiting", Docked::Waiting),
        ("finishing", Docked::Finishing),
        ("checking", Docked::Checking),
        ("sharing", Docked::Sharing),
        ("webpage", Docked::WebPage),
        ("service", Docked::Service),
        ("cant-resume", Docked::CantResume),
    ];

    pub fn named(name: &str) -> Option<Docked> {
        Self::ALL.iter().find(|(n, _)| *n == name).map(|(_, d)| *d)
    }
}

/// What the dock shows of a made-up download besides its item.
pub struct DockLook {
    pub id: u64,
    /// The state drawn as a look only (`Progress::show_look`), where the item's own isn't enough.
    look: Option<&'static str>,
    figures: crate::progress::Figures,
    pub main: Option<crate::views::MainFile>,
    pub opens: Option<crate::dialogs::Opens>,
    pub limit: Option<crate::model::Limit>,
    pub service: Option<String>,
}

/// The ids of the made-up downloads: from here, where no real one comes.
const FIRST_ID: u64 = u64::MAX - 1000;
const MB: f64 = 1024.0 * 1024.0;

impl Scene {
    pub fn new(board: Board, kept: Kept) -> Scene {
        let mut scene = Scene {
            board,
            items: Vec::new(),
            now: Vec::new(),
            docked: None,
            kept,
        };
        match board {
            Board::Empty => {}
            Board::OnlyFinished => scene.finished(),
            Board::Nothing => scene.files(),
            _ => {
                scene.finished();
                scene.files();
                scene.videos();
                scene.torrents();
                scene.running(board != Board::Main);
            }
        }
        scene
    }

    pub fn items(&self) -> &[Item] {
        &self.items
    }

    pub fn now(&self, id: u64) -> Option<Now> {
        self.now.iter().find(|(i, _)| *i == id).map(|(_, n)| *n)
    }

    /// The id of the made-up download called `name`.
    pub fn id(&self, name: &str) -> Option<u64> {
        self.items
            .iter()
            .find(|i| i.file_name == name)
            .map(|i| i.id)
    }

    /// Adds `name` in `state`, `size` MB with `share` of it there, added `days` ago. The later
    /// added, the higher in the list (its default sort).
    fn add(
        &mut self,
        (url, name): (&str, &str),
        (size, share): (Option<f64>, f64),
        state: State,
        days: i64,
    ) -> &mut Item {
        let url = url.parse().expect("a scene's address");
        // A neutral folder, not the user's.
        let dest = std::path::PathBuf::from(r"D:\Downloads").join(name);
        let id = FIRST_ID + self.items.len() as u64;
        let mut it = Item::new(id, url, dest, Category::General);
        it.file_name = name.to_owned();
        it.size = size.map(|s| (s * MB) as u64);
        it.downloaded = (size.unwrap_or(38.0) * share * MB) as u64;
        it.status = match state {
            State::Downloading | State::Checking => Status::Downloading,
            State::Stopped => Status::Stopped,
            State::Waiting => Status::Queued,
            State::ExpiredLink | State::WebPage | State::Error => Status::Error,
            State::Sharing | State::Complete => Status::Complete,
        };
        let at = crate::clock::now() - chrono::Duration::days(days);
        it.added = Some(crate::model::stamp(at.naive_local()));
        let now = Now {
            state,
            rate: None,
            left: None,
        };
        self.now.push((id, now));
        self.items.push(it);
        self.items.last_mut().expect("just added")
    }

    /// The last one added moves at `mb` MB/s, `left` seconds to go.
    fn moves(&mut self, mb: f64, left: Option<f64>) {
        if let Some((_, now)) = self.now.last_mut() {
            (now.rate, now.left) = (Some(mb * MB), left);
        }
    }

    fn torrent(&mut self, name: &str, size: f64, share: f64, state: State, peers: usize) {
        let url = "magnet:?xt=urn:btih:0000000000000000000000000000000000000000";
        let it = self.add((url, name), (Some(size), share), state, 1);
        it.torrent = Some(crate::torrents::TorrentSpec {
            hash: format!("{:040x}", it.id),
            files: None,
            folder: it.dest.clone(),
            owns_files: false,
            uploaded: (size * 1.4 * MB) as u64,
            seeded_secs: 0,
            peers,
            up_speed: if state == State::Sharing {
                0.3 * MB
            } else {
                0.0
            },
            upload_limit: None,
            in_order: false,
            ends_first: true,
        });
    }

    fn finished(&mut self) {
        let done = [
            (
                "https://files.example.com/a",
                "holiday-photos.zip",
                412.0,
                420,
            ),
            ("https://docs.example.org/a", "annual-report.pdf", 8.4, 43),
            (
                "https://files.example.com/b",
                "fonts-collection.7z",
                64.0,
                43,
            ),
            (
                "https://audio.example.net/a",
                "field-recording.flac",
                212.0,
                0,
            ),
        ];
        for (url, name, size, days) in done {
            self.add((url, name), (Some(size), 1.0), State::Complete, days);
        }
    }

    fn files(&mut self) {
        let web = "https://files.example.com/c";
        self.add(
            (web, "backup-2026-11.tar"),
            (Some(2048.0), 0.0),
            State::Waiting,
            2,
        );
        self.add(
            (web, "map-tiles.zip"),
            (Some(930.0), 0.0),
            State::Waiting,
            2,
        );
        let it = self.add(
            (web, "dataset.csv.gz"),
            (Some(640.0), 0.41),
            State::Error,
            1,
        );
        it.error = Some("The server closed the connection".to_owned());
        let it = self.add(
            (web, "driver-setup.exe"),
            (Some(96.0), 0.2),
            State::ExpiredLink,
            1,
        );
        it.error = Some("The link has expired: the server answers 403 Forbidden".to_owned());
        self.add(
            (web, "project-archive.zip"),
            (Some(1536.0), 0.64),
            State::Stopped,
            1,
        );
    }

    fn videos(&mut self) {
        let page = "https://video.example.com/watch";
        for (name, size, share, state) in [
            ("Lecture 4 - Sorting.mp4", 310.0, 0.64, State::Stopped),
            ("Garden timelapse.mp4", 188.0, 1.0, State::Complete),
        ] {
            self.add((page, name), (Some(size), share), state, 1).video =
                Some(crate::model::VideoSpec {
                    selector: String::new(),
                    subs: Default::default(),
                    parts: Vec::new(),
                });
        }
    }

    fn torrents(&mut self) {
        self.torrent("open-textbooks", 820.0, 1.0, State::Sharing, 3);
        self.moves(0.3, None);
        self.torrent("public-domain-films", 4300.0, 1.0, State::Sharing, 6);
        self.moves(0.3, None);
        // (One being checked has no time left either.)
        if self.board != Board::Main {
            self.torrent("linux-distribution.iso", 3900.0, 0.22, State::Checking, 0);
        }
        self.torrent("nature-sounds", 1200.0, 0.57, State::Downloading, 12);
        self.moves(1.6, Some(322.0));
    }

    /// The running files; `unknown`: one of them of an unknown size (then the pill has no time).
    fn running(&mut self, unknown: bool) {
        let web = "https://mirror.example.org/d";
        if unknown {
            self.add(
                (web, "live-export.json"),
                (None, 1.0),
                State::Downloading,
                0,
            );
            self.moves(0.9, None);
        }
        let it = self.add(
            (web, "invoice-scans.zip"),
            (Some(720.0), 0.55),
            State::Downloading,
            0,
        );
        it.resumable = Some(false);
        self.moves(2.1, Some(154.0));
        self.add(
            (web, "linux-desktop.iso"),
            (Some(6144.0), 0.38),
            State::Downloading,
            0,
        );
        self.moves(2.9, Some(1314.0));
    }
}

/// The made-up downloads the dock is pictured with.
impl Scene {
    /// Adds a download in `state` for the dock, the newest in the list. Its id.
    pub fn add_docked(&mut self, state: Docked) -> u64 {
        use crate::views::MainFile;
        let web = "https://downloads.example.org/pub";
        let page = "https://video.example.com/watch";
        let file = |s: &mut Self, name: &str, size: Option<f64>, share: f64, state: State| {
            s.add((web, name), (size, share), state, 0);
        };
        let video = |s: &mut Self, size: f64, share: f64, state: State| {
            let it = s.add(
                (page, "Lecture 5 - Graphs.mp4"),
                (Some(size), share),
                state,
                0,
            );
            it.video = Some(crate::model::VideoSpec {
                selector: String::new(),
                subs: Default::default(),
                parts: Vec::new(),
            });
        };
        let (mut look, mut limit, mut service) = (None, None, None);
        let (mut main, mut opens) = (None, None);
        match state {
            Docked::Running => {
                file(
                    self,
                    "debian-live.iso",
                    Some(6144.0),
                    0.38,
                    State::Downloading,
                );
                self.moves(2.9, Some(1314.0));
                limit = Some(crate::model::Limit::One((3.5 * MB) as u64));
            }
            Docked::CantResume => {
                file(
                    self,
                    "scans-2026.zip",
                    Some(720.0),
                    0.55,
                    State::Downloading,
                );
                self.moves(2.1, Some(154.0));
            }
            Docked::UnknownSize => {
                file(self, "export.json", None, 1.0, State::Downloading);
                self.moves(0.9, None);
                look = Some("unknown-size");
            }
            Docked::Finishing => {
                file(
                    self,
                    "debian-live.iso",
                    Some(6144.0),
                    1.0,
                    State::Downloading,
                );
                look = Some("finishing");
            }
            Docked::Service => {
                file(self, "open-films", Some(4300.0), 0.0, State::Downloading);
                look = Some("service");
                service = Some("Real-Debrid".to_owned());
                let it = self.items.last_mut().expect("just added");
                it.remote = Some(Default::default());
            }
            Docked::Stopped => file(self, "map-tiles.zip", Some(930.0), 0.64, State::Stopped),
            Docked::Waiting => file(
                self,
                "backup-2026-12.tar",
                Some(2048.0),
                0.0,
                State::Waiting,
            ),
            Docked::Error | Docked::Expired | Docked::WebPage => {
                let (kind, error) = match state {
                    Docked::Error => (
                        State::Error,
                        mdm_engine::Error::Status(reqwest::StatusCode::NOT_FOUND),
                    ),
                    Docked::Expired => (
                        State::ExpiredLink,
                        mdm_engine::Error::Status(reqwest::StatusCode::FORBIDDEN),
                    ),
                    _ => (State::WebPage, mdm_engine::Error::GotWebPage),
                };
                file(self, "driver-setup.exe", Some(96.0), 0.38, kind);
                let it = self.items.last_mut().expect("just added");
                it.error = Some(crate::errors::describe(&error));
                let mut snap = snapshot(it, mdm_engine::download::State::Failed);
                snap.failure = Some(error);
                it.snap = Some(snap);
            }
            Docked::Done | Docked::Moved | Docked::FolderGone => {
                file(self, "garden-plans.pdf", Some(48.0), 1.0, State::Complete);
                let at = &self.items.last().expect("just added").dest;
                main = Some(match state {
                    Docked::Moved => MainFile::Gone(crate::dialogs::gone_text(at)),
                    Docked::FolderGone => MainFile::FolderGone(crate::dialogs::folder_gone_text(
                        at.parent().unwrap_or(at),
                    )),
                    _ => MainFile::Main,
                });
                opens = Some(crate::dialogs::Opens::of(at, None));
            }
            Docked::Notice => {
                video(self, 310.0, 1.0, State::Complete);
                let it = self.items.last_mut().expect("just added");
                it.notices = vec!["The site refused the English subtitles".to_owned()];
                main = Some(MainFile::Main);
                opens = Some(crate::dialogs::Opens::of(&it.dest, None));
            }
            Docked::Video | Docked::Helper | Docked::Merging | Docked::Joining => {
                let share = if matches!(state, Docked::Video | Docked::Helper) {
                    0.64
                } else {
                    1.0
                };
                video(self, 310.0, share, State::Downloading);
                match state {
                    Docked::Merging => look = Some("merging"),
                    Docked::Joining => {
                        let it = self.items.last_mut().expect("just added");
                        it.snap = Some(snapshot(it, mdm_engine::download::State::Merging));
                    }
                    _ => {
                        self.moves(1.4, Some(80.0));
                        look = (state == Docked::Helper).then_some("helper");
                    }
                }
            }
            Docked::Torrent => {
                self.torrent("field-guides", 1200.0, 0.57, State::Downloading, 12);
                self.moves(1.6, Some(322.0));
            }
            Docked::Checking => {
                self.torrent("field-guides", 1200.0, 0.57, State::Checking, 0);
                look = Some("checking");
            }
            Docked::Sharing | Docked::TorrentDone | Docked::DoneNoMain => {
                let sharing = state == Docked::Sharing;
                let now = if sharing {
                    State::Sharing
                } else {
                    State::Complete
                };
                self.torrent("field-guides", 1200.0, 1.0, now, 6);
                if sharing {
                    self.moves(0.3, None);
                    look = Some("sharing");
                }
                let at = self.items.last().expect("just added").dest.clone();
                let files = if state == Docked::DoneNoMain {
                    (1..=9)
                        .map(|n| (at.join(format!("Chapter {n}.pdf")), (150 - n * 3) << 20))
                        .collect()
                } else {
                    vec![
                        (at.join("field-guides.pdf"), 1180 << 20),
                        (at.join("cover.jpg"), 2 << 20),
                    ]
                };
                let of = crate::dialogs::Opens::of(&at, Some(files));
                main = Some(if of.main.is_some() {
                    MainFile::Main
                } else {
                    MainFile::FolderOnly
                });
                opens = Some(of);
            }
        }
        let rate = self
            .now
            .last()
            .and_then(|(_, n)| n.rate)
            .unwrap_or_default();
        let it = self.items.last_mut().expect("just added");
        it.resumable = Some(state != Docked::CantResume);
        it.server = Some(crate::whereis::Seen {
            rtt_ms: Some(80),
            ..Default::default()
        });
        if it.status == Status::Downloading && it.snap.is_none() && it.torrent.is_none() {
            it.snap = Some(snapshot(it, mdm_engine::download::State::Downloading));
        }
        let figures = crate::progress::Figures {
            rate,
            torrent: it.torrent.is_some().then(|| swarm(it, rate)),
        };
        let id = it.id;
        self.docked = Some(DockLook {
            id,
            look,
            figures,
            main,
            opens,
            limit,
            service,
        });
        id
    }

    /// Gives the dock's `pr` what its made-up download's job would say.
    pub fn dress(&self, pr: &mut crate::progress::Progress) {
        let docked = self.docked.as_ref().filter(|d| d.id == pr.id);
        if let Some(look) = docked.and_then(|d| d.look) {
            pr.show_look(look);
        }
        pr.sample(match docked {
            Some(d) => d.figures.clone(),
            None => crate::progress::Figures {
                rate: self.now(pr.id).and_then(|n| n.rate).unwrap_or_default(),
                torrent: None,
            },
        });
    }
}

/// The flyout's made-up downloads (`/show flyout:<state>`, plan 14f), in start order.
pub struct FlyoutScene {
    pub items: Vec<Item>,
    now: Vec<(u64, Now)>,
    main: Vec<(u64, crate::views::MainFile)>,
    /// Downloads waiting in the main queue.
    pub waiting: usize,
}

impl FlyoutScene {
    /// The scene of a state by its name, and the download whose Stop asks in it.
    pub fn named(name: &str) -> Option<(FlyoutScene, Option<u64>)> {
        let states: &[Docked] = match name {
            "running" => &[Docked::Running, Docked::Video, Docked::Torrent],
            "finished" => &[Docked::Running, Docked::Done, Docked::Video],
            "failed" => &[
                Docked::Running,
                Docked::Done,
                Docked::Expired,
                Docked::Video,
                Docked::Stopped,
            ],
            "stopped" => &[Docked::Stopped, Docked::Running],
            "sharing" => &[Docked::Sharing, Docked::Running],
            "empty" => &[],
            "cant-resume" => &[Docked::CantResume, Docked::Running],
            "done-nomain" => &[Docked::DoneNoMain],
            "moved" => &[Docked::Moved],
            _ => return None,
        };
        let kept = Kept {
            view: View::All,
            kind: TypeFilter::All,
            show_finished: true,
            sort: ListSort::default(),
            density: Density::default(),
            columns: ListColumns::default(),
            find: String::new(),
            selection: Default::default(),
            scroll: 0.0,
            dock: None,
            dock_tab: crate::progress::dock::Tab::Info,
            size: None,
            maximized: false,
        };
        let mut scene = Scene::new(Board::Empty, kept);
        let (mut main, mut asks) = (Vec::new(), None);
        for state in states {
            let id = scene.add_docked(*state);
            if *state == Docked::CantResume {
                asks = Some(id);
            }
            let look = scene.docked.take();
            main.extend(look.and_then(|d| d.main).map(|m| (id, m)));
        }
        let waiting = if states.is_empty() { 0 } else { 2 };
        let scene = FlyoutScene {
            items: scene.items,
            now: scene.now,
            main,
            waiting,
        };
        Some((scene, asks))
    }

    pub fn now(&self, id: u64) -> Option<Now> {
        self.now.iter().find(|(i, _)| *i == id).map(|(_, n)| *n)
    }

    pub fn main(&self, id: u64) -> Option<&crate::views::MainFile> {
        self.main.iter().find(|(i, _)| *i == id).map(|(_, m)| m)
    }
}

/// An engine's view of `it` in `state`: eight parts, each as far as the whole, a connection
/// each.
fn snapshot(it: &Item, state: mdm_engine::download::State) -> mdm_engine::Snapshot {
    use mdm_engine::download::{ConnStatus, ConnView, SegmentView};
    const PARTS: u64 = 8;
    let size = it.size.unwrap_or(0);
    let share = it.fraction().unwrap_or_default();
    let part = size / PARTS;
    let running = state == mdm_engine::download::State::Downloading;
    let parts = if size > 0 { PARTS } else { 0 };
    mdm_engine::Snapshot {
        state,
        url: it.url.clone(),
        file: Some(it.dest.clone()),
        size: it.size,
        downloaded: it.downloaded,
        resumable: it.resumable,
        segments: (0..parts)
            .map(|k| {
                // Not all as far as each other.
                let far = (share * (0.7 + 0.085 * k as f64)).min(1.0);
                SegmentView {
                    start: k * part,
                    cursor: k * part + (part as f64 * far) as u64,
                    end: (k + 1) * part,
                }
            })
            .collect(),
        connections: (0..if running { PARTS } else { 0 })
            .map(|k| ConnView {
                id: k as mdm_engine::planner::WorkerId,
                downloaded: (it.downloaded / PARTS) + k * 1_300_000,
                status: if k == 5 {
                    ConnStatus::Retrying(mdm_engine::Error::Status(
                        reqwest::StatusCode::SERVICE_UNAVAILABLE,
                    ))
                } else {
                    ConnStatus::Receiving
                },
                speed: if k == 5 { 0 } else { 340_000 + k * 21_000 },
            })
            .collect(),
        error: None,
        failure: None,
        events: Vec::new(),
        server: None,
        finishing: None,
    }
}

/// A torrent's files, peers, trackers and pieces, as its session would say them.
fn swarm(it: &Item, rate: f64) -> crate::torrents::Details {
    let total = it.size.unwrap_or(0);
    let share = it.fraction().unwrap_or_default();
    let done = it.status == Status::Complete;
    let names = ["field-guides.pdf", "cover.jpg", "index.csv", "readme.txt"];
    let sizes = [total / 100 * 97, total / 100 * 2, total / 200, total / 400];
    let of = |size: u64| (size as f64 * share) as u64;
    crate::torrents::Details {
        files: names
            .iter()
            .zip(sizes)
            .enumerate()
            .map(|(k, (name, size))| {
                let entry = mdm_torrent::FileEntry {
                    path: name.into(),
                    size,
                    padding: false,
                };
                (k, entry, k != 3, of(size))
            })
            .collect(),
        piece_length: 2 << 20,
        peers: (1..=6)
            .map(|k: u64| mdm_torrent::Peer {
                // Addresses kept for documentation (RFC 5737).
                addr: format!("192.0.2.{}:6881", 10 + k),
                client: Some("qBittorrent 5.0".to_owned()),
                fetched: (k * 19) << 20,
                uploaded: (k * 4) << 20,
                kind: Some("tcp".to_owned()),
            })
            .collect(),
        trackers: vec![
            "udp://tracker.example.org:6969/announce".to_owned(),
            "https://tracker.example.net/announce".to_owned(),
        ],
        pieces: (0..600)
            .map(|k| done || k * 7919 % 600 < (600.0 * share) as usize)
            .collect(),
        stats: Some(mdm_torrent::Stats {
            phase: if done {
                mdm_torrent::Phase::Finished
            } else {
                mdm_torrent::Phase::Downloading
            },
            checked: None,
            done: it.downloaded,
            total,
            uploaded: it.torrent.as_ref().map_or(0, |t| t.uploaded),
            fetched: it.downloaded,
            down_speed: if done { 0.0 } else { rate },
            up_speed: 240_000.0,
            file_done: sizes.into_iter().map(of).collect(),
            peers_live: 12,
            peers_seen: 184,
            error: None,
        }),
    }
}

/// The rows a scene has selected, by name.
pub fn selected(board: Board) -> &'static [&'static str] {
    match board {
        Board::Main => &[
            "linux-desktop.iso",
            "invoice-scans.zip",
            "project-archive.zip",
        ],
        Board::Torrents => &["public-domain-films", "open-textbooks"],
        Board::Menu => &["project-archive.zip"],
        Board::Confirm => &[CANT_RESUME],
        _ => &[],
    }
}

/// The one whose Stop asks.
pub const CANT_RESUME: &str = "invoice-scans.zip";

#[cfg(test)]
mod tests {
    use super::*;

    fn kept() -> Kept {
        Kept {
            view: View::All,
            kind: TypeFilter::All,
            show_finished: true,
            sort: ListSort::default(),
            density: Density::Comfortable,
            columns: ListColumns::default(),
            find: String::new(),
            selection: Default::default(),
            scroll: 0.0,
            dock: None,
            dock_tab: Default::default(),
            size: None,
            maximized: false,
        }
    }

    #[test]
    fn every_scene_names_rows_it_has() {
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
            let board = Board::named(name).expect(name);
            let s = Scene::new(board, kept());
            assert_eq!(s.items().is_empty(), board == Board::Empty, "{name}");
            for row in selected(board) {
                assert!(s.id(row).is_some(), "{name}: {row}");
            }
            for i in s.items() {
                assert!(s.now(i.id).is_some() && i.live.is_none(), "{name}");
            }
        }
        assert_eq!(Board::named("other"), None);
    }

    #[test]
    fn the_big_scene_shows_every_state_but_the_web_page() {
        let s = Scene::new(Board::Many, kept());
        for state in [
            State::Downloading,
            State::Checking,
            State::Stopped,
            State::Waiting,
            State::ExpiredLink,
            State::Error,
            State::Sharing,
            State::Complete,
        ] {
            let has = s
                .items()
                .iter()
                .any(|i| s.now(i.id).unwrap().state == state);
            assert!(has, "{state:?}");
        }
    }
}
