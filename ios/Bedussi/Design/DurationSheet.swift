import SwiftUI

/// A sheet with two wheels, hours and minutes, for a length of time kept
/// inside a range of minutes.
struct DurationSheet: View {
    let title: String
    let range: ClosedRange<Int>
    let done: (Int) -> Void

    @State private var hours: Int
    @State private var minutes: Int
    @Environment(\.dismiss) private var dismiss

    init(title: String, minutes: Int, range: ClosedRange<Int>, done: @escaping (Int) -> Void) {
        self.title = title
        self.range = range
        self.done = done
        let start = min(max(minutes, range.lowerBound), range.upperBound)
        _hours = State(initialValue: start / 60)
        _minutes = State(initialValue: start % 60)
    }

    private var total: Int {
        min(max(hours * 60 + minutes, range.lowerBound), range.upperBound)
    }

    var body: some View {
        NavigationStack {
            HStack(spacing: 0) {
                Picker("Hours", selection: $hours) {
                    ForEach(0...range.upperBound / 60, id: \.self) { value in
                        Text("\(value) h").tag(value)
                    }
                }
                Picker("Minutes", selection: $minutes) {
                    ForEach(0..<60, id: \.self) { value in
                        Text("\(value) min").tag(value)
                    }
                }
            }
            .pickerStyle(.wheel)
            .monospacedDigit()
            .padding(.horizontal, 24)
            // The wheels can't leave the range: a pick outside it settles on the nearest end.
            .onChange(of: hours * 60 + minutes) {
                guard hours * 60 + minutes != total else { return }
                let kept = total
                withAnimation {
                    hours = kept / 60
                    minutes = kept % 60
                }
            }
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
                        done(total)
                        dismiss()
                    }
                }
            }
        }
        .presentationDetents([.height(340)])
    }
}
