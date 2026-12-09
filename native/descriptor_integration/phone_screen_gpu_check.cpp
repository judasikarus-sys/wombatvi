// SPDX-License-Identifier: AGPL-3.0-or-later
// PHONE.SCREEN.NATIVE D3D12 fixture (synthetic; not the WOMBATVI renderer).
//
// What a screen that shows another render target needs: a producer draws
// into a colour target; a consumer reads it only through a heap index the
// shader computes (no binding names the target). This checks, on the GPU and
// texel for texel, that the consumer reads exactly what the producer wrote:
//   direct SRV of the target, consumer in a later command list that never
//     names the target (the target was left shader-readable when the
//     producer's list closed: HostList::targets_to_read);
//   direct SRV, consumer in the same list after the target was unbound
//     (HostList::target_left);
//   heap indices past the 606,783-slot mirror extent, up to the last slot
//     of a 1,000,000-slot heap;
//   the target copied into a placed texture that the consumer reads (the
//     RT.A3 alias path);
//   the same slot after the producer wrote the target again (refresh).
// Every result is compared with the producer's pattern (computed on the CPU)
// and with a copy of the target itself.
#include <windows.h>
#include <d3d12.h>
#include <dxgi1_4.h>
#include <wrl/client.h>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fstream>
#include <stdexcept>
#include <string>
#include <vector>
#if WOMBATVI_AGILITY_VERSION > 0
extern "C" {
__declspec(dllexport) extern const UINT D3D12SDKVersion = WOMBATVI_AGILITY_VERSION;
__declspec(dllexport) const char* D3D12SDKPath = ".\\D3D12\\";
}
#endif
using Microsoft::WRL::ComPtr;
namespace {
struct Skip : std::runtime_error { using std::runtime_error::runtime_error; };
void check(HRESULT hr, const char* where) {
    if (FAILED(hr)) {
        std::fprintf(stderr, "%s HRESULT=0x%08lx\n", where, static_cast<unsigned long>(hr));
        throw std::runtime_error(where);
    }
}
void require(bool b, const std::string& where) {
    if (!b) throw std::runtime_error(where);
}
std::vector<char> read_file(const char* path) {
    std::ifstream f(path, std::ios::binary | std::ios::ate);
    require(f.good(), std::string("DXIL missing: ") + path);
    const auto size = f.tellg();
    require(size > 0 && size < 1024 * 1024, "DXIL size");
    std::vector<char> bytes(static_cast<size_t>(size));
    f.seekg(0);
    f.read(bytes.data(), static_cast<std::streamsize>(bytes.size()));
    require(f.good(), "DXIL read");
    return bytes;
}
D3D12_RESOURCE_BARRIER transition(ID3D12Resource* r, D3D12_RESOURCE_STATES from, D3D12_RESOURCE_STATES to) {
    D3D12_RESOURCE_BARRIER b{};
    b.Type = D3D12_RESOURCE_BARRIER_TYPE_TRANSITION;
    b.Transition.pResource = r;
    b.Transition.Subresource = D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES;
    b.Transition.StateBefore = from;
    b.Transition.StateAfter = to;
    return b;
}
// The pixel shader's pattern (phone_screen.hlsl), as RGBA8 bytes.
uint32_t mix(uint32_t v) {
    v ^= v >> 15; v *= 0x2C1B3C6Du; v ^= v >> 12; v *= 0x297A2D39u; v ^= v >> 15;
    return v;
}
uint32_t pattern(uint32_t x, uint32_t y, uint32_t width, uint32_t round) {
    const uint32_t v = mix(((y * width + x) * 0x9E3779B1u) ^ (round * 0x85EBCA77u));
    return (v & 0x00FFFFFFu) | (((v >> 24) | 1u) << 24);
}

constexpr uint32_t kWidth = 64, kHeight = 128;
constexpr uint64_t kBytes = uint64_t(kWidth) * kHeight * 4; // rows of 256 bytes: no padding
constexpr uint32_t kSlots = 1'000'000;                      // the host heap (NVIDIA's limit)
constexpr uint32_t kMirror = 606'783;                       // slots the title mirror covered
constexpr uint32_t kOutSlot = kSlots - 2;

constexpr D3D12_RESOURCE_STATES kRead =
    D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE | D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE;

struct Fixture {
    ComPtr<ID3D12Device> device;
    ComPtr<ID3D12CommandQueue> queue;
    ComPtr<ID3D12Fence> fence;
    uint64_t fence_value = 0;
    HANDLE event = nullptr;
    ComPtr<ID3D12CommandAllocator> allocator;
    ComPtr<ID3D12GraphicsCommandList> list;
    ComPtr<ID3D12DescriptorHeap> heap, rtvs;
    UINT step = 0;
    ComPtr<ID3D12RootSignature> root;
    ComPtr<ID3D12PipelineState> producer, consumer;
    ComPtr<ID3D12Resource> target, placed, out, target_back, out_back;
    ComPtr<ID3D12Heap> placed_heap;
    D3D12_RESOURCE_STATES target_state = D3D12_RESOURCE_STATE_RENDER_TARGET;

