import BedussiKit
import SwiftUI

/// Head and feet angles, flat, and saved positions.
struct BaseView: View {
    let snapshot: HubSnapshot

    @Environment(BedStore.self) private var store
    @State private var selectedSide = Side.left
    @State private var head = 0.0
    @State private var feet = 0.0
    @State private var isEditing = false
    @State private var isNamingPreset = false
    @State private var presetName = ""

    private var side: Side {
        snapshot.resolved(selectedSide)
    }

    private var base: BaseState {
        snapshot.base
    }

    var body: some View {
        NavigationStack {
            List {
                Section {
                    BedSilhouette(head: base.head, feet: base.feet)
                        .stroke(.tint, style: StrokeStyle(lineWidth: 16, lineCap: .round, lineJoin: .round))
                        .frame(height: 150)
                        .padding(.horizontal)
                        .animation(.linear(duration: 1), value: base.head)
                        .animation(.linear(duration: 1), value: base.feet)
                        .accessibilityLabel("Bed position")
                        .accessibilityValue("Head \(base.head.formatted(.number.precision(.fractionLength(0)))) degrees, feet \(base.feet.formatted(.number.precision(.fractionLength(0)))) degrees")
                    if base.isMoving {
                        Label("Moving…", systemImage: "arrow.up.and.down")
                            .foregroundStyle(.secondary)
                    }
                }

                Section {
                    AngleSlider(title: "Head", value: $head, limit: snapshot.baseLimits.maxHead, onEditingChanged: editingChanged)
                    AngleSlider(title: "Feet", value: $feet, limit: snapshot.baseLimits.maxFeet, onEditingChanged: editingChanged)
                    Button("Flat", systemImage: "bed.double") {
                        store.send(.moveBase(head: 0, feet: 0))
                    }
                    .disabled(base.isFlat)
                }

                Section {
                    ProfilePicker(snapshot: snapshot, selection: $selectedSide)
                    ForEach(snapshot[profile: side].presets) { preset in
                        Button {
                            store.send(.moveBase(head: preset.head, feet: preset.feet))
                        } label: {
                            LabeledContent(preset.name) {
                                Text("\(preset.head.formatted(.number.precision(.fractionLength(0))))° · \(preset.feet.formatted(.number.precision(.fractionLength(0))))°")
                            }
                        }
                        .swipeActions {
                            Button("Delete", systemImage: "trash", role: .destructive) {
                                store.send(.deletePreset(side, id: preset.id))
                            }
                        }
                    }
                    Button("Save Current Position", systemImage: "plus") {
                        presetName = ""
                        isNamingPreset = true
                    }
                } header: {
                    Text("Presets")
                } footer: {
                    Text("Angles are approximate until the Base's own scale is decoded.")
                }
            }
            .navigationTitle("Base")
            .onChange(of: base.targetHead, initial: true) {
                if !isEditing { head = base.targetHead }
            }
            .onChange(of: base.targetFeet, initial: true) {
                if !isEditing { feet = base.targetFeet }
            }
            .alert("Name This Position", isPresented: $isNamingPreset) {
                TextField("Name", text: $presetName)
                Button("Cancel", role: .cancel) {}
                Button("Save", action: savePreset)
            }
            .sensoryFeedback(.impact, trigger: base.isMoving)
        }
    }

    private func editingChanged(_ editing: Bool) {
        isEditing = editing
        if !editing {
            store.send(.moveBase(head: head.rounded(), feet: feet.rounded()))
        }
    }

    private func savePreset() {
        let name = presetName.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !name.isEmpty else { return }
        store.send(.savePreset(side, BasePreset(name: name, head: base.targetHead, feet: base.targetFeet)))
    }
}
