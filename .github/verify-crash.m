#import <AppKit/AppKit.h>
int main(int argc, char **argv) {
    @autoreleasepool {
        NSView *row = [NSView new];
        NSView *slot = [NSView new];
        NSButton *settings = [NSButton new];
        if (argc > 1) {
            [row addSubview:slot];
            [row addSubview:settings];
        }
        [slot.widthAnchor constraintEqualToAnchor:settings.widthAnchor].active = YES;
    }
    return 0;
}
