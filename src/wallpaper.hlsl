// Glimt's own moving wallpapers. Everything is calculated, so there is no picture or film to keep in memory.

cbuffer Now : register(b0) {
    float2 size;
    float time;  // seconds
    float hour;  // 0 to 24, the scenes follow the real day
    float3 light;
    float passed;   // seconds since the picture before
    float2 pointer; // in the same measure as p: heights of the screen, upwards
    float2 spot;    // where the desktop was clicked last
    float since;    // seconds since that click
    float alive;    // 1 when somebody can touch it, 0 for a still picture
    float2 before;  // the pointer in the picture before
    float2 blob;    // the water that has gathered under the pointer, and falls when it is let go
    float mass;     // 0 to 1, how much of it
    float held;     // 1 while the button is down
    float4 look;    // how light it is, how far the colours are turned in radians, 1 for right to left, and 1 when drawn in letters
};

/// What the pointer has done lately: how far things have been pulled (xy), and where it was, as a broad (z) and a thin (w) line.
Texture2D<float4> stirred : register(t0);
SamplerState smooth_ : register(s0);
static float4 flow = 0;

static const float PI = 3.14159265;

float4 corners(uint i : SV_VertexID) : SV_Position {
    return float4(float2((i << 1) & 2, i & 2) * float2(2, -2) + float2(-1, 1), 0, 1);
}

float hash(float2 p) {
    float3 q = frac(float3(p.xyx) * 0.1031);
    q += dot(q, q.yzx + 33.33);
    return frac((q.x + q.y) * q.z);
}

float noise(float2 p) {
    float2 i = floor(p), f = frac(p);
    f = f * f * f * (f * (f * 6 - 15) + 10);
    return lerp(lerp(hash(i), hash(i + float2(1, 0)), f.x), lerp(hash(i + float2(0, 1)), hash(i + 1), f.x), f.y);
}

float clouds(float2 p, int detail) {
    float sum = 0, weight = 0.5;
    for (int i = 0; i < detail; i++) {
        sum += weight * noise(p);
        p = mul(float2x2(1.6, 1.2, -1.2, 1.6), p) + 17.3;
        weight *= 0.5;
    }
    return sum;
}

float stars(float2 p) {
    float2 cell = floor(p * 55), at = frac(p * 55) - 0.5;
    float seed = hash(cell);
    float2 place = (float2(hash(cell + 3.1), hash(cell + 7.7)) - 0.5) * 0.7;
    float twinkle = 0.65 + 0.35 * sin(time * (0.4 + seed * 1.3) + seed * 60);
    return step(0.86, seed) * twinkle * smoothstep(0.075 * seed, 0.0, length(at - place));
}

/// Rings that spread from the latest click.
float ring(float2 p) {
    float away = length(p - spot) - since * 0.34;
    return sin(away * 70) * exp(-away * away * 160) * exp(-since * 1.5) * alive;
}

/// Small sparks where the pointer has been pulled.
float3 dust(float2 p, float3 tint) {
    float3 sum = 0;
    for (int k = 0; k < 2; k++) {
        float2 q = p * (k ? 120 : 62) + float2(k * 5.3, -time * (k ? 2.2 : 1.1)), cell = floor(q);
        float seed = hash(cell), twinkle = pow(0.5 + 0.5 * sin(time * (3 + 5 * seed) + seed * 50), 3);
        float2 at = frac(q) - 0.5 - (float2(hash(cell + 3), hash(cell + 8)) - 0.5) * 0.6;
        sum += tint * smoothstep(0.55, 1.0, seed + flow.z * 0.45) * twinkle * exp(-dot(at, at) * 60);
    }
    return sum * saturate(flow.z * 1.6) * 1.8 + tint * flow.w * 0.10;
}

// ---------- the trail of the pointer, drawn small and kept from picture to picture ----------

float4 stir(float4 at : SV_Position) : SV_Target {
    float2 small;
    stirred.GetDimensions(small.x, small.y);
    float wide = size.x / size.y;
    float2 uv = at.xy / small, p = float2(uv.x * wide, 1 - uv.y);
    float2 pull = stirred.SampleLevel(smooth_, uv, 0).xy;
    // What has been pulled carries itself a little further.
    float2 from = uv - float2(pull.x / wide, -pull.y) * passed * 2.2;
    float4 now = stirred.SampleLevel(smooth_, from, 0) * exp(-passed * float4(1.7, 1.7, 0.55, 0.40));
    float2 way = pointer - before, to = p - before;
    float2 off = to - way * saturate(dot(to, way) / max(dot(way, way), 1e-8));
    float d = dot(off, off), far = length(way);
    float broad = exp(-d / 0.0034) * held;
    now.xy += way * broad * 0.62;
    now.xy *= min(1, 0.14 / max(length(now.xy), 1e-5));
    now.z = saturate(now.z + broad * (passed * 1.4 + far * 7));
    now.w = saturate(now.w + exp(-d / 0.00022) * held * (passed * 3 + far * 60));
#if SCENE == 8
    float2 fall = p - blob; // the drop leaves a wet line behind it
    now.w = max(now.w, exp(-dot(fall, fall) / 0.00012) * mass * 0.9);
#endif
    return now;
}

// ---------- Norrsken ----------

float3 nightSky(float2 p) {
    float3 color = lerp(float3(0.010, 0.040, 0.060), float3(0.004, 0.008, 0.026), smoothstep(0.2, 0.9, p.y));
    color += stars(p) * float3(0.75, 0.85, 1.0) * smoothstep(0.25, 0.6, p.y);
    for (int k = 0; k < 3; k++) {
        float bend = clouds(float2(p.x * 1.1 + k * 7.3, time * 0.022 + k), 3);
        float base = 0.42 + 0.10 * k + 0.07 * sin(p.x * 1.7 + k * 2.1 + time * 0.03) + 0.42 * (bend - 0.45);
        float above = p.y - base;
        float reach = 0.07 + 0.17 * noise(float2(p.x * 2.6 + k * 11, time * 0.05));
        float rays = 0.35 + 0.65 * noise(float2(p.x * 34 + bend * 22, time * 0.16 + k * 5));
        float body = above > 0 ? exp(-above / reach) : exp(above / 0.016);
        float present = smoothstep(0.34, 0.80, noise(float2(p.x * 1.45 - time * 0.02 + k * 4.7, time * 0.028)));
        present = saturate(present + 0.55 * alive * exp(-pow((p.x - pointer.x) * 5, 2))); // the light gathers above the pointer
        present = saturate(present + flow.z * 0.8);
        float3 tint = lerp(float3(0.10, 0.95, 0.52), float3(0.50, 0.22, 0.95), smoothstep(0.02, 0.26, above));
        color += body * rays * present * tint * (0.86 - 0.20 * k);
        color += exp(-abs(above) * 5) * present * float3(0.01, 0.07, 0.05);
    }
    return color;
}

float3 aurora(float2 p) {
    const float shore = 0.20;
    bool water = p.y < shore;
    float2 q = p;
    if (water) {
        float depth = shore - p.y;
        q.y = shore + depth * 1.25;
        q.x += (noise(float2(p.x * 10, p.y * 130 - time * 0.5)) - 0.5) * (0.012 + depth * 0.10) + ring(float2(p.x, shore - depth * 2.4 + 0.25)) * 0.02;
    }
    float3 color = nightSky(q);
    float far = shore + 0.05 + 0.17 * clouds(float2(q.x * 1.9 + 3, 4), 5);
    float near = shore + 0.10 * pow(clouds(float2(q.x * 3.1 + 11, 9), 5), 1.2) + 0.10 * smoothstep(0.9, 0.0, abs(q.x - 0.12));
    color = lerp(color, float3(0.012, 0.032, 0.048), smoothstep(-0.002, 0.002, far - q.y));
    color = lerp(color, float3(0.004, 0.010, 0.018), smoothstep(-0.002, 0.002, near - q.y));
    if (water) {
        color = color * lerp(0.75, 0.32, (shore - p.y) / shore) + float3(0.002, 0.008, 0.012);
    }
    return color;
}

// ---------- Horisont ----------

float3 horizon(float2 p, float wide) {
    float height = sin((hour - 6) / 12 * PI);
    float day = smoothstep(-0.12, 0.45, height);
    float dusk = exp(-height * height * 14);
    float3 top = lerp(float3(0.010, 0.016, 0.050), float3(0.15, 0.36, 0.66), day);
    float3 low = lerp(float3(0.045, 0.065, 0.135), float3(0.66, 0.80, 0.90), day);
    top = lerp(top, float3(0.11, 0.09, 0.34), dusk * 0.80);
    low = lerp(low, float3(1.18, 0.42, 0.15), dusk * 0.90);

    float3 sky = lerp(low, top, pow(saturate((p.y - 0.30) / 0.75), 0.75));
    sky += stars(p) * (1 - day) * (1 - dusk * 0.6) * smoothstep(0.45, 0.7, p.y);
    bool night = height < -0.08;
    float along = frac((night ? hour + 6 : hour - 6) / 24) * 2;
    float2 sun = float2(wide * (0.14 + 0.72 * along), 0.36 + 0.46 * abs(height));
    float away = length(p - sun);
    float3 shine = night ? float3(0.75, 0.82, 1.0) : lerp(float3(1.0, 0.93, 0.80), float3(1.35, 0.72, 0.30), dusk);
    sky += shine * (exp(-away * 5.5) * (night ? 0.10 : 0.42) + exp(-away * 22) * (night ? 0.18 : 0.55));
    sky = lerp(sky, shine, smoothstep(0.034, 0.031, away) * (night ? 0.85 : 1.0));
    float veil = smoothstep(0.42, 0.85, clouds(float2(p.x * 1.4 + time * 0.006, p.y * 5.5), 5) * 1.15);
    float3 color = lerp(sky, lerp(low, shine, 0.35) * (0.55 + 0.5 * day), veil * 0.34 * smoothstep(0.30, 0.62, p.y));

    float3 nearest = lerp(float3(0.008, 0.012, 0.030), float3(0.045, 0.105, 0.130), day);
    nearest = lerp(nearest, float3(0.075, 0.030, 0.070), dusk * 0.7);
    for (int i = 0; i < 6; i++) {
        float step_ = i / 5.0;
        float x = p.x * lerp(1.1, 2.3, step_) + i * 13.7 + time * lerp(0.0006, 0.0045, step_) + alive * (pointer.x - wide / 2) * 0.05 * step_;
        float ridge = 0.43 - 0.076 * i + lerp(0.30, 0.20, step_) * (clouds(float2(x, i * 3.1), 6) - 0.42);
        float3 rock = lerp(lerp(low, top, 0.35) * 0.92, nearest, pow(step_, 0.62));
        float mist = smoothstep(0.0, 0.15, ridge - p.y) * (0.45 + 0.35 * noise(float2(p.x * 2 + time * 0.02 + i * 5, time * 0.02)));
        rock = lerp(rock, low, mist * (1 - step_) * 0.75);
        rock += shine * exp(-abs(p.x - sun.x) * 3) * exp(-(ridge - p.y) * 60) * 0.10 * (1 - step_) * (night ? 0.3 : 1);
        color = lerp(color, rock, smoothstep(-0.0012, 0.0012, ridge - p.y));
    }
    return color;
}

// ---------- Silke ----------

float folds(float2 p) {
    float t = time * 0.018;
    float2 a = float2(clouds(p + t, 3), clouds(p + float2(5.2, 1.3) - t, 3));
    float2 b = float2(clouds(p + 1.9 * a + float2(1.7, 9.2) + t * 0.7, 3), clouds(p + 1.9 * a + float2(8.3, 2.8) - t * 0.5, 3));
    return sin(clouds(p * 0.8 + 2.3 * b, 3) * 11 + p.x * 1.6 - p.y * 0.9);
}

float3 silk(float2 p) {
    float2 to = pointer - p;
    p += normalize(p - spot + 1e-4) * ring(p) * 0.02 - to * alive * 0.10 * exp(-dot(to, to) * 14); // the cloth gives way under the pointer
    p = p * 0.95 + 3;
    const float e = 0.004;
    float here = folds(p);
    float2 slope = float2(folds(p + float2(e, 0)) - here, folds(p + float2(0, e)) - here) / e;
    float3 normal = normalize(float3(-slope * 0.11, 1));
    float turn = (hour - 12) / 12;
    float3 lamp = normalize(float3(turn * 0.9, 0.65, 0.75));
    float lit = saturate(dot(normal, lamp));
    float gloss = pow(saturate(dot(normal, normalize(lamp + float3(0, 0, 1)))), 46);
    float rim = pow(1 - normal.z, 2);
    float3 cloth = lerp(float3(0.018, 0.026, 0.070), light * float3(0.46, 0.24, 0.34), 0.5 + 0.5 * here);
    return cloth * (0.12 + 1.05 * lit) + light * gloss * 0.42 + float3(0.16, 0.22, 0.48) * rim * 0.34;
}

// ---------- Hajen ----------

float oval(float2 p, float2 r) {
    float k = length(p / r);
    return k * (k - 1) / max(length(p / (r * r)), 1e-4);
}

float blend(float a, float b, float k) {
    float h = max(k - abs(a - b), 0) / k;
    return min(a, b) - h * h * k * 0.25;
}

float2 turned(float2 p, float a) {
    float s = sin(a), c = cos(a);
    return float2(c * p.x - s * p.y, s * p.x + c * p.y);
}

/// A curved fin with its root at the origin, pointing up and leaning to the right.
float fin(float2 p, float2 r) {
    p /= r;
    p.x -= 0.62 * p.y * abs(p.y);
    float half_ = 0.60 * sqrt(saturate(1 - p.y)) * (1 - 0.35 * saturate(p.y));
    return max(max(abs(p.x) - half_, p.y - 1), -p.y - 0.4) * min(r.x, r.y) * 0.6;
}

void cover(inout float3 color, float3 paint, float d, float soft) {
    color = lerp(color, paint, smoothstep(soft, -soft, d));
}

float3 sea(float2 p, float wide) {
    float day = 0.35 + 0.65 * smoothstep(-0.2, 0.5, sin((hour - 6) / 12 * PI));
    float3 color = lerp(float3(0.010, 0.085, 0.170), float3(0.060, 0.42, 0.56), smoothstep(0.0, 1.05, p.y));
    float2 away = p - float2(wide * 0.42, 1.25);
    float angle = away.x / -away.y;
    float rays = pow(saturate(noise(float2(angle * 9 + time * 0.07, time * 0.10)) * noise(float2(angle * 21 - time * 0.05, 4 + time * 0.07)) * 2.1), 1.6);
    color += rays * float3(0.16, 0.42, 0.44) * smoothstep(0.0, 1.0, p.y);
    // Hills far away in the haze.
    for (int i = 0; i < 2; i++) {
        float hill = 0.30 - 0.09 * i + 0.14 * (clouds(float2(p.x * (1.6 + i) + i * 9 + 2, 3 + i), 4) - 0.45);
        color = lerp(color, lerp(float3(0.030, 0.23, 0.34), float3(0.018, 0.145, 0.235), i), smoothstep(-0.004, 0.004, hill - p.y) * 0.75);
    }
    return color * day;
}

float3 shark(float2 p, float wide) {
    float3 color = sea(p, wide);
    float day = 0.35 + 0.65 * smoothstep(-0.2, 0.5, sin((hour - 6) / 12 * PI));
    float2 foot = float2(wide * 0.5, 0.150);

    // Weeds that bend away from the pointer.
    for (int w = 0; w < 14; w++) {
        float seed = hash(float2(w, 5)), x0 = wide * (w + seed) / 14;
        if (abs(x0 - foot.x) < 0.26) continue;
        float tall = 0.16 + 0.20 * hash(float2(w, 9)), up = (p.y - 0.10) / tall;
        float push = alive * 0.05 * exp(-pow((x0 - pointer.x) * 5, 2)) * sign(x0 - pointer.x);
        float x = x0 + (sin(up * 5 - time * 0.9 + seed * 20) * 0.016 + push * up) * saturate(up) * 1.6;
        float thick = 0.011 * (1 - up) * (1 + 0.35 * sin(up * 26 + seed * 9));
        float inside = up > 0 && up < 1 ? smoothstep(0.0012, -0.0012, abs(p.x - x) - thick) : 0;
        color = lerp(color, lerp(float3(0.010, 0.16, 0.15), float3(0.05, 0.40, 0.27), up * (0.5 + 0.5 * seed)) * day, inside);
    }

    // The sand.
    float ground = 0.135 + 0.018 * sin(p.x * 2.3 + 1) + 0.010 * sin(p.x * 5.1);
    float ripple = noise(float2(p.x * 7 + noise(p * 9) * 2, p.y * 90));
    float web = pow(1 - abs(noise(p * float2(16, 34) + time * 0.22) - noise(p * float2(16, 34) + 7 - time * 0.19)), 12);
    float3 sand = lerp(float3(0.30, 0.34, 0.30), float3(0.62, 0.58, 0.42), saturate((ground - p.y) * 7)) * (0.82 + 0.18 * ripple) + web * float3(0.14, 0.18, 0.13);
    color = lerp(color, sand * day, smoothstep(-0.002, 0.002, ground - p.y));

    // The shark itself, in a measure of its own: 1 is about its height.
    float hop = alive * exp(-since * 2.2) * abs(sin(min(since, 1.6) * 7.5)) * 0.13;
    float breath = sin(time * 1.7);
    float tall = 0.50;
    float2 q = (p - foot - float2(0, hop)) / tall;
    float shade = exp(-pow((p.x - foot.x) / 0.16, 2) - pow((p.y - foot.y + 0.012) / 0.016, 2));
    color *= 1 - shade * (0.55 - hop * 2.5);
    float near = alive * smoothstep(0.42, 0.16, length(pointer - foot - float2(0, 0.26)));
    float happy = max(near, alive * smoothstep(2.2, 1.4, since));
    q.x += sin(time * 0.8) * 0.012 * q.y + near * sin(time * 5) * 0.010 * q.y;
    q *= float2(1 + 0.012 * breath, 1 - 0.012 * breath);
    // Most of the picture is sea, and there the shark costs nothing.
    [branch] if (abs(q.x) < 0.56 && q.y > -0.12 && q.y < 1.20) {
        float soft = 1.3 / (size.y * tall);
        float side = abs(q.x);

        const float3 back = float3(0.115, 0.32, 0.47), dark = float3(0.060, 0.20, 0.33), belly = float3(0.80, 0.90, 0.92);
        float3 lit = float3(1, 1, 1) * (0.55 + 0.45 * day);

        // Behind the body: the tail, which wags, and the fin on its back.
        float wag = sin(time * (1.6 + 3 * happy)) * (0.10 + 0.12 * happy);
        float2 t = turned(q - float2(0.17, 0.10), wag);
        float tail = oval(turned(t - float2(0.08, 0.005), -0.22), float2(0.15, 0.050));
        float2 end = turned(t - float2(0.185, 0.030), 0.12);
        tail = min(tail, fin(end, float2(0.085, 0.185)));
        tail = min(tail, fin(end * float2(1, -1), float2(0.075, 0.115)));
        cover(color, dark * 1.25 * lit, tail, soft);
        float top = fin(turned(q - float2(-0.055, 0.86), -0.10 + 0.03 * sin(time * 1.3)), float2(0.12, 0.20));
        cover(color, lerp(dark, back, saturate((q.y - 0.84) * 5)) * lit, top, soft);

        // Feet.
        float feet = oval(float2(side - 0.115, q.y - 0.018), float2(0.085, 0.042));
        cover(color, dark * 1.35 * lit, feet, soft);

        // The body is an egg with a broad head.
        float body = blend(oval(q - float2(0, 0.34), float2(0.235, 0.33)), oval(q - float2(0, 0.63), float2(0.262, 0.285)), 0.16);
        float round_ = saturate(-body * 6.5);
        float3 skin = lerp(dark, back * 1.12, round_) + float3(0.10, 0.16, 0.17) * smoothstep(0.35, 0.95, q.y) * round_;
        skin += web * 0.05 * smoothstep(0.3, 0.9, q.y);
        cover(color, skin * lit, body, soft);
        float front = max(blend(oval(q - float2(0, 0.28), float2(0.172, 0.265)), oval(q - float2(0, 0.475), float2(0.218, 0.125)), 0.10), body + 0.018);
        cover(color, lerp(belly * 0.80, belly, saturate(-front * 9)) * lit, front, soft * 1.5);

        // Gills.
        for (int k = 0; k < 3; k++) {
            float2 c = float2(side - 0.212 + 0.004 * k, q.y - 0.440 + 0.034 * k);
            cover(color, dark * 0.75 * lit, max(abs(c.y - c.x * 0.35) - 0.0042, abs(c.x) - 0.019), soft);
        }

        // Arms: one waves when somebody comes near.
        for (int m = -1; m <= 1; m += 2) {
            float lift = m > 0 ? lerp(-0.45 - 0.05 * breath, 1.05 + 0.35 * sin(time * 9), happy) : -0.45 - 0.05 * breath;
            float2 a = turned(float2(q.x * m - 0.215, q.y - 0.335), -lift);
            float arm = oval(a - float2(0.085, 0), float2(0.115, 0.048 * clamp(1.15 - a.x * 2.2, 0.5, 1.6)));
            cover(color, dark * 0.7 * lit, arm - 0.006, soft);
            cover(color, lerp(dark, back * 1.1, saturate(-arm * 26)) * lit, arm, soft);
        }

        // Eyes follow the pointer, and blink.
        float2 head = foot + float2(0, hop + 0.645 * tall);
        float2 look = alive * (pointer - head) / (length(pointer - head) + 0.22) * float2(0.017, 0.014);
        float beat = frac(time / 4.3);
        float lid = 1 - 0.94 * smoothstep(0.022, 0.0, abs(beat - 0.5));
        float smile = happy * step(since, 1.8); // eyes shut with joy right after a click
        for (int e = -1; e <= 1; e += 2) {
            float2 c = q - float2(0.122 * e, 0.645);
            float white_ = oval(c / float2(1, max(lid, 0.12)), float2(0.062, 0.070)) * max(lid, 0.12);
            cover(color, float3(0.96, 0.98, 0.98) * lit, white_, soft);
            float2 i = c - look - float2(-0.006 * e, 0);
            float iris = max(oval(i, float2(0.046, 0.054)), white_);
            cover(color, float3(0.008, 0.020, 0.045), iris, soft);
            cover(color, float3(0.05, 0.22, 0.36), max(oval(i + float2(0, 0.022), float2(0.026, 0.018)), iris), soft * 3);
            cover(color, float3(1.6, 1.6, 1.6), max(length(i - float2(-0.014, 0.020)) - 0.0145, iris), soft);
            cover(color, float3(1.2, 1.2, 1.2), max(length(i - float2(0.017, -0.018)) - 0.0065, iris), soft);
            cover(color, dark * 0.9 * lit, abs(length((c - float2(0, 0.012)) * float2(1, 1.1)) - 0.088) + step(c.y, 0.062) * 9 - 0.005, soft); // brows
            float cheek = oval(q - float2(0.168 * e, 0.548), float2(0.044, 0.026));
            color = lerp(color, float3(0.98, 0.42, 0.46) * lit, 0.62 * smoothstep(0.022, -0.022, cheek));
        }

        // The mouth opens when it is happy. Small teeth, nothing to be afraid of.
        float2 u = q - float2(0, 0.545);
        float open = 0.020 + 0.050 * happy + 0.003 * breath;
        float lip = -0.030 * (1 - pow(u.x / 0.105, 2));
        float mouth = max(abs(u.x) - 0.105, max(u.y - lip * 0.35, lip * (0.6 + open * 22) - u.y));
        cover(color, float3(0.20, 0.030, 0.060), mouth, soft);
        cover(color, float3(0.90, 0.33, 0.38), max(oval(u - float2(0, lip * (0.6 + open * 22) + 0.004), float2(0.050, 0.022)), mouth + 0.002), soft);
        float tooth = u.y - lip * 0.35 + 0.017 * (1 - abs(frac(u.x * 24) * 2 - 1));
        cover(color, float3(0.97, 0.99, 0.98) * lit, max(max(-tooth, mouth + 0.001), abs(u.x) - 0.094), soft);
        cover(color, dark * 0.8 * lit, abs(u.y - lip * 0.35) + step(0.118, abs(u.x)) * 9 - 0.0038, soft);
    }

    // Bubbles rise, and more of them after a click.
    for (int b = 0; b < 26; b++) {
        float seed = hash(float2(b, 31)), speed = 0.045 + 0.06 * hash(float2(b, 47));
        float up = frac(time * speed + seed * 7);
        float2 c = float2(wide * hash(float2(b, 61)) + 0.018 * sin(time * 1.3 + seed * 40), up * 1.15);
        float wide_ = 0.004 + 0.011 * seed;
        if (b > 15) {
            float a = seed * 2 * PI;
            c = spot + float2(cos(a), sin(a)) * 0.10 * (1 - exp(-since * 4)) + float2(0.01 * sin(since * 5 + b), since * (0.16 + 0.14 * seed));
            wide_ *= alive * smoothstep(2.6, 1.2, since);
        }
        float2 from = p - c, off = c - pointer;
        from -= alive * normalize(off + 1e-4) * 0.03 * exp(-dot(off, off) * 260);
        float d = length(from);
        color += day * float3(0.45, 0.75, 0.80) * (smoothstep(0.0022, 0.0, abs(d - wide_)) * 0.50 + smoothstep(wide_, 0.0, d) * 0.10 + smoothstep(0.0032, 0.0, length(from - wide_ * float2(-0.35, 0.4))) * 0.7) * step(0.0015, wide_);
    }
    return color;
}

// ---------- Eldflugor ----------

float3 fireflies(float2 p, float wide) {
    float3 color = lerp(float3(0.115, 0.135, 0.165), float3(0.010, 0.020, 0.062), smoothstep(0.22, 0.95, p.y));
    color += stars(p) * float3(0.8, 0.9, 1.0) * smoothstep(0.45, 0.8, p.y) * 0.8;
    float2 moon = p - float2(wide * 0.74, 0.80);
    color += float3(0.55, 0.62, 0.72) * exp(-length(moon) * 6) * 0.35;
    float face = length(moon) - 0.052;
    color = lerp(color, float3(0.92, 0.93, 0.86) * (0.72 + 0.30 * clouds(moon * 26 + 5, 3)), smoothstep(0.0012, -0.0012, face));
    for (int i = 0; i < 4; i++) {
        float x = p.x + alive * (pointer.x - wide / 2) * 0.012 * i;
        float crowns = clouds(float2(x * (3.2 + i * 1.4) + i * 17.3, 2 + i), 5);
        float edge = 0.50 - 0.105 * i + 0.22 * (crowns - 0.45) + 0.030 * noise(float2(x * 46, i * 9)) + 0.10 * pow(abs(x / wide - 0.5) * 2, 2) * (i + 1) * 0.5;
        float3 tree = lerp(float3(0.052, 0.085, 0.105), float3(0.006, 0.016, 0.018), i / 3.0);
        tree += float3(0.050, 0.070, 0.080) * smoothstep(0.16, 0.0, p.y - edge + 0.24) * (1 - i / 3.5);
        color = lerp(color, tree, smoothstep(-0.0016, 0.0016, edge - p.y));
    }
    float glow = 0;
    float3 sparks = 0;
    for (int b = 0; b < 44; b++) {
        float seed = hash(float2(b, 3)), other = hash(float2(b, 11));
        float t = time * (0.05 + 0.05 * seed) + seed * 90;
        float2 at = float2(wide * (0.5 + 0.52 * sin(t * 1.1 + other * 17)), 0.26 + 0.22 * other + 0.15 * sin(t * 1.9 + seed * 31));
        at += 0.018 * float2(sin(time * 0.9 + b), cos(time * 1.2 + b * 2));
        // Those nearby come and circle around the pointer, and a click scares them away.
        float2 to = pointer - at;
        float drawn = alive * exp(-dot(to, to) * 7) * 0.86;
        float turn = time * (0.5 + seed) + b;
        at = lerp(at, pointer + float2(cos(turn), sin(turn * 1.3)) * (0.035 + 0.075 * other), drawn);
        float2 off = at - spot;
        at += alive * normalize(off + 1e-4) * 0.30 * exp(-since * 1.1) * exp(-dot(off, off) * 14) * saturate(since * 6);
        float blink = pow(0.5 + 0.5 * sin(time * (0.8 + 1.3 * other) + seed * 50), 2) * 0.85 + 0.15;
        blink = max(blink, drawn * 0.9);
        float d = length(p - at), near = 0.5 + 0.9 * seed;
        sparks += blink * near * (float3(1.5, 1.25, 0.45) * exp(-d * d * 60000 / near) * 2.2 + float3(0.85, 0.80, 0.18) * exp(-d * 62 / near) * 0.36);
        glow += blink * exp(-d * 11) * 0.022;
    }
    color += sparks + glow * float3(0.85, 0.85, 0.28);
    // Grass in front, lit by the swarm.
    for (int l = 0; l < 3; l++) {
        float many = 62 - l * 13, x = p.x * many + l * 37.7;
        for (int n = -1; n <= 1; n++) {
            float cell = floor(x) + n, seed = hash(float2(cell, l + 2));
            float tall = (0.075 + 0.115 * seed) * (1 + 0.25 * l) * (0.65 + 0.7 * noise(float2(cell * 0.09, l))), up = p.y / tall;
            float push = alive * exp(-pow((cell - l * 37.7) / many - pointer.x, 2) * 60) * smoothstep(0.35, 0.05, pointer.y);
            float lean = (seed - 0.5) * 1.5 + 0.55 * sin(time * 0.7 + cell * 0.21) + push * 1.6 * sign((cell - l * 37.7) / many - pointer.x);
            float blade = abs(x - cell - 0.5 - lean * up * up) - 0.21 * (1 - up);
            float3 green = lerp(float3(0.004, 0.012, 0.010), float3(0.016, 0.052, 0.030), up * (1 - l * 0.28)) + glow * float3(0.50, 0.62, 0.12) * up * 1.6;
            color = lerp(color, green, up < 1 ? smoothstep(0.06, -0.06, blade) : 0);
        }
    }
    return color;
}

// ---------- Rymden ----------

float3 space(float2 p, float wide) {
    float2 shift = alive * (pointer - float2(wide / 2, 0.5));
    float3 color = float3(0.004, 0.005, 0.014);
    for (int i = 0; i < 4; i++) {
        float2 c = p * (0.55 + 0.35 * i) + shift * 0.035 * (i + 1) + i * 5.3 + time * 0.0007 * (i + 1);
        color += stars(c) * lerp(float3(0.7, 0.82, 1.0), float3(1.0, 0.82, 0.62), hash(floor(c * 55) + 9)) * (0.45 + 0.22 * i);
    }
    // A galaxy seen at an angle. It turns slowly and bends towards the pointer.
    float2 g = p + shift * 0.05 - float2(wide * 0.40, 0.56);
    g = turned(g, 0.42);
    g.y *= 2.35;
    float far = length(g), angle = atan2(g.y, g.x);
    float swirl = angle * 2 + log(far + 0.03) * 5.2 - time * 0.035;
    float2 around = float2(cos(swirl / 2), sin(swirl / 2));
    float dust = clouds(around * far * 6 + far * 4 + 20, 5);
    float arm = pow(0.5 + 0.5 * cos(swirl), 1.9) * smoothstep(0.02, 0.14, far) * exp(-far * 3.9);
    float3 warm = float3(1.0, 0.66, 0.38), cold = float3(0.26, 0.42, 1.0), rose = float3(0.95, 0.26, 0.55);
    color += arm * lerp(warm, cold, smoothstep(0.05, 0.40, far)) * (0.25 + 1.6 * dust * dust) * 1.5;
    color += arm * rose * smoothstep(0.52, 0.75, dust) * 1.1;
    color += exp(-far * far * 260) * warm * 1.5 + exp(-far * 12) * warm * 0.55 + exp(-far * 3.6) * cold * 0.10;
    color += arm * (stars((p + shift * 0.05) * 3.1) + stars((p + shift * 0.05) * 4.3 + 7)) * 1.5;
    float veil = clouds(p * 1.7 + shift * 0.06 + 40 + time * 0.003, 5);
    color += pow(saturate(veil - 0.42), 2) * lerp(float3(0.30, 0.10, 0.60), float3(0.05, 0.35, 0.55), p.x / wide) * 2.0;

    // A planet with a ring. The pointer is its sun.
    float2 c = (p + shift * 0.14 - float2(wide * 0.80, 0.27)) / 0.135;
    float3 sun = normalize(lerp(float3(-0.7, 0.55, 0.45), float3((pointer - float2(wide * 0.80, 0.27)) * 2.2, 0.55), alive));
    float2 flat_ = turned(c, -0.36);
    float band = length(flat_ * float2(1, 3.9));
    float ring_ = smoothstep(1.36, 1.40, band) * smoothstep(2.22, 2.16, band) * (0.35 + 0.65 * noise(float2(band * 26, 2))) * (1 - 0.8 * smoothstep(0.03, 0.0, abs(band - 1.83)));
    float3 ringColor = float3(0.80, 0.68, 0.55) * (0.35 + 0.65 * saturate(0.6 + 0.5 * dot(normalize(c), sun.xy)));
    float inside = length(c);
    if (flat_.y > 0) color = lerp(color, ringColor, ring_ * 0.75);
    if (inside < 1.02) {
        float3 n = float3(c, sqrt(saturate(1 - inside * inside)));
        float2 m = turned(n.xy, -0.36);
        float stripes = clouds(float2(m.x * 1.2 + time * 0.012, m.y * 6.5 + 0.35 * noise(m * 5 + time * 0.02)), 4);
        float3 ground = lerp(float3(0.38, 0.17, 0.30), float3(0.98, 0.66, 0.44), smoothstep(0.25, 0.68, stripes));
        float bright = saturate(dot(n, sun) * 1.15 + 0.06);
        ground = ground * bright + float3(0.25, 0.45, 1.0) * pow(1 - n.z, 3) * (0.10 + 0.9 * bright);
        color = lerp(color, ground, smoothstep(1.008, 0.992, inside));
    }
    color += float3(0.20, 0.36, 0.95) * exp(-max(inside - 1, 0) * 9) * step(1, inside) * 0.22;
    if (flat_.y <= 0) color = lerp(color, ringColor, ring_ * 0.85);

    // Shooting stars: one now and then, and one for each click.
    for (int k = 0; k < 2; k++) {
        float turn = floor(time / 11), age = k == 0 ? frac(time / 11) * 11 : since;
        float2 from = k == 0 ? float2(wide * hash(float2(turn, 1)), 0.75 + 0.25 * hash(float2(turn, 2))) : spot;
        if (k == 1 && alive == 0) age = 99;
        float2 way = normalize(float2(k == 0 ? hash(float2(turn, 3)) - 0.5 : -0.8, -0.45));
        float2 rel = p - from - way * age * 1.1;
        float behind = -dot(rel, way), aside = abs(dot(rel, float2(way.y, -way.x)));
        float on = smoothstep(1.1, 0.3, age);
        color += on * float3(0.85, 0.92, 1.0) * (exp(-aside * 900) * exp(-max(behind, 0) * 9) * step(0, behind) * step(behind, age * 1.1) + exp(-dot(rel, rel) * 30000)) * 1.4;
    }
    return color;
}

// ---------- Svart hål ----------

/// What glows in the disk at this place. It is turned faster near the hole, and starts over in two halves so that nobody sees it.
float glowing(float2 c, float far) {
    float sum = 0;
    for (int k = 0; k < 2; k++) {
        float turn = frac(time / 60 + k * 0.5);
        float2 a = turned(c, -turn * 60 * 1.1 / pow(far, 1.5)) * 0.75 + k * 11;
        float streak = clouds(float2(far * 3.2 + k * 5, noise(a) * 1.6), 3);
        sum += (1 - abs(turn * 2 - 1)) * (0.30 + 1.5 * pow(clouds(a * 1.7, 4), 1.4)) * (0.35 + 1.1 * streak);
    }
    return sum;
}

