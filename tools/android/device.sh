# What the emulator's scripts share (tools/android/smoke.sh, tools/shots/android.sh), sourced by
# them: every adb call bounded, waits that say what they waited for, and MDM's transfer job.
#
# Every adb call has its own bound (#2547): an emulator whose system stops answering once made a
# step wait until its 40 minutes ran out, with nothing said of where. A call that runs past its
# bound now fails the run at once, naming the call, and keeps what the device was doing then in
# $OUT/hung-*.txt: its processes with their state (`D`, waiting in the kernel), the activities,
# MDM's jobs, and the end of its log.
#
# Needs $PKG (the app's package) and $OUT (the evidence folder) set by the script.

ADB_BIN=$(command -v adb) || { echo "FAIL: no adb on the PATH" >&2; exit 1; }
# Seconds an adb call may take: an install (an APK of 100 MB and more), then any other.
ADB_INSTALL_BOUND=300
ADB_BOUND=120

# A hang ends the whole script, also from inside `$(...)`: there it stops only the subshell, so
# the script is told too. Its EXIT trap (the evidence) runs as for any failure.
trap 'exit 1' TERM

adb() {
  local bound=$ADB_BOUND status
  case "${1:-}" in
    install | uninstall) bound=$ADB_INSTALL_BOUND ;;
  esac
  timeout --kill-after=10 "$bound" "$ADB_BIN" "$@" && return 0
  status=$?
  # timeout's own codes: 124 (ran past its bound), 137 (killed after it).
  if [ "$status" -ne 124 ] && [ "$status" -ne 137 ]; then
    return "$status"
  fi
  echo "FAIL: \`adb $*\` didn't finish in $bound s (the device's state: $OUT/hung-*.txt)" >&2
  device_state "adb $*"
  kill -s TERM $$
  exit 1
}

# What the device is doing now, into $OUT/hung-<n>.txt (`$1`: what was waited for). Each look
# has its own bound too, outside `adb` (no look may hang this).
device_state() {
  local file n=1
  while [ -e "$OUT/hung-$n.txt" ]; do n=$((n + 1)); done
  file="$OUT/hung-$n.txt"
  {
    echo "== waited for: $1"
    date -u
    echo "-- devices"
    timeout 20 "$ADB_BIN" devices -l
    echo "-- boot completed, system_server"
    timeout 20 "$ADB_BIN" shell getprop sys.boot_completed
    timeout 20 "$ADB_BIN" shell pidof system_server
    echo "-- processes (S: R running, S sleeping, D waiting in the kernel)"
    timeout 30 "$ADB_BIN" shell ps -A -o PID,PPID,USER,S,WCHAN,TIME,NAME
    echo "-- activities"
    timeout 30 "$ADB_BIN" shell dumpsys activity activities | grep -E 'mResumedActivity|topResumedActivity|mFocusedApp|ActivityRecord'
    echo "-- the app's processes"
    timeout 30 "$ADB_BIN" shell dumpsys activity processes "$PKG"
    echo "-- the app's jobs"
    timeout 30 "$ADB_BIN" shell dumpsys jobscheduler "$PKG"
    echo "-- the log's end"
    timeout 60 "$ADB_BIN" logcat -b all -d -t 4000
  } > "$file" 2>&1
  echo "the device's state when it hung: $file" >&2
}

wait_for() { # seconds, then a command that must succeed
  local left=$1
  shift
  until "$@"; do
    left=$((left - 1))
    [ "$left" -gt 0 ] || return 1
    sleep 1
  done
}

# MDM's transfer job (a user-initiated data transfer job, TransferJob) runs while a download
# does and stays for a few seconds after the last one (IDLE_AFTER in
# crates/app/src/android/notices.rs). Only a registered job's own line counts
# (`JOB #u0a192/1: 3e8d627 <package>/<service>`): the same dump lists the job's history too, which
# names it long after it ended (CI run 46255814918). (Read whole first: `grep -q` ending the
# pipe early would fail it under pipefail.)
transfer_job() {
  local jobs
  jobs=$(adb shell dumpsys jobscheduler "$PKG")
  grep -qE "^ *JOB #[^ ]+: [0-9a-f]+ ${PKG//./\\.}/com\\.misterdownloadmanager\\.android\\.TransferJob" <<< "$jobs"
}
no_transfer_job() { ! transfer_job; }
