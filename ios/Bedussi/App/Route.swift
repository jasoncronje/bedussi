/// The screens that push on top of the tabs.
enum Route: Hashable {
    case temperature
    case alarms
    case elevation
    case audio
    case settings
    case metric(Metric, nightID: String)
    case labels
    case taps
    case hub
    case hubLogs
    case hubDevices
}
