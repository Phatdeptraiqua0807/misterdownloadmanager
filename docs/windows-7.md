# Windows 7

[← Back to docs index](README.md)

MDM has a build of its own for **Windows 7 SP1**, 64-bit and 32-bit, **from version 0.6.0**:
version 0.5.2 and the releases before it have no Windows 7 files. It was
tried on Windows 7 SP1 virtual machines (64-bit in English, 32-bit in French: the window, the
notification-area icon, Options, HTTPS downloads, torrents, pause and resume, setup and its
uninstaller), not yet on real PCs with their own graphics drivers. If you run Windows 7, you can
help: tell me how it went in an [issue](https://github.com/anefzaoui/misterdownloadmanager/issues).

## Choose a download

The [Releases](https://github.com/anefzaoui/misterdownloadmanager/releases)
page has Windows 7 files, from version 0.6.0, with `win7` and the processor in their names:

| Files | For |
|---|---|
| `...-setup-win7-x64.exe`, `...-portable-win7-x64.zip`, `...-win7-x64.zip` | **64-bit Windows 7 SP1** |
| `...-setup-win7-x86.exe`, `...-portable-win7-x86.zip`, `...-win7-x86.zip` | **32-bit Windows 7 SP1** |

Not sure which you have? **Start → right-click Computer → Properties → System type** says it. The
setup, portable zip and plain zip are the same three kinds as for Windows 10 and 11
([Getting started](getting-started.md#choose-a-download)).

**Help → Check for updates** keeps a Windows 7 copy on the Windows 7 files: it never updates it to
the files for Windows 10 and 11, which don't start on Windows 7, and those never update to these.
On Windows 10 or 11, take the usual files instead: they draw faster (Direct3D 12) and have
everything below. A Windows 7 copy started on Windows 10 or 11 offers this once, in **Check for
updates**: **Switch now** puts the regular copy of the latest release in its place (the setup over
the installed one, or the zip's files over the zip's), and your download list and settings stay as
they are. **Not now** keeps the Windows 7 copy, and it isn't asked again.

## What Windows 7 needs

- **Service Pack 1.** Setup refuses to run on Windows 7 without it. MDM itself needs no other
  update: it ran on a Windows 7 SP1 that never had one (its C runtime is built in).
- **A graphics driver with OpenGL 2.1 or later**: the one from your graphics card's maker (NVIDIA,
  AMD, Intel), or from Windows Update. Windows 7 has no Direct3D 12, so MDM draws its windows with
  OpenGL only. Windows' own OpenGL (version 1.1, what a PC without its graphics driver, a virtual
  machine without its guest tools or Remote Desktop gets) can't draw them. MDM then offers **Mesa's
  software renderer** (llvmpipe), as Windows 10 and 11 do where no graphics card draws: a message
  asks whether to download it (about 15 MB on 64-bit Windows 7 and 13 MB on 32-bit, MDM's own
  build of Mesa on GitHub, made for Windows 7 and later, checked against MDM's signed list),
  Windows' own progress window shows the download, and MDM starts again and draws with it, on
  64-bit and 32-bit Windows 7. It uses the processor instead of a graphics card, so the
  windows come up a few seconds slower. Choose **No** to install your graphics card's driver
  instead. Once a graphics driver with OpenGL 2.1 or later is there, MDM draws with it again.
- **For video pages, one Windows update for yt-dlp:** the yt-dlp built for Windows 7 needs two
  functions of Windows (`AddDllDirectory` and `RemoveDllDirectory`) that a Windows 7 SP1 gets from
  Microsoft's update KB3063858 (or from the SHA-2 update KB4474419, which Windows Update installs;
  KB2533623 brought them first). MDM looks for the functions, not for an update's number. Where
  they're missing, the first start's Video helpers, **Helpers...** and **Download video** say so
  and offer **Install the Windows update**: after a confirmation, MDM downloads Microsoft's own
  package of KB3063858 for your Windows (64-bit or 32-bit, whatever MDM's own download) from
  Microsoft's Download Center, checks it against the SHA-256 built into MDM, and opens Windows' own
  installer for it (Windows Update Standalone Installer), which asks for administrator rights and
  shows its own windows. MDM says how it ended: installed, a restart needed, the prompt answered
  No, or why it failed. Windows needs a restart to finish it; MDM installs yt-dlp meanwhile, and it
  works after the restart.
- **Nothing for certificates:** MDM checks each secure (HTTPS) site's certificate with Mozilla's
  root certificates first, the ones Firefox carries, built into MDM, and with Windows only when
  those can't vouch for a site (a root of your own: a company's, or your antivirus's if it checks
  HTTPS). A Windows 7 whose root certificates stopped updating lacks the newer roots, such as
  Let's Encrypt's, and downloads Windows Update's list of roots again for every connection
  without being able to use it, which held each first connection up by 20 seconds to over a
  minute; Firefox checks with its own roots on Windows 7 for the same reason.

## What's different on Windows 7

- **Drawing:** OpenGL only. The **View → Draw with** submenu isn't there at all: OpenGL is the
  only way the Windows 7 build draws, so there is nothing to choose.
- **Video pages:** yt-dlp's own Windows builds no longer start on Windows 7 (since its 2024.11.04
  version), so MDM downloads a yt-dlp **built for Windows 7** instead: built from yt-dlp's own
  source, with a Python patched to run on Windows 7, by MDM's maintainer
  ([mdm-win7-helpers](https://github.com/anefzaoui/mdm-win7-helpers); not made or supported by the
  yt-dlp project). Those builds aren't signed by yt-dlp's key, so MDM takes them only as its own
  signed list names them, as it does its ffmpeg: each file's SHA-256 is in the list, which carries
  MDM's release key's signature, and a list older than one MDM has already used is refused. The
  first start's **Video helpers** step, **Helpers...** and **Download video from a page** offer it
  as on Windows 10 and 11 (only yt-dlp is downloaded: ffmpeg comes with MDM),
  and MDM keeps it up to date from that list. **Use another program...** still takes a yt-dlp of
  your own instead.
- **YouTube:** Node.js, the JavaScript runtime MDM downloads for yt-dlp elsewhere, stopped running
  on Windows 7 with its version 14. Windows 7's yt-dlp comes with **QuickJS** (QuickJS-NG), a small
  JavaScript runtime that runs there, in the same folder and checked by the same list, and MDM
  tells yt-dlp to use it (`--js-runtimes quickjs:<its path>`). **Helpers...** shows it as MDM's own
  JavaScript runtime; **Use another program...** on that row takes another one.
- **ffmpeg:** it comes with the Windows 7 installer and zips, 64-bit and 32-bit, and MDM puts it in
  place at its first start, as on Windows 10 and 11: [mdm-ffmpeg](https://github.com/anefzaoui/mdm-ffmpeg),
  a small LGPL ffmpeg built from FFmpeg's release source by MDM's maintainer. It uses only what a
  bare Windows 7 SP1 has (Windows' own `msvcrt.dll`, no Universal C Runtime), so it needs no update, and its HTTPS asks
  Windows 7 for TLS 1.2, which Windows 7 leaves off for programs that don't. Windows 7's yt-dlp
  doesn't need the Universal C Runtime either: its C runtimes are inside it, so with KB3063858
  (above) it runs on a Windows 7 SP1 without KB2999226.
- **gallery-dl:** MDM downloads its 32-bit build on both kinds of Windows 7: it is the one still
  built with a Python that runs on Windows 7.
- **Sites with a bot check:** the browser-like connection, which MDM tries once when a site's bot
  check refused its own, isn't in the Windows 7 build (its encryption library doesn't run on
  Windows 7). Such a download stays with the browser, as when that connection fails.
- **The browser extension** works in the last browsers for Windows 7, Chrome and Edge 109 and
  Firefox ESR 115 (and Supermium, r3dfox and Thorium, built on them), and MDM offers it there as
  elsewhere ([Browser integration](browser-integration.md)).
- **Crash reports** work as elsewhere ([Crash reports](crash-reports.md)). MDM and its crash
  monitor meet on a connection inside the computer (127.0.0.1) that only MDM can use, as Windows 7
  lacks the kind of local connection they use on Windows 10 and 11.
- **Share and metered connections:** Windows 7 has no share sheet, so Share... isn't offered there,
  and it doesn't tell programs whether a connection is metered, so MDM doesn't pause sharing
  torrents on one.
- **Text:** Windows 7's DirectWrite lacks what MDM's classic text drawing uses, so MDM draws its
  text itself, as it does for scripts DirectWrite doesn't draw. Windows 7 has a font of its own
  for many scripts that later Windows draw with one (Mangal for Hindi, Shruti for Gujarati, Latha
  for Tamil, Sylfaen for Georgian...), and MDM finds each of them.

## For developers

The Windows 7 build is Rust's own Windows 7 targets, `x86_64-win7-windows-msvc` and
`i686-win7-windows-msvc` ([their page](https://doc.rust-lang.org/nightly/rustc/platform-support/win7-windows-msvc.html)).
They are tier 3: Rust ships no standard library for them, so it is built from source with the
program (`-Zbuild-std`), which takes a nightly toolchain and its `rust-src`. The nightly is pinned
in `tools/win7/toolchain.txt` and moved on on purpose: once a week, the **Windows 7 toolchain**
workflow (`.github/workflows/win7-toolchain.yml`) builds both processors with Rust's newest
nightly, checks their imports and runs the tests, and when all pass proposes the new pin on a
`win7-toolchain/<nightly>` branch (a pull request, or a link in the `win7-toolchain` issue where
Actions can't open one). It is merged after a run on the Windows 7 test machines.

```
tools\win7\cargo.ps1 -Arch x64 build --release --no-default-features -p mdm-app
tools\installer\build.ps1 -Arch x64 -Windows7     # the setup and both zips, then the import check
python tools\win7\imports.py check target\x86_64-win7-windows-msvc\release\misterdownloadmanager.exe
```

`tools/win7/cargo.ps1` installs the pinned toolchain when missing and passes the target and
`-Zbuild-std`. `--no-default-features` leaves the browser-like connection out.

Windows 7's yt-dlp and QuickJS are the `helper` lines of MDM's signed list of checked helper
builds (`tools/release/ffmpeg-builds.txt`), one line per file:
`helper yt-dlp windows7 <x86_64|x86> <version> <name> <sha256> <size> <address>`. Every file of one
processor's lines is installed side by side under its name, in a folder of its own
(`tools/yt-dlp/<version>-<build>/`), and `yt-dlp.exe` is the program run. MDMs that read the list
before these lines pass over them (the list's format stays `mdm-ffmpeg-builds 1`). For a new
release of mdm-win7-helpers, make the lines again and commit the list (the release signs it):

```
python tools/release/ffmpeg_list.py ytdlp-win7 yt-dlp-2026.12.06
```

It downloads every file of that release, checks each against the release's `SHA256SUMS.txt`,
GitHub's own digest and size, and GitHub's build attestation (`gh attestation verify`), and stops
on any difference or on a file of a kind it doesn't know (programs and libraries are installed,
documents only checked). `<name>_x86.<ext>` is 32-bit Windows 7's `<name>.<ext>`, the others are
64-bit's. A release that brings more files (a C runtime beside yt-dlp) needs nothing more than
running it again.

A program that imports a function Windows 7 doesn't have doesn't start there ("The procedure entry
point ... could not be located"). `tools/win7/imports.py check` reads the programs' import tables and
fails on any function `tools/win7/win7-imports.tsv` doesn't list as Windows 7's: each function MDM's
programs import, with the first Windows that has it from Microsoft's documentation ("Minimum
supported client"), or a note for what the documentation doesn't cover. CI runs it on every build.
A new import fails it until it is looked up and added (`imports.py docs` fills the rows from a
checkout of [MicrosoftDocs/sdk-api](https://github.com/MicrosoftDocs/sdk-api)). A function only
newer Windows has is looked up when it is needed instead (`GetProcAddress`), with Windows 7's way
beside it, as `win32.rs`'s `dpi_fns` does for Windows 10's DPI functions.

Two libraries load a function by name themselves, which no import table shows: BoringSSL (the
browser-like connection's) takes Windows 8's `ProcessPrng` and ends the program without it, so the
Windows 7 build leaves that connection out (`mdm_engine::browserlike::AVAILABLE` is false there
whatever the features say); AWS-LC (rustls's) uses `BCryptGenRandom` instead when built for these
targets. So `imports.py check` also fails on a program that holds the name `ProcessPrng` or
`bcryptprimitives` at all, and on one whose header asks for a newer Windows than 7 (an operating
system or subsystem version above 6.1).

windows-rs links a few COM functions from Windows 8's `combase.dll`. windows-link (the crate that
names each function's DLL) comes from a fork,
[anefzaoui/windows-link](https://github.com/anefzaoui/windows-link) (branch `mdm-win7`), patched
into the workspace and pinned by commit: it links them from `ole32.dll` instead, on these targets
only. A patch can't be limited to one target, so the fork's crate is compiled into every build
(where it does what windows-link does), and CI checks that the pinned commit holds the published
crate with that one change and nothing else (`tools/win7/check_windows_link.py`). A patch reaches
only the versions compatible with its own, so each windows-link version in the tree has its own
branch and pin: 0.2.1 (`mdm-win7`, for windows-rs's crates) and 0.101.0 (`mdm-win7-0.101`, for
windows-sys 0.101, MDM's own calls). An unpatched one shows as a `combase.dll` import in
`imports.py check`.
