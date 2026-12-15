#include <ghostty/vt.h>

// Keep the versioned options structs on the header side of the ABI.
GhosttyTerminal new_terminal(uint16_t cols, uint16_t rows) {
    GhosttyTerminal t = NULL;
    return ghostty_terminal_new(NULL, &t, cols, rows) == GHOSTTY_SUCCESS ? t : NULL;
}

size_t frame(GhosttyTerminal t, uint8_t *buf, size_t cap) {
    GhosttyFormatter fmt = NULL;
#ifdef GHOSTTY_FORMATTER_EXTRAS_NONE
    if (ghostty_formatter_terminal_new(NULL, &fmt, t) != GHOSTTY_SUCCESS) return SIZE_MAX;
    GhosttyFormatterFormat emit = GHOSTTY_FORMATTER_FORMAT_VT;
    GhosttyFormatterExtras extras = GHOSTTY_FORMATTER_EXTRAS_NONE;
    if (ghostty_formatter_set(fmt, GHOSTTY_FORMATTER_OPT_EMIT, &emit) != GHOSTTY_SUCCESS ||
        ghostty_formatter_set(fmt, GHOSTTY_FORMATTER_OPT_EXTRAS, &extras) != GHOSTTY_SUCCESS) {
        ghostty_formatter_free(fmt);
        return SIZE_MAX;
    }
#else
    // The pre-1.0 release in pi-nix takes these options by value.
    GhosttyFormatterTerminalOptions opts = GHOSTTY_INIT_SIZED(GhosttyFormatterTerminalOptions);
    opts.extra.size = sizeof(opts.extra);
    opts.extra.screen.size = sizeof(opts.extra.screen);
    opts.emit = GHOSTTY_FORMATTER_FORMAT_VT;
    opts.trim = true;
    if (ghostty_formatter_terminal_new(NULL, &fmt, t, opts) != GHOSTTY_SUCCESS) return SIZE_MAX;
#endif
    size_t len = 0;
    GhosttyResult result = ghostty_formatter_format_buf(fmt, buf, cap, &len);
    ghostty_formatter_free(fmt);
    return result == GHOSTTY_SUCCESS || result == GHOSTTY_OUT_OF_SPACE ? len : SIZE_MAX;
}
