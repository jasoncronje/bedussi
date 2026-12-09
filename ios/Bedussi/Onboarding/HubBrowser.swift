import Network
import Observation

/// Looks for hubs on the local network over Bonjour (PRD 5.11).
@Observable
final class HubBrowser {
    private(set) var hubNames: [String] = []
    private var browser: NWBrowser?

    func start() {
        guard browser == nil else { return }
        let browser = NWBrowser(for: .bonjour(type: "_bedussi._tcp", domain: nil), using: .tcp)
        browser.browseResultsChangedHandler = { [weak self] results, _ in
            let names = results.compactMap { result -> String? in
                if case .service(let name, _, _, _) = result.endpoint { name } else { nil }
            }
            Task { @MainActor in
                self?.hubNames = names.sorted()
            }
        }
        browser.start(queue: .main)
        self.browser = browser
    }

    func stop() {
        browser?.cancel()
        browser = nil
    }
}
