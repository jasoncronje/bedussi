package io.bedussi.alarms

import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.io.ObjectInputStream
import java.io.ObjectOutputStream
import java.time.Instant
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], manifest = Config.NONE)
class BedWeeklyTriggerTest {
  private fun ms(iso: String) = Instant.parse(iso).toEpochMilli()

  @Test fun gapAndSkippedWakeSurviveExpoPersistence() {
    val rule = BedWeeklyTrigger("alarms", "America/New_York", 1, 150, ms("2026-03-01T07:30:00Z"))
    val bytes = ByteArrayOutputStream()
    ObjectOutputStream(bytes).use { it.writeObject(rule) }
    val restored = ObjectInputStream(ByteArrayInputStream(bytes.toByteArray())).use {
      it.readObject() as BedWeeklyTrigger
    }
    val gap = restored.nextAfter(ms("2026-02-28T12:00:00Z"))
    assertEquals(ms("2026-03-08T07:30:00Z"), gap.time)
    assertEquals(ms("2026-03-15T06:30:00Z"), restored.nextAfter(gap.time).time)
    assertEquals(ms("2028-01-02T07:30:00Z"), restored.nextAfter(ms("2028-01-01T00:00:00Z")).time)
  }

  @Test fun foldRingsOnlyAtTheFirstInstant() {
    val rule = BedWeeklyTrigger("alarms", "America/New_York", 1, 90, 0)
    val first = rule.nextAfter(ms("2026-11-01T04:55:00Z"))
    assertEquals(ms("2026-11-01T05:30:00Z"), first.time)
    assertEquals(ms("2026-11-08T06:30:00Z"), rule.nextAfter(first.time).time)
  }
}
