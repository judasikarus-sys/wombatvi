// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 WOMBATVI contributors
//
// TEXTURE.NUKE P0.2: independent address truth for SW_64KB_S (addrlib mode 9)
// from Microsoft's own implementation of the 64 KB standard swizzle.
//
// WARP (Microsoft's software rasterizer) supports
// D3D12_TEXTURE_LAYOUT_64KB_STANDARD_SWIZZLE. A texture with that layout in a
// CPU-visible custom heap is filled with a unique ID per element by
// WriteToSubresource (Microsoft's code places the bytes), then read back raw
// through Map: where each ID landed is Microsoft's address of that element.
// Every element of every non-packed mip is compared with the Fortran engine
// (wombatvi_wtl_offset_v1, relative to the engine's mip start). Element sizes
// 1/2/4/8/16 bytes, BC1 and BC3 blocks, 2D and 3D, odd sizes and mips.
// Packed (tail) mips are reported, not compared: D3D12 and the console place
// them differently by design.
//
// No WARP device, or no standard swizzle support: SKIPPED (exit 77).
#include "texture_layout.h"

#include <d3d12.h>
#include <dxgi1_4.h>

#include <cstdint>
#include <cstdio>
#include <cstring>
#include <vector>

static int failures;
#define CHECK(c)                                                                      \
    do {                                                                              \
        if (!(c)) {                                                                   \
            std::fprintf(stderr, "%s:%d: CHECK(%s) failed\n", __FILE__, __LINE__, #c); \
            ++failures;                                                               \
        }                                                                             \
    } while (0)

struct Case {
    const char *name;
    DXGI_FORMAT format;
    uint32_t dimension, width, height, depth, mips, element_bytes, block;
};

static uint32_t at_least_1(uint32_t v) { return v ? v : 1; }

// Returns the number of elements compared equal, -1 on a set-up failure.
static long long compare(ID3D12Device *device, const Case &c, uint32_t swizzle, long long *differ, int *tail_mips) {
    D3D12_RESOURCE_DESC d = {};
    d.Dimension = c.dimension == 3 ? D3D12_RESOURCE_DIMENSION_TEXTURE3D : D3D12_RESOURCE_DIMENSION_TEXTURE2D;
    d.Width = c.width;
    d.Height = c.height;
    d.DepthOrArraySize = uint16_t(c.depth);
    d.MipLevels = uint16_t(c.mips);
    d.Format = c.format;
    d.SampleDesc.Count = 1;
    d.Layout = D3D12_TEXTURE_LAYOUT_64KB_STANDARD_SWIZZLE;
    D3D12_HEAP_PROPERTIES heap = {};
    heap.Type = D3D12_HEAP_TYPE_CUSTOM;
    heap.CPUPageProperty = D3D12_CPU_PAGE_PROPERTY_WRITE_BACK;
    heap.MemoryPoolPreference = D3D12_MEMORY_POOL_L0;
    ID3D12Resource *texture = nullptr;
    HRESULT hr = device->CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &d, D3D12_RESOURCE_STATE_COMMON, nullptr,
                                                 __uuidof(ID3D12Resource), (void **)&texture);
    if (FAILED(hr)) {
        std::fprintf(stderr, "%s: no standard swizzle texture (%08lx)\n", c.name, (unsigned long)hr);
        return -1;
    }
    UINT tiles = 0, subresources = c.mips;
    D3D12_PACKED_MIP_INFO packed = {};
    D3D12_TILE_SHAPE shape = {};
    std::vector<D3D12_SUBRESOURCE_TILING> tiling(c.mips);
    device->GetResourceTiling(texture, &tiles, &packed, &shape, &subresources, 0, tiling.data());
    const uint32_t standard = packed.NumStandardMips;
    *tail_mips = int(c.mips - standard);

    wtl_desc wd = {c.dimension, c.width, c.height, c.depth, c.mips, c.element_bytes, c.block, 1, swizzle, 0};
    wtl_layout layout;
    if (wombatvi_wtl_layout_v1(&wd, &layout) != WTL_OK) {
        std::fprintf(stderr, "%s: engine refused the layout\n", c.name);
        texture->Release();
        return -1;
    }
    long long equal = 0;
    *differ = 0;
    const uint32_t e = c.element_bytes;
    const uint32_t passes = e >= 4 ? 1 : 4 / e;
    for (uint32_t m = 0; m < standard; ++m) {
        if (layout.mip[m].in_tail) {
            std::printf("  %s mip %u: standard on D3D12, in the engine's tail: not compared\n", c.name, m);
            continue;
        }
        const uint32_t ew = (at_least_1(c.width >> m) + c.block - 1) / c.block;
        const uint32_t eh = (at_least_1(c.height >> m) + c.block - 1) / c.block;
        const uint32_t ed = c.dimension == 3 ? at_least_1(c.depth >> m) : 1;
        const uint64_t count = uint64_t(ew) * eh * ed;
        // Bytes of the mip in memory: its whole 64 KiB tiles (shape from the runtime).
        const uint64_t bytes = uint64_t(tiling[m].WidthInTiles) * tiling[m].HeightInTiles * tiling[m].DepthInTiles * 65536;
        void *mapped = nullptr;
        if (FAILED(texture->Map(m, nullptr, &mapped)) || !mapped || bytes == 0) {
            std::fprintf(stderr, "%s mip %u: not mapped (tiles %llu)\n", c.name, m, (unsigned long long)bytes);
            ++failures;
            continue;
        }
        const uint8_t *memory = static_cast<const uint8_t *>(mapped);
        std::vector<uint32_t> found(bytes / e, 0); // reconstructed id+1 per slot
        std::vector<uint8_t> src(count * e);
        for (uint32_t pass = 0; pass < passes; ++pass) {
            for (uint64_t i = 0; i < count; ++i) {
                const uint32_t id = uint32_t(i + 1);
                if (e >= 4) {
                    for (uint32_t b = 0; b < e; ++b) src[i * e + b] = uint8_t(b < 4 ? id >> (8 * b) : 0xA5);
                } else {
                    for (uint32_t b = 0; b < e; ++b) src[i * e + b] = uint8_t(id >> (8 * (pass * e + b)));
                }
            }
            const UINT row = ew * e, slice = row * eh;
            hr = texture->WriteToSubresource(m, nullptr, src.data(), row, slice);
            if (FAILED(hr)) {
                std::fprintf(stderr, "%s mip %u: WriteToSubresource %08lx\n", c.name, m, (unsigned long)hr);
                ++failures;
                break;
            }
            for (uint64_t s = 0; s < found.size(); ++s) {
                if (e >= 4) {
                    uint32_t v;
                    std::memcpy(&v, memory + s * e, 4);
                    found[s] = v;
                } else {
                    for (uint32_t b = 0; b < e; ++b) found[s] |= uint32_t(memory[s * e + b]) << (8 * (pass * e + b));
                }
            }
        }
        std::vector<int64_t> where(count, -1);
        for (uint64_t s = 0; s < found.size(); ++s) {
            const uint32_t v = found[s];
            if (v == 0 || v > count) continue;
            if (where[v - 1] != -1) {
                std::fprintf(stderr, "%s mip %u: element %u found twice\n", c.name, m, v - 1);
                ++failures;
            }
            where[v - 1] = int64_t(s * e);
        }
        const int64_t base = int64_t(layout.mip[m].offset);
        long long mip_differ = 0;
        for (uint64_t i = 0; i < count; ++i) {
            const uint32_t x = uint32_t(i % ew), y = uint32_t(i / ew % eh), z = uint32_t(i / (uint64_t(ew) * eh));
            if (where[i] < 0) {
                std::fprintf(stderr, "%s mip %u: element (%u,%u,%u) not found in memory\n", c.name, m, x, y, z);
                ++failures;
                continue;
            }
            int64_t at = -1;
            if (wombatvi_wtl_offset_v1(&layout, int32_t(m), int32_t(x), int32_t(y), int32_t(z), &at) != WTL_OK) {
                ++mip_differ;
                continue;
            }
            if (at - base == where[i]) {
                ++equal;
            } else {
                if (mip_differ < 2 && swizzle == 9 && c.dimension == 2)
                    std::fprintf(stderr, "  %s mip %u (%u,%u,%u): engine %lld, Microsoft %lld\n", c.name, m, x, y, z,
                                 (long long)(at - base), (long long)where[i]);
                ++mip_differ;
            }
        }
        *differ += mip_differ;
        texture->Unmap(m, nullptr);
    }
    texture->Release();
    return equal;
}

