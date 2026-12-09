import Foundation

/// One server-sent event.
struct ServerSentEvent: Equatable {
    var name: String
    var data: String
}

/// Reads a `text/event-stream` one byte at a time. URLSession's `lines`
/// drops blank lines, and blank lines are what end an event, so this splits
/// the bytes itself.
struct ServerSentEventParser {
    private var line: [UInt8] = []
    private var name = ""
    private var data: [String] = []

    /// Returns an event when `byte` completes one.
    mutating func feed(_ byte: UInt8) -> ServerSentEvent? {
        guard byte == 0x0A else {
            line.append(byte)
            return nil
        }
        if line.last == 0x0D { line.removeLast() }
        let text = String(decoding: line, as: UTF8.self)
        line.removeAll(keepingCapacity: true)
        return feed(line: text)
    }

    mutating func feed(line text: String) -> ServerSentEvent? {
        if text.isEmpty {
            defer {
                name = ""
                data = []
            }
            guard !data.isEmpty else { return nil }
            return ServerSentEvent(name: name.isEmpty ? "message" : name, data: data.joined(separator: "\n"))
        }
        if text.hasPrefix(":") { return nil }
        let field: Substring
        var value: Substring
        if let colon = text.firstIndex(of: ":") {
            field = text[..<colon]
            value = text[text.index(after: colon)...]
            if value.first == " " { value = value.dropFirst() }
        } else {
            field = text[...]
            value = ""
        }
        switch field {
        case "event": name = String(value)
        case "data": data.append(String(value))
        default: break
        }
        return nil
    }
}
