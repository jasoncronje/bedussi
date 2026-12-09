import SwiftUI

/// A side view of the Base: head on the left, feet on the right, each raised by its angle.
nonisolated struct BaseGlyph: Shape {
    var head: Double
    var feet: Double

    var animatableData: AnimatablePair<Double, Double> {
        get { AnimatablePair(head, feet) }
        set {
            head = newValue.first
            feet = newValue.second
        }
    }

    func path(in rect: CGRect) -> Path {
        let hinge1 = CGPoint(x: rect.minX + rect.width * 0.42, y: rect.maxY)
        let hinge2 = CGPoint(x: rect.minX + rect.width * 0.62, y: rect.maxY)
        let headLength = rect.width * 0.42
        let feetLength = rect.width * 0.38
        let headAngle = head * .pi / 180
        let feetAngle = feet * .pi / 180
        var path = Path()
        path.move(to: CGPoint(x: hinge1.x - headLength * cos(headAngle), y: hinge1.y - headLength * sin(headAngle)))
        path.addLine(to: hinge1)
        path.addLine(to: hinge2)
        path.addLine(to: CGPoint(x: hinge2.x + feetLength * cos(feetAngle), y: hinge2.y - feetLength * sin(feetAngle)))
        return path
    }
}
