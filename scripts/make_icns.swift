import AppKit
import CoreGraphics
import Foundation
import ImageIO
import SwiftUI
import UniformTypeIdentifiers

func loadCGImage(at url: URL) throws -> CGImage {
    guard let src = CGImageSourceCreateWithURL(url as CFURL, nil),
          let cg = CGImageSourceCreateImageAtIndex(src, 0, nil) else {
        throw NSError(domain: "MakeIcns", code: 1, userInfo: [NSLocalizedDescriptionKey: "Impossible de charger l'image source: \(url.path)"])
    }
    return cg
}

func makeMasterSquircleIcon(source: CGImage) throws -> CGImage {
    let dim = 1024
    let cs = CGColorSpaceCreateDeviceRGB()
    let bitmapInfo = CGImageAlphaInfo.premultipliedLast.rawValue
    guard let ctx = CGContext(
        data: nil,
        width: dim,
        height: dim,
        bitsPerComponent: 8,
        bytesPerRow: dim * 4,
        space: cs,
        bitmapInfo: bitmapInfo
    ) else {
        throw NSError(domain: "MakeIcns", code: 2, userInfo: [NSLocalizedDescriptionKey: "Impossible de créer le contexte 1024x1024"])
    }

    ctx.interpolationQuality = .high
    ctx.setAllowsAntialiasing(true)
    ctx.setShouldAntialias(true)

    let box = CGRect(x: 100, y: 100, width: 824, height: 824)
    let squirclePath = RoundedRectangle(cornerRadius: 185, style: .continuous)
        .path(in: box)
        .cgPath

    // 1. Ombre portée standard macOS Big Sur / Sequoia
    ctx.saveGState()
    ctx.setShadow(
        offset: CGSize(width: 0, height: -12),
        blur: 20,
        color: CGColor(red: 0, green: 0, blue: 0, alpha: 0.36)
    )
    ctx.addPath(squirclePath)
    ctx.setFillColor(CGColor(red: 0.055, green: 0.063, blue: 0.102, alpha: 1.0))
    ctx.fillPath()
    ctx.restoreGState()

    // 2. Découpe squircle + dessin plein cadre de l'icône Nano Banana
    ctx.saveGState()
    ctx.addPath(squirclePath)
    ctx.clip()

    let srcW = CGFloat(source.width)
    let srcH = CGFloat(source.height)
    let scale = max(box.width / srcW, box.height / srcH)
    let drawW = srcW * scale
    let drawH = srcH * scale
    let drawRect = CGRect(
        x: box.midX - drawW / 2.0,
        y: box.midY - drawH / 2.0,
        width: drawW,
        height: drawH
    )
    ctx.draw(source, in: drawRect)

    // 3. Liseré intérieur subtil (1.5 px effectif) pour l'éclat titane/verre
    ctx.addPath(squirclePath)
    ctx.setStrokeColor(CGColor(red: 1.0, green: 1.0, blue: 1.0, alpha: 0.16))
    ctx.setLineWidth(3.0)
    ctx.strokePath()
    ctx.restoreGState()

    guard let out = ctx.makeImage() else {
        throw NSError(domain: "MakeIcns", code: 3, userInfo: [NSLocalizedDescriptionKey: "Impossible de finaliser l'image squircle"])
    }
    return out
}

func resize(_ image: CGImage, to size: Int) throws -> CGImage {
    if image.width == size && image.height == size {
        return image
    }
    let cs = CGColorSpaceCreateDeviceRGB()
    let bitmapInfo = CGImageAlphaInfo.premultipliedLast.rawValue
    guard let ctx = CGContext(
        data: nil,
        width: size,
        height: size,
        bitsPerComponent: 8,
        bytesPerRow: size * 4,
        space: cs,
        bitmapInfo: bitmapInfo
    ) else {
        throw NSError(domain: "MakeIcns", code: 4, userInfo: [NSLocalizedDescriptionKey: "Contexte \(size)x\(size) impossible"])
    }
    ctx.interpolationQuality = .high
    ctx.setAllowsAntialiasing(true)
    ctx.setShouldAntialias(true)
    ctx.draw(image, in: CGRect(x: 0, y: 0, width: size, height: size))
    guard let out = ctx.makeImage() else {
        throw NSError(domain: "MakeIcns", code: 5, userInfo: [NSLocalizedDescriptionKey: "Redimensionnement \(size)x\(size) impossible"])
    }
    return out
}

