// Lets a program drive and measure itself. It is linked into the measured copy only, and needs nothing from the
// program: it finds the window, the text field and the list on its own. Without BENCH in the environment it does nothing.
//
// BENCH=start   prints when the first complete frame was handed over, and ends
// BENCH=idle    the same, and stays open
// BENCH=scroll  scrolls for 600 frames, prints their times, and stays open
// BENCH=type    types into the text field, prints the times per key, and ends
// BENCH=steps   does what comes in as JSON, one line each, and answers in the same way
//
// Every line that it prints is `bench ` and an object in JSON.
#import <AppKit/AppKit.h>
#import <QuartzCore/QuartzCore.h>
#import <libproc.h>
#import <objc/message.h>
#import <objc/runtime.h>
#import <sys/sysctl.h>

static NSString *mode;
static NSWindow *window;
static uint64_t started;
static BOOL wasActive;

static uint64_t wallClock(void) { return clock_gettime_nsec_np(CLOCK_REALTIME); }
static uint64_t clockNow(void) { return clock_gettime_nsec_np(CLOCK_UPTIME_RAW); }
static uint64_t threadTime(void) { return clock_gettime_nsec_np(CLOCK_THREAD_CPUTIME_ID); }
static uint64_t processTime(void) { return clock_gettime_nsec_np(CLOCK_PROCESS_CPUTIME_ID); }
static NSNumber *ms(uint64_t ns) { return @(round(ns / 1e3) / 1e3); }

static void say(NSDictionary *what) {
    NSData *line = [NSJSONSerialization dataWithJSONObject:what options:NSJSONWritingSortedKeys error:nil];
    printf("bench %.*s\n", (int)line.length, (const char *)line.bytes);
    fflush(stdout);
}

static void after(double seconds, void (^block)(void)) {
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, (int64_t)(seconds * NSEC_PER_SEC)), dispatch_get_main_queue(), block);
}

static void endOfPass(void (^block)(void)) {
    // Core Animation hands over its changes in an observer of its own with the order 2,000,000.
    CFRunLoopObserverRef observer = CFRunLoopObserverCreateWithHandler(NULL, kCFRunLoopBeforeWaiting, true, LONG_MAX, ^(CFRunLoopObserverRef o, CFRunLoopActivity a) { block(); });
    CFRunLoopAddObserver(CFRunLoopGetMain(), observer, kCFRunLoopCommonModes);
}

// The window: always in front, never with the keyboard, always the same size.

static void prepare(NSWindow *w) {
    if (window || !(w.styleMask & NSWindowStyleMaskTitled)) return;
    window = w;
    w.restorable = NO;
    [w setFrameAutosaveName:@""];
    w.level = NSFloatingWindowLevel;
    // The pointer of whoever works on this computer must not move over the rows.
    w.ignoresMouseEvents = YES;
    w.styleMask &= ~NSWindowStyleMaskResizable;
    w.collectionBehavior = NSWindowCollectionBehaviorFullScreenNone;
    // The part below the title bar. SwiftUI's content goes on under it.
    NSSize size = NSMakeSize(800, 600);
    [w setContentSize:size];
    [w setContentSize:NSMakeSize(size.width, 2 * size.height - w.contentLayoutRect.size.height)];
    NSRect screen = NSScreen.screens.firstObject.visibleFrame;
    // Several can be open at once without one covering another.
    int place = 40 * (1 + (getenv("PLACE") ? atoi(getenv("PLACE")) : 0));
    [w setFrameTopLeftPoint:NSMakePoint(NSMinX(screen) + place, NSMaxY(screen) - place)];
}

static void replace(Class class, SEL selector, id block) {
    Method method = class_getInstanceMethod(class, selector);
    class_replaceMethod(class, selector, imp_implementationWithBlock(block), method_getTypeEncoding(method));
}

