#pragma once

#include <cstdint>
#include <optional>

#include <fcitx-utils/key.h>
#include "hoho.h"

namespace hoho {

// Use KeyEvent::rawKey() so Shift and Caps Lock survive normalization.
// The caller supplies before_caret while dispatching the returned event.
std::optional<HohoKeyEvent> translateKey(const fcitx::Key &rawKey,
                                         bool release, uint64_t nowMs);

} // namespace hoho
