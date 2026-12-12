import BedussiKit
import SwiftUI

/// Everything that ended on one day: a night, naps, or both. The Sleep
/// screen shows a day at a time, its total first.
struct SleepDay: Identifiable {
    /// The start of the day the sessions ended on.
    let day: Date
    /// Oldest first.
    let sessions: [NightSummary]

    var id: Date { day }

    /// The days with any sleep in them, oldest first.
    static func days(_ nights: [NightSummary], calendar: Calendar = .current) -> [SleepDay] {
        Dictionary(grouping: nights) { calendar.startOfDay(for: $0.bedOut) }
            .map { SleepDay(day: $0.key, sessions: $0.value.sorted { $0.bedIn < $1.bedIn }) }
            .sorted { $0.day < $1.day }
    }

    var minutes: Int {
        sessions.reduce(0) { $0 + $1.minutes }
    }

    /// One session's times, or what the day held: "Night and a nap".
    var detail: String {
        if sessions.count == 1, let only = sessions.first {
            return only.detail
        }
        let nights = sessions.count { !$0.isNap }
        let naps = sessions.count - nights
        let parts = [Self.count(nights, "night"), Self.count(naps, "nap")].compactMap(\.self)
        return parts.joined(separator: " and ").capitalizedFirst
    }

    /// The day as one stretch for its measurements: every session's samples,
    /// and the figures each one reported, weighted by its time in bed.
    var combined: NightSummary? {
        guard let first = sessions.first, let last = sessions.last else { return nil }
        if sessions.count == 1 { return first }
        var day = NightSummary(
            id: sessions.map(\.id).joined(separator: "+"),
            side: first.side,
            bedIn: first.bedIn,
            bedOut: sessions.map(\.bedOut).max() ?? last.bedOut,
            samples: sessions.flatMap(\.samples).sorted { $0.time < $1.time },
            source: sessions.allSatisfy(\.isImported) ? .eightSleep : nil
        )
        day.reportedHeartRate = weighted(\.averageHeartRate)
        day.reportedBreathingRate = weighted(\.averageBreathingRate)
        day.reportedHRV = weighted(\.averageHRV)
        return day
    }

    private func weighted(_ value: KeyPath<NightSummary, Double?>) -> Double? {
        let known = sessions.compactMap { night in night[keyPath: value].map { ($0, Double(max(night.minutes, 1))) } }
        let total = known.reduce(0) { $0 + $1.1 }
        guard total > 0 else { return nil }
        return known.reduce(0) { $0 + $1.0 * $1.1 } / total
    }

    private static func count(_ number: Int, _ noun: String) -> String? {
        switch number {
        case 0: nil
        case 1: "a \(noun)"
        default: "\(number) \(noun)s"
        }
    }

    /// Hours and minutes the way the Sleep screen writes them: 7:51.
    static func clock(_ minutes: Int) -> String {
        "\(minutes / 60):\(String(format: "%02d", minutes % 60))"
    }
}

extension NightSummary {
    var minutes: Int {
        Int(bedOut.timeIntervalSince(bedIn) / 60)
    }

    var kindName: String {
        (kind ?? .night).name
    }

    /// "10:32 PM to 6:23 AM", and where it came from when not this hub.
    var detail: String {
        "\(bedIn.formatted(.dateTime.hour().minute())) to \(bedOut.formatted(.dateTime.hour().minute()))\(isImported ? " · Eight Sleep" : "")"
    }
}

private extension String {
    var capitalizedFirst: String {
        prefix(1).uppercased() + dropFirst()
    }
}

/// The big figure at the top of a day or a session: what, how long, when.
struct SleepFigure: View {
    let caption: String
    let minutes: Int
    let detail: String

    var body: some View {
        Caps(caption)
            .padding(.top, 24)
        Text(SleepDay.clock(minutes))
            .font(.numeral(88, weight: .semibold))
            .tracking(-2)
            .contentTransition(.numericText())
            .animation(.snappy(duration: 0.25), value: minutes)
            .minimumScaleFactor(0.5)
            .lineLimit(1)
            .foregroundStyle(Theme.ink)
            .accessibilityLabel("\(minutes / 60) hours \(minutes % 60) minutes in bed")
        Text(detail)
            .font(.subheadline)
            .monospacedDigit()
            .foregroundStyle(Theme.dim)
    }
}

