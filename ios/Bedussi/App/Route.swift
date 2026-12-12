/// The screens that push on top of the tabs.
enum Route: Hashable {
    case temperature
    case alarms
    case elevation
    case audio
    case metric(Metric, nightID: String)
    case labels
    /// The profile's nights and naps, to fix by hand.
    case sessions
    case session(Int64)
    case sessionSettings
    case settingsStatus
    case settingsData
    case settingsApp
    case settingsLabs
    case hub
    case hubLogs
    case hubDevices
}
