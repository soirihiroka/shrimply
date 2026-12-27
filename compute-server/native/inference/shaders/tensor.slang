float erf(float x) { float t=1.0/(1.0+0.3275911*abs(x));return sign(x)*(1.0-(((((1.061405429*t-1.453152027)*t)+1.421413741)*t-0.284496736)*t+0.254829592)*t*exp(-x*x));}
float gelu(float x){return 0.5*x*(1.0+erf(x*0.7071067811865476));}
float sigmoid(float x) {return 1.0/(1.0+exp(-x));}
enum Activation : uint {
    AddScaled, Multiply, Silu, GeluNew, Relu, Sigmoid, Mish, Scale, Standardize, Swiglu, Clamp, Half, Bfloat, Gelu, Identity, Elu, Tanh
}
float rounded(float x, Activation op) {
    if(op==Activation::Half)return f16tof32(f32tof16(x));
    if(op==Activation::Bfloat)return asfloat(bf16(x)<<16);
    return x;
}
struct ElementParams {
    float* dst;
    float* x;
    float* y;
    float* z;
    uint n;
    uint period;
    Activation op;
    float scale;
}
[shader("compute")]
[numthreads(128,1,1)]
void element(uint id:SV_DispatchThreadID, uniform ElementParams p) {
    if(id>=p.n)return;
    float x=p.x[id];
    float y=p.period==0?0:p.y[id%p.period];
    switch(p.op) {
    case Activation::AddScaled: x+=p.scale*y;break;
    case Activation::Multiply: x*=y;break;
    case Activation::Silu: x=x*sigmoid(x);break;
    case Activation::GeluNew: x=x*0.5*(1+tanh(0.7978845608028654*(x+0.044715*x*x*x)));break;
    case Activation::Relu: x=max(0.0,x);break;
    case Activation::Sigmoid: x=sigmoid(x);break;
    case Activation::Mish: x=x*tanh(log(1.0+exp(min(x,40.0))));break;
    case Activation::Scale: x=x*p.scale;break;
    case Activation::Standardize: x=(x-y)/p.z[id%p.period];break;
    case Activation::Swiglu: x=x*sigmoid(x)*y;break;
    case Activation::Clamp: x=clamp(x,-1.0,1.0);break;
    case Activation::Half:
    case Activation::Bfloat:
    case Activation::Identity: x=rounded(x,p.op);break;
    case Activation::Elu: x=x>0?x:exp(x)-1;break;
    case Activation::Tanh: x=tanh(x);break;
    case Activation::Gelu: x=gelu(x);break;
    }
    p.dst[id]=x;
}
// One warp selects a row per group. The input norm is common to all candidates.
struct NearestParams {
    float* dst;
    float* query;
    float* keys;
    float* values;
    uint features;
    uint width;
    uint ends[8];
}
[shader("compute")]
[numthreads(32,1,1)]
void nearestRows(uint group:SV_GroupID, uint lane:SV_GroupIndex, uniform NearestParams p) {
    uint first=group==0?0:p.ends[group-1];
    uint best=first;
    float score=-3.402823466e38;
    for(uint i=first;i<p.ends[group];i++) {
        float product=0, norm=0;
        for(uint j=lane;j<p.features;j+=32) {
            float key=p.keys[i*p.features+j];
            product+=p.query[j]*key;
            norm+=key*key;
        }
        float similarity=WaveActiveSum(product)/max(sqrt(WaveActiveSum(norm)),1e-8);
        if(similarity>score) { score=similarity; best=i; }
    }
    for(uint j=lane;j<p.width;j+=32)
        p.dst[group*p.width+j]=p.values[best*p.width+j];
}
struct BlendParams {
    float* dst;
    float* base;
    float* rows;
    uint width;
    float residual;
    float weights[8];
    Activation rounding;
}
[shader("compute")]
[numthreads(128,1,1)]
void blendRows(uint id:SV_DispatchThreadID, uniform BlendParams p) {
    if(id>=p.width)return;
    float x=0;
    // Match eager's rounding between multiply and add without materializing intermediates.
    $for(i in Range(8)) {
        if(p.weights[i]!=0) {
            float term=rounded(p.weights[i]*p.rows[i*p.width+id],p.rounding);
            x=rounded(x+term,p.rounding);
        }
    }
    p.dst[id]=x+rounded(p.residual*rounded(p.base[id],p.rounding),p.rounding);
}

