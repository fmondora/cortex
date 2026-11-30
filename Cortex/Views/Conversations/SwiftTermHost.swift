import AppKit
import SwiftUI
// L'unico file che importa SwiftTerm (1.99.4, già in modalità Swift 6: nessun
// `@preconcurrency` né impostazione speciale). Tutto l'uso qui è sul main actor.
import SwiftTerm

/// Terminale vero (pty) con `LocalProcessTerminalView` di SwiftTerm. Posseduto da
/// `TerminalStore`; la vista SwiftUI la riattacca senza mai distruggerla.
@MainActor
final class SwiftTermHost: NSObject, TerminalHosting, LocalProcessTerminalViewDelegate {
    let terminalView: CortexTerminalView
    var callbacks = TerminalHostCallbacks()
    private let meter = TerminalOutputMeter()
    private var appliedPalette: TerminalPalette?
    private var appliedSettings: TerminalSettings?

    var view: NSView { terminalView }

    override init() {
        let options = TerminalOptions(cursorStyle: .steadyBlock, scrollback: 10_000)
        terminalView = CortexTerminalView(frame: NSRect(x: 0, y: 0, width: 800, height: 480), font: nil, options: options)
        super.init()
        terminalView.processDelegate = self
        terminalView.host = self
        // Nessuna notifica di sistema: il campanello arriva al delegato (Attenzioni).
        terminalView.bellStyle = .sound
        TerminalKeyMonitor.installIfNeeded()
        let meter = meter
        // Sul thread di parsing del pty: al più un salto sul main thread in volo alla volta.
        terminalView.setProcessOutputHandler { [weak self] in
            guard meter.noteOutput() else { return }
            DispatchQueue.main.async {
                MainActor.assumeIsolated {
                    meter.hopDelivered()
                    self?.callbacks.output()
                }
            }
        }
    }

    // MARK: TerminalHosting

    var processID: pid_t { terminalView.process?.shellPid ?? 0 }

    func foregroundProcessGroup() -> pid_t? {
        guard case .success(let fd?) = terminalView.process?.duplicatePrimaryDescriptor() else { return nil }
        defer { close(fd) }
        let group = tcgetpgrp(fd)
        return group > 0 ? group : nil
    }

    var isFocusedInKeyWindow: Bool {
        guard let window = terminalView.window else { return false }
        return window.isKeyWindow && window.firstResponder === terminalView
    }

    func start(_ command: TerminalCommand) -> Bool {
        // I percorsi trascinati vanno quotati per il programma che legge il pty: la shell
        // stessa (fish ha regole sue) o un agente (quoting POSIX).
        terminalView.quotesForFish = command.program.first == command.executable
            && (command.executable as NSString).lastPathComponent == "fish"
        let result = terminalView.process.startProcessChecked(
            executable: command.executable,
            args: command.arguments,
            environment: command.environmentList,
            execName: nil,
            currentDirectory: command.workingDirectory
        )
        if case .success = result { return true }
        return false
    }

    func apply(settings: TerminalSettings) {
        guard settings != appliedSettings else { return }
        let previous = appliedSettings
        appliedSettings = settings
        if previous?.fontName != settings.fontName || previous?.fontSize != settings.fontSize {
            terminalView.font = TerminalFonts.font(name: settings.fontName, size: settings.fontSize)
        }
        if previous?.scrollback != settings.scrollback { terminalView.changeScrollback(settings.scrollback) }
        terminalView.optionAsMetaKey = settings.optionAsMeta
    }

    func apply(palette: TerminalPalette) {
        guard palette != appliedPalette else { return }
        appliedPalette = palette
        terminalView.nativeBackgroundColor = palette.background.nsColor
        terminalView.nativeForegroundColor = palette.foreground.nsColor
        terminalView.caretColor = palette.cursor.nsColor
        terminalView.selectedTextBackgroundColor = palette.selection.nsColor
        terminalView.installColors(palette.ansi.map(Self.color))
        terminalView.layer?.backgroundColor = palette.background.nsColor.cgColor
    }

    private static func color(_ rgb: RGBColor) -> SwiftTerm.Color {
        SwiftTerm.Color(red: UInt16(rgb.red * 65535), green: UInt16(rgb.green * 65535), blue: UInt16(rgb.blue * 65535))
    }

    func showNotice(_ text: String) {
        // Grigio, su una riga sua: si distingue dall'output del programma.
        terminalView.feed(text: "\r\n\u{1b}[2m── \(text) ──\u{1b}[0m\r\n")
    }

    func focus() {
        guard let window = terminalView.window, window.firstResponder !== terminalView else { return }
        window.makeFirstResponder(terminalView)
    }

    func bufferText() -> String {
        String(decoding: terminalView.getBufferAsData(), as: UTF8.self)
    }

    func send(text: String) {
        terminalView.send(txt: text)
    }

    // MARK: LocalProcessTerminalViewDelegate

    func sizeChanged(source: LocalProcessTerminalView, newCols: Int, newRows: Int) {}

