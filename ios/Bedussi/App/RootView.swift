import SwiftUI

/// Onboarding until a hub is chosen, then the bed.
struct RootView: View {
    @State private var session = HubSession()

    var body: some View {
        @Bindable var session = session

        Group {
            if let client = session.client {
                ConnectedView(client: client)
                    .id(session.generation)
            } else {
                OnboardingView()
            }
        }
        .environment(session)
        .onOpenURL { url in
            Task { await session.pair(url) }
        }
        .alert("Couldn't pair", isPresented: $session.isShowingPairingError) {
            Button("OK") {}
        } message: {
            Text(session.pairingError ?? "")
        }
    }
}
