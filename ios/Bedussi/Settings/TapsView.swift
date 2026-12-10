import BedussiKit
import SwiftUI

/// What a double, triple or quad tap on the bed does, per side
/// (`docs/API.md`, Tap gestures). Each change goes to the hub at once.
struct TapsView: View {
    let snapshot: HubSnapshot

    @Environment(BedStore.self) private var store
    @AppStorage(SettingsKey.temperatureUnit) private var unit = TemperatureUnit.scale
    /// The hub's settings, changed here at once so a choice doesn't flick
    /// back while the hub's next state is on its way.
    @State private var taps = TapSettings()

    var body: some View {
        Screen(title: "Tap gestures") {
            ForEach(Side.allCases) { side in
                SectionLabel(label(side))
                Panel {
                    ForEach(BedGesture.allCases) { gesture in
                        TapRow(
                            gesture: gesture,
                            action: Binding(
                                get: { taps[side][gesture] },
                                set: { action in
                                    taps[side][gesture] = action
                                    store.send(.setTapAction(side, gesture, action))
                                }
                            ),
                            unit: unit,
                            showsLine: gesture != .double
                        )
                    }
                }
            }
            if store.isReadOnly {
                Text("Eight Sleep handles taps while it runs the bed.")
                    .font(.footnote)
                    .foregroundStyle(Theme.dim)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.top, 12)
            }
        }
        .disabled(store.isOffline)
        .onChange(of: snapshot.taps, initial: true) { _, new in
            if let new { taps = new }
        }
    }

    /// "Left · Alex": the side, and who sleeps there.
    private func label(_ side: Side) -> String {
        let names = snapshot.profiles
            .filter { !$0.isPaused && $0.zone.sides.contains(side) }
            .map(\.name)
        return ([side == .left ? "Left" : "Right"] + names).joined(separator: " · ")
    }
}

/// One gesture: what it does, and how much for those that take an amount.
private struct TapRow: View {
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
                    options: Set([1, 2, 3, 4, 5, steps]).sorted().map { ($0, amount(steps: $0)) }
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

    /// A step is ten levels: one point, or about that in degrees.
    private func amount(steps: Int) -> String {
        let levels = steps * TapAction.levelsPerStep
        switch unit {
        case .scale:
            return steps == 1 ? "1 point" : "\(steps) points"
        case .celsius, .fahrenheit:
            let degrees = unit.value(level: levels) - unit.value(level: 0)
            let text = degrees.formatted(.number.precision(.fractionLength(unit == .celsius ? 1 : 0)))
            return "\(text) \(unit == .celsius ? "°C" : "°F")"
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
