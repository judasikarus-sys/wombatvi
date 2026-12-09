// SPDX-License-Identifier: AGPL-3.0-or-later (original WOMBATVI code)
// TEXTURE.NUKE P0.3: guest texture -> host upload -> GPU, checked on the GPU.
// C++ for D3D12/COM only; the numerical work is the Fortran engine's.
//
// For each case a guest texture (unique bytes, laid out by the engine) is
// detiled by wombatvi_wtl_detile_v1 into the footprints D3D12's
// GetCopyableFootprints gives (the independent host-layout reference),
// at a nonzero offset in an upload buffer, copied into a texture, then
//   read back with CopyTextureRegion and compared row by row, and
//   (uncompressed RGBA8_UINT cases) loaded by an HLSL compute shader
//   (Texture2DArray / Texture3D Load, every mip, slice and depth slice) and
//   compared texel by texel,
// against expected bytes built element by element from the engine's
// addresses (wombatvi_wtl_offset_v1, not the detile). Row padding and the
// bytes before the offset must stay untouched. wombatvi_wtl_upload_check_v1
// must accept D3D12's footprints and refuse tampered ones with the right
// status. Odd sizes, small BC mips, arrays, a cube, a volume, linear guest
// rows. No device: SKIPPED (77), never a pass.
#include <windows.h>
#include <d3d12.h>
#include <d3dcompiler.h>
#include <dxgi1_4.h>
#include <wrl/client.h>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <stdexcept>
#include <string>
#include <vector>

#include "texture_layout.h"

using Microsoft::WRL::ComPtr;

static_assert(sizeof(D3D12_PLACED_SUBRESOURCE_FOOTPRINT) == sizeof(wtl_footprint));

namespace {

struct Skip : std::runtime_error {
    using std::runtime_error::runtime_error;
};

int failures;

void check(HRESULT hr, const char *what) {
    if (FAILED(hr)) throw std::runtime_error(std::string(what) + " failed: 0x" + std::to_string(static_cast<unsigned long>(hr)));
}

void expect(bool ok, const std::string &what) {
    if (!ok) {
        if (failures < 30) std::fprintf(stderr, "FAIL: %s\n", what.c_str());
        ++failures;
    }
}

const char *SHADER = R"(
cbuffer C : register(b0) { uint mip; uint slice; uint width; uint height; uint base; uint depth; };
#ifdef VOLUME
Texture3D<uint4> t : register(t0);
#else
Texture2DArray<uint4> t : register(t0);
#endif
RWByteAddressBuffer o : register(u0);
[numthreads(4, 4, 4)]
void main(uint3 id : SV_DispatchThreadID) {
    if (id.x >= width || id.y >= height || id.z >= depth) return;
#ifdef VOLUME
    uint4 v = t.Load(int4(id.x, id.y, id.z, mip));
    uint i = (id.z * height + id.y) * width + id.x;
#else
   uint4 v = t.Load(int4(id.x, id.y, slice, mip));
    uint i = id.y * width + id.x;
#endif
    o.Store(base + i * 4, v.x | (v.y << 8) | (v.z << 16) | (v.w << 24));
}
)";

struct Case {
    const char *name;
    DXGI_FORMAT format;
    uint32_t dim; // 2 or 3
    uint32_t width, height, depth_or_array, mips, element_bytes, block;
    uint32_t modes[4]; // first that the engine addresses
    bool sample;       // RGBA8_UINT: also an HLSL Load check
};

struct Gpu {
    ComPtr<ID3D12Device> device;
    ComPtr<ID3D12CommandQueue> queue;
    ComPtr<ID3D12CommandAllocator> allocator;
    ComPtr<ID3D12GraphicsCommandList> list;
    ComPtr<ID3D12Fence> fence;
    uint64_t fence_value = 0;
    ComPtr<ID3D12RootSignature> root;
    ComPtr<ID3D12PipelineState> array_pso, volume_pso;

