/* SPDX-License-Identifier: GPL-3.0-or-later
 *
 * Derived from xtask/src/main.rs and xtask/src/policy.rs (`run`, `list_files`: the git and directory-walk listing and the report)
 * of the Foxhound / VIctory fork lineage, GPL-3.0-or-later; authors in the
 * Git history of xtask/ (last present in commit 82a7d07) and credits in
 * docs/README-fxceless.md. Upstream notices and attribution are preserved.
 * Modified for WOMBATVI: ported from Rust to C17, 2026-12-07. As a work
 * based on GPL-3.0-or-later code, this file remains GPL-3.0-or-later. */
/* wombatvi_policy: enforce the asset policy (policy.h).
 *
 *   wombatvi_policy [--staged] [--root DIR]
 *
 * Checks tracked and untracked-but-not-ignored files, or with --staged only
 * what is staged for commit (the pre-commit hook). Without --root, the
 * repository is the nearest directory upward holding `.victory-root`.
 * Exit status: 0 clean, 1 violations, 2 usage or I/O error. */
#include "policy.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#ifdef _WIN32
#include <direct.h>
#include <windows.h>
#define popen _popen
#define pclose _pclose
#define chdir _chdir
#define getcwd _getcwd
#define POPEN_READ "rb"
#define QUIET " 2>nul"
#else
#include <dirent.h>
#include <sys/stat.h>
#include <unistd.h>
#define POPEN_READ "r"
#define QUIET " 2>/dev/null"
#endif

typedef struct {
    unsigned char *p;
    size_t len, cap;
} buffer;

static void die(const char *what) {
    fprintf(stderr, "wombatvi_policy: %s\n", what);
    exit(2);
}

static void append(buffer *b, const void *data, size_t n) {
    if (b->len + n + 1 > b->cap) {
        size_t cap = b->cap ? b->cap : 4096;
        while (cap < b->len + n + 1) cap *= 2;
        unsigned char *p = realloc(b->p, cap);
        if (!p) die("out of memory");
        b->p = p;
        b->cap = cap;
    }
    memcpy(b->p + b->len, data, n);
    b->len += n;
    b->p[b->len] = 0;
}

static void read_stream(FILE *f, buffer *b) {
    unsigned char chunk[65536];
    size_t n;
    while ((n = fread(chunk, 1, sizeof chunk, f)) > 0) append(b, chunk, n);
}

/* Runs `command` (no stderr) and captures its stdout; returns its exit status. */
static int capture(const char *command, buffer *out) {
    char line[512];
    snprintf(line, sizeof line, "%s" QUIET, command);
    fflush(NULL);
    FILE *f = popen(line, POPEN_READ);
    if (!f) return -1;
    read_stream(f, out);
    return pclose(f);
}

static FILE *open_file(const char *path) {
#ifdef _WIN32
    int n = MultiByteToWideChar(CP_UTF8, 0, path, -1, NULL, 0);
    if (n <= 0) return NULL;
    wchar_t *wide = malloc((size_t)n * sizeof *wide);
    if (!wide) die("out of memory");
    MultiByteToWideChar(CP_UTF8, 0, path, -1, wide, n);
    FILE *f = _wfopen(wide, L"rb");
    free(wide);
    return f;
#else
    return fopen(path, "rb");
#endif
}

typedef struct {
    char **items;
    size_t len, cap;
} list;

static void push(list *l, const char *s, size_t n) {
    if (l->len == l->cap) {
        l->cap = l->cap ? l->cap * 2 : 256;
        char **items = realloc(l->items, l->cap * sizeof *items);
        if (!items) die("out of memory");
        l->items = items;
    }
    char *copy = malloc(n + 1);
    if (!copy) die("out of memory");
    memcpy(copy, s, n);
    copy[n] = 0;
    for (char *c = copy; *c; c++) {
        if (*c == '\\') *c = '/';
    }
    l->items[l->len++] = copy;
}

/* NUL-separated output into `l`; empty entries skipped. */
static void split_nul(const buffer *b, list *l) {
    size_t start = 0;
    for (size_t i = 0; i <= b->len; i++) {
        if (i == b->len || b->p[i] == 0) {
            if (i > start) push(l, (const char *)b->p + start, i - start);
            start = i + 1;
        }
    }
}

static int by_bytes(const void *a, const void *b) {
    return strcmp(*(char *const *)a, *(char *const *)b);
}

/* `prefix` + `name` (+ "/" for a directory) into `rel`; a path too long for
 * the buffer stops the check rather than being skipped or truncated. */
static void join_rel(char *rel, size_t size, const char *prefix, const char *name, int dir) {
    int n = snprintf(rel, size, "%s%s%s", prefix, name, dir ? "/" : "");
    if (n < 0 || (size_t)n >= size) die("path too long for the directory walk");
}

