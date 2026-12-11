package com.misterdownloadmanager.android

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.provider.Settings
import android.util.Log
import android.view.LayoutInflater
import android.view.View
import android.view.ViewGroup
import android.widget.Button
import android.widget.TextView
import android.widget.Toast
import androidx.core.content.FileProvider
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import java.io.File
import java.io.RandomAccessFile
import java.lang.ref.WeakReference
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

/**
 * The launch, watched: the activity's stage, the engine's first frame, and — when neither comes —
 * an error screen in place of the launch screen that would otherwise wait for ever.
 *
 * The activity begins here before GameActivity's `onCreate`, so a throw from it is logged. A
 * libmdm.so that won't load isn't shown: GameActivity loads it before it calls Activity's own
 * `onCreate`, so Android ends that launch itself (SuperNotCalledException). libmdm.so reports its
 * own stages and its first frame through `MainActivity.startupStage`/`startupReady`, and a
 * failure through `startupFailed`
 * (crates/android): those calls come from its thread, so they are posted here. A watchdog on the
 * main thread is the last resort, for an engine that hangs without saying anything.
 *
 * The rule this class exists for: the launch screen may never be the last thing a person sees.
 */
object Startup {
    private const val TAG = "mdm"

    /** How long the engine may stay silent before the error screen says so, unless overridden. */
    private const val TIMEOUT_SETTING = "mdm_startup_timeout_ms"

    private val main = Handler(Looper.getMainLooper())

    private var activity: WeakReference<MainActivity>? = null
    private var machine: StartupMachine? = null
    private var overlay: View? = null
    private var details: String = ""
    private var check: Runnable? = null
    private var resumed = false

    /** Whether an error screen is up (Back closes the app then, instead of asking the engine). */
    val isFailed: Boolean get() = machine?.hasFailed == true

    /** The launch screen may stop blocking the draw (`MainActivity.keepLaunchScreen`). */
    val allowsFirstDraw: Boolean get() = machine?.allowsFirstDraw ?: false

    /** The app is about to start its engine: watch it from here. */
    fun begin(a: MainActivity) {
        stop()
        val timeout = timeoutOf(a)
        machine = StartupMachine(timeout, SystemClock.uptimeMillis())
        activity = WeakReference(a)
        resumed = true
        Log.i(TAG, "start-up: watching the launch (${timeout} ms)")
        schedule(timeout)
    }

    /** The activity is going: nothing left to watch. */
    fun stop() {
        check?.let(main::removeCallbacks)
        check = null
        overlay = null
        details = ""
        activity = null
        machine = null
    }

    fun onStart() {
        resumed = true
        schedule(0)
    }

    fun onStop() {
        resumed = false
    }

    /** A stage was reached on the activity's thread. */
    fun reached(state: StartupMachine.State) {
        machine?.reach(state, SystemClock.uptimeMillis())
    }

    /** The engine drew its first frames (`Platform`'s `ready`, and libmdm.so's own report). */
    fun firstFrame() {
        val m = machine ?: return
        if (m.isReady) return
        val recovering = m.firstFrame(SystemClock.uptimeMillis())
        val a = activity?.get()
        if (recovering) {
            Log.i(TAG, "start-up: the engine drew its first frame after all: the error screen goes")
            dismiss()
            m.ready()
            a?.let { content(it)?.invalidate() }
        } else {
            Log.i(TAG, "start-up: first frame")
            dismiss()
        }
    }

    /** libmdm.so reached a stage (`MainActivity.startupStage`). */
    fun fromNativeStage(name: String) {
        main.post stage@{
            val state = StartupMachine.stateOf(name) ?: return@stage
            machine?.reach(state, SystemClock.uptimeMillis())
        }
    }

    /** libmdm.so drew its first frames (`MainActivity.startupReady`). */
    fun fromNativeReady() {
        main.post { firstFrame() }
    }

    /** libmdm.so stopped before its first frame (`MainActivity.startupFailed`). */
    fun fromNativeFailure(stage: String, why: String) {
        main.post failure@{
            val m = machine ?: return@failure
            // A name this build doesn't know (a newer libmdm.so's) says no more than the stage
            // this side reached: the screen names that one rather than "an unknown stage".
            fail(if (StartupMachine.stateOf(stage) != null) stage else m.stage, why)
        }
    }

    /** GameActivity couldn't load libmdm.so, or its own `onCreate` threw. */
    fun fromActivityFailure(t: Throwable) {
        main.post failure@{
            val a = activity?.get() ?: return@failure
            fail(
                StartupMachine.nameOf(StartupMachine.State.NATIVE_LIBRARY),
                a.getString(R.string.startup_library_failed, t.javaClass.simpleName, t.message ?: ""),
            )
        }
    }