struct GateParams {
    float* dst;
    float* input;
    float* condition;
    uint count;
    uint cols;
    uint mode;
    uint repeat_rows;
    uint condition_cols;
    uint offset;
}
KERNEL(gate, GateParams) {
    if(id>=p.count)return;
    uint i=id/p.cols*p.cols*2+id%p.cols;
    float a=p.input[i],b=p.input[i+p.cols];
    if(p.mode==2){
        uint j=(id/(p.repeat_rows*p.cols))*p.condition_cols+p.offset+id%p.cols;
        a=tanh(a+p.condition[j]);b+=p.condition[j+p.cols];
    }
    p.dst[id]=p.mode==1?a*0.5*b*(1.0+erf(b*0.7071067811865476)):a*sigmoid(b);
}

struct JoinColsParams {
    float* dst;
    float* left;
    float* right;
    uint count;
    uint cols;
    uint left_cols;
    uint right_cols;
    uint left_rows;
    uint right_rows;
}
KERNEL(joinCols, JoinColsParams) {
    if(id>=p.count)return;
    uint row=id/p.cols,col=id%p.cols;
    p.dst[id]=col<p.left_cols?p.left[(row%p.left_rows)*p.left_cols+col]:p.right[(row%p.right_rows)*p.right_cols+col-p.left_cols];
}

struct StridedParams {
    float* dst;
    float* input;
    uint count;
    uint cols;
    float scale_factor;
    uint stride;
    uint offset;
    uint source_rows;
}
KERNEL(strided, StridedParams) {
    if(id>=p.count)return;
    uint r=id/p.cols;
    // PyTorch nearest interpolation rounds the scale to float before multiplying.
    if(p.source_rows!=0)r=min(uint(float(r)*p.scale_factor),p.source_rows-1);
    p.dst[id]=p.input[r*p.stride+p.offset+id%p.cols];
}

struct GatherParams {
    float* dst;
    float* table;
    float* indices;
    uint count;
    uint cols;
    uint rows;
}
KERNEL(gather, GatherParams) {
    if(id>=p.count)return;
    uint row=uint(p.indices[id/p.cols]);
    p.dst[id]=p.table[min(row,p.rows-1)*p.cols+id%p.cols];
}

struct RowNormParams {
    float* dst;
    float* input;
    float* weights;
    float* bias;
    float* modulation;
    uint count;
    uint cols;
    uint group_size;
    uint rms;
    float epsilon;
    uint has_weight;
    uint has_bias;
    uint rows_per_group;
    uint final_layer;
}
KERNEL(rowNorm, RowNormParams) {
    uint row=id/32,lane=id%32,dim=p.group_size;
    if(row>=p.count/dim)return;
    uint base=row*dim;
    // Keep one decoder row in registers across both reductions.
    if(dim==1280 && p.cols==dim && p.rows_per_group==0 && p.rms==0 && p.has_weight!=0 && p.has_bias!=0){
        float values[40];
        float mean=0;
        $for(i in Range(40)) {
            values[i]=p.input[base+i*32+lane];
            mean+=values[i];
        }
        mean=WaveActiveSum(mean)/1280.0;
        float variance=0;
        $for(i in Range(40)) {
            values[i]-=mean;
            variance+=values[i]*values[i];
        }
        float factor=rsqrt(WaveActiveSum(variance)/1280.0+p.epsilon);
        $for(i in Range(40)) {
            uint c=i*32+lane;
            p.dst[base+c]=(values[i]*factor)*p.weights[c]+p.bias[c];
        }
        return;
    }
    float sum=0;
    if(p.rms==0){
        for(uint i=lane;i<dim;i+=32)sum+=p.input[base+i];
        sum=WaveActiveSum(sum)/float(dim);
    }
    float sq=0;
    for(uint i=lane;i<dim;i+=32){float v=p.input[base+i]-sum;sq+=v*v;}
    float inv=rsqrt(WaveActiveSum(sq)/float(dim)+p.epsilon);
    for(uint i=lane;i<dim;i+=32){
        uint j=base+i, col=j%p.cols;
        float x=(p.input[j]-sum)*inv;
        if(p.has_weight!=0)x*=p.weights[col];
        if(p.has_bias!=0)x+=p.bias[col];
        if(p.rows_per_group!=0){
            uint off=(j/(p.rows_per_group*p.cols))*p.cols*2+col;
            x=p.final_layer==0?x*p.modulation[off]+p.modulation[off+p.cols]:x*(1.0+p.modulation[off+p.cols])+p.modulation[off];
        }
        p.dst[j]=x;
    }
}

struct SwapAxesParams {
    float* dst;
    float* input;
    uint count;
    uint first;
    uint second;
    uint inner;
}
KERNEL(swapAxes, SwapAxesParams) {
    if(id>=p.count)return;
    uint offset=id%(p.first*p.second*p.inner);
    p.dst[id]=p.input[id-offset+(offset/p.inner%p.first*p.second+offset/(p.first*p.inner))*p.inner+offset%p.inner];
}

