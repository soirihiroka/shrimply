struct Window1dParams {
    float* dst;
    float* input;
    uint count;
    uint cols;
    uint channels;
    uint output_rows;
    uint input_rows;
    uint stride;
    uint dilation;
    uint padding;
    uint reflect_batch;
}
// Temporal convolutions use a GEMM-ready window layout [time, kernel, channel].
KERNEL(window1d, Window1dParams) {
    if(id>=p.count)return;
    uint t=id/p.cols, col=id%p.cols;
    if(p.reflect_batch==0 && p.stride==1){
        int j=int(t)+int(col/p.channels*p.dilation)-int(p.padding);
        p.dst[id]=j<0||j>=int(p.input_rows)?0:p.input[j*p.channels+col%p.channels];
        return;
    }
    int s=int(t%p.output_rows*p.stride+col/p.channels*p.dilation)-int(p.padding);
    if(p.reflect_batch!=0)s=min(abs(s),2*int(p.input_rows)-2-s);
    p.dst[id]=s<0||s>=int(p.input_rows)?0:p.input[(t/p.output_rows*p.input_rows+s)*p.channels+col%p.channels];
}

struct DepthwiseParams {
    float* dst;
    float* input;
    float* weights;
    uint count;
    uint cols;
    uint kernel_size;
    uint padding;
}
KERNEL(depthwise, DepthwiseParams) {
    if(id>=p.count)return;
    int t=int(id/p.cols),col=int(id%p.cols);
    float x=0;
    for(int k=0;k<int(p.kernel_size);k++){
        int j=t+k-int(p.padding);
        if(j>=0 && j<int(p.count/p.cols))x+=p.input[j*p.cols+col]*p.weights[col*p.kernel_size+k];
    }
    p.dst[id]=x;
}

struct Window2dParams {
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
}
KERNEL(window2d, Window2dParams) {
    if(id>=p.count)return;
    int k=int(id%p.cols),row=int(id/p.cols);
    int i=(row/int(p.output_width)%int(p.output_height))*int(p.stride_y)+k/int(p.kernel_size)%int(p.kernel_size)-int(p.padding);
    int j=row%int(p.output_width)*int(p.stride_x)+k%int(p.kernel_size)-int(p.padding);
    p.dst[id]=i<0||j<0||i>=int(p.height)||j>=int(p.width)?0:p.input[((row/int(p.output_width*p.output_height)*p.height+i)*p.width+j)*p.channels+k/(p.kernel_size*p.kernel_size)];
}

struct UpsampleParams {
    float* dst;
    float* input;
    float* bias;
    uint count;
    uint cols;
    uint kernel_size;
    uint offset;
    uint stride;
    uint rows;
}
KERNEL(upsample, UpsampleParams) {
    if(id>=p.count)return;
    int t=int(id/p.cols),c=int(id%p.cols);
    float x=p.bias[c];
    for(int k=0;k<int(p.kernel_size);k++){
        int j=t+int(p.offset)-k;
        if(j>=0 && j%int(p.stride)==0 && j/int(p.stride)<int(p.rows))x+=p.input[(j/p.stride*p.cols+c)*p.kernel_size+k];
    }
    p.dst[id]=x;
}

struct SnakeUpParams {
    float* dst;
    float* input;
    float* filter_weights;
    float* alpha;
    float* beta;
    uint count;
    uint cols;
    uint rows;
}
// Two phases of the 2x interpolation share five of their six samples.
KERNEL(snakeUp, SnakeUpParams) {
    if(id>=p.count/2)return;
    int t=int(id/p.cols),c=int(id%p.cols);
    float2 x=0;
    float prev=p.input[min(t+3,int(p.rows)-1)*p.cols+c];
    $for(i in Range(6)){
        float v=p.input[clamp(t+2-i,0,int(p.rows)-1)*p.cols+c];
        x+=float2(v,prev)*float2(p.filter_weights[2*i+1],p.filter_weights[2*i]);
        prev=v;
    }
    x*=2;
    float2 s=sin(x*exp(p.alpha[c]));
    x+=s*s/(exp(p.beta[c])+1e-9);
    p.dst[2*t*p.cols+c]=x.x;
    p.dst[(2*t+1)*p.cols+c]=x.y;
}

