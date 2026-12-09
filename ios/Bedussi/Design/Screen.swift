import SwiftUI

/// The frame every screen sits in: the colour ground, side margins, a scroll.
/// A title makes it a pushed screen: the system bar shows it and the tab bar hides.
struct Screen<Content: View>: View {
    var title: String?
    /// Leaves the ground to the caller, for a screen that draws its own.
    var isClear = false
    var mood = Mood.neutral
    var maxWidth: CGFloat = 560
    @ViewBuilder var content: Content

    var body: some View {
        let scroll = ScrollView {
            VStack(spacing: 0) {
                content
            }
            .frame(maxWidth: maxWidth)
            .padding(.horizontal, 16)
            .padding(.top, 8)
            .padding(.bottom, 32)
            .frame(maxWidth: .infinity)
        }
        .scrollIndicators(.hidden)
        .background {
            if !isClear {
                Ground(mood: mood)
            }
        }
        if let title {
            scroll
                .navigationTitle(title)
                .navigationBarTitleDisplayMode(.inline)
                .toolbarVisibility(.hidden, for: .tabBar)
        } else {
            // A root tab: the sky runs clean to the top, with no blurred band
            // behind the profile menu while the list is scrolled or pulled.
            scroll
                .scrollEdgeEffectHidden(true, for: .top)
        }
    }
}
