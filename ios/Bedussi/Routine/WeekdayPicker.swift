import BedussiKit
import SwiftUI

/// Seven round toggles, one per day.
struct WeekdayPicker: View {
    @Binding var selection: Set<Weekday>

    var body: some View {
        HStack {
            ForEach(Weekday.ordered()) { day in
                let isSelected = selection.contains(day)
                Button {
                    selection.formSymmetricDifference([day])
                } label: {
                    Text(day.shortName().prefix(1))
                        .font(.subheadline.weight(.semibold))
                        .frame(maxWidth: .infinity, minHeight: 36)
                        .foregroundStyle(isSelected ? Color.white : Color.primary)
                        .background(isSelected ? AnyShapeStyle(.tint) : AnyShapeStyle(.quaternary), in: .circle)
                }
                .buttonStyle(.plain)
                .accessibilityLabel(day.name())
                .accessibilityAddTraits(isSelected ? .isSelected : [])
            }
        }
    }
}
