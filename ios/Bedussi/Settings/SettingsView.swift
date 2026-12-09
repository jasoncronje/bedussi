import BedussiKit
import SwiftUI

struct SettingsView: View {
    let snapshot: HubSnapshot

    @Environment(BedStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    @AppStorage(SettingsKey.usesDemoHub) private var usesDemoHub = false
    @AppStorage(SettingsKey.temperatureUnit) private var unit = TemperatureUnit.localeDefault
    @State private var mode = BedMode.twoSleepers

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    Picker("Bed mode", selection: $mode) {
                        Text("Two sleepers").tag(BedMode.twoSleepers)
                        Text("One sleeper, whole bed").tag(BedMode.oneSleeper)
                        Text("Left side only").tag(BedMode.leftOnly)
                        Text("Right side only").tag(BedMode.rightOnly)
                    }
                    .pickerStyle(.inline)
                    .labelsHidden()
                } header: {
                    Text("Bed mode")
                }

                Section("Profiles") {
                    ForEach(Side.allCases) { side in
                        ProfileNameField(side: side, name: snapshot[profile: side].name)
                    }
                }

                Section("Display") {
                    Picker("Temperature", selection: $unit) {
                        Text("°C").tag(TemperatureUnit.celsius)
                        Text("°F").tag(TemperatureUnit.fahrenheit)
                    }
                }

                Section {
                    LabeledContent("Name", value: snapshot.hubName)
                    LabeledContent("Version", value: snapshot.hubVersion)
                    LabeledContent("Water", value: snapshot.hasWater ? String(localized: "OK") : String(localized: "Low"))
                    Button("Disconnect", role: .destructive) {
                        usesDemoHub = false
                    }
                } header: {
                    Text("Hub")
                } footer: {
                    Text("App \(Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "")")
                }
            }
            .navigationTitle("Settings")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .confirmationAction) {
                    Button("Done") {
                        dismiss()
                    }
                }
            }
            .onChange(of: snapshot.mode, initial: true) {
                mode = snapshot.mode
            }
            .onChange(of: mode) {
                if mode != snapshot.mode {
                    store.send(.setMode(mode))
                }
            }
        }
    }
}
