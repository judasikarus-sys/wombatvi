/* SPDX-License-Identifier: GPL-3.0-or-later
 *
 * Derived from xtask/src/policy.rs (allowlist, exceptions, signatures, size, NUL and encoded-run checks, messages)
 * of the Foxhound / VIctory fork lineage, GPL-3.0-or-later; authors in the
 * Git history of xtask/ (last present in commit 82a7d07) and credits in
 * docs/README-fxceless.md. Upstream notices and attribution are preserved.
 * Modified for WOMBATVI: ported from Rust to C17, 2026-12-07. As a work
 * based on GPL-3.0-or-later code, this file remains GPL-3.0-or-later. */
/* The asset-policy rules. See policy.h and docs/asset-policy.md. */
#include "policy.h"

#include <stdio.h>
#include <string.h>

/* (The translator's one file is 570 KiB of source.) */
#define MAX_FILE_SIZE ((size_t)640 * 1024)
#define MAX_ENCODED_RUN ((size_t)512)

static const char *const ALLOWED_EXTENSIONS[] = {
    "rs", "toml", "md", "txt", "lock", "yml", "yaml", "json", "hlsl", "hlsli", "ps1", "cmd", "sh",
    "py", "cs",
    /* ASCII-armored OpenPGP signatures of repository files (owner, 2026-12-11);
     * binary signatures stay refused by the NUL and encoded-run checks. */
    "asc", NULL,
};
static const char *const ALLOWED_NAMES[] = {
    ".gitignore", ".gitattributes", ".editorconfig", ".victory-root", "pre-commit",
    "LICENSE", "LICENSE-MIT", "LICENSE-APACHE", "LICENSE-GPL-3.0", NULL,
};

/* Paths explicitly exempted, with a reason. Keep this empty if at all possible. */
static const struct {
    const char *path;
    const char *reason;
} EXCEPTIONS[] = {
    {"crates/wombatvi-formats/src/bcpack-tables.bin",
     "the BCPack format's constant tables: nothing decodes without them and they cannot be "
     "derived (owner's decision, 2026-11-23; docs/asset-policy.md)"},
    {"apps/wombatvi/res/wombatvi.ico",
     "the program's own icon, public-domain wombat line art, not from any title; embedded "
     "into wombatvi.exe by apps/wombatvi/build.rs (owner's decision, 2026-12-09; "
     "docs/asset-policy.md)"},
};

/* Signatures of formats that must never be committed. */
static const struct {
    const char *magic;
    size_t len;
    const char *what;
} FORBIDDEN_MAGIC[] = {
    {"MZ", 2, "PE executable"},
    {"DXBC", 4, "shader container"},
    {"DDS ", 4, "DDS texture"},
    {"RIFF", 4, "RIFF (audio/video)"},
    {"BC\xC0\xDE", 4, "LLVM bitcode"},
    {"Microsoft C/C++ MSF", 19, "PDB"},
    {"!<arch>", 7, "library archive"},
    {"PK\x03\x04", 4, "zip"},
    {"7z\xBC\xAF", 4, "7-zip"},
    {"MSCF", 4, "cabinet"},
    {"\xD0\xCF\x11\xE0", 4, "MSI/OLE"},
};

#define COUNT(a) (sizeof(a) / sizeof((a)[0]))

int policy_is_exception(const char *path) {
    for (size_t i = 0; i < COUNT(EXCEPTIONS); i++) {
        if (strcmp(EXCEPTIONS[i].path, path) == 0) return 1;
    }
    return 0;
}

static int in_list(const char *s, const char *const *list) {
    for (; *list; list++) {
        if (strcmp(s, *list) == 0) return 1;
    }
    return 0;
}

static int starts_with(const char *s, const char *prefix) {
    return strncmp(s, prefix, strlen(prefix)) == 0;
}

static int is_alnum(unsigned char b) {
    return (b >= '0' && b <= '9') || (b >= 'a' && b <= 'z') || (b >= 'A' && b <= 'Z');
}
static int is_hex(unsigned char b) {
    return (b >= '0' && b <= '9') || (b >= 'a' && b <= 'f') || (b >= 'A' && b <= 'F');
}
/* Rust's `is_ascii_whitespace`: no vertical tab. */
static int is_space(unsigned char b) {
    return b == ' ' || b == '\t' || b == '\n' || b == '\f' || b == '\r';
}

/* Longest run of characters that could be hex or base64 payload. */
static size_t longest_encoded_run(const unsigned char *c, size_t len) {
    size_t run = 0, longest = 0;
    for (size_t i = 0; i < len; i++) {
        if (is_alnum(c[i]) || c[i] == '+' || c[i] == '/' || c[i] == '=') {
            if (++run > longest) longest = run;
        } else {
            run = 0;
        }
    }
    return longest;
}

