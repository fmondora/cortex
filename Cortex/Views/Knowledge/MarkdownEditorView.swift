import AppKit
import SwiftUI

/// Colori e caratteri dell'editor, dal tema attivo.
struct EditorPalette {
    /// Identità della palette (id del tema): i colori dinamici chiaro/scuro sono oggetti nuovi
    /// a ogni costruzione e non confrontabili, quindi si confronta questo.
    var id = DesignTokens.system.id
    var text: NSColor = .labelColor
    var heading: NSColor = .labelColor
    var muted: NSColor = .secondaryLabelColor
    var faint: NSColor = .tertiaryLabelColor
    var link: NSColor = .linkColor
    var wikilink: NSColor = .linkColor
    var wikilinkBackground: NSColor = .quaternaryLabelColor
    var tag: NSColor = .systemPurple
    var tagBackground: NSColor = .quaternaryLabelColor
    var codeBackground: NSColor = .quaternaryLabelColor
    var rule: NSColor = .separatorColor
    var background: NSColor = .textBackgroundColor
    /// Famiglia del testo in Live (`nil` = font di sistema); Sorgente resta monospaziato.
    var fontFamily: String?
    var fontSize: CGFloat = 14
}

extension EditorPalette {
    init(tokens: DesignTokens) {
        self.init(
            id: tokens.id,
            text: tokens.colors.ink.nsColor,
            heading: tokens.colors.ink.nsColor,
            muted: tokens.colors.ink2.nsColor,
            faint: tokens.colors.ink3.nsColor,
            link: tokens.colors.accent.nsColor,
            wikilink: tokens.colors.wikilinkForeground.nsColor,
            wikilinkBackground: tokens.colors.surfaceMuted.nsColor,
            tag: tokens.colors.tagForeground.nsColor,
            tagBackground: tokens.colors.tagBackground.nsColor,
            codeBackground: tokens.colors.surfaceMuted.nsColor,
            rule: tokens.colors.rule.nsColor,
            background: tokens.colors.surface.nsColor,
            fontFamily: tokens.typography.installedFamily,
            fontSize: CGFloat(tokens.typography.body.size ?? 14)
        )
    }
}

extension EditorPalette: Equatable {
    /// Solo per id: evita di ricolorare tutta la nota a ogni aggiornamento della vista.
    static func == (lhs: EditorPalette, rhs: EditorPalette) -> Bool { lhs.id == rhs.id }
}

/// Come appare il testo nell'editor. La stringa è sempre quella del file: cambiano solo gli attributi.
enum EditorStyle: Equatable {
    /// Formattato stile Obsidian, sintassi visibile solo sulla riga del cursore.
    case live
    /// Testo grezzo monospaziato con evidenziazione leggera.
    case source
}

/// Editor Markdown nativo: `NSTextView` su TextKit 1, undo di sistema, stili applicati come
/// attributi e ricalcolati solo sui paragrafi modificati.
struct MarkdownEditorView: NSViewRepresentable {
    let document: NoteDocument
    var palette = EditorPalette()
    var style: EditorStyle = .live
    /// ⌘-clic su un link o wikilink.
    var onOpenLink: (LiveLinkTarget) -> Void = { _ in }

    func makeCoordinator() -> Coordinator {
        Coordinator()
    }

    func makeNSView(context: Context) -> NSScrollView {
        let (scrollView, textView) = LiveTextView.makeScrollable()
        textView.isRichText = false
        textView.importsGraphics = false
        textView.allowsUndo = true
        textView.usesFindBar = true
        textView.isIncrementalSearchingEnabled = true
        textView.isAutomaticQuoteSubstitutionEnabled = false
        textView.isAutomaticDashSubstitutionEnabled = false
        textView.isAutomaticTextReplacementEnabled = false
        textView.isAutomaticSpellingCorrectionEnabled = false
        textView.isAutomaticLinkDetectionEnabled = false
        textView.isAutomaticDataDetectionEnabled = false
        textView.smartInsertDeleteEnabled = false
        // La predizione in linea vive nel text storage come testo marcato: farebbe sembrare
        // modificata una nota non toccata e si mescolerebbe al testo ricaricato da disco.
        textView.inlinePredictionType = .no
        textView.setAccessibilityLabel("Testo della nota")
        textView.actions = context.coordinator
        context.coordinator.onOpenLink = onOpenLink
        context.coordinator.attach(textView, document: document, palette: palette, style: style)
        return scrollView
    }

    func updateNSView(_ scrollView: NSScrollView, context: Context) {
        context.coordinator.onOpenLink = onOpenLink
        context.coordinator.update(document: document, palette: palette, style: style)
    }

