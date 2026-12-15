cbuffer Motion : register(b0) {
    float time;
    float impact;
    float press;
    float pixelScale;
    float2 up;
    float2 tipInPatch;
};
struct Sample {
    float4 surface; // elevation, surface gradients and current strength
    float4 flow;    // horizontal drift and resting depth above the glass
};
cbuffer Currents:register(b1) {
    Sample cells[32*44];
};
struct Vertex {
    float4 position:POSITION;
    float4 normal:NORMAL;
    float4 detail:TEXCOORD;
};
struct Varying {
    float4 clip:SV_POSITION;
    float4 pointDepth:TEXCOORD0;
    float3 baseNormal:TEXCOORD1;
    float4 slope:TEXCOORD2;
    float3 flow:TEXCOORD3;
    float3 lens:TEXCOORD4;
    float3 layer:TEXCOORD5;
};

struct Sea {
    float3 offset;
    float2 gradient;
    float3 strain;
    float3 curvature;
};
// Gerstner displacement and the symmetric derivative of horizontal
// displacement. Its determinant measures local surface compression.
void swell(inout Sea sea,float2 p,float2 dir,float lengthWave,float steepness,float phase) {
    float k=6.2831853/lengthWave;
    float s,c;
    sincos(k*dot(p,dir)-sqrt(196*k)*time+phase,s,c);
    sea.offset+=float3(dir*c,s)*steepness/k;
    sea.gradient+=dir*(c*steepness);
    float3 strain=float3(dir.x*dir.x,dir.y*dir.y,dir.x*dir.y)*s*steepness;
    sea.strain-=strain;
    sea.curvature-=k*strain;
}
Varying pose(Vertex v) {
    float3 p=v.position.xyz;
    uint a=(uint)v.detail.x,b=a+(uint)v.detail.w;
    float2 f=v.detail.yz;
    float4 surface=lerp(lerp(cells[a].surface,cells[a+1].surface,f.x),
        lerp(cells[b].surface,cells[b+1].surface,f.x),f.y);
    float3 flow=lerp(lerp(cells[a].flow,cells[a+1].flow,f.x),
        lerp(cells[b].flow,cells[b+1].flow,f.x),f.y).xyz;
    float3 n=v.normal.xyz;
    float flex=smoothstep(3,56,p.y)*(1-smoothstep(482,522,p.y));
    // Let a deep swell rise farther than a trough can drain the shallows.
    float limit=surface.x>0 ? 24 : min(17,flow.z*0.75);
    float surge=limit*tanh(surface.x/limit)*flex;
    float2 q=(p.xy-flow.xy*flex)*float2(1,1.26)+float2(0.16,-0.31)*p.z;
    float dist=length(p.xy-float2(-58.5,527));
    float ripple=dist-440*impact;
    float wavelet=exp(-ripple*ripple/4100-1.48*impact);
    float energy=0.84+0.35*surface.w;
    Sea sea=(Sea)0;
    swell(sea,q,float2(0.28,0.96),176,0.37,1.2);
    swell(sea,q,float2(-0.56,0.83),119,0.26,4.5);
    swell(sea,q,float2(0.78,0.626),86,0.19,0.3);
    swell(sea,q,float2(-0.12,0.993),67,0.16,2.7);
    swell(sea,q,float2(-0.87,0.493),47,0.115,4.2);
    swell(sea,q,float2(0.49,0.872),35,0.095,0.5);
    swell(sea,q,float2(-0.36,0.933),24,0.078,3.4);
    swell(sea,q,float2(0.95,-0.312),18,0.058,1.7);
    float2 dir=(p.xy-float2(-58.5,527))/max(1,dist);
    sea.offset.z+=wavelet*sin(ripple*0.108)*4;
    sea.gradient+=dir*wavelet*cos(ripple*0.108)*0.4;
    sea.gradient+=clamp(surface.yz,-0.9,0.9)*flex*0.72;
    float3 strain=sea.strain*energy;
    float det=(1+strain.x)*(1+strain.y)-strain.z*strain.z;
    float3 offset=sea.offset*energy;
    float2 displaced=p.xy+flex*(offset.xy*0.18+n.xy*offset.z*0.10)+n.xy*surge*0.78;
    displaced.x+=press*5*n.x*smoothstep(430,488,p.y)*(1-smoothstep(490,525,p.y));
    float z=p.z+n.z*(offset.z*flex+surge);
    Varying o;
    o.clip=float4(displaced.x/392,(displaced.y-271)/336,0.5-z/512,1);
    o.pointDepth=v.position;
    o.baseNormal=n;
    o.slope=float4(sea.gradient*energy,offset.z+surge*0.48,det);
    o.flow=float3(q+offset.xy*0.28,wavelet);
    o.lens=sea.curvature;
    o.layer=float3(max(5,flow.z+surge+offset.z*0.42),surface.w,surge);
    return o;
}

