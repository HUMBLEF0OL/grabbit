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
    /// The window's size before the scene made it narrow (maximized: the one under that).
    pub size: Option<egui::Vec2>,
    /// It was maximized then.
    pub maximized: bool,
}

pub struct Scene {
    board: Board,
    items: Vec<Item>,
    now: Vec<(u64, Now)>,
    pub kept: Kept,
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
