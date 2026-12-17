import SwiftUI

enum StudioPalette {
    static func hex(_ rgb: Int) -> Color {
        Color(
            red: Double((rgb >> 16) & 255) / 255.0,
            green: Double((rgb >> 8) & 255) / 255.0,
            blue: Double(rgb & 255) / 255.0
        )
    }

    static let lavender = hex(0xBDAAFF)
    static let mint = hex(0x67E1BD)
    static let amber = hex(0xFFBE70)
    static let coral = hex(0xFF978C)
    static let skyBlue = hex(0x8EC9FF)
    static let warmOrange = hex(0xFF6123)

    static func canvas(_ scheme: ColorScheme) -> Color {
        scheme == .light ? hex(0xF5F4F0) : hex(0x101115)
    }

    static func surface(_ scheme: ColorScheme) -> Color {
        scheme == .light ? Color.white : hex(0x191A20)
    }

    static func elevated(_ scheme: ColorScheme) -> Color {
        scheme == .light ? hex(0xECEAE2) : hex(0x24252C)
    }

    static func controlField(_ scheme: ColorScheme) -> Color {
        scheme == .light ? hex(0xFFFFFF) : hex(0x202126)
    }

    static func inkPrimary(_ scheme: ColorScheme) -> Color {
        scheme == .light ? hex(0x21211F) : Color.white
    }

    static func inkSecondary(_ scheme: ColorScheme) -> Color {
        scheme == .light ? hex(0x5E5E58) : hex(0xA6A7B6)
    }

    static func border(_ scheme: ColorScheme) -> Color {
        scheme == .light ? hex(0x21211F).opacity(0.14) : Color.white.opacity(0.10)
    }

    static func accent(_ scheme: ColorScheme) -> Color {
        scheme == .light ? warmOrange : lavender
    }

    static func successInk(_ scheme: ColorScheme) -> Color {
        scheme == .light ? hex(0x0E7A5B) : mint
    }

    static func warningInk(_ scheme: ColorScheme) -> Color {
        scheme == .light ? hex(0xA65A00) : amber
    }

    static func failureInk(_ scheme: ColorScheme) -> Color {
        scheme == .light ? hex(0xC62828) : coral
    }

    static func linkInk(_ scheme: ColorScheme) -> Color {
        scheme == .light ? hex(0x1D5FB8) : skyBlue
    }
}

struct StudioPlateModifier: ViewModifier {
    @Environment(\.colorScheme) private var scheme
    var backgroundColor: Color?
    var borderColor: Color?
    var cornerRadius: CGFloat = 12

    func body(content: Content) -> some View {
        let shape = RoundedRectangle(cornerRadius: cornerRadius, style: .continuous)
        content
            .background(backgroundColor ?? StudioPalette.surface(scheme), in: shape)
            .overlay(shape.strokeBorder(borderColor ?? StudioPalette.border(scheme), lineWidth: 1))
    }
}

extension View {
    func studioPlate(
        _ backgroundColor: Color? = nil,
        border: Color? = nil,
        radius: CGFloat = 12
    ) -> some View {
        modifier(StudioPlateModifier(backgroundColor: backgroundColor, borderColor: border, cornerRadius: radius))
    }
}

struct StudioStatusPill: View {
    let text: String
    let color: Color

    var body: some View {
        HStack(spacing: 7) {
            Circle()
                .fill(color)
                .frame(width: 7, height: 7)
            Text(text)
                .font(.system(size: 12.5, weight: .semibold))
                .foregroundStyle(color)
        }
        .padding(.horizontal, 11)
        .padding(.vertical, 5)
        .background(color.opacity(0.14), in: Capsule())
        .overlay(Capsule().strokeBorder(color.opacity(0.28), lineWidth: 1))
    }
}

struct StudioPrimaryButtonStyle: ButtonStyle {
    @Environment(\.colorScheme) private var scheme
    var prominent: Bool = false

    func makeBody(configuration: Configuration) -> some View {
        let bg = prominent ? StudioPalette.accent(scheme) : StudioPalette.elevated(scheme)
        let fg: Color = prominent ? (scheme == .light ? .white : StudioPalette.hex(0x101115)) : StudioPalette.inkPrimary(scheme)
        configuration.label
            .font(.system(size: 13, weight: .semibold))
            .foregroundStyle(fg)
            .padding(.horizontal, 14)
            .frame(height: 34)
            .background(bg.opacity(configuration.isPressed ? 0.85 : 1.0), in: RoundedRectangle(cornerRadius: 9, style: .continuous))
            .overlay(
                RoundedRectangle(cornerRadius: 9, style: .continuous)
                    .strokeBorder(prominent ? Color.clear : StudioPalette.border(scheme), lineWidth: 1)
            )
    }
}

struct StudioDangerButtonStyle: ButtonStyle {
    @Environment(\.colorScheme) private var scheme

    func makeBody(configuration: Configuration) -> some View {
        let ink = StudioPalette.failureInk(scheme)
        configuration.label
            .font(.system(size: 13, weight: .semibold))
            .foregroundStyle(ink)
            .padding(.horizontal, 14)
            .frame(height: 34)
            .background(ink.opacity(configuration.isPressed ? 0.24 : 0.14), in: RoundedRectangle(cornerRadius: 9, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: 9, style: .continuous).strokeBorder(ink.opacity(0.35), lineWidth: 1))
    }
}

struct StudioRule: View {
    @Environment(\.colorScheme) private var scheme
    var body: some View {
        Rectangle()
            .fill(StudioPalette.border(scheme))
            .frame(height: 1)
    }
}
