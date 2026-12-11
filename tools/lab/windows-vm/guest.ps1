# The Windows test machines (mdm-win10, mdm-win7, mdm-win7-x86, mdm-winsrv2022) from the host,
# through VirtualBox's guest control: the Windows twin of ../linux-vm/account.ps1. Dot-source it:
#
#   . tools/lab/windows-vm/guest.ps1
#   Start-WinGuest mdm-win10 -CpuCap 40
#   Invoke-WinGuest mdm-win10 'C:\Windows\System32\cmd.exe' '/c', 'ver'
#   Stop-WinGuest mdm-win10
#
# The account: the folder named by MDM_VM_ACCOUNT_DIR holds one file per machine, "<vm>.txt", with
# "user: <name>" and "password: <word>" lines (the user defaults to mdmtest). Only this script
# reads it. The password is never printed, never put on a command line (the host's or the
# guest's process list would show it) and never put in the environment: VBoxManage reads it
# through --passwordfile, a file in a folder of its own under the user's temp folder, which every
# call creates and removes in its own `finally`. Nothing derived from it (length, shape) is
# printed either, and errors name the variable, never the folder.

$script:WinGuestVBox = Join-Path $env:ProgramFiles 'Oracle\VirtualBox\VBoxManage.exe'

# The account of machine $Vm, written to a private password file. Always paired with
# Close-WinGuestAccount in a `finally`.
function Open-WinGuestAccount([Parameter(Mandatory)] [string] $Vm) {
    $root = $env:MDM_VM_ACCOUNT_DIR
    if (-not $root) { throw 'MDM_VM_ACCOUNT_DIR is not set: it names the folder that holds the test machines'' account files' }
    if ($Vm -notmatch '^[A-Za-z0-9._-]+$') { throw "not a machine name: $Vm" }
    $path = Join-Path $root "$Vm.txt"
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) {
        throw "no account file $Vm.txt in the folder MDM_VM_ACCOUNT_DIR names"
    }
    $user = 'mdmtest'
    $pass = $null
    foreach ($line in [IO.File]::ReadAllLines($path)) {
        if ($line -match '^\s*user:\s*(\S+)\s*$') { $user = $Matches[1] }
        elseif ($line -match '^\s*password:\s*(.+?)\s*$') { $pass = $Matches[1] }
    }
    $Matches = $null
    if (-not $pass) { throw "the account file $Vm.txt has no password line" }
    $dir = Join-Path ([IO.Path]::GetTempPath()) ('mdm-vm-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $dir | Out-Null
    $file = Join-Path $dir 'pass'
    try {
        [IO.File]::WriteAllText($file, $pass)
    } catch {
        Remove-Item -LiteralPath $dir -Recurse -Force -ErrorAction SilentlyContinue
        throw
    } finally {
        $pass = $null
    }
    [pscustomobject]@{ User = $user; Dir = $dir; Auth = @('--username', $user, '--passwordfile', $file) }
}

# Removes the account's own folder, and nothing else.
function Close-WinGuestAccount($Account) {
    if ($Account -and $Account.Dir -and (Test-Path -LiteralPath $Account.Dir)) {
        Remove-Item -LiteralPath $Account.Dir -Recurse -Force -ErrorAction SilentlyContinue
    }
}

# One argument quoted the way Windows programs split their command line (CommandLineToArgvW).
function ConvertTo-WinGuestArgument([string] $Text) {
    if ($Text -ne '' -and $Text -notmatch '[\s"]') { return $Text }
    '"' + ($Text -replace '(\\*)"', '$1$1\"' -replace '(\\+)$', '$1$1') + '"'
}

# Runs VBoxManage with these arguments, without a shell between (PowerShell 5.1 turns a native
# program's stderr into errors), and returns its exit code, stdout and stderr.
function Invoke-WinGuestVBox([string[]] $Arguments, [int] $TimeoutSec = 600) {
    $info = New-Object Diagnostics.ProcessStartInfo
    $info.FileName = $script:WinGuestVBox
    $info.Arguments = ($Arguments | ForEach-Object { ConvertTo-WinGuestArgument $_ }) -join ' '
    $info.UseShellExecute = $false
    $info.CreateNoWindow = $true
    $info.RedirectStandardOutput = $true
    $info.RedirectStandardError = $true
    $proc = [Diagnostics.Process]::Start($info)
    try {
        $out = $proc.StandardOutput.ReadToEndAsync()
        $err = $proc.StandardError.ReadToEndAsync()
        if (-not $proc.WaitForExit($TimeoutSec * 1000)) {
            $proc.Kill()
            $proc.WaitForExit()
            return [pscustomobject]@{ ExitCode = -1; StdOut = $out.Result; StdErr = "VBoxManage did not finish within $TimeoutSec s; stopped`n" + $err.Result }
        }
        $proc.WaitForExit()
        [pscustomobject]@{ ExitCode = $proc.ExitCode; StdOut = $out.Result; StdErr = $err.Result }
    } finally {
        $proc.Dispose()
    }
}

