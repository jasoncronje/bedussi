import BedussiKit
import SwiftUI

/// One gesture: what it does, and how much for those that take an amount.
struct TapRow: View {
    let gesture: BedGesture
    @Binding var action: TapAction?
    let unit: TemperatureUnit
    let showsLine: Bool

    var body: some View {
        VStack(spacing: 0) {
            Dropdown(
                title: gesture.name,
                selection: Binding(get: { Kind(action) }, set: { action = $0.action(from: action) }),
                options: Kind.allCases.map { ($0, $0.name) },
                showsLine: showsLine
            )
            switch action {
            case .warmer(let steps), .cooler(let steps):
                Dropdown(
                    title: "By",
                    selection: Binding(get: { steps }, set: { action = Kind(action).action(steps: $0) }),
                    options: Set([1, 2, 3, 4, 5, steps]).sorted().map { ($0, amount(steps: $0, warmer: Kind(action) == .warmer)) }
                )
                .padding(.leading, 16)
            case .snoozeAlarm(let minutes):
                Dropdown(
                    title: "For",
                    selection: Binding(get: { minutes }, set: { action = .snoozeAlarm(minutes: $0) }),
                    options: Set([5, 9, 10, 15, 20, minutes]).sorted().map { ($0, "\($0) min") }
                )
                .padding(.leading, 16)
            case .stopAlarm, nil:
                EmptyView()
            }
        }
        .animation(.snappy(duration: 0.25), value: Kind(action))
    }

    /// A step is ten levels: one point, or about that in degrees. A level is
    /// worth more degrees warm than cool, so the two directions differ.
    private func amount(steps: Int, warmer: Bool) -> String {
        let levels = steps * TapAction.levelsPerStep * (warmer ? 1 : -1)
        switch unit {
        case .scale:
            return steps == 1 ? "1 point" : "\(steps) points"
        case .celsius:
            let degrees = abs(Temperature.celsius(level: levels) - Temperature.celsius(level: 0))
            return "\(degrees.formatted(.number.precision(.fractionLength(1)))) °C"
        case .fahrenheit:
            let degrees = abs(Temperature.fahrenheit(level: levels) - Temperature.fahrenheit(level: 0))
            return "\(degrees.formatted(.number.precision(.fractionLength(0)))) °F"
        }
    }
}

/// The choice in the first dropdown, apart from its amount.
private enum Kind: CaseIterable, Hashable {
    case nothing, warmer, cooler, stopAlarm, snooze

    init(_ action: TapAction?) {
        switch action {
        case nil: self = .nothing
        case .warmer: self = .warmer
        case .cooler: self = .cooler
        case .stopAlarm: self = .stopAlarm
        case .snoozeAlarm: self = .snooze
        }
    }

    var name: String {
        switch self {
        case .nothing: "Nothing"
        case .warmer: "Warmer"
        case .cooler: "Cooler"
        case .stopAlarm: "Stop alarm"
        case .snooze: "Snooze alarm"
        }
    }

    /// This kind, keeping the old action's amount where it has one.
    func action(from old: TapAction?) -> TapAction? {
        if Kind(old) == self { return old }
        return switch old {
        case .warmer(let steps), .cooler(let steps): action(steps: steps)
        default: action(steps: 1)
        }
    }

    func action(steps: Int) -> TapAction? {
        switch self {
        case .nothing: nil
        case .warmer: TapAction.warmer(steps: steps)
        case .cooler: .cooler(steps: steps)
        case .stopAlarm: .stopAlarm
        case .snooze: TapAction.snoozeAlarm(minutes: HubCommand.snoozeMinutes)
        }
    }
}

extension BedGesture {
    var name: String {
        switch self {
        case .double: "Double tap"
        case .triple: "Triple tap"
        case .quad: "Quad tap"
        }
    }
}
