import BedussiKit
import SwiftUI

/// A profile is a name and where it sleeps. Nil makes a new one.
struct ProfileEditor: View {
    let snapshot: HubSnapshot

    @State private var profile: Profile
    @State private var isConfirmingDelete = false
    private let isNew: Bool
    @AppStorage(SettingsKey.profileID) private var profileID = ""
    @AppStorage(SettingsKey.ringProfileID) private var ringProfileID = ""
    @Environment(BedStore.self) private var store
    @Environment(\.dismiss) private var dismiss

    init(snapshot: HubSnapshot, profile: Profile?) {
        self.snapshot = snapshot
        isNew = profile == nil
        _profile = State(initialValue: profile ?? Profile(name: "", zone: .left))
    }

    private var takenBy: Profile? {
        snapshot.profiles.first { other in
            other.id != profile.id && !other.isPaused && !Set(other.zone.sides).isDisjoint(with: profile.zone.sides)
        }
    }

    var body: some View {
        NavigationStack {
            Screen {
                Panel {
                Row(title: "Name", showsLine: false) {
                    TextField("Name", text: $profile.name)
                        .multilineTextAlignment(.trailing)
                        .foregroundStyle(Theme.ink)
                        .submitLabel(.done)
                }
                }

                SectionLabel("Sleeps on")
                Panel {
                Segments(options: Zone.allCases.map { ($0, $0.name) }, selection: profile.zone) { profile.zone = $0 }
                    .padding(.vertical, 4)
                }
                if let takenBy {
                    Text("\(takenBy.name) pauses while you have \(profile.zone == .both ? "both sides" : "this side").")
                        .font(.subheadline)
                        .foregroundStyle(Theme.dim)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(.top, 12)
                        .padding(.horizontal, 20)
                }

                Panel {
                Toggle(isOn: Binding(get: { ringProfileID == profile.id.uuidString }, set: { ringProfileID = $0 ? profile.id.uuidString : "" })) {
                    Row(title: "Alarms ring on this phone", showsLine: false)
                }
                .tint(Theme.cool)

                if !isNew, snapshot.profiles.count > 1 {
                    Button(role: .destructive) {
                        isConfirmingDelete = true
                    } label: {
                        Text("Delete profile")
                            .frame(maxWidth: .infinity, minHeight: 56, alignment: .leading)
                            .contentShape(.rect)
                            .overlay(alignment: .top) { Hairline() }
                    }
                    .confirmationDialog("Delete \(profile.name)?", isPresented: $isConfirmingDelete, titleVisibility: .visible) {
                        Button("Delete", role: .destructive) {
                            store.send(.deleteProfile(id: profile.id))
                            if profileID == profile.id.uuidString { profileID = "" }
                            dismiss()
                        }
                    } message: {
                        Text("Its alarms and temperatures go with it.")
                    }
                }
                }
                .padding(.top, 24)
            }
            .navigationTitle(isNew ? "New profile" : "Profile")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel", role: .cancel) {
                        dismiss()
                    }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Done") {
                        store.send(.saveProfile(profile))
                        if isNew { profileID = profile.id.uuidString }
                        dismiss()
                    }
                    .disabled(profile.name.trimmingCharacters(in: .whitespaces).isEmpty)
                }
            }
        }
    }
}
