# 14 · The download list, its details, and no more per-download windows

Spec written on dev `6400d6b79`, 2026-11-23, from the owner's review of the list pane, the mockup
canvas "Grabbit download list: Precision, final" (15 boards, one source with scenes, in the owner's
claude.ai artifacts: https://claude.ai/artifact/YVMVmCvaQGCr8SmawfbPkt, version 48 "Final: approved
design"), three correctness audits of that canvas, a four-auditor sweep (consistency, edge cases,
accessibility, product truth) and a rendered visual pass, each APPROVED. The plan itself was audited
against the code and against the canvas until APPROVED (rounds 1-11: 68, 43, 33, 27, 31,
22, 25, 23, 24, 16 and 19 findings, fixed here; round 11 found no blocker and only one- or
two-sentence gaps, closed without a further round at the owner's request to speed up). Line numbers drift: find each place by the name next to it.

**Goal.** The list pane reads at a glance and does the per-download window's job in place. One click
on a row opens its details at the bottom of the list; nothing opens a second window for one
download. Downloads that start while Grabbit is hidden in the tray show in one flyout above the
tray; completions and errors also come as Windows notifications; while the window is shown or minimized, its taskbar button carries
the overall progress.

**Scope.** The list pane and everything that only exists for it or for the per-download windows:
`list.rs`; the view model, the category tree, the list's menus and keys in `app.rs`; Find's filter
chips (`find.rs`); the list file (`store.rs`); `chrome.rs` (tree, toolbar toggle, panes layout),
`winui.rs` (what is exposed), `headless.rs`, `torrentfiles.rs` (a caller of rule 3's helpers);
the Details pane in `panes.rs` (it becomes the details dock); `progress.rs` and
`progress_view.rs` (the window goes, the painting is reused); the Done window in `dialogs.rs`
(retired); the tray (`tray.rs`, the flyout); `win32.rs` (taskbar error state, notifications, the
flyout's show-without-activating and topmost calls, the Hide-to-tray caption code); the
theme tokens and `themeicons.rs`' icon needs. Also, because they only control things this plan
removes or moves: the toolbar's Details toggle, the View menu's "Hide/Show categories", "Details
pane" and Arrange files items, Options → Save to (gains Delete), Options → Downloads'
`Customize "Download progress" dialog` Edit... and "Show download complete dialog", the
duplicate-file choice that names the complete dialog, the "On double-click" submenu, and the
`/show` names, tests and shot scripts listed per part. Out of scope: the rest of the title bar,
toolbar, paste bar and Options, the website, the extension.

**Rules.** 00-conventions applies in full: one branch and worktree per part (`ui/14a-list-model`,
`git worktree add ../grabbit-ui-14a -b ui/14a-list-model dev`, and so on), behaviour parts and look
parts as separate PRs to `dev`, each audited until APPROVED by fresh auditors (the external audit
loop), checks 1-8, screenshots on `pr-shots` at Windows display scale 200% with Interface size
100% (00's rule; light and dark, before and after), ROADMAP and CHANGELOG lines per part, no
ATTRIBUTION change (no new assets: the glyph is painted, icons are Tabler ones already shipped).
14a's PR adds lines 14a-14g to `../PLAN.md`'s Progress; each part ticks its own. Every new or
changed visible string goes through `crate::i18n`: `t` for labels, `tn` for counts (among them "N
selected", "N waiting in Main download queue", "N more in the folder", "N download(s) have an
error", the tabs' names with their counts, the flyout's title), `fmt` for sentences with
values, and `ltr`/`isolate` for names, hosts and paths inside a sentence. Windows calls go only in
`win32.rs`. The canvas is the reference for the list pane, the dock and the flyout; each part names
the boards it builds; where this plan differs from the canvas on purpose, it says so. Graphite stays
the visual system (pal.py "graphite", Geist, the `numbers` family, Tabler icons). Grabbit has no
users to migrate: settings that go away are dropped without fallback, but a saved field whose
**type** changes is renamed or removed so old list files still load (see 14a). No release is cut
from `dev` between 14a and 14g. Each part removes what it makes dead (clippy `-D warnings`) and
updates `themeicons.rs`' needs and the Themes help page's icon list for the icons it stops drawing,
and redescribes the entries of icons it starts drawing somewhere new (see Icons in the design).
Commit this plan before 14a starts (it lives only in the working tree until then).

**ROADMAP.** 14a adds one item, "The download list redesigned; details in the list instead of
per-download windows (plan 14)", that each part's "Done:" clause extends. 14a also rewords the
upstream-357 item ("A torrent's upload speed, peers and share ratio as columns": they are now in the
row note and the dock) and 14c notes in the Graphite item that the "details pane" is now the dock.

## Upstream merge cost (plan 12's balance rule)

`progress.rs` and `dialogs.rs` are the original's highest-churn files; `list.rs` and `app.rs`'s view
code follow. Retiring the windows means later upstream fixes to their painting no longer apply;
fixes to their data still must. To keep that cost down:

1. Keep `Progress` as the per-download state of the dock (minus its window code: frame, title,
   caption buttons, `on_escape`, Hide to tray, and in `win32.rs` what only it uses:
   `take_hide_asked`, the `HIDE_ASKED` set, `SC_HIDE_TO_TRAY`, the drawn-caption proc's
   `WM_SYSCOMMAND` arm for it, and `thin_frame`'s `hide_item` parameter with its system-menu insert
   and delete (its only `Some` caller is the progress window); `forget_caption` stays, serving every
   drawn caption, minus its `HIDE_ASKED` line). Keep its data functions where they are and by name: `progress.rs`'
   `status_word`, `finishing_fraction`, `Progress::torrent_data`, the limit initialisation,
   `view::Sampler`. Upstream picks that touch them still port by name.
2. Leave the shared helpers in `dialogs.rs`: `open_download` and `show_download_in_folder` (which
   the row menu calls, and which call `open_download_now` / `show_in_folder_now`),
   `open_download_with` (called from `app.rs`), and `main_file` (today only the Done window calls
   it; the dock takes it over). `whereis::line` stays (a painter shared with properties and
   dialogs). Moving them would only add churn. 14c also moves out of `impl Complete`, into free
   functions next to `main_file` that the Done window and the dock both call until 14d: the
   drag-out start (`win32::drag_file_out`, `dragging_out`), the Open menu's entries (largest files,
   Open with...) and the moved-file reason; the background check (`done_files` in `app.rs`,
   `look_done`, `Looked`, `done_targets` in `dialogs.rs`) is already outside `impl Complete`, and
   14a made `look_done` and `Looked` `pub(crate)`; `dialogs::dragged_out` stays. They stay after 14d. `done_view` and
   `paint_state`'s Done path also stay until 14e: the dock paints a finished download's reading with
   them until 14e replaces and removes them.
3. `progress_view.rs` keeps its painters; its compile-time geometry (`LEFT_W 400`, `RIGHT_W 288`,
   `DETAILS_W 760`, the derived `TABLE_W`, `STRIP_W`, `COMPACT_W`, and their const asserts) becomes
   runtime geometry the dock passes in, with the stacked layout below 900 points. `torrentfiles.rs`
   calls `progress::files_table` and `progress::table_body_height`, which stay in `progress.rs`
   with their internal helpers (`table_sized`, `first_row`, `rows_bar`, `piece_column`, `Glide`).
   `progress.rs`' `BAR_WIDTH` (`= view::STRIP_W`), which paces `Glide`, goes with it: `Glide` takes
   the strip's width as a parameter, and its tests follow.
4. The windows are deleted in their own part (14d), so `tools/upstream-sync/ledger.md` gets one
   line per removal; the ledger also records the dropped upstream-357 columns (14a). Each later
   upstream pick that conflicts with a plan-14 change is noted there, naming the part.

## Overlap with plan 13

Plan 13 built the content; plan 14 moves it. Each item, and where it goes:

| Plan 13 item | In plan 14 |
| --- | --- |
| Reading, detail line, time left, strip, reason, 60 s graph | The dock's left part (14c/14e) |
| Facts rows, Connections, Files/Peers/Trackers | The dock's right part, as tabs: Info first, then the parts; the tables' columns unchanged from 13c (14c/14e) |
| Limit with Remember for this file; a torrent's Down/Up limits | Info's Limit row: files and videos as drawn, a torrent's Down/Up controls kept (14c) |
| When done (per download) | Info's When done row, kept per download in the app (14c) |
| The Torrent submenu ("Stop sharing" / "Start sharing", and the torrent commands) | The submenu goes in 14c, with the dock that replaces it (kept until then so finished torrents keep their commands). Stop sharing: first menu item, hover command, dock primary and selection bar for a sharing torrent. Start sharing: a menu item for a finished torrent whose sharing was stopped by hand while Keep sharing is on. The torrent commands: the dock's Files and Trackers tabs and From row |
| Can't resume confirm (13b) | At the Stop that was pressed, in the list (14a/14b) |
| Main-file rule; Open ▾ with the 6 largest files and Open with... | The dock header's Open for a finished download is a split button with that menu (beyond the canvas on purpose, which has a plain button, so plan 13's Open menu stays): "Open <name>" and an arrow "More ways to open <name>", both in the header's Tab order, drawn in 14e; the flyout's Open stays a plain button; no main file: Open folder is the primary and the menu reads "Open file", ending in "N more in the folder" (14c) |
| A file moved or deleted | The dock's reason line; Open disabled everywhere, Open folder the primary (14c) |
| Notice line (such as subtitles the site refused) | The dock's reason line for a finished download (14c) |
| Drag the file out of the name row (upstream issue 869, `poll_dragged_out`) | The dock header's name drags the file out; the item's note reads "Dragged out of the details" (14c) |
| Done window's Ctrl+C copies the file | Dropped: in the list, Ctrl+C copies the address (the app's key); the file is dragged out or opened |
| Done window "above every program until clicked" (#77), "Don't show this window again" | Replaced by the notification and `notify_complete` (14f) |
| States: stopped, error, expired link, waiting, joining, unknown size, finishing, checking, sharing, web page, debrid, can't resume | The state table below; each a dock reading and a row glyph (14b/14e) |
| Filled-button rule (`only_a_states_main_action_is_filled`) | Replaced by quiet buttons; the test becomes the primary-command rule (14e) |
| `/show progress:<tab>`, `/show` Look names, `@complete:` | `/show dock:<state>[:<tab>]` (14c); old names refused (14d) |

## Decisions (owner, 2026-11-22 and 2026-11-23)

- **No per-download windows.** A plain click on a row selects it and opens its details at the
  bottom of the list; Ctrl+click toggles a row without opening anything. The progress window and
  the Done window are retired.
- **Views replace the category tree and queue views:** All, Active, Sharing (shown only while
  something shares), Waiting, Errors, Finished; plus a **Type** menu (All types, Web files, Videos,
  Torrents). Categories stay as save-folder rules (Options → Save to); only the tree and its filter
  views go. Queues stay reachable through the row menu, the Downloads menu, the toolbar, the tray
  and the Scheduler; a waiting row names its queue.
- **When done:** Notify me (default; from 14f), Do nothing, Exit Grabbit, Shut down, Sleep, Hibernate, plus
  Force apps to close under the last three.
- **Outside the list:** one Downloads flyout above the tray, Windows notifications for complete and
  error, and the taskbar progress (red on an error) while the window has a taskbar button. The
  flyout's checkbox "Show this when a download starts" is on by default.
- Buttons are quiet (no filled buttons in the list or dock). The dock header's primary command is a
  named quiet button: accent for Resume, Retry, Refresh download address..., Open, Open folder (as a
  primary), Open in browser; grey for Stop, Stop sharing.
- Only data the app has: no torrent speed graph, no sparkline in the pill, no queue position.
- We don't design for people coming from IDM.

## States

`Status` has Queued, Downloading, Stopped, Complete, Error (`model.rs`); the views and glyphs are
derived from it, the item's helpers (`torrent_checking()`, `wants_new_address()`, `got_web_page()`,
`at_service()`) and, for sharing, the torrent session: a Complete torrent the session shares now
(`torrent_host.seen(hash)` phase Finished, as `progress_view::shown` and today's row menu's
`going` read it; not `Item.live`, which a sharing torrent doesn't set), which follows the settings
`torrent_keep_sharing` and `torrent_unshared` (sharing also ends
at the seeding limit: `torrents::sharing_limit_reached`, which `kept_in_session` takes). `got_web_page` wins over
`wants_new_address` when both are set.

| State (plan 13 name) | From | View | Ring glyph | Hover commands | Primary (dock) |
| --- | --- | --- | --- | --- | --- |
| Downloading, joining, finishing, debrid ("62% at Real-Debrid") | `Downloading` | Active | closes with progress, soft core | Stop, Open folder | Stop |
| Unknown size | `Downloading`, no total | Active | spinning quarter arc (static with `animation_time` 0; repaints only while visible) | Stop, Open folder | Stop |
| Checking files | `Downloading` + `torrent_checking` (a torrent not running while the session checks it keeps its own status, Stopped or Waiting, with the note "Torrent, checking files") | Active | closes with bytes checked | Stop, Open folder | Stop |
| Stopped | `Stopped` (in a queue or not) | Active | grey arc to its percent, square mark | Resume, Open folder | Resume |
| Waiting | `Queued` | Waiting | dashed | Resume | Resume |
| Error, expired link | `Error` + `wants_new_address` | Errors | red, mark | Refresh download address... | Refresh download address... |
| Error, other | `Error` | Errors | red, mark | Retry | Retry |
| Web page | `Error` + `got_web_page` | Errors | red, mark | Open in browser | Open in browser |
| Sharing | `Complete` torrent, sharing | Sharing (not Finished) | green, upward arrow | Stop sharing, Open folder | Stop sharing |
| Complete | `Complete` | Finished | grey filled check | Open, Open folder | Open |

Every row also has More. The row drops its primary's hover command while its dock is open (14c).

**Type membership** (from the item, so it holds in every state): Torrent = `Item.torrent` is set
(magnet or .torrent file); Video = `Item.video` or `Item.gallery` is set; Web files = everything
else, debrid and `remote` downloads included.

- **Main file and missing file:** both come from the Done window's background check today:
  `dialogs::look_done(dest, moved_away, done_files(i))` (with `done_targets`, `try_exists` and
  `folder_gone`, returning `Looked`); `done_files` alone only lists a folder download's files. 14a
  makes `look_done` and `Looked` with its fields `pub(crate)` (`done_targets` is already public;
  they stay in `dialogs.rs`, merge-cost
  rule 2) and adds a per-item cache (id → main file / folder only / gone / folder gone), filled by
  `look_done` on a worker when a row becomes Complete, at load, and again when its dock opens or
  Enter is pressed; never disk work on the UI thread. Until its answer arrives, a row shows
  plain Open, enabled.
- **Complete with no main file:** the hover shows Open folder alone (accent) and More; the menu's
  first item is Open folder (Enter), with no second Open folder; Enter opens the folder, and the
  flyout's named button is Open folder. In the dock header: Open folder (accent primary), then a
  quiet menu button "Open file ▾" (named "Open file <name>") listing the 6 largest files and "N more
  in the folder"; both in the header's Tab order after the name.
- **File moved or deleted:** the hover shows Open folder alone (accent) and More; Open is disabled
  in the menu; in the flyout the named button is Open folder (accent), with no Open and no Open
  folder icon; Open folder is the accent primary; Enter and a double-click open the
  folder; the menu's first item is Open folder (Enter); the dock's split Open is disabled, both
  parts.
- **Folder gone:** as File moved or deleted, but Open folder (hover, menu, dock, Saved to, flyout)
  stays enabled; pressing it looks again and, if the folder is still gone, shows today's
  `folder_gone_text` ("{folder} isn't there any more...") as the dock's reason line (announced),
  with no Explorer call.
- **Finished gallery:** Resume stays in its menu (after Open), as today (#58: it fetches the files
  not there yet).
- **Waiting with no queue** (`Queued` for a download held by the download limit, or a new item in
  no queue): the row note and the dock's detail show the item's own note ("Waiting: the download
  limit is reached (Scheduler)") instead of a queue name.
- **Can't resume:** Stop (hover, menu, dock primary, the selection bar and the flyout's Stop alike)
  on a download whose server can't resume asks first, as a confirm at the command that was pressed
  (for the row menu's Stop, at its row's hover Stop)
  (inside the flyout for its Stop): Keep downloading (accent) / Stop anyway; Esc is Keep
  downloading. From the selection bar's Stop over several rows, one confirm says how many can't
  resume; Stop anyway stops all, Keep downloading stops only the others.

## The design (boards)

- **The row (Main, Light, Many).** A 16 px ring glyph per the state table; the name (one line,
  ellipsis, at most 62% of the cell, full name in the tooltip; weight 500, a finished row's name in
  ink2 and regular); then a note in ink3: the host for a web file, "Video, <host>" for a video,
  "Torrent, 12 peers", "Video, stopped at 64%", "Sharing, 1.40 ratio", the queue's name ("Main
  download queue") for a waiting row, the folder for a finished one, and "Error: <reason>" in red.
  The error's <reason> is the item's error text as today's status column shows it, one line with an
  ellipsis, the full text in its tooltip; the dock's reason line is plan 13's sentence (13d). A
  stopped row's note is "<kind or host>, stopped at N%" ("<host>, stopped at N%", "Torrent, stopped
  at N%"); checking reads "Torrent, checking files"; debrid "<host> via <service>" (the service's
  name from the item's `RemoteSpec.account`, looked up in Options → Accounts; `at_service()` is a
  live-only sentence, not a name); unknown size, joining and finishing keep the running note. The note shows on hover,
  selection or focus; the error note always. Then the columns Transfer rate, Time left, Size, Added
  (numbers family, right-aligned). A sharing row's Transfer rate is its upload rate with "up" ("310
  KB/s up"); a downloading torrent's is its download rate; sorting uses the shown number, and empty
  values (no rate, no time left) sort last in both directions (beyond the canvas on purpose, which
  sorts an empty rate as 0). Added shows the time for today
  ("08:31"), else a short date ("Nov 19"), with the year when it isn't this year ("Nov 19, 2025").
  Rows 38 px Comfortable, 30 px Compact. Hover commands (28 px, no
  Tab stop) show on hover, on a selected or focused row, and while the row's menu is open; a hover
  command acts on its own row only, also inside a selection of several (its name says which row);
  commands for the whole selection are the bar's and the menu's. A selected row has the selection
  fill and a 1 px accent ring.
- **Row accessible name:** "<name>, 38% downloading, 2.9 MB/s, 22m left, 6.00 GB, added 08:31";
  other states "stopped at N%", "error at N%, <reason>", "waiting", "sharing, <upload rate> sending",
  "complete"; unknown size "downloading, <received>"; checking "checking files, N%"; joining and
  finishing "N% downloading, joining" / "…, finishing"; debrid "N% at <service>"; web page and
  expired link use the error form with their note's reason. The flyout's <state> uses the same
  words. The row exposes expanded and controls for the dock; its menu is named "Actions for
  <name>"; the dock's primary and the hover commands are named "<command> <name>" (hover tooltip
  "<command>").
- **Icons.** Shipped ones only: Web files `gx-world`, Videos `cat-video`, Torrents `cat-torrents`,
  All types `cat-all` (so it stays, redescribed), More `gx-dots`, Open and Open in browser
  `gx-external` (as the canvas), Stop sharing `Icon::Stop`, Start sharing `Icon::Resume`, Copy
  magnet link `gx-copy`,
  Retry and Refresh download address... `gx-refresh`, Copy address `gx-copy`, Display options
  `gx-adjust`, Open folder `cat-folder-open`, the queue items `cat-queues` (the canvas's separate
  unqueue glyph isn't shipped; Remove from queue uses `cat-queues` on purpose), the flyout header
  the title bar's app mark; Stop, Resume and Delete
  the toolbar's `Icon::Stop`, `Icon::Resume`, `Icon::Delete`; the close × and the sort arrow as
  chrome already paints them; the row menu's other items (Open with..., Move/Rename...,
  Redownload, Verify checksum..., Extract, Properties, Delete with files) keep today's icons. Each
  new use is added to its `themeicons.rs` description.
- **The header (all boards).** View tabs with live counts (roving tabindex; the selected tab has a 2
  px accent underline; Errors' count in red while above 0; each tab named "<view>, N downloads",
  "1 download"); the Type button (name "Type: <label>",
  highlighted with the selection fill and accent ring while a type other than All types is set; its
  menu has radio items with counts); at the right, the pill and Display options. Tab counts count
  within the selected type (Sharing hides when none of that type shares); the Type menu's counts
  count every view, before the type applies. Counts ignore Find (Find's hiding is what the status
  strip's "N of M" counts).
- **The pill.** Total download rate and the longest time left among running downloads: "8.4 MB/s ·
  22m" ("3h 40m"); tooltip "8.4 MB/s in total, everything done in about 22 minutes" (long times spoken "3 hours 40 minutes"). When any
  running download has no time left (unknown size, joining, checking), the rate only, tooltip "8.4
  MB/s in total". Nothing running: "Idle", tooltip "Idle: nothing is downloading". Upload rates are
  not counted.
- **All and sorting.** All lists its rows in groups, each after a rule: Active, Sharing, Errors,
  Waiting, Finished. Sorting applies within each group. Default sort Added, descending; a head
  click sorts by it (Name and Time left start ascending, the others descending), again reverses.
  The heads are a toolbar named "Sort" (one Tab stop, arrows move, Enter or Space sorts), each
  named "Sort by <column>", the sorted one adding ", ascending" or ", descending", with its
  pressed state. Sorting by a column hidden
  by choice or folded by width falls back to Name, ascending, while it is hidden; the chosen sort is
  kept and returns when the column shows again. View → Arrange files stays, listing the five
  columns and setting the same sort.
- **Display options (Light).** A popover (a dialog for screen readers) with two groups. "Rows" (its
  group named "Row height"): Comfortable / Compact. "Columns": Transfer rate and Time left ("while
  moving"), Size, Added ("date or time"); a column folded by width says "hidden at this width".
  Show finished downloads ("Off keeps All to work in progress"): off, All and its count, the other
  tabs' counts and the Type menu's counts leave out finished downloads; the Finished tab keeps its
  count and still lists them. Sharing torrents are not "finished" for this switch: with it off
  they stay in All, Sharing and the counts.
- **Empty states, in precedence:** no downloads at all → First start; else rows of this view and
  type exist but Find hides them all → No match; else rows exist but Show finished hides them all
  → "Only finished downloads" ("Only finished downloads among videos" with a type set); else
  "Nothing here" (among …). When the list shows an empty state, its Tab stop holds that state's
  buttons, in reading order, instead of rows.
- **Empty view.** "Nothing here" ("Nothing here among videos" with a type set) and Show everything,
  which resets the view and the type (not Show finished). When Show finished hides every row of
  All, the empty view reads "Only finished downloads" with Show finished downloads (beyond the
  canvas on purpose: there Show everything would do nothing). Sharing
  disappears when nothing shares; if it was the view, the list shows All, while `saved_view` keeps
  Sharing and returns to it when something shares again (as the canvas keeps the choice).
- **Selection (Main, Torrents).** The app's multi-select: click, Ctrl+click, Shift+click, Ctrl+A
  (the visible rows), Ctrl+Space. The dock shows the last row opened by a plain click, Enter, or
  an arrow, Home, End or Page key while the dock is open; Ctrl+click, Ctrl+Space, Shift+click,
  Shift+arrow and Ctrl+A leave it where it is (a Ctrl+click that deselects the dock's row leaves the dock open on
  it); moving with the keys while the dock is closed does not open it; if its row leaves the view,
  the dock closes; closing the dock (× or Esc) returns focus to its row. The selection is always
  within the shown rows: a row hidden by Find, the view, the type, Show finished or a change of
  state (it completes while Active is shown) leaves the selection, closes the menu, and closes the
  dock if it was its row (as the canvas counts only visible rows). Showing a download from
  outside the list (a new start, the duplicate-file choice, a tray item, a notification, Find Next, the
  flyout) first makes its row visible: if the view, the type or Find hides it, the view goes to All,
  the type to All types and Find is cleared; if Show finished is off and the row is finished, the
  view goes to Finished; then it selects the row alone and opens its dock. With two or more selected, a bar (a toolbar named
  "Selected downloads") at the bottom of the list, above the dock: "N selected", then the union of
  what the rows allow: Stop if any runs; Resume if any is stopped, waiting or in error, or is a
  finished gallery (today's `can_start()`; beyond the canvas on purpose, so several failed
  downloads restart together); Stop sharing if any shares; Remove from queue if any of them is in a
  queue (beyond the canvas on purpose, matching the row menu's queue items); Add to queue if any is
  running, stopped, waiting or in error and in no queue, as a menu of the queues (the row menu's
  targets, without New queue...) (differs from the canvas on purpose: the canvas offers it for
  running, stopped and error rows regardless of queue, which would offer adding a row to the queue
  it is in, and not for waiting rows held by the download limit); Delete always, acting on the
  idle rows only (idle = not running: stopped, waiting, error, complete and sharing; a sharing
  torrent is deleted in one step, as today's `any_idle` allows, which differs from the canvas on
  purpose so no working command is lost; tooltip "Deletes the ones not downloading"), disabled with "Stop
  them first" when none is; and Clear the selection (×). The list keeps room under its
  last row. Changing the view, the type or Show finished clears the selection, the menu and the
  dock for rows it hides.
- **Row menu (Many).** Opens from right-click, Shift+F10, the Menu key or the row's More button,
  right-aligned at its row; it flips above the row rather than cover the dock (14c), and closes when
  the list scrolls (14a). On a row outside the selection it first selects that row alone; on a row
  inside a selection of two or more it acts on the whole selection, as today's menu does (named
  "Actions for N downloads"): Stop (with the bar's can't-resume count confirm), Resume and Stop
  sharing per the bar's union; Start sharing if any is a finished torrent stopped by hand (as
  below); Open folder (the
  first row's); Move to queue, Remove from queue and Add to queue per the bar's and the queue
  items' rules; Copy address (the addresses, one per line, torrents skipped); Move/Rename...
  (several, today's `move_many`); Extract (if any is a finished archive); Redownload and Verify
  checksum... where today's menu has them for several; Open, Open with..., Properties and Refresh
  download address... shown disabled; Delete and Delete with files acting on idle rows only
  (disabled with "Stop them first" when none is). For one row, the first item by state: Downloading Stop; Stopped and Waiting Resume; Error its
  primary from the state table (Refresh download address..., Retry or Open in browser; an Error
  row whose primary is not Retry also has Retry as the second item, today's Resume for any
  `can_start()` row); Sharing
  Stop sharing; Complete Open (Enter), or Open folder with no main file. Then, in every state: Open
  folder (unless it was first); for a finished torrent stopped by hand while Keep sharing is on
  (`torrent_keep_sharing` on, its hash in `torrent_unshared`), Start sharing; a separator;
  the queue items: Move to queue and Remove from queue for a row in a queue, Add to queue for one
  in none; a complete row's targets are synchronization queues only (as today: finished files go
  only to synchronization queues; beyond the canvas on purpose, which gives complete rows no queue
  items), the same for a sharing torrent (as today); the submenus' "New queue..." goes (the
  Scheduler keeps it); Copy address (Ctrl+C), or Copy magnet link for a torrent, nothing to copy
  for a debrid download (`has_address`); a separator; then the commands the app's
  menu has today where they apply: Refresh download address... (stopped, waiting or error, when it
  is not first), Open with..., Move/Rename... (Ctrl+M),
  Redownload, Verify checksum..., Extract, Properties (kept beyond the canvas, so no command is
  lost); a separator; Delete (Del) and Delete with files (Shift+Del) in red, disabled for a running
  download with the reason "Stop it first" (a sharing torrent can be deleted, as today, which
  differs from the canvas on purpose).
- **The details dock (Expanded, ExpandedTorrent, ExpandedError, ExpandedSharing, ExpandedVideo).**
  A region named "Details for <name>". It rises from the bottom of the list pane (0.26 s; none with
  reduced motion, `ctx.style().animation_time` at 0), at most 62% of the pane, and scrolls inside.
  Header: name (drags the file out when finished), its note (the host for an error), the primary
  command, Close details (×). Body: left part and a 440 px right part, 36 px apart; stacked below
  900 points.
  - **Left part:** the reading, the detail line, the right-side value, the strip (one progress value
    for screen readers, its spoken text the Strip label in the table below; not drawn), the
    reason line, and the graph "Speed, last 60 s"
    with "limit 3.50 MB/s" (files and videos, while running only; its spoken text "Speed over the
    last 60 seconds, about X, under the Y limit"; without a limit: no dashed line, no label, and
    the spoken text ends at "about X"). The graph starts empty when the dock opens on a
    download and fills over 60 s (accepted: the sampler runs only for the dock's download).

    | State | Reading | Detail | Right side | Strip | Strip label |
    | --- | --- | --- | --- | --- | --- |
    | File, downloading | percent (numbers) | "2.29 of 6.00 GB, 2.9 MB/s" | "22m left" | segments | "38%, 2.29 of 6.00 GB, in 8 parts" ("…, in one part") |
    | Torrent, downloading | percent | "X of Y, 1.1 MB/s down, 240 KB/s up" | time left | piece map | "12%, a of b pieces" |
    | Video, downloading | percent | "X of Y, speed" | time left | one plain fill | "N%, X of Y" |
    | Stopped | "Stopped" | "X of Y, N%" | | grey | "Stopped at N%" |
    | Error | "Error" (red) | "X of Y kept" | | hatched missing part | "Stopped by an error at N%" |
    | Waiting | "Waiting" | the queue's name (or the item's note) | size | empty | "Waiting, not started" |
    | Done | "Done" | the path | size | full, grey | "Complete" |
    | Sharing | "Sharing" | "Sent X, N peers connected" | "1.40 ratio" | full, accent | "Complete, sharing" |

    Word readings are in Geist, not the numbers face; Stopped, Waiting, Done and Sharing in ink2.
    Reasons: an error's ("The server refused the download (403). Refresh the download address and
    it carries on from 38%."), sharing's "Shared for 2 h 12 min", a finished download's notice or
    "moved or deleted" line. Plan 13's other states keep their 13d readings.
  - **Right part:** tabs (one Tab stop, arrows move): Info first, then Connections for a running
    file (not a video), Files / Peers / Trackers for a torrent; with only Info, no tab row. The
    chosen tab stays as the selection moves and falls back to Info where it doesn't exist. Tables
    are at most 134 px tall, scroll, and keep their header row; their columns are unchanged from
    13c (the Files table keeps 13c's per-file check box column, beyond the canvas on purpose,
    which has none, so a file can still be skipped). Connections: #, Received, Speed; "Retrying: <error>" in the warning ink. Files: Download in
    order, First and last pieces first, Recheck files. Trackers: Add trackers..., Ask trackers again.
  - **Info rows:**

    | Kind or state | Rows |
    | --- | --- |
    | File, running or stopped | Saved to (Open folder), Server ("United Kingdom, about 80 ms (medium)": near, medium, far), Can resume, From (Copy address), Limit, When done |
    | Video, running or stopped | Saved to, From, Format ("MP4, picture and sound joined at the end"), Downloaded by ("Grabbit"), Limit, When done |
    | Error | Saved to, Server, Can resume, From, When done |
    | Waiting | Saved to, From, When done |
    | Done | Saved to, Server, From |
    | Torrent | Saved to, From "Magnet link" (tooltip: the info hash; Copy magnet link), Peers "N connected, M known", Sent, Ratio, Pieces "a of b, X each", Limit (Down/Up controls, below), When done + "Then keeps sharing" |
    | Sharing | the torrent's rows without Pieces and When done; Limit (Up control only) |
    | Torrent, finished and not sharing | Saved to, From, Sent, Ratio |

    Kind first: a torrent uses the Torrent rows in every unfinished state (running, checking,
    stopped, waiting, error), never Server or Can resume; its Files, Peers and Trackers tabs show in
    every state. A video in error, waiting or done uses the Error, Waiting or Done rows without
    Server and Can resume. "Then keeps sharing" (text, not a control) shows only while keep-sharing
    is on, the torrent isn't in `torrent_unshared`, and When done is Notify me or Do nothing (as
    today's `pr.when <= 1`). With no address (`has_address` false: a torrent, or a debrid
    download, `remote`), a debrid download's From is plain text, the service's name (the item's
    `RemoteSpec.account` looked up in Options → Accounts), with no copy button.

    Limit for files and videos: a checkbox "Limit to", a field "Limit in KB/s", and "Remember for
    this file", dimmed and disabled while the limit is off. A torrent's Limit row keeps today's
    controls (plan 13's `limits` torrent branch: Down and Up checkboxes with KB/s fields, `up_on`,
    `up_kb`, `pending_upload`, `Action::UploadLimit`), drawn compactly on one row; this differs
    from the canvas on purpose (it shows the limits as text) so no working control is lost; a
    sharing torrent shows only Up. When done is a dropdown (named "When
    done: <value>") with the six choices from Decisions; "Force apps to close" is a checkbox after
    it, shown for Shut down, Sleep and Hibernate; a torrent adds "Then keeps sharing" after it
    (under the rule above).
- **Narrow (Narrow).** Below 900 points of the list pane's width (egui points: display scale
  undone, Interface size applied; the list pane's own width, which from 14c is the window's client
  width; the board is 760): Size and Added fold away (Display options
  says so), the pill drops its duration, the Type button keeps only its icon, the view tabs scroll
  sideways when they don't fit (no visible scrollbar; the selected tab is kept in view), the dock
  stacks.
- **First start (Empty).** A 44 px ring glyph (14b paints it), then "No downloads yet" / "Paste a link anywhere in this window, drop one
  here, or click a download in your browser with the Grabbit extension on." / [Paste a link
  Ctrl+V] (adds the clipboard's link, as Ctrl+V in the window does) [Get the browser extension]
  (opens Options → Browser extension).
- **No match (NoMatch).** With the title bar's Find hiding every row: "No downloads match
  “<query>”", "The search hides every download in this view.", Clear search; the pill keeps
  showing what runs. Find keeps its text search; its Status and Source chips go (the views and the
  Type menu replace them).
- **The flyout (Flyout, FlyoutDone, FlyoutError).** A 384 px panel above the tray (a dialog named
  "Downloads"). Header: icon, a title (errors, then complete, then downloading, then stopped: "3
  downloading", "1 complete, 2 downloading", "1 error, 1 complete, 2 downloading, 1 stopped";
  "Downloads" with no rows), the sum of its rows' download rates (upload not counted, as the pill),
  Close (×). Rows, with the row glyph: running "38%, 2.9 MB/s, 22m left" and Stop; stopped
  "Stopped at N%" and Resume (stopped rows, "stopped" in the title, the external icon for
  Open in browser and the full red bar when nothing runs are beyond the canvas on purpose); complete "Complete, 220 MB" with the name in ink2, Open
  (accent, named) and Open folder (icon; a finished torrent that goes on sharing: the sharing
  glyph, "Sharing, 310 KB/s up" with the name in ink2, the same buttons, highlighted and ordered
  with the finished rows, counted as "complete" in the title, <state> "sharing, <upload rate>
  sending", beyond the canvas on purpose, which has no sharing row; Open folder icon dropped when Open folder is the named button, with no
  main file); error "Error: <reason>" in red, then its primary from the
  state table on its own line, with the command's own icon (refresh for Refresh download address...
  and Retry, external for Open in browser). Finished and error rows are highlighted. Order, as the
  canvas: error rows first, then finished, then the rest in start order; a running row moves up
  when it finishes or fails. A start that waits is not a row; it
  counts in the footer. A row's name is a button (row name "<name>, <state>. Show it in the list",
  <state> as the canvas: "38% downloading, 2.9 MB/s, 22m left", "complete, 220 MB", "error at N%,
  <reason>", "stopped at N%";
  command buttons "<command> <name>"; tooltip "Show it in the list"): it shows and activates the
  main window, selects the row and
  opens its dock; Open the list shows and activates the main window and leaves its view as it is.
  Rows scroll inside the panel when they pass the work area's height less 96 px; the header and
  footer stay. With no rows: "Nothing is downloading". Footer: "N waiting in <queue>" (`Queued`
  downloads; the queue's name when all wait in one, else "N waiting in queues"; "N waiting" when
  any of them is in no queue; it counts every `Queued` download, not only those started while
  hidden; hidden when none waits), Open the list, and the checkbox "Show this when a download
  starts".
