import BedussiKit
import SwiftUI

struct ProfileNameField: View {
    let side: Side
    let name: String

    @Environment(BedStore.self) private var store
    @State private var text = ""

    var body: some View {
        LabeledContent(side == .left ? "Left side" : "Right side") {
            TextField("Name", text: $text)
                .multilineTextAlignment(.trailing)
                .submitLabel(.done)
                .onSubmit(save)
        }
        .onChange(of: name, initial: true) {
            text = name
        }
        .onDisappear(perform: save)
    }

    private func save() {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        if trimmed.isEmpty {
            text = name
        } else if trimmed != name {
            store.send(.renameProfile(side, name: trimmed))
        }
    }
}
