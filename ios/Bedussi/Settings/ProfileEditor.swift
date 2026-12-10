import BedussiKit
import SwiftUI

/// A profile is a name and where it sleeps. Nil makes a new one.
struct ProfileEditor: View {
    let snapshot: HubSnapshot

    @State private var profile: Profile
    @State private var isConfirmingDelete = false
    /// The user chose to pause these when saving, to make room.
    @State private var pausing: [Profile] = []
    @State private var isSaving = false
    @State private var saveError: String?
    /// Tap gestures changed here, sent when the profile saves. The rest
    /// show as the hub has them for the profile's side.
    @State private var tapEdits: [BedGesture: TapAction?] = [:]
    @AppStorage(SettingsKey.temperatureUnit) private var unit = TemperatureUnit.scale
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

    /// Active profiles this one would share a side with, while it is on.
    private var blockers: [Profile] {
        profile.isPaused ? [] : snapshot.blockers(for: profile)
    }

    /// A side clash the user hasn't settled yet: Done waits for a choice.
    /// A clash the hub already holds doesn't block other edits (the hub
    /// allows them too), but the card still offers the pause.
    private var isUnsettled: Bool {
        let original = snapshot.profile(profile.id)
        let isUnchanged = original?.zone == profile.zone && original?.isPaused == profile.isPaused
        return !isUnchanged && !blockers.isEmpty && Set(blockers.map(\.id)) != Set(pausing.map(\.id))
    }

    private var hasChosenToPause: Bool {
        !blockers.isEmpty && Set(blockers.map(\.id)) == Set(pausing.map(\.id))
    }

    private var displayName: String {
        let name = profile.name.trimmingCharacters(in: .whitespaces)
        return name.isEmpty ? "this profile" : name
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
                claim

                taps

                Panel {
                Toggle(isOn: Binding(get: { profile.isPaused }, set: { profile.isPaused = $0 })) {
                    Row(title: "Paused", subtitle: "The bed does nothing for \(displayName)", showsLine: false)
                }
                .tint(Theme.cool)
                Toggle(isOn: Binding(get: { ringProfileID == profile.id.uuidString }, set: { ringProfileID = $0 ? profile.id.uuidString : "" })) {
                    Row(title: "Alarms ring on this phone")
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
            .animation(.smooth(duration: 0.3), value: blockers.map(\.id))
            .animation(.smooth(duration: 0.3), value: hasChosenToPause)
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
                        save()
                    }
                    .disabled(profile.name.trimmingCharacters(in: .whitespaces).isEmpty || isUnsettled || isSaving)
                }
            }
        }
    }

    /// What tapping the bed does on this profile's side. Taps belong to
    /// the side on the hub, so a paused profile there shares them; a
    /// profile on both sides sets both.
    @ViewBuilder
    private var taps: some View {
        if let hubTaps = snapshot.taps {
            SectionLabel("Tap gestures")
            Panel {
                ForEach(BedGesture.allCases) { gesture in
                    TapRow(
                        gesture: gesture,
                        action: Binding(
                            get: { tapEdits[gesture] ?? hubTaps[profile.zone.profileSide][gesture] },
                            set: { tapEdits[gesture] = .some($0) }
                        ),
                        unit: unit,
                        showsLine: gesture != .double
                    )
                }
            }
            if store.isReadOnly {
                Text("Eight Sleep handles taps while it runs the bed.")
                    .font(.footnote)
                    .foregroundStyle(Theme.dim)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.top, 12)
                    .padding(.horizontal, 20)
            }
        }
    }

    /// Who has this profile's side, and the choice: pause them, or keep this one paused.
    @ViewBuilder
    private var claim: some View {
        let others = blockers
        if !others.isEmpty {
            let names = SideClaimCard.names(others)
            let place = SideClaimCard.place(others.count == 1 ? profile.sharedZone(with: others[0]) : .both)
            Group {
                if !hasChosenToPause {
                    SideClaimCard(
                        title: "\(names) \(others.count == 1 ? "has" : "have") \(place)",
                        message: "One profile runs on each side. Pause \(names) to make room; their settings stay as they are.",
                        error: saveError,
                        primary: "Pause \(names)",
                        secondary: "Pause \(displayName) instead",
                        onPrimary: { pausing = others; saveError = nil },
                        onSecondary: { profile.isPaused = true; saveError = nil }
                    )
                } else {
                    SideClaimCard(
                        title: "\(names) \(others.count == 1 ? "pauses" : "pause") when you save",
                        message: "\(displayName) takes \(place). Turn \(names) back on in Settings when you need to.",
                        error: saveError,
                        primary: isSaving ? "Saving" : "Save",
                        secondary: "Undo",
                        isWorking: isSaving,
                        onPrimary: save,
                        onSecondary: { pausing = []; saveError = nil }
                    )
                }
            }
            .padding(.top, 12)
            .transition(.opacity.combined(with: .move(edge: .top)))
        } else if let saveError {
            Text(saveError)
                .font(.subheadline.weight(.medium))
                .foregroundStyle(Theme.warm)
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.top, 12)
                .padding(.horizontal, 20)
        }
    }

    /// Pauses whoever the user chose to, then saves. Stays open with the
    /// hub's words if it refuses.
    private func save() {
        let others = blockers.filter { b in pausing.contains { $0.id == b.id } }
        isSaving = true
        saveError = nil
        Task {
            let error = await store.claim(profile, pausing: others)
            isSaving = false
            if let error {
                saveError = error
                return
            }
            if isNew { profileID = profile.id.uuidString }
            do {
                for (gesture, action) in tapEdits {
                    for side in profile.zone.sides {
                        try await store.sendNow(.setTapAction(side, gesture, action))
                    }
                }
            } catch {
                saveError = "Saved, but the tap gestures didn't: \(error.localizedDescription)"
                return
            }
            dismiss()
        }
    }
}
