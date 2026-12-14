import BedussiKit
import SwiftUI

/// Each tab keeps its own navigation history.
struct MainView: View {
    let snapshot: HubSnapshot

    @AppStorage(SettingsKey.profileID) private var profileID = ""
    @AppStorage(SettingsKey.ringProfileID) private var ringProfileID = ""
    @State private var tab = AppTab.bed
    @State private var isAddingProfile = false
    @Environment(BedStore.self) private var store
    @Environment(\.scenePhase) private var scenePhase

    private var profile: Profile? {
        snapshot.profile(UUID(uuidString: profileID)) ?? snapshot.profiles.first
    }

    /// The profile whose alarms ring on this phone. When the one chosen is
    /// not on this bed (deleted, or the demo bed), the profile shown.
    private var ringProfile: Profile? {
        snapshot.profile(UUID(uuidString: ringProfileID)) ?? profile
    }

    private var ringing: RingingAlarm? {
        // A deleted selection can fall back to a partner for browsing.
        // Keep the original ring's Stop ahead of that partner's controls.
        if let selected = UUID(uuidString: ringProfileID), snapshot.profile(selected) == nil,
           let unmatched = snapshot.unmatchedRing {
            return unmatched
        }
        return snapshot.ringingAlarm(for: ringProfile?.id)
    }

    @ViewBuilder
    private func destination(_ route: Route, _ profile: Profile) -> some View {
        switch route {
        case .temperature: TemperatureView(snapshot: snapshot, profile: profile)
        case .bedtime: BedtimeView(snapshot: snapshot, profile: profile)
        case .alarms: AlarmsView(snapshot: snapshot, profile: profile)
        case .elevation: ElevationView(snapshot: snapshot, profile: profile)
        case .audio: AudioView(snapshot: snapshot, profile: profile)
        case .labels: LabelsView(snapshot: snapshot)
        case .deletedSessions: DeletedSessionsView()
        case .sessionSettings: SessionSettingsView()
        case .hub: HubView(snapshot: snapshot)
        case .settingsStatus: StatusSettingsView(snapshot: snapshot)
        case .settingsData: DataSettingsView()
        case .settingsApp: AppSettingsView()
        case .settingsLabs: LabsSettingsView(snapshot: snapshot)
        case .hubLogs: HubLogsView()
        case .hubDevices: HubDevicesView()
        case .metric(let metric, let nightIDs):
            MetricView(metric: metric, nights: store.nights[profile.id]?.filter { nightIDs.contains($0.id) } ?? [])
        case .sleepSession(let nightID):
            SleepSessionView(profile: profile, nightID: nightID)
        }
    }

    private func syncAlarms() {
        AlarmNotifications.shared.update(snapshot, profile: store.isDemo ? nil : ringProfile)
    }

    var body: some View {
        content
            .overlay {
                if let ringing {
                    AlarmRingingView(active: ringing, snapshot: snapshot)
                        .transition(.opacity)
                }
            }
            .animation(.easeOut(duration: 0.4), value: ringing?.id)
            .onChange(of: snapshot, initial: true) {
                syncAlarms()
            }
            .onChange(of: ringProfile?.id) { syncAlarms() }
            .onChange(of: scenePhase) {
                if scenePhase == .active {
                    syncAlarms()
                    AlarmNotifications.shared.clearDelivered()
                }
            }
            .onChange(of: AlarmNotifications.shared.pending?.alarmID, initial: true) {
                guard let pending = AlarmNotifications.shared.pending else { return }
                AlarmNotifications.shared.pending = nil
                guard snapshot.isControlling == true, !store.isDemo else { return }
                switch pending.action {
                case .stop: store.send(.stopAlarm(id: pending.alarmID))
                case .snooze: store.send(.snoozeAlarm(id: pending.alarmID))
                }
            }
    }

    @ViewBuilder
    private var content: some View {
        if let profile {
            TabView(selection: $tab) {
                Tab(AppTab.bed.rawValue, systemImage: AppTab.bed.symbol, value: AppTab.bed) {
                    NavigationStack {
                        BedView(snapshot: snapshot, profile: profile)
                            .navigationDestination(for: Route.self) { destination($0, profile) }
                    }
                }
                Tab(AppTab.sleep.rawValue, systemImage: AppTab.sleep.symbol, value: AppTab.sleep) {
                    NavigationStack {
                        SleepView(snapshot: snapshot, profile: profile)
                            .navigationDestination(for: Route.self) { destination($0, profile) }
                    }
                }
                Tab(AppTab.settings.rawValue, systemImage: AppTab.settings.symbol, value: AppTab.settings) {
                    NavigationStack {
                        SettingsView(snapshot: snapshot)
                            .navigationDestination(for: Route.self) { destination($0, profile) }
                    }
                }
            }
            .onAppear {
                // The first profile this phone shows is the one whose alarms ring here.
                if profileID.isEmpty { profileID = profile.id.uuidString }
                if ringProfileID.isEmpty { ringProfileID = profile.id.uuidString }
            }
        } else {
            VStack(spacing: 16) {
                Text("Who sleeps here?")
                    .font(.title2.weight(.semibold))
                Text("A profile is a name and a side of the bed.")
                    .foregroundStyle(Theme.dim)
                Button("Add profile") {
                    isAddingProfile = true
                }
                .buttonStyle(ActionStyle())
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .background {
                Ground(mood: .cool)
            }
            .sheet(isPresented: $isAddingProfile) {
                ProfileEditor(snapshot: snapshot, profile: nil)
            }
        }
    }
}
