import BedussiKit
import SwiftUI

/// The hub's recent log, newest at the bottom, to read or share.
struct HubLogsView: View {
    @Environment(HubAdminModel.self) private var model
    @State private var onlyProblems = false

    private var lines: [LogLine] {
        let all = (model.logs?.lines ?? []).enumerated().map { LogLine(index: $0.offset, raw: $0.element) }
        return onlyProblems ? all.filter(\.isProblem) : all
    }

    var body: some View {
        ScrollViewReader { proxy in
            Screen(title: "Logs", maxWidth: 720) {
                Segments(options: [(false, "All"), (true, "Problems")], selection: onlyProblems) { onlyProblems = $0 }
                    .frame(maxWidth: 180)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.horizontal, 4)
                    .padding(.bottom, 8)
                if let error = model.logs?.journalError {
                    Text("The hub couldn't read its log: \(error)")
                        .font(.subheadline)
                        .foregroundStyle(Theme.warm)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(.bottom, 12)
                }
                if model.logs == nil {
                    ProgressView()
                        .padding(.top, 80)
                } else if lines.isEmpty {
                    Text(onlyProblems ? "No errors or warnings in the last \(model.logs?.lines.count ?? 0) lines." : "The log is empty.")
                        .font(.subheadline)
                        .foregroundStyle(Theme.dim)
                        .padding(.top, 80)
                } else {
                    LazyVStack(alignment: .leading, spacing: 0) {
                        ForEach(lines) { line in
                            LogLineView(line: line)
                                .id(line.index)
                        }
                    }
                    .padding(.vertical, 8)
                    .padding(.horizontal, 14)
                    .glassEffect(.regular, in: .rect(cornerRadius: 12))
                }
            }
            .onChange(of: lines.last?.index) { _, last in
                if let last { proxy.scrollTo(last, anchor: .bottom) }
            }
            .onAppear {
                if let last = lines.last?.index { proxy.scrollTo(last, anchor: .bottom) }
            }
        }
        .toolbar {
            ToolbarItem(placement: .topBarTrailing) {
                if let logs = model.logs {
                    ShareLink(item: logs.text, subject: Text("Bedussi hub log"), preview: SharePreview("Bedussi hub log")) {
                        Image(systemName: "square.and.arrow.up")
                    }
                    .accessibilityLabel("Share the log")
                }
            }
        }
        .task {
            await model.loadStatus()
        }
        .refreshable {
            await model.loadStatus()
        }
    }
}

/// One journal line, `journalctl -o short-iso`: time, host, unit, message.
struct LogLine: Identifiable, Equatable {
    let index: Int
    let raw: String

    var id: Int { index }

    /// The time and the message, without the host and unit.
    var parts: (time: String?, message: String) {
        let fields = raw.split(separator: " ", maxSplits: 3, omittingEmptySubsequences: false)
        guard fields.count == 4, fields[2].hasSuffix(":"), let date = try? Date(String(fields[0]), strategy: .iso8601) else {
            return (nil, raw)
        }
        var message = String(fields[3])
        if message.hasPrefix("bedussi-hub: ") { message.removeFirst("bedussi-hub: ".count) }
        return (date.formatted(.dateTime.hour(.twoDigits(amPM: .omitted)).minute(.twoDigits).second(.twoDigits)), message)
    }

    var isProblem: Bool {
        let text = raw.lowercased()
        return ["error", "fail", "cannot", "could not", "can't", "panic", "warning", "refus", "rolled back", "lost"].contains { text.contains($0) }
    }
}

private struct LogLineView: View {
    let line: LogLine

    var body: some View {
        let parts = line.parts
        HStack(alignment: .firstTextBaseline, spacing: 10) {
            if let time = parts.time {
                Text(time)
                    .foregroundStyle(Theme.dim)
            }
            Text(parts.message)
                .foregroundStyle(line.isProblem ? Theme.warm : Theme.ink)
                .frame(maxWidth: .infinity, alignment: .leading)
        }
        .font(.system(.caption, design: .monospaced))
        .textSelection(.enabled)
        .padding(.vertical, 4)
    }
}
