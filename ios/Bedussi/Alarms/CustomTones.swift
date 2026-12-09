import BedussiKit
import SwiftUI
import UniformTypeIdentifiers

/// Alarm tones added from this phone: pick one, open its options, or add an
/// audio file from Files. The hub converts and keeps them.
struct CustomTonesPanel: View {
    let tones: [Soundscape]
    /// What the alarm plays when its tone is deleted.
    let fallbackID: String?
    @Binding var soundID: String?

    @State private var isPicking = false
    @State private var upload: Upload?
    @State private var uploading: Task<Void, Never>?
    @State private var added: String?
    @State private var problem: String?
    @State private var options: Soundscape?
    @Environment(BedStore.self) private var store

    /// The hub's limits, checked here first so a large file isn't sent.
    private let maxBytes = 25 * 1024 * 1024
    private let maxTones = 20

    /// A file on its way to the hub.
    private struct Upload: Equatable {
        var name: String
        /// How much has been sent, 0 to 1. At 1 the hub is converting it.
        var sent = 0.0
        /// The new tone's id once the hub has it, until its list shows it.
        var id: String?
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Panel {
                ForEach(Array(tones.enumerated()), id: \.element.id) { index, tone in
                    row(tone, showsLine: index > 0)
                }
                if let upload {
                    uploadRow(upload, showsLine: !tones.isEmpty)
                        .transition(.opacity)
                }
                Button {
                    problem = nil
                    isPicking = true
                } label: {
                    Row(title: "Add a tone", subtitle: addSubtitle, showsLine: !tones.isEmpty || upload != nil) {
                        Image(systemName: "plus")
                            .font(.body.weight(.semibold))
                            .foregroundStyle(canAdd ? Theme.cool : Theme.faint)
                    }
                }
                .buttonStyle(.plain)
                .disabled(!canAdd)
            }
            .animation(.snappy(duration: 0.25), value: upload == nil)
            .animation(.snappy(duration: 0.25), value: tones.map(\.id))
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
        .navigationDestination(isPresented: Binding(get: { options != nil }, set: { if !$0 { options = nil } })) {
            if let options {
                ToneOptionsPage(toneID: options.id, initialName: options.name, fallbackID: fallbackID, soundID: $soundID)
            }
        }
        .sensoryFeedback(.success, trigger: added)
        .onChange(of: tones.map(\.id)) { _, ids in
            if let id = upload?.id, ids.contains(id) { upload = nil }
        }
    }

    private var canAdd: Bool {
        upload == nil && tones.count < maxTones
    }

    private var addSubtitle: String? {
        if tones.count >= maxTones { return "\(maxTones) tones at most: delete one to add another" }
        return tones.isEmpty && upload == nil ? "An audio file from Files, up to 25 MB" : nil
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
                    Button {
                        options = tone
                    } label: {
                        Image(systemName: "ellipsis")
                            .font(.body.weight(.semibold))
                            .foregroundStyle(Theme.dim)
                            .frame(width: 32, height: 44)
                            .contentShape(.rect)
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel("Options for \(tone.name)")
                }
            }
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(soundID == tone.id ? .isSelected : [])
    }

    /// The tone-to-be, where it will appear: what is happening, how far
    /// along, and a way to stop while it is still sending.
    private func uploadRow(_ upload: Upload, showsLine: Bool) -> some View {
        let converting = upload.sent >= 1
        return Row(
            title: upload.name,
            subtitle: converting ? "Preparing on the hub…" : "Sending · \(Int(upload.sent * 100))%",
            showsLine: showsLine
        ) {
            HStack(spacing: 16) {
                if converting {
                    ProgressView()
                } else {
                    ZStack {
                        Circle()
                            .stroke(Theme.faint.opacity(0.4), lineWidth: 3)
                        Circle()
                            .trim(from: 0, to: max(0.02, upload.sent))
                            .stroke(Theme.cool, style: StrokeStyle(lineWidth: 3, lineCap: .round))
                            .rotationEffect(.degrees(-90))
                            .animation(.linear(duration: 0.2), value: upload.sent)
                    }
                    .frame(width: 22, height: 22)
                    Button {
                        uploading?.cancel()
                    } label: {
                        Image(systemName: "xmark")
                            .font(.body.weight(.semibold))
                            .foregroundStyle(Theme.dim)
                            .frame(width: 32, height: 44)
                            .contentShape(.rect)
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel("Stop adding \(upload.name)")
                }
            }
        }
        .contentTransition(.numericText(value: upload.sent))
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
            problem = "That file is \(audio.count / 1_048_576) MB: a tone can be at most 25 MB."
            return
        }
        let title = name.isEmpty ? "My tone" : name
        upload = Upload(name: title)
        let (sent, reporter) = AsyncStream<Double>.makeStream(bufferingPolicy: .bufferingNewest(1))
        uploading = Task {
            let following = Task {
                for await value in sent {
                    upload?.sent = value
                }
            }
            defer {
                following.cancel()
                uploading = nil
            }
            do {
                let tone = try await store.addTone(audio, name: title) { reporter.yield($0) }
                following.cancel()
                soundID = tone.id
                added = tone.id
                if tones.contains(where: { $0.id == tone.id }) {
                    upload = nil
                } else {
                    // The row stays until the hub's next state lists the tone.
                    upload = Upload(name: tone.name, sent: 1, id: tone.id)
                    try? await Task.sleep(for: .seconds(5))
                    if upload?.id == tone.id { upload = nil }
                }
            } catch is CancellationError {
                upload = nil
            } catch {
                upload = nil
                if Task.isCancelled { return }
                problem = error.localizedDescription
            }
        }
    }
}

