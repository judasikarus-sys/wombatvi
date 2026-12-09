/* SPDX-License-Identifier: AGPL-3.0-or-later
 * WOMBAT.BOOL: the WOMBATVI on/off switch values for native code, as
 * wombatvi_formats::switch reads them (crates/wombatvi-formats/src/switch.rs).
 * Original WOMBATVI code, 2026-12-07. C17 and C++, header only.
 *
 *   TILL                 on   (canonical)
 *   FRAN, FRÅN           off  (canonical)
 *   1 on true yes        on   (legacy, accepted; not for new configurations)
 *   0 off false no       off  (legacy)
 *   unset, empty         WOMBAT_SWITCH_UNSET: the default applies
 *   anything else        WOMBAT_SWITCH_INVALID: reject it, say so
 *
 * Case and surrounding ASCII spaces/tabs/newlines are ignored. `Å` is accepted
 * as UTF-8 (C3 85 / C3 A5) and as Windows-1252/Latin-1 (C5 / E5), the code page
 * getenv returns on Windows. */
#ifndef WOMBAT_SWITCH_H
#define WOMBAT_SWITCH_H

#include <stddef.h>
#include <string.h>

enum {
    WOMBAT_SWITCH_INVALID = -2,
    WOMBAT_SWITCH_UNSET = -1,
    WOMBAT_SWITCH_OFF = 0,
    WOMBAT_SWITCH_ON = 1
};

static inline int wombat_switch_space(unsigned char c) {
    return c == ' ' || c == '\t' || c == '\r' || c == '\n' || c == '\v' || c == '\f';
}

/* One of the WOMBAT_SWITCH_* values for `value` (null: unset). */
static inline int wombat_switch_parse(const char *value) {
    static const char *const on[] = {"till", "1", "on", "true", "yes"};
    static const char *const off[] = {"fran", "fr\001n", "0", "off", "false", "no"};
    char folded[8];
    size_t n = 0, i, begin, end;
    if (!value) return WOMBAT_SWITCH_UNSET;
    end = strlen(value);
    begin = 0;
    while (begin < end && wombat_switch_space((unsigned char)value[begin])) begin++;
    while (end > begin && wombat_switch_space((unsigned char)value[end - 1])) end--;
    if (begin == end) return WOMBAT_SWITCH_UNSET;
    /* Fold to lower-case ASCII; `Å`/`å` become \001. */
    for (i = begin; i < end; i++) {
        unsigned char c = (unsigned char)value[i];
        char f;
        if (c == 0xC3 && i + 1 < end && ((unsigned char)value[i + 1] == 0x85 || (unsigned char)value[i + 1] == 0xA5)) {
            f = '\001';
            i++;
        } else if (c == 0xC5 || c == 0xE5) {
            f = '\001';
        } else if (c >= 0x80 || c == 0x01) {
            return WOMBAT_SWITCH_INVALID;
        } else {
            f = (char)(c >= 'A' && c <= 'Z' ? c + ('a' - 'A') : c);
        }
        if (n + 1 >= sizeof folded) return WOMBAT_SWITCH_INVALID;
        folded[n++] = f;
    }
    folded[n] = '\0';
    for (i = 0; i < sizeof on / sizeof on[0]; i++)
        if (strcmp(folded, on[i]) == 0) return WOMBAT_SWITCH_ON;
    for (i = 0; i < sizeof off / sizeof off[0]; i++)
        if (strcmp(folded, off[i]) == 0) return WOMBAT_SWITCH_OFF;
    return WOMBAT_SWITCH_INVALID;
}

#endif
