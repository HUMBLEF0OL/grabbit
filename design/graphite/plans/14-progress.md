# Plan 14 progress

Status of `14-download-list.md`, as of 2027-01-02. Goal set for this round: section A of "How to
build it" (batch A: 14a, 14b, 14c).

| Part | Status | Where |
| --- | --- | --- |
| 14a The list's model | Code, tests and docs complete, all automated checks pass; audit approved (round 5); merged into `dev` (PR 136) | `docs/14-plan`, commits `5f27da562` and `eecd9b8fe` |
| 14b The list's look | Code, tests and docs written; audit approved (round 13); merged into `dev` without a PR, its pictures not taken | `ui/14b-list-look`, on `eecd9b8fe` |
| 14c The details dock | Code, tests and docs complete, all automated checks pass; audit approved (round 14); committed on `dev` without a PR, its pictures not taken | `dev`, on `c4f40659b` |
| 14d The progress and Done windows retired | Done: checks pass, audit approved in round 10; merged into `dev` (`50d194397`), its pictures not taken | `ui/14d-windows-retired`, on `5993835de` |
| 14e The dock's look | Done: checks pass, audit approved in round 11; committed on `dev` (`925e38493`), its PR pictures not taken | `ui/14e-dock-look`, on `c970ddc33` |
| 14f Flyout, notifications, taskbar, When done | Done: checks pass, audit approved in round 13; committed on `dev` without a PR, its pictures not taken | `ui/14f-flyout`, on `925e38493` |
| 14g The flyout's look | Done, audited (4 rounds, approved); not merged | `ui/14g-flyout-look`, on `f03535d95` |

## 14a, bullet by bullet

| Plan bullet | Status |
| --- | --- |
| `View` / `TypeFilter`, membership, counts in one pass | Done (`views.rs`) |
| Saved state: `saved_view`, `type_filter`, `list_sort`, `row_density`, `list_columns`, `show_finished`; `columns` out of `ListFile` / `Loaded` / `encode` / `save` | Done; old list file test passes |
| Remove the tree, its fields, settings, menu, commands, `/show` names, `confirm_queue_delete`, `delete_queue` | Done |
| Options → Save to → Delete (polled request, `DeleteCategory` confirm, draft takes only the category change) | Done (`take_delete`, `categories_from`) |
| Five columns; chooser, drag, resize, filters and Find's Status/Source chips gone; funnel lit by options only; "N of M" counts Find | Done |
| View → Arrange files: the five columns, sets `list_sort` | Done |
| 900-point fold: Size and Added fold, "hidden at this width", sort falls back, tabs scroll with the selected one in view | Done |
| Row menu by state, multi-row menu, closes on scroll, Torrent submenu kept at the end | Done |
| "On double-click" removed with its setting, icon entries, test probes | Done (probes switched to `show_finished`) |
| Can't-resume confirm with the bar's count rule | Done as a dialog; placing it at the pressed Stop is 14b |
| Plain drawing of the new controls until 14b | Done |
| Dock subject drives the Details pane until 14c; Enter on an unfinished row still opens the progress window | Done |
| F6 | Done, as the plan: toolbar, paste bar, header, list, selection bar, title bar (arrows, Enter, Space; Down opens a menu) |
| Tab rotation rewritten (Header, Type, Display, Sort, List, Bar) | Done |
| Blank-space menu loses Clear all filters | Done |
| Main-file cache on a worker (at load, on Complete, on dock open and Enter) | Done |
| Find Next uses the reveal rule | Done, test rewritten |
| `start`'s `show` three-way (`Show::New`, `Resume`, `None`) | Done (both still open the progress window until 14c) |
| Sort, groups, fallback, Show finished, empty views, selection clearing, bar union, Delete for one and several | Done |
| Shot tooling (`main_shots.ps1`, `baseline.ps1`, `shots.toml`) | Done |
| `themeicons.rs`: dead icons out, kept ones redescribed | Done; also removed `gx-minus` (Remove from queue now draws `cat-queues`, as the plan's Icons says) |
| Docs pages | Done; on 2027-01-01 also keyboard-shortcuts, options, torrents, adding-downloads, overnight guide and Help → Keyboard shortcuts, which still described the tree and the old columns |
| ROADMAP (plan 14 item, upstream-357 item), CHANGELOG, PLAN.md 14a-14g lines, ledger | Done |

## 14a tests

Written and passing: every view's and type's membership, counts with a type and with Show
finished off, sort defaults and fallback, the fold at 899 and 900, groups in All, empty values
last, the pill's values, hover commands and primary by state, the bar's union, empty states,
reveal rule, Added's text, the defaults, old list file loads, Arrange files, Display options,
Find Next, `/show details`, refused `/show` names, Tab and F6 rotation, the Sort toolbar's keys
and names.

Added 2027-01-01 (`row_rules_tests` in `app.rs`, `chrome.rs`, `panes.rs`): the dock's subject
under each gesture; a row hidden by Find, the view, the type, Show finished or its state; the
multi-row menu item by item; a row in the selection acting for all of it; Del and Shift+Del; the
queue items and the synchronization-queue rule; Start sharing; Resume for a finished gallery;
Refresh download address and Retry by state; the can't-resume answers; a category deleted from
Save to, then Save; F6's toolbar and title bar. None of 14a's tests is left to write.

Added after the audit's first round: the Details pane's button for its own download; the Sort
toolbar's keys at its own stop; sharing only where it applies; an unattended add leaving the list
as it is; F6 from the search field; a mixed selection's queue items; the draft not dirty after a
category's deletion; Find Next opening the dock.

## Audit of 14a

Round 1 (independent, read only): changes requested, no blocker, 9 to fix and 14 small ones. All
9 are fixed: the Details pane's button acted on the whole selection; the Sort toolbar kept its
keys after the stop moved; Stop and Start sharing changed torrents they don't apply to; paired
device and RSS adds moved the view, Find, the selection and the dock; Open folder looked at the
disk on the window's thread, was greyed on unfinished rows and took the clicked row's folder for
several; no Add to queue for a selection partly in queues; a deleted category made the Options
draft unsaved; Find Next didn't open the dock. An RSS rule's torrent also opens no progress
window now.

Round 2 (another independent reader, read only): round 1's fixes confirmed; changes requested, 3
to fix, all fixed: deleting a category hid the draft's unsaved ones (from round 1's fix); the
list had no keys after the selection bar went away with them; a failed download resumed from its
duplicate question left Errors with its selection. Its stale comments are gone too.