float hash(float2 p) {
    float3 v=frac(float3(p.xyx)*float3(0.1031,0.1030,0.0973));
    v+=dot(v,v.yzx+33.33);
    return frac((v.x+v.y)*v.z);
}
float noise(float2 p) {
    float2 f=frac(p),i=floor(p);
    f=f*f*(3-2*f);
    return lerp(lerp(hash(i),hash(i+float2(1,0)),f.x),
                lerp(hash(i+float2(0,1)),hash(i+1),f.x),f.y);
}
float3 sky(float3 r) {
    float horizon=exp(-abs(r.y+0.22)*5);
    float3 color=lerp(float3(0.035,0.064,0.084),float3(0.68,0.77,0.81),smoothstep(-0.26,0.44,r.y));
    color+=float3(0.29,0.33,0.34)*horizon;
    color+=float3(0.24,0.23,0.21)*smoothstep(0.28,0.65,r.y)*smoothstep(0.17,0.64,-r.x+0.18*r.z);
    return color;
}

Texture2D<float4> desktop : register(t0);
float4 sampleDesktop(float2 p) {
    // Outside the captured rectangle Load returns transparent black.
    float2 q=p-0.5;
    int3 base=int3(floor(q),0);
    float2 t=frac(q);
    return lerp(lerp(desktop.Load(base),desktop.Load(base+int3(1,0,0)),t.x),
        lerp(desktop.Load(base+int3(0,1,0)),desktop.Load(base+int3(1,1,0)),t.x),t.y);
}

