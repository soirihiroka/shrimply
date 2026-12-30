// Analytic Z-up surfaces. Distances are expressed in the landscape's own unit.
// A ray sees a continuous field, including at silhouette and shadow intersections.
float3 landscape_axes(float3 v) { return float3(v.y,-v.x,v.z); }
float3 world_axes(float3 v) { return float3(-v.y,v.x,v.z); }

float bed_relief(float2 p) {
    float2 a=float2(dot(p,float2(4.38,-2.85)),dot(p,float2(2.37,1.39)));
    float2 b=float2(dot(p,float2(2.07,1.0)),dot(p,float2(-0.48,2.21)));
    float2 r=float2(dot(p,float2(11.03,7.42)),dot(p,float2(-4.03,12.66)));
    return dot(sin(a+0.85*sin(b)),float2(0.012,0.016))+
           dot(sin(r+1.64*sin(1.81*b)),float2(0.004,0.003));
}
float bank(float x) { return 0.5*(x+sqrt(x*x+0.16)); }
float coarse_bed(float2 p) {
    float4 k=params.path, a=params.slope;
    float delta=abs(p.x-k.x-k.y*sin(k.z*p.y+k.w));
    float warp=smoothstep(5.,11.,p.y);
    return a.x*p.y+a.z*bank(p.x-a.y)+a.w*saturate((p.y-8.0)/6.0)
        +0.138*(bank(delta-0.75)-bank(delta-2.75))
        +0.048*sin(2.0*p.x+0.77*p.y+warp*0.86*sin(0.93*p.y-1.43*p.x))
        +0.029*sin(2.6*p.y-0.9*p.x+warp*1.13*sin(1.61*p.x+0.87*p.y))+bed_relief(p);
}
// Recursive, self-affine solid. Child coordinates depend on the full
// parent field in XYZ, including elevation. Repeated domain warping permits
// undercuts. The height of the smooth bank is only a large-scale envelope.
// An iterative evaluation of the recurrence avoids GPU call-stack recursion.
float bed_amplitude() { return 0.21*params.bed.x*params.bed.z; }

[noinline]
float bed_relief_3d(float3 p,float footprint) {
    float scale=params.bed.x;
    float amplitude=bed_amplitude();
    float3 q=p/scale;
    // Do not manufacture detail once two world coordinates round together.
    float width=max(footprint,max(max(abs(p.x),abs(p.y)),abs(p.z))*1.1920929e-7);
    float sum=0.;
    [loop] while (scale>width && amplitude>0.) {
        // Whitened against the covariance of the 3D height gradient
        // so the principal slopes have the same RMS in each direction.
        float4 a=float4(dot(q,float3(2.821,-4.341,1.491)),dot(q,float3(1.382,2.264,5.588)),
                        dot(q,float3(-5.125,0.019,1.709)),dot(q,float3(-1.996,-3.975,1.638)));
        // Phase modulation near the first zero of J0 suppresses the
        // four carrier lines. Bend the sidebands independently as well.
        float4 w=a.zwxy*float4(0.31,0.34,0.29,0.33);
        float4 bend=sin(w+1.43*sin(0.73*w.wxyz));
        float4 v=sin(a+2.405*bend+1.31*sin(0.63*a.yzwx+1.73*bend.zwxy));
        float h=dot(v,float4(0.25));
        sum+=amplitude*h*(0.72+0.28*h)*(1.-smoothstep(0.32,1.,width/scale));
        q=2.13*float3(dot(q,float3(0.36,-0.48,0.8)),dot(q,float3(0.8,0.6,0.)),
                       dot(q,float3(-0.48,0.64,0.60)))+float3(1.17,2.43,0.67)+0.122*v.yzw;
        scale/=2.13;
        amplitude*=params.bed.y;
    }
    return sum;
}
float bed_gap(float3 p,float width) {
    return p.z-coarse_bed(p.xy)-bed_relief_3d(p,width);
}
// Only loose fragments and the wave envelope need an approximate anchor.
// Primary and shadow intersections below solve the actual implicit field.
float land_height(float2 p,float width,float base) {
    float z=base+bed_relief_3d(float3(p,base),width);
    return base+bed_relief_3d(float3(p,z),width);
}
float land_height(float2 p,float width) {
    return land_height(p,width,coarse_bed(p));
}

float3 rotate_strike(float3 p,float angle) {
    float c=cos(angle),s=sin(angle);
    return float3(c*p.x+s*p.y,c*p.y-s*p.x,p.z);
}
float block_base(float3 p, RtField block) {
    float3 r=block.radius.xyz;
    float3 q=rotate_strike(p-block.center.xyz,block.shape.x);
    q.z-=block.shape.z*q.x;
    q.x-=block.shape.y*q.z*(r.x/r.z);
    float3 a=q/r;
    float3 b=abs(a);
    float size=min(r.x,min(r.y,r.z));
    if (block.center.w==1.0) {
        float d=max(max(b.x,b.y),b.z);
        float bias=block.radius.w-0.5;
        d=max(d,abs(dot(a,float3(0.67,0.43,-0.39))+0.16*bias));
        d=max(d,abs(dot(a,float3(-0.42,0.73,0.33))-0.13*bias));
        d=max(d,0.45*abs(a.x+0.24*a.y)+0.84*a.z);
        d=max(d,0.67*abs(a.y-0.31*a.x)+0.61*a.z);
        float chip=abs(a.x+(0.24+bias)*a.z+0.43*a.y+0.27*a.y*a.z-bias);
        float split=abs(a.z-0.38*a.y-0.16*a.x+0.17*bias);
        float erosion=0.027*smoothstep(0.35,0.93,block.radius.w)*exp(-8.*chip)
                     +0.018*smoothstep(0.73,0.94,block.shape.w)*exp(-14.*split);
        float abrasion=0.09+0.53*block.shape.w;
        float3 seam=abs(a+float3(0.32*a.z,-0.28*a.x,0.21*a.y)+bias)-float3(0.67,0.33,0.48);
        erosion+=0.088*abs(seam.x-0.62*seam.y+0.3*seam.z)
                +0.046*abs(abs(seam.y-0.2*seam.x)-0.42*seam.z);
        return (lerp(d,length(a),abrasion)+erosion-1.0)*size;
    }
    // Evaluate every displacement along a radial projection onto the same
    // clipped solid. Each direction has one positive radius and no detached caps.
    float dist=max(max(b.x,b.y),b.z);
    dist=max(dist,abs(dot(a,float3(0.64,0.65,0.12))));
    dist=max(dist,abs(dot(a,float3(-0.62,0.69,0.19))));
    dist=max(dist,0.48*abs(a.x-0.23*a.y)+0.77*a.z);
    dist=max(dist,0.58*abs(a.y+0.19*a.x)+0.71*a.z);
    if (dist>1.38) return (dist-1.29)*size;
    float3 skin=q/max(dist,0.05);
    float along=dot(skin,float3(0.94,0.47,-0.21));
    float bed=dot(skin,float3(0.31,-0.26,0.89));
    // Fold along intersecting, unequally spaced cleavage planes. A repeating
    // displacement here turns into evenly spaced bright ribs under raking light.
    float seed=frac(block.shape.x*3.137+dot(block.center.xyz,float3(0.37,0.16,0.51)))-0.5;
    float3 plane=float3(along,bed,skin.y+0.31*skin.x)+seed*float3(0.73,0.48,0.36);
    float3 broad=abs(plane)-float3(0.63,0.29,0.51);
    float3 chips=abs(float3(broad.x+0.31*broad.z,broad.y-0.19*broad.x,broad.z-0.48*broad.y))
                 -float3(0.22,0.17,0.29);
    float warp=dot(abs(chips),float3(0.123,-0.174,0.073));
    float split=abs(plane.x+0.23*bed+0.26*warp-0.19);
    float fracture=abs(plane.y+0.13*along-0.35*warp+0.2);
    float edge=min(abs(chips.x+0.38*chips.y),abs(chips.z-0.25*chips.x));
    float h=0.072*plane.z-0.092*abs(broad.x-0.42*broad.y)-0.54*warp
            -0.088*exp(-15.0*split)-0.063*exp(-19.0*fracture)
            -0.018*exp(-52.0*edge);
    float offset=clamp(h*block.shape.w,-0.235,0.21);
    return (dist-1.0)*size-min(1.0,size)*offset;
}

// A folded iterated function system, distinct from the soil spectrum.
// Each fold yields two intersecting cleavage families. Cut inward only,
// so even arbitrarily many fine chips remain inside the block bounds.
// x is the carved distance, y is the dark vein mask and z is exposed quartz.
[noinline]
float3 strata_field(float3 p,RtField rock,float pixel) {
    float4 style=params.strata;
    float3 r=rock.radius.xyz;
    float feature=min(style.x,0.86*min(r.x,min(r.y,r.z)));
    float scale=feature;
    if (scale<=pixel || style.z<=0.) return 0.;
    float3 local=rotate_strike(p-rock.center.xyz,rock.shape.x);
    local.z-=rock.shape.z*local.x;
    float seed=frac(rock.shape.x*0.71+dot(rock.center.xyz,float3(0.37,0.16,0.51)));
    float3 q=local/scale;
    q.z*=1.+1.45*style.w;
    q+=seed*float3(3.63,-1.78,2.43);
    float width=max(pixel,max(abs(p.x),max(abs(p.y),abs(p.z)))*1.1920929e-7);
    // Perturb the parent in unwrapped coordinates. Without this term
    // translating by a mirror period repeats every descendant fracture.
    q+=0.46*sin(q.yzx*float3(1.73,-1.31,1.47)+0.57*q.zxy)
       +0.18*sin(q.zxy*float3(2.41,1.93,2.17)-0.38*q);
    float weight=1.;
    float3 result=0.;
    float3 shift=float3(0.81,0.42,1.17);
    [loop] while (scale>width) {
        // Rotate before mirroring. The next fold acts on the previous
        // fracture faces and inherits their orientation and offsets.
        float3 axis=float3(dot(q,float3(0.8,0.,-0.60)),dot(q,float3(-0.36,0.8,-0.48)),
                          dot(q,float3(0.48,0.6,0.64)));
        float3 fold=abs(axis+shift-4.*floor(0.25*(axis+shift)+0.5))-1.;
        float joint=abs(fold.x-0.29*fold.y+0.27*fold.z);
        float layer=abs(fold.z+0.18*fold.x-0.34*fold.y+0.17);
        float seam=min(joint,layer);
        float keep=1.-smoothstep(0.31,1.,width/scale);
        float crack=(1.-smoothstep(0.,0.105,seam))*smoothstep(0.04,0.54,abs(fold.y));
        float flake=abs(fold.x+0.41*fold.z-0.36*fold.y);
        float quartz=1.-smoothstep(0.,0.064,abs(layer-0.197+0.11*fold.y));
        result+=weight*float3(0.074*flake+0.058*crack+0.025*layer,crack,quartz)*keep;
        q=2.17*fold+0.21*fold.zxy;
        shift=shift.yzx*0.73+float3(0.33,0.59,0.17);
        scale/=2.17;
        weight*=style.y;
    }
    return result*float3(feature,1.,1.)*style.z;
}