    static func dismantleNSView(_ scrollView: NSScrollView, coordinator: Coordinator) {
        coordinator.detach()
    }

    @MainActor
    final class Coordinator: NSObject, NSTextViewDelegate, NSTextStorageDelegate, NoteTextBuffer, LiveTextViewActions {
        private(set) weak var textView: LiveTextView?
        private var document: NoteDocument?
        private var palette = EditorPalette()
        private(set) var style: EditorStyle = .live
        private(set) var liveStyler = LiveMarkdownStyler(theme: LiveTheme(palette: EditorPalette()))
        private var isReplacingText = false
        private var isFocused = false
        var onOpenLink: (LiveLinkTarget) -> Void = { _ in }
        /// Undo proprio dell'editor, non quello condiviso della finestra: ricaricando il testo
        /// (cambio nota, ricarica da disco) la cronologia si azzera davvero, anche quando la
        /// vista non è ancora in una finestra; e un ⌘Z non può riapplicare modifiche di
        /// un'altra nota o di un editor ormai chiuso.
        private let textUndoManager = UndoManager()

        static let fontSize: CGFloat = 13
        private var sourceFont: NSFont { .monospacedSystemFont(ofSize: Self.fontSize, weight: .regular) }

        func attach(_ textView: LiveTextView, document: NoteDocument, palette: EditorPalette, style: EditorStyle) {
            self.textView = textView
            self.palette = palette
            self.style = style
            liveStyler = LiveMarkdownStyler(theme: LiveTheme(palette: palette))
            textView.delegate = self
            textView.textStorage?.delegate = self
            configureView()
            bind(document)
        }

        func update(document: NoteDocument, palette: EditorPalette, style: EditorStyle) {
            // Un altro editor può aver preso il documento (es. vista ricreata): si riprende il testo vivo.
            if self.document !== document || !document.isAttached(self) {
                bind(document)
            }
            guard palette != self.palette || style != self.style else { return }
            if palette != self.palette {
                self.palette = palette
                liveStyler.setTheme(LiveTheme(palette: palette))
            }
            self.style = style
            configureView()
            restyleAll()
        }

        func detach() {
            // Prima di sparire (es. passaggio a Lettura) il testo vivo torna al documento;
            // se nel frattempo un altro editor l'ha preso, il documento resta suo.
            document?.detach(self)
            document = nil
        }

        private func bind(_ document: NoteDocument) {
            if let previous = self.document, previous !== document { previous.detach(self) }
            self.document = document
            replaceText(document.attach(self))
        }

        private func configureView() {
            guard let textView else { return }
            textView.backgroundColor = palette.background
            textView.insertionPointColor = palette.text
            // Niente `textView.font`: riscriverebbe il font di tutto il testo; bastano gli attributi.
            textView.textContainerInset = style == .live ? NSSize(width: 28, height: 22) : NSSize(width: 20, height: 18)
            textView.typingAttributes = baseAttributes
        }

        // MARK: - NoteTextBuffer

        var bufferText: String? { textView?.string }

        func replaceBuffer(with text: String) {
            replaceText(text, preservingPosition: true)
        }

        private func replaceText(_ text: String, preservingPosition: Bool = false) {
            guard let textView, let storage = textView.textStorage else { return }
            let selection = textView.selectedRange()
            let clipView = textView.enclosingScrollView?.contentView
            let origin = clipView?.bounds.origin
            isReplacingText = true
            // Una composizione in corso (accenti, IME, predizione) si riferisce al testo vecchio:
            // va scartata prima, altrimenti il sistema la riapplica su intervalli del testo nuovo.
            if textView.hasMarkedText() {
                textView.inputContext?.discardMarkedText()
                textView.unmarkText()
            }
            textView.breakUndoCoalescing()
            // Il testo arriva già con gli attributi: una sola modifica dello storage.
            let styled = NSMutableAttributedString(string: text, attributes: baseAttributes)
            style(styled)
            storage.setAttributedString(styled)
            let length = (textView.string as NSString).length
            if preservingPosition {
                let location = min(selection.location, length)
                textView.setSelectedRange(NSRange(location: location, length: min(selection.length, length - location)))
                if let clipView, let origin {
                    clipView.scroll(to: origin)
                    textView.enclosingScrollView?.reflectScrolledClipView(clipView)
                }
            } else {
                textView.setSelectedRange(NSRange(location: 0, length: 0))
            }
            textUndoManager.removeAllActions()
            isReplacingText = false
            revealSelection()
        }

        // MARK: - Stili

        private var baseAttributes: [NSAttributedString.Key: Any] {
            switch style {
            case .live: liveStyler.theme.base
            case .source: [.font: sourceFont, .foregroundColor: palette.text]
            }
        }

