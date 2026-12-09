import CoreImage.CIFilterBuiltins
import SwiftUI

/// A one-time QR code another phone scans to join this bed.
struct PairingCodeView: View {
    @State private var code: Image?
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
                    Text("Point the other phone's camera at this. It works once, for 10 minutes.")
                        .font(.subheadline)
                        .foregroundStyle(Theme.dim)
                        .multilineTextAlignment(.center)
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
                guard let url = try await store.newPairingURL() else {
                    failure = "The demo bed has nothing to pair."
                    return
                }
                code = Self.qrCode(url)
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
