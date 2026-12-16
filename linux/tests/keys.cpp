#include "keys.h"

#include <cstdlib>
#include <iostream>

namespace {
using fcitx::KeyState;
constexpr uint64_t now = 1780123456789ULL;

void expect(fcitx::KeySym sym, fcitx::KeyStates states, bool release,
            uint32_t key, uint32_t flags = 0, uint32_t character = 0) {
    const fcitx::Key raw(sym, states);
    auto event = hoho::translateKey(raw, release, now);
    if (!event || event->key != key || event->flags != flags ||
        event->character != character || event->before_caret ||
        event->time_ms != now) {
        std::cerr << "Incorrect event for " << raw.toString()
                  << " states=" << states.toInteger() << " release=" << release
                  << '\n';
        std::exit(EXIT_FAILURE);
    }
}

void ignore(fcitx::KeySym sym, fcitx::KeyStates states, bool release) {
    const fcitx::Key raw(sym, states);
    if (hoho::translateKey(raw, release, now)) {
        std::cerr << "Unexpected event for " << raw.toString() << '\n';
        std::exit(EXIT_FAILURE);
    }
}
} // namespace

int main() {
    using S = KeyState;
    expect(FcitxKey_h, S::NoState, false, HOHO_KEY_CHARACTER, 0, 'h');
    expect(FcitxKey_i, S::Repeat, false, HOHO_KEY_CHARACTER, 0, 'i');
    expect(FcitxKey_space, S::NoState, false, HOHO_KEY_SPACE);
    expect(FcitxKey_Return, S::NoState, false, HOHO_KEY_RETURN);
    expect(FcitxKey_KP_Enter, S::NumLock, false, HOHO_KEY_RETURN);
    expect(FcitxKey_BackSpace, S::Ctrl, false, HOHO_KEY_BACKSPACE,
           HOHO_FLAG_CONTROL);
    expect(FcitxKey_ISO_Left_Tab, S::NoState, false, HOHO_KEY_TAB, HOHO_FLAG_SHIFT);
    expect(FcitxKey_Tab, S::NoState, false, HOHO_KEY_TAB);
    expect(FcitxKey_Escape, S::NoState, false, HOHO_KEY_ESCAPE);
    expect(FcitxKey_KP_Delete, S::NoState, false, HOHO_KEY_DELETE);
    expect(FcitxKey_Left, S::Shift, false, HOHO_KEY_LEFT, HOHO_FLAG_SHIFT);
    expect(FcitxKey_KP_Right, S::NoState, false, HOHO_KEY_RIGHT);
    expect(FcitxKey_Up, S::NoState, false, HOHO_KEY_UP);
    expect(FcitxKey_Down, S::NoState, false, HOHO_KEY_DOWN);
    expect(FcitxKey_Page_Up, S::NoState, false, HOHO_KEY_PAGE_UP);
    expect(FcitxKey_KP_Page_Down, S::NoState, false, HOHO_KEY_PAGE_DOWN);
    expect(FcitxKey_Home, S::NoState, false, HOHO_KEY_HOME);
    expect(FcitxKey_KP_End, S::NoState, false, HOHO_KEY_END);

    for (unsigned i = 0; i < 10; ++i) {
        expect(static_cast<fcitx::KeySym>(FcitxKey_0 + i), S::NoState, false,
               HOHO_KEY_CHARACTER, 0, '0' + i);
        expect(static_cast<fcitx::KeySym>(FcitxKey_KP_0 + i), S::NumLock,
               false, HOHO_KEY_CHARACTER, 0, '0' + i);
    }
    expect(FcitxKey_KP_Decimal, S::NumLock, false, HOHO_KEY_CHARACTER, 0, '.');
    expect(FcitxKey_semicolon, S::NoState, false, HOHO_KEY_CHARACTER, 0, ';');

    // The raw modifier mask on release may describe the state *before*
    // release. A lingering Shift bit would defeat tap-to-switch.
    expect(FcitxKey_Shift_L, S::NoState, false, HOHO_KEY_LEFT_SHIFT, HOHO_FLAG_SHIFT);
    expect(FcitxKey_Shift_R, S::NoState, false, HOHO_KEY_RIGHT_SHIFT, HOHO_FLAG_SHIFT);
    expect(FcitxKey_Shift_L, S::Shift, true, HOHO_KEY_LEFT_SHIFT,
           HOHO_FLAG_RELEASE);
    expect(FcitxKey_Shift_R, S::NoState, true, HOHO_KEY_RIGHT_SHIFT, HOHO_FLAG_RELEASE);
    expect(FcitxKey_Shift_R, S::Ctrl_Shift, true, HOHO_KEY_RIGHT_SHIFT,
           HOHO_FLAG_RELEASE | HOHO_FLAG_CONTROL);
    expect(FcitxKey_space, S::Shift, false, HOHO_KEY_SPACE, HOHO_FLAG_SHIFT);
    expect(FcitxKey_A, S::Shift, false, HOHO_KEY_CHARACTER, HOHO_FLAG_SHIFT,
           'A');
    expect(FcitxKey_exclam, S::Shift, false, HOHO_KEY_CHARACTER, HOHO_FLAG_SHIFT,
           '!');
    expect(FcitxKey_t, S::Ctrl, false, HOHO_KEY_CHARACTER, HOHO_FLAG_CONTROL,
           't');
    expect(FcitxKey_F, S::Ctrl_Shift, false, HOHO_KEY_CHARACTER,
           HOHO_FLAG_CONTROL | HOHO_FLAG_SHIFT, 'F');
    expect(FcitxKey_period, S::Ctrl, false, HOHO_KEY_CHARACTER,
           HOHO_FLAG_CONTROL, '.');
    expect(FcitxKey_p, S::Alt, false, HOHO_KEY_CHARACTER, HOHO_FLAG_OPTION, 'p');
    expect(FcitxKey_p, S::Super, false, HOHO_KEY_CHARACTER, HOHO_FLAG_COMMAND,
           'p');
    expect(FcitxKey_p, S::Super2, false, HOHO_KEY_CHARACTER, HOHO_FLAG_COMMAND,
           'p');
    expect(FcitxKey_Control_L, S::NoState, false, HOHO_KEY_OTHER_MODIFIER);
    expect(FcitxKey_Control_L, S::Ctrl, true, HOHO_KEY_OTHER_MODIFIER,
           HOHO_FLAG_CONTROL | HOHO_FLAG_RELEASE);
    expect(FcitxKey_Caps_Lock, S::NoState, false, HOHO_KEY_CAPS_LOCK,
           HOHO_FLAG_CAPS_LOCK);
    expect(FcitxKey_Caps_Lock, S::CapsLock, false, HOHO_KEY_CAPS_LOCK,
           HOHO_FLAG_RELEASE);
    expect(FcitxKey_A, S::CapsLock, false, HOHO_KEY_CHARACTER,
           HOHO_FLAG_CAPS_LOCK, 'A');

    // These must invalidate a Shift gesture without selecting a candidate.
    expect(FcitxKey_ISO_Level3_Shift, S::NoState, false, HOHO_KEY_OTHER_MODIFIER);
    expect(FcitxKey_at, S::Mod5, false, HOHO_KEY_OTHER, HOHO_FLAG_OPTION);
    expect(FcitxKey_F8, S::Shift, false, HOHO_KEY_OTHER, HOHO_FLAG_SHIFT);
    expect(FcitxKey_dead_acute, S::NoState, false, HOHO_KEY_OTHER);
    expect(FcitxKey_None, S::NoState, false, HOHO_KEY_OTHER);
    ignore(FcitxKey_Shift_L, S::Repeat, false);
    ignore(FcitxKey_Caps_Lock, S::CapsLock, true);
    ignore(FcitxKey_Return, S::NoState, true);
    ignore(FcitxKey_space, S::Shift, true);
    ignore(FcitxKey_i, S::NoState, true);
    ignore(FcitxKey_F8, S::NoState, true);
}
