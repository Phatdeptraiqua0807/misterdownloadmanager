---
name: Acceleration and resume
title: Download accelerator that resumes: up to 32 connections, crash-safe resume, mirrors
headline: Every connection at once. Picked up where it stopped.
line: A file split over up to 32 connections, re-split until the last byte, and resumed after any crash.
lede: MDM splits a file into parts and downloads them side by side, then keeps every connection busy until the last byte. If the line drops or the computer restarts, the download carries on from where it was.
description: How Mister Download Manager speeds up downloads and finishes the ones that stop: up to 32 connections per file, resume after a crash or a dropped line, expired links brought back, other addresses for one file.
group: downloading
order: 10
since: 0.1.0
shot: /assets/screens/progress-light.webp
shot_alt: The progress window: one file over eight connections, each one's share of the file drawn as it fills
where: Options → Connection
help: connections-and-speed.md
---

## No connection sits idle

MDM opens 8 connections by default, and you can set anything from 1 to 32 in **Options →
Connection**. When a connection finishes its part, it takes over half of the largest part still
left, so the work is shared out again and again until the file is done. A connection that falls
far behind the others is dropped and opened again.

The progress window draws it as it happens: a bar of the whole file with each connection's
start and progress, and a table with what every connection is doing right now.

## Measured, not claimed

On the same PC, downloading from a test server on that PC, MDM fetched a 1 GiB file in 1.0 s
against IDM 6.42's 5.5 s, and a 256 KiB file in 0.03 s against 3.1 s: the medians of alternating
runs. It is a loopback test: it times the programs, not an internet connection. The
[benchmark page](/benchmark.html) has every run, the method and the raw data.

More connections help only where a server sends each one at a limited speed. Most servers allow
a few connections per address, and MDM notices when one says no: it stops asking that server
for more and lists what it learned under **Exceptions** in **Options → Connection**. You can set
a number for a server yourself there too.

## Rules by site

<!--@coming 0.6.0-->

**Options → Connection → Site rules...** gives every download from a site (`*.example.com`) its
own User-Agent, extra request headers, number of connections, a browser's way of connecting
from the first request, or a proxy: none, or one of its own, so only the sites that need a proxy
go through one. A stopped download's **Properties → Connection...** changes its own
headers, proxy and connections, and MDM still checks the file is the same one before it goes on.

## More than 32, if you want them

<!--@coming 0.5-->

**Allow more than 32 connections** in **Options → Connection** raises the limit to 128 per
download, for server exceptions too. The command line's `-c` takes 1 to 128.

## Resume that survives a crash

MDM saves how far each part has got as it goes. A download picks up where it stopped after you
pause it, after the connection drops, or after Windows or MDM itself crashes. A connection that
fails is retried on its own, and the table shows **Retrying** with the reason.

Before it continues, MDM checks that the file on the server is still the same one, so a changed
file never gets stitched onto an old half. When a server can't send a file in parts, the
progress window says **Resume capability: No** before you rely on it.

## Straight to disk

Each connection writes directly into the file's place on disk, in a part file next to the
final one. There is no temporary folder and no joining step at the end: when the last part
arrives, MDM checks the size and renames the file.

[Resume a broken download](guide-resume-broken-download.md) shows what to do when a link has
expired.

<!--@coming 0.6.0-->

## Other addresses for the same file

Give a download extra places to get the same file, and MDM takes parts from all of them at once.
It checks first that each one holds the very same file, and drops any that fail. See
[Mirrors](/features/mirrors.html).

## Kind to the server, and to your line

MDM asks a server only for what it needs. The end of a download no longer waits on one quiet
connection, and a server that allows only one connection keeps it. Videos, too, come down
through this engine, many connections at once, under your speed limit: see
[Video downloads](/features/video.html).

## When a site turns programs away

Some sites check who is asking and refuse what isn't a browser. When that happens, MDM asks
again the way your browser does, with your browser's cookies for that site only, and goes on
with the download. It connects like a browser; it doesn't solve captchas, and it doesn't open
content that is paid for or copy-protected. [Site rules](/features/site-rules.html) lets you
set this, a proxy or a User-Agent for one site.

<!-- slot acceleration/F04: shot options-downloads.webp, light and dark (Options → Downloads, User-Agent). Alt: "Options on its Downloads page, with the User-Agent for downloads you add yourself set to Automatic" -->

## A download that never ends

An internet radio or a camera feed that never says its size can be stopped and kept as a
finished file instead of lost. See [Live streams and parts of
videos](/features/live-and-parts.html).

## Move it while it's paused

**Move/Rename** works on a download that hasn't finished. It resumes in the new folder from where
it stopped, after checking there is room when the new folder is on another drive.
