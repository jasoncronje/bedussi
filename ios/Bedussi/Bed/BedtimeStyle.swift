import BedussiKit
import SwiftUI

enum BedtimeSetting: String {
    case temperature = "Temperature"
    case elevation = "Elevation"
    case audio = "Audio"

    @ViewBuilder var icon: some View {
        switch self {
        case .temperature: Image(systemName: "thermometer.medium").foregroundStyle(Theme.cool)
        case .elevation: Image(systemName: "bed.double").foregroundStyle(Theme.night)
        case .audio: Image(systemName: "waveform").foregroundStyle(.teal)
        }
    }
}

extension HubSnapshot {
    func presetTitle(_ id: UUID?) -> String {
        guard let id else { return "No move" }
        return presets.first { $0.id == id }?.name ?? "Unavailable"
    }

    func audioTitle(_ audio: BedtimeRoutine.Audio?) -> String {
        guard let audio else { return "Off" }
        let name = soundName(audio.soundID) ?? audio.soundID.capitalized
        let duration = audio.minutes == 0 ? "No timer" : Span.text(minutes: audio.minutes)
        return "\(name) · \(duration)"
    }
}

struct BedtimeClock: View {
    let time: TimeOfDay

    var body: some View {
        var text = time.date(on: .now).formatted(.dateTime.hour().minute().attributedStyle)
        for run in text.runs where run.dateField == .amPM {
            text[run.range].font = .system(size: 22, weight: .medium)
        }
        return Text(text)
            .font(.system(size: 64, weight: .medium))
            .tracking(-1.5)
            .lineLimit(1)
            .minimumScaleFactor(0.6)
    }
}
