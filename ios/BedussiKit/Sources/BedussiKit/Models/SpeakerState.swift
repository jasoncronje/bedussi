import Foundation

public struct SpeakerState: Codable, Equatable, Sendable {
    /// 0 to 100.
    public var volume: Int
    public var playingID: String?
    /// When the sleep timer stops playback. Nil plays until stopped.
    public var stopsAt: Date?

    public init(volume: Int = 30, playingID: String? = nil, stopsAt: Date? = nil) {
        self.volume = volume
        self.playingID = playingID
        self.stopsAt = stopsAt
    }
}
