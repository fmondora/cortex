import AppKit
import SwiftUI

/// Token del design system: solo valori (colori, tipografia, spaziature, raggi), nessun asset.
/// Si decodifica da JSON; le chiavi assenti prendono il valore del tema «Sistema macOS».
struct DesignTokens: Codable, Hashable, Sendable, Identifiable {
    var id: String
    var name: String
    var colors: Colors
    var typography: Typography
    /// Scala delle spaziature, dalla più piccola (es. 4, 8, 12, 16…).
    var spacing: [Double]
    var radii: Radii

    // MARK: - Colori

    struct Colors: Hashable, Sendable {
        var accent: ColorToken
        var surface: ColorToken
        var surfaceMuted: ColorToken
        var ink: ColorToken
        var ink2: ColorToken
        var ink3: ColorToken
        var rule: ColorToken
        var success: ColorToken
        var warning: ColorToken
        var danger: ColorToken
        var info: ColorToken
        var tagBackground: ColorToken
        var tagForeground: ColorToken
        var wikilinkForeground: ColorToken
        var badgeBackground: ColorToken
        var badgeForeground: ColorToken

        static let keys: [String] = [
            "accent", "surface", "surfaceMuted", "ink", "ink2", "ink3", "rule",
            "success", "warning", "danger", "info",
            "tagBackground", "tagForeground", "wikilinkForeground", "badgeBackground", "badgeForeground",
        ]

        // Immutabile dopo l'inizializzazione.
        nonisolated(unsafe) private static let paths: [String: WritableKeyPath<Colors, ColorToken>] = [
            "accent": \.accent, "surface": \.surface, "surfaceMuted": \.surfaceMuted,
            "ink": \.ink, "ink2": \.ink2, "ink3": \.ink3, "rule": \.rule,
            "success": \.success, "warning": \.warning, "danger": \.danger, "info": \.info,
            "tagBackground": \.tagBackground, "tagForeground": \.tagForeground,
            "wikilinkForeground": \.wikilinkForeground,
            "badgeBackground": \.badgeBackground, "badgeForeground": \.badgeForeground,
        ]

        subscript(key: String) -> ColorToken? {
            get { Self.paths[key].map { self[keyPath: $0] } }
            set { if let path = Self.paths[key], let newValue { self[keyPath: path] = newValue } }
        }
    }

    // MARK: - Tipografia

    struct Typography: Codable, Hashable, Sendable {
        /// Famiglia preferita (es. «Roboto»), usata solo se installata: niente font nel bundle.
        var family: String?
        /// Alternative in ordine, se `family` manca (es. «Helvetica Neue»). Poi il font di sistema.
        var fallbackFamilies: [String]?
        var title: FontToken
        var h1: FontToken
        var h2: FontToken
        var h3: FontToken
        var body: FontToken
        var small: FontToken
        var caption: FontToken
        /// Intestazioni di sezione. `nil` = stile nativo delle liste.
        var eyebrow: FontToken?
    }

    struct Radii: Codable, Hashable, Sendable {
        var xs: Double
        var sm: Double
        var md: Double
        var lg: Double
        var pill: Double
    }

    /// Spaziatura per indice (1 = la più piccola), con fallback sull'ultima disponibile.
    func space(_ step: Int) -> CGFloat {
        guard !spacing.isEmpty else { return CGFloat(4 * step) }
        return CGFloat(spacing[min(max(step, 1), spacing.count) - 1])
    }
}

// MARK: - Colore

/// Valore di colore: esadecimale «#RRGGBB» (o «#RRGGBBAA») oppure colore di sistema «system:nome».
enum ColorValue: Hashable, Sendable {
    case rgb(red: Double, green: Double, blue: Double, alpha: Double)
    case system(String)

    /// Colori di sistema ammessi (mappati su colori semantici di AppKit/SwiftUI).
    static let systemNames: Set<String> = [
        "accent", "primary", "secondary", "tertiary", "quaternary", "separator", "link",
        "windowBackground", "controlBackground", "textBackground", "underPageBackground",
        "red", "orange", "yellow", "green", "mint", "teal", "cyan", "blue", "indigo", "purple",
        "pink", "brown", "gray", "white", "black", "clear",
    ]