Round 3 (a third reader, read only): round 2's fixes confirmed; changes requested, 1 to fix,
fixed: a new download started while Waiting is shown left it, unselected (the same cause as the
resumed duplicate, in the six places that add downloads; each now shows it after its start).

Round 4 (a fourth reader, read only): round 3's fix confirmed in the six; changes requested, 1 to
fix, fixed: the same for a download started early behind Download File Info (`adopt_early`,
`finish_stopped`). For 14c: two more new starts don't show their row yet, as its "Starts" bullet
says (`handle_command` without a dialog, a single link through `add_many`).

Round 5 (a fifth reader, read only): **approved**, nothing to fix. Two small ones left: an early
download that finishes in the moment it is being stopped for its new name loses its selection,
not its row; `/show menu` doesn't show a hidden row first. A possible file loss it saw in the same
code is older than 14a and has a task of its own.

Of the small ones, left on purpose:

- The selection bar's buttons are not folded in a very narrow list, and the counts are made more
  than once a frame (14b draws the header and the bar anew).

- A greyed Delete in the row menu doesn't say "Stop it first": menu items have no reasons yet
  (14b). The Delete key and the selection bar say it.
- The Details pane leaves the list 200 points, less than its columns need: 14c replaces the pane.
- `/show context` closes its menu when it first has to scroll to its row: `main_shots.ps1` asks
  twice.

Fixed on the way: a right-click (and More) opened or moved the dock; Stop/Start sharing ran on a
torrent another action was busy with; `main_shots.ps1` waited for the old window title.

## Checks run on 14a (2027-01-01, on the code round 5 approved)

- `cargo fmt --all --check` and `cargo clippy --workspace --all-targets -- -D warnings`: clean
- `cargo test --workspace --no-fail-fast`: 1539 pass, none fails (35 ignored: they open windows)
- `node tools/extension/test.mjs`: 86 checks pass
- `cargo build --release`: builds
- The window looked at (`main_shots.ps1`: plain, context, empty) in light and dark, and at
  Interface size 150 and 200 in light; "before" pictures taken from dev

Keys are tested through the window's own frames (`row_rules_tests`). Not run: a keyboard and a
screen-reader pass by a person.
Take the PR's pictures with `main_shots.ps1 -Work C:\Users\Public\GrabbitShots`: a finished row's note shows its path.

For 14b: with a file gone, the row menu shows Enter beside the greyed Open, not beside Open
folder, which Enter runs; a failed row reads "Error  Error: <reason>" while the plain state word is drawn beside
the note.

## 14b, bullet by bullet

| Plan bullet | Status |
| --- | --- |
| The ring glyph, a painter of its own | Done (`glyph.rs`); an unknown size's arc turns only while it is drawn and Windows wants animations |
| Rows 38 / 30, notes, columns, groups with a rule, hover commands as icons, More | Done (`list.rs`); rows have their own places now (the rules), the list scrolls by points |
| Header (tabs, Type, pill, Display options), selection bar, empty views | Done (`listbars.rs`); Display options is a popover, no menu |
| Row menu right-aligned at its row, flips over it; Type under its button, the bar's queues over theirs | Done (`chrome::place_at`) |
| Can't-resume confirm at the Stop pressed | Done; still a window while Options' page has the list's place |
| Menu reasons ("Stop it first"), Delete in red, menus named, Enter beside what Enter does | Done (`chrome::MenuFace`) |
| Accessibility: grid, rows with a value, commands named with their download, tabs, status, dialog | Done, tested on the AccessKit tree |
| `/show list:<scene>` | Done (`listscene.rs`), all eleven; the made-up rows are only drawn: no command that changes anything runs, nothing of a scene is saved |
| Docs, ROADMAP, CHANGELOG, `themeicons.rs` | Done |
| Shot tooling | `main_shots.ps1 -Extra` takes `list-<scene>` |

