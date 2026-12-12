/// The screens that push on top of the tabs.
enum Route: Hashable {
    case temperature
    /// Bedtime routines and the usual bedtime.
    case bedtime
    case alarms
    case elevation
    case audio
    /// One measurement over these nights and naps: one, or a whole day's.
    case metric(Metric, nightIDs: [String])
    /// One night or nap from a day with more than one.
    case sleepSession(nightID: String)
    case labels
    /// Sessions deleted by hand, to bring back.
    case deletedSessions
    case sessionSettings
    case settingsStatus
    case settingsData
    case settingsApp
    case settingsLabs
    case hub
    case hubLogs
    case hubDevices
}
