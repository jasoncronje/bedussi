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
            Screen(isClear: true) {
                ProfileHeader(profile: profile, isSwitching: $isSwitching)
                if profile.isPaused {
                    Text("Paused: another profile has this side.")
                        .font(.footnote)
                        .foregroundStyle(Theme.warm)
                        .frame(maxWidth: .infinity, alignment: .leading)
                }
                TemperatureHero(profile: profile, state: state, limits: snapshot.limits)
                    .padding(.top, 20)
                PhaseStrip(profile: profile, active: profile.target(at: context.date)?.phase)
                    .padding(.top, 26)
                NextAlarmRow(profile: profile, now: context.date)
                    .padding(.top, 12)
                elevation
                audio
                tools(now: context.date)
            }
        }
        .background {
            LivingBackground(tint: tint)
        }
        .toolbarVisibility(.hidden, for: .navigationBar)
        .sheet(isPresented: $isPickingBedtime) {
            TimeSheet(title: "Bedtime", time: profile.night.bedtime) { time in
                store.save(profile) { $0.night.bedtime = time }
            }
        }
    }

    private var tint: Color {
        guard state.isOn else { return Theme.faint.opacity(0.5) }
        return state.targetLevel > 0 ? Theme.warm : Theme.cool
    }

    private var elevation: some View {
        VStack(spacing: 10) {
            Hairline()
            HStack {
                Label("Elevation", systemImage: "bed.double")
                    .font(.subheadline.weight(.semibold))
                    .foregroundStyle(Theme.elevation)
                Spacer()
                NavigationLink(value: Route.elevation) {
                    RowValue()
                        .frame(minWidth: 44, minHeight: 32, alignment: .trailing)
                        .contentShape(.rect)
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Elevation settings")
            }
            PresetPicker(snapshot: snapshot) { preset in
                store.send(.moveBase(head: preset.head, feet: preset.feet))
            }
        }
        .padding(.bottom, 12)
    }

    private var audio: some View {
        let sound = snapshot.soundscapes.first { $0.id == (snapshot.speaker.playingID ?? profile.audio.soundID) } ?? snapshot.soundscapes.first
        let isPlaying = snapshot.speaker.playingID != nil
        return VStack(spacing: 0) {
            Hairline()
            HStack(spacing: 12) {
                NavigationLink(value: Route.audio) {
                    HStack(spacing: 12) {
                        Image(systemName: "waveform")
                            .font(.title2)
                            .foregroundStyle(Theme.audio)
                            .symbolEffect(.variableColor.iterative, isActive: isPlaying)
                            .frame(width: 28)
                        VStack(alignment: .leading, spacing: 2) {
                            Text(sound?.name ?? "No sounds")
                                .font(.title3.weight(.medium))
                                .foregroundStyle(Theme.ink)
                            if isPlaying || profile.audio.playsAtBedtime {
                                Label(isPlaying ? "Playing" : profile.night.bedtime.text, systemImage: isPlaying ? "speaker.wave.2.fill" : "moon.fill")
                                    .font(.footnote)
                                    .foregroundStyle(Theme.dim)
                            }
                        }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .contentShape(.rect)
                }
                .buttonStyle(.plain)
                if let sound {
                    Button {
                        store.send(isPlaying ? .stopSound : .playSound(id: sound.id, minutes: profile.audio.minutes))
                    } label: {
                        Image(systemName: isPlaying ? "pause.fill" : "play.fill")
                            .font(.title2)
                            .contentTransition(.symbolEffect(.replace))
                            .foregroundStyle(Theme.audio)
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
            Row(title: "Bedtime", icon: "moon.fill", tint: Theme.nap) {
                RowValue(profile.night.bedtime.text)
            }
        }
        .buttonStyle(.plain)

        if let end = profile.napEndsAt {
            Button {
                store.send(.cancelNap(profileID: profile.id))
            } label: {
                Row(title: "Nap", subtitle: "Alarm \(Countdown.text(to: end, from: now))", icon: "zzz", tint: Theme.nap) {
                    Image(systemName: "stop.fill")
                        .foregroundStyle(Theme.nap)
                        .accessibilityLabel("Cancel")
                }
            }
            .buttonStyle(.plain)
        } else {
            Button {
                store.send(.startNap(profileID: profile.id, minutes: 20))
            } label: {
                Row(title: "Nap", subtitle: "20 min", icon: "zzz", tint: Theme.nap) {
                    Image(systemName: "play.fill")
                        .foregroundStyle(Theme.nap)
                        .accessibilityLabel("Start")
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
                Row(title: "Cool fast", subtitle: "Ends \(Countdown.text(to: until, from: now))", icon: "wind.snow", tint: Theme.cool) {
                    Image(systemName: "stop.fill")
                        .foregroundStyle(Theme.cool)
                        .accessibilityLabel("Stop")
                }
            }
            .buttonStyle(.plain)
        } else {
            Button {
                store.send(.coolFast(profile.zone, minutes: 30))
            } label: {
                Row(title: "Cool fast", subtitle: "30 min", icon: "wind.snow", tint: Theme.cool) {
                    Image(systemName: "play.fill")
                        .foregroundStyle(Theme.cool)
                        .accessibilityLabel("Start")
                }
            }
            .buttonStyle(.plain)
        }

        Toggle(isOn: Binding(get: { profile.isAway }, set: { isAway in store.save(profile) { $0.isAway = isAway } })) {
            Row(title: "Away", icon: "airplane", tint: profile.isAway ? Theme.warm : Theme.dim)
        }
        .toggleStyle(FlatToggleStyle(tint: Theme.warm))
        .overlay(alignment: .top) {
            Hairline()
        }
    }
}