/// One added tone: its name, and deleting it.
struct ToneOptionsPage: View {
    let toneID: String
    let initialName: String
    let fallbackID: String?
    @Binding var soundID: String?

    @State private var name = ""
    @State private var confirmingDelete = false
    @State private var deleting = false
    @State private var problem: String?
    @FocusState private var editing: Bool
    @Environment(BedStore.self) private var store
    @Environment(\.dismiss) private var dismiss

    private var tone: Soundscape? {
        store.snapshot?.customTones.first { $0.id == toneID }
    }

    var body: some View {
        Screen(title: tone?.name ?? initialName) {
            Panel {
                Row(title: "Name", showsLine: false) {
                    TextField("Name", text: $name)
                        .multilineTextAlignment(.trailing)
                        .foregroundStyle(Theme.ink)
                        .submitLabel(.done)
                        .focused($editing)
                        .onSubmit(save)
                }
            }
            Panel {
                Button {
                    confirmingDelete = true
                } label: {
                    HStack {
                        Text("Delete tone")
                            .foregroundStyle(Theme.warm)
                        Spacer()
                        if deleting {
                            ProgressView()
                        }
                    }
                    .frame(minHeight: 56)
                    .contentShape(.rect)
                }
                .buttonStyle(.plain)
                .disabled(deleting)
            }
            .padding(.top, 16)
            Text("Alarms that play it ring Chimes instead.")
                .font(.subheadline)
                .foregroundStyle(Theme.dim)
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.horizontal, 20)
                .padding(.top, 8)
            if let problem {
                Text(problem)
                    .font(.subheadline)
                    .foregroundStyle(Theme.warm)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.horizontal, 20)
                    .padding(.top, 8)
            }
        }
        .onAppear { name = tone?.name ?? initialName }
        .onDisappear(perform: save)
        .confirmationDialog("Delete “\(tone?.name ?? initialName)”?", isPresented: $confirmingDelete, titleVisibility: .visible) {
            Button("Delete", role: .destructive, action: delete)
        } message: {
            Text("Alarms that play it ring Chimes instead.")
        }
    }

    private func save() {
        let new = String(name.trimmingCharacters(in: .whitespacesAndNewlines).prefix(40))
        guard let tone, !new.isEmpty, new != tone.name, !deleting else { return }
        Task {
            do {
                try await store.renameTone(id: tone.id, name: new)
            } catch {
                problem = error.localizedDescription
            }
        }
    }

    private func delete() {
        deleting = true
        Task {
            do {
                try await store.removeTone(id: toneID)
                if soundID == toneID { soundID = fallbackID }
                dismiss()
            } catch {
                problem = error.localizedDescription
                deleting = false
            }
        }
    }
}
