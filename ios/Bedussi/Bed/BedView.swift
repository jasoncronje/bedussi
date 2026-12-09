import BedussiKit
import SwiftUI

/// Home. The temperature, the phases, the next alarm, then one plain list.
struct BedView: View {
    let snapshot: HubSnapshot
    let profile: Profile
    @Binding var isSwitching: Bool

    @AppStorage(SettingsKey.temperatureUnit) private var unit = TemperatureUnit.scale
    @State private var isPickingBedtime = false
    @Environment(BedStore.self) private var store

    private var state: SideState { snapshot.state(of: profile.zone) }

    var body: some View {
        TimelineView(.periodic(from: .now, by: 20)) { context in
            Screen {
                ProfileHeader(profile: profile, isSwitching: $isSwitching)
                if profile.isPaused {
                    Text("Paused: another profile has this side.")
                        .font(.footnote)
                        .foregroundStyle(Theme.warm)
                        .frame(maxWidth: .infinity, alignment: .leading)
                }
                TemperatureHero(profile: profile, state: state, limits: snapshot.limits)
                    .padding(.top, 36)
                PhaseStrip(profile: profile, active: profile.target(at: context.date)?.phase)
                    .padding(.top, 34)
                NextAlarmRow(profile: profile, now: context.date)
                    .padding(.top, 26)
                elevation
                audio
                tools(now: context.date)
            }
        }
        .background {
            LinearGradient(colors: [tint.opacity(0.28), .clear], startPoint: .top, endPoint: .center)
                .ignoresSafeArea()
                .background(Theme.background)
        }
        .sheet(isPresented: $isPickingBedtime) {
            TimeSheet(title: "Bedtime", time: profile.night.bedtime) { time in
                store.save(profile) { $0.night.bedtime = time }
            }
        }
    }

    private var tint: Color {
        guard state.isOn else { return .clear }
        return state.targetLevel > 0 ? Theme.warm : Theme.cool
    }

    private var elevation: some View {
        VStack(spacing: 0) {
            Hairline()
            HStack(alignment: .bottom) {
                VStack(alignment: .leading, spacing: 4) {
                    Caps("Elevation")
                    Segments(options: snapshot.presets.prefix(4).map { ($0.id, $0.name) }, selection: snapshot.currentPreset?.id) { id in
                        if let preset = snapshot.presets.first(where: { $0.id == id }) {
                            store.send(.moveBase(head: preset.head, feet: preset.feet))
                        }
                    }
                }
                NavigationLink(value: Route.elevation) {
                    RowValue()
                        .frame(minWidth: 44, minHeight: 44, alignment: .trailing)
                        .contentShape(.rect)
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Elevation settings")
            }
            .padding(.vertical, 13)
        }
    }

    private var audio: some View {
        let sound = snapshot.soundscapes.first { $0.id == (snapshot.speaker.playingID ?? profile.audio.soundID) } ?? snapshot.soundscapes.first
        let isPlaying = snapshot.speaker.playingID != nil
        return VStack(spacing: 0) {
            Hairline()
            HStack {
                NavigationLink(value: Route.audio) {
                    VStack(alignment: .leading, spacing: 6) {
                        Caps("Audio")
                        Text(sound?.name ?? "No sounds")
                            .font(.title3)
                            .foregroundStyle(Theme.ink)
                        Text(isPlaying ? "Playing" : profile.audio.playsAtBedtime ? "Starts at bedtime" : "Off")
                            .font(.footnote)
                            .foregroundStyle(Theme.dim)
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .contentShape(.rect)
                }
                .buttonStyle(.plain)
                if let sound {
                    Button {
                        store.send(isPlaying ? .stopSound : .playSound(id: sound.id, minutes: profile.audio.minutes))
                    } label: {
                        Image(systemName: isPlaying ? "stop.fill" : "play.fill")
                            .font(.title2)
                            .foregroundStyle(Theme.ink)
                            .frame(minWidth: 44, minHeight: 44, alignment: .trailing)
                            .contentShape(.rect)
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel(isPlaying ? "Stop" : "Play \(sound.name)")
                }
            }
            .padding(.vertical, 15)
        }
    }

    @ViewBuilder
    private func tools(now: Date) -> some View {
        Button {
            isPickingBedtime = true
        } label: {
            Row(title: "Bedtime") {
                RowValue(profile.night.bedtime.text)
            }
        }
        .buttonStyle(.plain)

        if let end = profile.napEndsAt {
            Button {
                store.send(.cancelNap(profileID: profile.id))
            } label: {
                Row(title: "Nap", subtitle: "Alarm \(Countdown.text(to: end, from: now))") {
                    Text("Cancel")
                }
            }
            .buttonStyle(.plain)
        } else {
            Button {
                store.send(.startNap(profileID: profile.id, minutes: 20))
            } label: {
                Row(title: "Nap", subtitle: "20 min, then an alarm") {
                    Text("Start")
                }
            }
            .buttonStyle(.plain)
        }

        if let until = state.coolFastUntil {
            Button {
                store.send(.setLevel(profile.zone, level: profile.target(at: now)?.level ?? 0))
                if profile.target(at: now) == nil {
                    store.send(.setPower(profile.zone, isOn: false))
                }
            } label: {
                Row(title: "Cool fast", subtitle: "Ends \(Countdown.text(to: until, from: now))") {
                    Text("Stop")
                }
            }
            .buttonStyle(.plain)
        } else {
            Button {
                store.send(.coolFast(profile.zone, minutes: 30))
            } label: {
                Row(title: "Cool fast", subtitle: "Coldest for 30 min") {
                    Text("Start")
                }
            }
            .buttonStyle(.plain)
        }

        Toggle(isOn: Binding(get: { profile.isAway }, set: { isAway in store.save(profile) { $0.isAway = isAway } })) {
            Row(title: "Away", subtitle: "Pauses temperature, alarms and audio")
        }
        .toggleStyle(.flat)
        .overlay(alignment: .top) {
            Hairline()
        }
    }
}
