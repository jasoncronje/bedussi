import BedussiKit
import SwiftUI

enum BedtimeStyle {
    static let ground = Color(red: 0.05, green: 0.063, blue: 0.098)
    static let panel = Color(red: 0.106, green: 0.125, blue: 0.176)
    static let accent = Color(red: 0.65, green: 0.79, blue: 1)
}

extension View {
    func bedtimePanel() -> some View {
        padding(.horizontal, 16)
            .background(BedtimeStyle.panel, in: .rect(cornerRadius: 20))
    }
}

enum BedtimeSetting: String, Identifiable {
    case temperature = "Temperature"
    case elevation = "Elevation"
    case audio = "Audio"

    var id: Self { self }

    @ViewBuilder var icon: some View {
        switch self {
        case .temperature: Image(systemName: "thermometer.medium").foregroundStyle(.cyan)
        case .elevation: Image(systemName: "bed.double").foregroundStyle(.indigo.mix(with: .white, by: 0.5))
        case .audio: Image(systemName: "waveform").foregroundStyle(.mint)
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

struct BedtimeDays: View {
    let selection: Set<Weekday>
    let multiple: Bool
    let select: (Weekday) -> Void

    var body: some View {
        HStack(spacing: 0) {
            ForEach(Weekday.ordered()) { day in
                let active = selection.contains(day)
                Button { select(day) } label: {
                    Text(multiple ? String(day.shortName().prefix(2)) : day.shortName())
                        .font(.subheadline.weight(.semibold))
                        .lineLimit(1)
                        .minimumScaleFactor(0.65)
                        .foregroundStyle(active ? BedtimeStyle.ground : Color.white.opacity(0.88))
                        .frame(maxWidth: .infinity, minHeight: 44)
                        .background {
                            Circle()
                                .fill(active ? BedtimeStyle.accent : (multiple ? BedtimeStyle.panel : .clear))
                                .padding(2)
                        }
                        .contentShape(.rect)
                }
                .buttonStyle(.plain)
                .accessibilityLabel(day.name())
                .accessibilityAddTraits(active ? .isSelected : [])
            }
        }
        .sensoryFeedback(.selection, trigger: selection)
    }
}

/// Fixed star and ridge positions keep the landscape still as the selected night changes.
struct BedtimeSky: View {
    var body: some View {
        Canvas { context, size in
            let width = size.width
            let height = size.height
            let moon = CGPoint(x: width * 0.78, y: height * 0.6)
            var seed: UInt64 = 12
            func random() -> CGFloat {
                seed = seed * 16807 % 2147483647
                return CGFloat(seed) / 2147483647
            }
            let sky = Path(CGRect(origin: .zero, size: size))
            context.fill(sky, with: .linearGradient(Gradient(colors: [
                BedtimeStyle.ground, Color(red: 0.13, green: 0.2, blue: 0.38),
                Color(red: 0.32, green: 0.41, blue: 0.67), Color(red: 0.72, green: 0.55, blue: 0.65)
            ]), startPoint: .zero, endPoint: CGPoint(x: 0, y: height * 0.85)))
            for _ in 0..<120 {
                let star = CGRect(x: random() * width, y: random() * height * 0.8, width: 1.6, height: 1.6)
                context.fill(Path(ellipseIn: star), with: .color(.white.opacity(random() * 0.8)))
            }
            let cream = Color(red: 1, green: 0.94, blue: 0.8)
            context.fill(sky, with: .radialGradient(Gradient(colors: [cream.opacity(0.35), .clear]),
                                                   center: moon, startRadius: 22, endRadius: 100))
            context.fill(Path(ellipseIn: CGRect(x: moon.x - 26, y: moon.y - 26, width: 52, height: 52)), with: .color(cream))

            let ridges = [
                Color(red: 0.27, green: 0.32, blue: 0.51), Color(red: 0.19, green: 0.24, blue: 0.41),
                Color(red: 0.11, green: 0.16, blue: 0.28), BedtimeStyle.ground
            ]
            for (layer, color) in ridges.enumerated() {
                var ridge = Path()
                ridge.move(to: CGPoint(x: 0, y: height))
                var noise: CGFloat = 0
                for x in stride(from: CGFloat.zero, through: width + 1, by: 1) {
                    noise = noise * 0.93 + random() * 2 - 1
                    let slope = height * 0.8 + CGFloat(layer) * 18 - (x / width - 0.5) * 70
                    let y = slope + 13 * sin(x * 0.029 + CGFloat(layer * 2)) + noise
                    ridge.addLine(to: CGPoint(x: x, y: y))
                    if layer >= 2 && random() < 0.32 {
                        let tree = random() * (layer == 3 ? 22 : 10)
                        ridge.addLine(to: CGPoint(x: x + 2, y: y - tree))
                        ridge.addLine(to: CGPoint(x: x + 4, y: y))
                    }
                }
                ridge.addLine(to: CGPoint(x: width, y: height))
                context.fill(ridge, with: .color(color))
            }
            context.fill(sky, with: .linearGradient(Gradient(colors: [BedtimeStyle.ground.opacity(0.9), .clear]),
                                                    startPoint: .zero, endPoint: CGPoint(x: width * 0.74, y: 0)))
        }
        .mask(LinearGradient(stops: [.init(color: .white, location: 0.84), .init(color: .clear, location: 1)],
                             startPoint: .top, endPoint: .bottom))
        .accessibilityHidden(true)
    }
}
