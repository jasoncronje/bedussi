import SwiftUI

/// The frame every screen sits in: the dark ground, side margins, a scroll.
struct Screen<Content: View>: View {
    @ViewBuilder var content: Content

    var body: some View {
        ScrollView {
            VStack(spacing: 0) {
                content
            }
            .padding(.horizontal, 16)
            .padding(.bottom, 24)
        }
        .scrollIndicators(.hidden)
        .background(Theme.background)
        .toolbarVisibility(.hidden, for: .navigationBar)
    }
}
