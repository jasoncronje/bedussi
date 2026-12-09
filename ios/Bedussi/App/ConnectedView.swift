import BedussiKit
import SwiftUI

/// Owns the connection to the hub and shows the tabs once the first state arrives.
struct ConnectedView: View {
    @State private var store = BedStore(
        client: SimulatedHub(storageURL: URL.applicationSupportDirectory.appending(path: "demo-hub.json"))
    )

    var body: some View {
        @Bindable var store = store

        Group {
            if let snapshot = store.snapshot {
                MainView(snapshot: snapshot)
            } else {
                ProgressView("Connecting to the hub…")
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                    .background(Theme.background)
            }
        }
        .environment(store)
        .task {
            await store.run()
        }
        .alert("That didn't work", isPresented: $store.isShowingError) {
            Button("OK") {}
        } message: {
            Text(store.errorMessage ?? "")
        }
    }
}
