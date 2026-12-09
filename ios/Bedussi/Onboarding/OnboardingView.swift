import SwiftUI

/// Looks for a hub. Until pairing exists, the demo bed is the way in.
struct OnboardingView: View {
    @AppStorage(SettingsKey.usesDemoHub) private var usesDemoHub = false
    @State private var browser = HubBrowser()

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            Spacer()
            Text("Bedussi")
                .font(.system(size: 56, weight: .ultraLight))
                .foregroundStyle(Theme.ink)
            Text("Your bed, run from your own hub. No cloud, no account.")
                .foregroundStyle(Theme.dim)
                .padding(.top, 8)
            Spacer()

            Caps("Hubs nearby")
                .padding(.bottom, 10)
            if browser.hubNames.isEmpty {
                Row(title: "Looking on this network…") {
                    ProgressView()
                }
            } else {
                ForEach(browser.hubNames, id: \.self) { name in
                    Row(title: name, subtitle: "Pairing arrives with the hub program")
                }
            }
            Hairline()
            Button("Use the demo bed") {
                usesDemoHub = true
            }
            .font(.headline)
            .buttonStyle(KeyButtonStyle(isFilled: true))
            .padding(.top, 24)
        }
        .padding(.horizontal, 16)
        .padding(.bottom, 24)
        .background(Theme.background)
        .task {
            browser.start()
        }
        .onDisappear {
            browser.stop()
        }
    }
}
