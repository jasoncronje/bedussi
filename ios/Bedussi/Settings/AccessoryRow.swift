import BedussiKit
import SwiftUI

/// One optional accessory and whether the hub can reach it.
struct AccessoryRow: View {
    let name: String
    let icon: String
    let accessory: Accessory
    let showsLine: Bool

    private var subtitle: String? {
        switch accessory.status {
        case .notDetected: "Its controls show once the hub finds one"
        case .connected, .offline: accessory.firstSeen.map { "Found \($0.formatted(date: .abbreviated, time: .omitted))" }
        }
    }

    private var value: String {
        switch accessory.status {
        case .notDetected: "Not detected"
        case .connected: "Connected"
        case .offline: "Offline"
        }
    }

    var body: some View {
        Row(title: name, subtitle: subtitle, icon: icon, showsLine: showsLine) {
            Text(value)
                .font(.callout)
                .foregroundStyle(accessory.status == .offline ? Color.orange : Theme.dim)
        }
        .accessibilityElement(children: .combine)
    }
}

/// A short line above a screen's controls, e.g. while an accessory is offline.
struct OfflineNote: View {
    let text: String

    var body: some View {
        Label(text, systemImage: "exclamationmark.triangle")
            .font(.footnote)
            .foregroundStyle(Theme.dim)
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, 20)
            .padding(.bottom, 8)
    }
}
