// Padded 4:2:0 surface. Unpack once so adjacent columns can safely update
// different samples of the same packed word in parallel.
@group(0) @binding(0) var<storage, read> src: array<u32>;
@group(0) @binding(1) var<storage, read_write> pic: array<i32>;
@group(0) @binding(2) var<storage, read_write> dst: array<u32>;
@group(1) @binding(0) var<uniform> wave: vec2u;

@compute @workgroup_size(128)
fn unpack(@builtin(global_invocation_id) id: vec3u) {
    if (id.x>=src[0]*src[1]*3u/8u) {return;}
    let v=src[4u+id.x];
    for (var i=0u;i<4u;i++) {pic[4u*id.x+i]=i32((v>>(8u*i))&255u);}
}

@compute @workgroup_size(128)
fn pack(@builtin(global_invocation_id) id: vec3u) {
    if (id.x>=arrayLength(&dst)) {return;}
    var v=0u;
    for (var i=0u;i<4u;i++) {v|=u32(pic[4u*id.x+i])<<(8u*i);}
    dst[id.x]=v;
}

// For a flat VP9 edge, average the 2*r-1 neighbours with endpoint
// extension and double weight on the centre. Keep the old values until
// every output has been computed.
fn flat_edge(pos:i32, step:i32, r:i32) {
    var tmp:array<i32,14>;
    let left=pic[pos-r*step];
    var sum=(r-2)*left+r;
    for (var i=-r;i<=0;i++) { sum+=pic[pos+i*step]; }
    for (var k=1-r;k<r-1;k++) {
        tmp[k+r-1]=(sum+pic[pos+k*step])/(r*2);
        sum+=pic[pos+min(r-1,k+r)*step]-pic[pos+max(-r,k-r+1)*step];
    }
    for (var k=1-r;k<r-1;k++) {pic[pos+k*step]=tmp[k+r-1];}
}

fn edge(pos:i32, step:i32, flags:u32, width:i32, simple:bool) {
    let p0=pic[pos-step];let q0=pic[pos];
    let p1=pic[pos-2*step];let q1=pic[pos+step];
    if (2*abs(p0-q0)+abs(p1-q1)/2>i32(flags&255u)) {return;}
    let near=max(abs(p1-p0),abs(q1-q0));
    let p2=pic[pos-3*step];let q2=pic[pos+2*step];
    let p3=pic[pos-4*step];let q3=pic[pos+3*step];
    let far=max(max(abs(p3-p2),abs(p2-p1)),max(abs(q3-q2),abs(q2-q1)));
    if (!simple && max(near,far)>i32((flags>>8u)&255u)) {return;}
    if (width>=8 && near<=1 && max(max(abs(p3-p0),abs(p2-p0)),max(abs(q3-q0),abs(q2-q0)))<=1) {
        var flat=width==16;
        if (flat) {
            for (var k=4;k<8;k++) {
                flat=flat && abs(pic[pos-(k+1)*step]-p0)<=1 && abs(pic[pos+k*step]-q0)<=1;
            }
        }
        flat_edge(pos,step,select(4,8,flat));
        return;
    }
    let hev=simple || near>i32((flags>>16u)&255u);
    let a=clamp(3*(q0-p0)+select(0,clamp(p1-q1,-128,127),hev || width==6),-128,127);
    if (width==6 && !hev) {
        for (var k=0;k<3;k++) {
            let t=((27-9*k)*a+63)>>7u;
            let p=pos-(k+1)*step;let q=pos+k*step;
            pic[p]=clamp(pic[p]+t,0,255);pic[q]=clamp(pic[q]-t,0,255);
        }
    } else {
        let f1=min(a+4,127)>>3u;
        let f2=min(a+3,127)>>3u;
        pic[pos-step]=clamp(p0+f2,0,255);pic[pos]=clamp(q0-f1,0,255);
        if (!hev) {
            let d=(f1+1)>>1u;
            pic[pos-2*step]=clamp(p1+d,0,255);pic[pos+step]=clamp(q1-d,0,255);
        }
    }
}

fn line(sb:i32, plane:i32, x:i32, y:i32, lane:i32, horizontal:bool) {
    let sub=min(plane,1);
    let n=sb/(1+sub);
    let w=i32(src[0])/(1+sub);let h=i32(src[1])/(1+sub);
    let size=i32(src[0]*src[1]);
    let xx=x*n+select(0,lane,horizontal);let yy=y*n+select(lane,0,horizontal);
    if (lane>=n || xx>=w || yy>=h) {return;}
    let base=select(0,size+(plane-1)*(size/4),plane>0);
    let pos=base+yy*w+xx;
    let limit=select(w-xx,h-yy,horizontal);
    let step=select(1,w,horizontal);
    let index=y*((w+n-1)/n)+x;
    let params=4+size*3/8;
    if (sb==16) {
        let f=src[params+index];
        let simple=(f&(1u<<25u))!=0u;
        if (f==0u || (simple && plane!=0)) {return;}
        if (select(x,y,horizontal)>0) {edge(pos,step,f+4u,6,simple);}
        if ((f&(1u<<24u))!=0u) {
            for (var k=4;k<n;k+=4) {edge(pos+k*step,step,f,4,simple);}
        }
    } else {
        let cols=n/8;
        let table=params+160*index+128*sub+select(0,cols*cols,horizontal);
        for (var k=0;k<min(n,limit);k+=8) {
            let ix=select((lane/8)*cols+k/8,(k/8)*cols+lane/8,horizontal);
            let f=src[table+ix];
            let width=i32((f>>24u)&31u);
            if (width!=0) {edge(pos+k*step,step,f,width,false);}
            if ((f>>29u)!=0u) {edge(pos+(k+4)*step,step,f,4,false);}
        }
    }
}

// Blocks with equal x+2*y are disjoint. Their left, top and top-right
// dependencies have completed in earlier dispatches.
@compute @workgroup_size(64)
fn deblock(@builtin(workgroup_id) group:vec3u, @builtin(local_invocation_index) lane:u32) {
    let sb=select(64,16,src[2]==2u);
    let y=i32(group.x+wave.y); let x=i32(wave.x)-2*y;
    line(sb,i32(group.y),x,y,i32(lane),false);
    storageBarrier();
    line(sb,i32(group.y),x,y,i32(lane),true);
}
