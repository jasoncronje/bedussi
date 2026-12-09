import SwiftUI

/// Pairs with a hub from its QR code, or opens the demo bed.
struct OnboardingView: View {
    @Environment(HubSession.self) private var session

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                Text("Bedussi")
                    .font(.numeral(56, weight: .semibold))
                    .tracking(-1.5)
                    .foregroundStyle(Theme.ink)
                    .padding(.top, 72)
                Text("Your bed, run from your own hub.")
                    .font(.title3)
                    .foregroundStyle(Theme.dim)
                    .padding(.top, 4)

                SectionLabel("Pair with your bed")
                Panel {
                    Row(title: "1. Show the code", subtitle: "Run tools/hub/pair.sh on your Mac", showsLine: false)
                    Row(title: "2. Scan it", subtitle: "Point this phone's camera at it")
                    if session.isPairing {
                        Row(title: "Pairing") {
                            ProgressView()
                        }
                    }
                }
                PasteButton(payloadType: String.self) { strings in
                    guard let url = strings.first.flatMap({ URL(string: $0.trimmingCharacters(in: .whitespacesAndNewlines)) }) else {
                        session.pairingError = "That is not a Bedussi pairing code."
                        return
                    }
                    Task { await session.pair(url) }
                }
                .labelStyle(.titleAndIcon)
                .tint(Theme.key)
                .padding(.top, 12)
                .padding(.leading, 4)

                Button {
                    session.useDemo()
                } label: {
                    Text("Try the demo bed")
                        .font(.headline)
                        .foregroundStyle(Theme.background)
                        .frame(maxWidth: .infinity, minHeight: 56)
                        .background(Theme.ink, in: .rect(cornerRadius: 12))
                }
                .buttonStyle(.plain)
                .padding(.top, 40)
            }
            .frame(maxWidth: 560)
            .padding(.horizontal, 16)
            .padding(.bottom, 32)
            .frame(maxWidth: .infinity)
        }
        .background {
            Ground(tint: Theme.cool)
        }
    }
}
