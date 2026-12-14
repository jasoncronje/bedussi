import BedussiKit
import SwiftUI

/// Settings → the hub: what runs, updates, its log, the phones paired with
/// it, a restart, and leaving it (PRD 5.13, 5.16).
struct HubView: View {
    let snapshot: HubSnapshot

    @Environment(HubAdminModel.self) private var model
    @Environment(BedStore.self) private var store
    @State private var confirmingInstall: AvailableRelease?
    @State private var isConfirmingRollback = false
    @State private var isConfirmingRestart = false
    @State private var isPairing = false
    @State private var isConfirmingLeave = false
    @Environment(HubSession.self) private var session

    var body: some View {
        @Bindable var model = model

        Screen(title: "Hub") {
            header
            if model.hasUpdates {
                SectionLabel("Updates")
                UpdatePanel(
                    confirmInstall: { confirmingInstall = $0 },
                    confirmRollback: { isConfirmingRollback = true }
                )
            }
            SectionLabel("Health")
            statusPanel
            if let flash = model.storage?.flash, flash.level != .good {
                Text("Worn flash can fail without warning. Export your data now and then.")
                    .font(.footnote)
                    .foregroundStyle(Theme.dim)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.top, 14)
                    .padding(.horizontal, 20)
            }
            SectionLabel("Phones")
            phonesPanel
            SectionLabel("Tools")
            toolsPanel
            Text("Restarting or updating never switches the bed off. It keeps its setting until the hub is back.")
                .font(.footnote)
                .foregroundStyle(Theme.dim)
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.top, 14)
                .padding(.horizontal, 20)
            Panel {
                Button(role: .destructive) {
                    isConfirmingLeave = true
                } label: {
                    Text("Leave this hub")
                        .foregroundStyle(.red)
                        .frame(maxWidth: .infinity, minHeight: 56, alignment: .leading)
                        .contentShape(.rect)
                }
                .buttonStyle(.plain)
            }
            .padding(.top, 22)
        }
        .task {
            await model.refresh()
        }
        .refreshable {
            await model.refresh()
        }
        .confirmationDialog(
            "Install \(confirmingInstall?.manifest.version ?? "")?",
            isPresented: Binding(get: { confirmingInstall != nil }, set: { if !$0 { confirmingInstall = nil } }),
            titleVisibility: .visible,
            presenting: confirmingInstall
        ) { release in
            Button("Install \(release.manifest.version)") {
                Task { await model.install(release) }
            }
        } message: { release in
            Text("The hub restarts on \(release.manifest.version). The bed keeps its setting meanwhile. If the new version doesn't start, the hub goes back to \(model.update?.version ?? "this one") by itself.")
        }
        .confirmationDialog(
            "Go back to \(model.update?.previous ?? "")?",
            isPresented: $isConfirmingRollback,
            titleVisibility: .visible
        ) {
            Button("Go back") {
                Task { await model.rollback() }
            }
        } message: {
            Text("The hub restarts on the version before, with its data as it was before the update. The bed keeps its setting meanwhile.")
        }
        .confirmationDialog("Restart the hub?", isPresented: $isConfirmingRestart, titleVisibility: .visible) {
            Button("Restart") {
                Task { await model.restart() }
            }
        } message: {
            Text("The hub program starts again, which takes about 10 seconds. The bed keeps its setting meanwhile.")
        }
        .confirmationDialog("Leave this hub?", isPresented: $isConfirmingLeave, titleVisibility: .visible) {
            Button("Leave", role: .destructive) {
                Task {
                    await store.unpair()
                    session.leave()
                }
            }
        } message: {
            Text("The bed keeps running. This phone forgets it and has to pair again.")
        }
        .sheet(isPresented: $isPairing) {
            PairingCodeView()
        }
        .alert("That didn't work", isPresented: $model.isShowingError) {
            Button("OK") {}
        } message: {
            Text(model.errorMessage ?? "")
        }
    }

    // MARK: Header

    private var header: some View {
        VStack(alignment: .leading, spacing: 6) {
            Caps(snapshot.hubName)
            HStack(alignment: .firstTextBaseline, spacing: 10) {
                Text(version.map(\.core) ?? (versionText.isEmpty ? "–" : versionText))
                    .font(.numeral(44, weight: .semibold))
                    .foregroundStyle(Theme.ink)
                    .lineLimit(1)
                    .minimumScaleFactor(0.5)
                    .contentTransition(.numericText())
                Text(versionDetail)
                    .font(.subheadline.weight(.semibold))
                    .foregroundStyle(Theme.dim)
                    .lineLimit(1)
            }
            HStack(spacing: 8) {
                Circle()
                    .fill(health.color)
                    .frame(width: 8, height: 8)
                    .accessibilityHidden(true)
                Text(health.text)
                    .font(.subheadline)
                    .foregroundStyle(Theme.dim)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.horizontal, 20)
        .padding(.top, 12)
    }

    private var versionText: String {
        model.update?.version ?? model.logs?.version ?? snapshot.hubVersion
    }

    private var version: ReleaseVersion? { ReleaseVersion(versionText) }

    /// The channel, or what kind of build it is when it isn't a release.
    private var versionDetail: String {
        if let version, version.isDev { return "Local build · \(version.prerelease.dropFirst().joined(separator: ".").replacingOccurrences(of: "g", with: "", options: .anchored))" }
        if let version, version.isNightly { return "Nightly · \(version.prerelease.dropFirst().joined(separator: "."))" }
        return model.update?.channel.name ?? ""
    }

    private var health: (color: Color, text: String) {
        if model.isRestarting { return (Theme.faint, "Restarting…") }
        if case .running = model.install { return (Theme.faint, "Updating…") }
        if store.isOffline { return (Theme.warm, "Not answering") }
        var parts: [String] = []
        parts.append(store.isReadOnly ? "Watching · Eight Sleep runs the bed" : "In control")
        if let started = model.logs?.startedAt, let now = model.logs?.hubNow {
            parts.append("up \(Self.duration(now.timeIntervalSince(started)))")
        }
        return (Color.green, parts.joined(separator: " · "))
    }

    // MARK: Status

    private var statusPanel: some View {
        Panel {
            Row(title: "Bed controller", subtitle: frankDetail, showsLine: false) {
                Text(frankStatus)
                    .foregroundStyle(Theme.ink)
            }
            Row(title: "Clock", subtitle: clockDetail) {
                Text(clockStatus)
                    .monospacedDigit()
                    .foregroundStyle(Theme.ink)
            }
            if let storage = model.storage {
                Row(title: "Storage", subtitle: storageDetail(storage)) {
                    Text(storage.stats.fileBytes.formatted(.byteCount(style: .file)))
                        .monospacedDigit()
                        .foregroundStyle(Theme.ink)
                }
            }
            if let flash = model.storage?.flash {
                FlashRow(flash: flash)
            }
            if let started = model.logs?.startedAt {
                Row(title: "Running since") {
                    Text(started.formatted(.dateTime.day().month().hour().minute()))
                        .monospacedDigit()
                        .foregroundStyle(Theme.ink)
                }
            }
        }
    }

    private var frankStatus: String {
        guard let frank = model.logs?.frank else { return "–" }
        if frank.connected == true || (frank.connected == nil && frank.up == true) { return "Running" }
        if frank.connected == false { return "Not connected" }
        if frank.up == false { return "Down" }
        return "–"
    }

    private var frankDetail: String? {
        guard let beat = model.logs?.frank.lastHeartbeat, let now = model.logs?.hubNow else { return "frank" }
        let age = now.timeIntervalSince(beat)
        return age < 10 ? "frank · heartbeat just now" : "frank · last heartbeat \(Self.duration(age)) ago"
    }

    private var clockStatus: String {
        guard let offset = model.clockOffset else { return "–" }
        if abs(offset) < 30 { return "In step" }
        return "\(Self.duration(abs(offset))) \(offset > 0 ? "ahead" : "behind")"
    }

    private var clockDetail: String? {
        guard let now = model.logs?.hubNow else { return nil }
        return "Hub says \(now.formatted(.dateTime.hour().minute().second()))"
    }

    private func storageDetail(_ storage: HubStorage) -> String {
        guard let oldest = storage.stats.oldest else { return "Nothing recorded yet · keeps \(storage.retentionDays) days" }
        let days = max(1, Int(Date.now.timeIntervalSince(oldest) / 86_400 + 0.5))
        return "\(min(days, storage.retentionDays)) of \(storage.retentionDays) days of sensor data"
    }

    // MARK: Tools

    private var toolsPanel: some View {
        Panel {
            if model.hasLogs {
                NavigationLink(value: Route.hubLogs) {
                    Row(title: "Logs", icon: "text.alignleft", showsLine: false) {
                        RowValue()
                    }
                }
            }
            Row(title: "Restart the hub", icon: "arrow.clockwise", showsLine: model.hasLogs) {
                Button(model.isRestarting ? "Restarting" : "Restart") {
                    isConfirmingRestart = true
                }
                .buttonStyle(ActionStyle())
                .disabled(model.isRestarting || model.isInstalling || store.isOffline)
            }
        }
    }

    // MARK: Phones

    private var phonesPanel: some View {
        Panel {
            NavigationLink(value: Route.hubDevices) {
                Row(title: "Paired phones", icon: "iphone", showsLine: false) {
                    RowValue(model.devices.map { String($0.devices.count) })
                }
            }
            if !session.isDemo {
                Button {
                    isPairing = true
                } label: {
                    Row(title: "Pair another phone", icon: "plus") {
                        RowValue()
                    }
                }
                .buttonStyle(.plain)
            }
        }
        .task {
            if model.devices == nil { await model.loadDevices() }
        }
    }

    static func duration(_ seconds: TimeInterval) -> String {
        let seconds = Int(seconds.rounded())
        if seconds < 60 { return "\(seconds) s" }
        if seconds < 3600 { return "\(seconds / 60) min" }
        if seconds < 86_400 { return "\(seconds / 3600) h \(seconds % 3600 / 60) min" }
        return "\(seconds / 86_400) d \(seconds % 86_400 / 3600) h"
    }
}

