# Connections and speed

[← Back to docs index](README.md)

## A download's progress

A download shows its progress in its [details](download-list.md#a-downloads-details), under the list: click it there. One you start while the main window is hidden in the notification area shows in a small window over it, unless you turned that off. In the tray icon's menu, **Downloads** opens that window with every running download, a queue's too, and **Downloads in progress** opens one's details in the main window. See [The tray icon](getting-started.md#the-tray-icon).

![A download's details under the list: how far it is, its strip, its speed and the Info tab](images/progress.webp)

The details show the file's name, with where it comes from beside it (a finished one's folder), then:

- How far it is, large, or its state (**Stopped**, **Waiting**, **Error** and so on). On the same
  line, how much has come of the whole and the speed (**2.38 of 5.80 GB, 18.400 MB/s**), and the
  time left.
- A strip of the whole file. The file is split into parts that download side by side; each part
  has its own place in the strip, as wide as its share of the file, filled as far as it has come,
  with a small mark where it is being written now. With many small parts the strip is one
  plain fill. A torrent's strip shows its pieces: the brighter a place, the more of its pieces
  are in. A video's strip is one plain fill.
- **Speed, last 60 s**: a graph of the last minute, with the limit as a dashed line, so you can
  see whether the limit holds the download back. It starts empty when the details open.

In a window narrower than 900 points, **Info** and the other tabs are under these instead of beside
them.

Each state has its own look:

- **Stopped**: the strip turns grey, with how much is in and its percent beside the word.
- **Error**: the part still missing is hatched in red, how much is kept is beside the word, and the
  reason is under the strip, with what to do about it, such as **The download link has expired
  (HTTP 403). Refresh the download address and it carries on from 41%.**
- **Size not known**: the server didn't say how big the file is, so the reading is how much has
  come, with the speed beside it, and there is no time estimate.
- **Waiting**: the queue it waits in, and its size.
- **Done**: where the file is, and its size.
- Once every byte is in: **Writing the file**, or **Joining picture and sound** for a video. A
  torrent says **Checking files** while it checks its bytes, then downloads what's missing.
- **At Real-Debrid** (or your service): how far your debrid service has come; then the files
  come here at full speed.
- **Sharing**, for a finished torrent: its ratio, what it sent and to how many peers.
- **Got a web page**: the site sent a page (a waiting page, a check) instead of the file; open it
  in your browser.

**Info** has:

- **Saved to** — the folder; click it to show the download there.
- **From** — the download's address; click it to copy it.
- **Server** — where the server is, and how near. See [Where the server is](#where-the-server-is).
- **Can resume** — **Yes** if the server lets Grabbit continue the download later, **No** if it doesn't.
- **Limit** — a limit for this download only. See [For one download](#for-one-download).
- **When done** — what happens when this download finishes: **Notify me** (a Windows notification), **Do nothing**, **Exit Grabbit**, **Shut down**, **Sleep** or **Hibernate**. With the last three, **Force apps to close** keeps other programs from holding it up. All but **Do nothing** notify you first.

A video shows **Format** and **Downloaded by** in place of **Server** and **Can resume**.

**Connections** has one row per connection, with its number, how much it has received and
its speed, or what it is doing (receiving ones first, then those retrying, connecting, and done).

The buttons:

- **Stop** stops the download and keeps what it has; **Resume** continues it. When the server can't resume (**Can resume: No**), **Stop** asks first, since the download would start over: **Keep downloading** or **Stop anyway**.
- A failed download offers **Retry**, or **Refresh download address...** when its link expired or was refused. When the site sent a web page instead of the file, **Open in browser** gets past it.
- **×**, or **Esc**, closes the details; the download goes on.


## Where the server is

**Download file info**, a download's details and **Properties** show where a download's server is: its country's flag and name, then the time a round trip to it takes, such as **about 24 ms (near)**.

- **Near** (green): under 60 ms, usually the same country or the next one.
- **Medium** (amber): 60 to 150 ms, usually the same continent.
- **Far** (red): over 150 ms, usually another continent. A far server is often slower, and more connections help it most.

Hover over the line for the server's address and how the time was measured.

How Grabbit knows:

- **The country** comes from a table of address ranges that comes with Grabbit ([IP to Country Lite by DB-IP](https://db-ip.com), CC BY 4.0), looked up on your computer. Grabbit never sends the address anywhere to ask where it is. The table is updated with each release; an address that has moved since may show its old country.
- **The time** is measured from the download's own connections, as each one opens: Grabbit sends nothing extra to the server. It is an estimate (the time to open a connection, divided by its round trips: one for http, two for https), so it says **about**. The quickest connection counts.
- **A server on your computer or your local network** shows as such, with no flag.
- **Through a proxy**, Grabbit only sees the proxy, so it says **through a proxy** (with the proxy's country when it knows it) instead of guessing the server's. A VPN that works at the system level can't be seen: the country is then the server's, but the time includes the VPN's detour.
- **A content delivery network** (Cloudflare, Amazon CloudFront, Fastly, Akamai and others) serves a file from a server near you, not from the site owner's. The tooltip says so: the place is the network's server, not where the site is.
- Torrents and galleries have no single server of Grabbit's own (peers, or the many a gallery's pictures come from), so their details don't show one. A video in one file shows the server it comes from.

**Properties** keeps what the last run saw, so a finished download still shows where it came from.

## When a download finishes

The list shows it finished, and [its details](download-list.md#a-downloads-details) have **Open** (its
arrow has the largest files and **Open with...**) and, after **Saved to**, its folder: click it to see the file there. A download saved as a folder, such as a torrent of several files, opens its main file, the one it is mostly made of, and its folder shows that file; when there is no main file, **Open folder** opens the folder and **Open file** lists its largest files. If the file was moved or deleted since, the details say so, with **Open folder** in its place.

You can also drag the file's name at the top of its details into Explorer, an email or a chat to drop the file there. As when you drag a file in Explorer, a folder on the same drive gets the file moved there and another drive gets a copy (hold **Shift** to move it, **Ctrl** to copy it). The download follows a moved file: the list and **Open** find it in its new place.

## How Grabbit uses connections

Grabbit splits a file into parts and downloads them over several connections at once:

- It uses **8 connections** by default. You can set 1 to 32 in **Options → Connection → Default maximum connections**, or up to 128 after ticking **Allow more than 32 connections** there. More connections help only when the server sends each one at a limited speed and allows that many from one address; most servers allow far fewer.
- When a connection finishes its part, it takes over half of the largest part still left, so no connection sits idle while another one is still working.
- A connection that is far slower than the others is dropped and opened again.
- Some servers allow only a few connections. Grabbit notices this and stops asking that server for more. What it has learned shows in **Options → Connection** under **Exceptions**, marked **(auto)**.
- You can set a number for a server yourself: **Options → Connection → New**, then type the server's name and the number of connections.

Each connection writes straight into the file's place on disk, in a part file named `<name>.mdm.part` next to the final file. When every part is done, Grabbit checks the size and renames it. There is no temporary folder and no joining step at the end.

## Resuming

A download resumes where it stopped: after you stop it, after the connection drops, or after Windows or Grabbit crashes. Grabbit saves how far each part has got as it goes.

- A connection that fails is retried on its own. **Connections**, in its details, shows **Retrying** and the reason.
- To continue a stopped download, select it and click **Resume** on the toolbar (or **File → Resume**).
- Before continuing, Grabbit checks that the file on the server is still the same. If it changed, the download stops with **the file changed on the server**. Use **Redownload** to start again from the beginning.
- If **Can resume** (in the download's details) is **No**, the server can't send a file in parts. Grabbit then downloads it over one connection, and a download that stops has to start over.

[Resume a broken download](guide-resume-broken-download.md) covers expired links too.

## Through your VPN only: the network adapter and its kill switch

**Options → Proxy / SOCKS → Network adapter** holds every connection Grabbit opens to one network
adapter, usually your VPN's: downloads, FTP, torrents, video pages and galleries, Grabbit's own
downloads and the update check. It works as a kill switch: when the adapter disconnects, or the
VPN is switched off, nothing goes out through your normal connection. Running downloads stop with
**… is not connected**, and start again by themselves when the adapter is back. The line under
the list shows the adapter's address, or that it isn't connected. Details in
[Options → Proxy / SOCKS](options.md#proxy--socks) and, for torrents, in
[Torrents and your security](torrent-security.md).

## The DNS

**Options → Connection → DNS** chooses who turns the servers' names into addresses: the system's
DNS (the default), or an encrypted one (DNS over HTTPS or TLS) such as Cloudflare, Google, Quad9,
AdGuard, NextDNS or your own. With a network adapter chosen, Grabbit asks it through the adapter, so
the names stay inside your VPN too. See [Options → Connection](options.md#connection).

## Speed Limiter

The Speed Limiter keeps Grabbit from using all of your connection.

### For every download

1. Choose **Downloads → Speed Limiter → Settings**.
2. Set **Maximum download speed for one file** in KB/s. It starts at 10, so set it before you turn the limiter on.
3. Click **Save**. (The settings open in the main window, as the **Speed Limiter** section of [Options](options.md), listed under **Tools**; **← Downloads** goes back to the list.)
4. Choose **Downloads → Speed Limiter → Turn on**. **Turn off** gives full speed again.

**Turn on the Speed Limiter when Grabbit starts** turns it on each time Grabbit starts.

A torrent counts as one file here: each torrent gets the limit of its own. So do a video and an image gallery ([Videos](video.md#speed-limits)). A download with a limit of its own (see [For one download](#for-one-download)) keeps that one.

### For all downloads together

In the same place, tick **Limit all downloads together to** and set the speed. This caps Grabbit as a whole, however many files are downloading, torrents included. When torrents and other downloads run at the same time, each side gets at least half of the speed, and more when the other side needs less: a torrent going slowly leaves the rest to the other downloads, and the other way round. It applies whenever it is ticked, whether the per-file limiter is on or off.

Tick **Only while I'm using the computer** to apply it only while you use the mouse or keyboard. After a minute without input, Grabbit goes back to full speed.

![Speed Limiter settings](images/speed-limiter.webp)

### For one download

Click the download in the list; its details open under it:

1. In the **Limit** row, tick **Limit to**.
2. Type the speed in KB/s. The new limit applies once typed.
3. Tick **Remember for this file** to keep this limit for the file: it applies again when you resume it later, even after restarting Grabbit.

A video or a gallery takes a limit of its own the same way. For a torrent, the limit is that torrent's alone; the others keep theirs. A torrent can't be held under 16 KB/s: a lower limit gives it 16.

> Some servers drop the connection when the speed is very low. Avoid a tight limit for servers that can't resume (**Can resume: No**).

## Next steps

- [Keep some speed for everything else →](guide-keep-speed-for-everything-else.md)
- [Resume a broken download →](guide-resume-broken-download.md)
- [Connection settings in Options →](options.md)
