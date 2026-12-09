import SwiftUI

@main
struct BedussiApp: App {
    var body: some Scene {
        WindowGroup {
            RootView()
                .preferredColorScheme(.dark)
                .tint(Theme.ink)
        }
    }
}
