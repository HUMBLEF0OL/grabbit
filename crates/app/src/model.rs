//! Download list items, IDM's default categories, and IDM-style formatting.

use std::path::{Path, PathBuf};
use std::time::Instant;

use mdm_engine::Download;
use mdm_engine::download::State;
use serde::{Deserialize, Serialize};
use url::Url;

/// IDM's default file categories (notes/research/idm-ui-and-integration.md, notes/UI.md), our
/// Torrents (D-021) and the user's own (D-021: Options → Save to → New, the Categories
/// right-click menu). Built-in ones are saved by name, so lists from before load unchanged.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Category {
    General,
    Compressed,
    Documents,
    Music,
    Programs,
    Video,
    /// Every torrent download (not by file type): its own folder, `Downloads\Torrents`.
    Torrents,
    /// The user's category with this id (`Settings::custom_categories`).
    Custom(u32),
}

/// A category the user made: its name, file types (`MP4 R0*`…, as Options lists them) and
/// folder (None: `Downloads\<name>`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomCategory {
    pub id: u32,
    pub name: String,
    pub types: String,
    pub folder: Option<String>,
}

/// The user's categories as the settings hold them, for code that only has a `Category` (its
/// label, its file types). Set at start and whenever they change (`set_custom`).
static CUSTOM: std::sync::RwLock<Vec<CustomCategory>> = std::sync::RwLock::new(Vec::new());

pub fn set_custom(list: &[CustomCategory]) {
    *CUSTOM.write().unwrap() = list.to_vec();
}

pub fn custom(id: u32) -> Option<CustomCategory> {
    CUSTOM.read().unwrap().iter().find(|c| c.id == id).cloned()
}

/// A built-in category the user changed (#93): another name, other file types, or deleted.
/// What it doesn't say stays as shipped (its folder lives in `Settings::category_dirs`, under
/// the built-in's `key`, as before).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuiltinEdit {
    pub category: Category,
    /// The user's name for it, kept as typed (None: the shipped name, translated).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Its file types, as Options lists them (`MP3 FLAC`; None: the shipped ones).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub types: Option<String>,
    /// Deleted: not in Options or Download File Info, and no file goes to it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub deleted: bool,
}

/// The built-in categories' edits as the settings hold them; set at start and whenever they
/// change (`set_builtin`), like `CUSTOM`.
static BUILTIN: std::sync::RwLock<Vec<BuiltinEdit>> = std::sync::RwLock::new(Vec::new());

pub fn set_builtin(list: &[BuiltinEdit]) {
    *BUILTIN.write().unwrap() = list.to_vec();
}

fn builtin(cat: Category) -> Option<BuiltinEdit> {
    BUILTIN
        .read()
        .unwrap()
        .iter()
        .find(|e| e.category == cat)
        .cloned()
}

/// `types` (`MP3 *.flac, R0*`) as a list of lower-case patterns.
fn parse_types(types: &str) -> Vec<String> {
    types
        .split(|c: char| c.is_whitespace() || c == ',' || c == ';')
        .map(|t| t.trim_start_matches("*.").trim_start_matches('.'))
        .filter(|t| !t.is_empty())
        .map(str::to_ascii_lowercase)
        .collect()
}

/// Does `ext` (lower case) match a file-type pattern (`mp4`, `r0*`)?
fn type_matches(pattern: &str, ext: &str) -> bool {
    let pattern = pattern.to_ascii_lowercase();
    match pattern.strip_suffix('*') {
        Some(prefix) => ext.starts_with(prefix),
        None => ext == pattern,
    }
}

impl Category {
    /// IDM's named categories, then Torrents.
    pub const BUILT_IN: [Category; 6] = [
        Category::Compressed,
        Category::Documents,
        Category::Music,
        Category::Programs,
        Category::Video,
        Category::Torrents,
    ];

    /// The named categories: the built-in ones not deleted, then the user's.
    pub fn named() -> Vec<Category> {
        let custom = CUSTOM.read().unwrap();
        Category::BUILT_IN
            .into_iter()
            .filter(|c| !c.deleted())
            .chain(custom.iter().map(|c| Category::Custom(c.id)))
            .collect()
    }

    /// A built-in category the user deleted (#93).
    pub fn deleted(self) -> bool {
        !self.is_custom() && builtin(self).is_some_and(|e| e.deleted)
    }

    /// Can its name and file types be changed, and can it be deleted? The user's categories and
    /// the built-in ones by file type; not General (where everything else goes) nor Torrents
    /// (by source, not by file type).
    pub fn editable(self) -> bool {
        !matches!(self, Category::General | Category::Torrents)
    }

    /// The name settings and folders know it by, whatever the user renamed it to: a built-in
    /// one's English name (`Downloads\Music`, Options' stored folder), the user's for theirs.
    pub fn key(self) -> std::borrow::Cow<'static, str> {
        match self {
            Category::Custom(_) => self.label(),
            c => std::borrow::Cow::Borrowed(c.shipped_name()),
        }
    }

    /// A built-in category's name as shipped (English; shown translated).
    fn shipped_name(self) -> &'static str {
        match self {
            // i18n: category name: files of no particular kind
            Category::General => crate::i18n::mark("General"),
            // i18n: category name: compressed archives (zip, rar, 7z)
            Category::Compressed => crate::i18n::mark("Compressed"),
            // i18n: category name: documents (pdf, doc…)
            Category::Documents => crate::i18n::mark("Documents"),
            // i18n: category name: audio files
            Category::Music => crate::i18n::mark("Music"),
            // i18n: category name: programs and installers (exe, msi)
            Category::Programs => crate::i18n::mark("Programs"),
            // i18n: category name: video files
            Category::Video => crate::i18n::mark("Video"),
            // i18n: category name: torrent downloads (BitTorrent)
            Category::Torrents => crate::i18n::mark("Torrents"),
            Category::Custom(_) => "",
        }
    }

    /// The name as shown, in the interface language (the user's names as typed).
    pub fn shown(self) -> String {
        match self {
            Category::Custom(_) => self.label().into_owned(),
            c => match builtin(c).and_then(|e| e.name) {
                Some(name) => name,
                None => c.shipped_shown(),
            },
        }
    }

    /// A built-in category's shipped name in the interface language.
    pub fn shipped_shown(self) -> String {
        crate::i18n::t(self.shipped_name()).to_owned()
    }

    /// Every category: General first.
    pub fn all() -> Vec<Category> {
        std::iter::once(Category::General)
            .chain(Category::named())
            .collect()
    }

    /// The name: English for built-in ones as shipped (shown translated, `t`), the user's for
    /// theirs and for a built-in one they renamed. Settings and folders use [`Self::key`].
    pub fn label(self) -> std::borrow::Cow<'static, str> {
        use std::borrow::Cow::{Borrowed, Owned};
        match self {
            Category::Custom(id) => Owned(custom(id).map_or_else(|| "?".to_owned(), |c| c.name)),
            c => match builtin(c).and_then(|e| e.name) {
                Some(name) => Owned(name),
                None => Borrowed(c.shipped_name()),
            },
        }
    }

    /// The user's own category (editable, deletable)?
    pub fn is_custom(self) -> bool {
        matches!(self, Category::Custom(_))
    }

    fn extensions(self) -> Vec<String> {
        if let Some(types) = builtin(self).and_then(|e| e.types) {
            return parse_types(&types);
        }
        self.shipped_extensions()
    }

    /// A built-in category's file types as shipped (the user's: theirs).
    fn shipped_extensions(self) -> Vec<String> {
        let fixed: &[&str] = match self {
            Category::General | Category::Torrents => &[],
            Category::Compressed => &[
                "zip", "rar", "r0*", "r1*", "arj", "gz", "sit", "sitx", "sea", "ace", "bz2", "7z",
            ],
            Category::Documents => &["doc", "pdf", "ppt", "pps", "docx", "pptx"],
            Category::Music => &[
                "mp3", "wav", "wma", "mpa", "ram", "ra", "aac", "aif", "m4a", "tsa",
            ],
            Category::Programs => &["exe", "msi"],
            Category::Video => &[
                "avi", "mpg", "mpe", "mpeg", "asf", "wmv", "mov", "qt", "rm", "mp4", "flv", "m4v",
                "webm", "ogv", "ogg", "mkv", "ts", "tsv",
            ],
            Category::Custom(id) => {
                return custom(id)
                    .map(|c| parse_types(&c.types))
                    .unwrap_or_default();
            }
        };
        fixed.iter().map(|e| (*e).to_owned()).collect()
    }

    /// A built-in category's file types as shipped, as Options writes them (`ZIP RAR R0*`).
    pub fn shipped_types_text(self) -> String {
        upper_list(&self.shipped_extensions())
    }

    /// Options → Save to: "Automatically put in this category the following file types".
    pub fn types_text(self) -> String {
        match self {
            Category::General => {
                crate::i18n::t("The file types that are not listed in any other category").into()
            }
            Category::Torrents => {
                crate::i18n::t("Torrent downloads (magnet links and .torrent files)").into()
            }
            c => upper_list(&c.extensions()),
        }
    }

    /// The category a file name falls into: the user's categories first (that is why they made
    /// one), then IDM's; Torrents only by source, never by name.
    pub fn of(file_name: &str) -> Category {
        let Some((_, ext)) = file_name.rsplit_once('.') else {
            return Category::General;
        };
        let ext = ext.to_ascii_lowercase();
        let custom: Vec<Category> = CUSTOM
            .read()
            .unwrap()
            .iter()
            .map(|c| Category::Custom(c.id))
            .collect();
        // A deleted built-in takes no file: its types go to another category, or to General.
        custom
            .into_iter()
            .chain(Category::BUILT_IN.into_iter().filter(|c| !c.deleted()))
            .find(|c| c.extensions().iter().any(|p| type_matches(p, &ext)))
            .unwrap_or(Category::General)
    }

    /// Default folder: `Downloads\` for General, `Downloads\<Category>\` otherwise (a user's
    /// category: its own folder when it has one).
    pub fn folder(self, downloads: &Path) -> PathBuf {
        match self {
            Category::Custom(id) => match custom(id) {
                Some(CustomCategory {
                    folder: Some(f), ..
                }) => PathBuf::from(f),
                _ => self.default_folder(downloads),
            },
            c => c.default_folder(downloads),
        }
    }

    /// The folder it has when none was chosen: `Downloads\<name>` (General: `Downloads\`).
    pub fn default_folder(self, downloads: &Path) -> PathBuf {
        match self {
            Category::General => downloads.to_owned(),
            Category::Custom(id) => match custom(id) {
                Some(c) => downloads.join(mdm_engine::naming::sanitize(&c.name)),
                None => downloads.to_owned(),
            },
            // The shipped name, whatever it is called now: renaming doesn't move a folder.
            c => downloads.join(c.key().as_ref()),
        }
    }
}