struct BatchNormParams {
    float* dst;
    float* input;
    float* mean;
    float* variance;
    float* scale;
    float* bias;
    float* residual;
    uint count;
    uint cols;
    uint affine;
    uint mode;
}
// Reuse normalization parameters across four spatial positions.
KERNEL(batchNorm, BatchNormParams) {
    uint c=id%p.cols, base=(id/p.cols)*4*p.cols+c;
    if(base>=p.count)return;
    float mean=p.mean[c], inv=rsqrt(p.variance[c]+1e-5);
    float scale=p.affine!=0?p.scale[c]:1, bias=p.affine!=0?p.bias[c]:0;
    $for(i in Range(4)) {
        uint j=base+i*p.cols;
        if(j<p.count){
            float x=(p.input[j]-mean)*inv;
            if(p.affine!=0)x=x*scale+bias;
            switch(p.mode){
            case 1:x=max(x,0.0);break;
            case 2:x=gelu(x);break;
            case 3:x=x*sigmoid(x);break;
            case 4:x+=p.residual[j];break;
            }
            p.dst[j]=x;
        }
    }
}

struct ChannelStatsParams {
    float* dst;
    float* input;
    uint count;
    uint cols;
    uint rows;
    uint window;
}
KERNEL(channelStats, ChannelStatsParams) {
    if(id>=p.count)return;
    uint c=id%p.cols;
    float s=0;
    for(uint r=0;r<p.rows;r++)s+=p.input[r*p.cols+c];
    float mean=s/float(p.rows);
    if(p.window==0){
        if(id<p.cols){p.dst[id]=mean;return;}
        s=0;
        for(uint i=0;i<p.rows;i++){float t=p.input[i*p.cols+c]-mean;s+=t*t;}
        p.dst[id]=sqrt(s/float(p.rows-1));
    }else{
        uint start=(id/p.cols)*p.window,end=min(p.rows,start+p.window);
        s=0;
        for(uint j=start;j<end;j++)s+=p.input[j*p.cols+c];
        p.dst[id]=mean+s/float(end-start);
    }
}

struct RepeatRowsParams {
    float* dst;
    float* input;
    uint count;
    uint cols;
    uint window;
}
KERNEL(repeatRows, RepeatRowsParams) {
    if(id>=p.count)return;
    p.dst[id]=p.input[id/p.cols/p.window*p.cols+id%p.cols];
}

// Both formats store two coefficients per 32-bit slot. cuBLAS consumes
// these buffers directly and accumulates into FP32.
uint bf16(float value) {
    uint bits=asuint(value);
    return (bits+0x7fffu+((bits>>16)&1u))>>16;
}

struct ThreeBeamParams {
    float* dst;
    float* input;
    float* weights;
    uint cols;
    uint packed_cols;
}
// One warp reuses each weight row across three active decoder beams.
KERNEL(threeBeam, ThreeBeamParams) {
    uint row=id/32, lane=id%32;
    if(row>=p.cols)return;
    float3 acc=0;
    [unroll(4)] for(uint j=lane;j<p.packed_cols;j+=32) {
        uint bits=asuint(p.weights[row*p.packed_cols+j]);
        float lo=f16tof32(bits),hi=f16tof32(bits>>16);
        $for(b in Range(3)) {
            uint v=asuint(p.input[b*p.packed_cols+j]);
            acc[b]+=lo*f16tof32(v);
            acc[b]+=hi*f16tof32(v>>16);
        }
    }
    $for(b in Range(3)) {
        float value=WaveActiveSum(acc[b]);
        if(lane==0)p.dst[b*p.cols+row]=value;
    }
}

struct ExpandHalfParams {
    float* dst;
    float* input;
    uint count;
    uint bfloat;
}
// Expand safetensor coefficients on-device, two per 32-bit word.
KERNEL(expandHalf, ExpandHalfParams) {
    if(id>=p.count)return;
    uint bits=asuint(p.input[id/2])>>(16*(id%2));
    p.dst[id]=p.bfloat!=0?asfloat(bits<<16):f16tof32(bits);
}

struct PackHalfParams {
    float* dst;
    float* input;
    uint count;
    uint bfloat;
}
KERNEL(packHalf, PackHalfParams) {
    if(id>=p.count)return;
    float a=p.input[id*2],b=p.input[id*2+1];
    uint2 pair=p.bfloat!=0?uint2(bf16(a),bf16(b)):uint2(f32tof16(a),f32tof16(b));
    p.dst[id]=asfloat(pair.x | (pair.y<<16));
}
