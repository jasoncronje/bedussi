import BedussiKit
import SwiftUI

/// The profile's nights and naps as the hub keeps them, by the day they
/// ended, each one opening to be fixed by hand. Deleted ones wait at the
/// bottom to be brought back.
struct SessionsView: View {
    let profile: Profile

    @State private var isLoaded = false
    @Environment(BedStore.self) private var store

    private var mine: [SleepSession] {
        store.sessions.filter { $0.who.belongs(to: profile.zone) }
    }

    /// The kept sessions grouped by wake day, newest day first.
    private var days: [(day: Date, sessions: [SleepSession])] {
        let groups = Dictionary(grouping: mine.filter { !$0.deleted }) { $0.wakeDay() }
        return groups.keys.sorted(by: >).map { ($0, groups[$0] ?? []) }
    }

    var body: some View {
        let deleted = mine.filter(\.deleted)
        Screen(title: "Nights and naps", mood: .night) {
            if days.isEmpty, deleted.isEmpty {
                Text(isLoaded ? "No nights or naps yet" : " ")
                    .foregroundStyle(Theme.dim)
                    .padding(.top, 120)
            }
            ForEach(days, id: \.day) { group in
                SectionLabel(group.day.formatted(.dateTime.weekday(.wide).day().month()))
                Panel {
                    ForEach(group.sessions) { session in
                        NavigationLink(value: Route.session(session.id)) {
                            Row(
                                title: session.kind.name,
                                subtitle: subtitle(session),
                                icon: session.kind.symbol,
                                showsLine: session.id != group.sessions.first?.id
                            ) {
                                RowValue(Span.clock(minutes: session.minutesInBed))
                            }
                        }
                        .buttonStyle(.plain)
                        .accessibilityLabel("\(session.kind.name), \(subtitle(session)), \(Span.text(minutes: session.minutesInBed)) in bed")
                    }
                }
            }
            if !deleted.isEmpty {
                SectionLabel("Deleted")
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
        .animation(.smooth(duration: 0.3), value: mine.map(\.deleted))
        .toolbar {
            ToolbarItem(placement: .topBarTrailing) {
                NavigationLink(value: Route.sessionSettings) {
                    Image(systemName: "slider.horizontal.3")
                }
                .accessibilityLabel("Session settings")
            }
        }
        .task {
            await store.loadSessions()
            isLoaded = true
        }
        .refreshable {
            await store.loadSessions()
        }
    }

    /// "23:05 to 07:00 · edited".
    private func subtitle(_ session: SleepSession) -> String {
        var parts = [session.timesText]
        if session.edited { parts.append("edited") }
        if session.dataGap { parts.append("data gap") }
        if session.isImported { parts.append("imported") }
        return parts.joined(separator: " · ")
    }
}
