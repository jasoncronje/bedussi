import BedussiKit
import SwiftUI

/// The list that drops from the profile name. Picking a profile switches the whole app to it.
struct ProfileSwitcher: View {
    let snapshot: HubSnapshot
    let current: Profile
    @Binding var isShowing: Bool

    @AppStorage(SettingsKey.profileID) private var profileID = ""
    @AppStorage(SettingsKey.temperatureUnit) private var unit = TemperatureUnit.scale
    @State private var isAdding = false

    var body: some View {
        ZStack(alignment: .top) {
            Theme.background.opacity(0.7)
                .ignoresSafeArea()
                .onTapGesture {
                    isShowing = false
                }
                .accessibilityAddTraits(.isButton)
                .accessibilityLabel("Close")
            VStack(spacing: 0) {
                ForEach(snapshot.profiles) { profile in
                    Button {
                        profileID = profile.id.uuidString
                        isShowing = false
                    } label: {
                        Row(title: profile.name, subtitle: subtitle(profile), icon: profile.zone.symbol, tint: profile.id == current.id ? Theme.cool : Theme.dim, showsLine: profile.id != snapshot.profiles.first?.id) {
                            if profile.id == current.id {
                                Image(systemName: "checkmark")
                                    .foregroundStyle(Theme.ink)
                                    .accessibilityLabel("Showing")
                            }
                        }
                    }
                }
                Button {
                    isAdding = true
                } label: {
                    Row(title: "Add profile", icon: "person.badge.plus") {
                        Image(systemName: "plus")
                    }
                }
            }
            .buttonStyle(.plain)
            .padding(.horizontal, 16)
            .background(Theme.panel, in: .rect(cornerRadius: Theme.corner))
            .overlay {
                RoundedRectangle(cornerRadius: Theme.corner)
                    .stroke(Theme.line, lineWidth: 1)
            }
            .padding(.horizontal, 16)
            .padding(.top, 48)
        }
        .sheet(isPresented: $isAdding) {
            ProfileEditor(snapshot: snapshot, profile: nil)
        }
    }

    private func subtitle(_ profile: Profile) -> String {
        if profile.isPaused { return "\(profile.zone.name) · paused" }
        let state = snapshot.state(of: profile.zone)
        return "\(profile.zone.name) · \(state.isOn ? unit.formatted(level: state.targetLevel) : "off")"
    }
}