    ~Fixture() {
        if (fence && event && fence_value && fence->GetCompletedValue() < fence_value &&
            SUCCEEDED(fence->SetEventOnCompletion(fence_value, event)))
            WaitForSingleObject(event, 30000);
        if (event) CloseHandle(event);
    }

    void create_device() {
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
            best = a; most = d.DedicatedVideoMemory; chosen = d;
        }
        if (!best) throw Skip("no hardware adapter");
        check(D3D12CreateDevice(best.Get(), D3D_FEATURE_LEVEL_12_0, IID_PPV_ARGS(device.GetAddressOf())), "D3D12CreateDevice");
        D3D12_FEATURE_DATA_SHADER_MODEL sm{static_cast<D3D_SHADER_MODEL>(0x66)};
        check(device->CheckFeatureSupport(D3D12_FEATURE_SHADER_MODEL, &sm, sizeof(sm)), "shader model");
        if (static_cast<unsigned>(sm.HighestShaderModel) < 0x66)
            throw Skip("SM6.6 unavailable (Windows 10 needs the Agility runtime: WOMBATVI_AGILITY_VERSION/DIR)");
        D3D12_FEATURE_DATA_D3D12_OPTIONS opts{};
        check(device->CheckFeatureSupport(D3D12_FEATURE_D3D12_OPTIONS, &opts, sizeof(opts)), "options");
        if (opts.ResourceBindingTier != D3D12_RESOURCE_BINDING_TIER_3) throw Skip("binding tier 3 required");
        std::printf("adapter vendor=%04x device=%04x shader_model=0x%x agility=%u\n", static_cast<unsigned>(chosen.VendorId),
                    static_cast<unsigned>(chosen.DeviceId), static_cast<unsigned>(sm.HighestShaderModel),
                    static_cast<unsigned>(WOMBATVI_AGILITY_VERSION));
        D3D12_COMMAND_QUEUE_DESC qd{};
        qd.Type = D3D12_COMMAND_LIST_TYPE_DIRECT;
        check(device->CreateCommandQueue(&qd, IID_PPV_ARGS(queue.GetAddressOf())), "queue");
        check(device->CreateFence(0, D3D12_FENCE_FLAG_NONE, IID_PPV_ARGS(fence.GetAddressOf())), "fence");
        event = CreateEventW(nullptr, FALSE, FALSE, nullptr);
        require(event != nullptr, "event");
        check(device->CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT, IID_PPV_ARGS(allocator.GetAddressOf())), "allocator");
        check(device->CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, allocator.Get(), nullptr, IID_PPV_ARGS(list.GetAddressOf())), "list");
        check(list->Close(), "first close");
    }

    void create_pipelines(const char* vs_path, const char* ps_path, const char* cs_path) {
        D3D12_ROOT_PARAMETER1 p{};
        p.ParameterType = D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS;
        p.Constants.Num32BitValues = 4;
        p.ShaderVisibility = D3D12_SHADER_VISIBILITY_ALL;
        D3D12_VERSIONED_ROOT_SIGNATURE_DESC rs{};
        rs.Version = D3D_ROOT_SIGNATURE_VERSION_1_1;
        rs.Desc_1_1.NumParameters = 1;
        rs.Desc_1_1.pParameters = &p;
        rs.Desc_1_1.Flags = D3D12_ROOT_SIGNATURE_FLAG_CBV_SRV_UAV_HEAP_DIRECTLY_INDEXED;
        ComPtr<ID3DBlob> blob, error;
        check(D3D12SerializeVersionedRootSignature(&rs, blob.GetAddressOf(), error.GetAddressOf()), "root signature");
        check(device->CreateRootSignature(0, blob->GetBufferPointer(), blob->GetBufferSize(), IID_PPV_ARGS(root.GetAddressOf())), "CreateRootSignature");
        const auto vs = read_file(vs_path), ps = read_file(ps_path), cs = read_file(cs_path);
        D3D12_GRAPHICS_PIPELINE_STATE_DESC g{};
        g.pRootSignature = root.Get();
        g.VS = {vs.data(), vs.size()};
        g.PS = {ps.data(), ps.size()};
        g.BlendState.RenderTarget[0].RenderTargetWriteMask = D3D12_COLOR_WRITE_ENABLE_ALL;
        g.SampleMask = UINT_MAX;
        g.RasterizerState.FillMode = D3D12_FILL_MODE_SOLID;
        g.RasterizerState.CullMode = D3D12_CULL_MODE_NONE;
        g.RasterizerState.DepthClipEnable = TRUE;
        g.PrimitiveTopologyType = D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE;
        g.NumRenderTargets = 1;
        g.RTVFormats[0] = DXGI_FORMAT_R8G8B8A8_UNORM;
        g.SampleDesc.Count = 1;
        check(device->CreateGraphicsPipelineState(&g, IID_PPV_ARGS(producer.GetAddressOf())), "producer pipeline");
        D3D12_COMPUTE_PIPELINE_STATE_DESC c{};
        c.pRootSignature = root.Get();
        c.CS = {cs.data(), cs.size()};
        check(device->CreateComputePipelineState(&c, IID_PPV_ARGS(consumer.GetAddressOf())), "consumer pipeline");
    }

    ComPtr<ID3D12Resource> buffer(UINT64 bytes, D3D12_HEAP_TYPE type, D3D12_RESOURCE_STATES state, D3D12_RESOURCE_FLAGS flags) {
        D3D12_HEAP_PROPERTIES hp{};
        hp.Type = type;
        D3D12_RESOURCE_DESC rd{};
        rd.Dimension = D3D12_RESOURCE_DIMENSION_BUFFER;
        rd.Width = bytes; rd.Height = 1; rd.DepthOrArraySize = 1; rd.MipLevels = 1; rd.SampleDesc.Count = 1;
        rd.Layout = D3D12_TEXTURE_LAYOUT_ROW_MAJOR; rd.Flags = flags;
        ComPtr<ID3D12Resource> r;
        check(device->CreateCommittedResource(&hp, D3D12_HEAP_FLAG_NONE, &rd, state, nullptr, IID_PPV_ARGS(r.GetAddressOf())), "buffer");
        return r;
    }

    void create_resources() {
        D3D12_DESCRIPTOR_HEAP_DESC hd{};
        hd.Type = D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV;
        hd.NumDescriptors = kSlots;
        hd.Flags = D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE;
        check(device->CreateDescriptorHeap(&hd, IID_PPV_ARGS(heap.GetAddressOf())), "1,000,000-slot shader-visible heap");
        step = device->GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV);
        D3D12_DESCRIPTOR_HEAP_DESC rh{};
        rh.Type = D3D12_DESCRIPTOR_HEAP_TYPE_RTV;
        rh.NumDescriptors = 1;
        check(device->CreateDescriptorHeap(&rh, IID_PPV_ARGS(rtvs.GetAddressOf())), "RTV heap");

        // The target: typeless, as a title's colour target viewed in more than one format.
        D3D12_RESOURCE_DESC td{};
        td.Dimension = D3D12_RESOURCE_DIMENSION_TEXTURE2D;
        td.Width = kWidth; td.Height = kHeight; td.DepthOrArraySize = 1; td.MipLevels = 1;
        td.Format = DXGI_FORMAT_R8G8B8A8_TYPELESS; td.SampleDesc.Count = 1;
        td.Flags = D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET;
        D3D12_HEAP_PROPERTIES def{};
        def.Type = D3D12_HEAP_TYPE_DEFAULT;
        check(device->CreateCommittedResource(&def, D3D12_HEAP_FLAG_NONE, &td, D3D12_RESOURCE_STATE_RENDER_TARGET, nullptr,
                                              IID_PPV_ARGS(target.GetAddressOf())), "target");
        D3D12_RENDER_TARGET_VIEW_DESC rv{};
        rv.Format = DXGI_FORMAT_R8G8B8A8_UNORM;
        rv.ViewDimension = D3D12_RTV_DIMENSION_TEXTURE2D;
        device->CreateRenderTargetView(target.Get(), &rv, rtvs->GetCPUDescriptorHandleForHeapStart());

        // A texture placed in a heap of its own, filled from the target by copy.
        D3D12_RESOURCE_DESC pd = td;
        pd.Flags = D3D12_RESOURCE_FLAG_NONE;
        const auto info = device->GetResourceAllocationInfo(0, 1, &pd);
        D3D12_HEAP_DESC phd{};
        phd.SizeInBytes = info.SizeInBytes;
        phd.Properties.Type = D3D12_HEAP_TYPE_DEFAULT;
        phd.Alignment = info.Alignment;
        phd.Flags = D3D12_HEAP_FLAG_ALLOW_ONLY_NON_RT_DS_TEXTURES;
        check(device->CreateHeap(&phd, IID_PPV_ARGS(placed_heap.GetAddressOf())), "placed heap");
        check(device->CreatePlacedResource(placed_heap.Get(), 0, &pd, D3D12_RESOURCE_STATE_COPY_DEST, nullptr,
                                           IID_PPV_ARGS(placed.GetAddressOf())), "placed texture");

        out = buffer(kBytes, D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS);
        target_back = buffer(kBytes, D3D12_HEAP_TYPE_READBACK, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_FLAG_NONE);
        out_back = buffer(kBytes, D3D12_HEAP_TYPE_READBACK, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_FLAG_NONE);
        D3D12_UNORDERED_ACCESS_VIEW_DESC uv{};
        uv.Format = DXGI_FORMAT_R32_TYPELESS;
        uv.ViewDimension = D3D12_UAV_DIMENSION_BUFFER;
        uv.Buffer.NumElements = static_cast<UINT>(kBytes / 4);
        uv.Buffer.Flags = D3D12_BUFFER_UAV_FLAG_RAW;
        device->CreateUnorderedAccessView(out.Get(), nullptr, &uv, slot(kOutSlot));
    }

    D3D12_CPU_DESCRIPTOR_HANDLE slot(uint32_t index) const {
        auto h = heap->GetCPUDescriptorHandleForHeapStart();
        h.ptr += SIZE_T(index) * step;
        return h;
    }
    void shader_view(ID3D12Resource* r, uint32_t index) {
        D3D12_SHADER_RESOURCE_VIEW_DESC sv{};
        sv.Format = DXGI_FORMAT_R8G8B8A8_UNORM;
        sv.ViewDimension = D3D12_SRV_DIMENSION_TEXTURE2D;
        sv.Shader4ComponentMapping = D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING;
        sv.Texture2D.MipLevels = 1;
        device->CreateShaderResourceView(r, &sv, slot(index));
    }

    void begin() {
        check(allocator->Reset(), "allocator reset");
        check(list->Reset(allocator.Get(), nullptr), "list reset");
        ID3D12DescriptorHeap* heaps[] = {heap.Get()};
        list->SetDescriptorHeaps(1, heaps);
    }
    void submit() {
        check(list->Close(), "close");
        ID3D12CommandList* lists[] = {list.Get()};
        queue->ExecuteCommandLists(1, lists);
        check(queue->Signal(fence.Get(), ++fence_value), "signal");
        check(fence->SetEventOnCompletion(fence_value, event), "wait");
        require(WaitForSingleObject(event, 30000) == WAIT_OBJECT_0, "GPU timeout");
        check(device->GetDeviceRemovedReason(), "device removed");
    }
    void move_target(D3D12_RESOURCE_STATES to) {
        if (target_state == to) return;
        const auto b = transition(target.Get(), target_state, to);
        list->ResourceBarrier(1, &b);
        target_state = to;
    }

    // The producer: the pattern of `round` into the target.
    void produce(uint32_t round) {
        move_target(D3D12_RESOURCE_STATE_RENDER_TARGET);
        const auto rtv = rtvs->GetCPUDescriptorHandleForHeapStart();
        list->OMSetRenderTargets(1, &rtv, FALSE, nullptr);
        D3D12_VIEWPORT vp{0, 0, float(kWidth), float(kHeight), 0, 1};
        D3D12_RECT sc{0, 0, LONG(kWidth), LONG(kHeight)};
        list->RSSetViewports(1, &vp);
        list->RSSetScissorRects(1, &sc);
        list->SetGraphicsRootSignature(root.Get());
        const uint32_t k[4] = {0, kOutSlot, kWidth, round};
        list->SetGraphicsRoot32BitConstants(0, 4, k, 0);
        list->SetPipelineState(producer.Get());
        list->IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
        list->DrawInstanced(3, 1, 0, 0);
    }
    // What the fix does when the target is unbound or its list closes.
    void target_to_read() { move_target(kRead); }
    // The consumer: reads heap slot `index` by index only (no binding names the texture).
    void consume(uint32_t index) {
        list->SetComputeRootSignature(root.Get());
        const uint32_t k[4] = {index, kOutSlot, kWidth, 0};
        list->SetComputeRoot32BitConstants(0, 4, k, 0);
        list->SetPipelineState(consumer.Get());
        list->Dispatch(kWidth / 8, kHeight / 8, 1);
        D3D12_RESOURCE_BARRIER b[2] = {transition(out.Get(), D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COPY_SOURCE), {}};
        list->ResourceBarrier(1, b);
        list->CopyBufferRegion(out_back.Get(), 0, out.Get(), 0, kBytes);
        b[0] = transition(out.Get(), D3D12_RESOURCE_STATE_COPY_SOURCE, D3D12_RESOURCE_STATE_UNORDERED_ACCESS);
        list->ResourceBarrier(1, b);
        // The target's own texels, for the comparison.
        move_target(D3D12_RESOURCE_STATE_COPY_SOURCE);
        D3D12_TEXTURE_COPY_LOCATION dst{}, src{};
        dst.pResource = target_back.Get();
        dst.Type = D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT;
        dst.PlacedFootprint.Footprint = {DXGI_FORMAT_R8G8B8A8_TYPELESS, kWidth, kHeight, 1, kWidth * 4};
        src.pResource = target.Get();
        src.Type = D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX;
        list->CopyTextureRegion(&dst, 0, 0, 0, &src, nullptr);
    }
    // The target copied into the placed texture, which is then shader-readable.
    void copy_to_placed() {
        move_target(D3D12_RESOURCE_STATE_COPY_SOURCE);
        list->CopyResource(placed.Get(), target.Get());
        const auto b = transition(placed.Get(), D3D12_RESOURCE_STATE_COPY_DEST, kRead);
        list->ResourceBarrier(1, &b);
    }
    void placed_back() {
        const auto b = transition(placed.Get(), kRead, D3D12_RESOURCE_STATE_COPY_DEST);
        list->ResourceBarrier(1, &b);
    }

    std::vector<uint32_t> read(ID3D12Resource* r) {
        std::vector<uint32_t> v(kBytes / 4);
        void* p = nullptr;
        const D3D12_RANGE range{0, SIZE_T(kBytes)};
        check(r->Map(0, &range, &p), "map");
        std::memcpy(v.data(), p, kBytes);
        const D3D12_RANGE none{0, 0};
        r->Unmap(0, &none);
        return v;
    }
    // Pixel-exact: the consumer's texels against the pattern and the target.
    std::vector<uint32_t> verify(const char* name, uint32_t round, bool against_target) {
        const auto got = read(out_back.Get());
        const auto shown = read(target_back.Get());
        uint64_t wrong = 0, target_wrong = 0;
        uint32_t first = UINT32_MAX;
        for (uint32_t y = 0; y < kHeight; ++y)
            for (uint32_t x = 0; x < kWidth; ++x) {
                const uint32_t i = y * kWidth + x, want = pattern(x, y, kWidth, round);
                if (got[i] != want) { ++wrong; if (first == UINT32_MAX) first = i; }
                if (against_target && shown[i] != got[i]) ++target_wrong;
            }
        std::printf("%-58s %s  texels=%u wrong=%llu vs-target-wrong=%llu", name, wrong || target_wrong ? "FAIL" : "ok  ",
                    kWidth * kHeight, static_cast<unsigned long long>(wrong), static_cast<unsigned long long>(target_wrong));
        if (first != UINT32_MAX)
            std::printf(" first=(%u,%u) got=%08x want=%08x", first % kWidth, first / kWidth, got[first],
                        pattern(first % kWidth, first / kWidth, kWidth, round));
        std::printf("\n");
        require(wrong == 0 && target_wrong == 0, name);
        return got;
    }
};
} // namespace

