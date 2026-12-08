// SPDX-License-Identifier: AGPL-3.0-or-later
#include "texture_prediction_bridge.h"
#include "texture_predict.h"
#include <algorithm>
#include <vector>
extern "C" int32_t fox_texture_plan_predicted_v1(int32_t backend, int32_t filter,
    wk6_history *history, uint64_t frame, const wk6_key *keys,
    const fox_texture_batch_v1 *batch, const fox_texture_limits_v1 *limits,
    int32_t *out, int32_t capacity, fox_texture_result_v1 *result,
    int32_t *strategy_used, int32_t *asm_used) {
    if (strategy_used) *strategy_used=0;
    if (asm_used) *asm_used=0;
    if (!result) return 1;
    *result={};
    if (!batch || !limits || !history || batch->n<0 || batch->n>1048576 ||
        capacity<batch->n || (backend!=FOX_REFERENCE && backend!=FOX_FORTRAN) ||
        (filter!=0 && filter!=1)) return 1;
    const int32_t n=batch->n;
    if (n && (!keys || !out || !batch->flags || !batch->age || !batch->demand ||
              !batch->upload_bytes || !batch->new_local_bytes)) return 1;
    if (!n) return fox_texture_plan_adaptive_v1(backend,filter,batch,limits,out,
        capacity,result,strategy_used,asm_used);
    try {
        struct Scratch { std::vector<int32_t> age, interval, hits, demand; };
        thread_local Scratch s;
        s.age.resize(n); s.interval.resize(n); s.hits.resize(n); s.demand.resize(n);
        if (wombatvi_k6_snapshot_v1(history,frame,static_cast<uint32_t>(n),keys,
            s.age.data(),s.interval.data(),s.hits.data())!=0) return 1;
        if (wombatvi_texture_predict_v1(n,s.age.data(),s.interval.data(),s.hits.data(),
            s.demand.data())!=0) return 1;
        for (int32_t i=0;i<n;++i) {
            // Predictor produces [0,5120]; preserve the existing bounded demand field.
            s.demand[i]=std::clamp(std::clamp(batch->demand[i],0,65535)+s.demand[i],0,65535);
        }
        auto predicted=*batch;
        predicted.demand=s.demand.data();
        return fox_texture_plan_adaptive_v1(backend,filter,&predicted,limits,out,
            capacity,result,strategy_used,asm_used);
    } catch (...) { *result={}; return 2; }
}