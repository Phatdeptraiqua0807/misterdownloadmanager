<#
.SYNOPSIS
  One command for MDM's standard verification: prints a ready `Verified:` / `Not verified:` block.

.DESCRIPTION
  Steps, in order, each timed, stopping at the first failure:
    changes  which files changed against -Base, mapped to crates (tools/ci/affected.py)
    fmt      cargo fmt --all --check
    clippy   cargo clippy --all-targets -D warnings, for the affected crates
    test     cargo test, for the affected crates
    rules    tools/ci/lint_rules.py --base <Base> (skipped when the file isn't there)
    catalog  tools/i18n/extract.py leaves i18n/en.tsv unchanged
    addon    only if extension/ changed: locales.py leaves the catalogs unchanged, then test.mjs
    website  only if website/ or docs/ changed: MDM_SITE_PREVIEW=1 tools/website/build.py
    smoke    a real download: the lab server on 127.0.0.1, then `mdm-app --cli get`, size and hash checked

  It never leaves a server or MDM process running (try/finally, also on Ctrl+C), and deletes the
  temporary folders it made. Everything listens on 127.0.0.1 only; MDM runs with its own
  MDM_DATA_DIR. Nothing is downloaded from the internet by the smoke test.

.PARAMETER Base
  The commit the change is judged against (default origin/main).
.PARAMETER Fast
  Skip the tests and the smoke test.
.PARAMETER Only
  Run one step: changes, fmt, clippy, test, rules, catalog, addon, website or smoke.
.PARAMETER SlotRoot
  Folder holding build1..3.lock build slots (default: the MDM_SLOT_ROOT environment variable,
  for computers where several builds share the CPU). Taken (mkdir) before cargo work when the
  folder exists, skipped when it isn't set or doesn't exist. Only this run's own lock is removed.
.PARAMETER Jobs
  CARGO_BUILD_JOBS (default: the caller's value, else 2).
.PARAMETER Priority
  Process priority of the script and so of every cargo process it starts (default Idle).
.PARAMETER WorkDir
  Folder for temporary files (default: the system temp folder). A fresh subfolder is made in it
  and deleted at the end.

.EXAMPLE
  tools/dev/verify.ps1 -Base origin/main
  tools/dev/verify.ps1 -Fast
  tools/dev/verify.ps1 -Only catalog
#>
[CmdletBinding()]
param(
    [string]$Base = 'origin/main',
    [switch]$Fast,
    [ValidateSet('', 'changes', 'fmt', 'clippy', 'test', 'rules', 'catalog', 'addon', 'website', 'smoke')]
    [string]$Only = '',
    [string]$SlotRoot = $env:MDM_SLOT_ROOT,
    [int]$Jobs = 0,
    [ValidateSet('Idle', 'BelowNormal', 'Normal')]
    [string]$Priority = 'Idle',
    [string]$WorkDir = ''
)

Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'

$script:Root = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$script:Run = $null            # this run's own temporary folder
$script:Results = New-Object System.Collections.ArrayList
$script:Facts = @{}            # what the steps learned, for the summary
$script:Children = New-Object System.Collections.ArrayList   # processes this run started
$script:Slot = $null

$AllSteps = 'changes', 'fmt', 'clippy', 'test', 'rules', 'catalog', 'addon', 'website', 'smoke'

function Write-VerifyLine([string]$Text) { Write-Host "[verify] $Text" }

function Quote-VerifyArgument([string]$Text) {
    if ($Text -match '[\s"]') { return '"' + ($Text -replace '"', '\"') + '"' }
    return $Text
}

function Stop-VerifyProcessTree([System.Diagnostics.Process]$Process) {
    try {
        if ($Process -and -not $Process.HasExited) {
            $ErrorActionPreference = 'Continue'; & taskkill.exe /PID $Process.Id /T /F 2>&1 | Out-Null
        }
    } catch { }
}

# Runs one program with its output in a log file; returns the exit code. Children run in the repo,
# with the caller's environment (plus any $Env hashtable, set for this call only).
function Invoke-VerifyCommand {
    param(
        [string]$Name,
        [string[]]$Arguments = @(),
        [string]$Log,
        [hashtable]$Env = @{},
        [int]$TimeoutSeconds = 0,
        [switch]$Quiet
    )
    $exe = (Get-Command $Name -ErrorAction Stop).Source
    $saved = @{}
    foreach ($key in $Env.Keys) {
        $saved[$key] = [Environment]::GetEnvironmentVariable($key)
        [Environment]::SetEnvironmentVariable($key, [string]$Env[$key])
    }
    $outFile = "$Log.out"
    $errFile = "$Log.err"
    try {
        $argLine = ($Arguments | ForEach-Object { Quote-VerifyArgument $_ }) -join ' '
        if (-not $Quiet) { Write-VerifyLine "> $Name $argLine" }
        $process = Start-Process -FilePath $exe -ArgumentList $argLine -WorkingDirectory $script:Root `
            -NoNewWindow -PassThru -RedirectStandardOutput $outFile -RedirectStandardError $errFile
        $null = $process.Handle   # keeps ExitCode readable after the exit
        [void]$script:Children.Add($process)
        try {
            if ($TimeoutSeconds -gt 0) {
                if (-not $process.WaitForExit($TimeoutSeconds * 1000)) {
                    Stop-VerifyProcessTree $process
                    Add-Content -LiteralPath $errFile -Value "verify.ps1: stopped after $TimeoutSeconds s"
                    $code = 124
                } else { $process.WaitForExit(); $code = $process.ExitCode }
            } else {
                $process.WaitForExit()
                $code = $process.ExitCode
            }
        } finally {
            Stop-VerifyProcessTree $process
            [void]$script:Children.Remove($process)
        }
    } finally {
        foreach ($key in $saved.Keys) { [Environment]::SetEnvironmentVariable($key, $saved[$key]) }
    }
    $text = ''
    foreach ($file in $outFile, $errFile) {
        if (Test-Path -LiteralPath $file) { $text += (Get-Content -LiteralPath $file -Raw -ErrorAction SilentlyContinue) }
    }
    Set-Content -LiteralPath $Log -Value $text -Encoding UTF8
    Remove-Item -LiteralPath $outFile, $errFile -Force -ErrorAction SilentlyContinue
    return $code
}

function Get-VerifyLog([string]$Log) {
    if (Test-Path -LiteralPath $Log) { return (Get-Content -LiteralPath $Log -Raw) }
    return ''
}

function Stop-VerifyStep([string]$Message, [string]$Log = '') {
    $text = $Message
    if ($Log) {
        $tail = (Get-VerifyLog $Log) -split "`r?`n" | Select-Object -Last 40
        $text += "`n--- last lines of the log ---`n" + ($tail -join "`n")
    }
    throw [System.InvalidOperationException]::new($text)
}

function Invoke-VerifyStep {
    param([string]$Name, [string]$Title, [scriptblock]$Body)
    if ($Only -and $Only -ne $Name) { return }
    Write-VerifyLine "== $Title"
    $timer = [System.Diagnostics.Stopwatch]::StartNew()
    $detail = ''
    try {
        $detail = & $Body
    } catch {
        $timer.Stop()
        [void]$script:Results.Add([pscustomobject]@{ Name = $Name; Title = $Title; State = 'FAILED'; Detail = $_.Exception.Message; Seconds = [math]::Round($timer.Elapsed.TotalSeconds, 1) })
        throw
    }
    $timer.Stop()
    $state = 'passed'
    if ($detail -is [string] -and $detail.StartsWith('SKIP:')) { $state = 'skipped'; $detail = $detail.Substring(5).Trim() }
    [void]$script:Results.Add([pscustomobject]@{ Name = $Name; Title = $Title; State = $state; Detail = [string]$detail; Seconds = [math]::Round($timer.Elapsed.TotalSeconds, 1) })
    Write-VerifyLine "   $state in $([math]::Round($timer.Elapsed.TotalSeconds, 1)) s: $detail"
}

function Get-VerifyGit([string[]]$Arguments) {
    $ErrorActionPreference = 'Continue'; $lines = & git -C $script:Root @Arguments 2>&1 | Where-Object { $_ -isnot [System.Management.Automation.ErrorRecord] }
    if ($LASTEXITCODE -ne 0) { Stop-VerifyStep "git $($Arguments -join ' ') failed (exit $LASTEXITCODE)" }
    return @($lines)
}

# A fingerprint of the working tree under some paths: status plus the diff text.
function Get-VerifyTreeState([string[]]$Paths) {
    $status = (Get-VerifyGit (@('status', '--porcelain=v1', '--') + $Paths)) -join "`n"
    $diff = (Get-VerifyGit (@('diff', 'HEAD', '--') + $Paths)) -join "`n"
    $bytes = [Text.Encoding]::UTF8.GetBytes("$status`n$diff")
    $sha = [Security.Cryptography.SHA256]::Create()
    try { return ([BitConverter]::ToString($sha.ComputeHash($bytes))) } finally { $sha.Dispose() }
}

function Enter-VerifySlot {
    if (-not $SlotRoot) {
        Write-VerifyLine "no build slots (neither -SlotRoot nor MDM_SLOT_ROOT is set): going on without one"
        return
    }
    if (-not (Test-Path -LiteralPath $SlotRoot -PathType Container)) {
        Write-VerifyLine "no build slots here ($SlotRoot is not a folder): going on without one"
        return
    }
    $waited = 0
    while ($true) {
        foreach ($number in 1..3) {
            $path = Join-Path $SlotRoot "build$number.lock"
            try {
                New-Item -ItemType Directory -Path $path -ErrorAction Stop | Out-Null
                Set-Content -LiteralPath (Join-Path $path 'owner.txt') -Value "tools/dev/verify.ps1 pid $PID" -ErrorAction SilentlyContinue
                $script:Slot = $path
                Write-VerifyLine "took build slot $path"
                return
            } catch { }
        }
        if ($waited % 60 -eq 0) { Write-VerifyLine 'all build slots are taken: waiting' }
        Start-Sleep -Seconds 10
        $waited += 10
    }
}

function Exit-VerifySlot {
    # Only the lock this run made.
    if ($script:Slot -and (Test-Path -LiteralPath $script:Slot)) {
        $owner = Join-Path $script:Slot 'owner.txt'
        $mine = $false
        if (Test-Path -LiteralPath $owner) { $mine = ((Get-Content -LiteralPath $owner -Raw) -match "pid $PID\b") }
        if ($mine) {
            Remove-Item -LiteralPath $script:Slot -Recurse -Force -ErrorAction SilentlyContinue
            Write-VerifyLine "freed build slot $($script:Slot)"
        }
    }
    $script:Slot = $null
}

function Get-VerifyFreePort {
    $listener = New-Object System.Net.Sockets.TcpListener([System.Net.IPAddress]::Loopback, 0)
    $listener.Start()
    try { return ([System.Net.IPEndPoint]$listener.LocalEndpoint).Port } finally { $listener.Stop() }
}

function Get-VerifyHash([string]$Path) {
    return (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash
}

function Get-VerifyTestCounts([string]$Log) {
    $passed = 0; $failed = 0; $ignored = 0
    foreach ($m in [regex]::Matches((Get-VerifyLog $Log), 'test result: \w+\. (\d+) passed; (\d+) failed; (\d+) ignored')) {
        $passed += [int]$m.Groups[1].Value; $failed += [int]$m.Groups[2].Value; $ignored += [int]$m.Groups[3].Value
    }
    return [pscustomobject]@{ Passed = $passed; Failed = $failed; Ignored = $ignored }
}

# The steps -----------------------------------------------------------------------------------

function Step-Changes {
    $mergeBase = (Get-VerifyGit @('merge-base', $Base, 'HEAD') | Select-Object -First 1)
    if (-not $mergeBase) { Stop-VerifyStep "no common commit with $Base (git fetch origin?)" }
    $files = @(Get-VerifyGit @('diff', '--name-only', $mergeBase)) + @(Get-VerifyGit @('ls-files', '--others', '--exclude-standard'))
    $files = @($files | Where-Object { $_ } | Sort-Object -Unique)
    $script:Facts.Files = $files
    $list = Join-Path $script:Run 'changed.txt'
    [IO.File]::WriteAllLines($list, [string[]]$files)
    $log = Join-Path $script:Run 'affected.log'
    $json = Join-Path $script:Run 'affected.json'
    $code = Invoke-VerifyCommand -Name 'python' -Arguments @('-I', (Join-Path $script:Root 'tools\ci\affected.py'), '--base', $mergeBase, '--event', 'pull_request', '--files-from', $list, '--github-output') -Log $log
    if ($code -ne 0) { Stop-VerifyStep 'tools/ci/affected.py failed' $log }
    $text = Get-VerifyLog $log
    try { $info = $text | ConvertFrom-Json } catch { Stop-VerifyStep 'tools/ci/affected.py did not print JSON' $log }
    $script:Facts.CargoArgs = [string]$info.outputs.cargo_args
    $script:Facts.Rust = ([string]$info.outputs.rust -eq 'true')
    $script:Facts.Mode = [string]$info.mode
    $script:Facts.Reason = [string]$info.reason
    $script:Facts.Crates = @($info.affected_crates.PSObject.Properties | ForEach-Object { $_.Name })
    $script:Facts.Addon = [bool]($files | Where-Object { $_ -like 'extension/*' })
    $script:Facts.Website = [bool]($files | Where-Object { $_ -like 'website/*' -or $_ -like 'docs/*' })
    if ($script:Facts.Mode -eq 'full') {
        $scope = "the whole workspace ($($script:Facts.Reason))"
    } elseif ($script:Facts.Crates.Count) {
        $scope = 'crates ' + ($script:Facts.Crates -join ', ')
    } else {
        $scope = 'no crate'
    }
    $script:Facts.Scope = $scope
    return "$($files.Count) changed file(s) against $Base; scope: $scope"
}

function Get-VerifyCargoScope {
    if (-not $script:Facts.ContainsKey('CargoArgs')) { [void](Step-Changes) }
    if (-not $script:Facts.Rust -or -not $script:Facts.CargoArgs) { return $null }
    return @($script:Facts.CargoArgs -split '\s+' | Where-Object { $_ })
}

function Step-Fmt {
    $log = Join-Path $script:Run 'fmt.log'
    $code = Invoke-VerifyCommand -Name 'cargo' -Arguments @('fmt', '--all', '--check') -Log $log
    if ($code -ne 0) { Stop-VerifyStep 'cargo fmt --all --check found unformatted code (run: cargo fmt --all)' $log }
    return 'cargo fmt --all --check is clean'
}

function Step-Clippy {
    $scope = Get-VerifyCargoScope
    if (-not $scope) { return 'SKIP: no Rust crate is affected' }
    $log = Join-Path $script:Run 'clippy.log'
    $code = Invoke-VerifyCommand -Name 'cargo' -Arguments (@('clippy') + $scope + @('--all-targets', '--', '-D', 'warnings')) -Log $log
    if ($code -ne 0) { Stop-VerifyStep "cargo clippy $($scope -join ' ') --all-targets -D warnings failed" $log }
    return "clippy -D warnings is clean ($($script:Facts.Scope))"
}

function Step-Test {
    if ($Fast) { return 'SKIP: -Fast' }
    $scope = Get-VerifyCargoScope
    if (-not $scope) { return 'SKIP: no Rust crate is affected' }
    $log = Join-Path $script:Run 'test.log'
    $code = Invoke-VerifyCommand -Name 'cargo' -Arguments (@('test') + $scope) -Log $log
    $counts = Get-VerifyTestCounts $log
    if ($code -ne 0) { Stop-VerifyStep "cargo test $($scope -join ' ') failed ($($counts.Passed) passed, $($counts.Failed) failed). Never rerun a failing test until it passes: find why." $log }
    $script:Facts.Tests = $counts
    $ignored = ''
    if ($counts.Ignored) { $ignored = ", $($counts.Ignored) ignored" }
    return "$($counts.Passed) tests passed$ignored ($($script:Facts.Scope))"
}

function Step-Rules {
    $rulesFile = Join-Path $script:Root 'tools\ci\lint_rules.py'
    if (-not (Test-Path -LiteralPath $rulesFile)) { return 'SKIP: tools/ci/lint_rules.py is not on this base yet' }
    $log = Join-Path $script:Run 'rules.log'
    $code = Invoke-VerifyCommand -Name 'python' -Arguments @('-I', $rulesFile, '--base', $Base) -Log $log
    if ($code -ne 0) { Stop-VerifyStep "tools/ci/lint_rules.py --base $Base found review catches" $log }
    return "lint_rules.py --base $Base is clean"
}

function Step-Catalog {
    $catalog = Join-Path $script:Root 'i18n\en.tsv'
    $before = Get-VerifyTreeState @('i18n/en.tsv')
    $log = Join-Path $script:Run 'catalog.log'
    $code = Invoke-VerifyCommand -Name 'python' -Arguments @('-I', (Join-Path $script:Root 'tools\i18n\extract.py')) -Log $log
    if ($code -ne 0) { Stop-VerifyStep 'tools/i18n/extract.py failed' $log }
    $after = Get-VerifyTreeState @('i18n/en.tsv')
    if ($before -ne $after) { Stop-VerifyStep "extract.py changed i18n/en.tsv: a text is missing from the catalog. Commit the regenerated i18n/en.tsv ($catalog)." }
    return 'extract.py leaves i18n/en.tsv unchanged'
}

function Step-Addon {
    if (-not $script:Facts.ContainsKey('Addon')) { [void](Step-Changes) }
    if (-not $script:Facts.Addon -and $Only -ne 'addon') { return 'SKIP: extension/ did not change' }
    $before = Get-VerifyTreeState @('extension/_locales')
    $log = Join-Path $script:Run 'addon-locales.log'
    $code = Invoke-VerifyCommand -Name 'python' -Arguments @('-I', (Join-Path $script:Root 'tools\extension\locales.py')) -Log $log
    if ($code -ne 0) { Stop-VerifyStep 'tools/extension/locales.py failed' $log }
    if ($before -ne (Get-VerifyTreeState @('extension/_locales'))) { Stop-VerifyStep 'locales.py changed extension/_locales: commit the regenerated catalogs.' }
    $log = Join-Path $script:Run 'addon-test.log'
    $code = Invoke-VerifyCommand -Name 'node' -Arguments @((Join-Path $script:Root 'tools\extension\test.mjs')) -Log $log
    if ($code -ne 0) { Stop-VerifyStep 'node tools/extension/test.mjs failed' $log }
    return 'add-on catalogs unchanged, tools/extension/test.mjs passed'
}

function Step-Website {
    if (-not $script:Facts.ContainsKey('Website')) { [void](Step-Changes) }
    if (-not $script:Facts.Website -and $Only -ne 'website') { return 'SKIP: website/ and docs/ did not change' }
    $log = Join-Path $script:Run 'website.log'
    $code = Invoke-VerifyCommand -Name 'python' -Arguments @('-I', (Join-Path $script:Root 'tools\website\build.py')) -Log $log -Env @{ MDM_SITE_PREVIEW = '1' }
    if ($code -ne 0) { Stop-VerifyStep 'MDM_SITE_PREVIEW=1 tools/website/build.py failed' $log }
    return 'the website builds (MDM_SITE_PREVIEW=1, English preview)'
}

function Step-Smoke {
    if ($Fast) { return 'SKIP: -Fast' }
    $log = Join-Path $script:Run 'smoke-build.log'
    $code = Invoke-VerifyCommand -Name 'cargo' -Arguments @('build', '-p', 'mdm-labserver', '-p', 'mdm-app') -Log $log
    if ($code -ne 0) { Stop-VerifyStep 'cargo build -p mdm-labserver -p mdm-app failed' $log }

    $log = Join-Path $script:Run 'metadata.log'
    $code = Invoke-VerifyCommand -Name 'cargo' -Arguments @('metadata', '--no-deps', '--format-version', '1') -Log $log -Quiet
    $targetDir = $null
    if ($code -eq 0) {
        try { $targetDir = ((Get-Content -LiteralPath "$log" -Raw -Encoding UTF8) -split "`r?`n" | Where-Object { $_.StartsWith('{') } | Select-Object -First 1 | ConvertFrom-Json).target_directory } catch { }
    }
    if (-not $targetDir) { Stop-VerifyStep 'cargo metadata did not say where the build is' $log }
    $debug = Join-Path $targetDir 'debug'
    $lab = Join-Path $debug 'labserver.exe'
    $app = Join-Path $debug 'misterdownloadmanager.exe'
    foreach ($binary in $lab, $app) { if (-not (Test-Path -LiteralPath $binary)) { Stop-VerifyStep "the build has no $binary" } }
    $script:Facts.TargetDir = $targetDir

    $dataDir = Join-Path $script:Run 'data'
    $outDir = Join-Path $script:Run 'download'
    New-Item -ItemType Directory -Path $dataDir, $outDir | Out-Null

    # The lab server's options.
    $log = Join-Path $script:Run 'lab-help.log'
    $code = Invoke-VerifyCommand -Name $lab -Arguments @('--help') -Log $log -TimeoutSeconds 30
    if ($code -ne 0 -or (Get-VerifyLog $log) -notmatch '--bind') { Stop-VerifyStep 'labserver --help did not list --bind' $log }

    $port = Get-VerifyFreePort
    $bind = "127.0.0.1:$port"
    $origin = "http://$bind"
    $labOut = Join-Path $script:Run 'lab-server.out'
    $labErr = Join-Path $script:Run 'lab-server.err'
    $server = Start-Process -FilePath $lab -ArgumentList @('--bind', $bind) -WorkingDirectory $script:Root `
        -NoNewWindow -PassThru -RedirectStandardOutput $labOut -RedirectStandardError $labErr
    [void]$script:Children.Add($server)
    try {
        $ready = $false
        for ($i = 0; $i -lt 60 -and -not $ready; $i++) {
            if ($server.HasExited) { Stop-VerifyStep "the lab server exited early (code $($server.ExitCode))" $labErr }
            try {
                $page = Invoke-WebRequest -Uri "$origin/" -UseBasicParsing -TimeoutSec 3
                $ready = ($page.StatusCode -eq 200)
                if ($ready -and $page.Content -notmatch 'FILES') { Stop-VerifyStep 'GET / of the lab server does not list its faults' }
            } catch [System.InvalidOperationException] { throw } catch { Start-Sleep -Milliseconds 500 }
        }
        if (-not $ready) { Stop-VerifyStep "the lab server did not answer on $origin" $labErr }
        Write-VerifyLine "lab server up on $origin (GET / lists its faults)"

        $size = 3145728
        $url = "$origin/gen/$size/verify-smoke.bin?seed=7"
        $log = Join-Path $script:Run 'smoke-get.log'
        $code = Invoke-VerifyCommand -Name $app -Arguments @('--cli', 'get', $url, '-o', $outDir) -Log $log -TimeoutSeconds 180 `
            -Env @{ MDM_DATA_DIR = $dataDir; MDM_OFFSCREEN = '1' }
        if ($code -ne 0) { Stop-VerifyStep "mdm-app --cli get failed (exit $code)" $log }
        $files = @(Get-ChildItem -LiteralPath $outDir -File -Recurse | Where-Object { $_.Extension -ne '.part' -and $_.Name -notlike '*.mdm*' })
        if ($files.Count -ne 1) { Stop-VerifyStep "expected one downloaded file in the output folder, found $($files.Count): $(($files | ForEach-Object Name) -join ', ')" $log }
        $got = $files[0]
        if ($got.Length -ne $size) { Stop-VerifyStep "the file is $($got.Length) bytes, expected $size" $log }

        # The lab server's bytes are deterministic: a plain second fetch must hash the same.
        $reference = Join-Path $script:Run 'reference.bin'
        Invoke-WebRequest -Uri $url -UseBasicParsing -OutFile $reference -TimeoutSec 60
        if ((Get-VerifyHash $reference) -ne (Get-VerifyHash $got.FullName)) { Stop-VerifyStep 'the downloaded file differs from the lab server bytes (SHA-256)' $log }
        $script:Facts.Smoke = "$($got.Name), $($got.Length) bytes, SHA-256 matches the lab server"
    } finally {
        Stop-VerifyProcessTree $server
        [void]$script:Children.Remove($server)
    }
    return "real download through the real program: $($script:Facts.Smoke)"
}

function Write-VerifySummary {
    param([bool]$Failed)
    $ran = @($script:Results | Where-Object State -eq 'passed')
    $skipped = @($script:Results | Where-Object State -eq 'skipped')
    $failedStep = @($script:Results | Where-Object State -eq 'FAILED')
    $head = (Get-VerifyGit @('rev-parse', '--short', 'HEAD') | Select-Object -First 1)
    $dirty = ''
    if (Get-VerifyGit @('status', '--porcelain')) { $dirty = ' + uncommitted changes' }
    $out = New-Object System.Collections.Generic.List[string]
    $out.Add('')
    $out.Add("<!-- tools/dev/verify.ps1 -Base $Base -->")
    $out.Add("### Verification (tools/dev/verify.ps1, base $Base, commit $head$dirty)")
    $out.Add('')
    $out.Add('| Step | Result | Time | Detail |')
    $out.Add('|---|---|---|---|')
    foreach ($r in $script:Results) {
        $detail = ($r.Detail -split "`r?`n" | Select-Object -First 1) -replace '\|', '/'
        $out.Add("| $($r.Name) | $($r.State) | $($r.Seconds) s | $detail |")
    }
    $out.Add('')
    if ($Failed) {
        $out.Add("**FAILED at step ``$($failedStep[0].Name)``: nothing below is verified.**")
        $out.Add('')
    }
    $parts = @($ran | Where-Object { $_.Name -ne 'changes' } | ForEach-Object { $_.Detail })
    if ($parts.Count) { $out.Add('Verified: ' + ($parts -join '; ') + '.') } else { $out.Add('Verified: nothing ran.') }
    $not = New-Object System.Collections.Generic.List[string]
    foreach ($s in $skipped) { $not.Add("$($s.Name) skipped ($($s.Detail))") }
    if ($Failed) { $not.Add('the steps after the failure') }
    $not.Add('the UI and screenshots')
    $not.Add('other systems (Linux, macOS: tools/dev/check-cross.ps1, the Linux test machine, the macOS runner)')
    $not.Add('real browsers (tools/extension/e2e.mjs)')
    $out.Add('Not verified: ' + ($not -join '; ') + '.')
    $out.Add('')
    Write-Host ($out -join "`n")
}

# Main ----------------------------------------------------------------------------------------

$previous = @{ Jobs = $env:CARGO_BUILD_JOBS; Priority = $null }
$failed = $false
$process = [System.Diagnostics.Process]::GetCurrentProcess()
try {
    $previous.Priority = $process.PriorityClass
    $workBase = $WorkDir
    if (-not $workBase) { $workBase = [IO.Path]::GetTempPath() }
    if (-not (Test-Path -LiteralPath $workBase)) { New-Item -ItemType Directory -Path $workBase | Out-Null }
    $script:Run = Join-Path (Resolve-Path $workBase).Path ('mdm-verify-' + [guid]::NewGuid().ToString('N').Substring(0, 12))
    New-Item -ItemType Directory -Path $script:Run | Out-Null

    if (-not $env:CARGO_BUILD_JOBS) {
        $count = $Jobs; if ($count -le 0) { $count = 2 }
        $env:CARGO_BUILD_JOBS = [string]$count
    }
    if ($Jobs -gt 0) { $env:CARGO_BUILD_JOBS = [string]$Jobs }
    try { $process.PriorityClass = [System.Diagnostics.ProcessPriorityClass]$Priority } catch { Write-VerifyLine "could not set priority $Priority" }
    Write-VerifyLine "repo $script:Root, base $Base, CARGO_BUILD_JOBS=$env:CARGO_BUILD_JOBS, priority $Priority, work folder $script:Run"

    $needsCargo = (-not $Only) -or ($Only -in 'clippy', 'test', 'smoke')
    if ($Fast -and $Only -in 'test', 'smoke') { $needsCargo = $false }
    if ($needsCargo) { Enter-VerifySlot }

    Invoke-VerifyStep 'changes' 'What changed' { Step-Changes }
    Invoke-VerifyStep 'fmt' 'Format' { Step-Fmt }
    Invoke-VerifyStep 'clippy' 'Lint (clippy)' { Step-Clippy }
    Invoke-VerifyStep 'test' 'Tests' { Step-Test }
    Invoke-VerifyStep 'rules' 'Review catches' { Step-Rules }
    Invoke-VerifyStep 'catalog' 'Translation catalog' { Step-Catalog }
    Invoke-VerifyStep 'addon' 'Browser add-on' { Step-Addon }
    Invoke-VerifyStep 'website' 'Website' { Step-Website }
    Invoke-VerifyStep 'smoke' 'Smoke test' { Step-Smoke }
} catch {
    $failed = $true
    Write-Host ''
    Write-Host "[verify] FAILED: $($_.Exception.Message)"
} finally {
    # Nothing this run started stays running, whatever happened.
    foreach ($child in @($script:Children)) { Stop-VerifyProcessTree $child }
    if ($script:Facts.ContainsKey('TargetDir')) {
        $prefix = [string]$script:Facts.TargetDir
        foreach ($name in 'labserver', 'misterdownloadmanager') {
            foreach ($stray in @(Get-Process -Name $name -ErrorAction SilentlyContinue)) {
                try {
                    if ($stray.Path -and $stray.Path.StartsWith($prefix, [StringComparison]::OrdinalIgnoreCase)) { Stop-VerifyProcessTree $stray }
                } catch { }
            }
        }
    }
    Exit-VerifySlot
    # Delete only the folder this run made (its own mdm-verify-<id> name, inside the work folder).
    if ($script:Run -and (Split-Path -Leaf $script:Run) -like 'mdm-verify-*' -and (Test-Path -LiteralPath $script:Run)) {
        Remove-Item -LiteralPath $script:Run -Recurse -Force -ErrorAction SilentlyContinue
    }
    if ($null -eq $previous.Jobs) { Remove-Item Env:\CARGO_BUILD_JOBS -ErrorAction SilentlyContinue } else { $env:CARGO_BUILD_JOBS = $previous.Jobs }
    if ($previous.Priority) { try { $process.PriorityClass = $previous.Priority } catch { } }
}

if ($script:Results.Count) { Write-VerifySummary -Failed $failed }
if ($failed) { exit 1 }


