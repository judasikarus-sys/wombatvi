// SPDX-License-Identifier: AGPL-3.0-or-later
// SHADOW.ALIAS.NATIVE D3D12 fixture (synthetic; not the Victory renderer).
//
// Shows that textures shaders pick by descriptor index keep following the
// GPU writes landed in title memory after their fingerprint rechecks have
// expired, through the native journal of texture_registry.cpp. The texture
// pass here does what draw.rs and descriptor/host.rs do with the journal on:
//   take the visible ranges -> make the textures holding bytes of them due ->
//   a due texture with a landing still in flight stays due (no upload of a
//   half-written range) -> upload the others from title memory -> sample.
// Title memory is a pagefile mapping seen through two views (a real alias).
// A shader writes the GPU bytes; they are landed as partial (even-dword)
// writes while a CPU thread writes the odd dwords through the other view.
// Every sampled texel is compared exactly with what was uploaded, and every
// refreshed texture with title memory. Controls show the stale result
// without the journal (and without the alias range).
#include "texture_registry.h"
#include <windows.h>
#include <d3d12.h>
#include <dxgi1_4.h>
#include <wrl/client.h>
#include <algorithm>
#include <atomic>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <fstream>
#include <memory>
#include <stdexcept>
#include <string>
#include <thread>
#include <utility>
#include <vector>
#if WOMBATVI_AGILITY_VERSION > 0
extern "C" {
__declspec(dllexport) extern const UINT D3D12SDKVersion = WOMBATVI_AGILITY_VERSION;
__declspec(dllexport) const char* D3D12SDKPath = ".\\D3D12\\";
}
#endif
using Microsoft::WRL::ComPtr;
namespace {
void check(HRESULT hr, const char* where) {
    if (FAILED(hr)) {
        std::fprintf(stderr, "%s HRESULT=0x%08lx\n", where, static_cast<unsigned long>(hr));
        throw std::runtime_error(where);
    }
}
void require(bool b, const std::string& where) {
    if (!b) throw std::runtime_error(where);
}
// The shader's Mix (gpu_journal.hlsl).
uint32_t mix(uint32_t round, uint32_t i) {
    uint32_t v = (round * 0x9E3779B1u) ^ (i * 0x85EBCA77u) ^ 0xC2B2AE3Du;
    v ^= v >> 15; v *= 0x2C1B3C6Du; v ^= v >> 12; v *= 0x297A2D39u; v ^= v >> 15;
    return v;
}
uint32_t cpu_value(uint32_t round, uint32_t i) { return ~mix(round ^ 0x00C0FFEEu, i); }
uint64_t fnv(const uint8_t* p, size_t n) {
    uint64_t h = 1469598103934665603ull;
    for (size_t i = 0; i < n; ++i) h = (h ^ p[i]) * 1099511628211ull;
    return h;
}
template <class H> D3D12_CPU_DESCRIPTOR_HANDLE cpu_start(H* heap) {
    if constexpr (requires { heap->GetCPUDescriptorHandleForHeapStart(); }) return heap->GetCPUDescriptorHandleForHeapStart();
    else { D3D12_CPU_DESCRIPTOR_HANDLE h{}; heap->GetCPUDescriptorHandleForHeapStart(&h); return h; }
}
ComPtr<ID3D12Resource> buffer(ID3D12Device* d, UINT64 bytes, D3D12_HEAP_TYPE heap, D3D12_RESOURCE_STATES state,
                              D3D12_RESOURCE_FLAGS flags = D3D12_RESOURCE_FLAG_NONE) {
    D3D12_HEAP_PROPERTIES hp{}; hp.Type = heap; hp.CreationNodeMask = 1; hp.VisibleNodeMask = 1;
    D3D12_RESOURCE_DESC rd{}; rd.Dimension = D3D12_RESOURCE_DIMENSION_BUFFER; rd.Width = bytes; rd.Height = 1;
    rd.DepthOrArraySize = 1; rd.MipLevels = 1; rd.SampleDesc.Count = 1; rd.Layout = D3D12_TEXTURE_LAYOUT_ROW_MAJOR; rd.Flags = flags;
    ComPtr<ID3D12Resource> r;
    check(d->CreateCommittedResource(&hp, D3D12_HEAP_FLAG_NONE, &rd, state, nullptr, IID_PPV_ARGS(r.GetAddressOf())), "buffer");
    return r;
}
D3D12_RESOURCE_BARRIER transition(ID3D12Resource* r, D3D12_RESOURCE_STATES from, D3D12_RESOURCE_STATES to) {
    D3D12_RESOURCE_BARRIER b{}; b.Type = D3D12_RESOURCE_BARRIER_TYPE_TRANSITION;
    b.Transition.pResource = r; b.Transition.Subresource = D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES;
    b.Transition.StateBefore = from; b.Transition.StateAfter = to;
    return b;
}
std::vector<char> read_file(const char* path) {
    std::ifstream f(path, std::ios::binary | std::ios::ate); require(f.good(), std::string("DXIL missing: ") + path);
    const auto size = f.tellg(); require(size > 0 && size < 1024 * 1024, "DXIL size");
    std::vector<char> bytes(static_cast<size_t>(size)); f.seekg(0);
    f.read(bytes.data(), static_cast<std::streamsize>(bytes.size())); require(f.good(), "DXIL read");
    return bytes;
}

constexpr uint64_t kTitle = 0x10000;        // title memory, both views
constexpr uint64_t kRecheck = 4;            // frames of fingerprint rechecks after an upload
constexpr uint64_t kStaging = 256 * 1024;   // upload space per frame
constexpr uint64_t kOut = 64 * 1024;        // shader output / readback

struct Texture {
    Texture(const char* n, uint64_t o, bool a, uint32_t w, uint32_t h, uint32_t m)
        : name(n), offset(o), alias(a), width(w), height(h), mips(m) {}
    const char* name;
    uint64_t offset;   // in title memory
    bool alias;        // seen through the second view
    uint32_t width, height, mips;
    uint32_t slot = 0; // descriptor index
    ComPtr<ID3D12Resource> resource;
    bool due = true;
    uint64_t uploads = 0, upload_frame = 0, fingerprint = 0, journal_refreshes = 0, fingerprint_refreshes = 0, deferred = 0;
    std::vector<uint32_t> uploaded; // dwords of the last upload, all mips
    std::vector<uint32_t> sampled;  // dwords the shader read last frame
    uint64_t bytes() const {
        uint64_t n = 0;
        for (uint32_t m = 0; m < mips; ++m) n += uint64_t(width >> m) * (height >> m) * 4;
        return n;
    }
    uint64_t mip_offset(uint32_t mip) const {
        uint64_t n = 0;
        for (uint32_t m = 0; m < mip; ++m) n += uint64_t(width >> m) * (height >> m) * 4;
        return n;
    }
};

struct Fixture {
    // Title memory.
    HANDLE section = nullptr;
    uint8_t* one = nullptr;
    uint8_t* two = nullptr;
    std::vector<uint32_t> model; // what title memory must hold, dword by dword
    wombatvi_texreg* registry = nullptr;
    // D3D12.
    ComPtr<ID3D12Device> device;
    ComPtr<ID3D12CommandQueue> queue;
    ComPtr<ID3D12Fence> fence;
    uint64_t fence_value = 0;
    HANDLE event = nullptr;
    ComPtr<ID3D12CommandAllocator> allocator;
    ComPtr<ID3D12GraphicsCommandList> list;
    ComPtr<ID3D12DescriptorHeap> heap;
    ComPtr<ID3D12RootSignature> root;
    ComPtr<ID3D12PipelineState> writer, sampler;
    ComPtr<ID3D12Resource> staging, out, readback;
    uint8_t* staging_ptr = nullptr;
    std::vector<Texture> textures;
    uint64_t frame = 0;
    std::vector<uint64_t> tickets; // every landing ticket, in order begun

