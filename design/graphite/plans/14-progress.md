# Plan 14 progress

Status of `14-download-list.md`, as of 2027-01-01. Goal set for this round: section A of "How to
build it" (batch A: 14a, 14b, 14c).

| Part | Status | Where |
| --- | --- | --- |
| 14a The list's model | Code, tests and docs complete, all automated checks pass; audit approved (round 5); merged into `dev` (PR 136) | `docs/14-plan`, commits `5f27da562` and `eecd9b8fe` |
| 14b The list's look | Code, tests and docs written; audit approved (round 13); merged into `dev` without a PR, its pictures not taken | `ui/14b-list-look`, on `eecd9b8fe` |
| 14c The details dock | Code, tests and docs complete, all automated checks pass; audit approved (round 14); committed on `dev` without a PR, its pictures not taken | `dev`, on `c4f40659b` |
| 14d to 14g | Not started (batches B and C) | |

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

## Differences from the plan's process

- One branch (`docs/14-plan`) instead of `ui/14a-list-model` in its own worktree; no
  `target-14x` folder was made (disk: 61.8 GB free on E:, `target` 3 GB).
- Dev's "before" exe not saved aside yet; `git config rerere.enabled` not set.

## Next steps

1. Batch B (14d, 14e), then batch C (14f, 14g).
2. One integration build for batch A: workspace tests, clippy, fmt, extension tests.
3. External audit (the `claude` CLI is installed) on each part's diff; fix all findings in one
   pass; one verification build.
4. Screenshots light and dark, before and after; PRs per part.
