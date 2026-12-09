import SwiftUI

/// Pairs with a hub from its QR code, or opens the demo bed.
struct OnboardingView: View {
    @Environment(HubSession.self) private var session
    @State private var isScanning = false

    private func pair(_ text: String) {
        guard let url = URL(string: text.trimmingCharacters(in: .whitespacesAndNewlines)) else {
            session.pairingError = "That is not a Bedussi pairing code."
            return
        }
        Task { await session.pair(url) }
    }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                Image(.wordmark)
                    .resizable()
                    .scaledToFit()
                    .frame(width: 208)
                    .foregroundStyle(Theme.ink)
                    .accessibilityLabel("Bedussi")
                    .accessibilityAddTraits(.isHeader)
                    .padding(.top, 84)
                    .padding(.bottom, 16)
                Text("Sleep on your own network. Local control for the Eight Sleep Pod.")
                    .font(.title3)
                    .foregroundStyle(Theme.dim)
                    .padding(.top, 4)

                SectionLabel("Pair with your bed")
                Panel {
                    Row(title: "1. Show the code", subtitle: "Run tools/hub/pair.sh on your Mac", showsLine: false)
                    Row(title: "2. Scan it with this phone")
                    if session.isPairing {
                        Row(title: "Pairing") {
                            ProgressView()
                        }
                    }
                }
                Button {
                    isScanning = true
                } label: {
                    Label("Scan code", systemImage: "qrcode.viewfinder")
                        .font(.headline)
                        .foregroundStyle(Theme.background)
                        .frame(maxWidth: .infinity, minHeight: 56)
                        .background(Theme.ink, in: .rect(cornerRadius: 12))
                }
                .buttonStyle(.plain)
                .disabled(session.isPairing)
                .padding(.top, 16)
                HStack {
                    Text("Have the link instead?")
                        .font(.subheadline)
                        .foregroundStyle(Theme.dim)
                    Spacer()
                    PasteButton(payloadType: String.self) { strings in
                        pair(strings.first ?? "")
                    }
                    .labelStyle(.titleAndIcon)
                    .tint(Theme.key)
                }
                .padding(.top, 16)
                .padding(.horizontal, 4)

                Button {
                    session.useDemo()
                } label: {
                    Text("Try the demo bed")
                        .font(.headline)
                        .foregroundStyle(Theme.ink)
                        .frame(maxWidth: .infinity, minHeight: 56)
                        .background(Theme.key, in: .rect(cornerRadius: 12))
                }
                .buttonStyle(.plain)
                .padding(.top, 32)
            }
            .frame(maxWidth: 560)
            .padding(.horizontal, 16)
            .padding(.bottom, 32)
            .frame(maxWidth: .infinity)
        }
        .background {
            Ground(mood: .cool)
        }
        .sheet(isPresented: $isScanning) {
            ScanSheet { text in
                pair(text)
            }
        }
    }
}