float3 hole(float2 p, float wide) {
    float2 lean = alive * (pointer - float2(wide / 2, 0.5));
    float2 q = turned(p - float2(wide * 0.5, 0.5), 0.24);
    float up = 0.15 + lean.y * 0.22, round_ = lean.x * 0.30 + time * 0.003;
    float3 x = 16 * float3(sin(round_) * cos(up), sin(up), -cos(round_) * cos(up));
    float3 ahead = normalize(-x), right = normalize(cross(float3(0, 1, 0), ahead));
    float3 v = normalize(ahead * 1.28 + q.x * right + q.y * cross(ahead, right));
    float3 momentum = cross(x, v);
    float pull = 1.5 * dot(momentum, momentum);
    float3 color = 0;
    float clear_ = 1, nearest = 99;
    // Light bends around the hole, so every ray is followed step by step.
    for (int i = 0; i < 120; i++) {
        float far = length(x);
        nearest = min(nearest, far);
        if (far < 1.02) { clear_ = 0; break; }
        if (far > 16.5 && dot(x, v) > 0) break;
        float pace = clamp(far * 0.105, 0.04, 1.1);
        v -= pull * x / pow(far, 5) * pace;
        float3 next = x + v * pace;
        if (next.y * x.y < 0 && clear_ > 0.02) {
            float3 c = lerp(x, next, x.y / (x.y - next.y));
            float out_ = length(c.xz);
            if (out_ > 2.5 && out_ < 10.5) {
                float there = smoothstep(2.5, 3.2, out_) * smoothstep(10.5, 5.0, out_);
                float thick = saturate(glowing(c.xz, out_) * there);
                float heat = saturate(1.15 - (out_ - 2.5) / 6.5);
                float3 tint = lerp(float3(0.95, 0.16, 0.03), float3(1.0, 0.56, 0.18), smoothstep(0.0, 0.55, heat));
                tint = lerp(tint, float3(1.0, 0.92, 0.80), smoothstep(0.55, 1.0, heat));
                // The side that comes towards us is brighter.
                float toward = dot(normalize(cross(float3(0, 1, 0), c)), normalize(v));
                float beam = pow(saturate(1 - 0.48 * toward / sqrt(out_ * 0.4)), 3);
                color += clear_ * thick * tint * beam * (0.35 + 3.4 * heat * heat);
                clear_ *= 1 - thick * 0.80;
            }
        }
        x = next;
    }
    v = normalize(v);
    float2 sky = float2(atan2(v.x, v.z), asin(clamp(v.y, -1, 1)));
    float3 behind = stars(sky * 0.9 + 4) * float3(0.8, 0.88, 1.0) + stars(sky * 1.7 + 9) * float3(1.0, 0.82, 0.65) * 0.6;
    float veil = clouds(sky * 2.2 + 3, 5);
    behind += pow(saturate(veil - 0.40), 2) * lerp(float3(0.10, 0.16, 0.55), float3(0.50, 0.12, 0.40), noise(sky * 1.3 + 8)) * 1.5 + float3(0.003, 0.004, 0.010);
    color += behind * clear_;
    color += float3(1.0, 0.62, 0.30) * exp(-pow((nearest - 1.5) * 7, 2)) * 0.22 * clear_; // the ring of light that has gone around
    color += float3(1.0, 0.45, 0.16) * exp(-dot(q, q) * 7) * 0.055 * smoothstep(1.0, 3.0, nearest);
    float wave = length(p - spot) - since * 0.5;
    color *= 1 + alive * 0.9 * exp(-wave * wave * 400) * exp(-since * 1.6);
    return 1 - exp(-color * 1.25);
}

// ---------- Neonstad ----------

float3 neon(float seed) {
    return seed < 0.34 ? float3(1.0, 0.16, 0.58) : seed < 0.68 ? float3(0.10, 0.85, 1.0) : seed < 0.86 ? float3(0.66, 0.30, 1.0) : float3(1.0, 0.62, 0.18);
}

float3 skyline(float2 p, float wide, float shore) {
    float high = (p.y - shore) / (1 - shore);
    float3 color = lerp(float3(1.00, 0.36, 0.34), float3(0.46, 0.07, 0.46), smoothstep(0.0, 0.34, high));
    color = lerp(color, float3(0.075, 0.025, 0.20), smoothstep(0.26, 0.66, high));
    color = lerp(color, float3(0.014, 0.010, 0.055), smoothstep(0.60, 1.05, high));
    color += stars(p) * smoothstep(0.5, 0.9, high);
    float shift = alive * (pointer.x - wide / 2);

    // The sun, cut by bands that sink slowly.
    float2 s = p - float2(wide * 0.5 - shift * 0.02, shore + 0.335);
    float away = length(s), disk = smoothstep(0.2315, 0.2300, away);
    float down = saturate((0.06 - s.y) / 0.30);
    float band = frac(s.y * 26 + time * 0.10);
    disk *= s.y > 0.06 ? 1 : smoothstep(down * 0.95 - 0.06, down * 0.95, band);
    color += float3(1.0, 0.22, 0.42) * exp(-max(away - 0.22, 0) * 7) * 0.42;
    color = lerp(color, lerp(float3(1.0, 0.16, 0.48), float3(1.0, 0.86, 0.36), smoothstep(-0.20, 0.20, s.y)) * 1.05, disk);
    // Thin clouds in front of it.
    float mist = smoothstep(0.50, 0.78, clouds(float2(p.x * 1.5 + time * 0.004, p.y * 14), 5));
    color = lerp(color, float3(0.42, 0.08, 0.40), mist * 0.55 * smoothstep(0.75, 0.25, high));

    for (int i = 0; i < 4; i++) {
        float broad = 0.052 + 0.020 * i, x = (p.x + shift * 0.018 * i) / broad + i * 41.3;
        float id = floor(x), in_ = frac(x), seed = hash(float2(id, i + 3)), other = hash(float2(id, i + 71));
        float middle = abs((id + 0.5 - i * 41.3) * broad / wide - 0.5) * 2;
        // Lower in front of the sun, so that it shows.
        float roof = shore + (0.10 + 0.34 * seed * seed) * (0.45 + 0.75 * smoothstep(0.05, 0.75, middle)) * (1.15 - 0.17 * i) + (other > 0.6 && abs(in_ - 0.5) < 0.22 ? 0.022 : 0);
        float gap = 0.035 + 0.05 * other;
        float inside = smoothstep(0.0, 0.02, in_ - gap) * smoothstep(0.0, 0.02, 1 - gap - in_) * smoothstep(0.0012, -0.0012, p.y - roof);
        float3 wall = lerp(float3(0.33, 0.075, 0.36), float3(0.020, 0.012, 0.050), pow((i + 0.6) / 3.6, 0.55));
        wall += float3(0.55, 0.12, 0.32) * exp(-(p.y - shore) * 13) * (1 - i / 4.0) * 0.55;
        // Windows, some of which go out and come back.
        float many = 5 + floor(other * 4), tall = 0.0125 - 0.001 * i;
        float2 w = float2((in_ - gap) / (1 - 2 * gap) * many, (roof - p.y) / tall);
        float2 pane = floor(w), at = frac(w);
        float lit = hash(pane + float2(id * 7.1, i * 13 + floor(time * 0.05 + hash(pane + id) * 9)));
        float glass = smoothstep(0.12, 0.24, at.x) * smoothstep(0.88, 0.76, at.x) * smoothstep(0.22, 0.34, at.y) * smoothstep(0.90, 0.78, at.y) * step(1, pane.y);
        float3 lamp = other < 0.55 ? float3(1.0, 0.72, 0.38) : other < 0.8 ? float3(0.45, 0.80, 1.0) : float3(1.0, 0.42, 0.75);
        wall += glass * step(0.60 - 0.06 * i, lit) * lamp * (0.25 + 0.75 * lit) * (0.42 + 0.20 * i);
        // Strips of neon along some of the edges and roofs.
        if (seed > 0.45 && i > 0) {
            float edge = min(abs(in_ - gap - 0.03), abs(1 - gap - 0.03 - in_)) * broad;
            float3 tube = neon(hash(float2(id, i + 19)));
            float flicker = 0.85 + 0.15 * step(0.1, frac(time * 0.23 + other * 7));
            wall += tube * flicker * (exp(-edge * edge * 1.1e6) * 1.1 + exp(-edge * 260) * 0.22) * step(0.6, other);
            wall += tube * flicker * (exp(-pow((roof - p.y - 0.004) * 900, 2)) + exp(-abs(roof - p.y) * 170) * 0.30);
        }
        // A sign on the tallest ones in front.
        if (i == 2 && seed > 0.62) {
            float2 sign_ = float2((in_ - 0.5) / 0.20, (roof - p.y - 0.085) / 0.048);
            float frame_ = max(abs(sign_.x), abs(sign_.y));
            float3 tube = neon(hash(float2(id, 5)));
            float marks = step(0.5, hash(floor(float2(sign_.x * 2.5, sign_.y * 5) + id * 3))) * step(frame_, 0.78);
            wall = lerp(wall, tube * (0.12 + 0.85 * marks), step(frame_, 1.0) * 0.92);
            wall += tube * exp(-abs(frame_ - 1) * 16) * 0.75;
        }
        color = lerp(color, wall, inside);
        // A mast with a red light.
        if (other > 0.72 && i > 1) {
            float2 m = float2((in_ - 0.5) * broad, p.y - roof);
            color = lerp(color, float3(0.02, 0.012, 0.05), step(abs(m.x), 0.0009) * step(0, m.y) * step(m.y, 0.045));
            color += float3(1.0, 0.10, 0.12) * exp(-length(m - float2(0, 0.046)) * 260) * (0.5 + 0.5 * sin(time * 2 + seed * 20)) * 1.6;
        }
    }
    // Traffic in the air.
    for (int c = 0; c < 10; c++) {
        float seed = hash(float2(c, 83)), way = seed > 0.5 ? 1 : -1;
        float2 at = float2(frac(seed * 9 + way * time * (0.010 + 0.016 * hash(float2(c, 5)))) * (wide + 0.4) - 0.2, shore + 0.16 + 0.34 * hash(float2(c, 29)) + 0.004 * sin(time + c));
        float2 off = p - at;
        float tail = saturate(1 + off.x * way / 0.07) * step(off.x * way, 0) * exp(-off.y * off.y * 1.6e6);
        color += (way > 0 ? float3(0.75, 0.92, 1.0) : float3(1.0, 0.20, 0.22)) * (tail * 0.40 + exp(-dot(off, off) * 2.5e5) * 1.3 + exp(-length(off) * 130) * 0.25);
    }
    return color;
}

float3 city(float2 p, float wide) {
    const float shore = 0.265;
    if (p.y >= shore) return skyline(p, wide, shore);
    float depth = shore - p.y;
    float2 q = float2(p.x, shore + depth * 1.45);
    float swell = noise(float2(p.x * 14, p.y * 190 - time * 0.9)) + 0.6 * noise(float2(p.x * 31 + 7, p.y * 330 + time * 0.7)) - 0.8;
    q.x += swell * (0.006 + depth * 0.085) + ring(float2(p.x, p.y)) * 0.02;
    q.y += swell * depth * 0.22;
    float3 color = skyline(q, wide, shore) * 0.55 + skyline(q + float2(0.004, 0.012 + depth * 0.12), wide, shore) * 0.28;
    color *= lerp(0.96, 0.34, saturate(depth / shore)) * float3(0.92, 0.90, 1.05);
    float glint = pow(saturate(noise(float2(p.x * 46, p.y * 420 - time * 1.4))), 9);
    color += glint * exp(-abs(p.x - wide / 2) * 4.5) * float3(1.0, 0.45, 0.55) * 1.1;
    return color + float3(1.0, 0.45, 0.50) * exp(-depth * 420) * 0.30;
}

// ---------- Regn ----------

/// A street at night that is out of focus. `sharp` is 1 through a drop and 0 through misty glass.
float3 street(float2 p, float wide, float sharp) {
    float3 color = lerp(float3(0.060, 0.050, 0.085), float3(0.010, 0.016, 0.040), smoothstep(0.1, 0.9, p.y));
    color += float3(0.36, 0.15, 0.07) * exp(-pow((p.y - 0.36) * 4.2, 2)) * 0.55;
    for (int b = 0; b < 46; b++) {
        float seed = hash(float2(b, 17)), other = hash(float2(b, 43)), third = hash(float2(b, 91));
        float2 at = float2(wide * frac(seed * 5.3 + b * 0.618), 0.40 + 0.52 * other * other);
        float size_ = 0.020 + 0.034 * third;
        float3 tint = seed < 0.42 ? float3(1.0, 0.56, 0.20) : seed < 0.62 ? float3(1.0, 0.82, 0.56) : seed < 0.76 ? float3(0.20, 0.72, 0.95) : seed < 0.90 ? float3(1.0, 0.22, 0.46) : float3(0.25, 0.95, 0.55);
        if (b < 14) { // cars on the street, white ones towards us and red ones away
            float way = b % 2 ? 1 : -1;
            at = float2(frac(seed * 3 + way * time * (0.008 + 0.010 * other)) * (wide + 0.3) - 0.15, 0.22 + 0.10 * third);
            tint = b % 2 ? float3(1.0, 0.16, 0.12) : float3(1.0, 0.90, 0.72);
            size_ = 0.030 + 0.016 * other;
        }
        float d = length(p - at) / (size_ * lerp(1.5, 0.75, sharp));
        float disk = smoothstep(1.0, lerp(0.45, 0.90, sharp), d) * (0.55 + 0.45 * smoothstep(0.45, 0.95, d));
        color += tint * disk * (0.20 + 0.42 * third) * lerp(0.65, 1.25, sharp);
        color += tint * exp(-d * 1.7) * 0.030;
        // Its reflection in the wet street.
        float2 m = (p - float2(at.x, 0.16 - (at.y - 0.2) * 0.22)) / float2(size_ * 0.9, 0.075);
        color += tint * exp(-dot(m, m)) * 0.085;
    }
    return color;
}

/// Height of the water at a place on the glass, and in y how much mist is gone.
float2 water(float2 p, float wide) {
    float tall = 0, dry = 0;
    // Small drops that come and go where they are.
    for (int k = 0; k < 2; k++) {
        float2 grid = p * (k ? 62 : 34) + k * 9.7, cell = floor(grid), at = frac(grid) - 0.5;
        float seed = hash(cell), age = frac(time * 0.035 + seed * 11);
        float2 place = (float2(hash(cell + 5), hash(cell + 13)) - 0.5) * 0.55;
        float round_ = (0.12 + 0.24 * hash(cell + 23)) * smoothstep(0, 0.12, age) * smoothstep(1, 0.75, age) * step(0.38, seed);
        tall = max(tall, sqrt(saturate(1 - dot(at - place, at - place) / max(round_ * round_, 1e-5))) * round_ / (k ? 62 : 34));
    }
    // Large ones that run down, stop and go on, with a wet trail behind them.
    for (int l = 0; l < 3; l++) {
        float broad = 0.105 - 0.026 * l, x = p.x / broad + l * 7.31, id = floor(x);
        float seed = hash(float2(id, l + 2)), run = time * (0.030 + 0.045 * hash(float2(id, l + 31))) + seed * 17;
        float turn = floor(run), f = frac(run);
        f += 0.055 * sin(f * 2 * PI * 3) / 3;
        float y = 1.12 - f * 1.45;
        float bend = hash(float2(id, turn + l * 9)) - 0.5;
        float line_ = (id + 0.5 + bend * 0.45 - l * 7.31) * broad;
        float sway = 0.10 * broad * (sin(p.y * 23 + turn * 5 + seed * 30) + 0.5 * sin(p.y * 51 + seed * 9));
        float off = p.x - line_ - sway, big = 0.0105 + 0.0060 * seed - 0.0012 * l;
        float2 d = float2(off, (p.y - y) * (p.y > y ? 0.62 : 1.0)) / big;
        tall = max(tall, sqrt(saturate(1 - dot(d, d))) * big);
        float above = p.y - y, length_ = 0.20 + 0.35 * seed;
        float wet = step(0, above) * smoothstep(length_, 0, above);
        float trail = wet * smoothstep(big * 0.75, big * 0.35, abs(off));
        dry = max(dry, trail);
        // Beads that are left behind.
        float bead = floor(p.y * 44), sized = big * (0.18 + 0.34 * hash(float2(bead, id + turn))) * wet;
        float2 e = float2(off + (hash(float2(bead, 3)) - 0.5) * big * 0.5, p.y - (bead + 0.5) / 44);
        tall = max(tall, sqrt(saturate(1 - dot(e, e) / max(sized * sized, 1e-8))) * sized);
    }
    // The pointer wipes the glass, and leaves small drops along the line where it was pulled.
    float2 to = p - pointer;
    dry = max(dry, alive * (1 - held) * smoothstep(0.075, 0.035, length(to) + 0.018 * noise(p * 34)));
    dry = max(dry, smoothstep(0.10, 0.45, flow.w + 0.12 * noise(p * 60)));
    float2 grid = p * 88, cell = floor(grid), at = frac(grid) - 0.5 - (float2(hash(cell + 2), hash(cell + 6)) - 0.5) * 0.5;
    float round_ = (0.16 + 0.26 * hash(cell + 9)) * smoothstep(0.20, 0.75, flow.w) * step(0.35, hash(cell));
    tall = max(tall, sqrt(saturate(1 - dot(at, at) / max(round_ * round_, 1e-5))) * round_ / 88);
    // The water that the pointer gathers. It hangs under it, and runs down when it is let go.
    float big = 0.030 * sqrt(mass) * (1 + 0.04 * sin(time * 9));
    float2 d = p - blob + float2(0.004 * sin(p.y * 60 + time * 4), 0);
    d.y *= d.y > 0 ? lerp(0.95, 0.55, 1 - held) : 1.0;
    float body = sqrt(saturate(1 - dot(d, d) / max(big * big, 1e-7))) * big * 0.8;
    tall = max(tall, body * step(0.02, mass));
    return float2(tall, dry);
}

float3 rain(float2 p, float wide) {
    const float e = 0.0011;
    float2 here = water(p, wide);
    float2 slope = float2(water(p + float2(e, 0), wide).x - here.x, water(p + float2(0, e), wide).x - here.x) / e;
    float drop = smoothstep(0.0004, 0.0022, here.x);
    // A drop is a small lens that shows the street upside down.
    float2 through = p + clamp(slope, -2.4, 2.4) * float2(0.16, 0.20) * drop;
    through.y = lerp(through.y, 0.45, drop * 0.45); // a lens gathers light from the whole street, so drops against the dark sky shine too
    float sharp = max(drop, here.y * 0.85);
    float3 color = street(through, wide, sharp);
    float mist = (1 - sharp) * (0.55 + 0.35 * noise(p * 3 + 4));
    color = lerp(color, float3(0.135, 0.145, 0.190) * (0.55 + 0.6 * p.y) + color * 0.45, mist * 0.55);
    float3 normal = normalize(float3(-slope, 1.4));
    color += drop * pow(saturate(dot(normal, normalize(float3(-0.45, 0.75, 0.55)))), 22) * float3(0.75, 0.85, 1.0) * 0.75;
    color *= 1 - drop * 0.35 * smoothstep(0.9, 2.4, length(slope));
    float flash = alive * exp(-since * 5) * (0.6 + 0.4 * sin(since * 60)); // lightning where you click
    color += flash * float3(0.50, 0.58, 0.85) * (0.20 + 0.45 * exp(-length(p - spot) * 2.2));
    float2 edge = (p - float2(wide / 2, 0.5)) / float2(wide, 1);
    return color * (1.12 - 0.75 * dot(edge, edge));
}

// ---------- Sakura ----------

/// Sharp ridges with round valleys between them.
float ribs(float2 p) {
    float sum = 0, weight = 0.5;
    for (int i = 0; i < 4; i++) {
        float n = 1 - abs(2 * noise(p) - 1);
        sum += weight * n * n;
        p = p * float2(2.1, 1.7) + float2(5.3, 11.9);
        weight *= 0.5;
    }
    return sum;
}

float3 fuji(float2 p, float wide, float shore) {
    float high = (p.y - shore) / (1 - shore);
    float3 low = float3(1.55, 0.82, 0.62);
    float3 color = lerp(low, float3(1.10, 0.46, 0.56), smoothstep(0.02, 0.36, high));
    color = lerp(color, float3(0.46, 0.30, 0.64), smoothstep(0.30, 0.72, high));
    color = lerp(color, float3(0.17, 0.17, 0.46), smoothstep(0.66, 1.10, high));
    float shift = alive * (pointer.x - wide / 2);
    float2 sun = p - float2(wide * 0.60 - shift * 0.010, shore + 0.40);
    color += float3(1.0, 0.36, 0.22) * exp(-length(sun) * 5) * 0.55;
    color = lerp(color, lerp(float3(1.9, 0.52, 0.34), float3(2.2, 1.05, 0.62), smoothstep(-0.11, 0.11, sun.y)), smoothstep(0.1215, 0.1200, length(sun)));
    float streak = smoothstep(0.50, 0.80, clouds(float2(p.x * 1.1 + time * 0.005, p.y * 11 + 3), 5) * 1.12);
    color = lerp(color, float3(1.55, 0.80, 0.80), streak * 0.50 * smoothstep(1.0, 0.45, high));

    float x = p.x - wide * 0.44 + shift * 0.006, d = abs(x);
    float rough = clouds(float2(x * 14, 3), 5) - 0.47;
    // The rim of the crater has horns at both ends and a dip between them.
    float rim = 0.408 + 0.012 * smoothstep(0.035, 0.070, d) - 0.05 * d + 0.010 * noise(float2(x * 46, 1)) + 0.006 * noise(float2(x * 130, 4));
    float ridge = shore + min(0.50 * exp(-d * (x < 0 ? 2.15 : 2.35)) + 0.009 * exp(-pow((x - 0.235) / 0.035, 2)), rim) + rough * 0.012;
    float3 hill = 0;
    [branch] if (p.y < ridge + 0.002) {
        // Round the mountain and down it, so that ribs and gullies run from the top and spread out.
        float tall = saturate((p.y - shore) / 0.50), side = clamp(x * 2.25 / -log(clamp(tall, 0.02, 0.86)), -1, 1);
        float bent = (clouds(float2(x * 7 + 2, p.y * 9), 4) - 0.47) * 0.55;
        float2 at = float2(asin(side * 0.97) * 3.1 + bent + 9, tall * 1.5 + 3);
        float rib = ribs(at), turn = (ribs(at - float2(0.05, 0)) - ribs(at + float2(0.05, 0))) * 1.5;
        float grain = clouds(turned(p, 0.5) * 150, 4) - 0.47;
        float lit = saturate(0.42 + 0.34 * side + turn + grain * 0.35);
        float3 rock = lerp(float3(0.125, 0.095, 0.270), float3(0.66, 0.30, 0.36), lit * lit * (3 - 2 * lit)) * (0.86 + 0.30 * rib);
        float3 snow = lerp(float3(0.50, 0.46, 0.98), float3(2.05, 1.50, 1.36), smoothstep(0.10, 0.90, lit));
        // Snow stays longest in the gullies, and the ribs stick up through it.
        float deep = tall - 0.50 - (rib - 0.42) * 0.42 - grain * 0.16 - d * 0.18;
        hill = lerp(rock, snow, smoothstep(-0.012, 0.030, deep) * lerp(0.80, 1, smoothstep(0.02, 0.16, deep)));
        hill = lerp(hill, float3(0.80, 0.46, 0.66), 0.16 + 0.20 * (1 - tall)); // the air between
        hill = lerp(hill, low * 0.95, exp(-(p.y - shore) * 9) * 0.80);
    }
    color = lerp(color, hill, smoothstep(0.0012, -0.0012, p.y - ridge));
    for (int i = 0; i < 3; i++) {
        float far = p.x * (2.2 + i) + i * 19.7 + shift * 0.02 * (i + 1);
        float wood = shore + 0.090 - 0.026 * i + 0.075 * (clouds(float2(far, i * 5.0), 4) - 0.45) + 0.010 * noise(float2(far * 34, i));
        float3 tint = lerp(float3(0.74, 0.38, 0.56), float3(0.17, 0.10, 0.27), (i + 0.4) / 2.4);
        tint = lerp(tint, low * 0.8, 0.35 * noise(float2(p.x * 3 - time * 0.02, i)) * smoothstep(0.05, 0.0, p.y - shore));
        color = lerp(color, tint, smoothstep(0.0012, -0.0012, p.y - wood));
    }
    return color;
}

/// A boat with a roof: in x how much of it is here and in y how much of that is the dark roof with its posts.
float2 boat(float2 p) {
    const float soft = 0.0010;
    float hull = max(max(p.y - 0.026 - 1.15 * p.x * p.x, -p.y), abs(p.x) - 0.100 - p.y * 0.75);
    float roof = max(abs(p.y - 0.094 + 2.4 * p.x * p.x) - 0.0065, abs(p.x) - 0.074);
    float posts = max(abs(abs(p.x) - 0.052) - 0.0028, abs(p.y - 0.055) - 0.034);
    float pole = max(abs(p.x - 0.128) - 0.0016, abs(p.y - 0.070) - 0.040);
    float dark = min(min(roof, posts), pole);
    return float2(smoothstep(soft, -soft, min(hull, dark)), smoothstep(soft, -soft, dark));
}

/// Above 0 where there are flowers.
float crown(float2 p, float wide) {
    float left = p.y - 0.55 - 0.42 * smoothstep(0.0, wide * 0.46, p.x);
    float right = p.y - 0.72 - 0.30 * smoothstep(0.0, wide * 0.30, wide - p.x);
    return max(left, right) * 2.6 + (clouds(p * 4.6 + 2, 4) - 0.50) * 1.9;
}

float3 sakura(float2 p, float wide) {
    const float shore = 0.235;
    const float2 stand = float2(wide * 0.765, 0.150);
    float2 q = p;
    float depth = shore - p.y;
    float swell = 0;
    if (depth > 0) {
        swell = (noise(float2(p.x * 9, p.y * 150 - time * 0.6)) - 0.5) * (0.010 + depth * 0.09) + ring(p) * 0.02;
        q = float2(p.x + swell, shore + depth * 1.5 + swell * 0.4);
    }
    float3 color = fuji(q, wide, shore);
    if (depth > 0) {
        color = color * lerp(0.86, 0.42, saturate(depth / shore)) * float3(0.92, 0.92, 1.06);
        color += pow(saturate(noise(float2(p.x * 40, p.y * 380 - time))), 9) * float3(1.4, 0.8, 0.6) * 0.35;
    }
    color += float3(1.5, 0.80, 0.66) * exp(-abs(p.y - shore) * 75) * 0.22 * (0.4 + noise(float2(p.x * 3 + time * 0.03, 2)));

    // A boat for the evening, with a lantern at the bow.
    float2 g = (p - stand - float2(0, 0.0016 * sin(time * 0.9))) / 1.5;
    float2 under = float2(g.x + swell * 1.4, -g.y * 1.02);
    float2 mirror = boat(under) * step(g.y, 0);
    color = lerp(color, lerp(float3(0.30, 0.10, 0.12), float3(0.08, 0.04, 0.09), mirror.y), mirror.x * 0.72 * smoothstep(0.16, 0.0, -g.y));
    float2 here = boat(g);
    float3 plank = float3(0.62, 0.25, 0.15) * (0.55 + 0.45 * smoothstep(0.05, -0.12, g.x) + 0.25 * noise(g * float2(18, 260)) + 0.5 * smoothstep(0.004, 0.0, abs(g.y - 0.021 - 1.15 * g.x * g.x)));
    color = lerp(color, lerp(plank, float3(0.10, 0.05, 0.10), here.y), here.x * smoothstep(-0.002, 0.004, g.y));
    float lamp = length((g - float2(0.128, 0.098)) * float2(1, 0.8));
    color = lerp(color, float3(2.6, 1.35, 0.55), smoothstep(0.0115, 0.0100, lamp));
    color += float3(1.5, 0.65, 0.22) * (exp(-lamp * 26) * 0.75 + exp(-abs(under.x - 0.128) * 70) * smoothstep(0, -0.01, g.y) * exp(g.y * 14) * 0.55);

    // Cherry trees in front.
    float2 wind = p + float2(sin(time * 0.7 + p.x * 5), cos(time * 0.9 + p.x * 7)) * 0.0022;
    for (int b = 0; b < 4; b++) {
        bool other = b == 3;
        float x = other ? wide - wind.x : wind.x, long_ = wide * (other ? 0.20 : 0.42 - 0.10 * b);
        float run = saturate(x / long_);
        float y = (other ? 0.935 : 0.900 - 0.095 * b) + (b == 1 ? -0.10 : 0.10 - 0.10 * b) * run + 0.022 * sin(x * 17 + b * 2) + 0.010 * sin(x * 43 + b);
        float thick = 0.0125 * (1 - run) + 0.0012;
        float bark = smoothstep(thick, thick - 0.0018, abs(wind.y - y)) * step(x, long_);
        color = lerp(color, float3(0.11, 0.060, 0.10) + 0.14 * float3(1, 0.5, 0.5) * smoothstep(0, thick, wind.y - y), bark);
    }
    float leaves = -1;
    [branch] if (p.y > 0.50) leaves = crown(wind, wide);
    color = lerp(color, float3(0.85, 0.34, 0.52), smoothstep(0.02, 0.45, leaves) * 0.62);
    [branch] if (leaves > -0.45) for (int k = 0; k < 5; k++) {
        float many = 34 - 2.5 * k;
        float2 f = turned(wind, k * 0.73) * many + k * 7.7, id = floor(f), at = frac(f) - 0.5;
        float seed = hash(id + k), kind = hash(id + 31 + k);
        float2 middle = turned((id + 0.5 - k * 7.7) / many, -k * 0.73);
        if (crown(middle, wide) < 0.04 + 0.42 * kind) continue;
        at -= (float2(hash(id + 3), hash(id + 9)) - 0.5) * 0.16;
        float r = length(at), a = atan2(at.y, at.x) * 2.5 + seed * 6.28;
        float petal = 0.27 + 0.13 * sqrt(abs(cos(a)));
        float3 tint = lerp(float3(1.25, 0.36, 0.60), lerp(float3(1.75, 1.00, 1.22), float3(2.1, 1.65, 1.70), kind), smoothstep(0.02, 0.26, r));
        tint *= 0.58 + 0.115 * k + 0.22 * at.y + 0.10 * cos(a * 2);
        tint = lerp(tint, float3(1.9, 1.25, 0.5), smoothstep(0.055, 0.035, abs(r - 0.085) + 0.03 * step(0.3, cos(a * 4))) * 0.5);
        color = lerp(color, tint, smoothstep(petal, petal - 0.05, r));
    }
    // Petals in the wind, which move away from the pointer.
    for (int n = 0; n < 48; n++) {
        float seed = hash(float2(n, 5)), other = hash(float2(n, 23)), third = hash(float2(n, 41));
        float fall = frac(seed * 7 + time * (0.020 + 0.026 * other));
        float2 at = float2(frac(third * 5 + time * 0.012 + fall * 0.25) * (wide + 0.2) - 0.1 + 0.035 * sin(time * 0.8 + n * 2.1), 1.08 - fall * 1.2);
        float2 away = at - pointer;
        at += alive * away * 0.45 * exp(-dot(away, away) * 45);
        [branch] if (abs(p.x - at.x) + abs(p.y - at.y) > 0.035) continue;
        float2 o = turned(p - at, time * (0.5 + seed) + n) / (0.0042 + 0.0075 * other * other);
        o.y /= 0.45 + 0.40 * abs(sin(time * (0.9 + third) + n));
        float leaf = smoothstep(1.0, 0.80 - 0.4 * other * other, length(o) + 0.25 * step(0.75, o.x) * step(abs(o.y), 0.16));
        color = lerp(color, float3(1.9, 1.05, 1.25) * (0.75 + 0.25 * o.x), leaf * 0.92);
    }
    return color;
}

// ---------- Paradis ----------

/// How much of a palm is here.
float palm(float2 p, float2 root, float2 top, float seed) {
    float sway = sin(time * 0.55 + seed * 9) * 0.006;
    top.x += sway;
    float t = saturate((p.y - root.y) / (top.y - root.y));
    float middle = lerp(root.x, top.x, t * t * 0.6 + t * 0.4);
    float thick = lerp(0.0125, 0.0062, t) * (1 + 0.045 * sin(t * 190)) + 0.010 * smoothstep(0.10, 0.0, t);
    float shape = smoothstep(0.0012, -0.0012, abs(p.x - middle) - thick) * step(p.y, top.y);
    [branch] if (length(p - top) > 0.42) return shape;
    for (int i = 0; i < 12; i++) {
        float other = hash(float2(i, seed * 31));
        float a = lerp(-0.62, PI + 0.62, (i + 0.3 + 0.4 * other) / 12) + 0.035 * sin(time * (0.7 + 0.4 * other) + i);
        float long_ = 0.215 + 0.075 * other, drop = 0.085 + 0.085 * abs(cos(a)) + 0.05 * other;
        float2 way = float2(cos(a), sin(a) * 0.85), q = p - top;
        float s = 0;
        for (int k = 0; k < 4; k++) s = saturate(dot(q + float2(0, drop * s * s), way) / (long_ * dot(way, way)));
        float2 off = q + float2(0, drop * s * s) - way * s * long_;
        float comb = abs(frac(s * 38 + off.y * 46 * sign(way.x)) - 0.5) * 2;
        float broad = 0.052 * pow(sin(PI * pow(s * 0.97 + 0.01, 0.62)), 0.8) * (off.y > 0 ? 0.40 : 1.0);
        float leaf = smoothstep(0.0012, -0.0012, length(off) - broad * smoothstep(0.05, 0.75, comb + 0.30 * (1 - length(off) / max(broad, 0.001))));
        leaf = max(leaf, smoothstep(0.0010, -0.0010, length(off) - 0.0026 * (1.2 - s)));
        shape = max(shape, leaf * step(0.002, s) * step(s, 0.998));
    }
    return max(shape, smoothstep(0.012, 0.010, min(length(p - top - float2(0.011, -0.012)), length(p - top + float2(0.012, 0.014)))));
}

float3 evening(float2 p, float2 sun) {
    float h = p.y - 0.44;
    float3 color = lerp(float3(2.0, 0.92, 0.34), float3(1.35, 0.42, 0.40), smoothstep(0.0, 0.17, h));
    color = lerp(color, float3(0.52, 0.26, 0.58), smoothstep(0.13, 0.36, h));
    color = lerp(color, float3(0.10, 0.17, 0.46), smoothstep(0.30, 0.64, h));
    float away = length(p - sun);
    color += float3(1.6, 0.72, 0.22) * (exp(-away * 5) * 0.55 + exp(-away * 17) * 0.8);
    color = lerp(color, float3(3.6, 2.5, 1.25), smoothstep(0.0585, 0.0570, away));
    for (int i = 0; i < 2; i++) {
        float2 c = float2(p.x * (1.2 + i * 0.5) + time * (0.004 + 0.003 * i) + i * 9, h * (5.5 + 5 * i) + 2);
        float body = clouds(c, 6), above = clouds(c + float2((sun.x - p.x) * 0.10, -0.22), 5);
        float cover = smoothstep(0.50, 0.74, body) * smoothstep(0.02, 0.10, h) * smoothstep(0.62, 0.30, h);
        float3 tint = lerp(float3(0.36, 0.17, 0.40), float3(2.1, 0.80, 0.42), saturate((body - above) * 3.4 + 0.42));
        color = lerp(color, tint, cover * 0.80);
    }
    return color;
}