/// `["zip", "r0*"]` as Options writes it: `ZIP R0*`.
fn upper_list(exts: &[String]) -> String {
    exts.iter()
        .map(|e| e.to_ascii_uppercase())
        .collect::<Vec<_>>()
        .join(" ")
}

/// The base folder that categories without their own folder live under (#556): General's
/// folder when one was chosen in Options → Save to, else `downloads`.
pub fn default_downloads<'a>(
    downloads: &'a Path,
    dirs: &'a [(String, String)],
) -> std::borrow::Cow<'a, Path> {
    let general = Category::General.key();
    dirs.iter()
        .find(|(c, _)| *c == *general)
        .map(|(_, d)| std::borrow::Cow::Owned(crate::dialogs::resolve_path(d)))
        .unwrap_or(std::borrow::Cow::Borrowed(downloads))
}

/// The name a download from `context` has before its server answers, when nobody named it: the
/// address's ([`mdm_engine::naming::answer_name`]), typed by the browser's own type for it and,
/// for a page's media whose address names nothing (a script, a bare id), its page's title
/// (upstream issues 695 and 800). The engine names it again from the server's answer as it
/// starts.
pub fn browser_guess(url: &Url, context: &mdm_ipc::Command) -> String {
    mdm_engine::naming::answer_name(
        url,
        &mdm_engine::naming::Answer {
            content_type: context.mime.as_deref(),
            title: context.video_title.as_deref(),
            ..Default::default()
        },
    )
}

/// The category's folder: the one chosen in Options → Save to (or remembered from Download
/// File Info), else the default under [`default_downloads`] (#556).
pub fn category_folder(cat: Category, downloads: &Path, dirs: &[(String, String)]) -> PathBuf {
    let base = default_downloads(downloads, dirs);
    if cat.is_custom() {
        return cat.folder(&base);
    }
    let key = cat.key();
    dirs.iter()
        .find(|(c, _)| *c == *key)
        // A folder may be saved as shown, relative to the user's home.
        .map(|(_, d)| crate::dialogs::resolve_path(d))
        .unwrap_or_else(|| cat.folder(&base))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Status {
    /// Added with "Download Later", never started.
    Queued,
    Downloading,
    /// Stopped by the user; resumable from its state file.
    Stopped,
    Complete,
    Error,
}

/// One row of the download list. The persisted part is everything but `live`.
#[derive(Serialize, Deserialize)]
pub struct Item {
    pub id: u64,
    pub url: Url,
    pub file_name: String,
    pub dest: PathBuf,
    pub size: Option<u64>,
    pub downloaded: u64,
    pub status: Status,
    pub category: Category,
    pub description: String,
    pub last_try: Option<String>,
    pub error: Option<String>,
    pub resumable: Option<bool>,
    /// The hash the finished file must have (Verify checksum…; beyond IDM, D-015).
    #[serde(default)]
    pub checksum: Option<mdm_engine::verify::Hash>,
    /// When the download was added ("Added" column), as `Last Try Date` is written. Downloads
    /// added before the column existed have none.
    #[serde(default)]
    pub added: Option<String>,
    /// Its own speed limit, bytes/s (progress window → Details → Limit, "Remember for this
    /// file"): used again whenever it starts.
    #[serde(default)]
    pub own_limit: Option<u64>,
    /// A video from a page, downloaded by yt-dlp (its `url` is the page).
    #[serde(default)]
    pub video: Option<VideoSpec>,
    /// A torrent or magnet (M15): its `url` is a magnet link, `dest` its folder or one file.
    #[serde(default)]
    pub torrent: Option<crate::torrents::TorrentSpec>,
    /// An image gallery downloaded by gallery-dl (#58): its `url` is the gallery's page, `dest`
    /// the folder its files go into.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gallery: Option<GallerySpec>,
    /// The event log: (unix seconds, what happened), oldest first, the last `LOG` entries.
    #[serde(default)]
    pub log: Vec<(i64, String)>,
    /// `file_name` is only the address's guess (nobody named it: no browser, no answer, no
    /// user): the download starts into its folder, under the name the server gives (its
    /// Content-Disposition), as a browser does (#28). Cleared once the file is made.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub name_from_url: bool,
    /// Its name was given without waiting for its folder to be looked at (Download File Info:
    /// a sleeping drive or a network folder can take seconds to answer, #743): nothing of its
    /// own is on the disk yet, and it starts under that name or the next free numbered one, as
    /// the engine finds as it starts (`Destination::Free`). Cleared once the file is made.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub number_at_start: bool,
    /// The Link grabber package it came in (#37): its archives are extracted together once
    /// every volume is there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub package: Option<PackageTag>,
    /// Where its server was, as its last run saw it (#140): Properties shows it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server: Option<crate::whereis::Seen>,
    /// Downloaded directly, never through a debrid account (#44): the user's choice (Download
    /// File Info, File Properties), or the browser had already started it (the host was sending
    /// the file). Kept, so a download goes the same way after a restart.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub direct: bool,
    /// A torrent through a debrid account (#44): its `url` is the magnet link, `dest` its folder
    /// (or its one file, once known).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote: Option<RemoteSpec>,
    /// The page it was found on, as the browser sent it (its Referer): kept with the list, so
    /// File Properties shows it and a start after a restart sends it again (upstream issue
    /// 795). The request's own copy is `context.referer`; this one follows it (`set_referer`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub referer: Option<String>,
    /// Its file was dragged out of Download complete and moved to a place MDM couldn't learn
    /// (upstream issue 869): Open and Open folder say so while it isn't at `dest`. Cleared when
    /// it is placed again (a move MDM follows, Move/Rename) or downloaded again.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub moved_away: bool,
    #[serde(skip)]
    pub live: Option<Live>,
    /// The session's temporary view while a torrent is being checked; never saved.
    #[serde(skip)]
    pub torrent_check: Option<(u64, u64)>,
    /// The engine's last view of this download (segments, connections).
    #[serde(skip)]
    pub snap: Option<mdm_engine::Snapshot>,
    /// "Use authorization" login; kept in memory only, never written to disk.
    #[serde(skip)]
    pub login: Option<(String, String)>,
    /// Request context from the browser (Referer, Cookie, User-Agent); memory only.
    #[serde(skip)]
    pub context: mdm_ipc::Command,
    /// What the Download complete window says besides (a video's subtitles the site refused,
    /// #68), in the interface language; memory only.
    #[serde(skip)]
    pub notices: Vec<String>,
    /// A video chosen in the browser's quality menu: the menu's look-up, for its first run only
    /// (taken then); memory only, never written (its links are signed).
    #[serde(skip)]
    pub preloaded: Option<mdm_tools::video::Preloaded>,
    /// Whether its resume state is at its place, as read beside the window at start
    /// (resumeread.rs): the place read and the answer. Until that read comes it is taken as there
    /// (the safe side: the row keeps its place, and no other row takes it), and it is forgotten as
    /// the row starts (its run makes or removes the state). Memory only.
    #[serde(skip)]
    pub(crate) state_here: Option<(PathBuf, bool)>,
}

/// A Link grabber package, as each of its downloads keeps it (#37).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackageTag {
    /// The same for every download of the package.
    pub id: u64,
    pub name: String,
    /// Extract its archives when they are all downloaded.
    pub extract: bool,
    /// Then move them to the Recycle Bin (the Trash).
    pub delete_after: bool,
    /// The archives' password, typed in Link grabber: memory only, never written to disk.
    #[serde(skip)]
    pub password: Option<String>,
}

/// What runs a download: the engine (a file), yt-dlp (a video from a page), gallery-dl (an
/// image gallery, #58), or librqbit (a torrent).
pub enum Job {
    File(Download),
    Video {
        job: mdm_tools::video::VideoJob,
        url: Url,
    },
    Gallery {
        job: mdm_tools::gallery::GalleryJob,
        url: Url,
    },
    Torrent(crate::torrents::Run),
    /// A torrent through a debrid account, then its files over HTTP (#44).
    Remote(mdm_debrid::torrents::RemoteTorrent),
}

/// A torrent sent to a debrid account (#44).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteSpec {
    /// The account it went to (Options → Accounts).
    pub account: u64,
    /// The service's id for it, once sent: a restart continues there, nothing is sent twice.
    #[serde(default)]
    pub transfer: Option<String>,
    /// The folder its files go into (a torrent of several files gets its own folder there).
    pub folder: PathBuf,
}

/// A gallery download's choice (#58).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GallerySpec {
    /// At most this many files (the first the site lists, on most the newest); none: all.
    #[serde(default)]
    pub limit: Option<u64>,
}

/// Why a video failed when joining its picture and sound did (ffmpeg's `error`, in English),
/// and what became of what was downloaded: `kept` beside its file, for Resume to join again
/// without downloading it, until the download is deleted with its files (upstream `6196f9ad`).
pub(crate) fn merge_failure(error: &str, kept: &[PathBuf]) -> String {
    let error = crate::i18n::ltr(error);
    if kept.is_empty() {
        return crate::i18n::fmt(
            // i18n: why a video download failed: ffmpeg couldn't join its picture and sound into one file; {error} = ffmpeg's reason, in English
            crate::i18n::t("its picture and sound could not be joined into one file ({error})"),
            &[("error", &error)],
        );
    }
    let files = kept
        .iter()
        .filter_map(|f| f.file_name())
        .map(|n| crate::i18n::isolate(&n.to_string_lossy()))
        .collect::<Vec<_>>()
        .join(", ");
    crate::i18n::fmt(
        // i18n: why a video download failed: ffmpeg couldn't join its picture and sound into one file; {error} = ffmpeg's reason, in English; {files} = the downloaded parts' file names, kept in the download folder; "Also delete the file from disk" is the Delete box's choice
        crate::i18n::t(
            "its picture and sound could not be joined into one file ({error}). What was downloaded stays in the folder for Resume to join again ({files}); deleting the download with \"Also delete the file from disk\" removes it",
        ),
        &[("error", &error), ("files", &files)],
    )
}

