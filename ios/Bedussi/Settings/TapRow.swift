import BedussiKit
import SwiftUI

/// One gesture: what it does, and for how long for a snooze. A temperature
/// tap moves one point; a larger step set elsewhere is kept until changed.
struct TapRow: View {
    let gesture: BedGesture
    @Binding var action: TapAction?
    let kinds: TapKinds
    let showsLine: Bool

    var body: some View {
        VStack(spacing: 0) {
            Dropdown(
                title: gesture.name,
                selection: Binding(get: { Kind(action) }, set: { action = $0.action(from: action) }),
                options: kinds.offered(current: Kind(action)).map { ($0, $0.name) },
                showsLine: showsLine
            )
            switch action {
            case .snoozeAlarm(let minutes):
                Dropdown(
                    title: "For",
                    selection: Binding(get: { minutes }, set: { action = .snoozeAlarm(minutes: $0) }),
                    options: Set([5, 9, 10, 15, 20, minutes]).sorted().map { ($0, "\($0) min") }
                )
                .padding(.leading, 16)
            case .warmer, .cooler, .stopAlarm, nil:
                EmptyView()
            }
        }
        .animation(.snappy(duration: 0.25), value: Kind(action))
    }
}

/// Which actions a row offers.
enum TapKinds {
    /// The usual gestures: temperature. A stop or snooze set before (or
    /// through the API) stays offered while it is set.
    case usual
    /// While an alarm rings: stop or snooze.
    case ringing

    fileprivate func offered(current: Kind) -> [Kind] {
        switch self {
        case .usual:
            let usual: [Kind] = [.nothing, .warmer, .cooler]
            return usual.contains(current) ? usual : usual + [current]
        case .ringing:
            return [.nothing, .snooze, .stopAlarm]
        }
    }
}

/// The choice in the first dropdown, apart from its amount.
fileprivate enum Kind: CaseIterable, Hashable {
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

    /// This kind; the old action when it is the same kind.
    func action(from old: TapAction?) -> TapAction? {
        Kind(old) == self ? old : action
    }

    private var action: TapAction? {
        switch self {
        case .nothing: nil
        case .warmer: TapAction.warmer(steps: 1)
        case .cooler: .cooler(steps: 1)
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
