import BedussiKit
import SwiftUI

/// Copies the nights Eight Sleep has kept to the hub. Signs in, lists the
/// sleepers Eight Sleep has on that bed, and copies each one into the
/// Bedussi profile picked for them, whichever side they slept on. The
/// password is not kept, and the hub never talks to Eight Sleep
/// (`docs/IMPORT.md`).
struct EightSleepImportSheet: View {
    @Environment(BedStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    @AppStorage(SettingsKey.profileID) private var phoneProfileID = ""
    @State private var email = ""
    @State private var password = ""
    @State private var account: EightSleepCloud.Account?
    @State private var sleepers: [EightSleepCloud.Sleeper] = []
    /// Sleeper id to profile id; missing means skip.
    @State private var mapping: [String: UUID] = [:]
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
    private var profiles: [Profile] { store.snapshot?.profiles ?? [] }

    /// "Alex", or "Alex (both sides)" when another profile has the same name.
    private func name(_ profile: Profile) -> String {
        store.snapshot?.sentenceName(profile) ?? profile.name
    }
    private var canSignIn: Bool { email.contains("@") && !password.isEmpty && !isRunning }
    private var mappings: [EightSleepImport.Mapping] {
        sleepers.compactMap { sleeper in mapping[sleeper.id].map { .init(sleeper: sleeper, profileID: $0) } }
    }
    private var canImport: Bool { !mappings.isEmpty && !isRunning }

    var body: some View {
        NavigationStack {
            Screen {
                if let summary, summary.total > 0 {
                    held(summary)
                }
                if let progress, progress.isFinished, problem == nil {
                    finished(progress)
                } else if account == nil {
                    signInForm
                } else {
                    mapForm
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
            summary = try? await store.importSummary()
        }
    }

    @ViewBuilder private var signInForm: some View {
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
                    .onSubmit { if canSignIn { signIn() } }
            }
        }
        .disabled(isRunning)

        if let problem {
            note(problem, color: Theme.warm)
        } else {
            note("Sign in to see who sleeps on your Eight Sleep. Your password isn't saved.", color: Theme.dim)
        }

        key(isRunning ? "Signing in" : "Sign in", enabled: canSignIn, action: signIn)
    }

    @ViewBuilder private var mapForm: some View {
        SectionLabel("Copy each sleeper to")
        Panel {
            ForEach(sleepers) { sleeper in
                Menu {
                    Picker("Profile", selection: choice(for: sleeper)) {
                        ForEach(profiles) { profile in
                            Text(name(profile)).tag(Optional(profile.id))
                        }
                        Text("Skip").tag(UUID?.none)
                    }
                } label: {
                    Row(title: title(sleeper), subtitle: sleeper.side.map { "\($0.rawValue.capitalized) side in Eight Sleep" }, showsLine: sleeper.id != sleepers.first?.id) {
                        RowValue(mapping[sleeper.id].flatMap { id in profiles.first { $0.id == id }.map(name) } ?? "Skip")
                    }
                }
                .buttonStyle(.plain)
            }
        }
        .disabled(isRunning)

        if let problem {
            note(problem, color: Theme.warm)
        } else if let progress {
            note(progressText(progress), color: Theme.dim)
        } else if sleepers.count == 1 {
            note("Eight Sleep has nobody else on this bed. Each night goes to the profile you pick, whichever side it was on.", color: Theme.dim)
        } else {
            note("Each night goes to the profile you pick, whichever side it was on.", color: Theme.dim)
        }

        key(isRunning ? "Importing" : "Import", enabled: canImport, action: start)
    }

    private func key(_ label: String, enabled: Bool, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            HStack(spacing: 10) {
                if isRunning {
                    ProgressView()
                        .tint(Theme.background)
                }
                Text(label)
            }
            .font(.headline)
            .foregroundStyle(Theme.background)
            .frame(maxWidth: .infinity, minHeight: 56)
            .background(Theme.ink, in: .rect(cornerRadius: 12))
        }
        .buttonStyle(KeyPressStyle())
        .disabled(!enabled)
        .padding(.top, 24)
    }

