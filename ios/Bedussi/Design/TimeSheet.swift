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
        NavigationStack {
            DatePicker(title, selection: $date, displayedComponents: .hourAndMinute)
                .datePickerStyle(.wheel)
                .labelsHidden()
                .navigationTitle(title)
                .navigationBarTitleDisplayMode(.inline)
                .toolbar {
                    ToolbarItem(placement: .cancellationAction) {
                        Button("Cancel", role: .cancel) {
                            dismiss()
                        }
                    }
                    ToolbarItem(placement: .confirmationAction) {
                        Button("Done") {
                            done(TimeOfDay(date: date))
                            dismiss()
                        }
                    }
                }
        }
        .presentationDetents([.height(340)])
    }
}
