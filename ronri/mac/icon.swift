// Draws the icon: a premise and an assumption that together reach a conclusion
import Cocoa
let dir = CommandLine.arguments[1]
func draw(_ px: Int) -> Data {
    let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: px, pixelsHigh: px, bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
    NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
    let t = NSAffineTransform(); t.scale(by: CGFloat(px) / 1024); t.concat()
    func color(_ h: Int) -> NSColor { NSColor(srgbRed: CGFloat(h >> 16 & 255) / 255, green: CGFloat(h >> 8 & 255) / 255, blue: CGFloat(h & 255) / 255, alpha: 1) }
    color(0x17614d).setFill(); NSBezierPath(roundedRect: NSRect(x: 100, y: 100, width: 824, height: 824), xRadius: 185, yRadius: 185).fill()
    let paper = color(0xf4f8f6)
    paper.setStroke(); paper.setFill()
    for x in [330.0, 694.0] {
        let p = NSBezierPath(); p.lineWidth = 34; p.move(to: NSPoint(x: x, y: 610)); p.curve(to: NSPoint(x: 512, y: 430), controlPoint1: NSPoint(x: x, y: 500), controlPoint2: NSPoint(x: 512, y: 540)); p.stroke()
    }
    let head = NSBezierPath(); head.move(to: NSPoint(x: 452, y: 448)); head.line(to: NSPoint(x: 572, y: 448)); head.line(to: NSPoint(x: 512, y: 366)); head.close(); head.fill()
    NSBezierPath(rect: NSRect(x: 215, y: 610, width: 230, height: 140)).fill()
    color(0xeab24d).setFill()
    let a = NSBezierPath(); a.move(to: NSPoint(x: 612, y: 750)); a.line(to: NSPoint(x: 838, y: 750)); a.line(to: NSPoint(x: 796, y: 610)); a.line(to: NSPoint(x: 570, y: 610)); a.close(); a.fill()
    for (i, w) in [(0, 26.0), (34, 12.0)] { let r = NSBezierPath(rect: NSRect(x: 362 + i, y: 212 + i, width: 300 - 2 * i, height: 150 - 2 * i)); r.lineWidth = w; r.stroke() }
    return rep.representation(using: .png, properties: [:])!
}
for (name, px) in [("16x16", 16), ("16x16@2x", 32), ("32x32", 32), ("32x32@2x", 64), ("128x128", 128), ("128x128@2x", 256), ("256x256", 256), ("256x256@2x", 512), ("512x512", 512), ("512x512@2x", 1024)] {
    try! draw(px).write(to: URL(fileURLWithPath: "\(dir)/icon_\(name).png"))
}
