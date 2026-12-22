// A card of the Alt+Tab stage, or the backdrop behind them: a picture on a sheet that stands anywhere in the room.
cbuffer Card : register(b0) {
    float4 centre;  // its middle, in pixels from the middle of the stage (x right, y up, z away); w: how clear, 0 to 1
    float4 right;   // the way its width points, length 1; w: half its width
    float4 up;      // the way its height points, length 1; w: half its height
    float4 room;    // 2 / width of the stage, 2 / its height, how far away the eye is, the rim around the card for shadow and glow
    float4 shape;   // radius of the corners, light, how much of the picture has come (0 plate, 1 picture), 0 for the backdrop and 1 for a card
    float4 rim;     // colour of the line around it (of the backdrop, without a picture); a: how much it is the chosen one
    float4 more;    // how far it has lifted off (line, shadow and glow grow with it), unused, 1 for the bevel of Windows 95, half the side of the icon (0 without)
};
Texture2D window : register(t0);
Texture2D icon : register(t1);
SamplerState smooth_one : register(s0);

struct Corner { float4 place : SV_Position; float2 at : TEXCOORD0; };

// Four corners as a strip, from their numbers. No mesh.
Corner corners(uint id : SV_VertexID) {
    Corner c;
    c.at = (float2(id & 1, id >> 1) * 2 - 1) * (float2(right.w, up.w) + room.w);
    float3 p = centre.xyz + right.xyz * c.at.x + up.xyz * c.at.y;
    float w = (room.z + p.z) / room.z;
    c.place = float4(p.x * room.x, p.y * room.y, 0.5 * w, w);
    return c;
}

float box(float2 at, float2 side, float radius) {
    float2 q = abs(at) - side + radius;
    return length(max(q, 0)) + min(max(q.x, q.y), 0) - radius;
}

// A little noise, so that the wide dark slopes do not show their steps.
float grain(float2 at) {
    return (frac(52.9829189 * frac(dot(at, float2(0.06711056, 0.00583715)))) - 0.5) / 255;
}

float4 picture(Corner c) : SV_Target {
    float2 side = float2(right.w, up.w);
    float2 uv = c.at / side * float2(0.5, -0.5) + 0.5;
    if (shape.w < 0.5) {
        float2 far = c.at / side;
        float3 colour = lerp(rim.rgb, window.Sample(smooth_one, uv).rgb, shape.z) * shape.y * (1 - 0.14 * dot(far, far));
        return float4(colour + grain(c.place.xy), 1) * centre.w;
    }
    float away = box(c.at, side, shape.x);
    float px = max(fwidth(away), 0.0001);          // one pixel of the screen, measured on the card
    float inside = saturate(0.5 - away / px);
    float3 plate = lerp(float3(0.22, 0.24, 0.32), float3(0.11, 0.12, 0.17), uv.y);
    float4 i = icon.Sample(smooth_one, c.at / max(more.w, 1) * float2(0.5, -0.5) + 0.5);
    if (more.w > 0 && all(abs(c.at) < more.w)) {
        plate = plate * (1 - i.a) + i.rgb;
    }
    float4 shot = window.Sample(smooth_one, uv);
    float3 face = lerp(plate, shot.rgb + plate * (1 - shot.a), shape.z);
    float2 edge = side - abs(c.at);
    if (more.z > 0.5) {                              // Windows 95: light from the upper left
        float lit = edge.y < edge.x ? step(0, c.at.y) : step(c.at.x, 0);
        face = lerp(face, lerp(float3(0.25, 0.25, 0.25), float3(1, 1, 1), lit), step(min(edge.x, edge.y), 2 * px) * more.x);
        face = lerp(face, rim.rgb, step(min(edge.x, edge.y), 4 * px) * (1 - step(min(edge.x, edge.y), 2 * px)) * rim.a * more.x);
    } else {
        float wide = (1 + 1.5 * rim.a) * px;
        float line_ = saturate((away + wide) / px + 0.5) * lerp(0.20, 0.96, rim.a) * more.x;
        face = lerp(face, lerp(float3(1, 1, 1), rim.rgb, rim.a), line_);
    }
    face *= shape.y;
    // A wide soft shadow below, and a tight one close to the edge that keeps the cards apart.
    float soft = room.w / 2.6;
    float under = max(box(c.at + float2(0, room.w * 0.28), side - room.w * 0.10, shape.x + room.w * 0.10), 0);
    float shadow = 0.55 * exp(-under * under / (2 * soft * soft));
    float close = max(away, 0) / (room.w * 0.13);
    shadow = 1 - (1 - shadow) * (1 - 0.34 * exp(-close * close));
    shadow *= lerp(0.6, 1.0, rim.a) * (1 - inside) * more.x * saturate((room.w - max(abs(c.at.x) - side.x, abs(c.at.y) - side.y)) / (room.w * 0.25));
    float glow = (1 - more.z) * rim.a * rim.a * more.x * 0.50 * exp(-max(away, 0) / (room.w * 0.24)) * (1 - inside);
    glow *= saturate((room.w - max(abs(c.at.x) - side.x, abs(c.at.y) - side.y)) / (room.w * 0.5));
    float4 around = float4(rim.rgb * glow, glow * 0.55) + float4(0, 0, 0, shadow) * (1 - glow * 0.55);
    around.a = saturate(around.a + grain(c.place.xy) * step(0.004, around.a));
    return (float4(face, 1) * inside + around) * centre.w;
}
