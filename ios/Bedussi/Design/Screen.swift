import SwiftUI

/// The frame every screen sits in: the black ground, side margins, a scroll.
/// A title makes it a pushed screen: the system bar shows it and the tab bar hides.
struct Screen<Content: View>: View {
    var title: String?
    /// Leaves the ground to the caller, for a screen that draws its own.
    var isClear = false
    @ViewBuilder var content: Content

    var body: some View {
        ScrollView {
            VStack(spacing: 0) {
                content
            }
            .padding(.horizontal, 20)
            .padding(.bottom, 32)
        }
        .scrollIndicators(.hidden)
        .background(isClear ? Color.clear : Theme.background)
        .navigationTitle(title ?? "")
        .navigationBarTitleDisplayMode(.inline)
        .toolbarVisibility(title == nil ? .automatic : .hidden, for: .tabBar)
    }
}
