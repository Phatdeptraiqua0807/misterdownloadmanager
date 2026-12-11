package com.misterdownloadmanager.android

import android.app.Activity
import android.content.Context
import android.content.Intent
import android.os.Bundle
import android.os.Process
import android.os.SystemClock
import android.util.Log
import androidx.core.content.IntentCompat
import java.io.File

/**
 * Starts the app again in a new process (MainActivity.onDestroy): a screen of its own, in a process
 * of its own (the manifest's `:restart`), shown for a moment and never seen. It is started while the
 * app's screen is still in front (Android lets an app start its own screens only then), waits for
 * the app's process to have ended, starts MainActivity (with the intent it was given, if any) and
 * ends its own process. A plain startActivity from the ending process didn't bring the app back:
 * Android dropped the start with the process.
 */
class Restart : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val pid = intent.getIntExtra(PID, -1)
        // The app's process ends right after it starts this: a moment for it to be gone, both from
        // the kernel (/proc) and from Android's own list of processes. Started while Android still
        // counted the old process (its death not yet handled, ~25 ms after /proc emptied), the new
        // start went to the dying activity and was dropped with it: the app didn't come back
        // (CI's Android 16 smoke test, run 46355601630, after a SIM's configuration change).
        val until = SystemClock.uptimeMillis() + 3000
        while (pid > 0 && SystemClock.uptimeMillis() < until &&
            (File("/proc/$pid").exists() || stillListed(pid))
        ) {
            SystemClock.sleep(20)
        }
        // And a moment for Android to remove the dead process's task before the new start.
        SystemClock.sleep(150)
        val again = IntentCompat.getParcelableExtra(intent, AGAIN, Intent::class.java)
            ?: Intent(Intent.ACTION_MAIN)
        again.setClass(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        Log.i("mdm", "starting the app again")
        startActivity(again)
        finish()
        Process.killProcess(Process.myPid())
    }

    /** Whether Android still lists `pid` among this app's running processes. */
    private fun stillListed(pid: Int): Boolean = try {
        val am = getSystemService(Context.ACTIVITY_SERVICE) as android.app.ActivityManager
        am.runningAppProcesses?.any { it.pid == pid } == true
    } catch (e: Exception) {
        false
    }

    companion object {
        private const val PID = "com.misterdownloadmanager.android.RESTART_PID"
        private const val AGAIN = "com.misterdownloadmanager.android.RESTART_INTENT"

        /** No second start this soon after the last: a relaunch that comes back at once would loop. */
        private const val AGAIN_AFTER_MS = 10_000L

        /**
         * The app's process ends, and the app starts again in a new one with `intent` (null: as
         * its icon starts it); it only closes when it was started again less than 10 s ago, or
         * the start is refused. `force` is the person's own "Try again" on the start-up error
         * screen ([Startup]): an explicit retry, which the 10 s guard must not swallow.
         */
        fun now(context: Context, intent: Intent?, force: Boolean = false) {
            val prefs = context.getSharedPreferences("restart", Context.MODE_PRIVATE)
            val now = System.currentTimeMillis()
            val last = prefs.getLong("at", 0L)
            if (!force && now - last in 0 until AGAIN_AFTER_MS) {
                Log.w("mdm", "started again ${now - last} ms ago: closing instead")
            } else {
                // Written before the process ends (commit, not apply).
                prefs.edit().putLong("at", now).commit()
                val restart = Intent(context, Restart::class.java)
                    .putExtra(PID, Process.myPid())
                    .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_NO_ANIMATION)
                if (intent != null) restart.putExtra(AGAIN, Intent(intent))
                try {
                    context.startActivity(restart)
                } catch (e: Exception) {
                    Log.w("mdm", "the app couldn't be started again", e)
                }
            }
            Process.killProcess(Process.myPid())
        }
    }
}