// Air beads rise in screen space. Small changes of aspect and sideways
// drift keep the specular rim from looking like a repeating dot pattern.
float3 bubbles(float2 p,float scale,float rate,float seed) {
    float2 uv=p/scale-float2(seed,time*rate);
    float2 cell=floor(uv);
    float a=hash(cell+seed), b=hash(cell+5.41);
    float2 xy=frac(uv)-0.5+0.48*(float2(a,b)-0.5);
    xy.x+=sin(0.35*p.y/scale+seed+time*2.3)*0.061;
    xy.y*=0.95+0.15*cos(3*time+53*a);
    xy/=0.026+0.12*pow(b,4);
    float d=length(xy);
    float rim=exp(-16*(d-0.83)*(d-0.83));
    float glint=exp(-11*dot(xy-float2(-0.32,0.42),xy-float2(-0.32,0.42)));
    return float3(rim,glint,1-smoothstep(0.15,1,d))*smoothstep(0.46,0.65,a);
}
float4 shade(Varying i):SV_TARGET {
    clip(i.pointDepth.w);
    float3 p=i.pointDepth.xyz;
    float2 q=i.flow.xy;
    float2 right=float2(up.y,-up.x);
    float2 micro=float2(noise(q*0.117-time*0.84),noise(q*0.18+time*0.91))-0.5;
    float3 hull=normalize(i.baseNormal);
    float2 slope=i.slope.xy*0.78+micro*0.08;
    float3 n=normalize(hull-float3(slope,0)*(0.38+0.76*hull.z));
    float3 view=float3(0,0,1);
    float3 reflected=reflect(-view,n);
    float3 r=float3(dot(reflected.xy,right),dot(reflected.xy,up),reflected.z);
    float fresnel=0.0204+0.9796*pow(1-saturate(n.z),5);
    float3 light=normalize(float3(-0.46,0.78,0.51));
    float spec=saturate(dot(light,r));
    float glitter=pow(spec,58)*0.32+pow(spec,12)*0.21;
    float3 ray=refract(-view,n,0.7502);
    // Follow the transmitted ray to a local curved patch of the glass
    // core. The normal there changes with both ray direction and depth.
    float incidence=max(0.36,-dot(ray,hull));
    float distanceInWater=min(2*p.z,i.layer.x/incidence);
    float2 floorPt=p.xy+ray.xy*distanceInWater;
    float3 tangent=ray-hull*dot(ray,hull);
    float3 glassNormal=normalize(hull+tangent*distanceInWater/(44+0.85*p.z));
    float3 bounce=reflect(ray,glassNormal);
    float3 glassRay=float3(dot(bounce.xy,right),dot(bounce.xy,up),bounce.z);
    float glassLight=pow(saturate(dot(glassRay,light)),36);
    // Approximate the refracted footprint with the wave Hessian. A
    // compressed footprint concentrates light inside the water.
    float3 lens=i.lens*(distanceInWater*0.62);
    float area=abs((1+lens.x)*(1+lens.y)-lens.z*lens.z);
    float caustic=1/(1+area*area*36);
    float depth=saturate(0.42*p.z/82+0.58*distanceInWater/58);
    float facing=dot(up,n.xy)*0.5-dot(right,n.xy)*0.32;
    // Pale, soft reflections leave most of the color to the material
    // behind the water. Long paths absorb slightly more warm light.
    float elevation=saturate(0.48+i.slope.z*0.016+facing*0.64);
    float3 deep=float3(0.046,0.188,0.20);
    float3 shallow=float3(0.62,0.82,0.81);
    float3 water=lerp(deep,shallow,saturate(elevation-depth*0.37));
    float3 transmission=exp(-float3(0.0029,0.0011,0.0010)*distanceInWater);
    float core=smoothstep(4,22,p.z);
    water=lerp(water,sky(glassRay),0.26*core);
    water+=float3(0.94,0.98,1)*(0.26*glassLight*core+0.15*caustic);
    float2 inner=float2(dot(floorPt,right),dot(floorPt,up));
    float3 bead=(bubbles(inner,39,1.14,3.5)+bubbles(inner,21,1.47,26.1))*smoothstep(0.1,0.52,depth);
    water=water*(1-0.20*bead.z)+float3(0.82,0.93,0.96)*(0.27*bead.x+0.44*bead.y);
    water+=float3(0.09,0.13,0.13)*i.flow.z;
    float skyWeight=smoothstep(-1.0,-0.22,r.z);
    water=lerp(water,sky(r)*(0.5+0.50*skyWeight),0.38+0.46*fresnel);
    water+=float3(1,0.99,0.95)*glitter;
    float compression=1-i.slope.w;
    float grains=noise(q*0.31+micro*1.3);
    float pockets=noise(q*0.076+micro*0.4-time*0.4);
    // A surge breaks into soft foam only where the short waves bunch up.
    float breaker=smoothstep(7,21,i.layer.z)*smoothstep(0.17,0.85,i.layer.y);
    float foam=smoothstep(0.53,0.86,compression+grains*0.30+pockets*0.25-0.22+i.flow.z*0.18+i.layer.y*0.09+breaker*0.38);
    foam*=smoothstep(0.05,0.48,hull.z);
    water=lerp(water,float3(0.89,0.95,0.94),foam*(0.22+0.25*grains));
    float alpha=0.37+0.105*depth+0.17*fresnel+0.06*foam+0.16*glitter;
    // Keep the exact contact point easy to find on a pale slide.
    float tip=smoothstep(508,524,p.y);
    alpha=lerp(alpha,0.77,tip);
    water=lerp(water,float3(0.16,0.31,0.34)+0.36*water,tip);
    float3 color=saturate(water)*alpha;
    if (pixelScale>0) {
        // Trace through water into glass and back through the far side.
        // The path is in mesh coordinates. SV_Position includes displacement.
        float3 glassDir=refract(ray,glassNormal,1.333/1.50);
        float2 bend=ray.xy*distanceInWater+glassDir.xy*max(0,p.z-distanceInWater)*1.35;
        float2 local=i.clip.xy-float2(333.5,80);
        float2 direct=tipInPatch+pixelScale*float2(dot(local,float2(up.y,up.x)),dot(local,float2(-up.x,up.y)));
        float2 screen=direct+pixelScale*float2(dot(bend,right),-dot(bend,up));
        float4 bg=sampleDesktop(screen);
        // Retain direct transmission through the overlay, particularly near
        // the silhouette and wherever the prior frame obscured the desktop.
        float weight=min((1-alpha)*0.73,0.835-alpha)*smoothstep(1,16,p.z);
        color+=transmission*bg.rgb*weight;
        // Reduce doubled contours from the straight-through component.
        float4 center=sampleDesktop(direct);
        color=max(0,color+(bg.rgb*center.a-center.rgb*bg.a)*(0.24*weight));
        alpha+=bg.a*weight;
    }
    return float4(min(color,alpha),alpha);
}