/// `text` with every web address in it cut before its query and fragment (`?…`, `#…`): what a
/// log may keep of a download's failure (#1262), since a log is attached to reports and an
/// address's query often carries a token.
fn without_queries(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = ["https://", "http://"]
        .iter()
        .filter_map(|p| rest.find(p))
        .min()
    {
        out.push_str(&rest[..at]);
        let addr = &rest[at..];
        let end = addr
            .find(|c: char| c.is_whitespace() || matches!(c, ')' | '"' | '\'' | '>' | ']'))
            .unwrap_or(addr.len());
        let (url, after) = addr.split_at(end);
        match url.find(['?', '#']) {
            Some(q) => {
                out.push_str(&url[..q]);
                out.push_str("?…");
            }
            None => out.push_str(url),
        }
        rest = after;
    }
    out.push_str(rest);
    out
}

/// A helper's progress (yt-dlp's, gallery-dl's) as the engine's view: one segment when its size
/// is known, one connection while it runs (theirs: neither opens more), its notes as events. A
/// video whose streams the engine downloads (upstream issue 769) shows the engine's own: the
/// streams' segments one after another, the connections of the one under way, its server.
fn tool_snapshot(p: mdm_tools::video::Progress, url: &Url) -> mdm_engine::Snapshot {
    use mdm_engine::download::{ConnStatus, ConnView};
    use mdm_tools::video::State as V;
    let (state, file, error) = match p.state {
        // Every stream in, their file being joined (#736).
        V::Running if p.merging.is_some() => (State::Merging, None, None),
        V::Running => (State::Downloading, None, None),
        V::Done(f) => (State::Done, Some(f), None),
        V::Failed(e) => (
            State::Failed,
            None,
            Some(match &p.merge_failed {
                Some(kept) => merge_failure(&e, kept),
                None => e,
            }),
        ),
        V::Stopped => (State::Cancelled, None, None),
    };
    let size = p.total;
    // A live stream yt-dlp records says no progress: what it has recorded is what's downloaded,
    // so Downloaded and the rate (from its growth) follow the recording.
    let downloaded = p.downloaded.max(p.recorded);
    let by_engine = p.engine.is_some();
    let engine = p.engine.unwrap_or_default();
    // yt-dlp's one connection while it looks the page up or downloads, not an empty table
    // (#793); the engine's own while it downloads the streams. Receiving once a live stream's
    // recorder has opened its file (it is connected: `recording`, its file still 0 bytes until
    // its first block) or its recording grows, though yt-dlp gives it no speed.
    let connections = if by_engine {
        engine.connections
    } else {
        matches!(state, State::Downloading)
            .then(|| ConnView {
                id: 0,
                downloaded,
                status: if p.speed > 0.0 || p.recorded > 0 || p.recording {
                    ConnStatus::Receiving
                } else {
                    ConnStatus::Connecting
                },
                speed: p.speed as u64,
            })
            .into_iter()
            .collect()
    };
    let segments = if engine.segments.is_empty() {
        size.map(|t| {
            vec![mdm_engine::download::SegmentView {
                start: 0,
                cursor: downloaded.min(t),
                end: t,
            }]
        })
        .unwrap_or_default()
    } else {
        engine.segments
    };
    mdm_engine::Snapshot {
        state,
        url: url.clone(),
        file,
        size,
        downloaded,
        resumable: Some(true),
        segments,
        connections,
        error,
        failure: None,
        events: p
            .events
            .iter()
            .enumerate()
            .map(|(i, (at, text))| mdm_engine::download::Event {
                seq: i as u64 + 1,
                at: *at,
                text: text.clone(),
            })
            .collect(),
        // yt-dlp's and gallery-dl's connections are theirs: not seen here (#140); the engine's
        // are (upstream issue 769).
        server: engine.server,
        finishing: p.merging.flatten(),
    }
}

impl Job {
    /// The engine's view, or one made from yt-dlp's progress (one segment, one connection).
    pub fn snapshot(&self) -> mdm_engine::Snapshot {
        match self {
            Job::File(d) => d.snapshot(),
            Job::Torrent(t) => t.snapshot(),
            Job::Remote(r) => r.snapshot(),
            Job::Video { job, url } => tool_snapshot(job.progress(), url),
            Job::Gallery { job, url } => tool_snapshot(job.progress(), url),
        }
    }

    pub fn cancel(&self) {
        match self {
            Job::File(d) => d.cancel(),
            Job::Video { job, .. } => job.stop(),
            Job::Gallery { job, .. } => job.stop(),
            Job::Torrent(t) => t.cancel(),
            Job::Remote(r) => r.cancel(),
        }
    }

    /// Stop and save: a live stream yt-dlp records is stopped and what it recorded kept
    /// as a video, the download then done; anything else is cancelled as [`Job::cancel`] does.
    pub fn save(&self) {
        match self {
            Job::Video { job, .. } => job.save(),
            _ => self.cancel(),
        }
    }

    /// A live stream's download: recording, being saved, or neither (`None`: every other job).
    pub fn live_state(&self) -> Option<mdm_tools::video::LiveState> {
        match self {
            Job::Video { job, .. } => job.live_state(),
            _ => None,
        }
    }

    /// A helper program downloads it, and takes a speed limit only as it starts, so a new limit
    /// starts it again (#708, `App::reapply_helper_limits`): gallery-dl, and yt-dlp for a video
    /// MDM's engine doesn't download (#769: a live stream, RTMP…).
    pub fn is_helper(&self) -> bool {
        match self {
            Job::Video { job, .. } => job.helper().is_some(),
            Job::Gallery { job, .. } => job.on_helper(),
            _ => false,
        }
    }

    /// The speed limit can change while a file downloads, and while the engine downloads a
    /// video's streams (#769); gallery-dl, and yt-dlp downloading by itself, take it at the start
    /// (the app starts them again, `is_helper`); a torrent's applies to the whole torrent session.
    pub fn set_speed_limit(&self, rate: Option<u64>) {
        match self {
            Job::File(d) => d.set_speed_limit(rate),
            Job::Torrent(t) => t.set_speed_limit(rate),
            Job::Remote(r) => r.set_speed_limit(rate),
            Job::Video { job, .. } => job.set_speed_limit(rate),
            Job::Gallery { job, .. } => job.set_speed_limit(rate),
        }
    }

    pub fn speed_limit(&self) -> Option<u64> {
        match self {
            Job::File(d) => d.speed_limit(),
            Job::Torrent(t) => t.speed_limit(),
            Job::Video { job, .. } => job.speed_limit(),
            Job::Gallery { job, .. } => job.speed_limit(),
            Job::Remote(r) => r.speed_limit(),
        }
    }
}

/// A subtitle language a video came without, in the interface language (#68).
pub fn sub_notice(p: &mdm_tools::video::SubProblem, site: &str) -> String {
    use mdm_tools::video::SubReason;
    let language = p.name.as_str();
    if p.beside {
        return crate::i18n::fmt(
            // i18n: after a video download: {language} = a language's name; its subtitles were to go inside the video, but came on a second try, so they're a separate file beside it
            crate::i18n::t(
                "Subtitles in {language} came on a second try: they're beside the video, not in it.",
            ),
            &[("language", language)],
        );
    }
    match &p.reason {
        SubReason::TooManyRequests => crate::i18n::fmt(
            // i18n: after a video download: {language} = a language's name, {site} = a web site's name (youtube.com); the site refused because it was asked too often
            crate::i18n::t(
                "Subtitles in {language} could not be downloaded: {site} refused (too many requests).",
            ),
            &[("language", language), ("site", site)],
        ),
        SubReason::Other(why) => crate::i18n::fmt(
            // i18n: after a video download: {language} = a language's name, {reason} = the helper program's own (English) words
            crate::i18n::t("Subtitles in {language} could not be downloaded: {reason}"),
            &[("language", language), ("reason", why)],
        ),
    }
}

/// A video download's choice (from "Download video from a page"): the page and yt-dlp's
/// format selector.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VideoSpec {
    pub selector: String,
    /// The subtitles saved with it (#68; none in a list saved before them).
    #[serde(default)]
    pub subs: mdm_tools::video::Subs,
    /// What its last run kept beside its file when joining its streams failed, for Resume
    /// (`mdm_tools::video::Progress::merge_failed`): deleting it with its files removes them,
    /// whatever yt-dlp named them (`Talk.faud-English.mp4`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<PathBuf>,
}

/// A running download and its speed measurement.
pub struct Live {
    pub dl: Job,
    pub rate: f64,
    sample: (Instant, u64),
    /// The engine's last event already copied into the item's log.
    seen: u64,
}

impl Live {
    pub fn new(dl: Job, downloaded: u64) -> Self {
        Live {
            dl,
            seen: 0,
            rate: 0.0,
            sample: (Instant::now(), downloaded),
        }
    }
}

/// Entries kept in an item's event log.
pub const LOG: usize = 50;

fn push_log(log: &mut Vec<(i64, String)>, at: i64, text: String) {
    if log.len() >= LOG {
        log.remove(0);
    }
    log.push((at, text));
}

/// The size a row shows after a snapshot: the server's when it said one, else what was known. A
/// download that ended without one is as long as what came down, not what the browser announced
/// for the file it was going to fetch (#374).
fn size_after(
    state: State,
    server: Option<u64>,
    downloaded: u64,
    known: Option<u64>,
) -> Option<u64> {
    match server {
        None if state == State::Done => Some(downloaded),
        server => server.or(known),
    }
}

