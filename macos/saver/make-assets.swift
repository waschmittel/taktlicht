import AppKit
import Foundation

/// Generates Taktlicht's OLED-black vertical squircle VU app icon (`AppIcon.icns`) and
/// System Settings Screen Saver picker thumbnails (`thumbnail.png`, `thumbnail@2x.png`).
/// Usage: make-assets <output-dir>

guard CommandLine.arguments.count >= 2 else {
    fputs("Usage: make-assets <output-dir>\n", stderr)
    exit(1)
}
let outDir = URL(fileURLWithPath: CommandLine.arguments[1], isDirectory: true)
try FileManager.default.createDirectory(at: outDir, withIntermediateDirectories: true)

func drawOledVu(in ctx: CGContext, width: CGFloat, height: CGFloat, roundedMask: Bool) {
    ctx.setFillColor(CGColor(red: 0, green: 0, blue: 0, alpha: 1))
    if roundedMask {
        let r = min(width, height) * 0.225
        let path = CGPath(roundedRect: CGRect(x: 0, y: 0, width: width, height: height), cornerWidth: r, cornerHeight: r, transform: nil)
        ctx.addPath(path)
        ctx.clip()
    }
    ctx.fill(CGRect(x: 0, y: 0, width: width, height: height))

    let levels: [Int] = roundedMask ? [6, 10, 12, 9, 11, 7] : [7, 11, 14, 16, 13, 10, 15, 12, 8, 6, 9, 5]
    let segs = roundedMask ? 13 : 17
    let padX = width * (roundedMask ? 0.14 : 0.08)
    let padY = height * (roundedMask ? 0.15 : 0.12)
    let uw = width - padX * 2
    let uh = height - padY * 2
    let colGap = max(2.0, uw * 0.03)
    let colW = (uw - colGap * CGFloat(levels.count - 1)) / CGFloat(levels.count)
    let segGap = max(1.5, uh * 0.025)
    let segH = (uh - segGap * CGFloat(segs - 1)) / CGFloat(segs)
    let rad = min(colW * 0.34, segH * 0.42)

    let green = CGColor(red: 0.114, green: 0.725, blue: 0.329, alpha: 1)
    let amber = CGColor(red: 0.918, green: 0.702, blue: 0.031, alpha: 1)
    let red = CGColor(red: 0.937, green: 0.267, blue: 0.267, alpha: 1)

    for (b, lit) in levels.enumerated() {
        let x = padX + CGFloat(b) * (colW + colGap)
        let peak = min(segs - 1, lit + 1)
        for s in 0..<segs {
            let isLit = s < lit
            let isPeak = s == peak
            if !isLit && !isPeak { continue }
            let y = padY + CGFloat(s) * (segH + segGap)
            let norm = CGFloat(s) / CGFloat(segs)
            let color = norm >= 21.0 / 24.0 ? red : (norm >= 16.0 / 24.0 ? amber : green)
            ctx.setFillColor(color)
            ctx.setAlpha(isPeak ? 0.88 : 1.0)
            let p = CGPath(roundedRect: CGRect(x: x, y: y, width: colW, height: segH), cornerWidth: rad, cornerHeight: rad, transform: nil)
            ctx.addPath(p)
            ctx.fillPath()
        }
    }
    ctx.setAlpha(1.0)
}

func savePNG(width: Int, height: Int, roundedMask: Bool, to url: URL) throws {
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
        throw NSError(domain: "TaktlichtAssets", code: 1)
    }
    drawOledVu(in: ctx, width: CGFloat(width), height: CGFloat(height), roundedMask: roundedMask)
    guard let cgImage = ctx.makeImage() else {
        throw NSError(domain: "TaktlichtAssets", code: 2)
    }
    let rep = NSBitmapImageRep(cgImage: cgImage)
    guard let data = rep.representation(using: .png, properties: [:]) else {
        throw NSError(domain: "TaktlichtAssets", code: 3)
    }
    try data.write(to: url)
}

// 1) Picker thumbnails for System Settings -> Screen Saver
try savePNG(width: 180, height: 116, roundedMask: false, to: outDir.appendingPathComponent("thumbnail.png"))
try savePNG(width: 360, height: 232, roundedMask: false, to: outDir.appendingPathComponent("thumbnail@2x.png"))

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
    try savePNG(width: px, height: px, roundedMask: true, to: iconset.appendingPathComponent(name))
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
