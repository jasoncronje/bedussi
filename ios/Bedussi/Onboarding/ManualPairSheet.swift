import BedussiKit
import SwiftUI

/// Pairing by hand: the hub's address and its 6-digit code, then a look at
/// the hub's certificate check before anything is trusted.
struct ManualPairSheet: View {
    @Environment(HubSession.self) private var session
    @Environment(\.dismiss) private var dismiss
    @State private var address = ""
    @State private var code = ""
    @State private var identity: HubIdentity?
    @State private var isLooking = false
    @State private var problem: String?
    @FocusState private var focus: Field?

    private enum Field {
        case address, code
    }

    private static let codeLength = 6

    private var isReady: Bool {
        HubAddress(address) != nil && code.count == Self.codeLength
    }

    var body: some View {
        NavigationStack {
            Screen {
                if let identity {
                    confirm(identity)
                } else {
                    entry
                }
            }
            .navigationTitle(identity == nil ? "Enter manually" : "Check the hub")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel", role: .cancel) {
                        dismiss()
                    }
                }
            }
        }
        .presentationDetents([.medium, .large])
    }

    @ViewBuilder private var entry: some View {
        Panel {
            Row(title: "Address", showsLine: false) {
                TextField("10.0.0.5", text: $address)
                    .multilineTextAlignment(.trailing)
                    .foregroundStyle(Theme.ink)
                    .keyboardType(.numbersAndPunctuation)
                    .textInputAutocapitalization(.never)
                    .autocorrectionDisabled()
                    .textContentType(.URL)
                    .submitLabel(.next)
                    .focused($focus, equals: .address)
                    .onSubmit { focus = .code }
            }
            Row(title: "Code") {
                TextField("6 digits", text: $code)
                    .multilineTextAlignment(.trailing)
                    .font(.body.monospacedDigit())
                    .foregroundStyle(Theme.ink)
                    .keyboardType(.numberPad)
                    .textContentType(.oneTimeCode)
                    .focused($focus, equals: .code)
                    .onChange(of: code) {
                        let digits = String(code.filter(\.isNumber).prefix(Self.codeLength))
                        if digits != code { code = digits }
                    }
            }
        }
        if let problem {
            Text(problem)
                .font(.subheadline)
                .foregroundStyle(Theme.warm)
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.top, 12)
                .padding(.horizontal, 20)
        }
        action(isLooking ? "Finding the hub" : "Continue", isBusy: isLooking) {
            Task { await look() }
        }
        .disabled(!isReady || isLooking)
        .onAppear { focus = .address }
    }

    @ViewBuilder private func confirm(_ identity: HubIdentity) -> some View {
        VStack(spacing: 8) {
            Caps(identity.name)
            Text(identity.check)
                .font(.numeral(44))
                .foregroundStyle(Theme.ink)
                .accessibilityLabel(identity.check.map(String.init).joined(separator: " "))
            Text("Pair only if your hub shows the same check.")
                .font(.subheadline)
                .foregroundStyle(Theme.dim)
        }
        .frame(maxWidth: .infinity)
        .padding(.top, 24)
        action(session.isPairing ? "Pairing" : "Pair", isBusy: session.isPairing) {
            Task {
                await session.pair(identity.link(code: code))
                // Shown here: the screen's own alert can't open over this sheet.
                if let error = session.pairingError {
                    session.pairingError = nil
                    self.identity = nil
                    problem = error
                } else {
                    dismiss()
                }
            }
        }
        .disabled(session.isPairing)
        Button("It's different") {
            self.identity = nil
            problem = "That wasn't your hub. Check the address."
        }
        .font(.subheadline.weight(.medium))
        .foregroundStyle(Theme.ink)
        .frame(maxWidth: .infinity, minHeight: 44)
        .contentShape(.rect)
        .padding(.top, 8)
    }

    private func action(_ title: String, isBusy: Bool, perform: @escaping () -> Void) -> some View {
        Button(action: perform) {
            HStack(spacing: 10) {
                if isBusy {
                    ProgressView()
                        .tint(Theme.background)
                }
                Text(title)
            }
            .font(.headline)
            .foregroundStyle(Theme.background)
            .frame(maxWidth: .infinity, minHeight: 56)
            .background(Theme.ink, in: .rect(cornerRadius: 12))
        }
        .buttonStyle(KeyPressStyle())
        .padding(.top, 24)
    }

    private func look() async {
        guard let target = HubAddress(address) else { return }
        focus = nil
        problem = nil
        isLooking = true
        defer { isLooking = false }
        do {
            identity = try await NetworkHub.identify(target)
        } catch {
            problem = error.localizedDescription
        }
    }
}
