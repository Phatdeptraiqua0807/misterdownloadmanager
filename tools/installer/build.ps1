# Builds the Windows release for one processor into target/dist/ (-Arch x64, the default; arm64;
# x86). The x64 files keep the names they had before there were others, so every copy installed
# before finds its update (crates/tools/src/update.rs Install::assets_on):
#   MisterDownloadManager-<version>-setup.exe        the installer (tools/installer/mdm.iss)
#   MisterDownloadManager-<version>-portable.zip     the same programs with a `data` folder (portable
#                                                    mode: settings beside the exe, no registry)
#   MisterDownloadManager-<version>-x64.zip          the same programs, data in %APPDATA% as installed
#   ...-setup-arm64.exe, ...-portable-arm64.zip, ...-arm64.zip   Windows on ARM (-Arch arm64)
#   ...-setup-x86.exe, ...-portable-x86.zip, ...-x86.zip         32-bit Windows (-Arch x86)
#   ...-setup-win7-x64.exe, ...-portable-win7-x64.zip, ...-win7-x64.zip   Windows 7 SP1 (-Windows7,
#   ...-setup-win7-x86.exe, ...-portable-win7-x86.zip, ...-win7-x86.zip   docs/windows-7.md)
#   SHA256SUMS.txt
# Needs Inno Setup 6.3 or later (ISCC.exe on PATH, in $env:ISCC, or in its default folders), and
# Rust's target for the processor (rustup target add aarch64-pc-windows-msvc / i686-pc-windows-msvc).
# The programs are built in target/<Rust's target>/release.
# -Windows7 builds them for Rust's win7 targets (x86_64-win7-windows-msvc, i686-win7-windows-msvc)
# with tools/win7/cargo.ps1 (the pinned nightly and its rust-src, -Zbuild-std), without the
# browser-like connection, and checks that Windows 7 has every function they import
# (tools/win7/imports.py).
# Code signing: set $env:MDM_SIGN_COMMAND to a signtool command line with $f for the file, e.g.
#   signtool sign /fd sha256 /tr http://timestamp.digicert.com /td sha256 /a $f
# Inno Setup then signs the programs (in place, so the zip carries them signed too), the
# installer and its uninstaller.
# Or signed elsewhere (SignPath, in release.yml), in steps:
#   -BuildOnly               builds the programs and stops
#   -ToSign <dir>            builds (unless -NoBuild), puts what is to be signed in <dir> and stops:
#                            the programs and Inno Setup's uninstaller (named uninst-*.e32.exe)
#   -Signed <dir>            no build: the installer and the zips from those files, once signed
#   -SignedInstaller <file>  the installer, once signed, replaces the one in target/dist
param([switch]$NoBuild, [string]$SignCommand = $env:MDM_SIGN_COMMAND,
  [ValidateSet("x64", "arm64", "x86")][string]$Arch = "x64", [switch]$Windows7, [switch]$BuildOnly,
  [string]$ToSign, [string]$Signed, [string]$SignedInstaller)
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$dist = Join-Path $root "target\dist"
$target = @{ x64 = "x86_64-pc-windows-msvc"; arm64 = "aarch64-pc-windows-msvc"; x86 = "i686-pc-windows-msvc" }[$Arch]
if ($Windows7) {
  if ($Arch -eq "arm64") { throw "Windows 7 never ran on ARM64: -Windows7 builds x64 and x86 only" }
  $target = @{ x64 = "x86_64-win7-windows-msvc"; x86 = "i686-win7-windows-msvc" }[$Arch]
}
$bin = Join-Path $root "target\$target\release"
# The files' names: x64's as before, the others with their processor; Windows 7's with "win7" and
# their processor (crates/tools/src/update.rs Install::assets_of).
$suffix = if ($Windows7) { "-win7-$Arch" } elseif ($Arch -eq "x64") { "" } else { "-$Arch" }
$plain = if ($Windows7) { "win7-$Arch" } else { $Arch }
$programs = "misterdownloadmanager.exe", "misterdownloadmanager-nmhost.exe",
  "misterdownloadmanager-cli.exe", "misterdownloadmanager-mcp.exe"

