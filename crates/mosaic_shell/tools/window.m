// What a window takes that does without mosaic_shell, for comparison with examples/hello.rs: one color, and it ends after the first frame.
#import <Cocoa/Cocoa.h>

@interface Content : NSView
@end

@implementation Content
- (void)drawRect:(NSRect)place {
    [NSColor.blueColor setFill];
    NSRectFill(place);
    dispatch_async(dispatch_get_main_queue(), ^{
        exit(0);
    });
}
@end

int main(void) {
    @autoreleasepool {
        NSApplication *app = NSApplication.sharedApplication;
        app.activationPolicy = NSApplicationActivationPolicyRegular;
        NSWindowStyleMask style = NSWindowStyleMaskTitled | NSWindowStyleMaskClosable | NSWindowStyleMaskResizable;
        NSWindow *window = [[NSWindow alloc] initWithContentRect:NSMakeRect(200, 200, 800, 600)
                                                       styleMask:style
                                                         backing:NSBackingStoreBuffered
                                                           defer:NO];
        window.title = @"Hello";
        window.contentView = [Content new];
        [window makeKeyAndOrderFront:nil];
        [app activateIgnoringOtherApps:YES];
        [app run];
    }
}