float block_distance(float3 p,RtField rock,float pixel) {
    float d=block_base(p,rock);
    // Outside the surface d is already a safe lower bound. Stay continuous
    // near the root where the normal and the intersection need every fold.
    float size=min(params.strata.x,min(rock.radius.x,min(rock.radius.y,rock.radius.z)));
    if (d>0.14*size) return d;
    return d+strata_field(p,rock,pixel).x;
}

struct FieldHit {
    float t;
    float u;
    uint index;
    uint placement;
    bool granule;
    float3 grainNormal;
    float3 grainColor;
    float3 transmission;
};
static const uint bed_index = 0xffffffffu;

// Both shrubs and trees grow leaves with a horizontal span and vertical
// quadratic droop. Cup the blade across the midrib. In local coordinates
// the ray meets a quadratic in t, including for shadow and bounce rays.
float2 blade_along(RtField f) {
    return f.radius.xy/dot(f.radius.xy,f.radius.xy);
}
float2 blade_side(RtField f) {
    return normalize(float2(-f.radius.y,f.radius.x));
}
float blade_roll(RtField f) {
    return 0.86*(frac(f.shape.w*13.17)-0.5);
}
static const float cup=0.18;
float leaf_twist(RtField f) {
    return 0.74*(frac(31.71*f.shape.w+13.1*f.radius.x)-0.5);
}
float lamina_start(RtField f) {
    return 0.092+0.12*frac(f.shape.w*18.43);
}
float leaf_tissue(RtField f,float u) {
    float start=lamina_start(f);
    return smoothstep(start,start+0.055,u);
}
// Width in units of the blade radius. Narrow petiole, rounded asymmetrical
// shoulders, fine scallops and a short tip. The control hull bounds both sides.
float leaf_extent(RtField f,float u,float y) {
    float start=lamina_start(f);
    float t=saturate((u-start)/(1.-start));
    float seed=frac(f.shape.w*37.51);
    float fullness=pow(max(0.,4.*t*(1.-t)),0.52+0.23*seed);
    float shape=fullness*(0.92+(0.47-seed)*(t-0.5));
    float phase=seed*17.2+sign(y)*1.37;
    float margin=0.965+0.034*sin(11.*t+phase)+0.031*sin(27.*t+2.63*phase)
                 -0.038*abs(sin(71.*t+phase+1.41*sin(9.7*t)));
    return max(0.057*(1.-t),min(0.99,shape*margin));
}
bool quadratic_roots(float a,float b,float c,out float2 roots) {
    roots=0.;
    float disc=b*b-4.*a*c;
    if (disc<0.) return false;
    float q=-0.5*(b+(b<0. ? -1. : 1.)*sqrt(disc));
    if (q==0. && a==0.) return false;
    roots.x=q==0. ? 0. : c/q;
    roots.y=a==0. ? roots.x : q/a;
    return true;
}

// A strand segment is the union of spheres with linearly interpolated
// center and radius. Minimize squared distance minus radius squared in
// segment parameter u. An interior minimum gives a quadratic in ray time.
// Work relative to the projected start to preserve thin distant filaments.
static const float seed_kind=5.;
static const float strand_kind=6.;
static const float culm_kind=7.;
bool strand_hit(RtField f,float3 ro,float3 rd,float tMin,inout FieldHit hit) {
    float3 axis=f.radius.xyz;
    float r=f.radius.w, dr=f.shape.x-r;
    float base=dot(f.center.xyz-ro,rd);
    float3 q=(ro-f.center.xyz)+base*rd;
    float g=dot(axis,axis)-dr*dr;
    float m=dot(q,axis)+r*dr;
    float k=dot(rd,axis);
    // The sweep is convex, so any entry root is the first contact.
    if (g>0.) {
        // Recenter near the ray to avoid subtracting nearly equal
        // squared lengths when the radius is tiny relative to the axis.
        float3 projected=axis-k*rd;
        float span=dot(projected,projected);
        float offset=saturate(dot(q,projected)/max(span,1e-20));
        float3 local=q-offset*projected;
        float radius=lerp(r,f.shape.x,offset);
        float h=dot(local,axis)+radius*dr;
        float a=span-dr*dr, b=g*dot(local,rd)-h*k;
        float c=g*(dot(local,local)-radius*radius)-h*h;
        float2 roots;
        if (quadratic_roots(a,2.*b,c,roots)) {
            [unroll] for (int i=0;i<2;i++) {
                float s=roots[i], t=base+(s+offset*k);
                float u=offset+(h+s*k)/g;
                if (a*s+b<=0. && u>=0. && u<=1. && t>tMin && t<hit.t) {
                    hit.t=t;
                    hit.u=u;
                    return true;
                }
            }
        }
    }
    // When one sphere contains the other, only its boundary can be hit.
    [unroll] for (int j=0;j<2;j++) {
        if (g<=0. && j!=(dr>0. ? 1 : 0)) continue;
        float radius=j==0 ? r : f.shape.x;
        float3 v=q-float(j)*axis;
        float h=dot(v,rd);
        float3 perpendicular=v-h*rd;
        float disc=radius*radius-dot(perpendicular,perpendicular);
        if (disc<=0.) continue;
        float s=-h-sqrt(disc);
        if (g>0. && (j==0 ? m+s*k>0. : m+s*k<g)) continue;
        float t=base+s;
        if (t>tMin && t<hit.t) {
            hit.t=t;
            hit.u=float(j);
            return true;
        }
    }
    return false;
}

// The strand solver uses a unit ray. Convert both interval endpoints
// along with its direction, including for nonuniform scale and shear.
bool strand_instance_hit(uint id,float3 ro,float3 rd,uint2 exclude,bool shadow,inout FieldHit hit) {
    RtInstance inst=instances[id];
    float3 origin=instance_local(inst,ro,1.);
    float3 direction=instance_local(inst,rd,0.);
    float speed=length(direction);
    if (!(speed>0.) || !isfinite(speed)) return false;
    direction/=speed;
    float3 inv=inverse_ray(direction);
    float tMin=0.000004*speed;
    FieldHit local=(FieldHit)0;
    local.t=hit.t*speed;
    uint node=inst.span.y;
    uint end=inst.span.w;
    uint nearest=bed_index;
    while (node<end) {
        RtFieldNode b=field_nodes[node];
        if (!hit_aabb(b.bmin.xyz,b.bmax.xyz,origin,inv,tMin,local.t)) {
            node=uint(abs(b.bmin.w));
            continue;
        }
        node++;
        if (b.bmax.w==0.) continue;
        uint segment=uint(b.bmax.w)-1u;
        if (id==exclude.y && segment==exclude.x) continue;
        if (strand_hit(fields[segment],origin,direction,tMin,local)) {
            if (shadow) return true;
            nearest=segment;
        }
    }
    if (nearest==bed_index) return false;
    hit.index=nearest;
    hit.placement=id;
    hit.t=local.t/speed;
    hit.u=local.u;
    return true;
}

// Each dry blade is a tapered, folded ribbon swept along a parabola.
// Eliminating the transverse coordinate leaves a quadratic in stem time.
float3 grass_side(RtField f) {
    return safe_normalize(cross(f.radius.xyz,f.shape.xyz),float3(1.,0.,0.));
}
float3 grass_wing(RtField f,float3 side,float signY) {
    float roll=blade_roll(f);
    float3 fold=normalize(cross(side,f.radius.xyz+0.64*f.shape.xyz));
    return normalize(side+fold*(roll+0.31*signY));
}
float grass_offset(RtField f,float3 local,float u) {
    return dot(local-u*(f.radius.xyz+u*f.shape.xyz),grass_side(f));
}
float3 grass_normal(RtField f,float u,float y) {
    float3 wing=grass_wing(f,grass_side(f),y<0. ? -1. : 1.);
    return normalize(cross(f.radius.xyz+2.*u*f.shape.xyz,wing));
}

float grass_width(RtField f,float u) {
    return f.radius.w*(1.-u)*(0.74+0.64*u);
}

bool grass_hit(RtField f,float3 ro,float3 rd,inout FieldHit hit) {
    float3 side=grass_side(f);
    float3 rel=f.center.xyz-ro;
    bool found=false;
    [unroll] for (int wing=0;wing<2;wing++) {
        float signY=wing==0 ? -1. : 1.;
        float3 across=grass_wing(f,side,signY);
        float3 plane=cross(rd,across);
        float det=dot(plane,plane);
        if (det<1.e-10) continue;
        float2 roots;
        if (!quadratic_roots(dot(f.shape.xyz,plane),dot(f.radius.xyz,plane),dot(rel,plane),roots)) continue;
        [unroll] for (int i=0;i<2;i++) {
            float u=roots[i];
            if (u<=0. || u>=1.) continue;
            float3 center=rel+u*(f.radius.xyz+u*f.shape.xyz);
            float t=dot(cross(center,across),plane)/det;
            if (t<=0.00012 || t>=hit.t) continue;
            float y=signY*dot(t*rd-center,across);
            float width=grass_width(f,u);
            if (y<0. || y>width) continue;
            hit.u=u;
            hit.t=t;
            found=true;
        }
    }
    return found;
}

bool thin_blade(RtField f) { return f.center.w==4. || f.center.w==2.; }

float leaf_midrib(float y,float radius,float pixel) {
    float width=max(0.055*radius,pixel*0.55);
    return exp(-abs(y)/width)*(0.055*radius/width);
}