    void create() {
        ComPtr<IDXGIFactory4> factory;
        check(CreateDXGIFactory1(IID_PPV_ARGS(factory.GetAddressOf())), "DXGI factory");
        ComPtr<IDXGIAdapter1> best;
        SIZE_T most = 0;
        DXGI_ADAPTER_DESC1 chosen{};
        for (UINT i = 0;; ++i) {
            ComPtr<IDXGIAdapter1> a;
            const auto hr = factory->EnumAdapters1(i, a.GetAddressOf());
            if (hr == DXGI_ERROR_NOT_FOUND) break;
            check(hr, "EnumAdapters1");
            DXGI_ADAPTER_DESC1 d{};
            check(a->GetDesc1(&d), "GetDesc1");
            if ((d.Flags & DXGI_ADAPTER_FLAG_SOFTWARE) || d.DedicatedVideoMemory < most) continue;
            best = a;
            most = d.DedicatedVideoMemory;
            chosen = d;
        }
        if (!best) throw Skip("no hardware adapter");
        if (FAILED(D3D12CreateDevice(best.Get(), D3D_FEATURE_LEVEL_11_0, IID_PPV_ARGS(device.GetAddressOf()))))
            throw Skip("no D3D12 device");
        std::printf("adapter vendor=%04x device=%04x\n", static_cast<unsigned>(chosen.VendorId), static_cast<unsigned>(chosen.DeviceId));
        D3D12_COMMAND_QUEUE_DESC q{};
        q.Type = D3D12_COMMAND_LIST_TYPE_DIRECT;
        check(device->CreateCommandQueue(&q, IID_PPV_ARGS(queue.GetAddressOf())), "queue");
        check(device->CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT, IID_PPV_ARGS(allocator.GetAddressOf())), "allocator");
        check(device->CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, allocator.Get(), nullptr, IID_PPV_ARGS(list.GetAddressOf())), "list");
        check(list->Close(), "close");
        check(device->CreateFence(0, D3D12_FENCE_FLAG_NONE, IID_PPV_ARGS(fence.GetAddressOf())), "fence");

        D3D12_DESCRIPTOR_RANGE range{D3D12_DESCRIPTOR_RANGE_TYPE_SRV, 1, 0, 0, 0};
        D3D12_ROOT_PARAMETER params[3]{};
        params[0].ParameterType = D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE;
        params[0].DescriptorTable = {1, &range};
        params[1].ParameterType = D3D12_ROOT_PARAMETER_TYPE_UAV;
        params[1].Descriptor = {0, 0};
        params[2].ParameterType = D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS;
        params[2].Constants = {0, 0, 6};
        D3D12_ROOT_SIGNATURE_DESC rs{3, params, 0, nullptr, D3D12_ROOT_SIGNATURE_FLAG_NONE};
        ComPtr<ID3DBlob> blob, error;
        check(D3D12SerializeRootSignature(&rs, D3D_ROOT_SIGNATURE_VERSION_1, blob.GetAddressOf(), error.GetAddressOf()), "root signature");
        check(device->CreateRootSignature(0, blob->GetBufferPointer(), blob->GetBufferSize(), IID_PPV_ARGS(root.GetAddressOf())), "root");
        array_pso = pipeline(false);
        volume_pso = pipeline(true);
    }

    ComPtr<ID3D12PipelineState> pipeline(bool volume) {
        const D3D_SHADER_MACRO defines[] = {{"VOLUME", "1"}, {nullptr, nullptr}};
        ComPtr<ID3DBlob> code, error;
        const HRESULT hr = D3DCompile(SHADER, std::strlen(SHADER), "upload_gpu_check", volume ? defines : nullptr, nullptr, "main",
                                      "cs_5_0", D3DCOMPILE_OPTIMIZATION_LEVEL3, 0, code.GetAddressOf(), error.GetAddressOf());
        if (FAILED(hr)) {
            if (error) std::fprintf(stderr, "%s\n", static_cast<const char *>(error->GetBufferPointer()));
            throw std::runtime_error("D3DCompile");
        }
        D3D12_COMPUTE_PIPELINE_STATE_DESC d{};
        d.pRootSignature = root.Get();
        d.CS = {code->GetBufferPointer(), code->GetBufferSize()};
        ComPtr<ID3D12PipelineState> pso;
        check(device->CreateComputePipelineState(&d, IID_PPV_ARGS(pso.GetAddressOf())), "pipeline");
        return pso;
    }

    ComPtr<ID3D12Resource> buffer(D3D12_HEAP_TYPE type, uint64_t bytes, D3D12_RESOURCE_STATES state,
                                  D3D12_RESOURCE_FLAGS flags = D3D12_RESOURCE_FLAG_NONE) {
        D3D12_HEAP_PROPERTIES heap{};
        heap.Type = type;
        D3D12_RESOURCE_DESC d{};
        d.Dimension = D3D12_RESOURCE_DIMENSION_BUFFER;
        d.Width = bytes;
        d.Height = d.DepthOrArraySize = d.MipLevels = 1;
        d.SampleDesc.Count = 1;
        d.Layout = D3D12_TEXTURE_LAYOUT_ROW_MAJOR;
        d.Flags = flags;
        ComPtr<ID3D12Resource> r;
        check(device->CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &d, state, nullptr, IID_PPV_ARGS(r.GetAddressOf())), "buffer");
        return r;
    }

    void run() {
        check(list->Close(), "close");
        ID3D12CommandList *lists[] = {list.Get()};
        queue->ExecuteCommandLists(1, lists);
        check(queue->Signal(fence.Get(), ++fence_value), "signal");
        HANDLE event = CreateEventW(nullptr, FALSE, FALSE, nullptr);
        if (fence->GetCompletedValue() < fence_value && SUCCEEDED(fence->SetEventOnCompletion(fence_value, event)))
            WaitForSingleObject(event, 30000);
        if (event) CloseHandle(event);
        check(device->GetDeviceRemovedReason(), "device removed");
    }
};

