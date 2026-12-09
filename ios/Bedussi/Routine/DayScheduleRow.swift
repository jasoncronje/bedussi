import BedussiKit
import SwiftUI

struct DayScheduleRow: View {
    let day: Weekday
    let schedule: DaySchedule

    @AppStorage(SettingsKey.temperatureUnit) private var unit = TemperatureUnit.localeDefault

    var body: some View {
        LabeledContent(day.name()) {
            if schedule.isEnabled {
                Text("\(schedule.bedtime.formatted) – \(schedule.wake.formatted)")
            } else {
                Text("Off")
            }
        }
        .accessibilityElement(children: .combine)
    }
}
