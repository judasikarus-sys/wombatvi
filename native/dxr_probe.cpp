// SPDX-License-Identifier: GPL-3.0-or-later
#include <d3d12.h>
#include <dxgi1_2.h>
#include <wrl/client.h>

#include <cstdlib>
#include <cstdio>
#include <string_view>

using Microsoft::WRL::ComPtr;

bool validate_dxr_scene(ID3D12Device* device);

int main()
{
    constexpr int skipped = 77;
    const char* requested = std::getenv("WOMBATVI_DXR");
    if (!requested || std::string_view(requested) != "TILL") {
        std::puts("DXR probe disabled. Set WOMBATVI_DXR=TILL to opt in.");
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
        D3D12_FEATURE_DATA_D3D12_OPTIONS5 options{};
        if (SUCCEEDED(device->CheckFeatureSupport(D3D12_FEATURE_D3D12_OPTIONS5,
                                                 &options, sizeof(options)))
            && options.RaytracingTier >= D3D12_RAYTRACING_TIER_1_0) {
            std::printf("%ls supports DXR tier %u.\n", desc.Description,
                         static_cast<unsigned>(options.RaytracingTier));
            return validate_dxr_scene(device.Get()) ? EXIT_SUCCESS : EXIT_FAILURE;
        }
    }

    std::puts("No NVIDIA adapter reports DXR support.");
    return skipped;
}

