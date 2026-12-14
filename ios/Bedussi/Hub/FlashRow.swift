import BedussiKit
import SwiftUI

/// The hub's eMMC wear on the Hub screen: its gauge in words, a bar, and its
/// spare blocks and write rate (expo FlashRow.tsx). See docs/API.md, flash.
struct FlashRow: View {
    let flash: HubStorage.Flash

    private var color: Color {
        switch flash.level {
        case .good: .green
        case .aging: Theme.nap
        case .worn: Theme.warm
        }
    }

    var body: some View {
        VStack(spacing: 0) {
            Row(title: "Flash", subtitle: flash.detail.isEmpty ? nil : flash.detail) {
                Text(flash.wearText)
                    .monospacedDigit()
                    .foregroundStyle(flash.level == .good ? Theme.ink : color)
            }
            RoundedRectangle(cornerRadius: 2)
                .fill(Theme.line)
                .frame(height: 4)
                .overlay(alignment: .leading) {
                    GeometryReader { proxy in
                        RoundedRectangle(cornerRadius: 2)
                            .fill(color)
                            .frame(width: proxy.size.width * max(flash.fraction, 0.02))
                    }
                }
                .padding(.top, 6)
                .padding(.bottom, 14)
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("Flash, \(flash.wearText). \(flash.detail)")
    }
}