float3 paradise(float2 p, float wide) {
    const float far = 0.44;
    float shift = alive * (pointer.x - wide / 2);
    float2 sun = float2(wide * 0.36 - shift * 0.01, far + 0.072);
    float3 color = 0;
    [branch] if (p.y > far - 0.002) color = evening(p, sun);
    // Islands far out.
    float isle = far + 0.075 * exp(-pow((p.x - wide * 0.70) * 5.5, 2)) + 0.045 * exp(-pow((p.x - wide * 0.585) * 9, 2)) + 0.010 * (clouds(float2(p.x * 22, 1), 4) - 0.5) - 0.004;
    color = lerp(color, float3(0.46, 0.17, 0.33), smoothstep(0.0012, -0.0012, p.y - isle) * 0.88);
    // Every wave rolls in, stops and runs back again.
    float tide = 0.185 + 0.018 * sin(p.x * 2.1 + 1) + 0.012 * noise(float2(p.x * 7, time * 0.10));
    float beat = time * 0.125, part = frac(beat);
    float front = tide + 0.034 * cos(part * 2 * PI) - 0.020 * clouds(float2(p.x * 11 + floor(beat + 0.5) * 7, 4), 4);
    if (p.y < far) {
        float d = far - p.y, z = 1 / (d + 0.016);
        float2 s = float2((p.x - wide / 2) * z * 0.9, z * 1.35);
        float rough = noise(s * float2(1.1, 2.4) + float2(time * 0.22, time * 0.9)) + 0.5 * noise(s * float2(2.7, 5.1) - float2(time * 0.35, -time * 1.3)) - 0.75;
        float2 up = float2(p.x + rough * 0.03, far + d * 0.8 + abs(rough) * 0.10);
        float3 deep = lerp(float3(0.02, 0.16, 0.26), float3(0.10, 0.62, 0.60), smoothstep(0.10, 0.26, d));
        float3 above = 0;
        [branch] if (p.y > front - 0.004) above = evening(up, sun);
        float3 sea = lerp(above * float3(0.80, 0.78, 0.86), deep, saturate(0.16 + 1.9 * d + rough * 0.40));
        float path = exp(-pow((p.x - sun.x) / (0.035 + d * 0.55), 2));
        sea += float3(2.6, 1.35, 0.50) * path * pow(saturate(rough + 0.62), 3) * 1.7;
        sea += ring(float2(p.x, (p.y - spot.y) * 2.2 + spot.y)) * 0.18;
        // Two lines of foam on their way in.
        for (int k = 0; k < 2; k++) {
            float come = frac(beat * 0.5 + k * 0.5), y = lerp(0.315, 0.195, come) + 0.010 * sin(p.x * 3 + k * 4) + 0.006 * noise(float2(p.x * 12, k + floor(beat * 0.5 + k * 0.5)));
            float foam = smoothstep(0.011 * (0.4 + come), 0.0, abs(p.y - y)) * smoothstep(0.36, 0.60, clouds(float2(p.x * 26, p.y * 95 + time * 0.4), 5) + 0.22 * come) * sin(PI * come);
            sea = lerp(sea, float3(2.0, 1.45, 1.20), foam * 0.75);
        }
        color = sea;
        // The sand, dark and shining where the water has just been.
        float dry = front - p.y;
        float grain = hash(floor(p * 900)) * 0.10 + clouds(p * float2(9, 26), 4) * 0.35;
        float3 sand = float3(0.95, 0.52, 0.31) * (0.52 + grain) * lerp(1.0, 0.62, smoothstep(0.16, 0.0, p.y));
        float wet = smoothstep(0.060, 0.0, dry);
        [branch] if (wet > 0.001 && dry > -0.002) sand = lerp(sand, sand * 0.40 + evening(float2(p.x, far + dry * 1.6 + 0.02), sun) * 0.42, wet);
        float edge = smoothstep(-0.0012, 0.0012, dry);
        color = lerp(color, sand, edge);
        float lace = smoothstep(0.024, 0.0, abs(dry + 0.007)) * smoothstep(0.36, 0.58, clouds(float2(p.x * 34, p.y * 80 - time * 0.2), 6) + 0.30 * smoothstep(0.006, 0.0, abs(dry)));
        color = lerp(color, float3(2.3, 1.75, 1.50), lace * 0.85);
    }
    float trees = palm(p, float2(wide * 0.875, 0.02), float2(wide * 0.795 + shift * 0.012, 0.755), 0.31);
    trees = max(trees, palm(p, float2(wide * 0.940, 0.00), float2(wide * 0.945 + shift * 0.016, 0.600), 0.77));
    float bush = 0.05 + 0.16 * smoothstep(wide * 0.74, wide, p.x) + 0.05 * noise(float2(p.x * 30, 7)) * smoothstep(wide * 0.72, wide * 0.85, p.x) - 0.06;
    trees = max(trees, smoothstep(0.0015, -0.0015, p.y - bush) * step(wide * 0.72, p.x));
    color = lerp(color, float3(0.050, 0.022, 0.060), trees);
    // Birds.
    for (int b = 0; b < 6; b++) {
        float seed = hash(float2(b, 61));
        float2 at = p - float2(frac(seed + time * 0.0045) * (wide + 0.3) - 0.15 + b * 0.028, 0.74 + 0.018 * b * (b % 2 ? 1 : -1) + 0.008 * sin(time * 0.5 + b));
        at /= 0.011 + 0.004 * seed;
        float wing = abs(at.x) * (0.55 + 0.45 * sin(time * 3.2 + seed * 40)) - at.x * at.x * 0.45;
        color = lerp(color, float3(0.09, 0.04, 0.12), smoothstep(0.13, 0.04, abs(at.y - wing)) * step(abs(at.x), 1));
    }
    return color;
}

// ---------- Lava ----------

/// Distance to the nearest crack and a number for the stone.
float2 crust(float2 p) {
    float2 cell = floor(p), at = frac(p), nearest = 0, to = 0;
    float best = 9, id = 0;
    int i, j;
    for (j = -1; j <= 1; j++) for (i = -1; i <= 1; i++) {
        float2 n = float2(i, j), o = float2(hash(cell + n), hash(cell + n + 57));
        float2 r = n + 0.5 + 0.40 * sin(time * 0.05 + 6.28 * o) - at;
        float d = dot(r, r);
        if (d < best) { best = d; to = r; nearest = n; id = o.x; }
    }
    best = 9;
    for (j = -2; j <= 2; j++) for (i = -2; i <= 2; i++) {
        float2 n = nearest + float2(i, j), o = float2(hash(cell + n), hash(cell + n + 57));
        float2 r = n + 0.5 + 0.40 * sin(time * 0.05 + 6.28 * o) - at;
        if (dot(to - r, to - r) > 1e-4) best = min(best, dot(0.5 * (to + r), normalize(r - to)));
    }
    return float2(best, id);
}

float3 heat(float h) {
    return float3(2.6, 0.52, 0.06) * pow(saturate(h), 1.4) + float3(1.5, 1.25, 0.28) * pow(saturate(h - 0.42) * 1.6, 2) + float3(1.2, 1.3, 1.0) * pow(saturate(h - 0.82) * 3, 2);
}

float3 lava(float2 p, float wide) {
    float z = 1 / (1.24 - p.y * 0.80);
    float2 ground = float2((p.x - wide / 2 + alive * (pointer.x - wide / 2) * 0.015) * z * 2.3, z * 3.1 + time * 0.010);
    float2 bend = float2(clouds(ground * 1.4 + time * 0.012, 4), clouds(ground * 1.4 + 9 - time * 0.010, 4)) - 0.47;
    float2 q = ground + bend * 0.75;
    float2 c = crust(q), fine = crust(q * 2.9 + 5);
    float open = smoothstep(0.40, 0.72, clouds(ground * 0.75 + float2(3, time * 0.008), 3) * 1.15); // where the stone has melted
    float melt = clouds(q * 2.6 + float2(time * 0.05, -time * 0.03), 5);
    float pulse = 0.82 + 0.18 * sin(time * 0.6 + c.y * 40);
    float glow = exp(-c.x * lerp(17, 5.0, open)) * pulse;
    glow = max(glow, exp(-fine.x * 24) * 0.50 * smoothstep(0.40, 0.0, c.x) * (0.4 + open));
    glow *= 0.62 + 0.95 * melt;
    float2 to = p - pointer;
    glow += (alive * 0.45 * exp(-dot(to, to) * 60) + flow.z * 0.55) * (0.4 + melt); // it melts under the pointer
    glow += max(ring(p), 0) * 0.5;

    const float e = 0.012;
    float here = clouds(q * 6, 5);
    float2 slope = float2(clouds((q + float2(e, 0)) * 6, 5) - here, clouds((q + float2(0, e)) * 6, 5) - here) / e;
    float3 normal = normalize(float3(-slope * 0.16, 1));
    float3 stone = float3(0.050, 0.040, 0.044) * (0.30 + 1.3 * saturate(dot(normal, normalize(float3(-0.5, 0.7, 0.6))))) * (0.7 + 0.6 * c.y);
    stone += float3(0.95, 0.17, 0.03) * exp(-c.x * 4.2) * 0.26 * (0.5 + open) * saturate(0.6 + normal.x * 0.5 - normal.y * 0.5);
    float3 color = stone * smoothstep(0.0, 0.10, c.x) + heat(glow);

    float back = smoothstep(0.50, 1.05, p.y);
    float smoke = clouds(float2(p.x * 1.7 + time * 0.015, p.y * 2.4 - time * 0.05), 5);
    color = lerp(color, float3(0.52, 0.10, 0.035) * (0.25 + 1.5 * smoke * smoke), back * (0.55 + 0.45 * smoke));
    for (int n = 0; n < 44; n++) {
        float seed = hash(float2(n, 7)), other = hash(float2(n, 19)), rise = frac(seed * 9 + time * (0.035 + 0.06 * other));
        float2 at = float2(wide * frac(seed * 3.7 + other) + 0.05 * sin(time * 0.7 + n + rise * 6) + 0.06 * (smoke - 0.5), -0.05 + rise * 1.15);
        float fade = sin(PI * rise) * (0.6 + 0.4 * sin(time * 9 + n * 4));
        float2 o = p - at;
        color += float3(2.4, 0.75, 0.14) * fade * (exp(-dot(o, o) * lerp(5e5, 6e4, other * other)) + exp(-length(o) * 95) * 0.11);
    }
    return color;
}

// ---------- Snöstuga ----------

/// A spruce: in x how much of it is here and in y how much snow lies on it.
float2 spruce(float2 p, float2 foot, float high, float seed) {
    float y = (p.y - foot.y) / high;
    if (y < -0.02 || y > 1.02) return 0;
    float x = (p.x - foot.x) / high;
    float rows = 6, at = y * rows, row = floor(at), in_ = frac(at);
    float jag = (noise(float2(x * 60 + seed * 9, row * 5)) - 0.5) * 0.35;
    float broad = 0.275 * (1.04 - (row + 0.15) / rows) * (1.0 - 0.72 * saturate(in_ + jag));
    float shape = smoothstep(0.006, -0.006, abs(x) - broad) * step(0.05, y);
    shape = max(shape, step(abs(x), 0.018) * step(y, 0.08) * step(-0.02, y));
    float snow = smoothstep(0.30, 0.62, in_ + (noise(float2(x * 26 + seed * 5, y * 30)) - 0.5) * 0.7) * smoothstep(-0.9, 0.5, -x / max(broad, 0.01) + 0.2);
    return float2(shape, snow);
}

float hillside(float x, int i) {
    return i == 0 ? 0.375 + 0.11 * (clouds(float2(x * 1.3 + 3, 1), 5) - 0.45) * 1.6
         : i == 1 ? 0.285 + 0.050 * sin(x * 1.9 + 0.6) + 0.030 * (noise(float2(x * 3.1, 5)) - 0.5)
         : 0.130 + 0.055 * sin(x * 1.5 + 3.6) + 0.030 * (noise(float2(x * 2.3, 8)) - 0.5);
}

float3 cabin(float2 p, float wide) {
    float shift = alive * (pointer.x - wide / 2);
    float3 color = lerp(float3(0.16, 0.25, 0.46), float3(0.012, 0.024, 0.085), smoothstep(0.30, 0.95, p.y));
    color += stars(p) * float3(0.85, 0.92, 1.1) * smoothstep(0.42, 0.65, p.y) * 1.2;
    float2 moon = p - float2(wide * 0.20, 0.80);
    color += float3(0.42, 0.55, 0.85) * (exp(-length(moon) * 4.5) * 0.45 + exp(-length(moon) * 16) * 0.35);
    color = lerp(color, float3(1.7, 1.75, 1.85) * (0.74 + 0.36 * clouds(moon * 22 + 5, 4)), smoothstep(0.0500, 0.0485, length(moon)));
    float bend = clouds(float2(p.x * 1.2, time * 0.018), 3);
    float over = p.y - 0.56 - 0.35 * (bend - 0.45) - 0.05 * p.x;
    color += (over > 0 ? exp(-over * 7) : exp(over * 45)) * (0.35 + 0.65 * noise(float2(p.x * 30 + bend * 18, time * 0.12))) * smoothstep(0.35, 0.75, noise(float2(p.x * 1.3 - time * 0.012, 2))) * lerp(float3(0.05, 0.72, 0.50), float3(0.30, 0.25, 0.80), saturate(over * 4)) * 0.55;

    // Mountains, then two slopes with trees.
    float peak = 0.43 + 0.40 * (clouds(float2(p.x * 1.55 + 5, 3), 7) - 0.40) - shift * 0;
    float face = clouds(float2(p.x * 9 - p.y * 6, p.y * 10), 5);
    float3 rock = lerp(float3(0.10, 0.15, 0.30), float3(0.48, 0.60, 0.92), smoothstep(0.36, 0.60, face)) * 0.72;
    rock = lerp(rock, float3(0.16, 0.25, 0.46), smoothstep(0.50, 0.30, p.y) * 0.75);
    color = lerp(color, rock, smoothstep(0.0015, -0.0015, p.y - peak));

    float2 home = float2(wide * 0.615 - shift * 0.012, 0);
    home.y = hillside(home.x, 1) - 0.006;
    for (int i = 0; i < 3; i++) {
        float move = shift * (0.006 + 0.006 * i), x = p.x + move;
        float ground = hillside(x, i);
        // The trees stand behind the edge of their slope.
        for (int n = 0; n < 15; n++) {
            float seed = hash(float2(n, i * 13 + 2)), other = hash(float2(n, i * 13 + 7));
            float at = wide * (n + 0.2 + 0.7 * seed) / 15;
            float high = (0.085 + 0.075 * other) * (1 + 0.75 * i);
            [branch] if (abs(x - at) > high * 0.31) continue;
            if (i == 1 && abs(at - wide * 0.615) < 0.155) continue;
            if (i == 2 && abs(at - wide * 0.56) < wide * 0.27) continue;
            float2 tree = spruce(float2(x, p.y), float2(at, hillside(at, i) - 0.010), high, seed + n);
            float3 needles = lerp(float3(0.075, 0.125, 0.22), float3(0.012, 0.026, 0.050), i / 2.0);
            float3 white_ = lerp(float3(0.30, 0.41, 0.66), float3(0.44, 0.56, 0.86), i / 2.0);
            float warm = i == 1 ? exp(-abs(at - home.x) * 9) : 0;
            color = lerp(color, lerp(needles, white_, tree.y * 0.80) + float3(0.9, 0.38, 0.10) * warm * 0.35, tree.x);
        }
        if (i == 1) {
            // Smoke from the chimney.
            float up = p.y - home.y - 0.172;
            float puff = p.x - home.x - 0.048 - 0.020 * sin(up * 16 - time * 0.5) - up * 0.30;
            float plume = exp(-pow(puff / (0.008 + up * 0.15), 2)) * step(0, up) * exp(-up * 4.2) * (0.35 + clouds(float2(puff * 24, up * 14 - time * 0.35), 4));
            color = lerp(color, float3(0.50, 0.56, 0.72), saturate(plume * 0.75));
            // The house.
            float2 h = p - home;
            float roof = 0.152 - abs(h.x) * 0.74;
            float body = step(abs(h.x), 0.098) * step(0, h.y) * step(h.y, roof);
            float logs = 0.5 + 0.5 * sin(h.y * 480);
            float3 wall = float3(0.135, 0.062, 0.036) * (0.55 + 0.6 * logs) * (0.8 + 0.4 * noise(h * float2(50, 500)));
            color = lerp(color, float3(0.10, 0.07, 0.075), step(abs(h.x - 0.048), 0.011) * step(0.09, h.y) * step(h.y, 0.166));
            color = lerp(color, float3(0.85, 0.96, 1.25), step(abs(h.x - 0.048), 0.0135) * smoothstep(0.0055, 0.0045, abs(h.y - 0.170)));
            color = lerp(color, wall, body);
            float flicker = 0.90 + 0.10 * noise(float2(time * 3.1, 3));
            float panes = 0;
            for (int w = 0; w < 3; w++) {
                float2 o = h - (w == 0 ? float2(-0.054, 0.046) : w == 1 ? float2(0.056, 0.046) : float2(0, 0.102)), s = w == 2 ? float2(0.0125, 0.0125) : float2(0.0200, 0.0170);
                float in_ = smoothstep(0.0008, -0.0008, max(abs(o.x) - s.x, abs(o.y) - s.y));
                float cross_ = smoothstep(0.0020, 0.0011, min(abs(o.x), abs(o.y)));
                color = lerp(color, float3(0.07, 0.030, 0.020), smoothstep(0.0008, -0.0008, max(abs(o.x) - s.x, abs(o.y) - s.y) - 0.0034));
                color = lerp(color, float3(2.9, 1.45, 0.42) * flicker * (0.8 + 0.5 * noise(o * 130)) * (1 - cross_ * 0.85), in_);
                panes += exp(-length(o) * 24);
            }
            color = lerp(color, float3(0.060, 0.026, 0.018), smoothstep(0.0008, -0.0008, max(abs(h.x) - 0.0135, abs(h.y - 0.029) - 0.029)));
            color += float3(1.5, 0.62, 0.17) * panes * 0.24 * flicker;
            // Thick snow on the roof.
            float lid = h.y - roof, thick = 0.017 + 0.004 * noise(float2(h.x * 60, 2));
            float cover = smoothstep(0.0010, -0.0010, abs(lid - thick * 0.45) - thick * 0.5) * step(abs(h.x), 0.122);
            color = lerp(color, lerp(float3(0.40, 0.52, 0.82), float3(0.95, 1.10, 1.40), smoothstep(-0.004, 0.014, lid)) * (h.x < 0 ? 1.08 : 0.80), cover);
        }
        float below = ground - p.y;
        float3 snow = lerp(float3(0.36, 0.48, 0.80), float3(0.085, 0.14, 0.32), saturate(below * (4.2 - i))) * (0.80 + 0.30 * clouds(float2(x * 5, p.y * 17 + i * 3), 4));
        snow = lerp(snow, float3(0.20, 0.30, 0.54), i == 0 ? 0.45 : 0);
        snow += step(0.988, hash(floor(p * 420))) * pow(0.5 + 0.5 * sin(time * 1.3 + hash(floor(p * 420) + 5) * 40), 6) * 0.55;
        if (i > 0) {
            float2 spill = (p - home - float2(0, -0.020)) / float2(0.17, 0.062);
            snow += float3(1.30, 0.55, 0.15) * exp(-dot(spill, spill)) * (i == 1 ? 0.62 : 0.10);
        }
        color = lerp(color, snow, smoothstep(-0.0012, 0.0012, below));
    }
    // Snowflakes in four depths.
    for (int k = 0; k < 4; k++) {
        float many = 26 - 5.5 * k;
        float2 f = float2(p.x + 0.016 * sin(time * 0.5 + p.y * 5 + k) + time * 0.007 * (k + 1) + shift * 0.02 * k, p.y + time * (0.026 + 0.017 * k)) * many + k * 13.1;
        float2 id = floor(f), at = frac(f) - 0.5;
        float seed = hash(id);
        at -= (float2(hash(id + 4), hash(id + 8)) - 0.5) * 0.66;
        float big = (0.035 + 0.055 * seed) * (0.75 + 0.22 * k);
        color += step(0.40, seed) * smoothstep(big, big * 0.25, length(at)) * float3(0.80, 0.92, 1.15) * (0.34 + 0.15 * k);
    }
    return color;
}

// ---------- Krom ----------

float metal(float3 p) {
    float d = 9;
    for (int i = 0; i < 6; i++) {
        float t = time * (0.11 + 0.017 * i) + i * 2.4;
        float3 at = float3(sin(t * 1.1 + i) * 1.75, cos(t * 0.9 + i * 1.7) * 0.78, sin(t * 0.7 + i * 2.1) * 0.65);
        d = blend(d, length(p - at) - 0.46 - 0.16 * sin(i * 2.3), 0.85);
    }
    float2 aim = (pointer - float2(size.x / size.y / 2, 0.5)) * 3.1;
    if (alive > 0) d = blend(d, length(p - float3(aim, 0.1)) - 0.24, 0.80); // a drop that follows the pointer
    return d + 0.018 * sin(p.x * 4.1 + time * 0.5) * sin(p.y * 4.7 - time * 0.4) * sin(p.z * 3.9);
}

float3 studio(float3 v) {
    float3 color = lerp(float3(0.020, 0.012, 0.060), float3(0.16, 0.10, 0.36), smoothstep(-0.7, 0.8, v.y));
    color += float3(2.2, 2.1, 2.3) * smoothstep(0.075, 0.0, abs(v.y - 0.55 - 0.18 * v.x)) * smoothstep(1.0, 0.4, abs(v.x));
    color += float3(1.9, 0.34, 1.05) * pow(saturate(dot(v, normalize(float3(-0.85, 0.10, -0.45)))), 5) * 1.25;
    color += float3(0.16, 0.85, 2.0) * pow(saturate(dot(v, normalize(float3(0.90, -0.15, -0.35)))), 5) * 1.25;
    color += float3(1.9, 0.82, 0.26) * pow(saturate(dot(v, normalize(float3(0.15, -0.95, -0.2)))), 7) * 0.9;
    color += float3(1.6, 1.6, 1.9) * smoothstep(0.035, 0.0, abs(v.x + 0.32 + 0.12 * v.y)) * smoothstep(-0.5, 0.1, v.y) * 0.55;
    return color;
}

float3 chrome(float2 p, float wide) {
    float2 q = (p - float2(wide / 2, 0.5)) * 2;
    float3 back = lerp(float3(0.030, 0.016, 0.085), float3(0.12, 0.045, 0.24), smoothstep(1.3, -0.2, length(q - float2(-0.5, 0.4))));
    back += float3(0.04, 0.16, 0.34) * smoothstep(1.5, 0.0, length(q - float2(1.1, -0.6)));
    back += float3(0.34, 0.06, 0.22) * smoothstep(1.2, 0.0, length(q - float2(-1.3, -0.8))) * 0.7;
    float3 from = float3(0, 0, -4.2), way = normalize(float3(q, 2.75));
    float far = 2.2, near = 9;
    float3 at = from;
    for (int i = 0; i < 64; i++) {
        at = from + way * far;
        float d = metal(at);
        near = min(near, d);
        if (d < 0.002 || far > 7) break;
        far += d * 0.82;
    }
    if (far > 7 || near > 0.01) return back + float3(0.30, 0.16, 0.60) * exp(-near * 7) * 0.30;
    const float2 e = float2(0.004, 0);
    float3 normal = normalize(float3(metal(at + e.xyy) - metal(at - e.xyy), metal(at + e.yxy) - metal(at - e.yxy), metal(at + e.yyx) - metal(at - e.yyx)));
    float facing = saturate(-dot(normal, way)), rim = pow(1 - facing, 3);
    float3 color = studio(reflect(way, normal));
    float film = facing * 1.25 + at.y * 0.16 + at.x * 0.07 + time * 0.012;
    float3 rainbow = 0.55 + 0.45 * cos(2 * PI * (film + float3(0.0, 0.33, 0.67)));
    color *= lerp(1.0, rainbow * 1.55, 0.58);
    color += rainbow * rim * 0.85 + float3(0.07, 0.06, 0.12) * rainbow;
    float inner = saturate(metal(at + normal * 0.35) / 0.35);
    return color * (0.40 + 0.60 * inner) + max(ring(p), 0) * 0.25;
}

// ---------- Pastell ----------

float3 pastel(float2 p, float wide) {
    const float3 tints[6] = { float3(0.62, 0.98, 1.90), float3(0.86, 0.66, 1.75), float3(1.70, 0.66, 1.15), float3(2.00, 0.88, 0.72), float3(2.10, 1.35, 0.70), float3(0.66, 1.60, 1.30) };
    float2 to = p - pointer;
    float lift = alive * 0.035 * exp(-dot(to, to) * 9);
    float3 color = lerp(float3(1.5, 1.4, 2.1), float3(0.80, 1.05, 2.0), p.y) + float3(0.8, 0.5, 0.3) * exp(-length(p - float2(wide * 0.78, 0.92)) * 2.6);
    for (int i = 0; i < 7; i++) {
        float t = time * (0.030 + 0.006 * i), x = p.x * (1.05 + 0.10 * i);
        float edge = 0.93 - 0.150 * i + 0.115 * sin(x * 1.35 + i * 1.75 + t) + 0.050 * sin(x * 2.9 - i * 2.3 - t * 1.4) + lift + ring(p) * 0.006;
        float slope = 0.155 * cos(x * 1.35 + i * 1.75 + t) + 0.145 * cos(x * 2.9 - i * 2.3 - t * 1.4);
        float below = clamp((edge - p.y) / sqrt(1 + slope * slope), -0.5, 1);
        color *= 1 - 0.30 * exp(-max(-below, 0) * 16) * step(below, 0); // the shadow on the sheet behind
        float turn = frac(i / 6.0 + 0.10 * sin(p.x * 1.2 + i + t)) * 6;
        float3 tint = lerp(tints[(int)turn % 6], tints[((int)turn + 1) % 6], smoothstep(0, 1, frac(turn)));
        float3 next = lerp(tints[((int)turn + 2) % 6], tints[((int)turn + 3) % 6], smoothstep(0, 1, frac(turn)));
        float3 sheet = lerp(tint * 1.10, next * 0.86, smoothstep(0.0, 0.42, below + 0.10 * slope));
        sheet *= 0.94 + 0.16 * saturate(0.5 - slope * 1.6);
        sheet += 1.0 * exp(-max(below, 0) * 260) + 0.32 * exp(-max(below, 0) * 20); // light along the edge
        color = lerp(color, sheet, smoothstep(-0.0011, 0.0011, below) * 0.97);
    }
    return color;
}

// ---------- Kod ----------

float3 code(float2 p, float wide) {
    float3 color = float3(0.002, 0.012, 0.007) + float3(0.0, 0.040, 0.022) * exp(-pow((p.x - wide / 2) * 1.2, 2));
    float2 lean = alive * (pointer - float2(wide / 2, 0.5));
    float2 to = p - pointer;
    float near = max(alive * exp(-dot(to, to) * 26), flow.z * 0.9), wave = length(p - spot) - since * 0.6;
    float hit = alive * exp(-wave * wave * 500) * exp(-since * 1.3);
    for (int k = 0; k < 4; k++) {
        float tall = 0.0150 + 0.0085 * k;
        float2 box = float2(tall * 0.66, tall), q = p - lean * 0.012 * k + k * 3.17;
        float column = floor(q.x / box.x), row = floor(q.y / box.y);
        float light_ = 0, head = 0;
        // Two showers in every column.
        for (int s = 0; s < 2; s++) {
            float seed = hash(float2(column, k * 7 + s * 3)), other = hash(float2(column + 11, k * 5 + s));
            if (seed < 0.28) continue;
            float speed = (0.055 + 0.13 * other) * (0.65 + 0.22 * k), long_ = 0.22 + 0.55 * hash(float2(column, s + 41));
            float way = 1.15 + long_ + 0.5 * seed;
            float front = 1.06 + k * 3.17 - frac(time * speed / way + seed * 13) * way;
            float behind = (row + 0.5) * box.y - front;
            if (behind < -box.y * 0.5 || behind > long_) continue;
            light_ = max(light_, pow(1 - behind / long_, 1.6));
            head = max(head, step(behind, box.y * 0.5));
        }
        light_ = max(light_, (near * 0.55 + hit) * step(0.35, hash(float2(column, row) + k)));
        if (light_ < 0.004) continue;
        // The signs are made of strokes on a small grid, and now and then one changes into another.
        float change = floor(time * (0.25 + 2.5 * step(0.90, hash(float2(column, row + 3)))) + hash(float2(column, row)) * 20);
        float2 in_ = frac(q / box), dot_ = (in_ - float2(0.12, 0.10)) / float2(0.76, 0.80) * float2(4, 5);
        float2 cell = floor(dot_), at = frac(dot_) - 0.5;
        float sign_ = 0;
        if (cell.x >= 0 && cell.x < 4 && cell.y >= 0 && cell.y < 5) {
            float seed = hash(float2(column * 3.1 + change, row * 1.7 + k * 9));
            float side = hash(float2(cell.x + seed * 91, seed * 37)) > 0.48, flat_ = hash(float2(cell.y + seed * 53, seed * 71)) > 0.52;
            float on = max(side * step(0.30, hash(cell + seed * 19)), flat_ * step(0.22, hash(cell + seed * 43)));
            sign_ = on * smoothstep(0.62, 0.40, max(abs(at.x), abs(at.y)));
        }
        float3 tint = lerp(float3(0.02, 0.62, 0.26), float3(0.10, 1.35, 0.55), light_);
        tint = lerp(tint, float3(0.8, 1.7, 1.15), head);
        float deep = 0.22 + 0.26 * k;
        color += (sign_ * tint * light_ * (1 + head * 0.6) + float3(0.01, 0.15, 0.07) * light_ * light_ * 0.45 + head * float3(0.05, 0.35, 0.18) * exp(-dot(in_ - 0.5, in_ - 0.5) * 5) * 0.6) * deep * (1 + near + hit * 2);
    }
    return color * (0.90 + 0.10 * sin(p.y * 900));
}

// ---------- Manet ----------

float3 jellyfish(float2 p, float wide) {
    float3 color = lerp(float3(0.003, 0.010, 0.040), float3(0.020, 0.115, 0.270), smoothstep(-0.1, 1.15, p.y));
    float2 away = p - float2(wide * 0.36, 1.35);
    float angle = away.x / -away.y;
    float rays = pow(saturate(noise(float2(angle * 8 + time * 0.05, time * 0.07)) * noise(float2(angle * 19 - time * 0.04, 4 + time * 0.05)) * 2.0), 1.6);
    color += rays * float3(0.05, 0.22, 0.34) * smoothstep(0.1, 1.1, p.y);
    // Living dust in the water.
    for (int k = 0; k < 3; k++) {
        float2 q = p * (16 + 11 * k) + float2(time * 0.06 * (k + 1), -time * 0.10 + k * 7.7), cell = floor(q);
        float seed = hash(cell);
        float2 at = frac(q) - 0.5 - (float2(hash(cell + 3), hash(cell + 8)) - 0.5) * 0.7;
        color += step(0.70, seed) * exp(-dot(at, at) * 260) * (0.4 + 0.6 * sin(time * (0.6 + seed) + seed * 40)) * float3(0.20, 0.55, 0.70) * 0.55;
    }
    for (int n = 0; n < 7; n++) {
        float seed = hash(float2(n, 5)), other = hash(float2(n, 23)), near = n / 6.0;
        float s = lerp(0.060, 0.185, near * near) * (0.85 + 0.3 * other);
        float beat = time * lerp(1.5, 0.95, near) + seed * 40, squeeze = 0.5 + 0.5 * sin(beat);
        float rise = frac(time * (0.0045 + 0.004 * seed) + frac(n * 0.618 + 0.21));
        float2 c = float2(wide * (0.10 + 0.80 * frac(n * 0.39 + 0.17)) + 0.05 * sin(time * 0.11 + n * 2), rise * 1.75 - 0.22 + 0.014 * sin(beat - 1.2));
        float2 flee = c - pointer;
        c += alive * flee / (length(flee) + 0.02) * 0.07 * exp(-dot(flee, flee) * 16);
        float2 q = turned(p - c, 0.30 * sin(time * 0.13 + n * 1.9)) / s;
        float3 tint = n % 4 == 0 ? float3(1.15, 0.36, 0.78) : n % 4 == 1 ? float3(0.28, 0.82, 1.15) : n % 4 == 2 ? float3(0.66, 0.42, 1.25) : float3(1.20, 0.62, 0.34);
        float dim = lerp(0.30, 1.0, near);
        color += tint * exp(-length(q - float2(0, 0.2)) * 1.5) * 0.11 * dim;
        [branch] if (abs(q.x) > 1.7 || q.y > 1.1 || q.y < -5.2) continue;
        float w = lerp(0.96, 0.74, squeeze), h = lerp(0.72, 0.94, squeeze);
        float base = -0.07 + 0.045 * cos(q.x / w * PI * 5) - 0.10 * (1 - q.x * q.x / (w * w));
        float e = length(float2(q.x / w, (q.y - base * 0.5) / h));
        float soft = 2.2 / (size.y * s);
        float inside = smoothstep(1 + soft, 1 - soft, e) * smoothstep(base - soft, base + soft, q.y);
        float turn = q.x / (w * sqrt(max(1 - pow(saturate(q.y / h), 2), 0.02)));
        float ribs = pow(0.5 + 0.5 * cos(asin(clamp(turn, -1, 1)) * 14), 3);
        float3 bell = tint * (0.16 + 1.25 * pow(saturate(e), 7) + 0.30 * ribs * (1 - e * 0.6)) + 0.55 * pow(saturate(e), 18);
        for (int m = -1; m <= 1; m += 2) {
            float2 o = q - float2(0.23 * m * w, 0.30);
            bell += lerp(tint, 1.2, 0.35) * exp(-pow((length(o * float2(1, 1.25)) - 0.13) * 13, 2)) * 0.75;
        }
        bell += pow(saturate(dot(normalize(float2(-0.5, 0.8)), q / float2(w, h))), 9) * 0.8;
        color = lerp(color, color * 0.35 + bell * dim, inside * 0.90);
        float t = base - q.y;
        if (t > -0.06) {
            float bright = 0;
            for (int k2 = 0; k2 < 11; k2++) {
                float one = hash(float2(k2, n + 40));
                float sway = sin(t * 2.3 - time * 1.2 + k2 * 1.3 + seed * 9) * 0.065 * t + sin(t * 0.85 - time * 0.45 + seed * 5) * 0.20 * t;
                float dx = q.x - (k2 - 5) / 5.0 * w * 0.93 * (1 - 0.10 * t) - sway;
                bright += exp(-dx * dx / (0.00020 + soft * soft * 0.35)) * smoothstep(1.9 + 2.6 * one, 0, t) * 0.60 + exp(-abs(dx) * 22) * smoothstep(1.5 + 2 * one, 0, t) * 0.035;
            }
            for (int k3 = 0; k3 < 4; k3++) {
                float sway = sin(t * 1.7 - time * 1.0 + k3 * 2.1 + seed * 9) * 0.10 * t + sin(t * 0.85 - time * 0.45 + seed * 5) * 0.20 * t;
                float dx = q.x - (k3 - 1.5) * 0.16 - sway;
                float ruff = 0.050 + 0.040 * sin(t * 17 - time * 2.2 + k3 * 2) * sin(t * 5 + k3);
                bright += exp(-pow(dx / ruff, 2)) * smoothstep(2.7, 0.1, t) * (0.36 + 0.30 * sin(dx * 90 + t * 24));
            }
            color += lerp(tint, 1.0, 0.18) * bright * dim * smoothstep(-0.06, 0.02, t) * 0.85;
        }
    }
    return color + max(ring(p), 0) * float3(0.2, 0.5, 0.6) * 0.5;
}

// ---------- Planeten ----------

