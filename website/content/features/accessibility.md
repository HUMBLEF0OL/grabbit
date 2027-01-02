---
name: Accessibility
title: Accessible download manager: screen readers and full keyboard use
headline: Every window, from the keyboard. Read aloud.
line: Works with Narrator and NVDA, and everything can be done from the keyboard, menus and dialogs included.
lede: Grabbit works with screen readers such as Narrator and NVDA, which hear what each control is and its state. Everything can be done from the keyboard, with the keys most Windows programs use.
description: Grabbit works with screen readers (Narrator, NVDA) and from the keyboard alone: menus, dialogs, the download list and a download's details.
group: app
order: 350
since: 0.2.2
shot: images/help/main-window.webp
shot_alt: The main window: the menu bar, the toolbar, the paste bar, the tabs over the download list and a download's details under it
where: Help → Keyboard shortcuts
help: keyboard-shortcuts.md
---

## Screen readers know what is on screen

Every window of Grabbit, its dialogs and menus included, tells a screen reader what each control is,
its name and its state. The download list reads each download's name, status and size, so you
know what is running and how far it has got without looking.

The help names Windows' screen readers, Narrator and NVDA.

## No mouse needed

The keys are the ones Windows users already know. **Ctrl+N** adds a download, **Ctrl+F** finds
one, **Enter** opens it and **Alt+Enter** shows its **Properties**. **F10** or **Alt** opens the
menus, and the underlined letters run their items. **Shift+F10** or the **Menu** key opens the
selected download's menu. **Tab** moves between the paste bar, the tabs above the list, the list and a
download's details, **F6** from one part of the window to the next, and **Left** and **Right** change
the tab.

In dialogs, **Tab** moves between controls, the arrows go through radio groups and tab strips,
**Ctrl+Tab** changes tabs, and typing a name jumps to it in any list or drop-down. The paste
bar's address and **Save as** keep a history you can walk with **Up** and **Down**, and the Scheduler's
calendar works from the keyboard.

## The keys are written down

Every menu shows each command's keys beside it, and **Help → Keyboard shortcuts** lists them
all. The [keyboard shortcuts](keyboard-shortcuts.md) page has the same list, window by window.
Focus rings appear when you use the keyboard, and the focus moves on, or comes back, when a
button greys itself or Escape closes a drop-down, so **Tab** never starts over at the top.

## Every row, and easier to read

<!--@coming 0.5-->

The menu bar and every right-click menu read as menus whose items can be run. In the download
list and the lists in dialogs, screen readers reach rows out of view too (in a list of more than
300, the 300 around the view), each with its place ("12 of 40"), and lists such as Download video's
qualities and Add torrent's files read with their names and ticks. A window shows its contents the first time a screen reader reads it, and a
drop-down's choice can be set by its text. In dark mode, grey notes and error texts have the
4.5:1 contrast WCAG asks for. A theme file with `contrast = "high"` draws every edge and text in
stronger colours (see [themes](/themes.html)). **View → Interface
size** makes every window larger, from 100 % to 200 % on top of the system's display scale,
with **Ctrl +**, **Ctrl −** and **Ctrl 0** in the main window and its dialogs, as in a browser; a window larger
than the screen scrolls the rest.
