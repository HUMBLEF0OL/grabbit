# Architecture

How Grabbit's pieces fit together.

## Crates

| Path | Crate | Role |
|---|---|---|
| `crates/engine` | `grabbit-engine` | Downloads one file over HTTP(S) or FTP(S): probe, segment planner, connection workers, resume state, per-host limits, speed limiter, checksums, proxy scripts |
| `crates/app` | `grabbit-app` | The desktop app (`grabbit.exe`, egui): list, categories, queues, scheduler, dialogs, tray, settings |
| `crates/cli` | `grabbit-cli` | Headless downloads with progress (`get`, `resume`), videos, torrents and the automation API's commands: a library the app's program runs (`grabbit --cli …`), and `grabbit-cli`, a small launcher that starts it with the same arguments, terminal and exit code |
| `crates/mcp` | `grabbit-mcp` | The MCP server (`grabbit-mcp`): AI assistants list, add and control the running app's downloads through the automation API |
| `crates/remote` | `grabbit-remote` | The remote control (#141): the HTTPS server a paired phone or computer on the local network uses (its page, pairing codes, device tokens, the self-signed certificate); every request becomes an automation API command the app answers |
| `crates/nmhost` | `grabbit-nmhost` | The browser's native messaging host: takes captured downloads from the extension and hands them to the app |
| `crates/ipc` | `grabbit-ipc` | The single-instance channel (a token-protected local socket), the data folder, and the capture rules shared by the app and the host |
| `crates/debrid` | `grabbit-debrid` | Debrid accounts (#44): the services' official APIs (Real-Debrid, AllDebrid, Premiumize) turn a file host's link into a direct one the engine downloads |
| `crates/extract` | `grabbit-extract` | Archive extraction (#37): zip, tar, gz and xz in process; 7z and RAR through an installed 7-Zip, run as its own program |
| `crates/geo` | `grabbit-geo` | Where a download's server is (#140): an IP-to-country range table built from DB-IP's Lite data (`tools/geo/build.py`), looked up on this computer only, and the countries' flags |
| `crates/tools` | `grabbit-tools` | Video pages through yt-dlp and ffmpeg, image galleries through gallery-dl (run as separate programs); while a network adapter is chosen, their connections go through a proxy of Grabbit's on 127.0.0.1 that binds them to it (`relay.rs`); each runs in a folder it can write, also its TEMP (`workdir.rs`) |
| `crates/crash` | `grabbit-crash` | Crash and freeze reports: the monitor process, out-of-process minidumps, symbolicated stacks, the report's text and the release logs ([crash-reports.md](crash-reports.md)) |
| `crates/torrent` | `grabbit-torrent` | BitTorrent and magnet links through librqbit |
| `crates/labserver` | `grabbit-labserver` | An HTTP Range server with a request log and fault injection, and an FTP/FTPS server with its own faults, for tests and benchmarks |
| `extension/` | — | The Chromium (MV3) and Firefox extension |
| `docs/` | — | The user guide and tutorials, this file, the benchmark data; the website makes the guide its help pages, which Help opens |
| `website/` | — | humblef0ol.github.io/grabbit's own pages (home, download, features, themes, FAQ); `tools/website/build.py` adds the help from `docs/` and the news from the CHANGELOG, in English, and GitHub Pages publishes it |

Dependencies point inward: `app`, `cli`, `mcp`, `nmhost` and `remote` use `engine` and `ipc`; the engine knows
nothing of the UI. The app sees the engine only through its events (progress, segment table
snapshots, finished, failed).

## Engine

```
Download
 ├─ probe()              size, resumable?, validators (ETag / Last-Modified), file name
 ├─ Planner (pure)       segment table: when a connection is free, the largest remaining
 │                       part is split in half (planner.rs, tested by random simulation)
 ├─ Worker × N           one HTTP/1.1 connection each, reused across segments; slow ones
 │                       are dropped and their part re-split
 │    └─ writes at its offset into <name>.mdm.part (created sparse)
 ├─ HostLimits           learns how many connections each server accepts
 ├─ Limiter (shared)     per-download and global token buckets
 ├─ State                segment table saved atomically (craft-atomic) for crash-safe resume
 └─ events → channel     Progress, Done, Failed
```

When every segment is done, the part file is checked against the expected size and renamed into
place; the file's date can follow the server's.

A download's first request (`get`) follows redirects and the pages that lead on to a file by
themselves (a waiting page's refresh). Sites whose links aren't the file's address have a module
in `sites/` (Google Drive: `sites/gdrive.rs`): it turns the link into the file's address, reads
the site's own pages (a confirmation form, an error page) and names its refusals
(`Error::Refused`), with pure functions tested without a network. The lab server plays such a
site on its real host names for the end-to-end tests (`labserver/src/drive.rs`).

FTP and FTPS (`ftp.rs`) go through the same planner, workers and state: a segment is `REST` +
`RETR` on a control session instead of a ranged `GET`, `SIZE` and `MDTM` stand in for the
headers, and sessions are pooled per download and reused between segments.

## App

One egui window painted to fixed pixel coordinates, plus one immediate viewport per dialog.
Options is not a dialog: `settingspage.rs` draws its pages in the main window, in the panes'
place, and the small dialogs its pages open are viewports over it. The Scheduler, Speed Limiter
settings, Torrent settings and the browser extension are sections of it: `scheduler.rs`,
`dialogs.rs`, `torrentdlg.rs` and `extension.rs` draw their layouts there through
`dialogs::inline`, their drafts saved by the page's Save (the extension's offer at a start stays
a window).
`app.rs` holds the state (downloads, queues, settings, the list's selection) and turns menu,
toolbar, key and IPC commands into actions. Each dialog is its own module and returns an
`Outcome` (open, closed, done with a value). Grabbit is Windows only. Windows calls are confined to `win32.rs`
(starting with the session, the browsers' host, sounds, show in folder, the crash handler); every
other file is safe, portable Rust. Fonts come from Windows' Fonts folder (`theme.rs`). Latin,
Greek and Cyrillic text is drawn by DirectWrite in GDI-classic mode (`win32.rs`, through egui's
glyph rasterizer hook), so each letter's hinted shape and whole-pixel width come together; other
scripts are shaped and drawn by egui.

### Themes

Every colour and size a control is drawn with comes from the active theme (#45). A theme is a
light and a dark palette, metrics, control styles and an icon style (`palette.rs`):

- **Palette roles.** `palette.rs` declares each role with a stable key (`"button.hot"`,
  `"list.row"`, `"caption"`…), a description and the base's light and dark values
  (`palette::BASE`, which Graphite's file builds on). The shared painters (`winui.rs`, `chrome.rs`,
  `list.rs`, `scrollbar.rs`) read them through `theme::colors()` and `theme::metrics()` and decide
  each control's states from them; no painting code holds a colour of its own.
- **Derived palettes.** `derive.rs` makes a whole palette from a few seeds (background, surface,
  text, accent…), mixing every other role in OKLab and keeping WCAG contrast (4.5:1 for text, 3:1
  for edges); a theme file's `contrast = "high"` strengthens every edge on top.
- **Control styles.** `palette::Controls` names each control's shape (text boxes, check boxes,
  buttons, progress bars, scroll bars, the focus mark, the title bar); a theme picks its own
  (Graphite: Windows 11's controls with a focus ring), and Grabbit draws the title bar itself (the
  `caption.*` roles) unless it is `system`.
- **Theme files.** `themefile.rs` reads TOML or JSON from the data folder's `themes` (one file,
  or `<id>/theme.toml` with icons beside it). A file names only what it changes; the rest comes
  from the theme it `inherits` (`graphite`, the only built-in and the default, or another file),
  down a chain in which a cycle is refused. Unknown keys are warnings, not errors. Graphite is
  such a file too, carried in the program (`crates/app/assets/themes/graphite.toml`).
- **Icon sets.** `themeicons.rs` draws a theme's icons (named by what they're for: `tb-add-url`,
  `cat-music`…, SVG or PNG at 16, 24, 32 and 48 px, `-symbolic` ones inked in the text colour);
  a need the set lacks takes Graphite's icon.

Where a window puts its controls stays its layout. So do the icons
before file names (`fileicons.rs`): the Windows shell's system image lists. Each type is looked up once per pixel size, on a background thread. Tango's
icons (bundled) stand in until the system's icon is ready, and wherever the system has none.

### Drawing

The windows are drawn with OpenGL (eframe's glow) or with the system's own graphics API through
eframe's wgpu, with that one backend only: Direct3D 12 (the default). View → Draw with picks one,
from the next start (`crates/app/src/renderer.rs`): when the chosen one can't start, the other one is
tried, so the windows always open. A watched start with the system's API leaves a marker until
its first frame is drawn: a start that ends before it (a crash inside the driver), one whose
first frame doesn't come within 10 seconds (Grabbit then starts again with OpenGL), a graphics
card lost twice in 10 minutes, or a window that froze inside the driver (the crash report's window
reads that from the freeze's stack) is remembered with its reason, its date, the adapter and the
computer's graphics drivers then, which the menu shows. It is tried again after a driver update
or another card, after a wait that depends on the reason (a week for a late first frame, twice as
long after each try that fails again), at the next start for a late first frame just after
login, or when chosen again.

View → Interface size (`scale.rs`, #262) is egui's zoom factor over the display's own scale:
every window is laid out in points, so it opens that much larger; one larger than the screen
scrolls.

### Data

The download list and settings are saved atomically to the data folder (`downloads.json`):
`%APPDATA%\grabbit\`, a `data` folder beside a portable
copy, or `GRABBIT_DATA_DIR` (`mdm_ipc::data_dir`). The browser host reads the same file for the
capture rules, so a change in Options applies to the next captured download.

Sign-in secrets (debrid accounts, Site logins' and the proxy's passwords) live in Windows
Credential Manager (`secrets.rs`, `win32.rs`, #44). The settings keep a `keychain:<service>/<scope>/<key>`
reference in their place, written only once Credential Manager has confirmed the secret; without
it the secret stays in the settings as
before.

A download's server location (#140) is the country of the address it connected to, looked up in
`grabbit-geo`'s table on this computer (`countries.rs` names it); the
release job builds the table again from the month's data (`tools/geo/build.py --release`).

## Browser integration

```
page ──► extension ──native messaging──► grabbit-nmhost ──ipc──► app
```

The extension asks the host which file types to take, checks each download against them, and
cancels the browser's download only after the app has accepted it; otherwise the browser keeps
it, and the extension says why.

The host serves only Grabbit's own extension. Its IDs are in one place, `mdm_ipc::extension`
(`crates/ipc/src/extension.rs`): the unpacked copy's (`UNPACKED_ID`, from the manifest's public
key), the Chrome Web Store's (`STORE_ID`, signed with the store's own key: `pack.ps1` leaves the
manifest's key out of the store's copy) and the Firefox add-on's (`FIREFOX_ID`). Grabbit has no
store listing yet: `STORE_ID`, like the Edge and Opera stores' IDs, is a placeholder, never served
or named, until it is listed (1.0.0 named the original project's listing there, whose extension
never reached Grabbit's host). The host writes each browser's manifest with those IDs, and the
app's extension window opens the tutorial that loads the copy in Grabbit's folder, at each
browser's section (the store's page first, once there is one).

## Remote control

```
phone ──HTTPS (paired token)──► grabbit-remote ──ipc::Sink──► app (answer, remote_add)
```

`--headless` (`headless.rs`, #157) runs the same `App` without eframe: a loop calls its
`tick` (what `logic` runs at every frame) on a bare `egui::Context`, woken by the command
channel, and never its `ui`; commands are added as the remote control adds them (no window).
[server.md](server.md) runs it on a computer that stays on.

The server runs on the app's Tokio runtime, one listener per local network address. Each request
is checked (`Host`, `Origin`, token), turned into an `mdm_ipc::Command` marked `remote` (a field
no request line can set) and handed to the app through the same channel as the command line's;
the app answers it on its next frame, as it answers the automation API. Its page is built in
(`crates/remote/web`) and its texts come from the app (`remote.rs`).

## Texts

Grabbit is English only. Every text the UI shows still goes through `crate::i18n` (`t`, `tc`, `tn`,
`fmt`), which returns the English text; craft-i18n is kept for what isn't translation: filling
`{placeholders}`, English plurals, the bidi isolates around data (`ltr`, `isolate`, so a file
name in Arabic can't reorder a sentence) and numbers written the system region's way. The
translations, the language picker and their tools are on the `archive/multiplatform-i18n`
branch.

## Pictures

The help pages' pictures (`docs/images/help/`) come from one list, `tools/shots/shots.toml`:
`tools/shots/make.py` opens each window through Grabbit's own `/show <window>` command line in a test
instance off the screen, crops and annotates it from the window's accessibility tree, and writes
lossless WebP; `make.py check` (CI) keeps the list, the pages and the files in step. The
published ones are taken on the maintainer's computer with these tools (`docs-shots.yml` can
also take them on GitHub's Windows runner).

## Contributors

`tools/contributors.py` reads who opened pull requests and issues, and who commented, from
GitHub's public API (the maintainer, Claude and bots left out) for every place that thanks them:
the website's home page, `/contributors.html` and each release on the News page (`build.py`, on
every build), each release's notes only if one is ever published by `release.yml` run on a tag
(a release published with `tools/installer/publish.ps1`, the usual way, has its CHANGELOG
section only) and the README (`python tools/contributors.py readme` at each release's preparation: its round
photos are committed in `art/contributors/`, since GitHub can't round a picture in a README).

## Tests and benchmarks

`cargo test` runs unit tests and end-to-end downloads against `grabbit-labserver` with injected
faults (slow, dropped and refused connections, servers without ranges, changing files).
`tools/bench` runs the published speed comparison; its raw data is in `docs/bench/`.
