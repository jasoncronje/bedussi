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
    @State private var isConfirmingLeave = false
    @Environment(BedStore.self) private var store

    var body: some View {
        Screen(title: "Settings") {
            SectionLabel("Profiles")
            Panel {
            ForEach(snapshot.profiles) { profile in
                Button {
                    editing = profile
                } label: {
                    Row(title: profile.name, subtitle: subtitle(profile), showsLine: profile.id != snapshot.profiles.first?.id) {
                        RowValue()
                    }
                }
            }
            Button {
                isAdding = true
            } label: {
                Row(title: "Add profile")
            }
            }

            SectionLabel("This phone")
            Panel {
            Menu {
                Picker("Temperature", selection: $unit) {
                    ForEach(TemperatureUnit.allCases) { option in
                        Text(option.name).tag(option)
                    }
                }
            } label: {
                Row(title: "Temperature", showsLine: false) {
                    RowValue(unit.name)
                }
            }
            }

            SectionLabel("The bed")
            Panel {
            Row(title: "Hub", subtitle: snapshot.hubVersion, showsLine: false) {
                Text(snapshot.hubName)
            }
            Row(title: "Prime the water", subtitle: snapshot.hasWater ? nil : "The tank is empty") {
                Button(snapshot.isPriming ? "Priming" : "Start") {
                    store.send(.prime)
                }
                .disabled(snapshot.isPriming)
                .buttonStyle(ActionStyle())
            }
            Button(role: .destructive) {
                isConfirmingLeave = true
            } label: {
                Text("Leave this hub")
                    .foregroundStyle(.red)
                    .frame(maxWidth: .infinity, minHeight: 56, alignment: .leading)
                    .overlay(alignment: .top) { Hairline() }
            }
            .confirmationDialog("Leave this hub?", isPresented: $isConfirmingLeave, titleVisibility: .visible) {
                Button("Leave", role: .destructive) {
                    usesDemoHub = false
                }
            } message: {
                Text("The bed keeps running. This phone forgets it.")
            }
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