    init?(string raw: String) {
        let value = raw.trimmingCharacters(in: .whitespaces)
        if value.hasPrefix("system:") {
            let name = String(value.dropFirst("system:".count))
            guard Self.systemNames.contains(name) else { return nil }
            self = .system(name)
            return
        }
        guard value.hasPrefix("#") else { return nil }
        let hex = value.dropFirst()
        guard hex.count == 6 || hex.count == 8, let number = UInt64(hex, radix: 16) else { return nil }
        let hasAlpha = hex.count == 8
        let rgb = hasAlpha ? number >> 8 : number
        self = .rgb(
            red: Double((rgb >> 16) & 0xFF) / 255,
            green: Double((rgb >> 8) & 0xFF) / 255,
            blue: Double(rgb & 0xFF) / 255,
            alpha: hasAlpha ? Double(number & 0xFF) / 255 : 1
        )
    }

    var string: String {
        switch self {
        case .system(let name): return "system:\(name)"
        case .rgb(let red, let green, let blue, let alpha):
            let components = [red, green, blue] + (alpha < 1 ? [alpha] : [])
            return "#" + components.map { String(format: "%02x", Int(($0 * 255).rounded())) }.joined()
        }
    }

    var nsColor: NSColor {
        switch self {
        case .rgb(let red, let green, let blue, let alpha):
            return NSColor(srgbRed: red, green: green, blue: blue, alpha: alpha)
        case .system(let name):
            return Self.systemNSColor(name)
        }
    }

    /// Stile SwiftUI: per primary/secondary/tertiary/quaternary e accent si usano gli stili
    /// gerarchici e `Color.accentColor`, così il tema «Sistema macOS» resta identico al look nativo.
    var shapeStyle: AnyShapeStyle {
        guard case .system(let name) = self else { return AnyShapeStyle(Color(nsColor: nsColor)) }
        switch name {
        case "primary": return AnyShapeStyle(.primary)
        case "secondary": return AnyShapeStyle(.secondary)
        case "tertiary": return AnyShapeStyle(.tertiary)
        case "quaternary": return AnyShapeStyle(.quaternary)
        default: return AnyShapeStyle(swiftUIColor)
        }
    }

    var swiftUIColor: Color {
        guard case .system(let name) = self else { return Color(nsColor: nsColor) }
        switch name {
        case "accent": return .accentColor
        case "primary": return .primary
        case "secondary": return .secondary
        case "red": return .red
        case "orange": return .orange
        case "yellow": return .yellow
        case "green": return .green
        case "mint": return .mint
        case "teal": return .teal
        case "cyan": return .cyan
        case "blue": return .blue
        case "indigo": return .indigo
        case "purple": return .purple
        case "pink": return .pink
        case "brown": return .brown
        case "gray": return .gray
        case "white": return .white
        case "black": return .black
        case "clear": return .clear
        default: return Color(nsColor: nsColor)
        }
    }

    private static func systemNSColor(_ name: String) -> NSColor {
        switch name {
        case "accent": .controlAccentColor
        case "primary": .labelColor
        case "secondary": .secondaryLabelColor
        case "tertiary": .tertiaryLabelColor
        case "quaternary": .quaternaryLabelColor
        case "separator": .separatorColor
        case "link": .linkColor
        case "windowBackground": .windowBackgroundColor
        case "controlBackground": .controlBackgroundColor
        case "textBackground": .textBackgroundColor
        case "underPageBackground": .underPageBackgroundColor
        case "red": .systemRed
        case "orange": .systemOrange
        case "yellow": .systemYellow
        case "green": .systemGreen
        case "mint": .systemMint
        case "teal": .systemTeal
        case "cyan": .systemCyan
        case "blue": .systemBlue
        case "indigo": .systemIndigo
        case "purple": .systemPurple
        case "pink": .systemPink
        case "brown": .systemBrown
        case "gray": .systemGray
        case "white": .white
        case "black": .black
        default: .clear
        }
    }
}

