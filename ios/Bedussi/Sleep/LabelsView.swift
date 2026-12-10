import BedussiKit
import SwiftUI

/// Every presence label on the hub, by night, each one removable.
struct LabelsView: View {
    let snapshot: HubSnapshot

    @Environment(BedStore.self) private var store

    /// Labels grouped by the day their night ends: anything before noon
    /// belongs to the night before.
    private var nights: [(day: Date, labels: [PresenceLabel])] {
        let calendar = Calendar.current
        let groups = Dictionary(grouping: store.labels) { label in
            calendar.startOfDay(for: label.at.addingTimeInterval(12 * 3600))
        }
        return groups.keys.sorted(by: >).map { ($0, groups[$0] ?? []) }
    }

    var body: some View {
        Screen(title: "In-bed labels", mood: .night) {
            LabelPanel(snapshot: snapshot, linksToLabels: false)
                .padding(.top, 8)
            if store.labels.isEmpty {
                Text("No labels yet.")
                    .font(.subheadline)
                    .foregroundStyle(Theme.dim)
                    .multilineTextAlignment(.center)
                    .padding(.top, 40)
                    .padding(.horizontal, 24)
            } else {
                VStack(alignment: .leading, spacing: 8) {
                    ForEach(nights, id: \.day) { night in
                        Caps(night.day.formatted(.dateTime.weekday(.wide).day().month()))
                            .padding(.top, 20)
                            .padding(.leading, 4)
                        Panel {
                            ForEach(night.labels) { label in
                                row(label, showsLine: label.id != night.labels.first?.id)
                            }
                        }
                    }
                    Text("The hub keeps labels until you remove them. They change nothing on the bed.")
                        .font(.footnote)
                        .foregroundStyle(Theme.dim)
                        .padding(.top, 16)
                        .padding(.horizontal, 4)
                }
            }
        }
        .task {
            await store.loadLabels()
        }
        .refreshable {
            await store.loadLabels()
        }
    }

    private func sideName(_ side: Side) -> String {
        let name = side == .left ? "Left" : "Right"
        guard let profile = snapshot.profiles.first(where: { $0.zone.sides.contains(side) }) else { return name }
        return "\(name) · \(profile.name)"
    }

    private func row(_ label: PresenceLabel, showsLine: Bool) -> some View {
        Row(
            title: label.state == .in ? "In bed" : "Out",
            subtitle: "\(sideName(label.side)) · \(label.at.formatted(.dateTime.hour().minute()))",
            icon: label.state == .in ? "bed.double.fill" : "figure.walk",
            showsLine: showsLine
        ) {
            Button {
                Task { await store.removeLabel(label) }
            } label: {
                Image(systemName: "trash")
                    .frame(width: 44, height: 44)
                    .contentShape(.rect)
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Remove")
        }
    }
}
