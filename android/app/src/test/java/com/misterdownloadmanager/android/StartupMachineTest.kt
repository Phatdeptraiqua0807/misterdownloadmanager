package com.misterdownloadmanager.android

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * The launch's state machine, on the JVM: every path a phone can take between the launcher's tap
 * and the first frame, including the ones that used to leave the launch screen up for good.
 */
class StartupMachineTest {
    private fun machine(timeoutMs: Long = 1_000, beganAt: Long = 500) =
        StartupMachine(timeoutMs = timeoutMs, beganAt = beganAt)

    @Test
    fun `a launch begins before its first draw is allowed`() {
        val m = machine()
        assertEquals(StartupMachine.State.INITIALIZING, m.state)
        assertFalse(m.isReady)
        assertFalse(m.hasFailed)
        assertFalse("the launch screen holds the draw", m.allowsFirstDraw)
        assertNull(m.reason)
    }

    @Test
    fun `stages move forward only`() {
        val m = machine()
        m.reach(StartupMachine.State.NATIVE_LIBRARY, 600)
        assertEquals(StartupMachine.State.NATIVE_LIBRARY, m.state)
        assertEquals("native-library", m.stage)
        m.reach(StartupMachine.State.ENGINE_STARTING, 700)
        m.reach(StartupMachine.State.NATIVE_LIBRARY, 800)
        assertEquals("a late earlier stage changes nothing", StartupMachine.State.ENGINE_STARTING, m.state)
        m.reach(StartupMachine.State.UI_INITIALIZING, 900)
        assertEquals("ui-initializing", m.stage)
        assertFalse(m.allowsFirstDraw)
    }

    @Test
    fun `the first frame allows the draw`() {
        val m = machine()
        m.reach(StartupMachine.State.ENGINE_STARTING, 600)
        assertFalse(m.firstFrame(900))
        assertTrue(m.isReady)
        assertEquals(StartupMachine.State.READY, m.state)
        assertTrue(m.allowsFirstDraw)
        assertEquals(900L, m.readyAt)
        assertFalse("a second first frame is nothing", m.firstFrame(1_000))
    }

    @Test
    fun `stages after the first frame are ignored`() {
        val m = machine()
        m.firstFrame(900)
        m.reach(StartupMachine.State.ENGINE_STARTING, 1_000)
        assertEquals(StartupMachine.State.READY, m.state)
        assertEquals("ready", m.stage)
    }

    @Test
    fun `the deadline passes only while nothing has happened`() {
        val m = machine(timeoutMs = 1_000, beganAt = 500)
        assertFalse(m.timedOut(1_499))
        assertEquals(1, m.remaining(1_499))
        assertTrue(m.timedOut(1_500))
        assertEquals(0, m.remaining(2_000))

        val ready = machine()
        ready.firstFrame(600)
        assertFalse("a ready app has no deadline", ready.timedOut(99_999))

        val failed = machine()
        failed.fail("no engine", 600)
        assertFalse("a failure has already said so", failed.timedOut(99_999))
    }

    @Test
    fun `a failure shows its stage and reason, and lets the error screen draw`() {
        val m = machine()
        m.reach(StartupMachine.State.UI_INITIALIZING, 600)
        m.fail("the engine stopped", 700)
        assertTrue(m.hasFailed)
        assertEquals(StartupMachine.State.FAILED, m.state)
        assertEquals("ui-initializing", m.stage)
        assertEquals("the engine stopped", m.reason)
        assertEquals(700L, m.failedAt)
        assertTrue("the error screen must draw", m.allowsFirstDraw)
        assertFalse(m.isReady)
    }

    @Test
    fun `a failure after the first frame changes nothing`() {
        val m = machine()
        m.firstFrame(600)
        m.fail("too late", 700)
        assertTrue(m.isReady)
        assertFalse(m.hasFailed)
        assertNull(m.reason)
    }

    @Test
    fun `a late first frame recovers, then the app is ready`() {
        val m = machine()
        m.fail("slow engine", 700)
        assertTrue("the engine drew after all", m.firstFrame(2_000))
        assertEquals(StartupMachine.State.RECOVERING, m.state)
        assertTrue(m.hasFailed)
        assertTrue("the error screen may be taken away", m.allowsFirstDraw)
        m.ready()
        assertTrue(m.isReady)
        assertEquals(StartupMachine.State.READY, m.state)
        assertFalse(m.hasFailed)
    }

    @Test
    fun `stages after a failure are ignored`() {
        val m = machine()
        m.fail("no engine", 700)
        m.reach(StartupMachine.State.UI_INITIALIZING, 800)
        assertEquals(StartupMachine.State.FAILED, m.state)
        assertEquals("no engine", m.reason)
    }

    @Test
    fun `every state has a report name that comes back`() {
        for (state in StartupMachine.State.entries) {
            val name = StartupMachine.nameOf(state)
            assertEquals("$name names $state", state, StartupMachine.stateOf(name))
        }
        assertNull(StartupMachine.stateOf("no-such-stage"))
    }
}