impl Item {
    /// Add an app-side event (added, started, stopped …) to the log.
    pub fn note(&mut self, text: impl Into<String>) {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as i64);
        push_log(&mut self.log, now, text.into());
    }

    /// The last `n` log entries as tooltip lines ("Oct 28 14:02:11 2026  Connected to …").
    pub fn log_lines(&self, n: usize) -> String {
        self.log
            .iter()
            .rev()
            .take(n)
            .rev()
            .map(|(at, text)| {
                // In the interface's way (English month names in every language before).
                // With the offset of now (crate::clock, #536).
                let t = crate::clock::local_at(*at)
                    .map(|t| when_text(t.naive_local(), true))
                    .unwrap_or_default();
                format!("{t}  {text}")
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// A new, not yet started download (queued state, nothing on disk).
    pub fn new(id: u64, url: Url, dest: PathBuf, category: Category) -> Self {
        Item {
            id,
            url,
            file_name: dest
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            dest,
            size: None,
            downloaded: 0,
            status: Status::Queued,
            category,
            description: String::new(),
            last_try: None,
            error: None,
            resumable: None,
            checksum: None,
            added: Some(now_stamp()),
            own_limit: None,
            video: None,
            torrent: None,
            gallery: None,
            log: Vec::new(),
            name_from_url: false,
            number_at_start: false,
            package: None,
            server: None,
            direct: false,
            remote: None,
            referer: None,
            moved_away: false,
            live: None,
            torrent_check: None,
            snap: None,
            login: None,
            context: Default::default(),
            notices: Vec::new(),
            preloaded: None,
            state_here: None,
        }
    }

    /// The referer sent with it from now on (the browser's, File Properties'): the request's
    /// copy and the list's together (upstream issue 795).
    pub fn set_referer(&mut self, referer: Option<String>) {
        self.referer = referer.clone().filter(|r| !r.is_empty());
        self.context.referer = referer;
    }

    /// This row's resume state is at its place. `downloaded` can't say: after a crash the list
    /// holds what it held at its last save, often nothing. As read beside the window at start
    /// while that holds (`state_here`), else from the disk.
    pub fn owns_resume_state(&self) -> bool {
        if let Some((at, here)) = &self.state_here
            && *at == self.dest
        {
            return *here;
        }
        let state = mdm_engine::state::state_path(&self.dest);
        mdm_engine::state::ResumeState::load(&state).is_ok_and(|s| s.url == self.url)
    }

    /// Whether this row has its place on the disk: running, part-way (its pieces and resume
    /// state are there), or finished with the file still there. A row not started yet holds
    /// nothing: several may wait under one name, and the first to start keeps it.
    pub fn holds_place(&self) -> bool {
        self.live.is_some()
            || if self.status == Status::Complete {
                self.dest.exists()
            } else {
                self.downloaded > 0 || self.owns_resume_state()
            }
    }

    /// Pull the engine's snapshot into the row. Returns true when the download just ended.
    pub fn poll(&mut self) -> bool {
        let Some(live) = &mut self.live else {
            return false;
        };
        // Before the snapshot, not after: a live stream recording or being saved as this is read
        // can only show, in the snapshot taken next, more recorded, 0 (its run over, being
        // saved) or its file's size (saved). Read after, a save begun or ended in between would
        // show 0 for one look, unheld, and its file's size counted again by the download limit.
        let live_now = live.dl.live_state();
        let s = live.dl.snapshot();
        // The service's id for a torrent sent to it (#44), kept to continue after a restart.
        if let (Job::Remote(r), Some(spec)) = (&live.dl, self.remote.as_mut())
            && spec.transfer.is_none()
        {
            spec.transfer = r.transfer();
        }
        if let Some(server) = &s.server {
            self.server = Some(crate::whereis::Seen::from(server));
        }
        self.downloaded = shown_downloaded(live_now, s.downloaded, self.downloaded);
        self.size = size_after(s.state, s.size, s.downloaded, self.size);
        self.resumable = s.resumable.or(self.resumable);
        if let Some(f) = &s.file {
            // Named now: a later start from scratch keeps this name, and its file is its own.
            let guessed = std::mem::take(&mut self.name_from_url);
            self.number_at_start = false;
            if *f != self.dest {
                // The file as saved (a video's real extension, a numbered duplicate, the name
                // the server gave).
                self.dest = f.clone();
                if let Some(name) = f.file_name() {
                    self.file_name = name.to_string_lossy().into_owned();
                }
                // The guess's category was the address's: the real name's now (the file stays
                // in the folder it was started in).
                if guessed {
                    self.category = Category::of(&self.file_name);
                }
            }
        }
        let dt = live.sample.0.elapsed().as_secs_f64();
        if self.torrent.is_none() && every_byte_in(&s) {
            // Every byte in (#736): nothing comes in while the last of it is written out, the
            // file checked, joined or named; the rate the download ended on isn't one any more.
            live.rate = 0.0;
            live.sample = (Instant::now(), self.downloaded);
        } else if dt >= 0.5 {
            let inst = self.downloaded.saturating_sub(live.sample.1) as f64 / dt;
            live.rate = if live.rate == 0.0 {
                inst
            } else {
                0.6 * live.rate + 0.4 * inst
            };
            live.sample = (Instant::now(), self.downloaded);
        }
        let seen = live.seen;
        for e in s.events.iter().filter(|e| e.seq > seen) {
            let at =
                e.at.duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_secs() as i64);
            live.seen = e.seq;
            push_log(&mut self.log, at, e.text.clone());
        }
        self.snap = Some(s.clone());
        let ended = match s.state {
            State::Probing
            | State::Downloading
            | State::Verifying
            | State::Merging
            | State::Completing => None,
            State::Done => Some(Status::Complete),
            // Stopped, its last bytes and state still being written (upstream issue 1328):
            // stopped for the list now; a start at its place waits for them in the engine.
            State::Stopping | State::Cancelled => Some(Status::Stopped),
            State::Failed => Some(Status::Error),
        };
        match ended {
            Some(status) => {
                let failed_now = status == Status::Error && self.status != Status::Error;
                // The reason in English, for the log: the engine's failure, else the helper's.
                let reason = failed_now.then(|| {
                    s.failure
                        .as_ref()
                        .map(ToString::to_string)
                        .or_else(|| s.error.clone())
                        .map_or_else(|| "no reason given".to_owned(), |r| without_queries(&r))
                });
                self.status = status;
                // In the interface language; the engine's English when it gave no failure.
                self.error = s.failure.as_ref().map(crate::errors::describe).or(s.error);
                // Why it failed, in the log too, once (#1262: 0.5.2's log said nothing of a
                // video yt-dlp couldn't download, only the progress window did). The site's
                // name, not its address: a log is attached to reports, and addresses carry
                // tokens.
                if let Some(reason) = reason {
                    tracing::warn!(
                        "download {} failed ({}{}): {reason}",
                        self.id,
                        if self.video.is_some() {
                            "a video, "
                        } else {
                            ""
                        },
                        self.url.host_str().unwrap_or("no host"),
                    );
                }
                // A video's streams kept after its merge failed: its own, for Delete.
                if let Some(Live {
                    dl: Job::Video { job, .. },
                    ..
                }) = &self.live
                    && let Some(v) = self.video.as_mut()
                {
                    v.parts = job.progress().merge_failed.unwrap_or_default();
                }
                if status == Status::Complete {
                    self.downloaded = self.size.unwrap_or(self.downloaded);
                }
                // A video and its subtitles (#68), marked as downloaded from the web once
                // yt-dlp has saved them, as the engine's files are as they are created.
                let mut notices = Vec::new();
                if status == Status::Complete
                    && let Some(Live {
                        dl: Job::Video { job, url },
                        ..
                    }) = &self.live
                    && matches!(url.scheme(), "http" | "https")
                {
                    let done = job.progress();
                    // The subtitles the site wouldn't give: said in the log and the Download
                    // complete window (the video is saved all the same).
                    let site = url.host_str().unwrap_or("").trim_start_matches("www.");
                    notices = done
                        .sub_problems
                        .iter()
                        .map(|p| sub_notice(p, site))
                        .collect();
                    let side = done.side_files;
                    crate::app::mark_finished(
                        s.file.iter().chain(side.iter()).cloned().collect(),
                        url.to_string(),
                        self.context.referer.clone(),
                    );
                }
                // A gallery's files (#58), each marked as downloaded from the web, as above.
                if status == Status::Complete
                    && let Some(Live {
                        dl: Job::Gallery { job, url },
                        ..
                    }) = &self.live
                    && matches!(url.scheme(), "http" | "https")
                {
                    crate::app::mark_finished(job.saved(), url.to_string(), None);
                }
                for n in &notices {
                    self.note(n.clone());
                }
                self.notices = notices;
                self.live = None;
                // The session's last check numbers belong to the run just ended (a finished
                // torrent leaves the session): not left saying "Checking" until the next tick.
                self.torrent_check = None;
                true
            }
            None => false,
        }
    }

    /// Why yt-dlp downloads this running video itself (#769), once it has found out: MDM's engine
    /// downloads every other one.
    pub fn video_helper(&self) -> Option<mdm_tools::streams::Helper> {
        match &self.live {
            Some(Live {
                dl: Job::Video { job, .. },
                ..
            }) => job.helper(),
            _ => None,
        }
    }

    /// A running live stream's download: recording, or its recording being saved
    /// ([`Job::live_state`]); `None` when nothing runs.
    pub fn live_state(&self) -> Option<mdm_tools::video::LiveState> {
        self.live.as_ref().and_then(|l| l.dl.live_state())
    }

    /// Resume / Download Now may start it: not running, and not finished (a gallery finished
    /// may start again: it fetches the files not there yet, #58).
    pub fn can_start(&self) -> bool {
        self.live.is_none()
            && (matches!(
                self.status,
                Status::Queued | Status::Stopped | Status::Error
            ) || (self.status == Status::Complete && self.gallery.is_some()))
    }

    /// It failed because the site sent a web page where its file was expected (a file host's
    /// countdown or captcha, upstream issue 701): the browser gets past it, so the progress
    /// window offers to open the link there. As its last run ended (the engine's failure, this
    /// session only).
    pub fn got_web_page(&self) -> bool {
        self.status == Status::Error
            && self.live.is_none()
            && self.snap.as_ref().is_some_and(|s| {
                s.state == State::Failed && matches!(s.failure, Some(mdm_engine::Error::GotWebPage))
            })
    }

    /// Its place may be a folder Grabbit made for it, which a delete with its files sends to the
    /// Recycle Bin whole: a debrid torrent's own folder inside its download folder, never that
    /// download folder itself.
    pub fn owns_folder(&self) -> bool {
        self.remote
            .as_ref()
            .is_some_and(|r| self.dest != r.folder && self.dest.starts_with(&r.folder))
    }

    /// It failed because its address no longer works (`errors::wants_new_address`): the Details
    /// pane offers Refresh download address (plan 12b, E2). As its last run ended, this session
    /// only, as [`Self::got_web_page`].
    pub fn wants_new_address(&self) -> bool {
        self.status == Status::Error
            && self.live.is_none()
            && self.snap.as_ref().is_some_and(|s| {
                s.state == State::Failed
                    && s.failure
                        .as_ref()
                        .is_some_and(crate::errors::wants_new_address)
            })
    }

    pub fn rate(&self) -> f64 {
        self.live.as_ref().map_or(0.0, |l| l.rate)
    }

    /// How much has come, 0 to 1, or None without a size to take a share of (a live stream,
    /// some HLS, a server that doesn't say): no percentage rather than 0 %. A video reads at
    /// most 99.9 % until the file is finished: another stream or the merge may still follow
    /// (#344), and the sizes beside it stay the real ones.
    pub fn fraction(&self) -> Option<f64> {
        let total = self.size.filter(|t| *t > 0)?;
        let f = (self.downloaded as f64 / total as f64).clamp(0.0, 1.0);
        Some(if self.video.is_some() && self.status != Status::Complete {
            f.min(mdm_tools::video::MAX_WHILE_RUNNING)
        } else {
            f
        })
    }

    /// How far the row's ring is closed: a torrent's share at its debrid service while that
    /// works (None: the service doesn't say), else [`Self::fraction`].
    pub fn ring_share(&self) -> Option<f64> {
        let service = match &self.live {
            Some(Live {
                dl: Job::Remote(r), ..
            }) => r.at_service().map(|(_, share)| share),
            _ => None,
        };
        ring_share(service, self.fraction())
    }

    /// The Status column: `13.38%`, `Complete`, `Error`, or blank.
    /// A torrent at its debrid service (#44), before its files come: "45% at Real-Debrid" (the
    /// percentage first: the list's Status column is narrow).
    pub fn at_service(&self) -> Option<String> {
        let Some(Live {
            dl: Job::Remote(r), ..
        }) = &self.live
        else {
            return None;
        };
        let (service, progress) = r.at_service()?;
        Some(crate::i18n::fmt(
            // i18n: a torrent's status while the user's debrid service downloads it, before MDM gets its files; {service} the service ("Real-Debrid"), {percent} how far it is ("45%")
            crate::i18n::t("{percent} at {service}"),
            &[
                ("service", service),
                (
                    "percent",
                    &progress.map_or_else(|| "...".to_owned(), |p| percent(p as f64)),
                ),
            ],
        ))
    }

    /// "Checking 42%" while a torrent's files are read and checked (added over files already
    /// there, Recheck): a running one from its live numbers (librqbit counts the bytes checked),
    /// one not running from the session's (`torrent_check`, every 2 s). Whole percents: the
    /// list's Status column is narrow.
    pub fn torrent_checking(&self) -> Option<String> {
        self.torrent.as_ref()?;
        let (checked, total) = match (&self.live, &self.snap) {
            (Some(_), Some(s)) if s.state == State::Verifying => {
                (s.downloaded, s.size.unwrap_or(0))
            }
            (Some(_), _) => return None,
            (None, _) => self.torrent_check?,
        };
        let ratio = if total > 0 {
            checked as f64 / total as f64
        } else {
            0.0
        };
        Some(checking(&crate::i18n::percent(ratio.min(1.0), 0)))
    }

    /// After the last byte, while the file is checked against its checksum or a video's
    /// streams are joined (#736): "Verifying... (45%)", "Merging...", with how far it is when
    /// that's known. `short`: the list's Status column, one short word and how far, "Checking
    /// 45%" (as a torrent's check) and "Merging 45%" ("Merging ..." before that is known); the
    /// column is wide enough for them in the interface language and font ([`crate::list::status_width`]). The
    /// cell's tip and a screen reader say it whole ([`crate::list::Row::status_whole`]).
    pub fn finishing(&self, short: bool) -> Option<String> {
        let s = self.snap.as_ref()?;
        if !matches!(s.state, State::Verifying | State::Merging) {
            return None;
        }
        let percent = s
            .finishing
            .map(|f| crate::i18n::percent(f.clamp(0.0, 1.0), 0));
        let verifying = s.state == State::Verifying;
        Some(match (short, percent) {
            // As "... at Real-Debrid" before its service says how far.
            (true, percent) => {
                let percent = percent.as_deref().unwrap_or("...");
                if verifying {
                    checking(percent)
                } else {
                    merging(percent)
                }
            }
            (false, Some(percent)) => crate::i18n::fmt(
                if verifying {
                    // i18n: a download's status while the finished file is checked against its checksum; {percent} how much is checked, e.g. "45%"
                    crate::i18n::t("Verifying... ({percent})")
                } else {
                    // i18n: a video's status while its picture and sound are joined into one file (ffmpeg); {percent} how far, e.g. "45%"
                    crate::i18n::t("Merging... ({percent})")
                },
                &[("percent", &percent)],
            ),
            (false, None) if verifying => {
                // i18n: a download's status while the finished file is checked against its checksum
                crate::i18n::t("Verifying...").to_owned()
            }
            (false, None) => {
                // i18n: a video's status while its picture and sound are joined into one file (ffmpeg)
                crate::i18n::t("Merging...").to_owned()
            }
        })
    }

    /// Every byte is in (#736): no rate and no time left, as once it is complete.
    pub fn past_last_byte(&self) -> bool {
        self.torrent.is_none() && self.snap.as_ref().is_some_and(every_byte_in)
    }

    pub fn status_text(&self) -> String {
        if let Some(at) = self.at_service() {
            return at;
        }
        if let Some(checking) = self.torrent_checking() {
            return checking;
        }
        if let Some(finishing) = self.finishing(true) {
            return finishing;
        }
        match self.status {
            // i18n: a download's status (state it is in, not a command): finished
            Status::Complete => crate::i18n::t("Complete").into(),
            // i18n: a download's status (state it is in, not a command): it failed
            Status::Error => crate::i18n::t("Error").into(),
            // Where IDM leaves the cell blank (nothing yet, or no size to take a share of), it
            // says what the download is doing.
            // i18n: a download's status (state it is in, not a command): waiting in a queue for its turn
            Status::Queued if self.downloaded == 0 => crate::i18n::t("Waiting").into(),
            _ => match (self.fraction(), self.status) {
                (Some(f), _) => percent(f),
                // i18n: a download's status (state it is in, not a command): stopped by the user
                (_, Status::Stopped) => crate::i18n::t("Stopped").into(),
                (_, Status::Queued) => crate::i18n::t("Waiting").into(),
                // No size to take a share of: how much has come (it looked idle).
                (_, Status::Downloading) if self.downloaded > 0 => size_list(self.downloaded),
                _ => String::new(),
            },
        }
    }

    pub fn time_left(&self) -> String {
        self.time_left_at(self.rate())
    }

    /// The Time left column at a transfer rate of `rate` bytes/s (its live one: `time_left`):
    /// blank unless it is downloading with a size and data coming.
    pub fn time_left_at(&self, rate: f64) -> String {
        match (self.status, self.size) {
            // Every byte in (upstream issue 736): no time left, as once it is complete.
            (Status::Downloading, Some(t)) if rate > 1.0 && !self.past_last_byte() => {
                time((t.saturating_sub(self.downloaded)) as f64 / rate)
            }
            _ => String::new(),
        }
    }
}

/// [`Item::ring_share`]: `service` the debrid service's share while it works, `own` the files'.
fn ring_share(service: Option<Option<f32>>, own: Option<f64>) -> Option<f64> {
    service.map_or(own, |share| share.map(f64::from))
}

/// What a running download shows as downloaded: `now`, its job's; a live stream recording or
/// being saved (`live`, read before `now`) never less than `shown`. Its recording being saved, its
/// run is over and what it recorded no longer counts in its progress (0 until its file is
/// there): what it got stays, for the window and for the download limit, which counts only what
/// is more than before (`Quota::record`) and would count the recording again as it came back.
fn shown_downloaded(live: Option<mdm_tools::video::LiveState>, now: u64, shown: u64) -> u64 {
    if live.is_some() { now.max(shown) } else { now }
}

/// Every byte of a download is in (#736): the last of it is written out (its whole size
/// received and no connection receiving or connecting, as the progress window's "Finishing..."),
/// the file checked, a video's streams joined, or the file named. Nothing comes in any more.
fn every_byte_in(s: &mdm_engine::Snapshot) -> bool {
    use mdm_engine::download::ConnStatus;
    matches!(
        s.state,
        State::Verifying | State::Merging | State::Completing
    ) || (s.state == State::Downloading
        && s.size.is_some_and(|t| t > 0 && s.downloaded >= t)
        && !s
            .connections
            .iter()
            .any(|c| matches!(c.status, ConnStatus::Receiving | ConnStatus::Connecting)))
}

/// The list's Status column while a torrent's files or a finished file are checked (against
/// the torrent's hashes, against a checksum): one short word and how far (#736).
pub fn checking(percent: &str) -> String {
    crate::i18n::fmt(
        // i18n: the list's Status column while a torrent's files or a finished file are checked (against the torrent's hashes or a checksum); {percent} how much is checked, e.g. "42%". One short word: the column is narrow
        crate::i18n::t("Checking {percent}"),
        &[("percent", percent)],
    )
}

/// The list's Status column while a video's picture and sound are joined: one short word and
/// how far (#736).
pub fn merging(percent: &str) -> String {
    crate::i18n::fmt(
        // i18n: the list's Status column while a video's picture and sound are joined into one file (ffmpeg); {percent} how far, e.g. "45%". One short word: the column is narrow
        crate::i18n::t("Merging {percent}"),
        &[("percent", percent)],
    )
}

/// The "Last Try Date" and "Added" columns as stored, e.g. `Oct 28 21:44:12 2026` (the list's
/// format; read back by `stamp_time`).
pub fn now_stamp() -> String {
    stamp(crate::clock::now().naive_local())
}

/// The time `t` as stored.
pub fn stamp(t: chrono::NaiveDateTime) -> String {
    t.format(STAMP).to_string()
}

const STAMP: &str = "%b %d %H:%M:%S %Y";

/// A stored stamp as a time (local), for sorting and for `date_text`.
pub fn stamp_time(stored: &str) -> Option<chrono::NaiveDateTime> {
    chrono::NaiveDateTime::parse_from_str(stored.trim(), STAMP).ok()
}

/// A stored stamp as the list shows it: in the formats chosen in Options → Regional; else IDM's
/// own text in English (on the system's 12- or 24-hour clock), and the user's Windows region
/// format in other languages (its digits and order; month names would be in the region's
/// language).
pub fn date_text(stored: &str) -> String {
    let Some(t) = stamp_time(stored) else {
        return stored.to_owned();
    };
    when_text(t, false)
}

/// A local time as the interface writes dates and times (Options → Regional; else IDM's text,
/// on the system's clock).
/// `seconds`: the download log's whole time, with its seconds and year, as before plan 12c; the
/// list's columns leave both out where they can (`stamp_text`).
pub fn when_text(t: chrono::NaiveDateTime, seconds: bool) -> String {
    let formats = crate::regional::current();
    if formats.custom {
        return crate::i18n::ltr(&crate::regional::short_date_time(t));
    }
    use chrono::Datelike;
    stamp_text(t, formats.clock24, crate::clock::now().year(), seconds)
}

/// The list's text for a time: `Oct 28 21:44` on a 24-hour clock, `Oct 28 9:44 PM` on the
/// system's 12-hour clock (#392); no seconds, and the year only when it isn't `this_year`
/// (`Oct 28 21:44 2026`), so it fits the Added column. With `seconds` (the download log), the
/// whole time as stored: `Oct 28 21:44:12 2026`, `Oct 28 9:44:12 PM 2026`.
fn stamp_text(t: chrono::NaiveDateTime, clock24: bool, this_year: i32, seconds: bool) -> String {
    use chrono::{Datelike, Timelike};
    let time = if seconds {
        crate::regional::time_text(t.hour(), t.minute(), t.second(), clock24)
    } else {
        crate::regional::minutes_text(t.hour(), t.minute(), clock24)
    };
    let day_time = format!("{} {time}", t.format("%b %d"));
    if t.year() == this_year && !seconds {
        day_time
    } else {
        format!("{day_time} {}", t.year())
    }
}

/// `13.38%` (IDM).
pub fn percent(ratio: f64) -> String {
    crate::i18n::percent(ratio, 2)
}

/// `7.05 MB`, `412.20 KB`, `1.97 GB` — IDM shows two decimals.
pub fn size(b: u64) -> String {
    let b = b as f64;
    if b >= 1024.0 * 1024.0 * 1024.0 {
        format!("{:.2} GB", b / (1024.0 * 1024.0 * 1024.0)) // not translated: IDM's text
    } else if b >= 1024.0 * 1024.0 {
        format!("{:.2} MB", b / (1024.0 * 1024.0)) // not translated: IDM's text
    } else if b >= 1024.0 {
        format!("{:.2} KB", b / 1024.0) // not translated: IDM's text
    } else {
        format!("{b} bytes") // not translated: IDM's text
    }
}

/// `11.623 MB/s`, `512.000 KB/s` (IDM's progress dialog uses three decimals).
pub fn rate(bps: f64) -> String {
    if bps >= 1024.0 * 1024.0 {
        format!("{:.3} MB/s", bps / (1024.0 * 1024.0)) // not translated: a unit
    } else {
        format!("{:.3} KB/s", bps / 1024.0) // not translated: a unit
    }
}

/// A speed limit as the user typed it, in whole KB/s: `512 KB/s`, `2048 KB/s` (the Speed
/// Limiter's boxes take KB/s).
pub fn limit_rate(bps: u64) -> String {
    let kb = (bps / 1024).max(1);
    format!("{kb} KB/s") // not translated: as `rate` writes it
}

/// The speed limit that holds a running download back (upstream issue 1191): what its
/// Transfer rate says beside the speed, so a limiter left on is not forgotten.
///
/// It names the limit, not that the download is "limited": the speed measured goes a little
/// above and below a limit it runs at, and a download slower than its limit (a slow server) is
/// under that limit all the same, so comparing the two would flicker or claim too much.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Limit {
    /// At most this many bytes a second for this download: its own limit (its progress
    /// window's Limit, or remembered for the file), else the Speed Limiter's for one
    /// file.
    One(u64),
    /// This many bytes a second for all downloads together (Speed Limiter settings, beyond
    /// IDM), the tighter one for this download.
    All(u64),
}

