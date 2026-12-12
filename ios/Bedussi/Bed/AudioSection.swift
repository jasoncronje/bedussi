import BedussiKit
import SwiftUI

/// The sound that is playing or will play, with play and, while playing, volume.
struct AudioSection: View {
    let snapshot: HubSnapshot
    let profile: Profile

    @Environment(BedStore.self) private var store

    var body: some View {
        let speaker = snapshot.speaker
        let shownID = speaker.playingID ?? profile.audio.soundID
        // An alarm tone plays during an alarm or its preview.
        let sound = (snapshot.soundscapes + snapshot.alarmTones).first { $0.id == shownID } ?? snapshot.soundscapes.first
        let isPlaying = speaker.playingID != nil
        Panel {
            SectionHeader(title: "Audio", route: .audio, status: snapshot.speakerIsOffline ? "Offline" : nil)
            HStack(spacing: 12) {
                if isPlaying {
                    Image(systemName: "waveform")
                        .font(.title3)
                        .foregroundStyle(Theme.ink)
                        .symbolEffect(.variableColor.iterative)
                        .transition(.opacity)
                        .accessibilityHidden(true)
                }
                VStack(alignment: .leading, spacing: 4) {
                    Text(sound?.name ?? "No sounds")
                        .font(.title3)
                        .foregroundStyle(Theme.ink)
                    Group {
                        if snapshot.speakerIsOffline {
                            Text("Speaker offline")
                        } else if let stopsAt = speaker.stopsAt, isPlaying {
                            Text("Stops \(stopsAt, format: .dateTime.hour().minute())")
                        } else if isPlaying {
                            Text("Playing")
                        } else if profile.audio.playsAtBedtime, store.playsAudioAtBedtime {
                            Text("Starts at bedtime")
                        } else {
                            Text("Off")
                        }
                    }
                    .font(.subheadline)
                    .foregroundStyle(Theme.dim)
                }
                Spacer()
                if let sound {
                    GlassKey(symbol: isPlaying ? "pause.fill" : "play.fill", label: isPlaying ? "Stop" : "Play \(sound.name)", size: 56) {
                        store.send(isPlaying ? .stopSound : .playSound(id: sound.id, minutes: profile.audio.timerMinutes))
                    }
                    .disabled(snapshot.speakerIsOffline)
                    .opacity(snapshot.speakerIsOffline ? 0.4 : 1)
                }
            }
            .padding(.bottom, 12)
            .animation(.easeOut(duration: 0.3), value: isPlaying)
        }
    }
}