- **Taskbar and notifications (FlyoutError).** While the main window is shown or minimized, its
  taskbar button shows the overall progress (as today) and turns red while any download is in
  Error, including ones loaded at start (those don't notify; it clears as each is retried or
  deleted; a full red bar
  when nothing runs). The window's title is unchanged (the canvas's taskbar
  tooltip is the mock's only). Hidden in the tray, there is no taskbar button: the tray icon's
  tooltip names the error ("1 download has an error") and the error notifies. Notifications:
  "Download complete" (the name) and "Download failed" (the name and reason); a click opens the
  list with that download's dock. Both notify whether the window is shown or hidden; When done's
  system actions (Exit Grabbit, Shut down, Sleep, Hibernate) notify first, as Notify me does (the
  action waits about 2 s after posting it, since a tray balloon goes with its icon when the process
  exits); only Do nothing skips the complete notification.
- **Tokens.** pal.py "graphite" values win where they exist (`ink3`, `err`, `sel`, `hover`,
  `errSoft`, `track`); the canvas's near-equal values (`#11201a`, light `#6e6e77`) are not added.
  Added in every theme: a warning ink (`#e8b04a` dark, `#9d5d00` light), the accent's dim track and
  the error hatch (plan 13's `#15302a` and `#3a1b1b`/`#5a2a28` and their light values).

## Keys

Kept from the app: Enter opens the selected download (a finished one opens its file, or its folder
with no main file, and, like a plain click, makes it the dock's subject, opening the dock; an
unfinished one opens its dock and focuses the dock's primary command; with two or more selected, Enter
does nothing); a double-click does what Enter does (the "On double-click" choice goes, 14a). Ctrl+C
copies the address (nothing for a torrent or a debrid download, `has_address` false: Copy magnet
link is in a torrent's menu; with several rows
selected, their addresses, one per line, torrents skipped). Del deletes and Shift+Del deletes with
files; for one row they are refused for a running download ("Stop it first" announced; a sharing
torrent can be deleted, as today, which differs from the canvas on purpose); with several, they act as the bar's Delete (idle rows only;
"Stop them first" when none is). These
keep today's rule of acting while no text field has focus (deliberately differs from the canvas's
note "only while the list has focus"). Ctrl+O stays Open a .torrent file, everywhere. Ctrl+M stays
Move/Rename.... The list is one Tab stop; arrows, Home, End, Page Up and Down move the selection;
Shift with them extends it.
Esc closes, in order: an open menu or popover, then the dock, then the selection. Opening one menu
or popover closes the others; focus returns to what opened it.

