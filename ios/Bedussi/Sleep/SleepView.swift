import BedussiKit
import SwiftUI

/// One profile's nights: a week of days, time in bed, then what was measured.
struct SleepView: View {
    let snapshot: HubSnapshot
    let profile: Profile

    @State private var selectedID: String?
    @Environment(BedStore.self) private var store

    private var nights: [NightSummary] {
        Array((store.nights[profile.id] ?? []).prefix(7).reversed())
    }

    var body: some View {
        let night = nights.first { $0.id == selectedID } ?? nights.last
        Screen(mood: .night) {
            HStack(spacing: 4) {
                ForEach(nights) { item in
                    let isOn = item.id == night?.id
                    Button {
                        selectedID = item.id
                    } label: {
                        VStack(spacing: 8) {
                            Rectangle()
                                .fill(isOn ? Theme.ink : Theme.faint)
                                .frame(width: 6, height: max(item.bedOut.timeIntervalSince(item.bedIn) / 3600 * 7, 8))
                                .clipShape(.rect(cornerRadius: 2))
                                .frame(height: 70, alignment: .bottom)
                            Text(item.bedOut, format: .dateTime.weekday(.narrow))
                                .font(.caption.weight(.semibold))
                                .foregroundStyle(isOn ? Theme.ink : Theme.faint)
                        }
                        .frame(maxWidth: .infinity)
                        .padding(.vertical, 8)
                        .background(Theme.ink.opacity(isOn ? 0.16 : 0), in: .rect(cornerRadius: 12))
                        .contentShape(.rect)
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel(Text(item.bedOut, format: .dateTime.weekday(.wide).day().month()))
                    .accessibilityAddTraits(isOn ? .isSelected : [])
                }
            }
            .padding(.top, 12)
            .animation(.smooth(duration: 0.35), value: night?.id)
            .sensoryFeedback(.selection, trigger: night?.id)

            if let night {
                let minutes = Int(night.bedOut.timeIntervalSince(night.bedIn) / 60)
                Caps("In bed · \(night.bedOut.formatted(.dateTime.month(.abbreviated).day()))")
                    .padding(.top, 24)
                Text("\(minutes / 60):\(minutes % 60, format: .number.precision(.integerLength(2)))")
                    .font(.numeral(88, weight: .semibold))
                    .tracking(-2)
                    .contentTransition(.numericText())
                    .animation(.snappy(duration: 0.25), value: minutes)
                    .minimumScaleFactor(0.5)
                    .lineLimit(1)
                    .foregroundStyle(Theme.ink)
                    .accessibilityLabel("\(minutes / 60) hours \(minutes % 60) minutes in bed")
                Text("\(night.bedIn, format: .dateTime.hour().minute()) to \(night.bedOut, format: .dateTime.hour().minute())\(night.isImported ? " · Eight Sleep" : "")")
                    .font(.subheadline)
                    .monospacedDigit()
                    .foregroundStyle(Theme.dim)
                    .padding(.bottom, 28)

                Panel {
                // Movement only where it was measured: not on imported nights or older hubs.
                let shown = Metric.allCases.filter { $0 != .movement || night.averageMovement != nil }
                ForEach(shown) { metric in
                    NavigationLink(value: Route.metric(metric, nightID: night.id)) {
                        Row(title: metric.name, icon: metric.symbol, showsLine: metric != shown.first) {
                            RowValue(metric.average(night).map(metric.text))
                        }
                    }
                    .buttonStyle(.plain)
                }
                }
            } else {
                Text("No nights yet")
                    .foregroundStyle(Theme.dim)
                    .padding(.top, 120)
                    .padding(.bottom, 80)
            }
            // Also with no nights: a nap, or a night the bed missed, is in there.
            if store.hasSessions {
                Panel {
                    NavigationLink(value: Route.sessions) {
                        Row(title: "Nights and naps", subtitle: "Fix what the bed got wrong", icon: "list.bullet", showsLine: false) {
                            RowValue()
                        }
                    }
                    .buttonStyle(.plain)
                }
                .padding(.top, 16)
            }
        }
        .modifier(ProfileToolbar(snapshot: snapshot, profile: profile))
        .task(id: "\(profile.id)-\(profile.zone.profileSide)") {
            await store.loadNights(for: profile)
        }
        .task {
            await store.loadSessionSettings()
        }
    }
}
