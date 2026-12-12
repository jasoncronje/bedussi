import SwiftUI

struct LoadingSkeleton: View {
    static let bed = LoadingSkeleton(isBed: true)
    static let sleep = LoadingSkeleton(isBed: false)

    private let isBed: Bool
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    private init(isBed: Bool) {
        self.isBed = isBed
    }

    var body: some View {
        VStack(spacing: 12) {
            if isBed {
                bedControls
            } else {
                sleepSummary
            }
            ForEach(0..<3) { _ in
                HStack {
                    Capsule().frame(width: 104, height: 16)
                    Spacer()
                    Capsule().frame(width: 64, height: 20)
                }
                .padding(20)
                .background(Theme.line, in: .rect(cornerRadius: 12))
            }
        }
        .frame(maxWidth: .infinity)
        .foregroundStyle(Theme.ink.opacity(0.18))
        // Keep the pulse out of the layout pass when the tab first gets its width.
        .transaction { $0.animation = nil }
        .phaseAnimator(reduceMotion ? [false] : [false, true]) { content, dim in
            content.opacity(dim ? 0.55 : 1)
        } animation: { _ in
            .easeInOut(duration: 0.9)
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(isBed ? Text("Connecting to the hub") : Text("Loading nights"))
    }

    @ViewBuilder
    private var bedControls: some View {
        Capsule()
            .frame(width: 116, height: 22)
            .frame(height: 44)
        HStack {
            Circle().frame(width: 68)
            Spacer()
            RoundedRectangle(cornerRadius: 16)
                .frame(maxWidth: 124, maxHeight: 76)
            Spacer()
            Circle().frame(width: 68)
        }
        .frame(height: 124)
        Capsule().frame(width: 168, height: 14)
        HStack(spacing: 8) {
            ForEach(0..<3) { _ in
                RoundedRectangle(cornerRadius: 12).frame(height: 84)
            }
        }
        .padding(.vertical, 12)
    }

    @ViewBuilder
    private var sleepSummary: some View {
        HStack(spacing: 4) {
            ForEach(0..<7) { _ in
                VStack(spacing: 8) {
                    Capsule().frame(width: 6, height: 54)
                    Circle().frame(width: 10)
                }
                .frame(maxWidth: .infinity)
            }
        }
        .frame(height: 108)
        Capsule().frame(width: 124, height: 12)
        RoundedRectangle(cornerRadius: 16).frame(width: 212, height: 76)
        Capsule().frame(width: 164, height: 14)
        Capsule().frame(height: 10).padding(.vertical, 24)
    }
}
