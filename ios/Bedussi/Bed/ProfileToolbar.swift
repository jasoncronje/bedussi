import BedussiKit
import SwiftUI

/// The top bar of both tabs: the profile's name as a menu that switches profile, and the way into settings.
struct ProfileToolbar: ViewModifier {
    let snapshot: HubSnapshot
    let profile: Profile

    @AppStorage(SettingsKey.profileID) private var profileID = ""
    @AppStorage(SettingsKey.temperatureUnit) private var unit = TemperatureUnit.scale
    @State private var isAdding = false

    func body(content: Content) -> some View {
        content
            .toolbar {
                ToolbarItem(placement: .topBarLeading) {
                    Menu {
                        Picker("Profile", selection: $profileID) {
                            ForEach(snapshot.profiles) { item in
                                Button {
                                } label: {
                                    Text(item.name)
                                    Text(subtitle(item))
                                }
                                .tag(item.id.uuidString)
                            }
                        }
                        .pickerStyle(.inline)
                        Button("Add profile", systemImage: "plus") {
                            isAdding = true
                        }
                    } label: {
                        HStack(spacing: 6) {
                            Text(profile.name)
                                .font(.title2.bold())
                            Image(systemName: "chevron.down")
                                .font(.footnote.weight(.bold))
                                .foregroundStyle(Theme.dim)
                        }
                        .foregroundStyle(Theme.ink)
                        .padding(.horizontal, 6)
                    }
                    .accessibilityLabel("Profile, \(profile.name)")
                }
                .sharedBackgroundVisibility(.hidden)
                ToolbarItem(placement: .topBarTrailing) {
                    NavigationLink(value: Route.settings) {
                        Image(systemName: "gearshape")
                    }
                    .accessibilityLabel("Settings")
                }
            }
            .toolbarBackgroundVisibility(.hidden, for: .navigationBar)
            .sheet(isPresented: $isAdding) {
                ProfileEditor(snapshot: snapshot, profile: nil)
            }
    }

    private func subtitle(_ item: Profile) -> String {
        if item.isPaused { return "\(item.zone.name) · paused" }
        let state = snapshot.state(of: item.zone)
        return "\(item.zone.name) · \(state.isOn ? unit.formatted(level: state.targetLevel) : "off")"
    }
}