float3 blade_normal(RtField f,float u,float y) {
    float twist=leaf_twist(f);
    float2 grad=(f.radius.z+2.*u*f.shape.z+twist*y)*blade_along(f)
                +(blade_roll(f)+twist*(u-0.5)+2.*cup*y/f.radius.w)*blade_side(f);
    return normalize(float3(-grad,1.));
}

float blade_offset(RtField f,float3 local,float u) {
    return f.center.w==2. ? grass_offset(f,local,u) : dot(local.xy,blade_side(f));
}
float3 thin_normal(RtField f,float u,float y) {
    return f.center.w==2. ? grass_normal(f,u,y) : blade_normal(f,u,y);
}

// Beer attenuation through a thin blade. Chlorophyll transmits more green,
// older leaves more amber. A thicker central rib blocks the direct beam.
float3 leaf_filter(RtField f,float3 p,float3 rd,float u,float pixel) {
    bool grass=f.center.w==2.;
    float y=blade_offset(f,p-f.center.xyz,u);
    float cosine=abs(dot(rd,thin_normal(f,u,y)));
    float thickness=(1.+1.3*leaf_midrib(y,f.radius.w,pixel)*params.botany.w)/max(0.32,cosine);
    if (grass) return exp(-thickness*float3(1.84,2.18,3.54));
    return leaf_tissue(f,u)*exp(-thickness*lerp(float3(3.47,2.28,4.41),float3(2.56,2.15,4.04),saturate(f.shape.w)));
}

// Intersect the folded lamina as a solid when its thickness is resolvable.
// The band around the quadratic stays within the existing control hull:
// roll, twist and cup consume at most 0.795 radii, relief under 0.1.
float leaf_resolution(RtField f,float pixel) {
    return params.botany.w*(1.-smoothstep(0.035,0.16,pixel/f.radius.w));
}

// The two closest sites in a volume define a branching cell wall.
// Fold the next generation into the parent, reducing height with diameter.
// Return displacement, cell-wall pigmentation and internal density.
[noinline]
float3 leaf_cells(float3 p,float scale,float pixel) {
    float3 q=p/scale;
    float width=max(pixel/scale,1.e-7*max(1.,length(q)));
    float3 result=0.;
    float amplitude=1.,pigment=1.;
    uint seed=35731u;
    [loop] while (width<0.58) {
        float2 pair=microstructure(q,seed,true).xy;
        float gap=pair.y-pair.x;
        float wall=(1.-smoothstep(0.,0.115,gap))*(1.-smoothstep(0.71,1.,pair.y));
        float bulb=0.45-pair.x;
        float keep=1.-smoothstep(0.12,0.58,width);
        result+=keep*float3(amplitude*(0.057*bulb+0.011*wall),pigment*wall,pigment*bulb);
        q=2.73*float3(dot(q,float3(0.36,-0.8,0.48)),dot(q,float3(0.48,0.6,0.64)),
                      dot(q,float3(-0.8,0.,0.6)))+float3(0.17*gap,-0.21*bulb,0.15*bulb);
        width*=2.73;
        seed+=11939u;
        amplitude*=0.35;
        pigment*=0.75;
    }
    return result;
}

float leaf_gap(RtField f,float3 p,float pixel) {
    float u=dot(p.xy,blade_along(f));
    float y=dot(p.xy,blade_side(f));
    float r=f.radius.w;
    float end=max(-u,u-1.)*length(f.radius.xy);
    float edge=max(end,abs(y)-r*leaf_extent(f,u,y));
    float z=p.z-u*(f.radius.z+u*f.shape.z)-y*(blade_roll(f)+leaf_twist(f)*(u-0.5)+cup*y/r);
    float strength=leaf_resolution(f,pixel);
    float tissue=leaf_tissue(f,u);
    float scale=min(params.botany.y,r);
    float rib=leaf_midrib(y,r,pixel);
    float halfDepth=strength*r*lerp(0.037,0.012+0.021*rib,tissue);
    float amplitude=strength*tissue*scale;
    float clearance=abs(z)-halfDepth-amplitude*0.058;
    // Switch before the envelope goes tangent, so a ray skimming an
    // empty region does not converge to the bound instead of the surface.
    float bound=max(clearance,edge);
    if (bound>max(0.014*r,2.*pixel)) return bound;
    float relief=0.;
    if (amplitude>0.) relief=leaf_cells(p,scale,pixel).x;
    float bevel=0.88*halfDepth;
    float2 q=float2(edge,abs(z-amplitude*relief)-halfDepth)+bevel;
    return min(max(q.x,q.y),0.)+length(max(q,0.))-bevel;
}

float2 curve_interval(RtField f,float3 rel,float3 rd) {
    float3 mid=0.5*f.radius.xyz, tip=f.radius.xyz+f.shape.xyz;
    float3 inv=inverse_ray(rd);
    float3 lo=(min(0.,min(mid,tip))-f.radius.w-rel)*inv;
    float3 hi=(max(0.,max(mid,tip))+f.radius.w-rel)*inv;
    float3 enter=min(lo,hi),leave=max(lo,hi);
    return float2(max(enter.x,max(enter.y,enter.z)),min(leave.x,min(leave.y,leave.z)));
}

[noinline]
bool lamina_hit(RtField f,float3 rel,float3 rd,float base,float width,float cone,inout FieldHit hit) {
    float2 interval=curve_interval(f,rel,rd);
    float t=max(0.00012-base,interval.x);
    float end=min(hit.t-base,interval.y);
    if (end<=t) return false;
    float2 along=blade_along(f);
    float2 side=blade_side(f);
    // Clip to the blade in its own frame before evaluating any cell fields.
    float2 o=float2(dot(rel.xy,along),dot(rel.xy,side));
    float2 d=float2(dot(rd.xy,along),dot(rd.xy,side));
    float2 inv=inverse_ray(float3(d,1.)).xy;
    float2 lo=(float2(0.,-f.radius.w)-o)*inv;
    float2 hi=(float2(1.,f.radius.w)-o)*inv;
    float2 enter=min(lo,hi),leave=max(lo,hi);
    t=max(t,max(enter.x,enter.y));
    end=min(end,min(leave.x,leave.y));
    float du=abs(d.x),dv=abs(d.y);
    float dz=max(abs(f.radius.z),abs(f.radius.z+2.*f.shape.z))+0.37*f.radius.w;
    float rate=max(1.,abs(rd.z)+du*dz+dv+0.43);
    float previous=t;
    [loop] for (int i=0;i<384 && t<=end;i++) {
        float pixel=max(1.e-8,width+(t+base)*cone);
        float gap=leaf_gap(f,rel+t*rd,pixel);
        float tolerance=max(0.026*pixel,1.e-8);
        if (gap<=tolerance) {
            // The minimum stride is smaller than the resolved blade
            // thickness. Refine the first crossing to the ray footprint.
            [loop] for (int j=0;j<10 && gap < -tolerance && t-previous>tolerance;j++) {
                float m=0.5*(previous+t);
                float v=leaf_gap(f,rel+m*rd,max(1.e-8,width+(m+base)*cone));
                if (v>0.) previous=m;
                else { t=m; gap=v; }
            }
            hit.t=t+base;
            hit.u=saturate(o.x+t*d.x);
            return true;
        }
        previous=t;
        float stride=max(0.048*pixel,0.005*f.radius.w*leaf_resolution(f,pixel));
        t+=max(gap,stride)/rate;
    }
    return false;
}

bool blade_hit(RtField f,float3 ro,float3 rd,float width,float cone,inout FieldHit hit) {
    float2 side=blade_side(f);
    float2 along=blade_along(f);
    float3 rel=ro-f.center.xyz;
    float base=-dot(rel,rd);
    rel+=base*rd;
    if (leaf_resolution(f,width+max(0.,base)*cone)>0.)
        return lamina_hit(f,rel,rd,base,width,cone,hit);
    float u=dot(rel.xy,along),du=dot(rd.xy,along);
    float v=dot(rel.xy,side),dv=dot(rd.xy,side);
    float twist=leaf_twist(f);
    float roll=blade_roll(f)+twist*(u-0.5), bend=cup/f.radius.w;
    float a=f.shape.z*du*du+bend*dv*dv+twist*du*dv;
    float b=(f.radius.z+2.*f.shape.z*u+twist*v)*du+(roll+2.*bend*v)*dv-rd.z;
    float c=u*(f.radius.z+f.shape.z*u)+v*(roll+bend*v)-rel.z;
    float2 roots;
    if (!quadratic_roots(a,b,c,roots)) return false;
    bool found=false;
    [unroll] for (int i=0;i<2;i++) {
        float t=roots[i];
        float s=u+t*du;
        if (s<=0. || s>=1. || base+t<=0.00012 || base+t>=hit.t) continue;
        float y=v+t*dv;
        if (abs(y)>f.radius.w || abs(y)>f.radius.w*leaf_extent(f,s,y)) continue;
        hit.t=base+t;
        hit.u=s;
        found=true;
    }
    return found;
}

// Resolve woody stems as tapered swept solids. For these curves the nearest
// point on the axis changes along the ray, especially near the branch collar.
// Small twigs still use the curve intersection.
bool woody_stem(RtField f) { return f.center.w==3. && f.radius.w>=0.008; }

float3 wood_point(RtField f,float3 local,float u) {
    return local-0.61*u*(f.radius.xyz+u*f.shape.xyz);
}

// All fluting and fissures are inset from the swept radius, preserving
// the control hull used to bound the branch. Return relief and cavity.
[noinline]
float2 bark_relief(float3 coord,float scale,float pixel) {
    float3 q=coord/scale;
    float width=pixel/scale;
    float2 relief=0.;
    float amp=1.;
    uint seed=19181u;
    // Each octave cuts the boundaries between irregular 3D cells.
    // Rotate child cells and bend them around the parent's cracks.
    [loop] while (width<1.) {
        float2 pair=microstructure(q,seed,true).xy;
        float edge=pair.y-pair.x;
        float crack=(1.-smoothstep(0.,0.123,edge))*(1.-smoothstep(0.86,1.,pair.y));
        float keep=amp*(1.-smoothstep(0.16,1.,width));
        relief+=keep*float2(0.106*crack+0.082*pair.x,crack);
        q=2.39*float3(dot(q,float3(0.8,0.6,0.)),dot(q,float3(-0.48,0.64,0.6)),
                     dot(q,float3(0.36,-0.48,0.8)))+float3(0.17*edge,-0.16*pair.x,0.13*edge);
        seed+=7013u;
        amp*=0.46;
        width*=2.39;
    }
    return relief;
}

