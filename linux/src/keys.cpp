#include "keys.h"

namespace hoho {
namespace {
using State = fcitx::KeyState;

uint32_t flags(fcitx::KeyStates states) {
    uint32_t result = 0;
    if (states.test(State::Shift)) {
        result |= HOHO_FLAG_SHIFT;
    }
    if (states.test(State::Ctrl)) {
        result |= HOHO_FLAG_CONTROL;
    }
    if (states.testAny(fcitx::KeyStates{State::Alt, State::Mod5})) {
        result |= HOHO_FLAG_OPTION;
    }
    if (states.testAny(fcitx::KeyStates{State::Super, State::Super2, State::Meta,
                                        State::Hyper, State::Hyper2})) {
        result |= HOHO_FLAG_COMMAND;
    }
    if (states.test(State::CapsLock)) {
        result |= HOHO_FLAG_CAPS_LOCK;
    }
    return result;
}

uint32_t keyCode(const fcitx::Key &raw, HohoKeyEvent &event) {
    switch (raw.sym()) {
    case FcitxKey_Shift_L:
        return HOHO_KEY_LEFT_SHIFT;
    case FcitxKey_Shift_R:
        return HOHO_KEY_RIGHT_SHIFT;
    case FcitxKey_Caps_Lock:
        return HOHO_KEY_CAPS_LOCK;
    case FcitxKey_ISO_Level3_Shift:
    case FcitxKey_ISO_Level5_Shift:
    case FcitxKey_Mode_switch:
    case FcitxKey_Num_Lock:
        return HOHO_KEY_OTHER_MODIFIER;
    case FcitxKey_space:
    case FcitxKey_KP_Space:
        return HOHO_KEY_SPACE;
    case FcitxKey_Return:
    case FcitxKey_Linefeed:
    case FcitxKey_KP_Enter:
        return HOHO_KEY_RETURN;
    case FcitxKey_BackSpace:
        return HOHO_KEY_BACKSPACE;
    case FcitxKey_Escape:
        return HOHO_KEY_ESCAPE;
    case FcitxKey_ISO_Left_Tab:
        event.flags |= HOHO_FLAG_SHIFT;
        [[fallthrough]];
    case FcitxKey_Tab:
    case FcitxKey_KP_Tab:
        return HOHO_KEY_TAB;
    case FcitxKey_Up:
    case FcitxKey_KP_Up:
        return HOHO_KEY_UP;
    case FcitxKey_Down:
    case FcitxKey_KP_Down:
        return HOHO_KEY_DOWN;
    case FcitxKey_Left:
    case FcitxKey_KP_Left:
        return HOHO_KEY_LEFT;
    case FcitxKey_Right:
    case FcitxKey_KP_Right:
        return HOHO_KEY_RIGHT;
    case FcitxKey_Page_Up:
    case FcitxKey_KP_Page_Up:
        return HOHO_KEY_PAGE_UP;
    case FcitxKey_Page_Down:
    case FcitxKey_KP_Page_Down:
        return HOHO_KEY_PAGE_DOWN;
    case FcitxKey_Delete:
    case FcitxKey_KP_Delete:
        return HOHO_KEY_DELETE;
    case FcitxKey_Home:
    case FcitxKey_KP_Home:
        return HOHO_KEY_HOME;
    case FcitxKey_End:
    case FcitxKey_KP_End:
        return HOHO_KEY_END;
    default:
        break;
    }

    if (raw.isModifier()) {
        return HOHO_KEY_OTHER_MODIFIER;
    }
    // Leave AltGr, dead keys and unmapped symbols to the application. The
    // engine still needs their press to invalidate a pending Shift tap.
    if (!raw.states().test(State::Mod5)) {
        const auto ch = fcitx::Key::keySymToUnicode(raw.sym());
        if (ch >= 0x21 && ch <= 0x7e) {
            event.character = ch;
            return HOHO_KEY_CHARACTER;
        }
    }
    return HOHO_KEY_OTHER;
}
} // namespace

std::optional<HohoKeyEvent> translateKey(const fcitx::Key &rawKey,
                                         bool release, uint64_t nowMs) {
    HohoKeyEvent event{HOHO_KEY_OTHER, 0, flags(rawKey.states()), nowMs, nullptr};
    event.key = keyCode(rawKey, event);
    switch (event.key) {
    case HOHO_KEY_LEFT_SHIFT:
    case HOHO_KEY_RIGHT_SHIFT:
        // XKB supplies the state before this edge. HoHo needs the state
        // after it, in particular an unshifted release for a lone tap.
        if (release) {
            event.flags &= ~HOHO_FLAG_SHIFT;
        } else {
            event.flags |= HOHO_FLAG_SHIFT;
        }
        break;
    case HOHO_KEY_CAPS_LOCK:
        // The engine wants lock on/off, not the physical key up/down pair.
        if (release) {
            return std::nullopt;
        }
        release = rawKey.states().test(State::CapsLock);
        event.flags ^= HOHO_FLAG_CAPS_LOCK;
        break;
    case HOHO_KEY_OTHER_MODIFIER:
        break;
    default:
        return release ? std::nullopt : std::optional<HohoKeyEvent>(event);
    }
    if (release) {
        event.flags |= HOHO_FLAG_RELEASE;
    } else if (rawKey.states().test(State::Repeat)) {
        return std::nullopt;
    }
    return event;
}

} // namespace hoho
