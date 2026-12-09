import BedussiKit
import SwiftUI

/// Temperature and power for one side, or for the whole bed.
struct ZoneCard: View {
    let zone: Zone
    let snapshot: HubSnapshot

    @Environment(BedStore.self) private var store
    @AppStorage(SettingsKey.temperatureUnit) private var unit = TemperatureUnit.localeDefault
    /// The level under the finger while the dial is being dragged.
    @State private var draggedLevel: Int?

    private var state: SideState {
        snapshot.state(of: zone)
    }

    private var level: Int {
        draggedLevel ?? state.targetLevel
    }

    var body: some View {
        VStack(spacing: 16) {
            HStack {
                Text(snapshot.title(of: zone))
                    .font(.title3.bold())
                Spacer()
                Button(state.isOn ? "Turn Off" : "Turn On", systemImage: "power") {
                    store.send(.setPower(zone, isOn: !state.isOn))
                }
                .labelStyle(.iconOnly)
                .buttonStyle(.glassProminent)
                .buttonBorderShape(.circle)
                .tint(state.isOn ? .accentColor : .gray)
            }

            TemperatureDial(
                level: level,
                currentLevel: state.currentLevel,
                isOn: state.isOn,
                limits: snapshot.limits,
                unit: unit
            ) { dragged in
                draggedLevel = dragged
            } onCommit: { committed in
                draggedLevel = nil
                set(committed)
            }
            .frame(maxWidth: 280)
            .disabled(!state.isOn)

            HStack(spacing: 32) {
                Button("Cooler", systemImage: "minus") {
                    set(unit.stepped(level: level, by: -1, limits: snapshot.limits))
                }
                Button("Warmer", systemImage: "plus") {
                    set(unit.stepped(level: level, by: 1, limits: snapshot.limits))
                }
            }
            .labelStyle(.iconOnly)
            .buttonStyle(.glass)
            .buttonBorderShape(.circle)
            .controlSize(.large)
            .disabled(!state.isOn)
        }
        .padding()
        .background(.background.secondary, in: .rect(cornerRadius: 28))
        .sensoryFeedback(.selection, trigger: level)
        .sensoryFeedback(.impact, trigger: state.isOn)
    }

    private func set(_ level: Int) {
        guard level != state.targetLevel else { return }
        store.send(.setLevel(zone, level: level))
    }
}