    func setTerminalTitle(source: LocalProcessTerminalView, title: String) {
        callbacks.titleChanged(title)
    }

    func hostCurrentDirectoryUpdate(source: TerminalView, directory: String?) {}

    func processTerminated(source: TerminalView, exitCode: Int32?) {
        callbacks.exited(exitCode)
    }

    func processFailedToStart(source: TerminalView, error: LocalProcessError) {
        callbacks.exited(nil)
    }

    func bellRang(source: LocalProcessTerminalView, style: BellStyle) {
        if style.playsSound { source.playDefaultBell() }
        callbacks.bell()
    }

    func selectionFinished(source: TerminalView) {}

    func kittyClipboardCapabilities(source: TerminalView) -> KittyClipboardCapabilities { [] }

    func kittyClipboardAvailableMimeTypes(source: TerminalView, location: KittyClipboardLocation) -> [String]? { nil }

    func kittyClipboardRead(source: TerminalView, location: KittyClipboardLocation, mimeType: String) -> KittyClipboardReadResult? { nil }

    func kittyClipboardWrite(source: TerminalView, location: KittyClipboardLocation, content: KittyClipboardWriteContent) -> KittyClipboardWriteResult { .unsupported }

    func kittyClipboardRequestPermission(source: TerminalView, request: KittyClipboardPermissionRequest) -> KittyClipboardPermissionResult { .deny }
}

/// La vista SwiftTerm con le aggiunte di Cortex: link solo http/https/mailto, trascinamento
/// di file e cartelle (percorsi quotati), focus notificato allo store.
final class CortexTerminalView: LocalProcessTerminalView {
    weak var host: SwiftTermHost?
    /// Il pty esegue fish (Shell con fish): quoting fish per i percorsi trascinati.
    var quotesForFish = false

    /// Shift+Invio per i programmi senza protocollo tastiera kitty: ESC + CR (come ⌥↩ con ⌥
    /// come Meta), che Claude Code, Qwen e Codex leggono come «a capo senza inviare».
    /// Verificato con `cat -v` nel test di fumo: compare «^[».
    static let shiftReturnSequence: [UInt8] = [0x1B, 0x0D]

    override init(frame: CGRect, font: NSFont?, options: TerminalOptions) {
        super.init(frame: frame, font: font, options: options)
        registerForDraggedTypes([.fileURL])
    }

    required init?(coder: NSCoder) {
        super.init(coder: coder)
        registerForDraggedTypes([.fileURL])
    }

    override var hasFocus: Bool {
        get { super.hasFocus }
        set {
            let changed = newValue != super.hasFocus
            super.hasFocus = newValue
            if changed { host?.callbacks.focusChanged(newValue) }
        }
    }

    /// ⌘-clic su un link: il testo arriva dal programma, quindi solo http/https/mailto (la
    /// stessa politica dei link nelle chat); il resto viene scartato.
    override func requestOpenLink(source: TerminalView, request: TerminalLinkRequest) {
        guard let url = URL(string: request.link), MarkdownInline.isSafeExternalLink(url) else { return }
        NSWorkspace.shared.open(url)
    }

    // MARK: Trascinamento

    override func draggingEntered(_ sender: NSDraggingInfo) -> NSDragOperation {
        Self.droppedPaths(sender).isEmpty ? [] : .copy
    }

    override func draggingUpdated(_ sender: NSDraggingInfo) -> NSDragOperation {
        Self.droppedPaths(sender).isEmpty ? [] : .copy
    }

    override func performDragOperation(_ sender: NSDraggingInfo) -> Bool {
        let text = ShellQuoting.droppedPaths(Self.droppedPaths(sender), fish: quotesForFish)
        guard !text.isEmpty else { return false }
        send(txt: text)
        host?.callbacks.userInput(false)
        window?.makeFirstResponder(self)
        return true
    }

    private static func droppedPaths(_ sender: NSDraggingInfo) -> [String] {
        let urls = sender.draggingPasteboard.readObjects(forClasses: [NSURL.self], options: [.urlReadingFileURLsOnly: true]) as? [URL] ?? []
        return urls.map(\.path)
    }

    // MARK: Scorciatoie (dal monitor della tastiera)

