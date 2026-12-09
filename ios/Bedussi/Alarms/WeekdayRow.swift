import BedussiKit
import SwiftUI

/// Seven letters. The days the alarm rings on are white and underlined.
struct WeekdayRow: View {
    @Binding var weekdays: Set<Weekday>

    var body: some View {
        HStack(spacing: 0) {
            ForEach(Weekday.ordered()) { day in
                let isOn = weekdays.contains(day)
                Button {
                    if isOn { weekdays.remove(day) } else { weekdays.insert(day) }
                } label: {
                    Text(Calendar.current.veryShortWeekdaySymbols[day.rawValue - 1])
                        .font(.subheadline.weight(.semibold))
                        .foregroundStyle(isOn ? Theme.background : Theme.faint)
                        .frame(width: 38, height: 38)
                        .background(isOn ? Theme.alarm : Color.white.opacity(0.06), in: .rect(cornerRadius: Theme.corner))
                        .frame(maxWidth: .infinity, minHeight: 44)
                        .animation(.bouncy(duration: 0.25), value: isOn)
                        .contentShape(.rect)
                }
                .buttonStyle(.plain)
                .accessibilityLabel(day.name())
                .accessibilityAddTraits(isOn ? .isSelected : [])
            }
        }
    }
}
