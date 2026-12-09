import BedussiKit
import SwiftUI

/// Move the Base now, and choose when it moves by itself.
struct ElevationView: View {
    let snapshot: HubSnapshot
    let profile: Profile

    @Environment(BedStore.self) private var store

    var body: some View {
        let base = snapshot.base
        Screen {
            ScreenHeader(title: "Elevation")
            Segments(options: snapshot.presets.prefix(4).map { ($0.id, $0.name) }, selection: snapshot.currentPreset?.id, font: .title3) { id in
                if let preset = snapshot.presets.first(where: { $0.id == id }) {
                    store.send(.moveBase(head: preset.head, feet: preset.feet))
                }
            }
            .padding(.top, 18)
            .padding(.bottom, 22)

            angle("Head", base.targetHead, snapshot.baseLimits.maxHead) { store.send(.moveBase(head: $0, feet: base.targetFeet)) }
            angle("Feet", base.targetFeet, snapshot.baseLimits.maxFeet) { store.send(.moveBase(head: base.targetHead, feet: $0)) }
            if base.isMoving {
                Text("Moving…")
                    .font(.footnote)
                    .foregroundStyle(Theme.dim)
                    .frame(maxWidth: .infinity, alignment: .leading)
            }

            SectionLabel("By itself")
            Toggle(isOn: Binding(get: { profile.base.movesAtBedtime }, set: { isOn in
                store.save(profile) {
                    $0.base.movesAtBedtime = isOn
                    if $0.base.bedtimePresetID == nil {
                        $0.base.bedtimePresetID = snapshot.presets.first { $0.name == "Sleep" }?.id ?? snapshot.presets.first?.id
                    }
                }
            })) {
                Row(title: "At bedtime", subtitle: profile.base.movesAtBedtime ? "At \(profile.night.bedtime.text)" : "Off")
            }
            .overlay(alignment: .top) { Hairline() }
            if profile.base.movesAtBedtime {
                Menu {
                    ForEach(snapshot.presets) { preset in
                        Button(preset.name) {
                            store.save(profile) { $0.base.bedtimePresetID = preset.id }
                        }
                    }
                } label: {
                    Row(title: "Moves to") {
                        RowValue(snapshot.presets.first { $0.id == profile.base.bedtimePresetID }?.name ?? "Choose")
                    }
                }
                .buttonStyle(.plain)
            }
            Toggle(isOn: Binding(get: { profile.base.flatAfterAlarm }, set: { isOn in store.save(profile) { $0.base.flatAfterAlarm = isOn } })) {
                Row(title: "After the alarm", subtitle: "Goes flat when you stop it")
            }
            .overlay(alignment: .top) { Hairline() }

            Text("One Base for the whole bed. Moving it here moves it for both of you.")
                .font(.footnote)
                .foregroundStyle(Theme.faint)
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.top, 24)
        }
        .toggleStyle(.flat)
    }

    private func angle(_ name: String, _ value: Double, _ limit: Double, _ change: @escaping (Double) -> Void) -> some View {
        VStack(spacing: 0) {
            Hairline()
            HStack(spacing: 14) {
                Text(name)
                    .foregroundStyle(Theme.ink)
                    .frame(width: 46, alignment: .leading)
                FlatSlider(label: name, value: value, range: 0...limit, change: change)
                Text("\(Int(value))°")
                    .monospacedDigit()
                    .foregroundStyle(Theme.dim)
                    .frame(width: 36, alignment: .trailing)
            }
            .padding(.vertical, 6)
        }
    }
}
