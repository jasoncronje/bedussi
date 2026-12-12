import BedussiKit
import SwiftUI

enum BedtimeSetting: String {
    case temperature = "Temperature"
    case elevation = "Elevation"
    case audio = "Audio"
}

extension HubSnapshot {
    func presetTitle(_ id: UUID?) -> String {
        guard let id else { return "No move" }
        return presets.first { $0.id == id }?.name ?? "Unavailable"
    }

    func bedtimeSoundName(_ audio: BedtimeRoutine.Audio?) -> String {
        guard let audio else { return "Off" }
        return soundName(audio.soundID) ?? audio.soundID.capitalized
    }

    func audioTitle(_ audio: BedtimeRoutine.Audio?) -> String {
        guard let audio else { return "Off" }
        let name = bedtimeSoundName(audio)
        let duration = audio.minutes == 0 ? "No timer" : Span.text(minutes: audio.minutes)
        return "\(name) · \(duration)"
    }
}
