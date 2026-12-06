---
name: Mirrors
title: Download one file from several servers at once with mirrors
headline: The same file, from more than one place.
line: Give a download extra addresses for the same file, and MDM takes parts from all of them at once.
lede: Many projects publish a file on several servers. Give MDM those extra addresses, and it pulls parts from each one side by side. If one is slow or fails, the others carry on.
description: Mirrors in Mister Download Manager: add other addresses for the same file and download from several servers at once. MDM checks they hold the very same file, and drops any that fail.
group: downloading
order: 15
since: 0.6
where: A stopped download's Properties → Connection... → Mirrors
help: connections-and-speed.md#mirrors
---

<!-- slot mirrors/F01: shot mirrors-connections.webp, light and dark (a running download's progress window; the Connections table naming the mirror each connection reads from; a Linux ISO with two real mirrors). Alt: "The progress window of a download: each connection names the server it takes its part from" -->

## How to use it

1. Stop the download, or add it with **Later**.
2. Open **Properties → Connection...** and write the other addresses in **Mirrors**, one a line.
3. Resume. MDM takes parts from the mirrors as well as from the first address.

The command line does it with `--mirror <address>`, as many times as you like.

## Only if it is the very same file

A mirror is used only after MDM has checked it. It asks the mirror and the first address for the
same few pieces of the file (its start, its middle and its end), and the mirror must take parts
and hold the same bytes. If you give the file's checksum when you add the download, MDM checks
the finished file against it too.

## Safe for your sign-in

A mirror gets none of the download's cookies, login, referring page or headers. It only sees
MDM's own name. It goes through the same proxy and network adapter as the download.

## A mirror that fails is dropped

One that refuses, sends a web page or sends another file is dropped at once. One that keeps
breaking off is dropped after three failures in a row. The parts it had go back to the others,
and the download goes on. A mirror never makes a download fail.

The progress window's **Connections** table shows which mirror each connection reads from, and
the download's log says how much came from each.

## The limits, plainly

- Mirrors work for files MDM's own engine downloads over HTTP or HTTPS in parts. An FTP
  download, a download made through a form, or a server that can't send parts uses none.
- You give the addresses yourself.

Related: [Acceleration and resume](/features/acceleration.html).
