// MediaPipe full-range head uses four subpixels per cell in a 24x24 map.
uint faceSubpixel(uint i) {
    uint x=i%48, y=i/48;
    return ((y/2)*24+x/2)*4+(y%2)*2+x%2;
}
float2 faceAnchor(uint i) {
    return (float2(i%48,i/48)+0.5)/48;
}

struct FaceRegionParams {
    float* dst;
    float* boxes;
    float* scores;
    uint count;
    uint cols;
}
// One warp per frame. Average proposals near the highest-scoring anchor,
// keeping the first index on ties as in the reference model.
KERNEL(faceRegion, FaceRegionParams) {
    uint batch=id/32, lane=id%32;
    if(batch>=p.count/p.cols)return;
    uint base=batch*48*48;
    float best=-3.402823e38;
    uint index=0;
    for(uint i=lane;i<48*48;i+=32){
        float score=p.scores[base+faceSubpixel(i)];
        if(score>best){best=score;index=i;}
    }
    uint winner=WaveActiveMin(select(best==WaveActiveMax(best),index,0xffffffffu));
    uint offset=(base+faceSubpixel(winner))*16;
    float2 origin=faceAnchor(winner)+float2(p.boxes[offset],p.boxes[offset+1])/192;
    float radius=p.boxes[offset+2]/192*0.35;
    float total=0;
    float2 center=0,size=0,eyes=0;
    for(uint i=lane;i<48*48;i+=32){
        uint j=base+faceSubpixel(i);
        float score=p.scores[j];
        if(score<0)continue;
        uint k=j*16;
        float2 c=faceAnchor(i)+float2(p.boxes[k],p.boxes[k+1])/192;
        if(length(c-origin)>radius)continue;
        float w=sigmoid(score);
        total+=w;
        center+=w*c;
        size+=w*float2(p.boxes[k+2],p.boxes[k+3])/192;
        eyes+=w*float2(p.boxes[k+6]-p.boxes[k+4],p.boxes[k+7]-p.boxes[k+5]);
    }
    total=WaveActiveSum(total);
    center=WaveActiveSum(center)/max(total,1e-12);
    size=WaveActiveSum(size)/max(total,1e-12);
    eyes=WaveActiveSum(eyes);
    if(lane==0){
        float roll=total>0?atan2(eyes.y,eyes.x):0;
        uint j=batch*p.cols;
        p.dst[j]=center.x;
        p.dst[j+1]=center.y;
        p.dst[j+2]=1.5*max(size.x,size.y);
        p.dst[j+3]=cos(roll);
        p.dst[j+4]=sin(roll);
        p.dst[j+5]=roll;
        p.dst[j+6]=float(total>0);
    }
}

struct FaceSampleParams {
    float* dst;
    float* pixels;
    float* region;
    uint count;
    uint width;
    uint height;
    uint has_region;
}
// Sample packed RGB8 with grid_sample's half-pixel coordinates. The detector
// sees a zero-padded square and the mesh sees a rotated border-clamped crop.
KERNEL(faceSample, FaceSampleParams) {
    if(id>=p.count/3)return;
    uint batch=id/(192*192);
    float2 pos=(float2(id%192,(id/192)%192)+0.5)/192*2-1;
    bool crop=p.has_region!=0;
    if(crop){
        uint j=batch*7;
        float c=p.region[j+3],s=p.region[j+4];
        pos=float2(pos.x*c-pos.y*s,pos.x*s+pos.y*c)*p.region[j+2]+2*float2(p.region[j],p.region[j+1])-1;
    }
    float2 dims=float2(p.width,p.height);
    pos=((pos*(float(max(p.width,p.height))/dims)+1)*dims-1)*0.5;
    if(crop)pos=clamp(pos,float2(0),dims-1);
    int2 start=int2(floor(pos));
    float2 t=pos-float2(start);
    float3 v=0;
    [unroll] for(int i=0;i<2;i++) [unroll] for(int j=0;j<2;j++){
        int x=start.x+j,y=start.y+i;
        if(x<0||x>=int(p.width)||y<0||y>=int(p.height))continue;
        uint k=((batch*p.height+y)*p.width+x)*3;
        float weight=(j==0?1-t.x:t.x)*(i==0?1-t.y:t.y);
        $for(ch in Range(3)){
            uint idx=k+ch;
            uint pixel=(asuint(p.pixels[idx/4])>>((idx%4)*8))&255;
            v[ch]+=weight*(float(pixel)/255);
        }
    }
    if(!crop)v=v*2-1;
    $for(ch in Range(3)) p.dst[id*3+ch]=v[ch];
}

