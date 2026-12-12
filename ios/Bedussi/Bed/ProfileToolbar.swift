import BedussiKit
import SwiftUI

/// The top bar of both tabs: the profile's name, which opens the app's own
/// profile menu (switch, edit, add), and the way into settings.
struct ProfileToolbar: View {
    let snapshot: HubSnapshot
    let profile: Profile

    @AppStorage(SettingsKey.profileID) private var profileID = ""
    @AppStorage(SettingsKey.temperatureUnit) private var unit = TemperatureUnit.scale
    @State private var isOpen = false
    @State private var isAdding = false
    @State private var editing: Profile?

    var body: some View {
        // Keep the picker in the scroll content. Removing a toolbar item during
        // a drag changes the top inset that determines the scroll position.
        Button {
            toggle()
        } label: {
            HStack(spacing: 6) {
                Text(profile.name)
                    .font(.title2.bold())
                    .lineLimit(1)
                Image(systemName: "chevron.down")
                    .font(.footnote.weight(.bold))
                    .foregroundStyle(Theme.dim)
                    .rotationEffect(.degrees(isOpen ? 180 : 0))
            }
            .foregroundStyle(Theme.ink)
            .padding(.horizontal, 10)
            .frame(minHeight: 44)
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityLabel("Profile, \(profile.name)")
        .accessibilityHint("Switch, edit or add a profile")
        .popover(isPresented: $isOpen, arrowEdge: .top) {
            menu
                .presentationCompactAdaptation(.popover)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .toolbar {
            ToolbarItem(placement: .topBarTrailing) {
                NavigationLink(value: Route.settings) {
                    Image(systemName: "gearshape")
                }
                .accessibilityLabel("Settings")
            }
        }
        .toolbarBackgroundVisibility(.hidden, for: .navigationBar)
        .onDisappear { isOpen = false }
        .sheet(isPresented: $isAdding) {
            ProfileEditor(snapshot: snapshot, profile: nil)
        }
        .sheet(item: $editing) { item in
            ProfileEditor(snapshot: snapshot, profile: item)
        }
    }

    private var menu: some View {
        VStack(spacing: 0) {
            ForEach(Array(snapshot.profiles.enumerated()), id: \.element.id) { index, item in
                if index > 0 {
                    Hairline()
                }
                row(item)
            }
            Hairline()
            Button {
                close()
                isAdding = true
            } label: {
                HStack(spacing: 12) {
                    Image(systemName: "plus")
                        .font(.body.weight(.semibold))
                        .frame(width: 20)
                    Text("Add profile")
                    Spacer(minLength: 0)
                }
                .foregroundStyle(Theme.ink)
                .frame(minHeight: 52)
                .contentShape(.rect)
            }
        }
        .buttonStyle(.plain)
        .padding(.leading, 16)
        .padding(.trailing, 6)
        .padding(.vertical, 4)
        .frame(width: 300)
        .sensoryFeedback(.selection, trigger: profileID)
    }

    /// One profile: tap the row to switch to it, the pencil to edit it.
    private func row(_ item: Profile) -> some View {
        let isCurrent = item.id == profile.id
        return HStack(spacing: 0) {
            Button {
                profileID = item.id.uuidString
                close()
            } label: {
                HStack(spacing: 12) {
                    Image(systemName: "checkmark")
                        .font(.body.weight(.semibold))
                        .foregroundStyle(Theme.cool)
                        .frame(width: 20)
                        .opacity(isCurrent ? 1 : 0)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(item.name)
                            .foregroundStyle(Theme.ink)
                        Text(subtitle(item))
                            .font(.subheadline)
                            .foregroundStyle(Theme.dim)
                    }
                    .multilineTextAlignment(.leading)
                    Spacer(minLength: 8)
                }
                .frame(minHeight: 60)
                .contentShape(.rect)
            }
            .accessibilityElement(children: .combine)
            .accessibilityAddTraits(isCurrent ? .isSelected : [])

            Button {
                close()
                editing = item
            } label: {
                Image(systemName: "pencil")
                    .font(.body.weight(.medium))
                    .foregroundStyle(Theme.dim)
                    .frame(width: 44, height: 44)
                    .contentShape(.rect)
            }
            .accessibilityLabel("Edit \(item.name)")
        }
    }

    private func toggle() {
        withAnimation(.snappy(duration: 0.25)) { isOpen.toggle() }
    }

    private func close() {
        withAnimation(.snappy(duration: 0.2)) { isOpen = false }
    }

    private func subtitle(_ item: Profile) -> String {
        if item.isPaused { return "\(item.zone.name) · paused" }
        let state = snapshot.state(of: item.zone)
        return "\(item.zone.name) · \(state.isOn ? unit.formatted(level: state.targetLevel) : "off")"
    }
}