struct SnakeDownParams {
    float* dst;
    float* input;
    float* filter_weights;
    uint count;
    uint cols;
    uint rows;
}
KERNEL(snakeDown, SnakeDownParams) {
    uint t=(id/p.cols)*4, c=id%p.cols;
    if(t>=p.count/p.cols)return;
    float4 x=0;
    [unroll] for(int i=0;i<18;i++){
        float v=p.input[clamp(int(2*t)+i-5,0,int(p.rows)-1)*p.cols+c];
        [unroll] for(int j=0;j<4;j++) {
            if(i>=j*2 && i<j*2+12)x[j]+=v*p.filter_weights[i-j*2];
        }
    }
    [unroll] for(int j=0;j<4;j++)if(t+j<p.count/p.cols)p.dst[(t+j)*p.cols+c]=x[j];
}

struct FlowParams {
    float* dst;
    float* input;
    float* delta;
    uint count;
    uint prompt_size;
    float step_size;
}
KERNEL(flow, FlowParams) {
    if(id>=p.count)return;
    p.dst[id]=id<p.prompt_size?0:p.input[id]+p.step_size*(1.7*p.delta[id]-0.7*p.delta[id+p.count]);
}

struct NearestCodesParams {
    float* dst;
    float* query;
    float* codebook;
    uint count;
    uint cols;
    uint codes;
}
// One warp selects the closest unit-normalized code for each projected frame.
// The query norm is constant for all candidates.
KERNEL(nearestCodes, NearestCodesParams) {
    uint row=id/32,lane=id%32;
    if(row>=p.count/p.cols)return;
    float best=-3.402823466e38;
    uint index=0;
    for(uint i=lane;i<p.codes;i+=32){
        float score=0,norm=0;
        $for(j in Range(8)){
            float k=p.codebook[i*8+j];
            score+=p.query[row*8+j]*k;
            norm+=k*k;
        }
        score*=rsqrt(max(norm,1e-24));
        if(score>best){best=score; index=i;}
    }
    float high=WaveActiveMax(best);
    uint code=WaveActiveMin(select(best==high,index,p.codes));
    if(lane<8)p.dst[row*8+lane]=p.codebook[code*8+lane];
}

struct RelativePositionsParams {
    float* dst;
    uint count;
    uint cols;
}
// Transformer-XL positions descend from n-1 to -(n-1), interleaving sine and cosine.
KERNEL(relativePositions, RelativePositionsParams) {
    if(id>=p.count)return;
    int offset=int(p.count/p.cols/2)-int(id/p.cols);
    float angle=offset*pow(10000.0,-float(id%p.cols & ~1u)/float(p.cols));
    p.dst[id]=id%2==0?sin(angle):cos(angle);
}

struct LstmStepParams {
    float* dst;
    float* input;
    float* hidden;
    float* input_bias;
    float* hidden_bias;
    float* cell;
    uint cols;
}
// One step of a PyTorch LSTM in input, forget, candidate, output gate order.
KERNEL(lstmStep, LstmStepParams) {
    if(id>=p.cols)return;
    float4 gates;
    $for(i in Range(4)){
        uint j=i*p.cols+id;
        gates[i]=(p.input[j]+p.input_bias[j])+(p.hidden[j]+p.hidden_bias[j]);
    }
    float cell=sigmoid(gates.y)*p.cell[id]+sigmoid(gates.x)*tanh(gates.z);
    p.dst[id]=sigmoid(gates.w)*tanh(cell);
    p.dst[p.cols+id]=cell;
}

