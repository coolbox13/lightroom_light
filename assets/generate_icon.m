#import <Cocoa/Cocoa.h>
#import <CoreGraphics/CoreGraphics.h>
#import <math.h>

static CGColorRef rgba(CGColorSpaceRef cs, CGFloat r, CGFloat g, CGFloat b, CGFloat a) {
    CGFloat comps[4] = {r, g, b, a};
    return CGColorCreate(cs, comps);
}

int main(int argc, const char *argv[]) {
    @autoreleasepool {
        const CGFloat size = 1024.0;
        NSString *outPath = (argc > 1) ? [NSString stringWithUTF8String:argv[1]] : @"assets/icon_1024.png";

        CGColorSpaceRef cs = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
        CGContextRef ctx = CGBitmapContextCreate(
            NULL, (size_t)size, (size_t)size, 8, 0, cs, (CGBitmapInfo)kCGImageAlphaPremultipliedLast
        );
        CGContextSetAllowsAntialiasing(ctx, true);
        CGContextSetShouldAntialias(ctx, true);
        CGContextSetInterpolationQuality(ctx, kCGInterpolationHigh);

        // macOS icon safe-area squircle (824x824 centered in 1024x1024)
        CGFloat pad = 100.0;
        CGRect box = CGRectMake(pad, pad, size - pad * 2.0, size - pad * 2.0);
        CGFloat radius = box.size.width * 0.225;
        CGPathRef bgPath = CGPathCreateWithRoundedRect(box, radius, radius, NULL);

        // Soft outer drop shadow
        CGContextSaveGState(ctx);
        CGColorRef shadowCol = rgba(cs, 0.0, 0.0, 0.0, 0.45);
        CGContextSetShadowWithColor(ctx, CGSizeMake(0, -18), 36, shadowCol);
        CGContextAddPath(ctx, bgPath);
        CGColorRef baseCol = rgba(cs, 0.08, 0.11, 0.18, 1.0);
        CGContextSetFillColorWithColor(ctx, baseCol);
        CGContextFillPath(ctx);
        CGColorRelease(shadowCol);
        CGColorRelease(baseCol);
        CGContextRestoreGState(ctx);

        // Clip to squircle
        CGContextSaveGState(ctx);
        CGContextAddPath(ctx, bgPath);
        CGContextClip(ctx);

        // Deep darkroom slate-to-indigo background gradient
        NSArray *bgColors = @[
            (__bridge_transfer id)rgba(cs, 0.07, 0.09, 0.14, 1.0),
            (__bridge_transfer id)rgba(cs, 0.11, 0.16, 0.25, 1.0),
            (__bridge_transfer id)rgba(cs, 0.15, 0.24, 0.36, 1.0)
        ];
        CGFloat bgLocs[3] = {0.0, 0.55, 1.0};
        CGGradientRef bgGrad = CGGradientCreateWithColors(cs, (__bridge CFArrayRef)bgColors, bgLocs);
        CGContextDrawLinearGradient(
            ctx, bgGrad,
            CGPointMake(CGRectGetMinX(box), CGRectGetMinY(box)),
            CGPointMake(CGRectGetMaxX(box), CGRectGetMaxY(box)),
            0
        );
        CGGradientRelease(bgGrad);

        // Top-right luminous ambient glow
        CGPoint glowCenter = CGPointMake(CGRectGetMidX(box) + 120, CGRectGetMidY(box) + 130);
        NSArray *glowColors = @[
            (__bridge_transfer id)rgba(cs, 0.32, 0.72, 1.0, 0.34),
            (__bridge_transfer id)rgba(cs, 0.20, 0.48, 0.85, 0.10),
            (__bridge_transfer id)rgba(cs, 0.0, 0.0, 0.0, 0.0)
        ];
        CGFloat glowLocs[3] = {0.0, 0.48, 1.0};
        CGGradientRef glowGrad = CGGradientCreateWithColors(cs, (__bridge CFArrayRef)glowColors, glowLocs);
        CGContextDrawRadialGradient(
            ctx, glowGrad, glowCenter, 10, glowCenter, 560, kCGGradientDrawsAfterEndLocation
        );
        CGGradientRelease(glowGrad);

        // Subtle inner bezel rim
        CGPathRef rimPath = CGPathCreateWithRoundedRect(CGRectInset(box, 8, 8), radius - 6, radius - 6, NULL);
        CGContextAddPath(ctx, rimPath);
        CGColorRef rimCol = rgba(cs, 0.55, 0.82, 1.0, 0.24);
        CGContextSetStrokeColorWithColor(ctx, rimCol);
        CGContextSetLineWidth(ctx, 4.0);
        CGContextStrokePath(ctx);
        CGColorRelease(rimCol);
        CGPathRelease(rimPath);

        // Center camera lens / aperture assembly
        CGPoint center = CGPointMake(size * 0.5, size * 0.5 + 22.0);
        CGFloat outerR = 274.0;

        // Outer lens barrel shadow & base
        CGContextSaveGState(ctx);
        CGColorRef lensShadow = rgba(cs, 0.0, 0.0, 0.0, 0.55);
        CGContextSetShadowWithColor(ctx, CGSizeMake(0, -10), 24, lensShadow);
        CGContextAddEllipseInRect(ctx, CGRectMake(center.x - outerR, center.y - outerR, outerR * 2, outerR * 2));
        CGColorRef barrelCol = rgba(cs, 0.10, 0.13, 0.19, 1.0);
        CGContextSetFillColorWithColor(ctx, barrelCol);
        CGContextFillPath(ctx);
        CGColorRelease(lensShadow);
        CGColorRelease(barrelCol);
        CGContextRestoreGState(ctx);

        // Machined cyan-silver metallic ring
        CGContextSaveGState(ctx);
        CGMutablePathRef ringPath = CGPathCreateMutable();
        CGPathAddEllipseInRect(ringPath, NULL, CGRectMake(center.x - outerR, center.y - outerR, outerR * 2, outerR * 2));
        CGFloat ringInnerR = outerR - 22.0;
        CGPathAddEllipseInRect(ringPath, NULL, CGRectMake(center.x - ringInnerR, center.y - ringInnerR, ringInnerR * 2, ringInnerR * 2));
        CGContextAddPath(ctx, ringPath);
        CGContextEOClip(ctx);
        NSArray *ringColors = @[
            (__bridge_transfer id)rgba(cs, 0.52, 0.86, 1.0, 0.96),
            (__bridge_transfer id)rgba(cs, 0.24, 0.56, 0.92, 0.88),
            (__bridge_transfer id)rgba(cs, 0.78, 0.94, 1.0, 0.96)
        ];
        CGFloat ringLocs[3] = {0.0, 0.5, 1.0};
        CGGradientRef ringGrad = CGGradientCreateWithColors(cs, (__bridge CFArrayRef)ringColors, ringLocs);
        CGContextDrawLinearGradient(
            ctx, ringGrad,
            CGPointMake(center.x - outerR, center.y + outerR),
            CGPointMake(center.x + outerR, center.y - outerR),
            0
        );
        CGGradientRelease(ringGrad);
        CGPathRelease(ringPath);
        CGContextRestoreGState(ctx);

        // Inner optical glass cavity
        CGFloat innerR = 236.0;
        CGContextSaveGState(ctx);
        CGContextAddEllipseInRect(ctx, CGRectMake(center.x - innerR, center.y - innerR, innerR * 2, innerR * 2));
        CGContextClip(ctx);

        NSArray *glassColors = @[
            (__bridge_transfer id)rgba(cs, 0.05, 0.08, 0.13, 1.0),
            (__bridge_transfer id)rgba(cs, 0.09, 0.15, 0.24, 1.0),
            (__bridge_transfer id)rgba(cs, 0.14, 0.28, 0.42, 1.0)
        ];
        CGFloat glassLocs[3] = {0.0, 0.65, 1.0};
        CGGradientRef glassGrad = CGGradientCreateWithColors(cs, (__bridge CFArrayRef)glassColors, glassLocs);
        CGContextDrawRadialGradient(
            ctx, glassGrad,
            CGPointMake(center.x - 40, center.y + 50), 20,
            center, innerR, kCGGradientDrawsAfterEndLocation
        );
        CGGradientRelease(glassGrad);

        // 6 precision camera aperture blades
        const int blades = 6;
        const CGFloat irisR = 94.0;
        for (int i = 0; i < blades; i++) {
            CGFloat angle = (CGFloat)i * (2.0 * M_PI / blades) + M_PI / 6.0;
            CGFloat nextAngle = angle + (2.0 * M_PI / blades);
            CGPoint p1 = CGPointMake(center.x + cos(angle) * irisR, center.y + sin(angle) * irisR);
            CGPoint p2 = CGPointMake(center.x + cos(nextAngle) * irisR, center.y + sin(nextAngle) * irisR);
            CGFloat dx = p2.x - p1.x;
            CGFloat dy = p2.y - p1.y;
            CGFloat len = hypot(dx, dy);
            CGFloat ux = dx / len;
            CGFloat uy = dy / len;
            CGPoint farA = CGPointMake(p2.x + ux * 260.0, p2.y + uy * 260.0);
            CGPoint farB = CGPointMake(p1.x + cos(angle + 0.55) * 320.0, p1.y + sin(angle + 0.55) * 320.0);

            CGMutablePathRef bp = CGPathCreateMutable();
            CGPathMoveToPoint(bp, NULL, p1.x, p1.y);
            CGPathAddLineToPoint(bp, NULL, p2.x, p2.y);
            CGPathAddLineToPoint(bp, NULL, farA.x, farA.y);
            CGPathAddLineToPoint(bp, NULL, farB.x, farB.y);
            CGPathCloseSubpath(bp);

            CGFloat shade = (i % 2 == 0) ? 0.16 : 0.22;
            CGColorRef fill = rgba(cs, shade * 0.72, shade * 1.05, shade * 1.48, 0.94);
            CGColorRef stroke = rgba(cs, 0.55, 0.85, 1.0, 0.45);
            CGContextAddPath(ctx, bp);
            CGContextSetFillColorWithColor(ctx, fill);
            CGContextFillPath(ctx);
            CGContextAddPath(ctx, bp);
            CGContextSetStrokeColorWithColor(ctx, stroke);
            CGContextSetLineWidth(ctx, 3.5);
            CGContextStrokePath(ctx);
            CGColorRelease(fill);
            CGColorRelease(stroke);
            CGPathRelease(bp);
        }

        // Luminous warm-gold optical core
        NSArray *coreColors = @[
            (__bridge_transfer id)rgba(cs, 1.0, 0.96, 0.82, 0.96),
            (__bridge_transfer id)rgba(cs, 0.98, 0.76, 0.34, 0.86),
            (__bridge_transfer id)rgba(cs, 0.26, 0.68, 0.98, 0.52),
            (__bridge_transfer id)rgba(cs, 0.06, 0.12, 0.20, 0.0)
        ];
        CGFloat coreLocs[4] = {0.0, 0.32, 0.72, 1.0};
        CGGradientRef coreGrad = CGGradientCreateWithColors(cs, (__bridge CFArrayRef)coreColors, coreLocs);
        CGContextDrawRadialGradient(
            ctx, coreGrad,
            CGPointMake(center.x - 10, center.y + 12), 0,
            center, 118, kCGGradientDrawsBeforeStartLocation
        );
        CGGradientRelease(coreGrad);

        // Soft optical glass specular highlight (top-left of lens)
        CGPoint glintCenter = CGPointMake(center.x - 90, center.y + 108);
        NSArray *glintColors = @[
            (__bridge_transfer id)rgba(cs, 1.0, 1.0, 1.0, 0.28),
            (__bridge_transfer id)rgba(cs, 0.72, 0.90, 1.0, 0.10),
            (__bridge_transfer id)rgba(cs, 1.0, 1.0, 1.0, 0.0)
        ];
        CGFloat glintLocs[3] = {0.0, 0.45, 1.0};
        CGGradientRef glintGrad = CGGradientCreateWithColors(cs, (__bridge CFArrayRef)glintColors, glintLocs);
        CGContextDrawRadialGradient(
            ctx, glintGrad,
            glintCenter, 0,
            glintCenter, 92, 0
        );
        CGGradientRelease(glintGrad);

        CGContextRestoreGState(ctx); // end inner glass clip

        // Minimal bottom pill accent
        CGFloat pillW = 180.0, pillH = 34.0;
        CGRect pillRect = CGRectMake(center.x - pillW * 0.5, CGRectGetMinY(box) + 46.0, pillW, pillH);
        CGPathRef pillPath = CGPathCreateWithRoundedRect(pillRect, 17, 17, NULL);
        CGColorRef pillFill = rgba(cs, 0.24, 0.62, 0.96, 0.22);
        CGColorRef pillStroke = rgba(cs, 0.55, 0.85, 1.0, 0.48);
        CGContextAddPath(ctx, pillPath);
        CGContextSetFillColorWithColor(ctx, pillFill);
        CGContextFillPath(ctx);
        CGContextAddPath(ctx, pillPath);
        CGContextSetStrokeColorWithColor(ctx, pillStroke);
        CGContextSetLineWidth(ctx, 2.0);
        CGContextStrokePath(ctx);
        CGColorRelease(pillFill);
        CGColorRelease(pillStroke);
        CGPathRelease(pillPath);

        CGFloat dotR = 6.5;
        CGColorRef dotCol = rgba(cs, 0.98, 0.80, 0.38, 0.96);
        CGContextAddEllipseInRect(ctx, CGRectMake(CGRectGetMinX(pillRect) + 20, CGRectGetMidY(pillRect) - dotR, dotR * 2, dotR * 2));
        CGContextSetFillColorWithColor(ctx, dotCol);
        CGContextFillPath(ctx);
        CGColorRelease(dotCol);

        CGRect barRect = CGRectMake(CGRectGetMinX(pillRect) + 46, CGRectGetMidY(pillRect) - 3.5, 112, 7);
        CGPathRef barPath = CGPathCreateWithRoundedRect(barRect, 3.5, 3.5, NULL);
        CGColorRef barCol = rgba(cs, 0.76, 0.92, 1.0, 0.84);
        CGContextAddPath(ctx, barPath);
        CGContextSetFillColorWithColor(ctx, barCol);
        CGContextFillPath(ctx);
        CGColorRelease(barCol);
        CGPathRelease(barPath);

        CGContextRestoreGState(ctx); // end squircle clip
        CGPathRelease(bgPath);

        CGImageRef img = CGBitmapContextCreateImage(ctx);
        NSBitmapImageRep *rep = [[NSBitmapImageRep alloc] initWithCGImage:img];
        NSData *png = [rep representationUsingType:NSBitmapImageFileTypePNG properties:@{}];
        [png writeToFile:outPath atomically:YES];
        CGImageRelease(img);
        CGContextRelease(ctx);
        CGColorSpaceRelease(cs);
        printf("Wrote %s\n", outPath.UTF8String);
    }
    return 0;
}
