import Foundation
import Testing
@testable import BedussiKit

@Suite struct ProfileNameTests {
    private let alex = Profile(name: "Alex", zone: .left)
    private let sam = Profile(name: "Sam", zone: .right)

    private var snapshot: HubSnapshot {
        var snapshot = HubSnapshot.demo
        snapshot.profiles = [alex, sam]
        return snapshot
    }

    @Test func namesCompareTrimmedAndIgnoringCase() {
        #expect(Profile.nameKey("  ALEX \n") == "alex")
        #expect(Profile(name: " alex", zone: .both).hasSameName(as: alex))
        #expect(!Profile(name: "Alexa", zone: .both).hasSameName(as: alex))
    }

    @Test func aNewProfileCantTakeAName() {
        let new = Profile(name: "  aLeX ", zone: .both)
        #expect(snapshot.profileWithSameName(as: new)?.id == alex.id)
        #expect(snapshot.profileWithSameName(as: Profile(name: "Kim", zone: .both)) == nil)
    }

    @Test func aRenameCantTakeAName() {
        var renamed = sam
        renamed.name = "alex"
        #expect(snapshot.profileWithSameName(as: renamed)?.id == alex.id)
    }

    @Test func aProfileKeepsItsOwnName() {
        var edited = alex
        edited.name = " ALEX"
        edited.zone = .both
        #expect(snapshot.profileWithSameName(as: edited) == nil)
    }

    @Test func storedDuplicatesStaySavableUnderTheirName() {
        var stored = snapshot
        let twin = Profile(name: "alex", zone: .both, isPaused: true)
        stored.profiles.append(twin)
        var resumed = twin
        resumed.isPaused = false
        #expect(stored.profileWithSameName(as: resumed) == nil, "same name as stored")
        resumed.name = "Sam"
        #expect(stored.profileWithSameName(as: resumed)?.id == sam.id)
    }

    @Test func messageMatchesTheHub() {
        #expect(HubSnapshot.duplicateNameMessage(" Alex ") == "There's already a profile called Alex. Pick another name.")
    }

    @Test func sentenceNameTellsTwinsApart() {
        var stored = snapshot
        #expect(stored.sentenceName(alex) == "Alex")
        let both = Profile(name: "Alex", zone: .both, isPaused: true)
        stored.profiles.append(both)
        #expect(stored.sentenceName(alex) == "Alex (left side)")
        #expect(stored.sentenceName(both) == "Alex (both sides)")
        #expect(stored.sentenceName(sam) == "Sam")

        let pausedTwin = Profile(name: "ALEX", zone: .left, isPaused: true)
        stored.profiles = [alex, pausedTwin]
        #expect(stored.sentenceName(alex) == "Alex (left side, on)")
        #expect(stored.sentenceName(pausedTwin) == "ALEX (left side, paused)")

        let third = Profile(name: "Alex", zone: .left)
        stored.profiles = [alex, third]
        #expect(stored.sentenceName(alex) == "Alex (1)")
        #expect(stored.sentenceName(third) == "Alex (2)")
    }

    @Test func simulatedHubRefusesATakenName() async throws {
        let hub = SimulatedHub(calendar: utc, now: date(7, 12))
        let first = try #require(await hub.snapshot.profiles.first)
        let copy = Profile(name: " \(first.name.uppercased()) ", zone: .both, isPaused: true)
        await #expect(throws: HubError.rejected(HubSnapshot.duplicateNameMessage(copy.name))) {
            try await hub.apply(.saveProfile(copy), now: date(7, 12))
        }
        var renamed = first
        renamed.name = "  \(first.name) "
        try await hub.apply(.saveProfile(renamed), now: date(7, 12))
        #expect(await hub.snapshot.profiles.count == 2)
    }
}