# The version (tools/release/version.py, from Cargo.toml): the files' names and Apps & features say
# its display form (0.6.0-pre.1), the setup's file version Windows' four numbers (win4).
$python = @("python", "python3") | Where-Object { Get-Command $_ -ErrorAction SilentlyContinue } | Select-Object -First 1
if (-not $python) { throw "Python 3.10 or later is needed (tools/release/version.py)" }
$forms = & $python (Join-Path $root (Join-Path (Join-Path "tools" "release") "version.py")) json | Out-String | ConvertFrom-Json
if ($LASTEXITCODE -or -not $forms.win4) { throw "tools/release/version.py: no version" }
$version = $forms.display

function Write-Sums {
  $files = Get-ChildItem $dist -File | Where-Object { $_.Name -like "MisterDownloadManager-$version-*" }
  $files | ForEach-Object { "{0}  {1}" -f (Get-FileHash $_.FullName -Algorithm SHA256).Hash.ToLower(), $_.Name } |
    Set-Content -Encoding ascii (Join-Path $dist "SHA256SUMS.txt")
  $files | ForEach-Object { "{0}  {1:N1} MB" -f $_.Name, ($_.Length / 1MB) }
}

# A file signed elsewhere has to come back with a signature. Whether Windows trusts its
# certificate is the signer's matter, not checked here.
function Assert-Signed([string]$path) {
  if (-not (Get-AuthenticodeSignature -LiteralPath $path).SignerCertificate) { throw "not signed: $path" }
}

if ($SignedInstaller) {
  $setup = Join-Path $dist "MisterDownloadManager-$version-setup$suffix.exe"
  if (-not (Test-Path -LiteralPath $setup)) { throw "no installer to replace: $setup" }
  Assert-Signed $SignedInstaller
  Copy-Item -LiteralPath $SignedInstaller $setup -Force
  Write-Sums
  return
}
if ($Signed) {
  if ($SignCommand) { throw "-Signed packages programs that are signed already: no MDM_SIGN_COMMAND" }
  $NoBuild = $true
  $bin = (Resolve-Path -LiteralPath $Signed).Path
  foreach ($exe in $programs) { Assert-Signed (Join-Path $bin $exe) }
}

if (-not $NoBuild) {
  # The build machine's paths out of the programs (#25): panic locations and debug info say
  # "cargo\..." for cargo's folder and "mdm\..." for this checkout (shorter, and no user name).
  # Encoded flags, as those paths may hold spaces. They replace .cargo/config.toml's, so its
  # C runtime built into the programs (#785: no VCRUNTIME140.dll from Windows) is repeated here.
  $cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE ".cargo" }
  $env:CARGO_ENCODED_RUSTFLAGS = "--remap-path-prefix=$cargoHome=cargo" + [char]0x1f + "--remap-path-prefix=$root=mdm" + [char]0x1f + "-Ctarget-feature=+crt-static"
  try {
    if ($Windows7) {
      # Without the browser-like connection: BoringSSL ends the program on Windows 7
      # (crates/engine/src/browserlike.rs AVAILABLE).
      & (Join-Path $root "tools\win7\cargo.ps1") -Arch $Arch build --release --no-default-features -p mdm-app -p mdm-nmhost -p mdm-cli -p mdm-mcp
    } else {
      & cargo build --locked --release --target $target -p mdm-app -p mdm-nmhost -p mdm-cli -p mdm-mcp
    }
    if ($LASTEXITCODE) { throw "cargo build failed" }
  } finally {
    Remove-Item Env:CARGO_ENCODED_RUSTFLAGS
  }
}
# Windows 7's programs: every function they import is one Windows 7 SP1 has.
if ($Windows7) {
  $exes = $programs | ForEach-Object { Join-Path $bin $_ }
  & python (Join-Path $root "tools\win7\imports.py") check @exes
  if ($LASTEXITCODE) { throw "a program imports a function Windows 7 doesn't have" }
}
if ($BuildOnly) { return }
& (Join-Path $root "tools\extension\pack.ps1") | Out-Null

# The installer's languages (tools/installer/languages.py writes them; committed, so no key needed).
if (-not (Test-Path (Join-Path $PSScriptRoot "languages.iss"))) { throw "run python tools/installer/languages.py first" }

$iscc = @($env:ISCC, (Get-Command ISCC.exe -ErrorAction SilentlyContinue).Source,
  "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe", "$env:ProgramFiles\Inno Setup 6\ISCC.exe",
  "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe") |
  Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
