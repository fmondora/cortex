import SwiftUI

/// Un pulsante di una barra d'azioni adattiva: etichetta completa, breve e icona, più tooltip e
/// testo VoiceOver sempre completi (anche quando a schermo resta solo l'icona).
struct BarAction: Identifiable {
    enum Role: Equatable {
        case normal
        case destructive
        /// Azione principale: stile prominente e Invio; non perde mai l'etichetta.
        case primary
    }

    /// Gruppo della barra: su due righe le azioni di gestione stanno sopra, le decisioni
    /// (distruttive e principale) sotto, allineate a destra.
    enum Group: Equatable {
        case manage
        case decide
    }

    let id: String
    let title: String
    let shortTitle: String
    let systemImage: String
    let help: String
    let accessibilityLabel: String
    var accessibilityHint: String?
    var role: Role = .normal
    var group: Group = .manage
    var isEnabled = true
    var action: @MainActor () -> Void
}

/// Forme della barra, dalla più ricca alla più compatta.
enum ActionBarVariant: Int, CaseIterable, Comparable, Sendable {
    /// Tutte le etichette complete su una riga.
    case row
    /// Etichette complete su due righe (gestione sopra, decisioni sotto).
    case twoRows
    /// Icona + etichetta breve su una riga.
    case compact
    /// Solo icone, tranne l'azione principale che tiene icona + etichetta breve.
    case iconOnly

    static func < (lhs: Self, rhs: Self) -> Bool { lhs.rawValue < rhs.rawValue }
}

/// Scelta della forma della barra: funzioni pure, testabili senza viste.
enum ActionBarLayout {
    /// La prima forma (in ordine di ricchezza) la cui larghezza ideale misurata sta in
    /// `available`. Se nessuna sta, la più compatta. Le forme non ancora misurate si saltano.
    static func variant(available: CGFloat, idealWidths: [ActionBarVariant: CGFloat]) -> ActionBarVariant {
        for variant in ActionBarVariant.allCases {
            if let width = idealWidths[variant], width <= available + 0.5 { return variant }
        }
        return .iconOnly
    }

    /// Righe della forma: una sola, oppure gestione sopra e decisioni sotto (righe vuote omesse).
    static func rows(for variant: ActionBarVariant, actions: [BarAction]) -> [[BarAction]] {
        guard variant == .twoRows else { return [actions] }
        return [actions.filter { $0.group == .manage }, actions.filter { $0.group == .decide }].filter { !$0.isEmpty }
    }

    enum LabelForm: Equatable {
        case full
        case iconAndShort
        case icon
    }

    /// Come si mostra l'etichetta di `action` nella forma data.
    static func labelForm(of action: BarAction, in variant: ActionBarVariant) -> LabelForm {
        switch variant {
        case .row, .twoRows: .full
        case .compact: .iconAndShort
        case .iconOnly: action.role == .primary ? .iconAndShort : .icon
        }
    }
}

extension EnvironmentValues {
    /// Osservatore delle scelte di layout delle barre d'azione (per i test sul layout dell'app intera).
    @Entry var actionBarLayoutObserver: (@MainActor (ActionBarVariant, CGFloat, [ActionBarVariant: CGFloat]) -> Void)?
}

/// Barra di pulsanti che non tronca mai le etichette: misura la larghezza ideale di ogni forma
/// (copie nascoste, a dimensione fissa) e mostra la più ricca che sta nello spazio disponibile.
struct AdaptiveActionBar: View {
    let actions: [BarAction]
    /// L'azione primaria risponde a Invio. Falso quando nella stessa vista c'è un campo di
    /// testo il cui Invio non deve far scattare l'azione (es. il messaggio per l'agente).
    var bindsDefaultAction = true
    /// Per i test: notifica la forma scelta e le larghezze misurate.
    var onLayout: (@MainActor (ActionBarVariant, CGFloat, [ActionBarVariant: CGFloat]) -> Void)?

    @Environment(\.actionBarLayoutObserver) private var observer
    @State private var available: CGFloat?
    @State private var widths: [ActionBarVariant: CGFloat] = [:]

    private var isMeasured: Bool { available != nil && widths.count == ActionBarVariant.allCases.count }

    private var chosen: ActionBarVariant {
        ActionBarLayout.variant(available: available ?? 0, idealWidths: widths)
    }

    var body: some View {
        bar(chosen, measuring: false)
            .frame(maxWidth: .infinity, alignment: .leading)
            // Finché non si conoscono le misure (primo passaggio di layout) non si mostra nulla.
            .opacity(isMeasured ? 1 : 0)
            .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { width in
                available = width
                report()
            }
            .background(alignment: .topLeading) {
                ZStack(alignment: .topLeading) {
                    ForEach(ActionBarVariant.allCases, id: \.self) { variant in
                        bar(variant, measuring: true)
                            .fixedSize()
                            .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { width in
                                widths[variant] = width
                                report()
                            }
                    }
                }
                .hidden()
                .allowsHitTesting(false)
                .accessibilityHidden(true)
            }
    }

    private func report() {
        guard isMeasured, let available else { return }
        onLayout?(chosen, available, widths)
        observer?(chosen, available, widths)
    }

    @ViewBuilder
    private func bar(_ variant: ActionBarVariant, measuring: Bool) -> some View {
        let rows = ActionBarLayout.rows(for: variant, actions: actions)
        VStack(alignment: .leading, spacing: 8) {
            ForEach(Array(rows.enumerated()), id: \.offset) { _, row in
                HStack(spacing: 8) {
                    let manage = row.filter { $0.group == .manage }
                    let decide = row.filter { $0.group == .decide }
                    ForEach(manage) { button($0, variant: variant, measuring: measuring) }
                    if !decide.isEmpty {
                        if measuring { Spacer().frame(width: 8) } else { Spacer(minLength: 8) }
                        ForEach(decide) { button($0, variant: variant, measuring: measuring) }
                    }
                }
            }
        }
    }

    @ViewBuilder
    private func button(_ action: BarAction, variant: ActionBarVariant, measuring: Bool) -> some View {
        let base = Button(role: action.role == .destructive ? .destructive : nil) {
            action.action()
        } label: {
            label(action, form: ActionBarLayout.labelForm(of: action, in: variant))
        }
        .help(action.help)
        .accessibilityLabel(action.accessibilityLabel)
        .accessibilityHint(action.accessibilityHint ?? "")
        .disabled(!action.isEnabled)

        if action.role == .primary {
            if measuring || !bindsDefaultAction {
                base.buttonStyle(.borderedProminent)
            } else {
                // Solo la copia visibile risponde a Invio.
                base.buttonStyle(.borderedProminent).keyboardShortcut(.defaultAction)
            }
        } else {
            base
        }
    }

    @ViewBuilder
    private func label(_ action: BarAction, form: ActionBarLayout.LabelForm) -> some View {
        switch form {
        case .full:
            Text(action.title).lineLimit(1).fixedSize()
        case .iconAndShort:
            Label(action.shortTitle, systemImage: action.systemImage).labelStyle(.titleAndIcon).lineLimit(1).fixedSize()
        case .icon:
            Label(action.title, systemImage: action.systemImage).labelStyle(.iconOnly).fixedSize()
        }
    }
}