float3 strangeSky(float2 p, float wide, float shore) {
    float2 sun = float2(wide * 0.235, shore + 0.105);
    float up = saturate((p.y - shore) / (1 - shore));
    float3 color = lerp(float3(1.55, 0.66, 0.42), float3(0.42, 0.17, 0.46), smoothstep(0.0, 0.40, up));
    color = lerp(color, float3(0.030, 0.035, 0.145), smoothstep(0.25, 1.0, up));
    color += stars(p) * float3(0.9, 0.92, 1.1) * smoothstep(0.35, 0.75, up) * 1.4;
    float light_ = length(p - sun);
    color += float3(1.5, 0.75, 0.38) * exp(-light_ * 5.0) * 0.75;
    float veil = clouds(float2(p.x * 1.1 - time * 0.004, p.y * 7.5), 5);
    color += float3(1.0, 0.42, 0.38) * smoothstep(0.50, 0.80, veil) * 0.34 * smoothstep(0.85, 0.15, up);

    // The great planet with its rings. They pass behind it at the top and in front of it at the bottom.
    float2 c = float2(wide * 0.655, shore + 0.395), lamp = normalize(sun - c);
    const float r = 0.235;
    float2 d = p - c, o = turned(d, -0.36);
    float ring_ = length(o * float2(1, 4.3)) / r;
    float band = smoothstep(1.32, 1.36, ring_) * smoothstep(2.28, 2.22, ring_);
    float stripes = (0.35 + 0.65 * noise(float2(ring_ * 34, 2))) * (1 - 0.85 * smoothstep(0.035, 0.015, abs(ring_ - 1.86)));
    float shadow = smoothstep(0.80, 1.12, length(d - lamp * dot(d, lamp)) / r + smoothstep(-0.55, 0.15, dot(d, lamp) / r) * 1.2);
    float3 ice = lerp(float3(1.30, 0.92, 0.72), float3(0.75, 0.62, 0.95), smoothstep(1.4, 2.2, ring_)) * stripes * (0.12 + 0.88 * shadow);
    float away = length(d) / r;
    if (o.y > 0) color = lerp(color, ice, band * 0.82 * stripes);
    if (away < 1.02) {
        float3 normal = float3(d / r, sqrt(saturate(1 - away * away)));
        float lit = smoothstep(-0.12, 0.85, dot(normal, normalize(float3(lamp, 0.35))));
        float2 on = float2(asin(clamp(o.x / r / max(sqrt(1 - pow(o.y / r, 2)), 0.05), -1, 1)) + time * 0.006, o.y / r);
        float storm = clouds(float2(on.x * 1.6 + 3, on.y * 9 + clouds(on * 3.1 + 4, 3) * 1.8), 5);
        float3 gas = lerp(float3(0.62, 0.27, 0.34), float3(1.35, 0.86, 0.66), smoothstep(0.28, 0.66, storm));
        gas = lerp(gas, float3(0.50, 0.42, 0.85), smoothstep(0.55, 0.80, noise(float2(on.y * 5 + 2, 8))) * 0.6);
        float cast = 1 - 0.55 * smoothstep(0.08, 0.0, abs(o.y / r + 0.30 - 0.18 * (1 - pow(o.x / r, 2))));
        gas = gas * (0.035 + 1.05 * lit * cast) + float3(1.1, 0.55, 0.50) * pow(1 - normal.z, 3) * lit * 0.9;
        float3 dusk = lerp(gas, color, 0.10 + 0.30 * smoothstep(0.35, 0.0, p.y - shore));
        color = lerp(color, dusk, smoothstep(1 + 1.5 / (size.y * r), 1 - 1.5 / (size.y * r), away));
    }
    color += float3(1.0, 0.50, 0.50) * exp(-max(away - 1, 0) * 16) * step(1, away) * 0.14;
    if (o.y <= 0) color = lerp(color, ice, band * 0.82 * stripes);

    // A little moon.
    float2 m = (p - float2(wide * 0.40, 0.86)) / 0.030;
    if (dot(m, m) < 1) color = lerp(color, float3(1.1, 0.85, 0.85) * (0.10 + 0.9 * smoothstep(-0.1, 0.8, dot(float3(m, sqrt(1 - dot(m, m))), normalize(float3(-0.6, -0.6, 0.4))))) * (0.7 + 0.5 * noise(m * 4 + 7)), smoothstep(1.0, 0.94, length(m)));
    color = lerp(color, float3(2.1, 1.75, 1.35), smoothstep(0.0215, 0.0200, light_));

    // Towers of rock in the haze.
    for (int i = 0; i < 4; i++) {
        float x = p.x * (1.15 + 0.45 * i) + i * 21.3 + alive * (pointer.x - wide / 2) * 0.012 * i;
        float tower = clouds(float2(x * 1.5, i + 3), 5), step_ = smoothstep(0.50, 0.56, tower) * (0.75 + 0.35 * noise(float2(x * 9, i)));
        float ridge = shore + 0.012 + (0.060 * (tower - 0.25) + 0.115 * step_ * (0.45 + 0.30 * i) * noise(float2(x * 0.7, 9))) * (1.25 - 0.12 * i);
        float3 rock = lerp(float3(1.05, 0.47, 0.42), float3(0.150, 0.065, 0.170), i / 3.0);
        rock += float3(0.9, 0.35, 0.18) * exp(-abs(p.x - sun.x) * 3.5) * 0.30 * (1 - i / 4.0);
        color = lerp(color, rock, smoothstep(0.0012, -0.0012, p.y - ridge));
    }
    return color;
}

float3 planet(float2 p, float wide) {
    const float shore = 0.335;
    float3 color;
    if (p.y > shore) {
        color = strangeSky(p, wide, shore);
    } else {
        float deep = shore - p.y;
        float2 q = float2(p.x, shore + deep * 1.45);
        float wave = noise(float2(p.x * lerp(26, 7, deep / shore), p.y * lerp(340, 70, deep / shore) - time * 0.9)) - 0.5;
        q.x += wave * (0.006 + 0.16 * deep);
        q.y += wave * 0.06 * deep + ring(float2(p.x, (p.y - spot.y) * 2.4 + spot.y)) * 0.03;
        color = strangeSky(q, wide, shore) * lerp(0.82, 0.42, deep / shore) * float3(0.86, 0.88, 1.06);
        color += smoothstep(0.36, 0.5, wave) * float3(1.2, 0.7, 0.55) * 0.35 * exp(-abs(p.x - wide * 0.235) * 3);
    }
    // The beach in front, with crystals that glow.
    float sand = 0.085 + 0.060 * sin(p.x * 1.7 + 0.4) + 0.028 * (clouds(float2(p.x * 3 + 4, 2), 4) - 0.5);
    float3 ground = float3(0.052, 0.026, 0.072) + float3(0.20, 0.085, 0.11) * exp(-max(sand - p.y, 0) * 55) * (0.5 + 1.1 * clouds(turned(p, 0.6) * 60, 3));
    for (int n = 0; n < 9; n++) {
        float seed = hash(float2(n, 3)), other = hash(float2(n, 17));
        float x0 = n < 5 ? wide * (0.80 + 0.030 * n) + 0.02 * seed : wide * (0.055 + 0.030 * (n - 5)) + 0.02 * seed;
        float foot = 0.085 + 0.060 * sin(x0 * 1.7 + 0.4) - 0.015, tall = (0.07 + 0.13 * other) * (n % 3 == 1 ? 1.35 : 1);
        float2 q = turned(p - float2(x0, foot), (seed - 0.5) * 0.75);
        float up = q.y / tall, half_ = tall * 0.13 * (up < 0.72 ? 1 : (1 - up) / 0.28);
        float breath = 0.65 + 0.35 * sin(time * 0.7 + seed * 20) + flow.z * 1.5 + alive * exp(-length(p - pointer) * 9);
        float3 tint = n % 2 ? float3(0.25, 1.05, 1.15) : float3(0.75, 0.45, 1.35);
        color += tint * exp(-length(p - float2(x0, foot + tall * 0.5)) * 13) * 0.10 * breath;
        ground += tint * exp(-length((p - float2(x0, foot)) * float2(1, 2.2)) * 24) * 0.16 * breath;
        if (up > 0 && up < 1) {
            float side = q.x / max(half_, 1e-4);
            float3 face = tint * (side < -0.15 ? 0.85 : side < 0.45 ? 0.38 : 0.18) * (0.45 + 0.8 * breath * (0.35 + up)) + 0.5 * exp(-abs(side + 0.15) * 22) * tint;
            color = lerp(color, face, smoothstep(1 + 0.002 / max(half_, 1e-3), 1 - 0.002 / max(half_, 1e-3), abs(side)));
        }
    }
    return lerp(color, ground, smoothstep(0.0015, -0.0015, p.y - sand));
}

// ---------- Fyren ----------

/// How bright the lightning is right now, and in y which one it is.
float2 bolt() {
    float turn = floor(time / 5.5), age = frac(time / 5.5) * 5.5 - 3 * hash(float2(turn, 2));
    float now = step(0, age) * exp(-age * 5) * (0.6 + 0.4 * sin(age * 55)) * step(0.35, hash(float2(turn, 5)));
    float own = alive * exp(-since * 4) * (0.6 + 0.4 * sin(since * 55));
    return float2(max(now, own), turn);
}

float3 lighthouse(float2 p, float wide) {
    float2 flash = bolt();
    float drift = time * 0.020;
    float thick = clouds(float2(p.x * 1.3 - drift, p.y * 2.5 + clouds(float2(p.x * 2 + drift, p.y * 3), 4) * 1.1), 6);
    float3 color = lerp(float3(0.060, 0.085, 0.125), float3(0.205, 0.260, 0.315), smoothstep(0.30, 0.70, thick));
    color = lerp(float3(0.30, 0.36, 0.40), color, smoothstep(0.32, 0.72, p.y)) * (0.75 + 0.35 * thick);
    float where_ = wide * (0.12 + 0.45 * hash(float2(flash.y, 9)));
    color += flash.x * float3(0.75, 0.85, 1.25) * (0.22 + 1.3 * exp(-length((p - float2(where_, 0.85)) * float2(1, 1.3)) * 2.6)) * (0.35 + thick);
    float crooked = p.x - where_ - 0.09 * (noise(float2(p.y * 7, flash.y)) - 0.5) - 0.035 * (noise(float2(p.y * 31, flash.y)) - 0.5);
    color += flash.x * step(0.40, p.y) * float3(1.2, 1.3, 1.7) * (exp(-abs(crooked) * 900) * 2.2 + exp(-abs(crooked) * 60) * 0.35);

    // The beam goes around: wide when it points at us, long when it points to the side.
    float2 lamp = float2(wide * 0.765, 0.795), q = p - lamp;
    float turn = time * 0.55, side = cos(turn), toward = sin(turn);
    float mist = 0.55 + 0.75 * clouds(float2(p.x * 2.5 - time * 0.05, p.y * 4), 4);
    for (int b = -1; b <= 1; b += 2) {
        float along = q.x * b * sign(side), long_ = max(abs(side), 0.04);
        float spread = 0.010 + along * (0.050 + 0.10 * (1 - long_)) / long_;
        float light_ = step(0, along) * exp(-pow((q.y + along * 0.05 * b) / spread, 2)) * exp(-along / long_ * 0.85) * long_;
        color += light_ * float3(1.35, 1.10, 0.66) * mist * 0.85;
        color += exp(-length(q) * 9) * pow(saturate(toward * b), 14) * float3(1.5, 1.15, 0.6) * 0.75;
    }

    // Waves far away.
    float3 glow = color;
    for (int i = 0; i < 4; i++) {
        float f = 5.5 - i * 1.0, x = p.x * f + i * 5.1 - time * (0.22 + 0.10 * i) + alive * (pointer.x - wide / 2) * 0.03 * i;
        float crest = 1 - abs(2 * frac(x * 0.5 + 0.11 * sin(x * 1.7)) - 1);
        float high = 0.365 - 0.052 * i + (0.014 + 0.013 * i) * (crest * crest * 1.5 + 0.7 * noise(float2(x * 1.3, i + time * 0.2)));
        float under = high - p.y;
        float3 sea_ = lerp(float3(0.150, 0.205, 0.240), float3(0.018, 0.052, 0.075), saturate(i / 3.0 + under * 1.5));
        sea_ += float3(0.02, 0.10, 0.11) * exp(-under * 34) * crest;
        float foam = smoothstep(0.50, 0.80, noise(float2(x * 9, p.y * 60 + time * 0.5)) * 0.55 + crest * 0.50 - under * 13);
        sea_ = lerp(sea_, float3(0.62, 0.72, 0.78), foam * 0.80) * (1 + flash.x * 1.6);
        sea_ += float3(0.5, 0.38, 0.2) * exp(-abs(p.x - lamp.x) * 3) * noise(float2(p.x * 30, p.y * 160 - time)) * 0.10 * (1 + 2 * saturate(toward));
        color = lerp(color, sea_, smoothstep(-0.0015, 0.0015, under));
    }

    // The rock and the tower.
    float rock = 0.40 + 0.085 * (clouds(float2(p.x * 5, 3), 5) - 0.5) - 1.7 * pow(max(abs(p.x - wide * 0.775) - 0.085, 0), 1.25) - 0.05 * smoothstep(0.02, 0.2, p.x - wide * 0.82);
    float face = clouds(float2(p.x * 12 + p.y * 5, p.y * 17), 5);
    float3 stone = float3(0.042, 0.050, 0.062) * (0.4 + 2.3 * smoothstep(0.35, 0.65, face)) * (1 + flash.x * 2.5);
    color = lerp(color, stone, smoothstep(0.0015, -0.0015, p.y - rock));
    float up = (p.y - 0.385) / 0.375, half_ = lerp(0.034, 0.023, up);
    if (up > 0 && up < 1) {
        float s = q.x / half_, shade = 0.30 + 0.70 * sqrt(saturate(1 - pow(s + 0.35, 2) * 0.55));
        float3 wall = (frac(up * 2.5 + 0.02) < 0.5 ? float3(0.74, 0.77, 0.78) : float3(0.62, 0.075, 0.065)) * shade * (0.52 + flash.x * 1.5);
        wall = lerp(wall, float3(1.7, 1.15, 0.45), step(abs(q.x), 0.0042) * step(abs(frac(up * 3.2) - 0.5), 0.055));
        color = lerp(color, wall, smoothstep(0.0012, -0.0012, abs(q.x) - half_));
    }
    float gallery = max(abs(q.x) - 0.033, abs(p.y - 0.763) - 0.0052), room = max(abs(q.x) - 0.0175, abs(q.y) - 0.026);
    color = lerp(color, float3(0.035, 0.038, 0.045), smoothstep(0.0012, -0.0012, gallery));
    color = lerp(color, float3(2.3, 1.75, 0.85) * (0.8 + 0.5 * saturate(abs(toward))), smoothstep(0.0012, -0.0012, room));
    color = lerp(color, float3(0.04, 0.04, 0.05), smoothstep(0.0012, -0.0012, room) * step(0.0065, abs(frac(q.x / 0.0117 + 0.5) - 0.5) * 0.0117 + 0.0015));
    float roof = max(abs(q.x) - 0.024 * (1 - (q.y - 0.026) / 0.034), abs(q.y - 0.043) - 0.017);
    color = lerp(color, float3(0.42, 0.055, 0.050) * (0.7 + flash.x), smoothstep(0.0012, -0.0012, roof));
    color += exp(-length(q) * 24) * float3(1.3, 0.85, 0.35) * 0.45;

    // Breakers against the rock, and waves close by.
    float burst = pow(0.5 + 0.5 * sin(time * 0.75), 3);
    for (int w = 0; w < 2; w++) {
        float2 at = p - float2(wide * (w ? 0.915 : 0.655), 0.235);
        float spray = smoothstep(0.42, 0.80, clouds(float2(at.x * 15, at.y * 13 - time * 1.1 + w * 5), 5) + 0.42 - length(at * float2(1.0, 0.62 - 0.30 * burst)) * (6.5 - 2 * burst));
        color = lerp(color, float3(0.66, 0.76, 0.82) * (0.85 + flash.x), spray * (0.40 + 0.50 * burst));
    }
    for (int j = 0; j < 3; j++) {
        float x = p.x * (2.0 - 0.45 * j) + j * 3.7 - time * (0.34 + 0.08 * j) + alive * (pointer.x - wide / 2) * 0.05 * (j + 1);
        float crest = 1 - abs(2 * frac(x * 0.5 + 0.10 * sin(x * 1.9)) - 1);
        float high = 0.185 - 0.070 * j + (0.046 + 0.012 * j) * (crest * crest * 1.6 + 0.6 * noise(float2(x * 1.6, j + time * 0.22)));
        float under = high - p.y;
        float3 sea_ = lerp(float3(0.055, 0.155, 0.180), float3(0.008, 0.026, 0.042), saturate(under * 9));
        sea_ += float3(0.04, 0.24, 0.23) * exp(-under * 26) * crest * crest;
        float lines = noise(float2(x * 4.5 + noise(p * 14) * 1.5, p.y * 42 + x * 4));
        float foam = smoothstep(0.52, 0.84, lines * 0.60 + crest * 0.52 - under * 8) + 0.35 * smoothstep(0.66, 0.80, lines) * exp(-under * 9);
        sea_ = lerp(sea_, float3(0.70, 0.80, 0.85), saturate(foam) * 0.85) * (1 + flash.x * 1.3);
        color = lerp(color, sea_, smoothstep(-0.0015, 0.0015, under));
    }
    // Rain on a hard wind.
    for (int r = 0; r < 3; r++) {
        float2 g = turned(p, 0.30) * float2(58 + 34 * r, 3.2 + 1.2 * r) + float2(0, time * (7.5 + 2 * r)), cell = floor(g);
        float2 in_ = frac(g) - 0.5;
        color += step(0.62, hash(cell + r * 9)) * smoothstep(0.10, 0.0, abs(in_.x)) * smoothstep(0.5, 0.0, abs(in_.y)) * float3(0.55, 0.65, 0.75) * (0.10 + 0.25 * flash.x);
    }
    return color;
}

/// Round heads beside and on top of each other, like cauliflower.
float puffs(float2 p, int detail) {
    float sum = 0, weight = 0.56;
    for (int i = 0; i < detail; i++) {
        float2 cell = floor(p), at = frac(p);
        float near = 1;
        for (int y = -1; y <= 1; y++) for (int x = -1; x <= 1; x++) {
            float2 o = float2(x, y), d = o + 0.1 + 0.8 * float2(hash(cell + o), hash(cell + o + 57)) - at;
            near = min(near, dot(d, d));
        }
        sum += weight * (1 - near);
        p = turned(p, 0.7) * 2.1 + 13.7;
        weight *= 0.46;
    }
    return sum;
}

/// How deep inside a bank of clouds a point is. `bank` is its flat underside, its height, its place and how wide its heaps are.
float bank(float2 p, float4 b) {
    float x = p.x / b.w + b.z, above = (p.y - b.x) / b.y;
    float heap = smoothstep(0.40, 0.78, noise(float2(x, b.z))) * (0.55 + 0.50 * noise(float2(x * 2.7, 8)));
    return min(heap - above, above * 3.2 + 0.12) - 0.12 - 0.5 * smoothstep(0.12, 0.0, heap);
}

/// How far inside the crown of the oak a point is, and how much its side of the branch turns to the sun.
float2 oak(float2 q) {
    const float3 balls[11] = { float3(-0.135, 0.150, 0.050), float3(-0.098, 0.198, 0.060), float3(-0.045, 0.244, 0.064), float3(0.022, 0.262, 0.064), float3(0.083, 0.226, 0.062), float3(0.128, 0.176, 0.055), float3(0.152, 0.134, 0.036), float3(-0.062, 0.160, 0.058), float3(0.005, 0.190, 0.072), float3(0.068, 0.158, 0.056), float3(-0.165, 0.118, 0.028) };
    float2 best = float2(-9, 0);
    for (int i = 0; i < 11; i++) {
        float2 d = (q - balls[i].xy) / balls[i].z;
        float inside = 1 - length(d * float2(0.94, 1.10));
        if (inside > best.x) best = float2(inside, dot(d, float2(-0.50, 0.80)));
    }
    return best;
}

float3 meadow(float2 p, float wide) {
    float shift = alive * (pointer.x - wide / 2);
    const float3 air = float3(0.74, 0.98, 1.18);
    const float2 sun = float2(wide * 0.13, 0.97);
    float3 color = lerp(air, float3(0.075, 0.30, 0.86), pow(saturate((p.y - 0.36) / 0.66), 0.70));
    color += float3(1.2, 1.02, 0.70) * (exp(-length(p - sun) * 2.6) * 0.42 + exp(-length(p - sun) * 13) * 1.1);

    // Banks of clouds, the farthest first. The sun shines on their upper left sides and their undersides are flat and blue.
    [branch] if (p.y > 0.36) for (int c = 0; c < 3; c++) {
        float4 b = c == 0 ? float4(0.440, 0.075, 3.1, 0.15) : c == 1 ? float4(0.500, 0.205, 7.45, 0.30) : float4(0.660, 0.36, 12.35, 0.58);
        float2 at = float2(p.x + shift * 0.004 * (c + 1) - time * 0.0011 * (c + 1), p.y);
        float deep = bank(at, b), big = 26.0 / (1 + 1.1 * c), rough = 0.85 - 0.12 * c;
        if (deep < -0.60) continue;
        float2 q = at * big + c * 9;
        float here = deep + rough * (puffs(q, 4) - 0.62);
        if (here < -0.02) continue;
        float2 to = float2(-0.55, 0.84) / big * 0.30;
        float there = bank(at + to, b) + rough * (puffs((at + to) * big + c * 9, 3) - 0.60);
        float beyond = bank(at + to * 4, b) + rough * (puffs((at + to * 4) * big + c * 9, 2) - 0.55);
        float tall = saturate((p.y - b.x) / b.y * 1.6);
        float lit = saturate(0.56 + (here - there) * 1.9 - max(beyond, 0) * 0.30) * lerp(0.50, 1, smoothstep(0.0, 0.40, tall + 0.25 * (puffs(q * 0.6 + 4, 1) - 0.3)));
        float3 cloud = lerp(float3(0.56, 0.70, 0.96), float3(1.10, 1.22, 1.42), smoothstep(0.05, 0.50, lit));
        cloud = lerp(cloud, float3(2.05, 1.94, 1.76), smoothstep(0.42, 0.88, lit));
        cloud = lerp(cloud, air * 1.05, c == 0 ? 0.50 : c == 1 ? 0.20 : 0.04);
        color = lerp(color, cloud, smoothstep(0.0, 0.10 + 0.05 * c, here) * 0.98);
    }

    // Blue mountains, then hills with forest, then fields.
    float x = p.x + shift * 0.004;
    float peak = 0.392 + 0.115 * (clouds(float2(x * 2.6 + 4, 3), 6) - 0.36);
    color = lerp(color, lerp(float3(0.36, 0.58, 0.86), air, 0.30 + 0.45 * smoothstep(0.06, 0.0, p.y - 0.36)) * (0.92 + 0.16 * clouds(float2(x * 16 + p.y * 22, p.y * 30), 4)), smoothstep(0.0012, -0.0012, p.y - peak));
    for (int h = 0; h < 2; h++) {
        x = p.x + shift * (0.008 + 0.006 * h);
        float top = (h ? 0.338 : 0.372) + (h ? 0.030 : 0.038) * sin(x * (h ? 2.3 : 1.7) + (h ? 4.2 : 0.6)) + 0.018 * (noise(float2(x * 5, h + 3)) - 0.5);
        if (p.y > top + 0.02) continue;
        float many = h ? 88 : 150;
        float trees = puffs(float2(x, p.y * 1.5) * many, 2);
        float wood = top + 0.013 * (trees - 0.5) * (h ? 1.3 : 0.8);
        // Open fields between the woods.
        float field = smoothstep(0.50, 0.56, clouds(float2(x * 3.2 + h * 5, (top - p.y) * 15 + h * 2), 3));
        float3 forest = lerp(float3(0.030, 0.120, 0.085), float3(0.20, 0.40, 0.12), saturate(trees * 1.5 - 0.55 + 0.9 * (clouds(float2(x, p.y * 2) * 34, 3) - 0.44)));
        float3 grass = lerp(float3(0.30, 0.50, 0.12), float3(0.62, 0.74, 0.20), noise(float2(x * 8, p.y * 60)));
        float3 land = lerp(forest, grass, field * smoothstep(0.002, 0.010, top - p.y));
        land *= lerp(0.62, 1.10, smoothstep(0.38, 0.58, clouds(float2(x * 1.6 - time * 0.010, p.y * 5 + h), 3))); // shadows of the clouds
        color = lerp(color, lerp(land, air, h ? 0.24 : 0.48), smoothstep(0.0012, -0.0012, p.y - wood));
    }

    // The meadow itself, seen as ground that comes towards us.
    x = p.x + shift * 0.022;
    float2 foot = float2(wide * 0.715 - shift * 0.022, 0.318);
    float crest = 0.236 + 0.086 * exp(-pow((x - wide * 0.715) / 0.46, 2)) + 0.012 * sin(x * 4.1 + 1);
    float below = crest - p.y;
    [branch] if (below > -0.012) {
        float away = 0.30 / (below + 0.065);
        float2 ground = float2((x - wide * 0.5) * (0.6 + away), away * 2.2);
        float straw = noise(float2(x * 420, p.y * 70 + x * 40)) * 0.6 + noise(float2(x * 190, p.y * 46)) * 0.4;
        float3 grass = lerp(float3(0.085, 0.240, 0.030), float3(0.40, 0.60, 0.085), saturate(0.15 + 0.50 * straw + 0.75 * (clouds(ground * 2.1, 4) - 0.25)));
        grass = lerp(grass, float3(0.78, 0.78, 0.22), 0.55 * exp(-max(below, 0) * 30)); // light through the grass on the crest
        grass *= lerp(0.58, 1.12, smoothstep(0.36, 0.58, clouds(float2(x * 1.3 - time * 0.012, p.y * 3 + 7), 3)));
        float wave = noise(float2(x * 5 - time * 0.55, p.y * 16)) * noise(float2(x * 1.7 - time * 0.25, p.y * 5 + 3));
        grass += float3(0.30, 0.34, 0.08) * wave;
        // The shade of the oak, with spots of sun in it.
        float2 cool = (p - foot - float2(0.075, -0.012)) / float2(0.215, 0.024);
        grass *= 1 - 0.66 * smoothstep(1.1, 0.55, length(cool) + 0.35 * (noise(p * float2(70, 190)) - 0.5));
        // Flowers grow in patches.
        for (int k = 0; k < 2; k++) {
            // Rows that get closer and smaller towards the crest.
            float rows = 15 + 5 * k, near = log(max(below, 0) + 0.055) * rows + k * 0.4, far = exp((floor(near) + 0.5 - k * 0.4) / rows);
            float2 g = float2(x / far * rows + hash(float2(floor(near), k)) * 9, near), cell = floor(g), o = frac(g) - 0.5 - (float2(hash(cell + 4), hash(cell + 9)) - 0.5) * 0.6;
            float seed = hash(cell + 7), patch = clouds(float2(x * 3.1, near * 0.16) + k * 4, 3);
            o.y *= 1.35;
            float3 petal = k ? lerp(float3(1.5, 1.45, 1.35), float3(1.55, 1.10, 0.16), step(0.5, hash(cell + 21))) : float3(1.35, 0.12, 0.07);
            grass = lerp(grass, petal, step(0.93 - 0.60 * smoothstep(0.42, 0.66, patch), seed) * smoothstep(0.20, 0.11, length(o)) * smoothstep(0.0, 0.02, below) * 0.9);
        }
        color = lerp(color, grass, smoothstep(-0.0012, 0.0012, below + 0.0075 * noise(float2(x * 300, 3)) * noise(float2(x * 37, 5))));
    }

    // The old oak on the hill: trunk and boughs, the dark inside of its crown, and its leaves layer by layer.
    float2 q = (p - foot) / 1.12;
    q.x -= 0.004 * sin(time * 0.7) * saturate(q.y * 5);
    [branch] if (abs(q.x) < 0.22 && q.y > -0.02 && q.y < 0.35) {
        float bark = abs(q.x - 0.006 * sin(q.y * 34)) - 0.0105 - 0.016 * exp(-max(q.y, 0) * 60) + 0.028 * saturate(q.y - 0.05);
        bark = max(bark, q.y - 0.21);
        for (int l = 0; l < 5; l++) {
            float side = l % 2 ? 1 : -1, from = 0.058 + 0.017 * l, run = saturate((q.x * side) / (0.105 - 0.012 * l));
            float bough = abs(q.y - from - (0.080 + 0.012 * l) * pow(run, 0.8)) - 0.0065 * (1 - 0.8 * run);
            if (q.x * side > 0 && run < 1) bark = min(bark, bough);
        }
        float3 wood = lerp(float3(0.045, 0.028, 0.022), float3(0.34, 0.215, 0.130), saturate(0.45 - q.x * 34) * (0.55 + 0.75 * noise(float2(q.x * 420, q.y * 42))));
        color = lerp(color, wood * lerp(0.42, 1, smoothstep(0.10, 0.03, q.y)), smoothstep(0.0010, -0.0010, bark) * smoothstep(-0.008, 0.0, q.y + 0.004 * noise(float2(p.x * 300, 1))));
        float2 whole = oak(q);
        color = lerp(color, float3(0.018, 0.060, 0.022), smoothstep(0.10, 0.34, whole.x + 0.30 * (clouds(q * 95, 3) - 0.44)) * 0.96);
        [branch] if (whole.x > -0.45) for (int k = 0; k < 9; k++) {
            float many = 158 - 6 * k;
            float2 sway = q + 0.0011 * float2(sin(time * 1.3 + q.y * 60 + k), cos(time * 1.1 + q.x * 70 + k));
            float2 f = turned(sway, k * 0.83 + 0.2) * many + k * 5.3, id = floor(f), o = frac(f) - 0.5;
            float2 middle = turned((id + 0.5 - k * 5.3) / many, -k * 0.83 - 0.2), in_ = oak(middle);
            float seed = hash(id + k * 3), kind = hash(id + 41 + k);
            // Fewer leaves in some places, where the dark shows.
            if (in_.x < 0.02 + 0.26 * kind || noise(middle * 46 + k) < 0.10 + 0.045 * k) continue;
            o = turned(o - (float2(seed, kind) - 0.5) * 0.22, seed * 6.28) / float2(0.46, 0.27);
            float light = saturate(0.34 + 0.46 * in_.y + 0.055 * (k - 3) + 0.34 * (kind - 0.5) + 0.8 * (middle.y - 0.18));
            float3 leaf = lerp(float3(0.022, 0.085, 0.022), float3(0.165, 0.36, 0.045), smoothstep(0.0, 0.50, light));
            leaf = lerp(leaf, float3(0.74, 0.90, 0.20), smoothstep(0.46, 1.0, light)) * (0.85 + 0.25 * o.y);
            color = lerp(color, leaf, smoothstep(1.0, 0.72, length(o)));
        }
    }

    // Tall grass close by, which bends in the wind and away from the pointer.
    for (int l = 0; l < 4; l++) {
        float many = 62 - l * 12, across = p.x * many + l * 31.7 + shift * l;
        for (int n = -2; n <= 2; n++) {
            float cell = floor(across) + n, seed = hash(float2(cell, l + 4)), at = (cell - l * 31.7) / many;
            float tall = (0.050 + 0.105 * seed) * (0.85 + 0.28 * l) * (0.45 + 0.95 * noise(float2(cell * 0.11, l + 2))), up = p.y / tall;
            if (up >= 1) continue;
            float gust = noise(float2(at * 2.3 - time * 0.45, l)) * 1.7;
            float push = alive * exp(-pow(at - pointer.x, 2) * 60) * smoothstep(0.40, 0.05, pointer.y) * 1.7 * sign(at - pointer.x);
            float lean = (seed - 0.5) * 1.6 + gust + push + 0.22 * sin(time * 1.6 + cell);
            float blade = abs(across - cell - 0.5 - lean * up * up) - 0.21 * (1 - up);
            float3 green = lerp(float3(0.018, 0.085, 0.018), lerp(float3(0.30, 0.56, 0.07), float3(0.62, 0.70, 0.17), hash(float2(cell, 77))), up * (0.40 + 0.60 * seed)) * (0.70 + 0.14 * l);
            color = lerp(color, green, smoothstep(0.07, -0.07, blade));
        }
    }
    // Poppies and daisies among it.
    for (int f = 0; f < 34; f++) {
        float seed = hash(float2(f, 3)), other = hash(float2(f, 17)), size_ = 0.0085 + 0.0095 * other * other;
        float2 root = float2((f + 0.8 * seed) / 34 * (wide + 0.1) - 0.05, 0);
        float tall = 0.045 + 0.105 * hash(float2(f, 29)), up = saturate(p.y / tall);
        float push = alive * exp(-pow(root.x - pointer.x, 2) * 60) * smoothstep(0.40, 0.05, pointer.y) * 0.05 * sign(root.x - pointer.x);
        float bend = (seed - 0.5) * 0.035 + 0.020 * noise(float2(root.x * 2.3 - time * 0.45, 2)) + 0.003 * sin(time * 1.5 + f) + push;
        [branch] if (abs(p.x - root.x - bend * up * up) > 0.03 || p.y > tall + 0.03) continue;
        color = lerp(color, float3(0.10, 0.25, 0.04), smoothstep(0.0016, 0.0006, abs(p.x - root.x - bend * up * up)) * step(p.y, tall));
        float2 o = (p - float2(root.x + bend, tall)) / size_;
        if (f % 5 < 2) {
            // A poppy from the side: a bowl of thin red petals.
            o.y += 0.15;
            float bowl = length(o * float2(0.92, o.y > 0 ? 1.35 : 1.05)) + 0.10 * sin(o.x * 5 + f);
            float3 red = lerp(float3(0.62, 0.018, 0.018), float3(1.75, 0.20, 0.07), saturate(0.50 + 0.55 * o.y - 0.25 * o.x)) * (0.82 + 0.30 * noise(float2(atan2(o.y + 1.1, o.x) * 12, f)));
            color = lerp(color, red, smoothstep(1.06, 0.94, bowl));
            color = lerp(color, float3(0.10, 0.010, 0.020), 0.8 * smoothstep(0.42, 0.10, length(o * float2(0.75, 2.2) - float2(0, 1.05))));
        } else {
            o.y *= 1.45;
            float r = length(o), leaf = 0.80 + 0.16 * cos(atan2(o.y, o.x) * 13 + f);
            color = lerp(color, float3(1.75, 1.70, 1.62) * (0.72 + 0.28 * saturate(r + 0.3 * o.y)), smoothstep(leaf, leaf - 0.12, r * 1.05));
            color = lerp(color, float3(1.55, 0.95, 0.08) * (0.8 + 0.3 * o.y), smoothstep(0.31, 0.25, r));
        }
    }

    // Seeds that fly in the sun, and two butterflies.
    for (int s = 0; s < 18; s++) {
        float seed = hash(float2(s, 8)), other = hash(float2(s, 21)), go = frac(time * (0.010 + 0.012 * seed) + other);
        float2 at = float2(go * (wide + 0.2) - 0.1, 0.10 + 0.42 * seed + 0.05 * sin(time * 0.5 + s * 2) + 0.06 * go);
        float2 away = at - pointer;
        at += alive * away * 0.5 * exp(-dot(away, away) * 40);
        float2 d = p - at;
        color += exp(-dot(d, d) * lerp(240000, 70000, other)) * float3(1.3, 1.25, 1.0) * 0.75;
    }
    for (int b = 0; b < 2; b++) {
        float t = time * (0.10 + 0.03 * b) + b * 9;
        float2 at = float2(wide * (0.5 + 0.34 * sin(t) + 0.08 * sin(t * 2.7)), 0.21 + 0.06 * sin(t * 2.1 + 1) + 0.012 * sin(time * 5 + b));
        at = lerp(at, pointer + float2(0.03 * sin(time * 2 + b * 3), 0.03 + 0.02 * cos(time * 1.7)), alive * exp(-dot(at - pointer, at - pointer) * 9) * 0.8);
        float flap = 0.25 + 0.75 * abs(sin(time * 8 + b * 2));
        float2 d = turned(p - at, 0.3 * sin(t * 3)) / 0.013;
        d.x = abs(d.x) / flap;
        float wing = min(length((d - float2(0.52, 0.30)) / float2(0.56, 0.46)), length((d - float2(0.40, -0.36)) / float2(0.40, 0.36)));
        float3 paint = b ? float3(1.55, 1.20, 0.22) : float3(0.30, 0.60, 1.45);
        color = lerp(color, paint * (1.15 - 0.85 * smoothstep(0.66, 0.95, wing)), smoothstep(1.04, 0.96, wing));
        color = lerp(color, 0.04, smoothstep(0.10, 0.05, d.x * flap) * step(abs(d.y), 0.55));
    }
    return color;
}

// ---------- Bläck ----------

