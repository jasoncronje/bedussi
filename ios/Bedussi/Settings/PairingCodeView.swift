import CoreImage.CIFilterBuiltins
import BedussiKit
import SwiftUI

/// A one-time QR code another phone scans to join this bed, and the same
/// pairing as an address and 6 digits to type.
struct PairingCodeView: View {
    @State private var code: Image?
    @State private var link: PairingLink?
    @State private var failure: String?
    @Environment(BedStore.self) private var store
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            VStack(spacing: 20) {
                if let code {
                    code
                        .interpolation(.none)
                        .resizable()
                        .scaledToFit()
                        .frame(maxWidth: 260)
                        .padding(16)
                        .background(.white, in: .rect(cornerRadius: 12))
                        .accessibilityLabel("Pairing code")
                    if let link, let shortCode = link.shortCode {
                        Panel {
                            Row(title: "Address", showsLine: false) { Text(link.address).font(.body.monospacedDigit()).foregroundStyle(Theme.ink).textSelection(.enabled) }
                            Row(title: "Code") { Text(shortCode).font(.body.monospacedDigit()).foregroundStyle(Theme.ink).textSelection(.enabled) }
                            Row(title: "Check") { Text(link.check).font(.body.monospacedDigit()).foregroundStyle(Theme.ink).textSelection(.enabled) }
                        }
                        .frame(maxWidth: 292)
                    }
                } else if let failure {
                    Text(failure)
                        .foregroundStyle(Theme.dim)
                        .multilineTextAlignment(.center)
                } else {
                    ProgressView()
                }
            }
            .padding(24)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .navigationTitle("Pair another phone")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .confirmationAction) {
                    Button("Done") {
                        dismiss()
                    }
                }
            }
        }
        .task {
            do {
                guard let link = try await store.newPairing() else {
                    failure = "The demo bed has nothing to pair."
                    return
                }
                self.link = link
                code = Self.qrCode(link.url)
            } catch {
                failure = error.localizedDescription
            }
        }
    }

    private static func qrCode(_ text: String) -> Image? {
        let filter = CIFilter.qrCodeGenerator()
        filter.message = Data(text.utf8)
        guard let output = filter.outputImage,
              let image = CIContext().createCGImage(output, from: output.extent)
        else { return nil }
        return Image(decorative: image, scale: 1)
    }
}
