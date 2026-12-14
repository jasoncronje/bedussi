/// The system stores pending alerts across app launches.
@MainActor
public protocol PhoneAlarmCenter: AnyObject {
    func pendingIDs() async -> [String]
    func remove(_ ids: [String])
    func add(_ alarm: PhoneAlarm, id: String) async throws
}

/// Serialize changes to the notification center. If the hub changes while
/// an add is in flight, finish by reconciling against the newest snapshot.
@MainActor
public final class PhoneAlarmSync {
    private var wanted: [String: PhoneAlarm] = [:]
    private var installed: [String: PhoneAlarm]?
    private(set) var worker: Task<Void, Never>?

    public init() {}

    public func update(_ plan: [String: PhoneAlarm], center: any PhoneAlarmCenter) {
        wanted = plan
        guard worker == nil, installed != plan else { return }
        worker = Task {
            defer { worker = nil }
            repeat {
                let pending = Set(await center.pendingIDs())
                let current = wanted
                let other = pending.filter { !$0.hasPrefix(PhoneAlarm.prefix) }.count
                let requests = PhoneAlarm.ordered(current).prefix(max(0, PhoneAlarm.limit - other))
                let selected = Set(requests.map(\.key))
                let stale = pending.filter { id in
                    id.hasPrefix(PhoneAlarm.prefix) && (!selected.contains(id) || installed?[id] != current[id])
                }
                if !stale.isEmpty { center.remove(Array(stale)) }
                var successful = true
                for (id, alarm) in requests {
                    if current != wanted { break }
                    if pending.contains(id), installed?[id] == alarm { continue }
                    do {
                        try await center.add(alarm, id: id)
                    } catch {
                        successful = false
                    }
                }
                // A failed or interrupted pass must retry even if the next
                // snapshot asks for the same set, including an empty set.
                installed = successful && current == wanted ? current : nil
                if current == wanted { break }
            } while true
        }
    }
}