Beyond the plan: beside a wide Details pane (until 14c) Time left folds below 540 points, Transfer
rate below 440, and below 360 a row keeps only More; a value column is as wide as its longest
value, so "Nov 19, 2025" isn't cut.

## Audit of 14b

Each round is a fresh, read-only `claude` CLI run on the whole diff.

Round 1: changes requested, no blocker, 6 to fix and 3 small ones, all fixed: a scene's rows could
go into a real queue; `list:narrow` changed the saved window size; the keys didn't go back to
Display options after the mouse; Display options ran past a low window; Stop's question opened at
the row when Stop was the bar's; the tabs said "pressed", not "selected"; a greyed item's key was
read as its reason; a scene's end moved the focus; stale comments.

Round 2: changes requested, 1 to fix and 3 small ones, all fixed: when the download asked about
ended before the answer, the others that were to stop went on; the narrow scene shown twice kept
its own size as the user's; Display options stayed open behind Options' page; Add to queue never
said its menu is open.

Round 3: changes requested, 2 to fix and 2 small ones, all fixed: an arrow key could leave an open
popover for the paste field; closing Stop's question always gave the list the keys; the narrow
scene lost a maximized window; placeholders in this file.

Round 4: one small defect, fixed: Display options' button could reopen its popover after the
window's width had moved it.

Round 5: two small ones, both fixed: a debrid torrent's ring didn't show the service's progress;
a screen reader's click could open a menu or Display options beside Stop's question.

Round 6: three small ones, all fixed: the search's dropdown could stay open beside Display options
the same way; a stopped download of unknown size had the value 0 % for screen readers; a test's
comment on the wrong test.

Round 7: 1 to fix and a small one, both fixed: a drag on the selection bar started a selection box
in the list under it, and the row under it was lit; a date could still be cut, the month with the
most letters not being the widest.

Round 8: two small ones, both fixed: the selection bar came up over the row Shift+Down had just
gone to; Interface size's 100% had its key read as part of its name.

Round 9: one, from round 8's fix, fixed: that scroll also ran while a selection box was dragged
over the last rows, which flickered.

Round 10: **approved**, nothing to fix in 14b. It named an older defect, fixed as well: a
right-click at the very end of the list that ended the selection bar could close its own menu.

Round 11, on that last fix: changes requested, both fixed: the click that closed the menu could land
on another row, the list moving back under it (now the list never moves back by itself: the bar's
room goes as the user scrolls out of it); 14a's row in this file was out of date.

Round 12: one small one, from the same rule, fixed: with its room still there, the bar could come
up over the row just picked.

Round 13: **approved**, nothing to fix.

Run on the finished code: workspace tests (1565 pass, 0 fail, 35 ignored), clippy with warnings
denied, fmt, the extension's tests (86 pass); pictures looked at in dark and light, at 100, 150 and
200 %. Not run for 14b: a keyboard and a screen-reader pass by a person; the PR's pictures.

