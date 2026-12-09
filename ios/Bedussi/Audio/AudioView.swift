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
        Screen(title: "Audio") {
            Panel {
            HStack {
                VStack(alignment: .leading, spacing: 4) {
                    Text(snapshot.soundscapes.first { $0.id == shownID }?.name ?? "No sounds")
                        .font(.title.weight(.light))
                        .foregroundStyle(Theme.ink)
                    Group {
                        if let stopsAt = speaker.stopsAt, isPlaying {
                            Text("Stops \(stopsAt, format: .dateTime.hour().minute())")
                        } else {
                            Text(isPlaying ? "Playing" : "Stopped")
                        }
                    }
                    .font(.subheadline)
                    .foregroundStyle(Theme.dim)
                }
                Spacer()
                GlassKey(symbol: isPlaying ? "pause.fill" : "play.fill", label: isPlaying ? "Stop" : "Play", size: 52) {
                    if isPlaying {
                        store.send(.stopSound)
                    } else if let shownID {
                        store.send(.playSound(id: shownID, minutes: profile.audio.minutes))
                    }
                }
            }
            .padding(.top, 12)
            HStack(spacing: 12) {
                Image(systemName: "speaker.fill")
                CommitSlider(label: "Volume", value: Double(speaker.volume), range: 0...100) { store.send(.setVolume(Int($0))) }
                Image(systemName: "speaker.wave.3.fill")
            }
            .font(.footnote)
            .foregroundStyle(Theme.dim)
            .padding(.vertical, 20)
            }

            SectionLabel("Sounds")
            Panel {
            ForEach(snapshot.soundscapes) { sound in
                let isOn = sound.id == speaker.playingID
                Button {
                    store.send(.playSound(id: sound.id, minutes: profile.audio.minutes))
                } label: {
                    Row(title: sound.name, showsLine: sound.id != snapshot.soundscapes.first?.id) {
                        if isOn {
                            Image(systemName: "waveform")
                                .foregroundStyle(Theme.ink)
                                .symbolEffect(.variableColor.iterative)
                                .accessibilityLabel("Playing")
                        }
                    }
                }
                .buttonStyle(.plain)
            }
            Menu {
                Picker("Stop after", selection: Binding(get: { profile.audio.minutes }, set: { minutes in store.save(profile) { $0.audio.minutes = minutes } })) {
                    ForEach([15, 30, 45, 60, 120], id: \.self) { minutes in
                        Text(Countdown.minutesText(minutes)).tag(minutes)
                    }
                }
            } label: {
                Row(title: "Stop after") {
                    RowValue(Countdown.minutesText(profile.audio.minutes))
                }
            }
            .buttonStyle(.plain)
            }

            if store.playsAudioAtBedtime {
                SectionLabel("Automatic")
                Panel {
                Toggle(isOn: Binding(get: { profile.audio.playsAtBedtime }, set: { isOn in
                    store.save(profile) {
                        $0.audio.playsAtBedtime = isOn
                        if $0.audio.soundID == nil { $0.audio.soundID = shownID }
                    }
                })) {
                    Row(title: "Play at bedtime", showsLine: false)
                }
                .tint(Theme.cool)
                if profile.audio.playsAtBedtime {
                    Menu {
                        Picker("Plays", selection: Binding(get: { profile.audio.soundID }, set: { id in store.save(profile) { $0.audio.soundID = id } })) {
                            ForEach(snapshot.soundscapes) { sound in
                                Text(sound.name).tag(Optional(sound.id))
                            }
                        }
                    } label: {
                        Row(title: "Plays") {
                            RowValue(snapshot.soundscapes.first { $0.id == profile.audio.soundID }?.name ?? "Choose")
                        }
                    }
                    .buttonStyle(.plain)
                }
                }
            }
        }
    }
}
