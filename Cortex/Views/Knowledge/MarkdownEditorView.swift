import AppKit
import SwiftUI

/// Colori dell'evidenziazione nell'editor.
struct EditorPalette {
    /// Identità della palette (id del tema): i colori dinamici chiaro/scuro sono oggetti nuovi
    /// a ogni costruzione e non confrontabili, quindi si confronta questo.
    var id = DesignTokens.system.id
    var text: NSColor = .labelColor
    var heading: NSColor = .labelColor
    var wikilink: NSColor = .linkColor
    var tag: NSColor = .systemPurple
    var codeBackground: NSColor = .quaternaryLabelColor
    var background: NSColor = .textBackgroundColor
}

extension EditorPalette {
    init(tokens: DesignTokens) {
        self.init(
            id: tokens.id,
            text: tokens.colors.ink.nsColor,
            heading: tokens.colors.ink.nsColor,
            wikilink: tokens.colors.wikilinkForeground.nsColor,
            tag: tokens.colors.tagForeground.nsColor,
            codeBackground: tokens.colors.surfaceMuted.nsColor,
            background: tokens.colors.surface.nsColor
        )
    }
}

/// Editor Markdown nativo: `NSTextView` monospaziato, undo di sistema, evidenziazione
/// incrementale (solo il paragrafo modificato).
struct MarkdownEditorView: NSViewRepresentable {
    let document: NoteDocument
    var palette = EditorPalette()

    func makeCoordinator() -> Coordinator {
        Coordinator()
    }

    func makeNSView(context: Context) -> NSScrollView {
        let scrollView = NSTextView.scrollableTextView()
        guard let textView = scrollView.documentView as? NSTextView else { return scrollView }
        textView.isRichText = false
        textView.importsGraphics = false
        textView.allowsUndo = true
        textView.usesFindBar = true
        textView.isIncrementalSearchingEnabled = true
        textView.isAutomaticQuoteSubstitutionEnabled = false
        textView.isAutomaticDashSubstitutionEnabled = false
        textView.isAutomaticTextReplacementEnabled = false
        textView.isAutomaticSpellingCorrectionEnabled = false
        textView.smartInsertDeleteEnabled = false
        // La predizione in linea vive nel text storage come testo marcato: farebbe sembrare
        // modificata una nota non toccata e si mescolerebbe al testo ricaricato da disco.
        textView.inlinePredictionType = .no
        textView.textContainerInset = NSSize(width: 20, height: 18)
        textView.setAccessibilityLabel("Testo della nota")
        context.coordinator.attach(textView, document: document, palette: palette)
        return scrollView
    }

    func updateNSView(_ scrollView: NSScrollView, context: Context) {
        context.coordinator.update(document: document, palette: palette)
    }

    static func dismantleNSView(_ scrollView: NSScrollView, coordinator: Coordinator) {
        coordinator.detach()
    }

    @MainActor
    final class Coordinator: NSObject, NSTextViewDelegate, NSTextStorageDelegate, NoteTextBuffer {
        private weak var textView: NSTextView?
        private var document: NoteDocument?
        private var palette = EditorPalette()
        private var isReplacingText = false
        /// Undo proprio dell'editor, non quello condiviso della finestra: ricaricando il testo
        /// (cambio nota, ricarica da disco) la cronologia si azzera davvero, anche quando la
        /// vista non è ancora in una finestra; e un ⌘Z non può riapplicare modifiche di
        /// un'altra nota o di un editor ormai chiuso.
        private let textUndoManager = UndoManager()

        static let fontSize: CGFloat = 13
        private var baseFont: NSFont { .monospacedSystemFont(ofSize: Self.fontSize, weight: .regular) }

        func attach(_ textView: NSTextView, document: NoteDocument, palette: EditorPalette) {
            self.textView = textView
            self.palette = palette
            textView.delegate = self
            textView.textStorage?.delegate = self
            textView.font = baseFont
            textView.backgroundColor = palette.background
            textView.typingAttributes = baseAttributes
            bind(document)
        }

        func update(document: NoteDocument, palette: EditorPalette) {
            // Un altro editor può aver preso il documento (es. vista ricreata): si riprende il testo vivo.
            if self.document !== document || !document.isAttached(self) {
                bind(document)
            }
            if palette != self.palette {
                self.palette = palette
                textView?.backgroundColor = palette.background
                textView?.typingAttributes = baseAttributes
                highlightAll()
            }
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

        // MARK: - NoteTextBuffer

        var bufferText: String? { textView?.string }

        func replaceBuffer(with text: String) {
            replaceText(text, preservingPosition: true)
        }

        private func replaceText(_ text: String, preservingPosition: Bool = false) {
            guard let textView else { return }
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
            textView.string = text
            highlightAll()
            if preservingPosition {
                let length = (textView.string as NSString).length
                let location = min(selection.location, length)
                textView.setSelectedRange(NSRange(location: location, length: min(selection.length, length - location)))
                if let clipView, let origin {
                    clipView.scroll(to: origin)
                    textView.enclosingScrollView?.reflectScrolledClipView(clipView)
                }
            }
            textUndoManager.removeAllActions()
            isReplacingText = false
        }

        // MARK: - Delegati

        func undoManager(for view: NSTextView) -> UndoManager? {
            textUndoManager
        }

        func textDidChange(_ notification: Notification) {
            guard !isReplacingText, let document, document.isAttached(self) else { return }
            document.markEdited()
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
                // +1: con un Invio la riga nuova deve perdere gli attributi di quella da cui nasce.
                let extended = NSRange(location: editedRange.location, length: min(editedRange.length + 1, storage.length - editedRange.location))
                let paragraph = (storage.string as NSString).paragraphRange(for: extended)
                Self.highlight(storage, in: paragraph, palette: palette, baseAttributes: baseAttributes)
            }
        }

        // MARK: - Evidenziazione

        private var baseAttributes: [NSAttributedString.Key: Any] {
            [.font: baseFont, .foregroundColor: palette.text]
        }

        private func highlightAll() {
            guard let storage = textView?.textStorage else { return }
            storage.beginEditing()
            Self.highlight(storage, in: NSRange(location: 0, length: storage.length), palette: palette, baseAttributes: baseAttributes)
            storage.endEditing()
        }

        private static func highlight(
            _ storage: NSTextStorage,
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

extension EditorPalette: Equatable {
    /// Solo per id: evita di ricolorare tutta la nota a ogni aggiornamento della vista.
    static func == (lhs: EditorPalette, rhs: EditorPalette) -> Bool { lhs.id == rhs.id }
}
