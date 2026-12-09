import BedussiKit
import SwiftUI

/// Chooses whose schedule, alarms, presets or nights are shown. Hidden when only one profile is in use.
struct ProfilePicker: View {
    let snapshot: HubSnapshot
    @Binding var selection: Side

    var body: some View {
        if snapshot.profileSides.count > 1 {
            Picker("Profile", selection: $selection) {
                ForEach(snapshot.profileSides) { side in
                    Text(snapshot[profile: side].name).tag(side)
                }
            }
            .pickerStyle(.segmented)
        }
    }
}
