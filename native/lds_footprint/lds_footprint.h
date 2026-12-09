/* SPDX-License-Identifier: AGPL-3.0-or-later */
/* SHADER.WAVE64.NATIVE: the LDS footprint of a console compute program, proven.
 * Original WOMBATVI code, exported from wombatvi_descriptor_live.dll.
 *
 * The caller (the translator) describes the program's 32-bit integer values as
 * a graph, one node per value, and lists its LDS accesses: the node of each
 * access's address, its constant byte offset and its width. The prover bounds
 * every value by an unsigned interval (a fixpoint over the graph; loops are
 * widened) and returns the end of the furthest byte any access can touch.
 * Anything it cannot bound (an unknown value, a sum that may wrap, a loop that
 * keeps growing) makes the proof fail: it never guesses.
 *
 * Node operands name other nodes (any order; cycles through JOIN are loops).
 * Semantics are those of 32-bit unsigned machine integers: ADD/SUB/MUL wrap,
 * shifts use the amount's low 5 bits, BFE is v_bfe_u32's
 * (src >> (offset & 31)) & ((1 << (width & 31)) - 1). */
#ifndef WOMBATVI_LDS_FOOTPRINT_H
#define WOMBATVI_LDS_FOOTPRINT_H
#include <stdint.h>
#ifdef _WIN32
# ifdef WOMBATVI_DESC_EXPORTS
#  define WLF_API __declspec(dllexport)
# else
#  define WLF_API __declspec(dllimport)
# endif
#else
# define WLF_API
#endif
#ifdef __cplusplus
extern "C" {
#endif

enum {
    WLF_UNKNOWN = 0, /* any 32-bit value */
    WLF_CONST = 1,   /* a */
    WLF_RANGE = 2,   /* [a, b], a <= b: what the hardware guarantees (thread ids) */
    WLF_COPY = 3,    /* node a (or any part of what it holds: a lane's value) */
    WLF_ADD = 4,     /* a + b */
    WLF_SUB = 5,     /* a - b */
    WLF_MUL = 6,     /* a * b (low 32 bits) */
    WLF_AND = 7,
    WLF_OR = 8,
    WLF_XOR = 9,
    WLF_SHL = 10,    /* a << (b & 31) */
    WLF_SHR = 11,    /* a >> (b & 31), logical */
    WLF_MIN_U = 12,
    WLF_MAX_U = 13,
    WLF_MIN_I = 14,  /* signed */
    WLF_MAX_I = 15,
    WLF_JOIN = 16,   /* any of args[a .. a + b) (phis, selects, lanes left alone) */
    WLF_BFE_U = 17,  /* a: source, b: offset node, c: width node */
    WLF_UNDEFINED = 18, /* no value: a register no lane has written (joins add nothing;
                         * an access whose address has no value is not proven) */
    WLF_OP_COUNT = 19
};

typedef struct wlf_node {
    uint32_t op, a, b, c;
} wlf_node;

typedef struct wlf_access {
    uint32_t address; /* node */
    uint32_t offset;  /* bytes added to the address */
    uint32_t bytes;   /* bytes accessed from there (1..16) */
    uint32_t reserved; /* 0 */
} wlf_access;

enum {
    WLF_PROVEN = 0,    /* *end_bytes: every access lies in [0, *end_bytes) (0: none) */
    WLF_UNBOUNDED = 1, /* *failed_access: an access whose address is not bounded */
    WLF_INVALID = -1,  /* malformed input (a bad op, index, count or access) */
    WLF_NO_MEMORY = -2 /* out of memory: nothing proven */
};

enum { WLF_MAX_NODES = 1u << 22, WLF_MAX_ARGS = 1u << 23, WLF_MAX_ACCESSES = 1u << 20 };

WLF_API int32_t wombatvi_lds_footprint_v1(const wlf_node *nodes, uint32_t node_count,
                                          const uint32_t *args, uint32_t arg_count,
                                          const wlf_access *accesses, uint32_t access_count,
                                          uint64_t *end_bytes, uint32_t *failed_access);

#ifdef __cplusplus
}
#endif
#endif
