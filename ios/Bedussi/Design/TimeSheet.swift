import BedussiKit
import SwiftUI

/// A sheet with one time wheel.
struct TimeSheet: View {
    let title: String
    let done: (TimeOfDay) -> Void

    @State private var date: Date
    @Environment(\.dismiss) private var dismiss

    init(title: String, time: TimeOfDay, done: @escaping (TimeOfDay) -> Void) {
        self.title = title
        self.done = done
        _date = State(initialValue: time.date(on: .now))
    }

    var body: some View {
        VStack(spacing: 0) {
            ScreenHeader(title: title, leading: "Cancel", trailing: "Done") {
                done(TimeOfDay(date: date))
                dismiss()
            }
            DatePicker(title, selection: $date, displayedComponents: .hourAndMinute)
                .datePickerStyle(.wheel)
                .labelsHidden()
            Spacer(minLength: 0)
        }
        .padding(.horizontal, 16)
        .padding(.top, 8)
        .background(Theme.background)
        .presentationDetents([.height(320)])
    }
}