Measured beside the audits: a frame with 5,000 rows takes 60 ms in an unoptimized build (3 ms with
100), not timed in a release build; Graphite's text and error inks are at least 4.5:1 on the list,
menus and the selected row (the row's inks are raised to that where they are drawn).

## 14c, bullet by bullet

| Plan bullet | Status |
| --- | --- |
| The Details pane, its toggle, View item, settings, `/show details`, `gx-sidebar`, `gx-window` and tests removed | Done; old settings files still load |
| The right part: Info's rows by kind and state, Connections, Files / Peers / Trackers, no tabs with Info alone, the tab kept with its fallback | Done (`dock.rs`), drawn with plan 13's painters |
| The dock's state: one `Progress` outside `self.progress`, fed as the windows' are, shared with an open window | Done (`dock_view`, `feed`, `progress_action`) |
| F6 and Tab through the dock; Escape closes it, then clears the selection; Enter opens it on its command | Done |
| The row drops its primary's hover command; its menu flips rather than cover the dock | Done |
| At most 62 % of the list pane, scrolling inside | Done |
| The Torrent submenu, `Cmd::TorrentFiles`, `/show menu:torrent` | Gone |
| Drag-out from the header, the gone folder's line | Done (`dialogs::drag_out`, `dialogs::gone_text`) |
| Tray items show the main window and the dock | Done |
| When done by download (`App::when_done`, `Action::WhenDone`) | Done; one not chosen by hand follows `show_complete` as it is, so `follow_show_complete` has nothing left to apply and is gone |
| Starts by caller: new, resume, none | Done; a window opens only while the main one is hidden in the tray |
| Open and its menu, Open file without a main file, a moved file | Done (`dialogs::Opens`, shared with the Done window) |
| Options' duplicate choice reworded, selects the finished one | Done |
| `/show dock:<state>[:<tab>]`, `/show list:<scene>+dock:<state>[:<tab>]` | Done, 23 states; `main_shots.ps1 -Extra` takes `dock-<state>[-<tab>]` |
| Docs, ROADMAP, CHANGELOG, `themeicons.rs`, ledger | Done; the pages' progress-window pictures stay until 14d |

Beyond the plan: a click opens the dock only once it can't become a double-click (0.3 s), so a
double-click's second press lands on the row of the first; with the dock open, at once.

Tests added: the dock's wait and its room; Enter and Escape; F6 and Tab both ways; its command for
its download alone; Stop's question at its button; When done kept by download; one `Progress`
shared with a window; Resume for several and a new start; a finished duplicate; the tab kept and a
torrent's upload limit; Open folder on a gone folder; the row menu off the dock; every scene with
every tab; starts by main window and setting, and what each caller of `start` asks
it to show (not run: a local torrent's, by its rule alone, as adding one writes to the data
folder; the early start behind Download File Info and the network adapter's, both none); in `dock.rs`, the tabs, Info's rows, the
header's buttons and the body's height.

## Audit of 14c

Each round is a fresh, read-only `claude` CLI run on the whole diff.

Round 1: changes requested, 4 to fix and 2 small ones, all fixed: after Move/Rename Open used the
file's old place until a new look; a double-click with a shorter dock open could land on another
row as the dock grew; a download shown while Options covers the list showed nothing (the page now
goes when nothing in it is unsaved, else the status strip says where the download is); a download
that finished behind Download File Info had no Done window with the main window shown; a few texts
and comments; no test of what a video, a gallery and a torrent start with.

Round 2: round 1's fixes confirmed; changes requested, 3 to fix and 3 small ones, all fixed: a
mouse press on the dock's command took the keys from the list; the arrow beside Open opened its
menu again instead of closing it; help pages that still named the Torrent submenu or the progress
window; Delete and Ctrl+C did nothing from the dock's buttons; the other callers of `start` had no
test; three comments.

Round 3: changes requested, 3 to fix and 4 small ones, all fixed: a limit typed in the dock was
lost when the dock scrolled (controls were keyed by their place on screen; in a scrolled pane they
are now keyed by their place in it); Ctrl+V did nothing from the dock's buttons; a help page's way
back to a hidden progress window; When done ignored for a download that finished behind Download
File Info; a window hidden in the notification area could come back hidden; the speed graph read 0
while the dock was out of sight; comments on the removed pane.

Round 4: round 3's fixes confirmed; changes requested, 1 to fix and 1 small one, both fixed: the
list jumped back to the dock's row when the dock grew by itself (its download started) after the
user had scrolled away; a comment. A test for its one unconfirmed point found a defect, also fixed: a
limit typed in the dock was lost by a click straight on another row, or whatever else took its box
away before it was left.

Round 5: changes requested, 1 to fix and 2 small ones, all fixed: that last fix set a limit typed
in a progress window at every digit, and still lost one typed in the dock once another program
was in front; a help page's progress window for a video from the browser.

Round 6: changes requested, 1 to fix and 2 small ones, all fixed: When done's open list stayed
open for the next download in the dock (a drop-down not drawn is now closed, and this one is keyed
by its download; so is where a table of the dock is scrolled to, found beside it); the dock
leaving a download set a limit half typed in its progress window; a limit typed in the dock was
lost when Options opened from the tray.

Round 7: round 6's fixes confirmed; changes requested, 1 to fix and 2 small ones, all fixed: Enter
held on a row pressed the dock's command again and again; When done lost when a download finished
behind Download File Info starts over under another name; Keyboard shortcuts' Tab line (and the
help page on adding downloads, found beside it).

Round 8: round 7's fixes confirmed and no fault in how it works; changes requested for 3 small
ones, all fixed: the torrents help page on when its tabs are filled and where Recheck files is,
and a comment.

Round 9: no fault in the earlier fixes; changes requested for 2 small ones, both fixed: a screen
reader's click on a row didn't open the dock; closing the dock didn't give the keys back to its
row after a Ctrl+click on another.

Round 10: changes requested, 1 to fix and 2 small ones, all fixed: Escape closed the dock without
giving its row the keys when another part of the window had them; two help pages that still sent
the reader to the Status column; a comment.

Round 11: no fault in how the dock works; changes requested for 3 small ones, all fixed: a row
didn't tell a screen reader that its details are open, nor which region they are (the plan's Row
accessible name); a help page's way back to a hidden progress window; two comments.

Round 12: no fault in how the dock works; changes requested for 2 small ones, both fixed: the rows,
now said to be expanded or collapsed, didn't answer a screen reader's Expand and Collapse; two
comments.

Round 13: changes requested for 2 small ones, both fixed: the dock closed by a screen reader left
the keys in a text field that had them, and, closed while its Stop asked, left them nowhere after
the answer.

Round 14: approved, nothing found.

After it, one change outside the app's own use: `/show dock:`'s row is scrolled into sight again
(round 4's fix had left a finished one's out of the picture), with a test.

Checks of 14c, run one at a time:

- `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`: clean
- `cargo test --workspace --no-fail-fast`: 1556 pass, none fails (35 ignored: they open windows)
- `node tools/extension/test.mjs`: 86 checks pass
- The window looked at (`main_shots.ps1`, dock states) in light and dark

Not run for 14c: a keyboard and a screen-reader pass by a person; a release build; Interface size
150 and 200; the PR's pictures.

## 14d, bullet by bullet

Laid down by file, each site by name, then done in this order.

