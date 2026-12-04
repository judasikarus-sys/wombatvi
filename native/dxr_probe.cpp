// SPDX-License-Identifier: GPL-3.0-or-later
#include <d3d12.h>
#include <dxgi1_2.h>
#include <wrl/client.h>
#include "dxr_scene.h"
#include <chrono>
#include <memory>

#include <cstdlib>
#include <cstdio>
#include <cstring>
#include <string_view>

using Microsoft::WRL::ComPtr;

namespace {
// Same values as victory_formats::switch: 1/on/true/yes, legacy TILL.
bool switch_on(const char* value) {
    if (!value) return false;
    std::string_view v(value);
    while (!v.empty() && v.front() == ' ') v.remove_prefix(1);
    while (!v.empty() && v.back() == ' ') v.remove_suffix(1);
    for (std::string_view on : {"1", "on", "true", "yes", "till"}) {
        if (v.size() == on.size() && _strnicmp(v.data(), on.data(), on.size()) == 0) return true;
    }
    return false;
}

// Standalone harness only: renderer test uses its own existing queue/fence.
bool validate_dxr_scene(ID3D12Device* device) {
    ComPtr<ID3D12CommandQueue> queue;
    ComPtr<ID3D12CommandAllocator> allocator;
    ComPtr<ID3D12GraphicsCommandList> list;
    ComPtr<ID3D12Fence> fence;
    const D3D12_COMMAND_QUEUE_DESC queue_desc{};
    if (FAILED(device->CreateCommandQueue(&queue_desc, IID_PPV_ARGS(queue.GetAddressOf())))
        || FAILED(device->CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT,
            IID_PPV_ARGS(allocator.GetAddressOf())))
        || FAILED(device->CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT,
            allocator.Get(), nullptr, IID_PPV_ARGS(list.GetAddressOf())))
        || FAILED(device->CreateFence(0, D3D12_FENCE_FLAG_NONE, IID_PPV_ARGS(fence.GetAddressOf())))) {
        std::fputs("DXR standalone setup failed.\n", stderr);
        return false;
    }
    UINT64 frequency = 0;
    if (FAILED(queue->GetTimestampFrequency(&frequency)) || !frequency) return false;
    using Clock = std::chrono::steady_clock;
    const auto us = [](auto d) { return std::chrono::duration<double, std::micro>(d).count(); };
    const auto record_start = Clock::now();
    void* raw = nullptr;
    const HRESULT recorded = wombatvi_dxr_scene_record_v1(device, list.Get(), &raw);
    std::unique_ptr<void, decltype(&wombatvi_dxr_scene_destroy_v1)> scene(raw, wombatvi_dxr_scene_destroy_v1);
    if (FAILED(recorded) || !scene || FAILED(list->Close())) {
        std::fprintf(stderr, "DXR scene record/close failed (record HRESULT 0x%08lx).\n",
            static_cast<unsigned long>(recorded));
        return false;
    }
    const auto record_end = Clock::now();
    HANDLE event = CreateEventW(nullptr, FALSE, FALSE, nullptr);
    if (!event) return false;
    ID3D12CommandList* commands[] = {list.Get()};
    const auto submit_start = Clock::now();
    queue->ExecuteCommandLists(1, commands);
    const HRESULT signal = queue->Signal(fence.Get(), 1);
    const auto submit_end = Clock::now();
    // Never release resources whose GPU completion is unknown.
    if (FAILED(signal) || FAILED(fence->SetEventOnCompletion(1, event))
        || WaitForSingleObject(event, 30000) != WAIT_OBJECT_0
        || fence->GetCompletedValue() != 1 || FAILED(device->GetDeviceRemovedReason())) {
        std::fputs("DXR standalone submission failed or timed out.\n", stderr);
        std::fflush(stderr);
        std::_Exit(EXIT_FAILURE);
    }
    const auto wait_end = Clock::now();
    CloseHandle(event);
    wombatvi_dxr_scene_result_v1 values{};
    if (FAILED(wombatvi_dxr_scene_readback_v1(scene.get(), &values))) return false;
    const double scale = 1e6 / static_cast<double>(frequency);
    std::printf("DXR readback hit/miss, then miss/hit. GPU us: build %.3f, trace %.3f, update and trace %.3f.\n",
        (values.ticks[1]-values.ticks[0])*scale, (values.ticks[2]-values.ticks[1])*scale,
        (values.ticks[3]-values.ticks[2])*scale);
    std::printf("RTX.2 AS logical bytes: BLAS %llu, TLAS %llu, scratch %llu, update scratch %llu.\n",
        static_cast<unsigned long long>(values.blas_bytes), static_cast<unsigned long long>(values.tlas_bytes),
        static_cast<unsigned long long>(values.scratch_bytes), static_cast<unsigned long long>(values.update_scratch_bytes));
    std::printf("RTX.2 CPU us: prepare+record+close %.3f, submit+signal %.3f, fence wait %.3f.\n",
        us(record_end-record_start), us(submit_end-submit_start), us(wait_end-submit_end));
    std::puts("RTX.1 backend validation PASS");
    std::puts("RTX.2 standalone validation PASS");
    return true;
}
} // namespace

int main()
{
    constexpr int skipped = 77;
    if (!switch_on(std::getenv("WOMBATVI_DXR"))) {
        std::puts("DXR probe disabled. Set WOMBATVI_DXR=1 to opt in.");
        return skipped;
    }

    ComPtr<IDXGIFactory1> factory;
    if (FAILED(CreateDXGIFactory1(IID_PPV_ARGS(factory.GetAddressOf())))) {
        std::fputs("DXGI factory creation failed.\n", stderr);
        return EXIT_FAILURE;
    }

    for (UINT i = 0;; ++i) {
        ComPtr<IDXGIAdapter1> adapter;
        const HRESULT next = factory->EnumAdapters1(i, adapter.GetAddressOf());
        if (next == DXGI_ERROR_NOT_FOUND) {
            break;
        }
        if (FAILED(next)) {
            std::fputs("DXGI adapter enumeration failed.\n", stderr);
            return EXIT_FAILURE;
        }
        DXGI_ADAPTER_DESC1 desc{};
        if (FAILED(adapter->GetDesc1(&desc)) || desc.VendorId != 0x10de
            || (desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE)) {
            continue;
        }
        ComPtr<ID3D12Device> device;
        if (FAILED(D3D12CreateDevice(adapter.Get(), D3D_FEATURE_LEVEL_11_0,
                                    IID_PPV_ARGS(device.GetAddressOf())))) {
            continue;
        }
        UINT tier = 0;
        if (SUCCEEDED(wombatvi_dxr_scene_tier_v1(device.Get(), &tier))
            && tier >= D3D12_RAYTRACING_TIER_1_0) {
            std::printf("%ls supports DXR tier %u.\n", desc.Description, tier);
            std::printf("RTX.2 standalone adapter LUID %08lx:%08lx.\n",
                static_cast<unsigned long>(desc.AdapterLuid.HighPart),
                static_cast<unsigned long>(desc.AdapterLuid.LowPart));
            return validate_dxr_scene(device.Get()) ? EXIT_SUCCESS : EXIT_FAILURE;
        }
    }

    std::puts("No NVIDIA adapter reports DXR support.");
    return skipped;
}

