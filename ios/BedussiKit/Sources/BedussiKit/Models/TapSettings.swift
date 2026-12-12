import Foundation

/// A tap gesture on one side of the bed (`docs/API.md`, Tap gestures).
public enum BedGesture: String, Codable, CaseIterable, Sendable, Identifiable {
    case double
    case triple
    case quad

    public var id: Self { self }
}

/// What a tap gesture does. JSON `{"type": ..., ...}`, as the hub has it.
public enum TapAction: Hashable, Sendable {
    /// Set point up by `steps` × 10 levels (1–10).
    case warmer(steps: Int)
    /// Set point down by `steps` × 10 levels (1–10).
    case cooler(steps: Int)
    /// Stops the alarm ringing on this side.
    case stopAlarm
    /// Stops it and rings it again after `minutes` (1–30).
    case snoozeAlarm(minutes: Int)

    /// Levels per step: one point on the −10…+10 scale.
    public static let levelsPerStep = 10
    public static let steps = 1...10
    public static let snoozeMinutes = 1...30

    /// The same action within the hub's ranges.
    public var checked: TapAction {
        switch self {
        case .warmer(let steps): .warmer(steps: min(max(steps, 1), 10))
        case .cooler(let steps): .cooler(steps: min(max(steps, 1), 10))
        case .snoozeAlarm(let minutes): .snoozeAlarm(minutes: min(max(minutes, 1), 30))
        case .stopAlarm: .stopAlarm
        }
    }
}

extension TapAction: Codable {
    private enum Keys: String, CodingKey {
        case type, steps, minutes
    }

    public init(from decoder: any Decoder) throws {
        let c = try decoder.container(keyedBy: Keys.self)
        switch try c.decode(String.self, forKey: .type) {
        case "warmer": self = .warmer(steps: try c.decodeIfPresent(Int.self, forKey: .steps) ?? 1)
        case "cooler": self = .cooler(steps: try c.decodeIfPresent(Int.self, forKey: .steps) ?? 1)
        case "stopAlarm": self = .stopAlarm
        case "snoozeAlarm": self = .snoozeAlarm(minutes: try c.decodeIfPresent(Int.self, forKey: .minutes) ?? 9)
        case let other:
            throw DecodingError.dataCorruptedError(forKey: .type, in: c, debugDescription: "unknown tap action \(other)")
        }
    }

    public func encode(to encoder: any Encoder) throws {
        var c = encoder.container(keyedBy: Keys.self)
        switch self {
        case .warmer(let steps):
            try c.encode("warmer", forKey: .type)
            try c.encode(steps, forKey: .steps)
        case .cooler(let steps):
            try c.encode("cooler", forKey: .type)
            try c.encode(steps, forKey: .steps)
        case .stopAlarm:
            try c.encode("stopAlarm", forKey: .type)
        case .snoozeAlarm(let minutes):
            try c.encode("snoozeAlarm", forKey: .type)
            try c.encode(minutes, forKey: .minutes)
        }
    }
}

/// One side's gestures. Nil is no action.
public struct SideTaps: Codable, Equatable, Sendable {
    public var double: TapAction?
    public var triple: TapAction?
    public var quad: TapAction?

    /// The hub's defaults: a double tap cools one step, a triple tap warms
    /// one. Whatever is set, the hub stops a ringing alarm on a double tap.
    public init(double: TapAction? = .cooler(steps: 1), triple: TapAction? = .warmer(steps: 1), quad: TapAction? = nil) {
        self.double = double
        self.triple = triple
        self.quad = quad
    }

    /// An action this app can't read decodes as none rather than losing the rest.
    public init(from decoder: any Decoder) throws {
        let c = try decoder.container(keyedBy: BedGesture.self)
        func action(_ g: BedGesture) -> TapAction? { (try? c.decodeIfPresent(TapAction.self, forKey: g)) ?? nil }
        self.init(double: action(.double), triple: action(.triple), quad: action(.quad))
    }

    public func encode(to encoder: any Encoder) throws {
        var c = encoder.container(keyedBy: BedGesture.self)
        try c.encode(double, forKey: .double)
        try c.encode(triple, forKey: .triple)
        try c.encode(quad, forKey: .quad)
    }

    /// Every action within the hub's ranges.
    public var checked: SideTaps {
        SideTaps(double: double?.checked, triple: triple?.checked, quad: quad?.checked)
    }

    public subscript(gesture: BedGesture) -> TapAction? {
        get {
            switch gesture {
            case .double: double
            case .triple: triple
            case .quad: quad
            }
        }
        set {
            switch gesture {
            case .double: double = newValue
            case .triple: triple = newValue
            case .quad: quad = newValue
            }
        }
    }
}

extension BedGesture: CodingKey {}

/// Tap actions per side, as the hub stores them.
public struct TapSettings: Codable, Equatable, Sendable {
    public var left: SideTaps
    public var right: SideTaps

    public init(left: SideTaps = SideTaps(), right: SideTaps = SideTaps()) {
        self.left = left
        self.right = right
    }

    public subscript(side: Side) -> SideTaps {
        get { side == .left ? left : right }
        set {
            if side == .left { left = newValue } else { right = newValue }
        }
    }
}