static void takeOver(void) {
    void (*order)(id, SEL, NSWindowOrderingMode, NSInteger) = (void *)class_getMethodImplementation(NSWindow.class, @selector(orderWindow:relativeTo:));
    replace(NSWindow.class, @selector(makeKeyAndOrderFront:), ^(NSWindow *w, id sender) {
        prepare(w);
        order(w, @selector(orderWindow:relativeTo:), NSWindowAbove, 0);
    });
    replace(NSWindow.class, @selector(mouseLocationOutsideOfEventStream), ^NSPoint(NSWindow *w) { return NSMakePoint(-1000, -1000); });
    // The window takes clicks and keys that the probe makes, without being the one that the keyboard really belongs to.
    if ([mode isEqual:@"type"] || [mode isEqual:@"steps"]) replace(NSWindow.class, @selector(isKeyWindow), ^BOOL(NSWindow *w) { return w == window; });
    replace(NSApplication.class, @selector(activate), ^(NSApplication *app) {});
    replace(NSApplication.class, @selector(activateIgnoringOtherApps:), ^(NSApplication *app, BOOL flag) {});
}

// The first complete frame.

static uint64_t mix(uint64_t hash, uint64_t value) { return (hash ^ value) * 0x100000001b3; }

static uint64_t hashOf(CALayer *layer, uint64_t hash) {
    CGRect frame = layer.frame;
    hash = mix(hash, (uint64_t)(__bridge void *)layer);
    hash = mix(hash, (uint64_t)(__bridge void *)layer.contents);
    hash = mix(hash, (uint64_t)layer.backgroundColor);
    for (int i = 0; i < 4; i++) hash = mix(hash, (uint64_t)(int64_t)(((CGFloat *)&frame)[i] * 64));
    hash = mix(hash, layer.hidden ? 0 : (uint64_t)(layer.opacity * 255));
    for (CALayer *part in layer.sublayers) hash = hashOf(part, hash);
    return hash;
}

static id find(NSView *view, BOOL (^fits)(NSView *)) {
    if (fits(view)) return view;
    for (NSView *part in view.subviews) {
        id found = find(part, fits);
        if (found) return found;
    }
    return nil;
}

static NSTextField *field(void) {
    return find(window.contentView, ^BOOL(NSView *v) { return [v isKindOfClass:NSTextField.class] && ((NSTextField *)v).editable; });
}

/// The part of the window that scrolls: a table, or else whatever is higher than the room it has.
static NSScrollView *list(void) {
    return find(window.contentView, ^BOOL(NSView *v) { return [v isKindOfClass:NSScrollView.class] && [((NSScrollView *)v).documentView isKindOfClass:NSTableView.class]; })
        ?: find(window.contentView, ^BOOL(NSView *v) { return [v isKindOfClass:NSScrollView.class] && NSHeight(((NSScrollView *)v).documentView.frame) > NSHeight(v.frame); });
}

/// How many rows the program shows, by the height of what scrolls.
static NSNumber *rowCount(void) { return @(round(NSHeight(list().documentView.frame) / 32)); }

/// What has to be the same for all numbers. Every line has it, because somebody may have changed it meanwhile.
static NSDictionary *conditions(void) {
    NSSize size = window.contentLayoutRect.size;
    return @{ @"width": @(size.width), @"height": @(size.height), @"scale": @(window.backingScaleFactor), @"hz": @(window.screen.maximumFramesPerSecond),
              @"visible": @((window.occlusionState & NSWindowOcclusionStateVisible) != 0), @"active": @(wasActive) };
}

static void ready(void);

