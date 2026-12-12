import BedussiKit
import SwiftUI

/// Settings → Status: water and priming, and whether the Base and speaker
/// are connected.
struct StatusSettingsView: View {
    let snapshot: HubSnapshot

    @Environment(BedStore.self) private var store

    var body: some View {
        Screen(title: "Status") {
            Panel {
                Row(title: "Prime now", subtitle: snapshot.hasWater ? "The tank is full" : "The tank is empty", showsLine: false) {
                    Button(snapshot.isPriming ? "Priming" : "Start") {
                        store.send(.prime)
                    }
                    .disabled(snapshot.isPriming || !store.canControl)
                    .buttonStyle(ActionStyle())
                }
                if let dailyPrime = snapshot.dailyPrime {
                    DailyPrimeRows(setting: dailyPrime)
                }
            }

            if let accessories = snapshot.accessories {
                SectionLabel("Accessories")
                Panel {
                    AccessoryRow(name: "Adjustable Base", icon: "bed.double", accessory: accessories.base, showsLine: false)
                    AccessoryRow(name: "Speaker", icon: "hifispeaker", accessory: accessories.speaker, showsLine: true)
                }
            }
        }
        .buttonStyle(.plain)
    }
}

/// Settings → Data: how nights are recorded, history brought in from
/// Eight Sleep, and a copy of everything.
struct DataSettingsView: View {
    @State private var isImporting = false
    @State private var isExporting = false
    @State private var exportFile: ExportFile?
    @Environment(BedStore.self) private var store
    @Environment(HubAdminModel.self) private var admin

    var body: some View {
        @Bindable var admin = admin

        Screen(title: "Data") {
            if store.hasSessions {
                SectionLabel("Sleep")
                Panel {
                    NavigationLink(value: Route.sessionSettings) {
                        Row(title: "Sleep sessions", subtitle: "What counts as a night or a nap", showsLine: false) {
                            RowValue()
                        }
                    }
                    NavigationLink(value: Route.deletedSessions) {
                        Row(title: "Deleted nights", subtitle: "Bring back what you deleted") {
                            RowValue()
                        }
                    }
                }
            }

            SectionLabel("Your data")
            Panel {
                if store.canImport {
                    Button {
                        isImporting = true
                    } label: {
                        Row(title: "Import Eight Sleep history", showsLine: false) {
                            RowValue()
                        }
                    }
                }
                Button {
                    Task {
                        isExporting = true
                        defer { isExporting = false }
                        if let url = await admin.export() { exportFile = ExportFile(url: url) }
                    }
                } label: {
                    Row(title: "Export data", subtitle: "One SQLite file", showsLine: store.canImport) {
                        if isExporting { ProgressView() } else { RowValue() }
                    }
                }
                .disabled(isExporting || store.isOffline)
            }
        }
        .buttonStyle(.plain)
        .task {
            await store.loadSessionSettings()
        }
        .sheet(isPresented: $isImporting) {
            EightSleepImportSheet()
        }
        .sheet(item: $exportFile) { file in
            ShareSheet(items: [file.url])
                .presentationDetents([.medium, .large])
        }
        .alert("That didn't work", isPresented: $admin.isShowingError) {
            Button("OK") {}
        } message: {
            Text(admin.errorMessage ?? "")
        }
    }
}

/// Settings → App: what belongs to this phone only.
struct AppSettingsView: View {
    @AppStorage(SettingsKey.temperatureUnit) private var unit = TemperatureUnit.scale

    var body: some View {
        Screen(title: "App") {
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
            Footnote("Only this phone. Other phones keep their own.")
        }
        .buttonStyle(.plain)
    }
}

/// Settings → Labs: features still being tried out.
struct LabsSettingsView: View {
    let snapshot: HubSnapshot

    @Environment(BedStore.self) private var store

    var body: some View {
        Screen(title: "Labs") {
            Footnote("These may change or stop working.")
            if let endel = snapshot.speaker.endel {
                SectionLabel("Speaker")
                Panel {
                    SwitchRow(isOn: Binding(get: { endel }, set: { store.send(.setEndel($0)) }), title: "Endel soundscapes", subtitle: "Endel Sleep and Rainy Outside on the speaker. Unofficial.", showsLine: false)
                }
            }
            if let nightStart = snapshot.nightStart {
                SectionLabel("Bedtime")
                Panel {
                    SwitchRow(
                        isOn: Binding(get: { nightStart.mode == .on }, set: { store.send(.setNightStart($0 ? .on : .shadow)) }),
                        title: "Start the night when I get into bed",
                        subtitle: "Up to 3 hours before bedtime: turned on and in bed, or 10 minutes in bed. Off, the hub only logs it.",
                        showsLine: false
                    )
                }
            }
            if store.hasLabels {
                SectionLabel("Presence")
                Panel {
                    NavigationLink(value: Route.labels) {
                        Row(title: "In-bed labels", subtitle: "Test bed occupancy detection", showsLine: false) {
                            RowValue()
                        }
                    }
                }
            }
        }
        .buttonStyle(.plain)
    }
}

/// A grey line under or over a panel.
private struct Footnote: View {
    let text: String

    init(_ text: String) {
        self.text = text
    }

    var body: some View {
        Text(text)
            .font(.footnote)
            .foregroundStyle(Theme.dim)
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, 20)
            .padding(.top, 10)
    }
}

struct ExportFile: Identifiable {
    let url: URL
    var id: URL { url }
}