float3 ink(float2 p, float wide) {
    float t = time * 0.014;
    float2 to = p - spot;
    p += to / (length(to) + 0.01) * ring(p) * 0.020;
    float2 q = p * 1.15 + float2(3, 1);
    float2 a = float2(clouds(q * 1.3 + float2(t, -t * 1.4), 4), clouds(q * 1.3 + float2(5.2, 1.3) - t, 4));
    float2 b = float2(clouds(q * 1.7 + 2.6 * a + float2(1.7, 9.2 - t * 1.6), 5), clouds(q * 1.7 + 2.6 * a + float2(8.3, 2.8) + t * 0.8, 5));
    float2 w = q + 1.9 * (b - 0.47);
    float fine = clouds(w * 4.5 + 3 * b, 5);
    float drawn = flow.z * 0.75 + flow.w * 0.5 + alive * exp(-dot(p - pointer, p - pointer) * 260) * 0.20;
    float one = smoothstep(0.46, 0.80, clouds(w * 1.5 + float2(0, -t), 5) + 0.30 * (fine - 0.45) + drawn * 0.9);
    float two = smoothstep(0.48, 0.80, clouds(w * 1.6 + float2(7.7, 3.1 + t), 5) + 0.32 * (fine - 0.45) + drawn * 0.35);
    float three = smoothstep(0.50, 0.82, clouds(w * 1.4 + float2(13.1, 8.4 - t), 5) + 0.28 * (fine - 0.45));
    float3 color = float3(2.00, 1.90, 1.74) * (0.94 + 0.12 * clouds(p * 2 + 4, 3));
    // Ink takes light away, each colour its own.
    color *= exp(-one * float3(4.2, 2.35, 0.75) * 1.25);
    color *= exp(-two * float3(0.55, 3.1, 1.15) * 1.15);
    color *= exp(-three * float3(3.0, 0.65, 0.95) * 1.05);
    float edge = exp(-pow((one - 0.45) * 9, 2)) + 0.7 * exp(-pow((two - 0.5) * 9, 2));
    color += float3(1.35, 0.80, 0.22) * edge * smoothstep(0.50, 0.68, fine) * 0.62 * (0.6 + 0.4 * sin(time * 0.9 + fine * 60)); // gold in the edges
    float2 slope = float2(clouds((w + float2(0.02, 0)) * 4.5 + 3 * b, 5), clouds((w + float2(0, 0.02)) * 4.5 + 3 * b, 5)) - fine;
    color *= 1 + clamp(dot(slope, float2(-0.6, 0.8)) * 3.2, -0.22, 0.28);
    return color;
}

// ---------- Dimskog ----------

float3 forest(float2 p, float wide) {
    float shift = alive * (pointer.x - wide / 2);
    float2 sun = float2(wide * 0.33, 0.83);
    float away = length((p - sun) * float2(1, 1.1));
    float3 color = lerp(float3(1.02, 0.92, 0.66), float3(0.16, 0.42, 0.54), smoothstep(0.35, 1.0, p.y));
    color += float3(1.15, 0.86, 0.46) * (exp(-away * 2.6) * 0.75 + exp(-away * 11) * 0.8);
    for (int i = 0; i < 7; i++) {
        float far = saturate(1 - i / 6.0), x = p.x + shift * 0.008 * i;
        float ground = 0.520 - 0.083 * i + 0.16 * (clouds(float2(x * (1.0 + 0.18 * i) + i * 7.1, i), 4) - 0.45) * (0.6 + 0.4 * far);
        float3 tone_ = lerp(float3(0.006, 0.034, 0.034), float3(0.46, 0.74, 0.70), pow(far, 1.15));
        tone_ += float3(0.62, 0.40, 0.16) * exp(-away * 3.0) * far * 0.75;
        float shape = smoothstep(0.002, -0.002, p.y - ground);
        for (int n = 0; n < 17; n++) {
            float seed = hash(float2(n, i * 11 + 4)), other = hash(float2(n, i * 11 + 9));
            float at = wide * (n - 0.3 + 1.1 * seed) / 16, high = (0.105 + 0.095 * other) * (1 + 0.36 * i);
            [branch] if (abs(x - at) > high * 0.31 || shape > 0.99) continue;
            float foot = 0.520 - 0.083 * i + 0.16 * (clouds(float2(at * (1.0 + 0.18 * i) + i * 7.1, i), 4) - 0.45) * (0.6 + 0.4 * far);
            shape = max(shape, spruce(float2(x - 0.004 * sin(time * 0.6 + n) * saturate((p.y - foot) / high), p.y), float2(at, foot - 0.10 * high), high, seed + n).x);
        }
        color = lerp(color, tone_, shape);
        // Mist that lies between the rows and moves.
        float bank = clouds(float2(x * 1.5 - time * (0.010 + 0.004 * i) + i * 4, p.y * 3.4 + i + time * 0.006), 4);
        float lies = exp(-pow((p.y - ground + 0.035) / (0.085 + 0.02 * far), 2)) * smoothstep(0.28, 0.66, bank);
        lies = saturate(lies * (1 - flow.z * 1.2) * (1 - alive * 0.6 * exp(-dot(p - pointer, p - pointer) * 70))); // it parts where the pointer is
        color = lerp(color, lerp(float3(0.26, 0.50, 0.52), float3(1.08, 0.94, 0.66), exp(-away * 1.7) * 0.8 + 0.25 * far), lies * lerp(0.50, 0.85, far));
    }
    // Light that falls between the trees.
    float2 d = p - sun - float2(0, 0.10);
    float angle = atan2(d.x, -d.y);
    float rays = noise(float2(angle * 11 + time * 0.03, 3)) * noise(float2(angle * 27 - time * 0.04, 8));
    color += smoothstep(0.20, 0.62, rays) * float3(1.0, 0.82, 0.48) * exp(-length(d) * 1.6) * smoothstep(0.05, 0.25, length(d)) * 0.62;
    // Birds far away, and dust in the light.
    for (int b = 0; b < 7; b++) {
        float seed = hash(float2(b, 3)), go = frac(time * 0.011 + 0.1 + 0.03 * seed);
        float2 at = float2(go * (wide + 0.4) - 0.2 - 0.035 * abs(b - 3) - 0.01 * seed, 0.80 + 0.018 * (b - 3) + 0.02 * sin(time * 0.3 + go * 9));
        float2 q = (p - at) / 0.011;
        float wing = abs(q.y - abs(q.x) * (0.55 * sin(time * 5 + b * 1.7)) + q.x * q.x * 0.25) - 0.11 * (1 - abs(q.x));
        color = lerp(color, float3(0.10, 0.15, 0.17), smoothstep(0.10, -0.05, wing) * step(abs(q.x), 1) * 0.85);
    }
    for (int m = 0; m < 24; m++) {
        float seed = hash(float2(m, 5)), other = hash(float2(m, 12));
        float2 at = float2(wide * frac(seed + time * 0.003 * (other + 0.3)), 0.12 + 0.62 * other + 0.03 * sin(time * 0.35 + m));
        float2 q = p - at;
        color += exp(-dot(q, q) * 42000) * (0.5 + 0.5 * sin(time * (0.7 + seed) + m)) * float3(1.2, 1.0, 0.55) * 0.55;
    }
    return color;
}

// ---------- pictures made of signs ----------

/// How much of the sign for this brightness covers the place: nothing . : * o & 8 @ #
float letter(float2 p, float2 box, float bright) {
    const uint signs[9] = { 0, 4096, 65600, 332772, 15255086, 13121101, 15252014, 13195790, 11512810 };
    uint sign_ = signs[(int)clamp(bright * 9, 0, 8)];
    float2 dot_ = (frac(p / box) - float2(0.06, 0.08)) / float2(0.88, 0.84) * 5;
    int2 cell = (int2)floor(dot_);
    if (cell.x < 0 || cell.x > 4 || cell.y < 0 || cell.y > 4) return 0;
    float2 in_ = abs(frac(dot_) - 0.5);
    return ((sign_ >> (uint)(cell.x + 5 * (4 - cell.y))) & 1u) * smoothstep(0.58, 0.40, max(in_.x, in_.y));
}

// ---------- Ögat ----------

float shut() {
    float beat = frac(time / 6.7) * 6.7, own = (beat - 0.4) / 0.09, asked = (since - 0.13) / 0.09;
    return max(exp(-own * own), alive * exp(-asked * asked));
}

float3 eyeAt(float2 p, float wide) {
    float2 u = p - float2(wide / 2, 0.5);
    float open = 1 - shut(), arch = saturate(1 - u.x * u.x / 0.50);
    float low = -0.235 * pow(arch, 0.85) + 0.05 * u.x, high = lerp(low, 0.335 * pow(arch, 0.62) + 0.05 * u.x, open);
    float inside = min(high - u.y, u.y - low);
    // It looks around by itself, and at the pointer when there is one.
    float turn = floor(time / 2.9), come = smoothstep(0, 0.12, frac(time / 2.9));
    float2 from = float2(hash(float2(turn, 3)), hash(float2(turn, 8))) - 0.5, to = float2(hash(float2(turn + 1, 3)), hash(float2(turn + 1, 8))) - 0.5;
    float2 seen = pointer - float2(wide / 2, 0.5);
    float2 look = lerp(lerp(from, to, come) * float2(0.22, 0.08), seen / (0.45 + length(seen)) * float2(0.26, 0.13), alive);
    float2 v = u - look;
    float r = length(v), size_ = 0.232;
    float2 way = v / max(r, 1e-4);

    float3 color = float3(0.30, 0.42, 0.62) * (0.80 + 0.35 * clouds(u * 9, 3)) * smoothstep(0.78, 0.15, length(u)); // the white
    float vein = noise(float2(u.x * 5 + noise(u * 17) * 1.4, u.y * 34));
    color *= 1 - 0.35 * smoothstep(0.62, 0.80, vein) * smoothstep(0.24, 0.5, r);
    float rays = 0.55 * noise(way * 13 + r * 5) + 0.45 * noise(way * 34 - r * 9);
    float deep = r / size_;
    float3 iris = lerp(float3(0.02, 0.20, 0.75), float3(0.20, 0.85, 1.75), saturate(rays * 1.7 - 0.35));
    iris += float3(0.35, 0.85, 1.0) * exp(-pow((deep - 0.50 - 0.10 * rays) * 7, 2)) * 0.75; // the bright wreath
    iris *= lerp(0.10, 1, smoothstep(1.0, 0.80, deep));
    color = lerp(color, iris, smoothstep(1.02, 0.98, deep));
    float pupil = 0.094 + 0.006 * sin(time * 1.3) + 0.030 * held + 0.022 * alive * exp(-since * 2);
    color *= smoothstep(pupil - 0.004, pupil + 0.010, r);
    float2 shine = v - float2(-0.062, 0.070), small = v - float2(0.070, -0.060);
    color += float3(1.6, 1.9, 2.2) * (smoothstep(0.034, 0.018, length(shine * float2(1, 1.15))) + 0.35 * smoothstep(0.016, 0.006, length(small)));
    color *= 0.22 + 0.78 * smoothstep(0.0, 0.15, high - u.y); // the shadow of the lid
    color *= 0.45 + 0.55 * smoothstep(0.0, 0.05, u.y - low);

    // The lids with a fold above and lashes, and loose signs farther out.
    float above = u.y - high, below = low - u.y, out_ = max(above, below);
    float3 skin = float3(0.015, 0.055, 0.13) * (0.5 + clouds(u * 7, 3)) * smoothstep(0.62, 0.0, out_);
    skin += float3(0.10, 0.42, 0.85) * exp(-pow((above - 0.070 * arch - 0.012) * 55, 2)) * smoothstep(0.02, 0.45, arch) * 0.55;
    skin += float3(0.16, 0.55, 1.05) * exp(-max(out_, 0) * 75) * 0.55 * smoothstep(0.0, 0.15, arch);
    float comb = abs(frac(u.x * 21 + above * u.x * 14) - 0.5), long_ = 0.10 + 0.05 * hash(floor(u.x * 21 + above * u.x * 14));
    skin *= 1 - 0.85 * smoothstep(0.30, 0.12, comb + above * 1.5) * smoothstep(long_, 0.0, above) * step(0, above) * smoothstep(0.0, 0.3, arch);
    float2 block = floor(float2(p.x * 26, p.y * 60));
    float blocks = smoothstep(0.56, 0.80, noise(block * float2(0.16, 0.10) + float2(0, time * 0.10))) * step(0.35, hash(block + floor(time * 0.7 + hash(block) * 9)));
    skin += float3(0.05, 0.36, 0.95) * blocks * smoothstep(0.10, 0.40, out_ + abs(u.x) * 0.12) * 0.85;
    return lerp(skin, color, smoothstep(-0.003, 0.004, inside) * step(0.001, arch));
}

float3 eye(float2 p, float wide) {
    const float2 box = float2(0.0066, 0.0088);
    float2 cell = floor(p / box), middle = (cell + 0.5) * box;
    // Now and then some rows slip aside, and where it is pulled.
    float row = floor(cell.y / 3), when = floor(time * 14);
    float broken = step(0.80, hash(float2(floor(time * 0.6), 5))) * step(0.5, frac(time * 0.6)) + flow.z;
    float slip = broken * step(0.86, hash(float2(row, when))) * (hash(float2(when, row + 9)) - 0.5) * 0.16;
    middle.x += slip;
    float3 color = eyeAt(middle, wide);
    float wave = length(middle - spot) - since * 0.75, hit = alive * exp(-wave * wave * 420) * exp(-since * 1.6);
    color += float3(0.12, 0.60, 1.20) * hit * (0.4 + hash(cell + when));
    float bright = saturate(dot(color, float3(0.35, 0.45, 0.30)) * 1.05);
    bright = saturate(pow(bright, 0.62) + (hash(cell + floor(time * 3 + hash(cell) * 7)) - 0.5) * 0.10);
    float3 sharp = color / max(max(color.r, max(color.g, color.b)), 0.06);
    float3 ink_ = sharp * (0.15 + 1.35 * bright) + float3(0.9, -0.1, 0.5) * slip * 4;
    return max(color * 0.30 + ink_ * letter(p, box, bright) * 1.15, 0) * (0.93 + 0.07 * sin(p.y * 1400));
}

// ---------- Blomman ----------

/// How far it has come out, and how much of it the wind has taken.
float2 life() {
    float t = frac(time / 46);
    return float2(smoothstep(0.0, 0.30, t), smoothstep(0.80, 0.985, t));
}

float4 bloomAt(float2 p, float wide, float open) {
    float2 lean = alive * clamp(pointer - float2(wide / 2, 0.5), -0.6, 0.6);
    float2 u = p - float2(wide / 2, 0.5) - lean * 0.035 - 0.006 * float2(sin(time * 0.7), cos(time * 0.9));
    float r = length(u), a = atan2(u.y, u.x);
    float3 color = 0;
    float there = 0;
    for (int k = 0; k < 6; k++) {
        // From the widest petals to the ones that are still folded.
        float grown = smoothstep(0.06 * (5 - k), 0.50 + 0.10 * (5 - k), open * 1.02);
        float breath = 1 + 0.018 * sin(time * 0.8 + k) + 0.06 * dot(u / max(r, 1e-3), lean);
        float far = (0.440 - 0.066 * k) * grown * breath;
        float many = k < 3 ? 6 : k < 5 ? 5 : 4, turned_ = a * many / (2 * PI) + k * 0.46 + 0.10 * sin(time * 0.23 + k * 1.3) + many * 8;
        float petal = floor(turned_), x = frac(turned_) - 0.5, seed = hash(float2(fmod(petal, many), k * 3 + 1));
        // Every other petal lies on top of its neighbours and is wider.
        float edge = far * (0.86 + 0.14 * seed) * pow(saturate(cos(x * 2.95)), 0.36) * (1 - 0.055 * exp(-x * x * 220) + 0.014 * sin(a * 31 + seed * 40));
        float in_ = smoothstep(0.003, -0.003, r - edge);
        if (in_ <= 0 || far < 0.004) continue;
        float inner = (0.440 - 0.066 * (k + 1)) * grown * breath * 0.80, up = saturate((r - inner) / max(edge - inner, 1e-3));
        float lines = noise(float2(x * 30 + seed * 9 + 40, r * 7));
        float3 tint = lerp(float3(0.30, 0.015, 0.12), float3(1.15, 0.24, 0.62), smoothstep(0.0, 0.55, up));
        tint = lerp(tint, float3(1.55, 0.86, 1.22), smoothstep(0.45, 0.95, up));
        tint = lerp(tint, float3(1.90, 1.55, 1.75), smoothstep(0.86, 1.0, up + 0.06 * lines)); // the thin rim
        tint *= 0.55 + 0.62 * lines;
        tint *= 1 - 0.80 * smoothstep(0.27, 0.49, abs(x)) * (0.55 + 0.45 * up); // it bends down towards the next one
        tint *= 0.80 + 0.36 * dot(u / max(r, 1e-3), float2(-0.5, 0.8));
        color = lerp(color, tint * (1 - 0.06 * k), in_);
        there = max(there, in_);
    }
    return float4(color, there);
}

float3 bloom(float2 p, float wide) {
    const float2 box = float2(0.0063, 0.0084);
    float2 cell = floor(p / box), middle = (cell + 0.5) * box, now = life();
    float seed = hash(cell), other = hash(cell + 31.7);
    float3 color = 0;
    // The wind comes from the left, and every sign lets go in its own time.
    float gone = saturate(now.y * 2.1 - (middle.x / wide) * 0.75 - seed * 0.35);
    float4 stays = bloomAt(middle, wide, now.x);
    color = stays.rgb * stays.a * step(gone, 0.001);
    if (now.y > 0 && now.y < 1) {
        for (int k = 0; k < 3; k++) {
            float away = now.y * (0.75 + 0.75 * k) * (0.7 + 0.6 * hash(cell * 0.37 + k));
            float2 from = middle - float2(away * 1.25, 0.22 * away + 0.10 * sin(away * 7 + other * 6 + k) * away + (other - 0.5) * 0.35 * away);
            float left = saturate(now.y * 2.1 - (from.x / wide) * 0.75 - 0.35 * hash(floor(from / box)));
            float4 flies = bloomAt(from, wide, 1);
            color += flies.rgb * flies.a * step(0.001, left) * step(0.72, hash(cell + k * 7 + floor(time * 9))) * (1 - now.y) * 1.3;
        }
    }
    // What is left in the middle, and where the next one begins.
    float2 u = middle - float2(wide / 2, 0.5) - alive * clamp(pointer - float2(wide / 2, 0.5), -0.6, 0.6) * 0.035;
    float heart = smoothstep(0.052, 0.030, length(u) + 0.012 * noise(cell * 0.9)) * (now.y > 0 ? 1 - smoothstep(0.90, 1.0, now.y) : smoothstep(0.80, 1.0, now.x));
    color = lerp(color, float3(1.75, 1.05, 0.16) * (0.55 + 0.75 * noise(cell * 0.8 + time * 0.6)), heart);
    color += float3(1.5, 0.9, 1.2) * smoothstep(0.016, 0.004, length(u)) * (1 - smoothstep(0.05, 0.12, now.x));
    float wave = length(middle - spot) - since * 0.42, hit = alive * exp(-wave * wave * 900) * exp(-since * 1.2);
    color += float3(1.25, 0.45, 0.85) * hit * (0.25 + seed) + color * hit;
    // Pollen in the dark.
    float2 high = float2(middle.x - time * 0.012, middle.y + 0.02 * sin(middle.x * 5 + time * 0.3));
    float2 speck = floor(high / (box * 3));
    color += float3(0.55, 0.16, 0.34) * step(0.965, hash(speck)) * step(0.80, hash(cell + 2)) * (0.5 + 0.5 * sin(time * 0.9 + hash(speck + 4) * 40)) * (1 - stays.a);
    color += float3(1.3, 0.75, 0.95) * flow.z * step(0.55, hash(cell + floor(time * 8))) * 0.6;
    float bright = saturate(pow(saturate(dot(color, float3(0.36, 0.38, 0.30))), 0.75) * 0.95 + (hash(cell + floor(time * 2 + seed * 9)) - 0.5) * 0.12 * step(0.02, color.r));
    float3 ink_ = color / max(max(color.r, max(color.g, color.b)), 0.05) * (0.18 + 1.30 * bright);
    float3 night = float3(0.010, 0.006, 0.014) + float3(0.060, 0.012, 0.040) * exp(-length(p - float2(wide / 2, 0.5)) * 2.6) * now.x * (1 - now.y);
    return night + color * 0.16 + ink_ * letter(p, box, bright) * 1.2;
}

// ---------- Glastangenter ----------

float box2(float2 p, float2 half_, float round_) {
    float2 q = abs(p) - half_ + round_;
    return length(max(q, 0)) + min(max(q.x, q.y), 0) - round_;
}

float stroke(float2 p, float2 a, float2 b) {
    float2 to = p - a, way = b - a;
    return length(to - way * saturate(dot(to, way) / dot(way, way)));
}

static const float2 KEYS[4] = { float2(0, 1.04), float2(-1.06, 0), float2(0, 0), float2(1.06, 0) };

/// How deep each key is pressed: the one that is clicked, and one after the other by itself.
float pressed_(int i) {
    float turn = time * 0.45, step_ = floor(turn);
    float itself = (int)(hash(float2(step_, 3)) * 3.999) == i ? smoothstep(0, 0.10, frac(turn)) * smoothstep(0.42, 0.14, frac(turn)) : 0;
    float2 at = (float2(size.x / size.y / 2, 0.5) + float2(KEYS[i].x * 0.36, KEYS[i].y * 0.25 - 0.10)) - (held > 0 ? pointer : spot);
    float touched = alive * smoothstep(0.24, 0.12, length(at)) * (held > 0 ? 1 : exp(-since * 5));
    return 0.17 * max(itself, touched);
}

static float4 sunk;

float key(float3 q) {
    float up = saturate((q.y + 0.34) / 0.68);
    float d = box2(q.xz, lerp(0.50, 0.35, up * (1.3 - 0.3 * up)), 0.12);
    float dish = 0.05 * (1 - saturate(dot(q.xz, q.xz) * 7));
    float2 e = float2(d, abs(q.y + dish * 0.5) - 0.34 + dish * 0.5) + 0.07;
    return (length(max(e, 0)) + min(max(e.x, e.y), 0) - 0.07) * 0.86;
}

float2 board(float3 p) {
    float2 best = float2(9, 0);
    for (int i = 0; i < 4; i++) {
        float d = key(p - float3(KEYS[i].x, -sunk[i] + 0.03 * sin(time * 0.7 + i * 1.9), KEYS[i].y));
        if (d < best.x) best = float2(d, i);
    }
    return best;
}

float3 boardNormal(float3 p) {
    const float2 e = float2(0.003, 0);
    return normalize(float3(board(p + e.xyy).x - board(p - e.xyy).x, board(p + e.yxy).x - board(p - e.yxy).x, board(p + e.yyx).x - board(p - e.yyx).x));
}

/// Narrow lamps around the glass.
float3 lamps(float3 v) {
    float a = time * 0.10;
    v.xz = turned(v.xz, 0.25 * sin(a));
    float3 color = float3(0.010, 0.011, 0.014);
    color += 3.2 * smoothstep(0.085, 0.0, abs(v.x + 0.42 - 0.22 * v.y)) * smoothstep(-0.4, 0.4, v.y);
    color += 1.6 * smoothstep(0.050, 0.0, abs(v.x - 0.30 + 0.30 * v.z)) * smoothstep(0.5, -0.2, v.y);
    color += 0.9 * smoothstep(0.16, 0.0, abs(v.z - 0.55 + 0.2 * v.x));
    color += 1.7 * smoothstep(0.045, 0.0, abs(v.y - 0.34 - 0.10 * v.x)) * smoothstep(0.9, 0.4, abs(v.x - 0.4));
    color += float3(0.60, 0.80, 1.25) * smoothstep(0.10, 0.0, abs(v.z + 0.35 + 0.3 * v.x)) * smoothstep(0.1, 0.6, v.y);
    color += float3(1.15, 0.85, 0.70) * smoothstep(0.05, 0.0, abs(v.x - 0.72)) * smoothstep(0.2, -0.5, v.y) * 0.8;
    return color;
}

float letterAt(float2 q, int i) {
    q /= 0.15;
    if (i == 0) return min(min(stroke(q, float2(-1.05, 0.9), float2(-0.5, -0.9)), stroke(q, float2(-0.5, -0.9), float2(0, 0.55))), min(stroke(q, float2(0, 0.55), float2(0.5, -0.9)), stroke(q, float2(0.5, -0.9), float2(1.05, 0.9)))) * 0.15;
    if (i == 1) return min(min(stroke(q, float2(-0.75, -0.9), float2(0, 0.9)), stroke(q, float2(0, 0.9), float2(0.75, -0.9))), stroke(q, float2(-0.45, -0.28), float2(0.45, -0.28))) * 0.15;
    if (i == 3) {
        float bow = abs(length(float2(max(q.x - 0.0, 0), q.y)) - 0.9);
        return min(stroke(q, float2(-0.6, -0.9), float2(-0.6, 0.9)), min(q.x > 0 ? bow : 9, min(stroke(q, float2(-0.6, 0.9), float2(0, 0.9)), stroke(q, float2(-0.6, -0.9), float2(0, -0.9))))) * 0.15;
    }
    // S: two bows, each open on its own side.
    float2 u = q - float2(0, 0.45), l = q + float2(0, 0.45);
    float top = u.x > 0 && u.y < 0 ? length(u - float2(0.45 * normalize(float2(1, 0.35)).x, 0.45 * 0.33)) : abs(length(u) - 0.45);
    float low = l.x < 0 && l.y > 0 ? length(l + float2(0.45 * normalize(float2(1, 0.35)).x, 0.45 * 0.33)) : abs(length(l) - 0.45);
    return min(top, low) * 0.15;
}

float3 keys(float2 p, float wide) {
    sunk = float4(pressed_(0), pressed_(1), pressed_(2), pressed_(3));
    float2 q = (p - float2(wide / 2, 0.5)) * 2;
    float3 from = float3(0.55 + 0.25 * sin(time * 0.13), 3.7, -3.3), look_ = normalize(float3(0.02, -0.10, 0.40) - from);
    float3 side = normalize(cross(float3(0, 1, 0), look_)), top = cross(look_, side);
    float3 way = normalize(look_ * 3.55 + side * q.x + top * q.y);
    float3 back = float3(0.010, 0.011, 0.015) * smoothstep(1.9, 0.2, length(q)) + 0.0015;
    // Where the light of the letters falls on the table.
    float3 table = from + way * ((-0.42 - from.y) / way.y);
    for (int k = 0; k < 4; k++) back += 0.030 * exp(-1.6 * length(table.xz - KEYS[k])) * float3(0.75, 0.88, 1.15);
    float far = 2.6;
    float2 hit = 0;
    float near = 9;
    for (int i = 0; i < 90; i++) {
        hit = board(from + way * far);
        near = min(near, hit.x);
        if (hit.x < 0.0008 || far > 8) break;
        far += hit.x * 0.92;
    }
    if (hit.x > 0.004) return back + float3(0.30, 0.36, 0.50) * exp(-near * 22) * 0.16;
    int n = (int)hit.y;
    float3 at = from + way * far, normal = boardNormal(at);
    float rim = pow(1 - saturate(-dot(normal, way)), 2.2);
    float3 color = lamps(reflect(way, normal)) * (0.26 + 1.1 * rim) + rim * 0.16 + 0.010;
    // Through the glass to the other side of the same key.
    float3 in_ = refract(way, normal, 0.72);
    float3 mid = float3(KEYS[n].x, -sunk[n] + 0.03 * sin(time * 0.7 + n * 1.9), KEYS[n].y), deep = at - mid;
    float gone = 0.03;
    for (int j = 0; j < 26; j++) {
        float d = -key(deep + in_ * gone);
        if (d < 0.002) break;
        gone += max(d, 0.004);
    }
    float3 out_ = deep + in_ * gone;
    const float2 e = float2(0.004, 0);
    float3 inner = normalize(float3(key(out_ + e.xyy) - key(out_ - e.xyy), key(out_ + e.yxy) - key(out_ - e.yxy), key(out_ + e.yyx) - key(out_ - e.yyx)));
    float bent = pow(1 - saturate(abs(dot(inner, in_))), 2.5);
    // Thick glass bends the lamps more the further from the middle it is left, so the flat sides get streaks too.
    float3 bow = out_ * float3(1.9, 1.2, 1.9) + 0.25 * sin(out_.zxy * 9 + n);
    color += lamps(normalize(reflect(in_, -inner) + bow)) * 0.75 * (0.45 + bent) + lamps(normalize(in_ + bow * 0.6)) * 0.42;
    color += lamps(normalize(in_ + deep * 1.4)) * 0.22;
    // The sign lies a little below the top.
    float3 sign_ = deep + in_ * max((0.20 - deep.y) / min(in_.y, -0.05), 0);
    float d = letterAt(sign_.xz, n), lit = 0.8 + 0.2 * sin(time * 1.3 + n) + 9 * sunk[n];
    float above = step(0.0, deep.y + 0.25);
    color *= 0.62 * (1 - 0.80 * above * exp(-d * 13)); // the glass is darker around its sign
    color += above * (smoothstep(0.023, 0.014, d) * 2.6 + exp(-d * 26) * 0.34) * lit * float3(0.92, 0.97, 1.1);
    color += 0.035 * lit * float3(0.7, 0.85, 1.2) * exp(-3 * length(deep));
    return color;
}

// ---------- Regnväg ----------

float3 dusk(float2 p, float2 far, float wide) {
    float up = p.y - far.y;
    float3 color = lerp(float3(0.62, 0.26, 0.16), float3(0.10, 0.13, 0.28), smoothstep(0.0, 0.24, up));
    color = lerp(color, float3(0.018, 0.030, 0.085), smoothstep(0.12, 0.60, up));
    float c = clouds(float2(p.x * 1.6 + time * 0.006, up * 5.5 + 3), 5);
    color = lerp(color, float3(0.030, 0.036, 0.075) + float3(0.42, 0.14, 0.09) * exp(-up * 9), smoothstep(0.42, 0.70, c) * 0.85);
    float2 low = (p - far) * float2(0.8, 2.4);
    return color + float3(0.75, 0.30, 0.10) * exp(-dot(low, low) * 22) * 0.8;
}

/// The road with its trees and lamps. `wet` is 1 for what the road mirrors.
float3 roadside(float2 p, float2 far, float wide, float wet) {
    float3 color = dusk(p, far, wide);
    // Trees on both sides, higher the nearer they are.
    for (int side = -1; side <= 1; side += 2) {
        float off = (p.x - far.x) * side;
        if (off < 0.004) continue;
        float z = 0.60 / off, tall = 0.62 * off + 0.010;
        // Spruces: a point for each tree, the trees as wide as they are near.
        float u = log(off) * 8 + side * 3.1, seed = hash(float2(floor(u), side));
        float tip = 1 - abs(frac(u) * 2 - 1), twig = 1 - abs(frac(u * 3 + 0.5) * 2 - 1);
        float edge = far.y + tall * (0.58 + 0.30 * (clouds(float2(log(off) * 5.0 + side * 9, 2), 4) - 0.45) + (0.12 + 0.10 * seed) * tip + 0.03 * twig
            + 0.025 * (noise(float2(u * 20, p.y / tall * 40)) - 0.5));
        color = lerp(color, lerp(float3(0.10, 0.060, 0.065), float3(0.006, 0.010, 0.014), saturate(off * 3.2)), smoothstep(0.0025, -0.0025, p.y - edge));
    }
    float drive = time * 0.22;
    for (int i = 0; i < 16; i++) {
        float side = i % 2 ? 1 : -1, z = (i / 2) * 1.5 + 1.5 - 1.5 * frac(drive / 1.5) + 0.35;
        float2 foot = far + float2(side * 0.62, -0.19) / z, top = foot + float2(0, 0.80) / z, head = top + float2(-side * 0.17, 0.015) / z;
        float thin = 0.0035 / z, fade = saturate(z * 1.6 - 0.4);
        if (wet < 0.5) {
            float pole = min(stroke(p, foot, top), stroke(p, top, head));
            color = lerp(color, float3(0.010, 0.010, 0.014), smoothstep(thin + 0.0008, thin, pole) * fade);
        }
        float2 d = p - head;
        float l = length(d * float2(1, 1 + wet * -0.82));
        float3 tint = float3(1.35, 0.72, 0.30);
        color += fade * tint * (exp(-l * l * z * z * 900) * 2.6 + 0.0038 / (l * l * z + 0.010) / (1 + 0.5 * z) * 0.55);
    }
    return color;
}

float3 rainroad(float2 p, float wide) {
    float2 far = float2(wide * 0.5, 0.47) + float2(0, 0.002 * sin(time * 0.9));
    float3 color;
    float below = far.y - p.y;
    if (below <= 0) {
        color = roadside(p, far, wide, 0);
    } else {
        float z = 0.19 / max(below, 0.0015), x = (p.x - far.x) * z / 0.19 * 0.19, along = z + time * 0.22;
        float road = abs(p.x - far.x) * z; // in the same measure as the lamps
        float puddle = smoothstep(0.42, 0.62, clouds(float2((p.x - far.x) * z * 3.2, along * 2.2), 4));
        float shake = (noise(float2(p.x * 210, p.y * 60 + time * 5)) - 0.5) * 0.012 + (noise(float2(x * 40, along * 26)) - 0.5) * 0.030 * (1 - puddle * 0.8);
        float2 up = float2(p.x + shake * (0.25 + below), 2 * far.y - p.y + shake * 1.5);
        float3 mirror = roadside(up, far, wide, 1);
        float on = smoothstep(0.585, 0.565, road);
        float grain = noise(float2((p.x - far.x) * z * 90, along * 90));
        color = float3(0.012, 0.014, 0.021) * (0.7 + 0.7 * grain) + mirror * lerp(0.28, 0.66, puddle) * (0.45 + 0.55 * exp(-below * 2.0));
        color = lerp(float3(0.007, 0.010, 0.012) + mirror * 0.10, color, on);
        float dash = smoothstep(0.016, 0.010, road) * step(0.5, frac(along * 1.1)) + smoothstep(0.012, 0.006, abs(road - 0.50));
        color += dash * float3(0.30, 0.27, 0.24) * exp(-z * 0.10) * (0.5 + 0.5 * grain);
    }
    // Long lights of the cars: white ones come, red ones leave.
    for (int c = 0; c < 8; c++) {
        float red = c % 2, lane = (red ? 1 : -1) * (0.16 + 0.20 * (c / 4) + 0.035 * (c / 2 % 2));
        float run = frac(time * (red ? 0.085 : 0.13) * (0.8 + 0.4 * hash(float2(c / 4, 5))) + hash(float2(c / 4, 8)));
        float at = red ? 0.35 + 14 * run * run : 0.35 + 14 * (1 - run) * (1 - run);
        float b = max(far.y - 0.0 - p.y, 0.001), z = 0.155 / b;
        float d = abs((p.x - far.x) * z - lane) / z;
        float tail = red ? smoothstep(at, at - 0.2, z) * exp(-(at - z) * 0.35 / (0.4 + at * 0.12)) : smoothstep(at, at + 0.2, z) * exp(-(z - at) * 0.35 / (0.4 + at * 0.12));
        tail *= step(p.y, far.y - 0.002);
        float3 tint = red ? float3(1.6, 0.10, 0.06) : float3(1.15, 1.10, 1.0);
        color += tint * tail * (exp(-d * d * z * z * 9000) * 1.5 + exp(-d * z * 16) * 0.16);
        float2 lamp = float2(far.x + lane / at, far.y - 0.155 / at);
        float l = length(p - lamp) * at;
        color += tint * (exp(-l * l * 1500) * 3 + 0.0012 / (l * l + 0.004) * 0.6) * smoothstep(0.35, 0.8, at);
    }
    // Rain in three depths.
    for (int r = 0; r < 3; r++) {
        float2 q = turned(p, 0.10 + 0.02 * r) * float2(70 + 45 * r, 3.6 + 1.2 * r) + float2(r * 7.7, time * (7.5 - r * 1.2));
        float seed = hash(floor(q));
        float2 in_ = frac(q) - float2(0.5 + 0.6 * (seed - 0.5), 0.5);
        color += step(0.80, seed) * smoothstep(0.10, 0.0, abs(in_.x)) * smoothstep(0.5, 0.1, abs(in_.y)) * float3(0.55, 0.60, 0.75) * (0.11 - 0.025 * r);
    }
    // Mist lies where the trees meet the ground, so there is no line there.
    color = lerp(color, float3(0.16, 0.085, 0.075) * (0.35 + 0.65 * exp(-abs(p.x - far.x) * 1.4)), exp(-abs(p.y - far.y) * 22) * 0.55);
    return color + max(ring(p), 0) * float3(0.5, 0.35, 0.25) * 0.5;
}

// ---------- Stad från ovan ----------

