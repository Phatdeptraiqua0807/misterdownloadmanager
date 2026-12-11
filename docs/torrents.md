# Torrents

[← Back to docs index](README.md)

MDM downloads BitTorrent files from magnet links and `.torrent` files. Torrents appear in the same list as other downloads, marked **Torrent** in the **Source** column, and can be queued and scheduled like them.

## Add a torrent

1. Click **Add Torrent** on the toolbar to choose a `.torrent` file. Or click the arrow next to it and choose **Open torrent file...** or **Add magnet link...** (also under **Tasks**).
2. **Add torrent** opens. Paste a magnet link into **Torrent**, or click **...** to choose a `.torrent` file, then click **Look up**.
3. MDM reads the torrent and shows its files as a folder tree. A `.torrent` file is read at once. A magnet link first has to get the file list from other peers, usually within seconds. While it waits, **Add torrent** shows how many peers it found, from the trackers, the DHT or your local network, and how many answered. After 30 seconds without an answer, it says what may be in the way: a link with no trackers while the DHT is off, or a firewall, a VPN or a network that blocks BitTorrent.
4. Untick the folders or files you don't want. **Select all** and **Select none** help with big torrents, and **Search** finds files by name or pattern, such as `*.srt` (see [Finding files](#finding-files)). **Selected** shows how many files and how much data you picked.
5. Check **Save to**. **Files go to** shows the exact folder. Torrents have their own category, so by default this is `Downloads\Torrents`. For a multi-file torrent downloaded directly over BitTorrent, **Create a folder for this torrent** is ticked by default. Untick it to put the files directly in **Save to**, keeping their internal folders. The file tree and **Files go to** update to match. **Rename** is disabled while there is no outer folder to name.
6. To watch a video while it downloads, tick **Download in order** (see [Download in order](#download-in-order)).
7. Click **Download Now**, or **Later** to add it to the list without starting.

MDM checks that it can write to **Save to** before it adds the torrent: a folder that is read-only or that your account may not write to is caught in **Add torrent**, with the system's reason, so you can choose another one (rather than the torrent failing once the first peer sends data). A folder that isn't there is offered to be made, as for any download.

A destination already claimed by another download, including one waiting with **Later**, must be changed before the torrent can be added. This includes unselected paths because an overlapping piece can write into them. An older torrent without a saved file claim list conservatively reserves its whole destination; choose another destination or remove that list entry without deleting its files before sharing the directory.

**Also delete the file from disk** removes the files MDM made for the torrent, each recognised by its file index and the time it was created, so a file that took the same name later is never taken for the torrent's. Files that were already there, files another download claims and files you agreed to use stay. MDM creates every ticked file of a torrent itself, empty, before it starts, so they are removed with it. Unticked files aren't made in the folder: the parts of the pieces they share with ticked files are kept in MDM's own torrent data, and go with the torrent; a file ticked later is made then, and gets them. Only empty folders MDM created are removed; existing folders and a shared **Save to** folder stay. A torrent with its own outer folder, added before this version, is deleted the way it always was. An older one-file torrent is deleted by name, from its own folder. Another older torrent (saved without an outer folder) has no record of its files: MDM keeps them and says why, so check and remove them yourself. A filesystem that gives no reliable creation time (FAT and exFAT, some network and Linux filesystems) keeps its files: MDM never deletes what it cannot recognise. Whenever **Also delete the file from disk** leaves files on the disk, MDM lists them. A **Save to** folder that does not exist yet is made, with its parents, when the torrent starts. A torrent added before this version, with its own folder or one file, takes the files already there as its own once, so resuming it or sharing it again does not ask about files MDM itself downloaded.

The torrent can only write into files MDM has checked, however it starts (**Download Now**, **Resume**, the Files tab, **Recheck**, or when MDM opens). If a file is at one of its paths and MDM did not make it (saved there after the torrent was added, replaced while the torrent was stopped, or moved to another drive by something other than MDM), MDM asks before using it. **Yes** lets the torrent use the file and write into it, and MDM never deletes it; **No** leaves it as it is and the torrent does not start. Starting it again asks again. An empty file is asked about too (a `.gitkeep`, or a file another program has just made and is about to write). If you replace a file while its torrent is stopped, starting the torrent adds it again on the file that is there now, so what you agreed to is what it writes to. When MDM opens, finished torrents are shared again only if their files are as MDM left them; one with a file that would need your permission is left stopped, and MDM asks nothing then.

An older MDM can open a list that holds a torrent saved without its own folder, but it does not know that its folder is shared: do not Move, Rename or Delete that torrent there. Its Delete with files removes every file of the torrent in **Save to**, those you agreed to use included, and **Save to** itself if that is then empty. This version recognises such a torrent again from its address, which an older MDM keeps.

<!-- steps -->

1. ![Add torrent with a torrent's files as a folder tree, the folder they go to, and Download Now](images/help/torrent-add.webp)
   *Untick what you don't want, then Download Now.*
2. ![A torrent's progress window on its Files tab](images/help/torrent-files.webp)
   *Its progress window: each file and how much of it is here.*
3. ![The Pieces tab: a square for each piece, filled once it's here](images/help/torrent-pieces.webp)
   *Pieces: the torrent's map, filling in.*

You can also paste a magnet link into **Add URL**, or drop a magnet link or a `.torrent` file on the drop target (**Tasks → Show drop target**). If a torrent is already in the list (finished ones too), MDM says so instead of adding it twice. When the new `.torrent` file or magnet link lists trackers the list's torrent doesn't have, **Add torrent** asks whether to add them: **Add trackers** gives them to the torrent in the list (its **Trackers** tab shows them and its event log says how many), **Cancel** leaves it as it is. A magnet link of a torrent in the list is recognised at once, without asking peers for its files. Trackers on your computer or your local network are never offered ([why](torrent-security.md)).

A `.torrent` file's web address works too: paste it into **Add URL** or **Torrent**, or let the browser hand the download over. MDM fetches the file, with the browser's cookies when the browser sent it, and **Add torrent** shows what it holds — unless **Save .torrent links as a normal download** is ticked in [Torrent settings](#torrent-settings), in which case `http` and `https` links to `.torrent` files download as normal `.torrent` files instead (through **Download File Info** or straight to your category's folder when **Show start download dialog** is off, with the duplicate check; magnet links and local `.torrent` files still open **Add torrent**). The browser hands `.torrent` downloads over when `TORRENT` is in **Options → File types** and either **Open magnet links and .torrent files with Mister Download Manager** or **Save .torrent links as a normal download** is on in [Torrent settings](#torrent-settings). `TORRENT` is in the list by default; a list you had before it came keeps what it had, so add `TORRENT` to it yourself. While both settings are off, the browser keeps `.torrent` downloads and opens them in your own torrent program, and the extension's button says why. **Download with Mister Download Manager** on a link always hands it over. A command line with `/n` (silent) saves the `.torrent` file itself, like any file. MDM fetches at most 10 MB: anything bigger isn't a `.torrent` file.

If some of the torrent's files are already in the folder, MDM asks before using them. **Yes** keeps them for the torrent: MDM checks them, keeps what matches the torrent and downloads the rest, which is how you continue a download started elsewhere or share files you already have. **No** (the default) goes back, so you can choose another folder and nothing of yours is overwritten.

The chosen layout is kept when the torrent is paused or MDM restarts. A multi-file torrent saved directly in **Save to** shares that directory: **Move/Rename** and folder renaming on completion are disabled for it so they cannot move unrelated files. Deleting the torrent's files leaves unrelated files and the shared destination folder in place. The layout option applies to direct BitTorrent downloads; torrents downloaded through a debrid account keep their existing layout.

Some programs (BitComet, for one) write a torrent's names in another encoding and add a UTF-8 copy of them (`name.utf-8`, `path.utf-8`); MDM shows and saves the files under the UTF-8 names. A torrent like that which was downloading in an earlier version starts those files again under their correct names, and leaves the files with the old names in the folder.

MDM refuses a torrent with file names your system can't write safely, says which name, and writes nothing. What others can see, the network switches in **Torrent settings**, blocklists and proxies: [Torrents and your security](torrent-security.md).

### Finding files

**Add torrent** and **Torrent → Files...** (and the phone's file list) have a search box over the files. What it finds stays in its folders: the folders on its way open, the others hide, and each folder's size and check box count only the files it shows. Clear the search (or press **Esc** in the box) and the folders are open or closed as you left them.

- **Text** finds every file whose name, or one of whose folders' names, holds it, in any case: `season 1`, `sample`.
- **Patterns**: `*.srt` finds the subtitles wherever they are. `*` is any part of one name, `?` one character, `[12]` one of those characters, `**` any number of folders. A pattern with a folder finds the files in that folder: `Season 1/*.srt`, `Subs/*`; one that starts with `/` starts at the top.
- **Several at once**, apart by spaces or `;`: `*.mkv *.mp4` finds both. Words without a pattern are one text (`season 1`), and the words just before a pattern are part of it (`Season 1/*.srt`). Put a text in quotes to keep it whole.
- **Leave out** with `!` or `-` before a pattern or text: `*.mkv !*sample*` finds the videos but not the samples; `!*.nfo` alone shows every file but those.
- **A regular expression** between slashes: `/e0[1-5]/`, `/\.(mkv|mp4)$/`, matched against the file's path in the torrent, in any case. One that isn't valid filters nothing, and MDM says so.

While a search shows only some files, **Select all** and **Select none** become **Select these** and **Leave these out**: they take or leave every file it shows, and a folder's check box takes or leaves the files it shows in that folder. Files the search hides keep their ticks.

**Torrent → Files...** shows a torrent's files as the same tree, with how much of each file is here (**Done**), for a torrent that is running, stopped or finished; a double-click on a finished file opens it.

### File priorities

Each file of a torrent has a priority: **Maximum**, **High**, **Normal** (the usual one) or **Skip**. MDM asks peers for the pieces of the files with the highest priority first: a **Maximum** file's pieces come before any **High** file's, and those before the **Normal** files'. A peer that has none of the highest ones is asked for the next ones it has, so no peer sits idle. **Skip** is a file left out, the same as its check box unticked: tick it again and it is **Normal**.

**Add torrent** and **Torrent → Files...** show each file's priority in the **Priority** column; a folder shows its files' priority, or **Mixed** when they differ. To change it, pick one or more rows (Ctrl-click adds or drops a row, Shift-click picks a run, Ctrl+A all of them), right-click them (or press the Menu key or Shift+F10) and choose **Maximum**, **High**, **Normal** or **Skip**. A folder's priority applies to every file in it; while a search shows only some files, to the files it shows. **Space** ticks or unticks every picked row at once.

Change a priority any time: while the torrent downloads (the next pieces asked for follow it), while it is stopped, or once it has finished (giving a skipped file a priority downloads it, as ticking it does). MDM keeps each torrent's priorities with it, through restarts and when it is added again (**Add trackers**, **Recheck**).

On a phone, each row of a torrent's files (in **Add torrent**'s **Choose files** and on **Torrent files**) has a **⋮** button that opens its priorities; a folder's sets every file in it. A file's or folder's line says its priority when it isn't **Normal**.

### Choosing files on a phone

On a phone, **Add torrent** shows what the torrent holds; for a torrent of several files, **Choose files** says how many are chosen and opens them on a page of their own. A torrent's **Torrent files** page (in its **Properties**, or in the menu of a download you picked with a long press) shows the same list, with **Open folder** above it.

- The files are shown as folders, closed at first. When all of a torrent's files are in one folder, that folder starts open.
- Each folder's check box is ticked when all its files are chosen, empty when none are, and half ticked when only some are. Under its name it says how many of its files are chosen and its size, for example "312 of 2,000 files · 4.1 GB". Tap the box to take or leave the whole folder; tap the rest of the row to open or close it.
- A file's row is its check box: tap it to take or leave the file. Under its name: its size and, on **Torrent files**, how much of it is here, or **Skipped**; and its priority when it isn't **Normal**. Its **⋮** button sets its priority (see [File priorities](#file-priorities)).
- The search box finds files by their name or their folder's name, or by a pattern such as `*.srt` or a `/regular expression/` (see [Finding files](#finding-files)); what it finds stays in its folders. The chips under it (**Audio**, **Video**, **Pictures**, **Archives**, **Other**, those the torrent has) show only files of that kind. While a search or a chip filters the list, **Select these** chooses every file it shows and **Leave these out** leaves them all out.
- **Select all**, **Select none** and **Invert** act on every file.
- The bar at the bottom says what is chosen, for example "312 files · 4.2 GB of 38 GB chosen".

Only the rows on the screen are drawn, so a torrent of thousands of files scrolls as smoothly as a small one. On **Torrent files** a change applies at once, as one change however many files it takes, even while the torrent runs. At least one file stays chosen there: when an action would leave none (**Select none**, or leaving out the last chosen folder), the first file it would have left out stays chosen and the page says which. In **Add torrent** you may leave every file out for a moment; **Download now** and **Later** wait until at least one is chosen.

## While it downloads

Double-click the torrent in the list to open its progress window. Besides the usual status, a torrent's window has five tabs:

- **Files** — each file, its size and how much of it is done. Files you unticked show **Skipped**. Tick or untick a file's box to change what is downloaded, even while the torrent runs. At least one file stays ticked. If you untick everything still missing, the torrent finishes. If a finished torrent that isn't running gets a file back, it is no longer complete: it waits as stopped until you resume it, so nothing downloads unseen, and **Resume** downloads the new files. Unticking a file never deletes it.
- **Peers** — the computers you are downloading from, with how much you received from and sent to each.
- **Trackers** — the torrent's trackers. With none, peers come from the DHT and other peers.
- **Pieces** — a map of the torrent's pieces: there, partly there, or missing.
- **General** — the info hash, pieces, peers, how much was sent, the share ratio, how long it has been shared and the folder. What was sent and the time shared add up over all of the torrent's runs: they don't start again at 0 after a pause or a restart of MDM.

A finished torrent keeps its window. Double-click it (with **On Double click** on **Properties**, the default), or right-click it → **Torrent** → **Details...**, to open it again: its files, to tick more of them, and its sharing. Its **Status** says **Sharing** while it is shared, and **General** shows its upload speed, the share ratio and its peers. Once it isn't shared, the tabs show what its files and pieces hold. On a phone, tap the torrent: its page's **Files** tab has **Choose files**.

A torrent in a queue that gets no data for 5 minutes (no peers, or none that send) keeps looking for peers, but stops holding its queue's place: the queue's next download starts meanwhile, so one torrent without peers never holds up the rest. Its event log says so, and it counts again once data comes ([Queues and scheduler](queues-and-scheduler.md)).

A file is made when its first byte is downloaded, and only a ticked one is made in the folder: what an unticked file shares with a ticked one waits in MDM's own torrent data. A running torrent keeps only the files it is reading or writing open, a few hundred at most for all of MDM's torrents together (fewer where the system allows fewer, as macOS does), so a torrent of thousands of files runs where it used to fail with "Too many open files".

A stopped torrent keeps none of its files open: you can move, rename or delete them, or open them in another program, while it waits. When you start it again, MDM opens them where they are; a file that was moved away or deleted meanwhile is made again and its pieces downloaded again. A finished torrent that is shared (**Keep sharing torrents after they finish**, in Torrent settings) keeps its files open only to read them: other programs can open, copy, run, move or rename them meanwhile.

The **Speed Limiter** tab of a torrent's window has, besides its download limit, **Limit uploading** to a speed of your choice. That limit is kept with the torrent: it applies again whenever the torrent runs or shares. A torrent can't be held under 16 KBytes/sec either way.

## Torrent commands

Right-click a torrent in the list and open **Torrent**:

- **Files...** — the torrent's files in a window of their own, to tick or untick them, running, stopped or finished.
- **Details...** — the torrent's window (above), finished or not.
- **Recheck files** — reads every piece of the torrent's files and checks it, for example after you moved files in or a disk had errors. A running torrent goes on afterwards and fetches what is missing. A stopped one stays stopped. Its event log says how much was found: a finished torrent with a damaged piece becomes stopped, and resuming it fetches the piece again.
- **Reannounce** — asks the torrent's trackers for peers again now, instead of waiting for their next round. It works while the torrent runs or is shared.
- **Share limits...** — gives this torrent limits of its own for sharing it once finished, in place of Torrent settings' limits for all torrents: **Stop at a share ratio of**, **Stop after sharing for … minutes** and **Stop after sending nothing for … minutes** (shared without anyone taking anything from it), whichever comes first. **When a limit is reached** says what happens then: **Stop sharing** (it stays in the list, as with Torrent settings' limits), **Remove it from the list** (its files stay) or **Remove it and its files** (it goes, with the files MDM made for it; files that were already there stay). That last one is asked about once, in a confirmation window, when you choose it. **Use the limits in Torrent settings** goes back to those. Its event log says which limit stopped it. On a phone: select the torrent, then **Share limits** in its menu, the same choices on a page.
- **Add trackers...** — adds trackers, one address a line (`http`, `https` or `udp`). They are kept with the torrent, after the ones it has, and the **Trackers** tab shows them. A tracker on your computer or your local network is refused: MDM never contacts those ([why](torrent-security.md)).
- **Download in order** — downloads the torrent's files from their start (see below). Click it again to go back to the rarest pieces first.
- **First and last pieces first** — with **Download in order**, each file's first and last pieces come before the rest. It's on by default.
- **Copy magnet link** — copies a magnet link for the torrent, with its trackers.
- **Save .torrent file as...** — saves a copy of the torrent's `.torrent` file where you choose, named after the torrent, for example to add it to another computer or another program. MDM keeps one for every torrent, so it works after the torrent finished too. A magnet link has one once its list of files is known (before that the item is greyed).

Each command's outcome goes into the torrent's event log; hover its **Status** cell in the list to read it.

## Download in order

By default MDM downloads the pieces that the fewest peers have first, as BitTorrent programs usually do. That way a piece only one peer has is fetched before that peer leaves, and MDM can pass it on to others sooner. On MDM's test swarms it finished just as fast as downloading in order, and it was the only order that finished when a scarce piece's only holder left.

**Download in order** gets a file's start first instead, so you can watch a video while it downloads: open it in your player once the first part is in. Tick it in **Add torrent**, or choose **Torrent → Download in order** in the list's right-click menu, any time, even while it runs. The next pieces asked for follow the new order.

- With **First and last pieces first** (on by default), each file's last pieces come early too. Most video files keep their index at the end, and a player reads it before anything plays.
- Several files are downloaded one after another, sorted by name.
- Slower peers take pieces a little further on, so the start isn't waiting for them.

A torrent in order isn't faster to finish, and it helps the swarm less: use it for what you want to watch now.

## RSS feeds

Many sites publish their new torrents as an RSS or Atom feed. MDM can watch feeds, list what they hold, and add the new torrents you want by itself. Choose **Tasks → RSS feeds...**, or click the arrow next to **Add Torrent**.

![RSS feeds: the feeds MDM follows and their items](images/help/rss-feeds.webp)
*RSS feeds, and the rules that pick what to download.*

**Feeds** tab:

- Type a feed's address into **Feed address** and click **Add feed**. MDM fetches it at once, then every 30 minutes; change that under **Check feeds every ... minutes**, 5 at the least.
- Pick a feed on the left to see its articles. An article with a torrent shows a torrent icon and its size when the feed gives it. Double-click one, or select it and click **Download...**, to open **Add torrent** with it, as for any magnet link or `.torrent` address.
- **Refresh** fetches the selected feed now. **Remove** stops watching it. A feed that can't be read is shown in red, and its line at the bottom says why.

**Download rules** tab: a rule adds the torrents of new articles whose titles it matches, without asking.

- **Must contain**: words the title must contain, all of them, in any order. `|` separates alternatives (`1080p|2160p`), and `*` and `?` are wildcards. Case doesn't matter.
- **Must not contain**: words that make the rule skip an article, written the same way.
- **Regular expressions**: the two boxes hold regular expressions instead.
- **Episodes**: which episodes to take, read from `S01E05` or `1x05` in the title. `1x2` is season 1 episode 2, `1x5-8` episodes 5 to 8, `2x1-` everything from season 2 episode 1 on, and `3` all of season 3, separated by `;`. Empty: any article. A rule takes each episode once: a second release of an episode it already added is skipped.
- **Save to**: the folder its torrents go to; empty, the Torrents category's folder. **Add them without starting them** adds them as **Download Later** would.
- **Feeds**: the feeds it watches; none ticked, all of them.

Rules only look at articles that are new since the feed was last fetched, and a feed's first fetch only lists what is there. So adding a feed or a rule never downloads a whole backlog. **Matches ... articles now** shows which of the articles the feeds hold now the rule matches, to check it; download those by hand. A torrent the list already has isn't added again, and neither is one whose files are already in the folder: MDM never writes into files it didn't make without asking. The bottom line of the tab says what the rules did last, and a torrent a rule added says so in its event log.

Feeds and rules are kept in `rss.json` in MDM's data folder. MDM reads at most 5 MB of a feed.

## Torrent settings

Choose **Tasks → Torrent settings...** (or the arrow next to **Add Torrent**):

![Torrent settings: sharing, limits and what others can see](images/help/torrent-settings.webp)
*Tasks → Torrent settings...*

- **Keep sharing torrents after they finish** — on by default, with guard rails, and never without your knowing it: the first time a torrent finishes, MDM asks once, in a small window, **Yes, keep sharing** or **No, don't share**, and says what sharing does and where it stops. Your answer sets this switch; change it here any time. Until you answer, the finished torrent waits, not shared; closing the window without an answer counts as no for that torrent, and MDM asks again the next time. Sharing sends pieces of what you downloaded to other people downloading the same torrent, the way you got them.
  - **Stop sharing at a share ratio of** — a finished torrent stops being shared once it has sent that many times what it has (1.00: as much as you downloaded). On at 1.00 by default (lists from before version 0.6.0 keep what they had). On a private tracker that asks for more, raise it or turn it off.
  - **Stop sharing after sharing for … minutes** — or once it has been shared that long, over all its runs. Off by default.
  - **Pause sharing on metered connections (mobile data, hotspots)** — on by default. While your connection is metered, finished torrents pause their sharing, and go on once it isn't. Windows: a connection whose cost isn't unrestricted (a phone's hotspot, mobile broadband, a Wi-Fi or Ethernet you set as a metered connection in Windows' settings). Linux: what NetworkManager calls metered (it guesses for a phone's hotspot; you can set it per connection); without NetworkManager nothing counts as metered. Android: anything but Wi-Fi or Ethernet, and a Wi-Fi Android calls metered (**Share over Wi-Fi only** in Settings → Torrents). macOS doesn't tell MDM, so nothing counts as metered there.

  A torrent with its own limits (right-click → **Torrent** → **Share limits...**) follows those instead. A torrent stopped by a limit says so in its event log, and isn't shared again when MDM starts. Raise or turn off the limit to share it again. In the download list a finished torrent being shared says **Sharing · stops at 1.00** in its **Status**, or **Paused (metered)**; **Stop** stops its sharing.
- **Limit uploading for all torrents to** — off by default. Caps what all your torrents together send to other peers, while they download and while they share. A torrent's own upload limit, in its progress window, applies on top of it.
- **Use at most half of my upload speed (measured automatically)** — on by default. All your torrents together upload at most half of what your connection can send, so browsing, calls and games keep the rest. MDM measures it the first time a torrent shares on a network: for 30 seconds sharing runs without this cap, and the best rate it keeps for 5 seconds is your upload speed. The measure is kept for a day for that network (by a code made from the network's name, never the name itself); another network is measured again. While torrents sit at the cap for a minute because peers want more, MDM measures again, at most once an hour, and keeps the higher result, so the cap can only grow from what it saw. If peers asked for too little to tell, torrents upload at most 32 KB/sec until another try 5 minutes later. The line under the switch shows the last measure and the cap it gives. When your own **Limit uploading for all torrents to** is lower, yours applies.
- **Open magnet links and .torrent files with Mister Download Manager** — Windows then opens magnet links in your browser and `.torrent` files in Explorer with MDM. This is for your Windows account only. It also lists MDM in Windows' **Settings → Apps → Default apps** for `MAGNET` and `.torrent`. A program already chosen there (or in **Open with**) stays first, because Windows lets only you change that choice: when you turn the setting on and Windows still opens them with another program, MDM says which and opens its own **Default apps** page, where you set **MAGNET** and **.torrent** to Mister Download Manager. Firefox can keep a choice of its own for magnet links: when **magnet** is listed in its **Settings → General → Applications**, set its action to Mister Download Manager (shown as the default once Windows has it) or to **Always ask**. The setup can turn it on for you. It also decides whether the browser add-on hands `.torrent` downloads and plain clicks on `magnet:` links to MDM: off, they stay with the browser for your own torrent program, even with `TORRENT` in **Options → File types** (right-click → **Download with Mister Download Manager** still sends them). With **Save .torrent links as a normal download** ticked, a `.torrent` download still comes to MDM, saved as a file; magnet links stay with the browser. It starts as you chose in the setup; a portable copy, or an MDM updated from an earlier version, starts with it on when your system already opens `.torrent` files with this MDM (or you had ticked it), off otherwise. From then on it stays as you leave it. On Linux it makes MDM your desktop's default app for them; on macOS, their default app (Finder offers MDM in **Open With** for `.torrent` files either way, and a double-click opens them in MDM when no other app is their default).
- **Save .torrent links as a normal download** — off by default. Turned on, `http` and `https` links to `.torrent` files from the browser (even when **Open magnet links and .torrent files with Mister Download Manager** is off) or pasted in **Add URL** download the `.torrent` file itself like any other file, following **Download File Info** (or straight to your category's folder when **Show start download dialog** is off) and the duplicate check. It leaves magnet links as they were (the switch above decides where they go), and `.torrent` files opened from your computer or dropped on MDM still open **Add torrent**.

- **Connect over uTP too (UDP)** — on by default. uTP is BitTorrent over UDP. Many peers (qBittorrent's, µTorrent's, Transmission's and others) take uTP, and some take nothing else: without it, MDM can't reach those, and a torrent with few peers may find almost none. MDM tries TCP first and uTP when TCP doesn't answer within a second, on the same port it listens on, so uTP needs **Accept incoming connections** on. A SOCKS5 proxy carries only TCP, so with **Use the proxy** on, uTP is off. A chosen network adapter holds uTP's socket too.

- **Add the trackers of this public list to public torrents** — off by default. While it is on, every public torrent also asks the trackers of a public tracker list, so it finds peers sooner, above all an old torrent whose own trackers have gone quiet: the ones you add from then on, and those already in your list (once, when you turn it on). The list is [ngosang/trackerslist](https://github.com/ngosang/trackerslist)'s best trackers unless you type another address in the box (one tracker per line). MDM fetches it with its own downloader, through your proxy and network adapter, once a day (an hour later when a fetch failed), and keeps the last good copy: a new torrent never waits for it, and takes the list as last fetched. When a newer list brings new trackers, each torrent gets those too. A **private torrent** (one from a private tracker, marked so inside the torrent) never gets them: it may only ask its own trackers. Turning it off doesn't take away the trackers already added. Each torrent's **Trackers** tab shows them, and its event log says how many were added. `misterdownloadmanager-cli torrent-get` follows the same switch.

- **Own trackers...:** opens a window for your own trackers, one address a line (`http`, `https`, or `udp`), empty by default. Every public torrent you add from then on also asks these trackers, right after its own trackers and before the public tracker list if both are used (duplicates are added once). Addresses on your computer or local network are refused, private torrents never get them, and torrents already in your list keep their trackers (use **Add trackers...** in the right-click menu for those). `misterdownloadmanager-cli torrent-get` follows this setting too.

The same window has the network switches (incoming connections, the port, UPnP, uTP, the DHT, a SOCKS5 proxy), the blocklist and the public tracker list: see [Torrents and your security](torrent-security.md).

MDM starts its torrent engine the first time you add a torrent. If you never use torrents, it never listens for peers.

When the network comes back after a drop (Wi-Fi reconnecting, the computer waking from sleep, a VPN connecting or switching), MDM notices within a few seconds and calls the torrents' peers again at once, and asks their trackers and the DHT again, so a download picks up where it was instead of waiting minutes for each peer's next try. Each peer is called once for it; a tracker is still never asked sooner than its minimum interval. Behind a SOCKS5 proxy, a drop the computer itself doesn't see (the router losing its line while Wi-Fi stays up) is noticed only through the DHT, which is off there, so those torrents come back on their own, as before.

To find peers without trackers, MDM joins the DHT through four public routers (`dht.libtorrent.org`, `dht.transmissionbt.com`, `router.bittorrent.com` and `router.utorrent.com`); any one that answers is enough. It keeps the DHT nodes it found for the next start, so later starts don't depend on those routers.

MDM's log (`logs\mdm.log` in [MDM's data folder](crash-reports.md#where-reports-are-kept)) says where it listens, for example `torrents: listening for peers on TCP and uTP (UDP) port 51413 (every address, IPv4 and IPv6: [::]:51413)`. That is one socket for IPv4 and IPv6 (and one UDP socket for uTP), so on Windows `netstat -ano -p tcp` (IPv4 only) doesn't list it; `netstat -ano` or `Get-NetTCPConnection -State Listen` does, under `[::]` or `::` (and `Get-NetUDPEndpoint` the uTP one).

On a Linux system without CA certificates (a minimal install without the `ca-certificates` package), torrents still work: peers, the DHT and `http://` trackers. An `https://` tracker can't be checked there, so MDM skips it; install that package to use those too.

With a debrid account, torrents and magnet links can go to the service instead of to peers, and MDM downloads the files from it over HTTP: see [Torrents through the service](debrid.md#torrents-through-the-service).

## Next steps

- [Queues and the Scheduler →](queues-and-scheduler.md)
- [Video downloads →](video.md)
- [The download list →](download-list.md)