[noinline]
float wood_gap(RtField f,float3 local,float pixel,out float u) {
    float3 b=f.radius.xyz,c=f.shape.xyz;
    float3 chord=b+c;
    u=saturate(dot(local,chord)/max(1.e-10,dot(chord,chord)));
    [unroll] for (int i=0;i<3;i++) {
        float3 axis=b+2.*u*c;
        u=saturate(u+dot(axis,local-u*(b+u*c))/max(1.e-10,dot(axis,axis)));
    }
    float3 delta=local-u*(b+u*c);
    float radius=f.radius.w*(1.-0.64*u-0.14*smoothstep(0.,0.19,u));
    float gap=length(delta)-radius;
    float scale=min(params.botany.x,0.82*f.radius.w);
    if (gap>0.22*scale || params.botany.z<=0. || scale<=pixel) return gap;
    float2 relief=bark_relief(wood_point(f,local,u),scale,pixel);
    return gap+params.botany.z*min(scale,0.81*radius)*relief.x;
}

[noinline]
bool wood_hit(RtField f,float3 ro,float3 rd,float width,float cone,bool shadow,inout FieldHit hit) {
    float3 rel=ro-f.center.xyz;
    float2 interval=curve_interval(f,rel,rd);
    float t=max(0.000004,interval.x);
    float previous=t;
    float end=min(hit.t,interval.y);
    [loop] for (int k=0;k<88 && t<end;k++) {
        float u;
        float pixel=max(1.e-8,width+t*cone);
        float gap=wood_gap(f,rel+t*rd,pixel,u);
        float tolerance=max(1.e-6,min(pixel*0.031,f.radius.w*0.005));
        if (gap<=tolerance) {
            if (shadow) return true;
            // The carved surface is not an exact distance function.
            // Bracket overshoots before evaluating contact shadows.
            [loop] for (int j=0;j<7 && gap < -tolerance && t-previous>tolerance;j++) {
                float m=0.5*(previous+t);
                float v;
                float d=wood_gap(f,rel+m*rd,max(1.e-8,width+m*cone),v);
                if (d>0.) previous=m;
                else { t=m; u=v; gap=d; }
            }
            hit.u=u;
            hit.t=t;
            return true;
        }
        previous=t;
        t+=max(max(tolerance,t*1.1920929e-7), gap*(gap>0.15*f.radius.w ? 0.74 : 0.43));
    }
    return false;
}

// Straight seed heads have elliptical profiles. Transform into sphere
// space so the end remains visible even when viewed along the stalk.
float3 seed_space(RtField f,float3 v) {
    float3 axis=f.radius.xyz;
    float inv=rsqrt(dot(axis,axis));
    axis*=inv;
    return v+axis*((2.*f.radius.w*inv-1.)*dot(v,axis));
}
bool seed_hit(RtField f,float3 ro,float3 rd,inout FieldHit hit) {
    float3 rel=ro-f.center.xyz-0.5*f.radius.xyz;
    float base=-dot(rel,rd);
    float3 q=seed_space(f,rel+rd*base);
    float3 d=seed_space(f,rd);
    float2 roots;
    if (!quadratic_roots(dot(d,d),2.*dot(d,q),dot(q,q)-f.radius.w*f.radius.w,roots)) return false;
    float t=base+min(roots.x,roots.y);
    if (t<=0.00012) t=base+max(roots.x,roots.y);
    if (t<=0.00012 || t>=hit.t) return false;
    hit.u=saturate(0.5+dot(rel+t*rd,f.radius.xyz)/dot(f.radius.xyz,f.radius.xyz));
    hit.t=t;
    return true;
}

float stem_radius(RtField f,float u) {
    // Small branches still carry leaves close to their ends.
    return f.radius.w*(1.-(f.center.w==culm_kind ? 0.32 : 0.64)*u);
}

// Minimize squared distance to a parabolic stem in the ray's normal plane.
// Two initial intervals cover curved twigs and stalks.
bool curve_hit(RtField f,float3 ro,float3 rd,inout FieldHit hit) {
    float3 a=f.center.xyz-ro;
    float3 b=f.radius.xyz,c=f.shape.xyz;
    float3 x=a-rd*dot(rd,a), y=b-rd*dot(rd,b), z=c-rd*dot(rd,c);
    float u=0.0;
    float best=1e10;
    [unroll] for (int i=0;i<2;i++) {
        float h=0.5*float(i);
        float3 o=x+h*(y+h*z), v=y+(2.0*h+0.5)*z;
        float k=h+clamp(-dot(o,v)/max(1e-12,dot(v,v)),0.0,0.5);
        [unroll] for (int j=0;j<2;j++) {
            float3 d=y+2.0*k*z;
            k=saturate(k-dot(x+k*(y+k*z),d)/max(1e-12,dot(d,d)));
        }
        float3 residual=x+k*(y+k*z);
        float error=dot(residual,residual);
        if (error<best) {best=error; u=k;}
    }
    float radius=stem_radius(f,u);
    if (best>=radius*radius) return false;
    float t=dot(a+u*(b+u*c),rd)-sqrt(radius*radius-best);
    if (t<=0.00012 || t>=hit.t) return false;
    hit.t=t;
    hit.u=u;
    return true;
}

bool block_hit(RtField f,float3 ro,float3 rd,float width,float cone,bool shadow,inout FieldHit hit) {
    float3 p=rotate_strike(ro-f.center.xyz,f.shape.x);
    float3 d=rotate_strike(rd,f.shape.x);
    float3 r=f.radius.xyz;
    float span=r.x*(1.0+abs(f.shape.y));
    float3 e=float3(span,r.y,r.z+abs(f.shape.z)*span)*(f.center.w==0.0?1.39:1.03);
    float3 idir=inverse_ray(d);
    float3 l=(-e-p)*idir, h=(e-p)*idir;
    float3 lo=min(l,h),hi=max(l,h);
    float t=max(0.00015,max(lo.x,max(lo.y,lo.z)));
    float end=min(hit.t,min(hi.x,min(hi.y,hi.z)));
    if (t>=end) return false;
    float max_stride=(f.center.w==0.0 ? 0.009 : 0.027)*min(r.x,min(r.y,r.z));
    float previous=t;
    float step_scale=f.center.w==0.0 ? 0.49 : 0.78;
    for (uint iter=0u;iter<160u && t<end;++iter) {
        float pixel=max(width+t*cone,t*1.1920929e-7);
        float epsilon=min(0.00145,pixel*0.064);
        float stride=min(max_stride,max(0.42*pixel,t*1.1920929e-7));
        float gap=block_distance(ro+rd*t,f,pixel);
        if (gap<=epsilon) {
            if (shadow) return true;
            // A minimum stride traverses almost-tangent rays without exhausting
            // the iteration budget. Refine a bracket rather than shading past it.
            if (gap<0.0) {
                for (uint j=0u;j<5u;j++) {
                    float mid=0.5*(previous+t);
                    if (block_distance(ro+rd*mid,f,pixel)>0.0) previous=mid;
                    else t=mid;
                }
            }
            hit.t=t;
            return true;
        }
        previous=t;
        t+=max(stride,step_scale*gap);
    }
    return false;
}