static void watchStart(void) {
    __block uint64_t hash = 0, complete = 0, cpu = 0;
    __block int frames = 0;
    __block BOOL done = NO;
    endOfPass(^{
        if (done || !window.visible) return;
        uint64_t now = wallClock(), used = processTime(), next = hashOf(window.contentView.superview.layer, 1);
        if (next == hash) return;
        hash = next;
        complete = now;
        cpu = used;
        frames++;
        if (getenv("BENCH_TRACE")) fprintf(stderr, "pass at %.1f ms\n", (now - started) / 1e6);
    });
    __block void (^wait)(void);
    wait = ^{
        if (!complete || wallClock() - complete < 300 * NSEC_PER_MSEC) return after(0.05, wait);
        done = YES;
        NSMutableDictionary *line = [conditions() mutableCopy];
        [line addEntriesFromDictionary:@{ @"event": @"start", @"ms": ms(complete - started), @"cpu": ms(cpu), @"frames": @(frames), @"rows": rowCount() }];
        say(line);
        ready();
    };
    after(0.05, wait);
}

// What the main thread does between two steps: everything from waking up to falling asleep again.

static uint64_t awake, awakeTime, busy, busyTime;

static void addTime(void) {
    uint64_t wall = clockNow(), thread = threadTime();
    busy += wall - awake;
    busyTime += thread - awakeTime;
    awake = wall;
    awakeTime = thread;
}

static void watchPasses(void) {
    CFRunLoopObserverRef wake = CFRunLoopObserverCreateWithHandler(NULL, kCFRunLoopAfterWaiting, true, LONG_MIN, ^(CFRunLoopObserverRef o, CFRunLoopActivity a) {
        awake = clockNow();
        awakeTime = threadTime();
    });
    CFRunLoopAddObserver(CFRunLoopGetMain(), wake, kCFRunLoopCommonModes);
    endOfPass(^{ addTime(); });
}

typedef struct { uint64_t busy, busyTime, process; } Step;

/// The times since the last step. This runs while the main thread is awake, so what it is in the middle of counts up to here.
static Step takeStep(void) {
    static uint64_t process;
    addTime();
    uint64_t now = processTime();
    Step step = { busy, busyTime, now - process };
    process = now;
    busy = busyTime = 0;
    return step;
}

static NSArray *column(NSData *steps, size_t offset) {
    NSMutableArray *values = [NSMutableArray array];
    for (size_t i = 0; i < steps.length / sizeof(Step); i++) [values addObject:ms(*(uint64_t *)((char *)steps.bytes + i * sizeof(Step) + offset))];
    return values;
}

static NSDictionary *times(NSString *event, NSData *steps, NSDictionary *more) {
    NSMutableDictionary *line = [@{ @"event": event, @"busy": column(steps, offsetof(Step, busy)), @"cpu": column(steps, offsetof(Step, busyTime)), @"process": column(steps, offsetof(Step, process)) } mutableCopy];
    [line addEntriesFromDictionary:conditions()];
    [line addEntriesFromDictionary:more];
    return line;
}

@interface Ticker : NSObject
@property (copy) void (^block)(CADisplayLink *);
@end
@implementation Ticker
- (void)tick:(CADisplayLink *)link { self.block(link); }
@end

static void everyFrame(void (^block)(CADisplayLink *)) {
    Ticker *ticker = [Ticker new];
    ticker.block = block;
    CADisplayLink *link = [window.contentView displayLinkWithTarget:ticker selector:@selector(tick:)];
    [link addToRunLoop:NSRunLoop.mainRunLoop forMode:NSRunLoopCommonModes];
}

/// One event of the wheel per frame of the display, 100 points each.
static void scroll(void) {
    const int frames = 600;
    NSScrollView *view = list();
    NSMutableData *steps = [NSMutableData data];
    __block int count = 0, late = 0;
    __block double last = 0, top = view.contentView.bounds.origin.y;
    uint64_t begin = clockNow();
    everyFrame(^(CADisplayLink *link) {
        Step step = takeStep();
        if (count > 0) [steps appendBytes:&step length:sizeof step];
        if (last && link.timestamp - last > 1.5 * link.duration) late++;
        last = link.timestamp;
        if (count++ == frames) {
            say(times(@"scroll", steps, @{ @"late": @(late), @"ms": ms(clockNow() - begin), @"points": @(view.contentView.bounds.origin.y - top), @"interval": @(link.duration * 1e3) }));
            [link invalidate];
            return;
        }
        CGEventRef wheel = CGEventCreateScrollWheelEvent2(NULL, kCGScrollEventUnitPixel, 1, -100, 0, 0);
        [view scrollWheel:[NSEvent eventWithCGEvent:wheel]];
        CFRelease(wheel);
    });
}

