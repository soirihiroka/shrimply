struct SamRgbParams {
    float* dst;
    float* pixels;
    uint count;
}
// SAM2 receives unscaled, packed RGB8 frames from the proxy archive.
KERNEL(samRgb, SamRgbParams) {
    if(id>=p.count)return;
    uint channel=id%3;
    float value=float((asuint(p.pixels[id/4])>>(id%4*8))&255);
    float3 mean=float3(0.485,0.456,0.406),std=float3(0.229,0.224,0.225);
    p.dst[id]=(value-mean[channel]*255)/(std[channel]*255);
}

// Bicubic interpolation with PyTorch's -0.75 coefficient, align_corners=false.
float4 cubicWeights(float t) {
    float r=1-t;
    return float4(-0.75*r*r*t,1+t*t*(1.25*t-2.25),
                  1+r*r*(1.25*r-2.25),-0.75*t*t*r);
}

struct HieraPositionParams {
    float* dst;
    float* grid;
    float* window;
    uint count;
    uint cols;
    uint side;
    uint window_size;
}
KERNEL(hieraPosition, HieraPositionParams) {
    if(id>=p.count)return;
    uint c=id%p.cols, x=id/p.cols%256, y=id/p.cols/256;
    float2 xy=(float2(x,y)+0.5)*(float(p.side)/256)-0.5;
    int2 start=int2(floor(xy))-1;
    float4 wx=cubicWeights(frac(xy.x)),wy=cubicWeights(frac(xy.y));
    float pos=0;
    $for(i in Range(4)){
        int row=clamp(start.y+i,0,int(p.side)-1);
        float s=0;
        $for(j in Range(4)){
            int col=clamp(start.x+j,0,int(p.side)-1);
            s+=p.grid[(c*p.side+row)*p.side+col]*wx[j];
        }
        pos+=wy[i]*s;
    }
    p.dst[id]=pos+p.window[(c*p.window_size+y%p.window_size)*p.window_size+x%p.window_size];
}

struct HieraWindowsParams {
    float* dst;
    float* input;
    uint cols;
    uint side;
    uint window;
    uint padded;
    uint reverse;
}
// Convert between a square feature map and a zero-padded batch of windows.
KERNEL(hieraWindows, HieraWindowsParams) {
    uint ch=id%p.cols, r=id/p.cols;
    if(r>=p.padded*p.padded)return;
    uint side=p.side, window=p.window, padded=p.padded;
    uint x=r%window+r/(window*window)%(padded/window)*window;
    uint y=r/window%window+r/(padded*window)*window;
    uint j=(y*side+x)*p.cols+ch;
    if(p.reverse!=0){
        if(x<side && y<side)p.dst[j]=p.input[id];
    }else{
        p.dst[id]=(x<side && y<side)?p.input[j]:0.0;
    }
}

struct HieraPoolParams {
    float* dst;
    float* input;
    uint count;
    uint cols;
    uint width;
}
KERNEL(hieraPool, HieraPoolParams) {
    if(id>=p.count)return;
    uint row=id/p.cols;
    uint src=((row/(p.width/2))*2*p.width+row%(p.width/2)*2)*p.cols+id%p.cols;
    float a=max(p.input[src],p.input[src+p.cols]);
    src+=p.width*p.cols;
    p.dst[id]=max(a,max(p.input[src],p.input[src+p.cols]));
}

struct SamMaskParams {
    float* dst;
    float* input;
    uint count;
    uint binary;
}
KERNEL(samMask, SamMaskParams) {
    if(id>=p.count)return;
    float2 xy=(float2(id%1024,id/1024)+0.5)*0.25-0.5;
    int2 low=int2(floor(xy));
    int2 high=clamp(low+1,0,255);
    low=clamp(low,0,255);
    float2 t=frac(xy);
    float top=lerp(p.input[low.y*256+low.x],p.input[low.y*256+high.x],t.x);
    float bottom=lerp(p.input[high.y*256+low.x],p.input[high.y*256+high.x],t.x);
    float x=lerp(top,bottom,t.y);
    p.dst[id]=20*(p.binary!=0?float(x>0):sigmoid(x))-10;
}

