---
name: Download list backup
title: Back up your download list and restore it anywhere
headline: Your whole list, in one file.
line: Save every download, queue, category and setting in one file, and bring them back here or on another computer, never twice.
lede: Moving to a new computer, or reinstalling? Save your whole download list in one file and import it there. Every download comes back with its address, folder, file name, category, queue and state, and nothing already in the list is changed.
description: Mister Download Manager saves the whole download list, its queues, categories and settings in one file, and imports it on another computer without duplicates and without passwords.
group: organising
order: 165
since: 0.6
where: Tasks → Export → Download list backup...
help: download-list.md#backing-up-the-list
---

## One file holds the list

**Tasks → Export → Download list backup...** saves every download, with its address, folder, file
name, category, queue, state and sizes, together with your queues and their schedules, your own
categories and your settings, in one file (`mdm-download-list.json`). Keep it as a backup, or
take it to another computer.

## Import adds, and never twice

**Tasks → Import → Download list backup...** shows what the file holds before anything changes:
how many downloads it adds, and how many are in your list already. Those are never added twice.
The others come in at the end of the list and join their queues and categories. Nothing already in
your list is changed or removed, a running download least of all. Your settings come in only if you tick **Also import the settings**, and then you
see each change before it is made.

## Nothing starts by itself

A backup may come from someone else, so nothing in it runs on its own: unfinished downloads come in
stopped and new queues with their schedule off, until you start them. A download whose folder isn't
on this computer, or is aimed at a system folder, a startup folder or a network share, saves to
its category's folder here instead.

## No passwords in it

Passwords and sign-ins stay in the system's keychain and are never in the file: not the proxy's,
not the sites' logins, not the debrid accounts'. A sign-in written in an address is left out too.
A file saved by a newer MDM is read as far as this version understands it, or it says which
version to update to.
