import Foundation
import Observation

/// Righe di log in memoria: solo le ultime `maxLines`, la riga incompleta resta in attesa del
/// suo «\n». Divide per byte, così un carattere UTF-8 spezzato fra due letture resta intero.
struct LogBuffer: Sendable {
    struct Line: Identifiable, Hashable, Sendable {
        let id: Int
        let text: String
    }

    let maxLines: Int
    /// Righe lunghissime (JSON su una riga) tagliate per la vista.
    static let maxLineLength = 4_000

    private(set) var lines: [Line] = []
    private var partial = Data()
    private var nextID = 0

    init(maxLines: Int = 5_000) {
        self.maxLines = maxLines
    }

    /// Testo della riga non ancora terminata (mostrato in fondo).
    var pendingText: String { Self.decode(partial) }

    mutating func append(_ data: Data) {
        guard !data.isEmpty else { return }
        var chunk = partial
        chunk.append(data)
        var start = chunk.startIndex
        while let newline = chunk[start...].firstIndex(of: 0x0A) {
            appendLine(Self.decode(chunk[start..<newline]))
            start = chunk.index(after: newline)
        }
        partial = Data(chunk[start...])
        // Si taglia a blocchi: niente spostamento dell'array a ogni riga.
        if lines.count > maxLines + maxLines / 10 {
            lines.removeFirst(lines.count - maxLines)
        }
    }

    /// Prima lettura dal mezzo del file: la prima riga (probabilmente spezzata) si scarta.
    mutating func appendSkippingFirstPartialLine(_ data: Data) {
        guard let newline = data.firstIndex(of: 0x0A) else { return }
        append(Data(data[data.index(after: newline)...]))
    }

    var visibleLines: ArraySlice<Line> { lines.suffix(maxLines) }

    private mutating func appendLine(_ text: String) {
        var text = text
        if text.hasSuffix("\r") { text.removeLast() }
        if text.count > Self.maxLineLength { text = String(text.prefix(Self.maxLineLength)) + " …" }
        lines.append(Line(id: nextID, text: text))
        nextID += 1
    }

    private static func decode<D: DataProtocol>(_ bytes: D) -> String {
        String(decoding: bytes, as: UTF8.self)
    }
}

/// Segue un file di log in append: legge la coda all'apertura, poi solo i byte nuovi quando
/// il kernel segnala che il file è cresciuto (DispatchSource, nessun polling).
@Observable
@MainActor
final class LogFollower {
    private(set) var buffer: LogBuffer
    private(set) var isMissing = false

    @ObservationIgnored let url: URL
    @ObservationIgnored private let initialBytes: Int
    @ObservationIgnored private var reader: FileTailReader?

    init(url: URL, maxLines: Int = 5_000, initialBytes: Int = 256 * 1024) {
        self.url = url
        self.initialBytes = initialBytes
        buffer = LogBuffer(maxLines: maxLines)
    }

    func start() {
        guard reader == nil else { return }
        let reader = FileTailReader(url: url, initialBytes: initialBytes) { [weak self] data, fromMiddle in
            Task { @MainActor in
                guard let self else { return }
                if fromMiddle { self.buffer.appendSkippingFirstPartialLine(data) } else { self.buffer.append(data) }
            }
        }
        isMissing = !reader.start()
        self.reader = isMissing ? nil : reader
    }

    func stop() {
        reader?.cancel()
        reader = nil
    }
}

/// Lettura del file su una coda propria. `onData(dati, dalMezzo)`: `dalMezzo` solo per la
/// prima lettura, se è cominciata dopo l'inizio del file.
final class FileTailReader: @unchecked Sendable {
    private let url: URL
    private let initialBytes: Int
    private let onData: @Sendable (Data, Bool) -> Void
    private let queue = DispatchQueue(label: "it.sacredspace.cortex.log-reader")
    private var handle: FileHandle?
    private var source: DispatchSourceFileSystemObject?

    init(url: URL, initialBytes: Int, onData: @escaping @Sendable (Data, Bool) -> Void) {
        self.url = url
        self.initialBytes = initialBytes
        self.onData = onData
    }

    /// `false` se il file non esiste o non si apre.
    func start() -> Bool {
        guard let handle = try? FileHandle(forReadingFrom: url) else { return false }
        self.handle = handle
        let source = DispatchSource.makeFileSystemObjectSource(
            fileDescriptor: handle.fileDescriptor,
            eventMask: [.extend, .write, .delete, .rename, .revoke],
            queue: queue
        )
        source.setEventHandler { [weak self] in
            guard let self, let source = self.source else { return }
            if !source.data.isDisjoint(with: [.delete, .rename, .revoke]) {
                self.readAvailable()
                source.cancel()
            } else {
                self.readAvailable()
            }
        }
        source.setCancelHandler { [handle] in try? handle.close() }
        self.source = source
        queue.async { [self] in
            // Prima lettura: la coda del file.
            if let size = try? handle.seekToEnd() {
                let start = size > UInt64(initialBytes) ? size - UInt64(initialBytes) : 0
                try? handle.seek(toOffset: start)
                if let data = try? handle.readToEnd(), !data.isEmpty { onData(data, start > 0) }
            }
            source.resume()
        }
        return true
    }

    private func readAvailable() {
        guard let handle, let data = try? handle.readToEnd(), !data.isEmpty else { return }
        onData(data, false)
    }

    func cancel() {
        queue.async { [self] in
            source?.cancel()
            source = nil
        }
    }

    deinit {
        source?.cancel()
    }
}
