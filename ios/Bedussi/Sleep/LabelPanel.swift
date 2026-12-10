import BedussiKit
import SwiftUI

/// "In bed" and "Out" keys for each side, so the hub learns what presence
/// should have seen. A label changes nothing on the bed. The last tap can be
/// undone for a short while; older ones are removed in `LabelsView`, which shows this panel at its top.
struct LabelPanel: View {
    let snapshot: HubSnapshot
    /// False on the labels screen itself, where a link to it would go nowhere.
    var linksToLabels = true

    /// The label just made, while it can still be undone.
    @State private var undoable: PresenceLabel?
    @State private var busy: Set<Side> = []
    @State private var taps = 0
    @Environment(BedStore.self) private var store

    static let undoSeconds: Duration = .seconds(20)

    var body: some View {
        Panel {
            if linksToLabels {
                SectionHeader(title: "Who's in bed", route: .labels)
            } else {
                Caps("Who's in bed")
                    .frame(maxWidth: .infinity, minHeight: 48, alignment: .leading)
                    .accessibilityAddTraits(.isHeader)
            }
            Hairline()
            HStack(alignment: .top, spacing: 0) {
                column(.left)
                Rectangle()
                    .fill(Theme.line)
                    .frame(width: 1)
                    .padding(.horizontal, 14)
                column(.right)
            }
            .padding(.vertical, 16)
            .fixedSize(horizontal: false, vertical: true)

            Hairline()
            if let undoable {
                undoRow(undoable)
            } else {
                Text("Tap when you get in or out. It changes nothing on the bed; it checks how well the hub sees you.")
                    .font(.footnote)
                    .foregroundStyle(Theme.dim)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.vertical, 12)
            }
        }
        .animation(.smooth(duration: 0.3), value: undoable?.id)
        .sensoryFeedback(.success, trigger: taps)
        .task(id: undoable?.id) {
            guard undoable != nil else { return }
            try? await Task.sleep(for: Self.undoSeconds)
            if !Task.isCancelled { undoable = nil }
        }
    }

    private func sideName(_ side: Side) -> String {
        let name = side == .left ? "Left" : "Right"
        guard let profile = snapshot.profiles.first(where: { $0.zone.sides.contains(side) }) else { return name }
        return "\(name) · \(profile.name)"
    }

    private func column(_ side: Side) -> some View {
        // A label from an earlier night says nothing about tonight.
        let latest = store.labels.latest(on: side).flatMap { $0.at.timeIntervalSinceNow > -16 * 3600 ? $0 : nil }
        return VStack(alignment: .leading, spacing: 4) {
            Text(sideName(side))
                .font(.subheadline.weight(.semibold))
                .foregroundStyle(Theme.ink)
                .lineLimit(1)
            Group {
                if let latest {
                    Text("\(latest.state == .in ? "In bed" : "Out") since \(latest.at, format: .dateTime.hour().minute())")
                } else {
                    Text("No label tonight")
                }
            }
            .font(.footnote)
            .monospacedDigit()
            .foregroundStyle(Theme.dim)
            .lineLimit(1)
            .minimumScaleFactor(0.8)
            .contentTransition(.opacity)

            HStack(spacing: 8) {
                key(side, .in, isCurrent: latest?.state == .in)
                key(side, .out, isCurrent: latest?.state == .out)
            }
            .padding(.top, 10)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .accessibilityElement(children: .contain)
        .accessibilityLabel(sideName(side))
    }

    private func key(_ side: Side, _ state: PresenceLabel.State, isCurrent: Bool) -> some View {
        Button {
            Task { await add(side, state) }
        } label: {
            VStack(spacing: 6) {
                Image(systemName: state == .in ? "bed.double.fill" : "figure.walk")
                    .font(.system(size: 18, weight: .medium))
                    .frame(height: 24)
                Text(state == .in ? "In bed" : "Out")
                    .font(.footnote.weight(.semibold))
            }
            .foregroundStyle(isCurrent ? Theme.background : Theme.ink)
            .frame(maxWidth: .infinity, minHeight: 64)
            .background(isCurrent ? Theme.ink : Theme.key, in: .rect(cornerRadius: 10))
            .contentShape(.rect)
        }
        .buttonStyle(KeyPressStyle())
        .disabled(busy.contains(side))
        .accessibilityLabel("\(side == .left ? "Left" : "Right") \(state == .in ? "in bed" : "out of bed")")
        .accessibilityAddTraits(isCurrent ? .isSelected : [])
    }

    private func undoRow(_ label: PresenceLabel) -> some View {
        HStack(spacing: 12) {
            Image(systemName: "checkmark.circle.fill")
                .foregroundStyle(Theme.dim)
                .accessibilityHidden(true)
            Text("\(label.side == .left ? "Left" : "Right") \(label.state == .in ? "in bed" : "out") at \(label.at, format: .dateTime.hour().minute())")
                .font(.subheadline)
                .monospacedDigit()
                .foregroundStyle(Theme.ink)
                .lineLimit(1)
                .minimumScaleFactor(0.8)
            Spacer(minLength: 8)
            Button("Undo") {
                undoable = nil
                Task { await store.removeLabel(label) }
            }
            .buttonStyle(ActionStyle())
        }
        .frame(minHeight: 52)
        .transition(.opacity)
    }

    private func add(_ side: Side, _ state: PresenceLabel.State) async {
        busy.insert(side)
        defer { busy.remove(side) }
        if let label = await store.addLabel(side, state) {
            undoable = label
            taps += 1
        }
    }
}
