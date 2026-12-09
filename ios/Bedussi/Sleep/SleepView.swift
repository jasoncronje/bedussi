import BedussiKit
import SwiftUI

/// Nightly metrics per profile (PRD 5.7). Everything here is uncalibrated.
struct SleepView: View {
    let snapshot: HubSnapshot

    @Environment(BedStore.self) private var store
    @State private var selectedSide = Side.left

    private var side: Side {
        snapshot.resolved(selectedSide)
    }

    private var nights: [NightSummary] {
        store.nights[side] ?? []
    }

    var body: some View {
        NavigationStack {
            List {
                if snapshot.profileSides.count > 1 {
                    ProfilePicker(snapshot: snapshot, selection: $selectedSide)
                        .listRowBackground(Color.clear)
                        .listRowInsets(EdgeInsets())
                }

                if let latest = nights.first {
                    Section {
                        NightTiles(night: latest)
                            .listRowInsets(EdgeInsets())
                            .listRowBackground(Color.clear)
                    } header: {
                        Text("Last night")
                    } footer: {
                        Label("Uncalibrated. These numbers are not checked against a reference device.", systemImage: "exclamationmark.triangle")
                    }

                    Section("Time in bed") {
                        TimeInBedChart(nights: nights)
                            .frame(height: 160)
                    }

                    Section("Nights") {
                        ForEach(nights) { night in
                            NavigationLink(value: night.id) {
                                LabeledContent {
                                    Text(night.timeInBed, format: .units(allowed: [.hours, .minutes], width: .narrow))
                                } label: {
                                    Text(night.bedOut, format: .dateTime.weekday(.wide).day().month())
                                }
                            }
                        }
                    }
                } else {
                    ContentUnavailableView("No nights yet", systemImage: "moon.zzz", description: Text("Sleep data shows up after the first night."))
                }
            }
            .navigationTitle("Sleep")
            .navigationDestination(for: NightSummary.ID.self) { id in
                if let night = nights.first(where: { $0.id == id }) {
                    NightDetailView(night: night)
                }
            }
            .task(id: side) {
                await store.loadNights(for: side)
            }
        }
    }
}
