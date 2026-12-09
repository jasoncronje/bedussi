import SwiftUI

struct OnboardingView: View {
    @AppStorage(SettingsKey.usesDemoHub) private var usesDemoHub = false
    @State private var browser = HubBrowser()

    var body: some View {
        NavigationStack {
            List {
                Section {
                    VStack(spacing: 12) {
                        Image(systemName: "bed.double.fill")
                            .font(.system(.largeTitle))
                            .imageScale(.large)
                            .foregroundStyle(.tint)
                            .accessibilityHidden(true)
                        Text("Bedussi")
                            .font(.largeTitle.bold())
                        Text("Your bed, run from your own hub. No cloud, no account.")
                            .foregroundStyle(.secondary)
                            .multilineTextAlignment(.center)
                    }
                    .frame(maxWidth: .infinity)
                    .padding(.vertical)
                    .listRowBackground(Color.clear)
                }

                Section {
                    if browser.hubNames.isEmpty {
                        HStack(spacing: 12) {
                            ProgressView()
                            Text("Looking for a hub on this network…")
                                .foregroundStyle(.secondary)
                        }
                    } else {
                        ForEach(browser.hubNames, id: \.self) { name in
                            LabeledContent(name, value: "Pairing not built yet")
                        }
                    }
                } header: {
                    Text("Hubs nearby")
                } footer: {
                    Text("Pairing arrives with the hub program. Until then the demo bed runs every screen on this phone.")
                }

                Section {
                    Button("Use the Demo Bed", systemImage: "play.fill") {
                        usesDemoHub = true
                    }
                }
            }
            .task {
                browser.start()
            }
            .onDisappear {
                browser.stop()
            }
        }
    }
}
