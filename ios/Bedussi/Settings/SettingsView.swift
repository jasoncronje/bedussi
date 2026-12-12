import BedussiKit
import SwiftUI

/// Profiles, then one row per category: Status, Data, Hub, App and Labs.
/// Each row's second line says how that category stands, so most visits
/// end here.
struct SettingsView: View {
    let snapshot: HubSnapshot

    @AppStorage(SettingsKey.temperatureUnit) private var unit = TemperatureUnit.scale
    @AppStorage(SettingsKey.profileID) private var profileID = ""
    @Environment(HubSession.self) private var session
    @State private var editing: Profile?
    @State private var isAdding = false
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
                    Row(title: "Add profile", showsLine: !snapshot.profiles.isEmpty)
                }
            }

            Panel {
                NavigationLink(value: Route.settingsStatus) {
                    Row(title: "Status", subtitle: statusLine, icon: "waveform.path.ecg", showsLine: false) {
                        RowValue()
                    }
                }
                NavigationLink(value: Route.settingsData) {
                    Row(title: "Data", subtitle: "Sessions, import, export", icon: "cylinder.split.1x2") {
                        RowValue()
                    }
                }
                NavigationLink(value: Route.hub) {
                    Row(title: "Hub", subtitle: hubStatus, icon: "server.rack") {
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
                NavigationLink(value: Route.settingsApp) {
                    Row(title: "App", subtitle: "Temperature \(unit.name)", icon: "iphone") {
                        RowValue()
                    }
                }
                if hasLabs {
                    NavigationLink(value: Route.settingsLabs) {
                        Row(title: "Labs", subtitle: "Experimental", icon: "flask") {
                            RowValue()
                        }
                    }
                }
            }
            .padding(.top, 22)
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
        .sheet(isPresented: $isAdding) {
            ProfileEditor(snapshot: snapshot, profile: nil)
        }
    }

    private var hasLabs: Bool {
        store.hasLabels || snapshot.speaker.endel != nil
    }

    /// Water first, then any accessory that needs a look.
    private var statusLine: String {
        var parts = [snapshot.isPriming ? "Priming" : snapshot.hasWater ? "Water full" : "Tank empty"]
        if let accessories = snapshot.accessories {
            let offline = [("Base", accessories.base), ("speaker", accessories.speaker)]
                .filter { $0.1.isOffline }
                .map(\.0)
            if !offline.isEmpty {
                parts.append("\(offline.joined(separator: " and ")) offline")
            }
        }
        return parts.joined(separator: " · ")
    }

    private var hubStatus: String? {
        if session.isDemo { return snapshot.hubName }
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
            if let other = conflict.other(than: profile) { parts.append("clashes with \(snapshot.sentenceName(other))") }
        }
        if profile.id.uuidString == profileID { parts.append("this phone") }
        return parts.joined(separator: " · ")
    }
}
