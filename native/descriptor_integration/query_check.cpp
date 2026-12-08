// SPDX-License-Identifier: AGPL-3.0-or-later
#include "descriptor_allocator.h"
#include <cstdlib>
#include <iostream>
extern "C" WD_API int32_t wombatvi_desc_taken_v1(wd_allocator*,uint32_t,uint32_t*);
#define CHECK(x) do { if(!(x)) { std::cerr<<"FAIL "<<__LINE__<<": "<<#x<<'\n'; std::abort(); } } while(0)
int main() {
    for(uint32_t k=0;k<4;++k) {
        wd_allocator* a=nullptr;
        CHECK(wombatvi_desc_create_v1(7,100,129,k,&a)==WD_OK);
        uint32_t out=99,first=0;
        CHECK(wombatvi_desc_taken_v1(a,99,&out)==WD_INVALID && out==0);
        CHECK(wombatvi_desc_taken_v1(a,229,&out)==WD_INVALID);
        CHECK(wombatvi_desc_taken_v1(a,100,nullptr)==WD_INVALID);
        CHECK(wombatvi_desc_allocate_v1(a,65,&first)==WD_OK && first==100);
        for(uint32_t i=100;i<229;++i) CHECK(wombatvi_desc_taken_v1(a,i,&out)==WD_OK && out==(i<165));
        wd_range r{163,2};
        CHECK(wombatvi_desc_release_many_v1(a,8,&r,1,&out)==WD_WRONG_HEAP && out==0);
        CHECK(wombatvi_desc_taken_v1(a,164,&out)==WD_OK && out==1);
        CHECK(wombatvi_desc_release_many_v1(a,7,&r,1,&out)==WD_OK && out==2);
        CHECK(wombatvi_desc_taken_v1(a,164,&out)==WD_OK && out==0);
        wombatvi_desc_destroy_v1(a);
    }
    std::cout<<"DESC5A NATIVE QUERY PASS\n";
}
