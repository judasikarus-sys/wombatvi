// SPDX-License-Identifier: AGPL-3.0-or-later
// RT.A3.C alias copy executor. See texture_alias.h. Original WOMBATVI code.
#define WIDL_EXPLICIT_AGGREGATE_RETURNS  // MSVC ABI for GetDesc (struct return)
#include "texture_alias.h"

#include <d3d12.h>

#include <vector>

namespace {
constexpr uint64_t PLACEMENT = D3D12_TEXTURE_DATA_PLACEMENT_ALIGNMENT;

uint32_t subresources(const D3D12_RESOURCE_DESC &d) {
    const uint32_t layers = d.Dimension == D3D12_RESOURCE_DIMENSION_TEXTURE3D ? 1u : d.DepthOrArraySize;
    return uint32_t(d.MipLevels) * layers;
}

bool copyable(const D3D12_RESOURCE_DESC &d) {
    return d.Dimension >= D3D12_RESOURCE_DIMENSION_TEXTURE1D && d.SampleDesc.Count == 1 &&
           (d.Flags & D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL) == 0;
}

struct Part {
    D3D12_PLACED_SUBRESOURCE_FOOTPRINT from, to;  // target's, view's (same offset)
    uint32_t target, view;
};

D3D12_RESOURCE_BARRIER transition(ID3D12Resource *r, D3D12_RESOURCE_STATES before, D3D12_RESOURCE_STATES after) {
    D3D12_RESOURCE_BARRIER b{};
    b.Type = D3D12_RESOURCE_BARRIER_TYPE_TRANSITION;
    b.Transition.pResource = r;
    b.Transition.Subresource = D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES;
    b.Transition.StateBefore = before;
    b.Transition.StateAfter = after;
    return b;
}
}  // namespace

extern "C" WTA_API int32_t wombatvi_alias_copy_v1(void *device_, void *list_, void *target_, void *view_, void *buffer_,
                                                  uint64_t buffer_bytes, const wtl_copy *entries, int32_t count,
                                                  wta_result *result) {
    auto *device = static_cast<ID3D12Device *>(device_);
    auto *list = static_cast<ID3D12GraphicsCommandList *>(list_);
    auto *target = static_cast<ID3D12Resource *>(target_);
    auto *view = static_cast<ID3D12Resource *>(view_);
    auto *buffer = static_cast<ID3D12Resource *>(buffer_);
    if (!device || !target || !view || !result || count < 0 || (count > 0 && !entries) || (list && !buffer))
        return WTA_INVALID;
    *result = wta_result{};
    const D3D12_RESOURCE_DESC td = target->GetDesc(), vd = view->GetDesc();
    const bool both = copyable(td) && copyable(vd);
    std::vector<Part> parts;
    try {
        parts.reserve(size_t(count));
    } catch (...) {
        return WTA_INVALID;
    }
    uint64_t at = 0;
    for (int32_t i = 0; i < count; i++) {
        const wtl_copy &e = entries[i];
        if (e.status != WTL_MATCHED) continue;
        if (!both || e.target_subresource < 0 || uint32_t(e.target_subresource) >= subresources(td) ||
            e.view_subresource >= subresources(vd)) {
            result->rejected++;
            continue;
        }
        Part p{};
        UINT rows[2] = {};
        UINT64 row_bytes[2] = {};
        device->GetCopyableFootprints(&td, UINT(e.target_subresource), 1, at, &p.from, &rows[0], &row_bytes[0], nullptr);
        device->GetCopyableFootprints(&vd, e.view_subresource, 1, at, &p.to, &rows[1], &row_bytes[1], nullptr);
        const auto &a = p.from.Footprint, &b = p.to.Footprint;
        if (rows[0] == 0 || rows[0] != rows[1] || row_bytes[0] != row_bytes[1] || a.Depth != b.Depth ||
            a.RowPitch != b.RowPitch) {
            result->rejected++;
            continue;
        }
        p.target = UINT(e.target_subresource);
        p.view = e.view_subresource;
        parts.push_back(p);
        const uint64_t end = at + uint64_t(a.RowPitch) * rows[0] * a.Depth;
        at = (end + PLACEMENT - 1) / PLACEMENT * PLACEMENT;
    }
    result->bytes = at;
    result->copies = int32_t(parts.size());
    if (!list || parts.empty()) return WTA_OK;
    if (buffer_bytes < at) return WTA_SMALL_BUFFER;

    auto location = [](ID3D12Resource *r, uint32_t sub) {
        D3D12_TEXTURE_COPY_LOCATION l{};
        l.pResource = r;
        l.Type = D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX;
        l.SubresourceIndex = sub;
        return l;
    };
    auto rows = [buffer](const D3D12_PLACED_SUBRESOURCE_FOOTPRINT &f) {
        D3D12_TEXTURE_COPY_LOCATION l{};
        l.pResource = buffer;
        l.Type = D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT;
        l.PlacedFootprint = f;
        return l;
    };
    D3D12_RESOURCE_BARRIER b = transition(buffer, D3D12_RESOURCE_STATE_COMMON, D3D12_RESOURCE_STATE_COPY_DEST);
    list->ResourceBarrier(1, &b);
    for (const Part &p : parts) {
        const auto to = rows(p.from), from = location(target, p.target);
        list->CopyTextureRegion(&to, 0, 0, 0, &from, nullptr);
    }
    b = transition(buffer, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_COPY_SOURCE);
    list->ResourceBarrier(1, &b);
    for (const Part &p : parts) {
        const auto to = location(view, p.view), from = rows(p.to);
        list->CopyTextureRegion(&to, 0, 0, 0, &from, nullptr);
    }
    b = transition(buffer, D3D12_RESOURCE_STATE_COPY_SOURCE, D3D12_RESOURCE_STATE_COMMON);
    list->ResourceBarrier(1, &b);
    return WTA_OK;
}
