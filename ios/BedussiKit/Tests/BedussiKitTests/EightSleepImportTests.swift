import Foundation
import Testing
@testable import BedussiKit

/// A made-up day in the shape Eight Sleep's trends API returns.
private nonisolated(unsafe) let trendDay: [String: Any] = [
    "day": "2026-12-07",
    "incomplete": false,
    "mainSessionId": "s2",
    "presenceStart": "2026-12-08T04:56:00.000Z",
    "presenceEnd": "2026-12-08T15:38:30.000Z",
    "sleepStart": "2026-12-08T05:20:00.000Z",
    "sleepEnd": "2026-12-08T15:30:00.000Z",
    "presenceDuration": 38550,
    "sleepDuration": 30270,
    "deepDuration": 5850,
    "remDuration": 8160,
    "lightDuration": 16260,
    "wasoDuration": 960,
    "score": 93,
    "tnt": 36,
    "snoreDuration": 300,
    "sleepQualityScore": [
        "heartRate": ["current": 70, "average": 71.9],
        "hrv": ["current": 42.5],
        "respiratoryRate": ["current": 13.2],
    ],
    "sessions": [
        ["id": "s1", "device": ["side": "left"]],
        [
            "id": "s2",
            "timezone": "America/Los_Angeles",
            "device": ["id": "d", "side": "right"],
            "stageSummary": ["awakeDuration": 2730],
            "stages": [["stage": "awake", "duration": 1410], ["stage": "deep", "duration": 1530]],
            "timeseries": [
                "heartRate": [["2026-12-08T05:20:00.000Z", 82], ["2026-12-08T05:25:00.000Z", 81]],
                "hrv": [["2026-12-08T05:20:00.000Z", 824.3]],
                "rmssd": [["2026-12-08T05:20:00.000Z", 23.75]],
                "nemeanRespiratoryRate": [["2026-12-08T05:00:00.000Z", 15.1]],
                "respiratoryRate": [["2026-12-08T05:19:30.000Z", 13.2]],
                "tempBedC": [["2026-12-08T05:00:00.000Z", 27.4]],
                "tempRoomC": [["2026-12-08T05:00:00.000Z", 24.5]],
                "heating": [],
            ],
        ],
    ],
]

@Suite struct EightSleepImportTests {
    @Test func readsATrendDay() throws {
        let night = try #require(ImportedNight(eightSleepDay: trendDay))
        #expect(night.day == "2026-12-07")
        #expect(night.side == .right)
        #expect(night.sessionId == "s2")
        #expect(night.presenceStart == date(8, 4, 56))
        #expect(night.presenceEnd == date(8, 15, 38, second: 30))
        #expect(night.sleepSeconds == 30270)
        #expect(night.awakeSeconds == 2730)
        #expect(night.heartRate == 70)
        #expect(night.hrv == 42.5)
        #expect(night.breathingRate == 13.2)
        #expect(night.score == 93)
        #expect(night.stages == [.init(stage: "awake", seconds: 1410), .init(stage: "deep", seconds: 1530)])
        #expect(night.series.heartRate == [.init(time: date(8, 5, 20), value: 82), .init(time: date(8, 5, 25), value: 81)])
        #expect(night.series.breathingRate.first?.value == 15.1)
        #expect(night.series.bedTempC.first?.value == 27.4)
        #expect(night.timeZone == "America/Los_Angeles")
    }

    @Test func skipsUnfinishedDays() throws {
        var day = trendDay
        day["incomplete"] = true
        #expect(ImportedNight(eightSleepDay: day) == nil)
        // Last night, out of bed long enough: read, but without its score.
        let late = try #require(ImportedNight(eightSleepDay: day, endedBefore: .distantFuture))
        #expect(late.score == nil)
        #expect(late.hrv != nil)
        day = trendDay
        day["presenceEnd"] = nil
        #expect(ImportedNight(eightSleepDay: day) == nil)
    }

    @Test func leavesTheSideOutWhenEightSleepGivesNone() throws {
        var day = trendDay
        day["sessions"] = []
        let night = try #require(ImportedNight(eightSleepDay: day))
        #expect(night.side == nil)
        #expect(night.series.heartRate.isEmpty)
        let object = try JSONSerialization.jsonObject(with: HubJSON.encoder.encode(night)) as? [String: Any]
        #expect(object?["side"] == nil)
    }

    /// The hub's import shape: times in Unix ms, series as `[ms, value]`.
    @Test func encodesForTheHub() throws {
        let night = try #require(ImportedNight(eightSleepDay: trendDay))
        let data = try HubJSON.encoder.encode(night)
        let object = try #require(try JSONSerialization.jsonObject(with: data) as? [String: Any])
        #expect(object["presenceStartMs"] as? Int64 == 1_796_705_760_000)
        #expect(object["side"] as? String == "right")
        let series = try #require(object["series"] as? [String: Any])
        let hr = try #require(series["heartRate"] as? [[Double]])
        #expect(hr.first == [1_796_707_200_000, 82])
        #expect(try HubJSON.decoder.decode(ImportedNight.self, from: data) == night)
    }

