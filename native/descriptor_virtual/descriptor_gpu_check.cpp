// SPDX-License-Identifier: AGPL-3.0-or-later
// Standalone SM6.6 typed-buffer fixture. Not the Victory renderer.
#include "descriptor_virtual.h"
#include <windows.h>
#include <d3d12.h>
#include <dxgi1_4.h>
#include <wrl/client.h>
#include <array>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <fstream>
#include <iterator>
#include <stdexcept>
#include <vector>
#if WOMBATVI_AGILITY_VERSION > 0
extern "C" {
__declspec(dllexport) extern const UINT D3D12SDKVersion = WOMBATVI_AGILITY_VERSION;
__declspec(dllexport) const char* D3D12SDKPath = ".\\D3D12\\";
}
#endif
using Microsoft::WRL::ComPtr;
namespace {
void check(HRESULT hr,const char* where) {
    if(FAILED(hr)) { std::fprintf(stderr,"%s HRESULT=0x%08lx\n",where,static_cast<unsigned long>(hr)); throw std::runtime_error(where); }
}
void require(bool b,const char* where) { if(!b) throw std::runtime_error(where); }
void ok(int32_t s) { if(s!=WDV_OK) { std::fprintf(stderr,"WDV status=%d\n",s); throw std::runtime_error("native mapping operation"); } }
ComPtr<ID3D12Resource> buffer(ID3D12Device* d,UINT64 bytes,D3D12_HEAP_TYPE heap,D3D12_RESOURCE_STATES state,D3D12_RESOURCE_FLAGS flags=D3D12_RESOURCE_FLAG_NONE) {
    D3D12_HEAP_PROPERTIES hp{}; hp.Type=heap; hp.CreationNodeMask=1; hp.VisibleNodeMask=1;
    D3D12_RESOURCE_DESC rd{}; rd.Dimension=D3D12_RESOURCE_DIMENSION_BUFFER; rd.Width=bytes;
    rd.Height=1; rd.DepthOrArraySize=1; rd.MipLevels=1; rd.SampleDesc.Count=1; rd.Layout=D3D12_TEXTURE_LAYOUT_ROW_MAJOR; rd.Flags=flags;
    ComPtr<ID3D12Resource> r;
    check(d->CreateCommittedResource(&hp,D3D12_HEAP_FLAG_NONE,&rd,state,nullptr,IID_PPV_ARGS(r.GetAddressOf())),"CreateCommittedResource"); return r;
}
void upload(ID3D12Resource* r,const void* data,size_t bytes) {
    void* p=nullptr; const D3D12_RANGE read{0,0}; check(r->Map(0,&read,&p),"Map upload");
    std::memcpy(p,data,bytes); const D3D12_RANGE written{0,bytes}; r->Unmap(0,&written);
}
constexpr uint32_t count=64;
constexpr wdv_config config{1245184,16,2,4,15,WD_PACKED};
using Results=std::array<uint32_t,count*2>;
struct Batch {
    ComPtr<ID3D12Resource> map,requests,output,readback;
    ComPtr<ID3D12CommandAllocator> allocator;
    ComPtr<ID3D12GraphicsCommandList> list;
    Results expected{};
    uint64_t snapshot=0;
};
struct Event { HANDLE handle=CreateEventW(nullptr,FALSE,FALSE,nullptr); ~Event(){if(handle) CloseHandle(handle);} };
// On an error, release the gate and drain before any batch resources unwind.
// If the device/queue cannot drain, terminate the isolated test process.
struct Gate {
    ID3D12Fence* gate; ID3D12Fence* fence; ID3D12CommandQueue* queue; HANDLE event;
    bool armed=false,done=false;
    ~Gate(){
        if(!armed || done) return;
        if(FAILED(gate->Signal(1)) || FAILED(queue->Signal(fence,3)) ||
           FAILED(fence->SetEventOnCompletion(3,event)) || WaitForSingleObject(event,30000)!=WAIT_OBJECT_0 || fence->GetCompletedValue()!=3) {
            std::fputs("Unable to drain fixture queue; terminating test process\n",stderr); std::fflush(stderr); std::quick_exit(1);
        }
    }
};
template<class H> D3D12_CPU_DESCRIPTOR_HANDLE cpu_start(H* heap) {
    if constexpr (requires { heap->GetCPUDescriptorHandleForHeapStart(); }) return heap->GetCPUDescriptorHandleForHeapStart();
    else { D3D12_CPU_DESCRIPTOR_HANDLE handle{}; heap->GetCPUDescriptorHandleForHeapStart(&handle); return handle; }
}
void make_view(ID3D12Device* d,ID3D12DescriptorHeap* heap,ID3D12Resource* data,uint32_t slot,uint32_t element) {
    D3D12_SHADER_RESOURCE_VIEW_DESC desc{}; desc.Format=DXGI_FORMAT_R32_UINT;
    desc.ViewDimension=D3D12_SRV_DIMENSION_BUFFER; desc.Shader4ComponentMapping=D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING;
    desc.Buffer.FirstElement=element; desc.Buffer.NumElements=1;
    auto handle=cpu_start(heap); handle.ptr+=static_cast<SIZE_T>(slot)*d->GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV);
    d->CreateShaderResourceView(data,&desc,handle);
}
void record(Batch& b,wdv_heap* mapping,ID3D12Device* d,ID3D12DescriptorHeap* heap,ID3D12RootSignature* root,ID3D12PipelineState* pso,
            const std::array<uint32_t,count>& requests,const std::array<uint32_t,16>& values,bool concurrent) {
    std::vector<uint32_t> table(config.guest_count);
    ok(concurrent ? wdv_begin_v2(mapping,table.data(),config.guest_count,&b.snapshot)
                  : wdv_begin_v1(mapping,table.data(),config.guest_count,&b.snapshot));
    // Deliberate invalid entries in the fixture copy only.
    table[7]=6; table[8]=16; table[9]=UINT32_MAX;
    for(size_t i=0;i<requests.size();++i) {
        const auto p=wdv_translate_v1(&config,table.data(),requests[i]);
        b.expected[2*i]=p; b.expected[2*i+1]=p==config.null_slot?0:values[p];
    }
    b.map=buffer(d,table.size()*4,D3D12_HEAP_TYPE_UPLOAD,D3D12_RESOURCE_STATE_GENERIC_READ); upload(b.map.Get(),table.data(),table.size()*4);
    b.requests=buffer(d,sizeof(requests),D3D12_HEAP_TYPE_UPLOAD,D3D12_RESOURCE_STATE_GENERIC_READ); upload(b.requests.Get(),requests.data(),sizeof(requests));
    b.output=buffer(d,sizeof(Results),D3D12_HEAP_TYPE_DEFAULT,D3D12_RESOURCE_STATE_UNORDERED_ACCESS,D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS);
    b.readback=buffer(d,sizeof(Results),D3D12_HEAP_TYPE_READBACK,D3D12_RESOURCE_STATE_COPY_DEST);
    check(d->CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT,IID_PPV_ARGS(b.allocator.GetAddressOf())),"allocator");
    check(d->CreateCommandList(0,D3D12_COMMAND_LIST_TYPE_DIRECT,b.allocator.Get(),pso,IID_PPV_ARGS(b.list.GetAddressOf())),"list");
    ID3D12DescriptorHeap* heaps[]={heap}; b.list->SetDescriptorHeaps(1,heaps);
    b.list->SetComputeRootSignature(root);
    b.list->SetComputeRootShaderResourceView(0,b.map->GetGPUVirtualAddress());
    b.list->SetComputeRootShaderResourceView(1,b.requests->GetGPUVirtualAddress());
    b.list->SetComputeRootUnorderedAccessView(2,b.output->GetGPUVirtualAddress());
    const uint32_t constants[]={config.guest_count,config.pool_first,config.pool_count,config.null_slot,count};
    b.list->SetComputeRoot32BitConstants(3,5,constants,0); b.list->Dispatch(count/32,1,1);
    D3D12_RESOURCE_BARRIER barrier{}; barrier.Type=D3D12_RESOURCE_BARRIER_TYPE_TRANSITION;
    barrier.Transition.pResource=b.output.Get(); barrier.Transition.Subresource=D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES;
    barrier.Transition.StateBefore=D3D12_RESOURCE_STATE_UNORDERED_ACCESS; barrier.Transition.StateAfter=D3D12_RESOURCE_STATE_COPY_SOURCE;
    b.list->ResourceBarrier(1,&barrier); b.list->CopyResource(b.readback.Get(),b.output.Get()); check(b.list->Close(),"Close");
}
void submit(Batch& b,wdv_heap* mapping,ID3D12CommandQueue* queue,ID3D12Fence* fence,uint64_t value,bool concurrent) {
    ID3D12CommandList* lists[]={b.list.Get()}; queue->ExecuteCommandLists(1,lists);
    check(queue->Signal(fence,value),"Signal");
    ok(concurrent ? wdv_submit_many_v2(mapping,&b.snapshot,1,value) : wdv_submit_v1(mapping,b.snapshot,value));
}
void compare(Batch& b,const char* name) {
    const D3D12_RANGE read{0,sizeof(Results)}; void* p=nullptr;
    check(b.readback->Map(0,&read,&p),"readback Map"); Results actual{}; std::memcpy(actual.data(),p,sizeof(actual));
    const D3D12_RANGE written{0,0}; b.readback->Unmap(0,&written);
    for(size_t i=0;i<actual.size();++i) if(actual[i]!=b.expected[i]) {
        std::fprintf(stderr,"%s word=%zu expected=%u actual=%u\n",name,i,b.expected[i],actual[i]); throw std::runtime_error("GPU mismatch");
    }
    std::printf("DESC234 GPU %s exact requests=%u PASS\n",name,count);
}
void run(const char* shader,bool concurrent) {
    ComPtr<IDXGIFactory4> factory; check(CreateDXGIFactory1(IID_PPV_ARGS(factory.GetAddressOf())),"DXGI factory");
    ComPtr<ID3D12Device> device;
    for(UINT i=0;;++i) {
        ComPtr<IDXGIAdapter1> adapter; const auto hr=factory->EnumAdapters1(i,adapter.GetAddressOf());
        if(hr==DXGI_ERROR_NOT_FOUND) break;
        check(hr,"EnumAdapters1"); DXGI_ADAPTER_DESC1 desc{}; check(adapter->GetDesc1(&desc),"GetDesc1");
        if(desc.VendorId!=0x10de || (desc.Flags&DXGI_ADAPTER_FLAG_SOFTWARE)) continue;
        if(SUCCEEDED(D3D12CreateDevice(adapter.Get(),D3D_FEATURE_LEVEL_12_0,IID_PPV_ARGS(device.GetAddressOf())))) {
            std::printf("NVIDIA adapter vendor=%04x device=%04x LUID=%08lx:%08lx\n",static_cast<unsigned>(desc.VendorId),static_cast<unsigned>(desc.DeviceId),
                static_cast<unsigned long>(desc.AdapterLuid.HighPart),static_cast<unsigned long>(desc.AdapterLuid.LowPart)); break;
        }
    }
    require(device.Get()!=nullptr,"No NVIDIA D3D12 adapter");
    D3D12_FEATURE_DATA_SHADER_MODEL sm{static_cast<D3D_SHADER_MODEL>(0x66)};
    check(device->CheckFeatureSupport(D3D12_FEATURE_SHADER_MODEL,&sm,sizeof(sm)),"shader model");
    require(static_cast<unsigned>(sm.HighestShaderModel)>=0x66,"SM6.6 unavailable");
    D3D12_FEATURE_DATA_D3D12_OPTIONS opts{}; check(device->CheckFeatureSupport(D3D12_FEATURE_D3D12_OPTIONS,&opts,sizeof(opts)),"binding tier");
    require(opts.ResourceBindingTier==D3D12_RESOURCE_BINDING_TIER_3,"binding tier 3 required");
    std::printf("shader_model=0x%x binding_tier=%u agility=%u\n",static_cast<unsigned>(sm.HighestShaderModel),static_cast<unsigned>(opts.ResourceBindingTier),static_cast<unsigned>(WOMBATVI_AGILITY_VERSION));
    D3D12_COMMAND_QUEUE_DESC qd{}; qd.Type=D3D12_COMMAND_LIST_TYPE_DIRECT;
    ComPtr<ID3D12CommandQueue> queue; check(device->CreateCommandQueue(&qd,IID_PPV_ARGS(queue.GetAddressOf())),"queue");
    ComPtr<ID3D12Fence> fence,gate_fence;
    check(device->CreateFence(0,D3D12_FENCE_FLAG_NONE,IID_PPV_ARGS(fence.GetAddressOf())),"fence");
    check(device->CreateFence(0,D3D12_FENCE_FLAG_NONE,IID_PPV_ARGS(gate_fence.GetAddressOf())),"gate fence");
    D3D12_DESCRIPTOR_HEAP_DESC hd{}; hd.Type=D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV; hd.NumDescriptors=config.physical_count; hd.Flags=D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE;
    ComPtr<ID3D12DescriptorHeap> heap; check(device->CreateDescriptorHeap(&hd,IID_PPV_ARGS(heap.GetAddressOf())),"descriptor heap");
    std::array<uint32_t,16> values{}; for(uint32_t i=0;i<values.size();++i) values[i]=0x13570000u+i;
    auto data=buffer(device.Get(),sizeof(values),D3D12_HEAP_TYPE_UPLOAD,D3D12_RESOURCE_STATE_GENERIC_READ); upload(data.Get(),values.data(),sizeof(values));
    make_view(device.Get(),heap.Get(),nullptr,config.null_slot,0); make_view(device.Get(),heap.Get(),data.Get(),6,6);
    D3D12_ROOT_PARAMETER1 params[4]{};
    for(unsigned i=0;i<3;++i) {
        params[i].ParameterType=i==2?D3D12_ROOT_PARAMETER_TYPE_UAV:D3D12_ROOT_PARAMETER_TYPE_SRV;
        params[i].Descriptor.ShaderRegister=i==2?0:i; params[i].Descriptor.Flags=D3D12_ROOT_DESCRIPTOR_FLAG_DATA_VOLATILE;
        params[i].ShaderVisibility=D3D12_SHADER_VISIBILITY_ALL;
    }
    params[3].ParameterType=D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS; params[3].Constants.Num32BitValues=5;
    params[3].ShaderVisibility=D3D12_SHADER_VISIBILITY_ALL;
    D3D12_VERSIONED_ROOT_SIGNATURE_DESC rs{}; rs.Version=D3D_ROOT_SIGNATURE_VERSION_1_1;
    rs.Desc_1_1.NumParameters=4; rs.Desc_1_1.pParameters=params;
    // CBV_SRV_UAV_HEAP_DIRECTLY_INDEXED; older headers may lack the enum spelling.
    rs.Desc_1_1.Flags=static_cast<D3D12_ROOT_SIGNATURE_FLAGS>(0x400);
    ComPtr<ID3DBlob> blob,error;
    const auto serialized=D3D12SerializeVersionedRootSignature(&rs,blob.GetAddressOf(),error.GetAddressOf());
    if(FAILED(serialized) && error.Get()) std::fprintf(stderr,"root signature: %.*s\n",static_cast<int>(error->GetBufferSize()),static_cast<const char*>(error->GetBufferPointer()));
    check(serialized,"serialize root signature");
    ComPtr<ID3D12RootSignature> root; check(device->CreateRootSignature(0,blob->GetBufferPointer(),blob->GetBufferSize(),IID_PPV_ARGS(root.GetAddressOf())),"root signature");
    std::ifstream file(shader,std::ios::binary|std::ios::ate); require(file.good(),"DXIL missing");
    const auto size=file.tellg(); require(size>0 && size<1024*1024,"DXIL size");
    std::vector<char> bytes(static_cast<size_t>(size)); file.seekg(0); file.read(bytes.data(),static_cast<std::streamsize>(bytes.size())); require(file.good(),"DXIL read");
    D3D12_COMPUTE_PIPELINE_STATE_DESC pd{}; pd.pRootSignature=root.Get(); pd.CS={bytes.data(),bytes.size()};
    ComPtr<ID3D12PipelineState> pso; check(device->CreateComputePipelineState(&pd,IID_PPV_ARGS(pso.GetAddressOf())),"compute pipeline");
    wdv_heap* mapping=nullptr; ok(wdv_create_v1(444,&config,&mapping));
    const auto put=[&](uint32_t guest) {
        wdv_ticket t{}; ok(wdv_reserve_v1(mapping,guest,&t)); make_view(device.Get(),heap.Get(),data.Get(),t.physical,t.physical); ok(wdv_publish_v1(mapping,&t)); return t;
    };
    const auto a0=put(1200000), a1=put(999998);
    std::array<uint32_t,count> requests{};
    const uint32_t pattern[]={1200000,999998,0,1245184,UINT32_MAX,7,8,9,606783,999999};
    for(size_t i=0;i<requests.size();++i) requests[i]=pattern[i%std::size(pattern)];
    Batch a,b; Event event; require(event.handle!=nullptr,"CreateEvent");
    Gate gate{gate_fence.Get(),fence.Get(),queue.Get(),event.handle};
    check(queue->Wait(gate_fence.Get(),1),"queue gate"); gate.armed=true;
    record(a,mapping,device.Get(),heap.Get(),root.Get(),pso.Get(),requests,values,concurrent);
    if(!concurrent) submit(a,mapping,queue.Get(),fence.Get(),1,false);
    const auto b0=put(1200000); require(b0.physical!=a0.physical,"overwrote live descriptor");
    ok(wdv_erase_v1(mapping,&a1)); const auto b1=put(0);
    wdv_ticket denied{}; require(wdv_reserve_v1(mapping,1,&denied)==WDV_FULL,"premature reuse");
    record(b,mapping,device.Get(),heap.Get(),root.Get(),pso.Get(),requests,values,concurrent);
    if(concurrent) {
        // Both snapshots are open. Submit the newer one first, and keep
        // the old descriptors pinned even after the newer list completes.
        submit(b,mapping,queue.Get(),fence.Get(),1,true);
        check(gate_fence->Signal(1),"release gate for new snapshot");
        check(fence->SetEventOnCompletion(1,event.handle),"wait for new snapshot");
        require(WaitForSingleObject(event.handle,30000)==WAIT_OBJECT_0,"new snapshot timeout");
        require(fence->GetCompletedValue()==1,"new snapshot fence");
        ok(wdv_collect_v1(mapping,1));
        require(wdv_reserve_v1(mapping,1,&denied)==WDV_FULL,"old open snapshot lost pins");
        submit(a,mapping,queue.Get(),fence.Get(),2,true);
    } else submit(b,mapping,queue.Get(),fence.Get(),2,false);
    require(a.expected[0]==a0.physical && a.expected[2]==a1.physical && b.expected[0]==b0.physical && b.expected[2]==config.null_slot && b.expected[4]==b1.physical,"fixture expectation");
    if(!concurrent) { require(fence->GetCompletedValue()==0,"queue gate did not hold"); ok(wdv_collect_v1(mapping,0)); }
    wdv_stats s{}; ok(wdv_stats_v1(mapping,&s)); require(s.retired==2 && s.free_slots==0,"premature retirement");
    if(!concurrent) check(gate_fence->Signal(1),"release gate");
    check(fence->SetEventOnCompletion(2,event.handle),"SetEventOnCompletion");
    require(WaitForSingleObject(event.handle,30000)==WAIT_OBJECT_0,"GPU timeout");
    const auto completed=fence->GetCompletedValue(); require(completed==2,"unexpected fence/device removal"); gate.done=true;
    check(device->GetDeviceRemovedReason(),"device status"); compare(a,"old snapshot"); compare(b,"new snapshot");
    ok(wdv_collect_v1(mapping,completed)); ok(wdv_stats_v1(mapping,&s)); require(s.retired==0 && s.free_slots==2,"retirement failed");
    const auto recycled=put(1); require(recycled.physical==a0.physical && recycled.generation!=a0.generation,"recycle generation");
    require(wdv_erase_v1(mapping,&a0)==WDV_STALE,"stale release accepted");
    ok(wdv_erase_v1(mapping,&b0)); ok(wdv_erase_v1(mapping,&b1)); ok(wdv_erase_v1(mapping,&recycled)); ok(wdv_destroy_v1(mapping));
    std::puts(concurrent ? "DESC5BCD GPU CONCURRENT PASS snapshots=2 requests=128 actual_fence=2" : "DESC234 GPU PASS snapshots=2 requests=128 actual_fence=2");
}
}
int main(int argc,char** argv) {
    try { require(argc==2 || (argc==3 && std::strcmp(argv[2],"--concurrent")==0),"expected DXIL path [--concurrent]"); run(argv[1],argc==3); return 0; }
    catch(const std::exception& e) { std::fprintf(stderr,"DESC234 GPU FAIL: %s\n",e.what()); return 1; }
}
