---
name: Categories
title: Download categories by file type
headline: Every file in its folder, without asking.
line: Downloads sorted by type into folders of their own, with the finished and the failed ones one click away.
lede: Grabbit files each download by its type, music with music and programs with programs, each category with a folder of its own. Tabs over the list show what runs, waits, failed or is finished.
description: Categories in Grabbit: each file type in its own folder, finished and failed downloads at a glance, and categories of your own.
group: organising
order: 130
since: 0.1.0
shot: /assets/screens/main-light.webp
shot_alt: The main window: the tabs All, Active, Waiting, Errors and Finished over the download list, and a download's details under it
where: Options → Save to
help: download-list.md#categories
---

## Every file finds its folder

A download falls into a category by its file type: **General**, **Compressed**, **Documents**,
**Music**, **Programs** or **Video**, and torrents into **Torrents**. Each category has its own
folder inside your Downloads folder, so a ZIP file lands in `Downloads\Compressed` and a film in
`Downloads\Video` without you choosing.

Pick another folder in **Download file info** and, by default, it becomes the category's folder
from then on. **Options → Save to** shows each category's file types and folder in one place.

## Finished and unfinished, at a glance

Tabs above the list sort it by what each download is doing: **All**, **Active**, **Waiting**,
**Errors** and **Finished**, each with its count, and **Sharing** while a torrent shares. The
**Type** button beside them narrows any tab to **Web files**, **Videos** or **Torrents**.

![The main window: the tabs over the list, the Type button, the downloads and the chosen one's details](images/help/main-window.webp)
*The tabs and the Type button choose what the list shows.*

Grabbit opens where you left it, with the same tab and type shown.

## Make your own

**Options → Save to → New** makes a category for what you collect, say **Books** for `EPUB MOBI`:
a name, the file types separated by spaces (`*` allowed) and a folder. Change it later with
**Edit...**, or remove it with **Delete**. The files stay where they are.

![Options on its Save to page: a category, its file types and its folder](images/help/options-save-to.webp)
*Options → Save to: each category's file types and folder.*

## The built-in ones are yours too

<!--@coming 0.5-->

**Compressed**, **Documents**, **Music**, **Programs** and **Video** can be renamed, given other
file types or deleted, like your own. A renamed category keeps its folder. Deleting one asks what
happens to its downloads: move them to **General**, or take them off the list. Their files stay
either way.

Changed your mind? **Options → Save to → Restore the built-in categories** brings them back as
they came, and leaves your own categories alone. **General** and **Torrents** still change only
their folder.