        private func style(_ text: NSMutableAttributedString, hasBaseAttributes: Bool = true) {
            switch style {
            case .live:
                liveStyler.styleAll(text, hasBaseAttributes: hasBaseAttributes)
            case .source:
                Self.highlight(text, in: NSRange(location: 0, length: text.length), palette: palette, baseAttributes: baseAttributes)
            }
        }

        private func restyleAll() {
            guard let storage = textView?.textStorage else { return }
            storage.beginEditing()
            storage.setAttributes(baseAttributes, range: NSRange(location: 0, length: storage.length))
            style(storage)
            storage.endEditing()
            revealSelection()
        }

        /// In Live la sintassi è visibile solo nei paragrafi della selezione, e solo con il focus.
        private func revealSelection() {
            guard style == .live, let textView, let storage = textView.textStorage else { return }
            if isFocused {
                liveStyler.reveal(selection: textView.selectedRange(), in: storage)
            } else {
                liveStyler.clearReveal(in: storage)
            }
        }

        // MARK: - Delegati

        func undoManager(for view: NSTextView) -> UndoManager? {
            textUndoManager
        }

        func textDidChange(_ notification: Notification) {
            guard !isReplacingText, let document, document.isAttached(self) else { return }
            document.markEdited()
        }

        func textViewDidChangeSelection(_ notification: Notification) {
            guard !isReplacingText else { return }
            revealSelection()
        }

        func focusDidChange(_ focused: Bool) {
            isFocused = focused
            guard style == .live, let storage = textView?.textStorage else { return }
            if focused {
                revealSelection()
            } else {
                liveStyler.clearReveal(in: storage)
            }
        }

        nonisolated func textStorage(
            _ textStorage: NSTextStorage,
            didProcessEditing editedMask: NSTextStorageEditActions,
            range editedRange: NSRange,
            changeInLength delta: Int
        ) {
            guard editedMask.contains(.editedCharacters) else { return }
            // Lo storage dell'NSTextView si modifica solo dal main thread.
            nonisolated(unsafe) let storage = textStorage
            MainActor.assumeIsolated {
                guard !isReplacingText else { return }
                switch style {
                case .live:
                    liveStyler.textDidChange(storage, editedRange: editedRange, changeInLength: delta)
                case .source:
                    // +1: con un Invio la riga nuova deve perdere gli attributi di quella da cui nasce.
                    let extended = NSRange(location: editedRange.location, length: min(editedRange.length + 1, storage.length - editedRange.location))
                    let paragraph = (storage.string as NSString).paragraphRange(for: extended)
                    Self.highlight(storage, in: paragraph, palette: palette, baseAttributes: baseAttributes)
                }
            }
        }

        // MARK: - Azioni Live

        func toggleTask(at index: Int) {
            guard let textView, let storage = textView.textStorage,
                  let toggle = LiveMarkdown.taskToggle(in: storage.mutableString, at: index)
            else { return }
            // Una modifica vera di un solo carattere: passa da undo e autosalvataggio.
            guard textView.shouldChangeText(in: toggle.range, replacementString: toggle.replacement) else { return }
            storage.replaceCharacters(in: toggle.range, with: toggle.replacement)
            textView.didChangeText()
        }

        func openLink(_ target: LiveLinkTarget) {
            onOpenLink(target)
        }

        // MARK: - Evidenziazione Sorgente

        private static func highlight(
            _ storage: NSMutableAttributedString,
            in range: NSRange,
            palette: EditorPalette,
            baseAttributes: [NSAttributedString.Key: Any]
        ) {
            guard range.length > 0, NSMaxRange(range) <= storage.length else { return }
            storage.setAttributes(baseAttributes, range: range)
            (storage.string as NSString).enumerateSubstrings(in: range, options: .byParagraphs) { line, lineRange, _, _ in
                guard let line, !line.isEmpty else { return }
                for span in MarkdownHighlighter.spans(in: line) {
                    let target = NSRange(location: lineRange.location + span.range.location, length: span.range.length)
                    storage.addAttributes(attributes(for: span.kind, palette: palette), range: target)
                }
            }
        }

        private static func attributes(for kind: MarkdownHighlighter.Kind, palette: EditorPalette) -> [NSAttributedString.Key: Any] {
            switch kind {
            case .heading(let level):
                let size = fontSize + CGFloat(max(0, 4 - level))
                return [.font: NSFont.monospacedSystemFont(ofSize: size, weight: .bold), .foregroundColor: palette.heading]
            case .wikilink:
                return [.foregroundColor: palette.wikilink]
            case .tag:
                return [.foregroundColor: palette.tag]
            case .inlineCode:
                return [.backgroundColor: palette.codeBackground]
            }
        }
    }
}