impl Limit {
    /// The limit that binds a download whose own limit is `one`, while the limit for all
    /// downloads together is `all` (both bytes/s, None: off) and `running` downloads share it
    /// (this one among them). Its own binds unless that many downloads, each at it, would go
    /// over the shared one: then each gets less than its own, and the shared one binds.
    pub fn binding(one: Option<u64>, all: Option<u64>, running: usize) -> Option<Limit> {
        match (one, all) {
            (None, None) => None,
            (Some(one), None) => Some(Limit::One(one)),
            (None, Some(all)) => Some(Limit::All(all)),
            (Some(one), Some(all)) => {
                let together = one.saturating_mul(running.max(1) as u64);
                Some(if together <= all {
                    Limit::One(one)
                } else {
                    Limit::All(all)
                })
            }
        }
    }

    /// Bytes a second.
    pub fn rate(self) -> u64 {
        match self {
            Limit::One(r) | Limit::All(r) => r,
        }
    }

    /// The progress window's Transfer rate with the limit after the speed `shown` (a
    /// [`rate`]): `512.000 KB/s (limit: 512 KB/s)`.
    pub fn after(self, shown: &str) -> String {
        let limit = limit_rate(self.rate());
        let template = match self {
            // i18n: the progress window's Transfer rate row while a speed limit applies: {rate} is the download's speed now ("512.000 KB/s"), {limit} the most this download may take ("512 KB/s"). The row is narrow: keep it short
            Limit::One(_) => crate::i18n::t("{rate} (limit: {limit})"),
            // i18n: the progress window's Transfer rate row while the limit for all downloads together applies: {rate} is this download's speed now ("512.000 KB/s"), {limit} the most all downloads together may take ("1024 KB/s"). The row is narrow: keep it short
            Limit::All(_) => crate::i18n::t("{rate} (limit for all downloads: {limit})"),
        };
        crate::i18n::fmt(template, &[("rate", shown), ("limit", &limit)])
    }