// Trace loose 3D grains embedded in the displaced bed. Bins are a spatial
// index for Poisson impulses, never sample positions. Each grain has one
// world-space center and an independently turned, flattened ellipsoid.
// Measure distances relative to the near point to avoid cancellation.
[noinline]
void trace_grains(float3 ro,float3 rd,float entry,float closest,float footprint,bool shadow,inout FieldHit hit) {
    float3 world=ro+rd*closest;
    float precision=max(max(abs(world.x),abs(world.y)),abs(world.z))*1.1920929e-7;
    float pixel=max(precision,footprint);
    float size=min(0.0026,params.bed.x*0.0546);
    uint seed=7483u;
    float xy2=max(1.e-9,dot(rd.xy,rd.xy));
    float envelope=bed_amplitude()/(1.-params.bed.y);
    [loop] while (size>pixel*0.62 && entry<hit.t) {
        // Restrict the search to the local crest. The bed and large rocks
        // already bound the far end. Shadow rays start on that crest.
        float reach=size*min(15.,2.4/max(0.06,abs(rd.z)));
        float t=max(entry,closest-reach);
        float end=min(closest+reach,hit.t);
        float span=2.4*size;
        float visibility=1.-smoothstep(0.65,1./0.62,pixel/size);
        // A straight ray moves monotonically on both axes. A repeated bin
        // must therefore occur in the immediately preceding rectangle.
        // Intersect each new bin over the remaining ray, not just one step.
        int2 previousLo=1,previousHi=0;
        [loop] while (t<min(end,hit.t)) {
            float next=min(end,t+span);
            if (next<=t) break;
            float3 origin=ro+rd*t;
            float2 stop=ro.xy+rd.xy*next;
            int2 lo=int2(floor((min(origin.xy,stop)-size)/span));
            int2 hi=int2(floor((max(origin.xy,stop)+size)/span));
            [loop] for (int y=lo.y;y<=hi.y;y++) [loop] for (int x=lo.x;x<=hi.x;x++) {
                int2 key=int2(x,y);
                if (all(key>=previousLo) && all(key<=previousHi)) continue;
                float2 from=origin.xy-float2(key)*span;
                uint state=seed+uint(key.x)*0x8da6b343u+uint(key.y)*0xd8163841u;
                float countSample=rand01(state);
                // Coarse fragments are sparse. Finer silt packs the gaps.
                uint count=size>0.002 ?
                    uint(countSample>0.72615)+uint(countSample>0.95852)
                   +uint(countSample>0.99570)+uint(countSample>0.99966) : poisson_two(countSample);
                [loop] for (uint i=0;i<count;++i) {
                    if (rand01(state)<0.28+0.47*params.bed.w) continue;
                    float cx=rand01(state);
                    float cy=rand01(state);
                    uint mineral=pcg_hash(state);
                    float2 delta=from-float2(cx,cy)*span;
                    float r=size*(0.48+0.52*float(mineral&255u)/255.);
                    float2 nearest=delta+rd.xy*clamp(-dot(delta,rd.xy)/xy2,0.,end-t);
                    if (dot(nearest,nearest)>r*r) continue;
                    float3 shape=float3(1.,0.53+0.47*float((mineral>>8)&255u)/255.,
                                        0.47+0.42*float((mineral>>16)&255u)/255.);
                    float angle=float(mineral>>24)*0.024543693;
                    float burial=min(1.,(0.38+0.69*frac(float(mineral&65535u)*0.01523))*params.bed.z/0.65);
                    float offset=r*shape.z*(burial*visibility-1.);
                    float3 inv=1./(r*shape);
                    float3 q=rotate_strike(float3(delta,0.),angle)*inv;
                    float3 d=rotate_strike(rd,angle)*inv;
                    float a=dot(d,d);
                    // Test the entire possible range of ellipsoid elevations
                    // before evaluating either pass of the recursive anchor.
                    // In unit sphere space, distance² to the ray decomposes
                    // into XY miss² and vertical error² times |d.xy|²/|d|².
                    float planar=dot(d.xy,d.xy);
                    float approach=-dot(q.xy,d.xy)/max(planar,1.e-20);
                    float2 miss=q.xy+approach*d.xy;
                    float room=1.0001-dot(miss,miss);
                    if (room<0.) continue;
                    float2 center=origin.xy-delta;
                    float base=coarse_bed(center);
                    float dz=origin.z+approach*rd.z-base-offset;
                    // h*(0.72+0.28*h) is in [-0.44,1]. Pad for rounding.
                    float excess=max(dz-envelope,-0.44*envelope-dz)-4.*precision;
                    if (excess>0. && excess*excess*inv.z*inv.z*planar>a*room) continue;
                    float z=land_height(center,r*0.39,base)+offset;
                    q.z=(origin.z-z)*inv.z;
                    float b=dot(q,d);
                    float disc=b*b-a*(dot(q,q)-1.);
                    if (disc<=0.) continue;
                    float root=(-b-sqrt(disc))/a;
                    float exitT=(-b+sqrt(disc))/a;
                    // Intersect a worn kernel with oblique fracture planes.
                    // Each slab can reject the interval or become the entry face.
                    float3 face=q+root*d;
                    float flake=frac(float(mineral>>16)*0.0417);
                    float tilt=0.52*(flake-0.5);
                    [unroll] for (int k=0;k<3;++k) {
                        float3 axis=k==0 ? float3(0.79,tilt,0.62) :
                                    (k==1 ? float3(-0.51,0.62,0.59) : float3(tilt,-0.89,0.47));
                        float v=dot(d,axis);
                        float o=dot(q,axis);
                        float slab=0.59+0.42*frac(flake+0.371*float(k));
                        float signV=v<0. ? -1. : 1.;
                        float invV=signV/max(1.e-8,abs(v));
                        float start=(-signV*slab-o)*invV;
                        if (start>root) { root=start; face=-signV*axis; }
                        exitT=min(exitT,(signV*slab-o)*invV);
                    }
                    if (root>=exitT) continue;
                    float dist=t+root;
                    if (dist<=0.000003 || dist>=hit.t || dist>end) continue;
                    hit.t=dist;
                    hit.index=bed_index;
                    hit.placement=bed_index;
                    hit.granule=true;
                    if (shadow) return;
                    hit.grainNormal=normalize(rotate_strike(face*inv,-angle));
                    float tone=frac(float(mineral&65535u)*0.03741);
                    hit.grainColor=lerp(float3(0.189,0.118,0.071),float3(0.53,0.389,0.252),tone);
                    if (flake<0.09) hit.grainColor*=float3(0.23,0.28,0.37);
                    if (flake>0.91) hit.grainColor*=float3(1.23,1.41,1.54);
                    hit.u=r;
                }
            }
            previousLo=lo;
            previousHi=hi;
            t=next;
        }
        size*=0.314;
        seed+=34981u;
    }
}

// The nonnegative bank is convex, so the highest value of this upper
// bound relative to a ray lies at an endpoint. The path shoulders add at
// most 2*0.138, and the sum of all coarse ripple amplitudes is 0.112.
float bank_clearance(float3 p) {
    return p.z-params.slope.x*p.y-max(0.,params.slope.z)*bank(p.x-params.slope.y);
}

[noinline]
bool landscape_trace(float3 ro,float3 rd,float limit,uint2 exclude,bool shadow,float width,out FieldHit hit) {
    hit.placement=bed_index;
    hit.granule=false;
    hit.transmission=1.;
    hit.grainNormal=0.;
    hit.grainColor=0.;
    float entry=limit;
    float closest=limit;
    float minimum=1.e10;
    hit.t=limit;
    hit.index=bed_index;
    hit.u=0.0;
    float t=0.000004;
    float last=0.;
    float rate=max(0.15,0.64*length(rd.xy)+0.138*(abs(rd.x)+abs(params.path.y*params.path.z*rd.y))
        +max(0.,params.slope.z*rd.x)+max(0.,params.slope.w*rd.y/6.)+params.slope.x*rd.y-rd.z);
    // The infinite tail is bounded by a geometric series. Outside that
    // envelope the coarse bank suffices. Within it follow the fractal in 3D.
    float envelope=bed_amplitude()/(1.-params.bed.y);
    float cone=shadow ? params.sampling.x : abs(params.weight_z)/params.zoom;
    float near_rate=rate+1.85*params.bed.z;
    float bedEnd=min(limit,60.);
    float ceiling=0.388+max(0.,params.slope.w)+envelope+0.004;
    // The bank is convex, so clearance above its upper envelope is
    // concave along the ray. Once both endpoints clear the ceiling,
    // the entire remaining segment misses, even on a sloping bank.
    bool clearEnd=bank_clearance(ro+bedEnd*rd)>ceiling;
    for (uint j=0u; j<320u && t<bedEnd; ++j) {
        float3 p=ro+t*rd;
        if (clearEnd && bank_clearance(p)>ceiling) break;
        float gap=p.z-coarse_bed(p.xy);
        float pixel=width+t*cone;
        float clearance=gap-envelope;
        float stride=clearance/rate;
        if (clearance<0.004) {
            entry=min(entry,t);
            if (pixel<params.bed.x) gap-=bed_relief_3d(p,pixel);
            if (gap<minimum) {minimum=gap; closest=t;}
            float tolerance=max(t*1.1920929e-7,pixel*0.027);
            if (gap<=tolerance) {
                if (shadow) return true;
                if (gap<0.0) {
                    for (int k=0;k<7;k++) {
                        float m=(last+t)*0.5;
                        if (bed_gap(ro+rd*m,width+m*cone)>0.) last=m;
                        else t=m;
                    }
                }
                hit.t=t;
                break;
            }
            stride=max(stride,gap/near_rate);
        }
        last=t;
        t+=max(max(t*1.1920929e-7,pixel*0.21),stride);
    }
    float3 inv=inverse_ray(rd);
    uint node=0u;
    while (node<uint(params.land.w)) {
        RtFieldNode b=field_nodes[node];
        if (b.bmin.w<0. || !hit_aabb(b.bmin.xyz,b.bmax.xyz,ro,inv,0.000004,hit.t)) {
            node=uint(abs(b.bmin.w));
            continue;
        }
        node++;
        // Analytic leaves contain exactly one field. Internal nodes have none.
        if (b.bmax.w==0.) continue;
        if (b.bmax.w<0.) {
            if (strand_instance_hit(uint(-b.bmax.w)-1u,ro,rd,exclude,shadow,hit) && shadow) return true;
            continue;
        }
        uint id=uint(b.bmax.w)-1u;
        RtField f=fields[id];
        if (id==exclude.x && f.center.w!=0.0 && !woody_stem(f)) continue;
        bool found;
        if (f.center.w==4.) found=blade_hit(f,ro,rd,width,cone,hit);
        else if (f.center.w==2.) found=grass_hit(f,ro,rd,hit);
        else if (woody_stem(f)) found=wood_hit(f,ro,rd,width,cone,shadow,hit);
        else if (f.center.w==strand_kind) found=strand_hit(f,ro,rd,0.000004,hit);
        else if (f.center.w==seed_kind) found=seed_hit(f,ro,rd,hit);
        else if (f.center.w>=2.0) found=curve_hit(f,ro,rd,hit);
        else found=block_hit(f,ro,rd,width,cone,shadow,hit);
        if (found) {
            if (shadow && thin_blade(f)) {
                // Traversal is unordered. Multiply each leaf once and retain
                // the whole segment for opaque occluders and other leaves.
                hit.transmission*=leaf_filter(f,ro+hit.t*rd,rd,hit.u,width+hit.t*cone);
                if (all(hit.transmission<0.001)) return true;
                hit.t=limit;
                continue;
            }
            hit.placement=bed_index;
            hit.index=id;
            if (shadow) return true;
        }
    }
    if (entry<hit.t && params.bed.z>0.) trace_grains(ro,rd,entry,closest,width+closest*cone,shadow,hit);
    return hit.t<limit;
}

