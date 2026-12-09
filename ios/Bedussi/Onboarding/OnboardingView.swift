import SwiftUI

/// Pairs with a hub from its QR code, or opens the demo bed.
struct OnboardingView: View {
    @Environment(HubSession.self) private var session
    @State private var isScanning = false
    @State private var isEnteringManually = false

    private func pair(_ text: String) {
        guard let url = URL(string: text.trimmingCharacters(in: .whitespacesAndNewlines)) else {
            session.pairingError = "That is not a Bedussi pairing code."
            return
        }
        Task { await session.pair(url) }
    }

    var body: some View {
        GeometryReader { proxy in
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
                    Text("Sleep on your own network.")
                        .font(.title3)
                        .foregroundStyle(Theme.dim)
                        .padding(.top, 16)

                    Spacer(minLength: 48)

                    Button {
                        isScanning = true
                    } label: {
                        HStack(spacing: 10) {
                            if session.isPairing {
                                ProgressView()
                                    .tint(Theme.background)
                                Text("Pairing")
                            } else {
                                Image(systemName: "qrcode.viewfinder")
                                Text("Scan pairing code")
                            }
                        }
                        .font(.headline)
                        .foregroundStyle(Theme.background)
                        .frame(maxWidth: .infinity, minHeight: 56)
                        .background(Theme.ink, in: .rect(cornerRadius: 12))
                    }
                    .buttonStyle(KeyPressStyle())
                    .disabled(session.isPairing)

                    HStack {
                        Button("Try the demo bed") {
                            session.useDemo()
                        }
                        .font(.subheadline.weight(.medium))
                        .foregroundStyle(Theme.ink)
                        .frame(minHeight: 44)
                        .contentShape(.rect)
                        Spacer()
                        Button("Enter manually") {
                            isEnteringManually = true
                        }
                        .font(.subheadline.weight(.medium))
                        .foregroundStyle(Theme.ink)
                        .frame(minHeight: 44)
                        .contentShape(.rect)
                        .disabled(session.isPairing)
                    }
                    .padding(.top, 16)
                }
                .frame(maxWidth: 560)
                .padding(.horizontal, 16)
                .padding(.bottom, 24)
                .frame(maxWidth: .infinity, minHeight: proxy.size.height)
            }
            .scrollBounceBehavior(.basedOnSize)
        }
        .background {
            Ground(mood: .cool)
        }
        .sheet(isPresented: $isEnteringManually) {
            ManualPairSheet()
        }
        .sheet(isPresented: $isScanning) {
            ScanSheet { text in
                pair(text)
            }
        }
    }
}
