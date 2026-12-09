import BedussiKit
import SwiftUI

/// Soundscapes, the sleep timer and volume.
struct SoundView: View {
    let snapshot: HubSnapshot

    @Environment(BedStore.self) private var store
    @State private var timerMinutes = 30
    @State private var volume = 0.0
    @State private var isEditingVolume = false

    private var speaker: SpeakerState {
        snapshot.speaker
    }

    private var playing: Soundscape? {
        snapshot.soundscapes.first { $0.id == speaker.playingID }
    }

    var body: some View {
        NavigationStack {
            List {
                if let playing {
                    Section("Now playing") {
                        HStack {
                            Label(playing.name, systemImage: playing.symbol)
                                .symbolEffect(.variableColor.iterative, options: .repeat(.continuous))
                            Spacer()
                            if let stopsAt = speaker.stopsAt {
                                Text(timerInterval: Date.now...max(stopsAt, .now), countsDown: true)
                                    .monospacedDigit()
                                    .foregroundStyle(.secondary)
                            }
                            Button("Stop", systemImage: "stop.fill") {
                                store.send(.stopSound)
                            }
                            .labelStyle(.iconOnly)
                            .buttonStyle(.bordered)
                            .buttonBorderShape(.circle)
                        }
                    }
                }

                Section("Soundscapes") {
                    ForEach(snapshot.soundscapes) { sound in
                        Button {
                            store.send(.playSound(id: sound.id, minutes: timerMinutes == 0 ? nil : timerMinutes))
                        } label: {
                            HStack {
                                Label(sound.name, systemImage: sound.symbol)
                                Spacer()
                                if sound.id == speaker.playingID {
                                    Image(systemName: "checkmark")
                                        .foregroundStyle(.tint)
                                        .accessibilityLabel("Playing")
                                }
                            }
                        }
                        .foregroundStyle(.primary)
                    }
                    Picker("Sleep timer", selection: $timerMinutes) {
                        Text("Off").tag(0)
                        ForEach([15, 30, 45, 60, 90], id: \.self) { minutes in
                            Text("\(minutes) min").tag(minutes)
                        }
                    }
                }

                Section("Volume") {
                    Slider(value: $volume, in: 0...100, step: 1) {
                        Text("Volume")
                    } minimumValueLabel: {
                        Image(systemName: "speaker.fill")
                    } maximumValueLabel: {
                        Image(systemName: "speaker.wave.3.fill")
                    } onEditingChanged: { editing in
                        isEditingVolume = editing
                        if !editing {
                            store.send(.setVolume(Int(volume)))
                        }
                    }
                }
            }
            .navigationTitle("Sound")
            .onChange(of: speaker.volume, initial: true) {
                if !isEditingVolume { volume = Double(speaker.volume) }
            }
            .sensoryFeedback(.selection, trigger: speaker.playingID)
        }
    }
}
