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
            if snapshot.speakerIsOffline {
                OfflineNote(text: "The speaker is offline. Check that the Base has power.")
            }
            Panel {
            HStack {
                VStack(alignment: .leading, spacing: 4) {
                    Text(shownID.flatMap(snapshot.soundName) ?? "No sounds")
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
                        store.send(.playSound(id: shownID, minutes: profile.audio.timerMinutes))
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
            .padding(.top, 20)
            .padding(.bottom, 4)
            Menu {
                Picker("Stop after", selection: Binding(get: { profile.audio.minutes }, set: { minutes in store.save(profile) { $0.audio.minutes = minutes } })) {
                    ForEach([15, 30, 45, 60, 120, 0], id: \.self) { minutes in
                        Text(Countdown.stopAfterText(minutes)).tag(minutes)
                    }
                }
            } label: {
                Row(title: "Stop after") {
                    RowValue(Countdown.stopAfterText(profile.audio.minutes))
                }
            }
            .buttonStyle(.plain)
            }
            .disabled(snapshot.speakerIsOffline)
            .opacity(snapshot.speakerIsOffline ? 0.4 : 1)

            SectionLabel("Sounds")
            Panel {
            ForEach(snapshot.soundscapes) { sound in
                let isOn = sound.id == speaker.playingID
                Button {
                    store.send(.playSound(id: sound.id, minutes: profile.audio.timerMinutes))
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
                .disabled(snapshot.speakerIsOffline)
            }
            }

            if store.playsAudioAtBedtime {
                SectionLabel("Automatic")
                Panel {
                SwitchRow(isOn: Binding(get: { profile.audio.playsAtBedtime }, set: { isOn in
                    store.save(profile) {
                        $0.audio.playsAtBedtime = isOn
                        if $0.audio.soundID == nil { $0.audio.soundID = shownID }
                    }
                }), title: "Play at bedtime", showsLine: false)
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
