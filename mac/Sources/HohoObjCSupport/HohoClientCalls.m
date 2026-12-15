#import "HohoClientCalls.h"

/// The selectors used here, as IMKTextInput declares them. Declared locally so
/// this target does not need InputMethodKit.
@protocol HohoTextInputCalls
- (nullable NSAttributedString *)attributedSubstringFromRange:(NSRange)range;
- (nullable NSString *)stringFromRange:(NSRange)range actualRange:(NSRangePointer)actualRange;
- (nullable NSDictionary *)attributesForCharacterIndex:(NSUInteger)index
                                   lineHeightRectangle:(NSRect *)lineRect;
- (NSRect)firstRectForCharacterRange:(NSRange)range actualRange:(NSRangePointer)actualRange;
- (nullable NSString *)bundleIdentifier;
@end

NSString *HohoClientString(id client, NSRange range) {
  if (range.location == NSNotFound || range.length == 0 || range.length == NSNotFound) return nil;
  id<HohoTextInputCalls> input = (id<HohoTextInputCalls>)client;
  @try {
    id attributed = [input attributedSubstringFromRange:range];
    if ([attributed isKindOfClass:[NSAttributedString class]]) {
      return [[(NSAttributedString *)attributed string] copy];
    }
  } @catch (NSException *exception) {
  }
  @try {
    NSRange actual = NSMakeRange(NSNotFound, 0);
    id string = [input stringFromRange:range actualRange:&actual];
    if ([string isKindOfClass:[NSString class]]) return [(NSString *)string copy];
  } @catch (NSException *exception) {
  }
  return nil;
}

BOOL HohoClientLineRect(id client, NSUInteger index, NSRect *rect) {
  NSRect line = NSZeroRect;
  @try {
    (void)[(id<HohoTextInputCalls>)client attributesForCharacterIndex:index lineHeightRectangle:&line];
  } @catch (NSException *exception) {
    return NO;
  }
  *rect = line;
  return YES;
}

BOOL HohoClientFirstRect(id client, NSRange range, NSRect *rect) {
  if (range.location == NSNotFound) return NO;
  NSRange actual = NSMakeRange(NSNotFound, 0);
  NSRect first = NSZeroRect;
  @try {
    first = [(id<HohoTextInputCalls>)client firstRectForCharacterRange:range actualRange:&actual];
  } @catch (NSException *exception) {
    return NO;
  }
  *rect = first;
  return YES;
}

NSString *HohoClientBundleIdentifier(id client) {
  @try {
    id identifier = [(id<HohoTextInputCalls>)client bundleIdentifier];
    if ([identifier isKindOfClass:[NSString class]]) return [(NSString *)identifier copy];
  } @catch (NSException *exception) {
  }
  return nil;
}