/* Not a git repository: walk everything except build output. */#ifdef _WIN32
static void walk(const wchar_t *dir, const char *prefix, list *out) {
    wchar_t pattern[MAX_PATH * 4];
    _snwprintf(pattern, sizeof pattern / sizeof *pattern, L"%ls\\*", dir);
    pattern[sizeof pattern / sizeof *pattern - 1] = 0;
    WIN32_FIND_DATAW e;
    HANDLE h = FindFirstFileW(pattern, &e);
    if (h == INVALID_HANDLE_VALUE) return;
    do {
        const wchar_t *w = e.cFileName;
        if (!wcscmp(w, L".") || !wcscmp(w, L"..") || !wcscmp(w, L"target") || !wcscmp(w, L".git"))
            continue;
        if (e.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT) continue; /* not followed */
        char name[MAX_PATH * 4];
        if (!WideCharToMultiByte(CP_UTF8, 0, w, -1, name, sizeof name, NULL, NULL)) continue;
        char rel[MAX_PATH * 8];
        int is_dir = (e.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY) != 0;
        join_rel(rel, sizeof rel, prefix, name, is_dir);
        if (is_dir) {
            wchar_t sub[MAX_PATH * 4];
            int k = _snwprintf(sub, sizeof sub / sizeof *sub, L"%ls\\%ls", dir, w);
            if (k < 0 || (size_t)k >= sizeof sub / sizeof *sub) die("path too long for the directory walk");
            walk(sub, rel, out);
        } else {
            push(out, rel, strlen(rel));
        }
    } while (FindNextFileW(h, &e));
    FindClose(h);
}
#else
static void walk(const char *dir, const char *prefix, list *out) {
    DIR *d = opendir(dir);
    if (!d) return;
    struct dirent *e;
    while ((e = readdir(d))) {
        const char *n = e->d_name;
        if (!strcmp(n, ".") || !strcmp(n, "..") || !strcmp(n, "target") || !strcmp(n, ".git"))
            continue;
        char full[4096], rel[4096];
        int k = snprintf(full, sizeof full, "%s/%s", dir, n);
        if (k < 0 || (size_t)k >= sizeof full) die("path too long for the directory walk");
        struct stat st;
        if (lstat(full, &st)) continue;
        join_rel(rel, sizeof rel, prefix, n, S_ISDIR(st.st_mode));
        if (S_ISDIR(st.st_mode)) {
            walk(full, rel, out);
        } else if (S_ISREG(st.st_mode)) {
            push(out, rel, strlen(rel));
        }
    }
    closedir(d);
}
#endif

/* The object id of each stage-0 index entry, from `git ls-files --stage -z`
 * ("<mode> <oid> <stage>\t<path>"): blobs are then read by id, so no path is
 * ever passed through a shell. */
static const char *staged_oid(const buffer *index, const char *path, char oid[72]) {
    size_t start = 0;
    for (size_t i = 0; i <= index->len; i++) {
        if (i < index->len && index->p[i]) continue;
        const char *entry = (const char *)index->p + start;
        start = i + 1;
        const char *tab = strchr(entry, '\t');
        if (!tab || strcmp(tab + 1, path) != 0) continue;
        const char *a = strchr(entry, ' ');
        const char *b = a ? strchr(a + 1, ' ') : NULL;
        if (!b || b - a - 1 >= 72 || b[1] != '0') continue;
        memcpy(oid, a + 1, (size_t)(b - a - 1));
        oid[b - a - 1] = 0;
        return oid;
    }
    return NULL;
}

static int find_root(const char *root) {
    if (root) return chdir(root) == 0;
    char here[4096], up[4096];
    for (;;) {
        FILE *marker = open_file(".victory-root");
        if (marker) {
            fclose(marker);
            return 1;
        }
        if (!getcwd(here, sizeof here) || chdir("..") || !getcwd(up, sizeof up) ||
            strcmp(here, up) == 0)
            return 0;
    }
}

int main(int argc, char **argv) {
    int staged = 0;
    const char *root = NULL;
    for (int i = 1; i < argc; i++) {
        if (!strcmp(argv[i], "--staged")) {
            staged = 1;
        } else if (!strcmp(argv[i], "--root") && i + 1 < argc) {
            root = argv[++i];
        } else {
            fprintf(stderr, "usage: wombatvi_policy [--staged] [--root DIR]\n");
            return 2;
        }
    }
    if (!find_root(root)) die("no .victory-root here or above (use --root)");

    list files = {0};
    buffer out = {0}, index = {0};
    if (staged) {
        if (capture("git diff --cached --name-only --diff-filter=ACMR -z", &out))
            die("--staged needs a git repository");
        if (capture("git ls-files --stage -z", &index)) die("git ls-files --stage failed");
        split_nul(&out, &files);
    } else if (capture("git ls-files -z --cached --others --exclude-standard", &out) == 0) {
        split_nul(&out, &files);
        qsort(files.items, files.len, sizeof *files.items, by_bytes);
        size_t kept = 0;
        for (size_t i = 0; i < files.len; i++) {
            if (kept && !strcmp(files.items[kept - 1], files.items[i])) {
                free(files.items[i]);
            } else {
                files.items[kept++] = files.items[i];
            }
        }
        files.len = kept;
    } else {
#ifdef _WIN32
        walk(L".", "", &files);
#else
        walk(".", "", &files);
#endif
    }

    size_t violations = 0;
    static policy_problems problems;
    for (size_t i = 0; i < files.len; i++) {
        const char *path = files.items[i];
        if (policy_is_exception(path)) continue;
        buffer content = {0};
        if (staged) {
            char oid[72], command[128];
            if (!staged_oid(&index, path, oid)) continue; /* deleted in the index */
            snprintf(command, sizeof command, "git cat-file blob %s", oid);
            if (capture(command, &content)) {
                free(content.p);
                continue;
            }
        } else {
            FILE *f = open_file(path);
            if (!f) continue;
            read_stream(f, &content);
            fclose(f);
        }
        int n = policy_check(path, content.p ? content.p : (const unsigned char *)"",
                             content.len, problems);
        for (int k = 0; k < n; k++) fprintf(stderr, "POLICY: %s: %s\n", path, problems[k]);
        violations += (size_t)n;
        free(content.p);
    }
    if (!violations) {
        printf("asset policy: %zu files ok\n", files.len);
        return 0;
    }
    fprintf(stderr,
            "%zu asset-policy violation(s). Nothing from the game may be committed; "
            "see docs/asset-policy.md\n",
            violations);
    return 1;
}
