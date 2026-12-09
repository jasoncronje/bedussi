import BedussiKit
import SwiftUI

/// A round temperature control. Drag the ring, or use VoiceOver's adjust gesture.
struct TemperatureDial: View {
    let level: Int
    let currentLevel: Int
    let isOn: Bool
    let limits: TemperatureLimits
    let unit: TemperatureUnit
    /// Called with a snapped level while the finger moves.
    let onDrag: (Int) -> Void
    /// Called with the final level when the finger lifts.
    let onCommit: (Int) -> Void

    @State private var diameter = 0.0

    private static let lineWidth = 24.0

    private var span: Double {
        Double(max(limits.maxLevel - limits.minLevel, 1))
    }

    private var fraction: Double {
        Double(level - limits.minLevel) / span
    }

    private var thumbOffset: CGSize {
        let angle = Angle.degrees(DialArc.startDegrees + DialArc.sweepDegrees * fraction).radians
        return CGSize(width: cos(angle) * diameter / 2, height: sin(angle) * diameter / 2)
    }

    private var gradient: AngularGradient {
        AngularGradient(
            colors: [.blue, .cyan, .mint, .yellow, .orange, .red],
            center: .center,
            startAngle: .degrees(DialArc.startDegrees),
            endAngle: .degrees(DialArc.startDegrees + DialArc.sweepDegrees)
        )
    }

    private var statusText: String {
        if !isOn {
            String(localized: "Off")
        } else if currentLevel == level {
            String(localized: "Holding")
        } else if currentLevel < level {
            String(localized: "Warming · now \(unit.formatted(level: currentLevel))")
        } else {
            String(localized: "Cooling · now \(unit.formatted(level: currentLevel))")
        }
    }

    var body: some View {
        let stroke = StrokeStyle(lineWidth: Self.lineWidth, lineCap: .round)

        ZStack {
            DialArc(fraction: 1)
                .stroke(.quaternary, style: stroke)
            DialArc(fraction: fraction)
                .stroke(gradient, style: stroke)
            Circle()
                .fill(.white)
                .shadow(radius: 3, y: 1)
                .frame(width: Self.lineWidth + 6, height: Self.lineWidth + 6)
                .offset(thumbOffset)

            VStack(spacing: 4) {
                Text(unit.formatted(level: level))
                    .font(.system(.largeTitle, design: .rounded, weight: .semibold))
                    .monospacedDigit()
                    .contentTransition(.numericText(value: Double(level)))
                Text(statusText)
                    .font(.subheadline)
                    .foregroundStyle(.secondary)
            }
        }
        .aspectRatio(1, contentMode: .fit)
        .onGeometryChange(for: Double.self) { proxy in
            proxy.size.width
        } action: { width in
            diameter = width
        }
        .contentShape(.circle)
        .gesture(drag)
        .padding(Self.lineWidth / 2)
        .saturation(isOn ? 1 : 0)
        .opacity(isOn ? 1 : 0.6)
        .animation(.snappy, value: level)
        .animation(.default, value: isOn)
        .accessibilityElement()
        .accessibilityLabel("Temperature")
        .accessibilityValue("\(unit.formatted(level: level)), \(statusText)")
        .accessibilityAdjustableAction { direction in
            let steps = direction == .increment ? 1 : -1
            onCommit(unit.stepped(level: level, by: steps, limits: limits))
        }
    }

    private var drag: some Gesture {
        DragGesture(minimumDistance: 0)
            .onChanged { value in
                if let dragged = draggedLevel(at: value.location) {
                    onDrag(dragged)
                }
            }
            .onEnded { value in
                onCommit(draggedLevel(at: value.location) ?? level)
            }
    }

    /// The level under a touch, or nil when the touch would jump across the gap at the bottom.
    private func draggedLevel(at point: CGPoint) -> Int? {
        let radius = diameter / 2
        let degrees = Angle.radians(atan2(point.y - radius, point.x - radius)).degrees
        let along = (degrees - DialArc.startDegrees + 720).truncatingRemainder(dividingBy: 360)
        let gap = 360 - DialArc.sweepDegrees
        let touched = along <= DialArc.sweepDegrees
            ? along / DialArc.sweepDegrees
            : (along - DialArc.sweepDegrees < gap / 2 ? 1 : 0)
        guard abs(touched - fraction) < 0.5 else { return nil }
        let raw = limits.minLevel + Int((touched * span).rounded())
        return unit.snapped(level: raw, limits: limits)
    }
}
