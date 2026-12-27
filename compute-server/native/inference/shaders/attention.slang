struct RotaryParams {
    float* dst;
    float* input;
    float* rotation;
    uint count;
    uint cols;
    uint head_width;
    uint length;
    uint position;
    uint mode;
}
KERNEL(rotary, RotaryParams) {
    if(id>=p.count)return;
    uint i=id%p.head_width;
    uint j=(id/p.cols%p.length+p.position)*p.head_width;
    if(p.mode==0){
        j+=i&~1u;
        p.dst[id]=p.input[id]*p.rotation[j]+(i%2==0?-1.0:1.0)*p.input[id^1]*p.rotation[j+1];
    }else{
        uint halfDim=p.head_width/2;
        uint offset=i%halfDim;
        uint start=id-i+offset;
        float theta=float(id/p.cols+p.position)*pow(p.mode==2?10000.0:1000000.0,-float(offset)/float(halfDim));
        p.dst[id]=p.input[id]*cos(theta)+(i<halfDim?-p.input[start+halfDim]:p.input[start])*sin(theta);
    }
}

struct AttentionParams {
    float* dst;
    float* query;
    float* keys;
    float* values;
    float* distance;
    float* biases;
    float* indices;
    uint count;
    uint cols;
    uint heads;
    uint query_length;
    uint key_length;
    uint position;
    uint kv_heads;
    uint causal;
    uint relative;
    uint indexed;
    uint window;
}
// Each warp keeps a query and its online-softmax accumulator in registers.
// Tile over keys without writing a sequence-by-sequence attention matrix.
KERNEL(attention, AttentionParams) {
    uint qid=id/32,lane=id%32,hd=p.cols/p.heads;
    uint r=qid/p.heads,head=qid%p.heads;
    if(r>=p.count/p.cols)return;
    uint batch=r/p.query_length, pos=r%p.query_length+p.position;
    uint kvHead=head/(p.heads/p.kv_heads);
    uint count=p.causal!=0?min(pos+1,p.key_length):p.key_length;
    float q[4],acc[4];
    [unroll] for(uint j=0;j<4;j++){
        uint col=j*32+lane;
        q[j]=col<hd?p.query[qid*hd+col]:0;
        acc[j]=0;
    }
    float m=-3.402823e38,den=0;
    uint first=p.window!=0&&p.window<count?count-p.window:0;
    for(uint t=first;t<count;t++){
        uint row=batch*p.key_length+t;
        if(p.indexed!=0)row=uint(p.indices[row]);
        uint start=(row*p.kv_heads+kvHead)*hd;
        float s=0;
        [unroll] for(uint j=0;j<4;j++){
            uint col=j*32+lane;
            if(col<hd){
                float key=p.keys[start+col];
                if(p.relative==1)key+=p.distance[(clamp(int(t)-int(pos),-64,8)+64)*hd+col];
                if(p.relative>=2){
                    uint b=head*hd+col;
                    uint rel=p.relative==3?p.key_length-1-pos+t:t;
                    s+=(q[j]+p.biases[b])*key+(q[j]+p.biases[p.cols+b])*p.distance[rel*p.cols+b];
                }else s+=q[j]*key;
            }
        }
        s=WaveActiveSum(s)*rsqrt(float(hd));
        float next=max(m,s),a=exp(m-next),b=exp(s-next);
        den=den*a+b;
        [unroll] for(uint j=0;j<4;j++){
            uint col=j*32+lane;
            if(col<hd)acc[j]=acc[j]*a+p.values[start+col]*b;
        }
        m=next;
    }
    [unroll] for(uint j=0;j<4;j++)if(j*32+lane<hd)p.dst[qid*hd+j*32+lane]=acc[j]/den;
}

// 32x32 online block softmax for the acoustic transformer. Reuse each K/V
// tile across 32 queries. Padding the head stride avoids shared bank conflicts.
groupshared float tileQ[32][65];
groupshared float tileK[32][65];
groupshared float tileV[32][65];
groupshared float tileP[32][33];
groupshared float tileMax[32],tileSum[32],tileScale[32];

