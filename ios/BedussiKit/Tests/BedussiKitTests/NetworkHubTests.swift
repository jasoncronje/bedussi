import Foundation
import Testing
@testable import BedussiKit

@Suite struct NetworkHubTests {
    static let fp = String(repeating: "ab", count: 32)
    static let code = String(repeating: "0f", count: 16)

    // A state object as the hub sends it in control mode (docs/API.md).
    static let controlState = """
    {"hub":{"name":"eight-pod","version":"0.1.0","mode":"control"},
     "limits":{"minLevel":-80,"maxLevel":90},
     "left":{"isOn":true,"targetLevel":-20,"currentLevel":-32,"secondsRemaining":43187,
             "targetC":24.6,"waterC":21.87,"power":-0.17,
             "bedC":{"side":25.79,"out":25.28,"center":25.83,"inner":25.65},
             "presence":{"out":991.0,"center":1226.0,"inner":1508.0,"status":"good"}},
     "right":{"isOn":false,"targetLevel":null,"currentLevel":null,"secondsRemaining":null,
              "targetC":null,"waterC":null,"power":null,"bedC":null,"presence":null},
     "water":{"hasWater":false,"isPriming":true,"needsPriming":false,"level":0.81},
     "room":{"ambientC":24.97,"humidityPct":46.28},
     "frank":{"up":true,"connected":true},
     "meta":{"natsConnected":true,"lastMessageMs":1796786728488,"frankHeartbeatMs":null,"changedMs":1796786727984}}
    """

    @Test func readsThePairingLink() throws {
        let link = try #require(PairingLink(string: "bedussi://pair?host=192.168.1.40&port=8790&fp=\(Self.fp.uppercased())&code=\(Self.code)&name=eight%20pod"))
        #expect(link.host == "192.168.1.40")
        #expect(link.port == 8790)
        #expect(link.fingerprint == Self.fp)
        #expect(link.code == Self.code)
        #expect(link.hubName == "eight pod")
    }

    @Test func refusesBadPairingLinks() {
        let good = "host=h&port=8790&fp=\(Self.fp)&code=\(Self.code)"
        #expect(PairingLink(string: "https://pair?\(good)") == nil)
        #expect(PairingLink(string: "bedussi://other?\(good)") == nil)
        #expect(PairingLink(string: "bedussi://pair?host=h&port=0&fp=\(Self.fp)&code=\(Self.code)") == nil)
        #expect(PairingLink(string: "bedussi://pair?host=h&port=8790&fp=abc&code=\(Self.code)") == nil)
        #expect(PairingLink(string: "bedussi://pair?host=h&port=8790&fp=\(Self.fp)&code=zz") == nil)
        #expect(PairingLink(string: "bedussi://pair?port=8790&fp=\(Self.fp)&code=\(Self.code)") == nil)
    }

    @Test func buildsTheBaseURL() {
        let credentials = HubCredentials(host: "192.168.1.40", port: 8790, fingerprint: Self.fp, token: "", deviceID: "d", hubName: "h")
        #expect(credentials.baseURL.absoluteString == "https://192.168.1.40:8790")
        #expect(credentials.baseURL.appending(path: "v1/events").absoluteString == "https://192.168.1.40:8790/v1/events")
    }

    @Test func laysTheStateOverTheSnapshot() throws {
        let state = try JSONDecoder().decode(WireState.self, from: Data(Self.controlState.utf8))
        var snapshot = HubSnapshot.demo
        snapshot.right = SideState(isOn: true, targetLevel: 30, currentLevel: 10)
        let profiles = snapshot.profiles
        state.apply(to: &snapshot)

        #expect(state.isControlling)
        #expect(snapshot.hubName == "eight-pod")
        #expect(snapshot.hubVersion == "0.1.0")
        #expect(snapshot.limits == TemperatureLimits(minLevel: -80, maxLevel: 90))
        #expect(snapshot.left == SideState(isOn: true, targetLevel: -20, currentLevel: -32))
        // Null keeps the last level; a missing isOn means off.
        #expect(snapshot.right == SideState(isOn: false, targetLevel: 30, currentLevel: 10))
        #expect(snapshot.isPriming)
        #expect(!snapshot.hasWater)
        #expect(snapshot.profiles == profiles)
    }

