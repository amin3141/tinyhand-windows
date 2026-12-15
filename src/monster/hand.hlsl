cbuffer Motion : register(b0) {
    float time;
    float curl;
    float scatter;
    float yaw;
    float2 screenUp;
};
struct Vertex {
    float4 position : POSITION;
    float4 normal : NORMAL;
    float4 detail : TEXCOORD;
};
struct Varying {
    float4 clip : SV_POSITION;
    float3 position : POSITION;
    float4 normal : NORMAL;
    float4 detail : TEXCOORD;
};

float3 turn(float3 p, float3 axis, float angle) {
    float s, c;
    sincos(angle, s, c);
    return p*c + cross(axis,p)*s + axis*dot(axis,p)*(1-c);
}

void hinge(inout float3 p, inout float3 n, float3 pivot, float3 axis, float angle) {
    p = pivot + turn(p-pivot,axis,angle);
    n = turn(n,axis,angle);
}

// Apply the same joint transforms to the geometry and its contact point.
// Positive Z faces the viewer. Curl away and slightly across the palm
// so the side of the nail remains visible as it meets the desktop.
void bendIndex(inout float3 p, inout float3 n) {
    float y=p.y;
    float3 axis=normalize(float3(-0.69,0,-0.73));
    hinge(p,n,float3(-56,497,18),axis,0.55*curl*smoothstep(459,529,y));
    hinge(p,n,float3(-55,413,18),axis,0.41*curl*smoothstep(365,457,y));
    hinge(p,n,float3(-55,294,18),float3(0,0,1),0.26*curl*smoothstep(258,350,y));
    float2 joint=float2(-56,497);
    p.xy=joint+(p.xy-joint)*(940/(940+max(0,18-p.z)*curl));
}

Varying pose(Vertex input) {
    float3 p = input.position.xyz;
    float3 n = input.normal.xyz;
    float bone = input.position.w;
    float material = input.normal.w;
    float y = p.y;
    float3 nail = float3(-45,593,16);
    float3 bent = nail, unusedNormal = float3(0,0,1);
    bendIndex(bent,unusedNormal);
    float2 reach = nail.xy-bent.xy;
    if (material == 5) {
        float age = input.detail.y;
        float k = input.detail.z;
        float phase = k*2.39 + age*8.3 - time*(2.7+0.19*sin(k));
        float2 right = float2(screenUp.y,-screenUp.x);
        float sway = (sin(phase)+0.37*sin(phase*2.1+k))*(5+age*20);
        float width = input.detail.w*(0.52+age*1.32+0.12*cos(phase));
        // Start at the outer coat. As wisps emerge they travel primarily
        // in depth, with a smaller buoyant component towards screen up.
        p.z += 89 + age*(425+19*sin(phase+k));
        p.xy += screenUp*age*(154+18*sin(k*4.7));
        p.xy += right*(sway+input.detail.x*width);
        // As vapor approaches the eye its curls spread in perspective.
        float2 center = float2(0,275);
        p.xy = center + (p.xy-center)*(1090/(1180-p.z));
    } else if (bone == 1) {
        bendIndex(p,n);
    } else if (bone >= 2 && bone <= 5) {
        // A short staggered squeeze with a longer rest between gestures.
        float beat = time*1.39 - (bone-2)*0.53 + 0.29*sin(time*0.94);
        float flex = pow(saturate(cos(beat)),10) - 0.38*pow(saturate(cos(beat-0.62)),14);
        float weight = smoothstep(176,310,y);
        float bend = (0.24*flex + 0.18*curl + 0.035*sin(bone+time*2.1))*weight;
        hinge(p,n,float3(0,214,0),float3(1,0,0),bend);
        p.y += (16*flex - 8*curl)*weight;
        p.x += (bone==5 ? -1 : 1)*weight*7*flex;
    }
    if (bone >= 6) {
        float k = bone-6;
        float a = k*2.094 + time*(0.96+0.16*k) + 0.22*sin(time*3.75+k);
        float orbit = 208 + 54*scatter + 22*sin(4.5*time+k);
        float3 center = float3(orbit*cos(a) + 10*sin(12*time+3*k),
            334+105*sin(1.65*a+k)+44*cos(3.7*time+2*k)+7*cos(15*time)+58*scatter,
            195*sin(a));
        if (material==4) {
            p.x *= 0.61+0.39*sin(time*69+k);
            p.z += abs(p.x)*cos(time*69+k);
        }
        p = center + turn(p,float3(0,0,1),0.6*cos(8*time+k));
    } else if (material!=5) {
        float root = smoothstep(0,160,y);
        // Taper the turn towards the fingertip and wrist so both anchors stay fixed.
        float twist = root*(1-smoothstep(415,592,y))*(yaw + 0.055*sin(time*1.21));
        hinge(p,n,float3(0,0,0),float3(0,1,0),twist);
        p.x += input.detail.y*1.7*sin(time*3.9+y*0.052+p.z*0.04);
    }
    Varying o;
    // Move the wrist up the shaft as the finger foreshortens. Keep shading
    // in hand space so the crease lighting still tracks the knuckles.
    o.clip = float4((p.x+reach.x)/560,(p.y+reach.y-290)/480,0.5-p.z/1600,1);
    o.position = p;
    o.normal = float4(n,material);
    o.detail = input.detail;
    return o;
}