/// Colore con variante chiara e (opzionale) scura, più un'opacità opzionale.
/// In JSON: `"#3065ab"` oppure `{ "light": "#3065ab", "dark": "#63bbe8", "opacity": 0.12 }`.
struct ColorToken: Hashable, Sendable {
    var light: ColorValue
    var dark: ColorValue?
    var opacity: Double?

    init(_ light: ColorValue, dark: ColorValue? = nil, opacity: Double? = nil) {
        self.light = light
        self.dark = dark
        self.opacity = opacity
    }

    static func system(_ name: String, opacity: Double? = nil) -> ColorToken {
        ColorToken(.system(name), opacity: opacity)
    }

    /// Stile per `foregroundStyle`/`fill`/`background`, con eventuale opacità aggiuntiva.
    func style(opacity extra: Double = 1) -> AnyShapeStyle {
        let total = (opacity ?? 1) * extra
        let base: AnyShapeStyle = dark == nil ? light.shapeStyle : AnyShapeStyle(Color(nsColor: nsColor(includingOpacity: false)))
        return total < 1 ? AnyShapeStyle(base.opacity(total)) : base
    }

    /// Colore SwiftUI (per `tint`).
    var color: Color {
        let base = dark == nil ? light.swiftUIColor : Color(nsColor: nsColor(includingOpacity: false))
        return (opacity ?? 1) < 1 ? base.opacity(opacity ?? 1) : base
    }

    /// Colore AppKit dinamico (chiaro/scuro), per l'editor.
    var nsColor: NSColor { nsColor(includingOpacity: true) }

    private func nsColor(includingOpacity: Bool) -> NSColor {
        let lightColor = light.nsColor
        var color = lightColor
        if let dark {
            let darkColor = dark.nsColor
            // Il provider gira su qualunque thread: cattura solo valori immutabili.
            nonisolated(unsafe) let pair = (lightColor, darkColor)
            color = NSColor(name: nil) { appearance in
                appearance.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua ? pair.1 : pair.0
            }
        }
        if includingOpacity, let opacity, opacity < 1 {
            color = color.withAlphaComponent(color.alphaComponent * opacity)
        }
        return color
    }
}

extension ColorToken: Codable {
    private enum CodingKeys: String, CodingKey { case light, dark, opacity }

    init(from decoder: Decoder) throws {
        if let single = try? decoder.singleValueContainer(), let raw = try? single.decode(String.self) {
            self.init(try Self.parse(raw, decoder: decoder))
            return
        }
        let container = try decoder.container(keyedBy: CodingKeys.self)
        let light = try Self.parse(container.decode(String.self, forKey: .light), decoder: decoder)
        let dark = try container.decodeIfPresent(String.self, forKey: .dark).map { try Self.parse($0, decoder: decoder) }
        let opacity = try container.decodeIfPresent(Double.self, forKey: .opacity)
        if let opacity, !(0...1).contains(opacity) {
            throw ThemeError.invalidValue(path: Self.path(decoder) + ".opacity", value: String(opacity), expected: "un numero tra 0 e 1")
        }
        self.init(light, dark: dark, opacity: opacity)
    }

    func encode(to encoder: Encoder) throws {
        if dark == nil, opacity == nil {
            var single = encoder.singleValueContainer()
            try single.encode(light.string)
            return
        }
        var container = encoder.container(keyedBy: CodingKeys.self)
        try container.encode(light.string, forKey: .light)
        try container.encodeIfPresent(dark?.string, forKey: .dark)
        try container.encodeIfPresent(opacity, forKey: .opacity)
    }

    private static func parse(_ raw: String, decoder: Decoder) throws -> ColorValue {
        guard let value = ColorValue(string: raw) else {
            throw ThemeError.invalidValue(
                path: path(decoder),
                value: raw,
                expected: "un colore «#RRGGBB» o «system:nome»"
            )
        }
        return value
    }

    private static func path(_ decoder: Decoder) -> String {
        decoder.codingPath.map(\.stringValue).joined(separator: ".")
    }
}

