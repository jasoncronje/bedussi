import BedussiKit
import SwiftUI

/// Sets the head and feet angles one preset moves the Base to.
struct PresetEditor: View {
    let base: BaseState
    let limits: BaseLimits
    let save: (BasePreset) -> Void

    @State private var preset: BasePreset
    @Environment(\.dismiss) private var dismiss

    init(preset: BasePreset, base: BaseState, limits: BaseLimits, save: @escaping (BasePreset) -> Void) {
        self.base = base
        self.limits = limits
        self.save = save
        _preset = State(initialValue: preset)
    }

    private var isAtBed: Bool {
        preset.head.rounded() == base.head.rounded() && preset.feet.rounded() == base.feet.rounded()
    }

    var body: some View {
        NavigationStack {
            Screen {
                Panel {
                    AngleRow(name: "Head", target: preset.head, limit: limits.maxHead, showsLine: false) { preset.head = $0 }
                    AngleRow(name: "Feet", target: preset.feet, limit: limits.maxFeet) { preset.feet = $0 }
                }
                Button {
                    preset.head = base.head.rounded()
                    preset.feet = base.feet.rounded()
                } label: {
                    Text("Use the bed's position")
                        .font(.headline)
                        .foregroundStyle(Theme.ink)
                        .frame(maxWidth: .infinity, minHeight: 56)
                        .background(Theme.key, in: .rect(cornerRadius: 12))
                }
                .buttonStyle(KeyPressStyle())
                .disabled(isAtBed)
                .padding(.top, 16)
            }
            .sensoryFeedback(.selection, trigger: preset)
            .navigationTitle(preset.name)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel", role: .cancel) {
                        dismiss()
                    }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Done") {
                        save(preset)
                        dismiss()
                    }
                }
            }
        }
        .presentationDetents([.height(360)])
    }
}
