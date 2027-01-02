# Roadmap

What's done for version 1.2.0, what's being built, and what's planned.
Each item links to its issue, where the details and the discussion are. Released changes are in
[CHANGELOG.md](CHANGELOG.md). Ideas and bug reports are welcome in
[Issues](https://github.com/HUMBLEF0OL/grabbit/issues).

✅ done · 🔄 being built · 📋 planned · 🔍 looking into it · ⛔ dropped

## Version 0.5.0

Everything below ships together, in version 0.5.0.

### Done

- ✅ Menus on compositors that animate windows (Hyprland): no border and no slide-in, and going from
  title to title moves one window, so nothing fades; the reporter confirmed it
  ([#277](https://github.com/anefzaoui/misterdownloadmanager/issues/277))
- ✅ A very slow first window on Windows: MDM draws with Direct3D 12 by default and keeps it through
  a slow start ([#57](https://github.com/anefzaoui/misterdownloadmanager/issues/57))
- ✅ A crash on Linux as Download File Info opens
  ([#48](https://github.com/anefzaoui/misterdownloadmanager/issues/48))
- ✅ Linux on GNOME Wayland: right-click menus open where you click, and windows fit their buttons
  ([#29](https://github.com/anefzaoui/misterdownloadmanager/issues/29))
- ✅ Windows 11 Insider builds: no black band across the top of menus, the drop target, the
  progress window and the windows whose title bar MDM draws (the style themes); the reporter
  confirmed it ([#208](https://github.com/anefzaoui/misterdownloadmanager/issues/208))
- ✅ The progress window's Download status tab: as much room above its first row as below its
  last; where the server is says "this computer" or "the local network", each with its icon
- ✅ **View → Interface size**: every window larger, 100 % to 200 %, with Ctrl + / Ctrl − / Ctrl 0
  as in a browser; a window larger than the screen scrolls. Sharper text on Windows (part of
  [#262](https://github.com/anefzaoui/misterdownloadmanager/issues/262))
- ✅ Linux: Update now asks the package manager which package MDM is; a copy installed by
  another package manager (pacman) is left to the system's updates, with a plain message
- ✅ Linux: the .deb and .rpm install the browsers' host files for everyone and remove them on
  uninstall, so nothing is left in the home folders for Chrome, Chromium, Edge, Brave, Vivaldi and
  Firefox (the Snap too); the guide says what the AppImage and the tar.gz leave, and how to remove
  it ([#266](https://github.com/anefzaoui/misterdownloadmanager/issues/266))
- ✅ Linux: menus and drop-down lists open under what was clicked on tiling compositors (sway)
  too, through XWayland, as on GNOME and KDE
  ([#267](https://github.com/anefzaoui/misterdownloadmanager/issues/267))
- ✅ Linux: a library the window needs that the system lacks (libxkbcommon-x11 and the other X11
  ones, from the tar.gz and the AppImage) is named at start, on the terminal and in a message box,
  with the command that installs it, instead of a crash; in a Wayland session the window opens
  on Wayland instead ([#265](https://github.com/anefzaoui/misterdownloadmanager/issues/265))
- ✅ Linux: plain HTTP downloads work on a system without CA certificates, and HTTPS ones say to
  install them ([#264](https://github.com/anefzaoui/misterdownloadmanager/issues/264))
- ✅ Linux: torrents and magnet links work on a system without CA certificates too (peers, the
  DHT and `http://` trackers; `https://` trackers say why they can't), part of
  [#264](https://github.com/anefzaoui/misterdownloadmanager/issues/264)
- ✅ Update now finds the Linux and macOS release files whether or not their names end in
  "-experimental"
- ✅ The Linux release files are named without "-experimental" (`…-linux-x86_64.deb` and the
  others), in the packages' descriptions too; the macOS ones keep it
- ✅ Linux packages checked in clean Ubuntu 24.04, Debian 12 and Fedora 45 systems: install, the
  command line, the window, the desktop entry and icon, browser integration and uninstall; the
  .deb and .rpm now bring the keyboard library MDM's window needs under X11 and the CA
  certificates downloads need, and require the glibc their programs were built for (part of
  [#164](https://github.com/anefzaoui/misterdownloadmanager/issues/164))
- ✅ Options → Proxy's Get System and the Scheduler's "when done" drop-down fit in the last
  languages that still cut them (Bulgarian, Armenian, Macedonian, Tamil; Greek, Malayalam, and
  six the translation review lengthened), and the Proxy
  page's title no longer runs over its icon or past the window's edge in Greek, Finnish, Catalan
  and a few more: a title too long for one line beside Get System takes two
  ([#192](https://github.com/anefzaoui/misterdownloadmanager/issues/192))
- ✅ Linux: galleries work with the gallery-dl the distribution ships (Ubuntu 24.04's 1.26.9
  failed at once): MDM passes only the options that release accepts, from 1.20 on, and an older
  one gives way to MDM's own copy, saying why; the lab's test streams are real ones, which ffmpeg
  6.1 and 8 download to the end
  ([#236](https://github.com/anefzaoui/misterdownloadmanager/issues/236))
- ✅ Run MDM on a server without a window (Docker, Unraid, any Linux machine), and send it
  downloads from the phone or the browser extension
  ([#157](https://github.com/anefzaoui/misterdownloadmanager/issues/157))
- ✅ Better translations in every language: each language has a style guide and the terms its
  reviewers settled, and every machine translation of the program and the website was reviewed
  again against them
- ✅ Linux: browser integration reaches Brave Origin (and the Beta, Dev and Nightly versions of
  Brave, Chrome and Edge, and Vivaldi's snapshot); on macOS Brave is set up where it reads it,
  Chrome's folder. From the AppImage, the helper program the browsers start is copied out
  reliably, even while a browser still runs the old one, and put back at each start if it went
  missing; Test browser integration says when it is missing, or why setting it up failed
  ([#253](https://github.com/anefzaoui/misterdownloadmanager/issues/253))
- ✅ The extension's popup shows **Open Mister Download Manager** whole: it was cut to "Open Mister
  Do…" on Linux and in longer languages; Options moves below it when both don't fit on one line
  (part of [#164](https://github.com/anefzaoui/misterdownloadmanager/issues/164))
- ✅ The crash report window's status line (such as "The symbols couldn't be fetched: …") stays
  inside the window: cut with "…" at its margin and shown whole under the pointer; its title is
  in MDM's language, and its title bar in MDM's light or dark (part of
  [#164](https://github.com/anefzaoui/misterdownloadmanager/issues/164))
- ✅ Control MDM from a phone or another computer on the local network: **Options → Remote**, off
  by default; a paired device adds links, magnets and torrents, sees the list and pauses, starts
  and removes downloads ([#141](https://github.com/anefzaoui/misterdownloadmanager/issues/141))
- ✅ Linux: moving the pointer from an open submenu back onto its menu, or to another item, closes
  only the submenu, not the whole menu
  ([#250](https://github.com/anefzaoui/misterdownloadmanager/issues/250))
- ✅ Download File Info's Preview, Options → Proxy's Get System and the Scheduler's "when done"
  drop-down fit their translated text (Russian and others), after #212
  ([#192](https://github.com/anefzaoui/misterdownloadmanager/issues/192))
- ✅ A menu of the menu bar shut with Escape opens again at the first click on its title (on
  Linux it took two; on Windows, Escape with the pointer on the title left the menu open)
- ✅ A YouTube look-up that fails with "Requested format is not available" (signed in, no
  JavaScript runtime for yt-dlp) tries once more without the cookies; the video window says when
  ffmpeg would bring the better qualities a page offers
- ✅ Signed-in videos from YouTube Music and YouTube's mobile site: the browser's cookies reach
  the YouTube host yt-dlp asks, each for the domain the browser keeps it for
  ([#229](https://github.com/anefzaoui/misterdownloadmanager/issues/229))
- ✅ Cookies for video sites: yt-dlp can read a browser's cookies on this computer (Firefox,
  Chrome, Edge, Brave, Opera, Vivaldi, Chromium, Whale; Safari on macOS), so a pasted YouTube
  link that asks to "confirm you're not a bot" works when you're signed in there; and the button
  over videos now passes the page's cookies to the download as well as to the look-up
  ([#229](https://github.com/anefzaoui/misterdownloadmanager/issues/229))
- ✅ When the browser keeps a download, MDM says why: each one is in MDM's log with the setting
  that decided, and the extension's button shows the last one. The extension from the Chrome Web
  Store needs this release (0.2.x serves only the copy in MDM's folder)
  ([#208](https://github.com/anefzaoui/misterdownloadmanager/issues/208))
- ✅ Waterfox, and Firefox set to ask what to do with each file: MDM takes the download before
  the browser's *What should … do with this file?* dialog, which no longer shows for the files
  MDM takes ([#208](https://github.com/anefzaoui/misterdownloadmanager/issues/208))
- ✅ More file types taken from the browser by default: DMG, PKG, DEB, RPM, APPIMAGE, MSIX, APPX,
  CAB, JAR, XZ, ZST, WEBM, FLAC, OPUS and others; a list never edited gains them
  ([#208](https://github.com/anefzaoui/misterdownloadmanager/issues/208))
- ✅ Windows: Download File Info and the progress window open in front of the browser, even when
  Windows doesn't let MDM take the foreground; the keyboard stays where it was until a click
  ([#208](https://github.com/anefzaoui/misterdownloadmanager/issues/208))
- ✅ The window no longer freezes on Linux when the system's sleep service (logind) or keyring
  (Secret Service) is slow or doesn't answer: keeping the computer awake for a woken queue is
  asked in the background, a keyring that doesn't answer at start is waited for once instead of
  once per saved password, and the tray check and Download File Info's Save As check no longer
  wait on every frame (follows [#222](https://github.com/anefzaoui/misterdownloadmanager/issues/222))
- ✅ Linux: Dark Mode support follows the desktop's dark or light theme on XFCE, MATE and others
  without the portal's setting, and on GNOME without the portal, live
  ([#156](https://github.com/anefzaoui/misterdownloadmanager/issues/156))
- ✅ Started with the computer, MDM waits in the notification area instead of opening its window
  in front, on Windows, Linux and macOS (minimized where no notification area shows its icon);
  startup entries written before are updated, and the installer writes the new one
  ([#226](https://github.com/anefzaoui/misterdownloadmanager/issues/226))
- ✅ Open folder in Download complete no longer freezes the window on Linux when the file
  manager is slow to answer or never does: MDM asks in the background and opens the folder after
  5 seconds without an answer; every other program a window starts (Set it up, the Trash, an
  update being put in place, pages and folders) no longer holds the window either
  ([#222](https://github.com/anefzaoui/misterdownloadmanager/issues/222))
- ✅ A download too big for its drive is refused on a very busy computer too: the free-space
  check's 5 seconds count from when it runs, not from when it was asked, and it asks only the
  folder's own drive (shared network folders too) instead of listing every drive; and the host
  connection limit test tells a reconnect from a connection too many ([#224](https://github.com/anefzaoui/misterdownloadmanager/issues/224))
- ✅ The crash report window in every language: the report keeps its lines (German and Arabic
  ran them together) and reads left to right in Arabic and Persian; **End and restart MDM** fits
  its text ([#204](https://github.com/anefzaoui/misterdownloadmanager/issues/204))
- ✅ Every window's buttons fit their text in every language: Download File Info (German
  **Später herunterladen** was cut), Download complete, Add torrent, Download a gallery, the
  progress window, the Scheduler, Options, the Help menu's windows, RSS feeds, the video helpers
  and the browser window; English is unchanged, right to left too
  ([#192](https://github.com/anefzaoui/misterdownloadmanager/issues/192))
- ✅ Linux builds and window shots in minutes: a WSL2 machine builds any branch in about 5
  minutes (under one after a change) and shoots every window in any language in about a second
  each, never showing on the screen; the Linux desktops still check what needs them (part of
  [#164](https://github.com/anefzaoui/misterdownloadmanager/issues/164))
- ✅ The Scheduler wakes the computer from sleep to run a queue, and keeps it awake while the
  queue runs: on Windows when the power plan allows wake timers (the Scheduler says when it
  doesn't), on Linux once an administrator allows it, and on macOS it says why it can't
  ([#142](https://github.com/anefzaoui/misterdownloadmanager/issues/142))
- ✅ A finished download no longer fails with "part file still in use" on a busy computer, and
  the rest of the engine tests that failed now and then there (slow connections, a prompt stop,
  speed limits, links that expire, sparse files and a few more) wait for what they check, not for
  time; the slow-connection test now fails if the engine stops reconnecting slow connections,
  which it didn't before ([#201](https://github.com/anefzaoui/misterdownloadmanager/issues/201))
- ✅ A window closed with its title bar's × keeps its contents until it goes, instead of turning
  black for a moment (seconds on Linux) ([#207](https://github.com/anefzaoui/misterdownloadmanager/issues/207))
- ✅ A freeze while MDM handles a command, or minimized, opens the crash report window and writes
  its freeze report again ([#202](https://github.com/anefzaoui/misterdownloadmanager/issues/202))
- ✅ Where a download's server is: its country's flag and name and its round trip (near, medium or
  far) in Download File Info, the progress window and Properties, from a table that comes with MDM
  (no address is sent anywhere); a proxy or a CDN said as such
  ([#140](https://github.com/anefzaoui/misterdownloadmanager/issues/140))
- ✅ Torrents: Download in order, to watch a video while it downloads (each file's first and last
  pieces first, its own choice); other torrents now take the rarest pieces first
  ([#39](https://github.com/anefzaoui/misterdownloadmanager/issues/39))
- ✅ Every mark in the windows is drawn in every language (the browser window's ✔ Connected
  was an empty box, → on Linux), and the browser and video-helper windows put their logo at the
  start side in Arabic and Persian and fit a long German headline and subline
  ([#185](https://github.com/anefzaoui/misterdownloadmanager/issues/185),
  [#170](https://github.com/anefzaoui/misterdownloadmanager/issues/170))
- ✅ A Linux test machine for every change, scripted: an Ubuntu 24.04 desktop that builds each
  branch and drives MDM, Firefox and Chrome there (part of
  [#164](https://github.com/anefzaoui/misterdownloadmanager/issues/164))
- ✅ The Linux test machine also has KDE Plasma, Cinnamon and XFCE copies, which test a build
  without making it; store packages and theme windows are checked there too (part of
  [#164](https://github.com/anefzaoui/misterdownloadmanager/issues/164))
- ✅ Firefox: reading the browser's proxy (#42) is an opt-in, a switch in the extension's popup, so
  the extension's update asks for no new permission; a VPN add-on's proxy goes with the downloads
  taken before Firefox's file dialog too, and addresses on this computer skip the proxy, as in
  Firefox
- ✅ Chrome and the other Chromium browsers: downloads go through the browser's proxy or VPN
  extension too (#42), with the same switch, off as installed: a fixed server for each scheme and
  its bypass list, or an auto-config script
- ✅ Streams whose address doesn't end in .m3u8 or .mpd, served as plain text, are found too: by
  the button over the video, the right-click menu and the media list, read only when asked
  ([#171](https://github.com/anefzaoui/misterdownloadmanager/issues/171))
- ⛔ The extension in the Chrome Web Store: that listing is the original project's, whose
  extension never reaches Grabbit; Grabbit isn't listed yet, and since 1.0.1 its window, help,
  website and README offer the copy in Grabbit's folder instead (Load unpacked)
- ✅ Themes, the groundwork: every colour and size the controls are drawn with comes from one
  theme, and theme files can change them; the classic look is unchanged
  ([#45](https://github.com/anefzaoui/misterdownloadmanager/issues/45))
- ✅ View → Theme: Classic (the default), Native (the system's accent colour and high contrast,
  followed as they change) and High contrast (removed since: Graphite is the only look)
  ([#45](https://github.com/anefzaoui/misterdownloadmanager/issues/45))
- ✅ Themes: Metro, Windows 8's flat look (its controls, a drawn title bar on Windows, Fluent
  icons); themes choose each control's style and bring their own icons (Metro removed since:
  Graphite is the only look)
  ([#45](https://github.com/anefzaoui/misterdownloadmanager/issues/45))
- ✅ Themes: Adwaita, GNOME's look (its controls, a header bar on Windows, GNOME's Adwaita icons
  in colour and one colour) (removed since: Graphite is the only look)
  ([#45](https://github.com/anefzaoui/misterdownloadmanager/issues/45))
- ✅ Themes: Breeze, KDE Plasma's look (its focus frame, check boxes, buttons and title bar on
  Windows, KDE's Breeze icons) (removed since: Graphite is the only look)
  ([#45](https://github.com/anefzaoui/misterdownloadmanager/issues/45))
- ✅ Themes: Luna, Aero and Aqua, the looks of Windows XP, Windows 7 and Mac OS X (shaded and
  glossy buttons, their check boxes and progress bars, their title bars on Windows, icons drawn
  for MDM); Metro, Adwaita and Breeze get MDM's own icons where theirs had none (removed since:
  Graphite is the only look)
  ([#45](https://github.com/anefzaoui/misterdownloadmanager/issues/45))
- ✅ Themes: Base16 and pywal colour schemes imported as themes (View → Theme → Add a theme
  file…, or the themes folder); **pywal** follows `wal` as it writes new colours, text kept
  readable (4.5:1) ([#45](https://github.com/anefzaoui/misterdownloadmanager/issues/45))
- ✅ Dark mode: grey notes and error texts readable (4.5:1), Options' failed checks no longer dark
  red on the dark dialog ([#45](https://github.com/anefzaoui/misterdownloadmanager/issues/45))
- ✅ A minimized MDM keeps working: queues, the Scheduler, download limits, the kill switch and
  saving the list no longer wait for the window to be restored
- ✅ Download video: every button fits its text in every language (German **ffmpeg installieren**
  was cut), right to left too ([#172](https://github.com/anefzaoui/misterdownloadmanager/issues/172))
- ✅ The engine tests that failed now and then on a busy computer (a refused connection coming
  back, the learned connection limit, a dead address) wait for what they check, not for time
  ([#136](https://github.com/anefzaoui/misterdownloadmanager/issues/136))
- ✅ HLS and DASH videos from the browser reach yt-dlp as their stream, by the button over the
  video, the right-click menu (it did nothing in Firefox) and the media list
  ([#155](https://github.com/anefzaoui/misterdownloadmanager/issues/155))
- ✅ A download or magnet link sent while the window is minimized opens its window at once
  ([#162](https://github.com/anefzaoui/misterdownloadmanager/issues/162))
- ✅ Linux: Ubuntu's Firefox (the Snap) reaches MDM: browser integration is set up for it, and the
  help says what the desktop asks the first time; Chromium as a Snap, which can't reach MDM, is no
  longer offered (part of [#164](https://github.com/anefzaoui/misterdownloadmanager/issues/164))
- ✅ A smaller download: the installer 15 % and the zips 19 % smaller, nothing removed
  ([#158](https://github.com/anefzaoui/misterdownloadmanager/issues/158))
- ✅ Linux: MDM's first window opens seconds sooner; the system's fonts are looked up all at once
  while it starts, not one by one in the window (on a busy computer that froze it, part of
  [#164](https://github.com/anefzaoui/misterdownloadmanager/issues/164))
- ⛔ Firefox's add-on offered from addons.mozilla.org: that page is the original project's;
  Grabbit's add-on isn't listed or signed yet, and since 1.0.1 the help says how to load it from
  Grabbit's folder (a temporary add-on, or Firefox Developer Edition or Nightly)
- ✅ Support MDM: a way to support its creator on [GitHub Sponsors](https://github.com/sponsors/anefzaoui),
  asked for only (**Help → Support MDM**, a line in About, the website, the README, the
  extension's popup and GitHub's Sponsor button); MDM stays free, nothing changes or unlocks
- ✅ A server that can't resume a download no longer gets the file downloaded twice on a busy
  computer (part of [#136](https://github.com/anefzaoui/misterdownloadmanager/issues/136))
- ✅ Translators: a reviewed translation is never replaced by machine translation, and CI checks it;
  Italian is the first catalog reviewed by a native speaker
  ([#150](https://github.com/anefzaoui/misterdownloadmanager/pull/150))
- ✅ Screen readers reach every row of a list, in view or not (300 around the view in long lists)
  ([#111](https://github.com/anefzaoui/misterdownloadmanager/issues/111))
- ✅ Less memory in the notification area after Minimize too, and again 2 minutes after hiding
  ([#72](https://github.com/anefzaoui/misterdownloadmanager/issues/72))
- ✅ Windows: MDM draws with Direct3D 12 by default; **View → Draw with** goes back to OpenGL, and
  either one falls back to the other when it can't start
  ([#89](https://github.com/anefzaoui/misterdownloadmanager/issues/89))
- ✅ A slow start no longer turns Direct3D off for good: its 10 seconds for the first frame count
  only Direct3D's own time, not MDM's loading (on one computer that sent MDM to OpenGL, where
  Intel's driver froze it); crash and freeze reports say near the top what drew, on which card
  and driver, and why
  ([#280](https://github.com/anefzaoui/misterdownloadmanager/issues/280))
- ✅ Linux and macOS: **View → Draw with → Vulkan** (Linux) and **Metal** (macOS), with the same
  fallback to OpenGL as Direct3D on Windows; OpenGL stays their default for now, and the menu
  says why when one can't start here
  ([#206](https://github.com/anefzaoui/misterdownloadmanager/issues/206))
- ⛔ Malay: a native speaker's check of the menus, toolbar and list columns (MDM is English
  only now)
- ✅ Screen readers see a window's contents the first time they read it, not only its title bar
  ([#131](https://github.com/anefzaoui/misterdownloadmanager/issues/131))
- ✅ Magnet links get their file list in seconds again: the DHT keeps going after a computer it
  asked is gone, and Add torrent shows the wait (peers found, from where, what may be in the
  way) ([#92](https://github.com/anefzaoui/misterdownloadmanager/issues/92))
- ✅ Two engine tests that failed now and then on busy machines are reliable
  ([#123](https://github.com/anefzaoui/misterdownloadmanager/issues/123))
- ✅ Numbers are grouped and pointed the interface language's way (German `10.200`, `1,50 MB`)
  ([#128](https://github.com/anefzaoui/misterdownloadmanager/issues/128))
- ✅ The extension's button lists the media the tab has loaded (HLS and DASH streams, video and
  sound files), to download a stream the page won't give up; copy-protected ones are shown as
  protected, never downloaded ([#38](https://github.com/anefzaoui/misterdownloadmanager/issues/38))
- ✅ Torrents: RSS feeds with download rules (words, episodes, each episode once, a folder per rule)
  ([#39](https://github.com/anefzaoui/misterdownloadmanager/issues/39))
- ✅ Torrents: Recheck, Reannounce, Add trackers and Copy magnet link; choose files while a
  torrent runs, or in Torrent → Files… for any torrent (stopped or complete too); a check of the
  files says "Checking 42%"; a finished torrent that isn't shared lets go of its files; a
  `.torrent` file's web address opens Add torrent ([#39](https://github.com/anefzaoui/misterdownloadmanager/issues/39))
- ✅ Link grabber: links in packages, looked up for name and size; archives (zip and tar
  built in; 7z and RAR need 7-Zip) extracted when they are downloaded
  ([#37](https://github.com/anefzaoui/misterdownloadmanager/issues/37)); collecting copied links
  comes later
- ✅ Image galleries with gallery-dl: Wikimedia Commons, Flickr, DeviantArt and many more,
  verified like yt-dlp, or your own copy ([#58](https://github.com/anefzaoui/misterdownloadmanager/issues/58))
- ✅ Torrents: seeding limits (a share ratio, or a time), off by default, and a finished torrent's
  tabs while it is shared ([#39](https://github.com/anefzaoui/misterdownloadmanager/issues/39))
- ✅ A paused or finished download no longer leaves its progress file to be written again a moment
  later ([#106](https://github.com/anefzaoui/misterdownloadmanager/issues/106)), and a download
  finishing during a save no longer fails ([#116](https://github.com/anefzaoui/misterdownloadmanager/issues/116))
- ✅ Tests and test tools stay on 127.0.0.1: no Windows Firewall questions while developing
- ✅ Debrid accounts (experimental): Real-Debrid, AllDebrid and Premiumize; file-host links downloaded through your own account (Options → Accounts)
  ([#44](https://github.com/anefzaoui/misterdownloadmanager/issues/44))
- ✅ Debrid accounts: a per-download "directly instead" choice, "through the service" in Download
  File Info, and the command line using the accounts
  ([#44](https://github.com/anefzaoui/misterdownloadmanager/issues/44))
- ✅ Debrid accounts: torrents and magnet links through the service, their files downloaded over
  HTTP, no peer connections ([#44](https://github.com/anefzaoui/misterdownloadmanager/issues/44))
- ✅ Sign-ins in the system's keychain: Windows Credential Manager, the Secret Service keyring on
  Linux, the macOS keychain; for debrid accounts, Sites Logins and the proxy
  ([#44](https://github.com/anefzaoui/misterdownloadmanager/issues/44))
- ✅ Downloads through one network adapter (a VPN's), with a kill switch: nothing goes out
  another way when it disconnects ([#35](https://github.com/anefzaoui/misterdownloadmanager/issues/35))
- ✅ Torrents on Windows through the chosen network adapter, with the same kill switch
  ([#143](https://github.com/anefzaoui/misterdownloadmanager/issues/143))
- ✅ Video pages and image galleries through the chosen network adapter too, with the same kill
  switch ([#35](https://github.com/anefzaoui/misterdownloadmanager/issues/35))
- ✅ Downloads from a browser behind a VPN or proxy extension go through the same proxy
  ([#42](https://github.com/anefzaoui/misterdownloadmanager/issues/42))
- ✅ Hide to the notification area: a download's progress window (its own button, or Minimize)
  and the main window's Minimize, with the tray's "Downloads in progress"
  ([#63](https://github.com/anefzaoui/misterdownloadmanager/issues/63))
- ✅ Whole playlists and channels, one quality for all: also as the original sound, MP3, Opus or FLAC
  ([#69](https://github.com/anefzaoui/misterdownloadmanager/issues/69))
- ✅ Choose the DNS: Cloudflare, Google, Quad9, AdGuard, NextDNS or your own, over HTTPS, TLS or
  plain, with a Test button and no silent fallback
  ([#36](https://github.com/anefzaoui/misterdownloadmanager/issues/36))
- ✅ Less memory in the notification area: under 10 MB there, and the language list's fonts let
  go when it closes ([#72](https://github.com/anefzaoui/misterdownloadmanager/issues/72))
- ✅ Video downloads: subtitles, beside the video or inside it
  ([#68](https://github.com/anefzaoui/misterdownloadmanager/issues/68)); more audio choices:
  the original track, Opus and FLAC ([#70](https://github.com/anefzaoui/misterdownloadmanager/issues/70))
- ✅ Torrent security: stricter file-name checks, no silent overwrite, files marked as downloaded
  from the internet, network switches (incoming, UPnP, port, DHT, local peers), SOCKS5 proxy and
  IP blocklist ([#40](https://github.com/anefzaoui/misterdownloadmanager/issues/40))
- ✅ Torrents: a speed limit per torrent, remembered limits, and the global cap covering torrents
  too ([#39](https://github.com/anefzaoui/misterdownloadmanager/issues/39))
- ✅ Torrents: upload limits (all torrents, and each one), and a share ratio that survives pauses
  and restarts ([#39](https://github.com/anefzaoui/misterdownloadmanager/issues/39))
- ✅ Google Drive: public files download by their share links
  ([#34](https://github.com/anefzaoui/misterdownloadmanager/issues/34)); folders come later
- ✅ Video downloads: Stop ends yt-dlp and everything it started
  ([#61](https://github.com/anefzaoui/misterdownloadmanager/issues/61)); no error while yt-dlp
  goes on and finishes ([#79](https://github.com/anefzaoui/misterdownloadmanager/issues/79)); a
  quality the reachable YouTube servers don't serve falls back to the nearest one
  ([#94](https://github.com/anefzaoui/misterdownloadmanager/issues/94))
- ✅ A video's sound as MP3, at the quality you pick
  ([#32](https://github.com/anefzaoui/misterdownloadmanager/issues/32))
- ✅ More than 32 connections per download, if you want them
  ([#12](https://github.com/anefzaoui/misterdownloadmanager/issues/12))
- ✅ Your own yt-dlp and ffmpeg ([#51](https://github.com/anefzaoui/misterdownloadmanager/issues/51))
- ✅ View → Always dark ([#60](https://github.com/anefzaoui/misterdownloadmanager/issues/60))
- ✅ Zen, Helium and other Firefox- and Chromium-based browsers
  ([#41](https://github.com/anefzaoui/misterdownloadmanager/issues/41))
- ✅ Linux: menus open where clicked under Wayland
  ([#50](https://github.com/anefzaoui/misterdownloadmanager/issues/50)), and the window closes on
  desktops without a tray, such as MangoWC ([#59](https://github.com/anefzaoui/misterdownloadmanager/issues/59))
- ✅ Downloads that hand out one-time links no longer fail with 403
  ([#28](https://github.com/anefzaoui/misterdownloadmanager/issues/28))
- ✅ The extension's Download video menu keeps its highlight inside its edge
  ([#81](https://github.com/anefzaoui/misterdownloadmanager/issues/81))
- ✅ No crash when a window opens while MDM is minimized or in the notification area, such as a
  download or a magnet link from the browser
  ([#22](https://github.com/anefzaoui/misterdownloadmanager/issues/22),
  [#145](https://github.com/anefzaoui/misterdownloadmanager/issues/145))
- ✅ Long file names stay inside the progress window: the Save to path is shortened in the
  middle, in every language ([#62](https://github.com/anefzaoui/misterdownloadmanager/issues/62))
- ✅ Every button translated: Download complete's Open with... no longer stays in English
  ([#80](https://github.com/anefzaoui/misterdownloadmanager/issues/80))
- ✅ A smaller download ([#25](https://github.com/anefzaoui/misterdownloadmanager/issues/25)),
  AppImage updates with zsync ([#24](https://github.com/anefzaoui/misterdownloadmanager/issues/24)),
  the Bangladesh flag for Bangla ([#27](https://github.com/anefzaoui/misterdownloadmanager/issues/27))
- ✅ Download complete shows above other windows, Options from the extension comes to the front
  ([#77](https://github.com/anefzaoui/misterdownloadmanager/issues/77)), and dragging the file out
  of Download complete works in every language
  ([#78](https://github.com/anefzaoui/misterdownloadmanager/issues/78))
- ✅ The built-in categories can be renamed, given other file types and deleted, and restored
  ([#93](https://github.com/anefzaoui/misterdownloadmanager/issues/93))
- ✅ A file-type icon before every file name, in every window that names a file (the download
  list, Download File Info, Properties, Download complete, Add torrent, a torrent's files, the
  Scheduler, Batch download, Download video and its playlists), each the system's own icon for
  its type (Windows Explorer's, macOS Finder's, the Linux desktop's icon theme), sharp at every
  display scale
  ([#122](https://github.com/anefzaoui/misterdownloadmanager/issues/122)), and every
  list's rows named for screen readers ([#95](https://github.com/anefzaoui/misterdownloadmanager/issues/95)),
  inside their list, with their place in it ([#102](https://github.com/anefzaoui/misterdownloadmanager/issues/102));
  the Categories pane, the menu bar and every right-click menu too, with Shift+F10 and the Menu key
  ([#113](https://github.com/anefzaoui/misterdownloadmanager/issues/113))
- ✅ The README's, the docs' and the website's screenshots are taken on a stock Windows (GitHub's
  runner), so the file icons in them are Windows' own
- ✅ The help shows what it describes: pictures of each window, numbered where a step points at
  one control, step strips for the usual flows, in light and dark, made from one shot list
  ([#228](https://github.com/anefzaoui/misterdownloadmanager/issues/228))
- ✅ Website in European Portuguese, and an [intended use](https://misterdownloadmanager.com/intended-use.html) page
- ✅ Website: the [free IDM alternative](https://misterdownloadmanager.com/idm-alternative.html) page compares
  MDM with IDM and with nine other free download managers, each checked on its own site, with
  their logos, a feature-by-feature form and an MDM-vs-IDM label with the benchmark's times to scale
- ✅ Website: the header fits its row in every language at every width (it hides the Sponsor heart,
  then tightens, then turns into the menu, only as far as a language needs)
  ([#168](https://github.com/anefzaoui/misterdownloadmanager/issues/168)), and no page scrolls
  sideways on a phone, Arabic and Persian included: long paths, links and tables wrap or scroll
  inside the page ([#169](https://github.com/anefzaoui/misterdownloadmanager/issues/169))
- ✅ Help opens the website's help pages, in the interface language when the website has it
  ([#227](https://github.com/anefzaoui/misterdownloadmanager/issues/227))
- ✅ Website: a page for every feature, old and new, with its real window, where it is in the app
  and what it can't do yet; tiles of them all on the home page; and a
  [Themes](https://misterdownloadmanager.com/themes.html) page with every built-in theme, light and
  dark, and how to make, try and share your own
  ([#260](https://github.com/anefzaoui/misterdownloadmanager/issues/260))
- ✅ Thanks to the people who make MDM possible: everyone who sent a pull request, opened an issue
  or commented on GitHub, as round photos in the home page's first view and the README, on a
  [Contributors](https://misterdownloadmanager.com/contributors.html) page with what each one did,
  at the end of each release on the News page, and in each release's notes on GitHub
- ✅ Themes ([#45](https://github.com/anefzaoui/misterdownloadmanager/issues/45)): today's look stays the default. Every colour, size and spacing now
  comes from the chosen theme (the classic look pixel for pixel the same); **View → Theme** with
  Classic, Native (follows the system's accent and contrast on Windows, Linux and macOS) and High
  contrast; style themes with their own control shapes, a drawn title bar on Windows and their own
  icons: Metro, Adwaita, Breeze, Luna, Aero and Aqua; and theme files anyone can make, try and
  share, in TOML or JSON, built on any theme (`inherits`), with their own icons; Base16 and
  pywal colour schemes read as themes ([the guide](docs/themes.md)). The built-in themes but
  Graphite were removed since: Graphite is the only look; theme files build on it
- ✅ Linux, no longer experimental: every change is checked on Ubuntu (GNOME) as well as Windows,
  and on KDE Plasma, Cinnamon and Xfce; Wayland sessions (through XWayland, menus under their
  titles on sway too); the .deb and .rpm installed in clean Ubuntu, Debian and Fedora systems, the
  AppImage and the tar.gz; the tray, Dark Mode support and Launch on startup on all four desktops;
  the Snap Firefox, Google Chrome and Brave reaching MDM
  ([#164](https://github.com/anefzaoui/misterdownloadmanager/issues/164)), and its release files
  named without "-experimental"
- ✅ Every screenshot taken again on Windows and Linux (smaller files, WebP), and every page of the
  docs, the README and the website brought up to date
  ([#186](https://github.com/anefzaoui/misterdownloadmanager/issues/186))

## Version 0.5.2

Bug fixes from the first days of 0.5.0, a Safari extension, and more file types.

- ✅ A link from the browser no longer ends in 403 where a site refuses the browser's
  User-Agent: MDM asks once more as itself ([#372](https://github.com/anefzaoui/misterdownloadmanager/issues/372))
- ✅ The video button no longer covers a control of the page (a preview's own button): it takes
  a free corner, and dragging it keeps it where you put it
  ([#421](https://github.com/anefzaoui/misterdownloadmanager/issues/421))
- ✅ A background task stopping as MDM closes no longer shows a crash report
  ([#422](https://github.com/anefzaoui/misterdownloadmanager/issues/422))
- ✅ A freeze that was over before its dump was taken is reported as a freeze, not a crash in the
  watchdog (part of [#420](https://github.com/anefzaoui/misterdownloadmanager/issues/420))
- ✅ File names and titles in any script show their letters: the system font for a script
  outside the interface language loads the first time it is needed, instead of boxes
  ([#405](https://github.com/anefzaoui/misterdownloadmanager/issues/405))
- ✅ yt-dlp and gallery-dl use the proxy set in Options → Proxy / Socks
  ([#363](https://github.com/anefzaoui/misterdownloadmanager/issues/363))
- ✅ The window keeps answering while reading the clipboard or removing a cancelled download's
  files from a slow disk ([#418](https://github.com/anefzaoui/misterdownloadmanager/issues/418),
  [#423](https://github.com/anefzaoui/misterdownloadmanager/issues/423))
- ✅ Fast downloads keep going on a slow disk: flushing the resume state no longer holds up
  the connections, and a connection is never replaced for the disk's wait
  ([#361](https://github.com/anefzaoui/misterdownloadmanager/issues/361))
- ✅ Freeze reports taken after the window has already answered say so, instead of blaming a deadlock
  (part of [#355](https://github.com/anefzaoui/misterdownloadmanager/issues/355))
- ✅ **Move/Rename** works on several selected downloads at once: pick a folder and they all go there
  ([#333](https://github.com/anefzaoui/misterdownloadmanager/issues/333))
- ✅ Download video shows the size of a plain file (what the server says), not "size unknown"
  (part of [#320](https://github.com/anefzaoui/misterdownloadmanager/issues/320))
- ✅ Download video on pages whose player first loads a manifest's address answering something else
  (SVT Play): the real manifest goes to MDM, not that first answer
  ([#377](https://github.com/anefzaoui/misterdownloadmanager/issues/377))
- ✅ Windows: sharp, evenly spaced text at every interface size: letters no longer run together
  or drift apart ([#323](https://github.com/anefzaoui/misterdownloadmanager/issues/323),
  [#334](https://github.com/anefzaoui/misterdownloadmanager/issues/334))
- ✅ Far more file types taken by default: AI models and datasets, 3D and CAD, design and camera
  RAW, ebooks, Office, disk images and split archives; a list never edited gains them
  ([#382](https://github.com/anefzaoui/misterdownloadmanager/issues/382))
- ✅ A save folder relative to the home folder is found where it really is
- ✅ Browser link import: tighter handling of site data
- ✅ The extension asks for a newer MDM only when a whole release separates them, not over a
  bug-fix version
- ✅ Add URL: a YouTube playlist opens the video window; Dailymotion's embedded player is looked
  up as the video's own page ([#338](https://github.com/anefzaoui/misterdownloadmanager/issues/338),
  [#359](https://github.com/anefzaoui/misterdownloadmanager/issues/359))

## Version 0.5.1

- ✅ The Download video button on YouTube: the video playing now instead of the one before or a
  whole list, Shorts included
  ([#311](https://github.com/anefzaoui/misterdownloadmanager/issues/311))
- ✅ The Download video button on YouTube in Chrome, Edge, Brave, Opera and Vivaldi

## Version 1.0.0

Grabbit's first release, published 2026-11-18 (built, signed and published from the
maintainer's computer with `tools/installer/publish.ps1`; GitHub's checks take about a minute):
everything below ships in it.

- ✅ English only: the other languages, the language picker (View → Language and the first
  start's), the right-to-left interface, the installer's languages, the extension's translations, the
  translated website and the translation tools are removed. File names in any script still show
  as they are. The earlier state is kept on the `archive/multiplatform-i18n` branch.
- ✅ Problem reports, crash reports, update checks, the security contact and the installer's
  links go to this fork's repository, not the original's; so do the README's, the help pages'
  and the website's links, and **Help → Support MDM** (the fork's page on GitHub, until it has a
  GitHub Sponsors page).
- ✅ Windows only: the Linux and macOS builds (AppImage, .deb, .rpm, tar.gz, .dmg), the Safari
  extension and the Docker image are no longer made, and their code, packaging, CI jobs and help
  pages are removed. MDM on Windows works as before. The multi-platform state is kept on the
  `archive/multiplatform-i18n` branch.
- ✅ The original MDM's fixes, brought in one at a time: `tools/upstream-sync/sync.py` sorts
  upstream's new commits (applies, applies without the removed parts, needs a port by hand,
  nothing to take), picks the ones that apply onto a sync branch and records every decision;
  each run reaches `dev` by a pull request, and a weekly report (from the first release on)
  lists what waits. Looked at up to upstream `9d1fc9248239` (2026-11-16), before plan 10c:
  37 fixes taken and 75 ported by hand (the video engine's among them, and this run's freeze,
  crash and quit fixes, which reach `dev` in a pull request of their own), 79 skipped, 4 already
  fixed here, 9 deferred: a connection that copies a browser's TLS (and the fixes built on it),
  the video button's quality menu, the tray menu's look, release tooling, an egui pin and a
  clipboard fix, each waiting for a decision. 41 of upstream's commits from 2026-11-14 to
  2026-11-16 still wait for a port by hand
  (`sync.py status` lists them: the window-thread disk waits of Delete, Redownload and new
  names, the hidden-window freeze grace, accessibility and menu keys among them; the new names'
  part of upstream 1232 is ported and recorded, its other four waits left out); what the
  ports' reviews left to do is in `tools/upstream-sync/follow-ups.md`. Ready for Graphite only: an old
  theme's licence never counts as moved to Graphite's, and a commit with a theme other than
  Graphite says to skip it.
- ✅ No crash at start on a damaged or unreadable system font (ported from upstream issue 931):
  the font is passed over for the next one in line, and the log names it.
- ✅ No false "window stopped responding" report in the minute after the computer wakes, and
  every freeze report names what the window was doing (ported from upstream issues 574 and 613).
- ✅ Fewer freezes, crashes and lost progress, ported from upstream (2026-11-16 sync, part 2):
  shutting down or signing out saves like Exit; the window doesn't wait for its crash monitor,
  which is still reached when slow; no freeze report in the first minutes after a start with
  Windows; no crash at the first secure connection on some PCs; Link grabber and the browser
  extension's window no longer freeze; Exit when done quits; Stop All stops the queues; the
  computer stays awake while anything downloads (upstream issues 1156, 476, 1238, 1126, 1123,
  1063, 1218, 1145, 1164 and 939).
- ✅ GitHub Actions run for `main` only: the build and tests on pull requests into `main` (a
  release or a hotfix), none on `dev`, where the same checks run locally before a merge; the
  website builds on its own changes or by hand, with no daily run.
- ✅ Graphite's buttons: the line along a button's bottom no longer shows past its rounded
  corners, and buttons, boxes and drop-downs share rounder-than-Windows corners in proportion to
  their height, so a dialog's short buttons no longer look like pills.
- ✅ A new app icon, Grabbit's double chevron in Graphite's cyan and amethyst, with no tile behind
  it: in the title bar, the taskbar, the tray, the installer, About and the browser extension,
  and on the website (logo, favicon, home-screen icon) and the repository's social preview.
- ✅ Videos in one file (most of YouTube's) come down through the app's own downloader, ported
  from upstream issue 769: yt-dlp finds the video and its sound, the downloader brings them in
  over several connections, under the speed limits, paused and resumed like a file, with a fresh
  address when one expires; yt-dlp joins them as before. Streams in pieces (HLS, DASH) come down
  the same way, several pieces at once (AES-128 too), and so do image galleries' files; after
  the last byte, checking and joining say how far they are, and a failed join keeps its parts
  for Resume. Hardened after its review: a gallery's files in subfolders are saved, an
  encrypted piece whose key can't be had leaves nothing behind, and deleting a video takes its
  HLS audio stream's files too.

## Version 1.0.1

Released 2026-11-20: the maintainer's first findings with 1.0.0, and what came with them.

- ✅ The browser extension connects in Brave, Chrome, Edge and Firefox: Grabbit has no store
  listing yet, so the **Add Grabbit to your browser** window opens the tutorial that loads the
  copy in Grabbit's folder (Load unpacked; a temporary add-on in Firefox) instead of the original
  project's listings, whose extension never reached Grabbit, and Chrome is no longer told to
  offer that extension.
- ✅ Seven columns at first (Source, File Name, Size, Status, Time left, Transfer rate, Added),
  which fit the window's first size without scrolling sideways; File Name, Size and Status are
  always shown, the rest a right-click on the header away.
- ✅ A pasted link waits for Download File Info's answer: **Start downloading immediately while
  displaying "Download File Info" dialog** is off by default.
- ✅ No glow under the default button or the progress bars, in dark mode either.
- ✅ Light or dark from a small button at the status bar's end (a moon, a sun) instead of View →
  Dark Mode support and Always dark; it follows Windows until first clicked.
- ✅ Find in the main window: the title bar's field filters the list as you type, Enter, F3 and
  Shift+F3 step through the matches, and its funnel's menu chooses where to look and shows only
  some statuses or sources (the column filters themselves). The Find file window is gone.
- ✅ One **Add** for everything: Add URL and Add Torrent made one toolbar item whose window takes
  addresses, magnet links, `.torrent` files and video pages (typed, pasted or dropped), says what
  each is and sends it into its usual window; its arrow has Open a .torrent file (Ctrl+O), Add
  from the clipboard and Batch download. The paste bar names what it found and its button says
  what Enter does; links dropped on the main window open the Add window.
- ✅ Options → Downloads → Customize "Download progress" dialog → Edit... opens its window, where
  the progress window can be turned off for new downloads (upstream issue 1041; it was greyed).
- ✅ Graphite green: Graphite's colours are now zinc greys and one emerald green (selection,
  ticked boxes, focus, links, the default button, progress) in place of amethyst and cyan, and
  the app icon's double chevron is the same emerald, light into deep: in the app, the installer,
  the browser extension, and the website's logos and favicon.
- ✅ The original MDM's fixes in the files the in-app Options page changed (plan 11): of
  upstream's six waiting commits there, one already fixed here, two features skipped, three
  ported by hand: the Download progress dialog's Edit... (upstream issue 1041), browser
  integration from a copy run inside a zip (upstream issue 818), and torrents left to the
  browser when Grabbit isn't to open them, with Grabbit in Windows' Default apps (upstream
  issues 1058, 1091).
- ✅ Options in the main window (plan 11): Options' pages open in place of the download list,
  with **← Downloads**, a Save / Discard bar, and a question before unsaved changes are thrown
  away; the Scheduler, the Speed Limiter's and torrents' settings and the browser extension are
  sections of it, under **Tools**; the help pages' pictures show the new page. The look's
  settings stay in the View menu.

## Version 1.1.0

Released 2026-11-23: the download window and the Done window redesigned (plan 13), the app made
consistent in its words, states and look (plan 12), deleted files to the Recycle Bin, and the
upstream fixes and features of 2026-11-21.

- ✅ The notification-area icon's menu, and the title bar's window menu, follow Grabbit's dark or
  light look instead of Windows' app mode (ported from upstream issue 682).
- ✅ The button over a video opens a menu of its qualities there (Video and Audio tabs, sizes,
  stream qualities read by Grabbit itself, a look-up shared for 10 minutes); a pick downloads at
  once with only its progress window. Stream sizes, video duplicates and a smooth progress bar
  came with it (ported from upstream issue 449).
- ✅ Deno for YouTube: Helpers downloads Deno's official build (checked against its release's
  SHA-256 and GitHub's digest) and yt-dlp uses it, or a runtime already on the computer; Install
  Deno in Download video, `install-deno` on the command line. yt-dlp gets the proxy on every run,
  and Use system settings follows Windows' setup script (ported from upstream issue 1448).
- ✅ A smaller button over videos: a 30-pixel round chip in Graphite's colours (dark glass, green
  arrow) that opens to **Download video ⌄** under the pointer, toward the inside of the video,
  and shows the result of a click on itself; its menu no longer repeats **Download video**. The
  help's and the README's pictures show it, taken again with a test host of their own, so an
  installed Grabbit no longer stops the picture script.
- ✅ Grabbit names its maintainer, HUMBLEF0OL, as its author and publisher: the website's footer,
  privacy and terms pages and metadata, the app's file details and the installer. The copyright
  notices keep Mister Download Manager's author alongside, as the GPL asks.
- ✅ One way into each setting: Torrent settings left the Tasks menu (Options → Torrents), menu
  items that open a section of Options lost their "...", and Options' names are written one
  way (**Speed Limiter**, **Proxy / SOCKS**, **Site logins**, **Browser extension**); each
  section under **Tools** is headed with its row's name; the command the old menu item used,
  and a screenshot-only menu hook, are removed.
- ✅ **Set it up** works for a copy installed for everyone (Program Files, the setup's browser
  box unticked), and the browser extension's window says why when it can't.
- ✅ The original MDM's fixes looked at up to upstream `7ebd5b42f7bc` (2026-11-21): 119 commits
  decided. Eight critical ones taken (one picked, seven ported by hand): a delete question that
  remembered deleting finished files (upstream issue 1563), a few kilobytes saved as a browser's
  file (1460), Pause waiting for a slow disk (1328), the log waiting for the disk (1354),
  torrents that couldn't start after a crash (1357), a video job held by ffmpeg (1521), a false
  freeze report while minimized (1481) and an OpenGL crash on some drivers (1448, with egui
  moved three commits); four dependency bumps picked. 44 skipped (translations, Linux, macOS,
  upstream's CI and website, features), 59 deferred with what each waits for (`sync.py
  status`). Three critical ones wait for a PR of their own: live recordings recorded over,
  torrents writing over files that aren't theirs, and a failed way of drawing retried. The last
  three: two screen-reader fixes deferred to the keyboard and screen-reader port, and LuluStream
  site support skipped as a feature.
- ✅ Torrents write only into files Grabbit made (from upstream issue 1121): a guarded storage
  for the torrent engine, a record of each torrent's files by identity, a check before every
  start, re-add and restore, and Delete with files removing only what Grabbit made. Asking
  before a start uses a file already there, and a torrent without an outer folder, are not
  taken.
- ✅ The update check and the yt-dlp and ffmpeg installs past GitHub's API rate limit: GitHub's
  release pages when the API refuses (from upstream issue 1337); the update check still asks
  only this fork's repository.
- ✅ Sites that let only browsers through (from upstream issues 668, 771, 1289, 1422): one more
  try connecting the way the browser does (`wreq` on BoringSSL), on all of a download's
  connections and a stream's pieces, then once more under Grabbit's own name. Built into
  release builds only (the `browser-connection` feature, `tools/installer/build.ps1`), so
  everyday builds and tests don't compile BoringSSL; the program grows about 4 MB.
- ✅ A way of drawing that failed is tried again after a driver update or a while, and at the
  next start when Windows' own start slowed it (from upstream issue 1205); View → Draw with
  says since when and when.
- ✅ Live recordings kept (from upstream issues 1450, 1491): a stop saves the recording as an
  MP4, Resume never records over it, and the progress window shows Recording... with what has
  been recorded and a Stop and save button. Upstream's follow-up (its open PR 1492) waits for
  its merge there.
- ✅ A refused certificate says why (from upstream issue 762): expired, not valid yet, untrusted,
  for another name, revoked or not for websites, in Download File Info (on its Server row, as a
  sentence), the progress window and the list; the lab server's `--tls-cert` serves the faulty
  ones for its tests.
- ✅ A DNS that never answers is "no such host" (a lookup limited to nine tenths of the connect
  timeout), and a slow disk's next flush is expected by the bytes waiting, not the seconds since
  the last one (from upstream issue 782); the fault tests ask a DNS server of their own.
- ✅ Alt+click past a bot check (from upstream issue 1494): the extension follows an Alt-clicked
  link as a plain click in every browser, so a site's check runs in the tab and the download
  after it stays the browser's (a minute for the link's own page); the browser-like connection
  names the browser's own version in `sec-ch-ua`, sends Chrome's HTTP/2 weight and
  Accept-Encoding, and one User-Agent.
- ✅ Delete safety (plan 12a): a finished file deleted with its download goes to the Recycle
  Bin (its working data is still deleted outright; torrents unchanged), the delete question says
  so, Delete says how many running downloads it kept, and the RSS window asks before removing a
  feed, with one verb, **Remove**, for feeds and rules.
- ✅ States and routes (plan 12b): a search that finds nothing says so, with **Clear search**;
  **Copy address** in a download's right-click menu and on **Ctrl+C**; a download whose link
  expired, or that the server refused (403) or says is gone (410), offers **Refresh download
  address...** in the Details pane; the Details pane's **Open folder** follows the right-click
  menu's rule; Add trackers' OK and RSS **Add feed** greyed with a tip while they can't work; the
  first field of more dialogs has the keys as they open; the status strip says while the Speed
  Limiter is on and the Transfer rate names the limit (ported from upstream issue 1191);
  **Pause All**, which did what **Stop All** does, and the always-greyed View items (Toolbar,
  Tray icon, Customize URL List, Font) are gone; **Properties** and **Add** got **Cancel**;
  Files already there reads **No, Yes**; the exceptions' buttons go New, Edit, Delete; the
  Scheduler's weekdays read in rows.
- ✅ One way of saying each thing, its words (plan 12c): one name per command in the menus and
  the toolbar (**Resume**, **Stop**, **Delete**, **Delete with files**, **Delete completed**,
  **Remove from queue**, **Ask trackers again**), sentence case in menus, columns, window titles
  and Options, **Download now** / **Later** at the end of every add window, the same colon,
  ellipsis and error wording everywhere, sizes written alike in the list and the progress window
  with one space before the unit, **KB/s**, **MB/s** and **MB** (on the phone page too), and the
  list's dates without seconds, and without the year when it is this year. The help pages and the
  mockup name things as the app does, and the help pages' pictures were taken again after 12d.
- ✅ One visual system (plan 12d): one browse button (a square "…" as tall as a box) everywhere,
  the 1 pixel hairline for every separator in every theme, focus rings only from the keyboard,
  the title bar's search box drawn as every text box, one loading look (a spinner and a line),
  one card frame for cards, one tick stroke and one paragraph line height (theme sizes `radius.card`,
  `tick.width`, `line.paragraph`), Time left wide enough for "59 min 59 sec", and the RSS feeds
  and Link grabber forms on the dialogs' label column and control height.
- ✅ Plan 12's audit fixes: only a file goes to the Recycle Bin (a gallery's folder never does,
  and a file that can't be read is said, not taken for gone), Delete's kept downloads said in
  the status strip when the question is off, the empty list offers **Clear search** only when
  the search is what hides the downloads, one **Refresh download address...** label, the last
  labels with colons, "Bytes" and "All Downloads" in line, and the loading look in the crash
  window, the Helpers setup and Options' DNS test and account sign-in.
- ✅ The Done window opens the right thing (plan 13a): a download saved as a folder opens its
  main file (the largest, when it is at least half the total and four times the next) and **Open
  folder** shows it selected inside the folder, or opens the folder itself when there is none
  (it opened the folder's parent); **Open**'s arrow lists the largest files and **Open with...**;
  a file moved or deleted is said in the window, Open greyed and Open folder the default; Alt+O
  and Alt+F; the size line drops its byte count.
- ✅ A new download window (plan 13, `design/graphite/plans/13-download-window.md`): one large
  reading and a strip drawn from the real connections or torrent pieces, details that open to the
  side, one list of what to do when a download finishes, torrent commands in the window, a way to
  stop sharing one finished torrent, and a Done window whose Open opens the main file of a
  download saved as a folder. 13a, the Done window's behaviour (see above). 13b, the window's
  structure: no tabs, a compact window and Details that widen it to the right and keep it on the
  screen, the limit and one When done list in Details, Stopped / Stop, Show / Hide details, the
  filled-button rule, Refresh download address... on an expired link, Stop asking first where
  the server can't resume, the torrent commands in the window, and Stop sharing / Start sharing
  for one finished torrent in the Torrent menu. 13c, the window's look: the name, one large
  reading with the time left, a 6-point strip of the file's real segments (or a torrent's
  pieces, lit by how much is in) and the detail line; in Details, the facts in a key column
  (Server, Can resume, a video's Format and Downloaded by, a torrent's Peers, Sent, Ratio and an
  exact Pieces count), a speed graph of the last minute with the limit dashed, and sorted,
  fixed-height tables under underlined tabs. 13d, the states' and the Done window's look: each
  state drawn from what the download already says (stopped in grey, an error's missing part
  hatched with its reason in a line of its own, a size not known, waiting in its queue,
  finishing, joining, a torrent checking its files or sharing, a web page, a debrid service,
  can't resume), and the Done window in the same layout ("Done" with the size, the files, Saved
  to as a link, Open | ▾ as one split button) whose name row drags the file out or copies it with
  Ctrl+C. The help pictures of these two windows are taken again.
- ✅ The download window's audit fixes (plan 13c, 13b, 13d): the strip keeps its segments to the
  end of a download (a tiny last part runs on from its neighbour), the tables' size and number
  columns fit what they show, the detail line cuts a long speed at its end, an expired link says
  how to carry on, a download stopped before its first byte reads a dash, and the compact window
  no longer copies a torrent's files, peers and trackers every frame.
- ✅ Plan 13's audit fixes: the Done window says a file gone from its first frames (looked for
  off its thread), lists a gallery's or a debrid folder's files, tells files of one name apart,
  keeps itself and says why when Open folder's folder is gone, wraps its reason over two lines
  and drops the empty file-count line of a single file; "Don't show this window again" and
  Options reach progress windows already open whose When done wasn't changed by hand.

## Version 1.2.0

Released 2027-01-02: the download list redesigned, with a download's details in it instead of
windows of their own (plan 14), and fixes.

- ✅ The download list redesigned; details in the list instead of per-download windows (plan 14,
  `design/graphite/plans/14-download-list.md`). Done: the list's model (14a): view tabs (All,
  Active, Sharing, Waiting, Errors, Finished) and a Type menu in place of the Categories tree,
  five columns sorted by a click on their heads, Display options (row height, columns, Show
  finished downloads), each row's state, note and hover commands, a menu by the row's state, a
  bar for several selected rows, the empty states, Stop's question where the server can't
  resume, F6, and Delete for a category in Options → Save to; and its look (14b): a ring for each
  row's state, icon commands, the header with the total rate, the floating selection bar, and
  Stop's question at the Stop pressed; and the details dock under the list (14c) in place of the
  Details pane, its toolbar button and the Torrent submenu: a download's command, progress, Info,
  connections, and a torrent's files, peers and trackers; a start with the window shown opens it
  instead of a progress window; and the progress and Done windows are gone (14d): a download that
  starts or finishes shows in the list alone; and the dock's look (14e): the progress on one line
  over a thin strip, a filled speed graph, framed tables, its parts one under the other in a
  narrow window; and a small window over the tray for downloads started while Grabbit is hidden
  there, a Windows notification for each finish and failure, and a red taskbar button while a
  download is failed (14f); and the small window's look (14g): the list's rings, quiet commands,
  what finished or failed on a card, at the notification area's corner whatever side the taskbar
  is on, and the help pages' pictures of the list and the details taken again; and the website's pages
  and pictures
- ✅ A download started early behind Download File Info, given another name or folder and left
  for Later, is started by its queue under its new name, never under its old one (by a queue, a
  download limit's end or a network adapter coming back); its finished file was deleted
- ✅ Screen readers read where a download's server is and how near; it was painted only
- ✅ A freeze inside a Direct3D 12 graphics driver (Intel's, NVIDIA's, AMD's) moves Grabbit to
  OpenGL from the next start, as a freeze inside OpenGL's driver already did
  ([#135](https://github.com/HUMBLEF0OL/grabbit/issues/135), upstream issue 847)

## Being worked on

These ship in a later version, when they're ready.

### Being built

- 🔄 Videos sent in pieces (HLS, DASH) downloading several pieces at once, as many as a file's
  connections ([#531](https://github.com/anefzaoui/misterdownloadmanager/issues/531)): in review;
  a video in one file (most of YouTube's) still comes over one connection
- 🔄 In English, the list's dates on the system's 12- or 24-hour clock
  ([#392](https://github.com/anefzaoui/misterdownloadmanager/issues/392)): in review
- 🔄 Help: when an antivirus or VirusTotal flags MDM
- 🔄 A torrent's upload speed, peers and share ratio in the download list
  ([#357](https://github.com/anefzaoui/misterdownloadmanager/issues/357)): they are now in the
  row's note and the details (plan 14), no longer as columns
- 🔄 The browser extension's media list naming a file after its page, as an option: in review
- ✅ A new look, "Graphite": a theme with its own colours, icons and typeface, the main window
  and every dialog restyled, with an optional paste bar and details pane; the plan and mockups are
  in `design/graphite/`. Done: the Graphite theme in **View → Theme** (its colours, rounded
  corners and controls, light and dark, in today's layout) and its icons (Tabler's outline
  icons, in one colour), its typeface (Geist, built in, a theme's choice), and the theme switch,
  colours and extra icons its new layout will use, and the main window's new layout under Graphite
  (menus and a Find button in the title bar, icons and shortcuts in the menus, a grouped toolbar,
  a flatter Categories tree, progress in the Status column, a quieter status bar), and
  Graphite's own icons in the Options pages, the helpers window, the drag handle, the
  Scheduler's queues and the Server row, and Graphite as the only look (the Classic layout and
  the old themes removed, with the theme-file keys only they used; Windows' high contrast is
  followed again once a high-contrast Graphite comes back), and the paste bar and details pane
  (an address box under the toolbar that adds a download as Add URL's OK does, and a pane beside
  the list with the selected download, its progress and its buttons; both shown or hidden in
  **View**, the pane also with the toolbar's **Details**), and the dialogs' common parts (a
  footer with the default button last, a label column, a file card, status banners) with the
  first dialogs laid out on them: Add URL, Download File Info, Download later and Duplicate
  download link, their keys unchanged, and the progress window's buttons (Pause or Resume last
  and filled), its status with an icon and a failed download's reason in an error banner,
  Download complete (a card with the file's icon and size, a drag strip), Speed Limiter settings
  and File Properties on them too, with the Hide tab button at the page's top right, the torrent
  window's General-tab banner while it is shared, and the screenshot script's way to open a
  failed download's window and the tab row's menu, and the torrent, video and list dialogs on
  them: Add torrent (its looking-up ring in the progress bar's colours), Torrent settings, Add
  trackers, Files already there, Download video and its playlist, Download a gallery
  (gallery-dl's answer in a banner), the video helpers' offer and Helpers, Batch download, Link
  grabber and RSS feeds, and the organising and short-question dialogs on them
  (the Scheduler and Enter queue name, the queue's turn-off countdown, Find file, Add, edit and
  Delete category, Confirm deletion, Redownload and the other yes-or-no questions, Check for
  updates, About, Keyboard shortcuts, Tell a friend, Verify checksum, the crash report, Archive
  password, 7-Zip needed, Create folder, Download limits, the notices, the browser extension's
  offer and the drop target; "Add many downloads" is that Confirm), their keys unchanged, the
  Scheduler at the mockup's 800 wide and short enough for a 1080p screen at 200 %, and the help
  pages, the website's Themes page, its theme prompt and
  llms.txt describing Graphite as the only look (its picture there comes with the new
  screenshots), and the Options window's pages listed down the side (each with its icon and
  title at the top, OK and Help in a footer; Up and Down added to its keys, and Ctrl+Shift+Tab
  going back a page), at the mock's 820 x 520, and the windows its pages open on the dialogs'
  common parts (DNS settings, Add an account, Addresses left to the browser, Keys, Test browser
  integration, Download panels, Pair a device, New and Edit login and exception), their keys
  unchanged, and the General, File types, Save to, Downloads and Connection pages on them (a
  label column, hairlines in place of group boxes, Connection's number in a spin box), and the
  other seven on them too (Remote's state and Accounts' warning in banners), and, with plan 09's
  polish, Options short enough for a 1080p screen at 200 % (its page scrolls), banners that wrap
  their title and that screen readers read, the side list as a list for screen readers, Pair a
  device centred, Add an account's hint box sized to its text.
  And the finish: filled buttons shaded from a lighter cyan at their top and progress bars
  shaded along their fill, glowing in dark mode.
  And About's mark drawn sharp, the two first-start offers without their logo band.
  And the contrast checks extended to every colour that carries text or meaning (the filled
  buttons' lighter top included) and to greyed text, screenshot entries for Create folder,
  Archive password, Add category and the drop target, and the review of the paste bar and the
  details pane: a long file name without spaces on the pane's two lines, and the screenshot
  script's details pane keeping the list's column filters.
  And the help's, the README's and the website's pictures taken again in Graphite, its tile on
  the Themes page with its picture, and a keyboard and screen-reader pass at 100, 150 and
  200 % (Options at 200 % on a 1080p screen included): the title bar's buttons, four Options
  lists, Speed Limiter's box and the offers' repeated buttons named for screen readers.
  Left (plan 09's follow-ups): a faint square behind images in light mode on Intel Iris Xe
  graphics with Direct3D (a driver workaround in the graphics library).
- ✅ The rename to Grabbit, after the new look: the name in the app, installer, extension, website
  and docs, settings, saved logins, autostart, the `.torrent` link and the browser extension
  (Grabbit was never published: no upgrade from the old name). Planned (`design/graphite/plans/10-rename-grabbit.md`); groundwork done:
  a checker that lists every place the old name is still shown (`tools/rename/check.py`) and the
  plan refreshed against today's code. Done: the name the app, the command line, the AI
  assistants' server, the remote page, the installer and the extension show (10a); the upstream
  sync's picks and pull requests (and CI on releases) stop the old name coming back with
  upstream's fixes. Done: the data folder (`%APPDATA%\grabbit`, `GRABBIT_DATA_DIR`), saved
  logins, autostart, the `.torrent` link, the browser host and the programs (`grabbit*.exe`)
  take Grabbit's names (10c; its migrations from the old names removed, never published).
  Done: the release files (`Grabbit-<version>-…`), the website address in the app, the Firefox
  add-on's ID, and the website, help, README and other docs say Grabbit, describe only the
  Graphite look, and the site moves to https://humblef0ol.github.io/grabbit (10d). Done: the
  Rust packages are `grabbit-*` (the code keeps its `mdm_*::` paths, so upstream's fixes still
  apply) and the removed themes' control styles are gone: a theme file naming one gets
  Graphite's (10e). Done: the pictures in the README, help, docs and website that showed the old
  name are taken again and say Grabbit
- ✅ Grabbit signs its own releases: Update now trusts Grabbit's release key, and each release's
  checksum list is signed with it
- ✅ The website in Graphite, as Grabbit: the home page rebuilt around the real app at work (a
  centred stage, then a walk through adding, downloading, torrents and video as you scroll), the
  benchmark's seven medians drawn from its results file, the Grabbit mark and Geist, light and
  dark; every other page in the same colours, type and buttons, the Grabbit name and mark in
  the header and footer, and the video window's picture taken again in Graphite; the site's
  install manifest and search data carry Grabbit's name, mark and colours, the home page's walk
  through reads in full without JavaScript, and its stylesheet and script are never served stale
  after an update. The pages' own text says Grabbit too since the rename above (10d)
- ✅ The website's tab icon is Grabbit's mark: its `favicon.ico` was still the old name's, and
  the icon script now writes it with the other icons
- ✅ The website in Graphite green, the app's own colours: zinc greys and one emerald green for
  Download, Grabbit's own numbers, links, focus and selection, in place of cyan and amethyst, on
  every page, light and dark (and the browser's bar colour with them); live on the website since
  2026-11-21, ahead of the next release

### Looking into

- 🔍 Code-signed programs and installer, so Windows SmartScreen stops warning. The SignPath
  Foundation's free signing didn't accept the project; another certificate for open-source
  projects is being looked into. Until then each release's checksums are signed with Grabbit's
  own release key, which Update now verifies.

### Bugs being looked into

- ✅ A progress window's title bar buttons not answering
  ([#540](https://github.com/anefzaoui/misterdownloadmanager/issues/540)): a window with a title of
  256 characters or more got the system's title bar above MDM's own; that part is fixed,
  and the progress window itself is gone (plan 14d)
- 🔄 The video button still showing after it was switched off, or its site listed, in Options
  ([#532](https://github.com/anefzaoui/misterdownloadmanager/issues/532)): fix in review
- 🔄 The browser tests: the video button's focus case ran after the one that turns the button
  off for the test site, and timed out in a full run ([#480](https://github.com/anefzaoui/misterdownloadmanager/issues/480)): fix in review
- 🔄 The video button vanishing over a hover-to-play preview (YouTube's thumbnails) before it
  can be clicked ([#503](https://github.com/anefzaoui/misterdownloadmanager/issues/503)): fix in review
- 🔄 Add URL's **Use authorization** empty for an address with a login in Options → Sites
  Logins, though the download used it
  ([#511](https://github.com/anefzaoui/misterdownloadmanager/issues/511)): fix in review
- 🔄 Windows: closing the window left MDM minimized in the taskbar instead of the notification
  area while its icon was there, among the hidden icons behind ^ (upstream issues 750, 718, 754,
  545, 534 and 527): MDM now keeps the window in the taskbar only when Windows says it has no
  icon of MDM's; fix in review, to confirm on Windows 10
- 🔄 The window freezing while Explorer was slow to answer about MDM's notification-area icon
  (upstream issue 747): asked beside the window now; fix in review
- 🔄 Two tests that fail now and then on busy CI runners
  ([#518](https://github.com/anefzaoui/misterdownloadmanager/issues/518)): the slow-flush one fixed;
  the crash-and-resume one found a real delay in saving a new download's progress, fix in review
- 🔄 The window not answering for a few seconds while Windows makes a snapshot of the disk
  (a restore point or a backup) ([#513](https://github.com/anefzaoui/misterdownloadmanager/issues/513)):
  the log and the RSS feeds are now written beside the window, as the list already was; fix in
  review, to confirm on the reporter's computer
- 🔄 The window not answering while Windows took seconds to look up the time zone for the
  queues' schedules ([#536](https://github.com/anefzaoui/misterdownloadmanager/issues/536)):
  looked up beside the window now; fix in review
- 🔄 Video look-ups failing with "WinError 448 ... untrusted mount point" when a folder on PATH
  goes through a junction Windows won't let yt-dlp cross
  ([#508](https://github.com/anefzaoui/misterdownloadmanager/issues/508)): fix in review
- 🔄 Dailymotion's embedded player from the browser's button: no formats, the embedding site's
  Referer refused ([#359](https://github.com/anefzaoui/misterdownloadmanager/issues/359)): fix in review
- 🔄 The video button staying on screen after a click on the player, in fullscreen too\n  ([#480](https://github.com/anefzaoui/misterdownloadmanager/issues/480)): fix in review
- 🔄 A magnet link handed over while Add torrent is already open being dropped without a word
  ([#507](https://github.com/anefzaoui/misterdownloadmanager/issues/507)): fix in review
- 🔄 A freeze when a video finishes, while its file is marked as downloaded from the web
  ([#510](https://github.com/anefzaoui/misterdownloadmanager/issues/510)): fix in review
- ✅ A bright white line under the menu bar in dark mode
  ([#379](https://github.com/anefzaoui/misterdownloadmanager/issues/379)): gone with the old looks
  (Graphite, the only one, never drew it)
- 🔄 Closing the main window follows a setting (on by default, MDM keeps running), and with no
  tray icon the window goes to the taskbar instead of vanishing: fix in review
  ([#457](https://github.com/anefzaoui/misterdownloadmanager/pull/457))
- 🔄 Download File Info staying open but invisible, with later browser downloads waiting behind
  it ([#440](https://github.com/anefzaoui/misterdownloadmanager/issues/440)): fix in review
- 🔄 The Download video window not remembering the folder you saved into
  ([#475](https://github.com/anefzaoui/misterdownloadmanager/issues/475)): fix in review
- 🔄 Arabic and other non-Latin file names saved unreadable, from Firefox and browsers built on it
  ([#447](https://github.com/anefzaoui/misterdownloadmanager/issues/447)): fix in review
- 🔄 A file renamed to avoid a clash still showing and opening under its old name
  ([#442](https://github.com/anefzaoui/misterdownloadmanager/issues/442)): fix in review
- 🔄 Download video's message when a site's bot check (Cloudflare) refuses yt-dlp
  ([#317](https://github.com/anefzaoui/misterdownloadmanager/issues/317)): fix in review
- 🔄 RSS feeds: the rule boxes losing the keyboard after each key
  ([#353](https://github.com/anefzaoui/misterdownloadmanager/issues/353)): fix in review
- 🔄 Video progress at 100 % while still downloading, and long encoded strings as file names
  ([#344](https://github.com/anefzaoui/misterdownloadmanager/issues/344),
  [#345](https://github.com/anefzaoui/misterdownloadmanager/issues/345)): fix in review
- 🔄 A page that starts a download by script being saved instead of the file
  ([#374](https://github.com/anefzaoui/misterdownloadmanager/issues/374)): fix in review
- 🔄 A gofile share link saving a web page instead of the file
  ([#346](https://github.com/anefzaoui/misterdownloadmanager/issues/346)): fix in review
- 🔄 A server's refusal page saved under the document's name and shown as complete, where the
  browser had the file (part of [#533](https://github.com/anefzaoui/misterdownloadmanager/issues/533)):
  fix in review
- ⛔ "Hide tab" in a download's window only going back to Download status, the tab still
  there ([#326](https://github.com/anefzaoui/misterdownloadmanager/issues/326)): the window has no
  tabs since plan 13b
- 🔍 A site's bot check refusing MDM's request (testfile.org, a Cloudflare challenge): the\n  message now says so ([#376](https://github.com/anefzaoui/misterdownloadmanager/issues/376)); a way to hand the download back to the browser is still to decide
- 🔄 A download starting again by itself after Stop, when it is in a running queue\n  ([#341](https://github.com/anefzaoui/misterdownloadmanager/issues/341)): fix in review
- 🔄 A crash when removing the last feed in the RSS feeds window
  ([#321](https://github.com/anefzaoui/misterdownloadmanager/issues/321)): fix in review
- 🔄 **Open folder** on a torrent still downloading
  ([#354](https://github.com/anefzaoui/misterdownloadmanager/issues/354)): fix in review
- 🔄 Export and Import for the sites the download button stays off
  ([#424](https://github.com/anefzaoui/misterdownloadmanager/issues/424)): fix in review
- 🔄 Videos in a download's details: no percentage when the size isn't known, and the real file
  size at the end: fix in review
- 🔄 X (Twitter) videos from the media list named after the tab instead of a random file name
  ([#493](https://github.com/anefzaoui/misterdownloadmanager/issues/493)): fix in review
- 🔄 **Open folder** on Windows always starting Explorer, even with another file manager set up
  to open folders ([#446](https://github.com/anefzaoui/misterdownloadmanager/issues/446)): fix in review
- 🔄 Alt and F10 opening the menu bar with a control focused
  ([#328](https://github.com/anefzaoui/misterdownloadmanager/issues/328)): fix in review
- 🔄 Crash on Windows when a window opens while MDM falls back from Direct3D to OpenGL
  ([#337](https://github.com/anefzaoui/misterdownloadmanager/issues/337)): fix in review
- 🔄 Crash on Windows when a screen goes away while MDM runs
  ([#335](https://github.com/anefzaoui/misterdownloadmanager/issues/335)): fix in review
- 🔄 A duplicate prompt for a finished file that is gone
  ([#342](https://github.com/anefzaoui/misterdownloadmanager/issues/342)): fix in review
- 🔍 A 10-second freeze of the window after a night left open
  ([#304](https://github.com/anefzaoui/misterdownloadmanager/issues/304)): most likely the
  computer waking from sleep; waiting on the reporter's full report
- 🔄 Crash reports: a monitor that cannot open its socket exits, and an unreachable one is
  cleaned up instead of staying beside MDM: fix in review
  ([#458](https://github.com/anefzaoui/misterdownloadmanager/pull/458))

## Dropped

MDM is Windows only now. These were being built or planned for Linux and macOS; their work is
kept on the `archive/multiplatform-i18n` branch.

- ⛔ Linux and macOS: the system's yt-dlp used when MDM has none of its own
  ([#452](https://github.com/anefzaoui/misterdownloadmanager/issues/452))
- ⛔ macOS: video look-ups in a copy of MDM a browser downloaded
  ([#330](https://github.com/anefzaoui/misterdownloadmanager/issues/330),
  [#339](https://github.com/anefzaoui/misterdownloadmanager/issues/339))
- ⛔ Linux, what was left: screen readers (Orca), Flatpak browsers, native Wayland windows
  ([#164](https://github.com/anefzaoui/misterdownloadmanager/issues/164))
- ⛔ The Safari extension (macOS)
- ⛔ macOS 15 and later: Chinese text's font (PingFang)
  ([#541](https://github.com/anefzaoui/misterdownloadmanager/issues/541))
- ⛔ macOS: Persian and other Arabic-script file names drawn as boxes
  ([#533](https://github.com/anefzaoui/misterdownloadmanager/issues/533))
- ⛔ macOS: Download File Info opening behind the browser
  ([#484](https://github.com/anefzaoui/misterdownloadmanager/issues/484))
- ⛔ macOS: no icon in the menu bar ([#529](https://github.com/anefzaoui/misterdownloadmanager/issues/529))
- ⛔ Linux: Dark Mode support on Hyprland and sway
  ([#324](https://github.com/anefzaoui/misterdownloadmanager/issues/324))
- ⛔ Vulkan the default on Linux and Metal on macOS
  ([#206](https://github.com/anefzaoui/misterdownloadmanager/issues/206))

## Planned

### Look and performance

- 📋 Benchmarks against other download managers
  ([#71](https://github.com/anefzaoui/misterdownloadmanager/issues/71))