struct Flash64Params {
    float* dst;
    float* query;
    float* keys;
    float* values;
    uint cols;
    uint heads;
    uint length;
}
KERNEL(flash64, Flash64Params) {
    uint tid=id%128, lane=tid%32, warp=tid/32;
    uint block=id/128,head=block%p.heads;
    uint tiles=(p.length+31)/32, batch=block/p.heads/tiles;
    uint first=block/p.heads%tiles*32;
    uint base=batch*p.length*p.cols+head*64;
    if(tid<32){tileMax[tid]=-3.402823e38;tileSum[tid]=0;}
    [unroll] for(uint i=0;i<16;i++){
        uint r=tid/64+i*2,c=tid%64;
        tileQ[r][c]=first+r<p.length?p.query[base+(first+r)*p.cols+c]:0;
    }
    float acc[2][8];
    [unroll] for(uint i=0;i<2;i++) [unroll] for(uint j=0;j<8;j++)acc[i][j]=0;
    uint row=warp*8+lane/8,col=lane%8;
    for(uint t=0;t<p.length;t+=32){
        [unroll] for(uint i=0;i<16;i++){
            uint r=tid/64+i*2,c=tid%64;
            tileK[r][c]=t+r<p.length?p.keys[base+(t+r)*p.cols+c]:0;
            tileV[r][c]=t+r<p.length?p.values[base+(t+r)*p.cols+c]:0;
        }
        GroupMemoryBarrierWithGroupSync();
        float scores[2][4];
        [unroll] for(uint i=0;i<2;i++) [unroll] for(uint j=0;j<4;j++)scores[i][j]=0;
        [unroll] for(uint k=0;k<64;k++){
            [unroll] for(uint i=0;i<2;i++) [unroll] for(uint j=0;j<4;j++)
                scores[i][j]+=tileQ[row+4*i][k]*tileK[col+8*j][k];
        }
        [unroll] for(uint i=0;i<2;i++) [unroll] for(uint j=0;j<4;j++)
            tileP[row+4*i][col+8*j]=scores[i][j]*0.125;
        GroupMemoryBarrierWithGroupSync();
        [unroll] for(uint i=0;i<8;i++){
            uint r=warp+4*i;
            float s=t+lane<p.length?tileP[r][lane]:-3.402823e38;
            float old=tileMax[r],next=max(old,WaveActiveMax(s));
            float scale=exp(old-next);
            float prob=exp(s-next);
            float sum=WaveActiveSum(prob);
            if(lane==0){tileScale[r]=scale;tileMax[r]=next;tileSum[r]=tileSum[r]*scale+sum;}
            tileP[r][lane]=prob;
        }
        GroupMemoryBarrierWithGroupSync();
        [unroll] for(uint i=0;i<2;i++) [unroll] for(uint j=0;j<8;j++)
            acc[i][j]*=tileScale[row+i*4];
        [unroll] for(uint k=0;k<32;k++) [unroll] for(uint i=0;i<2;i++) [unroll] for(uint j=0;j<8;j++)
            acc[i][j]+=tileP[row+4*i][k]*tileV[k][col+8*j];
        GroupMemoryBarrierWithGroupSync();
    }
    [unroll] for(uint i=0;i<2;i++)if(first+row+i*4<p.length){
        [unroll] for(uint j=0;j<8;j++)
            p.dst[base+(first+row+i*4)*p.cols+col+j*8]=acc[i][j]/tileSum[row+i*4];
    }
}
// Large attention matrices have too few rows per tile for one warp per row.
// Retain the logits in registers and combine warp reductions within the block.
// Keep all lanes active through both wave reductions. Divergent control
// flow can restrict the wave mask in the generated CUDA code.
groupshared float rowMaxima[1024], rowSums[1024];