struct BilinearResidualParams {
    float* dst;
    float* input;
    float* skip;
    uint count;
    uint cols;
    uint width;
}
KERNEL(bilinearResidual, BilinearResidualParams) {
    if(id>=p.count)return;
    uint row=id/p.cols,ch=id%p.cols,w=p.width*2;
    uint x=row%w,y=row/w%w;
    uint x1=x/2,y1=y/2;
    uint x2=clamp(int(x1)+int(x%2)*2-1,0,int(p.width)-1);
    uint y2=clamp(int(y1)+int(y%2)*2-1,0,int(p.width)-1);
    uint base=row/(w*w)*p.width*p.width;
    float top=0.75*p.input[(base+y1*p.width+x1)*p.cols+ch]+0.25*p.input[(base+y1*p.width+x2)*p.cols+ch];
    float bottom=0.75*p.input[(base+y2*p.width+x1)*p.cols+ch]+0.25*p.input[(base+y2*p.width+x2)*p.cols+ch];
    p.dst[id]=0.75*top+0.25*bottom+max(p.skip[id],0.);
}

struct PreluResidualParams {
    float* dst;
    float* input;
    float* weights;
    float* skip;
    uint count;
    uint cols;
    uint skip_cols;
    uint pool_width;
}
// Only the downsampling residual needs max pooling and channel padding.
KERNEL(preluResidual, PreluResidualParams) {
    if(id>=p.count)return;
    uint c=id%p.cols;
    float x=p.input[id];
    if(c<p.skip_cols){
        uint row=id/p.cols;
        if(p.pool_width==0)x+=p.skip[row*p.skip_cols+c];
        else {
            uint base=(row/p.pool_width*p.pool_width*4+row%p.pool_width*2)*p.skip_cols+c;
            uint next=base+2*p.pool_width*p.skip_cols;
            x+=max(max(p.skip[base],p.skip[base+p.skip_cols]),max(p.skip[next],p.skip[next+p.skip_cols]));
        }
    }
    p.dst[id]=x>=0?x:x*p.weights[c];
}

struct FaceExpressionParams {
    float* dst;
    float* points;
    float* indices;
    uint count;
    uint cols;
}
// Center selected landmarks and normalize their mean radius before the MLP.
KERNEL(faceExpression, FaceExpressionParams) {
    uint batch=id/32,lane=id%32;
    if(batch>=p.count/(2*p.cols))return;
    float2 center=0;
    for(uint i=lane;i<p.cols;i+=32){
        uint j=batch*478*3+min(uint(p.indices[i]),477u)*3;
        center+=float2(p.points[j],p.points[j+1]);
    }
    center=WaveActiveSum(center)/float(p.cols);
    float radius=0;
    for(uint i=lane;i<p.cols;i+=32){
        uint j=batch*478*3+min(uint(p.indices[i]),477u)*3;
        radius+=length(float2(p.points[j],p.points[j+1])-center);
    }
    float scale=0.5/max(WaveActiveSum(radius)/float(p.cols),1e-6);
    for(uint i=lane;i<p.cols;i+=32){
        uint j=batch*478*3+min(uint(p.indices[i]),477u)*3;
        p.dst[batch*2*p.cols+i]=(p.points[j]-center.x)*scale;
        p.dst[(batch*2+1)*p.cols+i]=(p.points[j+1]-center.y)*scale;
    }
}

struct FacePoseParams {
    float* dst;
    float* points;
    float* indices;
    float* canonical;
    float* region;
    float* presence;
    uint elements;
    uint cols;
    uint count;
}
// Return a 3x3 centered cross-covariance and the crop's roll and visibility.
// Python applies the same rigid SVD and control mapping to both backends.
KERNEL(facePose, FacePoseParams) {
    uint batch=id/32,lane=id%32;
    if(batch>=p.elements/p.cols)return;
    bool finite=true;
    uint start=batch*478*3;
    for(uint i=lane;i<478*3;i+=32)finite=finite&&isfinite(p.points[start+i]);
    bool valid=WaveActiveAllTrue(finite)&&p.region[batch*7+6]>0&&p.presence[batch]>=0;
    uint k=min(uint(p.indices[min(lane,p.count-1)]),467u)*3,j=start+k;
    float3 observed=select(lane<p.count&&valid,float3(p.points[j],p.points[j+1],p.points[j+2]),float3(0));
    float3 neutral=select(lane<p.count,float3(p.canonical[k],-p.canonical[k+1],-p.canonical[k+2]),float3(0));
    float3 a=WaveActiveSum(observed)/float(p.count);
    float3 b=WaveActiveSum(neutral)/float(p.count);
    observed=select(lane<p.count,observed-a,float3(0));
    neutral=select(lane<p.count,neutral-b,float3(0));
    // Finish every wave reduction before a single lane writes the matrix.
    float3 rows[3];
    $for(i in Range(3)) rows[i]=WaveActiveSum(neutral[i]*observed);
    if(lane==0){
        $for(i in Range(3)){
            $for(j in Range(3)) p.dst[batch*p.cols+i*3+j]=rows[i][j];
        }
        p.dst[batch*p.cols+9]=p.region[batch*7+5];
        p.dst[batch*p.cols+10]=float(valid);
    }
}