func writePNG(_ image: CGImage, to url: URL) throws {
    guard let dest = CGImageDestinationCreateWithURL(url as CFURL, UTType.png.identifier as CFString, 1, nil) else {
        throw NSError(domain: "MakeIcns", code: 6, userInfo: [NSLocalizedDescriptionKey: "Destination PNG impossible: \(url.path)"])
    }
    CGImageDestinationAddImage(dest, image, nil)
    if !CGImageDestinationFinalize(dest) {
        throw NSError(domain: "MakeIcns", code: 7, userInfo: [NSLocalizedDescriptionKey: "Écriture PNG échouée: \(url.path)"])
    }
}

let args = CommandLine.arguments
guard args.count >= 4 else {
    fputs("Usage: swift make_icns.swift <source_icon> <app_resources_dir> <brand_out_dir>\n", stderr)
    exit(2)
}

let sourceURL = URL(fileURLWithPath: args[1])
let resourcesDir = URL(fileURLWithPath: args[2], isDirectory: true)
let brandDir = URL(fileURLWithPath: args[3], isDirectory: true)

let fm = FileManager.default
try fm.createDirectory(at: resourcesDir, withIntermediateDirectories: true)
try fm.createDirectory(at: brandDir, withIntermediateDirectories: true)

let srcCG = try loadCGImage(at: sourceURL)
let master = try makeMasterSquircleIcon(source: srcCG)

let masterBrandURL = brandDir.appendingPathComponent("KOINO-labstudio-icon-1024.png")
try writePNG(master, to: masterBrandURL)

let brandIcon256 = try resize(master, to: 256)
let appBrandIconURL = resourcesDir.appendingPathComponent("BrandIcon.png")
try writePNG(brandIcon256, to: appBrandIconURL)

let tempIconset = fm.temporaryDirectory.appendingPathComponent("KOINO-AppIcon-\(ProcessInfo.processInfo.processIdentifier).iconset", isDirectory: true)
try? fm.removeItem(at: tempIconset)
try fm.createDirectory(at: tempIconset, withIntermediateDirectories: true)
defer { try? fm.removeItem(at: tempIconset) }

let entries: [(String, Int)] = [
    ("icon_16x16.png", 16),
    ("icon_16x16@2x.png", 32),
    ("icon_32x32.png", 32),
    ("icon_32x32@2x.png", 64),
    ("icon_128x128.png", 128),
    ("icon_128x128@2x.png", 256),
    ("icon_256x256.png", 256),
    ("icon_256x256@2x.png", 512),
    ("icon_512x512.png", 512),
    ("icon_512x512@2x.png", 1024)
]

for (filename, px) in entries {
    let resized = try resize(master, to: px)
    try writePNG(resized, to: tempIconset.appendingPathComponent(filename))
}

let icnsURL = resourcesDir.appendingPathComponent("AppIcon.icns")
try? fm.removeItem(at: icnsURL)

let proc = Process()
proc.executableURL = URL(fileURLWithPath: "/usr/bin/iconutil")
proc.arguments = ["-c", "icns", tempIconset.path, "-o", icnsURL.path]
let errPipe = Pipe()
proc.standardError = errPipe
try proc.run()
proc.waitUntilExit()

if proc.terminationStatus != 0 {
    let msg = String(data: errPipe.fileHandleForReading.readDataToEndOfFile(), encoding: .utf8) ?? ""
    fputs("iconutil failed: \(msg)\n", stderr)
    exit(1)
}

print("ICNS_OK -> \(icnsURL.path)")
print("BRAND_ICON_1024 -> \(masterBrandURL.path)")
print("APP_BRAND_ICON -> \(appBrandIconURL.path)")