| Plan bullet | Where | Status |
| --- | --- | --- |
| No start opens a window; `start`'s `show` stays for 14f's flyout | `app.rs`: `start`, `start_video`, `start_gallery`, `start_torrent`, `start_remote` | Done |
| No finish opens one; `close_finished` runs at once for every finished id | `app.rs`: `complete_box`, `shows_done_window`, `finished_windows`, `finishing`, `App::complete`, `adopt_early` | Done |
| The windows' list, painting loop and `/show progress[:<tab>]` | `app.rs`: `App::progress`, `open_window`, `close_window` | Gone; the names are refused |
| `Progress` minus its window code; its data functions kept by name | `progress.rs` | Done |
| The window's layout and the Done window's (`DONE_W`, `DONE_EDGE`, `DONE_BUTTON_H`) | `progress_view.rs` | Gone; `done_view` and `name_row` stay for the dock |
| `dialogs::Complete`, its footer and the notice kind of window | `dialogs.rs` | Gone; `look_done`, `done_targets`, `main_file`, `Opens`, `drag_out`, `dragged_out` stay |
| Hide to the notification area: `take_hide_asked`, `HIDE_ASKED`, `SC_HIDE_TO_TRAY`, its `WM_SYSCOMMAND` arm, `thin_frame`'s `hide_item` | `win32.rs`, `winui.rs` | Gone, with the `ui-to-tray` icon |
| `gx-grip` redescribed | `themeicons.rs` | Done |
| A log line when a download completes | `app.rs`, `tests/minimized_clock.rs` | Done ("download complete: <id>") |
| Shot scripts | `docs-shots.ps1`, `baseline.ps1`, `shots.toml`, `showcase.ps1`, `upd-win.ps1`, `docs-shots.yml` | Done; they take the dock's scenes |
| Ledger, ROADMAP, CHANGELOG, PLAN.md, help pages' text | | Done; the pages' pictures and captions came with 14g, as planned |

Beyond the plan:

- `tools/lab/progress-shots.ps1` is removed, not updated: `/show dock:video`, `dock:torrent` and
  the other scenes show the same states with made-up downloads, so its yt-dlp, its swarm and
  their steps in `docs-shots.yml` are not needed.
- The Escape that cancels a drag out of the dock no longer closes the dock (the Done window had
  that guard, `win32::dragging_out`; the dock had none).
- The progress window's Cancel, which stopped a live recording without saving it, has no heir:
  the dock's Stop saves it, as the list's does.
- `winui::join_buttons` has no caller until 14e draws the dock's split Open with it; it is kept,
  marked as unused.
- `dialogs.rs`' message for a file dragged away says "out of its details".

Until 14f: "Show the Done window" in When done, "Show download complete dialog" and "Show download
progress dialog when a download starts" in Options keep their names and show nothing; the help
pages say so.

Tests added or changed: no start and no finish opens a window, by setting, main window hidden or
not, and caller of `start` (the app's own window pass is run and its windows counted); `/show progress[:<tab>]` refused; an early finish shown in the list, and its When done used
once; Escape during a drag; a look at a gone file and folder; the Open menu following a moved
download; the dock's filled button. Removed with their code: the windows' layout, footer, title
and tray tests.

## Audit of 14d

Each round is a fresh, read-only `claude` CLI run on the whole diff.

Round 1: changes requested, no fault in how the app works, 4 to fix and 5 small ones, all fixed: the
browser test of the quality menu still waited for a progress window; two help pictures' rings
would have circled the row's folder button; three help pages' text; `/show progress` still in the
automation API's description; a torrent's reading without its details, used by the compact window
alone; a test that could not fail; a helper without a caller; comments, README, the website's text
and two ROADMAP items that still named the windows.

Round 2: no fault in how the app works; 1 to fix and 4 small ones. The one to fix was checked and is
not so: it held that the help pictures' rings can't find "Open garden-plans.pdf" for the invisible
marks round a file's name, but the app leaves those out of what it tells UI Automation, and
`make.py`'s own look-up finds both buttons in a real capture. The small ones are fixed: the
progress window's Cancel missing from the CHANGELOG, an unused function not recorded, comments,
the icon counts in ATTRIBUTION.

Round 3: no fault in how the app works; changes requested for 3 small ones, all fixed: comments whose
"progress window" or "Download complete" ran over two lines; 14c's ledger line on `App::start`;
the design folder's copy of the removed icon.

Round 4: no fault in how the app works; changes requested, 1 to fix and 2 small ones, all fixed: the
test that `/show progress` is refused looked for everything but a window; a help page's line and
two comments.

Round 5: no fault in how the app works; changes requested for 2 small ones, both fixed: no test saw a
finished download's When done run from the app's own poll (one now downloads a file from the lab
server and sees it); a comment's example name in `baseline.ps1`.

Round 6: no fault in how the app works; changes requested for 3 small ones, all fixed: a line of the
video help page, one of ATTRIBUTION, and gap G4's pictures. Every text file was then searched for
the windows' names, across line breaks too.

Round 7: no fault in how the app works; changes requested for 3 small ones, all fixed, two of them
older than 14d: `export_icons.py` refused names only the prototype draws (it skips them now, and its
run took the 10 icons the app had dropped before out of the design folder too, so the two sets are
the same); `baseline.ps1` waited for the app's old name; two tests were named after the windows.

Round 8: changes requested for 1 small one, fixed: a comment's "compact block". The search the
auditor couldn't finish was done by hand: 14d leaves no icon or theme key without a use.

Round 9: changes requested for 1 small one, fixed: a help page put the speed graph beside the
progress; it is under it. The rest of that section was compared with the dock's picture.

Round 10: **approved**, no findings.

Checks: `cargo fmt --all --check` and clippy (`--workspace --all-targets -D warnings`) clean;
workspace tests 1547 pass, 0 fail, 35 ignored (the app's 802, the other crates' 745); the ignored
`minimized_clock`, on the real app, passes; the extension's 86 checks pass.

Not run: `e2e.mjs` in real browsers (its quality-menu case changed), the docs-shots workflow, a
keyboard and screen-reader pass, a release build. The PR's pictures are still to be taken.

## 14e, bullet by bullet

Laid down by file before the code, from the canvas' source (`Main.dc.html`, its `expandedView` and
the `dock` markup) and the plan's Left part, Right part and Info rows tables.

