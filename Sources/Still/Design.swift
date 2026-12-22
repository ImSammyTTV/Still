import SwiftUI
import StillCore

extension Color {
    init(hex: String) { self.init(nsColor: NSColor(hex: hex)) }
}

@MainActor func hexColor(_ binding: Binding<String>) -> Binding<Color> {
    Binding(get: { Color(hex: binding.wrappedValue) }, set: { value in
        guard let color = NSColor(value).usingColorSpace(.sRGB) else { return }
        binding.wrappedValue = String(format: "%02X%02X%02X", Int(color.redComponent*255), Int(color.greenComponent*255), Int(color.blueComponent*255))
    })
}
func defaulted<T>(_ binding: Binding<T?>, _ fallback: T) -> Binding<T> { Binding(get: { binding.wrappedValue ?? fallback }, set: { binding.wrappedValue = $0 }) }

/// Still's palette: clean, faintly blue panels over the window background, with the blue of the logo's screen.
enum Studio {
    /// Still blue, a touch lighter in dark mode. The same values as --accent in the Windows and Linux app.
    static let accent = Color(nsColor: NSColor(name: nil) { $0.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua ? NSColor(hex: "2E6AFF") : NSColor(hex: "2563FF") })
    /// Text and glyphs drawn on `accent`: white passes 4.5:1 in both appearances.
    static let onAccent = Color.white
    /// The colours under the logo's lifted corner, for one small highlight per window at most.
    static let sunset = LinearGradient(colors: [Color(hex: "FF3D77"), Color(hex: "FF7A45"), Color(hex: "FFC53D")], startPoint: .leading, endPoint: .trailing)
    /// A large headline, running from the text colour into Still blue.
    static let headline = LinearGradient(stops: [.init(color: .primary, location: 0.45), .init(color: accent, location: 1)], startPoint: .leading, endPoint: .trailing)
    /// Corner radii shared with the Windows and Linux app: controls, cards and floating panels.
    enum Radius { static let control: CGFloat = 8; static let card: CGFloat = 12; static let panel: CGFloat = 16 }
    // Slightly translucent, so the window's glass material (see `glass`) shows through.
    static let paper = Color(nsColor: NSColor(name: nil) { $0.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua ? NSColor(hex: "151925").withAlphaComponent(0.4) : NSColor(hex: "EEF4FF").withAlphaComponent(0.55) })
    static let surface = Color(nsColor: NSColor(name: nil) { $0.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua ? NSColor(hex: "343E5A").withAlphaComponent(0.45) : NSColor(hex: "FFFFFF").withAlphaComponent(0.66) })
    static let heading = Font.system(size: 26, weight: .semibold)

    /// Puts a view on the solid window background. (It used to be see-through glass, but whatever was behind the
    /// window showed through clearly enough to read, which made toolbars and lists hard to use.)
    /// Borderless panels pass a corner radius, since they have no window frame to round them.
    @MainActor static func glass(_ content: NSView, in window: NSWindow, cornerRadius: CGFloat = 0) -> NSView {
        // Only a borderless panel with rounded corners needs a clear window, so its corners stay round.
        if cornerRadius > 0 { window.isOpaque = false; window.backgroundColor = .clear } else { window.isOpaque = true; window.backgroundColor = .windowBackgroundColor }
        let material = NSVisualEffectView()
        material.material = .windowBackground; material.blendingMode = .withinWindow; material.state = .active
        if cornerRadius > 0 { material.wantsLayer = true; material.layer?.cornerRadius = cornerRadius; material.layer?.cornerCurve = .continuous; material.layer?.masksToBounds = true }
        content.translatesAutoresizingMaskIntoConstraints = false
        material.addSubview(content)
        NSLayoutConstraint.activate([content.leadingAnchor.constraint(equalTo: material.leadingAnchor), content.trailingAnchor.constraint(equalTo: material.trailingAnchor),
                                     content.topAnchor.constraint(equalTo: material.topAnchor), content.bottomAnchor.constraint(equalTo: material.bottomAnchor)])
        return material
    }

    /// The logo's own artwork (frame, gaps and curled corner) as a template, so macOS draws it black or white.
    @MainActor static func menuBarIcon() -> NSImage {
        let image = NSImage(named: "MenuBarIcon") ?? NSImage(systemSymbolName: "viewfinder", accessibilityDescription: nil) ?? NSImage()
        image.accessibilityDescription = "Still capture menu"
        image.isTemplate = true
        return image
    }
}
