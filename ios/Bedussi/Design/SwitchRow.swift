import SwiftUI

/// A row with a switch at its end. The line above it runs the row's whole width; a `Row` with
/// its line inside the switch's label stops where the label does.
struct SwitchRow: View {
    @Binding var isOn: Bool
    let title: String
    var subtitle: String?
    var showsLine = true

    var body: some View {
        Toggle(isOn: $isOn) {
            Row(title: title, subtitle: subtitle, showsLine: false)
        }
        .tint(Theme.cool)
        .overlay(alignment: .top) {
            if showsLine {
                Hairline()
            }
        }
    }
}