    @Test func toleratesAnEarlyState() throws {
        let json = #"{"hub":{"name":"eight-pod","version":"0.1.0","mode":"shadow"},"limits":{"minLevel":-100,"maxLevel":100},"left":null,"right":null,"water":null,"frank":{"up":null,"connected":null}}"#
        let state = try JSONDecoder().decode(WireState.self, from: Data(json.utf8))
        var snapshot = HubSnapshot.demo
        let before = snapshot
        state.apply(to: &snapshot)
        #expect(!state.isControlling)
        #expect(snapshot.left == before.left)
        #expect(!snapshot.isPriming)
        #expect(snapshot.hasWater == before.hasWater)
    }

    @Test func encodesTheCommandsTheHubRuns() throws {
        func json(_ command: HubCommand) throws -> [String: AnyHashable]? {
            guard let wire = WireCommand(command) else { return nil }
            let data = try JSONEncoder().encode(wire)
            return try JSONSerialization.jsonObject(with: data) as? [String: AnyHashable]
        }
        #expect(try json(.setLevel(.left, level: -20)) == ["type": "setLevel", "zone": "left", "level": -20])
        #expect(try json(.setPower(.both, isOn: true)) == ["type": "setPower", "zone": "both", "isOn": true])
        #expect(try json(.prime) == ["type": "prime"])
        #expect(try json(.coolFast(.left, minutes: 10)) == ["type": "coolFast", "zone": "left", "minutes": 10])
        let id = UUID()
        #expect(try json(.deleteProfile(id: id)) == ["type": "deleteProfile", "id": id.uuidString])
        #expect(try json(.startNap(profileID: id, minutes: 20)) == ["type": "startNap", "profileId": id.uuidString, "minutes": 20])
        #expect(try json(.cancelNap(profileID: id)) == ["type": "cancelNap", "profileId": id.uuidString])
        #expect(try json(.moveBase(head: 10, feet: 2.5)) == ["type": "moveBase", "head": 10, "feet": 2.5])
        #expect(try json(.deletePreset(id: id)) == ["type": "deletePreset", "id": id.uuidString])
        let tv = BasePreset(id: id, name: "TV", head: 30, feet: 10, symbol: "tv")
        #expect(try json(.savePreset(tv)) == ["type": "savePreset", "preset": ["id": id.uuidString, "name": "TV", "head": 30, "feet": 10, "symbol": "tv"] as [String: AnyHashable]])
        #expect(try json(.stopAlarm(id: id)) == ["type": "stopAlarm", "alarmId": id.uuidString])
        #expect(try json(.snoozeAlarm(id: id)) == ["type": "snoozeAlarm", "alarmId": id.uuidString, "minutes": 9])
        let alarm = Alarm(id: id, vibrationIntensity: 70, vibrationPattern: .double, soundID: "chimes", soundVolume: 60)
        #expect(try json(.previewAlarm(alarm, zone: .left)) == [
            "type": "previewAlarm", "zone": "left", "vibrates": true, "vibrationIntensity": 70,
            "vibrationPattern": "double", "soundID": "chimes", "soundVolume": 60, "seconds": 180,
        ])
        #expect(try json(.stopPreview) == ["type": "stopAlarm", "alarmId": "preview"])
        let silent = Alarm(id: id, soundID: nil)
        #expect(try json(.previewAlarm(silent, zone: .right))?["soundID"] == nil)
        #expect(try json(.previewAlarm(silent, zone: .right))?["soundVolume"] == nil)
    }

    @Test func readsTheHubsRingingAndSnoozedAlarms() throws {
        var snapshot = HubSnapshot.demo
        let profile = try #require(snapshot.profiles.first)
        let alarm = try #require(profile.alarms.first)
        let id = alarm.id.uuidString.lowercased()
        let json = #"{"alarms":[{"id":"\#(id)","sides":["left"],"startedAtMs":1796853600000,"ringingUntilMs":1796853780000,"snoozedUntilMs":null},{"id":"gone","sides":["right"],"startedAtMs":null,"ringingUntilMs":null,"snoozedUntilMs":1796854000000}]}"#
        try HubJSON.decoder.decode(WireState.self, from: Data(json.utf8)).apply(to: &snapshot)
        #expect(snapshot.activeAlarms == [ActiveAlarm(
            id: alarm.id, profileID: profile.id, startedAt: Date(timeIntervalSince1970: 1_796_853_600),
            ringsUntil: Date(timeIntervalSince1970: 1_796_853_780), zone: .left
        )])
        let snoozedJSON = #"{"alarms":[{"id":"\#(id)","sides":["left"],"startedAtMs":null,"ringingUntilMs":null,"snoozedUntilMs":1796854000000}]}"#
        try HubJSON.decoder.decode(WireState.self, from: Data(snoozedJSON.utf8)).apply(to: &snapshot)
        #expect(snapshot.activeAlarms.first?.snoozedUntil == Date(timeIntervalSince1970: 1_796_854_000))
        #expect(snapshot.activeAlarms.first?.isRinging == false)
        // A hub that does not list alarms leaves them as they are.
        try HubJSON.decoder.decode(WireState.self, from: Data("{}".utf8)).apply(to: &snapshot)
        #expect(snapshot.activeAlarms.count == 1)
    }

    @Test func napUsesItsOwnIDAndTheHubProfileForStopAndSnooze() throws {
        var snapshot = HubSnapshot.demo
        let owner = try #require(snapshot.profiles.last?.id)
        let id = UUID()
        let ringing = """
        {"alarms":[{"id":"\(id.uuidString.lowercased())","isNap":true,"profileId":"\(owner.uuidString.lowercased())",
        "sides":["right"],"startedAtMs":1796853600000,"ringingUntilMs":1796855400000,"snoozedUntilMs":null}]}
        """
        try HubJSON.decoder.decode(WireState.self, from: Data(ringing.utf8)).apply(to: &snapshot)
        let nap = try #require(snapshot.activeAlarms.first)
        #expect(nap.id == id && nap.profileID == owner && nap.isNap && nap.isRinging)
        #expect(nap.zone == .right)
        #expect(WireCommand(.snoozeAlarm(id: nap.id))?.alarmId == id.uuidString)

        let snoozed = """
        {"alarms":[{"id":"\(id)","isNap":true,"profileId":"\(owner)","snoozedUntilMs":1796854140000},
                   {"id":"\(UUID())","isNap":true,"profileId":"\(UUID())"}]}
        """
        try HubJSON.decoder.decode(WireState.self, from: Data(snoozed.utf8)).apply(to: &snapshot)
        #expect(snapshot.activeAlarms.count == 1)
        let later = try #require(snapshot.activeAlarms.first)
        #expect(later.id == id && later.profileID == owner && later.isNap && !later.isRinging)
        #expect(WireCommand(.stopAlarm(id: later.id))?.alarmId == id.uuidString)
    }

    @Test func stopsAnUnmatchedRingWithItsOriginalIDAndNoProfiles() throws {
        var snapshot = HubSnapshot(hubName: "Bed", hubVersion: "1")
        let json = """
        {"alarms":[{"id":"W1","sides":["right"],"startedAtMs":1800000,"ringingUntilMs":3600000},
                   {"id":"W2","snoozedUntilMs":4000000}]}
        """
        try HubJSON.decoder.decode(WireState.self, from: Data(json.utf8)).apply(to: &snapshot)
        let ring = try #require(snapshot.ringingAlarm(for: nil))
        #expect(ring.profileID == nil && ring.snoozeID == nil)
        #expect(ring.zone == .right && ring.ringsUntil == Date(timeIntervalSince1970: 3600))
        let command = try #require(WireCommand(ring.stopCommand))
        #expect(command.type == "stopAlarm" && command.alarmId == "W1")
        try HubJSON.decoder.decode(WireState.self, from: Data(#"{"alarms":[]}"#.utf8)).apply(to: &snapshot)
        #expect(snapshot.ringingAlarm(for: nil) == nil)
    }

    @Test func prioritizesOwnRingAndNeverOffersStopForAPartner() throws {
        var snapshot = HubSnapshot.demo
        let mine = try #require(snapshot.profiles.first)
        let partner = try #require(snapshot.profiles.last)
        let scheduled = try #require(mine.alarms.first)
        let removed = UUID().uuidString.lowercased()
        let nap = UUID()
        let json = """
        {"alarms":[{"id":"\(removed)"},{"id":"\(nap)","isNap":true,"profileId":"\(partner.id)"},
                   {"id":"\(scheduled.id)"}]}
        """
        try HubJSON.decoder.decode(WireState.self, from: Data(json.utf8)).apply(to: &snapshot)
        #expect(snapshot.ringingAlarm(for: mine.id)?.snoozeID == scheduled.id)
        #expect(snapshot.ringingAlarm(for: partner.id)?.snoozeID == nap)
        snapshot.activeAlarms.removeAll { $0.id == scheduled.id }
        let fallback = try #require(snapshot.ringingAlarm(for: mine.id))
        #expect(fallback.profileID == nil && fallback.snoozeID == nil)
        #expect(WireCommand(fallback.stopCommand)?.alarmId == removed)
        snapshot.unmatchedRing = nil
        #expect(snapshot.ringingAlarm(for: mine.id) == nil)
        #expect(snapshot.ringingAlarm(for: nil) == nil)
    }

    @Test func ignoresPreviewsBlankIDsAndUnmatchedSnoozes() throws {
        var snapshot = HubSnapshot.demo
        let json = #"{"alarms":[{"id":"preview"},{"id":" "},{"id":"gone","snoozedUntilMs":4000000}]}"#
        try HubJSON.decoder.decode(WireState.self, from: Data(json.utf8)).apply(to: &snapshot)
        #expect(snapshot.ringingAlarm(for: snapshot.profiles.first?.id) == nil)
        #expect(WireCommand(.stopHubAlarm(id: "")) == nil)
    }

    @Test func offersOnlyStopAfterTheNapOwnerDisappears() throws {
        var snapshot = HubSnapshot.demo
        let owner = try #require(snapshot.profiles.popLast()?.id)
        let nap = UUID().uuidString
        let json = #"{"alarms":[{"id":"\#(nap)","isNap":true,"profileId":"\#(owner)"}]}"#
        try HubJSON.decoder.decode(WireState.self, from: Data(json.utf8)).apply(to: &snapshot)
        let ring = try #require(snapshot.ringingAlarm(for: snapshot.profiles.first?.id))
        #expect(ring.isNap && ring.profileID == nil && ring.snoozeID == nil)
        #expect(WireCommand(ring.stopCommand)?.alarmId == nap)
    }

    @Test func followsTheBase() throws {
        func applied(_ json: String) throws -> HubSnapshot {
            var snapshot = HubSnapshot.demo
            try HubJSON.decoder.decode(WireState.self, from: Data(json.utf8)).apply(to: &snapshot)
            return snapshot
        }
        let moving = try applied(#"{"base":{"connected":true,"head":8.3,"feet":0,"targetHead":10,"targetFeet":0,"maxHead":45,"maxFeet":20}}"#)
        #expect(moving.base == BaseState(targetHead: 10, targetFeet: 0, head: 8.3, feet: 0))
        #expect(moving.base.isMoving)
        #expect(moving.baseLimits == BaseLimits(maxHead: 45, maxFeet: 20))
        // Before the hub hears from the Base, the app keeps what it has.
        let quiet = try applied(#"{"base":{"connected":null,"head":null,"feet":null,"maxHead":45,"maxFeet":20}}"#)
        #expect(quiet.base == HubSnapshot.demo.base)
        // A Base seen before shows offline while away; one never seen is not detected.
        let away = try applied(#"{"base":{"connected":false,"head":null,"feet":null},"accessories":{"baseMs":1796500000000,"speakerMs":null}}"#)
        #expect(away.baseIsOffline)
        let here = try applied(#"{"base":{"connected":true,"head":0,"feet":0},"accessories":{"baseMs":1796500000000,"speakerMs":null}}"#)
        #expect(here.accessories?.base.status == .connected)
        let none = try applied(#"{"base":{"connected":null,"head":null,"feet":null},"accessories":{"baseMs":null,"speakerMs":null}}"#)
        #expect(none.accessories?.base.status == .notDetected)
    }

    @Test func readsTheHubsPresets() throws {
        let json = #"{"presets":[{"id":"BED00000-0000-4000-8000-000000000001","name":"Flat","head":0.0,"feet":0.0,"symbol":"bed.double.fill"},{"id":"not-a-uuid","name":"Bad","head":1,"feet":1},{"id":"BED00000-0000-4000-8000-000000000002","name":"Sleep","head":8.0,"feet":4.0,"extra":1}]}"#
        let state = try HubJSON.decoder.decode(WireState.self, from: Data(json.utf8))
        let presets = try #require(state.presets).compactMap(\.value)
        #expect(presets.map(\.name) == ["Flat", "Sleep"])
        #expect(presets[1] == BasePreset(id: BasePreset.builtIn[1].id, name: "Sleep", head: 8, feet: 4))
        // An older hub sends no presets at all.
        #expect(try HubJSON.decoder.decode(WireState.self, from: Data(Self.controlState.utf8)).presets == nil)
    }

    @Test func showsTheHubsPresetsAndItsBaseSchedule() async throws {
        let credentials = HubCredentials(host: "127.0.0.1", port: 1, fingerprint: Self.fp, token: "", deviceID: "d", hubName: "h")
        let hub = NetworkHub(credentials: credentials, base: HubSnapshot(hubName: "h", hubVersion: ""))
        let base = #""base":{"connected":true,"head":0,"feet":0,"maxHead":45,"maxFeet":20},"timeZone":"UTC""#
        func shown(_ json: String) async throws -> HubSnapshot {
            await hub.receive(try HubJSON.decoder.decode(WireState.self, from: Data(json.utf8)))
            var stream = await hub.snapshots().makeAsyncIterator()
            return try #require(await stream.next())
        }
        // An older hub: the phone's presets (the built-ins), no schedule.
        let older = try await shown("{\(base)}")
        #expect(older.presets == BasePreset.builtIn)
        #expect(older.runsBaseSchedule == false)
        // A hub with a preset store: its presets, and it runs the schedule.
        let tv = #"{"id":"BED00000-0000-4000-8000-0000000000AA","name":"TV","head":30,"feet":10}"#
        let newer = try await shown("{\(base),\"presets\":[\(tv)]}")
        #expect(newer.presets.map(\.name) == ["TV"])
        #expect(newer.runsBaseSchedule == true)
    }

    @Test func speakerCommandsAndState() throws {
        func json(_ command: HubCommand) throws -> [String: AnyHashable]? {
            guard let wire = WireCommand(command) else { return nil }
            return try JSONSerialization.jsonObject(with: JSONEncoder().encode(wire)) as? [String: AnyHashable]
        }
        func applied(_ json: String) throws -> HubSnapshot {
            var snapshot = HubSnapshot.demo
            try HubJSON.decoder.decode(WireState.self, from: Data(json.utf8)).apply(to: &snapshot)
            return snapshot
        }
        #expect(try json(.setVolume(40)) == ["type": "setVolume", "volume": 40])
        #expect(try json(.playSound(id: "ocean", minutes: 30)) == ["type": "playSound", "id": "ocean", "minutes": 30])
        #expect(try json(.playSound(id: "ocean", minutes: nil)) == ["type": "playSound", "id": "ocean"])
        #expect(try json(.stopSound) == ["type": "stopSound"])

        let playing = try applied(#"{"speaker":{"connected":true,"volume":40,"playingId":"ocean","stopsAtMs":1796828259000,"soundscapes":[{"id":"ocean","name":"Ocean","symbol":"water.waves"}]}}"#)
        #expect(playing.speaker == SpeakerState(volume: 40, playingID: "ocean", stopsAt: Date(timeIntervalSince1970: 1_796_828_259)))
        #expect(playing.soundscapes == [Soundscape(id: "ocean", name: "Ocean", symbol: "water.waves")])

        let away = try applied(#"{"speaker":{"connected":false,"volume":30,"playingId":null,"stopsAtMs":null,"soundscapes":[{"id":"ocean","name":"Ocean","symbol":"water.waves"}]}}"#)
        #expect(away.soundscapes.isEmpty)
        // A speaker seen before keeps its sounds while away, shown offline.
        let offline = try applied(#"{"speaker":{"connected":false,"volume":30,"soundscapes":[{"id":"ocean","name":"Ocean","symbol":"water.waves"}]},"accessories":{"baseMs":null,"speakerMs":1796500000000}}"#)
        #expect(offline.soundscapes.count == 1)
        #expect(offline.speakerIsOffline)
        #expect(offline.accessories?.speaker.firstSeen == Date(timeIntervalSince1970: 1_796_500_000))
        #expect(offline.accessories?.base.status == .notDetected)

        let tones = try applied(#"{"speaker":{"connected":true,"volume":30,"soundscapes":[{"id":"chimes","name":"Chimes","symbol":"bell"},{"id":"ocean","name":"Ocean","symbol":"water.waves"}],"alarmTones":[{"id":"awaken","name":"Awaken","symbol":"sunrise"}]}}"#)
        #expect(tones.alarmTones == [Soundscape(id: "awaken", name: "Awaken", symbol: "sunrise")])
        #expect(tones.alarmSounds.map(\.id) == ["awaken", "chimes"])
        #expect(tones.soundName("awaken") == "Awaken")
        #expect(tones.soundName("ocean") == "Ocean")
        let custom = try applied(#"{"speaker":{"connected":true,"volume":30,"soundscapes":[{"id":"chimes","name":"Chimes","symbol":"bell"}],"alarmTones":[{"id":"awaken","name":"Awaken","symbol":"sunrise"},{"id":"custom-1a","name":"Birds","symbol":"music.note","custom":true}]}}"#)
        #expect(custom.alarmSounds.map(\.id) == ["awaken", "chimes"])
        #expect(custom.customTones == [Soundscape(id: "custom-1a", name: "Birds", symbol: "music.note", isCustom: true)])
        #expect(custom.soundName("custom-1a") == "Birds")

        // A hub from before alarm tones lists none.
        #expect(playing.alarmTones.isEmpty)
        #expect(away.alarmTones.isEmpty)
        #expect(away.speaker.playingID == nil)

        // Experimental Endel: nil from an older hub, which hides the setting.
        #expect(try json(.setEndel(true)) == ["type": "setEndel", "enabled": true])
        #expect(playing.speaker.endel == nil)
        let endel = try applied(#"{"speaker":{"connected":true,"volume":30,"endel":true,"soundscapes":[{"id":"endel-sleep","name":"Endel Sleep","symbol":"moon.stars"}]}}"#)
        #expect(endel.speaker.endel == true)
        #expect(endel.soundName("endel-sleep") == "Endel Sleep")
    }

    @Test func tapActionsGoOutAndComeBack() throws {
        func json(_ command: HubCommand) throws -> [String: AnyHashable]? {
            guard let wire = WireCommand(command) else { return nil }
            return try JSONSerialization.jsonObject(with: JSONEncoder().encode(wire)) as? [String: AnyHashable]
        }
        #expect(try json(.setTapAction(.left, .triple, .warmer(steps: 2))) == [
            "type": "setTapAction", "zone": "left", "gesture": "triple", "action": ["type": "warmer", "steps": 2] as [String: AnyHashable],
        ])
        #expect(try json(.setTapAction(.right, .quad, .snoozeAlarm(minutes: 45))) == [
            "type": "setTapAction", "zone": "right", "gesture": "quad", "action": ["type": "snoozeAlarm", "minutes": 30] as [String: AnyHashable],
        ])
        // No action clears it.
        #expect(try json(.setTapAction(.left, .double, nil)) == ["type": "setTapAction", "zone": "left", "gesture": "double"])

        func applied(_ json: String) throws -> HubSnapshot {
            var snapshot = HubSnapshot.demo
            snapshot.taps = nil
            try HubJSON.decoder.decode(WireState.self, from: Data(json.utf8)).apply(to: &snapshot)
            return snapshot
        }
        // An older hub serves none, which hides the setting.
        #expect(try applied("{}").taps == nil)
        let taps = try #require(try applied(#"""
            {"taps":{"left":{"double":{"type":"stopAlarm"},"triple":{"type":"cooler","steps":3},"quad":{"type":"lights"}},
                     "right":{"double":null,"triple":null,"quad":{"type":"snoozeAlarm","minutes":5}}}}
            """#).taps)
        #expect(taps.left == SideTaps(double: .stopAlarm, triple: .cooler(steps: 3), quad: nil))
        #expect(taps.right == SideTaps(double: nil, triple: nil, quad: .snoozeAlarm(minutes: 5)))

        // A profile carries its own; one from an older hub has none.
        var profile = Profile(name: "Alex", zone: .left)
        profile.taps = SideTaps(quad: .warmer(steps: 2))
        let sent = try JSONSerialization.jsonObject(with: HubJSON.encoder.encode(profile)) as? [String: Any]
        #expect((sent?["taps"] as? [String: Any])?["quad"] as? [String: AnyHashable] == ["type": "warmer", "steps": 2])
        profile.taps = nil
        let old = try HubJSON.decoder.decode(Profile.self, from: HubJSON.encoder.encode(profile))
        #expect(old.taps == nil)
    }

    @Test func dailyPrimeGoesToTheHubAndComesBack() throws {
        let wire = try #require(WireCommand(.setDailyPrime(enabled: true, time: TimeOfDay(hour: 14))))
        let sent = try JSONSerialization.jsonObject(with: JSONEncoder().encode(wire)) as? [String: AnyHashable]
        #expect(sent == ["type": "setDailyPrime", "enabled": true, "time": ["minutes": 840] as [String: AnyHashable]])

        func applied(_ json: String) throws -> HubSnapshot {
            var snapshot = HubSnapshot.demo
            snapshot.dailyPrime = nil
            try HubJSON.decoder.decode(WireState.self, from: Data(json.utf8)).apply(to: &snapshot)
            return snapshot
        }
        // An older hub serves none, which hides the setting.
        #expect(try applied("{}").dailyPrime == nil)
        // The hub's default, before the first day.
        #expect(try applied(#"{"dailyPrime":{"enabled":false,"time":{"minutes":840},"last":null}}"#).dailyPrime == DailyPrime())
        // docs/API.md's example.
        let skipped = try applied(#"""
            {"dailyPrime":{"enabled":true,"time":{"minutes":840},
             "last":{"atMs":1796853600000,"date":"2026-12-09","outcome":"skipped","reason":"the left side is on"}}}
            """#).dailyPrime
        #expect(skipped == DailyPrime(
            enabled: true,
            time: TimeOfDay(hour: 14),
            last: .init(at: Date(timeIntervalSince1970: 1_796_853_600), outcome: .skipped, reason: "the left side is on")
        ))
        let ran = try applied(#"{"dailyPrime":{"enabled":true,"time":{"minutes":90},"last":{"atMs":1796853600000,"date":"2026-12-09","outcome":"ran"}}}"#).dailyPrime
        #expect(ran?.time == TimeOfDay(hour: 1, minute: 30))
        #expect(ran?.last?.outcome == .ran)
        #expect(ran?.last?.reason == nil)
        // An outcome this app doesn't know keeps the setting and drops the result.
        let unknown = try applied(#"{"dailyPrime":{"enabled":true,"time":{"minutes":840},"last":{"atMs":1,"date":"x","outcome":"postponed"}}}"#).dailyPrime
        #expect(unknown == DailyPrime(enabled: true))
    }

    @Test func claimUsesTheConfirmedRevisions() throws {
        var draft = Profile(name: "Sam", zone: .both)
        var owner = Profile(name: "Alex", zone: .left)
        #expect(try HubCommand.claim(draft, pausing: []) == .saveProfile(draft))
        #expect(throws: HubError.self) { try HubCommand.claim(draft, pausing: [owner], isNew: true) }
        owner.revision = "confirmed"
        #expect(throws: HubError.self) { try HubCommand.claim(draft, pausing: [owner]) }
        draft.revision = "original"
        let command = try HubCommand.claim(draft, pausing: [owner])
        let wire = try #require(WireCommand(command))
        let data = try HubJSON.encoder.encode(wire)
        let body = try #require(JSONSerialization.jsonObject(with: data) as? [String: Any])
        #expect(body["type"] as? String == "claimProfile")
        #expect((body["profile"] as? [String: Any])?["revision"] as? String == "original")
        #expect(body["conflicts"] as? [[String: String]] == [["id": owner.id.uuidString, "revision": "confirmed"]])
    }

    @Test func profilesComeBackFromTheHub() throws {
        var profile = try #require(HubSnapshot.demo.profiles.first)
        profile.revision = "original"
        profile.napEndsAt = Date(timeIntervalSince1970: 1_796_786_728.488)
        let sent = try HubJSON.encoder.encode(try #require(WireCommand(.saveProfile(profile))))
        let object = try #require(try JSONSerialization.jsonObject(with: sent) as? [String: Any])
        #expect((object["profile"] as? [String: Any])?["napEndsAt"] as? Double == 1_796_786_728_488)

        // The hub echoes the profile in `profiles`, plus one it cannot be read.
        let state: [String: Any] = [
            "profiles": [object["profile"] as Any, ["id": "x"]],
            "coolFastUntilMs": [1_796_786_728_000.0, NSNull()],
            "timeZone": "America/Los_Angeles",
        ]
        let data = try JSONSerialization.data(withJSONObject: state)
        let wire = try HubJSON.decoder.decode(WireState.self, from: data)
        var snapshot = HubSnapshot.demo
        snapshot.profiles = []
        wire.apply(to: &snapshot)
        #expect(snapshot.profiles == [profile])
        #expect(snapshot.left.coolFastUntil == Date(timeIntervalSince1970: 1_796_786_728))
        #expect(snapshot.right.coolFastUntil == nil)
        #expect(wire.timeZone == "America/Los_Angeles")
    }

    @Test func parsesTheEventStream() {
        let stream = ": keepalive\n\nevent: state\ndata: {\"a\":1}\n\r\nevent: state\r\ndata:{\"b\":2}\ndata: x\n\ndata: plain\n\n"
        var parser = ServerSentEventParser()
        let events = Array(stream.utf8).compactMap { parser.feed($0) }
        #expect(events == [
            ServerSentEvent(name: "state", data: #"{"a":1}"#),
            ServerSentEvent(name: "state", data: "{\"b\":2}\nx"),
            ServerSentEvent(name: "message", data: "plain"),
        ])
    }

    @Test func hashesTheCertificate() {
        #expect(PinnedTrust.fingerprint(der: Data("abc".utf8)) == "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
    }

    @Test func mapsHubErrors() {
        #expect(throws: Never.self) { try NetworkHub.check(status: 200, data: Data()) }
        #expect(throws: HubError.unauthorized) { try NetworkHub.check(status: 401, data: Data()) }
        #expect(throws: HubError.rejected("shadow mode")) {
            try NetworkHub.check(status: 409, data: Data(#"{"error":"shadow mode"}"#.utf8))
        }
        #expect(throws: HubError.rejected("The hub answered 502.")) { try NetworkHub.check(status: 502, data: Data()) }
    }

    /// Pairs with a real hub, reads one state, then unpairs.
    /// Run with `BEDUSSI_PAIR_URL='bedussi://pair?...' swift test --filter live`.
    @Test(.enabled(if: ProcessInfo.processInfo.environment["BEDUSSI_PAIR_URL"] != nil))
    func liveHub() async throws {
        let link = try #require(PairingLink(string: ProcessInfo.processInfo.environment["BEDUSSI_PAIR_URL"] ?? ""))
        let credentials = try await NetworkHub.pair(link, deviceName: "BedussiKit test")
        let hub = NetworkHub(credentials: credentials, base: .demo)
        let watcher = Task {
            for await connection in await hub.connections() { print("connection:", connection) }
        }
        defer { watcher.cancel() }
        let first = Task {
            var snapshots = await hub.snapshots().makeAsyncIterator()
            return await snapshots.next()
        }
        let timeout = Task {
            try await Task.sleep(for: .seconds(20))
            first.cancel()
        }
        defer { timeout.cancel() }
        let snapshot = try #require(await first.value, "no state within 20 s")
        print("live:", snapshot.hubName, snapshot.hubVersion, snapshot.left, snapshot.right, snapshot.limits, "priming", snapshot.isPriming)
        #expect(snapshot.hubName == link.hubName || !snapshot.hubName.isEmpty)
        // Profiles are stored in either mode and come back whole.
        var profile = try #require(HubSnapshot.demo.profiles.first)
        profile.id = UUID()
        profile.name = "BedussiKit test"
        profile.isPaused = true
        try await hub.send(.saveProfile(profile))
        var stored: Profile?
        for _ in 0..<50 where stored == nil {
            try await Task.sleep(for: .milliseconds(100))
            stored = await hub.currentSnapshot.profiles.first { $0.id == profile.id }
        }
        let saved = try #require(stored, "the saved profile did not come back")
        print("live profile:", saved.name, saved.zone, saved.isPaused, saved.night.bedtime.minutes)
        profile.revision = saved.revision
        profile.isPaused = saved.isPaused
        #expect(saved == profile)
        try await hub.send(.deleteProfile(id: profile.id))

        let wrong = HubCredentials(host: link.host, port: link.port, fingerprint: Self.fp, token: credentials.token, deviceID: "x", hubName: "h")
        await #expect(throws: HubError.untrusted) { try await NetworkHub(credentials: wrong, base: .demo).send(.prime) }
        try await hub.unpair()
        await #expect(throws: HubError.unauthorized) { try await hub.send(.setLevel(.left, level: 0)) }
    }
}
