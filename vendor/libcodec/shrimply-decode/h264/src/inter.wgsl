// One invocation reconstructs a 4x4 Y, U or V block. Four adjacent samples
// share one word, including in the reference picture.
@group(0) @binding(0) var<storage, read> data: array<u32>;
@group(0) @binding(1) var<storage, read> reference: array<u32>;
@group(0) @binding(2) var<storage, read_write> picture: array<u32>;

struct Plane { base: u32, size: vec2i }

fn unpack(word: u32) -> vec4i {
    return vec4i((vec4u(word) >> vec4u(0,8,16,24)) & vec4u(255));
}

fn pack(v: vec4i) -> u32 {
    let p = vec4u(clamp(v, vec4i(0), vec4i(255)));
    return p.x | (p.y << 8u) | (p.z << 16u) | (p.w << 24u);
}

fn samples(p: Plane, x: i32, y: i32) -> vec4i {
    let row = p.base + u32(clamp(y, 0, p.size.y - 1) * p.size.x) / 4u;
    if (x < 0 || x+4 > p.size.x) {
        var result: vec4i;
        for (var i = 0; i < 4; i++) {
            let col = u32(clamp(x+i, 0, p.size.x-1));
            result[i] = i32(reference[row + col/4u] >> ((col%4u)*8u)) & 255;
        }
        return result;
    }
    let a = row + u32(x)/4u;
    let shift = (u32(x)%4u)*8u;
    if (shift == 0u) { return unpack(reference[a]); }
    return unpack((reference[a] >> shift) | (reference[a+1u] << (32u-shift)));
}

fn six(p: Plane, x: i32, y: i32, dx: i32, dy: i32) -> vec4i {
    return samples(p,x-2*dx,y-2*dy) + samples(p,x+3*dx,y+3*dy)
        - 5*(samples(p,x-dx,y-dy) + samples(p,x+2*dx,y+2*dy))
        + 20*(samples(p,x,y) + samples(p,x+dx,y+dy));
}

fn half_sample(p: Plane, x: i32, y: i32, dx: i32, dy: i32) -> vec4i {
    if (dx+dy == 0) { return samples(p,x,y); }
    if (dx+dy == 1) {
        return clamp((six(p,x,y,dx,dy)+16) >> vec4u(5), vec4i(0), vec4i(255));
    }
    let both = six(p,x,y-2,1,0) + six(p,x,y+3,1,0)
        - 5*(six(p,x,y-1,1,0) + six(p,x,y+2,1,0))
        + 20*(six(p,x,y,1,0) + six(p,x,y+1,1,0));
    return clamp((both+512) >> vec4u(10), vec4i(0), vec4i(255));
}

fn predict(p: Plane, pos: vec2i, mv: vec2i, chroma: bool) -> vec4i {
    let shift = select(2u,3u,chroma);
    let base = pos + (mv >> vec2u(shift));
    let x = base.x;
    let y = base.y;
    let dx = mv.x & ((1 << shift)-1);
    let dy = mv.y & ((1 << shift)-1);
    if (dx+dy == 0) { return samples(p,x,y); }
    if (chroma) {
        let a = (8-dx)*samples(p,x,y) + dx*samples(p,x+1,y);
        let b = (8-dx)*samples(p,x,y+1) + dx*samples(p,x+1,y+1);
        return ((8-dy)*a + dy*b + 32) >> vec4u(6);
    }
    if (((dx|dy)&1) == 0) { return half_sample(p,x,y,dx/2,dy/2); }
    // At odd/odd positions average the nearby horizontal and vertical taps.
    let h = half_sample(p,x,y+dy/3,min(dx,1),select(0,1,dy==2));
    let v = half_sample(p,x+dx/3,y,select(0,1,dx==2),min(dy,1));
    return (h+v+1) >> vec4u(1);
}

alias Block = array<vec4i,4>;

fn transform(a: Block) -> Block {
    let z0 = a[0]+a[2];
    let z1 = a[0]-a[2];
    let z2 = (a[1] >> vec4u(1))-a[3];
    let z3 = a[1]+(a[3] >> vec4u(1));
    return Block(z0+z3,z1+z2,z1-z2,z0-z3);
}

