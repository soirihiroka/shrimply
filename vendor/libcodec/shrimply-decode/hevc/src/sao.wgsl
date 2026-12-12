// One invocation owns four contiguous pixels. Neighbours always come from
// the immutable deblocked picture, including across CTB boundaries.
@group(0) @binding(0) var<storage, read> src: array<u32>;
@group(0) @binding(2) var<storage, read_write> dst: array<u32>;

fn sample_at(i: i32) -> i32 {
    return i32((src[4+i/4] >> (u32(i&3)*8u)) & 255u);
}

@compute @workgroup_size(128)
fn sao(@builtin(global_invocation_id) id: vec3u) {
    let size = i32(src[0]*src[1]);
    let base = i32(id.x)*4;
    if (base >= size*3/2) {return;}
    let c = select(0, 1+(base-size)/(size/4), base>=size);
    let sub = min(1,c);
    let w = i32(src[0])/(1+sub);
    let h = i32(src[1])/(1+sub);
    let pos = base % (w*h);
    let x = pos % w;
    let y = pos / w;
    let block = 32/(1+sub);
    let address = 4 + size*3/8 + 6*((y/block)*((w+block-1)/block)+x/block)+2*c;
    let mode = src[address]&255u;
    if (mode == 0u) {dst[id.x]=src[4u+id.x];return;}
    let param = i32(src[address]>>8u);
    let offsets = src[address+1];
    let dx = select(1,0,param==1);
    let dy = select(select(1,-1,param==3),0,param==0);
    let step = dy*w+dx;
    var out = 0u;
    for (var j=0; j<4; j++) {
        var v = sample_at(base+j);
        var k = 4;
        if (mode==1u) {
            k=(v/8-param)&31;
        } else if (x+j>=dx && x+j+dx<w && y>=abs(dy) && y+abs(dy)<h) {
            let a=sign(v-sample_at(base+j-step))+sign(v-sample_at(base+j+step));
            k=array(0,1,4,2,3)[a+2];
        }
        if (k<4) {v+=i32(offsets << u32(24-8*k)) >> 24u;}
        out |= u32(clamp(v,0,255)) << u32(j*8);
    }
    dst[id.x]=out;
}
