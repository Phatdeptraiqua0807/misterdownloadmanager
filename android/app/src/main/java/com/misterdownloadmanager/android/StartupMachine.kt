package com.misterdownloadmanager.android

/**
 * Where a launch is between the launcher's tap and the app's first frame, and what may be shown
 * while it gets there.
 *
 * The launch screen (the theme's window background, or Android 12's splash screen) is held until
 * libmdm.so has drawn its first frames (`MainActivity.keepLaunchScreen`). Held with no deadline
 * when the engine never draws, it is a plain window in the page's colour — a dark blue in the dark
 * theme, which is what "the app opens on a blue screen" was: nothing was wrong with the colour,
 * the wait had no end. This machine gives the wait a deadline, a stage to name where it stopped,
 * and a failure state the activity can show instead of an empty window.
 *
 * Pure Kotlin, no Android: `StartupMachineTest` drives every path on the JVM.
 */
class StartupMachine(
    /** How long a launch may take before [`timedOut`] says so, in milliseconds. */
    private val timeoutMs: Long = DEFAULT_TIMEOUT_MS,
    /** When the launch began, on the same clock as the `at`/`now` arguments (uptime). */
    private val beganAt: Long = 0L,
) {
    enum class State {
        INITIALIZING,
        NATIVE_LIBRARY,
        ENGINE_STARTING,
        UI_INITIALIZING,
        FIRST_FRAME,
        READY,
        RECOVERING,
        FAILED,
    }

    var state: State = State.INITIALIZING
        private set

    /** The last stage reached, by its report name, for the error screen and the log. */
    var stage: String = nameOf(State.INITIALIZING)
        private set

    /** Why the engine stopped, when it did. */
    var reason: String? = null
        private set

    var failedAt: Long? = null
        private set

    var readyAt: Long? = null
        private set

    val isReady: Boolean get() = state == State.READY

    /** The app has shown, or is showing, an error instead of its interface. */
    val hasFailed: Boolean get() = state == State.FAILED || state == State.RECOVERING

    /**
     * The launch screen may stop blocking the draw: the app is ready, or there is an error to
     * show in its place. Blocking it in the failure state would hide the error screen too.
     */
    val allowsFirstDraw: Boolean get() = isReady || hasFailed

    /**
     * A stage was reached. Reports that arrive after the first frame or after a failure change
     * nothing (the engine's start-up and the activity's run on two threads, and a late "starting"
     * must not take the app back from "ready" or from its error).
     */
    fun reach(to: State, at: Long = 0L) {
        if (isReady || hasFailed) return
        if (to == State.READY) {
            firstFrame(at)
            return
        }
        if (to == State.FAILED || to == State.RECOVERING) return
        if (to.ordinal <= state.ordinal) return
        state = to
        stage = nameOf(to)
    }

    /**
     * The engine drew its first frames. After a failure this is the recovery: the machine says
     * so ([State.RECOVERING]) so the activity can take its error screen away, then [`ready`].
     *
     * @return true when a failure had been shown and the app is now recovering.
     */
    fun firstFrame(at: Long = 0L): Boolean {
        if (isReady) return false
        readyAt = at
        stage = nameOf(State.FIRST_FRAME)
        return if (hasFailed) {
            state = State.RECOVERING
            true
        } else {
            state = State.READY
            stage = nameOf(State.READY)
            false
        }
    }

    /** The first frames were drawn and, if an error screen was up, it is gone: the app is ready. */
    fun ready() {
        state = State.READY
        stage = nameOf(State.READY)
    }

    /** The engine stopped before its first frame: [why] is shown, with the stage it stopped at. */
    fun fail(why: String, at: Long = 0L, stage: String = this.stage) {
        if (isReady) return
        this.stage = stage
        reason = why
        failedAt = at
        state = State.FAILED
    }

    /** The deadline passed with no frame and no failure. */
    fun timedOut(now: Long): Boolean = !isReady && !hasFailed && now - beganAt >= timeoutMs

    /** The milliseconds left before [`timedOut`], at least 0. */
    fun remaining(now: Long): Long = (beganAt + timeoutMs - now).coerceAtLeast(0L)

    companion object {
        /**
         * How long a launch may take before the error screen says so. Generous: a cold start on a
         * slow phone unpacks the app's helpers on another thread while the window comes up, and a
         * first frame must never be called late on a machine that is merely slow. An engineer can
         * shorten or lengthen it without a build (`adb shell settings put global
         * mdm_startup_timeout_ms 60000`).
         */
        const val DEFAULT_TIMEOUT_MS = 20_000L

        /** The name a stage is reported by, and logged with. */
        fun nameOf(state: State): String = when (state) {
            State.INITIALIZING -> "initializing"
            State.NATIVE_LIBRARY -> "native-library"
            State.ENGINE_STARTING -> "engine-starting"
            State.UI_INITIALIZING -> "ui-initializing"
            State.FIRST_FRAME -> "first-frame"
            State.READY -> "ready"
            State.RECOVERING -> "recovering"
            State.FAILED -> "failed"
        }

        /** The stage a report name stands for, or null for a name this build doesn't know. */
        fun stateOf(name: String): State? = State.entries.firstOrNull { nameOf(it) == name }
    }
}
