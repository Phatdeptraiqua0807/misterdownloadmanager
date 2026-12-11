# The Windows test machines

VirtualBox machines for the Windows versions MDM supports besides the developer's own:
`mdm-win10`, `mdm-win7` (64-bit), `mdm-win7-x86` (32-bit) and `mdm-winsrv2022`. They run headless,
and everything goes through VirtualBox's guest control, so nothing opens on the host's screen and
the host's keyboard, mouse and clipboard are never used.

[`guest.ps1`](guest.ps1) is the one way in, the Windows twin of
[`../linux-vm/account.ps1`](../linux-vm/account.ps1). Dot-source it in PowerShell:

```powershell
. tools/lab/windows-vm/guest.ps1
$env:MDM_VM_ACCOUNT_DIR = '<the folder with the machines'' account files>'   # same call as below
try {
    $wasRunning = Start-WinGuest mdm-win10 -CpuCap 40        # headless, CPU cap, waits for an answer
    $r = Invoke-WinGuest mdm-win10 'C:\Windows\System32\cmd.exe' '/c', 'ver'
    $r.ExitCode; $r.StdOut; $r.StdErr
    Copy-ToWinGuest mdm-win10 C:\some\probe.ps1 'C:\lab'
    Copy-FromWinGuest mdm-win10 'C:\lab\result.txt' C:\some\folder
    Get-WinGuestShot mdm-win10 C:\some\folder\screen.png     # VirtualBox's view of the screen
    if (-not $wasRunning) { Stop-WinGuest mdm-win10 }        # off again if it was off
} finally {
    Remove-Item Env:\MDM_VM_ACCOUNT_DIR -ErrorAction SilentlyContinue
}
```

| Function | What it does |
|---|---|
| `Start-WinGuest <vm> -CpuCap <percent>` | Starts the machine headless, sets the CPU cap (VirtualBox forgets it at every start) and waits until a command run in the guest answers. Returns whether it was already running. |
| `Invoke-WinGuest <vm> <exe> [args]` | Runs one program (full guest path) as the account's user, waits, returns `ExitCode`, `Status`, `StdOut`, `StdErr` (and VBoxManage's own `VBoxExitCode`). `-TimeoutSec` (default 600) stops it in the guest; `Status` then says `timed out`. |
| `Copy-ToWinGuest <vm> <host files> <guest folder>` | Copies files in, one by one; the guest folder is made if missing. |
| `Copy-FromWinGuest <vm> <guest files> <host folder>` | Copies files (full guest paths) out. |
| `Get-WinGuestShot <vm> <file.png>` | VirtualBox's screenshot of the machine's screen (lags; the sign-in screen when nobody is signed in). |
| `Stop-WinGuest <vm>` | Shuts Windows down from inside, then tries the ACPI button, and powers off hard only as the last resort (it says which one worked). |

## The account

The folder in `MDM_VM_ACCOUNT_DIR` holds one file per machine, `<vm>.txt`, with a `user: <name>`
line (the user defaults to `mdmtest`) and a `password: <word>` line. Only `guest.ps1` reads it:

- The password is never printed, and neither is anything derived from it (its length or shape).
- It never goes on a command line, where the host's or the guest's process list would show it,
  and never into the environment. VBoxManage reads it with `--passwordfile`, from a file in a
  folder of the call's own (`%TEMP%\mdm-vm-<guid>`), which the same call removes in its `finally`.
  Each function opens and closes the account for its own call. A folder is never removed by
  anything but the call that made it: several people or agents may use the helper at once.
- A missing variable or file stops with an error that names the variable, never the folder.

Set the variable in the same PowerShell call that uses the helper, and remove it at the end.

## Rules for these machines

- One user of a machine at a time: two in one guest share its session, folders and snapshots.
- Headless only; the CPU cap after every start; off at the end if it was off.
- A program started by `Invoke-WinGuest` runs in a session of its own, without the desktop. A test
  that needs a visible window uses a scheduled task on the signed-in user's desktop.
- Each argument reaches the guest program as one argument, spaces included. Keep double quotes out
  of them anyway: put anything complicated in a script, copy it in, and run that.
- Windows PowerShell in the guest: pass `-NonInteractive -InputFormat None`, or it can wait for
  input that never comes until the timeout.
- Exit codes, as VirtualBox 7.2 reports them: the program's own from 0 to 93; 94 means 94 or
  more (VBoxManage caps it). `ExitCode` is empty when the program didn't end by itself.
