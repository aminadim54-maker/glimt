// Live glass on the graphics card. What lies behind is laid out at half its size, softened, and seen through the same lens that
// `liquid.rs` works out on the processor. The numbers here have to follow the ones there.
cbuffer Numbers : register(b0) {
    float4 area;    // the picture on the screen: left, top, width, height
    float4 place;   // the glass on the screen: left, top, width, height
    float4 shape;   // radius, power, magnify, pixels per dip
    float4 light;   // edge, line, thick, fringe
    float4 top;
    float4 bottom;
    float4 view;    // what has been laid out covers this of the screen
    float4 more;    // how large the glass is shown, the thin veil of the clearest glass, the rim is sharp, smoke
    float4 spot;    // where a rectangle is drawn, from -1 to 1
    float4 part;    // which part of the picture it shows, from 0 to 1
    float4 weights[4];
};
Texture2D one : register(t0);
Texture2D two : register(t1);
SamplerState between : register(s0);

struct Corner { float4 place : SV_Position; float2 at : TEXCOORD0; };

Corner corners(uint id : SV_VertexID) {
    float2 c = float2(id & 1, id >> 1);
    Corner o;
    o.place = float4(lerp(spot.xy, spot.zw, c), 0, 1);
    o.at = lerp(part.xy, part.zw, c);
    return o;
}

float4 copy(Corner c) : SV_Target { return one.Sample(between, c.at); }

// `part.xy` is not needed here any more, so `light.xy` says which way it goes.
float4 soften(Corner c) : SV_Target {
    float3 sum = 0;
    for (int i = -12; i <= 12; i++) {
        float w = weights[abs(i) / 4][abs(i) % 4];
        if (w > 0) {
            float3 p = one.SampleLevel(between, c.at + light.xy * i, 0).rgb;
            sum += (p - p * p * p * more.w) * w;
        }
    }
    return float4(sum, 1);
}

float ease(float from, float to, float x) {
    float t = saturate((x - from) / (to - from));
    return t * t * (3 - 2 * t);
}

// How far inside the outline, and which way is out.
float3 form(float2 d, float2 h, float radius) {
    float half_ = min(h.x, h.y);
    float round_ = ease(0.6, 0.98, radius / half_);
    float power = 2.2 - 0.2 * round_, reach = min(radius * (1.1 - 0.1 * round_), half_);
    float2 a = abs(d) - h + reach, s = float2(d.x < 0 ? -1 : 1, d.y < 0 ? -1 : 1);
    if (a.x > 0 && a.y > 0) {
        float far = pow(pow(a.x, power) + pow(a.y, power), 1 / power);
        float2 g = pow(a / far, power - 1);
        float steep = length(g);
        return float3((reach - far) / steep, g * s / steep);
    }
    return a.x > a.y ? float3(reach - a.x, s.x, 0) : float3(reach - a.y, 0, s.y);
}

float3 tone(float3 c) {
    float grey = dot(c, float3(0.213, 0.715, 0.072));
    c = saturate(grey + (c - grey) * 1.28);
    float most = max(c.r, max(c.g, c.b)), least = min(c.r, min(c.g, c.b));
    float veil = 0.245 * more.y * (1 - min((most - least) / max(most, 48.0 / 255) * 1.6, 1));
    return c + (74.0 / 255 - c) * veil;
}

float3 seen(float2 at, float near_) {
    float2 uv = (at - view.xy) / view.zw;
    float3 soft = tone(one.SampleLevel(between, uv, 0).rgb);
    return more.z > 0 ? lerp(soft, tone(two.SampleLevel(between, uv, 0).rgb), near_) : soft;
}

float lobe(float x) { float y = max(1 - x * x, 0); return y * y; }

float4 glass(Corner c) : SV_Target {
    float2 size = place.zw / more.x, h = size / 2, p = (c.place.xy + area.xy - place.xy) / more.x, d = p - h;
    float half_ = min(h.x, h.y), k = shape.w, radius = clamp(shape.x, 0.01, half_);
    float unit = min(min(size.x, size.y), 210 * k), lip = max(0.048 * unit, 2.6 * k);
    float most = 0.185 * unit * shape.y, fade = 0.28 * unit;

    float2 q = d - clamp(d, half_ - h, h - half_);
    float far = length(q);
    float2 away_from = far > 0.01 ? q / far : 0;
    float3 f = form(d, h, radius);
    float inside = f.x, deep = max(f.x, 0);
    float2 n = f.yz;
    float cover = saturate(inside + 0.5);
    clip(cover - 0.001);

    float2 to = lerp(n, away_from, ease(0, lip * 2, deep));
    float rise = ease(0, lip, deep);
    float steep = most * rise * exp(-max(deep - lip, 0) / fade) * ease(0, half_ * 0.8, far);
    float2 bend = -(to * steep + away_from * shape.z * far * rise);
    float near_ = 1 - ease(lip * 0.8, lip * 3.2, deep);

    float wall = max(0.019 * unit, 1.7 * k);
    float past = near_ > 0 ? light.x * max(wall - inside, 0) * 2.4 : 0;
    float2 aside = bend + n * past;
    float3 colour = float3(
        seen(place.xy + (p + aside * (1 - light.w)) * more.x, near_).r,
        seen(place.xy + (p + aside) * more.x, near_).g,
        seen(place.xy + (p + aside * (1 + light.w)) * more.x, near_).b);
    float3 behind = colour;
    float4 veil = lerp(top, bottom, p.y / size.y);
    colour = lerp(colour, veil.rgb, veil.a);
    if (near_ > 0) {
        float facing = -0.55 * n.x - 0.835 * n.y, lit = max(facing, 0), away = max(-facing, 0);
        float strongest = max(behind.r, max(behind.g, behind.b));
        float coloured = 0.85 * (1 - ease(0.05, 0.5, lit)) * ease(0.10, 0.38, strongest);
        float3 shine = 1 + (0.26 + 0.74 * behind / max(strongest, 0.01) - 1) * coloured;
        colour = lerp(colour, shine, light.x * 0.18 * away * (1 - ease(wall - 0.7 * k, wall + 0.2 * k, inside)));
        colour = lerp(colour, shine, light.x * 0.49 * sqrt(away) * lobe((inside - wall) / (0.95 * k)));
        float across = (inside - 0.52 * light.z * k) / (0.86 * light.z * k);
        float caught = 0.50 + 0.50 * ease(0.02, 0.30, strongest);
        colour = lerp(colour, shine, caught * light.y * (0.36 + 0.50 * pow(lit, 2.2) + 0.34 * pow(away, 1.5)) * max(1 - across * across * across * across, 0));
    }
    return float4(saturate(colour) * cover, cover);
}