if (-not $iscc) { throw "Inno Setup 6 (ISCC.exe) not found" }
$isccArgs = @("/Qp", "/DAppVersion=$version", "/DFileVersion=$($forms.win4)", "/DArch=$Arch")
if ($Windows7) { $isccArgs += "/DWin7" }

# MDM's own ffmpeg for this processor (#2350): the build tools/release/ffmpeg-builds.txt names (its
# `own windows <processor>` line; release.yml signs and publishes that list), downloaded from its
# release and checked against the list's SHA-256 (fetch_release.py), kept in target\ffmpeg-bundled
# for the next build. The installer and the zips carry it as ffmpeg\ffmpeg.zip, byte for byte, and
# MDM places it as its own copy at its first start (crates/tools/src/ffmpeg.rs BUNDLED). It is
# mdm-ffmpeg's file: not signed here, which would make it another file than the list names.
function Get-BundledFfmpeg {
  $rust = @{ x64 = "x86_64"; arm64 = "aarch64"; x86 = "x86" }[$Arch]
  $list = Join-Path $root "tools\release\ffmpeg-builds.txt"
  $lines = @(Get-Content -LiteralPath $list | Where-Object { $_ -match "^own windows $rust " })
  if ($lines.Count -ne 1) { throw "ffmpeg-builds.txt names no single build of MDM's own for windows $rust" }
  $words = $lines[0].Trim() -split "\s+"
  $sha, $url = $words[4], $words[5]
  if ($url -notmatch "^https://github\.com/([^/]+/[^/]+)/releases/download/([^/]+)/([^/]+\.zip)$") {
    throw "ffmpeg-builds.txt: not a zip of a GitHub release: $url"
  }
  $repo, $tag, $name = $Matches[1], $Matches[2], $Matches[3]
  $cache = Join-Path $root "target\ffmpeg-bundled"
  New-Item -ItemType Directory -Force $cache | Out-Null
  $zip = Join-Path $cache $name
  $sum = { (Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash.ToLower() }
  if (-not (Test-Path -LiteralPath $zip) -or (& $sum) -ne $sha) {
    & $python (Join-Path $root "tools\installer\fetch_release.py") $repo $tag $name $zip $sha
    if ($LASTEXITCODE) { throw "ffmpeg's build couldn't be downloaded: $name" }
  }
  if ((& $sum) -ne $sha) { throw "not the ffmpeg build ffmpeg-builds.txt names: $zip" }
  $zip
}
$ffmpeg = Get-BundledFfmpeg
$isccArgs += "/DFfmpeg=$ffmpeg"

if ($ToSign) {
  # With /DUninstallerDir, Inno Setup writes the uninstaller there unsigned and stops ("attach
  # your digital signature ... and compile again"). Named .exe for the signer; -Signed names it
  # back.
  if (Test-Path -LiteralPath $ToSign) { Remove-Item -LiteralPath $ToSign -Recurse -Force }
  New-Item -ItemType Directory -Force $ToSign | Out-Null
  $ToSign = (Resolve-Path -LiteralPath $ToSign).Path
  foreach ($exe in $programs) { Copy-Item (Join-Path $bin $exe) $ToSign }
  $ErrorActionPreference = "Continue" # ISCC's expected error on stderr, checked below
  $log = & $iscc @isccArgs "/DBin=$bin" "/DUninstallerDir=$ToSign" (Join-Path $PSScriptRoot "mdm.iss") 2>&1
  $ErrorActionPreference = "Stop"
  $global:LASTEXITCODE = 0 # else a CI step ends with ISCC's exit code
  $uninst = @(Get-ChildItem -LiteralPath $ToSign -Filter "uninst-*.e32")
  if ($uninst.Count -ne 1) { $log | Write-Output; throw "ISCC wrote no uninstaller to sign" }
  Rename-Item -LiteralPath $uninst[0].FullName "$($uninst[0].Name).exe"
  Get-ChildItem -LiteralPath $ToSign -File | ForEach-Object { "to sign: $($_.Name)" }
  return
}

New-Item -ItemType Directory -Force $dist | Out-Null
if ($Signed) {
  # The signed uninstaller, under the name Inno Setup looks for. The installer itself is signed
  # afterwards (-SignedInstaller).
  $uninst = @(Get-ChildItem -LiteralPath $bin -Filter "uninst-*.e32.exe")
  if ($uninst.Count -ne 1) { throw "no signed uninstaller (uninst-*.e32.exe) in $bin" }
  Assert-Signed $uninst[0].FullName
  $uninstDir = Join-Path $dist "stage\uninstaller"
  if (Test-Path -LiteralPath $uninstDir) { Remove-Item -LiteralPath $uninstDir -Recurse -Force }
  New-Item -ItemType Directory -Force $uninstDir | Out-Null
  Copy-Item -LiteralPath $uninst[0].FullName (Join-Path $uninstDir $uninst[0].BaseName)
  $isccArgs += @("/DBin=$bin", "/DUninstallerDir=$uninstDir")
} else {
  $isccArgs += "/DBin=$bin"
  if ($SignCommand) { $isccArgs += @("/DSign", "/Smdmsign=$SignCommand") }
}
& $iscc @isccArgs (Join-Path $PSScriptRoot "mdm.iss")
if ($LASTEXITCODE) { throw "ISCC failed" }

# The zips: the same programs; the portable one adds a `data` folder next to the exe, which
# switches the app to portable mode. The plain zip keeps its data in %APPDATA% as installed.
function New-Zip([string]$name, [bool]$portable) {
  $stage = Join-Path $dist "stage\$name"
  if (Test-Path $stage) { Remove-Item -LiteralPath $stage -Recurse -Force }
  New-Item -ItemType Directory -Force $stage | Out-Null
  foreach ($exe in $programs) { Copy-Item (Join-Path $bin $exe) $stage }
  New-Item -ItemType Directory -Force (Join-Path $stage "extension") | Out-Null
  Copy-Item (Join-Path $root "target\extension\chromium") (Join-Path $stage "extension\chromium") -Recurse
  Copy-Item (Join-Path $root "target\extension\mdm-firefox.xpi") (Join-Path $stage "extension")
  Copy-Item (Join-Path $root "LICENSE") (Join-Path $stage "LICENSE.txt")
  Copy-Item (Join-Path $root "ATTRIBUTION.md") (Join-Path $stage "ATTRIBUTION.txt")
  New-Item -ItemType Directory -Force (Join-Path $stage "ffmpeg") | Out-Null
  Copy-Item -LiteralPath $ffmpeg (Join-Path $stage "ffmpeg\ffmpeg.zip")
  if ($portable) {
    New-Item -ItemType Directory -Force (Join-Path $stage "data") | Out-Null
    Set-Content -Encoding utf8 (Join-Path $stage "data\README.txt") @"
This folder makes Mister Download Manager portable: the download list and settings are kept
here instead of in your profile, and nothing is written to the registry. Delete the folder to
use the profile instead. Browser integration needs the installer.
"@
  }
  $zip = Join-Path $dist "$name.zip"
  if (Test-Path $zip) { Remove-Item -LiteralPath $zip -Force }
  # Freshly copied programs can be held for a moment by an antivirus scan: retry.
  foreach ($try in 1..10) {
    try {
      # Entries under the folder's name, with "/" as zip requires (Windows PowerShell's
      # CreateFromDirectory writes "\", which other systems' tools take as part of the name).
      $base = Split-Path -Parent $stage
      $archive = [System.IO.Compression.ZipFile]::Open($zip, [System.IO.Compression.ZipArchiveMode]::Create)
      try {
        foreach ($f in Get-ChildItem -LiteralPath $stage -Recurse -File | Sort-Object FullName) {
          $entry = $f.FullName.Substring($base.Length).TrimStart('\', '/').Replace('\', '/')
          [void][System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile($archive, $f.FullName,
            $entry, [System.IO.Compression.CompressionLevel]::Optimal)
        }
      } finally { $archive.Dispose() }
      break
    } catch {
      if (Test-Path $zip) { Remove-Item -LiteralPath $zip -Force }
      if ($try -eq 10) { throw }
      Start-Sleep -Seconds 2
    }
  }
}
Add-Type -AssemblyName System.IO.Compression, System.IO.Compression.FileSystem
New-Zip "MisterDownloadManager-$version-portable$suffix" $true
New-Zip "MisterDownloadManager-$version-$plain" $false
Remove-Item -LiteralPath (Join-Path $dist "stage") -Recurse -Force

Write-Sums
