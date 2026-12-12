/// The screens that push on top of the tabs.
enum Route: Hashable {
    case temperature
    case alarms
    case elevation
    case audio
    case metric(Metric, nightID: String)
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
