import BedussiKit
import Foundation
import Observation
import UIKit

/// Which hub this phone talks to: a paired one, the demo bed, or none yet.
@Observable
final class HubSession {
    private(set) var client: (any HubClient)?
    private(set) var isDemo = false
    private(set) var isPairing = false
    var pairingError: String?
    /// Changes whenever the client does, so the screens start over.
    private(set) var generation = 0

    var isShowingPairingError: Bool {
        get { pairingError != nil }
        set {
            if !newValue { pairingError = nil }
        }
    }

    init() {
        #if DEBUG
        // `-demo` shows the demo bed for one launch, leaving the pairing alone
        // (for looking at screens on a simulator paired with the real hub).
        // `-demo-ringing` and `-demo-snoozed` start it with the first alarm
        // ringing or snoozed, to look at those screens. `-demo-same-names`
        // gives the second profile the first one's name, on both sides and
        // paused, as an older hub could store them.
        let arguments = ProcessInfo.processInfo.arguments
        if arguments.contains("-demo") {
            var initial = HubSnapshot.demo
            if let profile = initial.profiles.first, let alarm = profile.alarms.first {
                let now = Date.now
                if arguments.contains("-demo-ringing") {
                    initial.activeAlarms = [ActiveAlarm(id: alarm.id, profileID: profile.id, startedAt: now, ringsUntil: now.addingTimeInterval(SimulatedHub.ringTimeout))]
                } else if arguments.contains("-demo-snoozed") {
                    initial.activeAlarms = [ActiveAlarm(id: alarm.id, profileID: profile.id, startedAt: now, snoozedUntil: now.addingTimeInterval(SimulatedHub.snoozeInterval))]
                }
            }
            if arguments.contains("-demo-same-names"), initial.profiles.count > 1 {
                initial.profiles[1].name = initial.profiles[0].name
                initial.profiles[1].zone = .both
                initial.profiles[1].isPaused = true
            }
            // `-demo-early-start`: the first profile's bedtime is an hour
            // away and its night started 20 minutes ago, in bed.
            if arguments.contains("-demo-early-start"), let first = initial.profiles.first {
                let now = Date.now
                let bedtime = now.addingTimeInterval(3600)
                initial.profiles[0].bedtimeRoutines = [BedtimeRoutine(weekdays: Set(Weekday.allCases), bedtime: TimeOfDay(date: bedtime))]
                let start = now.addingTimeInterval(-20 * 60)
                initial.nightStart = NightStart(mode: .on, earlyStarts: [.init(profileID: first.id, bedtime: bedtime, start: start, reason: .inBed)])
                initial.runningStages = [RunningStage(stage: .bedtime, profileID: first.id), nil]
                initial.left.isOn = true
            }
            client = SimulatedHub(initial: initial)
            isDemo = true
            return
        }
        #endif
        if let credentials = HubKeychain.load() {
            connect(credentials)
        } else if UserDefaults.standard.bool(forKey: SettingsKey.usesDemoHub) {
            useDemo()
        }
    }

    func useDemo() {
        UserDefaults.standard.set(true, forKey: SettingsKey.usesDemoHub)
        client = SimulatedHub(storageURL: URL.applicationSupportDirectory.appending(path: "demo-hub.json"))
        isDemo = true
        generation += 1
    }

    /// Pairs with the hub a `bedussi://pair` link points at.
    func pair(_ url: URL) async {
        guard let link = PairingLink(url: url) else {
            pairingError = "That is not a Bedussi pairing code."
            return
        }
        await pair(link)
    }

    /// Pairs with a hub: from its QR code, or typed in and confirmed by hand.
    func pair(_ link: PairingLink) async {
        isPairing = true
        defer { isPairing = false }
        do {
            let credentials = try await NetworkHub.pair(link, deviceName: UIDevice.current.name)
            guard HubKeychain.save(credentials) else {
                pairingError = "Paired, but the Keychain refused to keep the hub. Try again."
                return
            }
            forgetProfiles()
            connect(credentials)
        } catch {
            pairingError = error.localizedDescription
        }
    }

    /// Forgets the hub on this phone. Removing the phone from the hub is the caller's job.
    func leave() {
        HubKeychain.delete()
        UserDefaults.standard.set(false, forKey: SettingsKey.usesDemoHub)
        forgetProfiles()
        client = nil
        isDemo = false
        generation += 1
    }

    private func connect(_ credentials: HubCredentials) {
        UserDefaults.standard.set(false, forKey: SettingsKey.usesDemoHub)
        client = NetworkHub(
            credentials: credentials,
            base: HubSnapshot(hubName: credentials.hubName, hubVersion: ""),
            presetsURL: URL.applicationSupportDirectory.appending(path: "base-presets.json")
        )
        isDemo = false
        generation += 1
    }

    /// Profile choices belong to one hub.
    private func forgetProfiles() {
        UserDefaults.standard.removeObject(forKey: SettingsKey.profileID)
        UserDefaults.standard.removeObject(forKey: SettingsKey.ringProfileID)
    }
}