    /// The tip of a download's Transfer rate cell in the list (the column is too narrow for
    /// the limit beside the speed).
    pub fn tip(self) -> String {
        let limit = limit_rate(self.rate());
        let template = match self {
            // i18n: tip of a download's Transfer rate in the list: {limit} is the most this download may take ("512 KB/s"), set with the Speed Limiter
            Limit::One(_) => crate::i18n::t("Speed Limiter: at most {limit} for this download"),
            // i18n: tip of a download's Transfer rate in the list: {limit} is the most all downloads together may take ("1024 KB/s"), set in the Speed Limiter's settings
            Limit::All(_) => crate::i18n::t("Speed Limiter: {limit} for all downloads together"),
        };
        crate::i18n::fmt(template, &[("limit", &limit)])
    }
}

/// The status strip's and the tray tip's word that the Speed Limiter is on (upstream issue
/// 1191), whatever runs: the limit for one download (`one`, Downloads → Speed Limiter → Turn
/// on) and the limit for all downloads together (`all`, while it applies), bytes/s. None while
/// both are off.
pub fn limiter_hint(one: Option<u64>, all: Option<u64>) -> Option<String> {
    let t = crate::i18n::t;
    Some(match (one, all) {
        (None, None) => return None,
        (Some(one), None) => crate::i18n::fmt(
            // i18n: the status bar and the tray icon's tip while Downloads → Speed Limiter is turned on: {limit} is the most each download may take ("512 KB/s")
            t("Speed Limiter: {limit} per download"),
            &[("limit", &limit_rate(one))],
        ),
        (None, Some(all)) => crate::i18n::fmt(
            // i18n: the status bar and the tray icon's tip while the Speed Limiter's limit for all downloads together is on: {limit} is the most they may take together ("1024 KB/s")
            t("Speed Limiter: {limit} for all downloads"),
            &[("limit", &limit_rate(all))],
        ),
        (Some(one), Some(all)) => crate::i18n::fmt(
            // i18n: the status bar and the tray icon's tip while both Speed Limiter limits are on: {one} is the most each download may take ("512 KB/s"), {all} the most all of them together may take ("1024 KB/s")
            t("Speed Limiter: {one} per download, {all} for all"),
            &[("one", &limit_rate(one)), ("all", &limit_rate(all))],
        ),
    })
}

/// The list's Size column: as [`size`], one space before the unit (`200.00 MB`).
pub fn size_list(b: u64) -> String {
    size(b)
}

/// `14 sec`, `1 min 22 sec`, `2 hour(s) 5 min`.
pub fn time(secs: f64) -> String {
    let s = secs.round() as u64;
    match s {
        0..60 => format!("{s} sec"), // not translated: IDM's text
        60..3600 => format!("{} min {} sec", s / 60, s % 60), // not translated: IDM's text
        _ => format!("{} hour(s) {} min", s / 3600, (s % 3600) / 60), // not translated: IDM's text
    }
}

#[cfg(test)]
mod size_tests {
    use super::*;

    #[test]
    fn a_finished_download_is_as_long_as_what_came_down() {
        // The browser announced 178 MB; the server sent a 15 KB page and no size.
        assert_eq!(
            size_after(State::Done, None, 14473, Some(186662440)),
            Some(14473)
        );
        assert_eq!(
            size_after(State::Downloading, None, 14473, Some(186662440)),
            Some(186662440)
        );
        assert_eq!(size_after(State::Done, Some(100), 100, None), Some(100));
    }
}

#[cfg(test)]
mod tests {
    /// #1262: a failure's reason goes to the log without the queries of the addresses in it.
    #[test]
    fn a_failure_is_logged_without_tokens() {
        assert_eq!(
            super::without_queries(
                "error sending request for url (https://cdn.example/v/1.m3u8?vid=9&dt=abc): 414"
            ),
            "error sending request for url (https://cdn.example/v/1.m3u8?…): 414"
        );
        assert_eq!(
            super::without_queries("http://a.example/x#frag and https://b.example/y"),
            "http://a.example/x?… and https://b.example/y"
        );
        assert_eq!(
            super::without_queries("HTTP Error 414: URI Too Long"),
            "HTTP Error 414: URI Too Long"
        );
    }