float3 field_normal(float3 p,FieldHit hit,float pixel) {
    if (hit.granule) return hit.grainNormal;
    bool ground=hit.index==bed_index;
    RtField f=(RtField)0;
    if (!ground) f=fields[hit.index];
    if (f.center.w==strand_kind)
        return safe_normalize(p-f.center.xyz-hit.u*f.radius.xyz,float3(0.,0.,1.));
    float thickness=f.center.w==4. ? leaf_resolution(f,pixel)*f.radius.w : 0.;
    float resolved=smoothstep(0.03,0.34,0.024*thickness/pixel);
    bool lamina=resolved>0.;
    if (ground || woody_stem(f) || lamina) {
        // All solid fields require a Z derivative. Use the same tetrahedral stencil.
        float h=max(pixel*0.33,2.3841858e-7*max(abs(p.x),max(abs(p.y),abs(p.z))));
        if (lamina) h=max(1.e-8,min(h,0.005*thickness));
        else if (!ground) h=clamp(h,1.e-6,f.radius.w*0.036);
        float3 grad=0.;
        [loop] for (int i=0;i<4;i++) {
            float3 d=float3(i<2 ? 1. : -1., (i&1)==0 ? 1. : -1., i==0||i==3 ? 1. : -1.);
            float u;
            if (ground) grad+=d*bed_gap(p+d*h,pixel);
            else if (lamina) grad+=d*leaf_gap(f,p-f.center.xyz+d*h,pixel);
            else grad+=d*wood_gap(f,p-f.center.xyz+d*h,pixel,u);
        }
        if (lamina) {
            float3 sheet=blade_normal(f,hit.u,blade_offset(f,p-f.center.xyz,hit.u));
            if (dot(grad,sheet)<0.) sheet=-sheet;
            return normalize(lerp(sheet,safe_normalize(grad/h,sheet),resolved));
        }
        return safe_normalize(grad/h,float3(0.,0.,1.));
    }
    if (thin_blade(f)) return thin_normal(f,hit.u,blade_offset(f,p-f.center.xyz,hit.u));
    if (f.center.w==seed_kind) {
        float3 d=p-f.center.xyz-0.5*f.radius.xyz;
        return safe_normalize(seed_space(f,seed_space(f,d)),float3(0.,0.,1.));
    }
    if (f.center.w>=2.0) {
        float3 axis=normalize(f.radius.xyz+2.0*hit.u*f.shape.xyz);
        float3 d=p-f.center.xyz-hit.u*(f.radius.xyz+hit.u*f.shape.xyz);
        return safe_normalize(d-axis*dot(axis,d),float3(0.0,0.0,1.0));
    }
    float3 n;
    float e=min(max(0.42*pixel,2.3841858e-7*max(abs(p.x),max(abs(p.y),abs(p.z)))),0.095*min(f.radius.x,min(f.radius.y,f.radius.z)));
    [unroll] for (int i=0;i<3;++i) {
        float3 h=float3(0.0);
        h[i]=e;
        n[i]=block_distance(p+h,f,pixel)-block_distance(p-h,f,pixel);
    }
    return safe_normalize(n,float3(0.0,0.0,1.0));
}

// Anisotropic bark furrows follow the curved stem. Leaves have a central
// rib, paired secondary veins and a finer 3D pigmentation field.
void plant_material(RtField f,float3 p,float u,float pixel,inout float3 color,inout float3 n,inout float trans) {
    bool wood=f.center.w==3.;
    bool leaf=thin_blade(f);
    bool grass=f.center.w==2.;
    float strength=wood ? params.botany.z : (leaf ? params.botany.w : 1.);
    if (strength<=0.) return;
    float scale=wood ? params.botany.x : (leaf ? params.botany.y : 2.*f.radius.w);
    float3 local=p-f.center.xyz;
    if (f.center.w==strand_kind) {
        scale=2.*max(f.radius.w,f.shape.x);
        local-=u*f.radius.xyz;
    }
    float3 axis=wood || leaf ? normalize(f.radius.xyz+2.*u*f.shape.xyz) : 0.;
    float3 slope=0.;
    if (pixel<scale) {
        float3 point=wood ? wood_point(f,local,u) : local;
        if (grass) point-=0.94*u*(f.radius.xyz+u*f.shape.xyz);
        SurfaceDetail detail=surface_detail(point/scale,pixel/scale,0.72,false);
        float grain=detail.layers.x;
        if (wood) {
            float size=min(scale,0.82*f.radius.w);
            float cavity=pixel<size ? saturate(bark_relief(point,size,pixel).y) : 0.;
            float4 fleck=0.;
            float coverage=1.-smoothstep(0.06,0.25,pixel/scale);
            if (coverage>0.) fleck=coverage*microstructure(4.3*point/scale,3143u);
            float weather=saturate(0.52+0.21*detail.layers.y+0.16*fleck.x);
            float3 patina=lerp(float3(0.076,0.042,0.024),float3(0.203,0.176,0.142),weather);
            color=lerp(color,patina*clamp(1.+0.17*grain+0.26*fleck.x-0.79*cavity,0.18,1.6),
                       strength*(1.-smoothstep(0.34,1.,pixel/scale)));
            float3 grad=0.032*detail.slope+0.044*fleck.yzw;
            slope=grad-0.61*dot(grad,axis)*axis;
        } else {
            if (leaf && !grass) {
                float mottling=smoothstep(0.87,2.14,detail.layers.z+0.41*grain);
                color=lerp(color,float3(0.235,0.125,0.028),0.42*mottling*strength);
            }
            color*=max(0.25,1.+strength*0.13*grain);
            slope=0.017*detail.slope;
        }
    }
    if (leaf && pixel<f.radius.w) {
        float3 side=grass ? grass_side(f) : float3(blade_side(f),0.);
        float y=blade_offset(f,local,u);
        float r=f.radius.w;
        float bladeLength=length(f.radius.xyz);
        float x=u*bladeLength;
        float mid=leaf_midrib(y,r,pixel);
        float vein=0.;
        float3 grad=mid*sign(y)*side;
        // Descend into each parent vein interval. Parallel fibers split
        // lengthwise in grass, oblique lateral ribs fork in broad leaves.
        float span=grass ? 0.49*r : (0.61+0.18*f.shape.w)*r;
        float2 v=float2(x,abs(y));
        float3 dx=grass ? axis : bladeLength*float3(blade_along(f),0.);
        float3 dy=sign(y)*side;
        float weight=1.;
        float seed=f.shape.w+(grass ? 0. : 0.107*sign(y));
        [loop] while (span>pixel) {
            float phase=1.87*v.x/span+seed*4.1;
            float bend=0.082*sin(phase);
            float db=0.082*1.87*cos(phase);
            float3 dv=grass ? dy+0.17*db*dx : (1.-db*v.y/span)*dx-(0.68+bend)*dy;
            float d=grass ? v.y+0.17*span*bend : v.x-(0.68+bend)*v.y;
            float offset=(frac(d/span+seed+0.5)-0.5)*span;
            float size=(grass ? 0.047 : 0.029)*span;
            float width=max(size,pixel*0.55);
            float line=weight*(1.-smoothstep(0.16,1.,pixel/span))*exp(-abs(offset)/width)*size/width;
            vein+=line;
            grad+=line*sign(offset)*safe_normalize(dv,side);
            dx=grass ? 0.57*dx : dy+0.23*dv;
            dy=grass ? dv : sign(offset)*dv;
            v=grass ? float2(v.x*0.57,offset) : float2(v.y+0.23*offset,abs(offset));
            seed=frac(1.77*seed+0.39);
            weight*=0.57;
            span*=0.42;
        }
        float fade=(1.-smoothstep(0.25,1.,pixel/r))*(grass ? 1. : leaf_tissue(f,u));
        float mask=strength*fade;
        if (!grass) {
            float lateral=abs(y)/r;
            float edge=smoothstep(-0.085,0.,lateral-leaf_extent(f,u,y));
            float3 cells=leaf_cells(local,min(params.botany.y,r),pixel);
            float walls=saturate(0.49*cells.y);
            float veinTint=saturate(0.59*mid+0.26*vein+0.13*edge+0.21*walls);
            color*=clamp(1.+mask*(0.49*cells.z-0.14*walls),0.48,1.42);
            trans*=1.-mask*0.23*walls;
            color=lerp(color,float3(0.32,0.34,0.092),mask*veinTint);
            trans*=1.+mask*(0.42*edge-0.14*mid);
        } else color*=1.+mask*(mid+0.58*vein)*float3(0.39,0.32,0.16);
        trans*=max(0.08,1.-mask*(0.81*mid+0.29*vein));
        slope-=0.20*fade*grad;
    }
    n=normalize(n-strength*(slope-n*dot(slope,n)));
}

float3 field_material(float3 p,float3 view,float pixel,float period,bool soil,inout float3 n,out float2 ar) {
    float3 q=p/period+float3(0.43,0.61,0.17);
    float footprint=pixel*rsqrt(max(0.06,abs(dot(n,view))));
    // Use the same differential spectrum for matte deposits and polished
    // surfaces. Material response determines relief, not the sampling limit.
    SurfaceDetail detail=surface_detail(q*1.61,1.61*footprint/period,soil ? 0.86 : 0.78,true);
    float4 strata=detail.layers;
    float4 grain=detail.fine*float4(0.81,0.24,0.24,0.24);
    if (soil) strata*=lerp(0.52,0.94,params.bed.w);
    float4 body=0.92*strata;
    float crack=max(0.,1.-5.5*abs(body.x+0.28*body.z));
    float4 a=float4(body.x-0.74*crack,0.61*body.y+0.98*grain.x,body.z,body.w);
    float4 b=float4(0.62*strata.z+0.94*grain.y-crack,0.65*strata.w+grain.x,
                    0.51*strata.x+1.12*grain.z,0.51*strata.y+1.12*grain.w);
    // Packed row-major 8 -> 16 -> 8 MLP with ReLU. Both layers and biases
    // are trained. Outputs are linear color, AO, tangent normal XY, roughness, height.
    uint base=soil ? 0u : 70u;
    float4 h[4];
    [unroll] for (uint j=0;j<4;j++) {
        h[j]=params.decoders[base+32+j];
        [unroll] for (uint k=0;k<4;k++) {
            uint row=base+j*8+k*2;
            h[j][k]+=dot(params.decoders[row],a)+dot(params.decoders[row+1],b);
        }
        h[j]=max(h[j],0.);
    }
    float4 result[2];
    [unroll] for (uint group=0;group<2;group++) {
        result[group]=params.decoders[base+68+group];
        [unroll] for (uint c=0;c<4;c++) {
            [unroll] for (uint j=0;j<4;j++)
                result[group][c]+=dot(h[j],params.decoders[base+36+16*group+4*c+j]);
        }
    }
    float4 color=saturate(result[0]);
    float4 surface=saturate(result[1]);
    float2 slope=2.*surface.xy-1.;
    float relief=soil ? 0.006 : 0.019;
    float3 grad=float3(slope,0.)*(soil ? 0.38 : 0.77)-relief*detail.slope
                -(soil ? 0.006 : 0.014)*detail.fine.yzw;
    n=normalize(n+grad-n*dot(n,grad));
    ar=float2(color.w,saturate(sqrt(surface.z*surface.z+detail.variance*relief*relief)));
    if (soil) {
        color.rgb*=lerp(float3(1.),float3(0.43,0.348,0.254),params.bed.w);
        ar.y=lerp(ar.y,0.91,params.bed.w);
    }
    return color.rgb*(0.79+0.42*surface.w)*max(0.35,1.+0.102*grain.x);
}

