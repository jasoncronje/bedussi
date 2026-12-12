import BedussiKit
import SwiftUI

/// One night or nap, to fix where the bed got it wrong: night or nap, when
/// it began and ended, or not at all. Every change goes to the hub at once.
struct SessionView: View {
    let sessionID: Int64

    @State private var picking: Moment?
    @State private var isConfirmingDelete = false
    @State private var isBusy = false
    @Environment(BedStore.self) private var store
    @Environment(\.dismiss) private var dismiss

    private enum Moment: String, Identifiable {
        case bedIn, bedOut
        var id: Self { self }
    }

    private var session: SleepSession? {
        store.sessions.first { $0.id == sessionID && !$0.deleted }
    }

    var body: some View {
        Screen(title: session.map { $0.wakeDay().formatted(.dateTime.weekday(.wide).day().month()) } ?? "", mood: .night) {
            if let session {
                content(session)
            } else {
                Text("That one is no longer here")
                    .foregroundStyle(Theme.dim)
                    .padding(.top, 120)
            }
        }
        .sheet(item: $picking) { moment in
            if let session { sheet(moment, session) }
        }
    }

    @ViewBuilder
    private func content(_ session: SleepSession) -> some View {
        let moment = Date.FormatStyle.dateTime.weekday(.abbreviated).hour().minute()
        Caps("In bed")
            .padding(.top, 32)
        Text(Span.clock(minutes: session.minutesInBed))
            .font(.numeral(72, weight: .semibold))
            .tracking(-1.5)
            .contentTransition(.numericText())
            .animation(.snappy(duration: 0.25), value: session.minutesInBed)
            .foregroundStyle(Theme.ink)
            .accessibilityLabel("\(Span.text(minutes: session.minutesInBed)) in bed")
        Text(marks(session))
            .font(.subheadline)
            .monospacedDigit()
            .foregroundStyle(Theme.dim)
            .multilineTextAlignment(.center)
            .padding(.bottom, 28)

        Panel {
            Row(title: "Counts as", showsLine: false) {
                HStack(spacing: 8) {
                    kindKey(.night, session)
                    kindKey(.nap, session)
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
                Row(title: "Got out") {
                    RowValue(session.bedOut.formatted(moment))
                }
            }
        }
        .buttonStyle(.plain)
        .disabled(store.isOffline || isBusy)

        if let original = session.original {
            Panel {
                Row(title: "The bed saw a \(original.kind.name.lowercased())", subtitle: original.timesText, showsLine: false) {
                    if original != SleepSession.Original(kind: session.kind, bedIn: session.bedIn, bedOut: session.bedOut) {
                        Button("Put back") {
                            send(session, SessionEdit(kind: original.kind, bedIn: original.bedIn, bedOut: original.bedOut))
                        }
                        .buttonStyle(ActionStyle())
                    }
                }
            }
            .disabled(store.isOffline || isBusy)
            .padding(.top, 16)
        }

        Text(store.isOffline
            ? "The hub isn't answering, so nothing here can change now."
            : "A change fixes this entry only. What the sensors recorded stays as it was.")
            .font(.footnote)
            .foregroundStyle(Theme.dim)
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.top, 14)
            .padding(.horizontal, 20)

        Panel {
            Button(role: .destructive) {
                isConfirmingDelete = true
            } label: {
                Text("Delete this \(session.kind.name.lowercased())")
                    .foregroundStyle(.red)
                    .frame(maxWidth: .infinity, minHeight: 56, alignment: .leading)
                    .contentShape(.rect)
            }
            .buttonStyle(.plain)
            .confirmationDialog("Delete this \(session.kind.name.lowercased())?", isPresented: $isConfirmingDelete, titleVisibility: .visible) {
                Button("Delete", role: .destructive) {
                    Task {
                        if await store.editSession(session, SessionEdit(deleted: true)) != nil { dismiss() }
                    }
                }
            } message: {
                Text("It leaves your sleep history. You can bring it back from the bottom of Nights and naps.")
            }
        }
        .disabled(store.isOffline || isBusy)
        .opacity(store.isOffline ? 0.5 : 1)
        .padding(.top, 28)
    }

    /// "23:05 to 07:00 · 1 exit, 8 min out", then what marks it.
    private func marks(_ session: SleepSession) -> String {
        var parts = ["\(session.timesText) · \(session.exitsText)"]
        var marks: [String] = []
        if session.edited { marks.append("Edited by hand") }
        if session.dataGap { marks.append("data gap") }
        if session.isImported { marks.append("imported") }
        if !marks.isEmpty { parts.append(marks.joined(separator: " · ")) }
        return parts.joined(separator: "\n")
    }

    /// Night or Nap: the one it counts as is filled in.
    private func kindKey(_ kind: SleepSession.Kind, _ session: SleepSession) -> some View {
        let isOn = session.kind == kind
        return Button {
            if !isOn { send(session, SessionEdit(kind: kind)) }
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
    private func sheet(_ moment: Moment, _ session: SleepSession) -> some View {
        let longest: TimeInterval = 36 * 3600
        return switch moment {
        case .bedIn:
            MomentSheet(title: "Got in", date: session.bedIn, range: session.bedOut.addingTimeInterval(-longest)...session.bedOut.addingTimeInterval(-60)) { date in
                send(session, SessionEdit(bedIn: date))
            }
        case .bedOut:
            MomentSheet(title: "Got out", date: session.bedOut, range: session.bedIn.addingTimeInterval(60)...max(min(session.bedIn.addingTimeInterval(longest), .now), session.bedOut)) { date in
                send(session, SessionEdit(bedOut: date))
            }
        }
    }

    private func send(_ session: SleepSession, _ edit: SessionEdit) {
        Task {
            isBusy = true
            defer { isBusy = false }
            await store.editSession(session, edit)
        }
    }
}
