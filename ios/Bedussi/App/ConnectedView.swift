import BedussiKit
import SwiftUI

/// Owns the connection to the hub and shows the tabs once the first state arrives.
struct ConnectedView: View {
    @State private var store: BedStore
    @State private var admin: HubAdminModel
    @Environment(\.horizontalSizeClass) private var sizeClass
    @Environment(HubSession.self) private var session

    init(client: any HubClient) {
        _store = State(initialValue: BedStore(client: client))
        _admin = State(initialValue: HubAdminModel(client: client))
    }

    var body: some View {
        @Bindable var store = store

        Group {
            if let snapshot = store.snapshot {
                MainView(snapshot: snapshot)
            } else {
                waiting
            }
        }
        .environment(store)
        .environment(admin)
        .task {
            await store.run()
        }
        .alert("That didn't work", isPresented: $store.isShowingError) {
            Button("OK") {}
        } message: {
            Text(store.errorMessage ?? "")
        }
    }

    @ViewBuilder
    private var waiting: some View {
        switch store.connection {
        case .unauthorized, .untrusted:
            problem {
                Text("This phone is no longer paired")
                    .font(.title3.weight(.semibold))
                Text(store.connection == .untrusted ? "The hub's certificate changed." : "The hub removed it.")
                    .foregroundStyle(Theme.dim)
                Button("Pair again") {
                    session.leave()
                }
                .buttonStyle(ActionStyle())
            }
        case .offline(let reason):
            problem {
                Text("Can't reach the hub")
                    .font(.title3.weight(.semibold))
                Text(reason)
                    .foregroundStyle(Theme.dim)
                    .multilineTextAlignment(.center)
                ProgressView()
                Button("Forget this hub") {
                    session.leave()
                }
                .buttonStyle(ActionStyle())
            }
        default:
            Screen(maxWidth: sizeClass == .regular ? 920 : 560) { LoadingSkeleton.bed }
        }
    }

    private func problem(@ViewBuilder content: () -> some View) -> some View {
        VStack(spacing: 16, content: content)
            .padding(32)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .background { Ground() }
    }
}
