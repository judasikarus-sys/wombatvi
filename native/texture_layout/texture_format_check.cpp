// SPDX-License-Identifier: AGPL-3.0-or-later (original WOMBATVI code)
// TEXTURE.NUKE P0.1: independent expected values for the Fortran format
// table (texture_format.f90). Host sizes are derived here from the DXGI
// format definitions (channel bit widths per format name), not copied from
// either Rust table; console plane sizes from the console's depth/stencil
// split (depth plane of the depth bits, separate 8-bit stencil plane).
// Console-only formats 116-120 and 189-191 follow the documented console
// enumeration as described in crates/wombatvi-gpu/src/resource.rs; that
// part is not independent of the repository and is labelled as such.
#include "texture_format.h"

#include <cstdio>
#include <initializer_list>

static int failures;

struct Want {
    int first, last;
    int bits;      // host bits per element (per 4x4 block for BC)
    int block;     // 1, or 4 for BC
    int plane;     // console first-plane bytes, 0 none
    int stencil;   // separate console stencil plane
    const char *name;
};

// DXGI_FORMAT numbering and widths (dxgiformat.h).
static const Want WANT[] = {
    {1, 4, 128, 1, 16, 0, "R32G32B32A32 family"},
    {5, 8, 96, 1, 0, 0, "R32G32B32 family (no console layout)"},
    {9, 14, 64, 1, 8, 0, "R16G16B16A16 family"},
    {15, 18, 64, 1, 8, 0, "R32G32 family"},
    {19, 22, 64, 1, 4, 1, "R32G8X24 / D32_FLOAT_S8X24 (console: 32-bit depth plane + stencil plane)"},
    {23, 25, 32, 1, 4, 0, "R10G10B10A2 family"},
    {26, 26, 32, 1, 4, 0, "R11G11B10_FLOAT"},
    {27, 32, 32, 1, 4, 0, "R8G8B8A8 family"},
    {33, 38, 32, 1, 4, 0, "R16G16 family"},
    {39, 43, 32, 1, 4, 0, "R32 family incl. D32_FLOAT"},
    {44, 47, 32, 1, 4, 1, "R24G8 / D24_UNORM_S8 (console: depth plane + stencil plane)"},
    {48, 52, 16, 1, 2, 0, "R8G8 family"},
    {53, 59, 16, 1, 2, 0, "R16 family incl. D16_UNORM"},
    {60, 65, 8, 1, 1, 0, "R8 family, A8"},
    {67, 67, 32, 1, 4, 0, "R9G9B9E5_SHAREDEXP"},
    {68, 69, 16, 1, 0, 0, "R8G8_B8G8 / G8R8_G8B8 (16 bits per texel average; no console layout)"},
    {70, 72, 64, 4, 8, 0, "BC1"},
    {73, 75, 128, 4, 16, 0, "BC2"},
    {76, 78, 128, 4, 16, 0, "BC3"},
    {79, 81, 64, 4, 8, 0, "BC4"},
    {82, 84, 128, 4, 16, 0, "BC5"},
    {85, 85, 16, 1, 2, 0, "B5G6R5"},
    {86, 86, 16, 1, 2, 0, "B5G5R5A1"},
    {87, 93, 32, 1, 4, 0, "B8G8R8A8/X8 family, R10G10B10_XR_BIAS_A2"},
    {94, 96, 128, 4, 16, 0, "BC6H"},
    {97, 99, 128, 4, 16, 0, "BC7"},
    {115, 115, 16, 1, 2, 0, "B4G4R4A4"},
    // Console-only (repository description, not independent):
    {116, 117, 32, 1, 4, 0, "console 10-bit float colour + A2"},
    {118, 120, 24, 1, 2, 1, "console D16 + S8 (two planes; host stands in D24S8)"},
    {189, 189, 32, 1, 0, 0, "console R10G10B10 SNORM A2"},
    {190, 190, 8, 1, 0, 0, "console R4G4"},
    {191, 191, 32, 1, 0, 0, "console 24/8 colour"},
};

static const Want *want(int f) {
    for (const Want &w : WANT)
        if (f >= w.first && f <= w.last) return &w;
    return nullptr;
}

int main() {
    int known = 0, refused = 0;
    // Every 8-bit format number, plus out-of-range values.
    const int extra[] = {-1, -2147483647 - 1, 256, 1000, 2147483647};
    for (int i = 0; i < 256 + 5; ++i) {
        const int f = i < 256 ? i : extra[i - 256];
        int out[4] = {-7, -7, -7, -7};
        const int32_t status = wombatvi_wtl_format_v1(f, out);
        const Want *w = want(f);
        if (!w) {
            ++refused;
            if (status != -1 || out[0] || out[1] || out[2] || out[3]) {
                std::fprintf(stderr, "format %d: expected refusal, got %d [%d %d %d %d]\n", f, status, out[0],
                             out[1], out[2], out[3]);
                ++failures;
            }
            continue;
        }
        ++known;
        const int bytes = w->bits / 8;
        if (w->bits % 8 || status != 0 || out[0] != bytes || out[1] != w->block || out[2] != w->plane ||
            out[3] != w->stencil) {
            std::fprintf(stderr, "format %d (%s): got %d [%d %d %d %d], want [%d %d %d %d]\n", f, w->name, status,
                         out[0], out[1], out[2], out[3], bytes, w->block, w->plane, w->stencil);
            ++failures;
        }
    }
    // Negative controls: 0 UNKNOWN, 66 R1_UNORM, 100-114 video, 130 (D3D12
    // reserved), 188 must be refused; already covered above, asserted here.
    for (int f : {0, 66, 100, 107, 114, 130, 188, 192, 255}) {
        int out[4];
        if (wombatvi_wtl_format_v1(f, out) != -1) {
            std::fprintf(stderr, "format %d: negative control accepted\n", f);
            ++failures;
        }
    }
    std::printf("texture format table: %d known, %d refused, %d failures\n", known, refused, failures);
    return failures ? 1 : 0;
}
