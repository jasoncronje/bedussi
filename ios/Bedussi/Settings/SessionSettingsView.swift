import BedussiKit
import SwiftUI

/// The rules that make nights and naps out of time in bed, whose time in bed
/// counts, and working the past out again (`docs/SESSIONS.md`). One set for
/// the whole bed. Nothing here changes the bed itself.
struct SessionSettingsView: View {
    @State private var editing: Rule?
    @State private var pendingMode: BedModeSetting?
    @State private var isConfirmingRebuild = false
    @Environment(BedStore.self) private var store

    private enum Rule: String, Identifiable {
        case shortest, night, longExit
        var id: Self { self }
    }

    var body: some View {
        Screen(title: "Sleep sessions") {
            if let state = store.sessionState {
                content(state)
            } else {
                ProgressView()
                    .padding(.top, 80)
            }
        }
        .task {
            await store.loadSessionSettings()
        }
        // While a rebuild runs, ask how it stands until it is done.
        .task(id: store.sessionState?.rebuild.running) {
            while store.sessionState?.rebuild.running == true, !Task.isCancelled {
                try? await Task.sleep(for: .seconds(1.5))
                await store.loadSessionSettings()
            }
        }
        .sheet(item: $editing) { rule in
            if let settings = store.sessionState?.settings { sheet(rule, settings) }
        }
    }

    @ViewBuilder
    private func content(_ state: SessionSettingsState) -> some View {
        let settings = state.settings
        SectionLabel("What counts")
        Panel {
            ruleRow(.shortest, "Shortest night or nap", "Shorter stays aren't kept", settings.shortestMinutes, showsLine: false)
            ruleRow(.night, "A night is at least", "Anything shorter is a nap", settings.nightMinutes)
            ruleRow(.longExit, "Longest time out of bed", "Any longer ends the night", settings.longExitMinutes)
        }
        .disabled(store.isOffline)

        SectionLabel("When these change")
        Panel {
            choiceRow(.forwardOnly, "From now on", "Past nights and naps stay", state, showsLine: false)
            choiceRow(.rebuild, "Rebuild the past too", "The last \(state.rebuild.retentionDays) days are redone", state)
        }
        .disabled(store.isOffline)
        note("A rebuild leaves the nights and naps you edited or deleted as they are.")

        SectionLabel("Who sleeps here")
        Panel {
            Dropdown(
                title: "Bed mode",
                selection: Binding(get: { state.bedMode }, set: { if $0 != state.bedMode { pendingMode = $0 } }),
                options: [(.auto, BedModeSetting.auto.name)] + BedMode.allCases.map { (.mode($0), $0.name) },
                showsLine: false
            )
            if state.bedMode == .auto {
                Text("Goes by the profiles. Now: \(state.bedModeInUse.phrase).")
                    .font(.subheadline)
                    .foregroundStyle(Theme.dim)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.top, -6)
                    .padding(.bottom, 14)
            }
        }
        .disabled(store.isOffline)
        .confirmationDialog(
            "Change the bed mode to \(pendingMode?.name ?? "")?",
            isPresented: Binding(get: { pendingMode != nil }, set: { if !$0 { pendingMode = nil } }),
            titleVisibility: .visible,
            presenting: pendingMode
        ) { mode in
            Button("Change") {
                Task { await store.changeSessionSettings(SessionSettingsChange(bedMode: mode)) }
            }
        } message: { _ in
            Text("A night or nap under way now ends here and isn't kept. The ones already kept stay.")
        }
        note("It decides whose time in bed becomes nights and naps. The bed's temperature and alarms don't follow it.")