Tab order in the pane: view tabs (one stop), Type, Display options, the Sort toolbar (one stop),
the list (one stop), the selection bar (one stop, arrows move), the dock (header, its tabs, then the open tab's controls:
Info's controls in row order; Files: the table, Download in order, First and last pieces first,
Recheck files; Trackers: the table, Add trackers..., Ask trackers again). An empty state's buttons
take the list's stop, in reading order.

New (14a, behaviour): F6 cycles toolbar, paste bar, the list pane's header (view tabs), list,
selection bar, dock (from 14c), title bar, skipping a part that isn't shown. This deliberately
differs from the canvas's note ("title bar, list, selection bar, details"): the app's toolbar and
paste bar are in the cycle, and the header gets its own stop.

## 14a · The list's model (behaviour, about 1,400 lines changed, 900 of them deleted)

Boards: the behaviour behind Main, Light, Many, Torrents, Empty, NoMatch.

- Replace `View` (`app.rs`: `All, Cat(Category), Unfinished(Option<Category>),
  Finished(Option<Category>), Queue(usize)`) with `View { All, Active, Sharing, Waiting, Errors,
  Finished }` and `TypeFilter { All, Web, Video, Torrent }`, membership per the state table and Type
  membership, counts in one pass per frame (tab counts within the type, the Type menu's before it).
- **Saved state:** the list file (`store.rs`' `ListFile`) is parsed whole, and a parse failure loses
  the list, so no saved field may keep its name with a new type. `settings.view` (`Option<View>`)
  is renamed `saved_view` with the new type (not `list_view`, which is already an `App` field);
  `columns` (the index-based `Layout`, which also carries the sort) is removed from `ListFile` and
  `Loaded`, from `encode` / the writer / `save`'s `columns: &Layout` parameter, from
  `App::new`'s restore (`loaded.columns`) and from the tests' `Loaded { columns: None, .. }`
  constructors, so an old file's key is ignored. New `Settings` fields (`serde(default)`):
  `type_filter`, `list_sort` (column and direction), `row_density`, `list_columns` (the four),
  `show_finished`. Defaults: view All, type All, sort Added descending, Comfortable, all four
  columns on, Show finished on. Tests: the defaults; an old list file with `"view": {"Queue": 0}`
  and a `columns` layout loads, with All and the default sort.
- **Remove the tree:** `tree_rows`, `in_view`'s category and queue arms, `Branch`, `chrome::TreeRow`,
  `chrome::TreeEvent` and the tree painter, the `tree_keys` field, the App fields
  `show_categories`, `all_open`, `unfinished_open`, `finished_open`, `queues_open`,
  `settings.show_categories`, `settings.branches`, `graphite_categories_width` and its uses in
  `list.rs` and `app.rs` (the categories splitter), the tree's Tab stop,
  `Popup::Node` / `node_entries`, View → "Hide/Show categories" and `Cmd::ToggleCategories`, the
  empty list's "This category or queue holds no downloads yet" with `Cmd::ShowAll` (replaced by
  Show everything), with their tests. The tree menu's commands: Start/Stop queue stay in the
  Downloads menu, the toolbar and the tray; Edit, Schedule, New queue and Delete queue in the
  Scheduler (its own controls and its own Delete question, so `Cmd::EditQueue`,
  `Cmd::ScheduleQueue`, `Cmd::DeleteQueue`, `Cmd::NewQueue` (its handler arm and its two tests;
  the tests that run `Cmd::EditQueue` / `Cmd::ScheduleQueue` switch to `Cmd::Scheduler` or go;
  the Scheduler keeps its own New queue control), the `confirm_queue_delete` field and its
  handling, and `App::delete_queue` go);
  categories in Options → Save to, which gains a **Delete** button next to New and Edit....
  Options edits a draft (`self.s`), and the confirm and its outcome (`remove_downloads`) need
  `App`: Options has no outcome channel today, so Delete sets a new polled request (as `App` polls
  `pairing()`), which `App` runs as `Cmd::DeleteCategory(c)` (kept for Save to and `/show
  category-delete|remove`), with today's `dialogs::DeleteCategory` confirm,
  `confirm_category_delete` and `categories::delete`; after the delete, only the draft's category
  fields take the new list (not `set_draft`, which would drop other unsaved edits), so Apply can't
  bring it back. `Cmd::Browse` and `Cmd::CategoryProps` go (Save to shows each category's
  folder and edits it).
- **Columns:** the list keeps five of `list.rs`' 13: the first, whose title becomes "Name" (canvas
  wording, replacing "File name"), Transfer rate, Time left, Size, Added. The other eight (Q,
  Status, Last try date, Description, Source, Peers, Share ratio, Upload speed) go: the glyph is the
  status, the row note and the dock carry peers, ratio and source, Description stays in
  Properties. The header's column chooser (`Popup::Columns`, `Cmd::ToggleColumn`,
  `Cmd::ResetColumns`, `list.reset_columns`), drag-reorder, resize and the per-column filters go,
  with `list::any_filter`, `list::filter_values`, `Cmd::ClearFilters`, the empty list's "No
  downloads match the filters", and Find's Status and Source chips. Find's funnel stays (it holds
  where to look, match case and whole word): its light loses only its `any_filter` half (lit by
  `options_changed`), and its "Clear all" stops clearing column filters. The status strip's "N of
  M" counts what Find hides. View → Arrange files (`arrange_menu`, `Cmd::Arrange`)
  lists the five columns and sets `list_sort`.
