import BedussiKit
import Charts
import SwiftUI

/// The night's temperature as steps from bedtime to morning.
struct NightLevelChart: View {
    let schedule: DaySchedule

    @AppStorage(SettingsKey.temperatureUnit) private var unit = TemperatureUnit.localeDefault

    private struct Point: Identifiable {
        let time: Date
        let degrees: Double
        var id: Date { time }
    }

    private var points: [Point] {
        let start = schedule.bedtime.date(on: .now)
        var points = [Point(time: start, degrees: unit.degrees(level: schedule.bedtimeLevel))]
        for phase in schedule.orderedPhases {
            let offset = Double(phase.start.minutes(after: schedule.bedtime)) * 60
            points.append(Point(time: start.addingTimeInterval(offset), degrees: unit.degrees(level: phase.level)))
        }
        if let last = points.last {
            points.append(Point(time: start.addingTimeInterval(Double(schedule.durationMinutes) * 60), degrees: last.degrees))
        }
        return points
    }

    var body: some View {
        Chart(points) { point in
            LineMark(x: .value("Time", point.time), y: .value("Temperature", point.degrees))
                .interpolationMethod(.stepEnd)
            AreaMark(x: .value("Time", point.time), y: .value("Temperature", point.degrees))
                .interpolationMethod(.stepEnd)
                .opacity(0.15)
        }
        .chartYScale(domain: .automatic(includesZero: false))
        .chartXAxis {
            AxisMarks(values: .stride(by: .hour, count: 3)) {
                AxisGridLine()
                AxisValueLabel(format: .dateTime.hour())
            }
        }
        .accessibilityLabel("Temperature through the night")
    }
}