    ~Fixture() {
        if (fence && event && fence_value && fence->GetCompletedValue() < fence_value) {
            if (SUCCEEDED(fence->SetEventOnCompletion(fence_value, event))) WaitForSingleObject(event, 30000);
        }
        if (staging_ptr) staging->Unmap(0, nullptr);
        if (event) CloseHandle(event);
        if (registry) wombatvi_texreg_destroy_v1(registry);
        if (one) UnmapViewOfFile(one);
        if (two) UnmapViewOfFile(two);
        if (section) CloseHandle(section);
    }
    uint64_t address(const Texture& t) const { return reinterpret_cast<uint64_t>((t.alias ? two : one) + t.offset); }
    uint32_t load(uint64_t offset) const { // title memory, through the first view
        return std::atomic_ref<uint32_t>(*reinterpret_cast<uint32_t*>(one + offset)).load(std::memory_order_acquire);
    }

    void title_memory() {
        section = CreateFileMappingW(INVALID_HANDLE_VALUE, nullptr, PAGE_READWRITE, 0, static_cast<DWORD>(kTitle), nullptr);
        require(section != nullptr, "CreateFileMapping");
        one = static_cast<uint8_t*>(MapViewOfFile(section, FILE_MAP_ALL_ACCESS, 0, 0, kTitle));
        two = static_cast<uint8_t*>(MapViewOfFile(section, FILE_MAP_ALL_ACCESS, 0, 0, kTitle));
        require(one && two && one != two, "two views of title memory");
        model.resize(kTitle / 4);
        for (uint32_t i = 0; i < model.size(); ++i) {
            model[i] = 0xA5000000u ^ (i * 2654435761u);
            std::atomic_ref<uint32_t>(*reinterpret_cast<uint32_t*>(one + 4ull * i)).store(model[i], std::memory_order_release);
        }
        for (uint32_t i = 0; i < model.size(); i += 97)
            require(std::atomic_ref<uint32_t>(*reinterpret_cast<uint32_t*>(two + 4ull * i)).load(std::memory_order_acquire) == model[i],
                    "the second view is not an alias of the first");
        registry = wombatvi_texreg_create_v1();
        require(registry != nullptr, "registry");
    }

