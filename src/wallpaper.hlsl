// Glimt's own moving wallpapers. Everything is calculated, so there is no picture or film to keep in memory.

cbuffer Now : register(b0) {
    float2 size;
    float time;  // seconds
    float hour;  // 0 to 24, the scenes follow the real day
    float3 light;
    float unused;
    float2 pointer; // in the same measure as p: heights of the screen, upwards
    float2 spot;    // where the desktop was clicked last
    float since;    // seconds since that click
    float alive;    // 1 when somebody can touch it, 0 for a still picture
};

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
    float2 to = p - pointer;
    dry = max(dry, alive * smoothstep(0.105, 0.055, length(to) + 0.018 * noise(p * 34))); // the pointer wipes the glass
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

float4 picture(float4 at : SV_Position) : SV_Target {
    float wide = size.x / size.y;
    float2 p = float2(at.x / size.y, 1 - at.y / size.y);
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
#else
    float3 color = rain(p, wide);
#endif
    float2 edge = at.xy / size - 0.5;
    color = color * (1 - 0.38 * dot(edge, edge));
    color = pow(saturate(1 - exp(-color * 1.55)), 1 / 1.22);
    color = saturate(lerp(dot(color, float3(0.3, 0.59, 0.11)), color, 1.22));
    return float4(color + (hash(at.xy + frac(time)) - 0.5) / 160, 1); // a trace of grain hides the steps between dark shades
}
