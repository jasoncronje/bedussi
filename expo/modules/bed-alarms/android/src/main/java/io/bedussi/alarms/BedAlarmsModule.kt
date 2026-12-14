package io.bedussi.alarms

import android.icu.util.Calendar
import android.icu.util.GregorianCalendar
import android.icu.util.TimeZone
import android.os.Bundle
import android.os.ResultReceiver
import androidx.annotation.Keep
import expo.modules.core.arguments.ReadableArguments
import expo.modules.kotlin.Promise
import expo.modules.kotlin.exception.Exceptions
import expo.modules.kotlin.modules.Module
import expo.modules.kotlin.modules.ModuleDefinition
import expo.modules.notifications.notifications.ArgumentsNotificationContentBuilder
import expo.modules.notifications.notifications.interfaces.SchedulableNotificationTrigger
import expo.modules.notifications.notifications.model.NotificationRequest
import expo.modules.notifications.notifications.triggers.AlarmClockAwareTrigger
import expo.modules.notifications.notifications.triggers.ChannelAwareTrigger
import expo.modules.notifications.service.NotificationsService
import java.util.Date
import kotlinx.parcelize.Parcelize

// Expo persists this trigger and calls nextTriggerDate on delivery, reboot and
// package replacement. Keep its serialized name and fields stable across builds.
@Keep
@Parcelize
class BedWeeklyTrigger(
  override val channelId: String,
  val zoneId: String?,
  val weekday: Int,
  val minutes: Int,
  val skipThrough: Long
) : ChannelAwareTrigger(channelId), SchedulableNotificationTrigger, AlarmClockAwareTrigger {
  companion object {
    private const val serialVersionUID = 1L
  }

  override val alarmClock: Boolean get() = true

  override fun toBundle() = bundleWithChannelId(
    "type" to "weekly",
    "weekday" to weekday,
    "hour" to minutes / 60,
    "minute" to minutes % 60,
    "delivery" to delivery
  )

  override fun nextTriggerDate(): Date = nextAfter(System.currentTimeMillis())

  internal fun nextAfter(now: Long): Date {
    val zone = zoneId?.let { TimeZone.getTimeZone(it) } ?: TimeZone.getDefault()
    val calendar = GregorianCalendar(zone)
    calendar.repeatedWallTimeOption = Calendar.WALLTIME_FIRST
    calendar.skippedWallTimeOption = Calendar.WALLTIME_LAST
    val after = maxOf(now, skipThrough)
    calendar.timeInMillis = after
    val days = (weekday - calendar.get(Calendar.DAY_OF_WEEK) + 7) % 7
    val day = calendar.get(Calendar.JULIAN_DAY) + days

    // Set the original wall minute again each week. Adding a week to a
    // normalized 03:30 would permanently move a 02:30 spring-gap alarm.
    fun at(dayNumber: Int): Date {
      calendar.clear()
      calendar.set(Calendar.JULIAN_DAY, dayNumber)
      calendar.set(Calendar.MILLISECONDS_IN_DAY, minutes * 60_000)
      return calendar.time
    }
    val candidate = at(day)
    return if (candidate.time > after) candidate else at(day + 7)
  }
}

class BedAlarmsModule : Module() {
  override fun definition() = ModuleDefinition {
    Name("BedAlarms")

    AsyncFunction("scheduleWeekly") { id: String, payload: ReadableArguments, rule: ReadableArguments, promise: Promise ->
      val context = appContext.reactContext ?: throw Exceptions.ReactContextLost()
      val content = ArgumentsNotificationContentBuilder(context).setPayload(payload).build()
      val trigger = BedWeeklyTrigger(
        rule.getString("channelId"),
        rule.getString("zoneId"),
        rule.getInt("weekday"),
        rule.getInt("minutes"),
        rule.getDouble("skipThrough").toLong()
      )
      val request = NotificationRequest(id, content, trigger)
      NotificationsService.schedule(context, request, object : ResultReceiver(null) {
        override fun onReceiveResult(resultCode: Int, resultData: Bundle?) {
          if (resultCode == NotificationsService.SUCCESS_CODE) {
            promise.resolve(id)
          } else {
            promise.reject("ERR_BED_ALARM", "Android could not schedule the alarm.", null)
          }
        }
      })
    }
  }
}