    /// - Returns: `true` se l'evento è stato gestito qui (non va oltre).
    func handleShortcut(_ event: NSEvent) -> Bool {
        let flags = event.modifierFlags.intersection([.command, .shift, .option, .control])
        let key = event.charactersIgnoringModifiers?.lowercased() ?? ""
        if flags == .command || flags == [.command, .shift] {
            switch key {
            case "c" where flags == .command:
                // Senza selezione ⌘C non fa nulla: mai un ^C al programma.
                if selectionActive { copy(self) }
                return true
            case "v" where flags == .command:
                paste(self)
                host?.callbacks.userInput(false)
                return true
            case "a" where flags == .command:
                selectAll(self)
                return true
            case "k" where flags == .command:
                clearScreenAndScrollback()
                return true
            case "f" where flags == .command:
                performFinderAction(.showFindInterface)
                return true
            case "g":
                performFinderAction(flags.contains(.shift) ? .previousMatch : .nextMatch)
                return true
            case "+", "=":
                host?.callbacks.zoom(1)
                return true
            case "-":
                host?.callbacks.zoom(-1)
                return true
            case "0" where flags == .command:
                host?.callbacks.zoom(0)
                return true
            default:
                return false
            }
        }
        guard !flags.contains(.command) else { return false }
        let isReturn = event.keyCode == 36 || event.keyCode == 76
        if isReturn, flags == .shift, keyboardModes.kittyFlags.isEmpty, !hasMarkedText() {
            send(Self.shiftReturnSequence)
            host?.callbacks.userInput(false)
            return true
        }
        // Tutto il resto lo gestisce SwiftTerm; qui si nota solo che l'utente ha digitato.
        host?.callbacks.userInput(isReturn && flags.isEmpty)
        return false
    }

    /// ⌘K: schermo e scrollback puliti, poi ^L al programma perché ridisegni il prompt.
    func clearScreenAndScrollback() {
        feed(text: "\u{1b}[H\u{1b}[2J")
        clearScrollback()
        send([0x0C])
    }

    private func performFinderAction(_ action: NSTextFinder.Action) {
        let item = NSMenuItem()
        item.tag = action.rawValue
        performTextFinderAction(item)
    }
}

/// Monitor locale della tastiera (non un timer: un gestore di eventi, attivo solo quando il
/// primo responder è un terminale). Serve perché `keyDown` di SwiftTerm non si può
/// sovrascrivere da fuori del pacchetto, e perché le scorciatoie del terminale (⌘F, ⌘K,
/// ⌘+…) devono vincere su quelle dei menu dell'app.
@MainActor
enum TerminalKeyMonitor {
    private static var monitor: Any?

    static func installIfNeeded() {
        guard monitor == nil else { return }
        monitor = NSEvent.addLocalMonitorForEvents(matching: .keyDown) { event in
            // I monitor locali girano sul main thread; NSEvent non è Sendable.
            nonisolated(unsafe) let event = event
            let handled = MainActor.assumeIsolated { () -> Bool in
                guard let terminal = event.window?.firstResponder as? CortexTerminalView else { return false }
                return terminal.handleShortcut(event)
            }
            return handled ? nil : event
        }
    }
}

/// Font del terminale: SF Mono è il monospaziato di sistema; poi la famiglia scelta, poi Menlo.
enum TerminalFonts {
    static func font(name: String, size: Double) -> NSFont {
        let size = CGFloat(size)
        if name == TerminalSettings.systemFontName {
            return NSFont.monospacedSystemFont(ofSize: size, weight: .regular)
        }
        return NSFont(name: name, size: size)
            ?? NSFont(name: TerminalSettings.fallbackFontName, size: size)
            ?? NSFont.monospacedSystemFont(ofSize: size, weight: .regular)
    }

    /// Famiglie monospaziate installate, per Impostazioni › Terminale (lette una volta sola).
    static let monospacedFamilies: [String] = {
        let manager = NSFontManager.shared
        let families = manager.availableFontFamilies.filter { family in
            guard let font = NSFont(name: family, size: 13) else { return false }
            return font.isFixedPitch || manager.traits(of: font).contains(.fixedPitchFontMask)
        }
        return [TerminalSettings.systemFontName] + families.filter { $0 != TerminalSettings.systemFontName }.sorted()
    }()
}

/// Incorpora in SwiftUI la vista posseduta da `TerminalStore`: la stessa NSView viene
/// riattaccata a ogni apparizione e non viene mai distrutta qui (il processo continua).
struct TerminalViewRepresentable: NSViewRepresentable {
    let host: TerminalHosting
    let palette: TerminalPalette
    let focusRequest: Int

    func makeNSView(context: Context) -> NSView {
        let container = TerminalContainerView()
        container.attach(host.view)
        return container
    }

    func updateNSView(_ container: NSView, context: Context) {
        host.apply(palette: palette)
        (container as? TerminalContainerView)?.attach(host.view)
        if context.coordinator.focusRequest != focusRequest {
            context.coordinator.focusRequest = focusRequest
            // Dopo l'inserimento nella finestra.
            DispatchQueue.main.async { host.focus() }
        }
    }

    static func dismantleNSView(_ container: NSView, coordinator: Coordinator) {
        // Si stacca solo se è ancora qui (un'altra vista può averla già riattaccata).
        (container as? TerminalContainerView)?.detach()
    }

    func makeCoordinator() -> Coordinator { Coordinator() }

    final class Coordinator {
        var focusRequest = -1
    }
}

private final class TerminalContainerView: NSView {
    private weak var attached: NSView?

    func attach(_ view: NSView) {
        guard view.superview !== self else { return }
        view.removeFromSuperview()
        view.frame = bounds
        view.autoresizingMask = [.width, .height]
        addSubview(view)
        attached = view
    }

    func detach() {
        if let attached, attached.superview === self { attached.removeFromSuperview() }
    }
}
