// Draws the Oxkey app icon with CoreGraphics: a solid disc with a keyhole punched out of it (a
// vault door seen from the front) on a graphite squircle, the disc in the warm gradient (the main
// logo; --light: warm gradient background, white disc). Own artwork on purpose: SF Symbols may not be used in app icons.
// scripts/make-app-icon.sh renders every logo asset of the repo from this script:
//   swift scripts/make-app-icon.swift /tmp/preview.png [--light] [--layer | --avatar | --tile]
// --layer: only the mark on a transparent canvas (Icon Composer foreground layer, Android masks)
// --avatar: the icon full-bleed on a square (repo/org avatar; the host rounds the corners)
// --tile: the icon filling the canvas with rounded, transparent corners (browser toolbar)

import AppKit
import CoreGraphics

let dark = !CommandLine.arguments.contains("--light")
let layerOnly = CommandLine.arguments.contains("--layer")
let avatar = CommandLine.arguments.contains("--avatar")
let tile = CommandLine.arguments.contains("--tile")
let size: CGFloat = 1024
let cs = CGColorSpace(name: CGColorSpace.sRGB)!
let ctx = CGContext(data: nil, width: Int(size), height: Int(size), bitsPerComponent: 8, bytesPerRow: 0,
                    space: cs, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!

func rgb(_ hex: UInt32, _ a: CGFloat = 1) -> CGColor {
    CGColor(srgbRed: CGFloat((hex >> 16) & 0xff) / 255, green: CGFloat((hex >> 8) & 0xff) / 255,
            blue: CGFloat(hex & 0xff) / 255, alpha: a)
}

let warm = CGGradient(colorsSpace: cs, colors: [rgb(0xFF9A4D), rgb(0xF25C3C), rgb(0xD63A4A)] as CFArray,
                      locations: [0, 0.55, 1])!
let fullBleed = avatar || tile
let content = fullBleed ? CGRect(x: 0, y: 0, width: size, height: size) : CGRect(x: 100, y: 100, width: 824, height: 824)
// the macOS squircle radius (185 on 824) scaled to the content
let radius = content.width * 185 / 824
let squircle = avatar ? CGPath(rect: content, transform: nil) : CGPath(roundedRect: content, cornerWidth: radius, cornerHeight: radius, transform: nil)

// shadow + background gradient
if !layerOnly {
    ctx.saveGState()
    if !fullBleed { ctx.setShadow(offset: CGSize(width: 0, height: -12), blur: 28, color: rgb(0x000000, 0.30)) }
    ctx.addPath(squircle); ctx.setFillColor(dark ? rgb(0x24242A) : rgb(0xF2643C)); ctx.fillPath()
    ctx.restoreGState()
    ctx.saveGState()
    ctx.addPath(squircle); ctx.clip()
    let bg = dark ? CGGradient(colorsSpace: cs, colors: [rgb(0x3A3A42), rgb(0x24242A), rgb(0x141418)] as CFArray, locations: [0, 0.55, 1])! : warm
    ctx.drawLinearGradient(bg, start: CGPoint(x: content.minX + content.width * 200 / 824, y: content.maxY), end: CGPoint(x: content.minX + content.width * 624 / 824, y: content.minY), options: [.drawsBeforeStartLocation, .drawsAfterEndLocation])
    // faint top highlight
    let hl = CGGradient(colorsSpace: cs, colors: [rgb(0xFFFFFF, dark ? 0.08 : 0.18), rgb(0xFFFFFF, 0)] as CFArray, locations: [0, 1])!
    ctx.drawLinearGradient(hl, start: CGPoint(x: content.midX, y: content.maxY), end: CGPoint(x: content.midX, y: content.maxY - content.height * 364 / 824), options: [])
    ctx.restoreGState()
}

// The mark is laid out on a 100-unit grid spanning the whole icon (the Icon Composer canvas); the
// preview shrinks it onto the 824 px squircle. CoreGraphics' y axis points up, so y = 100 is the top.
let origin = layerOnly ? CGPoint.zero : content.origin
ctx.translateBy(x: origin.x, y: origin.y)
ctx.scaleBy(x: (layerOnly ? size : content.width) / 100, y: (layerOnly ? size : content.height) / 100)

// disc (r 30) plus the keyhole as one outline: round head (r 9, centre y 58) running into a stem
// that widens downwards. Filled even-odd, so the keyhole is a hole that shows the background.
let mark = CGMutablePath()
mark.addEllipse(in: CGRect(x: 20, y: 20, width: 60, height: 60))
let drop = (81.0 - 16.0).squareRoot()
mark.move(to: CGPoint(x: 46, y: 58 - drop))
mark.addArc(center: CGPoint(x: 50, y: 58), radius: 9, startAngle: atan2(-drop, -4), endAngle: atan2(-drop, 4), clockwise: true)
mark.addLine(to: CGPoint(x: 56.5, y: 33))
mark.addLine(to: CGPoint(x: 43.5, y: 33))
mark.closeSubpath()

ctx.saveGState()
// .icon layers get their shadow from the system; shadow offset and blur ignore the scale above
if !layerOnly { ctx.setShadow(offset: CGSize(width: 0, height: -18), blur: 40, color: dark ? rgb(0x000000, 0.6) : rgb(0x5A0E1E, 0.35)) }
ctx.beginTransparencyLayer(auxiliaryInfo: nil)
ctx.addPath(mark)
if dark {
    ctx.clip(using: .evenOdd)
    ctx.drawLinearGradient(warm, start: CGPoint(x: 32, y: 80), end: CGPoint(x: 68, y: 20), options: [])
} else {
    ctx.setFillColor(rgb(0xFFFFFF)); ctx.fillPath(using: .evenOdd)
}
ctx.endTransparencyLayer()
ctx.restoreGState()

let image = ctx.makeImage()!
let rep = NSBitmapImageRep(cgImage: image)
try! rep.representation(using: .png, properties: [:])!.write(to: URL(fileURLWithPath: CommandLine.arguments[1]))
