import SwiftUI

struct LoadingSkeleton: View {
    static let bed = LoadingSkeleton(isBed: true)
    static let sleep = LoadingSkeleton(isBed: false)

    private let isBed: Bool
    @Environment(\.horizontalSizeClass) private var sizeClass
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    private init(isBed: Bool) {
        self.isBed = isBed
    }

    var body: some View {
        VStack(spacing: 0) {
            if isBed {
                bedControls
            } else {
                sleepSummary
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

    // Use the same line heights as the loaded text, including Dynamic Type.
    private func line(_ font: Font, width: CGFloat) -> some View {
        Text(verbatim: "0")
            .font(font)
            .hidden()
            .frame(maxWidth: width)
            .overlay {
                RoundedRectangle(cornerRadius: 8)
                    .scaleEffect(y: 0.68)
            }
    }

    @ViewBuilder
    private var bedControls: some View {
        line(.title2.bold(), width: 100)
            .padding(.leading, 10)
            .frame(maxWidth: .infinity, minHeight: 44, alignment: .leading)

        let columns = sizeClass == .regular
            ? AnyLayout(HStackLayout(alignment: .top, spacing: 16))
            : AnyLayout(VStackLayout(spacing: 12))
        columns {
            temperature
            panels
        }
        .padding(.top, 8)
    }

    private var temperature: some View {
        VStack(spacing: 0) {
            HStack {
                RoundedRectangle(cornerRadius: 12).frame(width: 68, height: 68)
                Spacer()
                RoundedRectangle(cornerRadius: 16)
                    .frame(maxWidth: 124, maxHeight: 76)
                Spacer()
                RoundedRectangle(cornerRadius: 12).frame(width: 68, height: 68)
            }
            .frame(height: 124)
            .padding(.horizontal, 4)
            line(.callout, width: 144)
            Panel {
                panelHeader
                HStack(spacing: 12) {
                    ForEach(0..<3) { _ in
                        VStack(spacing: 8) {
                            line(.numeral(26), width: 32)
                            Rectangle().frame(height: 3)
                            line(.subheadline, width: 54)
                        }
                    }
                }
                .padding(.bottom, 12)
            }
            .padding(.top, 12)
        }
        .frame(maxWidth: .infinity)
    }

    private var panelHeader: some View {
        line(.callout.weight(.semibold), width: 94)
            .frame(maxWidth: .infinity, minHeight: 44, alignment: .leading)
    }

    private var panels: some View {
        VStack(spacing: 12) {
            Panel {
                panelHeader
                HStack {
                    VStack(alignment: .leading, spacing: 6) {
                        line(.numeral(44), width: 150)
                        line(.subheadline, width: 172)
                    }
                    Spacer()
                    Capsule().frame(width: 52, height: 28)
                }
                .padding(.bottom, 12)
            }
            Panel {
                panelHeader
                HStack(spacing: 8) {
                    ForEach(0..<4) { _ in
                        VStack(spacing: 10) {
                            RoundedRectangle(cornerRadius: 10).frame(height: 52)
                            line(.subheadline, width: 44)
                        }
                    }
                }
                .padding(.bottom, 16)
            }
        }
        .frame(maxWidth: .infinity)
    }

    @ViewBuilder
    private var sleepSummary: some View {
        HStack(spacing: 4) {
            ForEach(0..<7) { _ in
                VStack(spacing: 8) {
                    Capsule().frame(width: 6, height: 54)
                        .frame(height: 70, alignment: .bottom)
                    line(.caption.weight(.semibold), width: 10)
                }
                .frame(maxWidth: .infinity)
                .padding(.vertical, 8)
            }
        }
        line(.caption.bold(), width: 124).padding(.top, 24)
        line(.numeral(88, weight: .semibold), width: 212)
        line(.subheadline, width: 164)
        VStack(spacing: 6) {
            Capsule().frame(height: 6).frame(height: 14)
            HStack {
                ForEach(0..<5) { index in
                    if index > 0 { Spacer(minLength: 0) }
                    line(.caption2, width: 28)
                }
            }
        }
        .padding(.horizontal, 6)
        .padding(.top, 16)
        .padding(.bottom, 28)
        Panel {
            ForEach(Metric.allCases) { metric in
                Row(title: metric.name, icon: metric.symbol, showsLine: metric != Metric.allCases.first) {
                    line(.body, width: 72)
                        .foregroundStyle(Theme.ink.opacity(0.18))
                }
                .redacted(reason: .placeholder)
            }
        }
    }
}