float3 above(float2 p, float wide) {
    float2 q = (p - float2(wide / 2, 0.5)) * 2;
    float turn = 0.45 + 0.05 * sin(time * 0.03);
    float3 from = float3(time * 0.16, 9.6, time * 0.11);
    float3 way = normalize(float3(q.x * 1.05, -1.45 + q.y * 0.85, 1.35 + q.y * 0.90));
    way.xz = turned(way.xz, turn);
    float start = (from.y - 5.6) / -way.y;
    float3 at = from + way * start;
    float2 cell = floor(at.xz), step_ = sign(way.xz), speed = abs(1 / way.xz);
    float2 next = (step_ * 0.5 + 0.5 + step_ * (cell - at.xz)) * speed; // distance to the next wall of each kind
    float3 color = 0;
    float far = 0;
    bool hit = false;
    for (int i = 0; i < 46; i++) {
        float seed = hash(cell + 0.5), big = hash(floor(cell / 5) + 7.7), other = hash(cell + 41);
        float tall = seed < 0.08 ? 0.02 : 0.30 + 0.9 * other + (big > 0.50 ? 4.2 * pow(other, 2.0) : 0);
        float2 half_ = 0.30 + 0.09 * float2(hash(cell + 3), hash(cell + 9));
        // The box of this house.
        float3 mid = float3(cell.x + 0.5, tall / 2, cell.y + 0.5), size_ = float3(half_.x, tall / 2, half_.y);
        float3 n = (at - mid) / way, k = size_ / abs(way);
        float3 in_ = -n - k, out_ = -n + k;
        float a = max(max(in_.x, in_.y), in_.z), b = min(min(out_.x, out_.y), out_.z);
        if (a < b && b > 0) {
            float3 h = at + way * a, local = h - mid;
            far = start + a;
            if (a == in_.y) { // the roof
                color = float3(0.016, 0.020, 0.034) * (0.6 + 0.8 * other);
                float2 roof = abs(local.xz) / half_;
                color += float3(0.05, 0.07, 0.12) * smoothstep(0.86, 0.96, max(roof.x, roof.y));
                if (tall > 2.6) color += float3(1.8, 0.10, 0.06) * exp(-dot(local.xz, local.xz) * 420) * (0.5 + 0.5 * sin(time * 2.2 + seed * 40));
                color += seed > 0.93 ? float3(0.10, 0.65, 0.95) * smoothstep(0.75, 0.2, max(roof.x, roof.y)) * 0.55 : 0; // a pool
            } else {
                float u = a == in_.x ? local.z : local.x;
                float2 grid = float2(u * 13, h.y * 10), room_ = floor(grid), w = frac(grid);
                float on = hash(room_ + cell * 13.7), dim = hash(room_ + cell * 3.1 + 5);
                on = step(0.52, on) * (frac(on * 57) > 0.97 ? step(0.5, frac(time * 0.05 + dim)) : 1);
                float pane = smoothstep(0.10, 0.20, w.x) * smoothstep(0.92, 0.82, w.x) * smoothstep(0.16, 0.28, w.y) * smoothstep(0.90, 0.80, w.y);
                float3 tint = lerp(float3(1.25, 0.72, 0.32), float3(0.65, 0.85, 1.20), step(0.72, frac(seed * 7 + dim * 0.35)));
                color = float3(0.010, 0.013, 0.022) + float3(0.40, 0.19, 0.07) * exp(-h.y * 3.4) * 0.5;
                color += tint * on * pane * (0.25 + 0.75 * dim) * 1.25;
            }
            hit = true;
            break;
        }
        // Out through the wall to the next one, unless the ground comes first.
        float move = min(next.x, next.y), ground = -at.y / way.y;
        if (ground < move + 0.001) break;
        if (next.x < next.y) { cell.x += step_.x; next.x += speed.x; } else { cell.y += step_.y; next.y += speed.y; }
    }
    if (!hit) {
        float ground = -at.y / way.y;
        float3 g = at + way * ground;
        far = start + ground;
        float2 f = frac(g.xz), from_ = min(f, 1 - f); // streets lie on the whole numbers
        float main_x = step(frac(round(g.x) / 4.0 + 0.01), 0.1), main_z = step(frac(round(g.z) / 4.0 + 0.01), 0.1);
        color = float3(0.020, 0.018, 0.022) + float3(0.55, 0.27, 0.09) * (exp(-from_.x * 9) * (0.22 + 1.8 * main_x) + exp(-from_.y * 9) * (0.22 + 1.8 * main_z)) * 0.62;
        for (int d = 0; d < 2; d++) { // cars along each street, one way on each side
            float along = d ? g.z : g.x, across = d ? g.x : g.z, street_ = round(across), side = across > street_ ? 1 : -1;
            float run = along * 1.6 * side + time * (0.7 + 0.5 * hash(float2(street_, d + 3))) + hash(float2(street_, side + d * 9)) * 30;
            float car = floor(run), busy = d ? main_x : main_z;
            float2 c = float2((frac(run) - 0.5) / 1.6, abs(across - street_) - 0.075);
            float here = step(1 - 0.25 - 0.5 * busy, hash(float2(car, street_ + 17 * d + side)));
            float3 tint = side > 0 == (d == 0) ? float3(1.9, 0.16, 0.08) : float3(1.7, 1.55, 1.25);
            color += tint * here * exp(-c.y * c.y * 900) * exp(-c.x * c.x * 130) * 1.3;
        }
        float2 lamp = frac(g.xz * 2 + 0.25) - 0.5;
        color += float3(1.2, 0.62, 0.22) * exp(-dot(lamp, lamp) * 60) * 0.35 * step(min(from_.x, from_.y), 0.16);
    }
    float haze = 1 - exp(-max(far - 7, 0) * 0.060);
    float3 air = float3(0.060, 0.050, 0.085) + float3(0.10, 0.05, 0.03) * noise(float2(p.x * 2, 1));
    color = lerp(color, air, haze);
    // Thin clouds below the camera.
    float c = clouds(p * float2(1.5, 2.0) + float2(time * 0.018, time * 0.012), 5);
    color = lerp(color, float3(0.11, 0.10, 0.15), smoothstep(0.50, 0.85, c) * 0.55);
    float wave = since * 0.5, r = length(p - spot); // lights go up around a click
    return color * (1 + alive * 1.6 * exp(-pow((r - wave) * 12, 2)) * exp(-since * 1.4));
}

// ---------- Bladverk ----------

/// One drop on a leaf, as a small lens: light at the top left, bright at the lower right.
float4 drop_(float2 d, float r) {
    float l = length(d) / r;
    if (l > 1.25) return 0;
    float3 n = float3(d / r, sqrt(saturate(1 - l * l)));
    float shine = pow(saturate(dot(n, normalize(float3(-0.5, 0.6, 0.6)))), 40) * 3.2;
    float low = smoothstep(0.1, 1.0, dot(n.xy, normalize(float2(0.5, -0.7)))) * 0.9;
    return float4(float3(0.14, 0.42, 0.22) * low + shine, smoothstep(1.02, 0.92, l));
}

float3 leaves(float2 p, float wide) {
    float3 color = float3(0.003, 0.010, 0.009) + float3(0.010, 0.050, 0.034) * clouds(p * 2 + 3, 3);
    float lift = alive * exp(-length(p - pointer) * 5);
    for (int i = 0; i < 44; i++) {
        float a = hash(float2(i, 3.3)), b = hash(float2(i, 8.1)), c = hash(float2(i, 15.7)), near = i / 43.0;
        int place_ = (i * 17) % 44; // eleven across and four up, in a mixed order
        float2 at = float2((place_ % 11 + 0.2 + 0.6 * b) / 11 * wide, (place_ / 11 + 0.1 + 0.8 * c) / 4);
        at -= 0.22 * float2(cos(a * 2 * PI), sin(a * 2 * PI)); // the middle of the leaf, not its root
        float long_ = lerp(0.34, 0.60, c) * lerp(0.8, 1.15, near);
        float sway = 0.045 * sin(time * (0.35 + 0.3 * a) + i) + 0.05 * lift * sin(time * 2.2 + i * 2);
        float2 q = turned(p - at, -(a * 2 * PI + sway)) / long_;
        float x = saturate(q.x);
        q.y += 0.16 * (b - 0.5) * sin(x * PI); // the leaf bends
        float half_ = 0.235 * pow(saturate(sin(PI * pow(x, 0.72))), 0.80) + 0.0001;
        float d = abs(q.y) - half_;
        d = q.x < 0 ? length(float2(q.x, q.y)) : q.x > 1 ? length(float2(q.x - 1, q.y)) : d;
        color *= 1 - 0.62 * exp(-max(d, 0) * long_ * 34) * step(0, d); // its shadow
        float inside = smoothstep(0.0022 / long_, -0.0010 / long_, d);
        if (inside <= 0) continue;
        float v = q.y / half_, side = sign(q.y);
        float vein = abs(frac((q.x - abs(q.y) * 0.85) * 11 + 0.15 * sin(i)) - 0.5) * 2;
        float rib = smoothstep(0.016, 0.004, abs(q.y) - 0.004 * (1 - x));
        float bulge = sqrt(saturate(vein)) * 0.5;
        float angle = a * 2 * PI + (side > 0 ? 1.1 : -1.1);
        float light_ = 0.5 + 0.5 * cos(angle - 2.2);
        float3 leaf = lerp(float3(0.006, 0.050, 0.030), float3(0.030, 0.190, 0.085), light_ * (0.55 + 0.45 * abs(v)) * (0.6 + 0.6 * bulge));
        leaf += float3(0.05, 0.14, 0.11) * pow(light_, 4) * smoothstep(0.75, 0.2, abs(abs(v) - 0.45)) * 0.85;
        leaf *= 0.55 + 0.75 * near;
        leaf = lerp(leaf, float3(0.10, 0.27, 0.13) * (0.5 + 0.6 * near), max(rib, smoothstep(0.16, 0.02, vein) * 0.35) * 0.75);
        leaf += float3(0.10, 0.30, 0.16) * smoothstep(0.02, 0.0, abs(d + 0.006)) * 0.35 * light_;
        // Drops that gather, and now and then one that runs along the rib.
        float2 grid = float2(q.x, q.y) * 15 * long_ / 0.45 + i * 3.1, cell = floor(grid);
        float seed = hash(cell + i);
        float2 off = frac(grid) - 0.5 - (float2(hash(cell + 2.2), hash(cell + 6.4)) - 0.5) * 0.45;
        off = turned(off, a * 2 * PI + sway);
        float age = frac(time * 0.02 + seed * 9);
        float4 wet = drop_(off, (0.10 + 0.23 * frac(seed * 31)) * smoothstep(0, 0.15, age) * smoothstep(1, 0.93, age) + 0.0001) * step(0.50, seed) * step(d * long_, -0.012);
        float slide = frac(time * 0.05 * (0.6 + c) + b) * 1.6;
        float4 run = drop_(turned(q - float2(slide, 0), a * 2 * PI + sway) * long_, 0.0105) * step(slide, 0.97);
        wet = run.w > wet.w ? run : wet;
        leaf = lerp(leaf, leaf * 0.45 + wet.rgb, wet.w);
        color = lerp(color, leaf, inside);
    }
    color += float3(0.10, 0.22, 0.15) * max(ring(p), 0) * 0.4;
    float2 sun = p - float2(wide * 0.22, 1.1);
    return color * (0.85 + 1.15 * exp(-dot(sun, sun) * 1.0));
}

// ---------- Rymdfönster ----------

float3 earth(float2 d, float r) {
    float l = length(d) / r;
    float3 sun = normalize(float3(-0.65, 0.50, 0.42));
    if (l >= 1) return float3(0.16, 0.42, 1.10) * exp(-(l - 1) * 26) * saturate(dot(normalize(d), sun.xy) * 0.8 + 0.45) * 0.95;
    float3 n = float3(d / r, sqrt(1 - l * l));
    float2 map = float2(atan2(n.x, n.z) + time * 0.010, asin(n.y)) * 2.1;
    float lands = clouds(map * 1.5 + 4.2, 6), air = clouds(map * 2.6 + float2(time * 0.006, clouds(map * 3, 3) * 1.4), 6);
    float3 ground = lerp(float3(0.010, 0.055, 0.20), lerp(float3(0.045, 0.13, 0.045), float3(0.26, 0.19, 0.10), smoothstep(0.50, 0.62, lands)), smoothstep(0.485, 0.505, lands));
    float day = smoothstep(-0.12, 0.40, dot(n, sun));
    float white_ = smoothstep(0.46, 0.72, air);
    float3 color = lerp(ground, 0.85, white_) * (0.02 + 1.25 * day);
    float cities = step(0.505, lands) * smoothstep(0.60, 0.85, noise(map * 34)) * smoothstep(0.45, 0.65, noise(map * 7));
    color += float3(1.2, 0.65, 0.22) * cities * (1 - day) * (1 - white_) * 0.8;
    float3 shine = reflect(float3(0, 0, -1), n);
    color += pow(saturate(dot(shine, sun)), 24) * 0.5 * (1 - smoothstep(0.485, 0.505, lands)) * (1 - white_);
    return color + float3(0.16, 0.42, 1.0) * pow(l, 5) * (0.06 + 0.85 * day);
}

float3 porthole(float2 p, float wide) {
    float2 mid = float2(wide * 0.5, 0.52), d = p - mid;
    const float R = 0.375;
    float r = length(d), turn = atan2(d.y, d.x);
    float2 lean = alive * (pointer - mid) * 0.03 + 0.006 * float2(sin(time * 0.2), cos(time * 0.17));
    float3 color;
    if (r < R) {
        float2 q = p + lean;
        float band = exp(-pow((turned(q - mid, 0.5).y + 0.10) * 4.5, 2));
        color = float3(0.002, 0.003, 0.009) + stars(q * 1.2) * 1.1 + stars(q * 2.6 + 4) * 0.5;
        color += float3(0.10, 0.07, 0.17) * band * pow(clouds(q * 5 + 2, 5), 1.6) * 1.2;
        float2 e = q - mid - float2(0.10, -0.26);
        float3 globe = earth(e, 0.34);
        color = length(e) < 0.34 ? globe : color + globe;
        // The pane: a faint reflection of the room.
        color += float3(0.50, 0.22, 0.08) * smoothstep(0.020, 0.0, abs(r - R + 0.035 + 0.02 * sin(turn * 2))) * 0.10;
        color += float3(0.5, 0.6, 0.8) * smoothstep(0.05, 0.0, abs(d.x * 0.8 + d.y - 0.20)) * 0.018 + float3(0.5, 0.6, 0.8) * smoothstep(0.015, 0.0, abs(d.x * 0.8 + d.y - 0.28)) * 0.018;
        color *= 1 - 0.75 * smoothstep(R - 0.035, R, r);
    } else {
        // The wall of the ship, lit by the planet from the window and by a warm lamp below.
        float panel = min(abs(frac(p.x * 1.9 + 0.5 - mid.x * 1.9) - 0.5) / 1.9, abs(frac(p.y * 2.3 + 0.1) - 0.5) / 2.3);
        float metal_ = 0.75 + 0.25 * noise(p * float2(7, 260)) + 0.25 * (clouds(p * 9, 4) - 0.5);
        color = float3(0.020, 0.023, 0.032) * metal_;
        color += float3(0.07, 0.13, 0.28) * exp(-(r - R) * 5.5) * metal_ * saturate(0.7 - 0.5 * d.y);
        color += float3(0.34, 0.13, 0.04) * exp(-length((p - float2(wide * 0.12, -0.05)) * float2(0.8, 1)) * 2.7) * metal_;
        color += float3(0.30, 0.11, 0.035) * exp(-length((p - float2(wide * 0.93, -0.10)) * float2(0.8, 1)) * 3.0) * metal_;
        color *= 0.35 + 0.65 * smoothstep(0.0012, 0.0040, panel);
        color += float3(0.03, 0.04, 0.06) * smoothstep(0.0030, 0.0, abs(panel - 0.0045)) * metal_;
        float ring_ = r - R; // a thick frame with bolts
        if (ring_ < 0.075) {
            float tube = ring_ / 0.075, bow = sin(tube * PI);
            float3 n = normalize(float3(d / r * cos(tube * PI) * -1, 0.35 + bow));
            float lit = saturate(dot(n, normalize(float3(-0.4, 0.7, 0.5))));
            color = float3(0.050, 0.054, 0.066) * (0.35 + 1.3 * lit) * (0.85 + 0.3 * noise(float2(turn * 60, ring_ * 900)));
            color += pow(lit, 22) * 0.35 + float3(0.10, 0.22, 0.50) * smoothstep(0.35, 0.0, tube) * 0.55;
            color += float3(0.40, 0.16, 0.05) * saturate(-n.y) * 0.35;
            float bolts = 16, near = (frac(turn / (2 * PI) * bolts) - 0.5) / bolts * 2 * PI * r;
            float2 b = float2(near, ring_ - 0.044);
            float l = length(b);
            color = lerp(color, float3(0.10, 0.11, 0.13) * (0.5 + 1.4 * saturate(0.5 + dot(turned(b, turn - PI / 2), float2(-0.4, 0.8)) * 70)), smoothstep(0.0105, 0.0090, l));
            color *= 1 - 0.65 * smoothstep(0.0040, 0.0, abs(l - 0.0115));
            color *= smoothstep(0.0, 0.10, tube) * (1 - 0.6 * smoothstep(0.90, 1.0, tube));
        } else {
            color *= 1 - 0.65 * exp(-(ring_ - 0.075) * 34);
        }
    }
    // Dust that floats in the light.
    float2 grid = p * 13 + float2(time * 0.05, time * 0.03), cell = floor(grid);
    float2 in_ = frac(grid) - 0.5 - 0.6 * (float2(hash(cell), hash(cell + 4)) - 0.5);
    return color + float3(0.9, 0.7, 0.5) * exp(-dot(in_, in_) * 1400) * step(0.6, hash(cell + 9)) * (0.12 + 0.12 * sin(time + cell.x)) + float3(0.2, 0.4, 0.9) * max(ring(p), 0) * 0.3;
}

// ---------- Röd skog ----------

/// A low car from the side, about 1 long, with the ground at y = 0. Negative inside.
float coupe(float2 q) {
    float x = q.x;
    float roof = 0.115 + 0.035 * smoothstep(-0.5, -0.30, x) - 0.030 * smoothstep(0.20, 0.50, x);
    roof += 0.118 * smoothstep(-0.40, -0.10, x) * smoothstep(0.30, 0.02, x);
    float body = max(max(q.y - roof, 0.038 - q.y), abs(x) - 0.5 + 0.05 * abs(q.y - 0.09) * 6);
    float wheels = min(length(q - float2(-0.31, 0.055)), length(q - float2(0.315, 0.055))) - 0.055;
    return min(body * 0.8, wheels);
}

float3 redwood(float2 p, float wide, bool mirror) {
    const float shore = 0.27;
    float3 color = lerp(float3(0.95, 0.075, 0.030), float3(0.10, 0.004, 0.006), smoothstep(0.0, 0.62, p.y - shore));
    float2 moon = p - float2(wide * 0.60, 0.66);
    color += float3(1.3, 0.22, 0.09) * exp(-length(moon) * 4.2) * 0.75;
    color = lerp(color, float3(2.2, 0.75, 0.42), smoothstep(0.0872, 0.0850, length(moon)) * (0.75 + 0.25 * clouds(moon * 22, 4)));
    for (int l = 0; l < 5; l++) {
        float near = l / 4.0, dense = lerp(17, 5.0, near);
        float x = p.x * dense + l * 13.7 + (alive ? (pointer.x - wide / 2) * 0.05 * near * dense : 0), id = floor(x);
        float3 wood = lerp(float3(0.42, 0.024, 0.014), float3(0.006, 0.001, 0.002), pow(near, 0.65));
        float tree = 0;
        for (int k = -1; k <= 1; k++) {
            float seed = hash(float2(id + k, l + 3)), lean = (hash(float2(id + k, l + 8)) - 0.5) * 0.35;
            float up = p.y - shore, at = id + k + 0.5 + 0.55 * (seed - 0.5) + lean * up * dense * 0.12;
            float thick = (0.055 + 0.065 * seed) * (1.25 - 0.65 * up) + 0.05 * exp(-up * 22);
            tree = max(tree, smoothstep(0.02 * dense / 10, -0.02 * dense / 10, abs(x - at) - thick));
            // Branches that point up and outwards.
            for (int b = 0; b < 4; b++) {
                float root = 0.30 + 0.14 * b + 0.10 * hash(float2(id + k, b + l * 7)), side = (b + (int)(seed * 9)) % 2 ? 1 : -1;
                float out_ = (x - at) * side;
                float d = abs(up - root - out_ * (0.40 + 0.4 * seed) * (1 / dense) * 2.2 - 0.012 * noise(float2(out_ * 5, b))) * dense;
                tree = max(tree, smoothstep(0.045, 0.015, d - 0.03 * (1 - out_)) * step(0, out_) * step(out_, 0.75));
            }
        }
        // Needles hang in the top of the picture.
        tree = max(tree, smoothstep(0.50, 0.60, clouds(float2(x * 0.9, p.y * 7), 5) + (p.y - 0.96) * 1.1 - 0.1 * (1 - near)));
        tree = max(tree, smoothstep(0.004, -0.004, p.y - shore - 0.012 - 0.03 * near * clouds(float2(x * 2.2, l), 4)));
        color = lerp(color, wood, tree);
        float fog = exp(-max(p.y - shore, 0) * lerp(6, 11, near)) * (0.55 + 0.6 * clouds(float2(p.x * 2.2 + time * 0.02 * (1 + l), p.y * 6 + l * 3), 4));
        color = lerp(color, float3(0.85, 0.085, 0.040), saturate(fog) * 0.40 * (1 - near * 0.75));
    }
    // The car at the edge of the water, with its lights on.
    float2 q = (p - float2(wide * 0.36, shore + 0.003)) / 0.40;
    float d = coupe(q);
    float beam = q.x > 0.49 ? smoothstep(0.17 * (q.x - 0.42) + 0.02, 0.0, abs(q.y - 0.105 + 0.05 * (q.x - 0.49))) * exp(-(q.x - 0.49) * 1.5) : 0;
    color += float3(1.5, 0.80, 0.55) * beam * (0.40 + 0.35 * clouds(float2(p.x * 6 - time * 0.06, p.y * 9), 4));
    color = lerp(color, float3(0.010, 0.002, 0.003), smoothstep(0.006, -0.002, d));
    color += float3(0.95, 0.11, 0.05) * smoothstep(0.014, 0.0, abs(d + 0.006)) * step(0.10, q.y) * 0.55 * step(abs(q.x), 0.49); // light along the roof
    float glass_ = max(max(q.y - 0.222, 0.155 - q.y), abs(q.x + 0.07) - 0.20 + (q.y - 0.15) * 1.3);
    color = lerp(color, float3(0.16, 0.014, 0.012), smoothstep(0.004, -0.004, glass_));
    color += float3(2.6, 0.12, 0.05) * smoothstep(0.008, 0.0, abs(q.y - 0.122)) * smoothstep(0.035, 0.0, abs(q.x + 0.478)) * (1 + 1.5 * alive * exp(-since * 2.2));
    color += float3(1.8, 0.09, 0.04) * exp(-length(q - float2(-0.49, 0.12)) * 13) * (0.5 + 1.2 * alive * exp(-since * 2.2));
    color += float3(2.3, 1.7, 1.2) * exp(-length((q - float2(0.485, 0.105)) * float2(1, 2)) * 42);
    return color;
}

float3 redforest(float2 p, float wide) {
    const float shore = 0.27;
    float3 color;
    if (p.y > shore) color = redwood(p, wide, false);
    else {
        float down = shore - p.y;
        float wave = (noise(float2(p.x * 9 + time * 0.15, down * 95 / (0.3 + down * 3) - time * 0.7)) - 0.5) * (0.010 + 0.05 * down) + ring(p) * 0.012;
        color = redwood(float2(p.x + wave, shore + down * 1.05 + wave * 0.6), wide, true) * (0.72 - 0.9 * down) * float3(0.95, 0.80, 0.85);
        color += float3(0.5, 0.05, 0.03) * smoothstep(0.004, 0, down) * 0.4;
    }
    // Glowing ash that rises.
    for (int k = 0; k < 2; k++) {
        float2 grid = p * (k ? 15 : 8) + float2(0.5 * sin(time * 0.3 + p.y * 4), -time * (k ? 0.30 : 0.22)), cell = floor(grid);
        float2 in_ = frac(grid) - 0.5 - 0.7 * (float2(hash(cell + k), hash(cell + 5)) - 0.5);
        color += float3(2.2, 0.50, 0.12) * exp(-dot(in_, in_) * (k ? 700 : 900)) * step(0.62, hash(cell + 11)) * (0.6 + 0.4 * sin(time * 2 + cell.x * 3));
    }
    return color;
}

// ---------- Drömträdet ----------

float3 dreamland(float2 p, float wide) {
    float2 moon = p - float2(wide * 0.22, 0.80);
    float3 color = lerp(float3(0.16, 0.09, 0.34), float3(0.010, 0.014, 0.065), smoothstep(0.25, 0.95, p.y));
    float band = exp(-pow((turned(p - float2(wide * 0.5, 0.75), -0.45).y) * 4.2, 2));
    color += float3(0.26, 0.15, 0.42) * band * clouds(p * 4 + 5, 5) * 0.9;
    color += (stars(p) + 0.7 * stars(p * 1.9 + 3) * (0.4 + band)) * float3(0.95, 0.9, 1.15) * smoothstep(0.22, 0.5, p.y);
    color += float3(0.55, 0.52, 0.85) * (smoothstep(0.0470, 0.0455, length(moon)) * (0.9 + 0.5 * clouds(moon * 30, 3)) * 1.6 + exp(-length(moon) * 9) * 0.35);
    // Streaks of light that fall.
    for (int s = 0; s < 4; s++) {
        float run = time * 0.11 + s * 0.27, n = floor(run), t = frac(run);
        float2 from = float2(wide * (0.25 + 0.95 * hash(float2(n, s))), 1.05), way = normalize(float2(-1, -0.52));
        float2 d = p - from - way * t * 1.9;
        float along = dot(d, -way), off = abs(dot(d, float2(-way.y, way.x)));
        color += float3(0.75, 0.80, 1.3) * smoothstep(0.0022, 0, off) * step(0, along) * exp(-along * 8) * smoothstep(0.55, 0.30, t) * smoothstep(0, 0.05, t) * 1.5;
    }
    // Hills far away.
    for (int h = 0; h < 2; h++) {
        float edge = 0.30 - 0.045 * h + 0.085 * (clouds(float2(p.x * (1.3 + h) + h * 5, 2), 4) - 0.45);
        color = lerp(color, lerp(float3(0.10, 0.07, 0.24), float3(0.045, 0.035, 0.13), h), smoothstep(0.003, -0.003, p.y - edge));
    }
    // The meadow, higher in the middle, where the tree stands.
    float2 root = float2(wide * 0.60, 0.285);
    float ground = 0.16 + 0.125 * exp(-pow((p.x - root.x) * 1.55, 2)) + 0.012 * sin(p.x * 5);
    float glow_ = 0.75 + 0.25 * sin(time * 0.5);
    if (p.y < ground) {
        float down = ground - p.y;
        color = lerp(float3(0.030, 0.060, 0.17), float3(0.005, 0.012, 0.045), saturate(down * 5));
        color += float3(0.55, 0.16, 0.42) * exp(-length((p - root) * float2(1, 3.0)) * 4.5) * 0.45;
    }
    // Flowers in rows, larger the nearer they are.
    for (int r = 0; r < 9; r++) {
        float near = r / 8.0, line_ = lerp(0.0, 0.31, pow(near, 1.6)), big = lerp(0.006, 0.030, near * near);
        float x = p.x / (big * 2.1) + r * 3.7, id = floor(x), seed = hash(float2(id, r)), kind = hash(float2(id, r + 20));
        float cx = (id + 0.5 + 0.16 * (seed - 0.5) - r * 3.7) * big * 2.1 + 0.08 * big * sin(time * 0.8 + id + r);
        float gx = 0.16 + 0.125 * exp(-pow((cx - root.x) * 1.55, 2)) + 0.012 * sin(cx * 5);
        float2 at = float2(cx, gx - line_ + big * (0.4 + 1.2 * kind)), d = (p - at) / big;
        d.y *= 1.25;
        float l = length(d), turn = atan2(d.y, d.x), leaf = 0.55 + 0.28 * abs(cos(turn * 2.5 + seed * 6));
        float lit = glow_ * (0.8 + 0.4 * sin(time * 0.9 + seed * 30)) + 2.2 * alive * exp(-length(at - pointer) * 9) + 1.6 * max(ring(at), 0);
        float3 tint = lerp(float3(0.10, 0.45, 1.55), float3(0.45, 0.85, 1.7), kind);
        float stem = smoothstep(0.09, 0.03, abs(d.x)) * step(d.y, 0) * step(-2.2, d.y);
        color = lerp(color, float3(0.008, 0.040, 0.065), stem * 0.7);
        color = lerp(color, tint * (0.28 + 0.60 * (1 - l) + 0.15 * lit), smoothstep(leaf + 0.08, leaf - 0.08, l) * 0.95);
        color += tint * exp(-l * 2.1) * 0.30 * lit * step(l, 3) + float3(1.2, 1.1, 0.7) * exp(-l * l * 40) * 0.5;
    }
    // The trunk with its boughs, and a crown of soft lumps.
    float2 q = p - root;
    float bend = 0.030 * sin(q.y * 9) * saturate(q.y * 4), tall = 0.34;
    float trunk = abs(q.x - bend) - lerp(0.030, 0.010, saturate(q.y / tall)) - 0.05 * exp(-max(q.y + 0.02, 0) * 34);
    trunk = max(trunk, max(-0.04 - q.y, q.y - tall));
    for (int b = 0; b < 7; b++) {
        float y = 0.13 + 0.030 * b, side = b % 2 ? 1 : -1;
        float2 a = float2(0.030 * sin(y * 9), y), e = a + float2(side * (0.23 - 0.018 * b), 0.10 + 0.022 * b);
        trunk = min(trunk, stroke(q + float2(0, 0.03 * sin(saturate(abs(q.x) / 0.2) * PI)), a, e) - 0.0065 + 0.0006 * b);
    }
    float3 bark = lerp(float3(0.035, 0.014, 0.040), float3(0.20, 0.075, 0.15), smoothstep(0.02, -0.02, q.x - bend + 0.01) * (0.5 + 0.5 * noise(float2(q.x * 170, q.y * 22))));
    color = lerp(color, bark, smoothstep(0.0015, -0.0015, trunk));
    float wind = 0.006 * sin(time * 0.7 + p.y * 6);
    for (int c = 0; c < 26; c++) {
        float a = hash(float2(c, 1.7)), b = hash(float2(c, 4.9)), turn = c * 2.399, far = sqrt((c + 0.5) / 26.0);
        float2 at = float2(cos(turn) * far * 0.315, 0.335 + sin(turn) * far * 0.165) + float2(wind * (1 + a), 0);
        at.y -= 0.10 * at.x * at.x * 6;
        float r = 0.070 + 0.050 * b;
        float2 d = q - at;
        float rough = (clouds(d * 26 + c * 5, 4) - 0.47) * 0.075;
        float l = length(d * float2(0.88, 1.15)) - r + rough;
        float up = saturate(0.5 + dot(d, float2(-0.35, 0.94)) / r * 0.55 + rough * 5);
        float3 tint = lerp(float3(0.30, 0.045, 0.25), float3(1.45, 0.55, 0.95), up * up);
        tint = lerp(tint, float3(1.8, 1.05, 1.35), pow(up, 7) * 0.8);
        color = lerp(color, tint * (0.60 + 0.30 * glow_), smoothstep(0.006, -0.010, l));
    }
    color += float3(0.75, 0.20, 0.50) * exp(-length((q - float2(0, 0.33)) * float2(0.8, 1.2)) * 5.5) * 0.30;
    // Petals.
    for (int k = 0; k < 3; k++) {
        float size_ = 9 + 6 * k;
        float2 grid = p * size_ + float2(time * (0.55 + 0.1 * k) + 0.7 * sin(time * 0.5 + p.y * 5 + k), time * (0.60 - 0.1 * k)), cell = floor(grid);
        float seed = hash(cell + k * 7);
        float2 in_ = turned(frac(grid) - 0.5 - 0.5 * (float2(hash(cell + 1), hash(cell + 8)) - 0.5), time * (seed - 0.5) * 4 + seed * 9);
        color = lerp(color, float3(1.5, 0.62, 1.0) * (0.6 + 0.6 * seed), smoothstep(0.02, 0.0, oval(in_, float2(0.085, 0.040 + 0.02 * sin(time * 2 + seed * 30)))) * step(0.72, seed) * 0.9);
    }
    return color;
}

// ---------- Band ----------

/// Broad ribbons that twist: each lies between two waves, and shows its back where they have changed places.
float3 ribbons(float2 p, float wide, float3 low, float3 mid_, float3 high, float3 back, float seed, float moves) {
    float2 c = p - float2(wide / 2, 0.5);
    c = turned(c, 0.35 * sin(seed * 2.3) + 0.12);
    float3 color = back * (0.5 + 0.9 * exp(-dot(c, c) * 1.6));
    float pull = alive * 0.05 * exp(-dot(p - pointer, p - pointer) * 14);
    for (int i = 0; i < 9; i++) {
        float t = moves * (0.045 + 0.008 * i), x = c.x * (1.15 + 0.12 * sin(i * 1.7 + seed)) + i * 0.37 + seed * 3.1;
        float mid = (i - 4) * 0.115 + 0.11 * sin(x * 1.4 + i * 0.8 + t * 2) + 0.05 * sin(x * 2.7 - t * 3);
        float turn = x * 2.1 + i * 1.05 + t * 4 + seed;
        float half_ = 0.155 * cos(turn), face = sign(half_), slope = sin(turn);
        float off = c.y - mid - pull, d = abs(off) - abs(half_);
        color *= 1 - 0.55 * exp(-max(d, 0) * 22) * step(0, d);
        float v = off / max(abs(half_), 0.004); // -1 to 1 over the ribbon
        float light_ = 0.5 + 0.5 * slope * face * (0.75 + 0.25 * v);
        float3 tint = lerp(low, mid_, smoothstep(0.05, 0.6, light_));
        tint = lerp(tint, high, smoothstep(0.62, 1.0, light_));
        tint *= face > 0 ? 1.0 : 0.50;
        float lines = 0.5 + 0.5 * cos(v * 26 * PI);
        tint *= 0.80 + 0.28 * lines * smoothstep(0.02, 0.10, abs(half_));
        tint += high * exp(-abs(abs(v) - 0.97) * 40) * 0.45 * light_ + high * pow(saturate(light_), 18) * 0.5;
        color = lerp(color, tint, smoothstep(0.0012, -0.0012, d));
    }
    return color + max(ring(p), 0) * high * 0.15;
}

// ---------- Flytande guld ----------

float2 melt(float2 p) {
    float2 q = p * 1.35 + float2(0, time * 0.010);
    float2 a = float2(clouds(q + float2(time * 0.016, 1.7), 4), clouds(q + float2(5.2, 1.3 - time * 0.013), 4)) - 0.47;
    float2 b = float2(clouds(q + 3.4 * a + float2(1.7, 9.2), 4), clouds(q + 3.4 * a + float2(8.3, 2.8 + time * 0.018), 4)) - 0.47;
    float h = clouds(q + 3.1 * b, 4);
    float2 to = p - pointer;
    h += alive * 0.05 * exp(-dot(to, to) * 40) + ring(p) * 0.03;
    return float2(h, length(b));
}

float3 gold(float2 p, float wide) {
    const float e = 0.0022;
    float2 m = melt(p);
    float2 slope = float2(melt(p + float2(e, 0)).x - m.x, melt(p + float2(0, e)).x - m.x) / e;
    float3 n = normalize(float3(-slope * 0.85, 1));
    float vein = smoothstep(0.45, 0.50, m.x) * smoothstep(0.585, 0.535, m.x), milk = smoothstep(0.585, 0.64, m.x);
    float3 v = reflect(float3(0, 0, -1), n);
    float lamp = smoothstep(0.16, 0.0, abs(v.y - 0.50 - 0.2 * v.x)) + 0.7 * smoothstep(0.10, 0.0, abs(v.x + 0.55 + 0.2 * v.y)) + 0.35 * smoothstep(0.2, 0.0, abs(v.x - 0.6));
    float sky = saturate(0.5 + 0.5 * v.y);
    float3 black = float3(0.0035, 0.0035, 0.0045) + 0.05 * lamp * float3(0.8, 0.85, 1.0);
    float3 metal_ = float3(0.62, 0.33, 0.075) * (0.10 + 1.05 * sky * sky) + float3(2.0, 1.35, 0.55) * lamp * 0.85;
    float3 cream = float3(0.62, 0.57, 0.50) * (0.25 + 0.95 * sky) + 0.55 * lamp;
    float3 color = lerp(black, metal_, vein);
    color = lerp(color, cream, milk);
    // Fine flakes of gold where the black begins.
    float2 grid = (p + 0.02 * float2(m.y, m.x)) * 170, cell = floor(grid);
    float flake = step(0.90, hash(cell)) * smoothstep(0.36, 0.45, m.x) * (1 - vein) * (1 - milk);
    color += float3(1.7, 1.05, 0.35) * flake * smoothstep(0.42, 0.1, length(frac(grid) - 0.5)) * (0.25 + 0.75 * pow(0.5 + 0.5 * sin(time * (0.8 + hash(cell + 3)) + hash(cell + 7) * 60), 6));
    return color;
}

