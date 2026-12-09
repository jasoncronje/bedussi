import SwiftUI

/// The frame every screen sits in: the black ground, side margins, a scroll.
/// A title makes it a pushed screen: the system bar shows it and the tab bar hides.
struct Screen<Content: View>: View {
    var title: String?
    /// Leaves the ground to the caller, for a screen that draws its own.
    var isClear = false
    var tint = Color.gray
    @ViewBuilder var content: Content

    var body: some View {
        ScrollView {
            VStack(spacing: 0) {
                content
            }
            .frame(maxWidth: 560)
            .padding(.horizontal, 16)
            .padding(.top, 8)
            .padding(.bottom, 32)
            .frame(maxWidth: .infinity)
        }
        .scrollIndicators(.hidden)
        .background {
            if !isClear {
                Ground(tint: tint)
            }
        }
        .navigationTitle(title ?? "")
        .navigationBarTitleDisplayMode(.inline)
        .toolbarVisibility(title == nil ? .automatic : .hidden, for: .tabBar)
    }
}
