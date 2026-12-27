struct ImageDepthwiseParams {
    float* dst;
    float* input;
    float* weights;
    float* bias;
    uint count;
    uint cols;
    uint width;
    uint height;
    uint stride_y;
    uint stride_x;
    uint kernel_height;
    uint kernel_width;
    uint has_bias;
    uint centered;
}
// Batch-major NHWC. Stem convolutions with even kernels pad right/bottom.
KERNEL(imageDepthwise, ImageDepthwiseParams) {
    if(id>=p.count)return;
    uint r=id/p.cols,ch=id%p.cols;
    uint w=(p.width+p.stride_x-1)/p.stride_x,h=(p.height+p.stride_y-1)/p.stride_y;
    int row=int(r/w%h*p.stride_y)-int(p.centered*p.kernel_height/2),col=int(r%w*p.stride_x)-int(p.centered*p.kernel_width/2);
    uint base=r/(w*h)*p.width*p.height;
    float sum=p.has_bias!=0?p.bias[ch]:0;
    for(uint i=0;i<p.kernel_height;i++)for(uint j=0;j<p.kernel_width;j++){
        int y=row+int(i),x=col+int(j);
        if(y>=0&&y<int(p.height)&&x>=0&&x<int(p.width))
            sum+=p.input[(base+y*p.width+x)*p.cols+ch]*p.weights[(i*p.kernel_width+j)*p.cols+ch];
    }
    p.dst[id]=sum;
}

struct Pool2dParams {
    float* dst;
    float* input;
    uint count;
    uint cols;
    uint width;
    uint height;
    uint average;
}
KERNEL(pool2d, Pool2dParams) {
    if(id>=p.count)return;
    uint r=id/p.cols,c=id%p.cols;
    bool avg=p.average!=0;
    uint w=avg?p.width/2:p.width,h=avg?p.height/3:p.height;
    uint x=r%w*(avg?2:1),y=(r/w%h)*(avg?3:1);
    uint base=r/(w*h)*p.width*p.height;
    float z=0;
    for(uint i=0;i<(avg?3:2);i++) for(uint j=0;j<2;j++){
        if(y+i>=p.height||x+j>=p.width)continue;
        float value=p.input[(base+(y+i)*p.width+x+j)*p.cols+c];
        z=avg?z+value:max(z,value);
    }
    p.dst[id]=avg?z/6.0:z;
}

struct ImagePartialSumParams {
    float* dst;
    float* input;
    uint count;
    uint cols;
    uint area;
    uint tiles;
    uint tile_size;
}
// Reduce large feature maps in contiguous NHWC tiles. The second pass
// reduces only the partial sums for each image and channel.
KERNEL(imagePartialSum, ImagePartialSumParams) {
    if(id>=p.count)return;
    uint tile=id/p.cols;
    uint begin=tile%p.tiles*p.tile_size;
    uint base=tile/p.tiles*p.area*p.cols+id%p.cols;
    float sum=0;
    for(uint j=begin;j<min(begin+p.tile_size,p.area);j++)sum+=p.input[base+j*p.cols];
    p.dst[id]=sum;
}

struct ImageMeanParams {
    float* dst;
    float* input;
    uint count;
    uint cols;
    uint rows;
    uint area;
}
KERNEL(imageMean, ImageMeanParams) {
    uint row=id/32,lane=id%32;
    if(row>=p.count)return;
    uint start=row/p.cols*p.rows*p.cols+row%p.cols;
    float sum=0;
    for(uint j=lane;j<p.rows;j+=32)sum+=p.input[start+j*p.cols];
    sum=WaveActiveSum(sum);
    if(lane==0)p.dst[row]=sum/float(p.area);
}

struct ExciteParams {
    float* dst;
    float* input;
    float* scale;
    uint count;
    uint cols;
    uint rows;
    uint residual;
}
KERNEL(excite, ExciteParams) {
    if(id>=p.count)return;
    float s=p.scale[id/(p.rows*p.cols)*p.cols+id%p.cols];
    p.dst[id]=p.input[id]*(p.residual!=0?1+clamp(0.2*s+0.5,0.,1.):clamp(s/6.0+0.5,0.,1.));
}

