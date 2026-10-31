// Draws the Oxkey app icon with CoreGraphics: a white keyhole inside a ring (a vault door seen
// from the front) on a warm gradient squircle (--dark: graphite background, orange mark). Own
// artwork on purpose: SF Symbols may not be used in app icons. scripts/make-app-icon.sh uses
// --layer to draw the mark layers of the Icon Composer icon; without --layer the script renders a
// full 1024 px preview PNG:
//   swift scripts/make-app-icon.swift /tmp/preview.png [--dark] [--layer]
// --avatar renders the icon full-bleed on a square (repo/org avatar; the host rounds the corners).

import AppKit
import CoreGraphics

let dark = CommandLine.arguments.contains("--dark")
/// --layer: only the mark on a transparent canvas, for the Icon Composer (.icon) foreground layer
let layerOnly = CommandLine.arguments.contains("--layer")
/// --avatar: gradient fills the whole square, no squircle, no transparent margin
let avatar = CommandLine.arguments.contains("--avatar")
let size: CGFloat = 1024
let cs = CGColorSpace(name: CGColorSpace.sRGB)!
let ctx = CGContext(data: nil, width: Int(size), height: Int(size), bitsPerComponent: 8, bytesPerRow: 0,
                    space: cs, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!

func rgb(_ hex: UInt32, _ a: CGFloat = 1) -> CGColor {
    CGColor(srgbRed: CGFloat((hex >> 16) & 0xff) / 255, green: CGFloat((hex >> 8) & 0xff) / 255,
            blue: CGFloat(hex & 0xff) / 255, alpha: a)
}

let content = avatar ? CGRect(x: 0, y: 0, width: size, height: size) : CGRect(x: 100, y: 100, width: 824, height: 824)
let squircle = avatar ? CGPath(rect: content, transform: nil) : CGPath(roundedRect: content, cornerWidth: 185, cornerHeight: 185, transform: nil)

// shadow + background gradient
if !layerOnly {
ctx.saveGState()
if !avatar { ctx.setShadow(offset: CGSize(width: 0, height: -12), blur: 28, color: rgb(0x000000, 0.30)) }
ctx.addPath(squircle); ctx.setFillColor(rgb(0xF2643C)); ctx.fillPath()
ctx.restoreGState()
ctx.saveGState()
ctx.addPath(squircle); ctx.clip()
let bgColors = dark ? [rgb(0x3A3A42), rgb(0x24242A), rgb(0x141418)] : [rgb(0xFF9A4D), rgb(0xF25C3C), rgb(0xD63A4A)]
let bg = CGGradient(colorsSpace: cs, colors: bgColors as CFArray, locations: [0, 0.55, 1])!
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

ctx.saveGState()
// .icon layers get their shadow from the system; shadow offset and blur ignore the scale above
if !layerOnly { ctx.setShadow(offset: CGSize(width: 0, height: -18), blur: 40, color: dark ? rgb(0x000000, 0.6) : rgb(0x5A0E1E, 0.35)) }
// one transparency layer so ring and keyhole cast a single shadow
ctx.beginTransparencyLayer(auxiliaryInfo: nil)
let mark = dark ? rgb(0xFF9A4D) : rgb(0xFFFFFF)
ctx.setFillColor(mark); ctx.setStrokeColor(mark)
// ring: the vault door's rim
ctx.setLineWidth(7)
ctx.strokeEllipse(in: CGRect(x: 23, y: 23, width: 54, height: 54))
// keyhole: round head over a stem that widens downwards; separate fills, as overlapping subpaths
// in one path would cut a hole where they overlap
ctx.fillEllipse(in: CGRect(x: 42, y: 48, width: 16, height: 16))
ctx.beginPath()
ctx.addLines(between: [CGPoint(x: 46, y: 53), CGPoint(x: 54, y: 53), CGPoint(x: 57, y: 34), CGPoint(x: 43, y: 34)])
ctx.closePath(); ctx.fillPath()
ctx.endTransparencyLayer()
ctx.restoreGState()

let image = ctx.makeImage()!
let rep = NSBitmapImageRep(cgImage: image)
try! rep.representation(using: .png, properties: [:])!.write(to: URL(fileURLWithPath: CommandLine.arguments[1]))