// Spectral bands in the cloud deck and mountain profile have no grid or shared period.
float air_band(float2 p) {
    float4 phase=float4(dot(p,float2(3.23,-1.67)),dot(p,float2(2.37,4.31)),
                        dot(p,float2(-4.62,0.72)),dot(p,float2(-0.97,-3.78)));
    return dot(sin(phase+0.87*cos(phase.yzwx)),float4(0.31,0.27,0.23,0.19));
}

float3 horizon(float3 rd,float3 sun,float pixel) {
    float h=rd.z;
    float mu=saturate(dot(rd,sun));
    float3 sky=lerp(float3(1.39,0.98,0.72),float3(0.135,0.264,0.493),smoothstep(0.02,0.46,h));
    float2 uv=rd.xy*rsqrt(0.054+max(0.,h)*max(0.,h));
    float2 q=uv*float2(0.69,0.61)+float2(1.64,3.55);
    float body=air_band(q);
    float cloud=body;
    float amp=0.46;
    for (int i=0;i<6;i++) {
        q=float2(1.64*q.x-1.24*q.y,1.24*q.x+1.64*q.y)+body*0.42;
        body=air_band(q);
        cloud+=amp*body;
        amp*=0.56;
    }
    float cover=smoothstep(-0.14,0.64,cloud)*smoothstep(0.03,0.24,h);
    sky=lerp(sky,lerp(float3(2.15,1.72,1.48),float3(0.48,0.44,0.46),smoothstep(0.14,0.91,cloud)),cover);
    sky+=params.sun.rgb*params.light_dir.w*(0.061*pow(mu,21.)+0.55*pow(mu,187.)+2.51*pow(mu,1600.));
    float az=atan2(rd.x,rd.y);
    if (h<0.235) {
        for (int j=0;j<4;j++) {
            float row=float(j);
            float x=az+3.017*row;
            float elevation=0.116-0.023*row+0.031*sin(x*6.77+1.5)+0.012*cos(x*17.13);
            float scale=1.0;
            float face=0.0;
            float warp=sin(x*17.18)*0.3;
            for (int i=0;i<8;i++) {
                float f=31.1*scale;
                float band=1.0-smoothstep(0.75,2.9,pixel*f);
                if (band<=0.0) break;
                float z=f*x+warp;
                float ridge=sin(z)+0.47*sin(1.712*z+2.15);
                elevation+=(0.71-abs(ridge))*band*0.012/pow(scale,1.17);
                float valley=z+(elevation-h)*f*(0.32+0.21*sin(13.*x))+0.81*sin(z*0.63+h*f*0.49);
                face+=band*(0.67-abs(sin(valley)))*rsqrt(scale);
                warp=ridge*0.68;
                scale*=1.94;
            }
            if(h<elevation) {
                float light=smoothstep(-0.72,0.94,face);
                float3 rock=lerp(float3(0.165,0.129,0.124),float3(0.49,0.36,0.25),light);
                float3 veil=float3(0.54,0.49,0.54)+float3(0.21,0.09,0.031)*pow(mu,14.0);
                sky=lerp(rock,veil,0.83-0.145*row+0.10*saturate((elevation-h)*14.0));
            }
        }
    }
    return sky;
}

struct BounceGuide {
    float3 indirect;
    float3 color;
    float3 normal;
    float depth;
    float motion; // signed coverage: wind positive, water negative
};

// A peeled camera ray starts partway along the original ray. Its
// depth and footprint still refer to the original camera position.
struct LandscapeRay {
    float3 start;
    float limit;
    uint2 exclude;
    float depth;
};

[noinline]
float3 landscape_light(LandscapeRay ray,float3 ro,float3 rd,float3 sun,float pixel,float path,
                       float4 diffuse_uv,bool volumeShadow,out FieldHit first,out BounceGuide guide) {
    guide=(BounceGuide)0;
    first=(FieldHit)0;
    float3 radiance=0.;
    float3 throughput=1.;
    float rayWidth=volumeShadow ? 0. : pixel*(ray.depth+path);
    uint depth=uint(params.sampling.w);
    // Keep the sun and surface queries at the same call site. Drivers can
    // inline the entire implicit intersection program at every call.
    float3 lightOrigin=0., direct=0., weight=0., ambient=0.;
    float diffuse=0.;
    [loop] for (uint step=0u;step<2u*(depth+1u);++step) {
        uint bounce=step/2u;
        bool shadow=(step&1u)!=0u;
        if (shadow && diffuse<=0.) continue;
        FieldHit hit;
        bool found=landscape_trace(shadow ? lightOrigin : ray.start,shadow ? sun : rd,
            shadow ? 44. : ray.limit,ray.exclude,shadow || volumeShadow,rayWidth,hit);
        if (volumeShadow) return found ? float3(0.) : hit.transmission;
        if (shadow) {
            if (!found) {
                float3 lit=hit.transmission*params.sun.rgb*params.light_dir.w*diffuse*direct;
                if (has_volume()) lit*=visibility_fog(world_axes(lightOrigin)*params.land.x,world_axes(sun),1.e5);
                if (bounce==0u) guide.indirect=lit;
                radiance+=weight*lit;
            }
            continue;
        }
        if (bounce==0u) {
            hit.t+=ray.depth;
            first=hit;
            if (!found) return 0.;
        } else if (!found) {
            // Sun visibility is already sampled at the previous surface.
            radiance+=throughput*eval_sky(rd.xzy);
            break;
        }
        float3 p=ro+hit.t*rd;
        float foot=max(1.e-8,pixel*(hit.t+path));
        float3 surface=p;
        float widthLocal=foot;
        bool placed=hit.placement!=bed_index;
        if (placed) {
            RtInstance inst=instances[hit.placement];
            surface=instance_local(inst,p,1.);
            widthLocal*=max(length(inst.row_x.xyz),max(length(inst.row_y.xyz),length(inst.row_z.xyz)));
        }
        float3 n=field_normal(surface,hit,widthLocal);
        float3 geom=n;
        if (placed) geom=transform_normal(instances[hit.placement],n,-rd);
        if (dot(geom,rd)>0.0) { n=-n; geom=-geom; }
        float3 albedo;
        float2 ar=float2(1.0);
        float trans=0.0;
        float ao=1.0;
        float kind=-1.0;
        if (hit.index!=bed_index) kind=fields[hit.index].center.w;
        if (hit.granule) {
            albedo=hit.grainColor;
            if (foot<0.24*hit.u) {
                SurfaceDetail chips=surface_detail(p/hit.u,foot/hit.u,0.77,false);
                albedo*=clamp(1.+0.12*chips.layers.x,0.45,1.58);
                n=normalize(n-0.026*(chips.slope-n*dot(n,chips.slope)));
            }
            ar=float2(1.,0.68);
        } else if (kind<2.0) {
            float period=kind<0.0 ? 1.78 : (kind==0.0 ? 1.94 : 0.36);
            // Diffuse transport averages fine material structure over a wider cone.
            float width=bounce==0u ? foot : max(foot,0.12*hit.t);
            albedo=field_material(p,rd,width,period,kind<0.,n,ar);
            if (kind>=0.0) {
                RtField f=fields[hit.index];
                float3 cuts=strata_field(p,f,width);
                albedo*=1.-0.51*saturate(cuts.y);
                albedo=lerp(albedo,float3(0.53,0.414,0.298),0.24*saturate(cuts.z));
                ar.y=clamp(ar.y+0.24*cuts.y-0.32*cuts.z,0.14,1.);
                albedo*=lerp(float3(0.59,0.48,0.43),float3(1.24,1.14,0.99),frac(f.shape.x*7.3));
                if (kind==0.0) {
                    float e=min(0.2,0.26*f.radius.z);
                    ao=0.44+0.56*saturate(block_distance(p+geom*e,f,foot)/e);
                }
            }
        } else {
            float age=fields[hit.index].shape.w;
            if (kind==2. || kind==culm_kind) {
                float dry=saturate(0.79*age+0.48*hit.u);
                albedo=lerp(float3(0.069,0.091,0.028),float3(0.342,0.206,0.073),dry);
                trans=kind==culm_kind ? 0.23 : 0.67;
            } else if (kind==3.0) {
                albedo=float3(0.107,0.060,0.031);
                trans=0.;
            } else if (kind==4.0) {
                RtField f=fields[hit.index];
                float dry=smoothstep(0.42,1.,age);
                float tissue=leaf_tissue(f,hit.u);
                float3 green=lerp(float3(0.026,0.065,0.019),float3(0.089,0.144,0.035),age);
                float3 pigment=lerp(green,float3(0.185,0.146,0.049),dry*dry);
                pigment*=0.81+0.24*hit.u+0.12*frac(age*57.71);
                if (geom.z<0.) pigment=lerp(pigment,float3(0.143,0.181,0.084),0.29);
                albedo=lerp(float3(0.127,0.101,0.031),pigment,tissue);
                ar.y=0.44+0.21*dry;
                trans=tissue*(1.04+0.17*age);
            } else if (kind==strand_kind) {
                RtField strand=fields[hit.index];
                albedo=linear_rgb8(uint(strand.shape.w));
                ao=0.62+0.38*lerp(strand.shape.y,strand.shape.z,hit.u);
                trans=0.;
                ar.y=0.57;
            } else {
                albedo=lerp(float3(0.146,0.094,0.038),float3(0.354,0.234,0.102),age);
                trans=0.16;
            }
            if (kind!=strand_kind) ao=0.46+0.54*hit.u;
            plant_material(fields[hit.index],surface,hit.u,widthLocal,albedo,n,trans);
            if (placed) {
                RtInstance inst=instances[hit.placement];
                n=transform_normal(inst,n,geom);
                albedo*=linear_rgb8(inst.span.z);
            }
        }
        float cosine=dot(n,sun);
        diffuse=params.light_dir.w>0. ? max(0.0,cosine)+trans*max(0.0,-cosine) : 0.;
        ray.exclude=uint2(hit.index,hit.placement);
        weight=throughput;
        rayWidth=foot;
        float bias=kind<0. ? max(0.000001,foot*0.13) : clamp(foot*0.31,0.00035,0.003);
        if (kind==3. || kind==strand_kind) bias=max(0.000004,0.32*foot);
        float3 start=p+geom*(kind==0.0?max(0.000008,foot*0.51):bias);
        lightOrigin=(kind==4. || kind==2.) && dot(sun,geom)<0. ? p-geom*bias : start;
        direct=albedo;
        if (diffuse>0. && cosine>0. && (kind<2.0 || kind==4. || kind==strand_kind)) {
            float3 H=safe_normalize(sun-rd,n);
            float nv=max(0.035,dot(n,-rd)), nh=saturate(dot(n,H));
            float alpha=clamp(ar.y*ar.y*(kind<0.?0.92:0.59),0.13,0.95);
            float a2=alpha*alpha;
            float d=1.0+(a2-1.0)*nh*nh;
            float v=0.5/(cosine*sqrt(a2+(1.-a2)*nv*nv)+nv*sqrt(a2+(1.-a2)*cosine*cosine));
            float fresnel=0.042+0.958*pow(1.0-saturate(dot(sun,H)),5.);
            direct+=min(0.36,fresnel*a2*v/(d*d))*(kind<0.0?0.15:(kind==4.?0.24:0.46));
        }
        if (bounce==0u) {
            guide.normal=geom;
            guide.depth=hit.t;
            guide.color=albedo;
            guide.motion=kind>=2. ? 1. : 0.;
        }
        // Cosine sampling cancels the Lambertian cosine / pi and the PDF.
        throughput*=saturate(ao*ar.x*albedo);
        // Sample both sides of thin foliage with a single bounce. The
        // projected diffuse weights are 1 for reflection and trans for
        // transmission. Remap the selected interval to a full cosine lobe.
        float back=(kind==4. || kind==2.) ? trans : 0.;
        if (bounce==depth) {
            float sky=0.3475, gradient=0.1025*n.z;
            float irradiance=sky*(1.+back)+gradient*(1.-back);
            ambient=throughput*(params.sky_top.rgb*irradiance+(1.+back)*float3(0.065,0.039,0.023));
            continue;
        }
        path+=hit.t;
        float2 uv=bounce==0u ? diffuse_uv.xy : diffuse_uv.zw;
        uv.x*=1.+back;
        bool reverse=back>0. && uv.x>=1.;
        if (reverse) uv.x=saturate((uv.x-1.)/back);
        throughput*=1.+back;
        ro=reverse ? p-geom*bias : start;
        rd=cosine_hemisphere(n,uv);
        if (dot(rd,geom)<0.) rd=reflect(rd,geom);
        if (reverse) rd=-rd;
        ray.start=ro;
        ray.limit=68.;
    }
    radiance+=ambient;
    float veil=0.76*smoothstep(12.,55.,first.t);
    guide.indirect=(radiance-guide.indirect)*(1.-veil);
    return lerp(radiance,float3(0.60,0.54,0.52),veil);
}

