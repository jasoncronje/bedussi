import BedussiKit
import SwiftUI

/// The phones (and Macs) paired with the hub. Removing one stops its token at once.
struct HubDevicesView: View {
    @Environment(HubAdminModel.self) private var model
    @State private var removing: HubDevice?

    var body: some View {
        Screen(title: "Paired phones") {
            if let list = model.devices {
                Panel {
                    ForEach(sorted(list)) { device in
                        row(device, isThisPhone: device.id == list.you, showsLine: device.id != sorted(list).first?.id)
                    }
                }
                .padding(.top, 12)
                Text("A removed phone stops working with the hub at once. To use it again, pair it again. To remove this phone, use Leave this hub in Settings.")
                    .font(.footnote)
                    .foregroundStyle(Theme.dim)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.top, 14)
                    .padding(.horizontal, 20)
            } else {
                ProgressView()
                    .padding(.top, 80)
            }
        }
        .task {
            await model.loadDevices()
        }
        .refreshable {
            await model.loadDevices()
        }
        .confirmationDialog(
            "Remove \(removing?.name ?? "")?",
            isPresented: Binding(get: { removing != nil }, set: { if !$0 { removing = nil } }),
            titleVisibility: .visible,
            presenting: removing
        ) { device in
            Button("Remove", role: .destructive) {
                Task { await model.remove(device) }
            }
        } message: { device in
            Text("\(device.name) can no longer reach the hub until it pairs again.")
        }
    }

    /// This phone first, then the most recently seen.
    private func sorted(_ list: HubDeviceList) -> [HubDevice] {
        list.devices.sorted { a, b in
            if (a.id == list.you) != (b.id == list.you) { return a.id == list.you }
            return (a.lastSeen ?? a.created) > (b.lastSeen ?? b.created)
        }
    }

    private func row(_ device: HubDevice, isThisPhone: Bool, showsLine: Bool) -> some View {
        Row(title: device.name, subtitle: subtitle(device, isThisPhone: isThisPhone), icon: icon(device), showsLine: showsLine) {
            if !isThisPhone {
                Button("Remove") {
                    removing = device
                }
                .buttonStyle(ActionStyle())
            }
        }
    }

    private func icon(_ device: HubDevice) -> String {
        let name = device.name.lowercased()
        if name.contains("mac") { return "laptopcomputer" }
        if name.contains("ipad") { return "ipad" }
        return "iphone"
    }

    private func subtitle(_ device: HubDevice, isThisPhone: Bool) -> String {
        var parts: [String] = []
        if isThisPhone {
            parts.append("This phone")
        } else if let seen = device.lastSeen {
            parts.append("Seen \(seen.formatted(.relative(presentation: .named)))")
        } else {
            parts.append("Not seen yet")
        }
        if isThisPhone { parts.append("paired \(device.created.formatted(.dateTime.day().month()))") }
        return parts.joined(separator: " · ")
    }
}
