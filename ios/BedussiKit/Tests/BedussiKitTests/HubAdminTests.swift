import Foundation
import Testing
@testable import BedussiKit

@Suite struct HubAdminTests {
    @Test func ordersVersionsTheSemverWay() throws {
        let order = ["0.1.0", "0.2.0-dev.gabc1234", "0.2.0", "0.3.0-nightly.20261210", "0.3.0-nightly.20261210.2",
                     "0.3.0-nightly.20261211", "0.3.0", "0.10.0", "1.0.0"]
        let versions = try order.map { try #require(ReleaseVersion($0)) }
        #expect(versions == versions.sorted())
        for (a, b) in zip(versions, versions.dropFirst()) { #expect(a < b, "\(a) < \(b)") }
        #expect(ReleaseVersion("v0.2.0") == ReleaseVersion("0.2.0"))
        #expect(ReleaseVersion("0.2.0+build.5") == ReleaseVersion("0.2.0"))
        #expect(ReleaseVersion("0.3.0-nightly.1")?.isNightly == true)
        #expect(ReleaseVersion("0.3.0")?.isNightly == false)
        for bad in ["", "1.2", "1.2.3.4", "a.b.c", "1.2.3-", "1..3", "-1.2.3"] { #expect(ReleaseVersion(bad) == nil, "\(bad)") }
    }

    @Test func offersOnlyNewerReleasesTheAppCanDrive() {
        let release = DemoReleases.release("0.3.0", .stable, notes: "")
        #expect(HubUpdater.offer(release, hubVersion: "0.2.0", appVersion: "0.1.0") == .available(release))
        #expect(HubUpdater.offer(release, hubVersion: "0.3.0", appVersion: "0.1.0") == .upToDate(newest: "0.3.0"))
        #expect(HubUpdater.offer(release, hubVersion: "0.4.0-nightly.1", appVersion: "0.1.0") == .upToDate(newest: "0.3.0"))
        // A local build is offered only a later version than its own.
        #expect(HubUpdater.offer(release, hubVersion: "0.3.0-dev.gabc", appVersion: "0.1.0") == .upToDate(newest: "0.3.0"))
        #expect(HubUpdater.offer(release, hubVersion: "0.2.0-dev.gabc", appVersion: "0.1.0") == .available(release))
        #expect(HubUpdater.offer(nil, hubVersion: "0.2.0", appVersion: "0.1.0") == .upToDate(newest: nil))
        var needsApp = release
        needsApp.manifest.minAppVersion = "0.2.0"
        #expect(HubUpdater.offer(needsApp, hubVersion: "0.2.0", appVersion: "0.1.0") == .needsNewerApp(needsApp))
    }

    @Test func picksTheNewestReleaseForTheChannel() throws {
        let json = """
        [{"tag_name":"v0.3.0-nightly.20261211","draft":false,"html_url":"https://x/n2","assets":[{"name":"manifest.json","browser_download_url":"https://x/n2/m"}]},
         {"tag_name":"v0.4.0-nightly.20261212","draft":true,"assets":[{"name":"manifest.json","browser_download_url":"https://x/d/m"}]},
         {"tag_name":"v0.2.0","draft":false,"assets":[{"name":"manifest.json","browser_download_url":"https://x/s/m"}]},
         {"tag_name":"v0.2.1","draft":false,"assets":[]},
         {"tag_name":"v0.9.0-rc.1","draft":false,"assets":[{"name":"manifest.json","browser_download_url":"https://x/rc/m"}]},
         {"tag_name":"bedussi-observe-1","draft":false,"assets":[{"name":"manifest.json","browser_download_url":"https://x/o/m"}]}]
        """
        let decoder = JSONDecoder()
        decoder.keyDecodingStrategy = .convertFromSnakeCase
        let releases = try decoder.decode([GitHubReleases.Release].self, from: Data(json.utf8))
        #expect(GitHubReleases.pick(releases, for: .stable)?.tagName == "v0.2.0")
        #expect(GitHubReleases.pick(releases, for: .nightly)?.tagName == "v0.3.0-nightly.20261211")
        #expect(GitHubReleases.pick([], for: .stable) == nil)
    }

    @Test func readsTheHubsReplies() throws {
        let logs = try HubJSON.decoder.decode(HubLogs.self, from: Data("""
        {"lines":["a","b"],"journalError":null,"version":"0.2.0","mode":"control","startedMs":1765300000000,
         "nowMs":1765300060000,"frank":{"up":true,"connected":null,"heartbeatMs":1765300059000}}
        """.utf8))
        #expect(logs.lines == ["a", "b"])
        #expect(logs.hubNow.timeIntervalSince(try #require(logs.startedAt)) == 60)
        #expect(logs.frank.up == true && logs.frank.connected == nil)
        #expect(logs.text == "a\nb")
        let update = try HubJSON.decoder.decode(HubUpdateStatus.self, from: Data("""
        {"version":"0.2.0","channel":"nightly","target":"t","previous":"0.1.0","package":null,"pending":null,
         "last":{"result":"rolledBack","kind":"install","from":"0.1.0","to":"0.2.0","atMs":1,"reason":"no confirmation in 90 s"},"keyIds":["x"]}
        """.utf8))
        #expect(update.channel == .nightly)
        #expect(update.last?.isRolledBack == true)
        #expect(update.last?.reason == "no confirmation in 90 s")
        let devices = try HubJSON.decoder.decode(HubDeviceList.self, from: Data("""
        {"devices":[{"id":"a1","name":"Alex's iPhone","createdMs":1000,"lastSeenMs":null}],"you":"a1"}
        """.utf8))
        #expect(devices.devices.first?.lastSeen == nil)
        let storage = try HubJSON.decoder.decode(HubStorage.self, from: Data("""
        {"retentionDays":30,"stats":{"buckets":10,"oldestMs":null,"newestMs":null,"fileBytes":4096}}
        """.utf8))
        #expect(storage.stats.fileBytes == 4096)
        #expect(storage.flash == nil)
    }

    @Test func decodesFlashWear() throws {
        let storage = try HubJSON.decoder.decode(HubStorage.self, from: Data("""
        {"retentionDays":30,"stats":{"buckets":10,"oldestMs":null,"newestMs":null,"fileBytes":4096},
         "flash":{"device":"mmcblk0","name":"PJ3032","maker":"Kingston","made":"2024-03","sizeBytes":10418651136,
          "lifeA":1,"lifeB":11,"preEol":1,"wearStep":11,"level":"worn","writtenBytes":783437824,
          "uptimeSecs":190987,"writesPerDay":354000000}}
        """.utf8))
        let flash = try #require(storage.flash)
        #expect(flash.level == .worn)
        #expect(flash.wearText == "Past rated life")
        #expect(flash.fraction == 1)
        #expect(flash.detail.hasPrefix("Spare blocks normal · "))
        var young = flash
        young.wearStep = 2
        #expect(young.wearText == "10–20% used")
    }

    @Test func installsAndFollowsTheSwitch() async throws {
        let admin = DemoHubAdmin(switchTime: .zero)
        var updater = HubUpdater(admin: admin, source: DemoReleases(), appVersion: "0.1.0")
        updater.pollInterval = .milliseconds(10)
        guard case .available(let release) = try await updater.check(try await admin.updateStatus()) else {
            Issue.record("expected an update")
            return
        }
        let steps = StepLog()
        let last = try await updater.install(release) { await steps.add($0) }
        #expect(await steps.steps == [.downloading, .sending, .switching, .waiting])
        #expect(last?.to == "0.3.0")
        #expect(last?.isRolledBack == false)
        #expect(try await admin.updateStatus().version == "0.3.0")
        #expect(try await updater.check(try await admin.updateStatus()) == .upToDate(newest: "0.3.0"))
        let back = try await updater.rollback { _ in }
        #expect(back?.to == "0.2.0")
    }

    @Test func refusesADownloadThatDoesNotMatch() async throws {
        let admin = DemoHubAdmin(switchTime: .zero)
        let updater = HubUpdater(admin: admin, source: DemoReleases(), appVersion: "0.1.0")
        var release = DemoReleases.release("0.3.0", .stable, notes: "")
        release.manifest.sha256 = String(repeating: "0", count: 64)
        await #expect(throws: HubError.self) { try await updater.install(release) { _ in } }
        #expect(try await admin.updateStatus().version == "0.2.0")
    }
}

private actor StepLog {
    var steps: [UpdateStep] = []
    func add(_ step: UpdateStep) { steps.append(step) }
}