/* Most hex digits in `\xNN` escapes or `0x` literals with only commas,
 * whitespace or backslashes between them: a byte string or `xxd -i` array,
 * which `longest_encoded_run` sees as many 3- or 4-character runs.
 * shortcut: decimal arrays (`[77, 90, ...]`) still pass, add a literal count if one shows up. */
static size_t longest_hex_literal_run(const unsigned char *c, size_t len) {
    size_t i = 0, run = 0, longest = 0;
    while (i < len) {
        if (i + 1 < len && (c[i] == '\\' || c[i] == '0') && (c[i + 1] == 'x' || c[i + 1] == 'X')) {
            size_t j = i + 2;
            while (j < len && (is_hex(c[j]) || c[j] == '_')) {
                if (c[j] != '_') run++;
                j++;
            }
            if (run > longest) longest = run;
            /* Skip a type suffix such as `u8` or `u32`. */
            while (j < len && is_alnum(c[j])) j++;
            i = j;
        } else if (c[i] == ',' || c[i] == '\\' || is_space(c[i])) {
            i++;
        } else {
            run = 0;
            i++;
        }
    }
    return longest;
}

int policy_check(const char *path, const unsigned char *content, size_t len,
                 policy_problems problems) {
    int n = 0;
    const char *slash = strrchr(path, '/');
    const char *name = slash ? slash + 1 : path;
    const char *dot = strrchr(name, '.');
    char ext[16] = "";
    int has_ext = dot != NULL && strlen(dot + 1) < sizeof ext;
    if (has_ext) {
        for (size_t i = 0; dot[1 + i]; i++) {
            char ch = dot[1 + i];
            ext[i] = (ch >= 'A' && ch <= 'Z') ? (char)(ch - 'A' + 'a') : ch;
        }
    }

    /* The optional native crate adds these source formats. Keep its files
     * subject to the same size, binary, and embedded-data checks. */
    static const char *const experimental_ext[] = {"c", "cpp", "h", "asm", "f90", "pas", NULL};
    /* (`s`: GNU assembler sources, `.S`) */
    static const char *const wombatvi_ext[] = {"c", "cpp", "h", "hpp", "asm", "s", "f90", NULL};
    int experimental_source = 0;
    const char *exp_prefix = "crates/experimental-memory/";
    if (starts_with(path, exp_prefix)) {
        const char *rel = path + strlen(exp_prefix);
        experimental_source =
            strcmp(rel, "license") == 0 || strcmp(rel, "tests/reference_fixtures.inc") == 0 ||
            ((starts_with(rel, "native/") || starts_with(rel, "archive/")) && has_ext &&
             in_list(ext, experimental_ext));
    }
    int wombatvi_source = (starts_with(path, "native/") && has_ext && in_list(ext, wombatvi_ext)) ||
                          strcmp(path, "scripts/frame-log.pas") == 0;

    int allowed = wombatvi_source || experimental_source || in_list(name, ALLOWED_NAMES) ||
                  (has_ext && in_list(ext, ALLOWED_EXTENSIONS));
    if (!allowed) snprintf(problems[n++], POLICY_PROBLEM_LEN, "file type not on the allowlist");
    if (len > MAX_FILE_SIZE) {
        snprintf(problems[n++], POLICY_PROBLEM_LEN, "%zu bytes exceeds the %zu-byte limit", len,
                 MAX_FILE_SIZE);
    }
    for (size_t i = 0; i < COUNT(FORBIDDEN_MAGIC); i++) {
        if (len >= FORBIDDEN_MAGIC[i].len &&
            memcmp(content, FORBIDDEN_MAGIC[i].magic, FORBIDDEN_MAGIC[i].len) == 0 &&
            n < POLICY_MAX_PROBLEMS) {
            snprintf(problems[n++], POLICY_PROBLEM_LEN, "looks like a %s", FORBIDDEN_MAGIC[i].what);
        }
    }
    if (n >= POLICY_MAX_PROBLEMS) return n;
    if (len && memchr(content, 0, len)) {
        snprintf(problems[n++], POLICY_PROBLEM_LEN, "binary content (NUL bytes)");
    } else {
        size_t run = longest_encoded_run(content, len);
        size_t digits;
        if (run > MAX_ENCODED_RUN) {
            snprintf(problems[n++], POLICY_PROBLEM_LEN,
                     "%zu-character hex/base64 run (embedded data?)", run);
        } else if ((digits = longest_hex_literal_run(content, len)) > MAX_ENCODED_RUN) {
            snprintf(problems[n++], POLICY_PROBLEM_LEN,
                     "%zu hex digits in one run of \\x/0x literals (embedded data?)", digits);
        }
    }
    return n;
}
