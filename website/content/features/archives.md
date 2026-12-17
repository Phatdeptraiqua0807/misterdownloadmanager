---
name: Archives extracted
title: Extract ZIP, 7z and RAR archives automatically, test them, open passworded ones
headline: Downloaded, then unpacked. No extra step.
line: ZIP, TAR and more extracted as they arrive, 7z and RAR with 7-Zip, split archives once complete.
lede: MDM can unpack an archive as soon as its download completes, or when you ask. A split archive waits for its last part, and nothing already on your disk is overwritten.
description: Mister Download Manager tests every ZIP, 7z and RAR when its download completes, extracts it, remembers your archive passwords and can extract in place on a nearly full disk.
group: organising
order: 140
since: 0.5
shot: images/help/options-archives.webp
shot_alt: Options on its Archives page: Extract archives when their download completes, Then move the archives to the Recycle Bin, where an archive's files go, the 7-Zip found, and Link grabber's look-ups
where: Options → Archives
help: link-grabber.md#extracting-archives
---

## Unpacked when it lands

Tick **Extract archives when their download completes** in **Options → Archives** (it is off by
default), and every archive is extracted as soon as it is in. Or right-click a finished archive
and choose **Extract**. A split archive, such as `movie.part1.rar` and the parts after it, is
extracted once, when its last volume arrives.

## The formats you meet

MDM itself extracts ZIP files, AES-encrypted and Deflate64 ones too, TAR, TAR.GZ and TAR.XZ
archives, and single GZ and XZ files.

7z and RAR archives need 7-Zip, a free program. MDM uses it when it is installed, for split and
encrypted archives too. **Options → Archives** says whether it was found; when it wasn't, the
**7-Zip needed** window says so, with a **Get 7-Zip** button. RAR's own extraction code can't be
part of a free program like MDM, which is why it asks 7-Zip. With **Extract in place with
HatchZip** on (below), HatchZip extracts them instead.

## In place, for a nearly full disk

<!--@coming 0.6.0-->

A 180 GB download that unpacks to 200 GB normally needs 380 GB: the archive and its files at
once. With [HatchZip](https://hatchzip.dev), a free extractor, installed, tick **Extract in place
with HatchZip** in **Options → Archives**: the archive shrinks as its files come out, so a little
over 200 GB is enough. HatchZip checks that everything fits and that the password is right before
it changes anything. If it stops partway, the files so far stay beside the archive and **Extract**
continues.

## Careful with your disk

The files go next to the archive, into a folder named after it when it holds several things (or
always, or never: you choose in Options). A file that is already there is kept, and the new one
is numbered: `report (1).txt`.

A name that would lead outside the folder is left out, and so is a link to somewhere else on the
disk. An archive that would write far more than its size, or more than the disk has room for,
stops before it fills it. Extracted files are marked as coming from the internet, as the archive
is, so Windows still warns before running a program from them. The archive itself goes to the
Recycle Bin (the Trash on macOS and Linux) only if you ask, and one the bin can't take stays where
it is, never deleted for good. A finished download you delete with its file goes there too.

## Packages that know their archives

In [Link grabber](link-grabber.md), the volumes of one archive form one package. Each package
has its folder, the archives' password, **Extract when done** (ticked by itself when the package
holds an archive) and **Delete archives after extracting**. The password is kept in memory only: it
is tried first when an archive needs one, and is never saved by itself.

![Link grabber listing the links of a page in packages, with their names, sizes and whether they are online](images/help/link-grabber.webp)
*Link grabber: untick what you don't want, then Add to queue.*

An encrypted archive is tried with its package's password and your saved passwords first
(**Options → Archives → Archive passwords...**, the one that fits moving to the top; a package's
password the archive needed joins them), and only then opens the **Archive password** window,
which can remember what you type. 7-Zip gets each password on its input, never on its command
line. Hover over the
download in the list to read what happened: how many files were extracted and where, or why not.

<!--@coming 0.6.0-->

## Broken archives caught early

Every ZIP, 7z and RAR is tested before its download counts as done, so a damaged file shows up
now, not when you open it. A split archive is tested once every part is in. A damaged one says
**Damaged**, and **Redownload** fetches it again; a damaged ZIP in one file can often be repaired
by fetching only the bad bytes. A password-protected archive can't be tested, and the log says so.

<!-- slot archives/F59: shot archive-passwords.webp, light and dark (Options → Archives). Alt: "Options on its Archives page: Test archives when their download completes, up to 4 GB, and Archive passwords..." -->

## Passwords it remembers

**Options → Archives → Archive passwords...** keeps the passwords you use again and again. MDM
tries them on an encrypted archive before it asks, and the one that fits moves to the top.

## Other extractors

Besides 7-Zip, MDM finds the 7-Zip that PeaZip and NanaZip bring with them, and you can point it
at any other 7-Zip program. In place extraction needs the separate HatchZip program and is off
by default.

## Only some files from a ZIP

For a ZIP on a web server, tick just the files you need and MDM fetches only those. See [Folders,
Drive, GitHub and ZIPs](/features/pick-files.html).