float hash(float2 p) {
    float3 v = frac(float3(p.xyx)*float3(0.1031,0.1030,0.0973));
    v += dot(v,v.yzx+33.33);
    return frac((v.x+v.y)*v.z);
}
float noise(float2 p) {
    float2 f=frac(p), i=floor(p);
    f=f*f*(3-2*f);
    return lerp(lerp(hash(i), hash(i+float2(1,0)),f.x),
                lerp(hash(i+float2(0,1)), hash(i+1),f.x),f.y);
}
float4 steam(float3 p, float3 uv) {
    float age=uv.y;
    float2 q = float2(uv.x*1.6 + uv.z*17, age*5.8-time*(1.9+0.13*sin(uv.z)));
    float2 eddy = float2(noise(q+time*0.18), noise(q+7.3))-0.5;
    float cloud = 0.66*noise(q*1.7+eddy*2.6) + 0.34*noise(q*3.8+eddy*3.2);
    float core = 1-smoothstep(0.08,1,abs(uv.x+eddy.x*0.54));
    float fade = smoothstep(0,0.23,age)*(1-smoothstep(0.37,0.96,age));
    float border = min(530-abs(p.x),390-abs(p.y-290));
    float alpha = smoothstep(0.27,0.83,cloud)*core*fade*(0.38+0.15*scatter);
    alpha *= smoothstep(0,132,border)*(1-smoothstep(0.65,1,abs(uv.x)));
    float3 tint = lerp(float3(0.59,0.87,0.26),float3(0.89,1,0.71),age);
    return float4(tint*alpha,alpha);
}

float4 shade(Varying i) : SV_TARGET {
    float3 p = i.position;
    float mat = i.normal.w;
    if(mat==5) return steam(p,i.detail.xyz);
    float3 n = normalize(i.normal.xyz);
    float3 key = normalize(float3(-0.54,0.84,0.61));
    float sun = saturate(dot(n,key)*0.63+0.42);
    sun *= 1-0.52*smoothstep(0,110,-p.z)*smoothstep(340,425,p.y);
    float edge = pow(1-saturate(abs(n.z)),2);
    if(mat==3) return float4(lerp(float3(0.032,0.023,0.045),float3(0.21,0.085,0.03),sun),1);
    if(mat==4) return float4(0.46,0.57,0.48,0.62);
    float t = i.detail.x;
    if(mat==1) {
        float glint = pow(saturate(dot(n,normalize(key+float3(0,0,1)))),33);
        float3 shell = lerp(float3(0.49,0.113,0.023),float3(1,0.61,0.055),smoothstep(0.15,0.77,t));
        shell = lerp(shell,float3(1.0,0.94,0.54),smoothstep(0.70,1,t));
        shell *= 0.72+0.32*sun+0.033*sin(19*i.detail.w+t*4);
        return float4(saturate(shell+glint*0.61+edge*float3(0.31,0.14,0.01)),1);
    }
    float strand = i.detail.y;
    float variation = i.detail.z*0.085 + clamp(i.detail.w,-1,1)*0.118;
    float ambient = saturate(0.23+0.55*sun+0.12*n.z+0.18*strand+variation);
    float occlusion = 1 - 0.38*exp(-abs(p.y-92)*0.084);
    occlusion *= 1 - 0.55*saturate((92-p.z)/62)*smoothstep(205,274,p.y)*(1-smoothstep(334,394,p.y));
    float crease = min(abs(p.x+12),min(abs(p.x-65),abs(p.x-131)));
    occlusion *= 1 - 0.38*exp(-crease*0.075)*smoothstep(215,310,p.y)*(1-smoothstep(330,379,p.y));
    float3 fur = lerp(float3(0.045,0.19,0.065),float3(0.43,0.76,0.074),smoothstep(0.13,0.77,ambient));
    fur = lerp(fur,float3(0.84,1,0.35),smoothstep(0.71,1.08,ambient));
    float rim = saturate(dot(n,float3(0.78,0.42,-0.22))) * edge;
    fur = fur*(0.76 + 0.36*strand + variation)*float3(occlusion*occlusion,occlusion,1) + rim*float3(0.49,0.75,0.17);
    return float4(saturate(fur),1);
}