    private fun schedule(delayMs: Long) {
        val m = machine ?: return
        val a = activity?.get() ?: return
        check?.let(main::removeCallbacks)
        val run = Runnable { checkNow() }
        check = run
        val wait = if (delayMs > 0) delayMs else m.remaining(SystemClock.uptimeMillis())
        main.postDelayed(run, wait.coerceAtLeast(250))
    }

    private fun checkNow() {
        val a = activity?.get()
        val m = machine
        if (a == null || m == null || m.isReady || m.hasFailed) return
        if (!resumed) {
            // In the background: frames stop for a while and that says nothing about the engine.
            // Looked at rarely (a wake-up a second is a battery cost for a screen nobody sees).
            val again = Runnable { checkNow() }
            check = again
            main.postDelayed(again, 5_000)
            return
        }
        val now = SystemClock.uptimeMillis()
        if (!m.timedOut(now)) {
            schedule(m.remaining(now))
            return
        }
        val seconds = (timeoutOf(a) / 1000).toInt()
        fail(
            m.stage,
            // The number as text: Latin digits in every language, as the rest of the app writes it.
            a.resources.getQuantityString(R.plurals.startup_timeout, seconds, seconds.toString(), stageLabel(a, m.stage)),
        )
    }

    private fun fail(stage: String, why: String) {
        val a = activity?.get() ?: return
        val m = machine ?: return
        if (m.isReady || m.hasFailed) return
        m.fail(why, SystemClock.uptimeMillis(), stage)
        Log.e(TAG, "start-up failed at $stage: $why")
        try {
            show(a, m)
        } catch (e: Throwable) {
            // The error screen is the last thing between the person and a blank window: if even
            // it can't be built, the log says why, and Back still closes the app.
            Log.e(TAG, "the start-up error screen couldn't be shown", e)
        }
    }

    private fun show(a: MainActivity, m: StartupMachine) {
        details = diagnostics(a, m)
        val view = overlay ?: run {
            val inflated = LayoutInflater.from(a).inflate(R.layout.startup_failed, null, false)
            ViewCompat.setAccessibilityHeading(inflated.findViewById(R.id.startup_title), true)
            ViewCompat.setOnApplyWindowInsetsListener(inflated) { v, insets ->
                val bars = insets.getInsets(
                    WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout(),
                )
                v.setPadding(0, bars.top, 0, bars.bottom)
                insets
            }
            inflated
        }
        overlay = view
        view.findViewById<TextView>(R.id.startup_title).text = a.getString(R.string.startup_failed_title)
        view.findViewById<TextView>(R.id.startup_body).text = a.getString(R.string.startup_failed_body)
        view.findViewById<TextView>(R.id.startup_stage).text =
            a.getString(R.string.startup_stage, stageLabel(a, m.stage))
        view.findViewById<TextView>(R.id.startup_details).text = details
        view.findViewById<Button>(R.id.startup_retry).setOnClickListener {
            Log.i(TAG, "start-up: the person asked to try again")
            Restart.now(a, null, force = true)
        }
        view.findViewById<Button>(R.id.startup_copy).setOnClickListener { copy(a) }
        view.findViewById<Button>(R.id.startup_share).setOnClickListener { share(a) }
        val content = content(a)
        if (content != null) {
            if (view.parent == null) {
                content.addView(view, ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT)
            }
            content.invalidate()
        } else {
            // GameActivity's own onCreate didn't finish: there is no content view to lay this
            // over, so it is the content.
            a.setContentView(view)
        }
        // The pre-draw listener that held the launch screen now sees a draw allowed and lets go.
        content(a)?.invalidate()
    }

    private fun dismiss() {
        val view = overlay ?: return
        overlay = null
        (view.parent as? ViewGroup)?.removeView(view)
    }

    private fun content(a: MainActivity): ViewGroup? =
        a.findViewById<View>(android.R.id.content) as? ViewGroup

