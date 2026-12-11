import Foundation

/// Made-up nights for the simulated hub. The same side and date always give the same night.
enum SimulatedNights {
    static func make(side: Side, endingOn day: Date, count: Int = 14, calendar: Calendar) -> [NightSummary] {
        let today = calendar.startOfDay(for: day)
        return (0..<count).compactMap { back in
            calendar.date(byAdding: .day, value: -back, to: today).map { night(side: side, wakeDay: $0, calendar: calendar) }
        }
    }

    private static func night(side: Side, wakeDay: Date, calendar: Calendar) -> NightSummary {
        let dayNumber = calendar.ordinality(of: .day, in: .era, for: wakeDay) ?? 0
        var random = SplitMix64(seed: UInt64(dayNumber) &* 2 &+ (side == .left ? 0 : 1))

        let bedIn = wakeDay.addingTimeInterval(-Double.random(in: 60...150, using: &random) * 60)
        let bedOut = wakeDay.addingTimeInterval(Double.random(in: 345...450, using: &random) * 60)
        let restingRate = Double.random(in: 52...62, using: &random) + (side == .left ? 0 : 4)
        let breathing = Double.random(in: 12.5...15.5, using: &random)
        let hrv = Double.random(in: 35...65, using: &random)

        let samples = samples(from: bedIn, to: bedOut, restingRate: restingRate, breathing: breathing, hrv: hrv, using: &random)

        let stamp = wakeDay.formatted(.iso8601.year().month().day())
        return NightSummary(id: "\(stamp)-\(side.rawValue)", side: side, bedIn: bedIn, bedOut: bedOut, samples: samples)
    }

    /// A point every 5 minutes from `bedIn` to `bedOut`.
    static func samples(from bedIn: Date, to bedOut: Date, restingRate: Double, breathing: Double, hrv: Double, using random: inout SplitMix64) -> [VitalSample] {
        let length = bedOut.timeIntervalSince(bedIn)
        return stride(from: 0.0, through: length, by: 300).map { offset in
            // Heart rate settles through the first half of the night and climbs before waking.
            let progress = offset / length
            let dip = sin(progress * .pi)
            // Restless while falling asleep and before getting up; a turn now and then between.
            let settling = progress < 0.06 ? 0.35 * (1 - progress / 0.06) : progress > 0.96 ? 0.3 * (progress - 0.96) / 0.04 : 0
            let turning = Double.random(in: 0...1, using: &random) < 0.1 ? Double.random(in: 0.03...0.15, using: &random) : 0
            return VitalSample(
                time: bedIn.addingTimeInterval(offset),
                heartRate: restingRate + 9 * (1 - dip) + .random(in: -2...2, using: &random),
                breathingRate: breathing - 1.2 * dip + .random(in: -0.5...0.5, using: &random),
                hrv: hrv + 14 * dip + .random(in: -6...6, using: &random),
                bedTemperature: 29.5 + 2.5 * min(progress * 6, 1) + .random(in: -0.2...0.2, using: &random),
                movement: ((settling + turning) * 100).rounded() / 100
            )
        }
    }
}