- **The 900-point fold** (behaviour, so here): below 900 points (as measured in Narrow) Size and
  Added leave the column set, Display options says "hidden at this width", the sort falls back
  while they are hidden, and the view tabs scroll sideways with the selected one kept in view.
- **Menus:** the per-state row menu above, its multi-selection rule, and its closing when the list
  scrolls (with Start sharing; the Torrent submenu stays at the menu's end until 14c). The "On
  double-click" submenu, `Cmd::DoubleClickOpen` and `settings.double_click_open` go (a
  double-click does what Enter does), with their icon-map entries (`chrome.rs`, `themeicons.rs`);
  the settings-change tests that use `double_click_open` as their probe switch to another field.
- **Can't resume:** the confirm at the Stop that was pressed (hover, menu, the bar), with the bar's
  count rule.
- **Until 14b:** the new controls (view tabs, Type menu, pill, Sort toolbar, Display options,
  hover commands, selection bar, empty views) are drawn plainly with the existing chrome widgets
  (buttons, labels, popups) so they can be used and tested; rows show their state as a plain word
  (Downloading, Stopped, Waiting, Error, Sharing, Complete) and their note's text unstyled, in
  place of the removed columns and `st-*` icons; 14b gives them their look.
- **Until 14c:** the dock's subject is `App` state that drives today's Details pane; Enter and a
  double-click on an unfinished row keep opening the progress window (interim, no release).