// Integrate irregular, wind-aligned wave packets over logarithmic wave
// numbers. Gravity and surface tension disperse the ripples. Random phases
// are constant over the entire shot and independent of the camera samples.
float3 pool_normal(float2 p,float3 view,float pixel) {
    float incidence=max(0.12,-view.z);
    float footprint=pixel/incidence;
    float depth=max(0.,params.water.x-land_height(p,footprint));
    float time=params.water.w;
    float2 wind=float2(0.87,0.493);
    float2 drift=p-wind*(0.26*time);
    float swell=air_band(drift*0.37);
    float2 grad=float2(0.);
    uint rng=uint(params.land.z)+53719u;
    [loop] for(uint i=0u;i<32u;i++) {
        float k=5.2*exp2((float(i)+rand01(rng))*0.196);
        if (k*pixel>3.3) break;
        float angle=0.515+(rand01(rng)+rand01(rng)-1.)*2.47;
        float2 dir=float2(cos(angle),sin(angle));
        float omega=sqrt((9.81+0.000073*k*k)*k);
        float phase=dot(p,dir)*k+6.283185*rand01(rng)-omega*time;
        float envelope=dot(drift,dir.yx*float2(1.,-1.))*sqrt(k)*0.36;
        float packet=0.64+0.36*sin(envelope+rand01(rng)*6.283185+1.23*swell);
        // Project the ray cone onto the water. A grazing ray stretches
        // its footprint along the view, leaving transverse waves resolved.
        float stretch=dot(dir,view.xy)/incidence;
        float frequency=k*pixel*sqrt(1.+stretch*stretch);
        float band=(1.-smoothstep(0.6,3.3,frequency))*rsqrt(1.+0.000069*k*k);
        grad+=dir*(band*packet*cos(phase+0.68*swell));
    }
    float amplitude=0.45*params.water.y*smoothstep(0.,0.07,depth)*(1.+0.37*swell);
    return normalize(float3(-amplitude*grad,1.));
}

struct PlantContact {
    float3 position;
    float u;
    uint index;
    uint placement;
};

[noinline]
float3 landscape_radiance(float3 origin,float3 dir,float3 light,float choice,float offset,float4 diffuse_uv,out BounceGuide guide,out PlantContact contact) {
    contact=(PlantContact)0;
    contact.index=bed_index;
    float unit=params.land.x;
    float3 ro=landscape_axes(to_world(origin,1.0))/unit;
    float3 rd=normalize(landscape_axes(to_world(dir,0.0)));
    float3 sun=normalize(landscape_axes(to_world(light,0.0)));
    float pixel=abs(params.weight_z)/params.zoom;
    float pool=(ro.z-params.water.x)/max(1e-6,-rd.z);
    bool water=params.water.z>0. && rd.z<0. && pool>0. && pool<68.;
    float limit=water ? pool : 68.;
    float fogLimit=limit*unit;
    float3 fog=params.haze.rgb;
    float tau=0.;
    bool volumeShadow=false;
    float scatterWeight=1.;
    float3 radiance=0., visibility=1.;
    guide=(BounceGuide)0;
    // Use one trace and shading call site for camera, peeled leaves, and
    // the two water paths. GPU backends may otherwise inline the complete
    // BVH traversal and material program separately for each path.
    float3 start=ro,ray=rd,reflected=0.;
    float depth=0.,fresnel=0.;
    uint exclude=bed_index;
    bool underwater=false;
    // At most three peeled leaves, the water interface, refraction,
    // reflection and one visibility query for the scattering sample.
    [loop] for (int layer=0;layer<7;layer++) {
        FieldHit hit;
        bool inPool=fresnel>0.;
        float path=inPool ? pool : 0.;
        LandscapeRay segment={start,limit-depth,uint2(exclude,bed_index),depth};
        BounceGuide g;
        float3 shaded=landscape_light(segment,inPool ? start : ro,ray,sun,pixel,path,diffuse_uv,volumeShadow,hit,g);
        if (volumeShadow) {
            fog+=shaded*params.scatter.rgb*params.sun.rgb*params.light_dir.w*scatter_phase(rd,sun)*scatterWeight;
            break;
        }
        bool found=g.depth>0.;
        if (layer==0) fogLimit=hit.t*unit;
        if (water && !found) {
            start=ro+pool*rd;
            float3 n=pool_normal(start.xy,rd,pixel*pool);
            if (params.temporal.x>0. && layer==0) {
                guide.depth=pool;
                guide.motion=-1.;
                guide.normal=n;
                guide.color=float3(0.13,0.21,0.22);
            }
            reflected=reflect(rd,n);
            reflected.z=abs(reflected.z);
            ray=refract(rd,n,1./1.333);
            fresnel=0.02037+0.97963*pow(1.-saturate(dot(-rd,n)),5.);
            underwater=true;
            water=false;
            depth=0.;
            limit=68.;
            exclude=bed_index;
            continue;
        }
        if (!found) shaded=horizon(ray,sun,pixel);
        if (underwater) {
            float3 beer=exp(-params.water.z*float3(1.49,0.74,0.57)*hit.t);
            float3 transmitted=lerp(float3(0.013,0.041,0.047),shaded*0.66,beer);
            radiance+=visibility*(1.-fresnel)*transmitted;
            visibility*=fresnel;
            ray=reflected;
            diffuse_uv=1.-diffuse_uv;
            underwater=false;
            continue;
        }
        if (layer==0) {
            guide=g;
            if (g.motion>0.) {
                contact.position=ro+hit.t*rd;
                contact.u=hit.u;
                contact.index=hit.index;
                contact.placement=hit.placement;
            }
        }
        // Camera transmission stops after three blades. Only the front
        // layer contributes a guide for the diffuse resolve.
        if (found && !inPool && layer<3 && hit.index!=bed_index) {
            RtField f=fields[hit.index];
            float3 p=ro+hit.t*rd;
            if (thin_blade(f)) {
                float3 tr=leaf_filter(f,p,rd,hit.u,pixel*hit.t);
                if (any(visibility*tr>=0.001)) {
                    if (layer==0) {
                        guide.indirect*=1.-tr;
                        guide.color*=1.-tr;
                    }
                    radiance+=visibility*(1.-tr)*shaded;
                    visibility*=tr;
                    exclude=hit.index;
                    depth=hit.t;
                    start=p;
                    continue;
                }
            }
        }
        radiance+=visibility*shaded;
        tau=params.haze.w*fogLimit;
        if (!has_volume()) break;
        float location;
        float3 eye=world_axes(ro)*unit;
        float3 view=world_axes(rd);
        tau=optical_depth(eye,view,fogLimit,pixel,offset,choice,location);
        fog=params.sky_top.rgb*params.scatter.rgb*0.68;
        if (tau<=0. || params.light_dir.w<=0.) break;
        // Density-weighted sampling needs attenuation to the sample
        // and from there to the light. Normalize for the final fog mix.
        float visibilityToLight=visibility_fog(eye,view,location)
            *visibility_fog(eye+location*view,world_axes(sun),1.e5);
        scatterWeight=visibilityToLight*(tau<1.e-4 ? 1. : tau/(1.-exp(-tau)));
        volumeShadow=true;
        start=ro+rd*(location/unit);
        ray=sun;
        depth=0.;
        limit=46.;
        exclude=bed_index;
    }
    float tr=exp(-tau);
    guide.indirect*=tr;
    return lerp(fog,radiance,tr);
}
