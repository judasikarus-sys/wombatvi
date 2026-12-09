// SPDX-License-Identifier: AGPL-3.0-or-later
#include "rnr.h"
#include <algorithm>
#include <array>
#include <chrono>
#include <filesystem>
#include <iostream>
#include <limits>
#include <random>
#include <stdexcept>
#include <thread>
#include <vector>
namespace fs=std::filesystem;
#define REQUIRE(x) do {if(!(x))throw std::runtime_error(#x " at line "+std::to_string(__LINE__));}while(0)
int released=0;
void dispose(void* p){++released;delete static_cast<int*>(p);}
int take(void* d,uint64_t t,void* p,uint32_t cap,uint32_t* n){auto end=std::chrono::steady_clock::now()+std::chrono::seconds(15);int s;do {s=wb_disk_take_v1(d,t,p,cap,n);if(s!=WB_PENDING)return s;std::this_thread::sleep_for(std::chrono::microseconds(100));}while(std::chrono::steady_clock::now()<end);throw std::runtime_error("disk operation timeout");}
int main(int argc,char** argv){try {
    std::mt19937_64 rng(0x574f4d424154ull);int64_t actual;
    for(int j=0;j<10000;++j){std::array<int64_t,6> v;for(auto& n:v)n=static_cast<int64_t>(rng()>>1);int pressure=(j%7==0);auto sub=[](int64_t x,int64_t y){return x>y?x-y:0;};auto ref=pressure?0:sub(sub(std::min(sub(v[0],v[3]),sub(v[1],v[2])),v[4]),v[5]);REQUIRE(wb_ram_room_v1(v[0],v[1],v[2],v[3],v[4],v[5],pressure,&actual)==WB_OK);REQUIRE(actual==ref);}
    REQUIRE(wb_ram_room_v1(INT64_MAX,INT64_MAX,0,0,0,0,0,&actual)==WB_OK&&actual==INT64_MAX);
    REQUIRE(wb_ram_room_v1(-1,0,0,0,0,0,0,&actual)==WB_INVALID);
    REQUIRE(wb_ram_room_v1(100,80,10,30,5,5,0,&actual)==WB_OK&&actual==60);
    std::cout<<"RAM PASS: 10000 randomized comparisons + boundaries\n";
    auto r=wb_resources_create_v1();REQUIRE(r);uint64_t id=0,count=0;void* obj=nullptr;uint64_t c[3]={0,0,0};
    REQUIRE(wb_resource_adopt_v1(r,new int(42),dispose,&id)==WB_OK);
    REQUIRE(wb_resource_pin_v1(r,id,&obj)==WB_OK&&*static_cast<int*>(obj)==42);
    REQUIRE(wb_resource_pin_v1(r,id,&obj)==WB_OK);REQUIRE(wb_resource_retire_v1(r,id)==WB_OK);
    REQUIRE(wb_resource_pin_v1(r,id,&obj)==WB_NOT_FOUND);REQUIRE(wb_resources_destroy_v1(r)==WB_BUSY);
    REQUIRE(wb_resource_unpin_v1(r,id,0,10)==WB_OK);c[0]=10;REQUIRE(wb_resource_collect_v1(r,c,&count)==WB_OK&&count==0);
    REQUIRE(wb_resource_unpin_v1(r,id,1,20)==WB_OK);c[1]=19;REQUIRE(wb_resource_collect_v1(r,c,&count)==WB_OK&&count==0);c[1]=20;REQUIRE(wb_resource_collect_v1(r,c,&count)==WB_OK&&count==1&&released==1);
    REQUIRE(wb_resource_pin_v1(r,id,&obj)==WB_NOT_FOUND);c[0]=9;REQUIRE(wb_resource_collect_v1(r,c,&count)==WB_INVALID);c[0]=10;c[2]=UINT64_MAX;REQUIRE(wb_resource_collect_v1(r,c,&count)==WB_INVALID);c[2]=0;
    for(int i=0;i<1000;++i){uint64_t next;REQUIRE(wb_resource_adopt_v1(r,new int(i),dispose,&next)==WB_OK&&next>id);id=next;REQUIRE(wb_resource_pin_v1(r,id,&obj)==WB_OK);REQUIRE(wb_resource_unpin_v1(r,id,2,i+1)==WB_OK);REQUIRE(wb_resource_retire_v1(r,id)==WB_OK);c[2]=i;REQUIRE(wb_resource_collect_v1(r,c,&count)==WB_OK&&count==0);c[2]=i+1;REQUIRE(wb_resource_collect_v1(r,c,&count)==WB_OK&&count==1);}
    REQUIRE(released==1001);REQUIRE(wb_resources_destroy_v1(r)==WB_OK);std::cout<<"RESOURCE PASS: multi-queue fences, pins, stale IDs, monotonic completion, 1001 releases\n";
    auto parent=argc>1?fs::u8path(argv[1]):fs::temp_directory_path();auto root=parent/("rnr-test-"+std::to_string(std::chrono::steady_clock::now().time_since_epoch().count()));REQUIRE(fs::create_directory(root));auto u8=root.u8string();auto d=wb_disk_create_v1(reinterpret_cast<const char*>(u8.c_str()),16,65536,4);REQUIRE(d);
    std::vector<unsigned char> input(65536),output(input.size());uint64_t tickets[4],t;uint32_t n=0;for(auto& b:input)b=static_cast<unsigned char>(rng());
    for(uint64_t gen=1;gen<=8;++gen){for(unsigned base=0;base<16;base+=4){for(unsigned s=0;s<4;++s){input[0]=static_cast<unsigned char>(base+s+gen);REQUIRE(wb_disk_write_v1(d,base+s,gen,input.data(),input.size(),&tickets[s])==WB_OK);}REQUIRE(wb_disk_read_v1(d,base,gen,&t)==WB_BUSY);for(auto ticket:tickets)REQUIRE(take(d,ticket,nullptr,0,&n)==WB_OK&&n==0);for(unsigned s=0;s<4;++s)REQUIRE(wb_disk_read_v1(d,base+s,gen,&tickets[s])==WB_OK);for(unsigned s=0;s<4;++s){REQUIRE(take(d,tickets[s],nullptr,0,&n)==WB_INVALID&&n==input.size());REQUIRE(take(d,tickets[s],output.data(),output.size(),&n)==WB_OK&&n==input.size());input[0]=static_cast<unsigned char>(base+s+gen);REQUIRE(input==output);}}}
    REQUIRE(wb_disk_read_v1(d,0,1,&t)==WB_NOT_FOUND);REQUIRE(wb_disk_write_v1(d,0,8,input.data(),input.size(),&t)==WB_NOT_FOUND);REQUIRE(wb_disk_write_v1(d,0,9,input.data(),input.size(),&t)==WB_OK);wb_disk_destroy_v1(d);REQUIRE(fs::is_empty(root));REQUIRE(fs::remove(root));
    std::cout<<"NVME PASS: 128 writes + 128 byte-exact reads, backpressure, stale generations, retry, drain, cleanup\n";
    return 0;
}catch(const std::exception& e){std::cerr<<"FAIL: "<<e.what()<<'\n';return 1;}}
