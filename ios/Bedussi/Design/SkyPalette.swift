import SwiftUI

/// The sky's four colours for a mood, in dark and in light. Kept close to
/// the screen's own background so type and glass read on top of it.
enum SkyPalette {
    private static let dark = (
        neutral: [0x0B0B0E, 0x1B1C21, 0x2C2D34, 0x101114],
        cool: [0x060A1E, 0x122A7C, 0x2F62D6, 0x0A1232],
        warm: [0x180B04, 0x7A3110, 0xCB631F, 0x230E06],
        night: [0x0A0816, 0x271E66, 0x5044B4, 0x120E2C]
    )
    private static let light = (
        neutral: [0xF7F7F8, 0xE8E8EC, 0xD9DAE0, 0xFFFFFF],
        cool: [0xEEF3FF, 0xB4CBFA, 0x7AA0F0, 0xFFFFFF],
        warm: [0xFFF3E8, 0xFACFA6, 0xF09E66, 0xFFFFFF],
        night: [0xF1EFFF, 0xC8C2F5, 0x9A90E6, 0xFFFFFF]
    )

    /// Four sRGB colours, each red, green, blue from 0 to 1.
    static func colors(warmth: Double, night: Double, strength: Double, isDark: Bool) -> [SIMD3<Float>] {
        let set = isDark ? dark : light
        let side = warmth < 0 ? set.cool : set.warm
        let amount = Float(min(abs(warmth), 1))
        let night = Float(min(max(night, 0), 1))
        let strength = Float(min(max(strength, 0), 1))
        // The screen's own background, which the sky fades to.
        let plain = SIMD3<Float>(repeating: isDark ? 0 : 1)
        return (0..<4).map { index in
            let temperature = mix(rgb(set.neutral[index]), rgb(side[index]), amount)
            return mix(plain, mix(temperature, rgb(set.night[index]), night), strength)
        }
    }

    private static func rgb(_ hex: Int) -> SIMD3<Float> {
        SIMD3(Float((hex >> 16) & 0xFF), Float((hex >> 8) & 0xFF), Float(hex & 0xFF)) / 255
    }

    private static func mix(_ a: SIMD3<Float>, _ b: SIMD3<Float>, _ t: Float) -> SIMD3<Float> {
        a + (b - a) * t
    }
}
