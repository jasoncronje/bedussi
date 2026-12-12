import BedussiKit
import SwiftUI

/// The dot marks each selected evening or alarm day.
struct WeekdayRow: View {
    let weekdays: Set<Weekday>
    let select: (Weekday) -> Void

    var body: some View {
        HStack(spacing: 0) {
            ForEach(Weekday.ordered()) { day in
                let isOn = weekdays.contains(day)
                Button {
                    select(day)
                } label: {
                    VStack(spacing: 6) {
                        Text(Calendar.current.veryShortWeekdaySymbols[day.rawValue - 1])
                            .font(.body.weight(isOn ? .semibold : .regular))
                            .foregroundStyle(isOn ? Theme.ink : Theme.faint)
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

struct SchedulePicker: View {
    @Binding var date: Date
    @Binding var weekdays: Set<Weekday>

    var body: some View {
        VStack(spacing: 8) {
            DatePicker("Time", selection: $date, displayedComponents: .hourAndMinute)
                .datePickerStyle(.wheel)
                .labelsHidden()
            WeekdayRow(weekdays: weekdays) { day in
                if weekdays.contains(day) {
                    weekdays.remove(day)
                } else {
                    weekdays.insert(day)
                }
            }
        }
    }
}

struct ScheduleCard<Control: View>: View {
    let time: TimeOfDay
    let detail: String
    let isEnabled: Bool
    let hint: String
    let edit: () -> Void
    @ViewBuilder var control: Control

    var body: some View {
        Panel {
            HStack {
                Button(action: edit) {
                    VStack(alignment: .leading, spacing: 4) {
                        Text(time.text)
                            .font(.numeral(44))
                            .minimumScaleFactor(0.6)
                            .lineLimit(1)
                            .foregroundStyle(isEnabled ? Theme.ink : Theme.faint)
                        Text(detail)
                            .font(.subheadline)
                            .foregroundStyle(Theme.dim)
                            .multilineTextAlignment(.leading)
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .contentShape(.rect)
                }
                .buttonStyle(.plain)
                .accessibilityHint(hint)
                control
                    .labelsHidden()
                    .tint(Theme.cool)
            }
            .padding(.vertical, 12)
        }
        .padding(.bottom, 12)
    }
}
