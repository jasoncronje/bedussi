import AVFoundation
import SwiftUI

/// The camera in a sheet, for the hub's pairing code.
struct ScanSheet: View {
    let found: (String) -> Void

    /// Nil until the phone has answered the camera question.
    @State private var isAllowed: Bool?
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            Group {
                if isAllowed == nil {
                    ProgressView()
                } else if isAllowed == true, CodeScanner.isSupported {
                    CodeScanner { text in
                        found(text)
                        dismiss()
                    }
                    .ignoresSafeArea()
                } else {
                    VStack(spacing: 12) {
                        Text("The camera isn't available")
                            .font(.title3.weight(.semibold))
                        Text("Allow the camera for Bedussi in Settings, or copy the pairing link and paste it.")
                            .foregroundStyle(Theme.dim)
                            .multilineTextAlignment(.center)
                    }
                    .padding(32)
                }
            }
            .task {
                isAllowed = await AVCaptureDevice.requestAccess(for: .video)
            }
            .navigationTitle("Scan the pairing code")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel", role: .cancel) {
                        dismiss()
                    }
                }
            }
        }
    }
}
