import Foundation

/// Osserva un solo file con un `DispatchSource` (kqueue): nessun polling.
/// Va tenuto attivo solo per la nota aperta e fermato quando la si chiude.
@MainActor
final class FileWatcher {
    private let url: URL
    private let onChange: @MainActor () -> Void
    // `nonisolated(unsafe)`: serve al deinit; viene toccata solo dal main thread.
    nonisolated(unsafe) private var source: DispatchSourceFileSystemObject?
    private var retryScheduled = false

    init(url: URL, onChange: @escaping @MainActor () -> Void) {
        self.url = url
        self.onChange = onChange
    }

    deinit {
        source?.cancel()
    }

    var isActive: Bool { source != nil }

    func start() {
        stop()
        let descriptor = open(url.path, O_EVTONLY)
        guard descriptor >= 0 else { return }
        let source = DispatchSource.makeFileSystemObjectSource(
            fileDescriptor: descriptor,
            eventMask: [.write, .extend, .delete, .rename],
            queue: .main
        )
        source.setEventHandler { [weak self, weak source] in
            let events = source?.data ?? []
            MainActor.assumeIsolated { self?.handle(events) }
        }
        source.setCancelHandler { close(descriptor) }
        source.resume()
        self.source = source
    }

    func stop() {
        source?.cancel()
        source = nil
    }

    private func handle(_ events: DispatchSource.FileSystemEvent) {
        // Salvataggi atomici (anche i nostri) sostituiscono il file: il descrittore punta al
        // vecchio inode, quindi si riapre sul percorso. Se il file nuovo non c'è ancora,
        // un solo nuovo tentativo poco dopo (non è un timer ricorrente).
        if events.contains(.delete) || events.contains(.rename) {
            start()
            if source == nil, !retryScheduled {
                retryScheduled = true
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.3) { [weak self] in
                    MainActor.assumeIsolated {
                        guard let self else { return }
                        self.retryScheduled = false
                        if self.source == nil { self.start() }
                        self.onChange()
                    }
                }
                return
            }
        }
        onChange()
    }
}
