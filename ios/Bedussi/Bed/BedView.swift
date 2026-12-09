import BedussiKit
import SwiftUI

/// The first tab: temperature and power for each zone.
struct BedView: View {
    let snapshot: HubSnapshot

    @Environment(BedStore.self) private var store
    @State private var isShowingSettings = false

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(spacing: 16) {
                    BedStatusBanners(snapshot: snapshot)
                    ForEach(snapshot.mode.zones) { zone in
                        ZoneCard(zone: zone, snapshot: snapshot)
                    }
                }
                .padding()
            }
            .navigationTitle(snapshot.hubName)
            .toolbar {
                ToolbarItem(placement: .topBarLeading) {
                    Button("Settings", systemImage: "gearshape") {
                        isShowingSettings = true
                    }
                }
                ToolbarItem(placement: .primaryAction) {
                    Button("Prime", systemImage: "drop.fill") {
                        store.send(.prime)
                    }
                    .disabled(snapshot.isPriming)
                }
            }
            .sheet(isPresented: $isShowingSettings) {
                SettingsView(snapshot: snapshot)
            }
        }
    }
}