    use super::*;

    /// A debrid torrent's own folder may go whole to the Recycle Bin; its download folder
    /// itself, or a place outside it, never; nor anything not a debrid torrent.
    #[test]
    fn only_a_folder_grabbit_made_is_its_own() {
        let url = Url::parse("https://example.org/t.torrent").unwrap();
        let mut it = Item::new(1, url, PathBuf::from("/d/Torrents/Show"), Category::General);
        assert!(!it.owns_folder(), "not a debrid torrent");
        it.remote = Some(RemoteSpec {
            folder: PathBuf::from("/d/Torrents"),
            ..Default::default()
        });
        assert!(it.owns_folder());
        it.dest = PathBuf::from("/d/Torrents");
        assert!(!it.owns_folder(), "the download folder itself");
        it.dest = PathBuf::from("/elsewhere/Show");
        assert!(!it.owns_folder(), "outside it");
    }

    /// Joining a video's streams failed: why, and that what was downloaded stays for Resume,
    /// by name; without anything kept, only why (upstream `6196f9ad`).
    #[test]
    fn a_failed_merge_says_what_stays() {
        let url = Url::parse("https://example.org/a.mp4").unwrap();
        let mut p = mdm_tools::video::Progress {
            state: mdm_tools::video::State::Failed("Postprocessing: Conversion failed!".into()),
            merge_failed: Some(vec![
                PathBuf::from("/v/Talk.f640.mp4"),
                PathBuf::from("/v/Talk.faud-English.mp4"),
            ]),
            ..Default::default()
        };
        let e = super::tool_snapshot(p.clone(), &url).error.unwrap();
        assert!(e.contains("Conversion failed!"), "{e}");
        assert!(e.contains("Resume"), "{e}");
        assert!(
            e.contains("Talk.f640.mp4") && e.contains("Talk.faud-English.mp4"),
            "{e}"
        );
        p.merge_failed = Some(Vec::new());
        let e = super::tool_snapshot(p.clone(), &url).error.unwrap();
        assert!(
            e.contains("Conversion failed!") && !e.contains("Resume"),
            "{e}"
        );
        // Any other failure: yt-dlp's words as they are.
        p.merge_failed = None;
        let e = super::tool_snapshot(p, &url).error.unwrap();
        assert_eq!(e, "Postprocessing: Conversion failed!");
    }

    fn video_item(size: Option<u64>, downloaded: u64, status: Status) -> Item {
        let url = Url::parse("https://example.org/a.mp4").unwrap();
        let mut it = Item::new(1, url, PathBuf::from("a.mp4"), Category::Video);
        it.size = size;
        it.downloaded = downloaded;
        it.status = status;
        it.video = Some(VideoSpec {
            selector: "18".into(),
            subs: Default::default(),
            parts: Vec::new(),
        });
        it
    }

    /// #736: after the last byte the Status column says what is happening and how far.
    #[test]
    fn verifying_and_merging_say_how_far() {
        let m = 1 << 20;
        let mut it = video_item(Some(100 * m), 100 * m, Status::Downloading);
        let url = Url::parse("https://example.org/a.mp4").unwrap();
        let mut p = mdm_tools::video::Progress {
            total: Some(100 * m),
            downloaded: 100 * m,
            merging: Some(Some(0.45)),
            ..Default::default()
        };
        it.snap = Some(super::tool_snapshot(p.clone(), &url));
        // A short word and how far in the list; the progress window says it whole.
        assert_eq!(it.status_text(), "Merging 45%");
        assert_eq!(it.finishing(false).as_deref(), Some("Merging... (45%)"));
        assert!(it.past_last_byte());
        p.merging = Some(None);
        it.snap = Some(super::tool_snapshot(p.clone(), &url));
        assert_eq!(it.status_text(), "Merging ...");
        assert_eq!(it.finishing(false).as_deref(), Some("Merging..."));
        let mut s = super::tool_snapshot(p.clone(), &url);
        s.state = State::Verifying;
        s.finishing = Some(0.5);
        it.snap = Some(s);
        assert_eq!(it.status_text(), "Checking 50%");
        assert_eq!(it.finishing(false).as_deref(), Some("Verifying... (50%)"));
        assert!(it.past_last_byte());
        // Still coming in (yt-dlp's own connection receiving): a rate and a time left as before.
        p.merging = None;
        p.speed = 1000.0;
        it.snap = Some(super::tool_snapshot(p.clone(), &url));
        assert!(!it.past_last_byte());
        assert_eq!(it.finishing(true), None);
        // Every byte in, the engine's connections done, before the merge: nothing comes in.
        p.speed = 0.0;
        p.engine = Some(Default::default());
        it.snap = Some(super::tool_snapshot(p.clone(), &url));
        assert!(it.past_last_byte());
        // Short of the whole size: still coming.
        p.downloaded = 99 * m;
        it.snap = Some(super::tool_snapshot(p, &url));
        assert!(!it.past_last_byte());
    }

    /// The ring takes the debrid service's share while it works, none when it gives no percent.
    #[test]
    fn a_ring_closes_with_the_services_share() {
        assert_eq!(ring_share(Some(Some(0.5)), None), Some(0.5));
        assert_eq!(ring_share(Some(None), Some(0.2)), None, "it doesn't say");
        assert_eq!(ring_share(None, Some(0.2)), Some(0.2), "its files come");
    }

    /// Without a size there's no share to show: no 0 % (from #384).
    #[test]
    fn no_size_no_percentage() {
        let it = video_item(None, 5_000_000, Status::Downloading);
        assert_eq!(it.fraction(), None);
        assert_eq!(video_item(Some(0), 5, Status::Downloading).fraction(), None);
    }

    /// A video with all its bytes in may still be merging: 99.9 % until the file is finished,
    /// with the real sizes beside it.
    #[test]
    fn a_video_reads_100_only_when_finished() {
        let m = 1 << 20;
        let running = video_item(Some(100 * m), 100 * m, Status::Downloading);
        assert_eq!(running.fraction(), Some(0.999));
        let done = video_item(Some(100 * m), 100 * m, Status::Complete);
        assert_eq!(done.fraction(), Some(1.0));
        let mut file = video_item(Some(100), 100, Status::Downloading);
        file.video = None;
        assert_eq!(file.fraction(), Some(1.0));
    }

    #[test]
    fn a_folder_saved_as_shown_is_under_home() {
        let home = dirs::home_dir().unwrap();
        let dirs = vec![("Video".to_owned(), "Downloads/Video".to_owned())];
        let got = category_folder(Category::Video, Path::new("x"), &dirs);
        assert_eq!(got, home.join("Downloads/Video"));
        assert!(got.is_absolute());
        let whole = home.join("Elsewhere").display().to_string();
        let dirs = vec![("Video".to_owned(), whole.clone())];
        assert_eq!(
            category_folder(Category::Video, Path::new("x"), &dirs),
            PathBuf::from(whole)
        );
    }

    #[test]
    fn categories() {
        assert_eq!(Category::of("a.ZIP"), Category::Compressed);
        assert_eq!(Category::of("movie.part.r01"), Category::Compressed);
        assert_eq!(Category::of("setup.exe"), Category::Programs);
        assert_eq!(Category::of("song.mp3"), Category::Music);
        assert_eq!(Category::of("README"), Category::General);
        assert_eq!(Category::of("x.unknown"), Category::General);
    }

    #[test]
    fn formatting() {
        assert_eq!(size(7_392_461), "7.05 MB");
        assert_eq!(size(500), "500 bytes");
        assert_eq!(time(14.2), "14 sec");
        assert_eq!(time(82.0), "1 min 22 sec");
        assert_eq!(time(7500.0), "2 hour(s) 5 min");
        assert_eq!(rate(12_187_628.0), "11.623 MB/s");
        assert_eq!(size_list(7_392_461), "7.05 MB");
    }
}

#[cfg(test)]
mod stamp_tests {
    #[test]
    fn stamps_read_back_and_sort_by_time() {
        let apr = super::stamp_time("Apr 02 08:00:00 2027").unwrap();
        let oct = super::stamp_time("Oct 28 21:44:12 2026").unwrap();
        assert!(oct < apr, "October 2026 comes before April 2027");
        assert!(super::stamp_time("not a date").is_none());
    }

    #[test]
    fn english_stamps_follow_the_clock() {
        let at = |s| super::stamp_time(s).unwrap();
        // 24-hour: as stored without the seconds; the year only when it isn't this year.
        assert_eq!(
            super::stamp_text(at("Oct 28 21:44:12 2026"), true, 2027, false),
            "Oct 28 21:44 2026"
        );
        assert_eq!(
            super::stamp_text(at("Jan 01 00:05:09 2027"), true, 2027, false),
            "Jan 01 00:05"
        );
        // 12-hour (#392): midnight and noon are 12.
        assert_eq!(
            super::stamp_text(at("Oct 28 21:44:12 2026"), false, 2026, false),
            "Oct 28 9:44 PM"
        );
        assert_eq!(
            super::stamp_text(at("Jan 01 00:05:09 2027"), false, 2026, false),
            "Jan 01 12:05 AM 2027"
        );
        assert_eq!(
            super::stamp_text(at("Jun 15 12:00:00 2027"), false, 2027, false),
            "Jun 15 12:00 PM"
        );
        // The download log keeps the whole time, its seconds and year: as stored on a 24-hour
        // clock, this year too.
        for s in ["Oct 28 21:44:12 2026", "Jan 01 00:05:09 2027"] {
            assert_eq!(super::stamp_text(at(s), true, 2027, true), s);
        }
        assert_eq!(
            super::stamp_text(at("Oct 28 21:44:12 2026"), false, 2026, true),
            "Oct 28 9:44:12 PM 2026"
        );
    }
}

