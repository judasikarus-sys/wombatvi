/* SPDX-License-Identifier: GPL-3.0-or-later
 *
 * Derived from xtask/src/policy.rs (its rules description and the `check` interface)
 * of the Foxhound / VIctory fork lineage, GPL-3.0-or-later; authors in the
 * Git history of xtask/ (last present in commit 82a7d07) and credits in
 * docs/README-fxceless.md. Upstream notices and attribution are preserved.
 * Modified for WOMBATVI: ported from Rust to C17, 2026-12-07. As a work
 * based on GPL-3.0-or-later code, this file remains GPL-3.0-or-later. */
/* Rule #1, statically: the repository only ever contains small text files
 * that we wrote. See docs/asset-policy.md.
 *
 * This is an allowlist, not a blocklist: a file passes only if its name is
 * on the list, it is not too big, it is text, and it does not smuggle data
 * inside text (long hex/base64 runs). */
#ifndef WOMBATVI_POLICY_H
#define WOMBATVI_POLICY_H

#include <stddef.h>

#define POLICY_MAX_PROBLEMS 8
#define POLICY_PROBLEM_LEN 160

typedef char policy_problems[POLICY_MAX_PROBLEMS][POLICY_PROBLEM_LEN];

/* All problems with one file (`path` uses '/'); returns how many. Pure. */
int policy_check(const char *path, const unsigned char *content, size_t len,
                 policy_problems problems);

/* Whether `path` is explicitly exempted (with a reason, in policy.c). */
int policy_is_exception(const char *path);

#endif
