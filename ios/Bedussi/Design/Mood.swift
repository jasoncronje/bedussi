import BedussiKit
import SwiftUI

/// What the ground's sky is coloured by: how cool or warm the bed is set,
/// or the night's own violet on the sleep screens.
struct Mood: Equatable {
    /// -1 (coldest) to 1 (warmest); 0 is neutral.
    var warmth = 0.0
    /// 0 to 1: how much of the night's violet replaces the temperature.
    var night = 0.0
    /// 0 to 1: how much sky shows; 0 is the plain background.
    var strength = 1.0

    static let neutral = Mood()
    /// No sky at all: the bed is off.
    static let off = Mood(strength: 0)
    static let cool = Mood(warmth: -0.6)
    static let warm = Mood(warmth: 0.32)
    static let night = Mood(night: 1)

    /// The sky for a temperature level: any set level reads as cool or
    /// warm at once, and deepens toward the limit.
    static func temperature(_ level: Int, limits: TemperatureLimits = TemperatureLimits()) -> Mood {
        guard level != 0 else { return .neutral }
        let limit = Double(level > 0 ? limits.maxLevel : -limits.minLevel)
        let share = limit > 0 ? min(abs(Double(level)) / limit, 1) : 1
        let warmth = 0.4 + 0.6 * share
        return Mood(warmth: level > 0 ? warmth : -warmth)
    }
}
