struct MaxCandidatesParams {
    float* dst;
    float* logits;
    uint tile_size;
    uint vocab_size;
    uint start;
}
// Reduce the vocabulary in tiles before making the decoding decision.
[shader("compute")]
[numthreads(32,1,1)]
void maxCandidates(uint group:SV_GroupID, uint lane:SV_GroupIndex, uniform MaxCandidatesParams p) {
    uint index=0;
    float best=asfloat(0xff800000u);
    for(uint j=group*p.tile_size+lane;j<min(p.vocab_size,(group+1)*p.tile_size);j+=32) {
        float v=select(j>=p.start,p.logits[j],asfloat(0xff800000u));
        if(v>best) { best=v; index=j; }
    }
    float score=WaveActiveMax(best);
    // Keep the entire warp active for both reductions, including non-winning lanes.
    uint candidate=select(best==score,index,p.vocab_size);
    uint winner=WaveActiveMin(candidate);
    if(lane==0) { p.dst[group*2]=score; p.dst[group*2+1]=float(winner); }
}

// Codebooks use only the index. CTC also needs the winning probability.
groupshared float bestLogit[256];
groupshared uint bestIndex[256];
void blockWinner<let Threads:int>(uint lane,float m,uint index){
    bestLogit[lane]=m;
    bestIndex[lane]=index;
    GroupMemoryBarrierWithGroupSync();
    [unroll] for(uint stride=Threads/2;stride>0;stride/=2){
        if(lane<stride){
            uint other=lane+stride;
            if(bestLogit[other]>bestLogit[lane]||
                (bestLogit[other]==bestLogit[lane]&&bestIndex[other]<bestIndex[lane])){
                bestLogit[lane]=bestLogit[other];
                bestIndex[lane]=bestIndex[other];
            }
        }
        GroupMemoryBarrierWithGroupSync();
    }
}
float blockTotal<let Threads:int>(uint lane,float sum){
    bestLogit[lane]=sum;
    GroupMemoryBarrierWithGroupSync();
    [unroll] for(uint stride=Threads/2;stride>0;stride/=2){
        if(lane<stride)bestLogit[lane]+=bestLogit[lane+stride];
        GroupMemoryBarrierWithGroupSync();
    }
    return bestLogit[0];
}

struct RowArgmaxParams {
    float* dst;
    float* logits;
    uint cols;
    uint classes;
}
KERNEL(rowArgmax, RowArgmaxParams) {
    uint row=id/128,lane=id%128;
    float m=-3.402823e38;
    uint index=0;
    for(uint i=lane;i<p.classes;i+=128){
        float val=p.logits[row*p.classes+i];
        if(val>m){m=val;index=i;}
    }
    blockWinner<128>(lane,m,index);
    if(lane==0)p.dst[row*p.cols]=float(bestIndex[0]);
    if(p.cols==1)return;
    float sum=0;
    for(uint i=lane;i<p.classes;i+=128)sum+=exp(p.logits[row*p.classes+i]-bestLogit[0]);
    GroupMemoryBarrierWithGroupSync();
    sum=blockTotal<128>(lane,sum);
    if(lane==0)p.dst[row*2+1]=1.0/sum;
}

// One block selects a speech code. The talker has 2048 code IDs plus an
// optional EOS. Predictor rows contain only the 2048 codes. A greedy
// reduction uses the first compare-exchange of each merge level only.
groupshared float codeScore[4096];
groupshared uint codeId[4096];

struct CodecPickParams {
    float* dst;
    float* logits;
    float* seen;
    uint top_k;
    uint eos;
    uint enabled;
    float penalty;
    float temperature;
    float draw;
}
KERNEL(codecPick, CodecPickParams) {
    uint n=p.eos==0?2048:4096;
    for(uint i=id;i<n;i+=128){
        uint token=i==2048?p.eos:i;
        float score=asfloat(0xff800000u);
        if(i<2048 || (i==2048 && p.enabled!=0)){
            score=p.logits[token];
            if(p.eos!=0 && i<2048 && p.seen[i]!=0)
                score=score<0?score*p.penalty:score/p.penalty;
        }
        codeScore[i]=isfinite(score)?score:asfloat(0xff800000u);
        codeId[i]=token;
    }
    GroupMemoryBarrierWithGroupSync();
    // Sort descending for top-k sampling. For argmax, only winners advance.
    for(uint span=2;span<=n;span*=2){
        for(uint stride=span/2;stride>0;stride/=2){
            for(uint pair=id;pair<n/2;pair+=128){
                uint a=pair*2-(pair&(stride-1)),b=a+stride;
                bool reverse=p.top_k!=1 && (a&span)!=0;
                float x=codeScore[a],y=codeScore[b];
                uint u=codeId[a],v=codeId[b];
                if((y>x || (x==y && v<u))!=reverse){
                    codeScore[a]=y; codeScore[b]=x;
                    codeId[a]=v; codeId[b]=u;
                }
            }
            GroupMemoryBarrierWithGroupSync();
            if(p.top_k==1)break;
        }
    }
    if(id==0){
        // Latch a failed residual distribution until the next EOS check.
        if(!isfinite(codeScore[0]) || p.seen[2048]!=0){
            p.seen[2048]=1;
            p.dst[0]=p.eos==0?0:-1;
            return;
        }
        uint winner=0;
        if(p.top_k>1){
            float total=0;
            for(uint i=0;i<p.top_k;i++){
                total+=exp((codeScore[i]-codeScore[0])/p.temperature);
            }
            float target=p.draw*total;
            for(uint i=0;i<p.top_k;i++){
                if(!isfinite(codeScore[i]))break;
                winner=i;
                target-=exp((codeScore[i]-codeScore[0])/p.temperature);
                if(target<=0)break;
            }
        }
        uint token=codeId[winner];
        if(p.eos!=0 && token<2048)p.seen[token]=1;
        p.dst[0]=float(token);
    }
}

