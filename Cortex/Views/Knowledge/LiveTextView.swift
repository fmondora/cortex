import AppKit

/// Link aperto con ⌘-clic nell'editor Live.
enum LiveLinkTarget: Equatable {
    case wikilink(String)
    case url(String)
}

@MainActor
protocol LiveTextViewActions: AnyObject {
    /// Clic su una casella: `index` è il carattere da alternare.
    func toggleTask(at index: Int)
    func openLink(_ target: LiveLinkTarget)
    /// L'editor ha preso o perso il focus (la sintassi si rivela solo con il focus).
    func focusDidChange(_ focused: Bool)
}

/// NSTextView su TextKit 1 (layout manager esplicito): hit-test dei glifi affidabile per le
/// caselle, decorazioni disegnate dal layout manager, layout non contiguo per le note grandi.
final class LiveTextView: NSTextView {
    weak var actions: LiveTextViewActions?

    /// Vista di testo con il proprio storage, layout manager e contenitore, dentro uno scroll.
    static func makeScrollable() -> (NSScrollView, LiveTextView) {
        let storage = NSTextStorage()
        let layoutManager = LiveLayoutManager()
        layoutManager.allowsNonContiguousLayout = true
        // Niente impaginazione nei tempi morti: si impagina solo ciò che si vede (o si cerca).
        layoutManager.backgroundLayoutEnabled = false
        storage.addLayoutManager(layoutManager)
        let container = NSTextContainer(size: NSSize(width: 0, height: CGFloat.greatestFiniteMagnitude))
        container.widthTracksTextView = true
        layoutManager.addTextContainer(container)

        let textView = LiveTextView(frame: NSRect(x: 0, y: 0, width: 600, height: 400), textContainer: container)
        textView.minSize = NSSize(width: 0, height: 0)
        textView.maxSize = NSSize(width: CGFloat.greatestFiniteMagnitude, height: CGFloat.greatestFiniteMagnitude)
        textView.isVerticallyResizable = true
        textView.isHorizontallyResizable = false
        textView.autoresizingMask = [.width]

        let scrollView = NSScrollView()
        scrollView.hasVerticalScroller = true
        scrollView.drawsBackground = false
        scrollView.documentView = textView
        return (scrollView, textView)
    }

    /// Carattere sotto il punto, solo se il punto cade davvero sul suo glifo.
    func characterIndex(at point: NSPoint) -> Int? {
        guard let layoutManager, let textContainer else { return nil }
        let local = NSPoint(x: point.x - textContainerOrigin.x, y: point.y - textContainerOrigin.y)
        var fraction: CGFloat = 0
        let glyph = layoutManager.glyphIndex(for: local, in: textContainer, fractionOfDistanceThroughGlyph: &fraction)
        guard glyph < layoutManager.numberOfGlyphs else { return nil }
        let rect = layoutManager.boundingRect(forGlyphRange: NSRange(location: glyph, length: 1), in: textContainer)
        guard rect.insetBy(dx: -2, dy: -2).contains(local) else { return nil }
        return layoutManager.characterIndexForGlyph(at: glyph)
    }

    override func becomeFirstResponder() -> Bool {
        let accepted = super.becomeFirstResponder()
        if accepted { actions?.focusDidChange(true) }
        return accepted
    }

    override func resignFirstResponder() -> Bool {
        let accepted = super.resignFirstResponder()
        if accepted { actions?.focusDidChange(false) }
        return accepted
    }

    override func mouseDown(with event: NSEvent) {
        let point = convert(event.locationInWindow, from: nil)
        if let actions, let storage = textStorage, let index = characterIndex(at: point), index < storage.length {
            // La casella si ricava da dove sta *adesso* l'attributo (che segue il testo), non
            // dall'indice salvato quando la riga è stata stilizzata: una modifica in un paragrafo
            // precedente lo rende vecchio. «[ ]» → il carattere centrale.
            var box = NSRange()
            let line = (storage.string as NSString).paragraphRange(for: NSRange(location: index, length: 0))
            if storage.attribute(.liveTask, at: index, longestEffectiveRange: &box, in: line) != nil {
                actions.toggleTask(at: box.location + 1)
                return
            }
            if event.modifierFlags.contains(.command) {
                if let target = storage.attribute(.liveWikilink, at: index, effectiveRange: nil) as? String {
                    actions.openLink(.wikilink(target))
                    return
                }
                if let url = storage.attribute(.liveLink, at: index, effectiveRange: nil) as? String {
                    actions.openLink(.url(url))
                    return
                }
            }
        }
        super.mouseDown(with: event)
    }
}