    @Test func becomesANightOnTheSleepScreen() throws {
        let night = try #require(ImportedNight(eightSleepDay: trendDay))
        // Slept on the right, shown for a profile now on the left.
        let summary = NightSummary(imported: night, side: .left)
        #expect(summary.isImported)
        #expect(summary.side == .left)
        #expect(summary.bedIn == night.presenceStart)
        #expect(summary.samples.count == 2)
        #expect(summary.samples[0].hrv == 23.75)
        // The nearest HRV reading within 10 minutes.
        #expect(summary.samples[1].hrv == 23.75)
        #expect(summary.samples[1].breathingRate == 15.1)
        #expect(summary.averageBedTemperature == 27.4)
        // The night's own figures, as the Eight Sleep app shows them.
        #expect(summary.averageHRV == 42.5)
        #expect(summary.averageHeartRate == 70)
        #expect(summary.averageBreathingRate == 13.2)
    }

    @Test func findsTheSleepersOnTheBed() {
        let me: [String: Any] = ["firstName": "Alex", "currentDevice": ["id": "d1", "side": "solo"]]
        #expect(EightSleepCloud.deviceID(me) == "d1")
        let alone = EightSleepCloud.sleepers(userID: "u1", me: me, sides: ["leftUserId": "u1"])
        #expect(alone == [.init(id: "u1", name: "Alex", side: .left, isYou: true)])
        let shared = EightSleepCloud.sleepers(userID: "u1", me: me, sides: ["leftUserId": "u2", "rightUserId": "u1"])
        #expect(shared.map(\.id) == ["u1", "u2"])
        #expect(shared[0].side == .right)
        #expect(shared[1] == .init(id: "u2", name: nil, side: .left, isYou: false))
        // No device: just the signed-in person.
        #expect(EightSleepCloud.sleepers(userID: "u1", me: [:], sides: [:]).count == 1)
    }

    @Test func walksBackUntilAYearIsEmpty() async throws {
        let la = try #require(TimeZone(identifier: "America/Los_Angeles"))
        let windows = Windows()
        let result = try await EightSleepImport.run(
            fetch: { from, to in
                let n = await windows.add(from, to)
                // Two months of nights, a gap of two empty months, one more, then nothing.
                guard [0, 1, 4].contains(n) else { return [] }
                return [ImportedNight(day: from, side: .left, presenceStart: .now, presenceEnd: .now)]
            },
            send: { $0.count },
            timeZone: la,
            now: date(9, 20),
            progress: { _ in }
        )
        let seen = await windows.list
        #expect(seen.first?.0 == "2026-11-09")
        #expect(seen.first?.1 == "2026-12-09")
        #expect(seen[1].1 == "2026-11-08")
        #expect(seen.count == 5 + EightSleepImport.emptyWindowsToStop)
        #expect(result.nightsSaved == 3)
        #expect(result.oldestDay == seen[4].0)
        #expect(result.isFinished)
    }
}

private actor Windows {
    var list: [(String, String)] = []
    func add(_ from: String, _ to: String) -> Int {
        list.append((from, to))
        return list.count - 1
    }
}

/// Reads real days pulled by `tools/eightsleep/pull.sh`, when pointed at
/// them: `BEDUSSI_EIGHTSLEEP_DIR=captures/eightsleep/<user> swift test --filter realDays`.
@Test(.enabled(if: ProcessInfo.processInfo.environment["BEDUSSI_EIGHTSLEEP_DIR"] != nil))
func realDays() throws {
    let dir = URL(fileURLWithPath: ProcessInfo.processInfo.environment["BEDUSSI_EIGHTSLEEP_DIR"] ?? "")
    let files = try FileManager.default.contentsOfDirectory(at: dir, includingPropertiesForKeys: nil).filter { $0.pathExtension == "json" }
    #expect(!files.isEmpty)
    for file in files {
        let day = try #require(try JSONSerialization.jsonObject(with: Data(contentsOf: file)) as? [String: Any])
        guard let night = ImportedNight(eightSleepDay: day) else {
            print("realDays: \(file.lastPathComponent) skipped (incomplete: \(day["incomplete"] ?? "?"))")
            continue
        }
        let bytes = try HubJSON.encoder.encode(night).count
        let summary = NightSummary(imported: night, side: .left)
        print("realDays: \(night.day) \(night.side?.rawValue ?? "-") \(Int((night.sleepSeconds ?? 0) / 60)) min asleep, hr \(night.heartRate ?? -1), \(night.series.heartRate.count) hr points, \(summary.samples.count) samples, \(bytes) bytes")
        #expect(night.heartRate != nil && !night.series.heartRate.isEmpty && !summary.samples.isEmpty)
        #expect(bytes < 512 * 1024 / 20)
    }
}
