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
        }
    }
}