    private func title(_ sleeper: EightSleepCloud.Sleeper) -> String {
        let name = sleeper.name ?? (sleeper.isYou ? "You" : "Other sleeper")
        return sleeper.isYou && sleeper.name != nil ? "\(name) (you)" : name
    }

    private func choice(for sleeper: EightSleepCloud.Sleeper) -> Binding<UUID?> {
        Binding(get: { mapping[sleeper.id] }, set: { mapping[sleeper.id] = $0 })
    }

    /// You go to this phone's profile; anyone else to the profile on their
    /// side, if it isn't taken. Everyone else is skipped.
    private func defaultMapping(_ sleepers: [EightSleepCloud.Sleeper]) -> [String: UUID] {
        var out: [String: UUID] = [:]
        for sleeper in sleepers {
            let taken = Set(out.values)
            let own = sleeper.isYou ? profiles.first { $0.id.uuidString == phoneProfileID } : nil
            let onSide = profiles.first { sleeper.side != nil && $0.zone.profileSide == sleeper.side && !taken.contains($0.id) }
            if let pick = own ?? onSide ?? (sleeper.isYou ? profiles.first : nil), !taken.contains(pick.id) {
                out[sleeper.id] = pick.id
            }
        }
        return out
    }

    private func held(_ summary: ImportedSummary) -> some View {
        Panel {
            ForEach(held(in: summary)) { profile in
                Row(title: name(profile), subtitle: range(summary[profile.id]), showsLine: profile.id != held(in: summary).first?.id) {
                    RowValue("\(summary[profile.id].nights) nights")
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
                ForEach(held(in: summary)) { profile in
                    Button(name(profile), role: .destructive) {
                        Task { await remove(profile) }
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
        let who = mappings.count > 1 ? p.sleeper.map { "Reading \($0)’s nights…" } : nil
        let lead = who ?? "Reading Eight Sleep…"
        guard let oldest = p.oldestDay.flatMap(Self.parse) else { return "\(lead) \(nights)" }
        return "\(lead) \(nights), back to \(oldest.formatted(.dateTime.month(.abbreviated).year()))"
    }

    /// Profiles that have imported nights.
    private func held(in summary: ImportedSummary) -> [Profile] {
        profiles.filter { summary[$0.id].nights > 0 }
    }

    private func range(_ s: ImportedProfileSummary) -> String? {
        guard let first = s.first.flatMap(Self.parse), let last = s.last.flatMap(Self.parse) else { return nil }
        let style = Date.FormatStyle.dateTime.month(.abbreviated).year()
        return "\(first.formatted(style)) to \(last.formatted(style))"
    }

    private static func parse(_ day: String) -> Date? {
        try? Date(day, strategy: Date.ISO8601FormatStyle().year().month().day())
    }

    private func signIn() {
        guard canSignIn else { return }
        focus = nil
        problem = nil
        let (email, password) = (email, password)
        task = Task {
            do {
                let (account, found) = try await store.eightSleepSleepers(email: email, password: password)
                self.password = ""
                sleepers = found
                mapping = defaultMapping(found)
                self.account = account
            } catch is CancellationError {
            } catch {
                problem = error.localizedDescription
            }
            task = nil
        }
    }

    private func start() {
        guard canImport, let account else { return }
        problem = nil
        progress = nil
        let mappings = mappings
        task = Task {
            do {
                let result = try await store.importFromEightSleep(mappings, account: account) { p in
                    await MainActor.run { withAnimation { progress = p } }
                }
                progress = result
            } catch is CancellationError {
                problem = progress.map { "Stopped after \($0.nightsSaved) nights. Import again to carry on." } ?? "Stopped."
            } catch {
                problem = error.localizedDescription
            }
            summary = try? await store.importSummary()
            task = nil
        }
    }

    private func remove(_ profile: Profile) async {
        do {
            try await store.removeImported(profile)
            summary = try? await store.importSummary()
        } catch {
            problem = error.localizedDescription
        }
    }
}