struct DecodeCodebookParams {
    float* dst;
    float* sums;
    float* counts;
    float* indices;
    uint count;
    uint cols;
    uint full_table;
    uint codes;
}
KERNEL(decodeCodebook, DecodeCodebookParams) {
    if(id>=p.count)return;
    uint code=p.full_table==0?min(uint(p.indices[id/p.cols]),p.codes-1):id/p.cols;
    p.dst[id]=p.sums[code*p.cols+id%p.cols]/max(p.counts[code],1e-5);
}

struct SnakeBetaParams {
    float* dst;
    float* input;
    float* alpha;
    float* beta;
    uint count;
    uint cols;
}
KERNEL(snakeBeta, SnakeBetaParams) {
    if(id>=p.count)return;
    uint c=id%p.cols;
    float x=p.input[id],s=sin(x*exp(p.alpha[c]));
    p.dst[id]=x+s*s/(exp(p.beta[c])+1e-9);
}

struct SpeakerStatsParams {
    float* dst;
    float* input;
    float* logits;
    uint cols;
    uint rows;
    uint has_logits;
}
// ECAPA-TDNN pools each channel over time using its own softmax weights.
KERNEL(speakerStats, SpeakerStatsParams) {
    uint c=id/32,lane=id%32;
    if(c>=p.cols)return;
    float top=-3.402823e38;
    if(p.has_logits!=0){
        for(uint i=lane;i<p.rows;i+=32)top=max(top,p.logits[i*p.cols+c]);
        top=WaveActiveMax(top);
    }
    float sum=0,total=0;
    for(uint i=lane;i<p.rows;i+=32){
        uint j=i*p.cols+c;
        float weight=p.has_logits!=0?exp(p.logits[j]-top):1;
        sum+=weight*p.input[j];
        total+=weight;
    }
    total=WaveActiveSum(total);
    float mean=WaveActiveSum(sum)/total;
    float variance=0;
    for(uint i=lane;i<p.rows;i+=32){
        uint j=i*p.cols+c;
        float d=p.input[j]-mean;
        variance+=(p.has_logits!=0?exp(p.logits[j]-top):1)*d*d;
    }
    float std=sqrt(max(WaveActiveSum(variance)/total,1e-12));
    if(lane==0){
        p.dst[c]=mean;
        p.dst[p.cols+c]=std;
    }
}

struct CodePenaltyParams {
    float* dst;
    float* table;
    uint count;
    uint codes;
}
KERNEL(codePenalty, CodePenaltyParams) {
    uint i=id/32,lane=id%32;
    if(i>=p.count)return;
    float n=0;
    for(uint j=lane;j<p.codes;j+=32){
        float v=p.table[i*p.codes+j];
        n+=v*v;
    }
    n=WaveActiveSum(n);
    if(lane==0)p.dst[i]=-0.5*n;
}

struct LogFilterbankParams {
    float* dst;
    float* input;
    uint count;
    uint cols;
    uint mel;
    uint speaker;
}
// Keep the time-major filterbank on the device after its projection.
KERNEL(logFilterbank, LogFilterbankParams){
    if(id>=p.cols)return;
    uint rows=p.count/p.cols;
    float sum=0;
    for(uint i=id;i<p.count;i+=p.cols){
        float x=log(max(p.input[i],p.mel!=0?1e-5:1.1920928955078125e-7));
        p.dst[i]=x;
        sum+=x;
    }
    if(p.mel!=0)return;
    float mean=sum/rows;
    float sd=1;
    if(p.speaker==0){
        float variance=0;
        for(uint i=id;i<p.count;i+=p.cols){
            float v=p.dst[i]-mean;
            variance+=v*v;
        }
        sd=sqrt(variance/(rows-1)+1e-7);
    }
    for(uint i=id;i<p.count;i+=p.cols)p.dst[i]=(p.dst[i]-mean)/sd;
}