- F6 (see Keys), without the dock.
- **Tab rotation:** the main window's Tab is a custom rotation run before any widget is laid out
  (`panes.rs`: `Stop {Paste, Tree, List}`, `next_stop`, `current_stop`, `TabState`). 14a rewrites
  it: `Tree`, `TabState`'s `filter_open` / `filter_ends` and their tests go; Header (view tabs),
  Type, Display options, Sort and Bar are added in the Tab order of Keys; the paste field stays;
  the List stop holds an empty state's buttons when one shows; Dock is added in 14c.
- **The blank-space menu** (`blank_entries`, `/show context:blank`): keeps Add new download,
  Select all, Arrange files and Delete completed; loses Clear all filters.
- **Main file cache** (see States): the per-item cache and its worker.
- **Find Next** (F3 / Shift+F3, `find_next`): when the shown rows have no match, it uses the reveal
  rule of Selection (view → All, type → All types, view → Finished when Show finished is off and
  the match is finished), changing them only when a match then shows; its test
  (`find_next_switches_views_only_to_select_a_match`) is rewritten for Type and Show finished in
  place of column filters.
- **`start`'s `show`** becomes three-way (new, resume, none), so a new start and a Resume can act
  differently (14c).
- Sorting, groups in All, fallback sort; Show finished; empty views; selection clearing; the
  selection bar's union rule; Delete for one and several rows.
