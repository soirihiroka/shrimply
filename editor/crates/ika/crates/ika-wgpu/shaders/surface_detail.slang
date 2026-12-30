// Continuous object-space surface detail for both mesh and implicit hits.
// Coordinates and footprint are in units of the material's largest feature.
// Keep large-scale color, resolved microstructure, and physical slope separate.
struct SurfaceDetail {
    float4 layers;
    float4 fine;
    float3 slope;
    float variance;
};

uint poisson_two(float u) {
    // Poisson with mean two. Count tail above eight has mass 0.00024.
    return uint(u>0.135335)+uint(u>0.406006)+uint(u>0.676676)+uint(u>0.857123)
                  +uint(u>0.947347)+uint(u>0.983436)+uint(u>0.995466)+uint(u>0.998903);
}

int cell_offset(int i,int side,bool plates) {
    if (!plates) return i;
    return i<0 ? 0 : (i==0 ? side : -side);
}

// Isotropic sparse convolution for the last visible octaves. Cells are
// acceleration bins only. Impulses have independent Poisson counts and
// positions and their support crosses bin faces. No lattice interpolation.
// Return a mineral value and gradient, or the first two distances
// within unit support when cutting the boundaries between bark plates.
[noinline]
float4 microstructure(float3 point, uint seed, bool plates=false) {
    float2 nearest=1.;
    int3 base=int3(floor(point));
    float4 value=0.;
    // Plate distances are order-independent. Search the containing
    // cell and the nearer side of each axis first, then prune whole
    // rows outside the second-nearest sphere. Keep convolution sums
    // in their original order to preserve floating-point rounding.
    int3 side=int3(step(0.5,frac(point)))*2-1;
    [loop] for (int z=-1;z<=1;++z) {
        int cz=base.z+cell_offset(z,side.z,plates);
        float dz=point.z-float(cz);
        float ez=dz-saturate(dz);
        if (ez*ez>=nearest.y) continue;
        [loop] for (int y=-1;y<=1;++y) {
            int cy=base.y+cell_offset(y,side.y,plates);
            float dy=point.y-float(cy);
            float ey=dy-saturate(dy);
            if (ey*ey+ez*ez>=nearest.y) continue;
            [loop] for (int x=-1;x<=1;++x) {
                int cx=base.x+cell_offset(x,side.x,plates);
                int3 cell=int3(cx,cy,cz);
                float3 q=float3(point.x-float(cx),dy,dz);
                float3 outside=q-saturate(q);
                if (dot(outside,outside)>=nearest.y) continue;
                uint state=seed+uint(cell.x)*0x8da6b343u+uint(cell.y)*0xd8163841u+uint(cell.z)*0xcb1ab31fu;
                float u=rand01(state);
                uint count=poisson_two(u);
                [loop] for (uint i=0;i<count;++i) {
                    float px=rand01(state);
                    float py=rand01(state);
                    float pz=rand01(state);
                    float3 delta=q-float3(px,py,pz);
                    float d2=dot(delta,delta);
                    if (plates) {
                        nearest.y=min(nearest.y,max(d2,nearest.x));
                        nearest.x=min(nearest.x,d2);
                        continue;
                    }
                    float r=saturate(1.-d2);
                    float w=(rand01(state)-0.5)*r*r;
                    value+=w*float4(r,-6.*delta);
                }
            }
        }
    }
    if (plates) return float4(sqrt(nearest),0.,0.);
    return 3.6*value;
}

// Aperiodic directional spectrum. Each carrier is bent by another carrier
// and differentiated through that phase shift. Rotate the frequency frame
// instead of resampling a grid. No texture resolution or octave count is set.
[noinline]
SurfaceDetail surface_detail(float3 p,float footprint,float persistence,bool grains) {
    SurfaceDetail d;
    d.layers=0.;
    d.fine=0.;
    d.slope=0.;
    d.variance=0.;
    float width=max(footprint,1.e-8);
    float power=1.;
    uint seed=701u;
    float4 warp=0.;
    float3 ga=0.,gb=0.,gc=0.,ge=0.;
    float3 a=float3(5.037,-3.318,1.952);
    float3 b=float3(-1.715,4.155,5.922);
    float3 c=float3(2.137,3.282,-3.715);
    float3 e=float3(-5.319,-2.347,-3.174);
    float4 phase=float4(0.31,1.47,3.28,4.91);
    // Fade before float32 stops resolving phase within the current octave.
    float coordinate=max(abs(p.x),max(abs(p.y),abs(p.z)));
    width=max(width,coordinate*1.1920929e-7);
    [loop] while (width<1.) {
        float4 t=float4(dot(p,a),dot(p,b),dot(p,c),dot(p,e))+phase;
        float4 u=0.61*t.yzwx;
        float4 theta=t+1.23*sin(u)+1.54*warp;
        float4 v=sin(theta);
        float4 g=cos(theta);
        // Differentiate the warp inherited from the previous octave.
        float4 h=0.7503*cos(u);
        float3 da=g.x*(a+h.x*b+ga);
        float3 db=g.y*(b+h.y*c+gb);
        float3 dc=g.z*(c+h.z*e+gc);
        float3 de=g.w*(e+h.w*a+ge);
        warp=v.yzwx;
        ga=db*(1.54/2.073);
        gb=dc*(1.54/2.073);
        gc=de*(1.54/2.073);
        ge=da*(1.54/2.073);
        float keep=1.-smoothstep(0.22,1.,width);
        d.layers+=power*keep*v;
        d.slope+=0.25*power*keep*(da+db+dc+de);
        // A smooth pass band prevents a visible swap of detail levels.
        float envelope=smoothstep(0.11,0.27,width)*keep;
        if (grains && envelope>0.) d.fine+=envelope*microstructure(1.87*p,seed);
        seed+=24749u;
        d.variance+=power*power*(1.-keep*keep);
        power*=persistence;
        width*=2.073;
        p*=2.073;
        phase=phase.zwxy*0.71+float4(1.16,0.36,2.79,1.32);
        // Permute carrier directions in the original object basis.
        a=a.yzx*float3(-1.,1.,1.);
        b=b.yzx*float3(-1.,1.,1.);
        c=c.yzx*float3(-1.,1.,1.);
        e=e.yzx*float3(-1.,1.,1.);
    }
    d.variance+=power*power/(1.-persistence*persistence);
    return d;
}