static void key(NSString *text, unsigned short code) {
    for (int down = 1; down >= 0; down--) {
        [window sendEvent:[NSEvent keyEventWithType:down ? NSEventTypeKeyDown : NSEventTypeKeyUp location:NSZeroPoint modifierFlags:0 timestamp:NSProcessInfo.processInfo.systemUptime
                                       windowNumber:window.windowNumber context:nil characters:text charactersIgnoringModifiers:text isARepeat:NO keyCode:code]];
    }
}

/// Types a word and deletes it again, three times, ten keys a second.
static void type(void) {
    NSString *text = @"red chair";
    NSMutableData *steps = [NSMutableData data];
    NSMutableArray *rows = [NSMutableArray array];
    [window makeFirstResponder:field()];
    int each = 2 * (int)text.length, all = 3 * each;
    __block void (^next)(int);
    next = ^(int i) {
        Step step = takeStep();
        if (i > 0) {
            [steps appendBytes:&step length:sizeof step];
            [rows addObject:rowCount()];
        }
        if (i == all) {
            say(times(@"type", steps, @{ @"rows": rows }));
            exit(0);
        }
        int at = i % each;
        if (at < (int)text.length) key([text substringWithRange:NSMakeRange(at, 1)], 0);
        else key(@"\x7f", 51);
        after(0.1, ^{ next(i + 1); });
    };
    after(1, ^{ next(0); });
}

static void steps(void);

static void ready(void) {
    if ([mode isEqual:@"start"]) exit(0);
    if ([mode isEqual:@"steps"]) return steps();
    if ([mode isEqual:@"idle"]) return;
    watchPasses();
    after(0.5, ^{ [mode isEqual:@"type"] ? type() : scroll(); });
}

// Steps for tests. Things are found by their identifier for accessibility.

static id ask(id element, SEL selector, NSString *attribute) {
    if (selector && [element respondsToSelector:selector]) return ((id (*)(id, SEL))objc_msgSend)(element, selector);
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wdeprecated-declarations"
    return [[element accessibilityAttributeNames] containsObject:attribute] ? [element accessibilityAttributeValue:attribute] : nil;
#pragma clang diagnostic pop
}

static BOOL is(id element, SEL selector, NSString *attribute) {
    if ([element respondsToSelector:selector]) return ((BOOL (*)(id, SEL))objc_msgSend)(element, selector);
    return [ask(element, selector, attribute) boolValue];
}

static NSRect place(id element) {
    if ([element respondsToSelector:@selector(accessibilityFrame)]) return [element accessibilityFrame];
    NSValue *origin = ask(element, NULL, NSAccessibilityPositionAttribute), *size = ask(element, NULL, NSAccessibilitySizeAttribute);
    return (NSRect){ origin.pointValue, size.sizeValue };
}