        SectionLabel("The past")
        Panel {
            Row(title: "Rebuild the past", showsLine: false) {
                Button(state.rebuild.running ? "Rebuilding" : "Rebuild") {
                    isConfirmingRebuild = true
                }
                .buttonStyle(ActionStyle())
                .disabled(state.rebuild.running || store.isOffline)
            }
            if let last = state.rebuild.last {
                Hairline()
                VStack(alignment: .leading, spacing: 3) {
                    Text(last.headline())
                        .foregroundStyle(last.error == nil ? Theme.dim : Theme.warm)
                    Text(last.detail)
                        .foregroundStyle(Theme.dim)
                }
                .font(.subheadline)
                .monospacedDigit()
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.vertical, 14)
                .accessibilityElement(children: .combine)
            }
        }
        .animation(.smooth(duration: 0.3), value: state.rebuild)
        .confirmationDialog("Rebuild nights and naps?", isPresented: $isConfirmingRebuild, titleVisibility: .visible) {
            Button("Rebuild") {
                Task { await store.rebuildSessions() }
            }
        } message: {
            Text("The last \(state.rebuild.retentionDays) days are worked out again with these settings, which can change or remove nights and naps. The ones you edited or deleted stay as they are.")
        }
        note(store.isOffline
            ? "The hub isn't answering, so nothing here can change now."
            : "A rebuild works from the last \(state.rebuild.retentionDays) days of the bed's sensor data. All of it is uncalibrated.")
    }

    private func note(_ text: String) -> some View {
        Text(text)
            .font(.footnote)
            .foregroundStyle(Theme.dim)
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.top, 14)
            .padding(.horizontal, 20)
    }

    private func ruleRow(_ rule: Rule, _ title: String, _ subtitle: String, _ minutes: Int, showsLine: Bool = true) -> some View {
        Button {
            editing = rule
        } label: {
            Row(title: title, subtitle: subtitle, showsLine: showsLine) {
                RowValue(Span.text(minutes: minutes))
            }
            .padding(.vertical, 4)
        }
        .buttonStyle(.plain)
        .accessibilityValue(Span.text(minutes: minutes))
    }

    /// One of the two answers to "what about the past": the chosen one is ticked.
    private func choiceRow(_ choice: SessionSettings.OnChange, _ title: String, _ subtitle: String, _ state: SessionSettingsState, showsLine: Bool = true) -> some View {
        let isOn = state.settings.onChange == choice
        return Button {
            if !isOn { Task { await store.changeSessionSettings(SessionSettingsChange(onChange: choice)) } }
        } label: {
            Row(title: title, subtitle: subtitle, showsLine: showsLine) {
                Image(systemName: "checkmark")
                    .font(.body.weight(.semibold))
                    .foregroundStyle(Theme.cool)
                    .opacity(isOn ? 1 : 0)
                    .accessibilityHidden(true)
            }
            .padding(.vertical, 6)
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(isOn ? .isSelected : [])
        .sensoryFeedback(.selection, trigger: isOn)
    }

    /// The wheels for one rule, inside what the hub takes: a night can't be
    /// shorter than the shortest session.
    private func sheet(_ rule: Rule, _ settings: SessionSettings) -> some View {
        switch rule {
        case .shortest:
            DurationSheet(title: "Shortest night or nap", minutes: settings.shortestMinutes, range: SessionSettings.shortestRange.lowerBound...settings.nightMinutes) { minutes in
                change(SessionSettingsChange(shortestMinutes: minutes), from: settings.shortestMinutes, to: minutes)
            }
        case .night:
            DurationSheet(title: "A night is at least", minutes: settings.nightMinutes, range: settings.shortestMinutes...SessionSettings.nightRange.upperBound) { minutes in
                change(SessionSettingsChange(nightMinutes: minutes), from: settings.nightMinutes, to: minutes)
            }
        case .longExit:
            DurationSheet(title: "Longest time out of bed", minutes: settings.longExitMinutes, range: SessionSettings.longExitRange) { minutes in
                change(SessionSettingsChange(longExitMinutes: minutes), from: settings.longExitMinutes, to: minutes)
            }
        }
    }

    private func change(_ change: SessionSettingsChange, from old: Int, to new: Int) {
        guard old != new else { return }
        Task { await store.changeSessionSettings(change) }
    }
}
