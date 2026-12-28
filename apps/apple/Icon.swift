// Render the same original vector mark used by the web UI at native icon sizes.
import AppKit

func render(_ size: Int, round: Bool, to output: URL) throws {
    let ctx = CGContext(data: nil, width: size, height: size, bitsPerComponent: 8, bytesPerRow: 0,
                        space: CGColorSpaceCreateDeviceRGB(),
                        bitmapInfo: round ? CGImageAlphaInfo.premultipliedLast.rawValue : CGImageAlphaInfo.noneSkipLast.rawValue)!
    let scale = CGFloat(size) / 64
    ctx.scaleBy(x: scale, y: scale)
    ctx.translateBy(x: 0, y: 64)
    ctx.scaleBy(x: 1, y: -1)
    if round {
        ctx.translateBy(x: 5, y: 5)
        ctx.scaleBy(x: 54/64, y: 54/64)
    }
    ctx.setFillColor(CGColor(red: 0.125, green: 0.333, blue: 0.87, alpha: 1))
    let r: CGFloat = round ? 14 : 0
    ctx.addPath(CGPath(roundedRect: CGRect(x: 0, y: 0, width: 64, height: 64),
                       cornerWidth: r, cornerHeight: r, transform: nil))
    ctx.fillPath()
    func shape(_ points: [(CGFloat, CGFloat)], color: CGColor) {
        ctx.setFillColor(color)
        ctx.addLines(between: points.map { CGPoint(x: $0.0, y: $0.1) })
        ctx.closePath()
        ctx.fillPath()
    }
    shape([(13,42),(28,16),(36,16),(51,42),(43,47),(32,27),(21,47)],color: CGColor(gray: 1,alpha: 1))
    shape([(27,46),(32,37),(37,46),(32,50)],color: CGColor(red: 0.63,green: 0.97,blue: 0.8,alpha: 1))
    let png = NSBitmapImageRep(cgImage: ctx.makeImage()!).representation(using: .png, properties: [:])!
    try png.write(to: output)
}
let dir = URL(fileURLWithPath: CommandLine.arguments[2], isDirectory: true)
if CommandLine.arguments[1] == "ios" {
    try render(120, round: false, to: dir.appendingPathComponent("AppIcon60x60@2x.png"))
    try render(180, round: false, to: dir.appendingPathComponent("AppIcon60x60@3x.png"))
} else {
    for n in [16,32,128,256,512] {
        for s in [1,2] {
            try render(n*s, round: true, to: dir.appendingPathComponent("icon_\(n)x\(n)\(s == 1 ? "" : "@2x").png"))
        }
    }
}