struct HieraQkvParams {
    float* dst;
    float* projected;
    float* bias;
    uint count;
    uint cols;
    uint window;
    uint heads;
    uint rows;
}
// Pack a window's Q, K and V directly from a single projection for
// strided cuBLAS. On a transition only the query grid is subsampled.
KERNEL(hieraQkv, HieraQkvParams) {
    if(id>=p.count/4)return;
    uint channels=p.cols/4, headDim=channels/p.heads;
    uint total=p.count/4;
    uint kv=p.rows*channels, q=total-2*kv;
    uint kind=id<q?0:1+(id-q)/kv;
    uint i=kind==0?id:id-q-(kind-1)*kv;
    bool pool=kind==0 && q!=kv;
    uint width=pool?p.window/2:p.window;
    uint head=i/(headDim*width*width);
    uint token=i/headDim%(width*width);
    uint channel=(head%p.heads)*headDim+i%headDim+kind*channels;
    uint row=(head/p.heads)*p.window*p.window;
    row+=pool?(token/width*2*p.window+token%width*2):token;
    uint base=row*3*channels+channel;
    float4* src=(float4*)p.projected;
    float4 x=src[base];
    if(pool){
        uint next=base+3*p.window*channels;
        x=max(max(x,src[base+3*channels]),max(src[next],src[next+3*channels]));
    }
    ((float4*)p.dst)[id]=x+((float4*)p.bias)[channel];
}

struct HieraLinearParams {
    float* dst;
    float* input;
    float* bias;
    float* residual;
    uint count;
    uint cols;
    uint has_residual;
}
KERNEL(hieraLinear, HieraLinearParams) {
    if(id>=p.count/4)return;
    float4 x=((float4*)p.input)[id]+((float4*)p.bias)[id%(p.cols/4)];
    if(p.has_residual==0){
        $for(i in Range(4)) x[i]=gelu(x[i]);
    }else{
        x+=((float4*)p.residual)[id];
    }
    ((float4*)p.dst)[id]=x;
}

// Multi-point seeds may replace an unstable mask, but keep the original
// pointer token. Tracking frames use the highest-IoU token for both.
groupshared uint2 maskAreas[4];

struct SamChoiceParams {
    float* dst;
    float* scores;
    float* primary;
    uint has_primary;
}
KERNEL(samChoice, SamChoiceParams) {
    uint2 area=0;
    if(p.has_primary!=0) {
        for(uint i=id;i<256*256;i+=128) {
            float v=p.primary[i];
            area+=uint2(v>0.05,v> -0.05);
        }
        uint inner=WaveActiveSum(area.x);
        uint outer=WaveActiveSum(area.y);
        if(id%32==0)maskAreas[id/32]=uint2(inner,outer);
        GroupMemoryBarrierWithGroupSync();
    }
    if(id==0){
        uint best=1;
        for(uint i=2;i<4;i++)if(p.scores[i]>p.scores[best])best=i;
        bool primary=false;
        if(p.has_primary!=0){
            area=maskAreas[0]+maskAreas[1]+maskAreas[2]+maskAreas[3];
            primary=area.x>=0.98*area.y;
        }
        p.dst[0]=primary?0:float(p.has_primary==0?best-1:best);
        p.dst[1]=p.has_primary!=0?0:float(best);
    }
}

struct SamVisibilityParams {
    float* dst;
    float* input;
    float* score;
    float* absent;
    uint count;
    uint cols;
    uint mode;
}
KERNEL(samVisibility, SamVisibilityParams) {
    if(id>=p.count)return;
    float v=p.input[id];
    if(p.score[0]<=0) v=p.mode==0?-1024:(p.mode==1?p.absent[id]:v+p.absent[id%p.cols]);
    p.dst[id]=v;
}

struct SamPackParams {
    float* dst;
    float* logits;
    uint words;
}
// Pack four signed mask pixels per word. A validity flag per wave lets
// Rust reject non-finite masks without a second device synchronization.
KERNEL(samPack, SamPackParams) {
    uint bits=0;
    bool valid=true;
    $for(i in Range(4)){
        float x=p.logits[4*id+i];
        valid=valid&&isfinite(x);
        float scaled=clamp(x*16,-128.,127.);
        int lo=int(floor(scaled));
        float part=scaled-float(lo);
        int value=lo+int(part>0.5 || (part==0.5 && (lo&1)!=0));
        bits|=(uint(value)&255)<<(8*i);
    }
    p.dst[id]=asfloat(bits);
    bool ok=WaveActiveAllTrue(valid);
    if(id%32==0)p.dst[p.words+id/32]=float(ok);
}

struct SamPointerTimeParams {
    float* dst;
    uint count;
    uint age;
    uint limit;
}
KERNEL(samPointerTime, SamPointerTimeParams) {
    if(id>=p.count)return;
    uint row=id/256, col=id%256;
    float time=float(row==0?p.age:row)/float(p.limit);
    float phase=time*pow(10000.,-float((col%128)/2)/64.);
    p.dst[id]=col<128?sin(phase):cos(phase);
}