struct Nearest2dParams {
    float* dst;
    float* input;
    uint count;
    uint cols;
    uint width;
    uint scale;
}
KERNEL(nearest2d, Nearest2dParams) {
    if(id>=p.count)return;
    uint r=id/p.cols;
    p.dst[id]=p.input[((r/p.width/p.scale)*(p.width/p.scale)+r%p.width/p.scale)*p.cols+id%p.cols];
}

struct PixelShuffleParams {
    float* dst;
    float* input;
    float* bias;
    uint count;
    uint cols;
    uint width;
}
KERNEL(pixelShuffle, PixelShuffleParams) {
    if(id>=p.count)return;
    uint r=id/p.cols,c=id%p.cols,x=r%p.width,y=r/p.width;
    p.dst[id]=p.input[((y/2*(p.width/2)+x/2)*p.cols+c)*4+y%2*2+x%2]+p.bias[c];
}

struct Depthwise7Params {
    float* dst;
    float* input;
    float* weights;
    float* bias;
    uint count;
    uint cols;
    uint width;
    uint height;
}
// The 7x7 detector filter is bandwidth bound. Reuse ten adjacent inputs
// across four outputs. Weights are transposed to [tap,channel] at load.
KERNEL(depthwise7, Depthwise7Params) {
    if(id>=p.count/4)return;
    uint ch=id%p.cols, row=id/p.cols/(p.width/4);
    int col=int(id/p.cols%(p.width/4)*4);
    float4 s=p.bias[ch];
    [unroll] for(int i=0;i<7;i++){
        int y=int(row)+i-3;
        if(y>=0&&y<int(p.height)){
            float pixels[10];
            [unroll] for(int j=0;j<10;j++){
                int x=col+j-3;
                pixels[j]=x>=0&&x<int(p.width)?p.input[(y*p.width+x)*p.cols+ch]:0;
            }
            [unroll] for(int j=0;j<7;j++)
                s+=float4(pixels[j],pixels[j+1],pixels[j+2],pixels[j+3])*p.weights[(i*7+j)*p.cols+ch];
        }
    }
    [unroll] for(uint j=0;j<4;j++)p.dst[(row*p.width+col+j)*p.cols+ch]=s[j];
}
// Process four adjacent channels per lane in NHWC layout.
KERNEL(depthwise3, ImageDepthwiseParams) {
    if(id>=p.count/4)return;
    uint channels=p.cols/4;
    uint r=id/channels,ch=id%channels,w=p.width/p.stride_x,h=p.height/p.stride_y;
    int row=int(r/w%h*p.stride_y)-int(p.centered),col=int(r%w*p.stride_x)-int(p.centered);
    uint base=r/(w*h)*p.width*p.height;
    float4* input=(float4*)p.input;
    float4* filter=(float4*)p.weights;
    float4 s=p.has_bias!=0?((float4*)p.bias)[ch]:float4(0);
    [unroll] for(int i=0;i<3;i++) [unroll] for(int j=0;j<3;j++){
        int y=row+i,x=col+j;
        if(y>=0&&y<int(p.height)&&x>=0&&x<int(p.width))
            s+=input[(base+y*p.width+x)*channels+ch]*filter[(i*3+j)*channels+ch];
    }
    ((float4*)p.dst)[id]=s;
}

struct ImagePyramidParams {
    float* dst;
    float* coarse;
    float* middle;
    float* fine;
    float* base;
    uint count;
    uint cols;
    uint width;
}
// Upsample and concatenate the four feature maps, coarsest first.
KERNEL(imagePyramid, ImagePyramidParams) {
    if(id>=p.count/4)return;
    uint channels=p.cols/4, r=id/channels, c=id%channels;
    uint y=r/p.width,x=r%p.width;
    p.dst[r*p.cols+c]=p.coarse[((y/8)*(p.width/8)+x/8)*channels+c];
    p.dst[r*p.cols+channels+c]=p.middle[((y/4)*(p.width/4)+x/4)*channels+c];
    p.dst[r*p.cols+2*channels+c]=p.fine[((y/2)*(p.width/2)+x/2)*channels+c];
    p.dst[r*p.cols+3*channels+c]=p.base[id];
}

