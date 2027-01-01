# Plan 14 progress

Status of `14-download-list.md`, as of 2027-01-01. Goal set for this round: section A of "How to
build it" (batch A: 14a, 14b, 14c).

| Part | Status | Where |
| --- | --- | --- |
| 14a The list's model | Code, tests and docs complete, all automated checks pass; audit approved (round 5); not committed or merged | `docs/14-plan`, commit `5f27da562` and the working tree after it |
| 14b The list's look | Not started | |
| 14c The details dock | Not started | |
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
screen-reader pass by a person; the PR and its screenshots on `pr-shots` (once per batch, step 5).
Take those with `main_shots.ps1 -Work C:\Users\Public\GrabbitShots`: a finished row's note shows its path.

For 14b: with a file gone, the row menu shows Enter beside the greyed Open, not beside Open
folder, which Enter runs; a failed row reads "Error  Error: <reason>" while the plain state word is drawn beside
the note.

## Differences from the plan's process

- One branch (`docs/14-plan`) instead of `ui/14a-list-model` in its own worktree; no
  `target-14x` folder was made (disk: 61.8 GB free on E:, `target` 3 GB).
- Dev's "before" exe not saved aside yet; `git config rerere.enabled` not set.

## Next steps

1. Write 14b (glyph, rows 38/30, header, Sort toolbar, selection bar look, confirm at the Stop,
   accessibility, `/show list:<scene>`) and 14c (the dock) on top of 14a.
2. One integration build for batch A: workspace tests, clippy, fmt, extension tests.
3. External audit (the `claude` CLI is installed) on each part's diff; fix all findings in one
   pass; one verification build.
4. Screenshots light and dark, before and after; PRs per part.
