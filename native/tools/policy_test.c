/* SPDX-License-Identifier: GPL-3.0-or-later
 *
 * Derived from the unit tests in xtask/src/policy.rs
 * of the Foxhound / VIctory fork lineage, GPL-3.0-or-later; authors in the
 * Git history of xtask/ (last present in commit 82a7d07) and credits in
 * docs/README-fxceless.md. Upstream notices and attribution are preserved.
 * Modified for WOMBATVI: ported from Rust to C17, 2026-12-07. As a work
 * based on GPL-3.0-or-later code, this file remains GPL-3.0-or-later. */
/* Unit tests for the asset-policy rules (policy.c). Synthetic bytes only,
 * never game data. */
#include "policy.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static int failures;
static policy_problems problems;

static int check(const char *path, const void *content, size_t len) {
    return policy_check(path, content, len, problems);
}
static int check_text(const char *path, const char *text) {
    return check(path, text, strlen(text));
}

#define EXPECT(cond, what)                                                    \
    do {                                                                      \
        if (!(cond)) {                                                        \
            fprintf(stderr, "FAIL %s:%d: %s\n", __FILE__, __LINE__, what);   \
            failures++;                                                       \
        }                                                                     \
    } while (0)

static unsigned synthetic(unsigned i) { return (i * 37 + 11) % 256; }

int main(void) {
    /* accepts_source */
    EXPECT(check_text("crates/x/src/lib.rs", "fn main() {}\n") == 0, "rust source");
    EXPECT(check_text(".gitignore", "/target/\n") == 0, ".gitignore");
    EXPECT(check_text(".githooks/pre-commit", "#!/bin/sh\n") == 0, "hook");
    EXPECT(check_text("LICENSE-GPL-3.0", "GNU GENERAL PUBLIC LICENSE\n") == 0, "GPL licence");
    EXPECT(check_text("native/dxr_instances_amd64.S", ".text\n") == 0, "GNU assembler source");
    EXPECT(check_text("native/tools/policy.c", "int x;\n") == 0, "native C");
    EXPECT(check_text("crates/experimental-memory/native/a.pas", "begin end.\n") == 0,
           "experimental pascal");
    EXPECT(check_text("scripts/a.pas", "begin end.\n") != 0, "pascal outside the native tree");
    EXPECT(check_text("scripts/a.ps1.asc",
                      "-----BEGIN PGP SIGNATURE-----\n\niHUEABMIAB0WIQQ+tLmXBQwWjTm8n4HHLHQ7b9BWOgUCaxHhWAAKCRDHLHQ7b9BW\n"
                      "=aq3I\n-----END PGP SIGNATURE-----\n") == 0,
           "armored signature");
    EXPECT(check("scripts/a.ps1.asc", "\x88\x75\x04\0\x13\x08\0\x1d", 8) != 0, "binary signature named .asc");

    /* rejects_game_like_files */
    EXPECT(check("assets/tex.dds", "DDS \x7c\0\0\0", 8) != 0, "dds");
    EXPECT(check("notes.txt", "MZ\x90\0", 4) != 0, "magic wins over extension");
    EXPECT(check_text("data.bin", "hello") != 0, "extension not allowed");
    {
        size_t n = 600 * 1024;
        char *big = malloc(n);
        if (!big) return 2;
        memset(big, 'a', n);
        EXPECT(check("a.rs", big, n) != 0, "too big");
        free(big);
    }

    /* rejects_data_smuggled_into_text */
    {
        char src[1024] = "const DATA: &str = \"";
        for (int i = 0; i < 400; i++) strcat(src, "A1");
        strcat(src, "\";");
        EXPECT(check_text("src/blob.rs", src) != 0, "long hex string");
    }

    /* rejects_data_smuggled_as_an_escaped_byte_string: 4096 bytes as one
     * unbroken `\xNN` run, the shape a byte-string literal of copied data takes. */
    {
        char *src = malloc(4096 * 4 + 64);
        if (!src) return 2;
        char *p = src + sprintf(src, "pub const DATA: &[u8] = b\"");
        for (unsigned i = 0; i < 4096; i++) p += sprintf(p, "\\x%02x", synthetic(i));
        strcpy(p, "\";\n");
        EXPECT(check_text("src/data.rs", src) != 0, "escaped byte string");
        free(src);
    }

    /* rejects_data_smuggled_as_a_hex_byte_array: `xxd -i` style. */
    {
        char *src = malloc(4096 * 6 + 64);
        if (!src) return 2;
        char *p = src + sprintf(src, "pub const DATA: [u8; 4096] = [");
        for (unsigned i = 0; i < 4096; i++) p += sprintf(p, i ? ", 0x%02x" : "0x%02x", synthetic(i));
        strcpy(p, "];\n");
        EXPECT(check_text("src/data.rs", src) != 0, "hex byte array");
        free(src);
    }
    /* A short constant table, like the 16-entry ones in the tree, stays legal. */
    {
        char src[1024];
        char *p = src + sprintf(src, "const T: [u32; 16] = [\n");
        for (unsigned i = 0; i < 16; i++) p += sprintf(p, "    0x%08x_u32,\n", synthetic(i));
        strcpy(p, "];\n");
        EXPECT(check_text("src/table.rs", src) == 0, "short constant table");
    }

    EXPECT(policy_is_exception("crates/wombatvi-formats/src/bcpack-tables.bin"), "exception");
    EXPECT(!policy_is_exception("crates/wombatvi-formats/src/other.bin"), "not an exception");

    if (failures) {
        fprintf(stderr, "%d policy test(s) failed\n", failures);
        return 1;
    }
    puts("policy tests ok");
    return 0;
}
