// SPDX-License-Identifier: AGPL-3.0-or-later
#include "rnr.h"
#include <algorithm>
#include <array>
#include <chrono>
#include <condition_variable>
#include <cstring>
#include <filesystem>
#include <fstream>
#include <limits>
#include <memory>
#include <mutex>
#include <thread>
#include <unordered_map>
#include <vector>
#include <deque>
#include <string>
namespace fs=std::filesystem;
extern "C" int64_t wb_ram_room_f(int64_t,int64_t,int64_t,int64_t,int64_t,int64_t,int32_t);
int wb_ram_room_v1(int64_t c,int64_t a,int64_t r,int64_t u,int64_t s,int64_t i,int32_t p,int64_t* out) {
    if (!out || std::min({c,a,r,u,s,i})<0) return WB_INVALID;
    *out=wb_ram_room_f(c,a,r,u,s,i,p); return WB_OK;
}
namespace {
struct Slot {uint64_t generation=0; uint32_t bytes=0; bool valid=false,busy=false;};
struct Job {uint64_t ticket=0,gen=0; uint32_t slot=0; bool write=false; int status=WB_PENDING; std::vector<char> data;};
struct Disk {
    fs::path dir,path; std::fstream file; std::mutex m; std::condition_variable cv;
    std::vector<Slot> slots; uint32_t block,limit; uint64_t next=1;
    bool stopping=false; std::deque<std::shared_ptr<Job>> queue;
    std::unordered_map<uint64_t,std::shared_ptr<Job>> jobs; std::thread worker;
    Disk(uint32_t n,uint32_t b,uint32_t l):slots(n),block(b),limit(l){}
    ~Disk(){ {std::lock_guard lock(m);stopping=true;} cv.notify_all(); if(worker.joinable())worker.join(); file.close(); std::error_code ec; if(!path.empty())fs::remove(path,ec); if(!dir.empty())fs::remove(dir,ec); }
    void run(){
        for(;;){
            std::shared_ptr<Job> j;
            {std::unique_lock lock(m); cv.wait(lock,[&]{return stopping||!queue.empty();}); if(queue.empty())return; j=queue.front();queue.pop_front();}
            int result=WB_IO;
            try {
                file.clear(); auto offset=static_cast<std::streamoff>(uint64_t(j->slot)*block);
                if(j->write){file.seekp(offset);file.write(j->data.data(),static_cast<std::streamsize>(j->data.size()));file.flush();if(file)result=WB_OK;}
                else {file.seekg(offset);file.read(j->data.data(),static_cast<std::streamsize>(j->data.size()));if(file && file.gcount()==static_cast<std::streamsize>(j->data.size()))result=WB_OK;}
            }catch(...){result=WB_IO;}
            {std::lock_guard lock(m); auto& s=slots[j->slot]; if(j->write){s.valid=result==WB_OK;s.bytes=s.valid?static_cast<uint32_t>(j->data.size()):0;} j->status=result;}
        }
    }
};
int enqueue(Disk* d,uint32_t slot,uint64_t gen,const void* data,uint32_t bytes,uint64_t* ticket,bool write){
    if(!d||!ticket||!gen||slot>=d->slots.size()||(write&&(!data||!bytes||bytes>d->block)))return WB_INVALID;
    try {
        std::lock_guard lock(d->m);auto& s=d->slots[slot];
        if(s.busy||d->jobs.size()>=d->limit)return WB_BUSY;
        if(!d->next)return WB_BUSY;
        if(write?gen<=s.generation:(!s.valid||gen!=s.generation))return WB_NOT_FOUND;
        auto j=std::make_shared<Job>();j->ticket=d->next;j->gen=gen;j->slot=slot;j->write=write;
        j->data.resize(write?bytes:s.bytes);if(write)std::memcpy(j->data.data(),data,bytes);
        d->jobs.emplace(j->ticket,j);
        try{d->queue.push_back(j);}catch(...){d->jobs.erase(j->ticket);throw;}
        if(write){s.generation=gen;s.valid=false;s.bytes=0;}s.busy=true;*ticket=d->next++;d->cv.notify_one();return WB_OK;
    }catch(...){return WB_NOMEM;}
}
struct Entry {void* object; wb_release_fn release; std::array<uint64_t,3> fences{}; uint64_t pins=0;bool retired=false;};
struct Registry {std::mutex m;std::unordered_map<uint64_t,Entry> entries;uint64_t next=1;std::array<uint64_t,3> completed{};};
}
void* wb_disk_create_v1(const char* parent,uint32_t n,uint32_t b,uint32_t l){
    // Bound metadata and scratch capacity (1 TiB), and payload RAM (1 GiB).
    if(!parent||!n||n>1048576||!b||!l||l>4096||uint64_t(n)*b>(1ull<<40)||uint64_t(l)*b>(1ull<<30))return nullptr;
    try{
        auto d=std::make_unique<Disk>(n,b,l);auto root=fs::u8path(parent);if(!fs::is_directory(root))return nullptr;
        auto stamp=std::chrono::steady_clock::now().time_since_epoch().count();
        for(int i=0;i<128;++i){auto candidate=root/("wombatvi-rnr-"+std::to_string(stamp)+"-"+std::to_string(i));if(fs::create_directory(candidate)){d->dir=candidate;break;}}
        if(d->dir.empty())return nullptr;d->path=d->dir/"scratch.bin";d->file.open(d->path,std::ios::binary|std::ios::in|std::ios::out|std::ios::trunc);if(!d->file)return nullptr;
        d->worker=std::thread([ptr=d.get()]{ptr->run();});return d.release();
    }catch(...){return nullptr;}
}
int wb_disk_write_v1(void* p,uint32_t s,uint64_t g,const void* data,uint32_t b,uint64_t* t){return enqueue(static_cast<Disk*>(p),s,g,data,b,t,true);}
int wb_disk_read_v1(void* p,uint32_t s,uint64_t g,uint64_t* t){return enqueue(static_cast<Disk*>(p),s,g,nullptr,0,t,false);}
int wb_disk_take_v1(void* p,uint64_t t,void* out,uint32_t cap,uint32_t* bytes){
    if(!p||!bytes)return WB_INVALID;auto& d=*static_cast<Disk*>(p);std::lock_guard lock(d.m);auto it=d.jobs.find(t);if(it==d.jobs.end())return WB_NOT_FOUND;
    auto& j=*it->second;if(j.status==WB_PENDING)return WB_PENDING;*bytes=(!j.write&&j.status==WB_OK)?static_cast<uint32_t>(j.data.size()):0;
    if(*bytes&&(!out||cap<*bytes))return WB_INVALID;if(*bytes)std::memcpy(out,j.data.data(),*bytes);auto status=j.status;d.slots[j.slot].busy=false;d.jobs.erase(it);return status;
}
void wb_disk_destroy_v1(void* p){delete static_cast<Disk*>(p);}
void* wb_resources_create_v1(){try{return new Registry;}catch(...){return nullptr;}}
int wb_resource_adopt_v1(void* p,void* obj,wb_release_fn release,uint64_t* id){if(!p||!obj||!release||!id)return WB_INVALID;auto& r=*static_cast<Registry*>(p);try{std::lock_guard lock(r.m);if(!r.next)return WB_BUSY;r.entries.emplace(r.next,Entry{obj,release});*id=r.next++;return WB_OK;}catch(...){return WB_NOMEM;}}
int wb_resource_pin_v1(void* p,uint64_t id,void** obj){if(!p||!obj)return WB_INVALID;auto& r=*static_cast<Registry*>(p);std::lock_guard lock(r.m);auto it=r.entries.find(id);if(it==r.entries.end()||it->second.retired)return WB_NOT_FOUND;if(it->second.pins==UINT64_MAX)return WB_BUSY;++it->second.pins;*obj=it->second.object;return WB_OK;}
int wb_resource_unpin_v1(void* p,uint64_t id,uint32_t q,uint64_t fence){if(!p||q>=3||fence==UINT64_MAX)return WB_INVALID;auto& r=*static_cast<Registry*>(p);std::lock_guard lock(r.m);auto it=r.entries.find(id);if(it==r.entries.end()||!it->second.pins)return WB_INVALID;auto& e=it->second;e.fences[q]=std::max(e.fences[q],fence);--e.pins;return WB_OK;}
int wb_resource_retire_v1(void* p,uint64_t id){if(!p)return WB_INVALID;auto& r=*static_cast<Registry*>(p);std::lock_guard lock(r.m);auto it=r.entries.find(id);if(it==r.entries.end())return WB_NOT_FOUND;it->second.retired=true;return WB_OK;}
int wb_resource_collect_v1(void* p,const uint64_t completed[3],uint64_t* count){if(!p||!completed||!count)return WB_INVALID;auto& r=*static_cast<Registry*>(p);std::vector<Entry> ready;try{std::lock_guard lock(r.m);for(int i=0;i<3;++i)if(completed[i]<r.completed[i]||completed[i]==UINT64_MAX)return WB_INVALID;ready.reserve(r.entries.size());for(int i=0;i<3;++i)r.completed[i]=completed[i];for(auto it=r.entries.begin();it!=r.entries.end();){auto& e=it->second;if(e.retired&&!e.pins&&e.fences[0]<=completed[0]&&e.fences[1]<=completed[1]&&e.fences[2]<=completed[2]){ready.push_back(e);it=r.entries.erase(it);}else ++it;}}catch(...){return WB_NOMEM;}*count=ready.size();for(auto& e:ready)e.release(e.object);return WB_OK;}
int wb_resources_destroy_v1(void* p){if(!p)return WB_INVALID;auto* r=static_cast<Registry*>(p);{std::lock_guard lock(r->m);if(!r->entries.empty())return WB_BUSY;}delete r;return WB_OK;}