/// The day from the evening before: where each night and nap sat in it.
struct DayLine: View {
    let day: SleepDay

    /// From 6 PM the evening before, or earlier when a night began before
    /// then, for at least a day, in whole hours that split into four.
    private var window: (start: Date, hours: Int) {
        let calendar = Calendar.current
        let evening = calendar.date(byAdding: .hour, value: -6, to: day.day) ?? day.day
        let earliest = day.sessions.map(\.bedIn).min() ?? evening
        let start = min(evening, calendar.dateInterval(of: .hour, for: earliest)?.start ?? earliest)
        let latest = day.sessions.map(\.bedOut).max() ?? start
        let needed = Int(ceil(latest.timeIntervalSince(start) / 3600))
        return (start, max(24, Int(ceil(Double(needed) / 4)) * 4))
    }

    var body: some View {
        let (start, hours) = window
        let span = Double(hours) * 3600
        VStack(spacing: 6) {
            GeometryReader { proxy in
                let width = proxy.size.width
                ZStack(alignment: .leading) {
                    Capsule()
                        .fill(Theme.key)
                        .frame(height: 6)
                    ForEach(day.sessions) { session in
                        let from = max(session.bedIn.timeIntervalSince(start), 0) / span
                        let to = min(session.bedOut.timeIntervalSince(start), span) / span
                        RoundedRectangle(cornerRadius: 4)
                            .fill(session.isNap ? Theme.nap : Theme.ink)
                            .frame(width: max((to - from) * width, 4), height: 14)
                            .offset(x: from * width)
                    }
                }
                .frame(height: 14)
            }
            .frame(height: 14)
            HStack {
                ForEach(0 ..< 5) { index in
                    if index > 0 { Spacer(minLength: 0) }
                    Text(start.addingTimeInterval(span * Double(index) / 4), format: .dateTime.hour())
                }
            }
            .font(.caption2)
            .foregroundStyle(Theme.faint)
        }
        .padding(.horizontal, 6)
        .accessibilityHidden(true)
    }
}

/// What the bed measured over a night, a nap or a whole day, each opening its chart.
struct MetricRows: View {
    let night: NightSummary
    /// The sessions the charts cover.
    let ids: [String]

    var body: some View {
        // Movement only where it was measured: not on imported nights or older hubs.
        let shown = Metric.allCases.filter { $0 != .movement || night.averageMovement != nil }
        Panel {
            ForEach(shown) { metric in
                NavigationLink(value: Route.metric(metric, nightIDs: ids)) {
                    Row(title: metric.name, icon: metric.symbol, showsLine: metric != shown.first) {
                        RowValue(metric.average(night).map(metric.text))
                    }
                }
                .buttonStyle(.plain)
            }
        }
    }
}

/// One night or nap from a day with more than one: its time, what was
/// measured, and its editor.
struct SleepSessionView: View {
    let profile: Profile
    let nightID: String

    @Environment(BedStore.self) private var store
    @Environment(\.dismiss) private var dismiss

    private var night: NightSummary? {
        store.nights[profile.id]?.first { $0.id == nightID }
    }

    var body: some View {
        Screen(mood: .night) {
            if let night {
                SleepFigure(
                    caption: "\(night.kindName) · \(night.bedOut.formatted(.dateTime.weekday(.abbreviated).month(.abbreviated).day()))",
                    minutes: night.minutes,
                    detail: night.detail
                )
                .padding(.bottom, 28)
                MetricRows(night: night, ids: [night.id])
                SessionEditorSection(night: night)
            } else {
                Text("That session is no longer here")
                    .foregroundStyle(Theme.dim)
                    .padding(.top, 120)
            }
        }
        // Deleted from its own editor: back to the day.
        .onChange(of: night == nil) { _, gone in
            if gone { dismiss() }
        }
    }
}

/// The editor for the hub session behind a night or nap. Nights imported
/// from Eight Sleep have none.
struct SessionEditorSection: View {
    let night: NightSummary

    @Environment(BedStore.self) private var store

    var body: some View {
        if let id = night.sessionID, let session = store.sessions.first(where: { $0.id == id && !$0.deleted }) {
            SectionLabel("This \(session.kind.name.lowercased())")
            SessionEditor(session: session)
        }
    }
}