static void walk(id element, NSMutableArray *all) {
    // Controls are there as their cells, which don't know the identifier.
    BOOL isCell = [element isKindOfClass:NSCell.class];
    NSString *name = ask(isCell && [element controlView].accessibilityIdentifier.length ? [element controlView] : element, @selector(accessibilityIdentifier), NSAccessibilityIdentifierAttribute);
    // The parts of a segmented control have only a title.
    if (!name.length && [ask(element, @selector(accessibilityRole), NSAccessibilityRoleAttribute) isEqual:NSAccessibilityRadioButtonRole])
        name = [ask(element, @selector(accessibilityLabel), NSAccessibilityDescriptionAttribute) ?: ask(element, @selector(accessibilityTitle), NSAccessibilityTitleAttribute) lowercaseString];
    if (name.length) {
        NSRect f = [window convertRectFromScreen:place(element)];
        NSString *(^text)(SEL, NSString *) = ^(SEL selector, NSString *attribute) { return [NSString stringWithFormat:@"%@", ask(element, selector, attribute) ?: @""]; };
        [all addObject:@{ @"id": name, @"value": text(@selector(accessibilityValue), NSAccessibilityValueAttribute), @"label": text(@selector(accessibilityLabel), NSAccessibilityDescriptionAttribute),
                          @"title": text(@selector(accessibilityTitle), NSAccessibilityTitleAttribute), @"enabled": @(is(element, @selector(isAccessibilityEnabled), NSAccessibilityEnabledAttribute)),
                          @"selected": @(is(element, @selector(isAccessibilitySelected), NSAccessibilitySelectedAttribute)), @"focused": @(is(element, @selector(isAccessibilityFocused), NSAccessibilityFocusedAttribute)),
                          @"x": @(NSMinX(f)), @"y": @(NSMinY(f)), @"width": @(NSWidth(f)), @"height": @(NSHeight(f)) }];
    }
    if ([element isKindOfClass:NSControl.class] && ![element isKindOfClass:NSTableView.class] && ![element isKindOfClass:NSSegmentedControl.class]) return;
    // Only the rows that can be seen: asking for all 10,000 takes minutes.
    NSArray *parts = [element isKindOfClass:NSTableView.class] ? [element accessibilityVisibleRows] : ask(element, @selector(accessibilityChildren), NSAccessibilityChildrenAttribute);
    for (id part in parts) walk(part, all);
}

static NSArray *elements(void) {
    NSMutableArray *all = [NSMutableArray array];
    walk(window, all);
    return all;
}

static void click(double x, double y) {
    for (int down = 1; down >= 0; down--) {
        NSEvent *event = [NSEvent mouseEventWithType:down ? NSEventTypeLeftMouseDown : NSEventTypeLeftMouseUp location:NSMakePoint(x, y) modifierFlags:0
                                           timestamp:NSProcessInfo.processInfo.systemUptime windowNumber:window.windowNumber context:nil eventNumber:0 clickCount:1 pressure:down];
        [NSApp postEvent:event atStart:NO];
    }
}

static void hideEffects(CALayer *layer, NSMutableArray *hidden) {
    // The blur under the title bar comes out black in a picture.
    if (!layer.hidden && [NSStringFromClass([(id)layer.delegate class]) containsString:@"ScrollPocket"]) {
        layer.hidden = YES;
        [hidden addObject:layer];
    }
    for (CALayer *part in layer.sublayers) hideEffects(part, hidden);
}

/// What the layers of this window hold, and nothing else of the screen.
static void picture(NSString *path) {
    CALayer *layer = window.contentView.superview.layer;
    NSRect part = window.contentLayoutRect;
    CGFloat scale = window.backingScaleFactor;
    NSBitmapImageRep *image = [[NSBitmapImageRep alloc] initWithBitmapDataPlanes:NULL pixelsWide:NSWidth(part) * scale pixelsHigh:NSHeight(part) * scale bitsPerSample:8 samplesPerPixel:4
                                                                        hasAlpha:YES isPlanar:NO colorSpaceName:NSDeviceRGBColorSpace bytesPerRow:0 bitsPerPixel:0];
    CGContextRef context = [NSGraphicsContext graphicsContextWithBitmapImageRep:image].CGContext;
    CGContextScaleCTM(context, scale, scale);
    CGContextSetGrayFillColor(context, 1, 1);
    CGContextFillRect(context, CGRectMake(0, 0, NSWidth(part), NSHeight(part)));
    if (layer.geometryFlipped) {
        CGContextTranslateCTM(context, 0, NSHeight(part));
        CGContextScaleCTM(context, 1, -1);
        CGContextTranslateCTM(context, 0, NSHeight(part) - NSHeight(layer.bounds));
    }
    NSMutableArray<CALayer *> *hidden = [NSMutableArray array];
    [CATransaction begin];
    hideEffects(layer, hidden);
    [layer renderInContext:context];
    for (CALayer *part in hidden) part.hidden = NO;
    [CATransaction commit];
    [[image representationUsingType:NSBitmapImageFileTypePNG properties:@{}] writeToFile:path atomically:YES];
}

