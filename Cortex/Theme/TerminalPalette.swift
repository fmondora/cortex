import AppKit

/// Colore sRGB opaco, componenti 0…1.
struct RGBColor: Hashable, Sendable {
    var red: Double
    var green: Double
    var blue: Double

    init(red: Double, green: Double, blue: Double) {
        self.red = red
        self.green = green
        self.blue = blue
    }

    /// «#RRGGBB».
    init(hex: UInt32) {
        red = Double((hex >> 16) & 0xFF) / 255
        green = Double((hex >> 8) & 0xFF) / 255
        blue = Double(hex & 0xFF) / 255
    }

    /// `self` con opacità `alpha` sopra `background`.
    func blended(over background: RGBColor, alpha: Double) -> RGBColor {
        RGBColor(
            red: red * alpha + background.red * (1 - alpha),
            green: green * alpha + background.green * (1 - alpha),
            blue: blue * alpha + background.blue * (1 - alpha)
        )
    }

    /// Luminanza relativa WCAG.
    var luminance: Double {
        func channel(_ value: Double) -> Double {
            value <= 0.03928 ? value / 12.92 : pow((value + 0.055) / 1.055, 2.4)
        }
        return 0.2126 * channel(red) + 0.7152 * channel(green) + 0.0722 * channel(blue)
    }

    /// Rapporto di contrasto WCAG (1…21).
    func contrast(with other: RGBColor) -> Double {
        let (light, dark) = luminance > other.luminance ? (luminance, other.luminance) : (other.luminance, luminance)
        return (light + 0.05) / (dark + 0.05)
    }

    var nsColor: NSColor { NSColor(srgbRed: red, green: green, blue: blue, alpha: 1) }
}

/// Colori del terminale dai token del tema: sfondo `surface`, testo `ink`, cursore `accent`,
/// selezione `accent` al 30% sullo sfondo, più una palette ANSI a 16 colori scelta per essere
/// leggibile sul chiaro e sullo scuro (contrasto ≥ 3:1 per i colori del testo, verificato da
/// un test). Funzione pura dell'aspetto: il cambio di tema o di chiaro/scuro la ricalcola.
struct TerminalPalette: Equatable, Sendable {
    var background: RGBColor
    var foreground: RGBColor
    var cursor: RGBColor
    var selection: RGBColor
    /// 0–7 normali, 8–15 brillanti.
    var ansi: [RGBColor]

    static let selectionAlpha = 0.3

    static func make(tokens: DesignTokens, dark: Bool) -> TerminalPalette {
        let background = resolve(tokens.colors.surface, dark: dark, over: dark ? RGBColor(hex: 0x1E1E1E) : RGBColor(hex: 0xFFFFFF))
        let foreground = resolve(tokens.colors.ink, dark: dark, over: background)
        let accent = resolve(tokens.colors.accent, dark: dark, over: background)
        return TerminalPalette(
            background: background,
            foreground: foreground,
            cursor: accent,
            selection: accent.blended(over: background, alpha: selectionAlpha),
            ansi: (dark ? darkANSI : lightANSI).map(RGBColor.init(hex:))
        )
    }

    /// Colore del token nell'aspetto dato, reso opaco sopra `background` (i colori di sistema
    /// come `labelColor` hanno un'opacità propria).
    static func resolve(_ token: ColorToken, dark: Bool, over background: RGBColor) -> RGBColor {
        let appearance = NSAppearance(named: dark ? .darkAqua : .aqua)
        var components: (r: CGFloat, g: CGFloat, b: CGFloat, a: CGFloat) = (0, 0, 0, 1)
        let resolve = {
            guard let color = token.nsColor.usingColorSpace(.sRGB) else { return }
            components = (color.redComponent, color.greenComponent, color.blueComponent, color.alphaComponent)
        }
        if let appearance { appearance.performAsCurrentDrawingAppearance(resolve) } else { resolve() }
        let color = RGBColor(red: components.r, green: components.g, blue: components.b)
        return components.a < 1 ? color.blended(over: background, alpha: components.a) : color
    }

    static let lightANSI: [UInt32] = [
        0x1F1F1F, 0xC4262E, 0x2E7D32, 0x8A6200, 0x1F5FBF, 0xA23DAD, 0x00798C, 0x6B6B6B,
        0x5C5C5C, 0xD7333A, 0x37893B, 0x956B00, 0x3373D6, 0xB045BB, 0x0A8597, 0x7E7E7E,
    ]

    static let darkANSI: [UInt32] = [
        0x3B3B3B, 0xF0605A, 0x6CC66A, 0xE5C15C, 0x5C9DFF, 0xD17ADB, 0x4FC1D1, 0xCFCFCF,
        0x8A8A8A, 0xFF7B72, 0x8BE08A, 0xF5D77A, 0x82B5FF, 0xE39BEA, 0x74D7E3, 0xFFFFFF,
    ]
}