// ---------- Splittrad ring ----------

float3 shattered(float2 p, float wide) {
    float2 d = p - float2(wide / 2, 0.5) - 0.012 * float2(sin(time * 0.31), cos(time * 0.23));
    d = turned(d, 0.22);
    d.y *= 1.06;
    float r = length(d), turn = atan2(d.y, d.x) + time * 0.018;
    float hitwave = alive * exp(-since * 1.1) * sin(min(since * 5, PI * 0.5));
    float3 cold = float3(0.55, 0.78, 1.35), color = float3(0.0015, 0.002, 0.005);
    color += stars(p * 0.9) * 0.35 + float3(0.020, 0.030, 0.065) * clouds(p * 2.4 + time * 0.01, 5) * smoothstep(0.9, 0.2, r);
    float beat = 0.85 + 0.15 * sin(time * 0.9);
    // The pieces lie in rings of their own, and those that came loose have drifted away.
    for (int l = 0; l < 4; l++) {
        float many = 46 - 7 * l, a = turn / (2 * PI) * many + l * 3.3 + 0.25 * sin(r * 40 + l), id = floor(a);
        for (int k = -1; k <= 1; k++) {
            float n = id + k - many * floor((id + k) / many);
            float seed = hash(float2(n, l + 2)), other = hash(float2(n, l + 31));
            float loose = pow(seed, 4) * (l + 1) * 0.10 + hitwave * (0.02 + 0.09 * other);
            float at = 0.285 + (l - 1.2) * 0.013 + loose + 0.004 * sin(time * 0.6 + seed * 40);
            float2 q = float2((a - (id + k + 0.5)) / many * 2 * PI * at, r - at);
            q = turned(q, (seed - 0.5) * (2.0 + 22 * loose) + time * 0.10 * (other - 0.5) * min(loose * 60, 1));
            // A splinter with four uneven sides.
            float2 s = float2(0.010 + 0.014 * other, 0.004 + 0.008 * hash(float2(n, l + 77)));
            float shape = max(abs(q.x + q.y * (other - 0.5) * 1.6) - s.x, abs(q.y - q.x * (seed - 0.5) * 0.9) - s.y);
            float lit = (0.35 + 0.9 * other) * beat;
            float inside = smoothstep(0.0011, -0.0007, shape);
            color = lerp(color, cold * (0.10 + 0.22 * lit * saturate(0.5 + q.y / s.y * 0.5)), inside * 0.93);
            color += (cold + 0.5) * smoothstep(0.0017, 0.0, abs(shape)) * lit * 1.15;
        }
    }
    float ring_ = abs(r - 0.283);
    color += cold * (exp(-ring_ * 26) * 0.34 + exp(-ring_ * 7.5) * 0.11) * beat * (0.7 + 0.6 * noise(float2(turn * 3, time * 0.3)));
    color += float3(1.3, 1.4, 1.7) * exp(-ring_ * ring_ * 90000) * (0.35 + 0.65 * noise(float2(turn * 9, time * 0.2))) * beat;
    // Splinters as fine as dust, thrown outwards.
    for (int g = 0; g < 3; g++) {
        float2 polar_ = float2(turn / (2 * PI) * (60 + 40 * g), log(max(r, 0.02)) * (11 + 6 * g) - time * (0.05 + 0.02 * g) - hitwave * 1.5), cell = floor(polar_);
        float seed = hash(float2(cell.x - (60 + 40 * g) * floor(cell.x / (60 + 40 * g)), cell.y) + g * 9);
        float2 in_ = frac(polar_) - 0.5 - 0.5 * (float2(hash(cell + 4), hash(cell + 6)) - 0.5);
        color += (cold + 0.2) * step(0.80, seed) * smoothstep(0.13, 0.02, abs(in_.x) + abs(in_.y) * 1.3) * exp(-abs(r - 0.31) * 6.5) * (0.4 + 0.6 * sin(time * 1.7 + seed * 80)) * 0.9;
    }
    float mirror = exp(-pow(d.y * 34, 2)) * exp(-abs(d.x) * 2.1); // a thin flare through the middle of the sides
    return color + cold * mirror * 0.05;
}

// ---------- Svärdet ----------

float3 blade(float2 p, float wide) {
    float smoke = clouds(p * float2(1.6, 2.4) + float2(-time * 0.020, clouds(p * 2 + time * 0.012, 4) * 1.5), 5);
    float2 sun = p - float2(wide * 0.64, 0.56);
    float3 color = float3(0.006, 0.006, 0.008) + 0.055 * smoothstep(0.35, 0.85, smoke);
    float disc = length(sun);
    color = lerp(color, float3(0.80, 0.022, 0.016) * (0.62 + 0.75 * smoke), smoothstep(0.2712, 0.2695, disc));
    color += float3(0.55, 0.018, 0.012) * exp(-max(disc - 0.27, 0) * 7) * 0.40 * step(0.27, disc);
    color = lerp(color, 0.05 * smoke, smoothstep(0.46, 0.72, clouds(p * float2(2.2, 6) + float2(time * 0.03, 4), 5)) * smoothstep(0.60, 0.25, p.y) * 0.85);
    // Along the sword: x from the end of the handle to the point.
    float2 q = turned(p - float2(wide * 0.5, 0.5), -0.50 + 0.006 * sin(time * 0.4));
    q.x += 0.02;
    q.y -= 0.085 * q.x * q.x - 0.02; // the bend
    const float guard_ = -0.40, tip = 0.82;
    float u = (q.x - guard_) / (tip - guard_), high = 0.0240 - 0.0050 * u;
    float top = high, low = -high;
    float point_ = saturate((q.x - tip + 0.065) / 0.065);
    low = lerp(low, high, point_ * point_);
    float d = max(max(q.y - top, low - q.y), max(guard_ - q.x, q.x - tip));
    color *= 1 - 0.5 * exp(-max(d, 0) * 30);
    if (d < 0.002) {
        float v = saturate((q.y - low) / max(top - low, 0.001)); // 0 at the edge, 1 at the back
        float wave = 0.30 + 0.055 * sin(q.x * 62) + 0.030 * sin(q.x * 151 + 1) + 0.03 * noise(float2(q.x * 80, 3));
        float3 steel = lerp(float3(0.60, 0.63, 0.68), float3(0.085, 0.090, 0.105), smoothstep(wave - 0.05, wave + 0.06, v));
        steel = lerp(steel, float3(0.40, 0.42, 0.47), smoothstep(0.66, 0.69, v)); // the ridge
        steel = lerp(steel, 0.030, smoothstep(0.75, 0.79, v) * smoothstep(0.93, 0.89, v) * step(u, 0.80));
        steel *= 0.75 + 0.45 * noise(float2(q.x * 3.5 + 1, 2)) + 0.05 * noise(q * float2(900, 40));
        steel += float3(0.45, 0.010, 0.008) * smoothstep(0.30, 0.10, abs(length(sun) - 0.10)) * 0.30;
        // The glint runs to the point.
        float run = frac(time * 0.10) * 1.9 - 0.2, glint = exp(-pow((u - run - 0.03 * (v - 0.5)) * 26, 2));
        glint += 1.6 * alive * exp(-since * 2.5) * exp(-pow((u - since * 1.1) * 12, 2));
        steel += glint * (1.2 + 1.2 * (1 - v));
        color = lerp(color, steel, smoothstep(0.0012, -0.0008, d));
    }
    float end = exp(-pow((frac(time * 0.10) * 1.9 - 1.22) * 9, 2)); // and shines there
    float2 s = q - float2(tip - 0.02, high * 0.6);
    color += end * (exp(-length(s) * 26) * 0.9 + 0.0016 / (abs(s.x) + 0.004) * exp(-abs(s.y) * 190) + 0.0016 / (abs(s.y) + 0.004) * exp(-abs(s.x) * 190));
    // Guard and handle.
    float guard = max(abs(q.x - guard_ + 0.004) - 0.0075, abs(q.y) - 0.056);
    float hilt = max(max(q.x - guard_, guard_ - 0.36 - q.x), abs(q.y) - 0.0215 + 0.003 * sin((q.x - guard_) / 0.36 * PI));
    float2 wrap = float2((q.x - guard_) / 0.0345, q.y / 0.0215);
    float cross_ = abs(frac(wrap.x) - 0.5) * 2 - abs(wrap.y);
    float3 cloth = lerp(float3(0.085, 0.080, 0.075), float3(0.016, 0.015, 0.018), smoothstep(-0.10, 0.10, cross_)) * (0.6 + 0.7 * (1 - wrap.y * wrap.y)) * (0.8 + 0.4 * noise(q * 420));
    color = lerp(color, cloth, smoothstep(0.0012, -0.0008, hilt));
    color = lerp(color, float3(0.15, 0.105, 0.050) * (0.5 + 1.6 * exp(-abs(q.y - 0.025) * 60)), smoothstep(0.0012, -0.0008, guard));
    float collar = max(max(guard_ - q.x, q.x - guard_ - 0.028), abs(q.y) - 0.0265);
    color = lerp(color, float3(0.30, 0.20, 0.085) * (0.5 + 0.9 * saturate(0.5 + q.y * 30)), smoothstep(0.0012, -0.0008, collar));
    // Red leaves in the wind.
    for (int k = 0; k < 3; k++) {
        float size_ = 5.5 + 4 * k;
        float2 grid = p * size_ + float2(-time * (0.75 - 0.12 * k) - flow.z, time * 0.32 + 0.5 * sin(time * 0.6 + p.x * 4 + k)), cell = floor(grid);
        float seed = hash(cell + k * 5);
        float2 in_ = turned(frac(grid) - 0.5 - 0.45 * (float2(hash(cell + 2), hash(cell + 7)) - 0.5), time * (seed - 0.3) * 3 + seed * 11);
        float leaf = oval(in_, float2(0.11, 0.030 + 0.020 * abs(sin(time * 1.4 + seed * 20))));
        color = lerp(color, float3(0.95, 0.040, 0.030) * (0.35 + 0.7 * seed) * (1 + 5 * in_.y), smoothstep(0.025, -0.01, leaf) * step(0.70, seed));
    }
    return color;
}

// ---------- Skuggan ----------

/// Somebody in a hood, without a face. Negative inside.
float2 hood(float2 q) {
    float outer = oval(q - float2(0.006 * sin(q.y * 14), 0.115), float2(0.152, 0.205));
    outer = blend(outer, oval(q - float2(0.020, 0.29), float2(0.065, 0.075)), 0.06); // the top falls back
    float neck = oval(q - float2(0, -0.10), float2(0.170, 0.150));
    float arms = oval(q - float2(0, -0.48), float2(0.415, 0.375));
    float body = blend(blend(outer, neck, 0.07), arms, 0.10);
    float face = oval(q - float2(0, 0.085), float2(0.096, 0.150));
    return float2(body, face);
}

float3 shadow_(float2 p, float wide) {
    float2 q = p - float2(wide * 0.5, 0.50 + 0.004 * sin(time * 0.8));
    float breath = 1 + 0.006 * sin(time * 0.8);
    q /= 1.12 * breath;
    float drift = clouds(p * 1.7 + float2(time * 0.018, -time * 0.028), 4);
    float smoke = clouds(p * float2(2.1, 1.6) + 1.9 * drift + float2(0, -time * 0.045), 6);
    float glow_ = 0.85 + 0.15 * sin(time * 0.5) + 0.8 * alive * exp(-since * 1.6);
    float2 b = q - float2(0, 0.10);
    float3 color = float3(0.0035, 0.0012, 0.0025) + float3(0.62, 0.016, 0.020) * exp(-dot(b, b) * 4.2) * (0.12 + 1.25 * smoothstep(0.35, 0.80, smoke)) * glow_;
    color += float3(0.95, 0.10, 0.06) * pow(saturate(smoke * 1.25 - 0.28), 4) * exp(-dot(b, b) * 3) * 1.1;
    float2 h = hood(q);
    h.x = min(h.x, 0.02); // far outside the light would be too much for the numbers
    const float2 e = float2(0.004, 0);
    float2 n = normalize(float2(hood(q + e.xy).x - hood(q - e.xy).x, hood(q + e.yx).x - hood(q - e.yx).x) + 1e-5);
    float inside = smoothstep(0.0015, -0.0015, h.x);
    // Folds in the cloth, only seen where the light comes from behind.
    float fold = 0.5 + 0.5 * sin(q.x * 46 + 9 * clouds(q * float2(5, 2.2) + 3, 4) + q.y * 6);
    float3 cloth = float3(0.0045, 0.0030, 0.0040) + float3(0.20, 0.012, 0.012) * pow(fold, 5) * exp(h.x * 11) * 0.55;
    float left = saturate(0.35 - 0.75 * n.x + 0.35 * n.y), right = saturate(0.25 + 0.85 * n.x + 0.2 * n.y);
    cloth += (float3(2.3, 0.13, 0.085) * left * exp(h.x * 105) * 1.35 + float3(0.95, 0.05, 0.05) * right * exp(h.x * 150)) * glow_;
    cloth += float3(0.55, 0.026, 0.022) * left * exp(h.x * 26) * 0.35 * glow_;
    // The opening: only black, with an edge that catches the light.
    float in_ = smoothstep(0.0025, -0.0025, h.y);
    cloth = lerp(cloth, float3(0.0008, 0.0004, 0.0008), in_);
    cloth += float3(1.5, 0.085, 0.06) * exp(-abs(h.y) * 210) * saturate(0.45 - q.x * 5) * step(-0.07, q.y) * 0.65 * glow_;
    // Two lights that follow the pointer, and go out for a moment now and then.
    float2 gaze = alive > 0 ? clamp((pointer - p + q) * 0.0, -0.01, 0.01) + clamp((pointer - float2(wide * 0.5, 0.6)) * 0.035, -0.014, 0.014) : 0;
    float blink = smoothstep(0.0, 0.015, abs(frac(time * 0.13) - 0.5));
    float2 a = q - float2(0, 0.105) - gaze;
    a.x = abs(a.x) - 0.036;
    a = turned(a, 0.22);
    float lamp = length(a * float2(1, 3.2 / max(blink, 0.08)));
    cloth += (float3(3.2, 0.45, 0.28) * smoothstep(0.0125, 0.0070, lamp) + float3(1.5, 0.06, 0.04) * exp(-length(a) * 62) * blink * 0.75) * glow_;
    color = lerp(color, cloth, inside);
    // Smoke in front, at the bottom.
    color += float3(0.42, 0.016, 0.018) * smoothstep(0.42, 0.85, clouds(p * float2(1.5, 2.4) + float2(-time * 0.03, drift * 2), 5)) * smoothstep(0.42, 0.0, p.y) * 0.8;
    for (int k = 0; k < 2; k++) {
        float2 grid = p * (k ? 17 : 10) + float2(0.6 * sin(time * 0.4 + p.y * 5), -time * (k ? 0.5 : 0.35)), cell = floor(grid);
        float2 s = frac(grid) - 0.5 - 0.6 * (float2(hash(cell + k), hash(cell + 3)) - 0.5);
        color += float3(2.4, 0.40, 0.12) * exp(-dot(s, s) * 800) * step(0.74, hash(cell + 13)) * (0.5 + 0.5 * sin(time * 2.4 + cell.y * 5));
    }
    return color;
}

// ---------- Veck ----------

/// Sheets of dark cloth lying over each other, each with a thin light on its edge.
float3 folds(float2 p, float wide) {
    float3 color = float3(0.016, 0.015, 0.034);
    for (int i = 0; i < 4; i++) {
        float k = i / 3.0, slow = time * 0.035 + i * 1.3, seed = hash(float2(i, 3));
        // The edge goes from the top to the bottom in a long S, each its own, and breathes slowly.
        float y = p.y + 0.04 * sin(slow);
        float edge = wide * (0.05 + 0.30 * i) - 0.75 + (0.9 + 0.5 * seed) * y + (0.20 + 0.18 * seed) * sin(y * (2.2 + 1.6 * seed) + i * 1.9 + 0.25 * sin(slow * 0.7));
        float d = p.x - edge;
        color *= 1 - 0.55 * exp(min(d, 0) * 9) * step(d, 0); // the sheet casts a shadow on the one under it
        float3 tint = lerp(float3(0.075, 0.066, 0.16), float3(0.17, 0.15, 0.36), k);
        float light = smoothstep(-0.3, 1.3, y * 0.7 + p.x / wide * 0.6); // from the upper right
        float3 sheet = tint * (0.18 + 0.82 * exp(-d * 3.2)) * (0.35 + 0.85 * light) + float3(0.10, 0.10, 0.22) * exp(-d * 18) * 0.5;
        color = lerp(color, sheet, smoothstep(-0.0012, 0.0012, d));
        color += float3(0.40, 0.40, 0.95) * (exp(-abs(d) * 1100) * 0.75 + exp(-abs(d) * 160) * 0.06) * (0.55 + 0.45 * y);
    }
    // The cloth shines where a hand has stroked it.
    return color * (1 + saturate(flow.z) * 1.4) + float3(0.10, 0.10, 0.26) * saturate(flow.z) * 0.5;
}

// ---------- Dalen ----------

/// Soft mountains on both sides of a valley, with a warm haze deep in it.
float3 valley(float2 p, float wide) {
    float2 sun = float2(wide * 0.64, 0.30);
    float3 color = lerp(float3(0.60, 0.46, 0.95), float3(0.34, 0.26, 0.78), smoothstep(0.3, 1.0, p.y));
    float2 glow = (p - sun) * float2(0.7, 1.5);
    color += float3(1.10, 0.36, 0.42) * exp(-length(glow) * 2.6) * 0.95;
    for (int i = 0; i < 8; i++) {
        float k = i / 7.0, x = p.x - wide * (0.52 + 0.04 * sin(i * 2.1));
        float lean = x < 0 ? 1.15 : 0.85; // the left side is steeper
        float top = 0.50 - 0.46 * k + (0.25 + 0.60 * k) * pow(abs(x) * lean, 1.2)
            + (0.06 + 0.12 * k) * (clouds(float2(x * (1.6 + 2.2 * k) + i * 7.3 + time * 0.003 * (1 + k), i * 3.1), 4) - 0.5);
        float below = top - p.y;
        float3 far_ = lerp(float3(0.85, 0.42, 0.80), float3(0.72, 0.38, 0.88), saturate(p.x / wide));
        float3 near = float3(0.11, 0.035, 0.30);
        float3 rock = lerp(far_, near, pow(k, 0.8));
        rock += float3(0.95, 0.30, 0.45) * exp(-length(glow) * 3.0) * (1 - k) * 0.9; // the haze lights the far ones
        rock *= 0.55 + 0.45 * exp(-max(below, 0) * (2 + 5 * k)); // lighter along the ridge
        color = lerp(color, rock, smoothstep(-0.0015, 0.0015, below));
    }
    // A hand through the valley stirs up a warm haze.
    return color + float3(0.55, 0.22, 0.40) * saturate(flow.z) * 0.6;
}

// ---------- still pictures: `time` says which one of the family ----------

float3 hex(uint c) {
    float3 s = float3(c >> 16 & 255, c >> 8 & 255, c & 255) / 255.0;
    return -log(max(1 - pow(min(s, 0.985), 1.22), 0.0001)) / 1.55; // what becomes this colour at the end of `picture`
}

float3 stillRibbons(float2 p, float wide, int n) {
    const uint c[24] = {
        0x050506, 0x8a8a90, 0xffffff, 0x0c0c0e,  0x2a0208, 0xc01828, 0xff9a8a, 0x120206,  0x2c1502, 0xc07a18, 0xffe6a8, 0x0c0804,
        0x04142c, 0x1a6ad0, 0xb8ecff, 0x030812,  0x1c0834, 0x8a3cd8, 0xffc0f0, 0x0c0418,  0x02201c, 0x12a088, 0xd0ffe4, 0x02100e };
    return ribbons(p, wide, hex(c[n * 4]), hex(c[n * 4 + 1]), hex(c[n * 4 + 2]), hex(c[n * 4 + 3]), n * 1.37 + 0.6, n * 31.0);
}

/// Mountains behind mountains, with air between them.
float3 mountains(float2 p, float wide, int n) {
    const uint c[32] = { // the top of the sky, the sky at the ground, the sun, the nearest mountain
        0x1c2c5c, 0xff9e6e, 0xfff0d0, 0x140f22,  0x060a1e, 0x31508c, 0xf4f2e2, 0x03050c,  0x4a0d18, 0xff5a3c, 0xffe0a0, 0x160308,  0x7fb6dc, 0xf6e6d4, 0xffffff, 0x1d3c4c,
        0x0c2c30, 0x68c0a4, 0xf6ffdc, 0x04100f,  0x2c1a50, 0xf08cb4, 0xffe8e0, 0x120a24,  0xb8c2ca, 0xe8ebec, 0xffffff, 0x2a3136,  0x20140c, 0xe0a050, 0xfff2c8, 0x120a05 };
    float3 top = hex(c[n * 4]), low = hex(c[n * 4 + 1]), sun = hex(c[n * 4 + 2]), dark = hex(c[n * 4 + 3]);
    float3 color = lerp(low, top, smoothstep(0.30, 1.0, p.y));
    float2 at = float2(wide * (0.28 + 0.44 * frac(n * 0.618)), 0.62 + 0.12 * frac(n * 0.37)), d = p - at;
    float big = 0.052 + 0.055 * frac(n * 0.73 + 0.2);
    if (n == 1 || n == 4) color += (stars(p) + 0.6 * stars(p * 1.8 + 2)) * smoothstep(0.45, 0.8, p.y);
    float strip = smoothstep(0.50, 0.66, clouds(float2(p.x * 1.1 + n * 7, p.y * 7), 5)) * smoothstep(0.35, 0.55, p.y);
    color = lerp(color, lerp(low, sun, 0.35), strip * 0.38);
    color += (sun * exp(-length(d) * 5) * 0.28);
    color = lerp(color, sun * (n == 1 ? 0.75 + 0.4 * clouds(d * 34, 4) : 1.0), smoothstep(0.0012, -0.0012, length(d) - big));
    for (int l = 0; l < 7; l++) {
        float near = l / 6.0, x = p.x * lerp(1.1, 2.6, near) + l * 5.3 + n * 11.7;
        float ridge = 0, weight = 1, f = 1;
        for (int k = 0; k < 7; k++) { // sharp tops
            ridge += weight * (1 - abs(2 * noise(float2(x * f, l + k * 3.1)) - 1));
            weight *= 0.46;
            f *= 2.07;
        }
        float edge = lerp(0.60, 0.10, pow(near, 0.85)) + (ridge / 1.85 - 0.62) * lerp(0.34, 0.24, near);
        float under = edge - p.y;
        float3 rock = lerp(lerp(low, top, 0.35), dark, pow(near, 0.75));
        rock = lerp(rock, lerp(low, rock, 0.30), smoothstep(0.02, 0.24, under) * 0.55 * (1 - near)); // mist in the valleys
        rock += sun * 0.05 * (1 - near) * exp(-max(under, 0) * 50);
        if (n == 3 || n == 6) rock = lerp(rock, lerp(low, sun, 0.5), smoothstep(0.05, 0.0, under + 0.03 * (noise(float2(x * 24, p.y * 46)) - 0.5) - 0.012) * (1 - near) * 0.75); // snow
        float wood = l == 6 ? 0.014 * abs(frac(p.x * 46) - 0.5) * 2 * (0.4 + hash(float2(floor(p.x * 46), 4))) + 0.02 * abs(frac(p.x * 23 + 0.3) - 0.5) * hash(float2(floor(p.x * 23 + 0.3), 9)) : 0;
        color = lerp(color, rock, smoothstep(0.0012, -0.0012, -under - wood));
    }
    return color;
}

/// Sand with sharp crests, where one side lies in the light.
float3 dunes(float2 p, float wide, int n) {
    const uint c[16] = { 0x3c6aa0, 0xf4d6ac, 0xe8924c, 0x4c1c18,  0x0a1230, 0x3c5c98, 0x6c86b8, 0x060a18,  0x5c1030, 0xffa070, 0xf0583c, 0x2c0414,  0xcfdde4, 0xfdf6ec, 0xf4e8dc, 0x8c98a8 };
    float3 top = hex(c[n * 4]), low = hex(c[n * 4 + 1]), sand = hex(c[n * 4 + 2]), dark = hex(c[n * 4 + 3]);
    float3 color = lerp(low, top, smoothstep(0.52, 1.0, p.y));
    float2 sun = p - float2(wide * (0.72 - 0.13 * n), 0.74);
    color += low * exp(-length(sun) * 4) * 0.35;
    color = lerp(color, 1.0 + low, smoothstep(0.0012, -0.0012, length(sun) - 0.045));
    if (n == 1) color += stars(p) * 1.2;
    for (int l = 0; l < 6; l++) {
        float near = l / 5.0, x = p.x * lerp(1.9, 0.75, near) + l * 2.9 + n * 4.1;
        float edge = lerp(0.545, 0.16, near) + lerp(0.030, 0.150, near) * (sin(x * 2.1) + 0.45 * sin(x * 4.3 + 1.2 + l));
        float under = edge - p.y;
        float crest = 0.5 + 0.22 * sin(x * 2.1 + 0.8) + 0.5 * under * lerp(5, 1.8, near) * cos(x * 3.1 + l); // the line between light and shadow winds down the side
        float lit = smoothstep(-0.004, 0.012 + under * 0.2, frac(x * 0.334 + 0.24 * sin(under * 9 + l) + under * 0.9) - crest);
        float ripple = 0.5 + 0.5 * sin((p.y * 1.0 + 0.10 * sin(x * 3 + under * 8) + 0.02 * noise(p * 13)) * lerp(900, 330, near));
        float3 face = lerp(dark, sand, 0.20 + 0.80 * lit) * (0.90 + 0.16 * ripple * lit * near) * (0.96 + 0.08 * hash(floor(p * 900)));
        face = lerp(face, low, 0.62 * (1 - near) * (1 - near));
        face += low * 0.30 * exp(-max(under, 0) * 130) * lit;
        color = lerp(color, face, smoothstep(0.0010, -0.0010, -under));
    }
    return color;
}

/// The edge of a large globe with the light right behind it.
float3 limb(float2 p, float wide, int n) {
    const uint c[12] = { 0x2a7cff, 0xeaf6ff,  0xff4a1c, 0xfff0c8,  0x9a3cff, 0xffd8ff,  0x18d09c, 0xe8fff0,  0xffa020, 0xfffbe6,  0xff2c6c, 0xffe4ec };
    float3 tint = hex(c[n * 2]), hot = hex(c[n * 2 + 1]);
    float lean = (n % 3 - 1) * 0.35;
    float2 d = turned(p - float2(wide / 2, 0.5), lean) - float2(0, n % 2 ? -1.28 : -1.10);
    float big = n % 2 ? 1.22 : 1.12, r = length(d), off = r - big, turn = atan2(d.x, d.y);
    float at = 0.16 * (n - 2.5), spread = exp(-pow((turn - at) * 2.1, 2));
    float3 color = float3(0.0012, 0.0016, 0.0035) + stars(p * 1.1 + n) * 0.9 * step(0, off) + stars(p * 2.3 + n) * 0.4 * step(0, off);
    if (off > 0) {
        color += tint * (exp(-off * 34) * 1.25 + exp(-off * 8.5) * 0.30) * spread + tint * exp(-off * 60) * 0.10;
        color += hot * exp(-off * 260) * spread * 2.6;
    } else {
        // Places on the ball, so that the land is squeezed towards its edge as on a real planet.
        float lift = sqrt(max(big * big - r * r, 0)) / big;
        float2 map = float2(atan2(d.x / big, lift), asin(clamp(d.y / big, -1, 1))) * 9 + n * 5;
        float ground = clouds(map * 0.6, 6);
        color = float3(0.0012, 0.0016, 0.0035) + tint * exp(off * 17) * spread * 0.42 * (0.45 + 1.1 * ground);
        color += hot * exp(off * 190) * spread * 1.6;
        // Lights of towns: many small points where people live, along coasts and rivers, with a soft glow over the big ones.
        float land = smoothstep(0.46, 0.54, clouds(map * 0.32 + 11, 5));
        float people = land * smoothstep(0.36, 0.74, clouds(map * 1.3 + 3, 4));
        float lights = 0;
        for (int o = 0; o < 2; o++) {
            float2 g = map * (14 + 16 * o), cell = floor(g);
            float h = hash(cell + o * 17), size_ = 0.25 + 0.5 * hash(cell + 5);
            float2 f = frac(g) - 0.2 - 0.6 * float2(hash(cell + 7), hash(cell + 13));
            lights += step(1 - people * (0.9 - 0.3 * o), h) * exp(-dot(f, f) / (size_ * size_ * 0.02)) * (0.6 + 0.8 * hash(cell + 23)) * (1 - 0.45 * o);
        }
        float near = smoothstep(-0.005, -0.10, off) * (0.35 + 0.65 * lift);
        color += float3(1.15, 0.68, 0.28) * (lights * 0.75 + people * people * 0.14) * near;
    }
    float2 star = d - float2(sin(at), cos(at)) * big;
    color += hot * (0.0022 / (dot(star, star) + 0.0016) + 0.0020 / (abs(star.y) + 0.006) * exp(-abs(star.x) * 2.6) * 0.35) * 0.9;
    return color;
}

/// Colours that flow behind glass with flutes in it.
float3 fluted(float2 p, float wide, int n) {
    const uint c[20] = { 0xff6a3c, 0xff2c7c, 0x3c1c9c, 0x08040f,  0x1cc8ff, 0x2c4cff, 0x7c1cff, 0x03040f,  0xffc83c, 0xff6c1c, 0x9c1c2c, 0x0c0403,  0xd8ffe8, 0x1ca07c, 0x0c3c4c, 0x020808,  0xf4f4f6, 0x7c7c88, 0x26262c, 0x040405 };
    float many = 15 + 5 * (n % 3), x = p.x * many, in_ = frac(x) - 0.5;
    float2 q = float2((floor(x) + 0.5 + in_ * -1.9) / many, p.y); // each flute is a small lens
    q = turned(q - float2(wide / 2, 0.5), 0.5 - 0.3 * n);
    float a = clouds(q * 1.25 + n * 3.7, 3), b = clouds(q * 1.6 + 9 + n * 2.1 + a, 3);
    float3 color = lerp(hex(c[n * 4 + 3]), hex(c[n * 4 + 2]), smoothstep(0.22, 0.46, a));
    color = lerp(color, hex(c[n * 4 + 1]), smoothstep(0.38, 0.62, b));
    color = lerp(color, hex(c[n * 4]), smoothstep(0.52, 0.70, a * 0.45 + b * 0.62));
    color *= 0.62 + 0.55 * sqrt(saturate(1 - 4 * in_ * in_)) + 0.10 * in_;
    return color + hex(c[n * 4]) * smoothstep(0.035, 0.0, abs(in_ + 0.36)) * 0.10;
}

/// A map with lines at every height.
float3 heights(float2 p, float wide, int n) {
    const uint c[15] = { 0x0c1016, 0x182230, 0x5cd8ff,  0x100c08, 0x2a1c10, 0xffb45c,  0xf2ede2, 0xe2d8c4, 0x6c5238,  0x070a08, 0x10241a, 0x6cffa8,  0x14081c, 0x341044, 0xff7cd8 };
    float3 low = hex(c[n * 3]), high = hex(c[n * 3 + 1]), ink_ = hex(c[n * 3 + 2]);
    float h = 0, weight = 0.5;
    float2 q = p * 1.35 + n * 6.1;
    for (int k = 0; k < 4; k++) {
        h += weight * noise(q);
        q = mul(float2x2(1.6, 1.2, -1.2, 1.6), q) + 3.1;
        weight *= 0.36;
    }
    float level = h * 30, step_ = fwidth(level), line_ = abs(frac(level) - 0.5), id = floor(level);
    float bold = fmod(id, 5) == 0 ? 1 : 0;
    float3 color = lerp(low, high, saturate(floor(level) / 22));
    color *= 1 - 0.16 * smoothstep(0.5, 0.0, frac(level)); // each step throws a shadow on the one below
    float on = smoothstep(step_ * (1.0 + 0.8 * bold), step_ * 0.35, 0.5 - line_);
    return lerp(color, ink_, on * (0.30 + 0.55 * bold) * (0.45 + 0.75 * smoothstep(0.2, 0.8, h)));
}

/// Cubes seen from a corner, some of them higher.
float3 cubes(float2 p, float wide, int n) {
    const uint c[12] = { 0x15161a, 0x2e3038, 0xff5a2c,  0x10214a, 0x2c5cc0, 0x9ce8ff,  0xd8d4cc, 0xf6f3ee, 0xff8c5c,  0x1c0c34, 0x5c2c9c, 0xffc0f4 };
    float3 dark = hex(c[n * 3]), light_ = hex(c[n * 3 + 1]), odd = hex(c[n * 3 + 2]);
    const float s = 0.085;
    float2 q = p / s;
    float3 color = dark * 0.3;
    // Down along the line of sight, from one cell to the next.
    float h = 2.5;
    bool first = true;
    for (int k = 0; k < 8; k++) {
        float2 g = float2(q.x / 1.732 + (q.y - h), (q.y - h) - q.x / 1.732) + 1e-4, cell = floor(g), in_ = frac(g);
        float leave = h - min(1 - in_.x, 1 - in_.y);
        float seed = hash(cell + n * 17), tall = clamp(floor(clouds(cell * 0.23 + n * 3, 3) * 11 + seed * 2.5 - 2.4) * 0.25, 0, 2.4);
        bool special = hash(cell * 1.7 + 5 + n) > 0.965;
        float3 tint = special ? odd : lerp(dark, light_, saturate(tall * 0.42 + 0.30 * seed));
        if (!first && tall >= h) { // into its side
            color = tint * (in_.x < in_.y ? 0.34 : 0.62) * (0.65 + 0.35 * smoothstep(0.0, 0.6, h));
            break;
        }
        if (tall >= leave || leave <= 0) { // onto its top
            float2 on = frac(g + h - tall);
            float edge = min(min(on.x, on.y), min(1 - on.x, 1 - on.y));
            color = tint * (0.95 + 0.125 * (on.x + on.y)) + (tint + 0.04) * smoothstep(0.035, 0.0, edge) * 0.55;
            break;
        }
        h = leave - 1e-4;
        first = false;
    }
    return color * (1.1 - 0.35 * length(p - float2(wide / 2, 0.55)));
}

/// Sheets of paper with holes in them, one deeper than the other.
float3 paper(float2 p, float wide, int n) {
    const uint c[10] = { 0x0b2a4c, 0x8ce4ff,  0x4c0c2c, 0xffc08c,  0x0c3c30, 0xf0ffb0,  0x2c1c5c, 0xffa8dc,  0x2c2c30, 0xffffff };
    float3 deep = hex(c[n * 2]), top = hex(c[n * 2 + 1]);
    float2 mid = float2(wide * (0.5 + 0.10 * sin(n * 2.0)), 0.5 + 0.06 * cos(n * 3.0));
    float3 color = deep * 0.55;
    for (int l = 0; l < 9; l++) {
        float near = (l + 1) / 9.0;
        float2 d = p - mid - 0.02 * float2(sin(l * 1.7 + n), cos(l * 2.3));
        float turn = atan2(d.y, d.x);
        float2 round_ = float2(cos(turn), sin(turn));
        float hole_ = 0.10 + 0.074 * l + (0.050 + 0.012 * l) * (noise(round_ * 1.5 + l * 0.35 + n * 7) - 0.5) * 2 + 0.010 * sin(turn * (5 + n) + l * 0.5);
        float off = length(d * float2(0.72, 1)) - hole_;
        float shade_ = length((d - float2(-0.010, 0.014)) * float2(0.72, 1)) - hole_; // light from the upper left
        color *= 1 - 0.50 * smoothstep(-0.060, 0.012, shade_) * step(off, 0);
        float3 sheet = lerp(deep, top, pow(near, 1.25)) * (0.97 + 0.06 * noise(p * 520));
        sheet += top * 0.22 * exp(-max(off, 0) * 420);
        color = lerp(color, sheet, smoothstep(-0.0010, 0.0010, off));
    }
    return color;
}

