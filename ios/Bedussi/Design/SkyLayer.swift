import SwiftUI

/// The Metal sky as a SwiftUI view.
struct SkyLayer: UIViewRepresentable {
    var colors: [SIMD3<Float>]
    var grain: Float

    func makeUIView(context: Context) -> SkyMetalView { SkyMetalView() }

    func updateUIView(_ view: SkyMetalView, context: Context) {
        view.colors = colors
        view.grain = grain
    }
}