    void create_device() {
        ComPtr<IDXGIFactory4> factory; check(CreateDXGIFactory1(IID_PPV_ARGS(factory.GetAddressOf())), "DXGI factory");
        // The hardware adapter with the most memory of its own.
        ComPtr<IDXGIAdapter1> best; SIZE_T most = 0; DXGI_ADAPTER_DESC1 chosen{};
        for (UINT i = 0;; ++i) {
            ComPtr<IDXGIAdapter1> a; const auto hr = factory->EnumAdapters1(i, a.GetAddressOf());
            if (hr == DXGI_ERROR_NOT_FOUND) break;
            check(hr, "EnumAdapters1");
            DXGI_ADAPTER_DESC1 d{}; check(a->GetDesc1(&d), "GetDesc1");
            if ((d.Flags & DXGI_ADAPTER_FLAG_SOFTWARE) || d.DedicatedVideoMemory < most) continue;
            best = a; most = d.DedicatedVideoMemory; chosen = d;
        }
        require(best.Get() != nullptr, "no hardware adapter");
        check(D3D12CreateDevice(best.Get(), D3D_FEATURE_LEVEL_12_0, IID_PPV_ARGS(device.GetAddressOf())), "D3D12CreateDevice");
        D3D12_FEATURE_DATA_SHADER_MODEL sm{static_cast<D3D_SHADER_MODEL>(0x66)};
        check(device->CheckFeatureSupport(D3D12_FEATURE_SHADER_MODEL, &sm, sizeof(sm)), "shader model");
        require(static_cast<unsigned>(sm.HighestShaderModel) >= 0x66, "SM6.6 unavailable (Windows 10 needs the Agility runtime: WOMBATVI_AGILITY_VERSION/DIR)");
        D3D12_FEATURE_DATA_D3D12_OPTIONS opts{}; check(device->CheckFeatureSupport(D3D12_FEATURE_D3D12_OPTIONS, &opts, sizeof(opts)), "options");
        require(opts.ResourceBindingTier == D3D12_RESOURCE_BINDING_TIER_3, "binding tier 3 required");
        std::printf("adapter vendor=%04x device=%04x shader_model=0x%x agility=%u\n", static_cast<unsigned>(chosen.VendorId),
                    static_cast<unsigned>(chosen.DeviceId), static_cast<unsigned>(sm.HighestShaderModel), static_cast<unsigned>(WOMBATVI_AGILITY_VERSION));
        D3D12_COMMAND_QUEUE_DESC qd{}; qd.Type = D3D12_COMMAND_LIST_TYPE_DIRECT;
        check(device->CreateCommandQueue(&qd, IID_PPV_ARGS(queue.GetAddressOf())), "queue");
        check(device->CreateFence(0, D3D12_FENCE_FLAG_NONE, IID_PPV_ARGS(fence.GetAddressOf())), "fence");
        event = CreateEventW(nullptr, FALSE, FALSE, nullptr); require(event != nullptr, "CreateEvent");
        check(device->CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT, IID_PPV_ARGS(allocator.GetAddressOf())), "allocator");
        check(device->CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, allocator.Get(), nullptr, IID_PPV_ARGS(list.GetAddressOf())), "list");
        check(list->Close(), "Close");
        D3D12_DESCRIPTOR_HEAP_DESC hd{}; hd.Type = D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV; hd.NumDescriptors = 16;
        hd.Flags = D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE;
        check(device->CreateDescriptorHeap(&hd, IID_PPV_ARGS(heap.GetAddressOf())), "descriptor heap");
        staging = buffer(device.Get(), kStaging, D3D12_HEAP_TYPE_UPLOAD, D3D12_RESOURCE_STATE_GENERIC_READ);
        void* p = nullptr; const D3D12_RANGE none{0, 0}; check(staging->Map(0, &none, &p), "Map staging"); staging_ptr = static_cast<uint8_t*>(p);
        out = buffer(device.Get(), kOut, D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS);
        readback = buffer(device.Get(), kOut, D3D12_HEAP_TYPE_READBACK, D3D12_RESOURCE_STATE_COPY_DEST);
    }

    void pipelines(const char* write_dxil, const char* sample_dxil) {
        D3D12_ROOT_PARAMETER1 params[2]{};
        params[0].ParameterType = D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS; params[0].Constants.Num32BitValues = 5;
        params[0].ShaderVisibility = D3D12_SHADER_VISIBILITY_ALL;
        params[1].ParameterType = D3D12_ROOT_PARAMETER_TYPE_UAV; params[1].Descriptor.ShaderRegister = 0;
        params[1].Descriptor.Flags = D3D12_ROOT_DESCRIPTOR_FLAG_DATA_VOLATILE; params[1].ShaderVisibility = D3D12_SHADER_VISIBILITY_ALL;
        D3D12_VERSIONED_ROOT_SIGNATURE_DESC rs{}; rs.Version = D3D_ROOT_SIGNATURE_VERSION_1_1;
        rs.Desc_1_1.NumParameters = 2; rs.Desc_1_1.pParameters = params;
        // CBV_SRV_UAV_HEAP_DIRECTLY_INDEXED; older headers may lack the enum spelling.
        rs.Desc_1_1.Flags = static_cast<D3D12_ROOT_SIGNATURE_FLAGS>(0x400);
        ComPtr<ID3DBlob> blob, error;
        const auto hr = D3D12SerializeVersionedRootSignature(&rs, blob.GetAddressOf(), error.GetAddressOf());
        if (FAILED(hr) && error.Get())
            std::fprintf(stderr, "root signature: %.*s\n", static_cast<int>(error->GetBufferSize()), static_cast<const char*>(error->GetBufferPointer()));
        check(hr, "serialize root signature");
        check(device->CreateRootSignature(0, blob->GetBufferPointer(), blob->GetBufferSize(), IID_PPV_ARGS(root.GetAddressOf())), "root signature");
        for (auto [path, pso] : {std::pair{write_dxil, std::addressof(writer)}, std::pair{sample_dxil, std::addressof(sampler)}}) {
            const auto bytes = read_file(path);
            D3D12_COMPUTE_PIPELINE_STATE_DESC pd{}; pd.pRootSignature = root.Get(); pd.CS = {bytes.data(), bytes.size()};
            check(device->CreateComputePipelineState(&pd, IID_PPV_ARGS(pso->GetAddressOf())), "compute pipeline");
        }
    }

    void make_textures() {
        // A and B overlap (B is A's second half); E is C through the other
        // view; F has two mips; D is the control nothing writes.
        textures = {
            {"A", 0x0000, false, 64, 64, 1},
            {"B", 0x2000, false, 64, 32, 1},
            {"C", 0x8000, false, 32, 32, 1},
            {"E", 0x8000, true, 32, 32, 1},
            {"F", 0xA000, false, 32, 32, 2},
            {"D", 0xC000, false, 32, 32, 1},
        };
        const auto step = device->GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV);
        uint32_t slot = 3; // not 0: indices are not positions
        for (auto& t : textures) {
            require(t.offset + t.bytes() <= kTitle, "texture outside title memory");
            D3D12_HEAP_PROPERTIES hp{}; hp.Type = D3D12_HEAP_TYPE_DEFAULT; hp.CreationNodeMask = 1; hp.VisibleNodeMask = 1;
            D3D12_RESOURCE_DESC rd = desc(t);
            check(device->CreateCommittedResource(&hp, D3D12_HEAP_FLAG_NONE, &rd, D3D12_RESOURCE_STATE_COPY_DEST, nullptr,
                                                  IID_PPV_ARGS(t.resource.GetAddressOf())), "texture");
            t.slot = slot++;
            D3D12_SHADER_RESOURCE_VIEW_DESC sd{}; sd.Format = DXGI_FORMAT_R32_UINT; sd.ViewDimension = D3D12_SRV_DIMENSION_TEXTURE2D;
            sd.Shader4ComponentMapping = D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING; sd.Texture2D.MipLevels = t.mips;
            auto h = cpu_start(heap.Get()); h.ptr += static_cast<SIZE_T>(t.slot) * step;
            device->CreateShaderResourceView(t.resource.Get(), &sd, h);
        }
    }
    static D3D12_RESOURCE_DESC desc(const Texture& t) {
        D3D12_RESOURCE_DESC rd{}; rd.Dimension = D3D12_RESOURCE_DIMENSION_TEXTURE2D; rd.Width = t.width; rd.Height = t.height;
        rd.DepthOrArraySize = 1; rd.MipLevels = static_cast<UINT16>(t.mips); rd.Format = DXGI_FORMAT_R32_UINT; rd.SampleDesc.Count = 1;
        rd.Layout = D3D12_TEXTURE_LAYOUT_UNKNOWN;
        return rd;
    }

    void begin_list() { check(allocator->Reset(), "allocator Reset"); check(list->Reset(allocator.Get(), nullptr), "list Reset"); }
    void execute() {
        check(list->Close(), "Close");
        ID3D12CommandList* lists[] = {list.Get()}; queue->ExecuteCommandLists(1, lists);
        check(queue->Signal(fence.Get(), ++fence_value), "Signal");
        check(fence->SetEventOnCompletion(fence_value, event), "SetEventOnCompletion");
        require(WaitForSingleObject(event, 30000) == WAIT_OBJECT_0, "GPU timeout");
        require(fence->GetCompletedValue() == fence_value, "fence (device removed?)");
        check(device->GetDeviceRemovedReason(), "device status");
    }
    std::vector<uint32_t> read_out(size_t dwords) {
        const D3D12_RANGE r{0, dwords * 4}; void* p = nullptr; check(readback->Map(0, &r, &p), "readback Map");
        std::vector<uint32_t> v(dwords); std::memcpy(v.data(), p, dwords * 4);
        const D3D12_RANGE none{0, 0}; readback->Unmap(0, &none);
        return v;
    }
    void bind(ID3D12PipelineState* pso) {
        ID3D12DescriptorHeap* heaps[] = {heap.Get()}; list->SetDescriptorHeaps(1, heaps);
        list->SetComputeRootSignature(root.Get()); list->SetPipelineState(pso);
        list->SetComputeRootUnorderedAccessView(1, out->GetGPUVirtualAddress());
    }
    void copy_out() {
        auto b = transition(out.Get(), D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COPY_SOURCE); list->ResourceBarrier(1, &b);
        list->CopyBufferRegion(readback.Get(), 0, out.Get(), 0, kOut);
        b = transition(out.Get(), D3D12_RESOURCE_STATE_COPY_SOURCE, D3D12_RESOURCE_STATE_UNORDERED_ACCESS); list->ResourceBarrier(1, &b);
    }

    // The bytes a shader wrote for dwords [first, first + count) in `round`.
    std::vector<uint32_t> shader_writes(uint32_t round, uint32_t first, uint32_t count) {
        require(count * 4ull <= kOut, "write too large");
        begin_list(); bind(writer.Get());
        const uint32_t c[5] = {round, first, count, 0, 0}; list->SetComputeRoot32BitConstants(0, 5, c, 0);
        list->Dispatch((count + 63) / 64, 1, 1); copy_out(); execute();
        auto v = read_out(count);
        for (uint32_t i = 0; i < count; ++i) require(v[i] == mix(round, first + i), "the writer shader's output");
        return v;
    }

    // A GPU write landing in title memory, as watch::landing and its drop do
    // it: begun for the range and its alias, written, then ended.
    struct Landing {
        std::vector<uint64_t> tickets;
    };
    Landing begin(uint64_t offset, uint64_t bytes, bool alias_too) {
        Landing l;
        l.tickets.push_back(wombatvi_texreg_gpu_begin_v1(registry, reinterpret_cast<uint64_t>(one + offset), bytes));
        if (alias_too) l.tickets.push_back(wombatvi_texreg_gpu_begin_v1(registry, reinterpret_cast<uint64_t>(two + offset), bytes));
        for (auto t : l.tickets) {
            require(t != 0, "gpu_begin");
            require(tickets.empty() || t > tickets.back(), "landing epochs are not increasing");
            tickets.push_back(t);
        }
        require(wombatvi_texreg_gpu_inflight_v1(registry, reinterpret_cast<uint64_t>(one + offset), bytes) == l.tickets.front(),
                "a begun landing is not in flight");
        return l;
    }
    void end(Landing& l) {
        for (auto t : l.tickets) require(wombatvi_texreg_gpu_end_v1(registry, t) == 0, "gpu_end");
        require(wombatvi_texreg_gpu_end_v1(registry, l.tickets.front()) == -1, "a ticket ended twice");
        l.tickets.clear();
    }
    // Partial write: the even dwords of [offset, offset + bytes) from the
    // shader; the odd ones untouched, or written by a CPU thread through the
    // other view at the same time. `upto` dwords only (the rest later).
    void write(uint32_t round, uint64_t offset, uint64_t bytes, bool cpu_odd, uint32_t from = 0, uint32_t upto = UINT32_MAX) {
        const uint32_t first = static_cast<uint32_t>(offset / 4), count = static_cast<uint32_t>(bytes / 4);
        const auto gpu = shader_writes(round, first, count);
        upto = std::min(upto, count);
        std::atomic<bool> go{false};
        std::thread cpu;
        if (cpu_odd)
            cpu = std::thread([&] {
                while (!go.load(std::memory_order_acquire)) std::this_thread::yield();
                for (uint32_t i = from; i < upto; ++i)
                    if ((first + i) & 1)
                        std::atomic_ref<uint32_t>(*reinterpret_cast<uint32_t*>(two + 4ull * (first + i)))
                            .store(cpu_value(round, first + i), std::memory_order_release);
            });
        go.store(true, std::memory_order_release);
        for (uint32_t i = from; i < upto; ++i)
            if (!((first + i) & 1))
                std::atomic_ref<uint32_t>(*reinterpret_cast<uint32_t*>(one + 4ull * (first + i))).store(gpu[i], std::memory_order_release);
        if (cpu.joinable()) cpu.join();
        for (uint32_t i = from; i < upto; ++i) {
            const uint32_t at = first + i;
            if (!(at & 1)) model[at] = gpu[i];
            else if (cpu_odd) model[at] = cpu_value(round, at);
        }
        for (uint32_t i = from; i < upto; ++i) require(load(4ull * (first + i)) == model[first + i], "title memory after the landing");
    }
    void land(uint32_t round, uint64_t offset, uint64_t bytes, bool cpu_odd, bool alias_too = false) {
        auto l = begin(offset, bytes, alias_too);
        write(round, offset, bytes, cpu_odd);
        end(l);
    }

    // One frame of the texture pass, then every texture sampled by index.
    std::vector<wtr_span> pass(bool journal) {
        std::vector<wtr_span> spans;
        if (journal) {
            wtr_span chunk[64]; uint64_t left = 0;
            do {
                const int32_t n = wombatvi_texreg_gpu_take_v1(registry, chunk, 64, &left);
                require(n >= 0, "gpu_take");
                spans.insert(spans.end(), chunk, chunk + n);
            } while (left);
            for (auto& t : textures) {
                const uint64_t s = address(t), e = s + t.bytes();
                for (auto& sp : spans)
                    if (sp.start < e && s < sp.end) {
                        if (!t.due) ++t.journal_refreshes;
                        t.due = true;
                        break;
                    }
            }
        }
        for (auto& t : textures) // fingerprint rechecks, only for a while after an upload
            if (!t.due && t.uploads && frame - t.upload_frame <= kRecheck &&
                fnv(reinterpret_cast<const uint8_t*>(address(t)), t.bytes()) != t.fingerprint) {
                t.due = true; ++t.fingerprint_refreshes;
            }
        begin_list();
        uint64_t used = 0;
        for (auto& t : textures) {
            if (!t.due) continue;
            if (wombatvi_texreg_gpu_inflight_v1(registry, address(t), t.bytes())) { ++t.deferred; continue; } // stays due
            upload(t, used);
            t.due = false; ++t.uploads; t.upload_frame = frame;
        }
        // Sample every mip of every texture.
        bind(sampler.Get());
        uint32_t base = 0;
        for (auto& t : textures)
            for (uint32_t m = 0; m < t.mips; ++m) {
                const uint32_t w = t.width >> m, h = t.height >> m;
                const uint32_t c[5] = {t.slot, w, h, m, base}; list->SetComputeRoot32BitConstants(0, 5, c, 0);
                list->Dispatch((w + 7) / 8, (h + 7) / 8, 1);
                base += w * h;
            }
        copy_out(); execute();
        const auto all = read_out(base);
        base = 0;
        for (auto& t : textures) {
            t.sampled.assign(all.begin() + base, all.begin() + base + t.bytes() / 4);
            base += static_cast<uint32_t>(t.bytes() / 4);
            require(t.sampled == t.uploaded, std::string("texture ") + t.name + " sampled something it was not given");
        }
        ++frame;
        return spans;
    }
    void upload(Texture& t, uint64_t& used) {
        D3D12_PLACED_SUBRESOURCE_FOOTPRINT layouts[2]; UINT rows[2]; UINT64 row_bytes[2]; UINT64 total = 0;
        const auto rd = desc(t);
        device->GetCopyableFootprints(&rd, 0, t.mips, 0, layouts, rows, row_bytes, &total);
        used = (used + D3D12_TEXTURE_DATA_PLACEMENT_ALIGNMENT - 1) & ~uint64_t(D3D12_TEXTURE_DATA_PLACEMENT_ALIGNMENT - 1);
        require(used + total <= kStaging, "staging full");
        const auto* src = reinterpret_cast<const uint8_t*>(address(t));
        for (uint32_t m = 0; m < t.mips; ++m) {
            const uint64_t pitch = uint64_t(t.width >> m) * 4;
            require(row_bytes[m] == pitch && rows[m] == (t.height >> m), "footprint");
            for (UINT y = 0; y < rows[m]; ++y)
                std::memcpy(staging_ptr + used + layouts[m].Offset + y * layouts[m].Footprint.RowPitch, src + t.mip_offset(m) + y * pitch, pitch);
        }
        // What was uploaded, dword by dword (from the staging copy itself).
        t.uploaded.clear();
        for (uint32_t m = 0; m < t.mips; ++m)
            for (UINT y = 0; y < rows[m]; ++y) {
                const auto* row = reinterpret_cast<const uint32_t*>(staging_ptr + used + layouts[m].Offset + y * layouts[m].Footprint.RowPitch);
                t.uploaded.insert(t.uploaded.end(), row, row + (t.width >> m));
            }
        t.fingerprint = fnv(src, t.bytes());
        if (t.uploads) { auto b = transition(t.resource.Get(), D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE, D3D12_RESOURCE_STATE_COPY_DEST); list->ResourceBarrier(1, &b); }
        for (uint32_t m = 0; m < t.mips; ++m) {
            D3D12_TEXTURE_COPY_LOCATION dst{}; dst.pResource = t.resource.Get(); dst.Type = D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX; dst.SubresourceIndex = m;
            D3D12_TEXTURE_COPY_LOCATION from{}; from.pResource = staging.Get(); from.Type = D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT;
            from.PlacedFootprint = layouts[m]; from.PlacedFootprint.Offset += used;
            list->CopyTextureRegion(&dst, 0, 0, 0, &from, nullptr);
        }
        auto b = transition(t.resource.Get(), D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE); list->ResourceBarrier(1, &b);
        used += total;
    }

    Texture& tex(const char* name) {
        for (auto& t : textures) if (!std::strcmp(t.name, name)) return t;
        throw std::runtime_error("no texture");
    }
    bool current(const Texture& t) const { // sampled == title memory now
        for (size_t i = 0; i < t.sampled.size(); ++i)
            if (t.sampled[i] != model[t.offset / 4 + i]) return false;
        return true;
    }
    void expect_current(const char* name, const char* what) {
        require(current(tex(name)), std::string(what) + ": texture " + name + " does not sample title memory");
    }
    void expect_stale(const char* name, const char* what) {
        require(!current(tex(name)), std::string(what) + ": control texture " + name + " was expected stale");
    }
    std::vector<uint64_t> counts() const {
        std::vector<uint64_t> v; for (auto& t : textures) v.push_back(t.uploads); return v;
    }
    // Uploads since `before`: exactly the textures named got one more.
    void expect_uploads(const std::vector<uint64_t>& before, const std::string& names, const char* what) {
        for (size_t i = 0; i < textures.size(); ++i) {
            const uint64_t want = before[i] + (names.find(textures[i].name) != std::string::npos ? 1 : 0);
            if (textures[i].uploads != want) {
                std::fprintf(stderr, "%s: texture %s uploads %llu, expected %llu\n", what, textures[i].name,
                             static_cast<unsigned long long>(textures[i].uploads), static_cast<unsigned long long>(want));
                throw std::runtime_error(what);
            }
        }
    }
    // Frames until no texture is within its fingerprint rechecks; nothing may change meanwhile.
    void expire() {
        const auto before = counts();
        for (int i = 0; i <= static_cast<int>(kRecheck) + 1; ++i) {
            require(pass(true).empty(), "nothing landed, nothing to take");
        }
        for (auto& t : textures) require(frame - t.upload_frame > kRecheck, "rechecks still running");
        expect_uploads(before, "", "idle frames");
        for (auto& t : textures) expect_current(t.name, "idle frames");
    }
};

