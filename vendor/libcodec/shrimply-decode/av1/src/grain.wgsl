// AV1 8-bit 4:2:0 grain application. 32x32 luma and 16x16 chroma
// blocks share one random offset. Noise never enters the reference picture.
@group(0) @binding(0) var<storage,read> src: array<u32>;
@group(0) @binding(2) var<storage,read_write> dst: array<u32>;

fn byte_at(i:i32) -> i32 {
    return i32((src[i/4] >> u32(8*(i&3))) & 255u);
}

fn noise(table:i32, off:i32, pos:vec2i, n:i32) -> i32 {
    let origin = vec2i(3) + (vec2i(3) + vec2i(off/16,off&15))*(n/16);
    let addr = origin+pos;
    return (byte_at(table + addr.y*82 + addr.x)<<24u)>>24u;
}

fn blend(a:i32,b:i32,k:i32,n:i32) -> i32 {
    let w=select(select(27,17,k!=0),23,n==16);
    let sum=select(44,45,n==16);
    return clamp((a*w+b*(sum-w)+16)>>5u,-128,127);
}

fn row_noise(table:i32, id:i32, pos:vec2i, n:i32, overlap:bool) -> i32 {
    let val=noise(table,i32(src[id]),pos,n);
    if (!overlap) {return val;}
    let prev=noise(table,i32(src[id-1]),pos+vec2i(n,0),n);
    return blend(prev,val,pos.x,n);
}

@compute @workgroup_size(128)
fn grain(@builtin(global_invocation_id) id:vec3u) {
    if (id.x>=arrayLength(&dst)) {return;}
    dst[id.x]=grain_word(id.x);
}

fn grain_word(index_word:u32) -> u32 {
    let size=i32(src[0]*src[1]);
    let params=4+size*3/8;
    let flags=src[params];
    let base=i32(index_word)*4;
    let c=select(0,1+(base-size)/(size/4),base>=size);
    let factor=select(1,2,c!=0);
    let w=i32(src[0])/factor;
    let pos=base%(size/(factor*factor));
    let x=pos%w;
    let y=pos/w;
    if ((flags & (1u<<u32(c)))==0u || y*factor>=i32(src[2])) {
        return src[index_word+4u];
    }

    let n=32/factor;
    let table=4*(params+200)+6068*c;
    let stride=(i32(src[0])+31)/32;
    let block=params+4751+(y/n)*stride+x/n;
    let overlap=(flags&16u)!=0u;
    let top=overlap && y>=n && y%n<2/factor;
    let shift=src[params+1];
    let limited=(flags&32u)!=0u;
    let cfl=(flags&8u)!=0u;
    let scale=(params+8)*4+select(c,0,cfl)*256;
    let lo=select(0,16,limited);
    let hi=select(255,select(235,240,c!=0),limited);
    var packed=0u;
    for (var j=0;j<4;j++) {
        let p=vec2i((x+j)%n,y%n);
        let left=overlap && x>=n && p.x<2/factor;
        var grain_value=row_noise(table,block,p,n,left);
        if (top) {
            let prev=row_noise(table,block-stride,p+vec2i(0,n),n,left);
            grain_value=blend(prev,grain_value,p.y,n);
        }
        let v=byte_at(16+base+j);
        var index=v;
        if (c!=0) {
            let luma=16+2*(y*i32(src[0])+x+j);
            index=(byte_at(luma)+byte_at(luma+1)+1)/2;
            if (!cfl) {
                let uv=params+2+(c-1)*3;
                let value=index*i32(src[uv])+v*i32(src[uv+1]);
                index=clamp((value>>6u)+i32(src[uv+2]),0,255);
            }
        }
        let delta=(grain_value*byte_at(scale+index)+(1i<<(shift-1u)))>>shift;
        packed|=u32(clamp(v+delta,lo,hi))<<u32(8*j);
    }
    return packed;
}

// Plain I420 has no AV1 tables after the planes. Bit 2 of the header
// bypasses grain synthesis for the browser's WebCodecs output.
fn frame_word(index_word:u32) -> u32 {
    if ((src[3]&4u)!=0u) {return src[index_word+4u];}
    return grain_word(index_word);
}

// One packed word of each chroma plane covers eight by two luma pixels.
// Apply grain before conversion without materializing an intermediate image.
@group(0) @binding(1) var rgba: texture_storage_2d<rgba8unorm, write>;

@compute @workgroup_size(8,8)
fn grain_rgba(@builtin(global_invocation_id) id:vec3u) {
    let xy=id.xy*vec2u(8,2);
    let w=src[0];
    if (xy.x>=w || xy.y>=src[2]) {return;}
    let size=w*src[1];
    let chroma=size/4u+id.y*(w/8u)+id.x;
    let u=frame_word(chroma);
    let v=frame_word(chroma+size/16u);
    let full=(src[3]&1u)!=0u;
    let bt601=(src[3]&2u)!=0u;
    let kr=select(0.2126,0.299,bt601);
    let kb=select(0.0722,0.114,bt601);
    for (var row=0u;row<2u;row++) {
        for (var half_word=0u;half_word<2u;half_word++) {
            let x=xy.x+half_word*4u;
            let y=xy.y+row;
            let luma=frame_word((y*w+x)/4u);
            for (var i=0u;i<4u;i++) {
                let shift=(half_word*2u+i/2u)*8u;
                let uv=(vec2f((vec2u(u,v)>>vec2u(shift))&vec2u(255))-128.0)/select(224.0,255.0,full);
                let level=f32((luma>>(8u*i))&255u);
                let yy=select((level-16.0)/219.0,level/255.0,full);
                let r=yy+2.0*(1.0-kr)*uv.y;
                let b=yy+2.0*(1.0-kb)*uv.x;
                let g=(yy-kr*r-kb*b)/(1.0-kr-kb);
                textureStore(rgba,vec2u(x+i,y),vec4f(r,g,b,1));
            }
        }
    }
}
