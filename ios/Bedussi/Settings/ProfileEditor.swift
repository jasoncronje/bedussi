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
        guard !name.isEmpty else { return "this profile" }
        // A taken name can't be saved: nothing to tell apart yet.
        guard nameTaken == nil else { return name }
        var edited = snapshot
        edited.profiles.removeAll { $0.id == profile.id }
        edited.profiles.append(profile)
        return edited.sentenceName(profile)
    }

    /// Another profile already called this: Done waits for a new name.
    private var nameTaken: Profile? {
        snapshot.profileWithSameName(as: profile)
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
                if let nameTaken {
                    Text(HubSnapshot.duplicateNameMessage(nameTaken.name))
                        .font(.subheadline.weight(.medium))
                        .foregroundStyle(Theme.warm)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(.top, 12)
                        .padding(.horizontal, 20)
                        .transition(.opacity)
                }

                SectionLabel("Sleeps on")
                Panel {
                Segments(options: Zone.allCases.map { ($0, $0.name) }, selection: profile.zone) { profile.zone = $0 }
                    .padding(.vertical, 4)
                }
                claim

                taps

                Panel {
                SwitchRow(isOn: Binding(get: { profile.isPaused }, set: { profile.isPaused = $0 }), title: "Paused", subtitle: "The bed does nothing for \(displayName)", showsLine: false)
                SwitchRow(isOn: Binding(get: { ringProfileID == profile.id.uuidString }, set: { ringProfileID = $0 ? profile.id.uuidString : "" }), title: "Alarms ring on this phone")

                if !isNew, snapshot.profiles.count > 1 {
                    Button(role: .destructive) {
                        isConfirmingDelete = true
                    } label: {
                        Text("Delete profile")
                            .frame(maxWidth: .infinity, minHeight: 56, alignment: .leading)
                            .contentShape(.rect)
                            .overlay(alignment: .top) { Hairline() }
                    }
                    .confirmationDialog("Delete \(snapshot.sentenceName(profile))?", isPresented: $isConfirmingDelete, titleVisibility: .visible) {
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
            .onChange(of: profile.zone) { pausing = [] }
            .onChange(of: profile.isPaused) { pausing = [] }
            .animation(.smooth(duration: 0.3), value: blockers.map(\.id))
            .animation(.smooth(duration: 0.3), value: hasChosenToPause)
            .animation(.smooth(duration: 0.2), value: nameTaken?.id)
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
                    .disabled(profile.name.trimmingCharacters(in: .whitespaces).isEmpty || nameTaken != nil || isUnsettled || isSaving)
                }
            }
        }
    }

    /// What tapping the bed does on this profile's side while it has the
    /// side. Saved with the profile. Hidden on a hub without taps.
    @ViewBuilder
    private var taps: some View {
        if snapshot.taps != nil {
            SectionLabel("Tap gestures")
            Panel {
                ForEach(BedGesture.allCases) { gesture in
                    TapRow(
                        gesture: gesture,
                        action: Binding(
                            get: { (profile.taps ?? SideTaps())[gesture] },
                            set: { action in
                                var taps = profile.taps ?? SideTaps()
                                taps[gesture] = action
                                profile.taps = taps
                            }
                        ),
                        kinds: .usual,
                        showsLine: gesture != .double
                    )
                }
            }
            if store.isReadOnly {
                note("Eight Sleep handles taps while it runs the bed.")
            }
            SectionLabel("While an alarm rings")
            Panel {
                ForEach(BedGesture.allCases) { gesture in
                    TapRow(
                        gesture: gesture,
                        action: Binding(
                            get: { (profile.taps ?? SideTaps()).ringing[gesture] },
                            set: { action in
                                var taps = profile.taps ?? SideTaps()
                                taps.ringing[gesture] = action
                                profile.taps = taps
                            }
                        ),
                        kinds: .ringing,
                        showsLine: gesture != .double
                    )
                }
            }
            note("These replace the usual gestures until the alarm is over. A stop also turns the bed off for the night.")
        }
    }

    private func note(_ text: String) -> some View {
        Text(text)
            .font(.footnote)
            .foregroundStyle(Theme.dim)
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.top, 12)
            .padding(.horizontal, 20)
    }

    /// Who has this profile's side, and the choice: pause them, or keep this one paused.
    @ViewBuilder
    private var claim: some View {
        let others = blockers
        if !others.isEmpty {
            let names = SideClaimCard.names(others, in: snapshot)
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

    /// Keep the exact owners and revisions shown when the user confirmed.
    private func save() {
        guard !isSaving, !isUnsettled else { return }
        let others = pausing
        let draft = profile
        isSaving = true
        saveError = nil
        Task {
            let error = await store.claim(draft, pausing: others, isNew: isNew)
            isSaving = false
            if let error {
                pausing = []
                saveError = error
                return
            }
            if isNew { profileID = profile.id.uuidString }
            dismiss()
        }
    }
}
