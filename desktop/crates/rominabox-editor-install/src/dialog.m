#import <AppKit/AppKit.h>

@interface EditorInstall : NSObject <NSApplicationDelegate>
@property(nonatomic,copy) NSString *request;
@property(nonatomic) int answer;
@end
@implementation EditorInstall
- (BOOL)application:(NSApplication *)app openFile:(NSString *)filename {
    if (self.request) return NO;
    self.request = filename;
    return YES;
}
- (void)accept:(id)sender { self.answer = 1; }
- (void)cancel:(id)sender { self.answer = -1; }
@end

static EditorInstall *session;
static void pump(double seconds) {
    NSDate *deadline = [NSDate dateWithTimeIntervalSinceNow:seconds];
    NSEvent *event;
    while ((event = [NSApp nextEventMatchingMask:NSEventMaskAny untilDate:deadline
                                         inMode:NSDefaultRunLoopMode dequeue:YES])) {
        [NSApp sendEvent:event];
        if (session.answer) break;
    }
    [NSApp updateWindows];
}

const char *open_request(int *update) {
    @autoreleasepool {
        [NSApplication sharedApplication];
        session = [EditorInstall new];
        NSApp.delegate = session;
        [NSApp finishLaunching];
        NSDate *end = [NSDate dateWithTimeIntervalSinceNow:5];
        while (!session.request && end.timeIntervalSinceNow > 0) pump(0.05);
        *update = [NSWorkspace.sharedWorkspace URLsForApplicationsWithBundleIdentifier:@"com.rominabox.desktop"].count > 0;
        return session.request.fileSystemRepresentation ? strdup(session.request.fileSystemRepresentation) : NULL;
    }
}

int show_dialog(const char *title, const char *body, const char *action, double fraction, int cancel) {
    static NSPanel *panel;
    static NSTextField *heading, *text;
    static NSButton *accept, *dismiss;
    static NSProgressIndicator *bar;
    @autoreleasepool {
        if (!panel) {
            panel = [[NSPanel alloc] initWithContentRect:NSMakeRect(0,0,440,226)
                styleMask:NSWindowStyleMaskTitled backing:NSBackingStoreBuffered defer:NO];
            panel.title = @"ROM-in-a-Box";
            panel.collectionBehavior = NSWindowCollectionBehaviorCanJoinAllSpaces|NSWindowCollectionBehaviorFullScreenAuxiliary;
            panel.level = NSFloatingWindowLevel;
            panel.hidesOnDeactivate = NO;
            heading = [NSTextField labelWithString:@""];
            heading.font = [NSFont boldSystemFontOfSize:18];
            heading.frame = NSMakeRect(24,175,392,30);
            text = [NSTextField wrappingLabelWithString:@""];
            text.frame = NSMakeRect(24,84,392,84);
            accept = [NSButton buttonWithTitle:@"" target:session action:@selector(accept:)];
            accept.frame = NSMakeRect(310,16,112,32);
            accept.keyEquivalent = @"\r";
            dismiss = [NSButton buttonWithTitle:@"Cancel" target:session action:@selector(cancel:)];
            dismiss.frame = NSMakeRect(204,16,100,32);
            dismiss.keyEquivalent = @"\033";
            bar = [[NSProgressIndicator alloc] initWithFrame:NSMakeRect(24,57,392,14)];
            bar.maxValue = 1;
            for (NSView *view in @[heading,text,bar,accept,dismiss]) [panel.contentView addSubview:view];
            [panel center];
            [panel makeKeyAndOrderFront:nil];
            [NSApp activateIgnoringOtherApps:YES];
        }
        heading.stringValue = @(title);
        text.stringValue = @(body);
        accept.title = @(action);
        accept.hidden = !*action;
        dismiss.enabled = cancel;
        bar.hidden = fraction > 1;
        bar.indeterminate = fraction < 0;
        if (fraction < 0) [bar startAnimation:nil];
        else { [bar stopAnimation:nil]; bar.doubleValue = fraction; }
        pump(0.001);
        int answer = session.answer;
        session.answer = 0;
        return answer;
    }
}

int replace_builder(const char *path, const char *version) {
    @autoreleasepool {
        NSString *identifier = @"com.rominabox.desktop";
        NSURL *source = [NSURL fileURLWithPath:@(path)];
        NSBundle *bundle = [NSBundle bundleWithURL:source];
        if (![bundle.bundleIdentifier isEqual:identifier] ||
            ![bundle.infoDictionary[@"CFBundleShortVersionString"] isEqual:@(version)]) return 0;
        BOOL handles = NO;
        for (NSDictionary *type in bundle.infoDictionary[@"CFBundleDocumentTypes"])
            if ([type[@"CFBundleTypeExtensions"] containsObject:@"ribsettings"]) handles = YES;
        if (!handles) return 0;
        NSURL *dest = [source.URLByDeletingLastPathComponent.URLByDeletingLastPathComponent
                       URLByAppendingPathComponent:@"ROM-in-a-Box.app"];
        NSFileManager *fm = NSFileManager.defaultManager;
        if (![fm fileExistsAtPath:dest.path])
            return [fm moveItemAtURL:source toURL:dest error:nil];
        NSNumber *link = nil;
        if (![dest getResourceValue:&link forKey:NSURLIsSymbolicLinkKey error:nil] || link.boolValue) return 0;
        NSBundle *old = [NSBundle bundleWithURL:dest];
        if (![old.bundleIdentifier isEqual:identifier] ||
            [old.infoDictionary[@"CFBundleShortVersionString"] compare:@(version) options:NSNumericSearch] == NSOrderedDescending)
            return 0;
        if ([NSRunningApplication runningApplicationsWithBundleIdentifier:identifier].count) return 2;
        return [fm replaceItemAtURL:dest withItemAtURL:source backupItemName:nil
              options:NSFileManagerItemReplacementUsingNewMetadataOnly resultingItemURL:nil error:nil];
    }
}