struct TokenDecisionParams {
    float* dst;
    float* candidates;
    float* scores;
    uint cols;
    uint groups;
    uint start;
    uint end;
    uint offset;
}
// Each step returns one token, optionally paired with a TDT duration.
// Whisper compares timestamp probability mass against the best text token.
[shader("compute")]
[numthreads(32,1,1)]
void tokenDecision(uint lane:SV_GroupIndex,uniform TokenDecisionParams p) {
    float text=asfloat(0xff800000u);
    uint token=0;
    for(uint j=lane;j<p.groups;j+=32) {
        float v=p.candidates[j*2];
        if(v>text){text=v;token=uint(p.candidates[j*2+1]);}
    }
    float best=WaveActiveMax(text);
    uint winner=WaveActiveMin(select(text==best,token,0xffffffffu));
    float other=asfloat(0xff800000u);
    float mass=0;
    uint index=0;
    for(uint j=p.start+lane;j<p.end;j+=32){
        float v=p.scores[j];
        if(v>other){other=v;index=j;}
        if(p.offset!=0)mass+=exp(v-best);
    }
    float peak=WaveActiveMax(other);
    uint second=WaveActiveMin(select(other==peak,index,0xffffffffu));
    float total=WaveActiveSum(mass);
    if(lane==0) {
        float result=isfinite(best)?float(winner):-1;
        if(p.offset!=0 && isfinite(peak) && (peak>best || total>1))result=float(second+p.offset);
        p.dst[0]=result;
        if(p.cols==2)p.dst[1]=isfinite(peak)?float(second):-1;
    }
}

// IndexTTS uses 8192 acoustic codes plus start and stop. One block per
// beam retains the penalized scores while extracting the shortlist.
groupshared float melScores[8194];
groupshared uint melSeen[257];

struct MelCandidatesParams {
    float* dst;
    float* logits;
    float* history;
    uint cols;
    uint steps;
    uint many;
    float penalty;
    uint limit;
    uint last_token;
}
[shader("compute")]
[numthreads(256,1,1)]
void melCandidates(uint row:SV_GroupID,uint lane:SV_GroupIndex,uniform MelCandidatesParams p) {
    float low=asfloat(0xff800000u);
    float high=low;
    for(uint i=lane;i<8194;i+=256) {
        float v=p.logits[row*8194+i];
        melScores[i]=v;
        high=isfinite(v)?max(high,v):-low;
    }
    bestLogit[lane]=high;
    if(p.many!=0 && lane==0){
        for(uint i=0;i<257;i++)melSeen[i]=0;
        melSeen[0]=2; melSeen[256]=1;
        for(uint i=0;i<p.steps;i++){
            uint token=uint(p.history[row*p.steps+i]);
            melSeen[token/32]|=1u<<(token%32);
        }
    }
    GroupMemoryBarrierWithGroupSync();
    for(uint stride=128;stride>0;stride>>=1){
        if(lane<stride)bestLogit[lane]=max(bestLogit[lane],bestLogit[lane+stride]);
        GroupMemoryBarrierWithGroupSync();
    }
    high=bestLogit[0];
    if(!isfinite(high)){if(lane==0)p.dst[row*p.cols]=asfloat(0x7fc00000u);return;}
    GroupMemoryBarrierWithGroupSync();
    float norm=0;
    if(p.many!=0){
        float sum=0;
        for(uint i=lane;i<8194;i+=256)sum+=exp(melScores[i]-high);
        norm=log(blockTotal<256>(lane,sum));
    }
    for(uint i=lane;i<8194;i+=256){
        float s=melScores[i];
        if(p.many!=0)s=(s-high)-norm;
        bool repeated;
        if(p.many!=0)repeated=(melSeen[i/32]&(1u<<(i%32)))!=0;
        else {
            // A single beam keeps its penalty mask in device memory across steps.
            if(i==p.last_token || i==1)p.history[i]=1;
            repeated=p.history[i]!=0;
        }
        if(repeated)s=s<0?s*p.penalty:s/p.penalty;
        melScores[i]=s;
        if(p.limit==0)p.dst[row*p.cols+i]=s;
    }
    if(p.limit==0)return;
    GroupMemoryBarrierWithGroupSync();
    for(uint k=0;k<p.limit;k++){
        float v=low;
        uint index=0;
        for(uint i=lane;i<8194;i+=256){
            float s=melScores[i];
            index=select(s>v,i,index);
            v=max(v,s);
        }
        blockWinner<256>(lane,v,index);
        if(lane==0){
            p.dst[row*p.cols+2*k]=float(bestIndex[0]);
            p.dst[row*p.cols+2*k+1]=bestLogit[0];
            melScores[bestIndex[0]]=low;
        }
        GroupMemoryBarrierWithGroupSync();
    }
}