extension DesignTokens.Colors: Codable {
    init(from decoder: Decoder) throws {
        let raw = try [String: ColorToken](from: decoder)
        // Chiavi sconosciute = probabile refuso: meglio dirlo che ignorarle in silenzio.
        if let unknown = raw.keys.sorted().first(where: { !Self.keys.contains($0) }) {
            throw ThemeError.unknownKey(path: "colors.\(unknown)")
        }
        self = DesignTokens.system.colors
        for (key, token) in raw { self[key] = token }
    }

    func encode(to encoder: Encoder) throws {
        var dictionary: [String: ColorToken] = [:]
        for key in Self.keys { dictionary[key] = self[key] }
        try dictionary.encode(to: encoder)
    }
}

// MARK: - Font

/// Voce della scala tipografica. Con `size` si usa una dimensione fissa (famiglia del tema o
/// sistema); senza, lo stile di testo di sistema (`textStyle`), come fa il tema «Sistema macOS».
struct FontToken: Codable, Hashable, Sendable {
    var textStyle: String?
    var size: Double?
    /// «regular», «medium», «semibold», «bold», oppure «400», «700»…
    var weight: String?
    var uppercase: Bool?
    /// Spaziatura fra le lettere in em (0.08 = 8% della dimensione).
    var tracking: Double?

    static let textStyles: Set<String> = [
        "largeTitle", "title", "title2", "title3", "headline", "subheadline", "body", "callout", "footnote", "caption", "caption2",
    ]

    var resolvedWeight: Font.Weight? {
        switch weight?.lowercased() {
        case nil: nil
        case "ultralight", "100": .ultraLight
        case "thin", "200": .thin
        case "light", "300": .light
        case "regular", "normal", "400": .regular
        case "medium", "500": .medium
        case "semibold", "600": .semibold
        case "bold", "700": .bold
        case "heavy", "800": .heavy
        case "black", "900": .black
        default: nil
        }
    }

    var swiftUITextStyle: Font.TextStyle {
        switch textStyle {
        case "largeTitle": .largeTitle
        case "title": .title
        case "title2": .title2
        case "title3": .title3
        case "headline": .headline
        case "subheadline": .subheadline
        case "callout": .callout
        case "footnote": .footnote
        case "caption": .caption
        case "caption2": .caption2
        default: .body
        }
    }

    func font(family: String?) -> Font {
        let base: Font
        if let size {
            base = family.map { Font.custom($0, fixedSize: size) } ?? .system(size: size)
        } else if let family {
            base = .custom(family, size: NSFont.preferredFont(forTextStyle: nsTextStyle).pointSize, relativeTo: swiftUITextStyle)
        } else {
            base = .system(swiftUITextStyle)
        }
        return resolvedWeight.map { base.weight($0) } ?? base
    }

    /// Spaziatura fra lettere in punti.
    func kerning(defaultSize: Double = 13) -> CGFloat {
        CGFloat((tracking ?? 0) * (size ?? defaultSize))
    }

    private var nsTextStyle: NSFont.TextStyle {
        switch textStyle {
        case "largeTitle": .largeTitle
        case "title": .title1
        case "title2": .title2
        case "title3": .title3
        case "headline": .headline
        case "subheadline": .subheadline
        case "callout": .callout
        case "footnote": .footnote
        case "caption": .caption1
        case "caption2": .caption2
        default: .body
        }
    }
}

extension DesignTokens.Typography {
    enum Role { case title, h1, h2, h3, body, small, caption }

    func token(_ role: Role) -> FontToken {
        switch role {
        case .title: title
        case .h1: h1
        case .h2: h2
        case .h3: h3
        case .body: body
        case .small: small
        case .caption: caption
        }
    }

    /// Prima famiglia installata fra `family` e `fallbackFamilies`; `nil` = font di sistema.
    var installedFamily: String? {
        ([family] + (fallbackFamilies ?? []).map(Optional.some))
            .compactMap { $0 }
            .first { InstalledFonts.families.contains($0) }
    }

    func font(_ role: Role) -> Font {
        token(role).font(family: installedFamily)
    }
}

