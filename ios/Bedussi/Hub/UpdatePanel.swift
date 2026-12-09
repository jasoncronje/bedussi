import BedussiKit
import SwiftUI

/// Updates in the Hub screen: what's new and an install button, the steps
/// while it installs, how the last switch ended, the channel and going back.
/// Installing and going back each wait for the person to confirm.
struct UpdatePanel: View {
    let confirmInstall: (AvailableRelease) -> Void
    let confirmRollback: () -> Void

    @Environment(HubAdminModel.self) private var model

    var body: some View {
        Panel {
            if let install = model.install {
                installing(install)
            } else if let release = model.availableRelease {
                available(release)
            } else {
                checkRow
            }
            channelRow
            if let last = model.update?.last {
                lastRow(last)
            }
            if let previous = model.update?.previous, model.install == nil {
                Row(title: "Go back to \(previous)", subtitle: "The version before this one") {
                    Button("Go back") {
                        confirmRollback()
                    }
                    .buttonStyle(ActionStyle())
                    .disabled(model.update?.pending != nil)
                }
            }
        }
    }

    // MARK: Check

    private var checkRow: some View {
        Row(title: checkTitle, subtitle: checkSubtitle, showsLine: false) {
            if model.isChecking {
                ProgressView()
            } else {
                Button("Check") {
                    Task { await model.checkForUpdate() }
                }
                .buttonStyle(ActionStyle())
            }
        }
    }

    private var checkTitle: String {
        if model.isChecking { return "Checking for updates" }
        switch model.offer {
        case .needsNewerApp(let release): return "\(release.manifest.version) needs a newer app"
        case .upToDate: return "Up to date"
        default: return model.checkError == nil ? "Not checked yet" : "Couldn't check"
        }
    }

    private var checkSubtitle: String? {
        if let error = model.checkError, !model.isChecking { return error }
        if case .needsNewerApp(let release) = model.offer {
            return "Update Bedussi on this phone to \(release.manifest.minAppVersion) or later first."
        }
        guard let checked = model.checkedAt else { return nil }
        return "Checked \(checked.formatted(.relative(presentation: .named)))"
    }

    // MARK: Available