static void act(NSDictionary *step) {
    NSString *what = step[@"do"];
    if ([what isEqual:@"click"]) click([step[@"x"] doubleValue], [step[@"y"] doubleValue]);
    else if ([what isEqual:@"type"]) for (NSUInteger i = 0; i < [step[@"text"] length]; i++) key([step[@"text"] substringWithRange:NSMakeRange(i, 1)], 0);
    else if ([what isEqual:@"key"]) key(step[@"text"], [step[@"code"] unsignedShortValue]);
    else if ([what isEqual:@"all"]) [NSApp sendAction:@selector(selectAll:) to:window.firstResponder from:nil];
    else if ([what isEqual:@"scroll"]) {
        [list().contentView scrollToPoint:NSMakePoint(0, [step[@"y"] doubleValue])];
        [list() reflectScrolledClipView:list().contentView];
    } else if ([what isEqual:@"picture"]) picture(step[@"path"]);
}

static void steps(void) {
    // SwiftUI makes its elements only when something asks for them that says it is a screen reader.
    [(id)NSApp accessibilitySetValue:@YES forAttribute:@"AXEnhancedUserInterface"];
    dispatch_async(dispatch_get_global_queue(QOS_CLASS_DEFAULT, 0), ^{
        char *line = NULL;
        size_t size = 0;
        while (getline(&line, &size, stdin) > 0) {
            NSDictionary *step = [NSJSONSerialization JSONObjectWithData:[NSData dataWithBytes:line length:strlen(line)] options:0 error:nil];
            dispatch_sync(dispatch_get_main_queue(), ^{ act(step); });
            usleep(1000 * (useconds_t)[step[@"wait"] intValue]);
            dispatch_sync(dispatch_get_main_queue(), ^{ say(@{ @"event": @"step", @"elements": elements() }); });
        }
        exit(0);
    });
}

__attribute__((constructor)) static void begin(void) {
    const char *value = getenv("BENCH");
    if (!value) return;
    mode = @(value);
    struct kinfo_proc info;
    size_t size = sizeof info;
    sysctl((int[]){ CTL_KERN, KERN_PROC, KERN_PROC_PID, getpid() }, 4, &info, &size, NULL, 0);
    started = info.kp_proc.p_starttime.tv_sec * NSEC_PER_SEC + info.kp_proc.p_starttime.tv_usec * NSEC_PER_USEC;
    // Light, and with nothing from last time. Changing the appearance later would draw everything twice.
    [NSUserDefaults.standardUserDefaults setVolatileDomain:@{ @"NSQuitAlwaysKeepsWindows": @NO, @"NSRequiresAquaSystemAppearance": @YES } forName:NSArgumentDomain];
    takeOver();
    void (^on)(NSNotificationName, void (^)(void)) = ^(NSNotificationName name, void (^block)(void)) {
        [NSNotificationCenter.defaultCenter addObserverForName:name object:nil queue:nil usingBlock:^(NSNotification *n) { block(); }];
    };
    // Without a place in the Dock, so that nothing makes it the active program.
    on(NSApplicationWillFinishLaunchingNotification, ^{ [NSApp setActivationPolicy:NSApplicationActivationPolicyAccessory]; });
    on(NSApplicationDidFinishLaunchingNotification, ^{ [NSApp setActivationPolicy:NSApplicationActivationPolicyAccessory]; });
    on(NSApplicationDidBecomeActiveNotification, ^{ wasActive = YES; });
    watchStart();
}