/// Balls on a soft floor, under one large lamp.
float3 balls(float2 p, float wide, int n) {
    const uint c[20] = { 0xf0b8a0, 0xf06c4c, 0xfbe0c8, 0x3c6c9c,  0x1c2030, 0x4c8cff, 0xffffff, 0xff5c7c,  0xb8d0bc, 0x3c7c5c, 0xf8f0d8, 0xe8a03c,  0x141416, 0x3a3a40, 0xd8b068, 0xf4f4f4,  0xb0a0e0, 0x6c4cd0, 0xffd0e8, 0x2c2460 };
    float3 from = float3(0, 1.55, -6.2), way = normalize(float3((p.x - wide / 2) * 2, (p.y - 0.5) * 2 - 0.28, 3.4));
    float3 sun = normalize(float3(-0.55, 0.80, -0.45)), wall = hex(c[n * 4]);
    float best = 99;
    int who = -1;
    float4 all_[11];
    for (int i = 0; i < 11; i++) {
        float a = hash(float2(i, n + 2)), b = hash(float2(i, n + 13)), big = i < 3 ? 0.62 + 0.35 * a : 0.14 + 0.24 * a * a;
        all_[i] = float4(i < 3 ? (i - 1) * 1.75 + 0.7 * (b - 0.5) : (b - 0.5) * 6.4, big, i < 3 ? 0.8 * a + 0.3 * i : -1.3 * hash(float2(i, n + 29)) - 0.3, big);
        for (int k = 0; k < i; k++) { // none inside another
            float3 to = all_[i].xyz - all_[k].xyz;
            float short_ = all_[i].w + all_[k].w - length(to);
            if (short_ > 0) all_[i].xz += normalize(to.xz + 0.001) * (short_ + 0.06);
        }
        float3 o = from - all_[i].xyz;
        float m = dot(o, way), q = m * m - dot(o, o) + all_[i].w * all_[i].w;
        if (q > 0 && -m - sqrt(q) < best && -m - sqrt(q) > 0) { best = -m - sqrt(q); who = i; }
    }
    float floor_ = way.y < 0 ? -from.y / way.y : 99, far = min(best, floor_);
    float3 at = from + way * far, normal = float3(0, 1, 0), tint = wall;
    if (far > 60) return wall * 0.92;
    if (best < floor_) {
        normal = (at - all_[who].xyz) / all_[who].w;
        tint = hex(c[n * 4 + 1 + (int)(hash(float2(who, n + 5)) * 2.99)]);
    }
    // Softer shadows further away from the ball.
    float light_ = 1, near = 1;
    for (int s = 0; s < 11; s++) {
        float3 to = all_[s].xyz - at;
        float along = dot(to, sun), off = length(to - sun * along), w = all_[s].w;
        if (s != who && along > 0) light_ *= 1 - smoothstep(w + 0.16 * along, w - 0.22 * along, off) * 0.80;
        if (s != who) near *= 1 - 0.55 * saturate(w * w / dot(to, to)) * saturate(0.5 + dot(normal, normalize(to)) * 0.8);
    }
    float3 sky = wall * (0.50 + 0.28 * normal.y) * near;
    float3 color = tint * (sky * 0.75 + 0.18 * near + 0.95 * saturate(dot(normal, sun)) * light_);
    if (best < floor_) {
        float3 v = reflect(way, normal);
        float edge = pow(1 - saturate(-dot(normal, way)), 4);
        color += (pow(saturate(dot(v, sun)), 60) * 1.2 + smoothstep(0.90, 0.94, dot(v, sun)) * 0.35) * light_ + wall * edge * 0.5;
    } else {
        color = lerp(color, wall * 0.92, smoothstep(6, 22, far)); // the floor bends up into the wall
    }
    return color;
}

/// Calm colours that flow into each other, like light through paper.
float3 meshGradient(float2 p, float wide, int n) {
    const uint c[32] = {
        0x1d1b3a, 0xff8a65, 0xc06bd6, 0xffd29a,  0x08223a, 0x2fb5c8, 0x7a6cf0, 0xb8f0e0,  0xf4c7b8, 0xff9a7a, 0xf6e3c4, 0xd9a0c8,  0x0e2a22, 0x3f8f6a, 0xc6d98a, 0x18493c,
        0x05060c, 0x2a2a6a, 0x7a3a9a, 0x101a40,  0xe8d8c0, 0xc9a27a, 0xf5ece0, 0xa98a6a,  0x2a0a22, 0xd03a6a, 0x6a2ac0, 0xff9ab8,  0xdff4ee, 0x8fd6c4, 0xb8c8ff, 0xf6f0d8 };
    float2 q = p + 0.14 * float2(clouds(p * 1.4 + n * 3.1, 4), clouds(p * 1.4 + n * 7.7 + 4, 4));
    float3 color = hex(c[n * 4]);
    for (int i = 1; i < 4; i++) {
        float2 at = float2((0.1 + 0.8 * hash(float2(n, i))) * wide, 0.1 + 0.8 * hash(float2(i, n + 3.3)));
        color = lerp(color, hex(c[n * 4 + i]), exp(-dot(q - at, q - at) * (2.5 + 1.5 * i)));
    }
    return color;
}

/// Hills and sky over the water, for `lake`.
float3 lakeView(float2 p, float wide, int n, float3 top, float3 low, float3 sunColour, float3 hill) {
    float2 sun = float2(wide * (0.25 + 0.5 * hash(float2(n, 1))), 0.47 + 0.10 * hash(float2(n, 2)));
    float3 color = lerp(low, top, smoothstep(0.36, 1.0, p.y));
    color += sunColour * (exp(-length(p - sun) * 5) * 0.55 + smoothstep(0.026, 0.022, length(p - sun)));
    float cloud = clouds(float2(p.x * 1.4, p.y * 5) + n * 4, 5);
    color = lerp(color, lerp(low, sunColour, 0.35) * 1.05, smoothstep(0.55, 0.78, cloud) * smoothstep(0.45, 0.75, p.y) * 0.6);
    float far_ = 0.40 + 0.07 * clouds(float2(p.x * 2 + n, 0), 4);
    float near = 0.36 + 0.14 * clouds(float2(p.x * 3.2 + n * 2 + 5, 1), 5) * smoothstep(0.15, 0.9, abs(p.x / wide - 0.5) * 2);
    color = lerp(color, lerp(hill, low, 0.55), smoothstep(0.001, -0.001, p.y - far_));
    float3 trees = hill * (0.8 + 0.4 * clouds(p * 60, 3)); // the near shore is wooded
    return lerp(color, trees, smoothstep(0.001, -0.001, p.y - near));
}

/// A still lake between hills at different times of day, and the sky again in the water.
float3 lake(float2 p, float wide, int n) {
    const uint c[24] = { 0x3a5a8c, 0xf6c49a, 0xfff0d0, 0x1c2430,  0x4a8ad0, 0xcfe6f4, 0xffffff, 0x2e4a32,  0x2a1a4a, 0xff8a50, 0xffd890, 0x1a0e18,
                         0x0c1a3a, 0x5a7ab8, 0xd8e4ff, 0x0a0e1a,  0x9aa8b4, 0xe4e8ea, 0xffffff, 0x5a6670,  0x5a4a8a, 0xf6b0c0, 0xfff0e0, 0x2a2040 };
    float3 top = hex(c[n * 4]), low = hex(c[n * 4 + 1]), sunColour = hex(c[n * 4 + 2]), hill = hex(c[n * 4 + 3]);
    const float water = 0.34;
    if (p.y > water) {
        return lakeView(p, wide, n, top, low, sunColour, hill);
    }
    float d = water - p.y;
    float wave = (noise(float2(p.x * 5, d * 160 / (d * 6 + 0.15))) - 0.5) * (0.004 + 0.05 * d);
    float3 color = lakeView(float2(p.x, water + d * 1.1 + wave), wide, n, top, low, sunColour, hill) * (0.78 - 0.25 * d);
    float sunX = wide * (0.25 + 0.5 * hash(float2(n, 1)));
    float glitter = smoothstep(0.75, 0.95, noise(float2(p.x * 90, d * 900 / (d * 8 + 0.2)))) * exp(-abs(p.x - sunX) * (14 - 10 * d)); // the sun on the ripples
    return color + sunColour * glitter * 0.6 + low * 0.04 * exp(-d * 60); // a thin bright line where the water meets the shore
}

/// Above the clouds, as from a plane: a sea of them under a clear sky, lit from the side.
float3 aboveClouds(float2 p, float wide, int n) {
    const uint c[30] = { // the top of the sky, the sky at the horizon, the sun, the light on the clouds, their shade
        0x2c4a8a, 0xffd8a0, 0xfff2d0, 0xffe6c4, 0x8a7a9a,  0x1a5ab8, 0xbfe0ff, 0xffffff, 0xffffff, 0x9ab0c8,  0x3a1a5a, 0xff9a7a, 0xffe0b0, 0xffc0a0, 0x7a4a7a,
        0x0e0a2a, 0x7a4a9a, 0xffc8e8, 0xe8b8e0, 0x3a2a5a,  0x02040c, 0x1a2848, 0xe0e8ff, 0xb8c8e8, 0x1a2234,  0x4a5260, 0xb8bec6, 0xf0f2f4, 0xe0e4ea, 0x6a7280 };
    float3 top = hex(c[n * 5]), low = hex(c[n * 5 + 1]), sunColour = hex(c[n * 5 + 2]), lit = hex(c[n * 5 + 3]), shade = hex(c[n * 5 + 4]);
    const float horizon = 0.48;
    float2 sun = float2(wide * (0.2 + 0.6 * hash(float2(n, 5))), horizon + 0.06 + 0.12 * hash(float2(n, 6)));
    float3 color = lerp(low, top, smoothstep(horizon, 1.0, p.y)) + sunColour * (exp(-length(p - sun) * 4) * 0.5 + smoothstep(0.024, 0.020, length(p - sun)));
    if (p.y < horizon) {
        float depth = 0.22 / (horizon - p.y + 0.015);
        float2 q = float2((p.x - wide * 0.5) * depth * 0.7, depth * 1.4) + n * 7;
        float d = clouds(q, 7), high = smoothstep(0.30, 0.72, d);
        float side = saturate((d - clouds(q + float2(sign(sun.x - wide * 0.5) * 0.05, -0.09), 7)) * 9 + 0.45); // lit where the cloud rises towards the sun
        float3 cloud = lerp(shade, lit, saturate(side * (0.4 + 0.8 * high) + 0.15 * high)) * lerp(0.65, 1.05, high);
        cloud += sunColour * 0.25 * exp(-abs(p.x - sun.x) * 3) * exp(-(horizon - p.y) * 6); // the sun on the far tops
        color = lerp(cloud, low, exp(-(horizon - p.y) * 30) * 0.8); // haze at the horizon
    }
    return color;
}

// ---------- more moving scenes, after the stills because they use `hex` ----------

/// Paper cut in waves, layer on layer, each throwing a soft shadow on the one behind it.
float3 paperWaves(float2 p, float wide) {
    const uint c[7] = { 0xf6e7cc, 0xf7b267, 0xf4845f, 0xe05a47, 0x2a9d8f, 0x1d5f74, 0x0c2a3e };
    float3 color = hex(c[0]);
    for (int i = 1; i < 7; i++) {
        float k = i / 6.0;
        float edge = 0.98 - 0.135 * i + 0.055 * sin(p.x * (2.6 + 0.6 * i) + time * (0.10 + 0.025 * i) + i * 1.9)
            + 0.025 * sin(p.x * (7.1 - 0.5 * i) - time * 0.07 * i + i) + saturate(flow.z) * 0.035 * k; // a hand lifts the near ones
        float below = edge - p.y;
        color *= 1 - 0.40 * exp(-max(-below, 0) * 34) * step(below, 0);
        float3 paper = hex(c[i]) * (0.90 + 0.10 * exp(-max(below, 0) * 5)) * (1 + 0.12 * exp(-max(below, 0) * 140));
        paper *= 0.97 + 0.03 * noise(p * 420 + i); // the grain of the paper
        color = lerp(color, paper, smoothstep(-0.0012, 0.0012, below));
    }
    return color + ring(p) * 0.05;
}

/// A garden at night in big square dots: flowers that sway and bow away from the pointer, a moon and fireflies.
float3 pixelGarden(float2 p, float wide) {
    const float dots = 150;
    float2 q = (floor(p * dots) + 0.5) / dots;
    float3 color = lerp(hex(0x3b2a6e), hex(0x0b0a24), saturate(q.y * 1.1));
    float2 moon = float2(wide * 0.80, 0.80);
    float m = length(q - moon);
    color = lerp(color + hex(0x6a58b8) * exp(-m * 8) * 0.4, hex(0xf6eed2), step(m, 0.065));
    color += stars(q) * step(0.45, q.y) * 0.9;
    color = lerp(color, hex(0x1c1640), step(q.y, 0.34 + 0.05 * sin(q.x * 3.1 + 1) + 0.025 * sin(q.x * 7.3)));
    color = lerp(color, hex(0x102226), step(q.y, 0.24 + 0.04 * sin(q.x * 4.3 + 2)));
    for (int r = 2; r >= 0; r--) {
        float w = 0.045 + 0.022 * r, base = 0.03 + 0.075 * r, shade = 1 - 0.30 * r;
        float c = floor(q.x / w);
        for (int n = -1; n <= 1; n++) {
            float cell = c + n, h = hash(float2(cell, r * 7.1));
            float tall = (0.06 + 0.09 * hash(float2(cell, r + 3.3))) * (1 - 0.2 * r);
            float x0 = (cell + 0.2 + 0.6 * h) * w, away = x0 - pointer.x;
            float lean = 0.012 * sin(time * (0.8 + h) + cell * 1.7) + 0.05 * exp(-away * away * 50) * sign(away) * alive;
            float t_ = saturate((q.y - base) / tall);
            if (q.y > base && q.y < base + tall && abs(q.x - x0 - lean * t_ * t_) < 0.7 / dots) {
                color = hex(0x2f8a4a) * shade;
            }
            float d = length(q - float2(x0 + lean, base + tall));
            float3 petal = h < 0.33 ? hex(0xff7ab8) : h < 0.66 ? hex(0xc58cff) : hex(0xffd36a);
            if (d < 0.017 * (1 - 0.2 * r)) {
                color = (d < 0.006 ? hex(0xfff0b0) : petal) * shade * (1 + saturate(flow.z) * 0.8);
            }
        }
    }
    for (int f = 0; f < 16; f++) {
        float2 at = float2(frac(hash(float2(f, 1)) + 0.03 * sin(time * 0.3 + f)) * wide, 0.10 + 0.32 * hash(float2(f, 2)) + 0.04 * sin(time * 0.7 + f * 2));
        float d = length(q - at), glow = 0.5 + 0.5 * sin(time * 2 + f * 3);
        color += hex(0xd8ff7a) * glow * (step(d, 1.2 / dots) * 0.9 + exp(-d * 60) * 0.25);
    }
    // Where a hand has passed, the night lights up in dots of its own.
    float2 cell = floor(p * dots);
    return color + lerp(hex(0x7a50d8), hex(0xff7ab8), hash(cell)) * saturate(flow.z) * (0.35 + 0.4 * step(0.8, hash(cell + 7)));
}

/// A jungle in the morning: trunks and leaves in layers, mist between them and the sun coming down through the roof. A hand parts the mist.
float3 jungle(float2 p, float wide) {
    float2 sun = float2(wide * 0.55, 1.25);
    float clear = saturate(flow.z), open_ = 1;
    float3 color = lerp(hex(0xf4f6e0), hex(0xbcd4b2), saturate(1.05 - p.y));
    for (int i = 0; i < 6; i++) {
        float k = i / 5.0, s_ = 0.24 - 0.12 * k;
        float cell = floor(p.x / s_), h = hash(float2(cell, i * 5.3));
        float x0 = (cell + 0.5 + 0.5 * (h - 0.5)) * s_ + (p.y - 0.5) * 0.06 * (hash(float2(cell, i + 1.7)) - 0.5);
        float trunk = step(0.40 + 0.35 * k, h) * smoothstep(0.0015, 0, abs(p.x - x0) - (0.004 + 0.022 * k) * (0.6 + 0.8 * hash(float2(cell, i + 9.2))));
        float2 q = p * (2.6 + 4.0 * k) + i * 7.3 + float2(time * 0.004 * (1 + k), 0);
        float roof = smoothstep(0.50, 0.53, clouds(q, 5) + (p.y - 0.84 + 0.10 * k) * 2.2);
        float ground = smoothstep(0.50, 0.53, clouds(q * 1.3 + 4, 5) + (0.16 + 0.10 * k - p.y) * 2.6);
        float shape = max(trunk, max(roof, ground));
        float3 tone = lerp(hex(0xa4bf9c), hex(0x0c1d0e), pow(k, 0.7)) * (0.8 + 0.4 * clouds(q * 6, 3));
        color = lerp(color, tone, shape);
        open_ *= 1 - shape * k;
        color = lerp(color, hex(0xe2ecd8), (1 - k) * 0.14 * (1 - clear * 0.85)); // mist in front of the farther ones
    }
    float2 to = p - sun;
    float rays = pow(noise(float2(atan2(to.x, -to.y) * 18, time * 0.04)), 3) * 0.9 * exp(-length(to) * 0.7);
    color += hex(0xf6f8d8) * rays * (0.05 + 0.95 * open_);
    return color + hex(0xfff2c8) * (exp(-length(to) * 1.6) * 0.30 + clear * 0.15);
}

float paintHeight(float2 q) {
    float2 warp = float2(clouds(q + float2(time * 0.02, 0), 4), clouds(q + float2(5.2, 1.3 - time * 0.015), 4));
    float2 r = q + 2.2 * warp;
    float h = clouds(r * 1.6, 5);
    return h + 0.05 * sin((r.x + r.y * 0.6) * 36 + h * 9); // the ridges the brush leaves
}

/// Thick oil paint in swirls, with light on every ridge of the brush. The pointer smears it.
float3 impasto(float2 p, float wide) {
    float2 q = p * 3.2;
    float e = 0.004, h = paintHeight(q), hx = paintHeight(q + float2(e, 0)), hy = paintHeight(q + float2(0, e));
    float3 normal = normalize(float3(-(hx - h) / e * 0.035, -(hy - h) / e * 0.035, 1));
    float2 warp = float2(clouds(q * 0.7 + 3, 3), clouds(q * 0.7 + 8, 3));
    float3 a = lerp(hex(0x1b2f8a), hex(0x3fa0c8), smoothstep(0.3, 0.6, warp.x));
    float3 b = lerp(hex(0xf2c64a), hex(0xf07ca0), smoothstep(0.35, 0.65, warp.y));
    float3 paint = lerp(a, b, smoothstep(0.45, 0.62, h));
    paint = lerp(paint, hex(0xf4efe4), smoothstep(0.68, 0.76, h) * 0.85);
    float3 sun_ = normalize(float3(-0.5, 0.6, 0.65));
    float shine = pow(saturate(dot(reflect(-sun_, normal), float3(0, 0, 1))), 22);
    return paint * (0.45 + 0.75 * saturate(dot(normal, sun_))) * (1 + saturate(flow.z) * 0.3) + shine * 0.35;
}

/// An autumn valley painted in dabs, trees with round crowns, and leaves that fall and blow away from the pointer.
float3 autumn(float2 p, float wide) {
    float2 sun = float2(wide * 0.3, 0.64);
    float3 color = lerp(hex(0xf6d6a8), hex(0x86acd4), smoothstep(0.38, 1.0, p.y));
    color += hex(0xffe0a8) * exp(-length(p - sun) * 4) * 0.6;
    for (int i = 0; i < 5; i++) {
        float k = i / 4.0, many = 22 - 9 * k;
        float top = 0.58 - 0.115 * i + 0.05 * sin(p.x * (1.5 + i) + i * 2.3) + 0.03 * clouds(float2(p.x * (3 + 2 * i), i), 3);
        float cell = floor(p.x * many), x = frac(p.x * many) * 2 - 1, h = hash(float2(cell, i));
        float crown = top + (0.006 + 0.016 * k) * (0.6 + 0.8 * h) * sqrt(saturate(1 - x * x)); // a row of round tree tops
        float mix_ = clouds(p * (10 + 8 * k) + i * 9.1, 3);
        float3 leaf = lerp(lerp(hex(0xe8742a), hex(0xb8301c), smoothstep(0.35, 0.65, mix_)), hex(0xf2b33c), smoothstep(0.55, 0.8, mix_));
        float3 tone = lerp(lerp(hex(0xd4a690), hex(0xa07468), k), leaf, pow(k, 0.7));
        tone *= (0.92 + 0.16 * clouds(p * (90 + 40 * k) + i * 3, 2)) * (1 - 0.30 * k * smoothstep(0, 0.15, top - p.y)); // dabs, and shade down the hill
        tone = lerp(tone, color, (1 - k) * 0.30); // air in front of the far hills
        color = lerp(color, tone, smoothstep(-0.0015, 0.0015, crown - p.y));
    }
    for (int f = 0; f < 28; f++) {
        float h = hash(float2(f, 4.2));
        float fall = frac(h + time * (0.022 + 0.02 * hash(float2(f, 1.3))));
        float2 at = float2(frac(hash(float2(f, 9.1)) + 0.05 * sin(time * 0.8 + f)) * wide, 1.05 - fall * 1.1);
        float2 push = at - pointer;
        at += normalize(push + 0.0001) * 0.07 * exp(-dot(push, push) * 40) * alive;
        float2 d = p - at;
        float spin = time * (1 + h * 2) + f;
        d = float2(d.x * cos(spin) - d.y * sin(spin), d.x * sin(spin) + d.y * cos(spin));
        color = lerp(color, lerp(hex(0xe8742a), hex(0xb8281a), h), smoothstep(0.010, 0.008, length(d * float2(1, 2.2))));
    }
    return color;
}

/// A sun in stripes going down behind mountains, over a floor of lines of light that comes towards you.
float3 retroSun(float2 p, float wide) {
    const float horizon = 0.38, r = 0.22;
    float3 color = lerp(hex(0xff7a59), hex(0x2a0a4a), smoothstep(horizon, 0.95, p.y));
    color = lerp(color, hex(0x0c0420), smoothstep(0.8, 1.1, p.y)) + stars(p) * step(0.62, p.y) * 0.8;
    float2 sun = float2(wide * 0.5, horizon + 0.16);
    float d = length(p - sun), band = frac((p.y - horizon) * 26 - time * 0.12);
    float cut = p.y < sun.y ? step(band, saturate((sun.y - p.y) / r) * 0.6) : 0;
    float3 lit = lerp(hex(0xff2f7a), hex(0xffd84a), saturate((p.y - sun.y + r) / (2 * r)));
    color = lerp(color, lit, smoothstep(r + 0.002, r - 0.002, d) * (1 - cut));
    color += hex(0xff4f8a) * exp(-max(d - r, 0) * 9) * 0.35 * (1 + saturate(flow.z) * 1.5);
    float ridge = horizon + 0.02 + (0.10 * pow(abs(sin(p.x * 1.7 + 0.4)), 1.5) + 0.03 * clouds(float2(p.x * 8, 0), 3)) * smoothstep(0.12, 0.5, abs(p.x - sun.x));
    color = lerp(color, hex(0x1a0630) + hex(0xff3d7f) * 0.10 * exp(-(ridge - p.y) * 30), step(p.y, ridge) * step(horizon, p.y));
    if (p.y < horizon) {
        float depth = 0.08 / (horizon - p.y + 0.0005);
        float2 g = float2((p.x - sun.x) * depth * 6, depth * 2 + time * 0.8);
        float2 w = fwidth(g), near = 0.5 - abs(frac(g) - 0.5);
        float grid = max(1 - smoothstep(0, w.x * 1.5, near.x), 1 - smoothstep(0, w.y * 1.5, near.y));
        color = hex(0x0a0218) + hex(0xff3dbd) * grid * exp(-depth * 0.12) + hex(0xff7a59) * exp(-(horizon - p.y) * 18) * 0.6;
    }
    return color;
}

float ridged(float2 p) {
    float sum = 0, weight = 0.5;
    for (int i = 0; i < 6; i++) {
        sum += weight * (1 - abs(noise(p) * 2 - 1));
        p = mul(float2x2(1.6, 1.2, -1.2, 1.6), p) + 11.7;
        weight *= 0.5;
    }
    return sum;
}

/// Snow on high peaks under the moon, and clouds sliding between them that thin out under a hand.
float3 peaks(float2 p, float wide) {
    float3 color = lerp(hex(0x22304e), hex(0x04060e), smoothstep(0.3, 1.0, p.y)) + stars(p * 1.3) * smoothstep(0.5, 0.75, p.y);
    float2 moon = float2(wide * 0.22, 0.84);
    color += hex(0xd6deff) * (smoothstep(0.030, 0.026, length(p - moon)) + exp(-length(p - moon) * 7) * 0.18);
    for (int i = 0; i < 3; i++) {
        float k = i / 2.0, x = p.x * (1.0 + 0.6 * i) + i * 4.3;
        float top = 0.64 - 0.18 * i + (0.30 - 0.06 * i) * (ridged(float2(x * 0.9, i * 3.1)) - 0.55);
        float below = top - p.y;
        float2 q = float2(x, p.y * (1.4 + i)) * 5;
        float h = ridged(q), lit = saturate(0.5 + (h - ridged(q + float2(0.02, 0))) * 18); // the side towards the moon
        float snow = smoothstep(0.55, 0.66, h + 0.30 - below * (3.5 + 2 * k) + 0.15 * lit);
        float3 rock = lerp(hex(0x3a4256), hex(0x10141e), 1 - lit) * exp(-below * 1.8);
        float3 tone = lerp(rock, lerp(hex(0x5a6a92), hex(0xe6eeff), lit), snow);
        tone = lerp(tone, hex(0x3a4a70), (1 - k) * 0.35) * lerp(1.0, 0.75, k); // the far ones are bluer, the near ones darker
        color = lerp(color, tone, smoothstep(0, 0.0015, below));
        float cloud = smoothstep(0.45, 0.8, clouds(float2(p.x * 2 - time * 0.015 * (1 + i), p.y * 6 + i * 5), 5));
        color = lerp(color, hex(0x8794b8) * 0.65, cloud * exp(-abs(p.y - (0.40 - 0.13 * i)) * 10) * 0.8 * (1 - saturate(flow.z)));
    }
    return color;
}

float3 orbs(float2 p, float wide, float soft) {
    float3 color = hex(0x0a0718);
    for (int i = 0; i < 6; i++) {
        float h = hash(float2(i, 2.7));
        float2 at = float2(wide * (0.12 + 0.76 * frac(h * 7.3 + 0.07 * sin(time * 0.11 + i))), 0.18 + 0.64 * frac(h * 3.1 + 0.06 * cos(time * 0.13 + i * 2)));
        at = lerp(at, pointer, i == 0 ? 0.35 * alive : 0); // the first one comes to the hand
        float3 tint = i % 3 == 0 ? hex(0x7b3cff) : i % 3 == 1 ? hex(0x2f7bff) : hex(0xff4fd8);
        color += tint * exp(-length(p - at) * (4.5 + 3 * h) * soft) * (0.7 + saturate(flow.z) * 0.5);
    }
    return color;
}

float3 pane(float3 color, float2 p, float wide, float2 middle, float2 half_) {
    float edge = box2(p - middle, half_, 0.05), inside = smoothstep(0.002, -0.002, edge);
    color *= 1 - 0.30 * exp(-max(box2(p - middle + float2(-0.01, 0.025), half_, 0.05), 0) * 45) * (1 - inside); // its shadow
    float3 frosted = orbs(p, wide, 0.7) * 0.55 + color * 0.30 + 0.035 + (noise(p * 900) - 0.5) * 0.02;
    float rim = exp(-abs(edge) * 420) * (0.10 + 0.25 * saturate(dot(normalize(p - middle), float2(-0.6, 0.8))));
    return lerp(color, frosted, inside) + rim;
}

/// Lights in purple and blue that float behind two panes of frosted glass. One of them comes to the pointer.
float3 glassOrbs(float2 p, float wide) {
    float3 color = pane(orbs(p, wide, 1.6), p, wide, float2(wide * 0.40 + 0.03 * sin(time * 0.09), 0.54), float2(0.30, 0.20));
    return pane(color, p, wide, float2(wide * 0.62, 0.38 + 0.02 * cos(time * 0.08)), float2(0.22, 0.15));
}

/// Ten signs from dark to light, each five dots wide and six high, one bit for each dot from the top left.
static const uint SIGNS[10] = { 0, 134217728, 4194432, 458752, 14694400, 139432064, 22511061, 368389098, 416354675, 500889134 };

float4 picture(float4 at : SV_Position) : SV_Target {
    at.x = lerp(at.x, size.x - at.x, look.z);
    // In letters the whole picture is worked out once for each sign, in the middle of it, and the sign drawn over it.
    float dot_ = max(1, round(2 * size.y / 1080));
    float2 place = float2(at.x / dot_ % 6, at.y / dot_ % 8);
    if (look.w > 0.5) {
        at.xy = (floor(at.xy / (dot_ * float2(6, 8))) + 0.5) * dot_ * float2(6, 8);
    }
    float wide = size.x / size.y;
    float2 p = float2(at.x / size.y, 1 - at.y / size.y);
    flow = stirred.SampleLevel(smooth_, at.xy / size, 0) * alive;
    p -= flow.xy; // everything is pulled along
#if SCENE == 0
    float3 color = aurora(p);
#elif SCENE == 1
    float3 color = horizon(p, wide);
#elif SCENE == 2
    float3 color = silk(p);
#elif SCENE == 3
    float3 color = shark(p, wide);
#elif SCENE == 4
    float3 color = fireflies(p, wide);
#elif SCENE == 5
    float3 color = space(p, wide);
#elif SCENE == 6
    float3 color = hole(p, wide);
#elif SCENE == 7
    float3 color = city(p, wide);
#elif SCENE == 8
    float3 color = rain(p, wide);
#elif SCENE == 9
    float3 color = sakura(p, wide);
#elif SCENE == 10
    float3 color = paradise(p, wide);
#elif SCENE == 11
    float3 color = lava(p, wide);
#elif SCENE == 12
    float3 color = cabin(p, wide);
#elif SCENE == 13
    float3 color = chrome(p, wide);
#elif SCENE == 14
    float3 color = pastel(p, wide);
#elif SCENE == 15
    float3 color = code(p, wide);
#elif SCENE == 16
    float3 color = jellyfish(p, wide);
#elif SCENE == 17
    float3 color = planet(p, wide);
#elif SCENE == 18
    float3 color = lighthouse(p, wide);
#elif SCENE == 19
    float3 color = meadow(p, wide);
#elif SCENE == 20
    float3 color = ink(p, wide);
#elif SCENE == 21
    float3 color = forest(p, wide);
#elif SCENE == 22
    float3 color = eye(p, wide);
#elif SCENE == 23
    float3 color = bloom(p, wide);
#elif SCENE == 24
    float3 color = keys(p, wide);
#elif SCENE == 25
    float3 color = rainroad(p, wide);
#elif SCENE == 26
    float3 color = above(p, wide);
#elif SCENE == 27
    float3 color = leaves(p, wide);
#elif SCENE == 28
    float3 color = porthole(p, wide);
#elif SCENE == 29
    float3 color = redforest(p, wide);
#elif SCENE == 30
    float3 color = dreamland(p, wide);
#elif SCENE == 31
    float3 color = ribbons(p, wide, 0.004, 0.16, float3(1.5, 1.5, 1.6), 0.004, 0.6, time);
#elif SCENE == 32
    float3 color = gold(p, wide);
#elif SCENE == 33
    float3 color = shattered(p, wide);
#elif SCENE == 34
    float3 color = blade(p, wide);
#elif SCENE == 35
    float3 color = shadow_(p, wide);
#elif SCENE == 36
    float3 color = folds(p, wide);
#elif SCENE == 37
    float3 color = valley(p, wide);
#elif SCENE == 38
    float3 color = paperWaves(p, wide);
#elif SCENE == 39
    float3 color = pixelGarden(p, wide);
#elif SCENE == 40
    float3 color = jungle(p, wide);
#elif SCENE == 41
    float3 color = impasto(p, wide);
#elif SCENE == 42
    float3 color = autumn(p, wide);
#elif SCENE == 43
    float3 color = retroSun(p, wide);
#elif SCENE == 44
    float3 color = peaks(p, wide);
#elif SCENE == 45
    float3 color = glassOrbs(p, wide);
#elif SCENE == 46
    float3 color = stillRibbons(p, wide, (int)time);
#elif SCENE == 47
    float3 color = mountains(p, wide, (int)time);
#elif SCENE == 48
    float3 color = dunes(p, wide, (int)time);
#elif SCENE == 49
    float3 color = limb(p, wide, (int)time);
#elif SCENE == 50
    float3 color = fluted(p, wide, (int)time);
#elif SCENE == 51
    float3 color = heights(p, wide, (int)time);
#elif SCENE == 52
    float3 color = cubes(p, wide, (int)time);
#elif SCENE == 53
    float3 color = paper(p, wide, (int)time);
#elif SCENE == 54
    float3 color = balls(p, wide, (int)time);
#elif SCENE == 55
    float3 color = meshGradient(p, wide, (int)time);
#elif SCENE == 56
    float3 color = lake(p, wide, (int)time);
#elif SCENE == 57
    float3 color = aboveClouds(p, wide, (int)time);
#endif
#if SCENE == 0 || SCENE == 12
    color += dust(p, float3(0.45, 1.00, 0.85));
#elif SCENE == 1 || SCENE == 9 || SCENE == 10
    color += dust(p, float3(1.20, 0.85, 0.60));
#elif SCENE == 3 || SCENE == 16 || SCENE == 18
    color += dust(p, float3(0.55, 0.95, 1.05));
#elif SCENE == 30
    color += dust(p, float3(0.60, 0.80, 1.40));
#elif SCENE == 29 || SCENE == 35
    color += dust(p, float3(1.40, 0.30, 0.15));
#elif SCENE == 24 || SCENE == 28 || SCENE == 33
    color += dust(p, float3(0.80, 0.95, 1.20));
#elif SCENE == 4
    color += dust(p, float3(1.10, 1.05, 0.30));
#elif SCENE == 5 || SCENE == 6 || SCENE == 17 || SCENE == 21 || SCENE == 40 || SCENE == 42
    color += dust(p, float3(1.10, 0.85, 0.65));
#elif SCENE == 7 || SCENE == 43 || SCENE == 45
    color += dust(p, float3(1.20, 0.35, 1.10));
#endif
    float2 edge = at.xy / size - 0.5;
    color = color * (1 - 0.38 * dot(edge, edge));
    color = pow(saturate(1 - exp(-color * 1.55)), 1 / 1.22);
    color = saturate(lerp(dot(color, float3(0.3, 0.59, 0.11)), color, 1.22));
    // The colours turn around the grey in the middle, and the light is the user's.
    float3 grey = float3(0.57735, 0.57735, 0.57735);
    color = color * cos(look.y) + cross(grey, color) * sin(look.y) + grey * dot(grey, color) * (1 - cos(look.y));
    color = saturate(color * look.x);
    if (look.w > 0.5) {
        uint sign_ = SIGNS[min(9, (uint)(pow(dot(color, float3(0.3, 0.59, 0.11)), 0.7) * 10))];
        uint2 spot_ = uint2(place) - uint2(0, 1);
        bool lit = place.x < 5 && place.y >= 1 && place.y < 7 && (sign_ >> (spot_.y * 5 + spot_.x) & 1);
        color = lit ? saturate(color * 1.5 + 0.08) : color * 0.07;
    }
    return float4(color + (hash(at.xy + frac(time)) - 0.5) / 160, 1); // a trace of grain hides the steps between dark shades
}
