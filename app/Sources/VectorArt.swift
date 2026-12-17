import AppKit
import SwiftUI

@MainActor
private enum BrandAssetsCache {
    static func loadResource(named name: String) -> NSImage? {
        if let url = Bundle.main.url(forResource: name, withExtension: "png"),
           let img = NSImage(contentsOf: url) {
            return img
        }
        let devURL = URL(fileURLWithPath: FileManager.default.currentDirectoryPath)
            .appendingPathComponent("app/Resources/\(name).png")
        if FileManager.default.fileExists(atPath: devURL.path),
           let img = NSImage(contentsOf: devURL) {
            return img
        }
        return nil
    }

    static let brandIcon: NSImage? = loadResource(named: "BrandIcon")
    static let brandLogo: NSImage? = loadResource(named: "BrandLogo")
}

struct StudioBrandIconView: View {
    @Environment(\.colorScheme) private var scheme
    var size: CGFloat = 26

    var body: some View {
        Group {
            if let img = BrandAssetsCache.brandIcon {
                Image(nsImage: img)
                    .resizable()
                    .interpolation(.high)
                    .aspectRatio(contentMode: .fit)
            } else {
                Image(systemName: "cube.transparent.fill")
                    .font(.system(size: size * 0.77, weight: .semibold))
                    .foregroundStyle(StudioPalette.accent(scheme))
            }
        }
        .frame(width: size, height: size)
        .accessibilityHidden(true)
    }
}

struct StudioBrandLogoBanner: View {
    @Environment(\.colorScheme) private var scheme

    var body: some View {
        Group {
            if let img = BrandAssetsCache.brandLogo {
                Image(nsImage: img)
                    .resizable()
                    .interpolation(.high)
                    .aspectRatio(contentMode: .fit)
                    .clipShape(RoundedRectangle(cornerRadius: 14, style: .continuous))
            } else {
                HStack(spacing: 10) {
                    StudioBrandIconView(size: 40)
                    Text("KOINO labstudio")
                        .font(.system(size: 24, weight: .bold))
                }
            }
        }
        .overlay(
            RoundedRectangle(cornerRadius: 14, style: .continuous)
                .strokeBorder(StudioPalette.border(scheme), lineWidth: 1)
        )
    }
}

struct DotGridPattern: View {
    var isLight: Bool

    var body: some View {
        Canvas { context, size in
            var path = Path()
            for x in stride(from: 8.0, to: size.width, by: 16.0) {
                for y in stride(from: 8.0, to: size.height, by: 16.0) {
                    path.addEllipse(in: CGRect(x: x, y: y, width: 1.4, height: 1.4))
                }
            }
            context.fill(
                path,
                with: .color(isLight ? StudioPalette.hex(0x21211F).opacity(0.18) : Color.white.opacity(0.13))
            )
        }
        .accessibilityHidden(true)
    }
}

struct ProcessorArtwork: View {
    var gpuLabel: String
    var isLight: Bool
    var isActive: Bool = true
    var isWorking: Bool = false

