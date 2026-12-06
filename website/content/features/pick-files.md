---
name: Folders, Drive, GitHub and ZIPs
title: Download a folder, a Google Drive folder, a GitHub release or files inside a ZIP
headline: Paste the address. Choose the files.
line: A whole folder, a shared Google Drive folder, a Hugging Face model or a GitHub release in one list, and just some files from a ZIP.
lede: Some addresses hold many files. Paste one into MDM and every file is listed with its size, in the folders they came in. Tick the ones you want and download only those.
description: Download a whole folder, a shared Google Drive folder, a Hugging Face model, a GitHub release, or only some files from inside a ZIP, with Mister Download Manager. Choose the files first.
group: downloading
order: 75
since: 0.6
where: Add URL, or Link grabber
help: link-grabber.md#folders
---

<!-- slot pick-files/F54: shot pick-github.webp, light and dark (Link grabber after pasting a GitHub release address). Alt: "Link grabber listing a release's files with their sizes, none ticked" -->

## The idea

Open **Add URL** (**Ctrl+N**) or **Link grabber**, paste the address, and look at the list. You
choose before anything downloads. Files keep their folders, so what you take lands in the same
tree you saw.

## Folders on a server

An FTP folder, or a web server's "Index of" page, is read file by file, subfolders included. MDM
stays inside the folder you gave it and never follows a link to somewhere else. You set how
many levels down it goes and which file types it keeps in **Options → Archives and Link
grabber**.

<!-- slot pick-files/F53: shot pick-folder.webp, light and dark (Link grabber listing an "Index of" folder with its tree). Alt: "Link grabber: the files it found, in a tree by folder, each with its size and whether it is online" -->

## Google Drive, Hugging Face and GitHub

- **A shared Google Drive folder**: paste the link Drive's **Share → Copy link** gives you.
  Every file is listed and ticked. Google Docs, Sheets and Slides come as Word, Excel and
  PowerPoint files.
- **A Hugging Face model or dataset**, or one of its folders: every file is listed, unticked,
  so you tick only what you need.
- **A GitHub release** (or `releases/latest`): every file of the release, unticked.

Hugging Face and GitHub publish a checksum for each large file, and MDM checks the finished file
against it. A file that doesn't match says so, and **Redownload** fetches it again.

## Only some files from a ZIP

For a ZIP on a web server, MDM can show what is inside it without downloading it, and fetch only
the files you tick. It needs a server that can send parts of a file, and it checks each file
against the archive's own check.

<!-- slot pick-files/F55: shot pick-zip.webp, light and dark (the ZIP preview with some rows ticked). Alt: "The inside of a ZIP: File Name, Packed, Size and Modified, with some files ticked" -->

## The limits, plainly

- Only **public** Drive folders, models and releases, or ones your own sign-in can open. Gated
  Hugging Face models need your access token, added in **Options → Sites Logins**.
- Drive's page lists a folder's first 50 items. The list says when a folder shows only 50.
- The sites allow only so many requests without an account (GitHub 60 an hour). MDM says
  **Try again later** when it is reached.
- A folder listing stops at 10,000 files.

See also [Archives](/features/archives.html) and [Link grabber](/features/link-grabber.html).