fn residual(offset: u32) -> Block {
    var raw: Block;
    for (var i = 0u; i < 4u; i++) {
        let a = data[offset+2u*i];
        let b = data[offset+2u*i+1u];
        raw[i] = bitcast<vec4i>(vec4u(a<<16u,a,b<<16u,b)) >> vec4u(16);
    }
    // FFmpeg stores transposed dequantized coefficients.
    let a = transform(raw);
    var transposed: Block;
    for (var i = 0u; i < 4u; i++) {
        transposed[i] = vec4i(a[0][i],a[1][i],a[2][i],a[3][i]);
    }
    return transform(transposed);
}

// One 2x2 Hadamard coefficient per chroma block. The DC term
// enters both even butterflies unchanged, so it can be added after IDCT.
fn chroma_dc(offset: u32, mask: u32, block: u32) -> i32 {
    let plane = (block - 16u) / 4u;
    let flags = mask >> 24u;
    if ((flags & (1u << plane)) == 0u) { return 0; }
    let start = offset + 8u*countOneBits(mask & 0xffffffu) + 3u*(plane & flags);
    let a = data[start];
    let b = data[start+1u];
    let v = bitcast<vec4i>(vec4u(a<<16u,a,b<<16u,b)) >> vec4u(16);
    let x = select(1,-1,(block & 1u) != 0u);
    let y = select(1,-1,(block & 2u) != 0u);
    let sum = v.x + x*v.y + y*(v.z + x*v.w);
    // Match the signed 16-bit store after dequantization by 2^7.
    return bitcast<i32>((bitcast<u32>(sum)*data[start+2u]) << 9u) >> 16u;
}

fn reconstruct(id: u32, prediction: bool, add: bool) {
    let mb = id/24u;
    if (mb >= data[2]) { return; }
    let record = 4u + 7u*mb;
    let index = data[record];
    let offset = data[record+1u];
    let mask = data[record+2u];
    let block = id%24u;
    let coded = (mask & (1u << block)) != 0u;
    if (!prediction && !coded) { return; }
    let width = data[0];
    let height = data[1];
    let chroma = block >= 16u;
    let quadrant = select(block/4u,block%4u,chroma);
    let size = select(16u,8u,chroma);
    let origin = vec2u(index%(width/16u),index/(width/16u))*size;
    let n = block%4u;
    var xy = vec2u(n%2u,n/2u)*4u;
    var p = Plane(0u,vec2i(i32(width),i32(height)));
    var raw = offset;
    if (chroma) {
        p.base = width*height/4u + (block/4u-4u)*width*height/16u;
        p.size /= 2;
        raw += 64u + (block/4u-4u)*16u;
    } else {
        xy += vec2u(quadrant%2u,quadrant/2u)*8u;
    }
    let pos = origin+xy;
    let stride = u32(p.size.x)/4u;
    let dst = p.base + pos.y*stride + pos.x/4u;
    if ((mask >> 31u) != 0u) {
        for (var i = 0u; i < 4u; i++) {
            picture[dst+i*stride] = data[raw+(xy.y+i)*(size/4u)+xy.x/4u];
        }
        return;
    }
    let word = data[record+3u+quadrant];
    let mv = bitcast<vec2i>(vec2u(word<<16u,word)) >> vec2u(16);
    var dc = 0;
    if (add && chroma && (mask & 0x3000000u) != 0u) {
        dc = chroma_dc(offset, mask, block);
    }
    var delta: Block;
    if (add && coded) {
        delta = residual(offset+8u*countOneBits(mask & ((1u<<block)-1u)));
    }
    for (var i = 0u; i < 4u; i++) {
        let addr = dst+i*stride;
        if (prediction && word == 0u && !(add && coded) && dc == 0) {
            picture[addr] = reference[addr];
            continue;
        }
        var value: vec4i;
        if (prediction) {
            value = predict(p,vec2i(pos)+vec2i(0,i32(i)),mv,chroma);
        } else {
            value = unpack(picture[addr]);
        }
        if (add && (coded || dc != 0)) { value += (delta[i]+dc+32) >> vec4u(6); }
        picture[addr] = pack(value);
    }
}

@compute @workgroup_size(64)
fn motion(@builtin(global_invocation_id) id: vec3u) { reconstruct(id.x,true,false); }

@compute @workgroup_size(64)
fn inverse(@builtin(global_invocation_id) id: vec3u) { reconstruct(id.x,false,true); }

@compute @workgroup_size(64)
fn fused(@builtin(global_invocation_id) id: vec3u) { reconstruct(id.x,true,true); }