void barrier(ID3D12GraphicsCommandList *list, ID3D12Resource *r, D3D12_RESOURCE_STATES from, D3D12_RESOURCE_STATES to) {
    D3D12_RESOURCE_BARRIER b{};
    b.Type = D3D12_RESOURCE_BARRIER_TYPE_TRANSITION;
    b.Transition = {r, D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES, from, to};
    list->ResourceBarrier(1, &b);
}

// The footprint checks: D3D12's must pass; tampered ones must fail as named.
void footprint_checks(const Case &c, const wtl_layout &l, std::vector<D3D12_PLACED_SUBRESOURCE_FOOTPRINT> fps,
                      std::vector<UINT> rows, uint64_t total) {
    const int32_t count = int32_t(fps.size()), mips = int32_t(c.mips);
    std::vector<int32_t> status(fps.size(), -9);
    auto run = [&](int32_t first, uint64_t t) {
        return wombatvi_wtl_upload_check_v1(&l, first, mips, count, reinterpret_cast<const wtl_footprint *>(fps.data()),
                                            rows.data(), int64_t(t), status.data());
    };
    const std::string at = std::string(c.name) + ": ";
    expect(run(0, total) == 0, at + "D3D12 footprints refused");
    for (int32_t i = 0; i < count; ++i) expect(status[size_t(i)] == 0, at + "subresource " + std::to_string(i) + " status " + std::to_string(status[size_t(i)]));
    auto tampered = [&](int32_t want, auto &&change, auto &&undo) {
        change();
        const int32_t bad = run(0, total);
        expect(bad >= 1 && status[0] == want, at + "tamper expecting " + std::to_string(want) + " gave " + std::to_string(status[0]));
        undo();
    };
    const uint32_t pitch = fps[0].Footprint.RowPitch;
    const uint64_t row_bytes = uint64_t(l.mip[0].width) * c.element_bytes;
    if (row_bytes > 256)
        tampered(1, [&] { fps[0].Footprint.RowPitch = 256; }, [&] { fps[0].Footprint.RowPitch = pitch; });
    tampered(2, [&] { rows[0] += 1; }, [&] { rows[0] -= 1; });
    const DXGI_FORMAT own = fps[0].Footprint.Format;
    tampered(8, [&] { fps[0].Footprint.Format = DXGI_FORMAT_B5G6R5_UNORM; }, [&] { fps[0].Footprint.Format = own; });
    tampered(3, [&] { fps[0].Footprint.Depth += 1; }, [&] { fps[0].Footprint.Depth -= 1; });
    tampered(4, [&] { fps[0].Footprint.Width += 4 * c.block; }, [&] { fps[0].Footprint.Width -= 4 * c.block; });
    tampered(5, [&] { fps[0].Offset += 256; }, [&] { fps[0].Offset -= 256; });
    if (count > 1) {
        const uint64_t next = fps[1].Offset;
        tampered(6, [&] { fps[1].Offset = 512; }, [&] { fps[1].Offset = next; });
    }
    expect(run(0, 16) >= 1 && status[0] == 6, at + "short total accepted");
    expect(run(int32_t(c.mips), total) == count && status[0] == 7, at + "mip outside accepted");
    expect(wombatvi_wtl_upload_check_v1(&l, 0, 0, count, reinterpret_cast<const wtl_footprint *>(fps.data()), rows.data(), int64_t(total),
                                        status.data()) == WTL_INVALID,
           at + "zero mips accepted");
}

