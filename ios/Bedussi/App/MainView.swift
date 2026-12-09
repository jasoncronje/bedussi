import BedussiKit
import SwiftUI

/// The two tabs for the profile this phone shows, and the screens that push over them.
struct MainView: View {
    let snapshot: HubSnapshot

    @AppStorage(SettingsKey.profileID) private var profileID = ""
    @AppStorage(SettingsKey.ringProfileID) private var ringProfileID = ""
    @State private var tab = AppTab.bed
    @State private var isSwitching = false
    @Environment(BedStore.self) private var store

    private var profile: Profile? {
        snapshot.profile(UUID(uuidString: profileID)) ?? snapshot.profiles.first
    }

    private var ringing: ActiveAlarm? {
        snapshot.activeAlarms.first { $0.isRinging && $0.profileID.uuidString == ringProfileID }
    }

    var body: some View {
        if let profile {
            NavigationStack {
                Group {
                    switch tab {
                    case .bed: BedView(snapshot: snapshot, profile: profile, isSwitching: $isSwitching)
                    case .sleep: SleepView(profile: profile, isSwitching: $isSwitching)
                    }
                }
                .safeAreaInset(edge: .bottom, spacing: 0) {
                    TabBar(tab: $tab)
                }
                .overlay {
                    if isSwitching {
                        ProfileSwitcher(snapshot: snapshot, current: profile, isShowing: $isSwitching)
                    }
                }
                .navigationDestination(for: Route.self) { route in
                    switch route {
                    case .temperature: TemperatureView(snapshot: snapshot, profile: profile)
                    case .alarms: AlarmsView(snapshot: snapshot, profile: profile)
                    case .elevation: ElevationView(snapshot: snapshot, profile: profile)
                    case .audio: AudioView(snapshot: snapshot, profile: profile)
                    case .settings: SettingsView(snapshot: snapshot)
                    case .metric(let metric, let nightID):
                        MetricView(metric: metric, night: store.nights[profile.zone.profileSide]?.first { $0.id == nightID })
                    }
                }
            }
            .overlay {
                if let ringing {
                    AlarmRingingView(active: ringing, snapshot: snapshot)
                        .transition(.opacity)
                }
            }
            .animation(.default, value: ringing?.id)
            .onAppear {
                // The first profile this phone shows is the one whose alarms ring here.
                if profileID.isEmpty { profileID = profile.id.uuidString }
                if ringProfileID.isEmpty { ringProfileID = profile.id.uuidString }
            }
        } else {
            Text("This bed has no profiles.")
                .foregroundStyle(Theme.dim)
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .background(Theme.background)
        }
    }
}