/// Famiglie installate, lette una volta sola.
enum InstalledFonts {
    static let families: Set<String> = Set(NSFontManager.shared.availableFontFamilies)
}

// MARK: - Decodifica parziale di tipografia e raggi

extension DesignTokens.Typography {
    private enum CodingKeys: String, CodingKey {
        case family, fallbackFamilies, title, h1, h2, h3, body, small, caption, eyebrow
    }

    /// Le voci assenti prendono quelle di «Sistema macOS», come per i colori.
    init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        let fallback = DesignTokens.system.typography
        family = try container.decodeIfPresent(String.self, forKey: .family)
        fallbackFamilies = try container.decodeIfPresent([String].self, forKey: .fallbackFamilies)
        title = try container.decodeIfPresent(FontToken.self, forKey: .title) ?? fallback.title
        h1 = try container.decodeIfPresent(FontToken.self, forKey: .h1) ?? fallback.h1
        h2 = try container.decodeIfPresent(FontToken.self, forKey: .h2) ?? fallback.h2
        h3 = try container.decodeIfPresent(FontToken.self, forKey: .h3) ?? fallback.h3
        body = try container.decodeIfPresent(FontToken.self, forKey: .body) ?? fallback.body
        small = try container.decodeIfPresent(FontToken.self, forKey: .small) ?? fallback.small
        caption = try container.decodeIfPresent(FontToken.self, forKey: .caption) ?? fallback.caption
        eyebrow = try container.decodeIfPresent(FontToken.self, forKey: .eyebrow)
    }
}

extension DesignTokens.Radii {
    private enum CodingKeys: String, CodingKey { case xs, sm, md, lg, pill }

    init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        let fallback = DesignTokens.system.radii
        xs = try container.decodeIfPresent(Double.self, forKey: .xs) ?? fallback.xs
        sm = try container.decodeIfPresent(Double.self, forKey: .sm) ?? fallback.sm
        md = try container.decodeIfPresent(Double.self, forKey: .md) ?? fallback.md
        lg = try container.decodeIfPresent(Double.self, forKey: .lg) ?? fallback.lg
        pill = try container.decodeIfPresent(Double.self, forKey: .pill) ?? fallback.pill
    }
}

// MARK: - Errori

enum ThemeError: LocalizedError, Equatable {
    case notJSON(String)
    case missingKey(path: String)
    case unknownKey(path: String)
    case invalidValue(path: String, value: String, expected: String)
    case reservedID(String)

    var errorDescription: String? {
        switch self {
        case .notJSON(let detail):
            "Il file non è un JSON valido: \(detail)"
        case .missingKey(let path):
            "Manca la chiave «\(path)»."
        case .unknownKey(let path):
            "Chiave sconosciuta «\(path)»: controlla che non sia un refuso."
        case .invalidValue(let path, let value, let expected):
            "Valore non valido per «\(path)»: «\(value)». Atteso \(expected)."
        case .reservedID(let id):
            "L'id «\(id)» appartiene a un tema incluso in Cortex: scegline un altro."
        }
    }
}

// MARK: - Decodifica con fallback

extension DesignTokens {
    private enum CodingKeys: String, CodingKey { case id, name, colors, typography, spacing, radii }

    init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        let fallback = DesignTokens.system
        id = try container.decode(String.self, forKey: .id)
        name = try container.decode(String.self, forKey: .name)
        colors = try container.decodeIfPresent(Colors.self, forKey: .colors) ?? fallback.colors
        typography = try container.decodeIfPresent(Typography.self, forKey: .typography) ?? fallback.typography
        spacing = try container.decodeIfPresent([Double].self, forKey: .spacing) ?? fallback.spacing
        radii = try container.decodeIfPresent(Radii.self, forKey: .radii) ?? fallback.radii

