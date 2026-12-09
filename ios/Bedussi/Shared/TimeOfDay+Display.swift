import BedussiKit
import Foundation

extension TimeOfDay {
    /// The time on today's date, for `DatePicker` bindings.
    var asDate: Date {
        get { date(on: .now) }
        set { self = TimeOfDay(date: newValue) }
    }

    var formatted: String {
        asDate.formatted(date: .omitted, time: .shortened)
    }
}
