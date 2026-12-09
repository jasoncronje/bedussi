import SwiftUI

/// Onboarding until a hub is chosen, then the bed.
struct RootView: View {
    @AppStorage(SettingsKey.usesDemoHub) private var usesDemoHub = false

    var body: some View {
        if usesDemoHub {
            ConnectedView()
        } else {
            OnboardingView()
        }
    }
}