int main(int argc, char** argv) {
    if (argc != 4) {
        std::fprintf(stderr, "usage: %s producer_vs.dxil producer_ps.dxil consumer_cs.dxil\n", argv[0]);
        return 2;
    }
    try {
        Fixture f;
        f.create_device();
        f.create_pipelines(argv[1], argv[2], argv[3]);
        f.create_resources();
        // Slots a title's heap holds such views in: a low one, one just past
        // the mirror extent, and the last one before the output's.
        constexpr uint32_t kLow = 108'029, kPast = kMirror + 1, kLast = kSlots - 1, kPlaced = 900'001;
        static_assert(kPast > kMirror && kLast < kSlots && kLast != kOutSlot);
        for (const uint32_t s : {kLow, kPast, kLast}) f.shader_view(f.target.Get(), s);
        f.shader_view(f.placed.Get(), kPlaced);

        // 1. Producer's list closes with the target left readable; the
        //    consumer's list never names it.
        f.begin(); f.produce(1); f.target_to_read(); f.submit();
        f.begin(); f.consume(kLow); f.submit();
        f.verify("RT -> direct SRV -> bindless, next list (slot 108029)", 1, true);

        // 2. Past the mirror extent, and the last slot of the heap.
        f.begin(); f.produce(2); f.target_to_read(); f.submit();
        f.begin(); f.consume(kPast); f.submit();
        f.verify("high index past the mirror extent (slot 606784)", 2, true);
        f.begin(); f.consume(kLast); f.submit();
        f.verify("high index, last slot of 1,000,000 (slot 999999)", 2, true);

        // 3. Same list: unbound, then read by index.
        f.begin(); f.produce(3); f.target_to_read(); f.consume(kPast); f.submit();
        const auto three = f.verify("RT -> direct SRV, same list after unbinding", 3, true);

        // 4. GPU-written refresh: the producer writes again, the same slot shows it.
        f.begin(); f.produce(4); f.target_to_read(); f.submit();
        f.begin(); f.consume(kPast); f.submit();
        const auto four = f.verify("GPU-written refresh, same slot (slot 606784)", 4, true);
        require(three != four, "the refresh changed nothing");

        // 5. The target copied into a placed texture read by index.
        f.begin(); f.produce(5); f.copy_to_placed(); f.submit();
        f.begin(); f.consume(kPlaced); f.placed_back(); f.submit();
        f.verify("RT -> placed texture -> bindless (slot 900001)", 5, false);

        // 6. Transitions across several lists in a row: produce, leave, read
        //    twice in later lists, produce again in a later one.
        for (uint32_t round = 6; round < 9; ++round) {
            f.begin(); f.produce(round); f.target_to_read(); f.submit();
            f.begin(); f.consume(round & 1 ? kLow : kLast); f.submit();
            f.verify(round & 1 ? "transitions, frame loop (slot 108029)" : "transitions, frame loop (slot 999999)", round, true);
        }
        std::printf("phone_screen_gpu: all cases pixel-exact\n");
        return 0;
    } catch (const Skip& e) {
        std::printf("phone_screen_gpu: skipped: %s\n", e.what());
        return 77;
    } catch (const std::exception& e) {
        std::fprintf(stderr, "phone_screen_gpu: FAILED: %s\n", e.what());
        return 1;
    }
}
