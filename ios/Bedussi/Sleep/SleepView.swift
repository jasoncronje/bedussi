import BedussiKit
import SwiftUI

/// One profile's sleep a day at a time: a week of days, the day's total time
/// in bed, when each night and nap was, and what was measured. A day with one
/// session edits it here; a day with more lists them, each with its own screen.
struct SleepView: View {
    let snapshot: HubSnapshot
    let profile: Profile

    @State private var selected: Date?
    @State private var retry = 0
    @Environment(BedStore.self) private var store

    private var days: [SleepDay] {
        Array(SleepDay.days(store.nights[profile.id] ?? []).suffix(7))
    }

    var body: some View {
        let day = days.first { $0.day == selected } ?? days.last
        Screen(mood: .night) {
            ProfileToolbar(snapshot: snapshot, profile: profile)
            HStack(spacing: 4) {
                ForEach(days) { item in
                    dayKey(item, isOn: item.day == day?.day)
                }
            }
            .padding(.top, 12)
            .animation(.smooth(duration: 0.35), value: selected)
            .sensoryFeedback(.selection, trigger: selected)

            if let day, let combined = day.combined {
                SleepFigure(
                    caption: "In bed · \(day.day.formatted(.dateTime.month(.abbreviated).day()))",
                    minutes: day.minutes,
                    detail: day.detail
                )
                DayLine(day: day)
                    .padding(.top, 16)
                    .padding(.bottom, day.sessions.count > 1 ? 0 : 28)

                if day.sessions.count > 1 {
                    SectionLabel("Sessions")
                    Panel {
                        ForEach(day.sessions) { session in
                            NavigationLink(value: Route.sleepSession(nightID: session.id)) {
                                Row(title: session.kindName, subtitle: session.detail, icon: (session.kind ?? .night).symbol, showsLine: session.id != day.sessions.first?.id) {
                                    RowValue(SleepDay.clock(session.minutes))
                                }
                            }
                            .buttonStyle(.plain)
                        }
                    }
                    SectionLabel("The whole day")
                    MetricRows(night: combined, ids: day.sessions.map(\.id))
                } else {
                    MetricRows(night: combined, ids: [combined.id])
                    SessionEditorSection(night: combined)
                }
            } else if store.nights[profile.id] == nil {
                if store.failedNightLoads.contains(profile.id) {
                    VStack(spacing: 16) {
                        Text("Couldn’t load nights")
                        Button("Try again") { retry += 1 }
                            .buttonStyle(ActionStyle())
                    }
                    .padding(.top, 120)
                } else {
                    LoadingSkeleton.sleep
                }
            } else {
                Text("No nights yet")
                    .foregroundStyle(Theme.dim)
                    .padding(.top, 120)
                    .padding(.bottom, 80)
            }
        }
        .task(id: "\(profile.id)-\(profile.zone.profileSide)-\(retry)") {
            await store.loadNights(for: profile)
        }
        .task {
            await store.loadSessionSettings()
            await store.loadSessions()
        }
    }

    /// A day in the week strip: a bar for each night, a short amber one on
    /// top for each nap, so a nap-only day still shows.
    private func dayKey(_ item: SleepDay, isOn: Bool) -> some View {
        let hours = Double(item.minutes) / 60
        // 7 points an hour, squeezed on a long day so the bars fit.
        let perHour = min(7, 64 / max(hours, 1))
        return Button {
            selected = item.day
        } label: {
            VStack(spacing: 8) {
                VStack(spacing: 2) {
                    ForEach(item.sessions.filter(\.isNap)) { bar($0, perHour: perHour, isOn: isOn) }
                    ForEach(item.sessions.filter { !$0.isNap }) { bar($0, perHour: perHour, isOn: isOn) }
                }
                .frame(height: 70, alignment: .bottom)
                Text(item.day, format: .dateTime.weekday(.narrow))
                    .font(.caption.weight(.semibold))
                    .foregroundStyle(isOn ? Theme.ink : Theme.faint)
            }
            .frame(maxWidth: .infinity)
            .padding(.vertical, 8)
            .background(Theme.ink.opacity(isOn ? 0.16 : 0), in: .rect(cornerRadius: 12))
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityLabel(Text("\(item.day.formatted(.dateTime.weekday(.wide).day().month())), \(item.detail)"))
        .accessibilityAddTraits(isOn ? .isSelected : [])
    }

    private func bar(_ session: NightSummary, perHour: Double, isOn: Bool) -> some View {
        Rectangle()
            .fill(session.isNap ? Theme.nap.opacity(isOn ? 1 : 0.55) : (isOn ? Theme.ink : Theme.faint))
            .frame(width: 6, height: max(Double(session.minutes) / 60 * perHour, session.isNap ? 5 : 8))
            .clipShape(.rect(cornerRadius: 2))
    }
}