    var body: some View {
        Canvas { ctx, size in
            let k = min(size.width / 240.0, size.height / 180.0)
            ctx.translateBy(x: size.width / 2.0, y: size.height / 2.0)
            ctx.scaleBy(x: k, y: k)

            func point(_ a: Double, _ b: Double, _ y: Double) -> CGPoint {
                CGPoint(x: (a - b) * 0.5, y: (a + b) * 0.247 + y)
            }
            func line(_ p: CGPoint, _ q: CGPoint, _ c: Color, _ w: Double) {
                ctx.stroke(Path { $0.move(to: p); $0.addLine(to: q) }, with: .color(c), lineWidth: w)
            }

            let hot: Color = isLight ? StudioPalette.warmOrange : (isActive ? StudioPalette.lavender : StudioPalette.hex(0x8889A0))
            let metal = isLight ? StudioPalette.hex(0x52514D) : StudioPalette.hex(0x676480)
            let baseInk = isLight ? StudioPalette.hex(0xF5F4F0) : StudioPalette.hex(0x101115)
            let deep = isLight ? StudioPalette.hex(0x23221F) : StudioPalette.hex(0x1C1735)

            func tile(_ r: Double, _ y: Double, _ thick: Double, _ colors: [Color], _ border: Color) {
                let top = point(-r, -r, y)
                let left = point(-r, r, y)
                let bottom = point(r, r, y)
                let right = point(r, -r, y)
                func shape(_ pts: [CGPoint]) -> Path {
                    Path { p in p.addLines(pts); p.closeSubpath() }
                }
                let side = shape([left, bottom, right, point(r, -r, y + thick), point(r, r, y + thick), point(-r, r, y + thick)])
                ctx.fill(side, with: .linearGradient(Gradient(colors: colors), startPoint: left, endPoint: right))
                ctx.stroke(side, with: .color(border.opacity(0.8)), lineWidth: 0.65)
                let face = shape([top, left, bottom, right])
                ctx.fill(face, with: .linearGradient(Gradient(colors: colors), startPoint: top, endPoint: bottom))
                ctx.stroke(face, with: .color(border), lineWidth: 1.2)
            }

            let board = [deep, metal, deep]
            tile(110, 17, 7, board, metal)
            for i in stride(from: -94.0, through: 94.0, by: 5.0) {
                for s in [-1.0, 1.0] {
                    line(point(i, 107 * s, 17), point(i, 92 * s, 17), hot, 1.8)
                    line(point(107 * s, i, 17), point(92 * s, i, 17), hot, 1.8)
                }
            }
            tile(92, 3, 10, [deep, metal, deep], isLight ? .white : hot)
            let neon: [Color] = if isLight {
                [StudioPalette.hex(0xFFC389), StudioPalette.warmOrange, StudioPalette.hex(0xF74500)]
            } else if isWorking {
                [StudioPalette.mint, StudioPalette.hex(0xF0DAFF), StudioPalette.lavender]
            } else if isActive {
                [StudioPalette.hex(0x8074FF), StudioPalette.hex(0xEFCEFF), StudioPalette.hex(0x8566FF)]
            } else {
                [StudioPalette.hex(0x404252), StudioPalette.hex(0x63667A), StudioPalette.hex(0x404252)]
            }
            tile(91, -3, 5, neon, hot)
            tile(91, -14, 11, board, isLight ? StudioPalette.hex(0xAAA9A3) : StudioPalette.hex(0xD4C8FF))
            tile(81, -16, 2, [deep, baseInk, deep], metal)
            tile(67, -23, 6, neon, .white.opacity(0.8))
            tile(67, -30, 7, isLight ? neon : (isActive ? [StudioPalette.hex(0x9A87FF), StudioPalette.hex(0x5942C2), StudioPalette.hex(0x392778)] : board), .white.opacity(0.82))

            ctx.translateBy(x: 0, y: -30)
            ctx.concatenate(CGAffineTransform(a: 0.92, b: 0.454, c: -0.92, d: 0.454, tx: 0, ty: 0))
            let txt = Text(gpuLabel).font(.system(size: 32, weight: .black, design: .rounded)).foregroundStyle(Color.white)
            ctx.draw(ctx.resolve(txt), at: .zero, anchor: .center)
        }
        .accessibilityHidden(true)
    }
}

struct GatewayLinksArtwork: View {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    var isLight: Bool
    var isActive: Bool
    var isWorking: Bool = false

    var body: some View {
        TimelineView(.animation(minimumInterval: isWorking ? 1.0 / 20.0 : (isActive ? 1.0 / 12.0 : 1.0), paused: reduceMotion || (!isActive && !isWorking))) { tl in
            Canvas { c, size in
                let raw = tl.date.timeIntervalSinceReferenceDate * (isWorking ? 0.85 : 0.25)
                let phase = reduceMotion ? 0.5 : (raw - floor(raw))
                let w = size.width
                let h = size.height / 2.0
                let spans: [(Double, Double)] = [
                    (w * 0.16, w * 0.39),
                    (w * 0.61, w * 0.84),
                ]
                let lineColor: Color = if isLight {
                    StudioPalette.warmOrange
                } else if isWorking {
                    StudioPalette.mint
                } else if isActive {
                    StudioPalette.lavender
                } else {
                    StudioPalette.hex(0x6D6E80)
                }

                for (a, b) in spans {
                    for j in -8...8 {
                        let t = Double(j) / 8.0
                        let path = Path { p in
                            p.move(to: CGPoint(x: a, y: h + 5.0 * t))
                            p.addCurve(
                                to: CGPoint(x: b, y: h + 20.0 * t),
                                control1: CGPoint(x: a + 55.0, y: h - 60.0 * t),
                                control2: CGPoint(x: b - 55.0, y: h + 65.0 * t)
                            )
                        }
                        let alpha = j == 0 ? (isActive ? 0.95 : 0.45) : (isActive ? 0.36 : 0.14)
                        c.stroke(path, with: .color(lineColor.opacity(alpha)), lineWidth: j == 0 ? 1.7 : 0.85)
                    }
                    let stops: [Double] = isWorking ? [phase, (phase + 0.5).truncatingRemainder(dividingBy: 1.0)] : (isActive ? [0.18 + phase * 0.65] : [0.5])
                    for u in stops {
                        let clampedU = min(max(u.truncatingRemainder(dividingBy: 1.0), 0.1), 0.9)
                        let p = CGPoint(x: a + (b - a) * clampedU, y: h)
                        c.fill(Path(ellipseIn: CGRect(x: p.x - 6, y: h - 6, width: 12, height: 12)), with: .color(lineColor.opacity(isActive ? 0.25 : 0.12)))
                        c.fill(Path(ellipseIn: CGRect(x: p.x - 2.6, y: h - 2.6, width: 5.2, height: 5.2)), with: .color(isLight ? StudioPalette.warmOrange : Color.white))
                    }
                }
            }
        }
        .accessibilityHidden(true)
    }
}
