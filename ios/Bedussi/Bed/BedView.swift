import BedussiKit
import SwiftUI

/// Home. Temperature, the next alarm, then Elevation, Audio and a short list.
struct BedView: View {
    let snapshot: HubSnapshot
    let profile: Profile

    /// The target level just set, before the hub confirms it.
    @State private var pendingLevel: Int?
    @State private var isPickingBedtime = false
    @State private var starts = 0
    @Environment(BedStore.self) private var store
    @Environment(\.horizontalSizeClass) private var sizeClass

    private var state: SideState { snapshot.state(of: profile.zone) }

    var body: some View {
        TimelineView(.periodic(from: .now, by: 20)) { context in
            let isWide = sizeClass == .regular
            Screen(isClear: true, maxWidth: isWide ? 920 : 560) {
                if isWide {
                    HStack(alignment: .top, spacing: 16) {
                        VStack(spacing: 12) {
                            TemperatureSection(profile: profile, state: state, limits: snapshot.limits, now: context.date, pending: $pendingLevel)
                            ProfileClaimSection(profile: profile, snapshot: snapshot)
                            toolsPanel(now: context.date)
                        }
                        .frame(maxWidth: .infinity)
                        panels(now: context.date, showsTools: false)
                            .frame(maxWidth: .infinity)
                    }
                    .padding(.top, 8)
                } else {
                    VStack(spacing: 24) {
                        TemperatureSection(profile: profile, state: state, limits: snapshot.limits, now: context.date, pending: $pendingLevel)
                        ProfileClaimSection(profile: profile, snapshot: snapshot)
                        panels(now: context.date, showsTools: true)
                    }
                    .padding(.top, 8)
                }
            }
        }
        .background {
            Ground(mood: state.isOn ? .temperature(pendingLevel ?? state.targetLevel, limits: snapshot.limits) : .off)
        }
        .modifier(ProfileToolbar(snapshot: snapshot, profile: profile))
        .sensoryFeedback(.success, trigger: starts)
        .sheet(isPresented: $isPickingBedtime) {
            TimeSheet(title: "Bedtime", time: profile.night.bedtime) { time in
                store.save(profile) { $0.night.bedtime = time }
            }
        }
    }

    private func panels(now: Date, showsTools: Bool) -> some View {
        VStack(spacing: 12) {
            AlarmSection(snapshot: snapshot, profile: profile, now: now)
            if !snapshot.presets.isEmpty {
                Panel {
                    SectionHeader(title: "Elevation", route: .elevation)
                    Hairline()
                    PresetPicker(snapshot: snapshot) { preset in
                        store.send(.moveBase(head: preset.head, feet: preset.feet))
                    }
                    .padding(.vertical, 16)
                }
            }
            if !snapshot.soundscapes.isEmpty {
                AudioSection(snapshot: snapshot, profile: profile)
            }
            if showsTools {
                toolsPanel(now: now)
            }
        }
    }

    private func toolsPanel(now: Date) -> some View {
        Panel {
            tools(now: now)
        }
        .buttonStyle(ActionStyle())
    }

    @ViewBuilder
    private func tools(now: Date) -> some View {
        Button {
            isPickingBedtime = true
        } label: {
            Row(title: "Bedtime", showsLine: false) {
                RowValue(profile.night.bedtime.text)
            }
        }
        .buttonStyle(.plain)

        if let end = profile.napEndsAt {
            Row(title: "Nap", subtitle: "Alarm \(Countdown.text(to: end, from: now))") {
                Button("Stop") {
                    store.send(.cancelNap(profileID: profile.id))
                }
            }
        } else {
            Row(title: "Nap", subtitle: "20 min, then an alarm") {
                Button("Start") {
                    store.send(.startNap(profileID: profile.id, minutes: 20))
                    starts += 1
                }
                .disabled(!profile.isRunning || !store.canControl)
            }
        }

        if let until = state.coolFastUntil {
            Row(title: "Cool fast", subtitle: "Ends \(Countdown.text(to: until, from: now))") {
                Button("Stop") {
                    store.send(.setLevel(profile.zone, level: profile.target(at: now)?.level ?? 0))
                    if profile.target(at: now) == nil {
                        store.send(.setPower(profile.zone, isOn: false))
                    }
                }
            }
        } else {
            Row(title: "Cool fast", subtitle: "Coldest for 30 min") {
                Button("Start") {
                    store.send(.coolFast(profile.zone, minutes: 30))
                    starts += 1
                }
                .disabled(!profile.isRunning || !store.canControl)
            }
        }

        Toggle(isOn: Binding(get: { profile.isAway }, set: { isAway in store.save(profile) { $0.isAway = isAway } })) {
            Row(title: "Away", subtitle: "Pauses everything", showsLine: false)
        }
        .tint(Theme.cool)
        .overlay(alignment: .top) {
            Hairline()
        }
    }
}
