import BedussiKit
import SwiftUI

/// The selected day's nights and naps on the Sleep screen, each one to fix
/// where the bed got it wrong: night or nap, when it began and ended, or not
/// at all. Every change goes to the hub at once.
struct DaySessions: View {
    let profile: Profile
    /// The day the night ended, as the day strip shows it.
    let day: Date

    @Environment(BedStore.self) private var store

    private var sessions: [SleepSession] {
        store.sessions
            .filter { $0.who.belongs(to: profile.zone) && !$0.deleted }
            .filter { Calendar.current.isDate($0.wakeDay(), inSameDayAs: day) }
            .sorted { $0.bedIn < $1.bedIn }
    }

    var body: some View {
        ForEach(sessions) { session in
            SectionLabel(sessions.count > 1 ? "\(session.kind.name) · \(session.timesText)" : "This \(session.kind.name.lowercased())")
            SessionEditor(session: session)
        }
    }
}

/// One night or nap's panel: what it counts as, when it began and ended,
/// what the bed first saw, and delete.
struct SessionEditor: View {
    let session: SleepSession

    @State private var picking: Moment?
    @State private var isConfirmingDelete = false
    @State private var isBusy = false
    @Environment(BedStore.self) private var store

    private enum Moment: String, Identifiable {
        case bedIn, bedOut
        var id: Self { self }
    }

    var body: some View {
        let moment = Date.FormatStyle.dateTime.weekday(.abbreviated).hour().minute()
        let original = session.original
        let canPutBack = original.map { $0 != SleepSession.Original(kind: session.kind, bedIn: session.bedIn, bedOut: session.bedOut) } ?? false

        Panel {
            Row(title: "Counts as", showsLine: false) {
                HStack(spacing: 8) {
                    kindKey(.night)
                    kindKey(.nap)
                }
            }
            Button {
                picking = .bedIn
            } label: {
                Row(title: "Got in") {
                    RowValue(session.bedIn.formatted(moment))
                }
            }
            Button {
                picking = .bedOut
            } label: {
                Row(title: "Got out", subtitle: session.exitsText) {
                    RowValue(session.bedOut.formatted(moment))
                }
            }
            if let original, canPutBack {
                Row(title: "The bed saw a \(original.kind.name.lowercased())", subtitle: original.timesText) {
                    Button("Put back") {
                        send(SessionEdit(kind: original.kind, bedIn: original.bedIn, bedOut: original.bedOut))
                    }
                    .buttonStyle(ActionStyle())
                }
            }
            Button(role: .destructive) {
                isConfirmingDelete = true
            } label: {
                Text("Delete this \(session.kind.name.lowercased())")
                    .foregroundStyle(.red)
                    .frame(maxWidth: .infinity, minHeight: 56, alignment: .leading)
                    .contentShape(.rect)
                    .overlay(alignment: .top) { Hairline() }
            }
        }
        .buttonStyle(.plain)
        .disabled(store.isOffline || isBusy)
        .confirmationDialog("Delete this \(session.kind.name.lowercased())?", isPresented: $isConfirmingDelete, titleVisibility: .visible) {
            Button("Delete", role: .destructive) {
                send(SessionEdit(deleted: true))
            }
        } message: {
            Text("It leaves your sleep history. You can bring it back in Settings → Data → Deleted nights.")
        }
        .sheet(item: $picking) { sheet($0) }
    }

    /// Night or Nap: the one it counts as is filled in.
    private func kindKey(_ kind: SleepSession.Kind) -> some View {
        let isOn = session.kind == kind
        return Button {
            if !isOn { send(SessionEdit(kind: kind)) }
        } label: {
            Text(kind.name)
                .font(.subheadline.weight(.semibold))
                .lineLimit(1)
                .fixedSize()
                .foregroundStyle(isOn ? Theme.background : Theme.ink)
                .padding(.horizontal, 16)
                .frame(minHeight: 36)
                .background(isOn ? Theme.ink : Theme.key, in: .rect(cornerRadius: 8))
                .frame(minHeight: 44)
                .contentShape(.rect)
        }
        .buttonStyle(KeyPressStyle())
        .accessibilityAddTraits(isOn ? .isSelected : [])
    }

    /// The wheel for one end, kept clear of the other: a session runs
    /// forward, 36 hours at most, and not into time that hasn't come.
    private func sheet(_ moment: Moment) -> some View {
        let longest: TimeInterval = 36 * 3600
        return switch moment {
        case .bedIn:
            MomentSheet(title: "Got in", date: session.bedIn, range: session.bedOut.addingTimeInterval(-longest)...session.bedOut.addingTimeInterval(-60)) { date in
                send(SessionEdit(bedIn: date))
            }
        case .bedOut:
            MomentSheet(title: "Got out", date: session.bedOut, range: session.bedIn.addingTimeInterval(60)...max(min(session.bedIn.addingTimeInterval(longest), .now), session.bedOut)) { date in
                send(SessionEdit(bedOut: date))
            }
        }
    }

    private func send(_ edit: SessionEdit) {
        Task {
            isBusy = true
            defer { isBusy = false }
            await store.editSession(session, edit)
        }
    }
}

/// Settings → Data → Deleted nights: what was deleted by hand, to bring back.
struct DeletedSessionsView: View {
    @State private var isLoaded = false
    @Environment(BedStore.self) private var store

    private var deleted: [SleepSession] {
        store.sessions.filter(\.deleted).sorted { $0.bedOut > $1.bedOut }
    }

    var body: some View {
        Screen(title: "Deleted nights", mood: .night) {
            if deleted.isEmpty {
                Text(isLoaded ? "Nothing deleted" : " ")
                    .foregroundStyle(Theme.dim)
                    .padding(.top, 120)
            } else {
                Panel {
                    ForEach(deleted) { session in
                        Row(
                            title: "\(session.kind.name) · \(session.wakeDay().formatted(.dateTime.weekday(.abbreviated).day().month(.abbreviated)))",
                            subtitle: session.timesText,
                            showsLine: session.id != deleted.first?.id
                        ) {
                            Button("Bring back") {
                                Task { await store.editSession(session, SessionEdit(deleted: false)) }
                            }
                            .buttonStyle(ActionStyle())
                            .disabled(store.isOffline)
                        }
                    }
                }
                Text("The hub keeps what you delete, so it can come back and a rebuild doesn't make it again.")
                    .font(.footnote)
                    .foregroundStyle(Theme.dim)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.top, 14)
                    .padding(.horizontal, 20)
            }
        }
        .animation(.smooth(duration: 0.3), value: deleted.map(\.id))
        .task {
            await store.loadSessions()
            isLoaded = true
        }
        .refreshable {
            await store.loadSessions()
        }
    }
}