        let trimmedID = id.trimmingCharacters(in: .whitespaces)
        guard !trimmedID.isEmpty,
              trimmedID.allSatisfy({ $0.isLetter || $0.isNumber || $0 == "-" || $0 == "_" })
        else {
            throw ThemeError.invalidValue(path: "id", value: id, expected: "lettere, cifre, «-» o «_»")
        }
        for (role, token) in [("title", typography.title), ("h1", typography.h1), ("h2", typography.h2),
                              ("h3", typography.h3), ("body", typography.body), ("small", typography.small),
                              ("caption", typography.caption), ("eyebrow", typography.eyebrow)] {
            guard let token else { continue }
            if let style = token.textStyle, !FontToken.textStyles.contains(style) {
                throw ThemeError.invalidValue(path: "typography.\(role).textStyle", value: style, expected: "uno stile di testo di sistema (es. «body»)")
            }
            if token.weight != nil, token.resolvedWeight == nil {
                throw ThemeError.invalidValue(path: "typography.\(role).weight", value: token.weight ?? "", expected: "«regular», «bold» o un peso CSS (400, 700…)")
            }
            if let size = token.size, !(6...96).contains(size) {
                throw ThemeError.invalidValue(path: "typography.\(role).size", value: String(size), expected: "una dimensione tra 6 e 96 punti")
            }
        }
    }

    /// Decodifica con messaggi d'errore in italiano (percorso della chiave e valore atteso).
    static func decode(_ data: Data) throws -> DesignTokens {
        do {
            return try JSONDecoder().decode(DesignTokens.self, from: data)
        } catch let error as ThemeError {
            throw error
        } catch let DecodingError.keyNotFound(key, context) {
            throw ThemeError.missingKey(path: (context.codingPath + [key]).map(\.stringValue).joined(separator: "."))
        } catch let DecodingError.typeMismatch(_, context) {
            throw ThemeError.invalidValue(
                path: context.codingPath.map(\.stringValue).joined(separator: "."),
                value: "tipo errato",
                expected: "il tipo previsto dallo schema"
            )
        } catch let DecodingError.valueNotFound(_, context) {
            throw ThemeError.missingKey(path: context.codingPath.map(\.stringValue).joined(separator: "."))
        } catch let DecodingError.dataCorrupted(context) {
            if let underlying = context.underlyingError as? ThemeError { throw underlying }
            let detail = (context.underlyingError as NSError?)?.localizedDescription ?? context.debugDescription
            throw ThemeError.notJSON(detail)
        }
    }
}

// MARK: - Tema di sistema (default)

extension DesignTokens {
    /// «Sistema macOS»: colori semantici e stili di testo di sistema, cioè il look nativo.
    /// Deve coincidere con `theme-system.json` (verificato da un test). È anche il fallback
    /// per le chiavi assenti nei temi personalizzati.
    static let system = DesignTokens(
        id: "system",
        name: "Sistema macOS",
        colors: Colors(
            accent: .system("accent"),
            surface: .system("textBackground"),
            surfaceMuted: .system("quaternary", opacity: 0.5),
            ink: .system("primary"),
            ink2: .system("secondary"),
            ink3: .system("tertiary"),
            rule: .system("separator"),
            success: .system("green"),
            warning: .system("orange"),
            danger: .system("red"),
            info: .system("blue"),
            tagBackground: .system("purple", opacity: 0.12),
            tagForeground: .system("purple"),
            wikilinkForeground: .system("link"),
            badgeBackground: .system("quaternary", opacity: 0.6),
            badgeForeground: .system("secondary")
        ),
        typography: Typography(
            family: nil,
            fallbackFamilies: nil,
            title: FontToken(textStyle: "largeTitle", weight: "semibold"),
            h1: FontToken(textStyle: "title", weight: "bold"),
            h2: FontToken(textStyle: "title2", weight: "semibold"),
            h3: FontToken(textStyle: "title3", weight: "semibold"),
            body: FontToken(textStyle: "body"),
            small: FontToken(textStyle: "callout"),
            caption: FontToken(textStyle: "caption"),
            eyebrow: nil
        ),
        spacing: [4, 8, 12, 16, 20, 24, 32, 48, 64],
        radii: Radii(xs: 3, sm: 6, md: 10, lg: 16, pill: 999)
    )
}

extension EnvironmentValues {
    @Entry var designTokens: DesignTokens = .system
}
