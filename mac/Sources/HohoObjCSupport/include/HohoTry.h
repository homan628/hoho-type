#import <Foundation/Foundation.h>

NS_ASSUME_NONNULL_BEGIN

/// Runs the block and returns NO if it raised an Objective-C exception.
/// Calls into the client app go through a remote proxy that can raise; an
/// uncaught exception would end the input method process.
BOOL HohoTry(void (NS_NOESCAPE ^block)(void));

NS_ASSUME_NONNULL_END
