// Declarations for ScreenSaver.framework classes subclassed by modern macOS `.appex` screensavers.
// Exported by ScreenSaver.framework on macOS 14+ (Sonoma/Sequoia/macOS 26).
#import <AppKit/AppKit.h>
#import <ScreenSaver/ScreenSaver.h>

NS_ASSUME_NONNULL_BEGIN

@interface ScreenSaverExtension : NSObject
- (instancetype)init;
@end

@interface ScreenSaverViewController : NSViewController
@end

@interface ScreenSaverConfigurationViewController : NSViewController
- (void)configureSheetWillPresent;
- (void)configureSheetDidEnd;
@end

NS_ASSUME_NONNULL_END
