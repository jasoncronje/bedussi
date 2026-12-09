import SwiftUI

/// The system slider, sending its value once the finger lifts.
struct CommitSlider: View {
    let label: String
    let value: Double
    let range: ClosedRange<Double>
    let commit: (Double) -> Void

    @State private var local: Double?

    var body: some View {
        Slider(value: Binding(get: { local ?? value }, set: { local = $0 }), in: range, step: 1) {
            Text(label)
        } onEditingChanged: { isEditing in
            if !isEditing, let local {
                commit(local)
            }
        }
        .tint(Theme.ink)
        .onChange(of: value) {
            local = nil
        }
    }
}
