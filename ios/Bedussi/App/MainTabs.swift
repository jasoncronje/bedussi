import BedussiKit
import SwiftUI

struct MainTabs: View {
    let snapshot: HubSnapshot

    private var ringing: ActiveAlarm? {
        snapshot.activeAlarms.first(where: \.isRinging)
    }

    var body: some View {
        TabView {
            Tab("Bed", systemImage: "bed.double.fill") {
                BedView(snapshot: snapshot)
            }
            Tab("Routine", systemImage: "alarm.fill") {
                RoutineView(snapshot: snapshot)
            }
            Tab("Base", systemImage: "angle") {
                BaseView(snapshot: snapshot)
            }
            Tab("Sound", systemImage: "speaker.wave.2.fill") {
                SoundView(snapshot: snapshot)
            }
            Tab("Sleep", systemImage: "chart.xyaxis.line") {
                SleepView(snapshot: snapshot)
            }
        }
        .overlay {
            if let ringing {
                AlarmRingingView(active: ringing, snapshot: snapshot)
                    .transition(.opacity)
            }
        }
        .animation(.default, value: ringing?.id)
    }
}
