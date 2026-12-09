import BedussiKit
import SwiftUI

/// Play a sound now, and choose what starts at bedtime.
struct AudioView: View {
    let snapshot: HubSnapshot
    let profile: Profile

    @Environment(BedStore.self) private var store

    private var shownID: String? {
        snapshot.speaker.playingID ?? profile.audio.soundID ?? snapshot.soundscapes.first?.id
    }

    var body: some View {
        let speaker = snapshot.speaker
        let isPlaying = speaker.playingID != nil
        Screen {
            ScreenHeader(title: "Audio")
            HStack {
                Image(systemName: "waveform")
                    .font(.largeTitle)
                    .foregroundStyle(Theme.audio)
                    .symbolEffect(.variableColor.iterative, isActive: isPlaying)
                    .accessibilityHidden(true)
                VStack(alignment: .leading, spacing: 6) {
                    Text(snapshot.soundscapes.first { $0.id == shownID }?.name ?? "No sounds")
                        .font(.title.weight(.light))
                        .foregroundStyle(Theme.ink)
                    Group {
                        if let stopsAt = speaker.stopsAt, isPlaying {
                            Text("Playing · stops at \(stopsAt, format: .dateTime.hour().minute())")
                        } else {
                            Text(isPlaying ? "Playing" : "Stopped")
                        }
                    }
                    .font(.footnote)
                    .foregroundStyle(Theme.dim)
                }
                Spacer()
                Button {
                    if isPlaying {
                        store.send(.stopSound)
                    } else if let shownID {
                        store.send(.playSound(id: shownID, minutes: profile.audio.minutes))
                    }
                } label: {
                    Image(systemName: isPlaying ? "pause.fill" : "play.fill")
                        .font(.title)
                        .contentTransition(.symbolEffect(.replace))
                        .foregroundStyle(Theme.audio)
                        .frame(minWidth: 44, minHeight: 44, alignment: .trailing)
                        .contentShape(.rect)
                }
                .buttonStyle(.plain)
                .accessibilityLabel(isPlaying ? "Stop" : "Play")
            }
            .padding(.top, 18)
            FlatSlider(label: "Volume", value: Double(speaker.volume), range: 0...100, tint: Theme.audio) { store.send(.setVolume(Int($0))) }
                .padding(.bottom, 6)

            ForEach(snapshot.soundscapes) { sound in
                Button {
                    store.send(.playSound(id: sound.id, minutes: profile.audio.minutes))
                } label: {
                    Row(title: sound.name, icon: sound.icon, tint: sound.id == speaker.playingID ? Theme.audio : Theme.dim) {
                        if sound.id == speaker.playingID {
                            Image(systemName: "speaker.wave.2.fill")
                                .foregroundStyle(Theme.audio)
                                .symbolEffect(.variableColor.iterative)
                                .accessibilityLabel("Playing")
                        }
                    }
                }
                .buttonStyle(.plain)
            }
            Menu {
                ForEach([15, 30, 45, 60, 120], id: \.self) { minutes in
                    Button(Countdown.minutesText(minutes)) {
                        store.save(profile) { $0.audio.minutes = minutes }
                    }
                }
            } label: {
                Row(title: "Stop after", icon: "timer") {
                    RowValue(Countdown.minutesText(profile.audio.minutes))
                }
            }
            .buttonStyle(.plain)

            SectionLabel("By itself")
            Toggle(isOn: Binding(get: { profile.audio.playsAtBedtime }, set: { isOn in
                store.save(profile) {
                    $0.audio.playsAtBedtime = isOn
                    if $0.audio.soundID == nil { $0.audio.soundID = shownID }
                }
            })) {
                Row(title: "At bedtime", subtitle: profile.audio.playsAtBedtime ? profile.night.bedtime.text : nil, icon: "moon.fill", tint: Theme.nap)
            }
            .toggleStyle(FlatToggleStyle(tint: Theme.audio))
            .overlay(alignment: .top) { Hairline() }
            if profile.audio.playsAtBedtime {
                Menu {
                    ForEach(snapshot.soundscapes) { sound in
                        Button(sound.name) {
                            store.save(profile) { $0.audio.soundID = sound.id }
                        }
                    }
                } label: {
                    Row(title: "Plays", icon: "waveform", tint: Theme.audio) {
                        RowValue(snapshot.soundscapes.first { $0.id == profile.audio.soundID }?.name ?? "Choose")
                    }
                }
                .buttonStyle(.plain)
            }

        }
    }
}