**Geometry** (`dock.rs`, `Geo`, worked out each frame from the pane's width; the constants
`LEFT_W`, `RIGHT_X`, `RIGHT_W`, `STRIP_W`, `TABLE_W`, `EDGE + ...` go):

| | 900 points and wider | narrower (`views::folded`) |
| --- | --- | --- |
| Left part | the width less 40, 36 and 440 | the width less 40 |
| Right part | 440, 36 after the left one | as wide, 18 under the left one |

A painter gets its column's origin and width. The right part is a `winui::Place` of its own, so a
control keeps the keys and what is typed in it while the window is resized, also across 900.

| Plan bullet | Where | Status |
| --- | --- | --- |
| Geometry as runtime values; `Glide`'s frames take the strip's width (`BAR_WIDTH` goes) | `dock.rs`, `progress_view.rs`, `progress.rs` | Done |
| The header, 40 high: the name, its note (the host for an error), the command as a quiet named button (accent, or grey for Stop and Stop sharing), Close details at 28 | `dock.rs`, `winui.rs` (`ButtonKind::Quiet`, `QuietAccent`) | Done |
| Open and "More ways to open" as one split button | `dock.rs`; `winui::join_buttons`, its divider seen on quiet buttons too | Done |
| The left part: reading, detail and right side on one line, the strip with round ends, the reason, by the state table; `Phase::Done` a state like the others | `progress_view.rs`: `StateView`, `state_view`, `paint_state`; `done_view` and the Done path go | Done |
| The strip's label by the table | `StateView::label` | Done |
| The graph: an area in the accent, its caption and limit over it, its summary | `graph` | Done |
| Tabs, Info's rows (26 high, 6 apart; the folder and the address as buttons; Limit and When done on one row each), framed tables with their header row, commands under them on a line that wraps | `tabs`, `fact_rows`, `table`, `tab_table`, `torrent_commands` | Done |
| Stacked below 900 points | `Geo` | Done |
| The rise: 28 points up and in, 0.26 s, once as the dock opens; none with `animation_time` 0, nor for a scene | `dock::rise`; `app.rs`: `Dock::opened`, `paint_dock` | Done |
| Tokens: the strip's are there since plan 13 (`strip.error`, `strip.error.hatch`, `strip.accent`), the warning ink too (`warning`) | no new ones; Retrying uses `warning` | Done |
| Accessibility: tabs in a tab list, tables with rows, heads and cells, Info alone a group, buttons named with their path | `dock.rs`, `progress_view.rs` | Done |
| Tests: stacked at 899 and not at 900; segments at the dock's widths; the primary-command rule | `dock.rs`, `progress_view.rs`, `app.rs` | Done |
| Docs, ROADMAP, CHANGELOG, PLAN.md, ledger | | Done |

Plan 13's states without a row in the table keep their readings; the word that stood beside the
name has no place in the new header, so it goes where the state's line is: an unknown size "No time
estimate" at the right and why as its reason; finishing, joining and checking name the step as the
right side or the reason; a web page reads "Got a web page".

Chosen where the plan left it open: a waiting download that has bytes in keeps its grey strip
("Waiting at 41%"); a torrent's "Remember for this file" has a row of its own, as Down and Up fill
theirs; a torrent's dock no longer says which limit holds it (the plan gives the graph's limit to
files and videos); the graph's summary says the mean of the last minute's readings; the
connections' count is not written over their table, and what a failed download kept is grey, not in
the accent (both as the mock has them).

## Audit of 14e

Each round is a fresh, read-only `claude` CLI run on the whole diff (Read, Grep and Glob only).

Round 1: changes requested, 1 to fix and 9 small ones, all fixed. The one to fix: nothing read
Windows' "Animation effects", so the rise (and a row's turning ring) went on with them off;
`theme::set_animations` follows it now. The rest: "Recording..." said twice before its first block,
a help page, comments.

