// A window on its way to or from the dock: one picture on a mesh that is bent by the program.
cbuffer Look : register(b0) { float opacity; float soft; float2 none; };
Texture2D window : register(t0);
SamplerState smooth_one : register(s0);

struct Corner { float4 place : SV_Position; float2 at : TEXCOORD0; };

Corner corners(float2 place : POSITION, float2 at : TEXCOORD0) {
    Corner c;
    c.place = float4(place, 0, 1);
    c.at = at;
    return c;
}

float4 picture(Corner c) : SV_Target {
    // The sides are softened over one pixel of the screen, however much the window is bent there.
    float2 edge = saturate(min(c.at, 1 - c.at) / max(fwidth(c.at), 0.00001) + 0.5);
    return window.Sample(smooth_one, c.at) * lerp(1, edge.x * edge.y, soft) * opacity;
}
