import BedussiKit
import SwiftUI

/// Shown where a profile can't run because another active profile has its
/// side. Says who, and offers the way out: pause the other one.
struct SideClaimCard: View {
    let title: String
    let message: String
    var error: String?
    let primary: String
    var secondary: String?
    var isWorking = false
    let onPrimary: () -> Void
    var onSecondary: () -> Void = {}

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(alignment: .firstTextBaseline, spacing: 10) {
                Image(systemName: "person.2.fill")
                    .font(.subheadline)
                    .foregroundStyle(Theme.night)
                    .accessibilityHidden(true)
                VStack(alignment: .leading, spacing: 4) {
                    Text(title)
                        .font(.body.weight(.semibold))
                        .foregroundStyle(Theme.ink)
                    Text(message)
                        .font(.subheadline)
                        .foregroundStyle(Theme.dim)
                        .fixedSize(horizontal: false, vertical: true)
                    if let error {
                        Text(error)
                            .font(.subheadline.weight(.medium))
                            .foregroundStyle(Theme.warm)
                            .fixedSize(horizontal: false, vertical: true)
                            .padding(.top, 4)
                    }
                }
            }
            .padding(.vertical, 14)

            ViewThatFits(in: .horizontal) {
                HStack(spacing: 8) {
                    buttons
                    Spacer(minLength: 0)
                }
                VStack(alignment: .leading, spacing: 0) {
                    buttons
                }
            }
            .disabled(isWorking)
            .padding(.leading, 26)
            .padding(.bottom, 8)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.horizontal, 16)
        .padding(.vertical, 4)
        .glassEffect(.regular.tint(Theme.night.opacity(0.12)), in: .rect(cornerRadius: 12))
        .accessibilityElement(children: .contain)
    }

    @ViewBuilder
    private var buttons: some View {
        Button(action: onPrimary) {
            HStack(spacing: 6) {
                if isWorking {
                    ProgressView()
                        .controlSize(.small)
                        .tint(.white)
                }
                Text(primary)
                    .lineLimit(1)
            }
        }
        .buttonStyle(ClaimStyle())
        if let secondary {
            Button(action: onSecondary) {
                Text(secondary)
                    .lineLimit(1)
            }
            .buttonStyle(ActionStyle())
        }
    }

    /// "the left side", "both sides": where two profiles meet.
    static func place(_ zone: Zone?) -> String {
        switch zone {
        case .left: "the left side"
        case .right: "the right side"
        default: "both sides"
        }
    }

    /// "Sam", "Sam and Kim"; "Alex (both sides)" when two profiles share a name.
    static func names(_ profiles: [Profile], in snapshot: HubSnapshot) -> String {
        profiles.map(snapshot.sentenceName).formatted(.list(type: .and))
    }
}

/// The card's main action: filled, so it reads as the way forward.
private struct ClaimStyle: ButtonStyle {
    @Environment(\.isEnabled) private var isEnabled

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .font(.subheadline.weight(.semibold))
            .foregroundStyle(.white)
            .padding(.horizontal, 14)
            .frame(minHeight: 34)
            .background(Theme.night.opacity(isEnabled ? 1 : 0.5), in: .rect(cornerRadius: 8))
            .opacity(configuration.isPressed ? 0.7 : 1)
            .frame(minHeight: 44)
            .contentShape(.rect)
    }
}

/// On the Bed screen: turning a paused profile back on (pausing whoever has
/// its side), and a clash the hub already holds.
struct ProfileClaimSection: View {
    let profile: Profile
    let snapshot: HubSnapshot

    @Environment(BedStore.self) private var store
    @State private var isWorking = false
    @State private var error: String?

    var body: some View {
        Group {
            if profile.isPaused {
                paused
            } else if let other = snapshot.profileConflicts.lazy.compactMap({ $0.other(than: profile) }).first {
                SideClaimCard(
                    title: "\(snapshot.sentenceName(other)) also runs on \(SideClaimCard.place(profile.sharedZone(with: other)))",
                    message: "Two profiles set the same side, so whichever changes last wins. Pause one of them.",
                    error: error,
                    primary: "Pause \(snapshot.sentenceName(other))",
                    secondary: "Pause \(name)",
                    isWorking: isWorking,
                    onPrimary: { pause(other) },
                    onSecondary: { pause(profile) }
                )
            }
        }
        .disabled(store.isOffline)
        .onChange(of: profile.id) { error = nil }
    }

    @ViewBuilder
    private var paused: some View {
        let others = snapshot.blockers(for: profile)
        let names = SideClaimCard.names(others, in: snapshot)
        if others.isEmpty {
            SideClaimCard(
                title: "\(name) is paused",
                message: "The bed does nothing for \(name) until you turn it back on.",
                error: error,
                primary: "Turn on",
                isWorking: isWorking,
                onPrimary: { turnOn(pausing: []) }
            )
        } else {
            let place = SideClaimCard.place(others.count == 1 ? profile.sharedZone(with: others[0]) : .both)
            SideClaimCard(
                title: "\(name) is paused",
                message: "\(names) \(others.count == 1 ? "has" : "have") \(place). Turning \(name) on pauses \(names); their settings stay as they are.",
                error: error,
                primary: "Pause \(names) and turn on",
                isWorking: isWorking,
                onPrimary: { turnOn(pausing: others) }
            )
        }
    }

    /// The profile's name, told apart from another of the same name.
    private var name: String { snapshot.sentenceName(profile) }

    private func turnOn(pausing others: [Profile]) {
        var resumed = profile
        resumed.isPaused = false
        run { await store.claim(resumed, pausing: others) }
    }

    private func pause(_ target: Profile) {
        var paused = target
        paused.isPaused = true
        run { await store.claim(paused, pausing: []) }
    }

    private func run(_ work: @escaping () async -> String?) {
        isWorking = true
        error = nil
        Task {
            error = await work()
            isWorking = false
        }
    }
}
