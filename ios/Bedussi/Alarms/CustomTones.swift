import BedussiKit
import SwiftUI
import UniformTypeIdentifiers

/// Alarm tones added from this phone: pick one, rename or delete it, or add
/// an audio file from Files. The hub converts and keeps them.
struct CustomTonesPanel: View {
    let tones: [Soundscape]
    /// What the alarm plays when its tone is deleted.
    let fallbackID: String?
    @Binding var soundID: String?

    @State private var isPicking = false
    @State private var adding: String?
    @State private var problem: String?
    @State private var renaming: Soundscape?
    @State private var newName = ""
    @State private var deleting: Soundscape?
    @Environment(BedStore.self) private var store

    /// The hub's limit, checked here first so a large file isn't sent.
    private let maxBytes = 25 * 1024 * 1024

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Panel {
                ForEach(Array(tones.enumerated()), id: \.element.id) { index, tone in
                    row(tone, showsLine: index > 0)
                }
                if let adding {
                    Row(title: adding, subtitle: "Adding…", showsLine: !tones.isEmpty) {
                        ProgressView()
                    }
                } else {
                    Button {
                        problem = nil
                        isPicking = true
                    } label: {
                        Row(title: "Add a tone", subtitle: tones.isEmpty ? "An audio file from Files" : nil, showsLine: !tones.isEmpty) {
                            Image(systemName: "plus")
                                .font(.body.weight(.semibold))
                                .foregroundStyle(Theme.cool)
                        }
                    }
                    .buttonStyle(.plain)
                    .disabled(tones.count >= 20)
                }
            }
            if let problem {
                Text(problem)
                    .font(.subheadline)
                    .foregroundStyle(Theme.warm)
                    .padding(.horizontal, 20)
            }
        }
        .fileImporter(isPresented: $isPicking, allowedContentTypes: [.audio]) { result in
            switch result {
            case .success(let url): add(url)
            case .failure(let error): problem = error.localizedDescription
            }
        }
        .alert("Rename tone", isPresented: Binding(get: { renaming != nil }, set: { if !$0 { renaming = nil } })) {
            TextField("Name", text: $newName)
            Button("Cancel", role: .cancel) {}
            Button("Rename") { rename() }
        }
        .confirmationDialog(
            "Delete “\(deleting?.name ?? "")”?",
            isPresented: Binding(get: { deleting != nil }, set: { if !$0 { deleting = nil } }),
            titleVisibility: .visible
        ) {
            Button("Delete", role: .destructive) { delete() }
        } message: {
            Text("Alarms that play it ring Chimes instead.")
        }
    }

    private func row(_ tone: Soundscape, showsLine: Bool) -> some View {
        Button {
            soundID = tone.id
        } label: {
            Row(title: tone.name, showsLine: showsLine) {
                HStack(spacing: 16) {
                    if soundID == tone.id {
                        Image(systemName: "checkmark")
                            .font(.body.weight(.semibold))
                            .foregroundStyle(Theme.cool)
                    }
                    Menu {
                        Button("Rename", systemImage: "pencil") {
                            newName = tone.name
                            renaming = tone
                        }
                        Button("Delete", systemImage: "trash", role: .destructive) {
                            deleting = tone
                        }
                    } label: {
                        Image(systemName: "ellipsis")
                            .font(.body.weight(.semibold))
                            .foregroundStyle(Theme.dim)
                            .frame(width: 32, height: 44)
                            .contentShape(.rect)
                    }
                    .accessibilityLabel("Options for \(tone.name)")
                }
            }
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(soundID == tone.id ? .isSelected : [])
    }

    private func add(_ url: URL) {
        let name = String(url.deletingPathExtension().lastPathComponent.prefix(40))
        let audio: Data
        do {
            let scoped = url.startAccessingSecurityScopedResource()
            defer { if scoped { url.stopAccessingSecurityScopedResource() } }
            audio = try Data(contentsOf: url)
        } catch {
            problem = "Couldn't read that file: \(error.localizedDescription)"
            return
        }
        guard audio.count <= maxBytes else {
            problem = "That file is too large: a tone can be at most 25 MB."
            return
        }
        adding = name
        Task {
            do {
                let tone = try await store.addTone(audio, name: name.isEmpty ? "My tone" : name)
                soundID = tone.id
            } catch {
                problem = error.localizedDescription
            }
            adding = nil
        }
    }

    private func rename() {
        guard let tone = renaming else { return }
        let name = newName.trimmingCharacters(in: .whitespacesAndNewlines)
        renaming = nil
        guard !name.isEmpty, name != tone.name else { return }
        Task {
            do {
                try await store.renameTone(id: tone.id, name: String(name.prefix(40)))
            } catch {
                problem = error.localizedDescription
            }
        }
    }

    private func delete() {
        guard let tone = deleting else { return }
        deleting = nil
        Task {
            do {
                try await store.removeTone(id: tone.id)
                if soundID == tone.id { soundID = fallbackID }
            } catch {
                problem = error.localizedDescription
            }
        }
    }
}