    private fun copy(a: MainActivity) {
        try {
            val board = a.getSystemService(ClipboardManager::class.java)
            board.setPrimaryClip(ClipData.newPlainText("MDM", details))
            // Android 13 and later confirm a copy themselves: a second message would repeat it.
            if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) {
                Toast.makeText(a, R.string.startup_copied, Toast.LENGTH_SHORT).show()
            }
        } catch (e: Exception) {
            Log.w(TAG, "the details couldn't be copied", e)
        }
    }

    private fun share(a: MainActivity) {
        try {
            val dir = File(a.cacheDir, "diagnostics").apply { mkdirs() }
            // One file at a time: an earlier share's is no use any more, and the folder is only
            // ever this screen's (file_paths.xml shares it alone).
            dir.listFiles()?.forEach { if (it.isFile && it.name.startsWith("mdm-startup-")) it.delete() }
            val file = File(dir, "mdm-startup-${System.currentTimeMillis()}.txt")
            file.writeText(details)
            val uri = FileProvider.getUriForFile(a, "${a.packageName}.files", file)
            val send = Intent(Intent.ACTION_SEND).apply {
                type = "text/plain"
                putExtra(Intent.EXTRA_STREAM, uri)
                putExtra(Intent.EXTRA_SUBJECT, a.getString(R.string.startup_share_subject))
                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            }
            a.startActivity(Intent.createChooser(send, a.getString(R.string.startup_share)))
        } catch (e: Exception) {
            Log.w(TAG, "the details couldn't be shared", e)
            copy(a)
        }
    }

    /** The stage's name for people, in the phone's language. */
    private fun stageLabel(a: Context, stage: String): String {
        val id = when (stage) {
            "initializing" -> R.string.startup_stage_initializing
            "native-library" -> R.string.startup_stage_native_library
            "engine-starting" -> R.string.startup_stage_engine_starting
            "ui-initializing" -> R.string.startup_stage_ui_initializing
            "first-frame" -> R.string.startup_stage_first_frame
            "recovering" -> R.string.startup_stage_recovering
            "ready" -> R.string.startup_stage_ready
            else -> R.string.startup_stage_unknown
        }
        return a.getString(id)
    }

    /**
     * What the error screen shows and what Share and Copy hand over: enough to diagnose it, with
     * links, logins and tokens taken out ([LogRedaction]): a log can hold a signed link.
     */
    private fun diagnostics(a: MainActivity, m: StartupMachine): String = LogRedaction.redact(rawDiagnostics(a, m))

    private fun rawDiagnostics(a: MainActivity, m: StartupMachine): String {
        val time = SimpleDateFormat("yyyy-MM-dd HH:mm:ss", Locale.US).format(Date())
        val sb = StringBuilder()
        sb.append("Mister Download Manager ").append(BuildConfig.VERSION_NAME)
        if (BuildConfig.DEBUG) sb.append(" (debug)")
        sb.append('\n')
        sb.append("Android ").append(Build.VERSION.RELEASE).append(" (API ").append(Build.VERSION.SDK_INT).append(")\n")
        sb.append("Device: ").append(Build.MANUFACTURER).append(' ').append(Build.MODEL).append('\n')
        sb.append("ABI: ").append(Build.SUPPORTED_ABIS.joinToString(", ")).append('\n')
        sb.append("Locale: ").append(Locale.getDefault().toLanguageTag()).append('\n')
        sb.append("Time: ").append(time).append('\n')
        sb.append("Stage: ").append(m.stage).append('\n')
        sb.append("Reason: ").append(m.reason ?: "none").append('\n')
        sb.append("\n--- the app's log, last 200 lines ---\n")
        sb.append(logTail(a, 200))
        val crash = File(File(a.filesDir, "mdm"), "crash.log")
        if (crash.isFile) {
            sb.append("\n--- crash.log ---\n").append(tail(crash, 64 * 1024))
        }
        return sb.toString()
    }

    private fun logTail(a: MainActivity, lines: Int): String {
        val dir = File(File(a.filesDir, "mdm"), "logs")
        val text = buildString {
            // The rolled-over file first, so the end of the newest one is last.
            for (name in listOf("mdm.1.log", "mdm.log")) {
                val file = File(dir, name)
                if (file.isFile) append(tail(file, 96 * 1024))
            }
        }
        val all = text.lines()
        val tail = all.takeLast(lines).joinToString("\n")
        return tail.ifBlank { "(empty: the app stopped before it wrote its log)" }
    }

    /** The last [maxBytes] of [file], from a line boundary where one is in reach. */
    private fun tail(file: File, maxBytes: Int): String = try {
        RandomAccessFile(file, "r").use { f ->
            val length = f.length()
            val start = (length - maxBytes).coerceAtLeast(0)
            f.seek(start)
            val bytes = ByteArray((length - start).toInt())
            f.readFully(bytes)
            val text = String(bytes, Charsets.UTF_8)
            // A cut multi-byte character and a cut line: start at the next line.
            if (start > 0) text.substringAfter('\n', text) else text
        }
    } catch (e: Exception) {
        "(unreadable: ${e.javaClass.simpleName})"
    }

    /** The launch's deadline: the app's own, unless an engineer set one (`Settings.Global`). */
    private fun timeoutOf(a: Context): Long = try {
        Settings.Global.getLong(a.contentResolver, TIMEOUT_SETTING, StartupMachine.DEFAULT_TIMEOUT_MS)
            .coerceIn(3_000L, 300_000L)
    } catch (e: Exception) {
        StartupMachine.DEFAULT_TIMEOUT_MS
    }
}
