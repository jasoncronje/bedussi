import BedussiKit
import SwiftUI

/// Seven letters. The days the alarm rings on are white with a dot under them.
struct WeekdayRow: View {
    @Binding var weekdays: Set<Weekday>
    /// Days something else has: shown dimmed, and still pickable.
    var taken: Set<Weekday> = []

    var body: some View {
        HStack(spacing: 0) {
            ForEach(Weekday.ordered()) { day in
                let isOn = weekdays.contains(day)
                Button {
                    if isOn { weekdays.remove(day) } else { weekdays.insert(day) }
                } label: {
                    VStack(spacing: 6) {
                        Text(Calendar.current.veryShortWeekdaySymbols[day.rawValue - 1])
                            .font(.body.weight(isOn ? .semibold : .regular))
                            .foregroundStyle(isOn ? Theme.ink : Theme.faint)
                            .opacity(!isOn && taken.contains(day) ? 0.4 : 1)
                        Circle()
                            .fill(isOn ? Theme.ink : .clear)
                            .frame(width: 4, height: 4)
                    }
                    .frame(maxWidth: .infinity, minHeight: 44)
                    .contentShape(.rect)
                }
                .buttonStyle(.plain)
                .accessibilityLabel(day.name())
                .accessibilityAddTraits(isOn ? .isSelected : [])
            }
        }
        .sensoryFeedback(.selection, trigger: weekdays)
    }
}