/// Disegna dietro al testo le decorazioni della modalità Live (`.liveDecoration`).
final class LiveLayoutManager: NSLayoutManager {
    override func drawBackground(forGlyphRange glyphsToShow: NSRange, at origin: NSPoint) {
        super.drawBackground(forGlyphRange: glyphsToShow, at: origin)
        guard let storage = textStorage, let container = textContainers.first else { return }
        let characters = characterRange(forGlyphRange: glyphsToShow, actualGlyphRange: nil)
        storage.enumerateAttribute(.liveDecoration, in: characters) { value, range, _ in
            guard let decoration = value as? LiveDecoration else { return }
            let glyphs = glyphRange(forCharacterRange: range, actualCharacterRange: nil)
            draw(decoration, glyphs: glyphs, in: container, origin: origin)
        }
    }

    private func draw(_ decoration: LiveDecoration, glyphs: NSRange, in container: NSTextContainer, origin: NSPoint) {
        decoration.color.setFill()
        switch decoration.kind {
        case .codeBlock:
            enumerateLineFragments(forGlyphRange: glyphs) { rect, _, _, _, _ in
                var fill = rect.offsetBy(dx: origin.x, dy: origin.y)
                fill.size.width = container.size.width - container.lineFragmentPadding
                NSBezierPath(rect: fill).fill()
            }
        case .quoteBar:
            enumerateLineFragments(forGlyphRange: glyphs) { rect, _, _, _, _ in
                let bar = NSRect(x: origin.x + rect.minX + container.lineFragmentPadding, y: origin.y + rect.minY, width: 3, height: rect.height)
                NSBezierPath(roundedRect: bar, xRadius: 1.5, yRadius: 1.5).fill()
            }
        case .rule:
            enumerateLineFragments(forGlyphRange: glyphs) { rect, used, _, _, _ in
                let line = NSRect(x: origin.x + rect.minX + container.lineFragmentPadding, y: origin.y + used.midY, width: container.size.width - 2 * container.lineFragmentPadding, height: 1)
                NSBezierPath(rect: line).fill()
            }
        case .chip:
            enumerateEnclosingRects(forGlyphRange: glyphs, withinSelectedGlyphRange: NSRange(location: NSNotFound, length: 0), in: container) { rect, _ in
                let chip = rect.offsetBy(dx: origin.x, dy: origin.y).insetBy(dx: -2, dy: 1)
                NSBezierPath(roundedRect: chip, xRadius: 4, yRadius: 4).fill()
            }
        case .bullet:
            let rect = boundingRect(forGlyphRange: glyphs, in: container).offsetBy(dx: origin.x, dy: origin.y)
            let size: CGFloat = 5
            let dot = NSRect(x: rect.midX - size / 2, y: rect.midY - size / 2 + 2, width: size, height: size)
            NSBezierPath(ovalIn: dot).fill()
        case .checkbox, .checkboxChecked:
            let rect = boundingRect(forGlyphRange: glyphs, in: container).offsetBy(dx: origin.x, dy: origin.y)
            let side = min(rect.height - 6, 13)
            let box = NSRect(x: rect.minX, y: rect.midY - side / 2 + 1, width: side, height: side)
            let path = NSBezierPath(roundedRect: box, xRadius: 3, yRadius: 3)
            if decoration.kind == .checkboxChecked {
                path.fill()
                let check = NSBezierPath()
                check.move(to: NSPoint(x: box.minX + side * 0.25, y: box.midY))
                check.line(to: NSPoint(x: box.minX + side * 0.43, y: box.maxY - side * 0.27))
                check.line(to: NSPoint(x: box.maxX - side * 0.22, y: box.minY + side * 0.27))
                check.lineWidth = 1.8
                check.lineCapStyle = .round
                check.lineJoinStyle = .round
                NSColor.white.setStroke()
                check.stroke()
            } else {
                decoration.color.setStroke()
                path.lineWidth = 1.2
                path.stroke()
            }
        }
    }
}