Round 2: 6 small ones, all fixed: a magnet link without its files yet said 0 KB/s; a torrent tab's
commands lost the keys as its table grew; the folder couldn't be copied; the height was short for
one frame when a download has a reason; a comment; the ledger.

Round 3: 4 small ones, all fixed: Ctrl+C on the folder's button copied the folder too; "&" left out
of names for screen readers; a test that could not fail; help pages.

Round 4: 3 small ones, all fixed: ids changed as the rise ended; a long name hid its note; comments.

Round 5: 5 small ones, all fixed: a tick box's "&"; room for a scroll bar that isn't drawn; the
CHANGELOG; a help page; a heading.

Round 6: 1 to fix and 2 small ones, all fixed. The one to fix: the detail, what is at the row's end
and the note were painted only, no longer told to screen readers; every text of the dock is now,
the Server row too (and where else it shows). A waiting download of unknown size said 0 %.

Round 7: 2 small ones, both fixed: a help picture's ring, an icon's description.

Round 8: 5 small ones, all fixed: a long reason's lines without a test, "Open file" not underlined,
what a failed download kept being grey not recorded, comments.

Round 9: 1 small one, fixed: the theme keys' descriptions without their uses in the dock.

Round 10: 1 small one, fixed: a comment.

Round 11: **approved**, no findings.

Checks on the approved code: `cargo fmt --all --check` and clippy (`--workspace --all-targets
-D warnings`) clean; the workspace's tests, one crate at a time to spare the computer's memory, 1565
pass, 0 fail, 35 ignored (the app's 820, the other crates' 745); the extension's 86 checks pass.
Pictures of the dock's scenes looked at: light and dark, Interface
size 100, 150 and 200 % (stacked).

Not run: the ignored tests on the real app, a keyboard and screen-reader pass by a person, a release
build. The PR's before-and-after pictures are still to be taken.

## 14f, bullet by bullet

Laid down by file before the code, from the plan's 14f section and its "The flyout" and "Taskbar
and notifications" states.

| Plan bullet | Where | Status |
| --- | --- | --- |
| The flyout's window: 384 wide, at the bottom right of the primary work area, always on top; opened by itself it isn't activated, from the tray's "Downloads" it is; closes on ×, Open the list, Esc, losing activation, the main window shown | `flyout.rs`; `app.rs`: `App::flyout`; `tray.rs`: `TrayCmd::Downloads` | Done |
| Its rows: joined by a start that isn't quiet while hidden, kept until it closes; from the tray every running download too; errors, finished, then start order | `flyout::Flyout` (`started`, `close`, `ids`), `flyout::order` | Done |
| Title, rate, commands, footer | `flyout::{title, commands, waiting}` (pure), `App::flyout_view` | Done |
| Stop on a download that can't resume asks in the flyout | `flyout::draw`, `App::flyout_event` | Done |
| Notifications: the balloon posted by the tray's watcher thread, its click | `win32::{tray_balloon, on_balloon_click}`, `tray/watch.rs`, `App::notify` | Done |
| When done: Notify me; the system actions wait 2 s after a notification | `progress_view.rs`, `App::{close_finished, when_done}` | Done |
| Taskbar: normal, error, none | `win32::{TaskbarShows, taskbar_progress}`, `App::taskbar_shows`, the tray's tip | Done |
| Settings: `show_flyout`, `notify_complete`; Edit... and its window go | `settings.rs`, `options.rs`, `headless.rs`, two tests | Done |
| `/show flyout:<state>` | `listscene.rs`, `App::show_named` | Done |
| Tests, docs, ROADMAP, CHANGELOG, PLAN.md, ledger | | Done |

Chosen where the plan left it open: a start that waits opens the flyout too (its download is a
row once it runs); the two settings read their old keys, so a choice made before stays; a picture's
flyout (`/show flyout:`) leaves the main window as it is, and nothing in it runs; a retried
download keeps its place.

## Audit of 14f

Each round is a fresh, read-only `claude` CLI run on the whole diff (Read, Grep and Glob only).

Round 1: changes requested, 2 to fix and 6 small ones, all fixed. To fix: a start that failed before
it ran wasn't counted by its queue, which tried it again at each look, each time with a notification;
the countdown before turning the computer off wasn't drawn while the main window was hidden. The
rest: an end behind Download File Info answered Later was never told, nor before its system action;
Stop's question came back with its download's next run; a test that made the calls itself; comments.

Round 2: 3 small ones, all fixed: "Downloads" picked in the tray's menu could close a flyout that had
the keys; what ended while the flyout was closed stayed a row after the main window was shown; no
test of a torrent that finishes and shares.

Round 3: 3 small ones, all fixed: a download that ended while the main window was shown again came
back as a row at the next start; the help page and the CHANGELOG didn't say that several added at
once start quietly; a comment.

Round 4: 2 small ones, both fixed: a download that ended just as Download File Info cancelled it, or
started it over under another name, was told (and its When done carried out); 14e's row above.

Round 5: 1 small one, fixed: a very long name left no room for the reason in "Download failed".

Round 6: 1 small one, fixed: Options' note about queues stood under "Notify me when a download
completes", which a queue's downloads follow too.

Round 7: 1 small one, fixed: a download started over by Download File Info's answer waited for a pass
of the main window's UI, which doesn't come while it is hidden.

