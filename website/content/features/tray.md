---
name: Notification area
title: Run in the notification area: start hidden, download in the background
headline: Out of the way. Still downloading.
line: Starts with the computer in the notification area, and shows what you download in a small window there.
lede: Grabbit can start with your computer and wait in the notification area, its window closed and its downloads running. What you start meanwhile shows in a small window over it.
description: Grabbit starts with your computer in the notification area, shows running downloads in a small window there, and uses little memory.
group: app
order: 310
since: 0.5
shot: images/help/options-general.webp
shot_alt: Options on its General page: start with the system, the clipboard, browser integration and the browsers Grabbit takes downloads from
where: Options → General
help: getting-started.md#the-tray-icon
---

## Starts with the computer, without getting in front

Tick **Launch Grabbit on startup** in **Options → General** and Grabbit starts
when you sign in, hidden, its icon in the notification area. Its downloads, queues, the
**Scheduler** and downloads from the browser all run from there. Click the icon, or start Grabbit
again, and the window opens as usual.

The option is off until you tick it. A [portable copy](portable.md) can't start with Windows, since that needs the registry, so
the option is greyed there.

## A small window for what you start

Start a download while Grabbit is hidden, from the browser say, and a small **Downloads** window
opens beside the notification area, without taking the keyboard from the program you are in. It
shows how far each one is, its speed and the time left, with **Stop**, **Resume**, **Open** and
**Open folder**, or what to do about one that failed.

![The small Downloads window: a finished file with Open and Open folder, two downloads coming in with Stop, what waits, and Open the list](images/help/tray-downloads.webp)
*The small window over the notification area: what finished or failed first, then what is coming in.*

**Downloads** in the tray icon's menu opens it with every running download. Untick **Show this when
a download starts** at its foot and it stays closed until you ask for it.

## Told when it is done

When a download finishes or fails, a Windows notification says so, whether the main window is
hidden or not. Click it to see the download in the list. **Options → Downloads → Notify me when a
download completes** turns off the one for finished downloads.

## Minimize goes to the tray as well

With **Minimize to the notification area** on in **Options → General** (it is on by default),
Minimize hides the main window in the notification area instead of leaving it on the taskbar.
Closing the main window does the same: Grabbit keeps running until you choose **Tasks → Exit** or
**Exit** in the tray menu.

The tray menu also has **Add new download...**, **Add batch download...**, the **Speed Limiter**, the
**Scheduler**, the main download queue and **Options**.

## Light while it waits

Hidden in the notification area, Grabbit hands the memory it isn't using back to the system.
Task Manager's **Memory** for Grabbit drops from about 50 MB to under 10 MB there, and Grabbit gives
memory back again every 10 minutes while it stays hidden.

## Where there is no tray

All of this needs the notification area to show Grabbit's icon. Without one (Explorer not running),
Grabbit starts minimized instead, closing the window quits Grabbit, and **Minimize to the notification
area** is greyed.
