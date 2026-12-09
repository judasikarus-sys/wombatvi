/* SPDX-License-Identifier: AGPL-3.0-or-later
 * WOMBAT.BOOL: every spelling wombat_switch_parse accepts or rejects (the
 * same table as wombatvi_formats::switch's tests). Original WOMBATVI code. */
#include "wombat_switch.h"

#include <stdio.h>

static int failures;

static void expect(const char *value, int want) {
    int got = wombat_switch_parse(value);
    if (got != want) {
        printf("FAIL: \"%s\" -> %d, expected %d\n", value ? value : "(null)", got, want);
        failures++;
    }
}

int main(void) {
    static const char *const on[] = {"TILL", "till", "Till", "tIlL", " TILL ", "\tTILL\n",
                                     "1", " 1 ", "on", "ON", "true", "True", "yes", "YES"};
    static const char *const off[] = {
        "FRAN", "fran", "Fran", "fRaN", " FRAN ",
        "FR\xC3\x85N", "fr\xC3\xA5n", "Fr\xC3\xA5n", "fR\xC3\xA5N", " FR\xC3\x85N\t", /* UTF-8 */
        "FR\xC5N", "fr\xE5n",                                                     /* Windows-1252 */
        "0", " 0 ", "off", "OFF", "false", "False", "no", "NO"};
    static const char *const unset[] = {"", " ", "\t"};
    static const char *const invalid[] = {"2", "00", "01", "10", "-1", "TIL", "TILLL", "FRANN", "FRA",
                                          "FR AN", "enabled", "disabled", "y", "n", "t", "f", "TILL1",
                                          "FR\xC3\x84N", /* FRÄN */ "FRAN\xC3\x85", "\001", "verylongvalue"};
    size_t i;
    for (i = 0; i < sizeof on / sizeof on[0]; i++) expect(on[i], WOMBAT_SWITCH_ON);
    for (i = 0; i < sizeof off / sizeof off[0]; i++) expect(off[i], WOMBAT_SWITCH_OFF);
    for (i = 0; i < sizeof unset / sizeof unset[0]; i++) expect(unset[i], WOMBAT_SWITCH_UNSET);
    expect(NULL, WOMBAT_SWITCH_UNSET);
    for (i = 0; i < sizeof invalid / sizeof invalid[0]; i++) expect(invalid[i], WOMBAT_SWITCH_INVALID);
    if (failures) return 1;
    puts("wombat_switch: TILL/FRAN/FRÅN, legacy and rejected spellings: PASS");
    return 0;
}
