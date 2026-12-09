import BedussiKit
import SwiftUI

/// One profile's nights: a week of days, time in bed, then what was measured.
struct SleepView: View {
    let snapshot: HubSnapshot
    let profile: Profile

    @State private var selectedID: String?
    @Environment(BedStore.self) private var store

    private var nights: [NightSummary] {
        Array((store.nights[profile.zone.profileSide] ?? []).prefix(7).reversed())
    }

    var body: some View {
        let night = nights.first { $0.id == selectedID } ?? nights.last
        Screen {
            HStack(spacing: 0) {
                ForEach(nights) { item in
                    let isOn = item.id == night?.id
                    Button {
                        selectedID = item.id
                    } label: {
                        VStack(spacing: 8) {
                            Rectangle()
                                .fill(isOn ? Theme.ink : Theme.line)
                                .frame(width: 3, height: max(item.bedOut.timeIntervalSince(item.bedIn) / 3600 * 7, 8))
                                .frame(height: 70, alignment: .bottom)
                            Text(item.bedOut, format: .dateTime.weekday(.narrow))
                                .font(.caption.weight(.semibold))
                                .foregroundStyle(isOn ? Theme.ink : Theme.faint)
                        }
                        .frame(maxWidth: .infinity)
                        .contentShape(.rect)
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel(Text(item.bedOut, format: .dateTime.weekday(.wide).day().month()))
                    .accessibilityAddTraits(isOn ? .isSelected : [])
                }
            }
            .padding(.top, 16)
            .animation(.smooth(duration: 0.35), value: night?.id)
            .sensoryFeedback(.selection, trigger: night?.id)

            if let night {
                let minutes = Int(night.bedOut.timeIntervalSince(night.bedIn) / 60)
                Caps("In bed")
                    .padding(.top, 40)
                Text("\(minutes / 60):\(minutes % 60, format: .number.precision(.integerLength(2)))")
                    .font(.numeral(80))
                    .contentTransition(.numericText())
                    .animation(.snappy(duration: 0.25), value: minutes)
                    .minimumScaleFactor(0.5)
                    .lineLimit(1)
                    .foregroundStyle(Theme.ink)
                    .accessibilityLabel("\(minutes / 60) hours \(minutes % 60) minutes in bed")
                Text("\(night.bedIn, format: .dateTime.hour().minute()) to \(night.bedOut, format: .dateTime.hour().minute())")
                    .font(.subheadline)
                    .monospacedDigit()
                    .foregroundStyle(Theme.dim)
                    .padding(.bottom, 40)

                ForEach(Metric.allCases) { metric in
                    NavigationLink(value: Route.metric(metric, nightID: night.id)) {
                        Row(title: metric.name, icon: metric.symbol) {
                            RowValue(metric.average(night).map(metric.text))
                        }
                    }
                    .buttonStyle(.plain)
                }
            } else {
                Text("No nights yet")
                    .foregroundStyle(Theme.dim)
                    .padding(.top, 120)
            }
        }
        .modifier(ProfileToolbar(snapshot: snapshot, profile: profile))
        .task(id: profile.zone.profileSide) {
            await store.loadNights(for: profile.zone.profileSide)
        }
    }
}
