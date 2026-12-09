import BedussiKit
import SwiftUI

/// The top of both tabs: whose profile this is, and the way into settings.
struct ProfileHeader: View {
    let profile: Profile
    @Binding var isSwitching: Bool

    var body: some View {
        HStack {
            Button {
                isSwitching.toggle()
            } label: {
                HStack(spacing: 6) {
                    Text(profile.name)
                        .font(.headline)
                        .foregroundStyle(Theme.ink)
                    Image(systemName: "chevron.down")
                        .font(.caption.weight(.semibold))
                        .foregroundStyle(Theme.faint)
                }
                .frame(minHeight: 44)
                .contentShape(.rect)
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Profile, \(profile.name)")
            .accessibilityHint("Switches profile")
            Spacer()
            NavigationLink(value: Route.settings) {
                Image(systemName: "slider.horizontal.3")
                    .font(.title3)
                    .foregroundStyle(Theme.ink)
                    .frame(minWidth: 44, minHeight: 44, alignment: .trailing)
                    .contentShape(.rect)
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Settings")
        }
    }
}