# Runs one program in the guest as the account's user, waits for it, and returns ExitCode (the
# guest program's own, or $null when it didn't end normally), Status, StdOut and StdErr. $Exe is
# the program's full path in the guest. The program runs in a session of its own, without the
# desktop: a program that needs one is started by a scheduled task.
# VBoxManage 7.2 exits with 0, or 32 + the program's code when it ended with one (measured: `exit
# 7` gives 39), and with 16 to 21 when it failed, was killed, crashed, timed out, the guest went
# down or the call was cancelled; 1 and 2 are VBoxManage's own errors (no machine, no account).
function Invoke-WinGuest {
    param(
        [Parameter(Mandatory, Position = 0)] [string] $Vm,
        [Parameter(Mandatory, Position = 1)] [string] $Exe,
        [Parameter(Position = 2)] [string[]] $ArgumentList = @(),
        [int] $TimeoutSec = 600
    )
    $account = Open-WinGuestAccount $Vm
    try {
        # VBoxManage 7.2 takes the program's arguments after `--` and its argv[0] from --arg0 (an
        # argv[0] after `--` reaches a Windows program as its first argument).
        $call = @('guestcontrol', $Vm, 'run') + $account.Auth + @(
            '--exe', $Exe, '--arg0', (Split-Path $Exe -Leaf), '--timeout', [string]($TimeoutSec * 1000),
            '--wait-stdout', '--wait-stderr', '--'
        ) + $ArgumentList
        $r = Invoke-WinGuestVBox $call ($TimeoutSec + 30)
        $code = $r.ExitCode
        # 32 + the code, capped at 126 (measured: 200, 223 and 255 all gave 126): 94 means 94 or more.
        $status = switch ($code) {
            0 { 'ended' }
            126 { 'ended (code 94 or higher)' }
            16 { 'failed to start' }
            17 { 'killed by a signal' }
            18 { 'ended abnormally' }
            19 { 'timed out' }
            20 { 'guest went down' }
            21 { 'cancelled' }
            # -TimeoutSec reached: VBoxManage 7.2 says VERR_TIMEOUT and exits with 1 (measured).
            1 { if ($r.StdErr -match 'VERR_TIMEOUT') { 'timed out' } else { 'VBoxManage error 1' } }
            default { if ($code -ge 32) { 'ended' } else { "VBoxManage error $code" } }
        }
        [pscustomobject]@{
            ExitCode = if ($code -eq 0) { 0 } elseif ($code -ge 32) { $code - 32 } else { $null }
            Status = $status
            VBoxExitCode = $code
            StdOut = $r.StdOut
            StdErr = $r.StdErr
        }
    } finally {
        Close-WinGuestAccount $account
    }
}

