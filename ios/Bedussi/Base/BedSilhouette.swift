import SwiftUI

/// The mattress seen from the side: head section on the left, feet on the right.
nonisolated struct BedSilhouette: Shape {
    /// Degrees above flat.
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
        let width = rect.width
        let baseline = rect.maxY - rect.height * 0.15
        let headHinge = CGPoint(x: rect.minX + width * 0.42, y: baseline)
        let feetHinge = CGPoint(x: rect.minX + width * 0.58, y: baseline)
        let headAngle = Angle.degrees(head).radians
        let feetAngle = Angle.degrees(feet).radians
        let headLength = width * 0.38
        let thighLength = width * 0.18

        let headEnd = CGPoint(x: headHinge.x - cos(headAngle) * headLength, y: headHinge.y - sin(headAngle) * headLength)
        let knee = CGPoint(x: feetHinge.x + cos(feetAngle) * thighLength, y: feetHinge.y - sin(feetAngle) * thighLength)
        let feetEnd = CGPoint(x: rect.maxX - width * 0.04, y: knee.y)

        var path = Path()
        path.move(to: headEnd)
        path.addLine(to: headHinge)
        path.addLine(to: feetHinge)
        path.addLine(to: knee)
        path.addLine(to: feetEnd)
        return path
    }
}
