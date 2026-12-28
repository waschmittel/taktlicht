import AppKit
import Foundation

/// Generates Taktlicht's macOS app icon (`AppIcon.icns`) and System Settings Screen Saver picker
/// thumbnails (`thumbnail.png`, `thumbnail@2x.png`) from the canonical `assets/icon.png` artwork.
/// Usage: make-assets <output-dir> [source-icon-png]

guard CommandLine.arguments.count >= 2 else {
    fputs("Usage: make-assets <output-dir> [source-icon-png]\n", stderr)
    exit(1)
}
let outDir = URL(fileURLWithPath: CommandLine.arguments[1], isDirectory: true)
let sourcePath = CommandLine.arguments.count >= 3 ? CommandLine.arguments[2] : "assets/icon.png"

guard let sourceImage = NSImage(contentsOfFile: sourcePath),
      let sourceCG = sourceImage.cgImage(forProposedRect: nil, context: nil, hints: nil) else {
    fputs("Error: could not load source icon at \(sourcePath)\n", stderr)
    exit(1)
}

try FileManager.default.createDirectory(at: outDir, withIntermediateDirectories: true)

func saveIconPNG(size: Int, to url: URL) throws {
    let cs = CGColorSpaceCreateDeviceRGB()
    guard let ctx = CGContext(
        data: nil,
        width: size,
        height: size,
        bitsPerComponent: 8,
        bytesPerRow: size * 4,
        space: cs,
        bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
    ) else {
        throw NSError(domain: "TaktlichtAssets", code: 1)
    }
    ctx.interpolationQuality = .high
    ctx.draw(sourceCG, in: CGRect(x: 0, y: 0, width: size, height: size))
    guard let cgImage = ctx.makeImage() else {
        throw NSError(domain: "TaktlichtAssets", code: 2)
    }
    let rep = NSBitmapImageRep(cgImage: cgImage)
    guard let data = rep.representation(using: .png, properties: [:]) else {
        throw NSError(domain: "TaktlichtAssets", code: 3)
    }
    try data.write(to: url)
}

func saveThumbnailPNG(width: Int, height: Int, to url: URL) throws {
    let cs = CGColorSpaceCreateDeviceRGB()
    guard let ctx = CGContext(
        data: nil,
        width: width,
        height: height,
        bitsPerComponent: 8,
        bytesPerRow: width * 4,
        space: cs,
        bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
    ) else {
        throw NSError(domain: "TaktlichtAssets", code: 4)
    }
    // Pure #000000 OLED background with centered Taktlicht icon
    ctx.setFillColor(CGColor(red: 0, green: 0, blue: 0, alpha: 1))
    ctx.fill(CGRect(x: 0, y: 0, width: width, height: height))

    let side = CGFloat(min(width, height)) * 0.92
    let x = (CGFloat(width) - side) * 0.5
    let y = (CGFloat(height) - side) * 0.5
    ctx.interpolationQuality = .high
    ctx.draw(sourceCG, in: CGRect(x: x, y: y, width: side, height: side))

    guard let cgImage = ctx.makeImage() else {
        throw NSError(domain: "TaktlichtAssets", code: 5)
    }
    let rep = NSBitmapImageRep(cgImage: cgImage)
    guard let data = rep.representation(using: .png, properties: [:]) else {
        throw NSError(domain: "TaktlichtAssets", code: 6)
    }
    try data.write(to: url)
}

// 1) Picker thumbnails for System Settings -> Screen Saver
try saveThumbnailPNG(width: 180, height: 116, to: outDir.appendingPathComponent("thumbnail.png"))
try saveThumbnailPNG(width: 360, height: 232, to: outDir.appendingPathComponent("thumbnail@2x.png"))

// 2) AppIcon.iconset -> AppIcon.icns
let iconset = outDir.appendingPathComponent("AppIcon.iconset", isDirectory: true)
try? FileManager.default.removeItem(at: iconset)
try FileManager.default.createDirectory(at: iconset, withIntermediateDirectories: true)

let iconSpecs: [(String, Int)] = [
    ("icon_16x16.png", 16),
    ("icon_16x16@2x.png", 32),
    ("icon_32x32.png", 32),
    ("icon_32x32@2x.png", 64),
    ("icon_128x128.png", 128),
    ("icon_128x128@2x.png", 256),
    ("icon_256x256.png", 256),
    ("icon_256x256@2x.png", 512),
    ("icon_512x512.png", 512),
    ("icon_512x512@2x.png", 1024),
]
for (name, px) in iconSpecs {
    try saveIconPNG(size: px, to: iconset.appendingPathComponent(name))
}

let iconutil = Process()
iconutil.executableURL = URL(fileURLWithPath: "/usr/bin/iconutil")
iconutil.arguments = ["-c", "icns", iconset.path, "-o", outDir.appendingPathComponent("AppIcon.icns").path]
try iconutil.run()
iconutil.waitUntilExit()
try? FileManager.default.removeItem(at: iconset)
if iconutil.terminationStatus != 0 {
    fputs("iconutil failed with status \(iconutil.terminationStatus)\n", stderr)
    exit(1)
}
