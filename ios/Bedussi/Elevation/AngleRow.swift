import SwiftUI

/// One angle of the Base with a key either side: a degree a tap, stopping
/// at 0 and the limit. While the Base is somewhere else, it says where.
struct AngleRow: View {
    let name: String
    let target: Double
    /// Where the Base is now, when that is worth showing.
    var current: Double?
    let limit: Double
    var showsLine = true
    let set: (Double) -> Void

    var body: some View {
        let shown = Int(target.rounded())
        let isElsewhere = current.map { Int($0.rounded()) != shown } ?? false
        Row(title: name, subtitle: isElsewhere ? "At \(Int((current ?? 0).rounded()))°" : nil, showsLine: showsLine) {
            HStack(spacing: 0) {
                GlassKey(symbol: "minus", label: "\(name) lower", size: 44) {
                    set(max(0, target.rounded() - 1))
                }
                .disabled(target <= 0)
                Text("\(shown)°")
                    .font(.numeral(28))
                    .foregroundStyle(Theme.ink)
                    .contentTransition(.numericText(value: target))
                    .animation(.snappy(duration: 0.25), value: shown)
                    .frame(width: 64)
                    .accessibilityLabel("\(name) \(shown) degrees")
                GlassKey(symbol: "plus", label: "\(name) higher", size: 44) {
                    set(min(limit, target.rounded() + 1))
                }
                .disabled(target >= limit)
            }
        }
        .frame(minHeight: 72)
    }
}