// shift: negative control, subresource 0 detiled 4 bytes late; its rows must
// then differ on readback (counted in shifted, not as failures).
uint64_t shifted;

bool one_case(Gpu &g, const Case &c, std::vector<uint8_t> &src, bool shift = false) {
    wtl_layout l{};
    wtl_desc d{};
    uint32_t mode = 0;
    bool found = false;
    for (uint32_t m : c.modes) {
        d = wtl_desc{c.dim, c.width, c.height, c.depth_or_array, c.mips, c.element_bytes, c.block, 1, m, 0};
        if (wombatvi_wtl_layout_v1(&d, &l) == WTL_OK && l.pattern != -1) {
            mode = m;
            found = true;
            break;
        }
    }
    if (!found) {
        std::fprintf(stderr, "FAIL: %s: no addressable guest mode\n", c.name);
        ++failures;
        return false;
    }
    src.resize(size_t(l.size));
    uint64_t seed = 0x9e3779b97f4a7c15ull ^ uint64_t(c.width) * 131 ^ uint64_t(c.format);
    for (auto &b : src) {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        b = uint8_t(seed >> 40);
    }

    D3D12_RESOURCE_DESC rd{};
    rd.Dimension = c.dim == 3 ? D3D12_RESOURCE_DIMENSION_TEXTURE3D : D3D12_RESOURCE_DIMENSION_TEXTURE2D;
    rd.Width = c.width;
    rd.Height = c.height;
    rd.DepthOrArraySize = uint16_t(c.depth_or_array);
    rd.MipLevels = uint16_t(c.mips);
    rd.Format = c.format;
    rd.SampleDesc.Count = 1;
    const uint32_t slices = c.dim == 3 ? 1 : c.depth_or_array;
    const uint32_t count = c.mips * slices;
    std::vector<D3D12_PLACED_SUBRESOURCE_FOOTPRINT> fps(count);
    std::vector<UINT> rows(count);
    std::vector<UINT64> row_sizes(count);
    UINT64 total = 0;
    g.device->GetCopyableFootprints(&rd, 0, count, 0, fps.data(), rows.data(), row_sizes.data(), &total);
    footprint_checks(c, l, fps, rows, total);

    // Upload at a nonzero offset; 0xCD everywhere detile must not write.
    const uint64_t base = 1536;
    auto upload = g.buffer(D3D12_HEAP_TYPE_UPLOAD, base + total, D3D12_RESOURCE_STATE_GENERIC_READ);
    uint8_t *up = nullptr;
    check(upload->Map(0, nullptr, reinterpret_cast<void **>(&up)), "map upload");
    std::memset(up, 0xcd, size_t(base + total));
    std::vector<std::vector<uint8_t>> want(count);
    for (uint32_t i = 0; i < count; ++i) {
        const uint32_t mip = i % c.mips, slice = i / c.mips;
        const wtl_mip &m = l.mip[mip];
        const uint32_t depth = c.dim == 3 ? m.depth : 1;
        const auto &f = fps[i];
        const int64_t pitch = f.Footprint.RowPitch, plane = pitch * rows[i];
        const int64_t late = shift && i == 0 ? 4 : 0;
        const int32_t rc = wombatvi_wtl_detile_v1(&l, int32_t(mip), int32_t(slice), src.data(), int64_t(src.size()),
                                                  up + base + f.Offset + late, int64_t(total - f.Offset) - late, pitch, plane);
        expect(rc == WTL_OK, std::string(c.name) + ": detile of subresource " + std::to_string(i) + " rc " + std::to_string(rc));
        const uint64_t row = uint64_t(m.width) * c.element_bytes;
        expect(row == row_sizes[i], std::string(c.name) + ": guest row bytes != D3D12 row size, subresource " + std::to_string(i));
        auto &w = want[i];
        w.resize(size_t(row) * m.height * depth);
        for (uint32_t z = 0; z < depth; ++z)
            for (uint32_t y = 0; y < m.height; ++y) {
                for (uint32_t x = 0; x < m.width; ++x) {
                    int64_t at = -1;
                    const uint32_t zz = c.dim == 3 ? z : slice;
                    check(wombatvi_wtl_offset_v1(&l, int32_t(mip), int32_t(x), int32_t(y), int32_t(zz), &at) == WTL_OK ? S_OK : E_FAIL, "offset");
                    std::memcpy(&w[(size_t(z) * m.height + y) * row + size_t(x) * c.element_bytes], &src[size_t(at)], c.element_bytes);
                }
                // Row padding untouched by detile.
                const uint8_t *r = up + base + f.Offset + z * plane + y * pitch;
                const bool last = z + 1 == depth && y + 1 == m.height;
                for (int64_t k = int64_t(row) + late; k < (last ? int64_t(row) : pitch); ++k)
                    if (r[k] != 0xcd) {
                        expect(false, std::string(c.name) + ": row padding written");
                        break;
                    }
            }
    }
    for (uint64_t k = 0; k < base; ++k)
        if (up[k] != 0xcd) {
            expect(false, std::string(c.name) + ": bytes before the offset written");
            break;
        }
    upload->Unmap(0, nullptr);

    D3D12_HEAP_PROPERTIES heap{};
    heap.Type = D3D12_HEAP_TYPE_DEFAULT;
    ComPtr<ID3D12Resource> texture;
    check(g.device->CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &rd, D3D12_RESOURCE_STATE_COPY_DEST, nullptr,
                                            IID_PPV_ARGS(texture.GetAddressOf())),
          "texture");
    auto readback = g.buffer(D3D12_HEAP_TYPE_READBACK, total, D3D12_RESOURCE_STATE_COPY_DEST);
    uint64_t elements = 0;
    std::vector<uint64_t> sample_at(count);
    for (uint32_t i = 0; i < count; ++i) {
        sample_at[i] = elements * 4;
        elements += want[i].size() / c.element_bytes;
    }
    ComPtr<ID3D12Resource> out, out_back;
    ComPtr<ID3D12DescriptorHeap> heap_srv;
    if (c.sample) {
        out = g.buffer(D3D12_HEAP_TYPE_DEFAULT, elements * 4, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS);
        out_back = g.buffer(D3D12_HEAP_TYPE_READBACK, elements * 4, D3D12_RESOURCE_STATE_COPY_DEST);
        D3D12_DESCRIPTOR_HEAP_DESC hd{D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV, 1, D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE, 0};
        check(g.device->CreateDescriptorHeap(&hd, IID_PPV_ARGS(heap_srv.GetAddressOf())), "descriptor heap");
        D3D12_SHADER_RESOURCE_VIEW_DESC sv{};
        sv.Format = c.format;
        sv.Shader4ComponentMapping = D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING;
        if (c.dim == 3) {
            sv.ViewDimension = D3D12_SRV_DIMENSION_TEXTURE3D;
            sv.Texture3D.MipLevels = c.mips;
        } else {
            sv.ViewDimension = D3D12_SRV_DIMENSION_TEXTURE2DARRAY;
            sv.Texture2DArray.MipLevels = c.mips;
            sv.Texture2DArray.ArraySize = c.depth_or_array;
        }
        g.device->CreateShaderResourceView(texture.Get(), &sv, heap_srv->GetCPUDescriptorHandleForHeapStart());
    }

    check(g.allocator->Reset(), "allocator reset");
    check(g.list->Reset(g.allocator.Get(), nullptr), "list reset");
    for (uint32_t i = 0; i < count; ++i) {
        D3D12_TEXTURE_COPY_LOCATION to{}, from{};
        to.pResource = texture.Get();
        to.Type = D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX;
        to.SubresourceIndex = i;
        from.pResource = upload.Get();
        from.Type = D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT;
        from.PlacedFootprint = fps[i];
        from.PlacedFootprint.Offset += base;
        g.list->CopyTextureRegion(&to, 0, 0, 0, &from, nullptr);
    }
    barrier(g.list.Get(), texture.Get(), D3D12_RESOURCE_STATE_COPY_DEST,
            D3D12_RESOURCE_STATE_COPY_SOURCE | D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE);
    for (uint32_t i = 0; i < count; ++i) {
        D3D12_TEXTURE_COPY_LOCATION to{}, from{};
        from.pResource = texture.Get();
        from.Type = D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX;
        from.SubresourceIndex = i;
        to.pResource = readback.Get();
        to.Type = D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT;
        to.PlacedFootprint = fps[i];
        g.list->CopyTextureRegion(&to, 0, 0, 0, &from, nullptr);
    }
    if (c.sample) {
        ID3D12DescriptorHeap *heaps[] = {heap_srv.Get()};
        g.list->SetDescriptorHeaps(1, heaps);
        g.list->SetComputeRootSignature(g.root.Get());
        g.list->SetPipelineState(c.dim == 3 ? g.volume_pso.Get() : g.array_pso.Get());
        g.list->SetComputeRootDescriptorTable(0, heap_srv->GetGPUDescriptorHandleForHeapStart());
        g.list->SetComputeRootUnorderedAccessView(1, out->GetGPUVirtualAddress());
        for (uint32_t i = 0; i < count; ++i) {
            const uint32_t mip = i % c.mips, slice = i / c.mips;
            const wtl_mip &m = l.mip[mip];
            const uint32_t depth = c.dim == 3 ? m.depth : 1;
            const uint32_t k[6] = {mip, slice, m.width, m.height, uint32_t(sample_at[i]), depth};
            g.list->SetComputeRoot32BitConstants(2, 6, k, 0);
            g.list->Dispatch((m.width + 3) / 4, (m.height + 3) / 4, (depth + 3) / 4);
        }
        barrier(g.list.Get(), out.Get(), D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COPY_SOURCE);
        g.list->CopyResource(out_back.Get(), out.Get());
    }
    g.run();

    uint8_t *rb = nullptr;
    const D3D12_RANGE all{0, size_t(total)};
    check(readback->Map(0, &all, reinterpret_cast<void **>(&rb)), "map readback");
    uint64_t compared = 0;
    for (uint32_t i = 0; i < count; ++i) {
        const wtl_mip &m = l.mip[i % c.mips];
        const uint32_t depth = c.dim == 3 ? m.depth : 1;
        const uint64_t row = uint64_t(m.width) * c.element_bytes, pitch = fps[i].Footprint.RowPitch, plane = pitch * rows[i];
        for (uint32_t z = 0; z < depth; ++z)
            for (uint32_t y = 0; y < m.height; ++y) {
                const bool same = std::memcmp(rb + fps[i].Offset + z * plane + y * pitch, &want[i][(size_t(z) * m.height + y) * row], size_t(row)) == 0;
                if (shift && i == 0) {
                    shifted += !same;
                    continue;
                }
                expect(same, std::string(c.name) + ": readback differs, subresource " + std::to_string(i) + " row " + std::to_string(y) +
                                 " depth " + std::to_string(z));
                compared += same ? row : 0;
            }
    }
    readback->Unmap(0, nullptr);
    uint64_t sampled = 0;
    if (c.sample) {
        uint8_t *sb = nullptr;
        const D3D12_RANGE s{0, size_t(elements * 4)};
        check(out_back->Map(0, &s, reinterpret_cast<void **>(&sb)), "map sampled");
        for (uint32_t i = 0; i < count; ++i) {
            const bool same = std::memcmp(sb + sample_at[i], want[i].data(), want[i].size()) == 0;
            if (shift && i == 0) {
                shifted += !same;
                continue;
            }
            expect(same, std::string(c.name) + ": HLSL Load differs, subresource " + std::to_string(i));
            sampled += same ? want[i].size() : 0;
        }
        out_back->Unmap(0, nullptr);
    }
    std::printf("%-28s mode %2u: %u subresources, %llu bytes read back equal, %llu bytes loaded by HLSL equal\n", c.name, mode, count,
                static_cast<unsigned long long>(compared), static_cast<unsigned long long>(sampled));
    return true;
}

} // namespace