# Copies host files into a folder in the guest (made first if missing).
function Copy-ToWinGuest {
    param(
        [Parameter(Mandatory, Position = 0)] [string] $Vm,
        [Parameter(Mandatory, Position = 1)] [string[]] $Path,
        [Parameter(Mandatory, Position = 2)] [string] $GuestFolder
    )
    $account = Open-WinGuestAccount $Vm
    try {
        $folder = $GuestFolder.TrimEnd('\')
        $r = Invoke-WinGuestVBox (@('guestcontrol', $Vm, 'mkdir') + $account.Auth + @('--parents', $folder))
        if ($r.ExitCode) { throw "could not make $folder in ${Vm}: $($r.StdErr.Trim())" }
        # One file at a time, each to its full guest path: no folder is ever a source.
        foreach ($p in $Path) {
            if (-not (Test-Path -LiteralPath $p -PathType Leaf)) { throw "not a file: $p" }
            $source = (Resolve-Path -LiteralPath $p).ProviderPath
            $target = $folder + '\' + (Split-Path $source -Leaf)
            $r = Invoke-WinGuestVBox (@('guestcontrol', $Vm, 'copyto') + $account.Auth + @($source, $target))
            if ($r.ExitCode) { throw "could not copy $source into ${Vm}: $($r.StdErr.Trim())" }
        }
    } finally {
        Close-WinGuestAccount $account
    }
}

# Copies guest files (full paths) into a host folder (made first if missing).
function Copy-FromWinGuest {
    param(
        [Parameter(Mandatory, Position = 0)] [string] $Vm,
        [Parameter(Mandatory, Position = 1)] [string[]] $GuestPath,
        [Parameter(Mandatory, Position = 2)] [string] $Folder
    )
    New-Item -ItemType Directory -Force -Path $Folder | Out-Null
    $account = Open-WinGuestAccount $Vm
    try {
        $folder = (Resolve-Path -LiteralPath $Folder).ProviderPath.TrimEnd('\')
        foreach ($source in $GuestPath) {
            $target = $folder + '\' + ($source -split '\\')[-1]
            $r = Invoke-WinGuestVBox (@('guestcontrol', $Vm, 'copyfrom') + $account.Auth + @($source, $target))
            if ($r.ExitCode) { throw "could not copy $source from ${Vm}: $($r.StdErr.Trim())" }
        }
    } finally {
        Close-WinGuestAccount $account
    }
}

# The machine's screen as VirtualBox shows it (no account needed). Lags behind the guest, and
# a headless machine with nobody logged in shows its sign-in screen.
function Get-WinGuestShot([Parameter(Mandatory)] [string] $Vm, [Parameter(Mandatory)] [string] $File) {
    $r = Invoke-WinGuestVBox @('controlvm', $Vm, 'screenshotpng', [IO.Path]::GetFullPath($File)) 60
    if ($r.ExitCode) { throw "no screenshot of ${Vm}: $($r.StdErr.Trim())" }
}

function Get-WinGuestState([Parameter(Mandatory)] [string] $Vm) {
    $r = Invoke-WinGuestVBox @('showvminfo', $Vm, '--machinereadable') 60
    if ($r.ExitCode) { throw "no machine ${Vm}: $($r.StdErr.Trim())" }
    if ($r.StdOut -match '(?m)^VMState="([^"]+)"') { $Matches[1] } else { 'unknown' }
}

# Starts the machine headless (never on a screen), sets its CPU cap (it doesn't persist across
# starts), and waits until a command run in the guest answers: proof from this boot, not a
# value VirtualBox kept from the last one. Returns $true if it was already running.
function Start-WinGuest {
    param(
        [Parameter(Mandatory, Position = 0)] [string] $Vm,
        [Parameter(Mandatory)] [ValidateRange(1, 100)] [int] $CpuCap,
        [int] $TimeoutSec = 600
    )
    $was = (Get-WinGuestState $Vm) -eq 'running'
    if (-not $was) {
        $r = Invoke-WinGuestVBox @('startvm', $Vm, '--type', 'headless') 120
        if ($r.ExitCode) { throw "could not start ${Vm}: $($r.StdErr.Trim())" }
    }
    $r = Invoke-WinGuestVBox @('controlvm', $Vm, 'cpuexecutioncap', [string]$CpuCap) 60
    if ($r.ExitCode) { throw "the CPU cap was refused on ${Vm}: $($r.StdErr.Trim())" }
    $deadline = (Get-Date).AddSeconds($TimeoutSec)
    do {
        $r = Invoke-WinGuest $Vm 'C:\Windows\System32\cmd.exe' @('/c', 'ver') -TimeoutSec 30
        if ($r.ExitCode -eq 0 -and $r.StdOut -match 'Windows') { return $was }
        Start-Sleep -Seconds 10
    } while ((Get-Date) -lt $deadline)
    throw "$Vm did not answer within $TimeoutSec s: $($r.StdErr.Trim())"
}

# Shuts the machine down from inside (Windows can ignore the ACPI button for minutes after a
# headless boot), then the ACPI button, then a hard power-off as the last resort, said as such.
function Stop-WinGuest([Parameter(Mandatory)] [string] $Vm, [int] $TimeoutSec = 240) {
    if ((Get-WinGuestState $Vm) -ne 'running') { return 'already off' }
    $null = Invoke-WinGuest $Vm 'C:\Windows\System32\shutdown.exe' @('/s', '/t', '0', '/f') -TimeoutSec 30
    foreach ($step in 'shutdown', 'acpi') {
        if ($step -eq 'acpi') { $null = Invoke-WinGuestVBox @('controlvm', $Vm, 'acpipowerbutton') 60 }
        $deadline = (Get-Date).AddSeconds($TimeoutSec / 2)
        while ((Get-Date) -lt $deadline) {
            if ((Get-WinGuestState $Vm) -eq 'poweroff') { return "off ($step)" }
            Start-Sleep -Seconds 5
        }
    }
    $null = Invoke-WinGuestVBox @('controlvm', $Vm, 'poweroff') 120
    "off (hard power-off after $TimeoutSec s)"
}