int main() {
    if (!wombatvi_wtl_available_v1()) {
        std::printf("standard swizzle (WARP): layout engine not built, SKIPPED\n");
        return 77;
    }
    IDXGIFactory4 *factory = nullptr;
    IDXGIAdapter *warp = nullptr;
    ID3D12Device *device = nullptr;
    if (FAILED(CreateDXGIFactory1(__uuidof(IDXGIFactory4), (void **)&factory)) ||
        FAILED(factory->EnumWarpAdapter(__uuidof(IDXGIAdapter), (void **)&warp)) ||
        FAILED(D3D12CreateDevice(warp, D3D_FEATURE_LEVEL_11_0, __uuidof(ID3D12Device), (void **)&device))) {
        std::printf("standard swizzle (WARP): no WARP device, SKIPPED\n");
        return 77;
    }
    D3D12_FEATURE_DATA_D3D12_OPTIONS options = {};
    device->CheckFeatureSupport(D3D12_FEATURE_D3D12_OPTIONS, &options, sizeof options);
    if (!options.StandardSwizzle64KBSupported) {
        std::printf("standard swizzle (WARP): not supported by this WARP, SKIPPED\n");
        return 77;
    }
    const Case cases[] = {
        {"R8 2D 512x300", DXGI_FORMAT_R8_UINT, 2, 512, 300, 1, 3, 1, 1},
        {"R16 2D 300x260", DXGI_FORMAT_R16_UINT, 2, 300, 260, 1, 3, 2, 1},
        {"R32 2D 300x200", DXGI_FORMAT_R32_UINT, 2, 300, 200, 1, 2, 4, 1},
        {"R32G32 2D 200x130", DXGI_FORMAT_R32G32_UINT, 2, 200, 130, 1, 2, 8, 1},
        {"R32G32B32A32 2D 130x70", DXGI_FORMAT_R32G32B32A32_UINT, 2, 130, 70, 1, 2, 16, 1},
        {"BC1 2D 1024x520", DXGI_FORMAT_BC1_UNORM, 2, 1024, 520, 1, 2, 8, 4},
        {"BC3 2D 512x260", DXGI_FORMAT_BC3_UNORM, 2, 512, 260, 1, 2, 16, 4},
        {"R8 3D 70x40x36", DXGI_FORMAT_R8_UINT, 3, 70, 40, 36, 1, 1, 1},
        {"R16 3D 40x36x34", DXGI_FORMAT_R16_UINT, 3, 40, 36, 34, 1, 2, 1},
        {"R32 3D 40x36x20", DXGI_FORMAT_R32_UINT, 3, 40, 36, 20, 1, 4, 1},
        {"R32G32 3D 36x20x18", DXGI_FORMAT_R32G32_UINT, 3, 36, 20, 18, 1, 8, 1},
        {"R32G32B32A32 3D 20x18x20", DXGI_FORMAT_R32G32B32A32_UINT, 3, 20, 18, 20, 1, 16, 1},
    };
    int differing_cases = 0, volumes_differ = 0;
    for (const Case &c : cases) {
        long long differ = 0;
        int tail = 0;
        const long long equal = compare(device, c, 9, &differ, &tail);
        if (equal < 0) {
            ++failures;
            continue;
        }
        std::printf("%-26s SW_64KB_S: %lld equal, %lld differ; %d packed mip(s) not compared\n", c.name, equal, differ, tail);
        if (c.dimension == 3) {
            // Not asserted: no source says the console's 3D SW_64KB_S is D3D's
            // 3D standard swizzle (the engine's 3D S uses small thick
            // micro-blocks; D3D keeps x contiguous). The engine accepts no
            // other 64 KiB mode for volumes. Reported for the record.
            if (differ) ++volumes_differ;
            continue;
        }
        if (differ) ++differing_cases;
        CHECK(equal > 0);
    }
    // Negative control: the display mode (SW_64KB_D, 10) at 32 bpp must not
    // match (at 16 bpp D and S coincide for 2D, so that is no control).
    {
        long long differ = 0;
        int tail = 0;
        const long long equal = compare(device, cases[2], 10, &differ, &tail);
        std::printf("negative control R32 2D as SW_64KB_D: %lld equal, %lld differ\n", equal, differ);
        CHECK(differ > 0);
    }
    device->Release();
    warp->Release();
    factory->Release();
    if (differing_cases) {
        std::fprintf(stderr, "standard swizzle (WARP): %d case(s) differ from the engine\n", differing_cases);
        return 1;
    }
    if (failures) {
        std::fprintf(stderr, "standard swizzle (WARP): %d failures\n", failures);
        return 1;
    }
    std::printf("standard swizzle (WARP): every compared 2D element address equals the engine's SW_64KB_S; "
                "3D: %d of 5 volumes differ from D3D's 3D standard swizzle (reported, not asserted)\n",
                volumes_differ);
    return 0;
}