- `/show`: `node`, `category:<c>`, `columns`, `filter`, `filtered`, `unfiltered` are removed and
  refused; `category-delete:<c>` and `category-remove:<c>` stay (the confirm stays, reached from
  Save to). The bare `/show details` arm loses its filter lines here (the rest goes in 14c). Shot
  tooling: `design/graphite/source/main_shots.ps1` (`node:all`, `node:queue`, `columns`,
  `filter:3`, `filtered`, `/show unfiltered`, the "nocats" and "wide" variants, and
  `show_categories` / `graphite_categories_width` / `categories_width` in its settings),
  `baseline.ps1` (`main-catmenu`, `main-filter`, `main-filtered`; its `delcat` entry stays),
  `tools/shots/shots.toml`
  (`list-columns`, `list-categories`, "category:music").
- `themeicons.rs`: only the tree's `cat-unfinished` and `cat-finished` go (`cat-all` stays for the
  Type menu's All types, redescribed), with the
  list's `st-downloading`, `st-paused`, `st-queued` (`list.rs`), the already unused `st-seeding`
  and `gx-pointer` ("On double-click"). `gx-filter` stays, redescribed as Find's options funnel; its
  list-side drawers go (the header funnels, Clear filters, the filters empty view, and that icon
  test). `st-complete` and `st-error` (checksum and gallery dialogs, and Options), `cat-queues` (the queue menu items), `cat-video` (add kind), `cat-folder` (file icons)
  and the per-category icons (`app.rs`' Category→icon map) stay, redescribed by who draws them.
- Docs: the `docs/*.md` pages about categories, the tree, columns and filters change in this PR.
- Tests: each view's and type's membership for every state and kind; counts with a type and with
  Show finished off (Finished keeps its count); the sort defaults and fallback; Arrange files;
  groups; the dock's subject under each selection gesture; selection clearing, including rows
  hidden by Find or leaving the view by a change of state; the Tab rotation; the main-file cache
  and the hover, menu and Enter with no main file and with a missing file; Resume for a finished
  gallery; the multi-row menu's items one by one; the bar's command
  set for mixed states (union rule, Delete acts on idle rows only); Del and Shift+Del for one and
  several rows (a sharing torrent deletable); the queue items by membership; Start sharing only
  for a torrent stopped by hand while Keep sharing is on; the pill's values (total, longest time
  left, rate-only, Idle);
  the can't-resume confirm and the bar's count; the menu on a row inside a selection acts on all
  of it; Refresh download address... and the synchronization-queue item where today's menu has
  them; deleting a category from Save to, and Apply after it keeps it deleted; the fold at 899 and
  900 points; the old list file loads.

## 14b · The list's look (look, about 1,400 lines)

Boards: Main, Light, Many, Torrents, Empty, NoMatch, Narrow. Prerequisite: 14a.

- Rows and the ring glyph (painted: arc, core, marks), Comfortable 38 / Compact 30, notes, columns,
  hover commands, the header (tabs, Type menu, pill, Display options), the Sort toolbar, the
  selection bar, the row menu's placement, the can't-resume confirm, the empty views, Empty and
  NoMatch, Narrow.
- Accessibility (`winui.rs` matching what is painted): the list as a grid with the row names above,
  tabs as tabs with counts in their names, the pill as a status text named by its tooltip sentence
  (read between Type and Display options, not a Tab stop), the glyph's progress as the row's
  value, the Sort and
  selection bars as toolbars, Display options as a dialog, the Type menu's radio items, sort heads
  with name and pressed state; targets at least 24 px (28 as drawn); focus rings.
- `/show list:<scene>` (main, many, torrents, empty, nomatch, narrow, options, menu, confirm,
  nothing, onlyfinished) so each board and state can be shot as drawn (confirm: the can't-resume
  confirm at a running row's Stop; nothing: "Nothing here among videos"; onlyfinished: Show
  finished off with only finished rows; torrents: the Type menu set to Torrents and two sharing torrents selected;
  main: three rows selected, the bar, the clicked row's dock from 14c on); it takes
  `+dock:<state>[:<tab>]` from 14c on.
- Docs: the `docs/*.md` pages that describe the list.
- Tests: the glyph per state; the pill's painting (its values are 14a's tests, as the fold at 899
  and 900 points is).

## 14c · The details dock (behaviour, about 1,100 lines)

Boards: the behaviour behind Expanded, ExpandedTorrent, ExpandedError, ExpandedSharing,
ExpandedVideo. Prerequisite: 14a.

- The dock replaces `panes.rs`' Details pane: `DetailsView`, `OneDownload`, `segment_cells`,
  `Primary`, `DetailsAction` (with `ShowProgress`), `Shown`, `OneDownload`'s `can_show_progress` field,
  `show_details_pick`, `panes.rs`' own `status_word`, `app.rs`' `details_view` / `one_download`,
  `details_width` and its splitter (`chrome::Layout::DETAILS_GRIP`, `with_panes`' `details_w`),
  `settings.show_details`, the toolbar's Details toggle (`Cmd::ToggleDetails`,
  `ToolbarEvent::Toggle`, `chrome::ToolbarToggle` / `details(on)` and its test, `Icon::Details`
  "gx-sidebar" with its icon test and its `themeicons.rs` entry; `gx-window` too, drawn only by the
  pane), View → "Details pane", the bare `/show details` (`is_show_details`, its arm and tests;
  baseline.ps1's `main-details`), `settings.details_width` with its tests, the `list.rs` tests that
  use `panes::details_width` / `with_panes(…, Some(d))`, `details_cmd`, `panes::shown`,
  `panes::one_download`, `panes::details_pane`, `panes::dragged_width`, `app.rs`' `fn details`,
  and their tests go.
- **The right part's structure** (behaviour, so here): Info first with the rows of the Info rows
  table per kind and state; Connections for a running file; Files, Peers and Trackers for a torrent
  in every state; no tab row with Info alone; the chosen tab kept as the subject changes, falling
  back to Info where it doesn't exist. Drawn with plan 13's painters until 14e.
- **The dock's state:** one `Progress` (its window code untouched until 14d) held outside
  `self.progress`, in a new `dock: Option<Progress>` field, so it is never painted as a viewport
  and neither `close_finished` nor `finished_windows` drops it. It gets the same per-frame feeding
  as the windows (`limit`, `keep_sharing`, `queue`, `main_queue`, `host`, `tray`, `main_shown`);
  its `Action`s route as the windows' do, except that `Close` and `Cancel` close the dock (Cancel
  still cancels the download) instead of retaining on `self.progress`, and `Hide` can't come from
  it. It follows the subject rule in Selection; if a progress window is still open for the same
  download (a hidden-in-tray start, until 14d), the dock uses that window's `Progress` instead of a
  second one. F6 gains the dock. The row drops its primary's hover command while its dock is open,
  and the row menu flips above its row rather than cover the dock.
