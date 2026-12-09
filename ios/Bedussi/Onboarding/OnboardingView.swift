import SwiftUI

/// Looks for a hub. Until pairing exists, the demo bed is the way in.
struct OnboardingView: View {
    @AppStorage(SettingsKey.usesDemoHub) private var usesDemoHub = false
    @State private var browser = HubBrowser()

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            Spacer()
            Text("Bedussi")
                .font(.numeral(56))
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
                    Row(title: name, subtitle: "Pairing comes later")
                }
            }
            Hairline()
            Button {
                usesDemoHub = true
            } label: {
                Text("Use the demo bed")
                    .font(.headline)
                    .foregroundStyle(Theme.background)
                    .frame(maxWidth: .infinity, minHeight: 60)
                    .background(Theme.ink, in: .rect(cornerRadius: 12))
            }
            .buttonStyle(.plain)
            .padding(.top, 24)
        }
        .padding(.horizontal, 20)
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
