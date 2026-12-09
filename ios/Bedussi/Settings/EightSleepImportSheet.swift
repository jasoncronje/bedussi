import BedussiKit
import SwiftUI

/// Copies the nights Eight Sleep has kept to the hub. The phone signs in to
/// Eight Sleep once; the password is not kept, and the hub never talks to
/// Eight Sleep (`docs/IMPORT.md`).
struct EightSleepImportSheet: View {
    @Environment(BedStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    @AppStorage(SettingsKey.profileID) private var profileID = ""
    @State private var email = ""
    @State private var password = ""
    @State private var side = Side.left
    @State private var summary: ImportedSummary?
    @State private var progress: EightSleepImport.Progress?
    @State private var problem: String?
    @State private var task: Task<Void, Never>?
    @State private var isConfirmingRemove = false
    @FocusState private var focus: Field?

    private enum Field {
        case email, password
    }

    private var isRunning: Bool { task != nil }
    private var isReady: Bool { email.contains("@") && !password.isEmpty && !isRunning }

    var body: some View {
        NavigationStack {
            Screen {
                if let summary, summary.total > 0 {
                    held(summary)
                }
                if let progress, progress.isFinished, problem == nil {
                    finished(progress)
                } else {
                    entry
                }
            }
            .navigationTitle("Eight Sleep history")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button(isRunning ? "Stop" : "Close", role: .cancel) {
                        if isRunning { task?.cancel() } else { dismiss() }
                    }
                }
            }
        }
        .presentationDetents([.large])
        .interactiveDismissDisabled(isRunning)
        .task {
            side = store.snapshot?.profiles.first { $0.id.uuidString == profileID }?.zone.profileSide ?? .left
            summary = try? await store.importSummary()
        }
    }

    @ViewBuilder private var entry: some View {
        Panel {
            Row(title: "Email", showsLine: false) {
                TextField("you@example.com", text: $email)
                    .multilineTextAlignment(.trailing)
                    .foregroundStyle(Theme.ink)
                    .keyboardType(.emailAddress)
                    .textContentType(.username)
                    .textInputAutocapitalization(.never)
                    .autocorrectionDisabled()
                    .submitLabel(.next)
                    .focused($focus, equals: .email)
                    .onSubmit { focus = .password }
            }
            Row(title: "Password") {
                SecureField("Eight Sleep", text: $password)
                    .multilineTextAlignment(.trailing)
                    .foregroundStyle(Theme.ink)
                    .textContentType(.password)
                    .submitLabel(.go)
                    .focused($focus, equals: .password)
                    .onSubmit { if isReady { start() } }
            }
            Row(title: "Your side") {
                Segments(options: Side.allCases.map { ($0, $0.rawValue.capitalized) }, selection: side) { side = $0 }
                    .frame(width: 140)
            }
        }
        .disabled(isRunning)

        if let problem {
            note(problem, color: Theme.warm)
        } else if let progress {
            note(progressText(progress), color: Theme.dim)
        } else {
            note("Read once from Eight Sleep, then kept on the hub. Your password isn't saved.", color: Theme.dim)
        }

        Button(action: start) {
            HStack(spacing: 10) {
                if isRunning {
                    ProgressView()
                        .tint(Theme.background)
                }
                Text(isRunning ? "Importing" : "Import")
            }
            .font(.headline)
            .foregroundStyle(Theme.background)
            .frame(maxWidth: .infinity, minHeight: 56)
            .background(Theme.ink, in: .rect(cornerRadius: 12))
        }
        .buttonStyle(KeyPressStyle())
        .disabled(!isReady)
        .padding(.top, 24)
    }

    private func held(_ summary: ImportedSummary) -> some View {
        Panel {
            ForEach(Side.allCases.filter { summary[$0].nights > 0 }) { side in
                Row(title: "\(side.rawValue.capitalized) side", subtitle: range(summary[side]), showsLine: side != .left || summary.left.nights == 0) {
                    RowValue("\(summary[side].nights) nights")
                }
            }
            Button(role: .destructive) {
                isConfirmingRemove = true
            } label: {
                Text("Remove imported nights")
                    .foregroundStyle(.red)
                    .frame(maxWidth: .infinity, minHeight: 56, alignment: .leading)
                    .contentShape(.rect)
                    .overlay(alignment: .top) { Hairline() }
            }
            .buttonStyle(.plain)
            .disabled(isRunning)
            .confirmationDialog("Remove imported nights?", isPresented: $isConfirmingRemove, titleVisibility: .visible) {
                ForEach(Side.allCases.filter { summary[$0].nights > 0 }) { side in
                    Button("\(side.rawValue.capitalized) side", role: .destructive) {
                        Task { await remove(side) }
                    }
                }
            } message: {
                Text("Only the copy on the hub. Eight Sleep keeps its own.")
            }
        }
        .padding(.bottom, 24)
    }

    @ViewBuilder private func finished(_ progress: EightSleepImport.Progress) -> some View {
        VStack(spacing: 8) {
            Caps("Imported")
            Text("\(progress.nightsSaved)")
                .font(.numeral(64, weight: .semibold))
                .foregroundStyle(Theme.ink)
                .contentTransition(.numericText())
            Text(progress.nightsSaved == 1 ? "night" : "nights")
                .font(.subheadline)
                .foregroundStyle(Theme.dim)
        }
        .frame(maxWidth: .infinity)
        .padding(.top, 24)
        Button("Done") { dismiss() }
            .font(.headline)
            .foregroundStyle(Theme.background)
            .frame(maxWidth: .infinity, minHeight: 56)
            .background(Theme.ink, in: .rect(cornerRadius: 12))
            .buttonStyle(KeyPressStyle())
            .padding(.top, 24)
    }

    private func note(_ text: String, color: Color) -> some View {
        Text(text)
            .font(.subheadline)
            .foregroundStyle(color)
            .contentTransition(.numericText())
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.top, 12)
            .padding(.horizontal, 20)
    }

    private func progressText(_ p: EightSleepImport.Progress) -> String {
        let nights = "\(p.nightsSaved) \(p.nightsSaved == 1 ? "night" : "nights")"
        guard let oldest = p.oldestDay.flatMap(Self.parse) else { return "Reading Eight Sleep… \(nights)" }
        return "Reading Eight Sleep… \(nights), back to \(oldest.formatted(.dateTime.month(.abbreviated).year()))"
    }

    private func range(_ s: ImportedSideSummary) -> String? {
        guard let first = s.first.flatMap(Self.parse), let last = s.last.flatMap(Self.parse) else { return nil }
        let style = Date.FormatStyle.dateTime.month(.abbreviated).year()
        return "\(first.formatted(style)) to \(last.formatted(style))"
    }

    private static func parse(_ day: String) -> Date? {
        try? Date(day, strategy: Date.ISO8601FormatStyle().year().month().day())
    }

    private func start() {
        guard isReady else { return }
        focus = nil
        problem = nil
        progress = nil
        let (email, password, side) = (email, password, side)
        task = Task {
            do {
                let result = try await store.importFromEightSleep(email: email, password: password, side: side) { p in
                    await MainActor.run { withAnimation { progress = p } }
                }
                progress = result
                self.password = ""
            } catch is CancellationError {
                problem = progress.map { "Stopped after \($0.nightsSaved) nights. Import again to carry on." } ?? "Stopped."
            } catch {
                problem = error.localizedDescription
            }
            summary = try? await store.importSummary()
            task = nil
        }
    }

    private func remove(_ side: Side) async {
        do {
            try await store.removeImported(side: side)
            summary = try? await store.importSummary()
        } catch {
            problem = error.localizedDescription
        }
    }
}