- **When done's first choice:** until 14f it keeps today's label "Show the Done window" and opens
  the Done window; between 14d and 14f it does nothing (interim, no release); 14f renames it Notify
  me.
- **Until 14e:** the dock paints with `progress_view.rs`' painters at their current fixed widths
  inside the pane (left aligned, no stacking, no animation); 14e gives it its geometry and look.
  From 14c the dock takes at most 62% of the list pane's height and scrolls inside; the list keeps
  the rest.
- **The Torrent submenu goes here**, with the `torrent` tab of `/show menu:` (removed and refused)
  and `Cmd::TorrentFiles` with its handler, which only that submenu built: the dock's Files tab
  replaces it (Torrent files also stays reachable from Properties).
- **Drag-out:** the dock header's name reuses `progress_view::name_row` (the Done window's drag
  row, which draws `gx-grip`), so `name_row` and `gx-grip` stay after 14d; the dock's reason line
  for a gone folder uses `dialogs::folder_gone_text`, made `pub(crate)`.
- **Tray items:** from 14c, `TrayCmd::ShowDownload` shows and activates the main window, then
  selects the row and opens its dock.
- **When done per download:** today a download's choice lives in its window (`Progress.when`,
  `when_by_hand`, `force`, set inside the painter, read by `close_finished` with
  `shows_done_window`). It moves to a map in `App` keyed by download id (not saved, as today): the
  painter sends a new `Action::WhenDone { choice, force }`, which the dock and the remaining windows
  both route to the map, and `Progress` stops keeping `when` / `when_by_hand` / `force`; the
  painter reads the map's (choice, force) as input to draw the dropdown, and `Progress::new` loses
  its `show_complete` argument.
  `close_finished` and `shows_done_window` read the map; a download without a hand-chosen entry
  follows the global default (`show_complete` until 14f renames it), which `follow_show_complete`
  now applies to the map's entries not chosen by hand.
- **Starts:** `start`'s three-way `show` (14a) is assigned per caller: new for Download File
  Info's Start now, Add URL, the extension's hand-off, a single-link batch, `adopt_early`, the
  video, gallery and debrid adds, `add_torrent` (Add torrent's Start now; none when `add.quiet`),
  `finish_stopped` (Download File Info's start over after a stop),
  and the duplicate-file choice's "otherwise resume it" (`open_or_resume`); resume for
  `Cmd::Resume`, Redownload and `progress::Action::Resume`; none for queue, scheduler, remote and
  paired-device starts and for the app's own restarts (`start_early`, `network_adapter_tick`,
  `limit_restart_tick`, `check_limits`). The two direct `Progress::new` pushes for an
  already live download (`adopt_early`, `open_or_resume`) open the dock instead. A new start selects its row and opens the dock when the
  main window is shown (in front, behind other windows or minimized; it does not raise the window),
  instead of opening a progress window, whatever `show_progress` says (that setting now only gates
  the hidden case, and becomes the flyout's in 14f). A Resume or Retry from the list (hover, menu,
  dock, the bar, `Cmd::Resume`'s `start(id, true)`) keeps the selection and the dock where they
  are. While hidden in the tray, a new download keeps today's progress window until 14d (then it
  shows only in the list, until 14f). Queue, scheduler, remote and paired-device starts (`show =
  false`) do neither. Enter and a double-click on an unfinished row open the dock.
- The dock's commands: the primary per the state table (its Stop asks the can't-resume confirm at
  the button); a finished download's Open and "More ways to open <name>" as two plain buttons in
  the header's Tab order (14e draws them as one split button); a finished download's reading uses `done_view` until 14e; the Done window's Open menu, moved-file
  state, notice line and drag-out per the overlap table (`poll_dragged_out` follows the move as
  today). Options' duplicate-file choice "If existing file is complete, show download complete
  dialog; otherwise resume it" becomes "If the existing file is complete, select it in the list;
  otherwise resume it", and its handler selects the row and opens its dock.
- `/show dock:<state>[:<tab>]`: states running, torrent, video, error, expired, done, done-nomain,
  moved, folder-gone, torrent-done, notice, merging, helper, joining, plus
  `Look::ALL`'s nine (stopped, unknown-size, waiting, finishing, checking, sharing, webpage,
  service, cant-resume); tabs info, connections, files, peers, trackers; and `/show
  list:<scene>+dock:<state>[:<tab>]` for the boards with a list behind the dock, added by
  whichever of 14b and 14c merges second.
- Docs: the `docs/*.md` pages about the Details pane, its toolbar toggle and View → Details pane.
- Tests: the primary command per state; the dock's subject; showing a hidden row from outside the
  list (view, type, Find and Show finished each hiding it); Esc order; When done survives moving
  the dock, is shared with an open window through `Action::WhenDone`, and is honoured by
  `close_finished`; the sampler only for the dock's download; a shown
  or minimized window gets the dock, not a window; a Resume over several selected rows keeps the
  selection; the dock's Stop on a can't-resume download asks; the dock's primary with no main file
  and with a missing file; the tab set per kind and state, the chosen tab kept across subjects and
  its fallback; the Info rows per kind and state; a torrent's Down/Up limit controls send
  `Action::UploadLimit` as today; each `start` caller's show value.

## 14d · The progress and Done windows retired (behaviour, about 1,300 lines changed, nearly all deleted)

Prerequisite: 14c. Hidden-in-tray starts and completes have no window between 14d and 14f; they
show in the list (interim, no release). The tray's "Downloads in progress" items open the list
with that download's dock.

