import BedussiKit
import SwiftUI

/// Profiles, then what belongs to this phone, then what belongs to the bed.
struct SettingsView: View {
    let snapshot: HubSnapshot

    @AppStorage(SettingsKey.temperatureUnit) private var unit = TemperatureUnit.scale
    @AppStorage(SettingsKey.profileID) private var profileID = ""
    @State private var isPairing = false
    @State private var isImporting = false
    @Environment(HubSession.self) private var session
    @State private var editing: Profile?
    @State private var isAdding = false
    @State private var isConfirmingLeave = false
    @Environment(BedStore.self) private var store
    @Environment(HubAdminModel.self) private var admin

    var body: some View {
        Screen {
            Text("Settings")
                .font(.title2.bold())
                .frame(maxWidth: .infinity, minHeight: 44, alignment: .leading)
                .padding(.leading, 10)
                .accessibilityAddTraits(.isHeader)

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
            NavigationLink(value: Route.hub) {
                Row(title: snapshot.hubName, subtitle: hubStatus, icon: "server.rack", showsLine: false) {
                    if admin.availableRelease != nil {
                        Text("Update")
                            .font(.caption.weight(.bold))
                            .foregroundStyle(.white)
                            .padding(.horizontal, 8)
                            .padding(.vertical, 3)
                            .background(Theme.cool, in: .capsule)
                    }
                    RowValue()
                }
            }
            if store.hasSessions {
                NavigationLink(value: Route.sessionSettings) {
                    Row(title: "Sleep sessions", subtitle: "What counts as a night or a nap") {
                        RowValue()
                    }
                }
            }
            if !session.isDemo {
                Button {
                    isPairing = true
                } label: {
                    Row(title: "Pair another phone") {
                        RowValue()
                    }
                }
            }
            if store.canImport {
                Button {
                    isImporting = true
                } label: {
                    Row(title: "Eight Sleep history") {
                        RowValue()
                    }
                }
            }
            Row(title: "Prime the water", subtitle: snapshot.hasWater ? nil : "The tank is empty") {
                Button(snapshot.isPriming ? "Priming" : "Start") {
                    store.send(.prime)
                }
                .disabled(snapshot.isPriming || !store.canControl)
                .buttonStyle(ActionStyle())
            }
            if let dailyPrime = snapshot.dailyPrime {
                DailyPrimeRows(setting: dailyPrime)
            }
            Button(role: .destructive) {
                isConfirmingLeave = true
            } label: {
                Text("Leave this hub")
                    .foregroundStyle(.red)
                    .frame(maxWidth: .infinity, minHeight: 56, alignment: .leading)
                            .contentShape(.rect)
                    .overlay(alignment: .top) { Hairline() }
            }
            .confirmationDialog("Leave this hub?", isPresented: $isConfirmingLeave, titleVisibility: .visible) {
                Button("Leave", role: .destructive) {
                    Task {
                        await store.unpair()
                        session.leave()
                    }
                }
            } message: {
                Text("The bed keeps running. This phone forgets it and has to pair again.")
            }
            }

            if let accessories = snapshot.accessories {
                SectionLabel("Accessories")
                Panel {
                    AccessoryRow(name: "Adjustable Base", icon: "bed.double", accessory: accessories.base, showsLine: false)
                    AccessoryRow(name: "Speaker", icon: "hifispeaker", accessory: accessories.speaker, showsLine: true)
                }
            }

            if store.hasLabels {
                SectionLabel("Diagnostics")
                Panel {
                    NavigationLink(value: Route.labels) {
                        Row(title: "In-bed labels", subtitle: "Test bed occupancy detection", showsLine: false) {
                            RowValue()
                        }
                    }
                }
            }

            if let endel = snapshot.speaker.endel {
                SectionLabel("Experimental")
                Panel {
                SwitchRow(isOn: Binding(get: { endel }, set: { store.send(.setEndel($0)) }), title: "Endel soundscapes", subtitle: "Endel Sleep and Rainy Outside on the speaker. Unofficial, so it may stop working.", showsLine: false)
                }
            }
        }
        .buttonStyle(.plain)
        .task {
            await admin.checkIfDue()
        }
        .task {
            await store.loadSessionSettings()
        }
        .sheet(item: $editing) { profile in
            ProfileEditor(snapshot: snapshot, profile: profile)
        }
        .sheet(isPresented: $isPairing) {
            PairingCodeView()
        }
        .sheet(isPresented: $isImporting) {
            EightSleepImportSheet()
        }
        .sheet(isPresented: $isAdding) {
            ProfileEditor(snapshot: snapshot, profile: nil)
        }
    }

    private var hubStatus: String? {
        if session.isDemo { return nil }
        let status = if store.isOffline {
            "Offline"
        } else if store.isReadOnly {
            "Read-only · Eight Sleep runs the bed"
        } else {
            "In control"
        }
        return snapshot.hubVersion.isEmpty ? status : "\(status) · \(snapshot.hubVersion)"
    }

    private func subtitle(_ profile: Profile) -> String {
        var parts = [profile.zone.name]
        if profile.isPaused { parts.append("paused") }
        for conflict in snapshot.profileConflicts {
            if let other = conflict.other(than: profile) { parts.append("clashes with \(other.name)") }
        }
        if profile.id.uuidString == profileID { parts.append("this phone") }
        return parts.joined(separator: " · ")
    }
}