int main() {
    if (!wombatvi_wtl_available_v1()) {
        std::puts("texture layout engine not built: SKIPPED");
        return 77;
    }
    const Case cases[] = {
        {"RGBA8 37x23 mips 6", DXGI_FORMAT_R8G8B8A8_UINT, 2, 37, 23, 1, 6, 4, 1, {9, 5, 1, 0}, true},
        {"RGBA8 3x5 mips 3", DXGI_FORMAT_R8G8B8A8_UINT, 2, 3, 5, 1, 3, 4, 1, {9, 5, 1, 0}, true},
        {"RGBA8 array 3 50x31 mips 4", DXGI_FORMAT_R8G8B8A8_UINT, 2, 50, 31, 3, 4, 4, 1, {5, 9, 1, 0}, true},
        {"RGBA8 cube 32x32 mips 6", DXGI_FORMAT_R8G8B8A8_UINT, 2, 32, 32, 6, 6, 4, 1, {9, 5, 1, 0}, true},
        {"RGBA8 volume 19x13x7 mips 3", DXGI_FORMAT_R8G8B8A8_UINT, 3, 19, 13, 7, 3, 4, 1, {9, 5, 1, 0}, true},
        {"RGBA8 linear 33x17 mips 4", DXGI_FORMAT_R8G8B8A8_UINT, 2, 33, 17, 1, 4, 4, 1, {0, 0, 0, 0}, true},
        {"BC1 68x44 mips 7", DXGI_FORMAT_BC1_UNORM, 2, 68, 44, 1, 7, 8, 4, {9, 5, 1, 0}, false},
        {"BC3 array 2 64x40 mips 5", DXGI_FORMAT_BC3_UNORM, 2, 64, 40, 2, 5, 16, 4, {5, 9, 1, 0}, false},
        {"RGBA16 33x17 mips 4", DXGI_FORMAT_R16G16B16A16_UINT, 2, 33, 17, 1, 4, 8, 1, {10, 9, 1, 0}, false},
    };
    try {
        Gpu g;
        g.create();
        std::vector<uint8_t> src;
        int done = 0;
        for (const Case &c : cases) done += one_case(g, c, src);
        one_case(g, cases[0], src, true);
        std::printf("negative control (subresource 0 detiled 4 bytes late): %llu mismatching rows/loads seen\n",
                    static_cast<unsigned long long>(shifted));
        expect(shifted > 0, "negative control: a shifted upload was not detected");
        std::printf("upload gpu check: %d of %zu cases run, %d failures\n", done, sizeof cases / sizeof cases[0], failures);
    } catch (const Skip &s) {
        std::printf("SKIPPED: %s\n", s.what());
        return 77;
    } catch (const std::exception &e) {
        std::fprintf(stderr, "error: %s\n", e.what());
        return 1;
    }
    return failures ? 1 : 0;
}