struct ImageWindowsParams {
    float* dst;
    float* input;
    uint count;
    uint cols;
    uint output_width;
    uint stride_y;
    uint kernel_size;
    uint padding;
    uint stride_x;
    uint height;
    uint width;
    uint channels;
    uint output_height;
    uint start;
}
// One thread copies an aligned channel vector when the layer allows it.
// The RGB input and irregular channel counts use the scalar specialization.
void imageWindow<let Lanes : int>(uint id, ImageWindowsParams p) {
    if(id>=p.count/Lanes)return;
    uint channels=p.channels/Lanes;
    uint stride=p.cols/Lanes;
    uint tap=id%stride/channels, r=p.start+id/stride;
    int row=int((r/p.output_width%p.output_height)*p.stride_y+tap/p.kernel_size)-int(p.padding);
    int col=int((r%p.output_width)*p.stride_x+tap%p.kernel_size)-int(p.padding);
    uint base=r/(p.output_width*p.output_height)*p.height*p.width;
    uint source=(base+row*p.width+col)*channels+id%channels;
    bool valid=row>=0 && col>=0 && row<int(p.height) && col<int(p.width);
    if(Lanes==4) {
        float4* dst=(float4*)p.dst;
        float4* src=(float4*)p.input;
        dst[id]=valid?src[source]:float4(0);
    } else {
        p.dst[id]=valid?p.input[source]:0;
    }
}
KERNEL(imageWindows, ImageWindowsParams) {
    if(p.channels%4==0)imageWindow<4>(id,p);
    else imageWindow<1>(id,p);
}

struct ResizeRgbParams {
    float* dst;
    float* pixels;
    uint count;
    uint src_width;
    uint src_height;
    uint width;
    uint height;
}
// Match the detector processor's antialiased bilinear resize in RGB, followed
// by normalization and a channel reversal. Input is packed RGB8.
KERNEL(resizeRgb, ResizeRgbParams) {
    if(id>=p.count)return;
    uint channel=2-id%3;
    float sx=float(p.src_width)/p.width, sy=float(p.src_height)/p.height;
    float cx=(float(id/3%p.width)+0.5)*sx-0.5, cy=(float(id/3/p.width)+0.5)*sy-0.5;
    float rx=max(1.0,sx), ry=max(1.0,sy);
    int x0=max(0,int(floor(cx-rx))+1), x1=min(int(p.src_width),int(ceil(cx+rx)));
    int y0=max(0,int(floor(cy-ry))+1), y1=min(int(p.src_height),int(ceil(cy+ry)));
    float sum=0, weight=0;
    for(int y=y0;y<y1;y++){
        float wy=max(0.0,1.0-abs(float(y)-cy)/ry);
        for(int x=x0;x<x1;x++){
            uint j=(y*p.src_width+x)*3+channel;
            float pixel=float((asuint(p.pixels[j/4])>>((j%4)*8))&255);
            float w=wy*max(0.0,1.0-abs(float(x)-cx)/rx);
            weight+=w;sum+=w*pixel;
        }
    }
    float3 mean=float3(0.406,0.456,0.485), sd=float3(0.225,0.224,0.229);
    p.dst[id]=(sum/(weight*255)-mean[channel])/sd[channel];
}

struct OcrLinesParams {
    float* dst;
    float* pixels;
    uint count;
    uint width;
    uint height;
}
// PP-OCRv6 takes BGR in [-1,1], with zero padding after normalization.
KERNEL(ocrLines, OcrLinesParams) {
    if(id>=p.count)return;
    uint i=id/3,b=i/(p.width*p.height),x=i%p.width,y=i/p.width%p.height;
    uint offset=asuint(p.pixels[2*b]),width=asuint(p.pixels[2*b+1]);
    if(x>=width){p.dst[id]=0;return;}
    uint j=offset+3*(y*width+x)+(2-id%3);
    p.dst[id]=float((asuint(p.pixels[j/4])>>(8*(j%4)))&255)/127.5-1.;
}
