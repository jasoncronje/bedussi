import SwiftUI

/// Part of a 270° arc that starts bottom-left and runs clockwise.
nonisolated struct DialArc: Shape {
    static let startDegrees = 135.0
    static let sweepDegrees = 270.0

    var fraction: Double

    var animatableData: Double {
        get { fraction }
        set { fraction = newValue }
    }

    func path(in rect: CGRect) -> Path {
        var path = Path()
        path.addArc(
            center: CGPoint(x: rect.midX, y: rect.midY),
            radius: min(rect.width, rect.height) / 2,
            startAngle: .degrees(Self.startDegrees),
            endAngle: .degrees(Self.startDegrees + Self.sweepDegrees * min(max(fraction, 0), 1)),
            clockwise: false
        )
        return path
    }
}
