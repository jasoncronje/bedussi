import BedussiKit
import SwiftUI

/// A temperature row that steps in whole display degrees but stores a level.
struct LevelStepper: View {
    let title: LocalizedStringKey
    @Binding var level: Int
    let limits: TemperatureLimits

    @AppStorage(SettingsKey.temperatureUnit) private var unit = TemperatureUnit.localeDefault

    var body: some View {
        Stepper {
            LabeledContent(title) {
                Text(unit.formatted(level: level))
                    .foregroundStyle(Color.level(level))
                    .monospacedDigit()
            }
        } onIncrement: {
            level = unit.stepped(level: level, by: 1, limits: limits)
        } onDecrement: {
            level = unit.stepped(level: level, by: -1, limits: limits)
        }
        .accessibilityValue(unit.formatted(level: level))
    }
}
