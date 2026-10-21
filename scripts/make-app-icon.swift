// Draws the Weakbox app icon with CoreGraphics: a white isometric box with a keyhole on a warm
// gradient squircle (--dark: graphite background, coral box). Own artwork on purpose: SF Symbols
// may not be used in app icons. scripts/make-app-icon.sh uses --layer to draw the box layers of
// the Icon Composer icon; without --layer the script renders a full 1024 px preview PNG:
//   swift scripts/make-app-icon.swift /tmp/preview.png [--dark] [--layer]

import AppKit
import CoreGraphics

let dark = CommandLine.arguments.contains("--dark")
/// --layer: only the box on a transparent canvas, for the Icon Composer (.icon) foreground layer
let layerOnly = CommandLine.arguments.contains("--layer")
let size: CGFloat = 1024
let cs = CGColorSpace(name: CGColorSpace.sRGB)!
let ctx = CGContext(data: nil, width: Int(size), height: Int(size), bitsPerComponent: 8, bytesPerRow: 0,
                    space: cs, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!

func rgb(_ hex: UInt32, _ a: CGFloat = 1) -> CGColor {
    CGColor(srgbRed: CGFloat((hex >> 16) & 0xff) / 255, green: CGFloat((hex >> 8) & 0xff) / 255,
            blue: CGFloat(hex & 0xff) / 255, alpha: a)
}

let content = CGRect(x: 100, y: 100, width: 824, height: 824)
let squircle = CGPath(roundedRect: content, cornerWidth: 185, cornerHeight: 185, transform: nil)

// shadow + background gradient
if !layerOnly {
ctx.saveGState()
ctx.setShadow(offset: CGSize(width: 0, height: -12), blur: 28, color: rgb(0x000000, 0.30))
ctx.addPath(squircle); ctx.setFillColor(rgb(0xF2643C)); ctx.fillPath()
ctx.restoreGState()
ctx.saveGState()
ctx.addPath(squircle); ctx.clip()
let bgColors = dark ? [rgb(0x3A3A42), rgb(0x24242A), rgb(0x141418)] : [rgb(0xFF9A4D), rgb(0xF25C3C), rgb(0xD63A4A)]
let bg = CGGradient(colorsSpace: cs, colors: bgColors as CFArray, locations: [0, 0.55, 1])!
ctx.drawLinearGradient(bg, start: CGPoint(x: 300, y: 924), end: CGPoint(x: 724, y: 100), options: [.drawsBeforeStartLocation, .drawsAfterEndLocation])
// faint top highlight
let hl = CGGradient(colorsSpace: cs, colors: [rgb(0xFFFFFF, dark ? 0.08 : 0.18), rgb(0xFFFFFF, 0)] as CFArray, locations: [0, 1])!
ctx.drawLinearGradient(hl, start: CGPoint(x: 512, y: 924), end: CGPoint(x: 512, y: 560), options: [])
ctx.restoreGState()
}

// isometric cube
let s: CGFloat = 270                       // edge length
let w = s * cos(.pi / 6), a = s / 2
// front vertical edge, top point; the cube spans c.y - s ... c.y + s, so c.y = 512 centres it
let c = CGPoint(x: 512, y: 512)
let top = CGPoint(x: c.x, y: c.y + 2 * a), left = CGPoint(x: c.x - w, y: c.y + a), right = CGPoint(x: c.x + w, y: c.y + a)
let down = { (p: CGPoint) in CGPoint(x: p.x, y: p.y - s) }

func face(_ pts: [CGPoint], _ color: CGColor) {
    ctx.beginPath(); ctx.addLines(between: pts); ctx.closePath()
    ctx.setFillColor(color); ctx.fillPath()
}
ctx.saveGState()
// .icon layers get their shadow from the system
if !layerOnly { ctx.setShadow(offset: CGSize(width: 0, height: -18), blur: 40, color: dark ? rgb(0x000000, 0.6) : rgb(0x5A0E1E, 0.35)) }
face([top, right, down(right), down(c), down(left), left], dark ? rgb(0xFF9A4D) : rgb(0xFFFFFF))
ctx.restoreGState()
face([top, right, c, left], dark ? rgb(0xFFA866) : rgb(0xFFFFFF))                  // top
face([left, c, down(c), down(left)], dark ? rgb(0xF2643C) : rgb(0xFBE3DA))         // front left
face([c, right, down(right), down(c)], dark ? rgb(0xD64545) : rgb(0xF6CDBF))       // front right
// lid seam around both side faces, a fifth of the way down
let seam = s * 0.2
let seamAt = { (p: CGPoint) in CGPoint(x: p.x, y: p.y - seam) }
ctx.setStrokeColor(dark ? rgb(0x7A1E2A, 0.45) : rgb(0xE07A66, 0.55)); ctx.setLineWidth(9); ctx.setLineCap(.butt); ctx.setLineJoin(.round)
ctx.beginPath(); ctx.addLines(between: [seamAt(left), seamAt(c), seamAt(right)]); ctx.strokePath()

// keyhole on the front-right face, drawn in that face's skewed coordinates
ctx.saveGState()
ctx.concatenate(CGAffineTransform(a: w, b: a, c: 0, d: s, tx: down(c).x, ty: down(c).y))
// separate fills: overlapping subpaths in one path would cut a hole where they overlap
ctx.setFillColor(dark ? rgb(0x1C1C21) : rgb(0xC9364A))
ctx.fillEllipse(in: CGRect(x: 0.5 - 0.12, y: 0.47 - 0.12, width: 0.24, height: 0.24))
ctx.beginPath()
ctx.addLines(between: [CGPoint(x: 0.45, y: 0.47), CGPoint(x: 0.55, y: 0.47), CGPoint(x: 0.6, y: 0.16), CGPoint(x: 0.4, y: 0.16)])
ctx.closePath(); ctx.fillPath()
ctx.restoreGState()

let image = ctx.makeImage()!
let rep = NSBitmapImageRep(cgImage: image)
try! rep.representation(using: .png, properties: [:])!.write(to: URL(fileURLWithPath: CommandLine.arguments[1]))
