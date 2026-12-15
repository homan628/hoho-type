#import <Foundation/Foundation.h>

NS_ASSUME_NONNULL_BEGIN

/// Calls to the app's text input (the IMKTextInput object InputMethodKit
/// hands the controller) that are unsafe from Swift: they take pointers that
/// InputMethodKit writes through without checking, or return objects that
/// Swift would bridge without checking their class. Each one passes real
/// pointers, checks the class of what comes back and catches Objective-C
/// exceptions. A call that fails answers nil or NO.

/// The document's text in `range` (UTF-16): attributedSubstringFromRange:,
/// then stringFromRange:actualRange: with a real pointer.
NSString *_Nullable HohoClientString(id client, NSRange range);

/// attributesForCharacterIndex:lineHeightRectangle: with a real rectangle;
/// the dictionary it returns is not looked at.
BOOL HohoClientLineRect(id client, NSUInteger index, NSRect *rect);

/// firstRectForCharacterRange:actualRange: with a real pointer.
BOOL HohoClientFirstRect(id client, NSRange range, NSRect *rect);

/// bundleIdentifier, nil unless it is a string.
NSString *_Nullable HohoClientBundleIdentifier(id client);

NS_ASSUME_NONNULL_END
