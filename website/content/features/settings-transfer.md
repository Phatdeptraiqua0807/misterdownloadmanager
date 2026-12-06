---
name: Export and import settings
title: Export and import your settings, or copy them as text
headline: Your setup, on the next computer.
line: Save your settings in a file, or copy them as text to paste on another computer or phone, and see every change before it is made.
lede: Setting up MDM on a new PC, or on your work laptop as at home? Export your settings to a file, or copy them as text and paste them into MDM there. Nothing changes until you have seen each change and chosen Apply, and passwords never leave the computer.
description: Mister Download Manager exports its settings to a file or copies them as text to paste on another computer or phone, shows every change before it is applied, and never includes passwords.
group: app
order: 345
since: 0.6
where: Options → Export / Import...
help: options.md#export-and-import-settings
---

## A file, or no file at all

**Options → Export / Import...** saves your settings in a file (`mdm-settings.json`), or **Copy
as text** puts the same settings on the clipboard, to paste in a chat, a mail or a note. In MDM on
the other computer, **Import from a file...** reads the file, and **Paste text** reads the text,
even with words around it. On a phone, the same commands are in **Settings → Export and import**.

## See every change first

An import never changes anything by itself. MDM lists each setting it would change, with its
value now and the new one, and **Apply** makes them all, while **Cancel** makes none. The settings
that run a program, choose where downloads go, or change where MDM connects and what may reach it
come first, under their own heading, so they don't slip by. A folder or a program that isn't on
this computer is flagged, and a folder on another computer is flagged too, without being opened.

Settings from an older MDM change only what they hold. Settings from a newer one are read as far
as this version understands them, and the rest are kept for when MDM is updated.

## What stays behind

Passwords and sign-ins stay in the system's keychain and are never in the text. A proxy sign-in
written as `user:password@host` is left out too, and so is an address that carries a key of its
own, such as a private tracker's. The download list has its own export (**Tasks → Export**), and
what belongs to one computer stays there: window places, histories and the certificates you
chose to trust.