void run(const char* write_dxil, const char* sample_dxil) {
    Fixture f;
    f.title_memory();
    f.create_device();
    f.pipelines(write_dxil, sample_dxil);
    f.make_textures();

    // Frame 0: every texture is uploaded once.
    f.pass(true);
    for (auto& t : f.textures) { require(t.uploads == 1, "first upload"); f.expect_current(t.name, "first frame"); }
    f.expire();

    // 1. The defect, as a control: the rechecks are over, a GPU write lands in
    //    A and nothing takes the journal: A keeps sampling its old bytes.
    auto before = f.counts();
    f.land(1, 0x100, 0x200, false);
    f.pass(false);
    f.expect_uploads(before, "", "control without the journal");
    f.expect_stale("A", "control without the journal");
    //    The fix: the same landing, taken a frame later (nothing was lost).
    auto spans = f.pass(true);
    require(spans.size() == 1 && spans[0].start == reinterpret_cast<uint64_t>(f.one + 0x100) &&
            spans[0].end == spans[0].start + 0x200 && spans[0].epoch == f.tickets.back(), "taken span");
    f.expect_uploads(before, "A", "journal");
    f.expect_current("A", "journal");
    std::puts("SHADOW.ALIAS GPU expired-recheck control stale, journal refresh exact PASS");

    // 2. Repeated GPU writes long after the rechecks, partial, into the
    //    overlap of A and B, with and without concurrent CPU writes.
    for (uint32_t round = 2; round < 10; ++round) {
        f.expire();
        before = f.counts();
        f.land(round, 0x2000 + 0x100 * round, 0x180, round & 1);
        f.pass(true);
        f.expect_uploads(before, "AB", "repeated write");
        f.expect_current("A", "repeated write"); f.expect_current("B", "repeated write");
    }
    std::puts("SHADOW.ALIAS GPU repeated writes rounds=8 overlapping views A/B exact PASS");

    // 3. Boundaries: a range ending where A and B end, one starting there.
    f.expire(); before = f.counts();
    f.land(10, 0x4000, 0x100, true);
    f.pass(true);
    f.expect_uploads(before, "", "write beside A");
    f.expire(); before = f.counts();
    f.land(11, 0x3FF8, 0x8, true);
    f.pass(true);
    f.expect_uploads(before, "AB", "write at the end of A");
    f.expect_current("A", "end of A"); f.expect_current("B", "end of B");
    std::puts("SHADOW.ALIAS GPU half-open range boundaries PASS");

    // 4. Submission order: two landings on the same bytes, one frame: one
    //    joined range with the newer epoch, the newer bytes sampled.
    f.expire(); before = f.counts();
    f.land(20, 0x2400, 0x200, true);
    const auto first = f.tickets.back();
    f.land(21, 0x2400, 0x200, false);
    require(f.tickets.back() > first, "submission order");
    spans = f.pass(true);
    require(spans.size() == 1 && spans[0].epoch == f.tickets.back(), "joined span keeps the newest epoch");
    f.expect_uploads(before, "AB", "ordered writes");
    f.expect_current("A", "ordered writes"); f.expect_current("B", "ordered writes");
    std::puts("SHADOW.ALIAS GPU submission order (newest epoch, newest bytes) PASS");

    // 5. Aliases: C and E are the same bytes through two views. With the alias
    //    range begun too, both refresh; without it (control) E stays stale
    //    until the alias range is made visible, as landed_beside does.
    f.expire(); before = f.counts();
    f.land(30, 0x8200, 0x400, true, true);
    f.pass(true);
    f.expect_uploads(before, "CE", "alias");
    f.expect_current("C", "alias"); f.expect_current("E", "alias");
    f.expire(); before = f.counts();
    f.land(31, 0x8200, 0x400, false, false);
    f.pass(true);
    f.expect_uploads(before, "C", "control without the alias range");
    f.expect_stale("E", "control without the alias range");
    require(wombatvi_texreg_gpu_visible_v1(f.registry, reinterpret_cast<uint64_t>(f.two + 0x8200), 0x400) > f.tickets.back(), "visible epoch");
    f.pass(true);
    f.expect_uploads(before, "CE", "alias made visible");
    f.expect_current("E", "alias made visible");
    std::puts("SHADOW.ALIAS GPU aliased views C/E PASS");

    // 6. Mips: a write into F's second mip alone refreshes F (both mips exact).
    f.expire(); before = f.counts();
    f.land(40, 0xB040, 0x100, true);
    f.pass(true);
    f.expect_uploads(before, "F", "mip 1 write");
    f.expect_current("F", "mip 1 write");
    std::puts("SHADOW.ALIAS GPU mip 1 partial write PASS");

    // 7. In flight: A is due (a finished landing) while another landing into
    //    A is half written. A is not uploaded (no half-written bytes), keeps
    //    sampling its last upload, and refreshes once the landing ends.
    f.expire(); before = f.counts();
    const auto sampled_before = f.tex("A").sampled;
    f.land(49, 0x0, 0x100, false);
    auto open = f.begin(0x1000, 0x200, false);
    f.write(50, 0x1000, 0x200, true, 0, 0x40);
    f.pass(true);
    f.expect_uploads(before, "", "landing in flight");
    require(f.tex("A").due && f.tex("A").deferred == 1, "A deferred and still due");
    require(f.tex("A").sampled == sampled_before, "A changed while a landing was in flight");
    f.pass(true); // still in flight: still deferred
    require(f.tex("A").deferred == 2, "A deferred again");
    f.write(50, 0x1000, 0x200, true, 0x40, 0x80);
    f.end(open);
    f.pass(true);
    f.expect_uploads(before, "A", "landing ended");
    f.expect_current("A", "landing ended"); f.expect_current("B", "landing ended");
    std::puts("SHADOW.ALIAS GPU in-flight landing deferred, then exact PASS");

    // The rest: D was never written and was uploaded once; no texture was
    // refreshed by a fingerprint recheck after its first upload; the journal
    // holds nothing.
    f.expire();
    require(f.tex("D").uploads == 1, "control texture D uploaded again");
    for (auto& t : f.textures) require(t.fingerprint_refreshes == 0, std::string("texture ") + t.name + " refreshed by a recheck");
    uint64_t s[8]{}; wombatvi_texreg_gpu_stats_v1(f.registry, s);
    require(s[6] == 0 && s[7] == 0 && s[0] == s[1] && s[0] == f.tickets.size(), "journal stats");
    std::printf("SHADOW.ALIAS GPU PASS frames=%llu landings=%llu taken=%llu uploads A=%llu B=%llu C=%llu E=%llu F=%llu D=%llu\n",
                static_cast<unsigned long long>(f.frame), static_cast<unsigned long long>(s[0]), static_cast<unsigned long long>(s[3]),
                static_cast<unsigned long long>(f.tex("A").uploads), static_cast<unsigned long long>(f.tex("B").uploads),
                static_cast<unsigned long long>(f.tex("C").uploads), static_cast<unsigned long long>(f.tex("E").uploads),
                static_cast<unsigned long long>(f.tex("F").uploads), static_cast<unsigned long long>(f.tex("D").uploads));
}
} // namespace
int main(int argc, char** argv) {
    try {
        require(argc == 3, "expected: <write DXIL> <sample DXIL>");
        run(argv[1], argv[2]);
        return 0;
    } catch (const std::exception& e) {
        std::fprintf(stderr, "SHADOW.ALIAS GPU FAIL: %s\n", e.what());
        return 1;
    }
}
