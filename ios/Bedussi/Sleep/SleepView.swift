import BedussiKit
import SwiftUI

/// One profile's nights: a week of days, time in bed, then what was measured.
struct SleepView: View {
    let profile: Profile
    @Binding var isSwitching: Bool

    @State private var selectedID: String?
    @Environment(BedStore.self) private var store

    private var nights: [NightSummary] {
        Array((store.nights[profile.zone.profileSide] ?? []).prefix(7).reversed())
    }

    var body: some View {
        let night = nights.first { $0.id == selectedID } ?? nights.last
        Screen {
            ProfileHeader(profile: profile, isSwitching: $isSwitching)
            HStack(spacing: 0) {
                ForEach(nights) { item in
                    let isOn = item.id == night?.id
                    Button {
                        selectedID = item.id
                    } label: {
                        Text(item.bedOut, format: .dateTime.weekday(.narrow))
                            .font(.subheadline.weight(.semibold))
                            .foregroundStyle(isOn ? Theme.ink : Theme.faint)
                            .frame(maxWidth: .infinity, minHeight: 44)
                            .overlay(alignment: .bottom) {
                                Rectangle()
                                    .fill(isOn ? Theme.ink : .clear)
                                    .frame(width: 14, height: 2)
                                    .padding(.bottom, 6)
                            }
                            .contentShape(.rect)
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel(Text(item.bedOut, format: .dateTime.weekday(.wide).day().month()))
                    .accessibilityAddTraits(isOn ? .isSelected : [])
                }
            }
            .padding(.top, 6)

            if let night {
                let minutes = Int(night.bedOut.timeIntervalSince(night.bedIn) / 60)
                Caps("In bed")
                    .padding(.top, 32)
                Text("\(minutes / 60):\(minutes % 60, format: .number.precision(.integerLength(2)))")
                    .font(.system(size: 96, weight: .ultraLight))
                    .monospacedDigit()
                    .tracking(-3)
                    .minimumScaleFactor(0.5)
                    .lineLimit(1)
                    .foregroundStyle(Theme.ink)
                    .accessibilityLabel("\(minutes / 60) hours \(minutes % 60) minutes in bed")
                Text("\(night.bedIn, format: .dateTime.hour().minute()) to \(night.bedOut, format: .dateTime.hour().minute())")
                    .font(.subheadline)
                    .monospacedDigit()
                    .foregroundStyle(Theme.dim)
                    .padding(.bottom, 30)

                ForEach(Metric.allCases) { metric in
                    NavigationLink(value: Route.metric(metric, nightID: night.id)) {
                        Row(title: metric.name, subtitle: metric.note) {
                            RowValue(metric.average(night).map(metric.text))
                        }
                    }
                    .buttonStyle(.plain)
                }
                Text("Uncalibrated. Not a medical device.")
                    .font(.footnote)
                    .foregroundStyle(Theme.faint)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.top, 20)
            } else {
                Text("No nights yet.")
                    .foregroundStyle(Theme.dim)
                    .padding(.top, 80)
            }
        }
        .task(id: profile.zone.profileSide) {
            await store.loadNights(for: profile.zone.profileSide)
        }
    }
}
