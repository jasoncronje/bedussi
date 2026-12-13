import BedussiKit
import SwiftUI

/// Takes over the phone while this profile's alarm rings on the bed.
struct AlarmRingingView: View {
    let active: RingingAlarm
    let snapshot: HubSnapshot

    @Environment(BedStore.self) private var store
    /// Stop or Snooze went to the hub; the screen goes once its state says so.
    @State private var isSending = false

    private var profile: Profile? { snapshot.profile(active.profileID) }
    private var alarm: Alarm? { profile?.alarms.first { $0.id == active.snoozeID } }

    var body: some View {
        TimelineView(.periodic(from: .now, by: 1)) { context in
            VStack(spacing: 0) {
                Caps(heading)
                    .padding(.top, 48)
                Spacer()
                Text(context.date, format: .dateTime.hour().minute())
                    .font(.numeral(128, weight: .light))
                    .minimumScaleFactor(0.5)
                    .lineLimit(1)
                    .foregroundStyle(Theme.ink)
                Text(whoAndWhere)
                    .font(.body)
                    .foregroundStyle(Theme.dim)
                    .padding(.top, 4)
                if let what = whatRings {
                    Text(what)
                        .font(.subheadline)
                        .foregroundStyle(Theme.dim)
                        .padding(.top, 2)
                }
                Spacer()
                if let until = active.ringsUntil {
                    countdown(until: until, now: context.date)
                        .padding(.bottom, 28)
                }
                buttons
            }
        }
        .padding(.horizontal, 20)
        .padding(.bottom, 24)
        .frame(maxWidth: 560)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background {
            LinearGradient(colors: [Theme.warm.opacity(0), Theme.warm.opacity(0.28)], startPoint: UnitPoint(x: 0.5, y: 0.35), endPoint: .bottom)
                .background(Theme.background)
                .ignoresSafeArea()
        }
        .sensoryFeedback(.warning, trigger: active.startedAt)
        .onChange(of: active.id) { isSending = false }
        .onChange(of: active.startedAt) { isSending = false }
        .onChange(of: store.errorMessage) { if store.errorMessage != nil { isSending = false } }
    }

    private var heading: String {
        if active.isNap { return "Nap over" }
        guard let alarm else { return "Alarm" }
        return "Alarm · \(alarm.time.text)"
    }

    private var whoAndWhere: String {
        guard let profile else {
            return active.zone.map { "Ringing on " + $0.phrase } ?? "Ringing on the bed"
        }
        return "\(profile.name) · ringing on \((active.zone ?? profile.zone).phrase)"
    }

    /// "Vibration and Chimes", from the alarm's settings and the hub's sound names.
    private var whatRings: String? {
        guard let alarm else { return nil }
        let sound = alarm.soundID.map { id in snapshot.soundName(id) ?? id.capitalized }
        switch (alarm.vibrates, sound) {
        case (true, let sound?): return "Vibration and \(sound)"
        case (true, nil): return "Vibration"
        case (false, let sound?): return sound
        case (false, nil): return nil
        }
    }

    /// A still bar that empties as the ring runs out, and when it stops by itself.
    private func countdown(until: Date, now: Date) -> some View {
        let total = max(1, until.timeIntervalSince(active.startedAt))
        let left = max(0, until.timeIntervalSince(now))
        return VStack(spacing: 8) {
            GeometryReader { proxy in
                Capsule()
                    .fill(Theme.line)
                    .overlay(alignment: .leading) {
                        Capsule()
                            .fill(Theme.warm)
                            .frame(width: proxy.size.width * min(1, left / total))
                    }
            }
            .frame(height: 3)
            Text("Stops by itself at \(until.formatted(.dateTime.hour().minute()))")
                .font(.footnote)
                .foregroundStyle(Theme.dim)
                .frame(maxWidth: .infinity, alignment: .leading)
        }
        .accessibilityElement(children: .combine)
    }

    private var buttons: some View {
        VStack(spacing: 12) {
            if let id = active.snoozeID {
                Button {
                    isSending = true
                    store.send(.snoozeAlarm(id: id))
                } label: {
                    VStack(spacing: 2) {
                        Text("Snooze")
                            .font(.headline)
                        Text("Rings again in \(HubCommand.snoozeMinutes) min")
                            .font(.footnote)
                            .foregroundStyle(Theme.dim)
                    }
                    .foregroundStyle(Theme.ink)
                    .frame(maxWidth: .infinity, minHeight: 72)
                    .contentShape(.rect)
                }
                .buttonStyle(.plain)
                .glassEffect(.regular.interactive(), in: .rect(cornerRadius: 12))
            }
            Button {
                isSending = true
                store.send(active.stopCommand)
            } label: {
                Text("Stop")
                    .font(.headline)
                    .foregroundStyle(Theme.background)
                    .frame(maxWidth: .infinity, minHeight: 60)
                    .background(Theme.ink, in: .rect(cornerRadius: 12))
                    .contentShape(.rect)
            }
            .buttonStyle(.plain)
        }
        .disabled(isSending)
        .opacity(isSending ? 0.5 : 1)
    }
}
