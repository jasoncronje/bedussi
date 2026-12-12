import SwiftUI

/// A sheet with one wheel for a day and a time, inside a range.
struct MomentSheet: View {
    let title: String
    let range: ClosedRange<Date>
    let done: (Date) -> Void

    @State private var date: Date
    @Environment(\.dismiss) private var dismiss

    init(title: String, date: Date, range: ClosedRange<Date>, done: @escaping (Date) -> Void) {
        self.title = title
        self.range = range
        self.done = done
        _date = State(initialValue: min(max(date, range.lowerBound), range.upperBound))
    }

    var body: some View {
        NavigationStack {
            DatePicker(title, selection: $date, in: range, displayedComponents: [.date, .hourAndMinute])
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
                            done(date)
                            dismiss()
                        }
                    }
                }
        }
        .presentationDetents([.height(340)])
    }
}
