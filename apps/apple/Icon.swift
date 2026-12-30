// The build scripts run from the repository root. Use the original at every size.
import AppKit
import ImageIO

let file = URL(fileURLWithPath: "icon.png")
guard let source = CGImageSourceCreateWithURL(file as CFURL, nil),
      let icon = CGImageSourceCreateImageAtIndex(source, 0, nil),
      icon.width == icon.height else {
    fatalError("Expected a square icon.png at the repository root")
}

let dir = URL(fileURLWithPath: CommandLine.arguments[2], isDirectory: true)
func render(_ size: Int, mac: Bool, name: String) throws {
    let alpha: CGImageAlphaInfo = mac ? .premultipliedLast : .noneSkipLast
    let ctx = CGContext(data: nil, width: size, height: size, bitsPerComponent: 8, bytesPerRow: 0,
                        space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: alpha.rawValue)!
    let edge = CGFloat(size)
    let canvas = CGRect(x: 0, y: 0, width: edge, height: edge)
    // macOS uses a transparent margin. iOS applies its own mask and requires an opaque PNG.
    let margin = mac ? edge * 5 / 64 : 0
    let tile = canvas.insetBy(dx: margin, dy: margin)
    if mac {
        let radius = tile.width * 0.22
        ctx.addPath(CGPath(roundedRect: tile, cornerWidth: radius, cornerHeight: radius, transform: nil))
        ctx.clip()
    }
    ctx.setFillColor(CGColor(gray: 1, alpha: 1))
    ctx.fill(tile)
    ctx.interpolationQuality = .high
    ctx.draw(icon, in: tile)
    let png = NSBitmapImageRep(cgImage: ctx.makeImage()!).representation(using: .png, properties: [:])!
    try png.write(to: dir.appendingPathComponent(name))
}

if CommandLine.arguments[1] == "ios" {
    for (points, scale) in [(60.0, 2), (60, 3), (76, 1), (76, 2), (83.5, 2)] {
        let side = String(format: "%g", points)
        let suffix = scale == 1 ? "" : "@\(scale)x"
        try render(Int(points * Double(scale)), mac: false, name: "AppIcon\(side)x\(side)\(suffix).png")
    }
} else {
    for n in [16, 32, 128, 256, 512] {
        for s in [1, 2] {
            try render(n * s, mac: true, name: "icon_\(n)x\(n)\(s == 1 ? "" : "@2x").png")
        }
    }
}
