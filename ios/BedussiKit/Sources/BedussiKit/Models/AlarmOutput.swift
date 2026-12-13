import Foundation

extension Alarm {
    public func bedOutputWarning(in snapshot: HubSnapshot, for profile: Profile, isDemo: Bool) -> String? {
        guard isEnabled, !vibrates, thermalWakeMinutes <= 0 else { return nil }

        let hasSound = soundID?.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty == false
        let volume = soundVolume ?? snapshot.speaker.volume
        let speakerAvailable = snapshot.accessories.map { $0.speaker.status == .connected } ?? true
        if hasSound && volume > 0 && speakerAvailable { return nil }

        let reason = hasSound && volume > 0
            ? "Speaker unavailable. No vibration or warmup."
            : "The bed will not vibrate, play sound or warm up."
        guard !isDemo, snapshot.isControlling == true, profile.isRunning else { return reason }
        return reason + " A phone alert is possible only if enabled for this profile."
    }
}