struct SoftmaxParams {
    float* dst;
    float* logits;
    uint count;
    uint cols;
}
void blockSoftmax<let Threads : int, let Items : int>(uint id, SoftmaxParams p) {
    uint lane=id%Threads, base=(id/Threads)*p.cols;
    float logits[Items];
    float high=-3.402823e38;
    [unroll] for(uint i=0;i<Items;i++) {
        uint j=i*Threads+lane;
        logits[i]=select(j<p.cols,p.logits[base+min(j,p.cols-1)],-3.402823e38);
        high=max(high,logits[i]);
    }
    high=WaveActiveMax(high);
    uint peer=(lane%(Threads/32))*32+lane%32;
    if(Threads>32) {
        rowMaxima[lane]=high;
        GroupMemoryBarrierWithGroupSync();
        high=WaveActiveMax(select(lane%32<Threads/32,rowMaxima[peer],-3.402823e38));
    }
    float total=0;
    [unroll] for(uint i=0;i<Items;i++) {
        logits[i]=exp(logits[i]-high);
        total+=logits[i];
    }
    total=WaveActiveSum(total);
    if(Threads>32) {
        rowSums[lane]=total;
        GroupMemoryBarrierWithGroupSync();
        total=WaveActiveSum(select(lane%32<Threads/32,rowSums[peer],0.0));
    }
    float inv=1.0/total;
    [unroll] for(uint i=0;i<Items;i++) {
        uint j=i*Threads+lane;
        if(j<p.cols)p.dst[base+j]=logits[i]*inv;
    }
}
[shader("compute")] [numthreads(256,1,1)]
void softmax4k(uint id:SV_DispatchThreadID, uniform SoftmaxParams p) {blockSoftmax<256,16>(id,p);}
[shader("compute")] [numthreads(512,1,1)]
void softmax16k(uint id:SV_DispatchThreadID, uniform SoftmaxParams p) {blockSoftmax<512,32>(id,p);}
[shader("compute")] [numthreads(1024,1,1)]
void softmax32k(uint id:SV_DispatchThreadID, uniform SoftmaxParams p) {blockSoftmax<1024,32>(id,p);}
KERNEL(shortSoftmax, SoftmaxParams) {
    uint row=id/32;
    if(row>=p.count/p.cols)return;
    if(p.cols<=64)blockSoftmax<32,2>(id,p);
    else blockSoftmax<32,8>(id,p);
}
KERNEL(softmax, SoftmaxParams) {
    uint row=id/32,lane=id%32;
    if(row>=p.count/p.cols)return;
    uint off=row*p.cols;
    if(p.cols<=1024) {
        blockSoftmax<32,32>(id,p);
        return;
    }
    float m=-3.402823e38;
    for(uint i=lane;i<p.cols;i+=32)m=max(m,p.logits[off+i]);
    m=WaveActiveMax(m);
    float total=0;
    for(uint i=lane;i<p.cols;i+=32)total+=exp(p.logits[off+i]-m);
    total=1.0/WaveActiveSum(total);
    for(uint i=lane;i<p.cols;i+=32)p.dst[off+i]=total*exp(p.logits[off+i]-m);
}

struct PackRotaryParams {
    float* dst;
    float* qkv;
    float* rotation;
    uint count;
    uint length;
    uint heads;
}
// GEMM produces [batch,time,3,heads,64]. Pack and rotate Q/K directly
// into three contiguous, head-major operands for strided batched SGEMM.
KERNEL(packRotary, PackRotaryParams) {
    if(id>=p.count)return;
    uint size=p.count/3, kind=id/size, i=id%size;
    uint t=i/64%p.length,head=i/(64*p.length),lane=i%64;
    uint j=((head/p.heads*p.length+t)*3*p.heads+kind*p.heads+head%p.heads)*64+lane;
    float x=p.qkv[j];
    if(kind<2){
        uint k=t*64+(lane&~1u);
        x=x*p.rotation[k]+(lane%2==0?-1.:1.)*p.qkv[j^1]*p.rotation[k+1];
    }
    p.dst[id]=x;
}

// Each wave reduces a disjoint subset of the key cache. Merge the partial
// online softmax values at their common maximum once per head.
groupshared float2 partialValues[8][32];
groupshared float2 partialNorm[8];
[shader("compute")]
[numthreads(256,1,1)]
void decode64(uint qid:SV_GroupID, uint thread:SV_GroupIndex, uniform AttentionParams p){
    uint lane=thread%32, part=thread/32;
    uint q=qid*64+lane, head=qid%p.heads;
    float2 query=float2(p.query[q],p.query[q+32]);
    float2 acc=0;
    float maximum=-3.402823e38,total=0;
    for(uint t=part;t<p.key_length;t+=8){
        uint row=p.indexed!=0?uint(p.indices[(qid/p.heads)*p.key_length+t]):t;
        uint k=(row*p.heads+head)*64+lane;
        float score=WaveActiveSum(dot(query,float2(p.keys[k],p.keys[k+32])))*0.125;
        float next=max(maximum,score);
        float a=exp(maximum-next),b=exp(score-next);
        total=total*a+b;
        acc=acc*a+float2(p.values[k],p.values[k+32])*b;
        maximum=next;
    }
    partialValues[part][lane]=acc;
    if(lane==0)partialNorm[part]=float2(maximum,total);
    GroupMemoryBarrierWithGroupSync();
    if(part!=0)return;
    maximum=partialNorm[0].x;
    $for(i in Range(1,8))maximum=max(maximum,partialNorm[i].x);
    acc=0;
    total=0;
    $for(i in Range(8)){
        float scale=exp(partialNorm[i].x-maximum);
        total+=partialNorm[i].y*scale;
        acc+=partialValues[i][lane]*scale;
    }
    p.dst[q]=acc.x/total;
    p.dst[q+32]=acc.y/total;
}