Round 8: 1 small one, fixed: `grabbit /show flyout:<state>` brought the main window back first.

Round 9: 2 small ones, both fixed: the flyout's footer lost the keys as its rows changed (a row's
second command too, as a scroll bar came); a comment.

Round 10: 1 small one, fixed: since round 7's fix a running queue could start a download at its old
name before its new one was given.

Round 11: 1 small one, fixed: a help page on the video button.

Round 12: 3 small ones, all fixed: a torrent's commands were greyed while an action ran on it, which
the dock doesn't do; two help pages.

Round 13: approved, no findings.

Checks on the approved code (2027-01-02): fmt, clippy on the workspace, every crate's tests (the app's
851), the extension's 86 checks; every `/show flyout:` picture looked at, light and dark. Not tried:
a real notification and the taskbar button's colour on a desktop.

## 14g, bullet by bullet

Laid down from the canvas' source (`Flyout.dc.html`, with `FlyoutDone` and `FlyoutError`, which
are its other states) and the plan's 14g section and "The flyout".

| Plan bullet | Where | Status |
| --- | --- | --- |
| The panel: 384 wide, the window's ground, rounded and edged by Windows 11, a hairline before it | `flyout::draw` | Done |
| The header, 48 high: Grabbit's mark, the title (13.5, semibold), the rate in figures, a quiet Close | `flyout::draw`, `winui::app_mark` | Done |
| Rows 54 high, a failed one 81 with its command on a line of its own; the glyph, the name (medium, a finished one regular and quieter), its line at 12.5; the row's wash under the pointer | `flyout::{lay, draw_row}` | Done |
| Commands without a face: Stop, Resume and Open folder as icons, Open and an error's named in the accent | `flyout::commands`, `progress_view::icon_button_as`, `ButtonKind::QuietAccent` | Done |
| Finished, sharing and error rows highlighted | `flyout::on_card`, `winui::card` | Done |
| The can't-resume question inside the flyout, as the list's (a filled Keep downloading, Stop anyway) | `flyout::draw_row` | Done |
| The empty state, the scrolling rows, the footer (75 high: what waits, Open the list, the check box) | `flyout::draw` | Done |
| Above the tray's corner of the screen it is on | `win32::taskbar`, `flyout::{tray_area, docked, beside, corner}` | Done |
| Accessibility: the names as 14f gave them, told of the same controls | `flyout.rs` | Done |
| Docs: the pages and pictures that showed the progress window, the Done window or the old list | `docs/`, `README.md`, `tools/shots/shots.toml` | Done |
| Tests: the corner for each side of the taskbar, one that hides by itself, the rows' heights and cards | `flyout.rs` | Done |

Chosen where the plan left it open: Resume is an icon as Stop is, which it takes the place of; the
row whose Stop asks is on a card too; two cards in a row are 4 apart; the colours are the theme's
own (the window's ground and `panel` for a card), no new ones; a taskbar that hides by itself is
left its room.

Known differences from the boards: Windows' corners (8) in place of 14, and its shadow; an error's
reason wraps in place of ending in "..."; Stop is the app's own icon (two bars); the check box is
the one every window has, in the text's ink; a title of all four counts is cut beside the rate
(whole under the pointer and to screen readers); the taskbar button is Windows' own.

## Audit of 14g

Done as 14f's.

Round 1: changes requested, 2 to fix and 2 small ones, all fixed. To fix: a line of an error's
reason as wide as the room was cut with "..." in the middle of the sentence; a taskbar that hides
by itself at an edge two screens share put the flyout on the wrong one. The rest: the icon commands
showed nothing under the pointer on a row lit by it; on Windows 10 the scroll bar covered the
window's edge.

Round 2: 1 small one, fixed: while a taskbar at an edge two screens share slid in or out, the
flyout could go to the other screen and stay there.

Round 3: 1 small one, fixed: a comment in the shot list. Its remark on what stays of a hidden taskbar
was taken up too: 1 to 4 pixels count, not exactly 2.

Round 4: approved, no findings.

On the approved code: clippy and fmt clean; the app's 855 unit tests and its two kinds of run test,
and every other crate's tests, one crate at a time (`fake_ytdlp`, 7 minutes
long, failed twice at low priority in a live recording's timed wait and passed at normal priority;
nothing it is built from changed); the extension's 86 checks,
the upstream sync's and the rename's; the shot list's check names only the four website pictures
kept for its own PR. The nine scenes were pictured light and dark, and some at 150 % and 200 %.
Not tried: the flyout over a real notification area (a taskbar at each side, one that hides, two
screens), Windows 10, a person's pass with the keyboard and a screen reader.

## Differences from the plan's process

- One branch (`docs/14-plan`) instead of `ui/14a-list-model` in its own worktree; no
  `target-14x` folder was made (disk: 61.8 GB free on E:, `target` 3 GB).
- Dev's "before" exe not saved aside yet; `git config rerere.enabled` not set.

## Next steps

1. The PRs' screenshots, light and dark, before and after.
2. The website's pages and pictures (their own PR, as the plan says); they still use the help
   pictures `list-categories` and `category-properties`, which nothing else does.
