# The download list

[← Back to docs index](README.md)

Every download, finished or not, has a row in the list. The tabs above it and the **Type** button
choose which rows you see.

The strip under the list says how many downloads it shows and how many are selected, and while
downloads run, how many and how fast in all (the tray icon's tip says the same). When the list
is empty it says why, with the one thing to do about it: the first time, **Paste a link** and
**Get the browser extension**; a search that hides every download, **Clear search**; only
finished downloads while **Show finished downloads** is off, that switch; a tab with nothing in
it, **Show everything**.

At the right above the list, a small label says how fast everything downloads together and how long
the longest one still takes (**Idle** when nothing runs); point at it to read it as a sentence.

Grabbit opens where you left it: the window's place and size, the tab and the type you were
looking at, the sort and the columns.

## Tabs and types

- **All** — everything, in groups: what is downloading or stopped, what shares, what failed,
  what waits, what is finished.
- **Active** — downloading and stopped downloads.
- **Sharing** — finished torrents still sent to other peers; the tab shows only while one is.
- **Waiting** — downloads waiting in a queue (or for the download limit) for their turn.
- **Errors** — downloads that failed.
- **Finished** — complete downloads.

Each tab says how many downloads it holds. **Type** narrows every tab to **Web files**,
**Videos** or **Torrents** (**All types** again shows them all); its menu says how many of each
there are. The search in the title bar narrows further, and the strip then says how many it
shows of how many.

The ring before a name shows its state at a glance:

| Ring | What it means |
|---|---|
| Green, closing | Downloading; it closes as the file comes in. A short arc that goes round: the size isn't known. |
| Grey, with a square | Stopped, closed as far as it came. |
| Dashed | Waiting for its turn. |
| Red, with an exclamation mark | It failed. |
| Green, with an arrow up | Finished, and shared with other peers. |
| A grey disc with a tick | Finished. |

On hover or when selected, a row adds a note: where it comes from, how far it stopped, how many
peers a torrent has, the queue it waits in or the folder a finished one is in. A failed one always
says **Error:** and why; point at it to read a long reason whole. At the row's end are its own
commands, such as **Stop**, **Resume**, **Retry**, **Open** and **Open folder**, and **More** (the
three dots), its menu. Point at a command to read its name.

## Columns and sorting

| Column | What it shows |
|---|---|
| **Name** | Its state's ring, the file's name and its note. |
| **Transfer rate** | The current speed (a sharing torrent's: what it sends, "up"). |
| **Time left** | While it downloads. |
| **Size** | The file's size, when the server told it. |
| **Added** | When you added it: the time for today, else the date. |

- **Sort:** click a column title. Click it again to reverse the order. **Name** and **Time left**
  start A to Z and shortest first, the others largest or newest first. Downloads with no speed or
  no time left come last either way. In **All**, each group is sorted on its own. **View → Arrange
  files** does the same from the menu.
- **Display options** (at the right, above the list): **Comfortable** or **Compact** rows; which
  of **Transfer rate**, **Time left**, **Size** and **Added** show; and **Show finished
  downloads** (off keeps **All** to work in progress; **Finished** still lists them).
- In a window narrower than 900 points, **Size** and **Added** fold away, and beside a wide
  details pane **Time left** and **Transfer rate** can too (Display options says so); a sort by one
  of them goes by **Name** until it shows again.

## Categories

Each download falls into a category by its file type: **General**, **Compressed**, **Documents**, **Music**, **Programs** or **Video**. Torrents have their own **Torrents** category. Each category has its own folder, by default inside your Downloads folder (`Downloads\Compressed`, `Downloads\Video` and so on; General uses `Downloads` itself).

Categories are set in **Options → Save to**:

- **New** — make your own, for example **Books** for `EPUB MOBI`. Give it a name, the file types (separated by spaces, `*` allowed) and a folder.
- **Edit...** — change its name, its file types and its folder. General and Torrents only change their folder. A renamed category keeps its folder; a built-in one keeps its name until you rename it.
- **Delete** — remove a category, your own or a built-in one (not General or Torrents). Grabbit asks what happens to its downloads: **Move its downloads to General**, or **Remove its downloads from the list** (a download that is running moves to General instead). Their files stay where they are either way. From then on, files of its types go to another category that has them, or to General.

To bring the built-in categories back as they came, with their names, file types and folders, use **Options → Save to → Restore the built-in categories**. Your own categories, General and Torrents stay as they are.

## Dropping links and files

Drag a link from a browser (or a page's text with links in it) onto the list to add it: one
link opens **Download file info**, several open **Link grabber** to choose which to add. Drop a
`.torrent` file to add the torrent, or a list of addresses (`.txt`, `.ef2`) to import it. The
list is outlined while something you can drop is over it.

Right-click the list's blank space for **Add new download...**, **Select all**, **Arrange files**
and **Delete completed**.

## Opening a download

- A click on a row selects it; the **Details** pane, when it is on, shows the download.
- **Double-click** or press **Enter**: a finished download opens its file (its folder when it has
  no one main file, or the file was moved or deleted); an unfinished one shows its progress window.
- **Alt+Enter** always opens **Properties**.

The right-click menu (also **Shift+F10**, the Menu key, or a row's **More**) starts with what the
download needs most: **Stop** while it runs, **Resume** when stopped or waiting, **Retry** or
**Refresh download address...** after an error, **Stop sharing** for a sharing torrent, **Open**
when finished. Then **Open folder**, the queue items (**Add to queue**, or **Move to queue** and
**Remove from queue**), **Copy address** (**Ctrl+C**; a torrent has **Copy magnet link** instead),
**Open with...**, **Move/Rename...**, **Redownload**, **Verify checksum...**, **Extract**,
**Properties**, **Delete** and **Delete with files**. A running download can't be deleted: stop it
first (a sharing torrent can).

With two or more downloads selected, a bar over the end of the list says how many and offers what they
allow together: **Stop**, **Resume**, **Stop sharing**, **Remove from queue**, **Add to queue**,
**Delete** (the ones not downloading) and **Clear the selection**. The right-click menu then acts
on all of them too.

Stopping a download whose server can't resume asks first, beside the **Stop** you pressed: **Keep
downloading** (also **Esc**) or **Stop anyway** (it would start over from the beginning).

## Properties

**File properties** shows a download's type, status, size and folder, its address, your description, the page it came from (**Referer**), where its server is ([country and round trip](connections-and-speed.md#where-the-server-is), as its last run saw them) and a login for the site. **Last try** and **Result** tell you how its last attempt went.

- **Move** — move a finished file to another folder, or choose another folder for a download that hasn't started.
- **Address** — for an unfinished download, you can paste a new address here. See [Resume a broken download](guide-resume-broken-download.md).
- **Open** — open the file.

![File properties: the file's name, address, folder, size, status and description](images/help/properties.webp)
*File properties: change the address or the folder of a download.*

**Move/Rename** (**Ctrl+M**) moves or renames the file of a finished download, or of one that hasn't started yet. With several downloads selected it asks for a folder and moves them all there, each under its own name.

## Details pane

**View → Details pane**, or **Details** at the end of the toolbar, shows a pane beside the list with the selected download. The same again hides it. It is off at first.

The pane shows the download's icon and name, how far it is, and 8 cells that fill as each eighth of the file comes in. While it runs, and after it stopped in this session, the cells say how many connections it has (a video or a torrent shows none). When its size is known, they also say how much of it has come, for example 57.96 MB of 92.00 MB. Below them come **Status**, **Transfer rate** and **Time left** (while it runs), **Can resume**, **Save to**, **Address** (never with its password), **Queue** and **Last try date**, each when it has a value. The figures change as the download runs.

Its buttons are **Resume** or **Stop**, **Open folder** (greyed until the download is finished, though the right-click menu always offers it; a torrent's folder is there while it downloads) and **Show progress window** (greyed for a finished download). A download that failed because its link expired, or because the server refused it (403) or says it is gone (410), also gets **Refresh download address...** above them: it opens the page the link came from and **Properties**, where you paste the new address.

With nothing selected the pane says **Select a download to see its details**; with several, how many they are and their total size.

Drag the pane's edge by the list to make it wider or narrower. It is never wider than half the window, keeps the list at least 200 points wide when the window has room, and Grabbit remembers the width. When that leaves the list narrower than 900 points, its **Size** and **Added** columns fold away.

## Verify checksum

Many sites publish a checksum next to the download. Right-click the download, choose **Verify checksum...** and paste it. Grabbit reads MD5, SHA-1, SHA-256, SHA-512 and CRC32. A finished file is checked at once; an unfinished one is checked when its download ends. Grabbit then says **The file matches** or **The file does NOT match**.

## Selecting several downloads

- **Ctrl+click** adds or removes one download.
- **Shift+click** selects every download up to the one you click.
- **Drag on blank space** to draw a box around downloads.
- **Ctrl+A** selects all.
- **Shift+Up / Shift+Down** makes the selection longer or shorter.

**Resume**, **Stop**, **Delete** and the queue commands then act on all the selected downloads. The other commands need one download. The full list of keys is in [Keyboard shortcuts](keyboard-shortcuts.md).

## Finding a download

Type in the **Find** field in the title bar (**Ctrl+F** takes you there): the list keeps only the downloads whose name has what you typed, and the status bar says how many it shows. **Enter** or **F3** selects the next match, **Shift+F3** the one before; **Esc** clears the field. When nothing matches, the list says so and offers **Clear search**. Its funnel searches descriptions and addresses too; the tabs and **Type** narrow the list by state and kind. Step by step in [Find a download in a long list](guide-find-in-long-list.md).

Typing the start of a name while the list has the focus jumps to the first download whose name starts with it.

![The Find field in the title bar, the list narrowed to what it matches](images/help/find.webp)
*Type in Find (Ctrl+F): the list keeps the matches.*

## Deleting downloads

Select one or more downloads and press **Delete**, click **Delete** on the toolbar, or choose **File → Delete**. Grabbit asks first:

- **Also move the file to the Recycle Bin** — unticked every time the question opens. Tick it to remove the files too: a finished download's file goes to the Recycle Bin, where you can restore it from. For an unfinished download (the box then says **Also delete the file from disk**), this deletes the part downloaded so far; with both kinds selected, the box says **Also delete the files (finished ones go to the Recycle Bin)**. When finished downloads are among the ones you delete, the question says how many finished files go to the Recycle Bin. A torrent's files are deleted, not moved, and the question says how many finished torrents' files it deletes. Leave it unticked to take the downloads off the list and keep the files.

  Windows decides what the Recycle Bin takes: on a network or removable drive without one, or for a file too big for it, Windows may delete the file outright. A file Windows won't move (open in another program, or with a path longer than 260 characters) stays where it is, and Grabbit names it.
- **Don't show this dialog again** — Grabbit stops asking: **Delete** then only takes downloads off the list and keeps their files. To be asked again, tick **Options → General → Confirm before deleting downloads**.

Click **Yes** to delete, or **No** to keep everything.

**Shift+Delete** (or **Delete with files**) opens the same question with the box already ticked, for that time only. It always asks, even after **Don't show this dialog again**: Grabbit never removes a file from the disk without asking. The box is never remembered: the next **Delete** starts unticked again.

After deleting, the next download in the list is selected, so you can press **Delete** again.

A download that is running isn't deleted. Stop it first. When running downloads are among the ones you select, the others are deleted and Grabbit says how many running ones it kept: in the question, or in the status strip for a few seconds when the question is turned off.

**Delete completed** on the toolbar (or **Downloads → Delete completed**) removes every finished download from the list, with the same question. Their files stay unless you tick **Also move the files to the Recycle Bin** in that question.

![Confirm deletion of downloads, with Also move the file to the Recycle Bin](images/help/delete-confirm.webp)
*Tick Also move the file to the Recycle Bin only if you want the file gone too.*

## Next steps

- [Watch a download's connections →](connections-and-speed.md)
- [Put downloads in a queue →](queues-and-scheduler.md)
- [Find a download in a long list →](guide-find-in-long-list.md)
