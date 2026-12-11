package com.misterdownloadmanager.android

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** The Scheduler's alarm as it is kept and set again after a restart (#2515). */
class AlarmsTest {
    private val now = 1_800_000_000L

    @Test
    fun `the app's times are read as they are given, anything else is none`() {
        assertEquals(Alarms.Plan(now, now + 60), Alarms.parseTimes("$now,${now + 60}"))
        assertEquals(Alarms.Plan(now, now + 60), Alarms.parseTimes(" $now , ${now + 60} "))
        assertNull(Alarms.parseTimes(null))
        assertNull(Alarms.parseTimes(""))
        assertNull(Alarms.parseTimes("$now"))
        assertNull(Alarms.parseTimes("$now,soon"))
        assertNull(Alarms.parseTimes("1,2,3"))
    }

    @Test
    fun `a start to come is set again as it was`() {
        assertEquals(Alarms.Plan(now + 3600, now + 3660), Alarms.rearmPlan(now + 3600, now + 3660, now))
    }

    @Test
    fun `an alarm whose time passed while its start is to come goes off in a moment`() {
        // The phone restarted in the minute between the alarm's time and the start.
        assertEquals(Alarms.Plan(now + 5, now + 30), Alarms.rearmPlan(now - 30, now + 30, now))
    }

    @Test
    fun `a start that passed while the phone was off is not made up for`() {
        // A minute from now, the app only works out the queues' next start (start 0).
        assertEquals(Alarms.Plan(now + 60, 0), Alarms.rearmPlan(now - 7200, now - 7140, now))
        assertEquals(Alarms.Plan(now + 60, 0), Alarms.rearmPlan(now - 10, 0, now))
    }

    @Test
    fun `no alarm kept, none set`() {
        assertNull(Alarms.rearmPlan(0, 0, now))
    }

    @Test
    fun `the due notice's queue starts from its start time, for a day`() {
        val q = "Main download queue"
        assertTrue(Alarms.dueAccepted(q, q, now - 600, now))
        assertTrue(Alarms.dueAccepted(q, q, now, now))
        // The phone's clock a little behind the alarm's.
        assertTrue(Alarms.dueAccepted(q, q, now + 120, now))
        assertTrue(Alarms.dueAccepted(q, q, now - 24 * 3600 + 1, now))
    }

    @Test
    fun `any other request to start a queue is refused`() {
        val q = "Main download queue"
        // Another queue, or none named.
        assertFalse(Alarms.dueAccepted("Synchronization queue", q, now - 600, now))
        assertFalse(Alarms.dueAccepted(null, q, now - 600, now))
        // No due notice posted.
        assertFalse(Alarms.dueAccepted(q, null, now - 600, now))
        // Before the start.
        assertFalse(Alarms.dueAccepted(q, q, now + 121, now))
        assertFalse(Alarms.dueAccepted(q, q, now + 3600, now))
        // A day or more after it.
        assertFalse(Alarms.dueAccepted(q, q, now - 24 * 3600, now))
        // No start kept (only the next start to work out).
        assertFalse(Alarms.dueAccepted(q, q, 0, now))
    }
}
