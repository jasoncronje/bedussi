import BedussiKit
import SwiftUI

/// Profiles, then what belongs to this phone, then what belongs to the bed.
struct SettingsView: View {
    let snapshot: HubSnapshot

    @AppStorage(SettingsKey.temperatureUnit) private var unit = TemperatureUnit.scale
    @AppStorage(SettingsKey.profileID) private var profileID = ""
    @AppStorage(SettingsKey.usesDemoHub) private var usesDemoHub = false
    @State private var editing: Profile?
    @State private var isAdding = false
    @Environment(BedStore.self) private var store

    var body: some View {
        Screen {
            ScreenHeader(title: "Settings")
            SectionLabel("Profiles")
            ForEach(snapshot.profiles) { profile in
                Button {
                    editing = profile
                } label: {
                    Row(title: profile.name, subtitle: subtitle(profile), icon: profile.zone.symbol, tint: Theme.cool) {
                        RowValue()
                    }
                }
            }
            Button {
                isAdding = true
            } label: {
                Row(title: "Add profile", icon: "person.badge.plus")
            }

            SectionLabel("This phone")
            Menu {
                ForEach(TemperatureUnit.allCases) { option in
                    Button(option.name) {
                        unit = option
                    }
                }
            } label: {
                Row(title: "Temperature", icon: "thermometer.medium", tint: Theme.warm) {
                    RowValue(unit.name)
                }
            }

            SectionLabel("The bed")
            Row(title: "Hub", subtitle: snapshot.hubVersion, icon: "wifi", tint: Theme.elevation) {
                Text(snapshot.hubName)
            }
            Row(title: "Pair another phone", subtitle: "Not built yet", icon: "qrcode")
            Button {
                store.send(.prime)
            } label: {
                Row(title: "Prime the water", subtitle: snapshot.hasWater ? nil : "The tank is empty", icon: "drop.fill", tint: Theme.cool) {
                    Text(snapshot.isPriming ? "Priming…" : "Start")
                }
            }
            .disabled(snapshot.isPriming)
            Row(title: "Export data", subtitle: "Not built yet", icon: "square.and.arrow.up")
            Button {
                usesDemoHub = false
            } label: {
                Row(title: "Leave this hub", icon: "rectangle.portrait.and.arrow.right", tint: Theme.heart)
            }
        }
        .buttonStyle(.plain)
        .sheet(item: $editing) { profile in
            ProfileEditor(snapshot: snapshot, profile: profile)
        }
        .sheet(isPresented: $isAdding) {
            ProfileEditor(snapshot: snapshot, profile: nil)
        }
    }

    private func subtitle(_ profile: Profile) -> String {
        var parts = [profile.zone.name]
        if profile.isPaused { parts.append("paused") }
        if profile.id.uuidString == profileID { parts.append("this phone") }
        return parts.joined(separator: " · ")
    }
}
