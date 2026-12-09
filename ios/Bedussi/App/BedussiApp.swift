import SwiftUI

@main
struct BedussiApp: App {
    init() {
        AlarmNotifications.shared.install()
    }

    var body: some Scene {
        WindowGroup {
            RootView()
                .tint(Theme.ink)
        }
    }
}