    private func available(_ release: AvailableRelease) -> some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack(alignment: .firstTextBaseline) {
                VStack(alignment: .leading, spacing: 4) {
                    Caps("New \(release.manifest.channel == .nightly ? "nightly" : "version")")
                    Text(release.manifest.version)
                        .font(.numeral(28, weight: .semibold))
                        .foregroundStyle(Theme.ink)
                }
                Spacer()
                if let date = release.manifest.publishedDate {
                    Text(date.formatted(.dateTime.day().month()))
                        .font(.subheadline)
                        .foregroundStyle(Theme.dim)
                }
            }
            if let notes = Self.notes(release.manifest.notes) {
                Text(notes)
                    .font(.subheadline)
                    .foregroundStyle(Theme.ink.opacity(0.85))
                    .lineLimit(8)
                    .frame(maxWidth: .infinity, alignment: .leading)
            }
            if let page = release.pageURL {
                Link("Release notes on GitHub", destination: page)
                    .font(.subheadline.weight(.semibold))
            }
            Button {
                confirmInstall(release)
            } label: {
                Text("Install \(release.manifest.version)")
                    .font(.body.weight(.semibold))
                    .frame(maxWidth: .infinity, minHeight: 48)
            }
            .buttonStyle(PrimaryStyle())
            .disabled(model.update?.pending != nil)
            Text("Downloads to this phone (\(release.manifest.size.formatted(.byteCount(style: .file)))), then goes to the hub, which checks its signature.")
                .font(.footnote)
                .foregroundStyle(Theme.dim)
        }
        .padding(.vertical, 12)
    }

    /// The release notes as shown: Markdown, without the quoted
    /// disclosure banner GitHub notes start with.
    static func notes(_ text: String?) -> AttributedString? {
        guard let text else { return nil }
        let body = text.split(separator: "\n", omittingEmptySubsequences: false)
            .filter { !$0.hasPrefix(">") }
            .map { line in line.hasPrefix("- ") ? "• " + line.dropFirst(2) : String(line) }
            .joined(separator: "\n")
            .trimmingCharacters(in: .whitespacesAndNewlines)
        guard !body.isEmpty else { return nil }
        let options = AttributedString.MarkdownParsingOptions(interpretedSyntax: .inlineOnlyPreservingWhitespace)
        return (try? AttributedString(markdown: body, options: options)) ?? AttributedString(body)
    }

    // MARK: Installing

    private static let steps: [(UpdateStep, String)] = [
        (.downloading, "Download"),
        (.sending, "Send to the hub"),
        (.switching, "Switch"),
        (.waiting, "Restart and confirm"),
    ]

    @ViewBuilder
    private func installing(_ install: HubAdminModel.Install) -> some View {
        switch install {
        case .running(let target, let step, let isRollback):
            VStack(alignment: .leading, spacing: 12) {
                Caps(isRollback ? "Going back to \(target)" : "Installing \(target)")
                let current = Self.steps.firstIndex { $0.0 == step } ?? 0
                // Going back needs no download: the hub keeps the version before.
                ForEach(Array(Self.steps.enumerated()).filter { !isRollback || $0.offset >= 2 }, id: \.offset) { index, item in
                    stepRow(item.1, state: index < current ? .done : index == current ? .now : .later)
                }
                Text("Keep the app open. The hub goes back to the version before by itself if the new one doesn't start within 90 seconds.")
                    .font(.footnote)
                    .foregroundStyle(Theme.dim)
            }
            .padding(.vertical, 12)
        case .finished(let last):
            result(last)
        case .failed(let message):
            Row(title: "Not installed", subtitle: message, showsLine: false) {
                Button("OK") { model.dismissInstall() }
                    .buttonStyle(ActionStyle())
            }
        }
    }

    private enum StepState { case done, now, later }

    private func stepRow(_ title: String, state: StepState) -> some View {
        HStack(spacing: 12) {
            Group {
                switch state {
                case .done: Image(systemName: "checkmark.circle.fill").foregroundStyle(Theme.ink)
                case .now: ProgressView().controlSize(.small)
                case .later: Image(systemName: "circle").foregroundStyle(Theme.faint)
                }
            }
            .frame(width: 22)
            Text(title)
                .foregroundStyle(state == .later ? Theme.dim : Theme.ink)
        }
        .accessibilityElement(children: .combine)
    }

    private func result(_ last: HubUpdateStatus.Last?) -> some View {
        let back = last?.isRolledBack == true
        return HStack(alignment: .top, spacing: 12) {
            Image(systemName: back ? "arrow.uturn.backward.circle.fill" : "checkmark.circle.fill")
                .font(.title2)
                .foregroundStyle(back ? Theme.warm : Color.green)
            VStack(alignment: .leading, spacing: 4) {
                Text(back ? "Went back to \(last?.from ?? "the version before")" : "Now on \(last?.to ?? "the new version")")
                    .font(.body.weight(.semibold))
                    .foregroundStyle(Theme.ink)
                Text(back ? "\(last?.to ?? "The new version") didn't start: \(last?.reason ?? "no reason given")." : "The hub restarted and confirmed it.")
                    .font(.subheadline)
                    .foregroundStyle(Theme.dim)
            }
            Spacer(minLength: 8)
            Button("OK") { model.dismissInstall() }
                .buttonStyle(ActionStyle())
        }
        .padding(.vertical, 12)
    }

    // MARK: Channel and history

    private var channelRow: some View {
        Menu {
            Picker("Channel", selection: Binding(
                get: { model.update?.channel ?? .stable },
                set: { channel in Task { await model.setChannel(channel) } }
            )) {
                ForEach(ReleaseChannel.allCases) { channel in
                    Text(channel.name).tag(channel)
                }
            }
        } label: {
            Row(title: "Channel", subtitle: model.update?.channel == .nightly ? "A build of the latest code each night" : "Tested releases") {
                RowValue(model.update?.channel.name ?? "–")
            }
        }
        .disabled(model.isInstalling)
    }

    private func lastRow(_ last: HubUpdateStatus.Last) -> some View {
        let when = last.at.formatted(.dateTime.day().month())
        let what = last.kind == "rollback" ? "Went back \(last.from) → \(last.to)" : "\(last.from) → \(last.to)"
        return Row(
            title: "Last update",
            subtitle: last.isRolledBack ? "\(what) · rolled back: \(last.reason ?? "no reason given")" : "\(what) · \(when)"
        ) {
            Text(last.isRolledBack ? "Rolled back" : "Installed")
                .foregroundStyle(last.isRolledBack ? Theme.warm : Theme.ink)
        }
    }
}

/// The one filled button on a screen: the action it exists for.
struct PrimaryStyle: ButtonStyle {
    @Environment(\.isEnabled) private var isEnabled
    @Environment(\.colorScheme) private var colorScheme

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .foregroundStyle(colorScheme == .dark ? Color.black : Color.white)
            .background(Theme.ink.opacity(isEnabled ? 1 : 0.3), in: .rect(cornerRadius: 12))
            .opacity(configuration.isPressed ? 0.7 : 1)
            .contentShape(.rect)
    }
}