/// An address as typed: `www.example.com/a.zip` (no scheme, as browsers take it) is read as
/// https; anything else as written.
pub fn parse_address(typed: &str) -> Result<url::Url, url::ParseError> {
    let typed = typed.trim();
    match url::Url::parse(typed) {
        Err(url::ParseError::RelativeUrlWithoutBase)
            if !typed.contains(char::is_whitespace)
                && typed
                    .split('/')
                    .next()
                    .is_some_and(|host| host.contains('.')) =>
        {
            url::Url::parse(&format!("https://{typed}"))
        }
        other => other,
    }
}

#[cfg(test)]
mod address_tests {
    #[test]
    fn an_address_without_its_scheme_is_https() {
        let u = super::parse_address(" www.example.com/a.zip ").unwrap();
        assert_eq!(u.as_str(), "https://www.example.com/a.zip");
        assert_eq!(super::parse_address("ftp://h/f").unwrap().scheme(), "ftp");
        assert!(super::parse_address("not an address").is_err());
    }
}

/// A finished download whose file was moved or deleted (#342). Not when its folder is gone too:
/// that is more likely a drive that is unplugged, and the file may come back.
pub fn finished_file_gone(status: Status, dest: &std::path::Path) -> bool {
    status == Status::Complete && !dest.exists() && dest.parent().is_some_and(|d| d.is_dir())
}

#[cfg(test)]
mod finished_file_gone_tests {
    use super::*;

    #[test]
    fn only_a_finished_file_gone_from_a_folder_that_is_there() {
        let dir = std::env::temp_dir().join(format!("mdm-342-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let there = dir.join("there.bin");
        std::fs::write(&there, b"x").unwrap();
        assert!(!finished_file_gone(Status::Complete, &there));
        assert!(finished_file_gone(Status::Complete, &dir.join("gone.bin")));
        // Not finished: its file isn't expected yet.
        assert!(!finished_file_gone(Status::Queued, &dir.join("gone.bin")));
        // Its folder is gone too: maybe a drive that is unplugged.
        assert!(!finished_file_gone(
            Status::Complete,
            &dir.join("no").join("gone.bin")
        ));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

#[cfg(test)]
mod helper_connection_tests {
    use super::*;
    use mdm_engine::download::ConnStatus;

    /// #793: a video yt-dlp downloads shows its one connection while it runs, not an empty
    /// list; none once it is done.
    #[test]
    fn a_running_video_shows_its_one_connection() {
        let page: Url = "https://www.example.com/watch?v=abc".parse().unwrap();
        let mut p = mdm_tools::video::Progress {
            state: mdm_tools::video::State::Running,
            downloaded: 0,
            total: None,
            speed: 0.0,
            events: Vec::new(),
            side_files: Vec::new(),
            sub_problems: Vec::new(),
            engine: None,
            helper: None,
            merging: None,
            merge_failed: None,
            recorded: 0,
            recording: false,
        };
        // Looking the page up: connecting.
        let s = tool_snapshot(p.clone(), &page);
        assert_eq!(s.connections.len(), 1);
        assert!(matches!(s.connections[0].status, ConnStatus::Connecting));

        p.downloaded = 5_000;
        p.speed = 1_000.0;
        let s = tool_snapshot(p.clone(), &page);
        assert_eq!(s.connections.len(), 1);
        assert_eq!(
            (
                s.connections[0].id,
                s.connections[0].downloaded,
                s.connections[0].speed
            ),
            (0, 5_000, 1_000)
        );
        assert!(matches!(s.connections[0].status, ConnStatus::Receiving));

        // Done: no connection left.
        p.state = mdm_tools::video::State::Done("Clip.mp4".into());
        assert!(tool_snapshot(p, &page).connections.is_empty());
    }

    fn live_progress() -> mdm_tools::video::Progress {
        mdm_tools::video::Progress {
            helper: Some(mdm_tools::streams::Helper::Live),
            ..Default::default()
        }
    }

    /// A live stream yt-dlp records says no progress: what it has recorded is what's downloaded
    /// (Downloaded, and the rate from its growth); a progress of its own counts when larger.
    #[test]
    fn a_recording_counts_as_downloaded() {
        let page: Url = "https://www.example.com/live".parse().unwrap();
        let mut p = live_progress();
        p.recorded = 3 << 20;
        let s = tool_snapshot(p.clone(), &page);
        assert_eq!(s.downloaded, 3 << 20);
        assert_eq!(s.connections[0].downloaded, 3 << 20);
        assert!(matches!(s.connections[0].status, ConnStatus::Receiving));
        p.downloaded = 4 << 20;
        assert_eq!(tool_snapshot(p.clone(), &page).downloaded, 4 << 20);
        p.recorded = 0;
        p.downloaded = 0;
        assert_eq!(tool_snapshot(p, &page).downloaded, 0);
    }

    /// A live stream whose recorder has opened its file is receiving, though nothing is written
    /// yet (the file stays 0 bytes until its first block): not "Connecting". Before that, it is
    /// connecting.
    #[test]
    fn a_recorder_that_opened_its_file_is_receiving() {
        let page: Url = "https://www.example.com/live".parse().unwrap();
        let mut p = live_progress();
        let s = tool_snapshot(p.clone(), &page);
        assert!(matches!(s.connections[0].status, ConnStatus::Connecting));
        p.recording = true;
        let s = tool_snapshot(p, &page);
        assert_eq!((s.downloaded, s.connections[0].downloaded), (0, 0));
        assert!(matches!(s.connections[0].status, ConnStatus::Receiving));
    }

    /// A live stream recorded, stopped and saved: what it shows as downloaded never drops while
    /// it is saved (its run over, its progress 0), and the download limit counts the recording
    /// once, not again as its file comes. A live stream started anew shows its new recording.
    #[test]
    fn a_saved_recording_is_counted_once() {
        use mdm_tools::video::LiveState::{Recording, Saving};
        const M: u64 = 1 << 20;
        // (live_state read before the snapshot, the snapshot's downloaded)
        let looks = [
            // Started: nothing recorded yet.
            (None, 0),
            (Some(Recording), 4 * M),
            (Some(Recording), 10 * M),
            // Stop and save: read as recording, its run over in the snapshot.
            (Some(Recording), 0),
            (Some(Saving), 0),
            // Saved as the snapshot was taken: its file's size.
            (Some(Saving), 10 * M - 1000),
            (None, 10 * M - 1000),
        ];
        let start = std::time::Instant::now();
        let mut quota = crate::quota::Quota::default();
        let mut shown = 0;
        for (n, (live, now)) in looks.into_iter().enumerate() {
            let before = shown;
            shown = shown_downloaded(live, now, shown);
            if live.is_some() {
                assert!(shown >= before, "look {n}: {shown} < {before}");
            }
            quota.record(start, std::iter::once((7, shown)));
        }
        assert_eq!(shown, 10 * M - 1000);
        assert_eq!(
            quota.used(start, std::time::Duration::from_secs(3600)),
            10 * M
        );
        // Not a live stream, or one not recording (yet, again): its job's own figure.
        assert_eq!(shown_downloaded(None, 0, 10 * M), 0);
    }
}

/// Which speed limit a download's Transfer rate names, and how (upstream issue 1191).
#[cfg(test)]
mod limit_tests {
    use super::{Limit, limit_rate, limiter_hint};

    const KB: u64 = 1024;

    #[test]
    fn its_own_limit_binds_until_the_shared_one_is_tighter() {
        assert_eq!(Limit::binding(None, None, 1), None);
        assert_eq!(
            Limit::binding(Some(10 * KB), None, 3),
            Some(Limit::One(10 * KB))
        );
        assert_eq!(
            Limit::binding(None, Some(500 * KB), 3),
            Some(Limit::All(500 * KB))
        );
        // One download at 10 KB/s under 500 KB/s for all: its own limit holds it.
        assert_eq!(
            Limit::binding(Some(10 * KB), Some(500 * KB), 1),
            Some(Limit::One(10 * KB))
        );
        // 50 of them at 10 KB/s fill 500 KB/s exactly: still their own.
        assert_eq!(
            Limit::binding(Some(10 * KB), Some(500 * KB), 50),
            Some(Limit::One(10 * KB))
        );
        // 51 would take more than 500 KB/s together: the shared limit holds them.
        assert_eq!(
            Limit::binding(Some(10 * KB), Some(500 * KB), 51),
            Some(Limit::All(500 * KB))
        );
        // Its own above the shared one: the shared one, even alone.
        assert_eq!(
            Limit::binding(Some(800 * KB), Some(500 * KB), 1),
            Some(Limit::All(500 * KB))
        );
        // No count (asked before it runs) counts it alone; no overflow at the top.
        assert_eq!(
            Limit::binding(Some(10 * KB), Some(500 * KB), 0),
            Some(Limit::One(10 * KB))
        );
        assert_eq!(
            Limit::binding(Some(u64::MAX), Some(500 * KB), 2),
            Some(Limit::All(500 * KB))
        );
    }

    #[test]
    fn limits_read_as_typed() {
        assert_eq!(limit_rate(512 * KB), "512 KB/s");
        assert_eq!(limit_rate(2048 * KB), "2048 KB/s");
        // Below a kilobyte (a share of the limit for all): never "0 KB/s".
        assert_eq!(limit_rate(100), "1 KB/s");
    }

    #[test]
    fn transfer_rate_tip_and_hint() {
        assert_eq!(
            Limit::One(512 * KB).after("511.998 KB/s"),
            "511.998 KB/s (limit: 512 KB/s)"
        );
        assert_eq!(
            Limit::All(1024 * KB).after("340.112 KB/s"),
            "340.112 KB/s (limit for all downloads: 1024 KB/s)"
        );
        assert_eq!(
            Limit::One(10 * KB).tip(),
            "Speed Limiter: at most 10 KB/s for this download"
        );
        assert_eq!(
            Limit::All(500 * KB).tip(),
            "Speed Limiter: 500 KB/s for all downloads together"
        );
        assert_eq!(limiter_hint(None, None), None);
        assert_eq!(
            limiter_hint(Some(10 * KB), None).as_deref(),
            Some("Speed Limiter: 10 KB/s per download")
        );
        assert_eq!(
            limiter_hint(None, Some(500 * KB)).as_deref(),
            Some("Speed Limiter: 500 KB/s for all downloads")
        );
        assert_eq!(
            limiter_hint(Some(10 * KB), Some(500 * KB)).as_deref(),
            Some("Speed Limiter: 10 KB/s per download, 500 KB/s for all")
        );
    }
}
