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
                        .foregroundStyle(isOn ? Theme.ink : Theme.faint)
                        .frame(maxWidth: .infinity, minHeight: 44)
                        .overlay(alignment: .bottom) {
                            Rectangle()
                                .fill(isOn ? Theme.ink : .clear)
                                .frame(width: 14, height: 2)
                                .padding(.bottom, 6)
                        }
                        .contentShape(.rect)
                }
                .buttonStyle(.plain)
                .accessibilityLabel(day.name())
                .accessibilityAddTraits(isOn ? .isSelected : [])
            }
        }
    }
}
