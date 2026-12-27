struct VggtRotaryParams {
    float* dst;
    float* input;
    float* rotation;
    uint count;
    uint cols;
    uint length;
}
// VGGT rotates the two halves of each spatial axis, with the five
// non-spatial tokens left at position zero in every frame.
KERNEL(vggtRotary, VggtRotaryParams) {
    if(id>=p.count)return;
    uint c=id%64;
    uint i=(id/p.cols%p.length)*64+(c/32)*32+c%16;
    p.dst[id]=p.input[id]*p.rotation[i]+(c%32<16?-p.input[id^16]:p.input[id^16])*p.rotation[i+16];
}

struct VggtGridParams {
    float* dst;
    float* input;
    uint count;
    uint cols;
    uint width;
    uint height;
    float span_x;
    float span_y;
}
KERNEL(vggtGrid, VggtGridParams) {
    if(id>=p.count)return;
    uint c=id%p.cols, r=id/p.cols;
    uint bands=p.cols/4;
    float2 xy=(float2(r%p.width,r/p.width)+0.5)*2/float2(p.width,p.height)-1;
    // The depth head fixes the input aspect even for rounded feature sizes.
    float pos=c<2*bands?xy.x*p.span_x:xy.y*p.span_y;
    float angle=pos*pow(100.0,-float(c%bands)/bands);
    p.dst[id]=p.input[id]+0.1*(c/bands%2==0?sin(angle):cos(angle));
}

struct BilinearCornersParams {
    float* dst;
    float* input;
    uint count;
    uint cols;
    uint width;
    uint height;
    uint src_width;
    uint src_height;
}
KERNEL(bilinearCorners, BilinearCornersParams) {
    if(id>=p.count)return;
    uint c=id%p.cols, r=id/p.cols;
    float2 xy=float2(r%p.width,r/p.width)*float2(p.src_width-1,p.src_height-1)/max(float2(p.width-1,p.height-1),1.);
    uint2 lo=uint2(xy),hi=min(lo+1,uint2(p.src_width-1,p.src_height-1));
    float2 t=frac(xy);
    float a=lerp(p.input[(lo.y*p.src_width+lo.x)*p.cols+c],p.input[(lo.y*p.src_width+hi.x)*p.cols+c],t.x);
    float b=lerp(p.input[(hi.y*p.src_width+lo.x)*p.cols+c],p.input[(hi.y*p.src_width+hi.x)*p.cols+c],t.x);
    p.dst[id]=lerp(a,b,t.y);
}

struct MatchMaxParams {
    float* dst;
    float* mean;
    uint elements;
    uint count;
}
// The first half contains self-match probabilities. Reduce each row to
// its normalization factor before scanning the second image by column.
KERNEL(matchMax, MatchMaxParams) {
    uint row=id/32;
    if(row>=p.elements)return;
    float high=0;
    for(uint i=id%32;i<p.count;i+=32)high=max(high,p.mean[row*p.count*2+i]);
    high=WaveActiveMax(high);
    if(id%32==0)p.dst[row]=high+1e-8;
}

struct MatchRatiosParams {
    float* dst;
    float* mean;
    float* norm;
    uint count;
    uint rows;
}
KERNEL(matchRatios, MatchRatiosParams) {
    if(id>=p.count)return;
    float largest=0;
    for(uint r=0;r<p.rows;r++)largest=max(largest,p.mean[(2*r+1)*p.count+id]/p.norm[r]);
    p.dst[id]=largest;
}