- Remove the progress-window and Done-window branches (the functions stay for their other work):
  the per-kind starts behind `start(id, show)` (file, video, gallery, debrid/remote, torrent) stop
  pushing a window; `adopt_early` keeps adopting a download Download File Info started early (move
  or start over, start, stop for later) and loses its Done-window push; `open_or_resume` keeps
  14c's duplicate-file rule; `open_item` keeps Enter, double-click, `Cmd::Open` and finished files
  (`dialogs::open_download`) per 14c's Enter rule, and the tray's ShowDownload no longer raises a
  progress window (14c already made it open the dock); `/show progress` goes. Remove the Done window's
  sites (`self.complete.push(complete_box(i))`), `complete_box`, `dialogs::Complete` (minus what 14c
  moved out; `done_files` and `dialogs::dragged_out` stay),
  `shows_done_window`, the Done window's call of `done_view` (`done_view` itself stays until 14e),
  `finished_windows` (`close_finished` then runs at once for every id in `finished`), the
  `finishing` field, `SHOWN_WHOLE`, `progress_view`'s `DONE_W`, `DONE_EDGE`, `DONE_BUTTON_H`, the
  `self.progress` list and its painting loop (the dock's `Progress` lives in `dock`),
  `Progress`'s window code (merge-cost rule 1), and their tests.
  `themeicons.rs`: `gx-grip` stays, redescribed as the dock header's drag handle (`name_row`).
- The old `/show progress:<tab>` names (status, details, limit, menu, done, ...) are removed and
  refused; the scripts' `@complete:` take (not an app `/show` name) is removed from the scripts.
- Update what used them: `tools/lab/progress-shots.ps1`, `tools/lab/docs-shots.ps1` (the
  `@complete:` take, the "progress" window entry, the progress-title and complete-dialog
  handling), `design/graphite/source/baseline.ps1` (progress:*, @complete), `tools/shots/shots.toml`
  (`@complete:` and "progress" takes; the `@download:` takes keep Download File Info and lose only
  the progress window that followed Download now).
- `tests/minimized_clock.rs` waits for `"window opened: complete-3"`, which no longer happens: 14d
  adds a log line when a download completes ("download complete: <id>") and the test waits for
  that instead.
- Tests: no code path opens a progress or Done window; old `/show` names are refused.

## 14e · The dock's look (look, about 1,200 lines)

Boards: Expanded, ExpandedTorrent, ExpandedError, ExpandedSharing, ExpandedVideo, and the dock on
Main, Light and Narrow (stacked). Prerequisites: 14b, 14c and 14d (14e removes `done_view`, which
the Done window calls until 14d, and makes `progress_view.rs`' geometry runtime, which the progress
window reads until 14d).

- The header, the left part's readings and strip, the graph, the right part's tabs, Info rows and
  tables (their look; their structure is 14c's), the stacked layout below 900 points, the rise animation, the new tokens; `progress_view.rs`'
  geometry as runtime values (merge-cost rule 3); the dock's own Done reading replaces `done_view`,
  which goes with `paint_state`'s Done path.
- Accessibility: the region's name, the strip's progress value and label, the graph's summary, tabs
  as tabs, tables as tables (Info alone: a group named "Info"), Close details named, the split
  Open's two parts named, Info's buttons named "Open folder: <path>" (Saved to) and "Copy
  address" / "Copy magnet link" (From, with the full address as its tooltip).
- Tests: the stacked layout below 900 points; segment widths at the dock's widths; the primary-command
  rule replaces `only_a_states_main_action_is_filled`.

## 14f · Flyout, notifications, taskbar, When done (behaviour, about 1,000 lines)

Boards: the behaviour behind Flyout, FlyoutDone, FlyoutError. Prerequisite: 14d.

- **The flyout window:** borderless, always on top, never activated when it opens by itself (a
  `show = true` start while the main window is hidden in the tray, with the checkbox on), so it
  never takes focus from the program in front. A new tray menu item "Downloads" (a new `TrayCmd`)
  opens it activated: it takes the keys (Tab, Enter, Esc closes), in the order Close, then each
  row's name and command buttons, then Open the list, then the checkbox. A click inside a self-opened
  flyout activates it; from then on it behaves as one opened from the tray (keys, Esc, its
  can't-resume confirm's Esc, closing on losing activation). It closes on ×, on Open the
  list, on Esc or losing activation when activated, and when the main window is shown. Rows: a
  download joins the flyout's set when it starts while hidden and stays there (running, stopped,
  finished or failed) until the flyout closes; on close the stopped, finished and error rows leave
  and the set keeps only rows still running. Opened by itself it shows the set; opened from the
  tray, every running download plus the set's rows not yet cleared. It reopens by itself on the
  next such start.
- `settings.show_progress` becomes `show_flyout` ("Show this when a download starts", on by
  default); Options → Downloads' `Customize "Download progress" dialog` Edit..., its sub-window
  (`Sub::Progress`) and `/show options:progress` go.
- **Notifications:** the tray icon's balloon (`Shell_NotifyIcon`, `NIM_MODIFY` with `NIF_INFO`, next
  to `win32::tray_icon_tip`), no new dependency. Its click arrives at the tray-icon crate's window
  as the crate's callback message with lParam `NIN_BALLOONUSERCLICK`, so `win32.rs` subclasses that
  window (`SetWindowSubclass`, already used there) and filters on that callback message; the app
  remembers the download of the last balloon (Windows shows one at a time). Grabbit's code never
  sets `NOTIFYICON_VERSION_4` (14f checks the crate's source too) and the plan doesn't change that
  (it would change the lParam layout the crate parses), so the keyboard reaches the flyout through
  the tray menu's "Downloads" only; the "Downloads in progress" items stay beside it. No tray icon,
  or an id the shell has not confirmed: no balloon (the flyout row still shows). Errors always
  notify.
- **Taskbar:** `win32::taskbar_progress` gains a state (normal, error, none) in its cache key and
  signature (`TBPF_ERROR`); its one caller in `app.rs` passes error while any download is in Error
  (loaded ones included), with a full bar when nothing runs. Hidden: the tray tooltip names the error.
- **When done:** "Show the Done window" becomes Notify me. `settings.show_complete` becomes
  `notify_complete`, When done's global default: on means Notify me, off means Do nothing. Do
  nothing skips the complete notification only; the flyout row still shows. Options → Downloads'
  "Show download complete dialog" becomes "Notify me when a download completes"; `headless.rs`
  (sets it false) follows the new name; `tests/wake_timer.rs` renames its key to
  `"notify_complete": false` (it is off on purpose); `tests/minimized_clock.rs` drops its
  `"show_complete": true`.
- `/show flyout:<state>` (running, finished, failed, stopped, sharing, empty, cant-resume,
  done-nomain, moved).
- The flyout's Stop asks the can't-resume confirm inside the flyout.
- **Until 14g:** the flyout draws its rows and footer plainly with the existing chrome widgets in
  a 384 px window at the bottom-right of the primary work area (its rows already scroll past the
  work area's height less 96 px); 14g gives it its look and places it above the tray.
- Docs: the `docs/*.md` pages about Options → Downloads and the tray menu.
- Tests: notifications fire whether the window is shown or hidden, and before a system action; the
  flyout's row set (by itself: hidden-only `show = true` starts; from the tray: running plus
  uncleared; a stopped row; a torrent that finishes and shares; finished and failed rows cleared
  on close; a waiting start counted in the footer); the Tab order when activated; the flyout's Stop on a can't-resume download asks; the flyout's named button with no
  main file and with a missing file; one notification per complete or error, for the right download; Do nothing skips
  the complete notification only; the taskbar state mapping and its cache; the When done mapping;
  `show_flyout` and `notify_complete` defaults.

## 14g · The flyout's look (look, about 600 lines)

Boards: Flyout, FlyoutDone, FlyoutError. Prerequisites: 14f and 14b (the glyph painter).

- The panel (384 px), header, rows with the glyph, the highlighted finished, sharing and error
  rows, the can't-resume confirm inside the flyout, the empty state, the scrolling rows, the
  footer, light and dark, placed above the tray's corner of the screen it is on.
- Accessibility: the dialog's name, row and button names as in the design (the keyboard order is
  14f's).
- Docs: the remaining `docs/*.md` pages that mention the progress window or the Done window, and
  the help pictures that show the list, the progress window or the Done window, retaken once, in
  14g's PR after its look is in.

## How to build it (few builds, same checks)

Builds are the slow step on this PC and only one may run at a time, so the seven parts are built in
three batches: about 6 full builds in all instead of 14 or more, with every check below still run.
Estimate: 3 to 4 working days.

| Batch | Parts | Why together |
| --- | --- | --- |
| A | 14a, 14b, 14c | the model, its look and the dock; 14b and 14c both stand on 14a |
| B | 14d, 14e | the windows retired, then the dock's look (14e needs 14d) |
| C | 14f, 14g | the flyout's behaviour and its look |

1. **Before anything is built:** save dev's `target\debug\grabbit.exe` (with `grabbit-cli.exe`,
   `grabbit-labserver.exe`) aside; it gives every "before" picture. Run `git config rerere.enabled
   true`. Delete leftover `target-12x` / `target-13x` folders if they exist (15 GB floor on E:).
2. **Writing:** one worktree per part (00's naming), stacked where a part needs another (14b and
   14c on 14a; 14e on 14d; 14g on 14f). Each runs `cargo check -p grabbit-app` only, with its own
   `--target-dir ../target-14x --config profile.dev.debug=0` (never a shared one: it corrupts), and
   filtered tests while writing (`cargo test -p grabbit-app --lib -- <filter>`). Checks take turns,
   one at a time.
3. **One integration build per batch:** the main checkout (its existing `target\debug`) hosts a
   `ui/14-int` branch that merges the batch's parts. One full `cargo test --workspace
   --no-fail-fast`, `cargo clippy --all-targets -D warnings`, `cargo fmt --all --check`, and the
   extension's `node tools/extension/test.mjs`. Every failure and every audit finding of the batch is
   fixed there in one pass, then one verification build, which is also the "after" exe. This plan
   touches shared code (`View`, the list file, `start`), so the full suite always runs here; only
   the in-between checks are filtered.
4. **Overlap:** while batch A's integration build runs, batch B is being written; fresh auditors
   read each part's diff while the next part is written, so their findings join the batch's fix
   pass instead of costing a build each.
5. **Screenshots:** "after" exes from an app-only build (`cargo build -p grabbit-app --bin grabbit
   --manifest-path <worktree>\Cargo.toml --target-dir <main target>`, about a minute), copied aside
   at once (a shared target keeps only the last). All of a batch's pictures come from one scripted
   run of the `/show list:`, `dock:` and `flyout:` scenes; look at them before the PRs open (real
   pictures find bugs read-only audits miss). Debug builds only; release (LTO) builds only for a
   release.
6. **PRs:** one PR per part, as 00 requires, opened from the part branches with the batch's fixes
   folded in. Merge in order; for the batch's last PR, check that `git diff` with the integration
   tree is empty, so `dev` equals what was tested. Remove each worktree and its target folder once
   its PR is pushed.

## Checks (every part)

00-conventions' checks 1-8 (keyboard pass, screen reader, Interface size 100/150/200%), the
external audit loop until APPROVED, screenshots of every board's state before and after, light and
dark. After each part, `python tools/upstream-sync/sync.py status --fetch`: any newly conflicting
upstream commit is noted in the PR and the ledger. Line counts above are changed lines, deletions
included, each under 00's limit of about 1,500; a part that grows past it while being built is
split along its bullets (`ui/14a1-…`, `ui/14a2-…`) before it opens.

## Website follow-up (not in this plan's scope)

The website's feature pages and pictures show the progress window, the Done window and the category
tree; a website PR after 14g rewrites those lines and retakes their pictures.

## Definition of done

- [ ] 14a-14g merged into `dev`, each audited until APPROVED
- [ ] Every row of "Overlap with plan 13" is done
- [ ] Every board on the canvas matches the app at 100%, light and dark; known differences are
  listed in each part's PR
- [ ] An old list file (with a tree `view` and a `columns` layout) loads
- [ ] No code path opens a progress window or a Done window; their window code is gone
- [ ] A category can still be deleted (Options → Save to); every command of today's row and tree
  menus has a place or a stated removal
- [ ] ROADMAP (the plan 14 item, the upstream-357 item, the Graphite item) and CHANGELOG lines per
  part; docs, help pictures and the Themes help page's icon list updated; PLAN.md's Progress ticked