- Test servers in a guest listen on 127.0.0.1 only.

## When a machine's sessions fail or hang

A machine is ready when it boots headless unaided, `Invoke-WinGuest` runs `cmd /c ver` five times
in a row in a few seconds each, a file copies in and out, and `Stop-WinGuest` (or the ACPI button)
shuts it down on its own. Read the error first; it says which of these it is.

| What you see | What it means | What to do |
|---|---|---|
| `The guest execution service is not ready (yet)` for minutes, even with a desktop on the screen | Guest Additions are not running in the guest. Check VirtualBox's `GuestAdditionsRunLevel` for the machine (`VBoxManage showvminfo <vm> --machinereadable`): 0 means none, 3 is complete. | Wait for a slow first boot (a 1 vCPU Windows 7 needs about two minutes). If it stays 0 or 1, the Guest Additions are missing or half installed: see below. |
| `Guest Additions are not installed or not ready (yet)` | The same, before the guest reported anything. | The same. |
| The call answers in 0.1 s with an error | The service is not ready; nothing is hanging. Poll `Start-WinGuest`, don't retry in a tight loop. | The same. |
| The ACPI power button is ignored | The guest's power button action is not "Shut down". | In the guest run `powercfg /setacvalueindex SCHEME_CURRENT SUB_BUTTONS PBUTTONACTION 3`, the same with `/setdcvalueindex`, then `powercfg /setactive SCHEME_CURRENT`. `Stop-WinGuest` shuts down from inside first and needs no ACPI. |
| Window contents garbled or stale after a window is resized, on `mdm-win7` | The machine's 3D acceleration (`accelerate3d`) is on and the Guest Additions' Windows 7 3D display driver is loaded. Apps that render through DirectX (a WPF test window) get stale or black areas, in the guest's own screenshot too. | Keep `accelerate3d` off for these machines: `VBoxManage modifyvm <vm> --accelerate3d off` while it is powered off. The Windows 7 guest then renders in software and resizes cleanly. |

### Installing or repairing the Guest Additions (Windows 7)

A Windows 7 machine whose `GuestAdditionsRunLevel` stays 0 or 1, or whose `sc query VBoxService`
says the service does not exist, has no working Guest Additions. Install them from VirtualBox's own
ISO, inside the guest, with the host untouched:

1. Power the machine off and restore its last good snapshot if a half installation is on it
   (`VBoxManage snapshot <vm> restore <name>`). Start it headless and set the CPU cap.
2. Attach VirtualBox's ISO (`VBoxGuestAdditions.iso` in its program folder) to the machine's
   optical drive: `VBoxManage storageattach <vm> --storagectl SATA --port 1 --device 0
   --type dvddrive --medium <path to the ISO>`. Without Guest Additions there is no guest control,
   so drive the guest through VirtualBox's keyboard injection
   (`VBoxManage controlvm <vm> keyboardputstring ...`, `keyboardputscancode`) and read the screen
   with `VBoxManage controlvm <vm> screenshotpng`. Windows' AutoPlay may open a consent window
   for the ISO; decline it.
3. Open an elevated command prompt in the guest (Windows key + R, then
   `powershell -c Start-Process cmd -Verb RunAs`, and confirm the consent window with Alt+O, or its
   key in the guest's language).
4. Trust the vendor's certificates first, or the installer's driver prompt stays up and takes no
   keys: `D:\cert\VBoxCertUtil.exe add-trusted-publisher D:\cert\vbox-sha256.cer --root
   D:\cert\vbox-sha256-root.cer`, and the same for `vbox-sha1.cer` and `vbox-sha1-root.cer`.
5. Run `D:\VBoxWindowsAdditions-x86.exe /S` (`-amd64` on 64-bit). It returns at once and keeps
   working for several minutes; `GuestAdditionsRunLevel` moves to 1 and stays there until the guest
   restarts. Then `shutdown /r /t 0`.
6. After the restart the five-run check above passes. Detach the ISO
   (`--medium emptydrive`) and shut down through the ACPI button before taking the snapshot.

Windows 10 and Windows Server 2022 have worked with the Guest Additions that came with them; if one
fails the check, look at the run level first, and at the screen (`Get-WinGuestShot`) second.

### Snapshots

Snapshots are taken only while the machine is powered off, after the readiness check, and named
after what was fixed or checked (for example `ga-installed-1211`). The disks live on the large
drive with the other machines'; never put one on the system drive.
