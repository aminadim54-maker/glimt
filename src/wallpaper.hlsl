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
    float held;     // 1 while the button is down after a press on the empty desktop
    float2 freed_at; // where it was let go
    float freed;    // seconds since, 99 when never
    float pace;     // seconds of the scene in a second
    float4 marks[64]; // x, y, age in seconds (99 is none) and kind: 0-15 the latest presses (1, or 2 once it became a drag), 16-63 points along drags (0), the last one where it was let go
    float4 look;    // how light it is, how far the colours are turned in radians, 1 for right to left, and 1 when drawn in letters
};

/// What the pointer has done lately: how far things have been pulled (xy), and where it was, as a broad (z) and a thin (w) line.
Texture2D<float4> stirred : register(t0);
SamplerState smooth_ : register(s0);
static float4 flow = 0;

/// The maps of the earth, Mars and the moon (`maps` in wallpaper.rs). All but the moon go round a ball.
Texture2D<float4> dayMap : register(t1);
Texture2D<float4> nightMap : register(t2);
Texture2D<float4> cloudMap : register(t3);
Texture2D<float4> nearMap : register(t4);
Texture2D<float4> marsMap : register(t5);
Texture2D<float4> moonMap : register(t6);
SamplerState round_ : register(s1);

/// The time as the wallpaper has drawn it (`behind.rs`), white ink on nothing, and nothing at all when the clock is another one.
Texture2D<float4> timeFace : register(t7);
static const float FACE_INK = 0.81; // how much of its height the digits are, in its middle

/// Lays the time in where only the sky has been painted, so that all that is painted after stands in front of it.
/// `middle` is the middle of the digits and `high` their height. A narrow screen makes them smaller.
float3 behindClock(float3 color, float2 p, float wide, float middle, float high, float3 ink, float strength) {
    float2 box = float2(3.2, 1) * high / FACE_INK;
    box *= min(1, wide * 0.94 / box.x);
    float2 uv = float2(p.x - wide * 0.5, middle - p.y) / box + 0.5;
    if (look.z > 0.5) uv.x = 1 - uv.x; // a mirrored picture keeps readable digits
    [branch] if (all(uv > 0) && all(uv < 1)) color = lerp(color, ink, timeFace.SampleLevel(smooth_, uv, 0).a * strength);
    return color;
}

// What is tuned after the map files.
static const float LAMP_FLOOR = 0.02;                 // a light in the night maps below this is black
static const float LAMP_GLOW = 0.35;                  // the glow over big cities
static const float GLOBE_LAMPS = 1.5;                 // gain of the lights on the globe in the window
static const float SUNRISE_LAMPS = 1.1;               // gain of the lights in the blue still
static const float AURORA_LAMPS = 0.5;                // gain of the lights under the northern lights
static const float DISC_LAMPS = 0.35;                 // gain of the lights on the earth seen from the moon
static const float SEA_FROM = 0.12, SEA_FULL = 0.40;  // the part of its blue by which the day map is bluer than red and green over sea
static const float SEA_CALM = 0.85;                   // how far the drawn sea floor of the day map is evened out
static const float CLOUD_FROM = 0.04, CLOUD_FULL = 0.85; // the cloud map from clear sky to white
static const float CLOUD_SHIFT_GLOBE = 0.0;           // turns the clouds eastward over the globe, 1 is all the way round
static const float CLOUD_SHIFT_SUNRISE = 0.139;       // the same for the blue still, to keep the delta clear
static const float CLOUD_SHIFT_AURORA = 0.264;        // the same for the green still, to keep the coasts clear
static const float MARS_GAIN = 1.1;                   // how bright Mars is against its map
static const float MOON_SEA = 0.42, MOON_HIGH = 0.78; // the moon map's values of the seas and the highlands

static const float PI = 3.14159265;

// Every scene answers the hand in a way of its own. In these few the whole picture is also pulled along with it.
#define PULLS (SCENE == 2 || SCENE == 17 || SCENE == 29 || SCENE == 38)

float4 corners(uint i : SV_VertexID) : SV_Position {
    return float4(float2((i << 1) & 2, i & 2) * float2(2, -2) + float2(-1, 1), 0, 1);
}

float3 hex(uint c) {
    float3 s = float3(c >> 16 & 255, c >> 8 & 255, c & 255) / 255.0;
    return -log(max(1 - pow(min(s, 0.985), 1.22), 0.0001)) / 1.55; // what becomes this colour at the end of `picture`
}

/// The side of the moon that faces us, at a place of its disc of radius 1 with north up. `r` is what that is on the screen.
float3 moonFace(float2 u, float r) {
    float v = moonMap.SampleLevel(round_, float2(u.x, -u.y) * 0.5 + 0.5, max(log2(128 / (r * size.y)), 0)).r;
    return lerp(hex(0xb2b0ac), hex(0xf6f2e8), saturate((v - MOON_SEA) / (MOON_HIGH - MOON_SEA)));
}

// Hash without Sine by David Hoskins, see THIRD-PARTY.txt.
float hash(float2 p) {
    float3 q = frac(float3(p.xyx) * 0.1031);
    q += dot(q, q.yzx + 33.33);
    return frac((q.x + q.y) * q.z);
}

float noise(float2 p) {
    float2 i = floor(p), f = frac(p);
    f = saturate(f * f * f * (f * (f * 6 - 15) + 10)); // a hair over 1 would give less than nothing, which has no root and no power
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

/// Up in `rise` seconds and slowly down again. Nothing is left after about six times `fall`.
float bump(float age, float rise, float fall) {
    return smoothstep(0, rise, age) * exp(-max(age - rise, 0) / fall);
}

/// Something that has been let go and swings until it rests: 1 at first, `turns` times back and forth in `rest` seconds.
float spring(float age, float rest, float turns) {
    return exp(-5 * age / rest) * cos(2 * PI * turns * age / rest);
}

/// The latest press within `reach` of a place: x, y, seconds since (99 if there is none) and kind, see `marks`.
float4 pressed(float2 at, float reach) {
    float4 found = float4(at, 99, 0);
    [loop] for (int k = 15; k >= 0; k--) {
        if (marks[k].z < 98 && distance(marks[k].xy, at) < reach) found = marks[k];
    }
    return found;
}

/// What is left of the drags before the latest press. Each went from its press to where it was let go, and since then
/// (1 + `on` * t) * exp(-`home` * t) of that is left. None of them counts after `most` seconds.
float2 earlierDrags(float most, float on, float home) {
    float2 left = 0;
    int k = 16;
    [loop] for (int j = 1; j < 16 && marks[j - 1].z < most; j++) {
        // Where it was let go is its newest point, and all of its points are older than the press after it.
        [loop] while (k < 64 && marks[k].z <= marks[j - 1].z) k++;
        if (k > 63 || marks[k].z >= most) break;
        float t = marks[k].z;
        if (marks[j].w > 1.5 && t <= marks[j].z) left += (marks[k].xy - marks[j].xy) * (1 + on * t) * exp(-home * t);
    }
    return left;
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
#if SCENE == 7
    float2 fall = p - blob; // the drop leaves a wet line behind it
    now.w = max(now.w, exp(-dot(fall, fall) / 0.00012) * mass * 0.9);
#endif
    return now;
}

// ---------- Norrsken ----------

// ---------- Horisont ----------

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

// ---------- Eldflugor ----------

// ---------- Ringed giants (Rymden and Planeten share these) ----------

/// How much of the stretch from a to b lies within the width w around r.
float within(float r, float a, float b, float w) {
    return saturate((min(r + 0.5 * w, b) - max(r - 0.5 * w, a)) / w);
}

/// Saturn's rings: how much they stop of light that goes straight through at r equatorial radii from the middle,
/// as a mean over the width w. Grooves narrower than w fade into their mean, so nothing shimmers.
float2 ringDepth(float r, float w, uniform int detail) {
    w = max(w, 0.0012);
    static const float F[5] = { 31, 71, 163, 389, 911 }, W[5] = { 0.30, 0.25, 0.20, 0.15, 0.10 };
    float g = 0;
    for (int k = 0; k < detail; k++) g += W[k] * smoothstep(0.55, 0.20, F[k] * w) * (noise(float2(r * F[k], 3.7 * k + 1)) - 0.5);
    float c = within(r, 1.239, 1.527, w) * (0.05 + 0.07 * smoothstep(1.24, 1.52, r)) * (1 + 1.7 * g);
    float b = within(r, 1.527, 1.951, w) * (1.0 + 0.9 * smoothstep(1.60, 1.70, r) + 2.2 * smoothstep(1.70, 1.76, r) - 1.6 * smoothstep(1.85, 1.90, r)) * (1 + 1.5 * g);
    float d = within(r, 1.960, 2.027, w) * 0.09 * (1 + 1.7 * g);
    float a = within(r, 2.027, 2.2695, w) * (0.80 - 0.30 * smoothstep(2.03, 2.20, r)) * (1 + 0.7 * g) * (1 - within(r, 2.2122, 2.2176, w));
    float f = within(r, 2.3245, 2.3275, w) * 0.06;
    return float2(c + b + d + a + f, g);
}

/// The colour of the cloud tops at height h along the pole (-1 south, 1 north) and longitude `lon`.
float3 giantClouds(float h, float lon, float fine, float spin, uniform int kind) {
    float v = h + (noise(float2(lon * 2.2 + spin * 2.2, h * 8 + 3)) - 0.5) * 0.030 * (1 - h * h);
    float still = smoothstep(0.97, 0.80, abs(h));
    float streak = smoothstep(0.55, 0.20, 34 * fine) * (noise(float2(lon * 3.1 + spin * 3.1, h * 34)) - 0.5)
        + 0.7 * smoothstep(0.55, 0.20, 83 * fine) * (noise(float2(lon * 6.3 + spin * 5.0 + 9, h * 83)) - 0.5);
    float3 color;
    if (kind == 0) {
        // Saturn: butterscotch, many narrow belts of low contrast, a broad pale belt at the equator, greyer poles.
        float b = 0.50 * noise(float2(v * 6.5 + 11, 1)) + 0.32 * noise(float2(v * 15 + 5, 2)) + 0.18 * noise(float2(v * 37, 3));
        color = lerp(hex(0xb8935c), hex(0xe2c890), smoothstep(0.32, 0.68, b));
        color = lerp(color, hex(0xecd9a6), 0.75 * exp(-v * v / 0.022));
        color = lerp(color, hex(0xa89f88), smoothstep(0.65, 0.98, abs(v)));
        color *= 1 + 0.16 * streak * still;
    } else {
        // A colder giant: pale blue-grey with a few broad faint belts, bluest in the north, sand-coloured at the equator.
        float b = 0.60 * noise(float2(v * 3.6 + 4, 5)) + 0.28 * noise(float2(v * 9 + 2, 6)) + 0.12 * noise(float2(v * 23, 7));
        color = lerp(hex(0x7d97ab), hex(0xc3d2d2), smoothstep(0.30, 0.70, b));
        color = lerp(color, hex(0xd6cfb4), 0.55 * exp(-(v + 0.08) * (v + 0.08) / 0.030));
        color = lerp(color, hex(0x6c8fb6), 0.55 * smoothstep(0.15, 0.85, v));
        color *= 1 + 0.12 * streak * still;
    }
    return color;
}

/// A flattened giant with Saturn's rings, lit by one sun far away: what it sends (rgb, already times how much it covers) and how much it hides (a).
/// `d` is the place from its middle in equatorial radii, turned so that the pole points up; `px` one dot in the same measure;
/// `s` the sine of how far the pole leans towards us (never 0); `flat_` pole radius over equator radius; `L` towards the sun.
float4 giant(float2 d, float px, float s, float flat_, float3 L, float spin, float3 ice, uniform int kind) {
    float c = sqrt(1 - s * s);
    float3 A = float3(0, c, s);
    float la = dot(L, A), mu0 = max(abs(la), 0.02), mu = abs(s), side = la < 0 ? -1 : 1;
    float same = smoothstep(-0.02, 0.02, la * sign(s)); // 1 when the sun lights the face of the rings that we see
    float k = 1 / (flat_ * flat_) - 1, q = sqrt(flat_ * flat_ * c * c + s * s);

    // The ball.
    float e = length(float2(d.x, d.y / q)), cover = saturate((1 - e) / (1.3 * px) + 0.5);
    float3 ball = 0;
    [branch] if (cover > 0) {
        float a_ = 1 + k * s * s, b_ = k * d.y * c * s, c_ = dot(d, d) + k * d.y * d.y * c * c - 1;
        float z = (-b_ + sqrt(max(b_ * b_ - a_ * c_, 0))) / a_;
        float3 P = float3(d, z);
        float pa = dot(P, A);
        float3 N = normalize(P + k * pa * A);
        float2 east = float2(P.x, c * z - s * d.y);
        east.y += step(dot(east, east), 1e-6) * 1e-3;
        float3 gas = giantClouds(clamp(pa / flat_, -1, 1), atan2(east.x, east.y), px / max(N.z, 0.12), spin, kind);
        // The shadow of the rings: from here towards the sun, through their plane.
        float t = -pa / (side * mu0);
        float shade = exp(-ringDepth(length(P + max(t, 0) * L), max(2.5 * px / mu0, 0.004), 3).x / mu0 * step(0, t));
        float lit = saturate((dot(N, L) + 0.06) / 1.06);
        float bright = lit / pow(max(lit, 1e-3), 0.15) * pow(max(N.z, 0.02), 0.28) * shade;
        ball = gas * lerp(float3(1.0, 0.70, 0.48), 1, smoothstep(0.0, 0.40, lit)) * bright * 1.05;
        // Light from the lit face of the rings falls on the night side of the half that faces it.
        ball += gas * ice * 0.10 * smoothstep(0.0, 0.5, pa * side) * (1 - lit) * mu0 / (mu0 + 0.3);
    }

    // The rings.
    float rr = length(float2(d.x, d.y / s));
    float4 ring = 0;
    [branch] if (rr > 1.2 && rr < 2.36) {
        float wr = px * length(float2(d.x, d.y / (s * s))) / rr;
        float2 grooved = ringDepth(rr, wr, 5);
        float tau = grooved.x;
        // The shadow of the ball, which is a sphere once the pole is stretched out.
        float3 Q = float3(d, -d.y * c / s), sun = L + (1 / flat_ - 1) * la * A;
        float along = dot(Q, sun), miss = sqrt(max(rr * rr - along * along / dot(sun, sun), 0));
        float dark = smoothstep(1 + 2 * px + 0.004, 1 - 2 * px - 0.004, miss) * step(along, 0);
        float x = tau * (1 / mu0 + 1 / mu);
        float front = (1 - exp(-x)) * (0.62 + 0.38 * L.z) * (1 + 0.7 * grooved.y), through = 1.2 * x * exp(-0.5 * x) * (0.75 - 0.25 * L.z);
        float3 tint = lerp(float3(0.42, 0.37, 0.33), float3(1.0, 0.93, 0.80), smoothstep(1.50, 1.56, rr) * (1 - 0.6 * within(rr, 1.951, 2.027, wr)));
        tint = lerp(tint, float3(0.88, 0.86, 0.82), smoothstep(1.98, 2.05, rr)) * ice;
        ring = float4(tint * 2 * mu0 / (mu0 + mu) * lerp(through, front, same) * (1 - dark), 1 - exp(-tau / mu));
    }
    bool before = d.y * s < 0;
    return before ? float4(ball * cover * (1 - ring.a) + ring.rgb, 1 - (1 - cover) * (1 - ring.a))
                  : float4(ring.rgb * (1 - cover) + ball * cover, 1 - (1 - cover) * (1 - ring.a));
}

// ---------- Rymden ----------

/// A shooting star that set off from `from` along `way` and would fly `reach` in all: a head, a tail that thins
/// out behind it, and embers that hang where it passed.
float3 flung(float2 p, float2 from, float2 way, float age, float reach) {
    float2 rel = p - from;
    float along = dot(rel, way), aside = dot(rel, float2(-way.y, way.x));
    float3 color = 0;
    [branch] if (age < 4 && abs(aside) < 0.14 && along > -0.14 && along < reach + 0.14) {
        float gone = reach * (1 - exp(-1.5 * age)), behind = gone - along, burn = smoothstep(2.0, 0.6, age);
        float long_ = min(gone, 0.55 * burn) + 0.001, t = saturate(behind / long_), width = 0.0042 * (1 - t) + 0.0008;
        float tail = exp(-aside * aside / (width * width)) * (1 - t) * (1 - t) * step(0, behind);
        float2 head = float2(behind, aside);
        color = lerp(float3(1.0, 0.93, 0.80), float3(0.30, 0.45, 1.0), t) * tail * 2.4;
        color += float3(0.85, 0.92, 1.0) * (exp(-dot(head, head) * 16000) * 3 + exp(-dot(head, head) * 700) * 0.45);
        color *= burn * smoothstep(0.0, 0.04, age);
        // The flash where it was lit.
        float2 cross_ = abs(rel);
        color += float3(0.8, 0.9, 1.0) * (exp(-cross_.y * 700 - cross_.x * 45) + exp(-cross_.x * 700 - cross_.y * 45) + exp(-dot(rel, rel) * 3000)) * bump(age, 0.04, 0.14) * 1.6;
        // Embers: each lies where the head went by, glitters, drifts and cools.
        float cell = floor(along / 0.022), seed = hash(float2(cell, from.x * 37));
        float since_ = age + log(max(1 - (cell + 0.5) * 0.022 / reach, 0.001)) / 1.5;
        float2 ember = float2(along - (cell + 0.3 + 0.4 * seed) * 0.022, aside - (hash(float2(cell, 7)) - 0.5) * (0.012 + 0.030 * since_));
        color += lerp(float3(1.0, 0.82, 0.55), float3(1.0, 0.35, 0.30), saturate(since_ * 0.7)) * exp(-dot(ember, ember) * 160000)
            * step(0, since_) * step(0, cell) * exp(-since_ * 1.7) * (0.65 + 0.35 * sin(since_ * 23 + seed * 50)) * smoothstep(4.0, 2.5, age) * 2.2;
    }
    return color;
}

/// The stars that the hand has lit and thrown.
float3 thrown(float2 p, float wide) {
    float3 color = 0;
    // A press lights one, which sets off towards the open sky.
    [loop] for (int k = 0; k < 16; k++) {
        float2 m = marks[k].xy;
        if (marks[k].z >= 4) break;
        float2 way = float2(m.x < wide * 0.5 ? 1 : -1, m.y > 0.35 ? -0.5 : 0.5) * float2(0.75 + 0.35 * hash(m * 91), 0.7 + 0.6 * hash(m * 57));
        color += flung(p, m, normalize(way), marks[k].z, 1.0);
    }
    // A drag throws one more from where it was let go, the way the hand went and as hard.
    [loop] for (int k = 0; k < 2; k++) {
        [branch] if (marks[k].w > 1.5 && marks[k].z < 12 && (k > 0 || held == 0)) {
            float newer = k > 0 ? marks[0].z : 0;
            float2 to = freed_at;
            float age = freed;
            // Once the next drag has been let go, the last point of this one tells.
            if (!(freed > newer && freed < marks[k].z)) {
                [loop] for (int i = 16; i < 64; i++) {
                    if (marks[i].z > newer) { to = marks[i].xy; age = marks[i].z; break; }
                }
            }
            float2 way = to - marks[k].xy;
            float far = length(way);
            [branch] if (far > 0.04) color += flung(p, to, way / far, age, 0.7 + far * 1.2);
        }
    }
    return color;
}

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
    float big = 0.135 * min(1, wide / 1.25);
    float2 middle = float2(wide - max(wide * 0.20, 2.45 * big), 0.27);
    float2 c = (p + shift * 0.14 - middle) / big;
    float3 sun = normalize(lerp(float3(-0.8, -0.1, 0.45), float3((pointer - middle) * 2.2, 0.55), alive));
    [branch] if (dot(c, c) < 5.7) {
        float4 g = giant(turned(c, -0.42), 1 / (size.y * big), 0.40, 0.90, float3(turned(sun.xy, -0.42), sun.z), time * 0.012, 1.0, 0);
        color = color * (1 - g.a) + g.rgb;
    }
    // A small moon outside the rings, in their plane.
    float2 m = (c - turned(float2(-3.05, 0.10), 0.42)) / 0.05;
    float mm = dot(m, m);
    [branch] if (mm < 1.2) {
        float3 n = float3(m, sqrt(saturate(1 - mm)));
        color = lerp(color, float3(0.80, 0.78, 0.74) * saturate(dot(n, sun)) * (0.8 + 0.4 * noise(m * 3 + 5)), saturate((1 - sqrt(mm)) * 0.05 * size.y * big + 0.5));
    }
    // A shooting star now and then, and those of the hand.
    float turn = floor(time / 11), age = frac(time / 11) * 11;
    float2 way = normalize(float2(hash(float2(turn, 3)) - 0.5, -0.45));
    float2 rel = p - float2(wide * hash(float2(turn, 1)), 0.75 + 0.25 * hash(float2(turn, 2))) - way * age * 1.1;
    float behind = -dot(rel, way), aside = abs(dot(rel, float2(way.y, -way.x)));
    color += smoothstep(1.1, 0.3, age) * float3(0.85, 0.92, 1.0) * (exp(-aside * 900) * exp(-max(behind, 0) * 9) * step(0, behind) * step(behind, age * 1.1) + exp(-dot(rel, rel) * 30000)) * 1.4;
    [branch] if (marks[0].z < 12) color += thrown(p, wide);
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

static const float FALL = 3.2; // seconds a thrown star takes to reach the hole

/// How far from the hole a thrown star is when `part` of its fall has passed, having started `out_` away.
float4 fallen(float4 part, float4 out_) {
    return 1.6 + (out_ - 1.6) * pow(max(1 - part, 0.0001), 0.55);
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
    // A press throws a star in where it points. The four latest are followed at once, one in each part of these:
    // its angle around the hole, how far out it began, how much of the fall has passed, and how long ago it was thrown.
    float4 ages = float4(marks[0].z, marks[1].z, marks[2].z, marks[3].z), parts = saturate(ages / FALL), outs, angles;
    float flash = 0, shown = 0, halo = 0, trail = 0, heat_ = 0;
    [unroll] for (int k = 0; k < 4; k++) {
        float2 m = turned(marks[k].xy - float2(wide * 0.5, 0.5), 0.24);
        float2 to = (m.x * right.xz + m.y * 2.4 * normalize(ahead.xz)) * 12.5;
        outs[k] = clamp(length(to), 5.0, 9.5);
        angles[k] = atan2(to.y, to.x);
    }
    angles += 4.5 * parts + 6.5 * parts * parts * parts;
    [loop] for (int j = 0; j < 16; j++) {
        if (marks[j].z > 8) break;
        flash = max(flash, bump(marks[j].z - FALL + 0.15, 0.15, 0.45));
    }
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
            [branch] if (ages.x < FALL + 0.7 && out_ < 13) {
                // The stars themselves: how near the ray goes past each, where it goes through their plane.
                float3 line_of = normalize(next - x);
                float4 radii = fallen(parts, outs), off_x = cos(angles) * radii - c.x, off_z = sin(angles) * radii - c.z;
                float4 along = off_x * line_of.x + off_z * line_of.z, d = off_x * off_x + off_z * off_z - along * along;
                float4 there = step(ages, FALL) * smoothstep(1.0, 0.82, parts) * clear_, core = exp(-d * 15) * there, round_ = exp(-d * 5) * there;
                [unroll] for (int j = 0; j < 4; j++) {
                    if (core[j] > shown) heat_ = parts[j];
                    shown = max(shown, core[j]);
                }
                halo = max(halo, max(max(round_.x, round_.y), max(round_.z, round_.w)));
                // Behind each star a long arc of it, pulled out more the nearer it comes.
                float4 behind = frac((angles - atan2(c.z, c.x)) / (2 * PI)) * 2 * PI;
                float4 long_ = min(4.5 * parts + 6.5 * parts * parts * parts, 0.5 + 4.5 * parts * parts), left = saturate(1 - behind / max(long_, 0.001));
                float4 off = (out_ - fallen(saturate(parts - behind / (4.5 + 19.5 * parts * parts)), outs)) / (0.07 + 0.22 * left);
                float4 line_ = exp(-off * off) * left * sqrt(left) * smoothstep(FALL + 0.7, FALL - 0.1, ages) * clear_;
                [unroll] for (int k = 0; k < 4; k++) {
                    if (line_[k] > trail) heat_ = max(heat_, parts[k] * 0.8);
                    trail = max(trail, line_[k]);
                }
            }
            if (out_ > 2.5 && out_ < 10.5) {
                float there = smoothstep(2.5, 3.2, out_) * smoothstep(10.5, 5.0, out_);
                float thick = saturate(glowing(c.xz, out_) * there);
                float heat = saturate(1.15 - (out_ - 2.5) / 6.5);
                float3 tint = lerp(float3(0.95, 0.16, 0.03), float3(1.0, 0.56, 0.18), smoothstep(0.0, 0.55, heat));
                tint = lerp(tint, float3(1.0, 0.92, 0.80), smoothstep(0.55, 1.0, heat));
                // The side that comes towards us is brighter.
                float toward = dot(normalize(cross(float3(0, 1, 0), c)), normalize(v));
                float beam = pow(saturate(1 - 0.48 * toward / sqrt(out_ * 0.4)), 3);
                color += clear_ * thick * tint * beam * (0.35 + 3.4 * heat * heat) * (1 + 2.8 * flash * smoothstep(10.5, 3.0, out_));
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
    color += float3(1.0, 0.62, 0.30) * exp(-pow((nearest - 1.5) * 7, 2)) * 0.22 * clear_ * (1 + 9 * flash); // the ring of light that has gone around
    color += float3(1.0, 0.45, 0.16) * exp(-dot(q, q) * 7) * 0.055 * smoothstep(1.0, 3.0, nearest);
    [branch] if (marks[0].z < 8) {
        color += float3(1.0, 0.80, 0.62) * flash * clear_ * (0.16 * exp(-dot(q, q) * 4) + 0.55 * exp(-pow((length(q) - 0.19) * 30, 2)));
        // Blue-white when thrown, and redder the deeper it gets.
        float3 hot = lerp(float3(0.30, 0.62, 2.2), float3(1.9, 0.30, 0.16), smoothstep(0.65, 1.0, heat_));
        color = lerp(color, hot, saturate(trail * 1.2));
        color = lerp(color, hot + 1.4 * smoothstep(0.35, 1.0, shown), saturate(shown * 1.5)) + hot * halo * 0.34;
        // The glint where it was thrown from.
        [loop] for (int j = 0; j < 16; j++) {
            float age = marks[j].z;
            if (age > 0.9) break;
            float2 rel = abs(p - lerp(marks[j].xy, float2(wide * 0.5, 0.5), 0.12 * age));
            float glint = exp(-rel.y * 500 - rel.x * 55) + exp(-rel.x * 500 - rel.y * 55) + exp(-dot(rel, rel) * 2500);
            color += float3(0.55, 0.75, 1.0) * glint * smoothstep(0.0, 0.05, age) * smoothstep(0.9, 0.15, age) * 1.6;
        }
    }
    return 1 - exp(-color * 1.25);
}

// ---------- Neonstad ----------

float3 neon(float seed) {
    return seed < 0.34 ? float3(1.0, 0.16, 0.58) : seed < 0.68 ? float3(0.10, 0.85, 1.0) : seed < 0.86 ? float3(0.66, 0.30, 1.0) : float3(1.0, 0.62, 0.18);
}

/// What a press has done to the neon of the tower from `left` to `left + broad`: its colour (rgb) as it stutters like a bad tube
/// and takes another for some seconds, and in w how long ago the press was (99 when none). `colour` is its own.
float4 struckNeon(float left, float broad, float wide, int i, float3 colour, out float on) {
    float4 found = float4(colour, 99);
    on = 1;
    [loop] for (int k = 0; k < 8; k++) {
        float age = marks[k].z;
        // Where the tower stood when it was pressed: the nearer ones shift as the pointer moves.
        float off = marks[k].x + 0.018 * i * (marks[k].x - wide / 2) - left;
        if (age > 6 || off < 0 || off >= broad) continue;
        float tick = floor(age * 18), chance = hash(float2(tick, left * 90));
        // It catches little by little, holds, and stutters its way back.
        float turn = age < 3 ? age / 0.7 : abs(age - 5.4) / 0.5;
        on = turn < 1 && age > 0.15 ? step(chance, 0.15 + 0.7 * turn) : 0.93 + 0.07 * sin(age * 47);
        float pick = hash(marks[k].xy * 71);
        float3 other = pick < 0.34 ? float3(0.10, 0.85, 1.0) : pick < 0.67 ? float3(0.30, 1.0, 0.35) : float3(1.0, 0.16, 0.58);
        if (distance(other, colour) < 0.4) other = float3(1.0, 0.62, 0.18);
        found = float4(age > 0.15 && age < 5.4 ? other : colour, age);
        break;
    }
    return found;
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
        // Strips of neon along some of the edges and roofs. A press on a tower lights all of its own, or ones it never had.
        bool own = seed > 0.45 && i > 0;
        float3 colour = neon(hash(float2(id, i + 19)));
        float4 struck = float4(colour, 99);
        float on = 1;
        [branch] if (i > 0 && marks[0].z < 6) struck = struckNeon((id - i * 41.3) * broad, broad, wide, i, colour, on);
        float borrowed = smoothstep(6.0, 5.0, struck.w); // what it was not born with goes out again
        if (own || borrowed > 0) {
            float edge = min(abs(in_ - gap - 0.03), abs(1 - gap - 0.03 - in_)) * broad;
            float3 tube = struck.rgb;
            float flicker = struck.w < 6 ? on : 0.85 + 0.15 * step(0.1, frac(time * 0.23 + other * 7));
            wall += tube * flicker * (exp(-edge * edge * 1.1e6) * 1.1 + exp(-edge * 260) * 0.22) * (own && other > 0.6 ? 1 : borrowed);
            wall += tube * flicker * (exp(-pow((roof - p.y - 0.004) * 900, 2)) + exp(-abs(roof - p.y) * 170) * 0.30) * (own ? 1 : borrowed);
            // Its light washes down the front.
            wall += tube * on * borrowed * (0.07 + 0.30 * exp(-max(roof - p.y, 0) * 14));
        }
        // A sign on the tallest ones in front.
        if (i == 2 && seed > 0.62) {
            float2 sign_ = float2((in_ - 0.5) / 0.20, (roof - p.y - 0.085) / 0.048);
            float frame_ = max(abs(sign_.x), abs(sign_.y));
            float3 tube = struck.w > 0.15 && struck.w < 5.4 ? struck.rgb : neon(hash(float2(id, 5)));
            float glyphs = step(0.5, hash(floor(float2(sign_.x * 2.5, sign_.y * 5) + id * 3))) * step(frame_, 0.78);
            wall = lerp(wall, tube * (0.12 + 0.85 * glyphs * on), step(frame_, 1.0) * 0.92);
            wall += tube * exp(-abs(frame_ - 1) * 16) * 0.75 * on;
        }
        color = lerp(color, wall, inside);
        // And into the night around it.
        float2 beside = float2(max(abs(in_ - 0.5) - (0.5 - gap), 0) * broad, max(p.y - roof, 0));
        color += struck.rgb * on * borrowed * exp(-length(beside) * 38) * 0.30 * (1 - inside);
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
    q.x += swell * (0.006 + depth * 0.085);
    q.y += swell * depth * 0.22;
    float3 color = skyline(q, wide, shore) * 0.55 + skyline(q + float2(0.004, 0.012 + depth * 0.12), wide, shore) * 0.28;
    color *= lerp(0.96, 0.34, saturate(depth / shore)) * float3(0.92, 0.90, 1.05);
    float glint = pow(saturate(noise(float2(p.x * 46, p.y * 420 - time * 1.4))), 9);
    color += glint * exp(-abs(p.x - wide / 2) * 4.5) * float3(1.0, 0.45, 0.55) * 1.1;
    return color + float3(1.0, 0.45, 0.50) * exp(-depth * 420) * 0.30;
}

// ---------- Regn ----------

/// Height of the water at a place on the glass, and in y how much mist is gone.
float2 water(float2 p, float wide) {
    float tall = 0, dry = 0;
    // Small drops that come and go where they are.
    for (int k = 0; k < 2; k++) {
        float2 grid = p * (k ? 62 : 34) + k * 9.7, cell = floor(grid), at = frac(grid) - 0.5;
        float seed = hash(cell), age = frac(time * 0.035 + seed * 11);
        float2 place = (float2(hash(cell + 5), hash(cell + 13)) - 0.5) * 0.26;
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
        float line_ = (id + 0.5 + bend * 0.20 - l * 7.31) * broad;
        float sway = 0.075 * broad * (sin(p.y * 23 + turn * 5 + seed * 30) + 0.5 * sin(p.y * 51 + seed * 9));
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
    float2 grid = p * 88, cell = floor(grid), at = frac(grid) - 0.5 - (float2(hash(cell + 2), hash(cell + 6)) - 0.5) * 0.15;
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

/// Where a press shakes the cherry trees: on the crown itself, or else on the crown nearest to it, at its hem.
float2 shaken(float2 at, float wide) {
    bool other = at.x > wide * 0.6;
    float x = other ? clamp(at.x, wide * 0.80, wide - 0.06) : clamp(at.x, 0.06, wide * 0.30);
    float hem = other ? 0.72 + 0.30 * smoothstep(0.0, wide * 0.30, wide - x) : 0.55 + 0.42 * smoothstep(0.0, wide * 0.46, x);
    return float2(x, clamp(at.y, hem + 0.04, 0.97));
}

float3 sakura(float2 p, float wide) {
    const float shore = 0.235;
    const float2 stand = float2(wide * 0.765, 0.150);
    float2 q = p;
    float depth = shore - p.y;
    float swell = 0;
    if (depth > 0) {
        swell = (noise(float2(p.x * 9, p.y * 150 - time * 0.6)) - 0.5) * (0.010 + depth * 0.09);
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

    // Cherry trees in front. A press makes the boughs there swing.
    float2 wind = p + float2(sin(time * 0.7 + p.x * 5), cos(time * 0.9 + p.x * 7)) * 0.0022;
    [branch] if (marks[0].z < 14) [loop] for (int s = 0; s < 16; s++) {
        float age = marks[s].z;
        if (age >= 3) continue;
        float2 d = p - shaken(marks[s].xy, wide);
        wind += exp(-dot(d, d) * 18) * exp(-2.2 * age) * sin(24 * age) * float2(0.017, 0.010);
    }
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
    // The shower that a shaken tree lets go of: it flutters down and lies on the water for a while.
    [branch] if (marks[0].z < 14) [loop] for (int s = 0; s < 16; s++) {
        float4 m = marks[s];
        if (m.z >= 14) continue;
        float2 from = shaken(m.xy, wide);
        // Only the part of the air and the water where its petals can be by now.
        if (p.x < from.x - 0.26 || p.x > from.x + 0.24 + 0.026 * m.z) continue;
        if (p.y > from.y + 0.14 - 0.09 * max(m.z - 2.4, 0) && p.y > 0.14) continue;
        if (p.y < from.y - 0.25 - 0.21 * m.z) continue;
        float press = floor(m.x * 97 + m.y * 57);
        [loop] for (int n = 0; n < 52; n++) {
            float a = hash(float2(n, press)), b = hash(float2(n, press + 17)), c = hash(float2(n, press + 39));
            float t = m.z - 1.8 * b * b * b;
            if (t < 0) continue;
            float2 at = from + float2((a - 0.5) * 0.24, (c - 0.5) * 0.11);
            float speed = 0.10 + 0.11 * c, rest = 0.012 + 0.11 * frac(a * 7.3 + c * 3.1);
            float lands = (at.y - rest) / speed + 0.33, air = min(t, lands), kick = (1 - exp(-3 * air)) / 3;
            float afloat = smoothstep(lands - 0.25, lands, t);
            // Shaken loose, it is thrown out a little before the air has it.
            float2 flung = float2(frac(a * 13.1 + b) - 0.5, frac(c * 11.7 + b) - 0.35) * float2(0.42, 0.26) * kick;
            at.y = max(at.y + flung.y - speed * (air - kick), rest) + 0.0012 * sin(time * 1.7 + n) * afloat;
            at.x += flung.x + 0.022 * air + 0.028 * sin(air * (2 + 2 * c) + a * 6.3) * saturate(air) + 0.006 * (t - air);
            [branch] if (abs(p.x - at.x) + abs(p.y - at.y) > 0.03) continue;
            float2 o = turned(p - at, lerp(t * (1.2 + 2.5 * a) + n, 0, afloat)) / (0.0085 + 0.0070 * b);
            o.y /= lerp(0.40 + 0.55 * abs(sin(t * (3 + 2 * b) + n)), 0.36, afloat);
            float leaf = smoothstep(1.0, 0.78, length(o) + 0.25 * step(0.72, o.x) * step(abs(o.y), 0.17));
            float3 tint = lerp(float3(1.55, 0.42, 0.72), float3(2.2, 1.55, 1.70), c) * (0.82 + 0.25 * o.x);
            color = lerp(color, tint, leaf * smoothstep(0.0, 0.08, t) * smoothstep(13.6, 10.0 + 2 * b, m.z));
        }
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

/// How much the sea has smoothed out again what was made in the sand at `at`, `age` seconds ago, as the newest of `newer` presses.
float washed(float2 at, float age, int newer) {
    // The waves of the sea itself, at the last time that one ran all the way up.
    float beat = time * 0.125, ran = floor(beat - 0.5) + 0.5, when = ran * 8;
    float low = 0.151 + 0.018 * sin(at.x * 2.1 + 1) + 0.012 * noise(float2(at.x * 7, when * 0.10)) - 0.020 * clouds(float2(at.x * 11 + floor(ran + 0.5) * 7, 4), 4);
    float gone = smoothstep(low - 0.006, low + 0.006, at.y) * step(time - when, age * pace);
    // And those that a press on the water has sent in.
    [loop] for (int k = 0; k < newer; k++) {
        float4 m = marks[k];
        if (m.z >= 12 || m.z >= age || m.y < 0.17) continue;
        float dx = at.x - m.x;
        gone = max(gone, smoothstep(0.155, 0.175, at.y + 0.075 * exp(-dx * dx * 45)) * smoothstep(1.6, 2.0, m.z));
    }
    return gone;
}

/// A bare foot, `q` in half feet: less than nothing inside.
float sole(float2 q) {
    float ball = length((q - float2(0.02, 0.22)) / float2(0.46, 0.40)) - 1, heel = length((q - float2(-0.03, -0.62)) / float2(0.33, 0.34)) - 1;
    float waist = length((q - float2(0.10, -0.22)) / float2(0.27, 0.52)) - 1;
    float d = blend(blend(ball, waist, 0.35), heel, 0.35) * 0.36;
    for (int t = 0; t < 5; t++) {
        d = min(d, length(q - float2(-0.33 + 0.175 * t, 0.83 - 0.035 * t * t + 0.03 * t)) - (t ? 0.095 - 0.008 * t : 0.15));
    }
    return d;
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
    // A press on the water sends a wave of its own in, and it runs far up the sand.
    float surge = 0;
    [branch] if (marks[0].z < 8 && p.y < far) [loop] for (int k = 0; k < 16; k++) {
        float4 m = marks[k];
        if (m.z >= 8 || m.y < 0.17) continue;
        float dx = p.x - m.x + 0.025 * (noise(float2(p.x * 24, k)) - 0.5);
        surge = max(surge, 0.075 * exp(-dx * dx * 45) * bump(m.z - 1.15, 0.55, 0.9));
    }
    front -= surge;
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
        // Two lines of foam on their way in.
        for (int k = 0; k < 2; k++) {
            float come = frac(beat * 0.5 + k * 0.5), y = lerp(0.315, 0.195, come) + 0.010 * sin(p.x * 3 + k * 4) + 0.006 * noise(float2(p.x * 12, k + floor(beat * 0.5 + k * 0.5)));
            float foam = smoothstep(0.011 * (0.4 + come), 0.0, abs(p.y - y)) * smoothstep(0.36, 0.60, clouds(float2(p.x * 26, p.y * 95 + time * 0.4), 5) + 0.22 * come) * sin(PI * come);
            sea = lerp(sea, float3(2.0, 1.45, 1.20), foam * 0.75);
        }
        [branch] if (marks[0].z < 2) [loop] for (int k = 0; k < 16; k++) {
            float4 m = marks[k];
            if (m.z >= 1.9 || m.y < 0.17) continue;
            // It rises where the water was pressed, and grows as it comes.
            float t = saturate(m.z / 1.45), come = t * (0.55 + 0.45 * t);
            float at = lerp(clamp(m.y, 0.23, 0.41), 0.165, come), near_ = saturate((0.43 - at) / 0.25);
            float dx = (p.x - m.x) / (0.17 + 0.15 * near_);
            if (abs(dx) >= 1) continue;
            float env = smoothstep(0.0, 0.08, m.z) * smoothstep(1.9, 1.35, m.z), hump = (1 - dx * dx) * (1 - dx * dx);
            float tall = (0.020 + 0.026 * near_) * hump * env;
            float torn = clouds(float2(p.x * 34 + k, p.y * 90 - m.z * 3), 4);
            float crest = at + tall * 0.7 + 0.010 * (torn - 0.5) * hump;
            float under = crest - p.y; // towards us from the crest
            // A glassy face with the light through its top, the shade it throws, and the white that breaks over it.
            float face = smoothstep(-0.002, 0.001, under) * smoothstep(tall * 1.5, tall * 0.6, under) * smoothstep(0.0, 0.004, tall);
            float trough = exp(-pow((under - tall * 1.55) / max(tall * 0.5, 1e-4), 2));
            sea *= 1 - 0.26 * trough * hump * env;
            sea = lerp(sea, lerp(float3(0.03, 0.18, 0.30), float3(0.30, 1.05, 0.80), pow(saturate(1 - under / max(tall * 1.3, 1e-4)), 1.8)), face * 0.92);
            float head = smoothstep(0.0, 0.008, tall * (0.10 + 1.7 * (torn - 0.40)) - abs(under + tall * 0.08)) * env;
            sea = lerp(sea, float3(2.5, 1.90, 1.65), saturate(head * 1.2));
            // Drops thrown up where it starts to break.
            float2 grid = float2(p.x, p.y - 0.05 * sin(saturate(m.z / 0.7) * PI)) * 190, cell = floor(grid);
            float drop = step(0.72, hash(cell + k)) * smoothstep(0.42, 0.15, length(frac(grid) - 0.5));
            sea = lerp(sea, float3(2.7, 2.1, 1.8), drop * smoothstep(tall * 1.4, 0, -under) * step(under, 0) * step(0.008, tall) * env);
        }
        color = sea;
        // The sand, dark and shining where the water has just been.
        float dry = front - p.y;
        float grain = hash(floor(p * 900)) * 0.10 + clouds(p * float2(9, 26), 4) * 0.35;
        float3 sand = float3(0.95, 0.52, 0.31) * (0.52 + grain) * lerp(1.0, 0.62, smoothstep(0.16, 0.0, p.y));
        float wet = smoothstep(0.060, 0.0, dry);
        [branch] if (wet > 0.001 && dry > -0.002) sand = lerp(sand, sand * 0.40 + evening(float2(p.x, far + dry * 1.6 + 0.14), sun) * 0.42, wet);
        // Footprints where the sand is pressed, and the line a drag writes in it.
        [branch] if ((marks[0].z < 12 || marks[16].z < 12) && p.y < 0.24 && dry > -0.002) {
            float3 deep_ = 0; // how deep it is here, a little further out and a little nearer
            [loop] for (int k = 0; k < 16; k++) {
                float4 m = marks[k];
                if (m.z >= 12 || m.y >= 0.17) continue;
                float big = 0.047 + 0.12 * max(0.17 - m.y, 0);
                float2 q = (p - m.xy) / float2(big, big * 0.82);
                if (dot(q, q) > 2.2) continue;
                q = turned(q, m.x > wide * 0.5 ? 0.22 : -0.22);
                q.x *= frac(m.x * 41 + m.y * 67) < 0.5 ? 1 : -1;
                float press = smoothstep(0.0, 0.12, m.z) * smoothstep(12.0, 8.0, m.z) * (1 - washed(m.xy, m.z, k));
                deep_ = max(deep_, press * smoothstep(0.10, -0.12, float3(sole(q), sole(q + float2(0, 0.15)), sole(q - float2(0, 0.15)))));
            }
            [loop] for (int k = 16; k < 63; k++) {
                float4 m = marks[k], n = marks[k + 1];
                if (m.z >= 9 || m.y >= 0.19) continue;
                float2 way = n.xy - m.xy;
                if (n.z >= 9 || dot(way, way) > 0.0049 || n.z - m.z > 0.5) way = 0;
                float2 to = p - m.xy;
                if (dot(to, to) > 0.0064) continue;
                float3 d;
                for (int i = 0; i < 3; i++) {
                    float2 at = to + float2(0, i == 0 ? 0 : i == 1 ? 0.004 : -0.004);
                    d[i] = length(at - way * saturate(dot(at, way) / max(dot(way, way), 1e-6)));
                }
                float left = smoothstep(9.0, 6.0, m.z);
                [branch] if (left > 0) deep_ = max(deep_, left * (1 - washed(m.xy, m.z, 16)) * smoothstep(0.0090, 0.0030, d));
            }
            float slope = deep_.y - deep_.z; // the wall that faces the low sun is lit, the other lies in shade
            sand *= 1 - 0.34 * deep_.x - 0.42 * max(-slope, 0);
            sand += float3(1.25, 0.62, 0.34) * max(slope, 0) * 0.85;
        }
        float edge = smoothstep(-0.0012, 0.0012, dry);
        color = lerp(color, sand, edge);
        float lace = smoothstep(0.024, 0.0, abs(dry + 0.007)) * smoothstep(0.36, 0.58, clouds(float2(p.x * 34, p.y * 80 - time * 0.2), 6) + 0.30 * smoothstep(0.006, 0.0, abs(dry)));
        color = lerp(color, float3(2.3, 1.75, 1.50), lace * 0.85);
    }
    float trees = palm(p, float2(wide * 0.875, 0.02), float2(wide * 0.795 + shift * 0.012, 0.755), 0.31);
    float2 smallPalm = (p - float2(wide * 0.932, 0)) * 1.55;
    trees = max(trees, palm(smallPalm, float2(0, 0), float2(0.068 * wide - 0.22 + shift * 0.016, 0.84), 0.77));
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

    // A blow breaks the crust: a star of jagged cracks and the small pieces around it, white hot and then cooling.
    float3 gobs = 0;
    [branch] if (marks[0].z < 15) {
        [loop] for (int k = 0; k < 16 && marks[k].z < 15; k++) {
            float age = marks[k].z, far = 1 / (1.24 - marks[k].y * 0.80), seed = hash(marks[k].xy) * 6.28;
            float2 from = float2((marks[k].x - wide / 2 + alive * (pointer.x - wide / 2) * 0.015) * far * 2.3, far * 3.1 + (time - age * pace) * 0.010);
            float2 v = ground - from;
            float d = length(v);
            [branch] if (d < 0.9) {
                float cool = exp(-age / 4.5) * smoothstep(15, 10, age), reach = 0.72 * sqrt(smoothstep(0, 0.30, age));
                float jag = d + (melt - 0.5) * 0.35 + (c.y - 0.5) * 0.12;
                float turn = atan2(v.y, v.x + 1e-5) * 2.5 + seed + (clouds(q * 5 + seed, 3) - 0.45) * 2.6;
                float ray = d * abs(sin(turn)) / 2.5;
                float cracks = exp(-ray * lerp(30, 100, saturate(d / 0.7))) * smoothstep(reach * 1.35, reach * 0.3, jag);
                float shards = (exp(-fine.x * 11) * 0.95 + exp(-fine.x * 3.5) * 0.25) * smoothstep(reach, reach * 0.45, jag);
                float hole_ = smoothstep(0.17, 0.02, jag) * (0.30 + 1.0 * melt);
                float broken = max(max(cracks, shards), hole_);
                // Between the fissures the pieces are dark again, so that the break shows on the brightest melt.
                glow *= 1 - 0.88 * smoothstep(reach, reach * 0.45, jag) * saturate(cool * 2.2) * smoothstep(0.02, 0.12, age);
                glow = max(glow, broken * (0.30 + 1.05 * cool) * smoothstep(0, 0.25, cool));
                glow += exp(-d * d * 10) * 0.24 * cool;
            }
            // Gobs of the melt are flung up and fall back.
            float2 o = p - marks[k].xy;
            [branch] if (age < 1.2 && dot(o, o) < 0.16) {
                float near_ = lerp(1.15, 0.45, marks[k].y);
                for (int n = 0; n < 10; n++) {
                    float a = hash(float2(n, seed)), b = hash(float2(seed, n + 3.3)), life_ = 0.55 + 0.55 * b;
                    float2 speed = float2((a - 0.5) * 0.42, 0.28 + 0.34 * b) * near_;
                    float2 at = o - speed * age + float2(0, 0.62 * near_ * age * age);
                    float2 way = normalize(speed - float2(0, 1.24 * near_ * age));
                    at -= way * clamp(dot(at, way), -0.012 * near_, 0);
                    float size_ = (0.004 + 0.008 * a * a) * near_;
                    float shown = step(age, life_) * smoothstep(life_, life_ * 0.6, age);
                    gobs += heat(1.05 - 0.45 * age / life_) * smoothstep(size_, size_ * 0.35, length(at)) * shown;
                }
            }
        }
    }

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
    color += gobs;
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
    float x = abs(p.x - foot.x) / high, tiers = 8 + 3 * frac(seed * 7.7), at = y * tiers + frac(seed) + x * 2.4, bough = frac(at); // the boughs hang
    float broad = (1 - y) * (0.070 + 0.190 * (1 - bough) * (0.75 + 0.5 * noise(float2(floor(at), seed * 9)))) + 0.004;
    broad *= 0.80 + 0.42 * noise(float2((p.x - foot.x) / high * 60 + seed * 9, y * 42));
    float shape = smoothstep(0.0012, -0.0012, (x - broad) * high) * step(0.05, y);
    shape = max(shape, step(x, 0.016) * step(y, 0.08) * step(-0.02, y));
    float rough = noise(float2((p.x - foot.x) / high * 34 + seed * 5, y * 34)) - 0.5;
    float snow = smoothstep(0.16, 0.50, bough + rough * 0.5) * smoothstep(1.06, 0.80, bough - rough * 0.2) * smoothstep(1.1, 0.5, (p.x - foot.x) / high / max(broad, 0.01) + 0.15);
    return float2(shape, snow);
}

float hillside(float x, int i) {
    return i == 0 ? 0.375 + 0.11 * (clouds(float2(x * 1.3 + 3, 1), 5) - 0.45) * 1.6
         : i == 1 ? 0.285 + 0.050 * sin(x * 1.9 + 0.6) + 0.030 * (noise(float2(x * 3.1, 5)) - 0.5)
         : 0.130 + 0.055 * sin(x * 1.5 + 3.6) + 0.030 * (noise(float2(x * 2.3, 8)) - 0.5);
}

float3 snowfall(float2 p, float shift) {
    float3 sum = 0;
    // Snowflakes in four depths.
    for (int k = 0; k < 4; k++) {
        float many = 26 - 5.5 * k;
        float2 f = float2(p.x + 0.016 * sin(time * 0.5 + p.y * 5 + k) + time * 0.007 * (k + 1) + shift * 0.02 * k, p.y + time * (0.026 + 0.017 * k)) * many + k * 13.1;
        float2 id = floor(f), at = frac(f) - 0.5;
        float seed = hash(id);
        at -= (float2(hash(id + 4), hash(id + 8)) - 0.5) * 0.66;
        float big = (0.035 + 0.055 * seed) * (0.75 + 0.22 * k);
        sum += step(0.40, seed) * smoothstep(big, big * 0.25, length(at)) * float3(0.80, 0.92, 1.15) * (0.34 + 0.15 * k);
    }
    return sum;
}

/// The spruce that stands nearest to a place: fifteen times the slope, plus its number.
int nearSpruce(float2 m, float wide) {
    float best = 1e9;
    int found = 0;
    [loop] for (int i = 0; i < 3; i++) {
        // Roughly where the slope runs is enough to choose by, and costs nothing.
        float ground = i == 0 ? 0.37 : i == 1 ? 0.285 + 0.050 * sin(m.x * 1.9 + 0.6) : 0.130 + 0.055 * sin(m.x * 1.5 + 3.6);
        int first = (int)floor(m.x / wide * 15) - 2;
        [loop] for (int n = max(first, 0); n < min(first + 4, 15); n++) {
            float seed = hash(float2(n, i * 13 + 2)), other = hash(float2(n, i * 13 + 7));
            float at = wide * (n + 0.2 + 0.7 * seed) / 15, high = (0.085 + 0.075 * other) * (1 + 0.75 * i);
            float foot = ground - 0.058 * high;
            float away = length(float2(m.x - at, 0.6 * (m.y - clamp(m.y, foot + 0.1 * high, foot + 0.9 * high)))) - 0.02 * i;
            bool none = i == 1 && abs(at - wide * 0.615) < 0.155 || i == 2 && abs(at - wide * 0.56) < wide * 0.27;
            if (!none && away < best) {
                best = away;
                found = i * 15 + n;
            }
        }
    }
    return found;
}

/// The snow that comes off a spruce that has been shaken: powder that billows down the boughs and settles, and lumps that drop.
float3 powder(float3 color, float2 q, float foot, float high, float seed, float age, float3 white_) {
    float dense = 0, lumps = 0;
    for (int c = 0; c < 14; c++) {
        float h = hash(float2(c, seed)), side = hash(float2(seed, c + 3)) * 2 - 1;
        float t = age - (1 - h) * 0.28; // the top goes first
        [branch] if (t <= 0) continue;
        float2 from = float2(side * (1 - h) * 0.24, 0.12 + 0.82 * h) * high;
        float2 at = from + float2(side * 0.20 * (1 - exp(-2.2 * t)) * high, -0.34 * (t - (1 - exp(-3 * t)) / 3) * (0.35 + high));
        at.y = max(at.y, (0.09 + 0.05 * side * side) * high); // it comes to rest at the foot
        float r = high * (0.045 + 0.085 * (1 - exp(-1.8 * t)));
        float2 d = (q - float2(0, foot) - at) * float2(1, 1.25) / r;
        dense += exp(-dot(d, d) * 1.6) * smoothstep(0, 0.07, t) * exp(-t * 0.85) * smoothstep(3.6, 2.4, t);
    }
    for (int l = 0; l < 22; l++) {
        float h = hash(float2(l, seed + 9)), side = hash(float2(seed + 5, l)) * 2 - 1;
        float t = age - (1 - h) * 0.32 - 0.25 * hash(float2(l, 2));
        [branch] if (t <= 0 || t > 2) continue;
        float2 at = float2(side * ((1 - h) * 0.27 + 0.16 * t), 0.1 + 0.85 * h) * high;
        at.y += (0.05 * t - 0.75 * t * t) * (0.25 + high);
        float r = 0.0016 + 0.0034 * hash(float2(l, seed)) * (0.4 + 2 * high);
        float2 d = q - float2(0, foot) - at;
        d.y /= 1 + 1.4 * min(t, 0.8); // drawn out as it falls
        lumps = max(lumps, smoothstep(r, r * 0.35, length(d)) * smoothstep(0.02 * high, 0.14 * high, at.y));
    }
    float grain = noise(float2(q.x, q.y + age * 0.09) * 190) * 0.65 + noise(q * 70 + age) * 0.6;
    color = lerp(color, white_ * (0.95 + 0.35 * grain), saturate(dense * (0.25 + 1.1 * grain)));
    return lerp(color, white_ * 1.55, lumps * 0.95);
}

float3 cabin(float2 p, float wide) {
    // Which spruces the latest twelve presses have shaken, and how long ago.
    float4 shaken[3] = { float4(-1, -1, -1, -1), float4(-1, -1, -1, -1), float4(-1, -1, -1, -1) };
    float4 shook[3] = { float4(99, 99, 99, 99), float4(99, 99, 99, 99), float4(99, 99, 99, 99) };
    bool any_ = alive > 0 && marks[0].z < 13;
    [branch] if (any_) {
        [loop] for (int k = 0; k < 12; k++) {
            [branch] if (marks[k].z < 13) {
                bool4 here = int4(0, 1, 2, 3) == k % 4;
                shaken[k / 4] = here ? nearSpruce(marks[k].xy, wide) : shaken[k / 4];
                shook[k / 4] = here ? marks[k].z : shook[k / 4];
            }
        }
    }
    float shift = alive * (pointer.x - wide / 2);
    float3 color = lerp(float3(0.16, 0.25, 0.46), float3(0.012, 0.024, 0.085), smoothstep(0.30, 0.95, p.y));
    color += stars(p) * float3(0.85, 0.92, 1.1) * smoothstep(0.42, 0.65, p.y) * 1.2;
    float2 moon = p - float2(wide * 0.20, 0.80);
    color += float3(0.42, 0.55, 0.85) * (exp(-length(moon) * 4.5) * 0.45 + exp(-length(moon) * 16) * 0.35);
    color = lerp(color, float3(0.92, 0.98, 1.10) * moonFace(moon / 0.0493, 0.0493), smoothstep(0.0500, 0.0485, length(moon)));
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
            float foot = hillside(at, i) - 0.058 * high, sway = 0, keeps = 1;
            [branch] if (any_) {
                float up = saturate((p.y - foot) / high);
                for (int q = 0; q < 3; q++) {
                    float4 hit = shaken[q] == i * 15 + n, a = shook[q];
                    [branch] if (!any(hit)) continue;
                    sway += dot(hit, exp(-2.1 * a) * sin(15 * a)) * 0.085 * up * up * high;
                    // Bare from the top down, and then it snows on again.
                    float4 bare = hit * smoothstep(0, 0.16, a - (1 - up) * 0.3) * smoothstep(12.5, 4, a);
                    keeps = min(keeps, 1 - 0.94 * max(max(bare.x, bare.y), max(bare.z, bare.w)));
                }
            }
            float2 tree = spruce(float2(x - sway, p.y), float2(at, foot), high, seed + n);
            tree.y *= keeps;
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
        [branch] if (any_) {
            [loop] for (int k = 11; k >= 0; k--) {
                int id = (int)shaken[k / 4][k % 4];
                float age = shook[k / 4][k % 4];
                [branch] if (id < 0 || id / 15 != i || age > 4) continue;
                int n = id - i * 15;
                float seed = hash(float2(n, i * 13 + 2)), other = hash(float2(n, i * 13 + 7));
                float at = wide * (n + 0.2 + 0.7 * seed) / 15;
                float high = (0.085 + 0.075 * other) * (1 + 0.75 * i);
                [branch] if (abs(x - at) > high * 0.75 || p.y > hillside(at, i) + high * 1.2) continue;
                float warm = i == 1 ? exp(-abs(at - home.x) * 9) : 0;
                float3 white_ = lerp(float3(0.46, 0.60, 0.92), float3(0.66, 0.80, 1.18), i / 2.0) + float3(0.9, 0.38, 0.10) * warm * 0.35;
                color = powder(color, float2(x - at, p.y), hillside(at, i) - 0.058 * high, high, seed * 37 + k, age, white_);
            }
        }
    }
    return color + snowfall(p, shift);
}

// ---------- Krom ----------

// The latest presses: a bead of the metal left there, and the small drops that are flung out of it (and whether they are still out).
static float4 bead[3], splashed[12];
static float4 spray[3]; // where the press was, whether drops are out, and how the bead quivers
static int beads = 0;
static float3 great[6]; // where the great drops are, worked out once for a ray that is marched past a bead

float3 blobAt(int i) {
    float t = time * (0.11 + 0.017 * i) + i * 2.4;
    return float3(sin(t * 1.1 + i) * 1.75, cos(t * 0.9 + i * 1.7) * 0.78, sin(t * 0.7 + i * 2.1) * 0.65);
}

float metal(float3 p, uniform bool touched) {
    float d = 9;
    for (int i = 0; i < 6; i++) {
        float3 at;
        if (touched) at = great[i];
        else at = blobAt(i);
        d = blend(d, length(p - at) - 0.46 - 0.16 * sin(i * 2.3), 0.85);
    }
    float2 aim = (pointer - float2(size.x / size.y / 2, 0.5)) * 3.1;
    if (alive > 0) d = blend(d, length(p - float3(aim, 0.1)) - 0.24, 0.80); // a drop that follows the pointer
    if (touched) {
        [loop] for (int k = 0; k < beads; k++) {
            // It quivers as liquid does, drawn out one way and then the other.
            float3 v = p - bead[k].xyz;
            d = blend(d, length(v * float3(1 - spray[k].w, 1 + spray[k].w, 1)) - bead[k].w, 0.42);
            [branch] if (spray[k].z > 0 && length(p.xy - spray[k].xy) < d + 1.2) {
                for (int n = 0; n < 4; n++) d = blend(d, length(p - splashed[k * 4 + n].xyz) - splashed[k * 4 + n].w, 0.22);
            }
        }
    }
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

/// What the ray finds: the metal, or the dark behind it.
float3 liquid(float3 from, float3 way, float3 back, uniform bool touched) {
    float far = 2.2, near = 9;
    float3 at = from;
    for (int i = 0; i < 64; i++) {
        at = from + way * far;
        float d = metal(at, touched);
        near = min(near, d);
        if (d < 0.002 || far > 7) break;
        far += d * 0.82;
    }
    if (far > 7 || near > 0.01) return back + float3(0.30, 0.16, 0.60) * exp(-near * 7) * 0.30;
    const float2 e = float2(0.004, 0);
    float3 normal = normalize(float3(metal(at + e.xyy, touched) - metal(at - e.xyy, touched), metal(at + e.yxy, touched) - metal(at - e.yxy, touched), metal(at + e.yyx, touched) - metal(at - e.yyx, touched)));
    float facing = saturate(-dot(normal, way)), rim = pow(1 - facing, 3);
    float3 reflection = reflect(way, normal);
    float3 color = studio(reflection);
    // A dark horizon below the softbox gives the metal a crisp reflection.
    float horizon = reflection.y + 0.18 * reflection.x;
    color *= 0.48 + 0.52 * smoothstep(-0.14, 0.02, horizon);
    color += float3(0.62, 0.76, 0.94) * smoothstep(0.12, 0.0, abs(horizon - 0.06));
    float film = facing * 1.25 + at.y * 0.16 + at.x * 0.07 + time * 0.012;
    float3 rainbow = 0.55 + 0.45 * cos(2 * PI * (film + float3(0.0, 0.33, 0.67)));
    color *= lerp(1.0, rainbow * 1.45, 0.38);
    color += lerp(rainbow, 1.0, 0.45) * rim * 0.65 + float3(0.07, 0.06, 0.12) * rainbow;
    float inner = saturate(metal(at + normal * 0.35, touched) / 0.35);
    return color * (0.40 + 0.60 * inner);
}

float3 chrome(float2 p, float wide) {
    float2 q = (p - float2(wide / 2, 0.5)) * 2;
    float3 back = lerp(float3(0.030, 0.016, 0.085), float3(0.12, 0.045, 0.24), smoothstep(1.3, -0.2, length(q - float2(-0.5, 0.4))));
    back += float3(0.04, 0.16, 0.34) * smoothstep(1.5, 0.0, length(q - float2(1.1, -0.6)));
    back += float3(0.34, 0.06, 0.22) * smoothstep(1.2, 0.0, length(q - float2(-1.3, -0.8))) * 0.7;
    float3 from = float3(0, 0, -4.2), way = normalize(float3(q, 2.24));
    [branch] if (marks[0].z < 4) for (int j = 0; j < 6; j++) great[j] = blobAt(j);
    [loop] for (int k = 0; k < 16 && beads < 3 && marks[k].z < 4; k++) {
        float age = marks[k].z, seed = hash(marks[k].xy) * 40;
        float3 home = float3((marks[k].xy - float2(wide / 2, 0.5)) * 3.1, 0.1), to = great[0];
        for (int i = 1; i < 6; i++) {
            if (distance(great[i].xy, home.xy) < distance(to.xy, home.xy)) to = great[i];
        }
        // It splashes, hangs a moment, and then flows to the nearest of the great drops, which swallows it.
        float size_ = lerp(-0.45, 0.27, smoothstep(0, 0.12, age)) - 0.8 * smoothstep(2.9, 3.9, age);
        float3 at = lerp(home, to, smoothstep(0.7, 3.2, age));
        // Only what this ray can meet is kept: marching past all of them would be dear.
        bool out_now = age < 1.5 && length(cross(home - from, way)) < 1.4;
        if (!out_now && length(cross(at - from, way)) > size_ + 0.75) continue;
        bead[beads] = float4(at, size_);
        spray[beads] = float4(home.xy, out_now, 0.36 * spring(age, 2.4, 4) * smoothstep(0, 0.07, age));
        [branch] if (out_now) for (int n = 0; n < 4; n++) {
            float one = hash(float2(seed, n)), two = hash(float2(n + 7, seed));
            float turn = n * 1.5708 + seed + (one - 0.5) * 0.8, u = age / (0.85 + 0.45 * two);
            float fly = sin(PI * saturate(u));
            float3 drop = home + float3(cos(turn), sin(turn), -0.2) * (0.45 + 0.4 * one) * fly - float3(0, 0.22 * fly * fly, 0);
            splashed[beads * 4 + n] = float4(drop, lerp(-0.3, 0.07 + 0.07 * two, smoothstep(0, 0.07, age)) - 0.45 * smoothstep(0.85, 1.2, u));
        }
        beads++;
    }
    [branch] if (beads > 0) return liquid(from, way, back, true);
    return liquid(from, way, back, false);
}

// ---------- Pastell ----------

/// How far the other colour of a press has soaked, and how far its own has come back after it.
float soaked(float2 p, float4 m, float grain) {
    float far = distance(p, m.xy) + grain;
    float out_ = 2.4 * (1 - exp(-m.z * 1.05)), back = 2.4 * (1 - exp(-max(m.z - 5.5, 0) * 0.5));
    return smoothstep(out_, out_ - 0.16, far) * smoothstep(back - 0.22, back, far) * smoothstep(10.0, 9.0, m.z);
}

/// A press gives the sheet under it a little push, and another pastel colour soaks out through that sheet from the finger.
/// After a while its own colour comes back the same way.
float3 pastel(float2 p, float wide) {
    const float3 tints[6] = { float3(0.62, 0.98, 1.90), float3(0.86, 0.66, 1.75), float3(1.70, 0.66, 1.15), float3(2.00, 0.88, 0.72), float3(2.10, 1.35, 0.70), float3(0.66, 1.60, 1.30) };
    float2 to = p - pointer;
    float lift = alive * 0.035 * exp(-dot(to, to) * 9);
    float3 color = lerp(float3(1.5, 1.4, 2.1), float3(0.80, 1.05, 2.0), p.y) + float3(0.8, 0.5, 0.3) * exp(-length(p - float2(wide * 0.78, 0.92)) * 2.6);
    // What the presses have done to the four back sheets (a) and the three in front (b): how far dye covers this pixel, which of the colours, and the push.
    float4 dyedA = 0, colourA = 0, pushA = 0;
    float3 dyedB = 0, colourB = 0, pushB = 0;
    float grain = 0.09 * (noise(p * 6) - 0.5); // dye does not soak evenly
    [branch] if (marks[0].z < 10) [loop] for (int k = 15; k >= 0; k--) {
        float4 m = marks[k];
        if (m.z >= 10) continue;
        float amount = soaked(p, m, grain), across = (p.x - m.x) / 0.14;
        float push = 0.045 * smoothstep(0.0, 0.05, m.z) * exp(-m.z * 2.6) * cos(m.z * 11) * smoothstep(2.5, 1.5, m.z) * exp(-across * across);
        // Most pixels are nowhere near, and need not ask which sheet the finger is on: the front one that reaches it.
        [branch] if (amount > 0 || abs(push) > 0.0005) {
            float2 from = m.xy - pointer;
            float up = m.y - alive * 0.035 * exp(-dot(from, from) * 9);
            float4 ja = float4(0, 1, 2, 3), ta = time * (0.030 + 0.006 * ja), xa = m.x * (1.05 + 0.10 * ja);
            float3 jb = float3(4, 5, 6), tb = time * (0.030 + 0.006 * jb), xb = m.x * (1.05 + 0.10 * jb);
            float4 onA = step(up, 0.93 - 0.150 * ja + 0.115 * sin(xa * 1.35 + ja * 1.75 + ta) + 0.050 * sin(xa * 2.9 - ja * 2.3 - ta * 1.4));
            float3 onB = step(up, 0.93 - 0.150 * jb + 0.115 * sin(xb * 1.35 + jb * 1.75 + tb) + 0.050 * sin(xb * 2.9 - jb * 2.3 - tb * 1.4));
            // Only the front one of those.
            float any_ = max(onB.x, max(onB.y, onB.z));
            onA *= float4(1 - max(onA.y, max(onA.z, onA.w)), 1 - max(onA.z, onA.w), 1 - onA.w, 1) * (1 - any_);
            onB *= float3(1 - max(onB.y, onB.z), 1 - onB.z, 1);
            float other = 2 + (int)(frac(m.x * 7.3 + m.y * 13.7) * 3); // another colour of the six
            colourA = lerp(colourA, other, onA * (dyedA > 0.001 ? amount : 1)); dyedA = lerp(dyedA, 1, onA * amount); pushA += onA * push;
            colourB = lerp(colourB, other, onB * (dyedB > 0.001 ? amount : 1)); dyedB = lerp(dyedB, 1, onB * amount); pushB += onB * push;
            if (onA.x + onA.y + onA.z + onA.w + any_ == 0) color = lerp(color, color.zxy * float3(1.05, 0.92, 0.95), amount); // the sky
        }
    }
    for (int i = 0; i < 7; i++) {
        float t = time * (0.030 + 0.006 * i), x = p.x * (1.05 + 0.10 * i);
        float edge = 0.93 - 0.150 * i + 0.115 * sin(x * 1.35 + i * 1.75 + t) + 0.050 * sin(x * 2.9 - i * 2.3 - t * 1.4) + lift;
        float slope = 0.155 * cos(x * 1.35 + i * 1.75 + t) + 0.145 * cos(x * 2.9 - i * 2.3 - t * 1.4);
        float4 pickA = float4(i == 0, i == 1, i == 2, i == 3);
        float3 pickB = float3(i == 4, i == 5, i == 6);
        edge -= dot(pushA, pickA) + dot(pushB, pickB);
        float below = clamp((edge - p.y) / sqrt(1 + slope * slope), -0.5, 1);
        color *= 1 - 0.30 * exp(-max(-below, 0) * 16) * step(below, 0); // the shadow on the sheet behind
        float turn = frac(i / 6.0 + 0.10 * sin(p.x * 1.2 + i + t)) * 6;
        float3 tint = lerp(tints[(int)turn % 6], tints[((int)turn + 1) % 6], smoothstep(0, 1, frac(turn)));
        float3 next = lerp(tints[((int)turn + 2) % 6], tints[((int)turn + 3) % 6], smoothstep(0, 1, frac(turn)));
        float3 sheet = lerp(tint * 1.10, next * 0.86, smoothstep(0.0, 0.42, below + 0.10 * slope));
        float dyed = dot(dyedA, pickA) + dot(dyedB, pickB);
        [branch] if (dyed > 0) {
            float other = turn + dot(colourA, pickA) + dot(colourB, pickB);
            float3 one = lerp(tints[(int)other % 6], tints[((int)other + 1) % 6], smoothstep(0, 1, frac(other)));
            float3 two = lerp(tints[((int)other + 2) % 6], tints[((int)other + 3) % 6], smoothstep(0, 1, frac(other)));
            sheet = lerp(sheet, lerp(one * 1.10, two * 0.86, smoothstep(0.0, 0.42, below + 0.10 * slope)), dyed);
        }
        sheet *= 0.94 + 0.16 * saturate(0.5 - slope * 1.6);
        sheet += 1.0 * exp(-max(below, 0) * 260) + 0.32 * exp(-max(below, 0) * 20); // light along the edge
        color = lerp(color, sheet, smoothstep(-0.0011, 0.0011, below));
    }
    return color;
}

// ---------- Kod ----------

/// What presses do to the column at `at`: how many seconds it has fallen behind, how white its signs are,
/// how hard it rushes to catch up, and how much the empty places around the press light up.
float4 halted(float2 at) {
    float4 h = 0;
    [loop] for (int i = 0; i < 16; i++) {
        if (marks[i].z >= 4) break; // newest first
        [branch] if (abs(at.x - marks[i].x) < 0.17) {
            float off = abs(at.x - marks[i].x), age = max(marks[i].z - off * 0.9, 0), reach = smoothstep(0.17, 0.07, off);
            float white = reach * smoothstep(0.0, 0.07, age) * smoothstep(2.6, 1.9, age), high = (at.y - marks[i].y) / 0.24;
            h.x = max(h.x, reach * 0.95 * min(age, 2.0) * smoothstep(3.1, 2.0, age));
            h.y = max(h.y, white);
            h.z = max(h.z, reach * smoothstep(1.9, 2.4, age) * smoothstep(3.3, 2.7, age));
            h.w = max(h.w, white * exp(-high * high));
        }
    }
    return h;
}

float3 code(float2 p, float wide) {
    float3 color = float3(0.002, 0.012, 0.007) + float3(0.0, 0.040, 0.022) * exp(-pow((p.x - wide / 2) * 1.2, 2));
    float2 lean = alive * (pointer - float2(wide / 2, 0.5));
    for (int k = 0; k < 4; k++) {
        float tall = 0.0150 + 0.0085 * k;
        float2 box = float2(tall * 0.66, tall), q = p - lean * 0.012 * k + k * 3.17;
        float column = floor(q.x / box.x), row = floor(q.y / box.y);
        float light_ = 0, head = 0;
        float4 held_ = 0;
        [branch] if (marks[0].z < 4) held_ = halted(float2((column + 0.5) * box.x - k * 3.17 + lean.x * 0.012 * k, (row + 0.5) * box.y - k * 3.17));
        float now = time - held_.x * pace, long_more = 1 + held_.z * 0.8;
        // Two showers in every column.
        for (int s = 0; s < 2; s++) {
            float seed = hash(float2(column, k * 7 + s * 3)), other = hash(float2(column + 11, k * 5 + s));
            if (seed < 0.28) continue;
            float speed = (0.055 + 0.13 * other) * (0.65 + 0.22 * k), long_ = 0.22 + 0.55 * hash(float2(column, s + 41));
            float way = 1.15 + long_ + 0.5 * seed;
            float front = 1.06 + k * 3.17 - frac(now * speed / way + seed * 13) * way;
            float behind = (row + 0.5) * box.y - front;
            if (behind < -box.y * 0.5 || behind > long_ * long_more) continue;
            light_ = max(light_, pow(1 - behind / (long_ * long_more), 1.6));
            head = max(head, step(behind, box.y * 0.5));
        }
        // Where the hand has been, or a column has stopped, signs show that were not there.
        light_ = max(light_, max(held_.w * 0.75, flow.z * 0.5) * step(0.35, hash(float2(column, row) + k)));
        if (light_ < 0.004) continue;
        // The signs are made of strokes on a small grid, and now and then one changes into another.
        float change = floor(now * (0.25 + 2.5 * step(0.90, hash(float2(column, row + 3)))) + hash(float2(column, row)) * 20);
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
        float white_ = max(held_.y, flow.z);
        tint = lerp(tint, float3(1.25, 1.55, 1.45) * (0.45 + 0.55 * light_), white_);
        float deep = 0.22 + 0.26 * k;
        color += (sign_ * tint * light_ * (1 + head * 0.6) + float3(0.01, 0.15, 0.07) * light_ * light_ * 0.45 + head * float3(0.05, 0.35, 0.18) * exp(-dot(in_ - 0.5, in_ - 0.5) * 5) * 0.6) * deep * (1 + white_ * 0.8 + held_.z * 0.5);
    }
    return color * (0.90 + 0.10 * sin(p.y * 900));
}

// ---------- Manet ----------

// ---------- Planeten ----------

/// `coarse` is how many dots of the sky one dot of the picture spans: 1, or more in the lake.
float3 strangeSky(float2 p, float wide, float shore, float coarse) {
    float2 sun = float2(wide * 0.235, shore + 0.105);
    float up = saturate((p.y - shore) / (1 - shore));
    float3 color = lerp(float3(1.55, 0.66, 0.42), float3(0.42, 0.17, 0.46), smoothstep(0.0, 0.40, up));
    color = lerp(color, float3(0.030, 0.035, 0.145), smoothstep(0.25, 1.0, up));
    float light_ = length(p - sun);
    color += float3(1.5, 0.75, 0.38) * exp(-light_ * 5.0) * 0.75;
    float veil = clouds(float2(p.x * 1.1 - time * 0.004, p.y * 7.5), 4);
    color += float3(1.0, 0.42, 0.38) * smoothstep(0.47, 0.75, veil) * 0.34 * smoothstep(0.85, 0.15, up);

    // What lies beyond the air: the great planet, a moon and a few stars. Their light is added to the sky's own,
    // and the air takes more of it low down, the blue first.
    const float r = 0.235 * clamp(wide / 1.45, 0.45, 1);
    float2 c = float2(min(wide * 0.655, wide - 2.36 * r), shore + 0.395), lamp = normalize(sun - c);
    float3 L = float3(lamp * 0.966, -0.259);
    float2 d = (p - c) / r;
    float4 beyond = 0;
    [branch] if (dot(d, d) < 5.7) beyond = giant(turned(d, 0.36), coarse / (size.y * r), -0.19, 0.93, float3(turned(L.xy, 0.36), L.z), time * 0.006, float3(0.92, 0.97, 1.06), 1);
    float2 m = (p - float2(wide * 0.86, 0.90)) / 0.030;
    float mm = dot(m, m);
    [branch] if (mm < 1.2) {
        float cover = saturate((1 - sqrt(mm)) * 0.03 * size.y / 1.3 + 0.5);
        float3 n = float3(m, sqrt(saturate(1 - mm)));
        beyond += float4(float3(1.0, 0.93, 0.88) * saturate(dot(n, L)) * 1.2 * (0.7 + 0.5 * noise(m * 4 + 7)), 1) * cover;
    }
    beyond.rgb += stars(p) * float3(0.9, 0.92, 1.1) * smoothstep(0.55, 0.95, up) * 0.8 * (1 - beyond.a);
    color += beyond.rgb * exp(-float3(0.035, 0.060, 0.115) / (up + 0.07));
    color = lerp(color, float3(2.1, 1.75, 1.35), smoothstep(0.0215, 0.0200, light_));

    // Towers of rock in the haze. Only the one in front at this place is drawn in full.
    [branch] if (p.y < shore + 0.22) {
        float3 under = color, flat_ = 0;
        float x_ = 0, ridge_ = 0, cover_ = 0, i_ = 0;
        for (int i = 0; i < 4; i++) {
            float x = p.x * (1.15 + 0.45 * i) + i * 21.3 + alive * (pointer.x - wide / 2) * 0.012 * i;
            float tower = clouds(float2(x * 1.5, i + 3), 5), step_ = smoothstep(0.50, 0.56, tower) * (0.75 + 0.35 * noise(float2(x * 9, i)));
            float ridge = shore + 0.012 + (0.060 * (tower - 0.25) + 0.115 * step_ * (0.45 + 0.30 * i) * noise(float2(x * 0.7, 9))) * (1.25 - 0.12 * i);
            float cover = smoothstep(0.0012, -0.0012, p.y - ridge);
            float3 rock = lerp(float3(0.37, 0.24, 0.45), float3(0.21, 0.074, 0.16), i / 3.0);
            if (cover > 0) { under = color; flat_ = rock; x_ = x; ridge_ = ridge; cover_ = cover; i_ = i; }
            color = lerp(color, rock, cover);
        }
        [branch] if (cover_ > 0) {
            float3 rock = flat_;
            float layer = noise(float2(x_ * 4, p.y * 215 + 4 * noise(float2(x_ * 6, i_))));
            float2 cliff = float2(x_ * 26 + layer * 0.22, p.y * 88 + i_);
            float crack = clouds(cliff, 4), beside = clouds(cliff + float2(clamp((sun.x - p.x) * 9, -0.22, 0.22), 0.17), 4);
            rock *= 0.67 + 0.53 * layer + 1.65 * (crack - beside) * lerp(0.6, 1.4, i_ / 3.0);
            rock += hex(0xffb088) * exp(-max(ridge_ - p.y, 0) * 110) * (0.10 + 0.30 * exp(-abs(p.x - sun.x) * 2));
            rock += float3(0.9, 0.35, 0.18) * exp(-abs(p.x - sun.x) * 3.5) * 0.30 * (1 - i_ / 4.0);
            color = lerp(under, rock, cover_);
        }
    }
    return color;
}

/// Where crystal `n` on the planet's beach stands (xy), and how tall it is (z).
float3 crystal(int n, float wide) {
    float seed = hash(float2(n, 3)), other = hash(float2(n, 17));
    float x0 = n < 5 ? wide * (0.80 + 0.030 * n) + 0.02 * seed : wide * (0.055 + 0.030 * (n - 5)) + 0.02 * seed;
    return float3(x0, 0.085 + 0.060 * sin(x0 * 1.7 + 0.4) - 0.015, (0.07 + 0.13 * other) * (n % 3 == 1 ? 1.35 : 1));
}

/// A press strikes the nearest crystal. It rings, and the others answer one after another, the nearest first:
/// the light they give. `beach` is how much of the place is the sand in front of them.
float3 struck(float2 p, float wide, float beach) {
    [branch] if (p.x > wide * 0.145 + 0.35 && p.x < wide * 0.80 - 0.35) return 0; // no crystal's light reaches there
    float rings[9] = { 0, 0, 0, 0, 0, 0, 0, 0, 0 }, rung[9] = { 9, 9, 9, 9, 9, 9, 9, 9, 9 };
    [loop] for (int k = 0; k < 16; k++) {
        float4 m = marks[k];
        if (m.z >= 7) continue;
        float nearest = 9, from = 0;
        for (int n = 0; n < 9; n++) {
            float3 c = crystal(n, wide);
            float d = distance(m.xy, float2(c.x, clamp(m.y, c.y, c.y + c.z)));
            if (d < nearest) {
                nearest = d;
                from = c.x;
            }
        }
        for (int i = 0; i < 9; i++) {
            float away = abs(crystal(i, wide).x - from), t = m.z - (away > 0 ? 0.16 + away * 1.1 : 0);
            if (t < 0) continue;
            rings[i] += bump(t, 0.03, 0.65) * (away > 0 ? 1.0 / (1 + 0.45 * away) : 1.45) * (0.78 + 0.22 * cos(34 * t));
            rung[i] = min(rung[i], t);
        }
    }
    float3 sum = 0;
    [unroll] for (int n = 0; n < 9; n++) {
        float e = min(rings[n], 1.6), t = rung[n];
        if (e < 0.001) continue;
        float3 c = crystal(n, wide);
        float seed = hash(float2(n, 3));
        float3 tint = lerp(float3(0.14, 1.12, 1.18), float3(0.94, 0.37, 1.34), frac(seed * 13.7));
        float2 q = turned(p - c.xy, (seed - 0.5) * 1.02), tip = c.xy + turned(float2(0, c.z), (0.5 - seed) * 1.02);
        float up = q.y / c.z, half_ = c.z * 0.13 * (up < 0.72 ? 1 : (1 - up) / 0.28);
        // It lights up from inside, and a bright band runs up through it.
        float side = q.x / max(half_, 1e-4), facet = side < -0.22 ? 0.95 : side < 0.42 ? 0.50 : 0.22;
        float within = smoothstep(0.0015, -0.0015, abs(q.x) - half_) * step(0, up) * step(up, 1) * (1 - beach);
        sum += (tint * (0.45 + 0.9 * facet) + 1.1 * exp(-pow((up - t * 3.2) / 0.11, 2))) * within * e * 0.9;
        // Light in the air around it and on the sand, and a shaft that stands up from its tip.
        sum += tint * e * exp(-length((p - c.xy - float2(0, c.z * 0.6)) * float2(1.4, 1)) * 11) * 0.34;
        sum += tint * e * exp(-length((p - c.xy) * float2(1, 2.6)) * 13) * 0.36 * beach;
        float rise = p.y - tip.y + 0.03, width = 0.008 + 0.05 * max(rise, 0);
        sum += lerp(tint, 1.0, 0.3) * e * exp(-pow((p.x - tip.x) / width, 2)) * smoothstep(0.0, 0.05, rise) * exp(-max(rise, 0) * 3.4) * 0.55;
        // Specks of light that drift away from it.
        [branch] if (length(p - tip) < 0.2) for (int j = 0; j < 6; j++) {
            float h = hash(float2(j, n + 41)), g = hash(float2(j, n + 57)), f = hash(float2(j, n + 73));
            float2 off = p - tip - float2((h - 0.5) * 0.10 + 0.014 * sin(t * (2 + 3 * f) + j), (g - 0.7) * 0.10 + t * (0.02 + 0.11 * f));
            sum += lerp(tint, 1.6, 0.5) * exp(-dot(off, off) * lerp(60000, 200000, g)) * e * 1.4;
        }
    }
    return sum;
}

float3 planet(float2 p, float wide) {
    const float shore = 0.335;
    float3 color = 0, ground = 0;
    float sand = 0.085 + 0.060 * sin(p.x * 1.7 + 0.4), beach = 0;
    [branch] if (p.y < 0.17) {
        sand += 0.028 * (clouds(float2(p.x * 3 + 4, 2), 4) - 0.5);
        beach = smoothstep(0.0015, -0.0015, p.y - sand);
        float grit = clouds(turned(p, 0.6) * 185, 3);
        ground = float3(0.088, 0.050, 0.122) * (0.28 + 1.6 * grit)
            + float3(0.22, 0.11, 0.14) * exp(-max(sand - p.y, 0) * 48) * (0.20 + 1.55 * grit);
    }
    // The sky, or in the lake the sky at the place that the water mirrors. It is worked out once.
    [branch] if (beach < 1) {
        float deep = max(shore - p.y, 0);
        float wave = noise(float2(p.x * lerp(26, 7, deep / shore), p.y * lerp(340, 70, deep / shore) - time * 0.9)) - 0.5;
        float2 q = p.y > shore ? p : float2(p.x + wave * (0.006 + 0.16 * deep), shore + deep * 1.45 + wave * 0.06 * deep);
        color = strangeSky(q, wide, shore, 1 + step(p.y, shore) * (0.5 + 120 * deep));
        if (p.y <= shore) color = color * lerp(0.82, 0.42, deep / shore) * float3(0.86, 0.88, 1.06)
            + smoothstep(0.36, 0.5, wave) * float3(1.2, 0.7, 0.55) * 0.35 * exp(-abs(p.x - wide * 0.235) * 3);
    }
    // The beach in front, with crystals that glow.
    [branch] if (p.y < 0.75 && (p.x < wide * 0.175 + 0.40 || p.x > wide * 0.80 - 0.40)) for (int n = 0; n < 9; n++) {
        float seed = hash(float2(n, 3)), other = hash(float2(n, 17));
        float x0 = n < 5 ? wide * (0.80 + 0.030 * n) + 0.02 * seed : wide * (0.055 + 0.030 * (n - 5)) + 0.02 * seed;
        float foot = 0.085 + 0.060 * sin(x0 * 1.7 + 0.4) - 0.015, tall = (0.07 + 0.13 * other) * (n % 3 == 1 ? 1.35 : 1);
        float2 q = turned(p - float2(x0, foot), (seed - 0.5) * 1.02);
        float up = q.y / tall, half_ = tall * 0.13 * (up < 0.72 ? 1 : (1 - up) / 0.28);
        float breath = 0.65 + 0.35 * sin(time * 0.7 + seed * 20) + flow.z * 1.5 + alive * exp(-length(p - pointer) * 9);
        float3 tint = lerp(float3(0.14, 1.12, 1.18), float3(0.94, 0.37, 1.34), frac(seed * 13.7));
        color += tint * exp(-length(p - float2(x0, foot + tall * 0.5)) * 13) * 0.10 * breath;
        ground += tint * exp(-length((p - float2(x0, foot)) * float2(1, 2.2)) * 24) * 0.16 * breath;
        [branch] if (up > 0 && up < 1 && abs(q.x) < half_ + 0.002) {
            float side = q.x / max(half_, 1e-4);
            float facet = side < -0.22 ? 0.95 : side < 0.42 ? 0.50 : 0.22, vein = clouds(float2(side * 1.6 + n, up * 5 + side), 4);
            float3 face = tint * facet * (0.16 + 1.05 * breath * up * up + 0.55 * (vein - 0.35)) + tint * 0.42 * exp(-max(up, 0) * 7);
            face += lerp(tint, 1.4, 0.4) * (0.50 * exp(-abs(side + 0.22) * 26) + 0.28 * exp(-abs(side - 0.42) * 30) + 0.45 * exp(-max(1 - abs(side), 0) * 16)) * (0.25 + 0.75 * up);
            color = lerp(color, face, smoothstep(1 + 0.002 / max(half_, 1e-3), 1 - 0.002 / max(half_, 1e-3), abs(side)));
        }
    }
    float3 glow = 0;
    [branch] if (marks[0].z < 7) glow = struck(p, wide, beach);
    return lerp(color, ground, beach) + glow;
}
// ---------- Fyren ----------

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

/// A butterfly seen from above: `open_` is how far its wings are spread.
float3 butterfly(float3 color, float2 p, float2 at, float size_, float open_, float tilt, float3 paint) {
    float2 d = turned(p - at, tilt) / size_;
    [branch] if (dot(d, d) > 4) return color;
    float soft = 0.0013 / size_, side = sign(d.x);
    d.x = abs(d.x) / open_;
    // Long pointed wings in front, round ones behind, both dark at the edge with veins from the body.
    float2 f = turned(d - float2(0.68, 0.34), -0.55);
    float fore = (length(f / float2(0.74, 0.20 + 0.20 * saturate(f.x + 0.75))) - 1) * 0.34;
    float hind = (length((d - float2(0.40, -0.34)) / float2(0.46, 0.40)) - 1) * 0.40;
    float wing = min(fore, hind), vein = smoothstep(0.75, 1.0, cos(atan2(d.y, d.x + 0.05) * 17));
    float3 tone_ = lerp(paint * 0.45, paint * 1.2, smoothstep(0.05, 0.75, length(d)));
    tone_ *= 1 - 0.55 * vein * smoothstep(0.2, 0.8, length(d));
    float rim = smoothstep(-0.13, -0.07, wing) * (hind < fore ? 1 : smoothstep(-0.1, 0.5, f.x)) + smoothstep(-0.07, -0.04, wing);
    tone_ = lerp(tone_, 0.012, saturate(rim));
    tone_ = lerp(tone_, 1.6, smoothstep(0.075, 0.045, length(float2(f.x - 0.50, abs(f.y) - 0.13))));
    color = lerp(color, tone_ * (side < 0 ? 1 : 0.82), smoothstep(soft, -soft, wing));
    float2 b = float2(d.x * open_, d.y);
    float body = (length((b - float2(0, -0.08)) / float2(0.09, 0.56)) - 1) * 0.09;
    body = min(body, length(b - float2(0, 0.52)) - 0.10);
    float feeler = max(abs(b.x - (b.y - 0.52) * 0.55) - 0.022, abs(b.y - 0.80) - 0.28);
    body = min(body, min(feeler, length(b - float2(0.31, 1.08)) - 0.055));
    return lerp(color, float3(0.020, 0.012, 0.008), smoothstep(soft, -soft, body));
}

/// Those lower in the picture are nearer to us.
float flutterSize(float y) {
    return 0.015 + 0.022 * saturate(1 - y * 1.6);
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
        // Where somebody pressed is where they want to be, the latest place most.
        float sat = 0, size_ = 0.013;
        [branch] if (alive > 0 && marks[0].z < 45) {
            [loop] for (int k = 15; k >= 0; k--) {
                float age = marks[k].z;
                [branch] if (age >= 10) continue;
                float there = smoothstep(0, 1.5, age) * smoothstep(9, 6, age);
                float2 seat = marks[k].xy + float2(b ? 0.052 : -0.048, b ? 0.004 : 0.026);
                at = lerp(at, seat, there) + float2(0.03 * sin(age * 7 + b * 2), 0.05 * sin(age * 4 + b)) * there * (1 - there);
                sat = lerp(sat, 1, there);
                size_ = lerp(size_, flutterSize(seat.y), there);
            }
        }
        float quick = 0.25 + 0.75 * abs(sin(time * 8 + b * 2)), slow = 0.20 + 0.80 * abs(sin(time * 1.7 + b * 2));
        float2 d = turned(p - at, 0.3 * sin(t * 3)) / 0.013;
        d.x = abs(d.x) / quick;
        float wing = min(length((d - float2(0.52, 0.30)) / float2(0.56, 0.46)), length((d - float2(0.40, -0.36)) / float2(0.40, 0.36)));
        float3 paint = b ? float3(1.55, 1.20, 0.22) : float3(0.30, 0.60, 1.45);
        float3 far_ = lerp(color, paint * (1.15 - 0.85 * smoothstep(0.66, 0.95, wing)), smoothstep(1.04, 0.96, wing));
        far_ = lerp(far_, 0.04, smoothstep(0.10, 0.05, d.x * quick) * step(abs(d.y), 0.55));
        // One that has been called comes near enough to be seen properly.
        [branch] if (sat > 0) far_ = lerp(far_, butterfly(color, p, at, size_, lerp(quick, slow, smoothstep(0.85, 1, sat)), 0.3 * sin(t * 3), paint), saturate(sat * 3));
        color = far_;
    }

    // A press calls more of them up out of the grass. They settle where it was for a while, and fly on.
    [branch] if (alive > 0 && marks[0].z < 45) {
        [loop] for (int k = 15; k >= 0; k--) {
            float age = marks[k].z;
            [branch] if (age >= 10) continue;
            float2 spot_ = marks[k].xy;
            bool land = spot_.y < 0.34; // in the grass they sit, against the sky they dance
            for (int j = 0; j < 5; j++) {
                float h = hash(float2(j, spot_.x * 91 + 3)), g = hash(float2(spot_.y * 57, j + 11));
                float around_ = j * 1.26 + h * 0.8, far = 0.075 + 0.055 * g;
                float2 seat = spot_ + float2(cos(around_), sin(around_) * 0.62) * far;
                float u = saturate(age / (0.75 + 0.55 * h)), go = max(age - (4.6 + 1.8 * g), 0);
                float rise = 1 - (1 - u) * (1 - u);
                float2 from = float2(spot_.x + (h - 0.5) * 0.34, -0.03);
                float2 at = float2(lerp(from.x, seat.x, u * u * (3 - 2 * u)), lerp(from.y, seat.y, rise) + 0.07 * sin(PI * u) * g);
                at += float2(sin(age * (7 + 3 * g) + j), cos(age * (9 + 2 * h) + j * 2)) * 0.022 * (1 - u * u);
                if (!land) at += float2(cos(age * (2.2 + g) + around_), sin(age * (2.9 + h) + around_)) * 0.022 * u;
                // Off again, fluttering, over the top of the picture.
                at += float2((h - 0.5) * 0.20 * go + 0.035 * sin(go * 6 + j), 0.09 * go + 0.16 * go * go + 0.025 * sin(go * 11 + j));
                float size_ = flutterSize(at.y) * (0.75 + 0.5 * g);
                [branch] if (any(abs(p - at) > size_ * 2.4) && abs(p.x - seat.x) > 0.05) continue;
                float still = land ? smoothstep(0.85, 1, u) * smoothstep(0.25, 0, go) : 0;
                if (still > 0) {
                    float2 under = (p - at + float2(-0.004, size_ * 0.75)) / (size_ * float2(1.0, 0.35));
                    color *= 1 - 0.35 * still * exp(-dot(under, under));
                }
                float flap = lerp(0.18 + 0.82 * abs(sin(age * (13 + 4 * h) + j)), 0.16 + 0.84 * abs(sin(age * (1.6 + g) + j * 2)), still);
                float3 paint = j % 4 == 0 ? float3(1.9, 0.52, 0.04) : j % 4 == 1 ? float3(0.30, 0.60, 1.45) : j % 4 == 2 ? float3(1.55, 1.20, 0.22) : float3(1.65, 1.60, 1.45);
                color = butterfly(color, p, at, size_, flap, (h - 0.5) * 1.5 + 0.25 * sin(age * 5 + j) * (1 - still), paint);
            }
        }
    }
    return color;
}

// ---------- Bläck ----------

float3 ink(float2 p, float wide) {
    // A drop of ink lets itself down into the water: it shoves the colours aside in rings, as in marbling,
    // lies there with a feathered edge and is drawn out into the swirl. The newest drop is on top.
    float2 place = p + flow.xy, moved = 0, bead_ = 0;
    float3 falling = 0;
    float4 drop = 0; // what the ink here takes away, and how much of the water it covers
    float rim = 0, veins = 0;
    [branch] if (marks[0].z < 14) {
        float2 here = place;
        [loop] for (int k = 0; k < 16 && marks[k].z < 14; k++) {
            float age = marks[k].z, seed = hash(marks[k].xy);
            float2 v = here - marks[k].xy;
            float far = length(v) + 1e-5;
            float2 off = 0; // how the water has drawn this drop out of round
            float grown = smoothstep(0.06, 0.45, age), radius = grown * (0.075 + 0.07 * sqrt(min(age, 7)));
            [branch] if (drop.w < 0.98 && far < radius * 3 + 0.15) {
                float swirl = smoothstep(0.1, 8, age);
                off = float2(clouds(v * 8 + seed * 40, 3), clouds(v * 8 + seed * 40 + 17, 3)) - 0.44;
                float2 carried = v + off * (0.06 + 0.26 * swirl);
                float d = length(carried) + (noise(v * 40 + seed * 9) - 0.5) * 0.026;
                // Small drops are thrown off around it.
                float turn = atan2(v.y, v.x + 1e-5) / (2 * PI) * 11 + seed * 11, one = hash(float2(fmod(floor(turn) + 22, 11), seed * 30));
                float2 fleck = float2((frac(turn) - 0.5) * far * 0.571, far - radius * (1.25 + 0.45 * one));
                float gone = smoothstep(6, 9, age);
                d = min(d, radius + length(fleck) - 0.011 * step(0.35, one) * (0.4 + one) * grown * (1 - gone) + 0.06 * gone);
                float cover = smoothstep(radius + 0.004 + 0.03 * swirl, radius - 0.004 - 0.02 * swirl, d) * smoothstep(11.5, 3.5, age);
                float3 takes = seed < 0.34 ? float3(5.0, 3.1, 0.55) : seed < 0.67 ? float3(0.35, 4.2, 1.3) : float3(4.4, 0.75, 1.1);
                float middle = lerp(0.55, 1.15, smoothstep(0.2, 1.0, d / (radius + 0.001))); // pale in the middle, gathered at the edge
                drop.rgb += takes * middle * cover * (1 - drop.w);
                [branch] if (cover > 0) veins += clouds(carried * 6 + off * 5 + seed * 30, 3) * cover * (1 - drop.w);
                rim += exp(-pow((d - radius) * 130, 2)) * cover * (1 - drop.w) * 2;
                drop.w += cover * (1 - drop.w);
            }
            // Falling: large and near at first.
            [flatten] if (age < 0.12) falling = seed < 0.34 ? float3(0.02, 0.05, 0.35) : seed < 0.67 ? float3(0.45, 0.01, 0.18) : float3(0.01, 0.22, 0.24);
            bead_ = max(bead_, float2(smoothstep(1.0, 0.7, far / (0.052 - 0.26 * age)) * step(age, 0.12),
                smoothstep(0.012, 0.0, length(v - float2(-0.012, 0.014))) * step(age, 0.12)));
            float push = radius * (1 - smoothstep(2.5, 9, age)) * smoothstep(radius * 3 + 0.15, radius, far);
                        here = marks[k].xy + v * sqrt(max(1 - push * push / max(dot(v + off * 0.1, v + off * 0.1), 1e-5), 0.0004));
        }
        moved = here - place;
    }
    p += moved;
    float t = time * 0.014;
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
    [branch] if (drop.w > 0) {
        // The fresh ink has veins of its own, and the light lies on it as on the rest.
        float thick = 0.3 + 0.9 * smoothstep(0.34, 0.66, veins / max(drop.w, 1e-4)) + 0.45 * rim;
        float3 water = float3(2.00, 1.90, 1.74) * exp(-drop.rgb / max(drop.w, 1e-4) * thick);
        water *= 1 + clamp(dot(slope, float2(-0.6, 0.8)) * 3.2, -0.22, 0.28);
        color = lerp(color, water, drop.w * 0.94);
        color += float3(1.35, 0.80, 0.22) * rim * smoothstep(0.45, 0.66, fine) * 0.5;
    }
    color = lerp(color, falling, bead_.x);
    return color + bead_.y * 1.6;
}

// ---------- Dimskog ----------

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

/// What presses do to the eye at `u` from its middle: how far the lids close, how much the pupil widens,
/// how sore it is, and the tear that runs from a poke.
float4 felt(float2 u, float2 mid) {
    float4 f = 0;
    [loop] for (int k = 0; k < 16; k++) {
        [branch] if (marks[k].z < 12) {
            float age = marks[k].z;
            float2 at = marks[k].xy - mid;
            float poked = step(length(at / float2(0.58, 0.26)), 1);
            // A quick blink, or after a poke a long squeeze and one more blink.
            float closed = smoothstep(0, 0.09, age) * (1 - smoothstep(0.14 + 0.36 * poked, 0.40 + 0.65 * poked, age));
            float again = (age - 1.4) / 0.09;
            f.x = max(f.x, max(closed, poked * exp(-again * again)));
            f.y = max(f.y, bump(age, 0.15, 0.5));
            f.z = max(f.z, poked * bump(age, 0.2, 1.8));
            float x = clamp(at.x, -0.42, 0.42), lid = -0.235 * pow(1 - x * x / 0.50, 0.85) + 0.05 * x;
            float t = max(age - 0.8, 0), y = lid - 0.015 - 0.03 * t - 0.040 * t * t, path = x + 0.012 * sin(u.y * 38 + x * 20);
            float2 d = float2(u.x - x - 0.012 * sin(y * 38 + x * 20), u.y - y);
            d.y *= d.y > 0 ? 0.55 : 1;
            float drop = smoothstep(0.024, 0.016, length(d)) * smoothstep(0.0, 0.5, t);
            float wet = smoothstep(0.008, 0.003, abs(u.x - path)) * step(y, u.y) * step(u.y, lid) * smoothstep(0.0, 0.5, t) * smoothstep(9.0, 3.0, age);
            f.w = max(f.w, poked * max(drop, wet * 0.35));
        }
    }
    return f;
}

float3 eyeAt(float2 p, float wide) {
    float2 u = p - float2(wide / 2, 0.5);
    float4 touched = felt(u, float2(wide / 2, 0.5));
    float own = (frac(time / 6.7) * 6.7 - 0.4) / 0.09, open = 1 - max(exp(-own * own), touched.x), arch = saturate(1 - u.x * u.x / 0.50);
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
    [branch] if (touched.z > 0) {
        // Fine red veins that creep in from the corners, and the white around them turns pink.
        float thin = min(abs(noise(u * float2(9, 24) + noise(u * 21) * 2.2) - 0.5), abs(noise(u * float2(14, 33) + noise(u * 29 + 5) * 2.4 + 7) - 0.5) * 1.4);
        float from_ = smoothstep(0.24, 0.50, abs(u.x) + abs(u.y) * 0.6);
        color = lerp(color, color * float3(1.35, 0.62, 0.78), touched.z * from_);
        color = lerp(color, float3(0.80, 0.02, 0.12), touched.z * from_ * smoothstep(0.085, 0.030, thin));
    }
    float rays = 0.55 * noise(way * 13 + r * 5) + 0.45 * noise(way * 34 - r * 9);
    float deep = r / size_;
    float3 iris = lerp(float3(0.02, 0.20, 0.75), float3(0.20, 0.85, 1.75), saturate(rays * 1.7 - 0.35));
    iris += float3(0.35, 0.85, 1.0) * exp(-pow((deep - 0.50 - 0.10 * rays) * 7, 2)) * 0.75; // the bright wreath
    iris *= lerp(0.10, 1, smoothstep(1.0, 0.80, deep));
    color = lerp(color, iris, smoothstep(1.02, 0.98, deep));
    // It widens while the button is down, and startles at every press.
    float down = smoothstep(0, 0.4, marks[0].z - (held > 0 ? 0 : freed)) * (held > 0 ? 1 : exp(-freed * 4));
    float pupil = 0.094 + 0.006 * sin(time * 1.3) + max(0.030 * down, 0.026 * touched.y);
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
    color = lerp(skin, color, smoothstep(-0.003, 0.004, inside) * step(0.001, arch));
    return lerp(color, float3(0.55, 1.35, 2.1), touched.w);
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

/// How far the flower has shut after a touch, 0 to 1. The side that was touched goes first, and it opens again.
float flinch(float2 p, float2 middle) {
    float2 way = (p - middle) / max(length(p - middle), 1e-4);
    float shut_ = 0;
    [loop] for (int k = 0; k < 16; k++) {
        [branch] if (marks[k].z < 7) {
            float2 from = marks[k].xy - middle;
            float age = max(marks[k].z - 0.22 * (1 - dot(way, from / max(length(from), 1e-4))), 0);
            shut_ = max(shut_, (1 - exp(-age * 4.5)) * smoothstep(6.4, 2.0, age));
        }
    }
    return shut_;
}

float4 bloomAt(float2 p, float wide, float open, float shut_) {
    float2 lean = alive * clamp(pointer - float2(wide / 2, 0.5), -0.6, 0.6);
    float2 u = p - float2(wide / 2, 0.5) - lean * 0.035 - 0.006 * float2(sin(time * 0.7), cos(time * 0.9));
    float r = length(u), a = atan2(u.y, u.x);
    [branch] if (shut_ > 0) a += shut_ * 4.5 * r; // wound as it shuts
    float3 color = 0;
    float there = 0;
    for (int k = 0; k < 6; k++) {
        // From the widest petals to the ones that are still folded.
        float grown = smoothstep(0.06 * (5 - k), 0.50 + 0.10 * (5 - k), open * 1.02);
        float breath = 1 + 0.018 * sin(time * 0.8 + k) + 0.06 * dot(u / max(r, 1e-3), lean);
        float far = (0.440 - 0.066 * k) * grown * breath, within = 1, tip = 0.36;
        float many = k < 3 ? 6 : k < 5 ? 5 : 4, turned_ = a * many / (2 * PI) + k * 0.46 + 0.10 * sin(time * 0.23 + k * 1.3) + many * 8;
        // Shut, the petals are short, round and wound around each other.
        [branch] if (shut_ > 0) {
            within = lerp(1, max(0.215 - 0.046 * k, 0) / (0.440 - 0.066 * k), shut_);
            far *= within;
            tip -= 0.24 * shut_;
        }
        float petal = floor(turned_), x = frac(turned_) - 0.5, seed = hash(float2(fmod(petal, many), k * 3 + 1));
        // Every other petal lies on top of its neighbours and is wider.
        float edge = far * (0.86 + 0.14 * seed) * pow(saturate(cos(x * 2.95)), tip) * (1 - 0.055 * exp(-x * x * 220) + 0.014 * sin(a * 31 + seed * 40));
        float in_ = smoothstep(0.003, -0.003, r - edge);
        if (in_ <= 0 || far < 0.004) continue;
        float inner = (0.440 - 0.066 * (k + 1)) * grown * breath * 0.80 * within, up = saturate((r - inner) / max(edge - inner, 1e-3));
        float lines = noise(float2(x * 30 + seed * 9 + 40, r * 7));
        float3 tint = lerp(float3(0.30, 0.015, 0.12), float3(1.15, 0.24, 0.62), smoothstep(0.0, 0.55, up));
        tint = lerp(tint, float3(1.55, 0.86, 1.22), smoothstep(0.45, 0.95, up));
        tint = lerp(tint, float3(1.90, 1.55, 1.75), smoothstep(0.86, 1.0, up + 0.06 * lines)); // the thin rim
        tint *= 0.55 + 0.62 * lines;
        tint *= 1 - 0.80 * smoothstep(0.27, 0.49, abs(x)) * (0.55 + 0.45 * up); // it bends down towards the next one
        tint *= 0.80 + 0.36 * dot(u / max(r, 1e-3), float2(-0.5, 0.8));
        [branch] if (shut_ > 0) tint = lerp(tint, float3(1.90, 1.20, 1.65), shut_ * smoothstep(0.30, 0.46, x)) * (1 + 0.35 * shut_); // each shows its edge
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
    float2 centre = float2(wide / 2, 0.5);
    float shut_ = flinch(middle, centre);
    float4 stays = bloomAt(middle, wide, now.x, shut_);
    color = stays.rgb * stays.a * step(gone, 0.001);
    if (now.y > 0 && now.y < 1) {
        for (int k = 0; k < 3; k++) {
            float away = now.y * (0.75 + 0.75 * k) * (0.7 + 0.6 * hash(cell * 0.37 + k));
            float2 from = middle - float2(away * 1.25, 0.22 * away + 0.10 * sin(away * 7 + other * 6 + k) * away + (other - 0.5) * 0.35 * away);
            float left = saturate(now.y * 2.1 - (from.x / wide) * 0.75 - 0.35 * hash(floor(from / box)));
            float4 flies = bloomAt(from, wide, 1, shut_);
            color += flies.rgb * flies.a * step(0.001, left) * step(0.72, hash(cell + k * 7 + floor(time * 9))) * (1 - now.y) * 1.3;
        }
    }
    // What is left in the middle, and where the next one begins.
    float2 u = middle - float2(wide / 2, 0.5) - alive * clamp(pointer - float2(wide / 2, 0.5), -0.6, 0.6) * 0.035;
    float heart = smoothstep(0.052, 0.030, length(u) + 0.012 * noise(cell * 0.9)) * (now.y > 0 ? 1 - smoothstep(0.90, 1.0, now.y) : smoothstep(0.80, 1.0, now.x));
    heart *= smoothstep(0.75, 0.25, shut_); // the petals close over it
    color = lerp(color, float3(1.75, 1.05, 0.16) * (0.55 + 0.75 * noise(cell * 0.8 + time * 0.6)), heart);
    color += float3(1.5, 0.9, 1.2) * smoothstep(0.016, 0.004, length(u)) * (1 - smoothstep(0.05, 0.12, now.x));
    // Pollen in the dark.
    float2 high = float2(middle.x - time * 0.012, middle.y + 0.02 * sin(middle.x * 5 + time * 0.3));
    float2 speck = floor(high / (box * 3));
    color += float3(0.55, 0.16, 0.34) * step(0.965, hash(speck)) * step(0.80, hash(cell + 2)) * (0.5 + 0.5 * sin(time * 0.9 + hash(speck + 4) * 40)) * (1 - stays.a);
    float bright = saturate(pow(saturate(dot(color, float3(0.36, 0.38, 0.30))), 0.75) * 0.95 + (hash(cell + floor(time * 2 + seed * 9)) - 0.5) * 0.12 * step(0.02, color.r));
    float3 ink_ = color / max(max(color.r, max(color.g, color.b)), 0.05) * (0.18 + 1.30 * bright);
    float3 night = float3(0.010, 0.006, 0.014) + float3(0.060, 0.012, 0.040) * exp(-length(p - float2(wide / 2, 0.5)) * 2.6) * now.x * (1 - now.y) * (1 - 0.6 * shut_);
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

// ---------- Stad från ovan ----------

/// Where on the ground a place on the screen was `ago` seconds ago (xy), and how far from the camera (z).
float3 underneath(float2 at, float wide, float ago) {
    float then = time - ago * pace;
    float2 q = (at - float2(wide / 2, 0.5)) * 2;
    float3 way = normalize(float3(q.x * 1.05, -1.45 + q.y * 0.85, 1.35 + q.y * 0.90));
    way.xz = turned(way.xz, 0.45 + 0.05 * sin(then * 0.03));
    float far = 9.0 / max(-way.y, 0.25);
    return float3(then * float2(0.16, 0.11) + way.xz * far, far);
}

/// The current in the house or the street at `c`, after the power cuts in `cuts` (x, y, reach and age): 0 while it is gone,
/// and more than 1 just as it comes back.
float current(float2 c, float4 cuts[6]) {
    float power = 1, lot = hash(c * 1.7 + 3.3);
    [loop] for (int k = 0; k < 6; k++) {
        float age = cuts[k].w;
        if (age > 10) continue;
        float out_ = distance(c, cuts[k].xy) / cuts[k].z + 0.45 * (hash(c + 11.1) - 0.5);
        if (out_ >= 1) continue;
        float back = age - 2.2 - 5.0 * lot - 1.2 * out_; // one by one, from the edge of it as much as from the middle
        float gone = smoothstep(0.0, 0.06, age - 0.22 * max(out_, 0));
        float again = back < 0 ? 0 : (back < 0.3 ? step(0.45, hash(float2(floor(back * 20), lot * 50))) : 1) + 1.2 * exp(-back * 3.5) * smoothstep(9.9, 8.7, age);
        power = min(power, 1 - gone + again * gone);
    }
    return power;
}

/// The light that a colour of the town becomes on the screen, after a `gain` and an `add` on the way there, and back again. Many small lights
/// are weighed together in it, because the grade and the screen are far from straight lines: an average of the colours themselves is too dark.
float3 shown(float3 c, float3 gain, float3 add) {
    c = pow(saturate(1 - exp(-(c * gain + add) * 1.55)), 1 / 1.22);
    return pow(saturate(lerp(dot(c, float3(0.3, 0.59, 0.11)), c, 1.22)), 2.2);
}

float3 unshown(float3 l, float3 gain, float3 add) {
    float3 c = pow(max(l, 1e-7), 1 / 2.2);
    c = saturate(lerp(dot(c, float3(0.3, 0.59, 0.11)), c, 1 / 1.22));
    return (-log(max(1 - pow(c, 1.22), 1e-4)) / 1.55 - add) / gain;
}

/// A wall of the house in `cell`. `grid` counts its windows across and up, and `foot` is how many of them one dot of the screen covers.
/// From 2.5 dots for a window and down they melt together, two and two, each way for itself: a lump of light is never smaller than a dot and
/// never changes how much light the wall gives. Far away only the average of the house is left.
float3 lit(float2 grid, float2 foot, float2 cell, float3 wall, float seed, float power, float3 gain, float3 add) {
    const float3 WARM = float3(1.25, 0.72, 0.32), COLD = float3(0.65, 0.85, 1.20);
    float2 room_ = floor(grid), w = frac(grid);
    float on = hash(room_ + cell * 13.7), dim = hash(room_ + cell * 3.1 + 5), kind = frac(seed * 7);
    float share = 0.15 + 0.65 * hash(cell + 23.3); // how many of the rooms of this house are lit
    on = step(1 - share, on) * (frac(on * 57) > 0.97 ? step(0.5, frac(time * 0.05 + dim)) : 1);
    float2 soft = clamp(foot * 0.5, 0.05, 0.15);
    float2 pane = smoothstep(float2(0.15, 0.22) - soft, float2(0.15, 0.22) + soft, w) * smoothstep(float2(0.87, 0.85) + soft, float2(0.87, 0.85) - soft, w);
    float3 lamp = lerp(WARM, COLD, step(0.72, frac(kind + dim * 0.35))) * (0.25 + 0.75 * dim) * 1.25 * power;
    float2 deep = log2(max(foot / 0.4, 1e-3)), lod = clamp(deep, 0, 5);
    bool melts = max(lod.x, lod.y) > 0;
    // Where a dot is all wall or all glass there is nothing to weigh.
    float whole = on * pane.x * pane.y;
    [branch] if (!melts && abs(whole - 0.5) >= 0.5) return wall + whole * lamp;
    float3 unlit = shown(wall, gain, add), glass = shown(wall + lamp, gain, add), mean_ = 0;
    // The average lit window: `dim` makes it warm up to the first of these, cold up to the second, and warm again.
    [branch] if (melts) {
        float ends[4] = { 0, saturate((0.72 - kind) / 0.35), saturate((1 - kind) / 0.35), 1 };
        for (int part = 0; part < 3; part++) {
            float lo = ends[part], hi = ends[part + 1], m = (lo + hi) / 2, r = (hi - lo) * 0.288675; // two points of Gauss
            float3 tint = (part == 1 ? COLD : WARM) * 1.25 * power;
            mean_ += (hi - lo) / 2 * (shown(wall + tint * (0.25 + 0.75 * (m - r)), gain, add) + shown(wall + tint * (0.25 + 0.75 * (m + r)), gain, add));
        }
    }
    float2 level = floor(lod), t = lod - level;
    float3 sum = unlit;
    [loop] for (int j = 0; j < 4; j++) {
        float2 pick = float2(j & 1, j >> 1), l = min(level + pick, 5);
        float weight = (pick.x ? t.x : 1 - t.x) * (pick.y ? t.y : 1 - t.y);
        [branch] if (weight <= 0) continue;
        float cover = weight * (l.x > 0 ? 0.72 : pane.x) * (l.y > 0 ? 0.63 : pane.y);
        [branch] if (l.x + l.y == 0) sum += cover * on * (glass - unlit);
        else {
            // The lumps differ as much as true averages of so many windows would.
            float2 soften = step(0.5, l), g = grid / exp2(l) - 0.5 * soften, first = floor(g), part = (g - first) * soften, key = cell * 13.7 + l * float2(31.7, 57.3);
            float lump = lerp(lerp(hash(first + key), hash(first + float2(1, 0) + key), part.x), lerp(hash(first + float2(0, 1) + key), hash(first + 1 + key), part.x), part.y);
            float sway = min(1, 1.8 * sqrt((1.1 / share - 1) / exp2(l.x + l.y)));
            sway = min(1, sway * (1 + 0.225 * soften.x) * (1 + 0.225 * soften.y)) * saturate(6 - max(deep.x, deep.y));
            sum += cover * share * 0.985 * (1 + sway * (2 * lump - 1)) * (mean_ - unlit);
        }
    }
    return unshown(sum, gain, add);
}

float3 above(float2 p, float wide) {
    float2 q = (p - float2(wide / 2, 0.5)) * 2;
    float turn = 0.45 + 0.05 * sin(time * 0.03);
    float3 from = float3(time * 0.16, 9.6, time * 0.11), way = float3(q.x * 1.05, -1.45 + q.y * 0.85, 1.35 + q.y * 0.90);
    float ang = 2.4 / (length(way) * size.y); // the angle that one dot of the screen covers
    way = normalize(way);
    way.xz = turned(way.xz, turn);
    float2 lie = sqrt(1 + way.xz * way.xz / max(way.y * way.y, 0.01)); // how a dot is stretched on level ground, along x and z
    float start = (from.y - 5.6) / -way.y;
    float3 at = from + way * start;
    float2 cell = floor(at.xz), step_ = sign(way.xz), speed = abs(1 / way.xz);
    float2 next = (step_ * 0.5 + 0.5 + step_ * (cell - at.xz)) * speed; // distance to the next wall of each kind
    // A press cuts the power around the place, for the houses that stood there then.
    float4 cuts[6];
    bool dark = alive > 0 && marks[0].z < 10;
    for (int k = 0; k < 6; k++) {
        float3 g = underneath(marks[k].xy, wide, marks[k].z);
        cuts[k] = float4(g.xy, 0.19 * g.z, marks[k].z);
    }
    // The first house on the way. It is painted after the loop, where the air in front of it is known.
    bool hit = false, roof = false, east = false;
    float far = start - at.y / way.y, seed = 0, other = 0, tall = 0;
    float2 half_ = 0;
    float3 h = 0, local = 0;
    for (int i = 0; i < 46; i++) {
        float big = hash(floor(cell / 5) + 7.7);
        seed = hash(cell + 0.5);
        other = hash(cell + 41);
        tall = seed < 0.08 ? 0.02 : 0.30 + 0.9 * other + (big > 0.50 ? 4.2 * pow(other, 2.0) : 0);
        half_ = 0.30 + 0.09 * float2(hash(cell + 3), hash(cell + 9));
        // The box of this house.
        float3 mid = float3(cell.x + 0.5, tall / 2, cell.y + 0.5), size_ = float3(half_.x, tall / 2, half_.y);
        float3 n = (at - mid) / way, k = size_ / abs(way);
        float3 in_ = -n - k, out_ = -n + k;
        float a = max(max(in_.x, in_.y), in_.z), b = min(min(out_.x, out_.y), out_.z);
        if (a < b && b > 0) {
            h = at + way * a;
            local = h - mid;
            far = start + a;
            roof = a == in_.y;
            east = a == in_.x;
            hit = true;
            break;
        }
        // Out through the wall to the next one, unless the ground comes first.
        float move = min(next.x, next.y), ground = -at.y / way.y;
        if (ground < move + 0.001) break;
        if (next.x < next.y) { cell.x += step_.x; next.x += speed.x; } else { cell.y += step_.y; next.y += speed.y; }
    }
    // The air glows of the town, and thin clouds pass below the camera.
    float haze = 1 - exp(-max(far - 7, 0) * 0.060);
    float3 air = float3(0.085, 0.056, 0.060) + float3(0.11, 0.055, 0.025) * noise(float2(p.x * 2, 1));
    float thin = smoothstep(0.50, 0.85, clouds(p * float2(1.5, 2.0) + float2(time * 0.018, time * 0.012), 5)) * 0.55;
    const float3 CLOUD = float3(0.11, 0.10, 0.15);
    float2 dot_ = far * ang * lie; // what one dot covers on a roof or on the ground, along x and z
    float3 color = 0;
    float power = 1;
    [branch] if (hit) {
        [branch] if (dark) power = current(cell + 0.5, cuts);
        if (roof) {
            color = float3(0.016, 0.020, 0.034) * (0.6 + 0.8 * other);
            float2 edge = abs(local.xz) / half_, w = 1 / (1 + 210 * dot_ * dot_);
            color += float3(0.05, 0.07, 0.12) * lerp(smoothstep(0.86, 0.96, max(edge.x, edge.y)), 0.17, smoothstep(0.012, 0.035, max(dot_.x, dot_.y)));
            if (tall > 3.4) color += float3(1.8, 0.10, 0.06) * sqrt(w.x * w.y) * exp(-dot(w, local.xz * local.xz) * 420) * (0.5 + 0.5 * sin(time * 2.2 + seed * 40)) * min(power, 1);
            color += seed > 0.93 && tall < 1.5 ? float3(0.10, 0.65, 0.95) * smoothstep(0.75, 0.2, max(edge.x, edge.y)) * 0.22 * power : 0; // a pool
        } else {
            float across = max(abs(east ? way.x : way.z), 0.03), along = east ? way.z : way.x;
            float2 foot = far * ang * float2(13, 10) * sqrt(1 + float2(along * along, way.y * way.y) / (across * across));
            // What the air, the clouds and the dark corners of the picture do to a colour on its way: times `gain`, plus `add`.
            float2 e = float2(p.x / wide - 0.5, 0.5 - p.y);
            float corner = 1 - 0.38 * dot(e, e);
            float3 gain = max((1 - haze) * (1 - thin), 0.02) * corner, add = (air * haze * (1 - thin) + CLOUD * thin) * corner;
            float3 wall = float3(0.010, 0.013, 0.022) + float3(0.40, 0.19, 0.07) * exp(-h.y * 3.4) * 0.5 * min(power, 1);
            color = lit(float2((east ? local.z : local.x) * 13, h.y * 10), foot, cell, wall, seed, power, gain, add);
        }
    } else {
        float3 g = at + way * (far - start);
        float2 f = frac(g.xz), from_ = min(f, 1 - f); // streets lie on the whole numbers
        float main_x = step(frac(round(g.x) / 4.0 + 0.01), 0.1), main_z = step(frac(round(g.z) / 4.0 + 0.01), 0.1);
        [branch] if (dark) power = current(floor(g.xz * 2) * 0.5 + 0.25, cuts);
        // Everything that shines down here grows as wide as a dot and fades as much, so that far streets are lines and not specks.
        float2 fall = 9 / (1 + 4.5 * dot_), glow = 0.10986 * fall / (1 - exp(-fall / 2)) * exp(-from_ * fall);
        color = float3(0.020, 0.018, 0.022) + float3(0.55, 0.27, 0.09) * (glow.x * (0.22 + 1.8 * main_x) + glow.y * (0.22 + 1.8 * main_z)) * 0.62 * power;
        const float3 RED = float3(1.9, 0.16, 0.08), WHITE = float3(1.7, 1.55, 1.25);
        for (int d = 0; d < 2; d++) { // cars along each street, one way on each side
            float along = d ? g.z : g.x, across = d ? g.x : g.z, street_ = round(across), side = across > street_ ? 1 : -1;
            float run = along * 1.6 * side + time * (0.7 + 0.5 * hash(float2(street_, d + 3))) + hash(float2(street_, side + d * 9)) * 30;
            float car = floor(run), busy = d ? main_x : main_z, other_ = abs(across - street_) + 0.075;
            float2 c = float2((frac(run) - 0.5) / 1.6, abs(across - street_) - 0.075), w = 1 / (1 + float2(65, 450) * (d ? dot_.yx * dot_.yx : dot_ * dot_));
            float here = step(1 - 0.25 - 0.5 * busy, hash(float2(car, street_ + 17 * d + side)));
            bool back = side > 0 == (d == 0);
            w.y = max(w.y, 0.003);
            float3 cars = (back ? RED : WHITE) * here * sqrt(w.x * w.y) * exp(-c.y * c.y * 900 * w.y - c.x * c.x * 130 * w.x);
            // Far away they are a red ribbon and a white one.
            float3 ribbon = (0.25 + 0.5 * busy) * 0.2487 * sqrt(w.y) * ((back ? RED : WHITE) * exp(-c.y * c.y * 900 * w.y) + (back ? WHITE : RED) * exp(-other_ * other_ * 900 * w.y));
            color += lerp(ribbon, cars, smoothstep(0.33, 0.75, min(w.x, w.y))) * 1.3;
        }
        float2 lamp = frac(g.xz * 2 + 0.25) - 0.5, home = frac((floor(g.xz * 2 + 0.25) + 0.25) * 0.5), w = 1 / (1 + 120 * dot_ * dot_);
        float ball = sqrt(w.x * w.y) * exp(-60 * dot(w, lamp * lamp)) * step(min(home.x, home.y), 0.3);
        color += float3(1.2, 0.62, 0.22) * lerp(0.0893 * (glow.x + glow.y), ball, smoothstep(0.133, 0.33, min(w.x, w.y))) * 0.35 * power;
    }
    color = lerp(lerp(color, air, haze), CLOUD, thin);
    // The flash of the fuse that went.
    [branch] if (dark) {
        [loop] for (int k = 0; k < 6; k++) {
            float age = marks[k].z;
            if (age > 1) continue;
            float2 d = p - marks[k].xy;
            float spit = max(step(0.35, hash(float2(floor(age * 24), k))), step(age, 0.1));
            color += float3(0.45, 0.70, 1.6) * (exp(-dot(d, d) * 2500) * 2.5 + exp(-length(d) * 16) * 0.35) * exp(-age * 7) * spit;
        }
    }
    return color;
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

/// A drop over what lies behind it.
float3 wetted(float3 under, float4 wet) {
    return lerp(under, under * 0.45 + wet.rgb, wet.w);
}

/// A leaf at rest: its root, how long it is and which way it points.
struct Leaf { float2 at; float long_, angle, a, b, c, near; };

Leaf leaf_(int i, float wide) {
    Leaf l;
    l.a = hash(float2(i, 3.3)); l.b = hash(float2(i, 8.1)); l.c = hash(float2(i, 15.7)); l.near = i / 43.0;
    int place_ = (i * 17) % 44; // eleven across and four up, in a mixed order
    l.at = float2((place_ % 11 + 0.2 + 0.6 * l.b) / 11 * wide, (place_ / 11 + 0.1 + 0.8 * l.c) / 4);
    l.at -= 0.22 * float2(cos(l.a * 2 * PI), sin(l.a * 2 * PI)); // the middle of the leaf, not its root
    l.long_ = lerp(0.34, 0.60, l.c) * lerp(0.8, 1.15, l.near);
    l.angle = l.a * 2 * PI;
    return l;
}

/// How far a leaf has turned in the wind at `t`. `lift` is how much the pointer stirs it.
float sway_(int i, float a, float t, float lift) {
    return 0.045 * sin(t * (0.35 + 0.3 * a) + i) + 0.05 * lift * sin(t * 2.2 + i * 2);
}

/// How far the rib bends aside, `x` from the root to the tip.
float bend_(float b, float x) {
    return 0.16 * (b - 0.5) * sin(x * PI);
}

float broad_(float x) {
    return 0.235 * pow(saturate(sin(PI * pow(x, 0.72))), 0.80) + 0.0001;
}

/// Whether a leaf at rest lies over a place.
bool covers(Leaf l, float2 at) {
    float2 q = turned(at - l.at, -l.angle) / l.long_;
    return q.x > 0 && q.x < 1 && abs(q.y + bend_(l.b, q.x)) < broad_(q.x);
}

/// The topmost leaf under a place, or -1. From the leaves at rest, so that the answer never changes on the way.
int topLeaf(float2 at, float wide) {
    int found = -1;
    [loop] for (int i = 0; i < 44; i++) {
        if (covers(leaf_(i, wide), at)) found = i;
    }
    return found;
}

/// Where the drop of a cell in leaf `i` sits (xy), and how large it is at most (z, in heights). `t` is when it is asked about.
float3 dropAt(int i, Leaf l, float2 cell, float t) {
    float2 grid = cell + 0.5 + (float2(hash(cell + 2.2), hash(cell + 6.4)) - 0.5) * 0.45;
    float seed = hash(cell + i), scale = 15 * l.long_ / 0.45;
    float2 q = (grid - i * 3.1) / scale;
    q.y -= bend_(l.b, saturate(q.x));
    // The pointer is at the place when it is asked about, so the leaf is stirred.
    float2 at = l.at + turned(q * l.long_, l.angle + sway_(i, l.a, t, 0.9));
    return float3(at, seed > 0.5 ? (0.10 + 0.23 * frac(seed * 31)) * 0.45 / 15 : 0);
}

/// A popped drop grows back slowly, somewhere between 20 and 40 seconds later.
float regrown(float age, float seed) {
    float wait = 20 + 18 * frac(seed * 57);
    return smoothstep(wait, wait + 4, age);
}

/// How a leaf gives way when its tip is taken `v` aside: how far it turns, bends and stretches.
float3 yields(Leaf l, float2 v, float sway) {
    float2 local = turned(v, -(l.angle + sway)) / l.long_;
    return float3(clamp(local.y * 0.6, -0.5, 0.5), local.y * 0.4, 1 + clamp(local.x, -0.12, 0.12));
}

/// A place along the rib of a leaf that has given way, 0 at the root and 1 at the tip.
float2 along_(Leaf l, float2 v, float sway, float x) {
    float3 give = yields(l, v, sway);
    return l.at + turned(float2(x, give.y * x * x - bend_(l.b, x)) * l.long_ * give.z, l.angle + sway + give.x);
}

/// How near a press or a drag must come to a drop to burst it, and how far the wind can have carried the drop since.
static const float REACH = 0.016, CARRIED = 0.10;
static const int PRESSES = 16, MARKS = 64;

/// A burst drop: a flat blot, and droplets that fly out and fall.
float3 splash(float3 color, float2 p, float2 c, float r, float age) {
    float s = age / 0.45;
    if (s >= 1) return color;
    float2 d = p - c;
    float4 blot = drop_(d / float2(1 + 2.2 * sqrt(s), max(1 - 1.6 * s, 0.35)), r * 1.15);
    blot.w *= saturate(1 - s * 2);
    color = wetted(color, blot);
    float size_ = max(r, 0.006);
    for (int j = 0; j < 5; j++) {
        float h = hash(c * 91 + j), turn = 0.25 + (j + h) * PI / 6.2;
        float2 v = float2(cos(turn), sin(turn) * 0.8) * (0.09 + 0.08 * hash(c * 53 + j));
        float4 bit = drop_(d - v * age + float2(0, 0.45 * age * age), size_ * (0.42 + 0.30 * h) * (1 - 0.4 * s));
        bit.w *= smoothstep(1.0, 0.6, s);
        color = wetted(color, float4(bit.rgb * 1.3 + float3(0.04, 0.12, 0.08), bit.w));
    }
    return color;
}

/// The topmost drop at a pixel, noted on the way through the leaves, so that what has happened to it is worked out once and not for every leaf.
struct Noted { int i; float2 cell, off; float3 leaf; float4 wet, run; float r, show, keep, fade; };

/// All the leaves over `color`, the nearest last.
float3 canopy(float3 color, float2 p, float wide, float lift, uniform bool touched, int grabbed, float2 pulled, float2 middle, float gather, inout Noted hit) {
    for (int i = 0; i < 44; i++) {
        Leaf l = leaf_(i, wide);
        float a = l.a, c = l.c, b = l.b, near = l.near, long_ = l.long_;
        float2 at = l.at;
        float sway = sway_(i, a, time, lift), bend = 0;
        bool mine = touched && i == grabbed;
        if (mine) {
            float3 give = yields(l, pulled, sway);
            sway += give.x;
            bend = give.y;
            long_ *= give.z;
        } else if (touched && grabbed >= 0) { // the neighbours give a little
            float2 apart = at + 0.5 * long_ * float2(cos(l.angle), sin(l.angle)) - middle;
            at += pulled * 0.16 * exp(-dot(apart, apart) * 30);
        }
        float2 q = turned(p - at, -(l.angle + sway)) / long_;
        float x = saturate(q.x);
        q.y += bend_(b, x) - bend * x * x;
        float half_ = broad_(x);
        float d = abs(q.y) - half_;
        d = q.x < 0 ? length(float2(q.x, q.y)) : q.x > 1 ? length(float2(q.x - 1, q.y)) : d;
        float shade = 1 - 0.62 * exp(-max(d, 0) * long_ * 34) * step(0, d); // its shadow
        color *= shade;
        hit.keep *= shade;
        float inside = smoothstep(0.0022 / long_, -0.0010 / long_, d);
        if (inside <= 0) continue;
        float v = q.y / half_, side = sign(q.y);
        float vein = abs(frac((q.x - abs(q.y) * 0.85) * 11 + 0.15 * sin(i)) - 0.5) * 2;
        float rib = smoothstep(0.016, 0.004, abs(q.y) - 0.004 * (1 - x));
        float bulge = sqrt(saturate(vein)) * 0.5;
        float angle = l.angle + (side > 0 ? 1.1 : -1.1);
        float light_ = 0.5 + 0.5 * cos(angle - 2.2);
        float3 leaf = lerp(float3(0.006, 0.050, 0.030), float3(0.030, 0.190, 0.085), light_ * (0.55 + 0.45 * abs(v)) * (0.6 + 0.6 * bulge));
        leaf += float3(0.05, 0.14, 0.11) * pow(light_, 4) * smoothstep(0.75, 0.2, abs(abs(v) - 0.45)) * 0.85;
        leaf *= 0.55 + 0.75 * near;
        leaf = lerp(leaf, float3(0.10, 0.27, 0.13) * (0.5 + 0.6 * near), max(rib, smoothstep(0.16, 0.02, vein) * 0.35) * 0.75);
        leaf += float3(0.10, 0.30, 0.16) * smoothstep(0.02, 0.0, abs(d + 0.006)) * 0.35 * light_;
        // Drops that gather, and now and then one that runs along the rib. On a pulled leaf they all slide towards the tip.
        float2 from = q;
        float2 squeeze = 1;
        if (mine) {
            squeeze = float2(1 - 0.45 * gather, 1 + 0.6 * gather * x);
            from = float2(q.x - 0.45 * gather * x, q.y * squeeze.y);
        }
        float2 grid = from * 15 * long_ / 0.45 + i * 3.1, cell = floor(grid);
        float seed = hash(cell + i);
        float2 off = frac(grid) - 0.5 - (float2(hash(cell + 2.2), hash(cell + 6.4)) - 0.5) * 0.45;
        off = turned(off / squeeze, l.angle + sway);
        float age = frac(time * 0.02 + seed * 9);
        float r = (0.10 + 0.23 * frac(seed * 31)) * smoothstep(0, 0.15, age) * smoothstep(1, 0.93, age) + 0.0001;
        float show = step(0.50, seed) * step(d * long_, -0.012);
        float4 wet = drop_(off, r) * show;
        float slide = frac(time * 0.05 * (0.6 + c) + b) * 1.6;
        float4 run = drop_(turned(q - float2(slide, 0), l.angle + sway) * long_, 0.0105) * step(slide, 0.97);
        // Those that slid past where they began fade, or new ones would come out of nothing at the root.
        float fade = mine ? 1 - gather * smoothstep(0.25, 0.0, from.x) : 1;
        wet.w *= fade;
        hit.keep *= 1 - inside;
        if (touched && (wet.w > 0 || run.w > 0)) {
            hit.i = i; hit.cell = cell; hit.off = off; hit.leaf = leaf; hit.wet = wet; hit.run = run;
            hit.r = r; hit.show = show; hit.keep = inside; hit.fade = fade;
        }
        leaf = wetted(leaf, run.w > wet.w ? run : wet);
        color = lerp(color, leaf, inside);
    }
    return color;
}

float3 leaves(float2 p, float wide) {
    float3 color = float3(0.003, 0.010, 0.009) + float3(0.010, 0.050, 0.034) * clouds(p * 2 + 3, 3);
    float lift = alive * exp(-length(p - pointer) * 5);
    // Nothing below costs anything until somebody has pressed. If the newest press and point are old, all are.
    bool marked = alive > 0 && (marks[0].z < 45 || marks[PRESSES].z < 45);

    // The leaf that the latest press took, and how far its tip has been pulled.
    int grabbed = -1;
    float2 pulled = 0, pull = 0, middle = 0;
    float gather = 0, far = 0;
    bool released = false;
    float press = marks[0].z;
    [branch] if (marked && press < 45) {
        grabbed = topLeaf(marks[0].xy, wide);
        released = held < 0.5 && freed <= press;
        if (grabbed >= 0) {
            // How far the pointer has taken it, and no further than a leaf can go.
            float2 way = (released ? freed_at : pointer) - marks[0].xy;
            far = length(way);
            way *= min(1, 0.18 / max(far, 1e-5)) * smoothstep(0, 0.15, released ? press - freed : press);
            far = min(far, 0.18);
            gather = smoothstep(0.05, 1.0, released ? press - freed : press) * saturate((far - 0.015) / 0.06);
            // Let go, it swings back and forth and comes to rest.
            pull = released ? way * exp(-2.6 * freed) * cos(13 * freed) * smoothstep(2.0, 1.4, freed) : way;
            if (held > 0.5 || released) pulled = pull;
            // A press makes it dip.
            pulled.y -= 0.03 * exp(-4 * press) * sin(11 * press) * step(press, 2);
            pull = way;
            Leaf l = leaf_(grabbed, wide);
            middle = l.at + 0.5 * l.long_ * float2(cos(l.angle), sin(l.angle));
        }
    }

    // Two copies of the loop, so that the one for a picture that nobody has pressed on costs what it did before.
    Noted hit = (Noted)0;
    hit.i = -1;
    [branch] if (marked) color = canopy(color, p, wide, lift, true, grabbed, pulled, middle, gather, hit);
    else color = canopy(color, p, wide, lift, false, -1, 0, 0, 0, hit);

    // What has happened to that drop: burst by a press or a drag, or shaken off with all the others on a leaf that was pulled.
    [branch] if (hit.i >= 0) {
        Leaf l = leaf_(hit.i, wide);
        float seed = hash(hit.cell + hit.i);
        float3 here = dropAt(hit.i, l, hit.cell, time);
        float4 wet = hit.wet, run = hit.run;
        float grow = 1, flat_ = 0;
        [loop] for (int k = 0; k < MARKS; k++) {
            float4 m = marks[k];
            if (m.z >= 45) continue;
            bool press_ = k < PRESSES;
            // The drag that pulls a leaf does not burst what gathers on it.
            if (!press_ && hit.i == grabbed && m.z <= press) continue;
            float then = time - m.z * pace;
            // Most marks are nowhere near, and that is cheap to see.
            [branch] if (distance(here.xy, m.xy) < CARRIED) {
                float3 was = dropAt(hit.i, l, hit.cell, then);
                if (distance(was.xy, m.xy) < was.z + REACH) {
                    grow = min(grow, regrown(m.z, seed));
                    flat_ = max(flat_, saturate(1 - m.z / 0.1));
                }
            }
            // The leaf that the latest press took is shaken when it is let go, and older ones have been.
            // (HLSL works out both sides of &&, so each step that costs has an if of its own.)
            [branch] if (press_ && m.w > 1.5 && (k > 0 || released)) {
                [branch] if (covers(l, m.xy)) {
                    [branch] if (topLeaf(m.xy, wide) == hit.i) {
                        float since_ = k ? m.z : freed;
                        grow = min(grow, regrown(since_, seed));
                        flat_ = max(flat_, saturate(1 - since_ / 0.12));
                    }
                }
            }
            // The running drop stays away until it comes again.
            if (run.w <= 0) continue;
            float turns = 0.05 * (0.6 + l.c), was_slide = frac(then * turns + l.b) * 1.6;
            float2 runner = l.at + turned(float2(was_slide, -bend_(l.b, saturate(was_slide))) * l.long_, l.angle + sway_(hit.i, l.a, then, 0.9));
            if (floor(then * turns + l.b) == floor(time * turns + l.b) && was_slide < 0.97 && distance(runner, m.xy) < 0.0105 + REACH) run.w = 0;
        }
        // A burst drop spreads out and is gone, then it grows back from nothing.
        if (grow < 1) {
            float spread = flat_ > 0 ? 1 + 0.8 * (1 - flat_) : grow;
            wet = drop_(hit.off, hit.r * spread + 0.0001) * hit.show;
            wet.w *= (flat_ > 0 ? flat_ : step(0.001, grow)) * hit.fade;
        }
        color += (wetted(hit.leaf, run.w > wet.w ? run : wet) - wetted(hit.leaf, hit.run.w > hit.wet.w ? hit.run : hit.wet)) * hit.keep;
    }

    // Bursts: each young mark that hit a drop which was still there.
    [branch] if (marked) [loop] for (int k = 0; k < MARKS; k++) {
        float4 m = marks[k];
        if (m.z >= 0.45 || distance(p, m.xy) > 0.09) continue;
        int i = topLeaf(m.xy, wide);
        if (i < 0 || k >= PRESSES && i == grabbed && m.z <= press) continue;
        Leaf l = leaf_(i, wide);
        float then = time - m.z * pace;
        float2 q = turned(m.xy - l.at, -(l.angle + sway_(i, l.a, then, 0.9))) / l.long_;
        q.y += bend_(l.b, saturate(q.x));
        float2 first = floor(q * 15 * l.long_ / 0.45 + i * 3.1) - 1;
        for (int n = 0; n < 9; n++) {
            float2 cell = first + float2(n % 3, n / 3);
            float3 was = dropAt(i, l, cell, then);
            float seed = hash(cell + i), age = frac(then * 0.02 + seed * 9);
            float r = was.z * smoothstep(0, 0.15, age) * smoothstep(1, 0.93, age);
            if (r < 0.0015 || distance(was.xy, m.xy) >= was.z + REACH) continue;
            bool gone = false; // already burst
            [loop] for (int o = 0; o < MARKS && !gone; o++) {
                [branch] if (marks[o].z > m.z && marks[o].z < 45 && distance(was.xy, marks[o].xy) < CARRIED)
                    gone = distance(dropAt(i, l, cell, time - marks[o].z * pace).xy, marks[o].xy) < was.z + REACH;
            }
            // A leaf that is pulled hides what bursts on those below it.
            bool hidden = false;
            [branch] if (!gone && i < grabbed) {
                Leaf top = leaf_(grabbed, wide);
                float sway = sway_(grabbed, top.a, time, lift);
                float3 give = yields(top, pulled, sway);
                float2 on = turned(p - top.at, -(top.angle + sway + give.x)) / (top.long_ * give.z);
                float x = saturate(on.x);
                hidden = on.x > 0 && on.x < 1 && abs(on.y + bend_(top.b, x) - give.y * x * x) < broad_(x);
            }
            if (!gone && !hidden) color = splash(color, p, was.xy, r, m.z);
        }
    }

    // The drops that a leaf throws off when it is let go, and the one that falls after a click.
    [branch] if (grabbed >= 0 && released && freed < 2.6) {
        Leaf l = leaf_(grabbed, wide);
        float sway = sway_(grabbed, l.a, time - freed * pace, 0.9);
        bool thrown = far > 0.03;
        int many = thrown ? 3 + (int)(5 * saturate(far / 0.18)) : 1;
        for (int k = 0; k < many; k++) {
            float h = hash(float2(k, marks[0].x * 37)), h2 = hash(float2(marks[0].y * 41, k)), h3 = frac(h * 13 + h2 * 7);
            float t = max(freed - (thrown ? 0.09 * h3 : 0.12), 0);
            float along = thrown ? 1 - 0.55 * h * saturate(k / 2.0) : 1; // the first one from the tip
            float2 s = along_(l, pull, sway, along) + (thrown ? float2(h3 - 0.5, h2 - 0.8) * 0.02 : float2(0, -0.006));
            float2 v = thrown ? -pull * (1.6 + 2.4 * h2) * along + float2((h - 0.5) * 0.7, 0.05 + 0.35 * h3) : 0;
            float G = 1.8, r = thrown ? 0.0050 + 0.0050 * h2 : 0.0090;
            float2 now_ = s + v * t - float2(0, 0.5 * G * t * t);
            // Where it could land: the first of these places that lies on a leaf.
            float T[4];
            bool close = distance(p, now_) < 0.06;
            for (int n = 0; n < 4; n++) {
                float depth = 0.10 + 0.14 * n + 0.10 * h;
                T[n] = (v.y + sqrt(v.y * v.y + 2 * G * depth)) / G;
                close = close || distance(p, s + v * T[n] - float2(0, 0.5 * G * T[n] * T[n])) < 0.07;
            }
            [branch] if (!close) continue;
            float land = 99;
            [loop] for (int n = 0; n < 4 && land > 90; n++) {
                int on = topLeaf(s + v * T[n] - float2(0, 0.5 * G * T[n] * T[n]), wide);
                if (on >= 0 && on != grabbed) land = T[n];
            }
            if (t < land) {
                float2 speed = v - float2(0, G * t), way = speed / max(length(speed), 1e-5), dd = p - now_;
                // Stretched along the way it falls.
                dd -= way * dot(dd, way) * (1 - 1 / (1 + 0.45 * min(length(speed), 1.4)));
                float2 shade = dd - float2(0.010, -0.016);
                color *= 1 - 0.40 * exp(-dot(shade, shade) / (r * r * 1.6)) * saturate(t * 8);
                float4 wet = drop_(dd, r);
                color = wetted(color, float4(wet.rgb + float3(0.008, 0.028, 0.018), wet.w));
            } else {
                color = splash(color, p, s + v * land - float2(0, 0.5 * G * land * land), r, t - land);
            }
        }
    }

    // What has gathered hangs at the tip.
    [branch] if (grabbed >= 0 && held > 0.5 && gather > 0) {
        Leaf l = leaf_(grabbed, wide);
        float sway = sway_(grabbed, l.a, time, lift);
        float2 tip = along_(l, pulled, sway, 1);
        float r = 0.004 + 0.0095 * gather;
        float2 dd = (p - tip + float2(0, r * 0.75)) * float2(1.08, 0.88), shade = dd - float2(0.008, -0.012);
        color *= 1 - 0.35 * exp(-dot(shade, shade) / (r * r * 1.5)) * gather;
        float4 wet = drop_(dd, r);
        color = wetted(color, float4(wet.rgb + float3(0.02, 0.07, 0.045), wet.w * saturate(gather * 3)));
    }
    float2 sun = p - float2(wide * 0.22, 1.1);
    return color * (0.85 + 1.15 * exp(-dot(sun, sun) * 1.0));
}

// ---------- Rymdfönster ----------

/// Takes a colour of a map, which is as it should be seen, back to the light that the grade in `picture` makes it from.
float3 ungrade(float3 v) {
    v = lerp(dot(v, float3(0.3, 0.59, 0.11)), v, 1 / 1.22);
    return -log(1 - pow(saturate(v) * 0.97, 1.22)) / 1.55;
}

/// Where on a map a place of the unit ball is, and how far that moves to the next dot across and down (`qx` and `qy` are those moves on the ball).
/// Never a difference of two places on the map, which would leave a seam at the date line.
float2 mapped(float3 q, float3 qx, float3 qy, out float4 grad) {
    float flat_ = max(q.x * q.x + q.z * q.z, 1e-4), up = 1 / (PI * sqrt(max(1 - q.y * q.y, 4e-4)));
    grad = float4((q.z * qx.x - q.x * qx.z) / (flat_ * 2 * PI), -qx.y * up, (q.z * qy.x - q.x * qy.z) / (flat_ * 2 * PI), -qy.y * up);
    return float2(atan2(q.x, q.z) / (2 * PI) + 0.5, 0.5 - asin(clamp(q.y, -1, 1)) / PI);
}

/// The colour of lights as bright as `l` in a night map, with the glow of a big city around them (`big`, from a small copy of the map).
float3 lamplight(float l, float big) {
    l = saturate((l - LAMP_FLOOR) / (1 - LAMP_FLOOR));
    big = saturate((big - LAMP_FLOOR) / (1 - LAMP_FLOOR));
    return lerp(float3(1.0, 0.68, 0.32), float3(1.0, 0.90, 0.72), smoothstep(0.5, 1.0, l)) * (pow(l, 1.4) + LAMP_GLOW * big * big);
}

/// A globe that has been let go: it runs on a little, and then comes back.
static const float2 COAST = float2(5, 2);
float coast(float age) {
    return (1 + COAST.x * age) * exp(-COAST.y * age);
}

/// How far the hand has turned the globe, sideways and over, in heights of the screen.
float2 handled() {
    // It takes hold while the pointer is on its way there, so that nothing jumps.
    float2 turn = held > 0 ? (pointer - spot) * smoothstep(0.0, 0.4, marks[0].z) : (lerp(pointer, freed_at, smoothstep(0.0, 0.3, freed)) - spot) * coast(freed);
    if (held == 0 && freed > marks[0].z) turn = 0; // a tap so short that it has not been let go yet
    turn += earlierDrags(9, COAST.x, COAST.y); // what is left of them, when the globe is caught again
    // A tap flicks it, away from the side that was touched.
    [loop] for (int i = 0; i < 16; i++) {
        float age = marks[i].z;
        if (age >= 7) break;
        float2 off = clamp((float2(0.99, 0.40) - marks[i].xy) * 2.5, -1, 1);
        turn += (off + float2(off.x < 0 ? -0.6 : 0.6, 0)) * 0.11 * exp(-1.1 * age) * sin(2.6 * age) * smoothstep(7.0, 4.0, age);
    }
    return turn;
}

/// A direction of the screen as a direction of the earth: the slow turn, and what the hand has tipped and spun.
float3 spun(float3 v, float s, float c, float2 turn, float r) {
    float3 m = float3(c * v.x + s * v.z, v.y, c * v.z - s * v.x);
    [branch] if (any(abs(turn) > 0.00001)) {
        m.yz = turned(m.yz, turn.y / (r + abs(turn.y)));
        float2 round__ = turned(m.xz, turn.x / r);
        m.xz = round__;
    }
    return m;
}

float3 earth(float2 d, float r, float2 turn) {
    float l = length(d) / r;
    float3 sun = normalize(float3(-0.88, 0.38, -0.10));
    // The thin air at the edge: blue by day, orange where the sun sets, nothing by night.
    float rim = dot(d, sun.xy) / max(length(d), 1e-4);
    float3 beyond = lerp(float3(1.0, 0.40, 0.14), float3(0.30, 0.56, 1.0), smoothstep(-0.06, 0.22, rim)) * smoothstep(-0.16, 0.05, rim) * 0.9;
    if (l >= 1) return beyond * exp(-(l - 1) * 220);
    float3 n = float3(d / r, sqrt(1 - l * l));
    float s = sin(-time * 0.010 + 0.95), c = cos(-time * 0.010 + 0.95), px = 1 / (r * size.y), deep = max(n.z, 0.06);
    float3 m = spun(n, s, c, turn, r), sunm = spun(sun, s, c, turn, r);
    float4 g;
    float2 uv = mapped(m, spun(float3(px, 0, -n.x / deep * px), s, c, turn, r), spun(float3(0, -px, n.y / deep * px), s, c, turn, r), g);
    float3 day = dayMap.SampleGrad(round_, uv, g.xy, g.zw).rgb;
    float water = smoothstep(SEA_FROM, SEA_FULL, (day.b - max(day.r, day.g)) / max(day.b, 0.03)); // by its share: the deep sea is too dark for a difference
    day = lerp(day, float3(0.012, 0.036, 0.066), SEA_CALM * water);
    float2 drift = float2(time * 0.00003 - CLOUD_SHIFT_GLOBE, 0);
    float cloud = smoothstep(CLOUD_FROM, CLOUD_FULL, cloudMap.SampleGrad(round_, uv + drift, g.xy, g.zw).r);
    float mu = dot(n, sun);
    // The clouds throw their shadows away from the sun.
    float3 east = normalize(float3(m.z, 0, -m.x) + 1e-5), north = cross(m, east);
    float2 toSun = float2(dot(sunm, east) / max(sqrt(saturate(1 - m.y * m.y)), 0.2) / (2 * PI), -dot(sunm, north) / PI);
    float shade = smoothstep(CLOUD_FROM, CLOUD_FULL, cloudMap.SampleGrad(round_, uv + drift + toSun * min(0.0016 / max(mu, 0.08), 0.012), g.xy, g.zw).r);
    float lit = smoothstep(-0.06, 0.28, mu) * (0.5 + 0.5 * saturate(mu));
    float3 sunc = lerp(float3(1.0, 0.74, 0.56), 1, smoothstep(0.0, 0.10, mu)); // warm at the terminator: seen from space, clouds there are grey, not brick
    float3 color = lerp(ungrade(day) * (1 - 0.45 * shade * (1 - cloud)), 0.92, cloud) * sunc * lit * 1.25;
    float nh = saturate(dot(n, normalize(sun + float3(0, 0, 1))));
    color += float3(1.0, 0.93, 0.80) * (0.35 * pow(nh, 120) + 0.07 * pow(nh, 14)) * water * (1 - cloud) * lit; // the sun in the sea
    float dark = smoothstep(0.02, -0.14, mu);
    float3 lamps_ = lamplight(nightMap.SampleGrad(round_, uv, g.xy, g.zw).r, nightMap.SampleLevel(round_, uv, 3).r);
    color += (lamps_ * GLOBE_LAMPS * (1 - 0.8 * cloud) + ungrade(day) * float3(0.007, 0.010, 0.016)) * dark;
    float3 airc = lerp(float3(1.0, 0.40, 0.14), float3(0.30, 0.56, 1.0), smoothstep(-0.06, 0.22, mu)) * smoothstep(-0.16, 0.05, mu);
    float3 veil = 1 - exp(-float3(0.024, 0.045, 0.072) / max(n.z, 0.05));
    color = color * (1 - 0.6 * veil) + airc * veil * 1.1;
    return lerp(color, beyond, smoothstep(1 - 1.5 * px, 1.0, l)); // the last dot inside the edge goes over into the air outside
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
        float3 globe;
        [branch] if (held > 0 || marks[0].z < 98) globe = earth(e, 0.34, handled());
        else globe = earth(e, 0.34, 0);
        color = length(e) < 0.34 ? globe : color + globe;
        // The pane: a faint reflection of the room.
        color += float3(0.22, 0.26, 0.34) * smoothstep(0.020, 0.0, abs(r - R + 0.035 + 0.02 * sin(turn * 2))) * 0.10;
        color += float3(0.5, 0.6, 0.8) * smoothstep(0.05, 0.0, abs(d.x * 0.8 + d.y - 0.20)) * 0.018 + float3(0.5, 0.6, 0.8) * smoothstep(0.015, 0.0, abs(d.x * 0.8 + d.y - 0.28)) * 0.018;
        color *= 1 - 0.75 * smoothstep(R - 0.035, R, r);
    } else {
        // The wall of the ship, lit by the planet from the window and by two lamps in the ceiling.
        float panel = min(abs(frac(p.x * 1.9 + 0.5 - mid.x * 1.9) - 0.5) / 1.9, abs(frac(p.y * 2.3 + 0.1) - 0.5) / 2.3);
        float metal_ = 0.75 + 0.25 * noise(p * float2(7, 260)) + 0.25 * (clouds(p * 9, 4) - 0.5);
        color = float3(0.040, 0.046, 0.060) * metal_;
        color += float3(0.07, 0.13, 0.28) * exp(-(r - R) * 5.5) * metal_ * saturate(0.7 - 0.5 * d.y);
        color += hex(0xc4d4ea) * 0.30 * exp(-length((p - float2(wide * 0.12, 1.05)) * float2(0.8, 1)) * 2.7) * metal_;
        color += hex(0xc4d4ea) * 0.24 * exp(-length((p - float2(wide * 0.93, 1.10)) * float2(0.8, 1)) * 3.0) * metal_;
        color *= 0.35 + 0.65 * smoothstep(0.0012, 0.0040, panel);
        color += float3(0.03, 0.04, 0.06) * smoothstep(0.0030, 0.0, abs(panel - 0.0045)) * metal_;
        float ring_ = r - R; // a thick frame with bolts
        if (ring_ < 0.075) {
            float tube = ring_ / 0.075, bow = sin(tube * PI);
            float3 n = normalize(float3(d / r * cos(tube * PI) * -1, 0.35 + bow));
            float lit = saturate(dot(n, normalize(float3(-0.4, 0.7, 0.5))));
            color = float3(0.050, 0.054, 0.066) * (0.35 + 1.3 * lit) * (0.85 + 0.3 * noise(float2(turn * 60, ring_ * 900)));
            color += pow(lit, 22) * 0.35 + float3(0.10, 0.22, 0.50) * smoothstep(0.35, 0.0, tube) * 0.55;
            color += hex(0xb8c8e0) * saturate(n.y) * 0.20;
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
    return color + float3(0.7, 0.75, 0.85) * exp(-dot(in_, in_) * 1400) * step(0.6, hash(cell + 9)) * (0.12 + 0.12 * sin(time + cell.x));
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

/// The driver's answer to a press: the high beams flash twice, stay on for a while and are dimmed. How bright they
/// are, and how far they are tipped up towards the latest places.
float2 highBeams(float2 lamp) {
    float2 beam = float2(0, 0.03);
    [branch] if (alive > 0 && marks[0].z < 45) {
        [loop] for (int k = 15; k >= 0; k--) {
            float a = marks[k].z;
            [branch] if (a >= 7) continue;
            float twice = smoothstep(0, 0.05, a) * smoothstep(0.24, 0.16, a) + smoothstep(0.30, 0.36, a) * smoothstep(6.5, 3, a);
            beam.x = max(beam.x, twice);
            float2 to = marks[k].xy - lamp;
            beam.y = lerp(beam.y, clamp(atan2(to.y, max(to.x, 0.25)), -0.01, 0.42), smoothstep(0, 0.7, a) * smoothstep(7, 4, a));
        }
    }
    return beam;
}

float3 redwood(float2 p, float wide, bool mirror) {
    const float shore = 0.27;
    float3 color = lerp(float3(0.95, 0.075, 0.030), float3(0.10, 0.004, 0.006), smoothstep(0.0, 0.62, p.y - shore));
    float2 moon = p - float2(wide * 0.60, 0.66);
    color += float3(1.3, 0.22, 0.09) * exp(-length(moon) * 4.2) * 0.75;
    color = lerp(color, float3(1.08, 0.37, 0.21) * moonFace(moon / 0.0861, 0.0861), smoothstep(0.0872, 0.0850, length(moon)));
    // Where the high beams reach, in a cone from the car's nose that the trunks and the haze catch.
    float2 nose = float2(wide * 0.36 + 0.194, shore + 0.045), high_ = highBeams(nose);
    float shine = 0, rays = 0;
    [branch] if (high_.x > 0) {
        float2 ahead = turned(p - nose, -high_.y);
        float u = ahead.y / (0.016 + 0.20 * max(ahead.x, 0));
        shine = high_.x * step(0, ahead.x) * exp(-u * u * u * u * 1.2) * exp(-ahead.x * 0.75) * smoothstep(0, 0.04, ahead.x);
        rays = 0.45 + 1.1 * noise(float2(u * 3.3 + time * 0.2, 4)) * (0.4 + noise(float2(u * 9 - time * 0.35, 9)));
    }
    for (int l = 0; l < 5; l++) {
        float near = l / 4.0, dense = lerp(17, 5.0, near);
        float x = p.x * dense + l * 13.7 + (alive ? (pointer.x - wide / 2) * 0.05 * near * dense : 0), id = floor(x);
        float3 wood = lerp(float3(0.23, 0.034, 0.108), float3(0.009, 0.003, 0.009), pow(near, 0.65));
        float tree = 0, tint = 1, face = 0;
        for (int k = -1; k <= 1; k++) {
            float seed = hash(float2(id + k, l + 3)), lean = (hash(float2(id + k, l + 8)) - 0.5) * 0.35;
            float up = p.y - shore, at = id + k + 0.5 + 0.55 * (seed - 0.5) + lean * up * (2.1 + 1.8 * near);
            float thick = (0.036 + 0.11 * seed) * (1.25 - 0.65 * up) + 0.05 * exp(-up * 22);
            float trunk = smoothstep(0.0015 * dense, -0.0015 * dense, abs(x - at) - thick);
            if (trunk > tree) tint = 0.68 + 0.67 * frac(seed * 7.3);
            if (trunk > tree) face = (x - at) / thick; // which side of the trunk, from -1 to 1
            tree = max(tree, trunk);
            // Branches that point up and outwards.
            for (int b = 0; b < 3; b++) {
                float root = 0.19 + 0.17 * b + 0.19 * hash(float2(id + k, b + l * 7)), side = (b + (int)(seed * 9)) % 2 ? 1 : -1;
                float out_ = (x - at) * side;
                float d = abs(up - root - out_ * (0.20 + 0.72 * frac(seed * 3.1 + b * 0.61)) * (1 / dense) * 2.2 - 0.012 * noise(float2(out_ * 5, b))) * dense;
                tree = max(tree, smoothstep(0.035, 0.006, d - 0.05 * (0.64 - out_)) * step(0, out_) * smoothstep(0.72, 0.38, out_));
            }
        }
        // Needles hang in the top of the picture.
        tree = max(tree, smoothstep(0.50, 0.60, clouds(float2(x * 0.9, p.y * 7), 5) + (p.y - 0.96) * 1.1 - 0.1 * (1 - near)));
        tree = max(tree, smoothstep(0.004, -0.004, p.y - shore - 0.012 - 0.03 * near * clouds(float2(x * 2.2, l), 4)));
        // Round trunks that the light strikes on the side towards the car, with furrows in the bark.
        float3 bark = 0;
        [branch] if (shine > 0.01) bark = shine * float3(1.0, 0.56, 0.32) * (0.05 + 0.95 * near * near) * (1.5 - 1.3 * smoothstep(-1, 0.7, face)) * (0.6 + 0.8 * noise(float2(x * 26 + face * 2, p.y * 16 + id)));
        color = lerp(color, wood * tint + bark, tree);
        float fog = exp(-max(p.y - shore, 0) * lerp(6, 11, near)) * (0.55 + 0.6 * clouds(float2(p.x * 2.2 + time * 0.02 * (1 + l), p.y * 6 + l * 3), 4));
        color = lerp(color, float3(0.85, 0.085, 0.040), saturate(fog) * 0.40 * (1 - near * 0.75));
    }
    color += float3(1.30, 1.00, 0.74) * shine * rays * (0.05 + 0.20 * clouds(float2(p.x * 7 - time * 0.09, p.y * 10), 3)) + float3(2.0, 1.6, 1.3) * high_.x * exp(-length(p - nose) * 24);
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
        float ripple = noise(float2(p.x * 16 + time * 0.15, down * 153 - time * 0.7)) - 0.5;
        float wave = ripple * (0.006 + 0.15 * down);
        color = redwood(float2(p.x + wave, shore + down * 1.05 + wave * 0.6), wide, true);
        color *= (0.76 - 1.42 * down + ripple * 0.38) * float3(0.95, 0.80, 0.96);
        color += float3(0.26, 0.064, 0.10) * smoothstep(0.26, 0.50, ripple);
        // The high beams lie on the water in front of the car, broken up by the ripples.
        float2 nose = float2(wide * 0.36 + 0.194, shore);
        float high_ = highBeams(nose + float2(0, 0.045)).x, ahead = p.x - nose.x;
        [branch] if (high_ > 0 && ahead > 0) {
            float u = (down - 0.02 - 0.09 * ahead) / (0.014 + 0.11 * ahead);
            float glint = smoothstep(-0.14, 0.24, noise(float2(p.x * 26 - time * 0.3, down * 240 - time * 1.4)) - 0.5);
            color += float3(1.6, 1.05, 0.70) * high_ * exp(-u * u) * exp(-ahead * 1.5) * smoothstep(0, 0.09, ahead) * glint * 0.75;
        }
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

/// How brightly a press has set the flower at `at` burning: the light runs out from where it struck, and each goes out in its own time.
/// One made high up first has to sink down to the meadow.
float kindled(float2 at, float seed, float wide) {
    float on = 0;
    [loop] for (int k = 0; k < 8; k++) {
        float4 m = marks[k];
        if (m.z > 12) continue;
        float2 d = at - float2(m.x, min(m.y, 0.19));
        float far = length(d * float2(1, 1.9)) / (0.17 + 0.08 * seed);
        if (far >= 1) continue;
        float since_ = m.z - max(m.y - 0.36, 0) * 1.7 - far * 0.35, out_ = 3.0 + 6.0 * frac(seed * 17.3);
        on = max(on, smoothstep(0.0, 0.12, since_) * smoothstep(out_ + 0.7, out_, since_) * (1 + 0.9 * exp(-max(since_, 0) * 3)));
    }
    return on;
}

float3 dreamland(float2 p, float wide) {
    bool marked = alive > 0 && (marks[0].z < 14 || marks[16].z < 14);
    float2 moon = p - float2(wide * 0.22, 0.80);
    float3 color = lerp(float3(0.16, 0.09, 0.34), float3(0.010, 0.014, 0.065), smoothstep(0.25, 0.95, p.y));
    float band = exp(-pow((turned(p - float2(wide * 0.5, 0.75), -0.45).y) * 4.2, 2));
    color += float3(0.26, 0.15, 0.42) * band * clouds(p * 4 + 5, 5) * 0.9;
    color += (stars(p) + 0.7 * stars(p * 1.9 + 3) * (0.4 + band)) * float3(0.95, 0.9, 1.15) * smoothstep(0.22, 0.5, p.y);
    color += float3(0.55, 0.52, 0.85) * exp(-length(moon) * 9) * 0.35;
    color = lerp(color, float3(0.90, 0.88, 1.12) * moonFace(moon / 0.0463, 0.0463), smoothstep(0.0470, 0.0455, length(moon)));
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
    // Flowers, larger the nearer they are. They stand where they like, and glow.
    for (int r = 0; r < 12; r++) {
        float near = r / 11.0, line_ = lerp(-0.004, 0.29, pow(near, 1.5)), big = lerp(0.0032, 0.0200, near * near), gap = big * 2.6;
        [branch] if (p.y > 0.36) continue; // no flower reaches higher
        for (int k = 0; k < 2; k++) {
            float id = floor(p.x / gap + r * 3.7 + 0.5) - k, seed = hash(float2(id, r)), kind = hash(float2(id, r + 20));
            float cx = (id + 0.5 + 0.80 * (seed - 0.5) - r * 3.7) * gap + 0.10 * big * sin(time * 0.8 + id + r);
            float gx = 0.16 + 0.125 * exp(-pow((cx - root.x) * 1.55, 2)) + 0.012 * sin(cx * 5);
            float2 at = float2(cx, gx - line_ + big * 4.4 * (kind - 0.35)), d = (p - at) / big;
            float l = length(d * float2(1, 1.25)), turn = atan2(d.y * 1.25, d.x), leaf = 0.56 + 0.34 * abs(cos(turn * 2.5 + seed * 6));
            // Where the hand has passed they burn, and go out one at a time.
            float on = 0;
            [branch] if (marked && abs(d.x) < 7 && abs(d.y) < 7) {
                float trail = stirred.SampleLevel(smooth_, float2(at.x / wide, 1 - at.y), 0).z, enough = 0.07 + 0.55 * frac(seed * 7.7);
                on = max(smoothstep(enough - 0.03, enough + 0.03, trail), kindled(at, seed, wide));
            }
            float lit = glow_ * (0.7 + 0.5 * sin(time * 0.9 + seed * 30)) + 2.6 * on;
            float3 tint = kind < 0.14 ? hex(0xff9ad8) : lerp(hex(0x3f6cf0), hex(0x8fd4ff), seed);
            float stem = smoothstep(0.13, 0.05, abs(d.x + 0.12 * sin(d.y * 1.4 + seed * 9))) * step(d.y, 0) * step(-5, d.y);
            color = lerp(color, hex(0x0d2c4c), stem * 0.75);
            float wing = smoothstep(3.2, 0.8, abs(d.x)); // no wider than the flowers beside it are looked at
            color += tint * exp(-l * 1.5) * 0.26 * (lit - 2.6 * on * (1 - 0.6 * wing)) * (0.4 + 0.6 * near);
            color = lerp(color, tint * (0.38 + 0.50 * saturate(l) + 0.22 * lit) * (0.80 + 0.25 * cos(turn * 5 + seed * 12)), smoothstep(leaf + 0.10, leaf - 0.10, l) * step(0.16, seed));
            color += hex(0xfff2c0) * exp(-l * l * 36) * 0.75 * step(0.16, seed);
            color += on * (tint * (exp(-l * 1.7) * 0.40 * wing + exp(-l * l * 2) * 0.5) + hex(0xfff2c0) * exp(-l * l * 9) * 0.7) * (0.45 + 0.55 * near);
        }
    }
    // The trunk with its boughs, and a crown of soft lumps.
    float2 q = p - root;
    float bend = 0.030 * sin(q.y * 9) * saturate(q.y * 4), tall = 0.34;
    float trunk = abs(q.x - bend) - lerp(0.030, 0.010, saturate(q.y / tall)) - 0.05 * exp(-max(q.y + 0.02, 0) * 34);
    trunk = max(trunk, max(0.26 * abs(q.x) - 0.043 - q.y, q.y - tall));
    for (int b = 0; b < 7; b++) {
        float y = 0.13 + 0.030 * b, side = b % 2 ? 1 : -1;
        float2 a = float2(0.030 * sin(y * 9), y), e = a + float2(side * (0.23 - 0.018 * b), 0.10 + 0.022 * b);
        trunk = min(trunk, stroke(q + float2(0, 0.03 * sin(saturate(abs(q.x) / 0.2) * PI)), a, e) - 0.0065 + 0.0006 * b);
    }
    float3 bark = lerp(float3(0.035, 0.014, 0.040), float3(0.20, 0.075, 0.15), smoothstep(0.02, -0.02, q.x - bend + 0.01) * (0.5 + 0.5 * noise(float2(q.x * 170, q.y * 22))));
    color = lerp(color, bark, smoothstep(0.0015, -0.0015, trunk) * smoothstep(-0.043, -0.012, q.y));
    float wind = 0.006 * sin(time * 0.7 + p.y * 6);
    for (int c = 0; c < 26; c++) {
        float a = hash(float2(c, 1.7)), b = hash(float2(c, 4.9)), turn = c * 2.399, far = sqrt((c + 0.5) / 26.0);
        float2 at = float2(cos(turn) * far * 0.315, 0.335 + sin(turn) * far * 0.165) + float2(wind * (1 + a), 0);
        at.y -= 0.10 * at.x * at.x * 6;
        float r = 0.070 + 0.050 * b;
        float2 d = q - at;
        [branch] if (dot(d, d) > 3 * r * r) continue;
        float rough = (clouds(d * 26 + c * 5, 4) - 0.47) * 0.075;
        float l = length(d * float2(0.88, 1.15)) - r + rough;
        // The blossom of the crown answers too.
        float on = 0;
        [branch] if (marked) {
            float2 mid = root + at;
            float trail = stirred.SampleLevel(smooth_, float2(mid.x / wide, 1 - mid.y), 0).z;
            on = smoothstep(0.1, 0.4, trail);
            [loop] for (int k = 0; k < 6; k++) {
                float age = marks[k].z;
                if (age < 9) on = max(on, smoothstep(0.13 + 0.03 * b, 0.05, distance(marks[k].xy, mid)) * smoothstep(0.0, 0.1, age) * exp(-age / (1.0 + 2.0 * a)) * smoothstep(9.0, 7.0, age) * 1.6);
            }
        }
        float up = saturate(0.5 + dot(d, float2(-0.35, 0.94)) / r * 0.55 + rough * 5);
        float3 tint = lerp(float3(0.30, 0.045, 0.25), float3(1.45, 0.55, 0.95), up * up);
        tint = lerp(tint, float3(1.8, 1.05, 1.35), pow(up, 7) * 0.8);
        color = lerp(color, lerp(tint * (0.60 + 0.30 * glow_), float3(2.4, 1.5, 2.1) * (0.35 + 0.65 * up), saturate(on) * 0.55), smoothstep(0.006, -0.010, l));
        color += float3(1.0, 0.40, 0.75) * on * exp(-max(l, 0) * 45) * 0.16;
    }
    color += float3(0.75, 0.20, 0.50) * exp(-length((q - float2(0, 0.33)) * float2(0.8, 1.2)) * 5.5) * 0.30;
    // A press puffs up motes of light. Made high up, they drift down to the flowers instead.
    [branch] if (marked) {
        [loop] for (int k = 0; k < 6; k++) {
            float4 m = marks[k];
            float fall = max(m.y - 0.36, 0) * 1.7, t = m.z;
            if (t > fall + 2.5 || abs(p.x - m.x) > 0.25) continue;
            for (int i = 0; i < 9; i++) {
                float a = hash(float2(i, 31)), b = hash(float2(i, 57));
                float2 spread = float2((a - 0.5) * 0.24, (b - 0.5) * 0.07), from = m.xy + spread * 0.15;
                float2 to = float2(m.x + spread.x, min(m.y, 0.19) + spread.y);
                float s = fall > 0 ? saturate(t / (fall * (0.8 + 0.4 * b) + 0.3)) : 0;
                float2 at = lerp(from, to, s * s * (3 - 2 * s));
                if (fall <= 0) at += float2(spread.x * 0.8, 0.05 + 0.10 * b) * (1 - exp(-t * 2.2)) - float2(0, 0.012 * t * t);
                at.x += 0.022 * sin(t * (2 + 2 * a) + i) * saturate(t * 2);
                float2 d = p - at;
                float l = dot(d, d);
                if (l > 0.004) continue;
                float fade = smoothstep(fall + 2.4, fall + 1.0, t) * smoothstep(0.0, 0.05, t) * (0.7 + 0.3 * sin(t * 11 + i * 2.4));
                color += lerp(hex(0xff9ad8), hex(0x8fd4ff), a) * fade * (exp(-l * 160000) * 2.2 + exp(-sqrt(l) * 130) * 0.55);
            }
        }
    }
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
/// Where the middle line of ribbon `i` runs, `across` the slanted picture (as in `ribbons`, for places other than the pixel).
float ribbonMid(int i, float across, float seed, float moves) {
    float t = moves * (0.045 + 0.008 * i), x = across * (1.15 + 0.12 * sin(i * 1.7 + seed)) + i * 0.37 + seed * 3.1;
    return (i - 4) * 0.115 + 0.11 * sin(x * 1.4 + i * 0.8 + t * 2) + 0.05 * sin(x * 2.7 - t * 3);
}

/// The ribbons over the ground colour. `plucked` is a constant, so the picture that nobody has pressed on is worked out as it always was.
float3 ribbonStack(float3 color, float2 p, float2 c, float wide, float pull, float3 low, float3 mid_, float3 high, float seed, float moves, bool plucked) {
    for (int i = 0; i < 9; i++) {
        float t = moves * (0.045 + 0.008 * i), x = c.x * (1.15 + 0.12 * sin(i * 1.7 + seed)) + i * 0.37 + seed * 3.1;
        float mid = (i - 4) * 0.115 + 0.11 * sin(x * 1.4 + i * 0.8 + t * 2) + 0.05 * sin(x * 2.7 - t * 3);
        float turn = x * 2.1 + i * 1.05 + t * 4 + seed;
        float shift = 0, hum = 0;
        [branch] if (plucked) {
        // A press plucks the ribbons under it like strings. The shaking runs out both ways from the finger and dies.
        // (Only where ribbon `i` can be and where the shaking has come, which saves most of the work.)
        [branch] if (abs(c.y - (i - 4) * 0.115) < 0.45) [loop] for (int k = 0; k < 16 && marks[k].z < 3.5; k++) {
            float2 at = turned(marks[k].xy - float2(wide / 2, 0.5), 0.35 * sin(seed * 2.3) + 0.12);
            float age = marks[k].z, along = abs(c.x - at.x);
            [branch] if (abs(at.y - (i - 4) * 0.115) < 0.35 && along < age * 2.2 + 0.12) {
                float miss = at.y - ribbonMid(i, at.x, seed, moves);
                float strength = exp(-miss * miss / 0.016) * smoothstep(0.0, 0.05, age) * exp(-age * 0.9) * smoothstep(3.5, 2.0, age)
                    * exp(-along * 1.3) * smoothstep(0.12, -0.05, along - age * 2.2);
                shift += 0.080 * strength * cos(20 * age - along * 5);
                hum += strength;
            }
        }
        turn += shift * 3;
        mid += shift;
        }
        float half_ = 0.155 * cos(turn), face = sign(half_), slope = sin(turn);
        float off = c.y - mid - pull, d = abs(off) - abs(half_);
        color *= 1 - 0.55 * exp(-max(d, 0) * 22) * step(0, d);
        float v = off / max(abs(half_), 0.004); // -1 to 1 over the ribbon
        float light_ = 0.5 + 0.5 * slope * face * (0.75 + 0.25 * v);
        [branch] if (hum > 0) light_ += 0.40 * saturate(hum); // what shakes catches the light
        float3 tint = lerp(low, mid_, smoothstep(0.05, 0.6, light_));
        tint = lerp(tint, high, smoothstep(0.62, 1.0, light_));
        tint *= face > 0 ? 1.0 : 0.50;
        float lines = 0.5 + 0.5 * cos(v * 26 * PI);
        tint *= 0.80 + 0.28 * lines * smoothstep(0.02, 0.10, abs(half_));
        tint += high * exp(-abs(abs(v) - 0.97) * 40) * 0.45 * light_ + high * pow(saturate(light_), 18) * 0.5;
        color = lerp(color, tint, smoothstep(0.0012, -0.0012, d));
        // Too quick for the eye: its edges also show faintly where it has just been.
        [branch] if (hum > 0.001) {
            float ghost = abs(abs(off + 2 * shift) - abs(half_));
            color += high * (exp(-ghost * 300) * 0.28 + exp(-abs(d) * 200) * 0.40) * saturate(hum);
        }
    }
    return color;
}

float3 ribbons(float2 p, float wide, float3 low, float3 mid_, float3 high, float3 back, float seed, float moves) {
    float2 c = p - float2(wide / 2, 0.5);
    c = turned(c, 0.35 * sin(seed * 2.3) + 0.12);
    float3 color = back * (0.5 + 0.9 * exp(-dot(c, c) * 1.6));
    float pull = alive * 0.05 * exp(-dot(p - pointer, p - pointer) * 14);
#if SCENE == 28
    [branch] if (marks[0].z < 3.5) return ribbonStack(color, p, c, wide, pull, low, mid_, high, seed, moves, true);
#endif
    return ribbonStack(color, p, c, wide, pull, low, mid_, high, seed, moves, false);
}

// ---------- Flytande guld ----------

float2 melt(float2 p) {
    float2 q = p * 1.35 + float2(0, time * 0.010);
    float2 a = float2(clouds(q + float2(time * 0.016, 1.7), 4), clouds(q + float2(5.2, 1.3 - time * 0.013), 4)) - 0.47;
    float2 b = float2(clouds(q + 3.4 * a + float2(1.7, 9.2), 4), clouds(q + 3.4 * a + float2(8.3, 2.8 + time * 0.018), 4)) - 0.47;
    float h = clouds(q + 3.1 * b, 4);
    float2 to = p - pointer;
    h += alive * 0.05 * exp(-dot(to, to) * 40);
    return float2(h, length(b));
}

float3 gold(float2 p, float wide) {
    // Where the hand holds, gold wells up from below, and it slumps again by itself: the thin trail that
    // remembers where the button was down is its height (in z), with a little swell of its own for every press.
    float2 place = p + flow.xy, rise = 0;
    float up = 0;
    [branch] if (alive > 0 && (marks[0].z < 15 || held > 0 || freed < 15)) {
        const float r = 0.045;
        // Nothing liquid wells up round: the edge is drawn about by the currents.
        place += (float2(clouds(place * 9 + time * 0.04, 3), clouds(place * 9 + 7 - time * 0.03, 3)) - 0.44) * 0.11;
        float2 uv = float2(place.x / wide, 1 - place.y), across = float2(r / wide, 0), along = float2(0, r);
        float left = stirred.SampleLevel(smooth_, uv - across, 0).z, right = stirred.SampleLevel(smooth_, uv + across, 0).z;
        float below = stirred.SampleLevel(smooth_, uv + along, 0).z, above_ = stirred.SampleLevel(smooth_, uv - along, 0).z;
        up = max((left + right + below + above_ + 2 * flow.z) / 6 - 0.02, 0);
        rise = float2(right - left, above_ - below) / (2 * r) * step(0.005, up);
        [loop] for (int k = 0; k < 16 && marks[k].z < 8; k++) {
            float age = marks[k].z;
            float2 v = place - marks[k].xy;
            float swell = 0.95 * smoothstep(0, 0.16, age) * exp(-age / 1.7) * smoothstep(8, 5, age);
            float wide_ = 0.0028 + 0.006 * smoothstep(0, 2.5, age); // it spreads as it sinks
            float here = swell * exp(-dot(v, v) / wide_);
            up += here;
            rise += -2 * v / wide_ * here;
        }
    }
    const float e = 0.0022;
    float2 shoved = p + rise * 0.0014; // what lay there is pushed outwards
    float2 m = melt(shoved);
    float2 slope = float2(melt(shoved + float2(e, 0)).x - m.x, melt(shoved + float2(0, e)).x - m.x) / e;
    // Its edge runs out in tongues along the currents, and draws in as it sinks.
    float brim = 0;
    [branch] if (up > 0.004) brim = up * (1 + 2.6 * (clouds(shoved * 19 + m.y * 9, 4) - 0.47) + 2.4 * (m.x - 0.5));
    float welled = smoothstep(0.135, 0.175, brim);
    float3 n = normalize(float3(-slope * 0.85 * (1 - 0.4 * welled) - rise * 0.10 * saturate(up * 4), 1));
    float vein = smoothstep(0.45, 0.50, m.x) * smoothstep(0.585, 0.535, m.x), milk = smoothstep(0.585, 0.64, m.x);
    vein = max(vein, welled);
    milk *= 1 - welled;
    float3 v = reflect(float3(0, 0, -1), n);
    float lamp = smoothstep(0.16, 0.0, abs(v.y - 0.50 - 0.2 * v.x)) + 0.7 * smoothstep(0.10, 0.0, abs(v.x + 0.55 + 0.2 * v.y)) + 0.35 * smoothstep(0.2, 0.0, abs(v.x - 0.6));
    float sky = saturate(0.5 + 0.5 * v.y);
    float3 black = float3(0.0035, 0.0035, 0.0045) + 0.05 * lamp * float3(0.8, 0.85, 1.0);
    float3 metal_ = float3(0.62, 0.33, 0.075) * (0.10 + 1.05 * sky * sky) + float3(2.0, 1.35, 0.55) * lamp * 0.85;
    float3 cream = float3(0.62, 0.57, 0.50) * (0.25 + 0.95 * sky) + 0.55 * lamp;
    float3 color = lerp(black, metal_, vein);
    color = lerp(color, cream, milk);
    color *= 1 - 0.85 * exp(-pow((brim - 0.115) * 22, 2)) * saturate(up * 9); // the shadow where it breaks the surface
    color += float3(2.2, 1.5, 0.55) * exp(-pow((brim - 0.19) * 38, 2)) * saturate(0.35 - n.x * 0.9 + n.y * 1.4) * saturate(up * 6); // and the light on its lip
    color += welled * float3(0.9, 0.55, 0.16) * pow(saturate(1 - n.z), 1.5) * 0.7;
    // Fine flakes of gold where the black begins.
    float2 grid = (p + 0.02 * float2(m.y, m.x)) * 170, cell = floor(grid);
    float flake = step(0.90, hash(cell)) * max(smoothstep(0.36, 0.45, m.x), saturate(up * 6)) * (1 - vein) * (1 - milk);
    color += float3(1.7, 1.05, 0.35) * flake * smoothstep(0.42, 0.1, length(frac(grid) - 0.5)) * (0.25 + 0.75 * pow(0.5 + 0.5 * sin(time * (0.8 + hash(cell + 3)) + hash(cell + 7) * 60), 6));
    return color;
}

// ---------- Splittrad ring ----------

/// How hard the splinters at u are thrown: most where the ring was struck. a, b and c are the presses summed, as waves round the ring.
float splintered(float2 u, float a, float2 b, float2 c) {
    float near_ = 0.375 * a + 0.5 * dot(b, u) + 0.125 * dot(c, float2(u.x * u.x - u.y * u.y, 2 * u.x * u.y));
    return min(near_ * near_ / max(a, 1e-4), 1.3);
}

float3 shattered(float2 p, float wide) {
    float2 d = p - float2(wide / 2, 0.5) - 0.012 * float2(sin(time * 0.31), cos(time * 0.23)), centre = p - d;
    d = turned(d, 0.22);
    d.y *= 1.06;
    float r = length(d), turn = atan2(d.y, d.x) + time * 0.018;
    // A press throws the splinters out on its side, and leaves the ring swinging from round to oval.
    float a_ = 0;
    float2 b_ = 0, c_ = 0, swing = 0;
    [branch] if (marks[0].z < 10) {
        [loop] for (int m = 0; m < 16; m++) {
            float age = marks[m].z;
            [branch] if (age < 10) {
                float2 way = turned(marks[m].xy - centre, 0.22) * float2(1, 1.06);
                float2 v = turned(way / max(length(way), 1e-4), time * 0.018) * smoothstep(0.0, 0.14, length(way));
                float2 twice = float2(v.x * v.x - v.y * v.y, 2 * v.x * v.y);
                float push = 1.3 * (1 - exp(-age * 11)) * exp(-age * 0.8);
                a_ += push;
                b_ += push * v;
                c_ += push * twice;
                swing += exp(-age * 1.8) * sin(age * 17) * twice;
            }
        }
    }
    float2 here; // the way to this dot, round the ring
    sincos(turn, here.y, here.x);
    float struck = splintered(here, a_, b_, c_);
    float oval_ = 0.017 * dot(swing, float2(here.x * here.x - here.y * here.y, 2 * here.x * here.y));
    float3 cold = float3(0.55, 0.78, 1.35), color = float3(0.0015, 0.002, 0.005);
    color += stars(p * 0.9) * 0.35 + float3(0.020, 0.030, 0.065) * clouds(p * 2.4 + time * 0.01, 5) * smoothstep(0.9, 0.2, r);
    float beat = 0.85 + 0.15 * sin(time * 0.9);
    // The pieces lie in rings of their own, and those that came loose have drifted away.
    for (int l = 0; l < 4; l++) {
        float many = 46 - 7 * l, a = turn / (2 * PI) * many + l * 3.3 + 0.25 * sin(r * 40 + l), id = floor(a);
        for (int k = -1; k <= 1; k++) {
            float n = id + k - many * floor((id + k) / many);
            float seed = hash(float2(n, l + 2)), other = hash(float2(n, l + 31));
            float still = pow(seed, 4) * (l + 1) * 0.10, kick = 0;
            [branch] if (a_ > 0) {
                float2 u;
                sincos((id + k + 0.5 - l * 3.3) / many * 2 * PI, u.y, u.x);
                kick = splintered(u, a_, b_, c_);
            }
            float loose = still + kick * (0.025 + 0.17 * other * other);
            float at = 0.285 + (l - 1.2) * 0.013 + loose + 0.004 * sin(time * 0.6 + seed * 40);
            float2 q = float2((a - (id + k + 0.5)) / many * 2 * PI * at, r - at);
            q = turned(q, (seed - 0.5) * (2.0 + 22 * loose) + time * 0.10 * (other - 0.5) * min((kick > 0 ? still : loose) * 60, 1));
            // A splinter with four uneven sides.
            float2 s = float2(0.010 + 0.014 * other, 0.004 + 0.008 * hash(float2(n, l + 77)));
            float shape = max(abs(q.x + q.y * (other - 0.5) * 1.6) - s.x, abs(q.y - q.x * (seed - 0.5) * 0.9) - s.y);
            float lit = (0.35 + 0.9 * other) * beat * (1 + kick * 0.7);
            float inside = smoothstep(0.0011, -0.0007, shape);
            color = lerp(color, cold * (0.10 + 0.22 * lit * saturate(0.5 + q.y / s.y * 0.5)), inside * 0.93);
            color += (cold + 0.5) * smoothstep(0.0017, 0.0, abs(shape)) * lit * 1.15;
        }
    }
    float ring_ = abs(r - 0.283 - oval_);
    float3 before_ = color;
    color += cold * (exp(-ring_ * 26) * 0.34 + exp(-ring_ * 7.5) * 0.11) * beat * (0.7 + 0.6 * noise(float2(turn * 3, time * 0.3)));
    color += float3(1.3, 1.4, 1.7) * exp(-ring_ * ring_ * 90000) * (0.35 + 0.65 * noise(float2(turn * 9, time * 0.2))) * beat;
    [branch] if (struck > 0) color += (color - before_) * struck * 1.5; // the struck side flares
    // Splinters as fine as dust, thrown outwards.
    for (int g = 0; g < 3; g++) {
        float2 polar_ = float2(turn / (2 * PI) * (60 + 40 * g), log(max(r, 0.02)) * (11 + 6 * g) - time * (0.05 + 0.02 * g) - struck * 1.2), cell = floor(polar_);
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
    float3 fire = lerp(hex(0x8c0614), hex(0xff5a34), smoothstep(-0.30, 0.28, sun.y + 0.10 * sun.x)) * (0.62 + 0.85 * smoke); // lighter at its top
    fire = lerp(fire, fire * 0.45, smoothstep(0.46, 0.66, clouds(float2(p.x * 2.2 - time * 0.01, p.y * 15), 5)) * smoothstep(0.10, -0.22, sun.y));
    color = lerp(color, fire, smoothstep(0.2712, 0.2695, disc));
    color += float3(0.55, 0.018, 0.012) * (exp(-max(disc - 0.27, 0) * 4.5) * 0.46 + exp(-max(disc - 0.27, 0) * 30) * 0.40) * step(0.27, disc);
    color = lerp(color, 0.05 * smoke, smoothstep(0.46, 0.72, clouds(p * float2(2.2, 6) + float2(time * 0.03, 4), 5)) * smoothstep(0.60, 0.25, p.y) * 0.85);
    // Along the sword: x from the end of the handle to the point.
    float2 q = turned(p - float2(wide * 0.5, 0.5), -0.50 + 0.006 * sin(time * 0.4));
    q.x += 0.02;
    q.y -= 0.085 * q.x * q.x - 0.02; // the bend
    const float guard_ = -0.40, tip = 0.82;
    float u = (q.x - guard_) / (tip - guard_), high = 0.0240 - 0.0050 * u;
    // A press strikes the blade: it rings from the guard out to the point, and a glint runs from the blow to the point.
    float swing = 0, reach = 0, glint = 0, arrive = 0;
    [branch] if (marks[0].z < 5) {
        float bend = saturate(u) * saturate(u) * (1.5 - 0.5 * saturate(u)); // stiff at the guard, loose at the point
        [loop] for (int m = 0; m < 16; m++) {
            float age = marks[m].z;
            [branch] if (age < 5) {
                float2 at = turned(marks[m].xy - float2(wide * 0.5, 0.5), -0.50);
                at.x += 0.02;
                at.y -= 0.085 * at.x * at.x - 0.02;
                float struck = saturate((at.x - guard_) / (tip - guard_));
                float force = 0.050 * (0.65 + 0.35 * struck) * exp(-age * 1.7) * (at.y > 0 ? -1 : 1);
                swing += force * (sin(age * 47) + 0.16 * sin(age * 119) * sin(u * 9) * exp(-age * 3));
                reach += abs(force);
                glint += 1.1 * exp(-age * 1.1) * exp(-pow((u - struck - age * 1.3) * 18, 2)) * smoothstep(0.0, 0.05, age);
                arrive += bump(age - (1 - struck) / 1.3, 0.06, 0.22);
            }
        }
        reach *= bend;
        swing *= bend;
        glint = min(glint, 1.0);
    }
    float still = q.y; // where the blade lies when it is quiet
    q.y -= swing;
    float top = high, low = -high;
    float point_ = saturate((q.x - tip + 0.065) / 0.065);
    low = lerp(low, high, point_ * point_);
    float d = max(max(q.y - top, low - q.y), max(guard_ - q.x, q.x - tip));
    color *= 1 - 0.5 * exp(-max(d, 0) * 30);
    // Too quick to follow: the steel it sweeps through shows faintly.
    float swept = max(max(still - top - reach, low - reach - still), max(guard_ - q.x, q.x - tip));
    color = lerp(color, float3(0.50, 0.36, 0.40), smoothstep(0.003, -0.003, swept) * saturate(reach * 45) * 0.34);
    if (d < 0.002) {
        float v = saturate((q.y - low) / max(top - low, 0.001)); // 0 at the edge, 1 at the back
        float wave = 0.30 + 0.055 * sin(q.x * 62) + 0.030 * sin(q.x * 151 + 1) + 0.03 * noise(float2(q.x * 80, 3));
        float3 steel = lerp(float3(0.60, 0.63, 0.68), float3(0.085, 0.090, 0.105), smoothstep(wave - 0.05, wave + 0.06, v));
        steel = lerp(steel, float3(0.40, 0.42, 0.47), smoothstep(0.66, 0.69, v)); // the ridge
        steel = lerp(steel, 0.030, smoothstep(0.75, 0.79, v) * smoothstep(0.93, 0.89, v) * step(u, 0.80));
        steel *= 0.75 + 0.45 * noise(float2(q.x * 3.5 + 1, 2)) + 0.05 * noise(q * float2(900, 40));
        steel += float3(0.45, 0.010, 0.008) * smoothstep(0.30, 0.10, abs(length(sun) - 0.10)) * 0.30;
        // The glint runs to the point.
        float run = frac(time * 0.10) * 1.9 - 0.2;
        glint += exp(-pow((u - run - 0.03 * (v - 0.5)) * 26, 2));
        steel += glint * (1.2 + 1.2 * (1 - v));
        color = lerp(color, steel, smoothstep(0.0012, -0.0008, d));
    }
    float end = exp(-pow((frac(time * 0.10) * 1.9 - 1.22) * 9, 2)) + min(arrive, 1.6) * 1.3; // and shines there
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
    float above = max(q.y - 0.12, 0);
    float2 a = float2((q.x - 0.9 * above * above) * (1 + 3.6 * above), q.y); // it narrows to a soft peak, which leans a little
    float outer = oval(a - float2(0.005 * sin(q.y * 17), 0.105), float2(0.166, 0.235));
    float drape = oval(q - float2(0, -0.125), float2(0.215 + 0.010 * sin(q.y * 23), 0.130)); // cloth in heaps around the neck
    float arms = oval(q - float2(0, -0.52), float2(0.520, 0.390));
    float body = blend(blend(outer, drape, 0.09), arms, 0.13);
    float within = max(q.y - 0.09, 0);
    float face = oval(float2((q.x - 0.6 * within * within) * (1 + 3.0 * within), q.y) - float2(0, 0.062), float2(0.100, 0.172));
    return float2(body, face);
}

float3 shadow_(float2 p, float wide) {
    float2 q = p - float2(wide * 0.5, 0.50 + 0.004 * sin(time * 0.8));
    float breath = 1 + 0.006 * sin(time * 0.8);
    q /= 1.12 * breath;
    // A press: its eyes go out, it draws back and smoke wells up over it. Then it comes out again, the eyes last.
    float back = 0, shut = 0, veil = 0, away = 0;
    [branch] if (marks[0].z < 4) {
        [loop] for (int m = 0; m < 16; m++) {
            float age = marks[m].z;
            [branch] if (age < 4) {
                float far = (1 - (1 + 7 * age) * exp(-7 * age)) * (1 - smoothstep(1.2, 3.1, age));
                back = max(back, far);
                away += far * clamp((wide * 0.5 - marks[m].x) * 2, -1, 1);
                shut = max(shut, smoothstep(0.0, 0.12, age) * (1 - smoothstep(2.3, 3.0, age)));
                // A billow from below the press, which rolls in over the figure.
                float2 at = float2(lerp(marks[m].x, wide * 0.5, 0.75 * smoothstep(0.0, 1.2, age)), -0.12 + 0.72 * (1 - exp(-age * 2.0)) + 0.07 * age);
                float2 off = (p - at) / ((0.20 + 0.16 * age) * float2(1.25, 1));
                veil += exp(-dot(off, off) * 1.4) * smoothstep(0.0, 0.18, age) * (1 - smoothstep(1.3, 3.4, age)) * 1.5;
            }
        }
        q = q * (1 + 0.30 * back) + float2(-0.05 * clamp(away, -1, 1) * saturate(q.y + 0.4), 0.13 * back);
    }
    float drift = clouds(p * 1.7 + float2(time * 0.018, -time * 0.028), 4);
    float smoke = clouds(p * float2(2.1, 1.6) + 1.9 * drift + float2(0, -time * 0.045), 6);
    float glow_ = 0.85 + 0.15 * sin(time * 0.5);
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
    cloth += float3(1.5, 0.085, 0.06) * exp(-abs(h.y) * 210) * saturate(0.45 - q.x * 5) * smoothstep(-0.10, -0.025, q.y) * 0.65 * glow_;
    // Two lights that follow the pointer, and go out for a moment now and then.
    float2 gaze = alive > 0 ? clamp((pointer - float2(wide * 0.5, 0.6)) * 0.035, -0.014, 0.014) : 0;
    float blink = smoothstep(0.0, 0.015, abs(frac(time * 0.13) - 0.5)) * (1 - shut);
    float2 a = q - float2(0, 0.105) - gaze;
    a.x = abs(a.x) - 0.036;
    a = turned(a, 0.22);
    float lamp = length(a * float2(1, 3.2 / max(blink, 0.08))) + 0.02 * shut;
    cloth += (float3(3.2, 0.45, 0.28) * smoothstep(0.0125, 0.0070, lamp) + float3(1.5, 0.06, 0.04) * exp(-length(a) * 62) * blink * 0.75) * glow_;
    color = lerp(color, cloth, inside);
    [branch] if (veil > 0.003) {
        float roll = clouds(p * 5 + drift * 3.5 + float2(0, -time * 0.22), 5), thick = saturate(min(veil, 1.25) * (2.6 * roll - 0.35));
        float3 murk = float3(0.012, 0.001, 0.002) + float3(0.55, 0.020, 0.018) * pow(saturate(roll * 1.7 - 0.45), 2);
        murk += float3(0.75, 0.055, 0.03) * thick * (1 - thick) * 1.3; // lit where it is thin
        color = lerp(color, murk, thick * 0.96);
    }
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
/// Where the edges of the four sheets are at the height `height`.
float4 foldEdges(float height, float wide) {
    float4 i = float4(0, 1, 2, 3), seed = float4(hash(float2(0, 3)), hash(float2(1, 3)), hash(float2(2, 3)), hash(float2(3, 3)));
    float4 slow = time * 0.035 + i * 1.3, y = height + 0.04 * sin(slow);
    return wide * (0.05 + 0.30 * i) - 0.75 + (0.9 + 0.5 * seed) * y + (0.20 + 0.18 * seed) * sin(y * (2.2 + 1.6 * seed) + i * 1.9 + 0.25 * sin(slow * 0.7));
}

float3 folds(float2 p, float wide) {
    float3 color = float3(0.016, 0.015, 0.034);
    // A press takes hold of the nearest edge and lifts it, and it falls back. Held, it stays up and follows the hand.
    float4 lifts = 0;
    [branch] if (marks[0].z < 6) [loop] for (int k = 0; k < 16 && marks[k].z < 6; k++) {
        float4 m = marks[k];
        float2 at = m.xy;
        float falling = max(m.z - 0.35, 0);
        if (k == 0 && held > 0.5) { at = pointer; falling = 0; }
        else if (k == 0 && freed <= m.z) { at = freed_at; falling = min(freed, falling + 0.35 * step(m.w, 1.5)); }
        float up = smoothstep(0.0, 0.16, m.z) * exp(-falling * 1.3) * smoothstep(6.0, 4.0, m.z) * (1 + 0.16 * sin(falling * 11) * exp(-falling * 2));
        float4 away = abs(m.x - foldEdges(m.y, wide));
        float dy = p.y - at.y;
        lifts += step(away, min(min(away.x, away.y), min(away.z, away.w))) * up * exp(-dy * dy * 24);
    }
    lifts = min(lifts, 1.25);
    for (int i = 0; i < 4; i++) {
        float k = i / 3.0, slow = time * 0.035 + i * 1.3, seed = hash(float2(i, 3));
        // The edge goes from the top to the bottom in a long S, each its own, and breathes slowly.
        float y = p.y + 0.04 * sin(slow);
        float edge = wide * (0.05 + 0.30 * i) - 0.75 + (0.9 + 0.5 * seed) * y + (0.20 + 0.18 * seed) * sin(y * (2.2 + 1.6 * seed) + i * 1.9 + 0.25 * sin(slow * 0.7));
        float lift = dot(lifts, float4(i == 0, i == 1, i == 2, i == 3));
        float d = p.x - edge - 0.11 * lift;
        color *= 1 - 0.55 * exp(min(d, 0) * 9) * step(d, 0); // the sheet casts a shadow on the one under it
        float3 tint = lerp(float3(0.075, 0.066, 0.16), float3(0.17, 0.15, 0.36), k);
        float light = smoothstep(-0.3, 1.3, y * 0.7 + p.x / wide * 0.6); // from the upper right
        float3 sheet = tint * (0.18 + 0.82 * exp(-d * 3.2)) * (0.35 + 0.85 * light) + float3(0.10, 0.10, 0.22) * exp(-d * 18) * 0.5;
        // Light from under the lifted edge, on the sheet below and along the curl of this one.
        float under = min(d, 0), over = max(d, 0);
        color += lift * step(d, 0) * (float3(1.35, 0.75, 1.15) * exp(under * 38) + float3(0.30, 0.20, 0.80) * exp(under * 9));
        sheet += lift * float3(0.30, 0.24, 0.62) * exp(-over * 13);
        color = lerp(color, sheet, smoothstep(-0.0012, 0.0012, d));
        color += float3(0.40, 0.40, 0.95) * (exp(-abs(d) * 1100) * 0.75 + exp(-abs(d) * 160) * 0.06) * (0.55 + 0.45 * y) * (1 + 2.2 * lift);
    }
    return color;
}

// ---------- Dalen ----------

// ---------- still pictures: `time` says which one of the family ----------

float3 stillRibbons(float2 p, float wide, int n) {
    const uint c[24] = {
        0x050506, 0x8a8a90, 0xffffff, 0x0c0c0e,  0x2a0208, 0xc01828, 0xff9a8a, 0x120206,  0x2c1502, 0xc07a18, 0xffe6a8, 0x0c0804,
        0x04142c, 0x1a6ad0, 0xb8ecff, 0x030812,  0x1c0834, 0x8a3cd8, 0xffc0f0, 0x0c0418,  0x02201c, 0x12a088, 0xd0ffe4, 0x02100e };
    return ribbons(p, wide, hex(c[n * 4]), hex(c[n * 4 + 1]), hex(c[n * 4 + 2]), hex(c[n * 4 + 3]), n * 1.37 + 0.6, n * 31.0);
}

// ---------- Planetens kant ----------

/// A place of the unit ball from degrees: north up along y, Greenwich towards z.
float3 geo(float lon, float lat) {
    lon = radians(lon);
    lat = radians(lat);
    return float3(cos(lat) * sin(lon), sin(lat), cos(lat) * cos(lon));
}

/// A camera `h` radii above a place, looking `az` degrees from north and `pitch` degrees down.
void lens(float lon, float lat, float h, float az, float pitch, float roll, float f, float2 xy, out float3 ro, out float3 rd, out float3 east, out float3 north, out float3 up) {
    up = geo(lon, lat);
    east = float3(cos(radians(lon)), 0, -sin(radians(lon)));
    north = cross(up, east);
    float3 head = north * cos(radians(az)) + east * sin(radians(az));
    float3 fwd = head * cos(radians(pitch)) - up * sin(radians(pitch));
    float3 right = normalize(cross(fwd, up)), top = cross(right, fwd);
    xy = turned(xy, radians(roll));
    ro = up * (1 + h);
    rd = normalize(fwd * f + right * xy.x + top * xy.y);
}

/// Where a ray meets a ball of radius r around the origin: the near and the far place, x > y when it misses.
float2 ball(float3 ro, float3 rd, float r) {
    float b = dot(ro, rd), d = b * b - (dot(ro, ro) - r * r);
    if (d < 0) return float2(1, -1);
    d = sqrt(d);
    return float2(-b - d, -b + d);
}

struct Air {
    float3 s0, x0; float h0;     // a gas that thins out with height: scattering and extinction at the ground per radius, and its scale height
    float3 s1, x1; float h1, g1; // dust or haze
    float3 x2; float at2, wide2; // a layer that only absorbs (ozone)
    float top;
};

float3 thick(Air a, float r) {
    float h = max(r - 1, 0);
    return float3(exp(-h / a.h0), exp(-h / a.h1), saturate(1 - abs(h - a.at2) / a.wide2));
}

/// The light the air sends along a ray from t0 to t1, and what is left of the light from behind it.
float3 air(Air a, float3 ro, float3 rd, float t0, float t1, float3 sun, out float3 through) {
    const int N = 32, M = 10;
    float dt = (t1 - t0) / N;
    float3 seen = 0, sum0 = 0, sum1 = 0;
    [loop] for (int i = 0; i < N; i++) {
        float3 q = ro + rd * (t0 + (i + 0.5) * dt);
        float r = length(q);
        float3 d = thick(a, r) * dt;
        seen += d * 0.5;
        float b = dot(q, sun), under = b * b - (r * r - 1);
        float far = -b + sqrt(max(b * b - (r * r - a.top * a.top), 0)), ds = far / M;
        float3 col = 0;
        [loop] for (int j = 0; j < M; j++) col += thick(a, length(q + sun * ((j + 0.5) * ds)));
        col *= ds;
        float open = (b < 0 && under > 0) ? 0 : 1; // the ball stands between this place and the sun
        float3 t = exp(-(a.x0 * (seen.x + col.x) + a.x1 * (seen.y + col.y) + a.x2 * (seen.z + col.z))) * open;
        sum0 += t * d.x;
        sum1 += t * d.y;
        seen += d * 0.5;
    }
    float mu = dot(rd, sun), g = a.g1;
    float p0 = 0.0597 * (1 + mu * mu), p1 = 0.0796 * (1 - g * g) / pow(max(1 + g * g - 2 * g * mu, 1e-4), 1.5);
    through = exp(-(a.x0 * seen.x + a.x1 * seen.y + a.x2 * seen.z));
    return sum0 * a.s0 * p0 + sum1 * a.s1 * p1;
}

/// A map read where it is larger than the screen: a cubic curve through it, from four reads, so that a town is a round soft dot and not a diamond.
float soft(Texture2D<float4> map, float2 uv, float2 texels) {
    float2 t = uv * texels - 0.5, i = floor(t), f = t - i;
    float2 w0 = (1 - f) * (1 - f) * (1 - f) / 6, w1 = (4 - 6 * f * f + 3 * f * f * f) / 6, w3 = f * f * f / 6;
    float2 g0 = w0 + w1, g1 = 1 - g0;
    float2 a = (i - 0.5 + w1 / g0) / texels, b = (i + 1.5 + w3 / g1) / texels;
    return g0.y * (g0.x * map.SampleLevel(round_, a, 0).r + g1.x * map.SampleLevel(round_, float2(b.x, a.y), 0).r)
         + g1.y * (g0.x * map.SampleLevel(round_, float2(a.x, b.y), 0).r + g1.x * map.SampleLevel(round_, b, 0).r);
}

/// The ground seen from low orbit: moonlit, blue under the edge where the sun is coming, and the lights of the night.
/// The near map of the lights covers 12 W to 58 E and 14 N to 72 N.
float3 orbitGround(float3 q, float3 qx, float3 qy, float3 sun, float shift, float gain) {
    float4 g;
    float2 uv = mapped(q, qx - q, qy - q, g);
    float l = nightMap.SampleGrad(round_, uv, g.xy, g.zw).r;
    float2 at = float2((uv.x * 360 - 180 + 12) / 70, (uv.y * 180 - 90 + 72) / 58);
    float2 edge = smoothstep(0.0, 0.03, at) * smoothstep(1.0, 0.97, at);
    [branch] if (edge.x * edge.y > 0) {
        float2 texels;
        nearMap.GetDimensions(texels.x, texels.y);
        float4 gn = g * float4(360.0 / 70, 180.0 / 58, 360.0 / 70, 180.0 / 58);
        float per = min(length(gn.xy * texels), length(gn.zw * texels)); // texels to a dot, across the view
        float near_ = nearMap.SampleGrad(round_, at, gn.xy, gn.zw).r;
        [branch] if (per < 1) near_ = lerp(soft(nearMap, at, texels), near_, smoothstep(0.7, 1.0, per));
        l = lerp(l, near_, edge.x * edge.y);
    }
    float3 day = dayMap.SampleGrad(round_, uv, g.xy, g.zw).rgb;
    float water = smoothstep(SEA_FROM, SEA_FULL, (day.b - max(day.r, day.g)) / max(day.b, 0.03)); // by its share: the deep sea is too dark for a difference
    float cover = cloudMap.SampleGrad(round_, uv - float2(shift, 0), g.xy, g.zw).r;
    float2 fine = normalize(q).xz * 150; // from the ball: noise laid on the map is drawn out east and west up north
    cover += ((clouds(fine, 4) - 0.47) * 4 + (clouds(fine * 9 + 3, 4) - 0.47) * 1.6 * saturate(size.y / 700)) * cover * (1 - cover); // the map is much enlarged: noise breaks up its edges
    float cloud = smoothstep(CLOUD_FROM, CLOUD_FULL, cover);
    float mu = dot(q, sun), under = max(-degrees(asin(clamp(mu, -1, 1))), 0); // how far the sun is below the horizon there
    float albedo = lerp(lerp(0.5 * dot(day, float3(0.3, 0.59, 0.11)), 0.07, water), 0.62, cloud);
    float3 color = albedo * (float3(0.038, 0.070, 0.166) + float3(0.48, 1.02, 2.55) * exp(-under / 3.0));
    color += lerp(ungrade(day), 0.9, cloud) * saturate(mu) * 1.2;
    float3 lamps_ = lamplight(l, nightMap.SampleLevel(round_, uv, 3).r);
    return color + lamps_ * gain * smoothstep(0.02, -0.14, mu) * (1 - 0.8 * cloud);
}

/// Northern lights over Scandinavia, from 1,000 km up.
float3 northern(float2 p, float wide) {
    const float h = 0.157, f = 0.93, W = 0.08; // W: how thick a curtain is, in degrees
    float2 xy = p - float2(wide / 2, 0.5), px = float2(1 / size.y, 0);
    float roll = 5 + clamp((wide - 1.78) * 10, 0, 6); // on a wide screen the band still leaves at the side, above the dock
    float3 ro, rd, rdx, rdy, E, N, U;
    lens(0, 53, h, 42, 37.5, roll, f, xy, ro, rd, E, N, U);
    lens(0, 53, h, 42, 37.5, roll, f, xy + px, ro, rdx, E, N, U);
    lens(0, 53, h, 42, 37.5, roll, f, xy + px.yx, ro, rdy, E, N, U);
    float2 ground = ball(ro, rd, 1), shell = ball(ro, rd, 1.0628);
    bool hit = ground.x < ground.y && ground.x > 0;
    float3 color = float3(0.0010, 0.0013, 0.0026);
    if (hit) {
        float2 hx = ball(ro, rdx, 1), hy = ball(ro, rdy, 1);
        color = orbitGround(ro + rd * ground.x, ro + rdx * (hx.x > hx.y ? ground.x : hx.x), ro + rdy * (hy.x > hy.y ? ground.x : hy.x), -geo(10, 47), CLOUD_SHIFT_AURORA, AURORA_LAMPS);
    } else color += stars(p * 1.1 + 3) * 0.8 + stars(p * 2.3 + 3) * 0.35;
    if (shell.x < shell.y) {
        // the thin line of the glowing air at 95 km
        float b2 = dot(ro, ro) - dot(ro, rd) * dot(ro, rd);
        float way = sqrt(max(1.0160 * 1.0160 - b2, 0)) - sqrt(max(1.0146 * 1.0146 - b2, 0));
        color += float3(0.30, 0.85, 0.40) * way * (hit ? 1 : 2) * 1.6;
        // The curtains, on a ring around the magnetic pole. The steps are long far from a curtain and short in it, so that a thin one is never missed
        // and needs no random places. The angle round the pole has its seam on the far side.
        float3 pole = geo(-72.7, 80.7), towards = geo(15, 65), a2 = normalize(towards - pole * dot(towards, pole)), a1 = cross(a2, pole);
        float t = max(shell.x, 0), end_ = hit ? ground.x : shell.y;
        float3 glow = 0;
        [loop] for (int i = 0; i < 400 && t < end_; i++) {
            float3 q = ro + rd * t;
            float r = length(q), km = (r - 1) * 6371;
            q /= r;
            float from = degrees(acos(clamp(dot(q, pole), -1, 1))), round_ = atan2(dot(q, a1), dot(q, a2));
            float fold = noise(float2(round_ * 60, 5)) - 0.5;
            float ring = 23.0 + 1.8 * sin(2 * round_ + 2.6) + 1.6 * (noise(float2(round_ * 9, 2)) - 0.5) + 0.5 * fold;
            float d1 = from - ring, d2 = d1 - 2.6 - 0.3 * fold;
            float step_ = max((min(abs(d1), abs(d2)) - 2.5 * W) / 160, 0.0007);
            if (km > 88 && km < 420) {
                float curtain = exp(-d1 * d1 / (W * W)) + 0.45 * exp(-d2 * d2 / (W * W * 2));
                float rays_ = 0.35 + 1.3 * pow(noise(float2(round_ * 420, from * 0.7)), 2);
                rays_ = lerp(0.75, rays_, saturate(size.y / 700)); // too fine for a thumbnail
                float green = km < 108 ? exp(-pow((km - 108) / 9, 2)) : exp(-(km - 108) / 40), red = exp(-pow((km - 250) / 75, 2));
                glow += (float3(0.22, 1.0, 0.42) * green + float3(1.0, 0.10, 0.16) * red * 0.16) * curtain * rays_ * smoothstep(-0.56, -0.16, round_) * min(step_, end_ - t); // it thins out before the ring turns away
            }
            t += step_;
        }
        color += glow * 300;
    }
    return color;
}

/// The earth before the sun, seen from the moon.
float3 eclipse(float2 p, float wide) {
    float big = min(0.27, 0.34 * wide);
    float2 mid = float2(wide * 0.60, 0.60), e = (p - mid) / big, s = float2(-0.26, 0.17);
    float r = length(e);
    float2 u = e / max(r, 1e-4);
    float3 color = float3(0.0010, 0.0012, 0.0022) + (stars(p * 1.1 + 5) * 0.8 + stars(p * 2.3 + 5) * 0.35) * step(1, r);
    float px = 1 / (size.y * big);
    // The lights of the night side, which is turned to us: 105 E 15 N in the middle.
    [branch] if (r < 1) {
        float deep = sqrt(max(1 - r * r, 0.004));
        float3 out_ = geo(105, 15), east = float3(cos(radians(105)), 0, -sin(radians(105))), north = cross(out_, east);
        float3 q = east * e.x + north * e.y + out_ * deep;
        float3 qx = (east - out_ * e.x / deep) * px, qy = (out_ * e.y / deep - north) * px;
        float4 g;
        float2 uv = mapped(q, qx, qy, g);
        color += lamplight(nightMap.SampleGrad(round_, uv, g.xy, g.zw).r, nightMap.SampleLevel(round_, uv, 3).r) * DISC_LAMPS;
    }
    // Every part of the edge shows the sun, bent round by the air: the deeper the sun lies behind it, the lower the ray had to go.
    float sep = max(length(u - s) - 0.281, 0.02), bend = 0.95 * sep;
    float km = max(-7.5 * log(bend / 1.17), 0);
    float3 tau = float3(3.3, 7.6, 18.7) * exp(-km / 8) + 2.2 * exp(-km / 1.6);
    float weather = lerp(1, 0.25 + 1.5 * noise(u * 6), max(exp(-km / 5), 0.45));
    float3 ringc = float3(1.0, 0.92, 0.82) * exp(-tau) * weather * 8;
    float off = r - 1 - km / 6371;
    color += ringc * (exp(-pow(off / (1.3 * px), 2)) + 0.05 * exp(-abs(off) * 55) + 0.012 * exp(-abs(off) * 9));
    color += float3(0.25, 0.55, 0.75) * 0.5 * exp(-pow((r - 1.0060) / (1.5 * px), 2)) * exp(-sep * 3); // the ozone's blue seam
    // The moon under it, in the red light. Its field is only a few degrees high, so the horizon is nearly straight.
    float hill = p.y - 0.14 - (p.x - wide / 2) * 0.035 - 0.012 * (clouds(float2(p.x * 3, 1), 3) - 0.45) - 0.004 * (clouds(float2(p.x * 17, 4), 3) - 0.45);
    // The ground as it lies: a place on it from how far below the horizon it is seen, with craters that the low view flattens.
    float down = max(-hill, 0.0004), far_ = 0.02 / down;
    float2 lies = float2((p.x - wide / 2) * far_ * 4, far_);
    float pits = 0;
    for (int k = 0; k < 3; k++) {
        float2 q = lies * (1.5 + 2.2 * k) + k * 7.3, cell = floor(q), in_ = frac(q) - 0.5 - 0.3 * (float2(hash(cell + 2.1), hash(cell + 5.7)) - 0.5);
        float rr = length(in_) / (0.10 + 0.22 * hash(cell + 9.3));
        pits += step(0.45, hash(cell)) * (smoothstep(1.25, 0.95, rr) * smoothstep(0.55, 0.95, rr) * 0.5 - smoothstep(0.9, 0.3, rr) * 0.35) / (1 + k);
    }
    pits *= smoothstep(0.0, 0.012, down) * smoothstep(0.075, 0.035, down); // too fine at the horizon, and near by they look like ripples in mud
    float3 dustc = float3(0.085, 0.024, 0.015) * (0.75 + 0.25 * clouds(lies * 3, 4) + 0.6 * pits + 0.06 * (hash(p * size.y) - 0.5)) * smoothstep(-0.45, 0.0, hill);
    return lerp(color, dustc, smoothstep(0.0015, -0.0015, hill));
}

/// The edge of another world, or of ours, with the sun behind or beside it.
float3 limb(float2 p, float wide, int n) {
    [branch] if (n == 3) return northern(p, wide);
    [branch] if (n == 5) return eclipse(p, wide);
    float3 ro = float3(0, 0, -3), rd, rdx = 0, rdy = 0, sun, flare = 0;
    float2 c = 0;
    float exposure = 22;
    Air a;
    a.x2 = 0; a.at2 = 1; a.wide2 = 1;
    if (n == 0) { // the earth: the sun rises beside the eastern Mediterranean
        const float f = 0.93;
        float2 xy = p - float2(wide / 2, 0.5), px = float2(1 / size.y, 0);
        float3 E, N, U;
        lens(22, 36, 0.157, 118, 37.5, 4, f, xy, ro, rd, E, N, U);
        lens(22, 36, 0.157, 118, 37.5, 4, f, xy + px, ro, rdx, E, N, U);
        lens(22, 36, 0.157, 118, 37.5, 4, f, xy + px.yx, ro, rdy, E, N, U);
        sun = (N * cos(radians(78)) + E * sin(radians(78))) * cos(radians(-12)) + U * sin(radians(-12));
        a.s0 = float3(36.95, 86.0, 210.9); a.x0 = a.s0; a.h0 = 0.001256;
        a.s1 = 25.0; a.x1 = 27.5; a.h1 = 0.000188; a.g1 = 0.76;
        a.x2 = float3(4.14, 11.98, 0.54); a.at2 = 0.00392; a.wide2 = 0.00235;
        a.top = 1.0157;
        exposure = 22;
    } else {
        // Composed for a screen 16 by 9, and scaled about the middle so that the lit edge stays on a narrow one.
        c = (p - float2(wide / 2, 0.5)) / clamp(wide / 1.78, 0.62, 1.15) + float2(0.89, 0.5);
        float2 mid;
        float f = 2.26;
        if (n == 1) { // Mars
            mid = float2(1.78 * 0.56, -0.20); sun = normalize(float3(-0.72, 0.45, -0.18));
            a.s0 = float3(0.5, 1.1, 2.6); a.x0 = a.s0; a.h0 = 0.0032;
            a.s1 = float3(75, 46, 25); a.x1 = 80; a.h1 = 0.0032; a.g1 = 0.70; a.top = 1.022;
        } else if (n == 2) { // Neptune
            mid = float2(1.78 * 0.40, -0.28); sun = normalize(float3(0.70, 0.45, 0.55)); f = 2.6;
            a.s0 = float3(14, 16, 70); a.x0 = a.s0 + float3(40, 30, 2); a.h0 = 0.0020;
            a.s1 = float3(6, 6, 8); a.x1 = 8; a.h1 = 0.0030; a.g1 = 0.6; a.top = 1.016;
        } else { // Titan
            mid = float2(1.78 * 0.60, -0.12); sun = normalize(float3(-0.55, 0.42, 0.72));
            a.s0 = float3(1.2, 1.6, 4.0); a.x0 = a.s0; a.h0 = 0.045;
            a.s1 = float3(300, 150, 36); a.x1 = float3(320, 330, 360); a.h1 = 0.012; a.g1 = 0.62; a.top = 1.16;
            exposure = 9;
        }
        float px = 1 / (size.y * clamp(wide / 1.78, 0.62, 1.15));
        rd = normalize(float3(c - mid, f));
        rdx = normalize(float3(c - mid + float2(px, 0), f));
        rdy = normalize(float3(c - mid + float2(0, -px), f));
    }
    float2 top = ball(ro, rd, a.top), ground = ball(ro, rd, 1);
    bool hit = ground.x < ground.y && ground.x > 0;
    float away = 0;
    if (n == 0) {
        // Where the sun is on the screen, so that it is round there: the lens draws out what is near a corner.
        float3 fwd, E, N, U;
        lens(22, 36, 0.157, 118, 37.5, 4, 0.93, 0, ro, fwd, E, N, U);
        float3 right = normalize(cross(fwd, U));
        float2 d = p - float2(wide / 2, 0.5) - turned(float2(dot(sun, right), dot(sun, cross(right, fwd))) / dot(sun, fwd) * 0.93, radians(-4));
        away = length(d);
        flare = float3(1.0, 0.97, 0.92) * 0.00016 / (away * away + 0.00004) + float3(0.6, 0.8, 1.0) * 0.017 / (away + 0.046) * exp(-away * 2.0);
        flare += float3(0.9, 0.95, 1.0) * pow(abs(cos(atan2(d.y, d.x) * 7 + 0.4)), 30) * 0.0025 / (away + 0.008) * exp(-away * 16); // the blades of the lens
        flare *= hit ? 0.5 : 1.0;
    }
    float3 color = 0, through = 1, glow = 0;
    if (top.x <= top.y) glow = air(a, ro, rd, max(top.x, 0), hit ? ground.x : top.y, sun, through) * exposure;
    if (!hit) {
        if (n == 2) { // Triton, a crescent lit from the same side
            float2 d = (c - float2(1.78 * 0.15, 0.80)) / 0.008;
            float l = length(d);
            float3 q = float3(d, -sqrt(saturate(1 - l * l)));
            color = float3(0.62, 0.56, 0.52) * saturate(dot(q, sun)) * 1.6 * saturate((1 - l) * 0.008 * size.y * 0.7 + 0.5);
        }
    } else {
        float3 q = ro + rd * ground.x;
        float2 hx = ball(ro, rdx, 1), hy = ball(ro, rdy, 1);
        float3 qx = ro + rdx * (hx.x > hx.y ? ground.x : hx.x), qy = ro + rdy * (hy.x > hy.y ? ground.x : hy.x);
        float day = saturate(dot(q, sun));
        if (n == 0) color = orbitGround(q, qx, qy, sun, CLOUD_SHIFT_SUNRISE, SUNRISE_LAMPS);
        else if (n == 1) {
            // 75 W 50 S lies under the camera, north up: Valles Marineris crosses the middle of the picture.
            float3 out_ = geo(-75, -50), east = float3(cos(radians(-75)), 0, -sin(radians(-75))), north = cross(out_, east);
            float3x3 m = float3x3(east, north, -out_);
            float3 at = mul(q, m);
            float4 g;
            float2 uv = mapped(at, mul(qx - q, m), mul(qy - q, m), g);
            float3 rock = marsMap.SampleGrad(round_, uv, g.xy, g.zw).rgb;
            rock += 0.6 * (rock - marsMap.SampleLevel(round_, uv, 2.5).rgb); // the map is enlarged here: what is fine in it is drawn stronger
            color = ungrade(saturate(rock)) * day * MARS_GAIN;
        } else if (n == 2) {
            // the pole is tipped 28 degrees, and thin white streaks lie along southern latitudes
            float lat = degrees(asin(clamp(dot(q, float3(-0.47, -0.883, 0)), -1, 1))), lon = atan2(q.x, -q.z);
            color = float3(0.07, 0.07, 0.62) * (0.9 + 0.2 * noise(float2(0, lat * 0.12)));
            float streaks = 0;
            static const float3 LINES[4] = { float3(-72, 0.9, 1.3), float3(-58, 0.5, 4.7), float3(-49, 0.7, 8.1), float3(-41, 0.4, 2.9) };
            for (int i = 0; i < 4; i++) {
                float w = (lat - LINES[i].x - 2.0 * noise(float2(lon * 2 + LINES[i].z, 3))) / (LINES[i].y * 1.5);
                streaks += exp(-w * w) * smoothstep(0.42, 0.72, clouds(float2(lon * 3 + LINES[i].z, lat * 0.3), 4));
            }
            color = lerp(color, float3(0.75, 0.80, 0.95), saturate(streaks)) * day * 3.2;
        } else color = float3(0.30, 0.17, 0.05) * day * 3.2;
    }
    return color * through + glow + flare;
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

// ---------- large soft shapes: cloth, petals, light, hills, glass and waves ----------

/// 1 inside and 0 outside of a shape, with an edge as thin as a pixel however the distance is measured.
float crisp(float d) {
    return saturate(d / max(fwidth(d), 1e-6) + 0.5);
}

/// Sheets of satin hanging over each other in long bends. `moves` lets them breathe.
float3 satin(float2 p, float wide, float3 shade, float3 lit, float3 cool, float3 edge_, float seed, float moves) {
    const int MANY = 6;
    float3 color = lerp(shade, lit, 0.30 + 0.35 * p.y);
    for (int i = 0; i < MANY; i++) {
        float k = i / (MANY - 1.0), y = p.y + 0.02 * sin(moves * 0.21 + i * 1.7);
        // Each edge is one long S. They lie close together at the top left and open like a fan towards the lower right.
        float bend = sin(PI * (1.05 * y + 0.18 + 0.16 * k + 0.05 * sin(seed * 3.1 + moves * 0.10)));
        float edge = wide * (-0.08 + 0.96 * k + 0.035 * sin(i * 2.6 + seed * 1.7)) + (0.66 - 0.38 * k) * (0.42 - y) + (0.20 + 0.11 * sin(i * 1.9 + seed)) * bend - 0.10;
        float d = p.x - edge, across = wide / 1.78;
        // It throws a soft shadow on the one that it lies on: a narrow one close to it, and a broad one.
        color *= 1 - (0.40 * exp(min(d, 0) * 34) + 0.42 * exp(min(d, 0) * (6 + 3 * k))) * step(d, 0);
        float u = saturate(d / (0.40 * across));
        // Satin: dark in the fold, light where it turns to the lamp, and darker again before the next one.
        float turn = smoothstep(0.0, 0.38, u) * (1 - 0.62 * smoothstep(0.40, 1.05, u));
        float sheen_ = exp(-pow((u - 0.40 - 0.08 * sin(y * 3 + i)) / 0.17, 2));
        float lamp = 0.30 + 0.70 * smoothstep(-0.25, 0.95, 1 - abs(y - 0.30 - 0.55 * k) * 1.1);
        float3 tint = lerp(shade, cool, smoothstep(0.05, 0.95, k + 0.35 * (0.5 - y)));
        float3 sheet = lerp(tint * 0.40, lerp(tint, lit, 0.72), turn * lamp);
        sheet = lerp(sheet, lit * 1.06, sheen_ * lamp * 0.55);
        // The colours of mother of pearl, hardly seen.
        sheet *= 1 + 0.07 * cos(2 * PI * (u * 0.9 + y * 0.5 + float3(0.00, 0.30, 0.62)) + i);
        sheet += edge_ * exp(-max(d, 0) * 30) * 0.09;
        color = lerp(color, sheet, crisp(d));
        color += edge_ * exp(-abs(d) * 760) * (0.10 + 0.34 * lamp);
    }
    return color;
}

float3 drapes(float2 p, float wide, int n) {
    const uint c[20] = { // in the shade, in the light, in the shade at the right, along the edges
        0x8d8072, 0xfbf3e6, 0x7c88a6, 0xffffff,  0x10122a, 0x666cc0, 0x12306a, 0xc4ccff,  0x8c3048, 0xffc4ae, 0x5a2c72, 0xfff0e4,
        0x0e3a38, 0x9fe3c0, 0x15486a, 0xeafff4,  0x1c3fae, 0xb9d8ff, 0x5a34b4, 0xffffff };
    return satin(p, wide, hex(c[n * 4]), hex(c[n * 4 + 1]), hex(c[n * 4 + 2]), hex(c[n * 4 + 3]), n * 1.31, n * 9.0);
}

/// A large petal that grows out of `root`: x across it from -1 to 1, y from the root to the tip, z how far inside of its edge.
/// Broadest beyond its middle, with a round tip, and one side fuller than the other.
float3 petal(float2 p, float2 root, float angle, float long_, float broad, float bend) {
    float2 q = turned(p - root, angle);
    float t = q.y / long_, in_ = max(t, 0.0001), off = q.x - bend * saturate(t) * saturate(t) * long_;
    broad *= off * bend > 0 ? 0.86 : 1.10;
    float u = t > 0 ? 2 * pow(in_, 1.25) - 1 : -1 + 2 * t, full = pow(abs(u), 2.6);
    // An oval in its own measure, and then how far that is on the screen.
    float f = off * off / (broad * broad) + full - 1;
    float2 slope = float2(2 * off / (broad * broad), 2.6 * pow(abs(u), 1.6) * 2.5 * pow(in_, 0.25) / long_);
    slope.y += slope.x * -2 * bend * saturate(t);
    return float3(off / max(broad * sqrt(saturate(1 - full)), 0.02), t, -f / max(length(slope), 1.2));
}

/// A flower so close that its petals fill the screen, some of them out of focus.
float3 petals(float2 p, float wide, int n) {
    const uint c[25] = { // the air at the top and at the bottom, the petals in the shade, between and in the light
        0xa8dcf4, 0x3a84c8, 0xc42f16, 0xff7424, 0xffcf6a,  0x1c1236, 0x07050f, 0x3c0c52, 0xc4268a, 0xff9cc0,  0xf8ecdc, 0xe2c2a4, 0x1a45c4, 0x4596ff, 0xcdeaff,
        0x0e3029, 0x04120f, 0x0b5a42, 0x46bd66, 0xecf584,  0xdde1ea, 0xa4aec2, 0x7f89a8, 0xd2d9ea, 0xffffff };
    float3 deep = hex(c[n * 5 + 2]), body = hex(c[n * 5 + 3]), lit = hex(c[n * 5 + 4]), air = hex(c[n * 5]);
    float3 color = lerp(hex(c[n * 5 + 1]), air, smoothstep(0.0, 1.0, p.y + 0.18 * sin(p.x * 1.5 + n * 1.3)));
    float2 q = float2(n % 2 ? wide - p.x : p.x, p.y); // every second flower leans the other way
    float scale = min(wide / 1.78, 1.25);
    // Root, angle, length, half its breadth, how it bends and how far out of focus it is, from the back to the front.
    const float form[63] = {
        0.26, -0.36, -0.80, 1.36, 0.46, 0.18, 0.080,  0.80, -0.36, 0.74, 1.32, 0.44, -0.20, 0.060,  0.56, -0.42, 0.10, 1.66, 0.52, -0.14, 0.024,
        0.40, -0.46, -0.36, 1.52, 0.48, 0.24, 0.006,  0.72, -0.46, 0.44, 1.38, 0.45, -0.28, 0.0,  0.20, -0.50, -0.86, 1.22, 0.42, 0.34, 0.0,
        0.55, -0.56, -0.04, 1.26, 0.45, 0.22, 0.0,  0.92, -0.46, 0.86, 1.14, 0.40, -0.34, 0.0,  0.34, -0.62, -0.40, 0.98, 0.36, -0.26, 0.018 };
    for (int i = 0; i < 9; i++) {
        float soft = form[i * 7 + 6], bend = form[i * 7 + 5], twist = 0.08 * (hash(float2(i, n + 2.7)) - 0.5);
        float3 s = petal(q, float2(form[i * 7] * wide, form[i * 7 + 1]), form[i * 7 + 2] + twist, form[i * 7 + 3] * scale, form[i * 7 + 4] * scale, bend);
        float away = s.z;
        color *= 1 - (0.28 * exp(min(away, 0) * 30) + 0.34 * exp(min(away, 0) * 7)) * step(away, 0); // the shadow on those behind it
        float side = s.x * (bend > 0 ? -1 : 1); // the fuller side curls up to the light
        // A petal is a bowl: deep along its middle near the root, and bright where it turns over at the edge.
        float bowl = 0.5 + 0.5 * sin(side * 1.9 + 0.35);
        float v = 0.04 + 0.46 * bowl * smoothstep(-0.1, 0.8, s.y) + 0.56 * smoothstep(0.30, 1.05, s.y + 0.16 * side);
        float3 skin = lerp(deep * 0.62, body, smoothstep(0.05, 0.50, v));
        skin = lerp(skin, lit, smoothstep(0.48, 1.02, v) * 0.92);
        skin *= 1 - 0.30 * exp(-pow((side + 0.30) / 0.30, 2)) * (1 - 0.7 * s.y); // the fold along it
        // Its fuller side rolls over towards us, and shows the paler back of the petal.
        float roll = side - (0.98 - 0.62 * smoothstep(0.10, 0.95, s.y) + 0.10 * sin(s.y * 5 + i * 1.7)), over = crisp(roll);
        float3 back = lerp(lerp(body, deep, 0.25), lerp(body, lit, 0.85), smoothstep(0.0, 0.55, roll + 0.20 * s.y));
        skin *= 1 - 0.48 * exp(min(roll, 0) * 7) * smoothstep(0.1, 0.4, s.y); // and throws a shadow on its inside
        skin = lerp(skin, back, over);
        skin += lit * exp(-abs(roll) * 55) * 0.16 * over;
        skin += lit * (exp(-max(away, 0) * 48) * 0.16 + exp(-max(away, 0) * 300) * 0.16) * smoothstep(0.15, 0.85, s.y); // light shines through its thin edge
        skin = lerp(skin, air, saturate(soft * 4) * 0.35); // those far away take on the colour of the air
        float here = soft > 0 ? smoothstep(-soft, soft, away) : crisp(s.z);
        color = lerp(color, skin, here);
    }
    return color;
}

/// Light that falls like a fan of thin silk from somewhere above the screen.
float3 rays(float2 p, float wide, int n) {
    const uint c[25] = { // far from the light, between, and three kinds of silk
        0x0a1c86, 0x2a86e4, 0xff9a52, 0xffe0a6, 0x6a48dc,  0x1a0a6a, 0x2450e0, 0x2fe0c4, 0xd8ffb0, 0x7a34f0,  0x4a0d22, 0xc02a4a, 0xff7a4a, 0xffe2b0, 0x8a1f7a,
        0x04403a, 0x0f8f74, 0x9bee60, 0xf8ffc0, 0x1a6ac8,  0x5f78b0, 0xb4c8ec, 0xffffff, 0xffdcc0, 0x9a86e0 };
    float2 from = float2(wide * (n % 2 ? 0.30 : 0.66), 1.16), v = p - from;
    float far = length(v), a = atan2(v.x, -v.y);
    float3 color = lerp(hex(c[n * 5 + 1]), hex(c[n * 5]), smoothstep(0.15, 1.35, far));
    for (int i = 0; i < 11; i++) {
        float seed = hash(float2(i, n * 3 + 1)), at = -1.45 + i * 0.275 + 0.16 * (seed - 0.5);
        float d = (a - at) * (hash(float2(n, i)) > 0.45 ? 1 : -1); // one edge is sharp and the other fades
        d += 0.012 * sin(far * 5 + i); // silk hangs, it is not a ruler
        float3 tint = hex(c[n * 5 + 2 + (uint)(hash(float2(i + 5, n)) * 2.99)]);
        float body = exp(-max(d, 0) * (3.2 + 3.5 * seed)) * smoothstep(-0.0015 / max(far, 0.1), 0.0015 / max(far, 0.1), d);
        float thread = 0.92 + 0.16 * (noise(float2(a * 85 + i * 9, far * 0.8)) - 0.5) + 0.10 * (noise(float2(a * 260, far * 0.5 + i)) - 0.5);
        color = lerp(color, tint * thread, body * (0.80 - 0.34 * smoothstep(0.3, 1.3, far)) * (0.45 + 0.55 * seed));
        color += tint * exp(-abs(d) * 420) * 0.20 * smoothstep(1.4, 0.2, far);
    }
    color *= 1.10 - 0.42 * smoothstep(0.45, 1.45, far); // deeper where the light no longer reaches
    return color + hex(c[n * 5 + 3]) * (exp(-far * 4.2) * 1.3 + exp(-far * 1.7) * 0.18);
}

/// Hills as smooth as silk under a sky of broad bands. One of them has ripples like a field seen from above.
float3 rolling(float2 p, float wide, int n) {
    const uint c[28] = { // the sky, three bands in it, the hill in the shade and in the light, and the ripples
        0x3f6cf0, 0xa8a4ff, 0xf28cb0, 0xff5f5a, 0x0a4a24, 0x3fa82a, 0xc8ff4a,  0x0b1440, 0x2a3aa8, 0x8a4ad0, 0xff6a9a, 0x1a0f4a, 0x5a3ac8, 0xff9ad8,
        0xbfe3f4, 0xfff0d8, 0xffc98a, 0xf08a5a, 0x5a2410, 0xc8642a, 0xffd27a,  0xe8eef6, 0xd2dcf0, 0xb6c4e4, 0x98a8d0, 0x2a4a7a, 0x6aa6d8, 0xe6fbff };
    int at = n * 7;
    float x = p.x / wide;
    float3 color = lerp(hex(c[at + 1]), hex(c[at]), smoothstep(0.55, 1.05, p.y + 0.10 * x));
    for (int i = 0; i < 4; i++) {
        float k = i / 3.0;
        float top = 0.97 - 0.12 * i - (0.20 - 0.05 * i) * x * x + 0.085 * sin(x * (3.0 + 0.5 * i) + i * 1.25 + n * 0.9) - 0.05 * x;
        float d = top - p.y;
        float3 band = lerp(hex(c[at + 1]), lerp(hex(c[at + 2]), hex(c[at + 3]), saturate(k * 1.5 - 0.5)), saturate(k * 1.5));
        band = lerp(band * 1.12, lerp(band, hex(c[at + 1]), 0.45) * 0.85, smoothstep(0.0, 0.20, d));
        color *= 1 - 0.22 * exp(min(d, 0) * 26) * step(d, 0);
        color = lerp(color, band, crisp(d));
    }
    // A dark hill behind, and the lit one in front of it.
    float back = 0.52 - 0.17 * x + 0.065 * sin(x * 4.2 + 0.6 + n), d = back - p.y;
    float3 far_ = lerp(hex(c[at + 5]), hex(c[at + 4]), smoothstep(-0.02, 0.16, d));
    color = lerp(color, far_, crisp(d));
    float front = 0.40 - 0.40 * pow(x - 0.10, 2) - 0.10 * x + 0.03 * sin(x * 6 + n * 2);
    d = front - p.y;
    float2 o = p - float2(wide * 0.50, -0.06);
    o = float2(o.x * 0.62, o.y * 1.35);
    float far = length(o), turn = atan2(o.y, o.x);
    // The ripples are steep on one side, lie closer together farther away and fade at both ends.
    float wave = far * 11.5 + 0.55 * sin(turn * 2 + 1) + 0.15 * sin(far * 9), step_ = frac(wave);
    float ripple = pow(1 - step_, 1.6) * smoothstep(0.0, 0.10, step_);
    float field = smoothstep(0.12, 0.28, far) * smoothstep(0.95, 0.45, far) * smoothstep(-0.02, 0.10, d) * smoothstep(0.35, 1.15, turn) * smoothstep(3.1, 2.2, turn);
    float3 near = lerp(hex(c[at + 5]), hex(c[at + 6]), smoothstep(0.02, 0.42, d + 0.10 * x));
    near = lerp(near, hex(c[at + 4]), 0.55 * smoothstep(0.35, -0.05, x + d * 0.4));
    near = lerp(near, lerp(hex(c[at + 5]) * 0.75, hex(c[at + 6]), ripple), field * 0.62);
    color *= 1 - 0.45 * exp(min(d, 0) * 16) * step(d, 0);
    return lerp(color, near, crisp(d));
}

/// The sea at `p` under a sky, with two soft globes of stone near the shore: what is seen through the wave of glass.
float3 cove(float2 p, float wide, float3 top, float3 low, float3 sea_, float3 deep, float3 stone) {
    float line_ = 0.50;
    float3 color = lerp(low, top, smoothstep(line_, 1.02, p.y));
    float3 water_ = lerp(sea_, deep, smoothstep(line_, 0.0, p.y));
    float hill = line_ + 0.07 * exp(-pow((p.x - wide * 0.14) / 0.20, 2)) + 0.045 * exp(-pow((p.x - wide * 0.36) / 0.22, 2));
    color = lerp(color, lerp(sea_, low, 0.25), smoothstep(-0.012, 0.012, hill - p.y));
    color = lerp(color, water_, smoothstep(0.03, -0.03, p.y - line_ + 0.015));
    for (int i = 0; i < 3; i++) {
        float2 at = i == 0 ? float2(wide * 0.20, -0.02) : i == 1 ? float2(wide * 1.00, -0.04) : float2(wide * 0.60, -0.25);
        float r = i == 0 ? 0.34 : i == 1 ? 0.52 : 0.34, d = length(p - at);
        // Round and worn by the sea: light on its shoulder, and the water in its shade.
        float3 out_ = float3((p - at) / r, 0);
        out_.z = sqrt(saturate(1 - dot(out_.xy, out_.xy)));
        float lit = saturate(dot(out_, normalize(float3(i == 1 ? -0.55 : 0.50, 0.78, 0.35))));
        float3 skin = lerp(deep * 0.55, lerp(sea_, stone, 0.80), smoothstep(0.0, 0.85, lit)) + stone * 0.30 * pow(lit, 6);
        skin *= 0.94 + 0.12 * (clouds((p - at) * 9 + i * 5, 4) - 0.5);
        skin += low * 0.10 * pow(1 - out_.z, 3);
        color = lerp(color, skin, smoothstep(0.022, -0.022, d - r));
    }
    return color;
}

/// A wave of clear glass that rises across a quiet shore.
float3 glassWave(float2 p, float wide, int n) {
    const uint c[25] = { // the sky above, the sky at the sea, the water, the deep, the stones
        0x2b8fd8, 0xf7ecc4, 0x2f9ce0, 0x0a2f9a, 0xa6cfd8,  0x05041a, 0x7a4ae0, 0x2436c0, 0x060a3a, 0x8f9ad8,  0x7a3a8a, 0xffc9a0, 0xe0607a, 0x3a1450, 0xf4b8a8,
        0x8fd0c8, 0xfdf8e6, 0x3fb89a, 0x0b5a5a, 0xd8f0dc,  0xc2cad8, 0xffffff, 0xaab6ca, 0x5a6a88, 0xf2f5fa };
    float3 top = hex(c[n * 5]), low = hex(c[n * 5 + 1]), sea_ = hex(c[n * 5 + 2]), deep = hex(c[n * 5 + 3]), stone = hex(c[n * 5 + 4]);
    float x = p.x / wide;
    // It comes in low from the left, climbs in the middle and bends over at the right.
    float crest = 0.34 + 0.52 * smoothstep(0.10, 0.86, x) - 0.10 * smoothstep(0.80, 1.15, x) + 0.018 * sin(x * 9 + n);
    float broad = 0.05 + 0.30 * smoothstep(0.05, 0.75, x);
    float d = crest - p.y, down = d / broad, u = max(down, 0); // 0 at the crest, 1 at its lower edge
    float inside = crisp(d) * smoothstep(1.06, 0.90, u);
    float3 color = cove(p, wide, top, low, sea_, deep, stone);
    // Glass bends what is behind it, most of all near its crest.
    float2 bent = p + float2(0.09 * (1 - u) * (1 - u) + 0.02 * sin(u * 7 + x * 6), 0.20 * pow(saturate(1 - u), 2) - 0.05 * u);
    float3 seen = cove(bent, wide, top, low, sea_, deep, stone);
    float flows = x * 2.2 + u * 0.55;
    float lines = pow(0.5 + 0.5 * sin(u * 34 + 5 * noise(float2(flows * 2.4, u * 2 + n))), 5) * smoothstep(0.05, 0.4, u);
    float3 glass = lerp(seen, sea_ * 1.15, 0.26 + 0.18 * u) * (1.05 - 0.34 * u);
    glass += low * (exp(-u * 16) * 0.50 + lines * 0.16 * (1 - u) + exp(-pow(u - 0.30, 2) * 90) * 0.12);
    glass = lerp(glass, deep, 0.45 * exp(-pow(u - 0.78, 2) * 34));
    color *= 1 - 0.28 * exp(-max(u - 1, 0) * 5) * step(1, u) * smoothstep(0.1, 0.5, x);
    color = lerp(color, glass, inside);
    return color + (0.35 + low) * exp(-abs(d) * 560) * 0.55 * smoothstep(-0.05, 0.25, x);
}

/// Broad waves of colour over each other, each bright at its crest and deep below it.
float3 surge(float2 p, float wide, int n) {
    const uint c[35] = { // the air above and below, and then from the back to the front
        0x5fb8ee, 0x1a6fb4, 0xf2f6fb, 0xffb347, 0xff6a4a, 0xf5286e, 0x1c3f86,  0x1a1440, 0x2a2468, 0x7a4ae0, 0xe04a6a, 0x2f9cc8, 0xc0203a, 0x2a0610,
        0xcfe0ea, 0xf0c6dc, 0xf4a0c4, 0xe070d0, 0xa83af0, 0x5a1fd8, 0x1a0f6a,  0x0a1c2a, 0x0f3a4a, 0x1f7a80, 0x3fc0a0, 0xb8f08a, 0x1a8a6a, 0x042a2a,
        0xf4ede4, 0xe8dccf, 0xd8c4b4, 0xc4a0a0, 0x9a7aa0, 0x5f5a92, 0x23284e };
    int at = n * 7;
    float x = p.x / wide;
    float3 color = lerp(hex(c[at + 1]), hex(c[at]), smoothstep(0.35, 1.0, p.y + 0.12 * sin(x * 3 + n)));
    for (int i = 0; i < 5; i++) {
        float lean = n % 2 ? x : 1 - x, seed = hash(float2(i, n + 4.4));
        float top = 0.80 - 0.150 * i - (0.34 - 0.03 * i) * smoothstep(0.0, 1.0, lean) * (0.65 + 0.35 * seed)
            + 0.070 * sin(lean * (4.4 + 1.2 * seed) + i * 1.7 + n) + 0.022 * sin(lean * 11 + i * 2.3) + 0.06;
        float d = top - p.y;
        float3 crest = hex(c[at + 2 + i]), below = hex(c[at + min(6, 3 + i)]);
        float3 body = lerp(crest * 1.10, below, smoothstep(0.02, 0.30, d + 0.05 * sin(lean * 5 + i)));
        body = lerp(body, hex(c[at + 6]), 0.75 * smoothstep(0.22, 0.75, d));
        body += crest * 0.22 * exp(-pow((d - 0.055) / 0.035, 2)); // light inside of it, right below the crest
        color *= 1 - 0.34 * exp(min(d, 0) * 20) * step(d, 0);
        color = lerp(color, body, crisp(d));
    }
    return color;
}

// ---------- more moving scenes, after the stills because they use `hex` ----------

/// Paper cut in waves, layer on layer, each throwing a soft shadow on the one behind it.
/// How much of the front sheet is cut away at `q`: along a drag, which closes by itself, and where a press has stuck the knife in.
float slit(float2 q, float wide) {
    float cut = smoothstep(0.21, 0.25, stirred.SampleLevel(smooth_, float2(q.x / wide, 1 - q.y), 0).w * alive);
    [branch] if (marks[0].z < 4) [loop] for (int k = 0; k < 16 && marks[k].z < 4; k++) {
        float4 m = marks[k];
        float open = smoothstep(0.0, 0.09, m.z) * smoothstep(4.0, 2.2, m.z);
        float2 d = turned(q - m.xy, (hash(m.xy * 31) - 0.5) * 0.9);
        float along = d.x / (0.05 + 0.10 * smoothstep(0.0, 0.12, m.z) * smoothstep(4.0, 2.8, m.z));
        cut = max(cut, smoothstep(-0.0012, 0.0012, 0.040 * open * (1 - along * along) - abs(d.y) - 0.0012));
    }
    return cut;
}

/// Layers of cut paper. The hand is a knife: the front sheet opens and the one behind shows.
float3 paperWaves(float2 p, float wide) {
    const uint c[7] = { 0xf6e7cc, 0xf7b267, 0xf4845f, 0xe05a47, 0x2a9d8f, 0x1d5f74, 0x0c2a3e };
    float3 color = hex(c[0]), behind = color; // what is behind the front sheet at this pixel
    for (int i = 1; i < 7; i++) {
        float edge = 0.98 - 0.135 * i + 0.055 * sin(p.x * (2.6 + 0.6 * i) + time * (0.10 + 0.025 * i) + i * 1.9)
            + 0.025 * sin(p.x * (7.1 - 0.5 * i) - time * 0.07 * i + i);
        float below = edge - p.y;
        behind = lerp(behind, color, smoothstep(-0.0012, 0.0012, below));
        color *= 1 - (0.30 * exp(-max(-below, 0) * 60) + 0.34 * exp(-max(-below, 0) * 11)) * step(below, 0);
        float3 paper = hex(c[i]) * (0.80 + 0.26 * exp(-max(below, 0) * 4.5)) * (1 + 0.30 * exp(-max(below, 0) * 260)) * (1.08 - 0.22 * p.x / wide);
        paper *= 0.97 + 0.03 * noise(p * 420 + i); // the grain of the paper
        color = lerp(color, paper, smoothstep(-0.0012, 0.0012, below));
    }
    [branch] if (flow.w > 0.2 || (alive > 0 && marks[0].z < 4)) {
        float cut = slit(p, wide);
        // The sheet behind, in the shadow of the upper lip, and the pale thickness of the paper along the lower one.
        float shade = 1 - (slit(p + float2(-0.002, 0.005), wide) + slit(p + float2(-0.005, 0.012), wide) + slit(p + float2(-0.008, 0.021), wide)) / 3;
        float3 seen = behind * (1 - 0.60 * shade);
        seen = lerp(seen, color * 0.35 + 0.75, (1 - slit(p - float2(0, 0.0045), wide)) * 0.6);
        color = lerp(color, seen, cut);
    }
    return color;
}

float paintHeight(float2 q) {
    float2 warp = float2(clouds(q + float2(time * 0.02, 0), 4), clouds(q + float2(5.2, 1.3 - time * 0.015), 4));
    float2 r = q + 2.2 * warp;
    float h = clouds(r * 1.6, 5);
    return h + 0.05 * sin((r.x + r.y * 0.6) * 36 + h * 9); // the ridges the brush leaves
}

/// Where a knife has gone: a short bowed stroke `along` the blade's way, as far as it has come. Below 0 is scraped.
float scrape(float2 v, float2 way, float bow, float come) {
    float a = dot(v, way), b = dot(v, float2(-way.y, way.x)) - bow * a * a;
    float2 out_ = float2(max(-0.19 - a, a - come), abs(b) - 0.078 * (1 - 10 * a * a));
    return length(max(out_, 0)) + min(max(out_.x, out_.y), 0);
}

/// Thick oil paint in swirls, with light on every ridge of the brush. The pointer smears it.
float3 impasto(float2 p, float wide) {
    float2 q = p * 3.2;
    float e = 0.004, h = paintHeight(q), hx = paintHeight(q + float2(e, 0)), hy = paintHeight(q + float2(0, e));
    float3 normal = normalize(float3(-(hx - h) / e * 0.035, -(hy - h) / e * 0.035, 1));
    // A press scrapes the paint down to the canvas, leaving it heaped along the knife. Then it creeps back.
    float2 place = p + flow.xy, way = float2(1, 0);
    float bare = 0, shade = 0;
    [branch] if (marks[0].z < 8) {
        float2 slope = float2(hx - h, hy - h) / e * 0.035;
        [loop] for (int k = 15; k >= 0; k--) {
            float age = marks[k].z;
            float2 v = place - marks[k].xy;
            [branch] if (age < 8 && dot(v, v) < 0.1) {
                float seed = hash(marks[k].xy), turn = 0.35 + (seed - 0.5) * 1.3, bow = (hash(marks[k].xy + 5) - 0.5) * 5;
                float2 w = float2(cos(turn), sin(turn));
                float come = lerp(-0.12, 0.18, smoothstep(0, 0.3, age)), back = smoothstep(1.2, 7.2, age);
                // The edge is ragged, most where the blade was set down.
                float torn = (clouds(v * 60 + seed * 30, 4) - 0.45) * (0.02 + 0.05 * smoothstep(0.0, -0.19, dot(v, w)) + 0.035 * back) + back * 0.095;
                float d = scrape(v, w, bow, come) + torn;
                float2 grad = float2(scrape(v + float2(0.002, 0), w, bow, come), scrape(v + float2(0, 0.002), w, bow, come)) + torn - d;
                grad /= max(length(grad), 1e-5);
                float here = smoothstep(0.002, -0.002, d);
                // The heap: a lip along both sides, and a thick roll where the knife stopped.
                float heap = (1 - back) * smoothstep(0, 0.08, age), end_ = exp(-pow((dot(v, w) - come - 0.012) * 34, 2));
                float x = (d - 0.008 - 0.012 * end_) / (0.008 + 0.011 * end_);
                float tall = (1.1 + 2.6 * end_) * heap * exp(-x * x);
                slope = slope * (1 - here) + grad * tall * -2 * x * 0.9;
                shade = shade * (1 - here) + here * (1 - back) * smoothstep(-0.022, 0, d) * saturate(dot(grad, float2(-0.64, 0.77)) * 1.4); // the paint's wall throws a shadow
                bare = max(bare, here);
                [flatten] if (here > 0.5) way = w;
            }
        }
        normal = normalize(float3(-slope, 1));
    }
    float2 warp = float2(clouds(q * 0.7 + 3, 3), clouds(q * 0.7 + 8, 3));
    float3 a = lerp(hex(0x1b2f8a), hex(0x3fa0c8), smoothstep(0.3, 0.6, warp.x));
    float3 b = lerp(hex(0xf2c64a), hex(0xf07ca0), smoothstep(0.35, 0.65, warp.y));
    float3 paint = lerp(a, b, smoothstep(0.45, 0.62, h));
    paint = lerp(paint, hex(0xf4efe4), smoothstep(0.68, 0.76, h) * 0.85);
    float3 sun_ = normalize(float3(-0.5, 0.6, 0.65));
    float shine = pow(saturate(dot(reflect(-sun_, normal), float3(0, 0, 1))), 22);
    [branch] if (bare > 0) {
        // Linen: threads over and under each other, with what the knife left of the colour in streaks.
        float2 g = place * 135, cell = floor(g), in_ = frac(g);
        float over = fmod(abs(cell.x + cell.y), 2);
        float2 bulge = sin(PI * in_);
        float thread = over > 0.5 ? bulge.x * (0.75 + 0.25 * bulge.y) : bulge.y * (0.75 + 0.25 * bulge.x);
        float2 tilt = over > 0.5 ? float2(-cos(PI * in_.x), -0.3 * cos(PI * in_.y)) : float2(-0.3 * cos(PI * in_.x), -cos(PI * in_.y));
        float3 linen = hex(0xe6dabc) * (0.6 + 0.36 * thread + 0.2 * noise(over > 0.5 ? float2(cell.x * 7.3, g.y * 0.07) : float2(g.x * 0.07, cell.y * 7.3)));
        linen *= 1 + 0.22 * dot(tilt, float2(-0.6, 0.7));
        float2 knife = float2(dot(place, way), dot(place, float2(-way.y, way.x)));
        float streak = smoothstep(0.50, 0.68, noise(knife * float2(14, 240)) * 0.7 + noise(knife * float2(5, 90)) * 0.5 - 0.1 * thread);
        linen = lerp(linen, paint * (0.75 + 0.3 * thread), streak * 0.85);
        float edge_ = 1 - 0.55 * shade;
        float3 oil = paint * (0.45 + 0.75 * saturate(dot(normal, sun_))) * (1 + saturate(flow.z) * 0.3) + shine * 0.35;
        return lerp(oil, linen * edge_, bare);
    }
    return paint * (0.45 + 0.75 * saturate(dot(normal, sun_))) * (1 + saturate(flow.z) * 0.3) + shine * 0.35;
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

// ---------- moving scenes made of the same soft shapes ----------

/// Pearl white satin that breathes. It gives way under the pointer, and shines where a hand has stroked it.
float3 silk(float2 p, float wide) {
    float2 place = p + flow.xy, to = pointer - p, drawn = 0; // presses are places on the screen
    p -= to * alive * 0.10 * exp(-dot(to, to) * 12);
    float light_ = 1;
    [branch] if (marks[0].z < 6) {
        [loop] for (int k = 0; k < 16 && marks[k].z < 6; k++) {
            float age = marks[k].z;
            float2 v = place - marks[k].xy;
            float q = sqrt(dot(v, v) + 0.0006);
            [branch] if (q < 0.36) {
                // A finger's dent: the cloth is drawn down into it, pleats run out from it, and it wobbles back.
                float deep = smoothstep(0, 0.08, age) * spring(max(age - 0.12, 0), 3.6, 3), g = exp(-q * 8);
                float wall = dot(v / q, float2(0.6, -0.8)) * exp(-q * 6.5) * smoothstep(0.02, 0.07, q);
                float angle = atan2(v.y, v.x + 1e-5), seed = hash(marks[k].xy) * 6;
                float pleat = sin(angle * 7 + seed + 1.6 * sin(angle * 3 + seed * 2) + sin(q * 21) * 1.2); // no two pleats alike
                pleat *= (0.65 + 0.35 * sin(angle * 2 - seed)) * smoothstep(0.02, 0.09, q) * exp(-q * q * 17);
                deep *= smoothstep(0.36, 0.2, q);
                drawn += v * deep * 0.9 * g + float2(-v.y, v.x) / q * pleat * deep * 0.012;
                light_ += deep * (1.0 * wall - 0.45 * exp(-q * 17) + 0.22 * pleat);
            }
        }
    }
    float3 color = satin(p + drawn, wide, hex(0x7486ae), hex(0xfafcff), hex(0x5b6cb4), hex(0xffffff), 2.2, time * 1.5);
    color = color * 0.92 + hex(0xdfe8ff) * saturate(flow.z) * 0.35;
    [branch] if (light_ != 1) {
        color *= exp(min(light_ - 1, 0) * float3(2.6, 2.2, 1.35)); // shadow on white silk has to be deep to be seen
        color = lerp(color, 2.8, saturate((light_ - 1) * 0.9));
    }
    return color;
}

/// One broad leaf: how much of it is here in w, and its colour.
float4 broadLeaf(float2 p, float2 root, float angle, float long_, float broad, float bend, float3 dark, float3 lit, float soft) {
    float3 s = petal(p, root, angle, long_, broad, bend);
    float vein = abs(frac(s.y * 9 - abs(s.x) * 1.6) - 0.5); // veins that lean towards the tip
    float v = 0.16 + 0.42 * (s.x > 0 ? 0.80 - 0.30 * s.x : 0.35 - 0.30 * s.x) + 0.40 * s.y; // its halves meet at the rib like a roof
    float3 skin = lerp(dark, lit, smoothstep(0.15, 1.0, v));
    skin *= 0.86 + 0.16 * smoothstep(0.0, 0.16, vein);
    skin = lerp(skin, lit * 1.15, exp(-abs(s.x) * 34) * 0.65 * step(0, s.y)); // the rib in the middle
    skin += lit * exp(-max(s.z, 0) * 110) * 0.22;
    return float4(skin, soft > 0 ? smoothstep(-soft, soft, s.z) : crisp(s.z));
}

/// Large leaves around a clearing in the jungle, where the sun comes down through the mist. A hand bends them aside.
float3 jungle(float2 p, float wide) {
    float clear = saturate(flow.z);
    float2 sun = float2(wide * 0.60, 1.06), to = p - sun;
    float near_ = length(to * float2(0.80, 1));
    // Far away everything flows together into green light.
    float3 color = lerp(hex(0x07233b), hex(0x197e78), exp(-near_ * 1.5));
    color = lerp(color, hex(0xffed9e), exp(-near_ * near_ * 6.2) * 0.70);
    color = lerp(color, hex(0x60b5ad), 0.26 * exp(-pow((p.y - 0.30) / 0.22, 2)) * exp(-pow((p.x / wide - 0.5) / 0.30, 2)));
    for (int i = 0; i < 5; i++) { // trunks out of focus
        float h = hash(float2(i, 6.2)), at = wide * (0.14 + 0.17 * i + 0.06 * h) + 0.05 * (h - 0.5) * sin(p.y * 2 + i) + 0.004 * sin(time * 0.3 + i);
        float d = abs(p.x - at) - 0.012 - 0.016 * h;
        color = lerp(color, color * 0.42 + hex(0x0b3a30) * 0.25, smoothstep(0.034, -0.016, d) * (0.40 + 0.45 * h));
    }
    for (int b = 0; b < 20; b++) { // and drops of light between the leaves
        float h = hash(float2(b, 1.9)), g = hash(float2(b, 5.3));
        float2 at = float2(wide * (0.10 + 0.80 * g), 0.22 + 0.80 * h) + 0.010 * float2(sin(time * 0.2 + b), cos(time * 0.17 + b * 2));
        float r = 0.012 + 0.040 * hash(float2(b, 8.8)), d = length(p - at);
        color += lerp(hex(0x9fe07a), hex(0xfff6b4), h) * smoothstep(r, r * 0.82, d) * (0.07 + 0.11 * smoothstep(r * 0.5, r, d)) * exp(-length(at - sun) * 0.9);
    }
    float beam = atan2(to.x, -to.y);
    float shafts = pow(noise(float2(beam * 7 + 3, time * 0.05)), 2.2) + 0.5 * pow(noise(float2(beam * 19, time * 0.07 + 5)), 3);
    color += hex(0xfff6b8) * shafts * exp(-near_ * 1.65) * 0.44;
    // Root, angle from straight up to the right, length, half its breadth, how it bends. The farther ones first.
    const float leaf[132] = {
        0.10, 1.16, 2.60, 0.56, 0.13, 0.18,  0.34, 1.20, 2.95, 0.40, 0.10, -0.20,  0.92, 1.18, -2.66, 0.54, 0.12, -0.20,  0.24, -0.20, 0.10, 0.66, 0.13, 0.24,  0.80, -0.20, -0.10, 0.64, 0.13, -0.24,
        -0.04, 1.02, 2.08, 0.72, 0.15, 0.22,  1.04, 1.00, -2.06, 0.70, 0.15, -0.22,  -0.06, 0.56, 1.28, 0.66, 0.15, -0.24,  1.06, 0.60, -1.36, 0.64, 0.15, 0.24,  0.14, -0.26, -0.22, 0.72, 0.15, 0.28,  0.88, -0.26, 0.20, 0.72, 0.15, -0.28,
        -0.08, 0.78, 1.66, 0.64, 0.14, 0.26,  1.08, 0.80, -1.72, 0.62, 0.14, -0.26,  -0.08, 0.26, 1.02, 0.78, 0.17, -0.26,  1.08, 0.24, -1.00, 0.78, 0.17, 0.26,  0.02, -0.22, 0.42, 0.78, 0.17, -0.22,  1.00, -0.22, -0.40, 0.78, 0.17, 0.22,
        0.34, -0.34, 0.52, 0.56, 0.14, 0.26,  0.70, -0.34, -0.50, 0.56, 0.14, -0.26,  -0.06, -0.06, 1.12, 0.66, 0.17, 0.24,  1.06, -0.06, -1.14, 0.66, 0.17, -0.24,  0.50, -0.42, 0.06, 0.52, 0.14, 0.22 };
    for (int j = 0; j < 22; j++) {
        float deep = j / 21.0, turn = leaf[j * 6 + 2];
        float2 root = float2(leaf[j * 6] * wide, leaf[j * 6 + 1]);
        float blow = 0.028 * sin(time * (0.35 + 0.05 * (j % 3)) + j * 1.9) + 0.10 * clear * sign(root.x - wide / 2);
        float lit = saturate(1.30 - length(root * float2(0.8, 1) - sun * float2(0.8, 1)) * 0.80) * (1 - 0.35 * deep);
        float h = hash(float2(j, 2.7)), tilt = frac(h * 17.3) - 0.5;
        float4 one = broadLeaf(p, root, turn + blow + tilt * 0.46, leaf[j * 6 + 3] * min(wide / 1.70, 1.15) * (0.82 + 0.36 * h),
            leaf[j * 6 + 4] * (1 - 0.55 * tilt), leaf[j * 6 + 5],
            lerp(hex(0x02151e), hex(0x126444), lit), lerp(hex(0x108066), hex(0xc0e757), lit), lerp(0.004, 0.001, deep));
        one.rgb *= lerp(float3(0.62, 0.80, 1.16), float3(1.35, 1.12, 0.67), h);
        one.rgb = lerp(hex(0x092e47), one.rgb, 0.55 + 0.45 * deep);
        color *= 1 - 0.34 * one.w;
        color = lerp(color, one.rgb, one.w);
    }
    // Where it was pressed a shady bush unfolds and parts, somebody looks out of the dark, blinks, and it closes again.
    [branch] if (marks[0].z < 5) {
        [loop] for (int m = 15; m >= 0; m--) {
            float age = marks[m].z;
            float2 at = marks[m].xy, off = (p - at) / 1.3;
            [branch] if (age < 5 && p.y > at.y && abs(p.x - at.x) < 0.05) { // the liana it hangs from
                float up_ = p.y - at.y, sway = 0.016 * sin(up_ * 11 + m) * saturate(up_ * 5) + 0.004 * sin(time * 0.7 + up_ * 4);
                float down = (1 - exp(-age * 9)) * (1 - smoothstep(4.2, 4.8, age));
                float line_ = smoothstep(0.0016, -0.0006, abs(p.x - at.x - sway) - 0.0035) * step(1.05 - p.y, (1.05 - at.y) * down);
                color = lerp(color, lerp(hex(0x02151e), hex(0x0d4a36), saturate(0.5 + (p.x - at.x - sway) * 140)), line_);
            }
            [branch] if (age < 5 && dot(off, off) < 0.05) {
                float grow = (1 - (1 + 12 * age) * exp(-12 * age)) * (1 - smoothstep(4.2, 4.9, age));
                [loop] for (int n = 0; n < m; n++) { // it folds away when a new one unfolds on the same spot
                    if (distance(marks[n].xy, at) < 0.22) grow *= 1 - smoothstep(0.0, 0.4, marks[n].z);
                }
                float apart = smoothstep(0.15, 0.75, age) * (1 - smoothstep(3.6, 4.3, age));
                float open = smoothstep(0.55, 0.85, age) * (1 - smoothstep(3.35, 3.6, age))
                    * smoothstep(0.02, 0.10, abs(age - 1.75)) * smoothstep(0.02, 0.10, abs(age - 2.75)) * smoothstep(0.02, 0.10, abs(age - 2.98));
                // A ring of large leaves in shade behind, then the dark and the eyes, then the leaves that part.
                [loop] for (int j = 0; j < 20 && grow > 0.01; j++) {
                    bool front = j >= 9;
                    [branch] if (j == 9) {
                        color = lerp(color, float3(0.0012, 0.0060, 0.0065), smoothstep(0.100, 0.055, length(off * float2(0.82, 1.1))) * grow);
                        float2 gaze = clamp((pointer - at) * 0.05, -0.007, 0.007);
                        float2 e = turned(float2(abs(off.x) - 0.036, off.y - 0.004), -0.16); // they slant a little
                        float lid = 0.0165 * open * (1 - e.x * e.x / (0.025 * 0.025)) - abs(e.y);
                        float eye_ = smoothstep(-0.0010, 0.0010, lid) * step(0.001, open) * step(abs(e.x), 0.025);
                        float2 iris = float2(abs(off.x) - 0.036 - gaze.x * sign(off.x), off.y - 0.004 - gaze.y);
                        float3 amber = lerp(hex(0xfff06a), hex(0xd87a08), saturate(length(iris) / 0.022));
                        amber *= 1.35 - 0.9 * smoothstep(0.0, 0.008, e.y); // shaded under the upper lid
                        amber = lerp(amber, 0.001, smoothstep(0.0010, -0.0004, length(iris * float2(2.8, 0.95)) - 0.0115));
                        amber += 1.4 * smoothstep(0.0036, 0.0022, length(iris - float2(-0.0062, 0.0050)));
                        color += hex(0xc8a018) * exp(-dot(e * float2(1, 1.7), e * float2(1, 1.7)) * 1500) * 0.16 * open;
                        color = lerp(color, amber, eye_);
                    }
                    int i = front ? j - 9 : j;
                    float h = hash(float2(j, 4.4)), turn = (i + 0.6 * h) / (front ? 11.0 : 9.0) * 2 * PI + (front ? (1 - apart) * 0.9 : (1 - grow) * -0.6);
                    float2 way = float2(sin(turn), cos(turn));
                    float2 root = way * float2(1.15, 1) * (front ? lerp(-0.012, 0.050 + 0.012 * hash(float2(j, 8)), apart) : 0.030);
                    float sunny = saturate(0.35 + 0.45 * way.y) * (0.5 + h) * (front ? 1 : 0.45);
                    float4 one = broadLeaf(off, root, turn + 0.25 * (h - 0.5) + 0.03 * sin(time * 0.8 + j),
                        (front ? 0.090 + 0.050 * hash(float2(j, 3)) : 0.135 + 0.050 * hash(float2(j, 3))) * grow,
                        (front ? 0.026 : 0.036) * grow * (0.85 + 0.3 * h), (j % 2 ? 0.25 : -0.25),
                        lerp(hex(0x02151e), hex(0x0d4a36), sunny), lerp(hex(0x0a5248), hex(0x7cba4c), sunny), 0.001);
                    one.w *= smoothstep(0.0, 0.25, grow);
                    color *= 1 - 0.30 * one.w;
                    color = lerp(color, one.rgb, one.w);
                }
            }
        }
    }
    return color + hex(0xfff6b8) * exp(-near_ * near_ * 7) * 0.09;
}

/// Trees in a row on a shore: round crowns and spruces in the colours of autumn. Gives how much of one is here, and its colour.
float4 autumnTrees(float2 p, float shore, float size_, float seed) {
    float4 found = 0;
    for (int i = -1; i <= 1; i++) {
        float id = floor(p.x / size_) + i, h = hash(float2(id, seed)), g = hash(float2(id, seed + 5));
        float2 foot = float2((id + 0.5 + 0.8 * (g - 0.5)) * size_, shore - 0.012), q = (p - foot) / size_;
        bool spruce_ = h > 0.60;
        float high = spruce_ ? 2.2 + 1.6 * g : 1.5 + 0.9 * g, d, sunny;
        float fine = noise(q * 8 + id * 7) - 0.5, finer = noise(q * 21 + id * 3) - 0.5;
        if (spruce_) { // branches in tiers that hang down a little at their ends
            float tier = frac((high - q.y) * 2.7 + abs(q.x) * 0.9);
            d = (high - q.y) * 0.21 * (0.62 + 0.50 * tier) + 0.10 * finer - abs(q.x);
            d = min(d, high - q.y);
            sunny = 0.55 + 0.75 * smoothstep(-0.5, 0.5, q.x / max((high - q.y) * 0.22, 0.05)) * (0.6 + 0.4 * tier) + 0.5 * finer;
        } else { // several round heaps make one crown
            d = -1; sunny = 0.5;
            for (int b = 0; b < 4; b++) {
                float2 at = float2((hash(float2(id, b + 11)) - 0.5) * 0.75, high * (0.42 + 0.17 * b)), o = q - at;
                float r = 0.50 - 0.07 * b + 0.12 * hash(float2(id, b + 21)), one = r - length(o * float2(1, 0.92)) + 0.20 * fine + 0.14 * finer;
                if (one > d) { d = one; sunny = 0.66 + 0.62 * smoothstep(-0.7, 0.8, dot(o / r, float2(0.62, 0.78))) + 0.45 * finer + 0.25 * fine; }
            }
        }
        float here = saturate(d * size_ * size.y * 0.8 + 0.5) * step(-0.3, q.y);
        float3 leaf = spruce_ ? lerp(hex(0x1c4742), hex(0x35604a), g) : frac(g * 7) < 0.30 ? hex(0xd2451c) : frac(g * 7) < 0.56 ? hex(0xee8f20) : frac(g * 7) < 0.82 ? hex(0xf4c23e) : hex(0x9c2c22);
        found = lerp(found, float4(leaf * sunny, 1), here);
    }
    return found;
}

/// What lies above the water in the autumn valley.
float3 autumnShore(float2 p, float wide) {
    float x = p.x / wide, line_ = 0.36;
    float3 color = lerp(hex(0xffe3bd), hex(0x6fa8d8), smoothstep(line_, 1.0, p.y));
    color += hex(0xffd79a) * exp(-length((p - float2(wide * 0.72, 0.60)) * float2(1, 1.6)) * 3.0) * 0.55;
    float wisp = smoothstep(0.48, 0.75, clouds(float2(p.x * 1.4 - time * 0.004, p.y * 6), 5)) * smoothstep(0.55, 0.8, p.y);
    color = lerp(color, hex(0xfff3e4), wisp * 0.55);
    color = behindClock(color, p - float2(wide * 0.08, 0), wide, 0.845, 0.22, hex(0xfff6ea), 0.94);
    for (int i = 0; i < 3; i++) { // mountains with snow on them, and air in between
        float k = i / 2.0, at = p.x * (1.3 + 0.7 * k) + i * 7.7;
        float top = line_ + 0.30 - 0.11 * i + (0.24 - 0.05 * i) * (clouds(float2(at, i * 3), 5) - 0.5) + 0.13 * exp(-pow((x - 0.30 - 0.32 * i) / 0.17, 2)) * (1 - 0.5 * k);
        float d = top - p.y, face = clouds(float2(at * 5 + p.y * 3, p.y * 9), 4) - clouds(float2(at * 5 + p.y * 3 + 0.25, p.y * 9), 4);
        float3 rock = lerp(hex(0x8fa6c4), hex(0x4f6a7c), k) * (1 + 1.6 * face);
        if (i == 0) rock = lerp(rock, hex(0xfdf6ee) * (0.86 + 1.1 * face), smoothstep(0.085, 0.02, d + 0.14 * (clouds(float2(at * 6, p.y * 12), 3) - 0.5)));
        rock = lerp(rock, hex(0xffe6c8), 0.62 * smoothstep(0.02, 0.30, d) * (1 - 0.35 * k));
        color = lerp(color, rock, crisp(d));
    }
    for (int r = 0; r < 6; r++) {
        float k = r / 5.0, size_ = 0.018 + 0.0085 * r;
        float shore = line_ + 0.125 - 0.0245 * r + (0.12 - 0.018 * r) * pow(abs(x - 0.52) * 1.75, 1.6) + 0.012 * sin(x * 13 + r * 2);
        color = lerp(color, lerp(hex(0xc87a3a), hex(0x7a3a1c), k), crisp(shore - p.y));
        float4 tree = autumnTrees(p, shore, size_, r * 3.1 + 1);
        color = lerp(color, lerp(tree.rgb, hex(0xf6d2b4), 0.46 * (1 - k)), tree.a);
    }
    return color;
}

// Stones in the lake. A press drops one; after a drag one is skipped on the way the hand went.
static const float SKIP_AT[5] = { 0.20, 0.52, 0.78, 0.99, 1.15 }, SKIP_FAR[5] = { 0, 0.40, 0.68, 0.85, 0.94 };
static const float SKIP_HIGH[5] = { 0, 0.085, 0.052, 0.030, 0.015 }, SKIP_SIZE[5] = { 1.0, 0.85, 0.68, 0.52, 0.90 };

/// The stone skipped after drag `k`: where it first meets the water (xy), and the way it goes from there (zw), as long as it gets.
/// `age` is the seconds since the hand let it go, -1 if it has not.
float4 skipped(int k, out float age, out float high) {
    float4 m = marks[k];
    float2 end = m.xy;
    age = 99;
    high = 0;
    float newer = k > 0 ? marks[k - 1].z : -1;
    [loop] for (int i = 16; i < 64; i++) {
        float4 d = marks[i];
        if (d.z < age && d.z > newer && d.z <= m.z) {
            age = d.z;
            end = d.xy;
        }
    }
    if (k == 0 && freed <= m.z) {
        age = freed;
        end = freed_at;
    }
    float2 way = (end - m.xy) * float2(1, 0.35);
    if (m.w < 1.5 || (k == 0 && held > 0.5) || age > 10 || length(end - m.xy) < 0.03) age = -1;
    float2 first = float2(end.x, min(end.y, 0.29));
    high = end.y - first.y + 0.05;
    return float4(first, normalize(way + float2(1e-4, 0)) * clamp(length(end - m.xy) * 2.2, 0.35, 0.85));
}

/// Where the stone of press `m` comes down (xy), and how long it falls (z).
float3 dropped(float4 m) {
    float y = m.y < 0.32 ? m.y : 0.29 - 0.17 * saturate(m.y - 0.36);
    return float3(m.x, y, sqrt(max(m.y - y, 0.045) / 1.5));
}

/// The rings that one touch of the water leaves close by: how far the surface is tipped at `p`.
float ripple(float2 p, float2 at, float age, float size_) {
    if (age < 0 || age > 4.5) return 0;
    float r = length((p - at) * float2(1, 2.5)), front = (0.035 + 0.145 * sqrt(age)) * (0.35 + 0.65 * size_), in_ = front - r;
    if (in_ < -0.010 || in_ > 0.16) return 0;
    return sin(in_ * 175) * exp(-in_ * 17) * smoothstep(-0.010, 0.009, in_) * 1.35 * size_ * exp(-age * 0.62) * smoothstep(4.5, 2.8, age) * smoothstep(0.0, 0.06, age);
}

float ripples(float2 p) {
    float sum = 0;
    [loop] for (int k = 0; k < 16; k++) {
        float4 m = marks[k];
        if (m.z >= 12) continue;
        float3 fall = dropped(m);
        sum += ripple(p, fall.xy, m.z - fall.z, 1);
        if (m.w < 1.5) continue;
        float age, high;
        float4 stone = skipped(k, age, high);
        [loop] for (int h = 0; h < 5; h++) sum += ripple(p, stone.xy + stone.zw * SKIP_FAR[h], age - SKIP_AT[h], SKIP_SIZE[h]);
    }
    return sum;
}

/// A dark flat stone in the air at `at`, over water at `water`, and its picture in the lake.
float3 pebble(float3 color, float2 p, float2 at, float water, float spin, float size_) {
    float2 o = turned(p - at, spin) / size_;
    float body = smoothstep(1.15, 0.85, length(o * float2(0.8, 1.45)));
    color = lerp(color, lerp(hex(0x2a2630), hex(0xb8a79c), saturate(o.y * 0.7 + 0.2)), body);
    float2 below = turned(float2(p.x, 2 * water - p.y) - at, spin) / size_;
    return lerp(color, hex(0x1d2430), smoothstep(1.2, 0.8, length(below * float2(0.8, 1.45))) * step(p.y, water) * 0.55);
}

/// What flies up where it goes in: drops, and a spout in the middle.
float3 plunge(float3 color, float2 p, float2 at, float age, float size_, float seed) {
    if (age < 0 || age > 0.95) return color;
    size_ *= 1.75;
    float2 d = p - at;
    if (abs(d.x) > 0.11 * size_ || d.y > 0.14 * size_ || d.y < -0.06 * size_) return color;
    float3 white = hex(0xfff6e8) * 1.25;
    float spout = size_ * 0.062 * sin(PI * saturate(age / 0.48));
    float thin = size_ * 0.0045 * (1 - 0.6 * saturate(d.y / max(spout, 1e-4)));
    color = lerp(color, white, smoothstep(thin, thin * 0.4, abs(d.x)) * step(0, d.y) * smoothstep(spout, spout * 0.7, d.y) * step(0.001, spout));
    color = lerp(color, white, smoothstep(1.0, 0.3, length(d / (size_ * float2(0.030, 0.008)))) * smoothstep(0.7, 0.0, age) * 0.85);
    for (int j = 0; j < 14; j++) {
        float h = hash(float2(j, seed)), g = hash(float2(j, seed + 7));
        float2 v = float2((h - 0.5) * 0.24, 0.20 + 0.24 * g) * size_;
        float2 drop = v * age - float2(0, 0.75 * age * age);
        float r = size_ * (0.0028 + 0.0030 * frac(h * 9.1));
        if (drop.y < 0) continue;
        color = lerp(color, white, smoothstep(r, r * 0.45, length((d - drop) * float2(1, 0.75))));
        color = lerp(color, white, smoothstep(r, r * 0.3, length(float2(d.x, -d.y) - drop)) * 0.45);
    }
    return color;
}

/// Everything above the water that the stones do.
float3 stones(float3 color, float2 p) {
    [loop] for (int k = 15; k >= 0; k--) {
        float4 m = marks[k];
        if (m.z >= 12) continue;
        float3 fall = dropped(m);
        if (m.z < fall.z) {
            float2 at = float2(fall.x, max(m.y, fall.y + 0.045) - 1.5 * m.z * m.z);
            color = pebble(color, p, at, fall.y, m.z * 9 + k, 0.019);
        }
        color = plunge(color, p, fall.xy, m.z - fall.z, 1, floor(m.x * 91) + 3);
        if (m.w < 1.5) continue;
        float age, high;
        float4 stone = skipped(k, age, high);
        if (age < 0) continue;
        [loop] for (int h = 0; h < 5; h++) {
            float2 to = stone.xy + stone.zw * SKIP_FAR[h];
            color = plunge(color, p, to, age - SKIP_AT[h], SKIP_SIZE[h], floor(m.x * 91) + h * 13);
            float before = h ? SKIP_AT[max(h, 1) - 1] : 0, u = (age - before) / (SKIP_AT[h] - before);
            if (u < 0 || u >= 1) continue;
            float2 from = stone.xy + stone.zw * SKIP_FAR[max(h, 1) - 1];
            float2 at = lerp(from, to, u);
            float water = at.y;
            at.y += h ? SKIP_HIGH[h] * 4 * u * (1 - u) : high * (1 - u * u);
            color = pebble(color, p, at, water, age * 14, 0.021);
        }
    }
    return color;
}

/// An autumn morning by a lake that is as still as a mirror. Leaves fall, and blow away from the pointer.
float3 autumn(float2 p, float wide) {
    const float SHORE = 0.36;
    float stirs = saturate(flow.z) * 0.010 * sin(p.y * 160 - time * 3);
    float3 color;
    if (p.y > SHORE) {
        color = autumnShore(p, wide);
    } else {
        float deep = SHORE - p.y;
        float wave = (noise(float2(p.x * 9 + time * 0.05, p.y * 90 - time * 0.22)) - 0.5) * (0.004 + 0.030 * deep) + stirs;
        float tipped = 0;
        [branch] if (marks[0].z < 12) tipped = clamp(ripples(p), -1.2, 1.2);
        color = autumnShore(float2(p.x + wave * 0.6 + tipped * 0.004, SHORE + deep * 1.02 + wave + tipped * 0.036), wide);
        color = lerp(color * float3(0.80, 0.86, 0.92), hex(0x1c3f54), 0.18 + 0.55 * smoothstep(0.05, 0.40, deep));
        color += hex(0xfff0d8) * pow(noise(float2(p.x * 24, p.y * 260 - time * 0.4)), 12) * 0.5;
        [branch] if (tipped != 0) color = lerp(color * (1 + 0.45 * min(tipped, 0)), hex(0xfff0dc), saturate(tipped) * 0.6);
    }
    // Mist that drifts over the water.
    float mist = exp(-pow((p.y - SHORE - 0.02) / 0.055, 2)) * smoothstep(0.32, 0.68, clouds(float2(p.x * 2.2 - time * 0.018, p.y * 7 + time * 0.01), 5));
    color = lerp(color, hex(0xfff0dc), mist * 0.75 * (1 - 0.8 * saturate(flow.z)));
    for (int i = 0; i < 16; i++) {
        float h = hash(float2(i, 3.3)), g = hash(float2(i, 8.1)), fall = frac(h + time * (0.020 + 0.016 * g));
        float2 at = float2(wide * frac(g * 5.1 + 0.16 * sin(time * 0.3 + i) + time * 0.012), 1.06 - 1.12 * fall);
        float2 away = at - pointer;
        at += normalize(away + 1e-4) * 0.16 * exp(-dot(away, away) * 26) * alive;
        float2 q = turned(p - at, time * (0.6 + g) + i) / (0.010 + 0.012 * h);
        q.y /= 0.35 + 0.65 * abs(sin(time * (0.8 + h) + i * 2)); // it turns in the air
        float d = 1 - length(q * float2(1.9, 1)) - 0.25 * abs(q.x);
        color = lerp(color, lerp(hex(0xe0531c), hex(0xf8c03a), g) * (0.85 + 0.3 * q.y), saturate(d * 6));
    }
    [branch] if (marks[0].z < 12) color = stones(color, p);
    return color;
}

/// How high the mountain stands out at a place on its side: sharp ridges that run downwards.
float crag(float2 q) {
    float2 w = q + 0.35 * float2(clouds(q * 1.3, 3), clouds(q * 1.3 + 7, 3));
    return ridged(w * float2(1.0, 0.85)) * 0.75 + 0.25 * ridged(w * float2(2.3, 1.9) + 3.1);
}

// The summits of the three ranges: how far across, how high above the range, and how steep.
static const float TOPS[27] = { 0.40, 0.46, 2.9,  0.60, 0.20, 5.0,  0.10, 0.16, 4.2,   0.90, 0.30, 4.2,  0.70, 0.12, 7.0,  0.14, 0.13, 5.0,   0.08, 0.22, 4.6,  0.36, 0.08, 8.0,  0.99, 0.12, 5.5 };

/// How high range `i` stands at `at.x` (x), and where the summit of that side of it is (y, across the screen from 0 to 1).
float2 ridgeAt(int i, float2 at, float wide) {
    float x = at.x / wide, top = 0.30 - 0.085 * i, summit = 0, weights = 1e-4;
    for (int j = 0; j < 3; j++) {
        float away_ = abs(x - TOPS[(i * 3 + j) * 3] + 0.020 * (noise(float2(at.y * 14, i + j)) - 0.5)) * TOPS[(i * 3 + j) * 3 + 2];
        float height = 0.30 - 0.085 * i + TOPS[(i * 3 + j) * 3 + 1] * exp(-away_ * (0.85 + 0.35 * away_));
        float w = exp((height - 0.6) * 60);
        summit += TOPS[(i * 3 + j) * 3] * w;
        weights += w;
        top = max(top, height);
    }
    return float2(top + 0.10 * (ridged(float2(at.x * (1.15 + 0.75 * i) * 2.2 + i * 11.3 + 2.4, i * 2.0)) - 0.62), summit / weights);
}

/// Powder snow that a press shakes loose: it runs down the face in billows, spreads and settles.
float3 slides(float3 color, float2 p, float wide) {
    [loop] for (int k = 15; k >= 0; k--) {
        float4 m = marks[k];
        float a = m.z;
        if (a >= 8 || abs(p.x - m.x) > 0.66) continue;
        // On the nearest range that the press hit; from a press on the sky or the clouds, on the ridge there.
        float2 ridge0 = ridgeAt(0, m.xy, wide), ridge1 = ridgeAt(1, m.xy, wide), ridge2 = ridgeAt(2, m.xy, wide);
        int on = m.y < ridge2.x ? 2 : m.y < ridge1.x ? 1 : 0;
        bool low = m.y < 0.25 || (on == 0 && m.y >= ridge0.x);
        if (low) on = ridge0.x >= max(ridge1.x, ridge2.x) ? 0 : ridge1.x >= ridge2.x ? 1 : 2;
        float2 ridge = on == 2 ? ridge2 : on == 1 ? ridge1 : ridge0;
        float2 from = float2(m.x, low ? ridge.x - 0.015 : min(m.y, ridge.x - 0.012));
        float way = m.x / wide > ridge.y ? 1 : -1; // away from the summit, which is down
        float run = 0.44 * (1 - exp(-a * a * 0.6)) + 0.03 * smoothstep(0.0, 0.15, a) + 0.012 * a, size_ = 1 - 0.18 * on * step(1.5, on);
        float2 down = normalize(float2(way * 0.72, -0.70));
        if (distance(p, from + down * run * 0.5) > run * 0.6 + 0.24) continue;
        // Nearer ranges hide it.
        float seen = 1;
        if (on < 2) seen *= 1 - crisp(ridgeAt(2, p, wide).x - p.y);
        if (on < 1) seen *= 1 - crisp(ridgeAt(1, p, wide).x - p.y);
        float2 to = p - from;
        float along = dot(to, down), aside = dot(to, float2(-down.y, down.x));
        // Where the slab broke off there is a shadow, and a furrow where it went.
        float rough = clouds(p * 70, 3) - 0.5;
        float left = smoothstep(8.0, 4.0, a) * smoothstep(0.0, 0.25, a) * seen;
        float furrow = smoothstep(0.017, 0.004, abs(aside + rough * 0.014 + 0.006 * sin(along * 38))) * smoothstep(-0.004, 0.012, along) * smoothstep(run, run * 0.6, along);
        float crown_ = smoothstep(0.006, 0.0015, abs(along + 0.004 + rough * 0.012 + 3 * aside * aside)) * smoothstep(0.075, 0.020, abs(aside));
        color = lerp(color, color * float3(0.55, 0.62, 0.85), saturate(furrow * 0.45 + crown_ * 0.55) * left);
        if (a >= 5) continue;
        // The billows: the biggest and thickest in front.
        float2 q = p + (float2(clouds(p * 34 - down * a * 1.6 + k, 3), clouds(p * 34 - down * a * 1.6 + 9, 3)) - 0.44) * 0.050;
        float body = 0, toward = 0, shade = 0;
        for (int j = 0; j < 12; j++) {
            float f = j / 11.0, h = hash(float2(j, floor(m.x * 83) + 5)), g = hash(float2(j, floor(m.y * 77) + 11));
            float r = (0.022 + 0.030 * f * smoothstep(0.0, 0.7, a) + 0.014 * a * (0.3 + f)) * (0.7 + 0.6 * h) * size_;
            float2 c = from + down * run * (0.06 + 0.94 * pow(f, 0.75)) + float2(-down.y, down.x) * (g - 0.5) * r * 1.7 + float2(0, r * 0.35);
            float thick = (0.45 + 0.55 * f) * smoothstep(0.0, 0.07, a) * smoothstep(4.6 - 1.6 * h, 1.2 + f, a);
            float one = smoothstep(1.15, 0.35, length(q - c) / r) * thick;
            shade = lerp(shade, saturate(0.45 + 0.90 * dot((q - c) / r, float2(0.45, 0.72))), saturate(one * 1.8));
            body = body + one * (1 - body);
        }
        float3 powder = lerp(hex(0x5f70b4), hex(0xf1f4ff), saturate(shade + (clouds(q * 70, 3) - 0.47) * 0.8));
        color = lerp(color, powder, saturate(body * 1.05) * seen);
        // Grains that fly ahead and catch the moon.
        float2 grain = (p - down * run * 0.12) * 330, cell = floor(grain);
        float tip = exp(-dot(to - down * run * 1.08, to - down * run * 1.08) / (0.0009 + 0.002 * a));
        color += step(0.90, hash(cell + k)) * smoothstep(0.45, 0.2, length(frac(grain) - 0.5)) * tip * smoothstep(0.0, 0.1, a) * smoothstep(3.0, 1.0, a) * seen * 1.1;
    }
    return color;
}

/// Snow on high peaks in the blue hour, under the moon, above a sea of clouds.
float3 peaks(float2 p, float wide) {
    float x = p.x / wide;
    float2 moon = float2(wide * 0.76, 0.82), m = p - moon;
    float3 color = lerp(hex(0x7f98d8), hex(0x0a1333), smoothstep(0.34, 1.0, p.y));
    color = lerp(color, hex(0xf4b4c4), 0.62 * exp(-pow((p.y - 0.40) / 0.15, 2)));
    color += (stars(p) + 0.7 * stars(p * 1.9 + 4)) * smoothstep(0.62, 0.90, p.y) * smoothstep(0.06, 0.22, length(m)) * 0.9; // none shine in the moon's glare
    color += hex(0xdfe8ff) * (exp(-length(m) * 6) * 0.22 + exp(-length(m) * 24) * 0.16);
    float disc = crisp(0.034 - length(m));
    [branch] if (length(m) < 0.037) color = lerp(color, moonFace(turned(m / 0.034, -0.5), 0.034), disc); // it leans, as a moon does that has just risen
    color = behindClock(color, p, wide, 0.80, 0.26, hex(0xf4f7ff), 0.93);
    // Three ranges. Each has its tops, and stands in the clouds that lie in front of it.
    for (int i = 0; i < 3; i++) {
        float k = i / 2.0, f = 1.15 + 0.75 * i, seed = i * 11.3 + 2.4, top = 0.30 - 0.085 * i;
        // Which top a place belongs to, blended softly: a hard choice leaves straight seams where two sides meet.
        float summit = 0, weights = 1e-4;
        for (int j = 0; j < 3; j++) {
            float away_ = abs(x - TOPS[(i * 3 + j) * 3] + 0.020 * (noise(float2(p.y * 14, i + j)) - 0.5)) * TOPS[(i * 3 + j) * 3 + 2];
            float height = 0.30 - 0.085 * i + TOPS[(i * 3 + j) * 3 + 1] * exp(-away_ * (0.85 + 0.35 * away_));
            float w = exp((height - 0.6) * 60);
            summit += TOPS[(i * 3 + j) * 3] * w;
            weights += w;
            top = max(top, height);
        }
        summit /= weights;
        top += 0.10 * (ridged(float2(p.x * f * 2.2 + seed, i * 2.0)) - 0.62);
        float d = top - p.y;
        // Ridges run down from the tops, and catch the light of the moon on one side.
        float2 q = float2(p.x * f * 2.3 + seed - 1.6 * d * clamp((x - summit) * 8, -1, 1), (p.y + d * 0.35) * f * 2.2);
        const float e = 0.030;
        float here = crag(q), light_ = saturate(0.46 + (here - crag(q + float2(e, e * 0.6))) * 8.5);
        light_ = lerp(light_, saturate(0.5 + (clouds(q * 5, 3) - clouds(q * 5 + float2(0.14, 0.08), 3)) * 4), 0.25);
        float ridge = x - summit + d * (0.18 + 0.44 * (here - 0.5));
        float moonlit = smoothstep(-0.012, 0.012, ridge);
        light_ = saturate(light_ * 0.76 + 0.46 * moonlit - 0.12 - 0.18 * k);
        float3 snow = lerp(hex(0x26396e), hex(0xf4f7ff), smoothstep(0.10, 0.92, light_));
        snow = lerp(snow, snow * float3(1.35, 0.98, 1.02), 0.55 * exp(-max(d, 0) * 7)); // the last light on the tops
        float3 stone = lerp(hex(0x141c3c), hex(0x5a688f), light_);
        float bare = smoothstep(0.30, 0.56, here + 0.56 * (clouds(q * 7, 4) - 0.5) + 0.48 * d + 0.20 * k) * (0.68 + 0.30 * k);
        float3 side = lerp(snow, stone, bare);
        side = lerp(side, lerp(hex(0xa9b4e0), hex(0x2c3a70), k), 0.17 * (1 - k) + 0.04 + 0.36 * smoothstep(0.10, 0.45, d)); // air between
        color = lerp(color, side, crisp(d));
        // The sea of clouds in front of it: heaps with light on their backs, farther ones flatter.
        for (int l = 0; l < 3; l++) {
            float z = i * 3 + l, level = 0.40 - 0.044 * z, drift = time * (0.006 + 0.0022 * z), big = 1.7 + 0.16 * (8 - z) * 0.5;
            float2 c = float2(p.x * big * 1.5 - drift + z * 3.7, p.y * big * 3.6 + z * 1.9);
            float heap = clouds(c, 5), above_ = clouds(c + float2(0.05, 0.16), 5);
            float body = level + 0.15 * (heap - 0.5) + 0.030 * sin(p.x * 3 + z) - p.y;
            float here_ = smoothstep(-0.012, 0.045, body) * (0.97 - 0.03 * (2 - l));
            float lit = saturate(0.55 + (heap - above_) * 2.2 - body * 2.4 - 0.04 * z);
            float3 cloud = lerp(hex(0x2a3868), hex(0xe8ebff), smoothstep(0.08, 0.80, lit));
            cloud *= 1 - 0.22 * smoothstep(0.0, 0.10, body); // deeper in, the heaps are in their own shade
            cloud = lerp(cloud, hex(0xf6b9c6), 0.42 * smoothstep(0.22, 0.42, p.y) * smoothstep(0.2, 0.8, lit)); // pink from the sky
            color = lerp(color, cloud, here_);
        }
    }
    [branch] if (marks[0].z < 8) color = slides(color, p, wide);
    return color;
}

/// The soft light behind the balls of glass.
float3 glowAt(float2 p, float wide) {
    float t = time * 0.05;
    float3 color = lerp(hex(0x2a1a78), hex(0x0a0c34), smoothstep(0.0, 1.0, p.y));
    const uint c[5] = { 0xff5f9e, 0x3f8cff, 0xffa05a, 0x8a4dff, 0x34d6d0 };
    for (int i = 0; i < 5; i++) {
        float2 at = float2(wide * (0.12 + 0.19 * i + 0.07 * sin(t * 1.7 + i * 2.1)), 0.5 + 0.34 * sin(t * 1.3 + i * 1.9 + 0.8));
        float2 d = (p - at) * float2(1.0, 1.25);
        color = lerp(color, hex(c[i]), 0.88 * exp(-dot(d, d) * 7.0));
    }
    return color;
}

/// Balls of clear glass in front of soft light, which they turn upside down. The largest leans towards the pointer.
/// A press knocks those near it away, and they swing back.
float3 glassOrbs(float2 p, float wide) {
    float3 color = glowAt(p, wide);
    for (int i = 0; i < 7; i++) {
        float h = hash(float2(i, 2.7)), r = i == 6 ? 0.235 : 0.055 + 0.105 * h;
        float2 at = i == 6 ? float2(wide * 0.47, 0.50) : float2(wide * (0.09 + 0.145 * i + 0.02 * sin(i * 4.0)), i % 2 ? 0.24 + 0.10 * h : 0.76 - 0.12 * h);
        at += 0.016 * float2(sin(time * 0.21 + i * 2.3), cos(time * 0.26 + i * 1.7));
        if (i == 6) at += (pointer - at) * 0.10 * alive;
        float2 knock = 0, speed = 0;
        float away = 0; // how far a ball that was pressed right on has gone into the distance
        float beat = 9 - 14 * r; // the heavy ones swing slower, and less far
        // (Only where the ball or its shadow can reach, which saves most of the work.)
        [branch] if (marks[0].z < 6 && distance(p, at) < r + 0.4) [loop] for (int k = 0; k < 16 && marks[k].z < 6; k++) {
            float2 from = at - marks[k].xy;
            float age = marks[k].z, near_ = exp(-dot(from, from) * 7), fade = exp(-1.1 * age) * smoothstep(6.0, 4.5, age);
            float2 way = from / (length(from) + 0.035) * near_ * fade * 0.060 / sqrt(r);
            knock += way * sin(beat * age);
            speed += way * cos(beat * age);
            away += exp(-dot(from, from) / (r * r)) * fade * sin(beat * age);
        }
        at += knock * min(1, 0.2 / max(length(knock), 1e-5));
        r *= 1 - 0.24 * clamp(away, -0.7, 1);
        float2 q = (p - at) / r;
        float off = dot(q, q);
        color *= 1 - 0.30 * exp(-max(length(p - at + float2(-0.02, 0.05)) - r, 0) * 20) * step(1, off); // its shadow
        if (off < 1.05) {
            float z = sqrt(saturate(1 - off)), edge_ = pow(1 - z, 2.6);
            float2 bent = at - q * r * (1.9 - 0.9 * z) * 1.5; // upside down, and more so near the edge
            float3 seen = glowAt(bent, wide) * float3(1.05, 1.08, 1.12) + 0.02;
            seen = lerp(seen, glowAt(at + q * 0.9, wide) * 1.6 + 0.12, edge_ * 0.75);
            seen *= 1 - 0.35 * smoothstep(0.55, 0.95, length(q)) * (0.5 - 0.5 * q.y);
            float2 lamp = q - float2(-0.42, 0.52) + clamp(speed * 1.6, -0.3, 0.3); // the glint lags behind
            seen += exp(-dot(lamp, lamp) * 30) * 1.1 + exp(-pow(length(q - float2(0.10, -0.14)) - 0.80, 2) * 260) * saturate(dot(q, float2(0.55, -0.75))) * 0.9;
            seen += smoothstep(0.90, 1.0, length(q)) * (0.16 + 0.34 * saturate(q.y));
            color = lerp(color, seen, crisp((1 - length(q)) * r));
        }
    }
    return color;
}

// ---------- scenes painted again from photographs of the real thing ----------

/// A row of spruces standing on y = 0, up to `size_` high: how much of a point they cover.
float pines(float2 p, float size_, float seed) {
    float most = 0;
    [branch] if (p.y > size_ * 1.06 || p.y < -size_ * 0.2) return 0;
    for (int l = 0; l < 2; l++) {
        float w = size_ * (0.24 + 0.15 * l), c = floor(p.x / w);
        for (int n = -1; n <= 1; n++) {
            float id = c + n, h = hash(float2(id, seed + l * 7.3)), g = hash(float2(id, seed + 3.1 + l * 7.3));
            float high = size_ * (0.42 + 0.60 * h * lerp(h, 1, 0.3)), t = p.y / high;
            float x = abs(p.x - (id + 0.5 + 0.6 * (g - 0.5)) * w) / high;
            float tiers = 8 + 5 * g, bough = frac(t * tiers + g + x * 2.2); // the boughs hang, and each is broadest at its end
            float half_ = (1 - t) * (0.060 + 0.150 * (1 - bough) * (0.75 + 0.5 * noise(float2(floor(t * tiers + g + x * 2.2), id)))) + 0.0035;
            half_ *= 0.82 + 0.40 * noise(float2(p.x / high * 70 + id, t * 46));
            most = max(most, smoothstep(0.0011, -0.0011, (x - half_) * high) * step(t, 1));
        }
    }
    return most;
}

/// High mountains. x is how far under the ridge a point is, y the light on its side and z how bare the rock is there.
float3 alps(float2 p, float base, float high, float f, float seed, float2 light_) {
    float x = p.x * f + seed, e = 0.04;
    float2 tops = float2(1 - abs(2 * noise(float2(x, seed)) - 1), 1 - abs(2 * noise(float2(x * 2.17 + 5, seed)) - 1));
    float2 beside = float2(1 - abs(2 * noise(float2(x + e, seed)) - 1), 1 - abs(2 * noise(float2(x * 2.17 + 5 + e * 2.17, seed)) - 1));
    float d = base + high * (0.62 * tops.x * tops.x + 0.34 * tops.y + 0.30 * (ridged(float2(x * 3.1, seed)) - 0.45)) - p.y;
    float steep = clamp(dot(beside - tops, float2(0.62, 0.34)) / e, -1.6, 1.6); // ridges run down from the tops to both sides
    [branch] if (d < -0.004) return float3(d, 0, 0); // the sky
    float2 q = float2(x * 2.4 + steep * d * f * 1.5, (p.y + d * 0.15) * f * 3.4 + seed);
    float here = crag(q), lit = saturate(0.46 + (here - crag(q + light_ * 0.034)) * 8.5);
    lit = lerp(lit, saturate(0.5 + (clouds(q * 5, 3) - clouds(q * 5 + light_ * 0.15, 3)) * 4), 0.25);
    return float3(d, lit, smoothstep(0.46, 0.76, here + 0.35 * (clouds(q * 4, 4) - 0.5) + 0.22 * d));
}

// ---------- Norrsken ----------

/// The northern lights: curtains that hang in folds, green at the hem and rose where they are thinnest.
float3 nightSky(float2 p, bool showStars) {
    float3 color = lerp(hex(0x10344a), hex(0x050a1e), smoothstep(0.22, 0.95, p.y));
    if (showStars) color += (stars(p) + 0.6 * stars(p * 1.7 + 5)) * float3(0.75, 0.85, 1.0) * smoothstep(0.30, 0.6, p.y);
    for (int k = 0; k < 3; k++) {
        float slow = time * 0.022, bend = clouds(float2(p.x * 0.95 + k * 7.3, slow + k), 3);
        float base = 0.40 + 0.13 * k + (0.13 - 0.03 * k) * sin(p.x * (1.9 - 0.3 * k) + k * 2.4 + slow * 1.3) + 0.50 * (bend - 0.45);
        float above = p.y - base, reach = 0.10 + 0.26 * noise(float2(p.x * 2.2 + k * 11, time * 0.05));
        // A press: light climbs the curtain from its hem, its rays shoot higher, and the cloth of it swings.
        float flare = 0;
        [branch] if (marks[0].z < 8) {
            float swing = 0;
            [loop] for (int n = 0; n < 16; n++) {
                float4 m = marks[n];
                float dx = p.x - m.x;
                if (m.z >= 8 || abs(dx) > 0.45) continue;
                float near_ = exp(-dx * dx * 34), t = m.z - max(above, 0) * 1.5 - k * 0.14;
                flare += near_ * (bump(t, 0.17, 0.30) + 0.55 * bump(t, 0.4, 1.1));
                swing += near_ * sin(m.z * 8 - above * 9 + dx * 9) * exp(-m.z * 1.1) * smoothstep(0, 0.15, m.z);
            }
            flare = min(flare, 1.4);
            reach *= 1 + 0.9 * flare;
            bend += 0.015 * swing;
        }
        float fold = noise(float2(p.x * 13 + bend * 26, slow * 3 + k * 5)), fine = noise(float2(p.x * 62 + bend * 70, time * 0.16 + k * 9));
        float body = above > 0 ? exp(-above / reach) * (1 - exp(-above * 60)) + 0.35 * exp(-above * 26) : 0.35 * exp(above / 0.020);
        float present = smoothstep(0.30, 0.80, noise(float2(p.x * 1.25 - time * 0.02 + k * 4.7, time * 0.028)));
        present = saturate(present + 0.55 * alive * exp(-pow((p.x - pointer.x) * 5, 2)) + flow.z * 0.8); // the light gathers above the pointer
        float3 tint = lerp(float3(0.10, 1.05, 0.50), float3(0.08, 0.62, 0.70), smoothstep(0.02, 0.16, above));
        tint = lerp(tint, float3(0.62, 0.16, 0.72), smoothstep(0.10, 0.34, above));
        color += body * (0.22 + 0.60 * fold + 0.38 * fine * fold) * present * tint * (1.05 - 0.24 * k);
        [branch] if (flare > 0.001) {
            float ray = smoothstep(0.35, 0.85, fine) * (0.5 + fold);
            float3 bright = lerp(float3(0.30, 1.15, 0.62), float3(0.75, 0.22, 0.85), smoothstep(0.08, 0.38, above));
            color += flare * body * (0.16 + 1.15 * ray) * bright * (1.05 - 0.24 * k);
            color += flare * exp(-pow((above - 0.006) / 0.011, 2)) * (0.4 + fine) * float3(0.75, 0.14, 0.40); // the rose fringe under a lively hem
            present = saturate(present + flare);
        }
        color += exp(-abs(above) * 4.5) * present * float3(0.012, 0.085, 0.060);
    }
    return color;
}

float3 aurora(float2 p) {
    const float shore = 0.215;
    float wide = size.x / size.y, depth = shore - p.y;
    float2 q = p;
    if (depth > 0) {
        q.y = shore + depth * 1.9;
        q.x += (noise(float2(p.x * 7, depth * 190 / (1 + depth * 7) - time * 0.35)) - 0.5) * (0.004 + depth * 0.09);
    }
    float3 color = nightSky(q, true);
    float3 sky = nightSky(float2(q.x, 0.52), false) * 0.55 + hex(0x1b4a55) * 0.5; // the light that falls on the snow
    for (int i = 0; i < 2; i++) {
        float aside = abs(q.x / wide - 0.56) * 2; // low in the middle, where the lake goes on
        float3 m = alps(q, shore + 0.02 - 0.03 * i, (i ? 0.17 : 0.27) * (0.45 + 0.75 * aside), i ? 1.9 : 1.35, i ? 8.6 : 3.4, float2(0.5, 1));
        float3 snow = lerp(hex(0x0d2438), sky * 1.15 + hex(0x6fa8b0) * 0.30, smoothstep(0.15, 0.95, m.y));
        float3 side = lerp(snow, hex(0x07121f), m.z * (0.55 + 0.20 * i));
        side = lerp(side, hex(0x17424f), (0.34 - 0.20 * i) * smoothstep(0.02, 0.22, m.x)); // air between
        color = lerp(color, side, smoothstep(-0.0012, 0.0012, m.x));
    }
    float bank = shore + 0.012 * noise(float2(q.x * 3, 2)) + 0.026 * smoothstep(0.35, 1.0, abs(q.x / wide - 0.56) * 2);
    color = lerp(color, hex(0x2d6c70), 0.45 * exp(-pow((q.y - bank - 0.012) / 0.020, 2)) * noise(float2(q.x * 2.2 - time * 0.02, 4))); // mist on the water
    float wood = max(pines(float2(q.x + 3, q.y - bank + 0.055 * (1 - smoothstep(0.05, 0.9, abs(q.x / wide - 0.56) * 2))), 0.098, 2.0), step(q.y, bank));
    color = lerp(color, hex(0x030a10), wood);
    if (depth > 0) {
        color = color * lerp(0.82, 0.50, saturate(depth * 5)) + hex(0x0b2c38) * 0.16;
        color += hex(0x8fe8c8) * 0.16 * exp(-depth * 260); // the thin line where the ice begins
    }
    return color;
}

// ---------- Horisont ----------

/// How many hours the hand has wound the day forward. Dragged sideways, the sun keeps pace with it.
float wound(float wide) {
    float perUnit = 12 / (0.72 * wide), shift = 0;
    [branch] if (alive > 0 && (held > 0.5 || min(marks[0].z, freed) < 30)) {
        float4 m = marks[0];
        shift = held > 0.5 ? (pointer.x - m.x) * smoothstep(0, 0.25, m.z) : freed > m.z ? 0 : (freed_at.x - spot.x) * exp(-1.2 * freed);
        shift += earlierDrags(30, 0, 1.2).x; // those before this one go on gliding home
        shift *= perUnit;
        // A tap calls the sun a little way towards it.
        float sun = wide * (0.14 + 0.72 * frac((sin((hour - 6) / 12 * PI) < -0.08 ? hour + 6 : hour - 6) / 24) * 2);
        [loop] for (int t = 0; t < 16; t++) shift += clamp((marks[t].x - sun) * perUnit, -4, 4) * 0.45 * bump(marks[t].z, 0.5, 1.6);
    }
    return shift;
}

/// Blue ridges behind each other, with mist between them, at the hour that it is.
float3 horizon(float2 p, float wide) {
    float shift = wound(wide);
    float now_ = hour + shift, later = time + shift * 9;
    float2 wheel = p + float2(shift * 0.012, 0); // the stars go by with the hours, and the clouds too
    float height = sin((now_ - 6) / 12 * PI), day = smoothstep(-0.12, 0.45, height), dusk_ = exp(-height * height * 14);
    float3 top = lerp(hex(0x060b22), hex(0x3f86cf), day), low = lerp(hex(0x22345c), hex(0xd3e8f2), day);
    top = lerp(top, hex(0x3c3a7c), dusk_ * 0.85);
    low = lerp(low, hex(0xffb072), dusk_ * 0.95);
    float3 middle = lerp(lerp(low, top, 0.5), hex(0xe07a86), dusk_ * 0.85);
    float up = saturate((p.y - 0.42) / 0.58);
    float3 sky = lerp(lerp(low, middle, smoothstep(0.0, 0.45, up)), top, smoothstep(0.25, 1.0, up));
    sky += (stars(wheel) + 0.5 * stars(wheel * 1.8 + 3)) * (1 - day) * (1 - dusk_ * 0.75) * smoothstep(0.45, 0.7, p.y);
    bool night = height < -0.08;
    float along = frac((night ? now_ + 6 : now_ - 6) / 24) * 2;
    float2 sun = float2(wide * (0.14 + 0.72 * along), 0.53 + 0.36 * abs(height));
    // While the hours are wound, sun and moon change places out of sight behind the ridges.
    float gone = saturate(abs(shift)) * (1 - smoothstep(0.02, 0.17, abs(height + 0.08)));
    sun.y -= 0.30 * gone;
    float wash = (night ? 0.10 : 0.36) * (1 - gone), core = (night ? 0.14 : 0.42) * (1 - gone), haze = (night ? 0.08 : 0.30) * (1 - gone);
    float away = length(p - sun);
    float3 shine = night ? hex(0xdde6ff) : lerp(hex(0xfff6de), hex(0xffe2a0), dusk_);
    // Thin clouds, lit from below when the sun is low.
    float strip = clouds(float2(p.x * 1.1 + later * 0.005, p.y * 6.5), 6), wisp = clouds(float2(p.x * 3.1 + later * 0.007, p.y * 15 + strip * 3), 5);
    float veil = smoothstep(0.44, 0.74, strip * 0.72 + wisp * 0.34) * smoothstep(0.52, 0.72, p.y);
    float3 lit = lerp(lerp(low, hex(0xffffff), 0.45 * day), hex(0xff9a78), dusk_ * 0.8) * lerp(0.35, 1, max(day, dusk_));
    float3 color = lerp(sky, lit, veil * 0.62);
    color += shine * (exp(-away * 3.4) * wash + exp(-away * 13) * core);
    color = lerp(color, night ? moonFace((p - sun) / 0.0328, 0.0328) : shine * 1.25, smoothstep(0.0335, 0.0320, away));
    float3 nearest = lerp(hex(0x04070f), hex(0x12313a), day);
    nearest = lerp(nearest, hex(0x1c1330), dusk_ * 0.8);
    color = behindClock(color, p, wide, 0.66, 0.29, hex(0xffffff), 0.93);
    for (int i = 0; i < 7; i++) {
        float k = i / 6.0, x = p.x * lerp(0.9, 1.9, k) + i * 13.7 + time * lerp(0.0004, 0.0030, k) + alive * (pointer.x - wide / 2) * 0.05 * k;
        float ridge = 0.500 - 0.074 * i + lerp(0.24, 0.26, k) * (clouds(float2(x, i * 3.1), 3) - 0.44) + 0.035 * (ridged(float2(x * 3.2, i * 5.0)) - 0.6) * (1 - 0.6 * k);
        float below = ridge - p.y;
        float3 rock = lerp(lerp(low, middle, 0.55) * 0.94, nearest, pow(k, 0.72));
        rock = lerp(rock, shine * 0.9, haze * exp(-abs(p.x - sun.x) * 2.2) * (1 - k) * (1 - k)); // the air towards the sun is bright
        float roll = clouds(float2(p.x * 1.6 + time * 0.012 + i * 5, p.y * 6 + i), 4);
        float mist = smoothstep(0.015, 0.16, below) * (0.35 + 0.95 * smoothstep(0.30, 0.65, roll));
        rock = lerp(rock, lerp(low, middle, 0.20 + 0.4 * k), saturate(mist * (1 - k * 0.92)) * 0.80);
        float wood = i > 3 ? pines(float2(x / lerp(0.9, 1.9, k), p.y - ridge + 0.004), 0.018 * (i - 3) * (i - 3) * 0.75 + 0.012, i * 2.7) : 0;
        color = lerp(color, rock, max(smoothstep(-0.0012, 0.0012, below), wood));
    }
    return color;
}

// ---------- Skogen ----------

/// Where a press lets the sun through: the place it lands on, and how strongly, for those that are still open.
float3 opening(int k) {
    float age = marks[k].z;
    return float3(marks[k].x, min(marks[k].y, 0.52), alive * smoothstep(0, 0.45, age) * smoothstep(8, 4.5, age));
}

/// The first sun over a forest of spruces, with the mist still lying between the ridges.
float3 forest(float2 p, float wide) {
    float shift = alive * (pointer.x - wide / 2);
    float2 sun = float2(wide * 0.36, 0.80);
    float away = length((p - sun) * float2(0.9, 1.1));
    float3 color = lerp(hex(0xffd9a0), hex(0x5d93b4), smoothstep(0.45, 1.05, p.y));
    float strip = clouds(float2(p.x * 1.3 + time * 0.004, p.y * 6), 5);
    color = lerp(color, hex(0xfff0d4), smoothstep(0.46, 0.72, strip) * 0.45 * smoothstep(0.5, 0.75, p.y));
    color += hex(0xffe6a8) * (exp(-away * 2.4) * 0.55 + exp(-away * 10) * 0.8);
    for (int i = 0; i < 7; i++) {
        float k = i / 6.0, far = 1 - k, x = p.x + shift * 0.009 * i + i * 7.1;
        float ground = 0.585 - 0.118 * i + (0.24 - 0.10 * k) * (clouds(float2(x * (0.9 + 0.12 * i), i), 2) - 0.36);
        float3 tone_ = lerp(hex(0x9fc0bb), hex(0x04141a), pow(k, 0.50));
        tone_ = lerp(tone_, hex(0xffd79a), exp(-away * (1.5 + 2.2 * k)) * lerp(0.72, 0.10, k));
        float tall = lerp(0.060, 0.46, pow(k, 1.5)), sway = 0.004 * k * sin(time * 0.6 + x * 3) * saturate((p.y - ground) / tall);
        float shape = max(smoothstep(0.002, -0.002, p.y - ground), pines(float2(x + sway, p.y - ground + tall * 0.06), tall, i * 3.1 + 1));
        color = lerp(color, tone_ * (1 - 0.35 * k * smoothstep(0.0, 0.25, ground - p.y)), shape);
        // The crowns that stand in a shaft of sun turn to gold, brightest on the side towards it.
        float lit = 0;
        [branch] if (alive > 0 && marks[0].z < 8) {
            [loop] for (int m = 0; m < 16; m++) {
                [branch] if (marks[m].z >= 8 || abs(p.x - marks[m].x) > 0.4) continue;
                float3 o = opening(m);
                float deep = i - clamp((0.62 - o.y) / 0.118, 0.5, 5.6);
                float2 d = (p - o.xy - float2(0, 0.015)) / float2(0.125, 0.105);
                lit = max(lit, o.z * exp(-dot(d, d) - deep * deep * 0.45));
            }
        }
        [branch] if (lit > 0.01) {
            float edge = shape * saturate(1 - pines(float2(x + sway - 0.0035 - 0.004 * k, p.y - ground + tall * 0.06 + 0.002), tall, i * 3.1 + 1)) * step(ground + 0.002, p.y);
            float3 gilt = lerp(color * 1.25 + hex(0xffc25a) * 0.20, hex(0xfff0b8), edge * 0.85);
            color = lerp(color, gilt, saturate(lit * 1.25) * lerp(0.25, 1, shape));
        }
        // Mist that lies between the rows and moves.
        float bank = clouds(float2(x * 1.3 - time * (0.010 + 0.004 * i), p.y * 3.4 + i + time * 0.006), 4);
        float lies = smoothstep(0.10, -0.12, p.y - ground - 0.02 * i) * smoothstep(0.26, 0.62, bank);
        lies = saturate(lies * (1 - flow.z * 1.2) * (1 - alive * 0.6 * exp(-dot(p - pointer, p - pointer) * 70))); // it parts where the pointer is
        color = lerp(color, lerp(hex(0x8fb8bd), hex(0xffe9bc), saturate(exp(-away * 1.5) * 1.1)), lies * lerp(0.16, 0.84, far) * (1 - 0.6 * lit));
        color += hex(0xffd98a) * lit * lies * 0.35;
        // The shaft itself hangs in the air where it lands, so the rows nearer to us stand in front of it.
        [branch] if (alive > 0 && marks[0].z < 8) {
            [loop] for (int m = 0; m < 16; m++) {
                [branch] if (marks[m].z >= 8) continue;
                float3 o = opening(m);
                if (i != (int)round(clamp((0.62 - o.y) / 0.118, 0.5, 5.6))) continue;
                // It comes from the sun's side, high up, and widens on its way down.
                float2 way = normalize(float2((o.x - sun.x) * 0.55 + 0.10, -0.75)), rel = p - o.xy;
                float along = dot(rel, way), across = way.x * rel.y - way.y * rel.x;
                float wide_ = 0.050 + 0.035 * saturate(1 + along / 0.9);
                [branch] if (abs(across) > wide_ * 1.6 || along > 0.12 || along < -1.15) continue;
                float u = across / wide_, fall = smoothstep(-1.05 * smoothstep(0, 0.4, marks[m].z) - 0.01, -0.94 * smoothstep(0, 0.4, marks[m].z), along);
                float rays = 0.55 + 0.75 * noise(float2(u * 3.1 + m * 7, time * 0.35)) * (0.5 + noise(float2(u * 8, time * 0.2 + m)));
                float body = exp(-u * u * u * u * 0.8) * rays * smoothstep(0.10, -0.06, along) * smoothstep(-1.15, -0.35, along);
                float ahead = -along; // distance above the landing place
                float front = smoothstep(0, 0.12, 1.2 * smoothstep(0, 0.45, marks[m].z) - (1.1 - ahead));
                float a = body * front * o.z;
                color = lerp(color, hex(0xfff0c4) * 1.15, saturate(a * 0.55));
                // Dust and pollen that shows only where the light is.
                float2 g = float2(across, along + time * 0.012) * 70, cell = floor(g);
                float2 off = frac(g) - 0.5 - (float2(hash(cell + 3), hash(cell + 9)) - 0.5) * 0.6;
                float twinkle = 0.5 + 0.5 * sin(time * 3 + hash(cell) * 40);
                color += hex(0xfff6d0) * step(0.80, hash(cell + 5)) * exp(-dot(off, off) * 38) * twinkle * saturate(a * 1.6) * 0.9;
            }
        }
    }
    // Light that falls between the trees.
    float2 d = p - sun - float2(0, 0.06);
    float angle = atan2(d.x, -d.y);
    float beams = noise(float2(angle * 9 + time * 0.03, 3)) * noise(float2(angle * 23 - time * 0.04, 8));
    color += smoothstep(0.16, 0.66, beams) * hex(0xffe0a0) * exp(-length(d) * 1.9) * smoothstep(0.03, 0.22, length(d)) * 0.42;
    // Birds far away, and dust in the light.
    for (int b = 0; b < 7; b++) {
        float seed = hash(float2(b, 3)), go = frac(time * 0.011 + 0.1 + 0.03 * seed);
        float2 at = float2(go * (wide + 0.4) - 0.2 - 0.030 * abs(b - 3) - 0.01 * seed, 0.86 + 0.015 * (b - 3) + 0.02 * sin(time * 0.3 + go * 9));
        float2 q = (p - at) / 0.0085;
        float wing = abs(q.y - abs(q.x) * (0.55 * sin(time * 5 + b * 1.7)) + q.x * q.x * 0.25) - 0.11 * (1 - abs(q.x));
        color = lerp(color, hex(0x3b5564), smoothstep(0.10, -0.05, wing) * step(abs(q.x), 1) * 0.85);
    }
    for (int m = 0; m < 20; m++) {
        float seed = hash(float2(m, 5)), other = hash(float2(m, 12));
        float2 q = p - float2(wide * frac(seed + time * 0.003 * (other + 0.3)), 0.12 + 0.62 * other + 0.03 * sin(time * 0.35 + m));
        color += exp(-dot(q, q) * 60000) * (0.5 + 0.5 * sin(time * (0.7 + seed) + m)) * hex(0xffe6a0) * 0.5;
    }
    return color;
}

// ---------- Eldflugor ----------

/// A glade at night: trunks in the mist, the moon behind them, and fireflies between.
float3 fireflies(float2 p, float wide) {
    float2 moon = float2(wide * 0.478, 0.76), to = p - moon;
    float round_ = exp(-length(to * float2(0.85, 1)) * 2.3), shift = alive * (pointer.x - wide / 2);
    float3 color = lerp(hex(0x0a2c36), hex(0x8fd4bb), round_) + (stars(p * 1.2) * 0.5) * (1 - round_);
    color = lerp(color, float3(1.0, 1.03, 0.92) * moonFace(to / 0.0578, 0.0578), smoothstep(0.0585, 0.0570, length(to))) + hex(0xe6ffe6) * exp(-length(to) * 10) * 0.25;
    for (int i = 0; i < 6; i++) {
        float k = i / 5.0, w = lerp(0.075, 0.50, k * k), x = p.x + shift * 0.016 * i + i * 5.37;
        float ground = 0.235 - 0.034 * i + 0.07 * (clouds(float2(x * 2.2, i), 3) - 0.45);
        ground += lerp(0.012, 0.050, k) * noise(float2(x * lerp(60, 24, k), i + 3)) * noise(float2(x * lerp(19, 7, k), i)); // ferns and brush
        float most = smoothstep(0.0015, -0.0015, p.y - ground);
        for (int n = -1; n <= 1; n++) {
            float id = floor(x / w) + n, h = hash(float2(id, i + 2)), g = hash(float2(id, i + 17));
            float up = p.y - 0.18, at = (id + 0.5 + 0.75 * (g - 0.5)) * w + (h - 0.5) * 0.16 * up + 0.010 * k * sin(p.y * 7 + h * 30);
            float half_ = lerp(0.0045, 0.044, k * k) * (0.60 + 0.85 * h) * (1 - 0.22 * up + 0.9 * exp(-max(up, 0) * 22));
            most = max(most, smoothstep(0.0013, -0.0013, abs(x - at) - half_ * (0.92 + 0.16 * noise(float2(p.y * 30, id)))));
            [branch] if (p.y < 0.44 || abs(x - at) > w * 0.64) continue;
            for (int b = 0; b < 3; b++) { // boughs
                float y = 0.50 + 0.15 * b + 0.12 * hash(float2(id, b + i * 5)), s = (b + (g > 0.5)) % 2 ? 1 : -1, out_ = (x - at) * s;
                float bow = p.y - y - out_ * (0.45 + 0.5 * h) - 0.02 * sin(out_ * 26 + id);
                most = max(most, smoothstep(0.0013, -0.0013, abs(bow) - half_ * 0.30 * (1 - out_ / (w * 0.62))) * step(0, out_) * step(out_, w * 0.62));
            }
        }
        float leaf = clouds(float2(x, p.y) * lerp(11, 5.5, k) + i * 9, 5), edge = abs(p.x / wide - 0.50) * 1.1;
        most = max(most, smoothstep(0.53, 0.56, leaf + (p.y - 1.02) * 0.95 + (0.10 + 0.34 * k) * edge)); // the crowns close over the glade
        float3 tone_ = lerp(lerp(hex(0x1d5a5c), hex(0x8ccfae), round_ * 0.85), hex(0x020709), pow(k, 0.52));
        color = lerp(color, tone_, most);
        float mist = clouds(float2(x * 1.3 - time * 0.012, p.y * 3 + i * 3), 4);
        color = lerp(color, lerp(hex(0x1f5f63), hex(0xa6e0c0), round_), (1 - k) * 0.55 * smoothstep(0.28, 0.62, mist) * exp(-pow((p.y - 0.28) / 0.22, 2)));
    }
    float angle = atan2(to.x, -to.y);
    color += hex(0xb8f0d0) * pow(noise(float2(angle * 8 + 4, time * 0.04)), 3) * exp(-length(to) * 2.6) * 0.55 * smoothstep(0.05, 0.2, length(to));
    float glow = 0;
    float3 sparks = 0;
    // While the button is held they crowd into the hand, more the longer it is held. Let go, they scatter.
    bool let_go = held < 0.5 && freed <= marks[0].z;
    float tight = alive * smoothstep(0, 0.6, let_go ? marks[0].z - freed : marks[0].z) * (let_go ? exp(-freed * 8) : held);
    float3 scares[3]; // where from, and how long ago
    float calm = 1;
    for (int k = 0; k < 3; k++) {
        scares[k] = marks[k].xyz;
        if (k == 0 && let_go) scares[k] = float3(freed_at, freed);
        if (k == 0 && held > 0.5) scares[k].z = 99;
        if (k == 1 && held > 0.5 && freed < marks[1].z) scares[k] = float3(freed_at, freed); // the one before, still known by its release
        calm = min(calm, 1 - 0.85 * smoothstep(0, 0.3, scares[k].z) * exp(-scares[k].z * 0.7) * step(scares[k].z, 14));
    }
    for (int b = 0; b < 40; b++) {
        float seed = hash(float2(b, 3)), other = hash(float2(b, 11));
        float t = time * (0.05 + 0.05 * seed) + seed * 90;
        float2 at = float2(wide * (0.5 + 0.52 * sin(t * 1.1 + other * 17)), 0.23 + 0.22 * other + 0.14 * sin(t * 1.9 + seed * 31));
        at += 0.018 * float2(sin(time * 0.9 + b), cos(time * 1.2 + b * 2));
        // Those nearby come and circle around the pointer, and a click scares them away.
        float2 near_ = pointer - at;
        float drawn = alive * exp(-dot(near_, near_) * lerp(7, 0.7, tight)) * lerp(0.86 * calm, 0.98, tight), turn = time * (0.5 + seed + 1.6 * tight) + b;
        at = lerp(at, pointer + float2(cos(turn), sin(turn * 1.3)) * lerp(0.035 + 0.075 * other, 0.006 + 0.050 * other * other, tight), drawn);
        float2 home = at, trail = 0;
        float fright = 0;
        [branch] if (alive > 0 && calm < 1) {
            [loop] for (int k = 0; k < 3; k++) {
                float age = scares[k].z;
                float2 off = home - scares[k].xy;
                [branch] if (age > 14 || dot(off, off) > 0.4) continue;
                float w = exp(-dot(off, off) * 13);
                // Each its own way out, a little more upwards than down, and slowly back.
                float2 way = normalize(off + 0.035 * float2(cos(b * 2.4), sin(b * 2.4)) + float2(0, 0.012)) * w * (0.16 + 0.26 * other);
                float gone = (1 - exp(-age * 7)) * exp(-age * 0.75), was = max(age - 0.055, 0);
                at += way * gone;
                trail += way * (gone - (1 - exp(-was * 7)) * exp(-was * 0.75));
                fright += w * exp(-age * 1.6) * saturate(age * 10);
            }
        }
        float blink = max(pow(0.5 + 0.5 * sin(time * (0.8 + 1.3 * other) + seed * 50), 2) * 0.85 + 0.15, max(drawn * 0.9, min(fright * 1.4, 1)));
        // One in flight leaves a short streak.
        float2 from_ = p - at;
        float back = saturate(-dot(from_, trail) / max(dot(trail, trail), 1e-7)) * (b < 6 ? 0.2 : 1);
        from_ += trail * back;
        blink *= 1 - 0.7 * back * saturate(length(trail) * 80);
        float d = length(from_), near = 0.4 + 0.9 * seed;
        if (b < 6) { // the ones closest to us are out of focus
            float r = 0.012 + 0.020 * other;
            sparks += blink * hex(0xffe27a) * smoothstep(r, r * 0.86, d) * (0.13 + 0.14 * smoothstep(r * 0.4, r, d));
        } else {
            sparks += blink * near * (float3(1.6, 1.30, 0.50) * exp(-d * d * 90000 / near) * 2.4 + float3(0.95, 0.80, 0.16) * exp(-d * 74 / near) * 0.40);
        }
        glow += blink * exp(-d * 11) * 0.020;
    }
    color += sparks + glow * float3(0.95, 0.85, 0.25);
    // Grass in front, lit by the swarm.
    for (int l = 0; l < 3; l++) {
        float many = 74 - l * 15, x = p.x * many + l * 37.7;
        for (int n = -1; n <= 1; n++) {
            float cell = floor(x) + n, seed = hash(float2(cell, l + 2));
            float tall = (0.060 + 0.100 * seed) * (1 + 0.25 * l) * (0.65 + 0.7 * noise(float2(cell * 0.09, l))), up = p.y / tall;
            float push = alive * exp(-pow((cell - l * 37.7) / many - pointer.x, 2) * 60) * smoothstep(0.35, 0.05, pointer.y);
            float lean = (seed - 0.5) * 1.9 + 0.55 * sin(time * 0.7 + cell * 0.21) + push * 1.6 * sign((cell - l * 37.7) / many - pointer.x);
            float reed = abs(x - cell - 0.5 - lean * up * up) - 0.19 * (1 - up);
            float3 green = lerp(hex(0x020707), hex(0x123a30), up * (1 - l * 0.28)) + (glow * float3(0.55, 0.62, 0.12) * 1.6 + hex(0x2a6a58) * round_ * 0.35) * up;
            color = lerp(color, green, up < 1 ? smoothstep(0.06, -0.06, reed) : 0);
        }
    }
    return color;
}

// ---------- Dalen ----------

/// A valley between steep walls of rock at dusk, with the last light on them and mist along the river.
/// The flocks that have been startled out of the spruces under each press. They beat up past the place that was
/// pressed and away up the valley, smaller and paler the farther they get.
float3 flocks(float3 color, float2 p, float wide, float2 sun) {
    float behind = dot(color, float3(0.3, 0.6, 0.1)); // before any bird is drawn over it
    [loop] for (int k = 15; k >= 0; k--) {
        float age = marks[k].z;
        [branch] if (age >= 7.5) continue;
        float2 m = marks[k].xy, from = float2(m.x, 0.15), over = float2(lerp(m.x, sun.x, 0.15), clamp(m.y + 0.04, 0.36, 0.90));
        for (int j = 0; j < 17; j++) {
            float h = hash(float2(j, m.x * 73 + 1)), g = hash(float2(m.y * 51, j + 5)), e = frac(h * 17 + g * 5);
            float t = age - (j ? 0.45 * e : 0);
            [branch] if (t <= 0) continue;
            float u = 1 - exp(-t * (0.34 + 0.08 * g));
            float2 at = lerp(lerp(from, over, u), lerp(over, sun + float2(0, 0.05), u), u);
            // Scattered as they break out, drawing together on the way.
            float loose = (1 - 0.7 * u) * smoothstep(0, 0.9, t);
            at += float2((h - 0.5) * 0.30, (g - 0.5) * 0.17) * loose + (1 - loose) * float2(h - 0.5, g - 0.5) * 0.03;
            at.x += (h - 0.5) * 0.10 * (1 - u);
            at += float2(sin(t * 2.3 + j), sin(t * 3.1 + j * 2)) * 0.008 * (1 - u);
            float size_ = lerp(0.043, 0.005, smoothstep(0, 0.95, u)) * (0.75 + 0.5 * e);
            [branch] if (any(abs(p - at) > size_ * 1.3)) continue;
            float2 q = turned(p - at, (h - 0.5) * 0.5) / size_;
            float x = abs(q.x), beat = sin(t * (13 + 5 * g) + j * 2.4);
            // Wings that bend at the wrist, over a small body.
            float line_ = beat * (0.75 * x - 0.30 * x * x) - 0.22 * x * x * (1 - abs(beat));
            float wing = max(abs(q.y - line_) - 0.17 * (1 - x * 0.85), x - 1);
            float body = (length(q / float2(0.14, 0.27)) - 1) * 0.14;
            float soft = 0.0011 / size_;
            // Dark against the sky; in front of the dark walls the last light catches them.
            float3 tone_ = lerp(hex(0x140a26), hex(0xa8628f), smoothstep(0.45, 0.97, u));
            tone_ = lerp(hex(0xffb3a6), tone_, smoothstep(0.05, 0.22, behind));
            color = lerp(color, tone_, smoothstep(soft, -soft, min(wing, body)) * smoothstep(7.5, 5, age));
        }
    }
    return color;
}

float3 valley(float2 p, float wide) {
    float2 sun = float2(wide * 0.54, 0.46);
    float3 color = lerp(hex(0xffb59c), hex(0x4a3f9c), smoothstep(0.42, 1.0, p.y));
    color = lerp(color, hex(0xf07fa6), 0.55 * exp(-pow((p.y - 0.62) / 0.14, 2)));
    float strip = clouds(float2(p.x * 1.2 + time * 0.004, p.y * 6.5), 6);
    color = lerp(color, hex(0xffc4b4), smoothstep(0.45, 0.72, strip) * 0.55 * smoothstep(0.52, 0.78, p.y));
    color += hex(0xffe2b0) * exp(-length((p - sun) * float2(0.8, 1.3)) * 3.4) * 0.60;
    color += stars(p) * smoothstep(0.80, 1.0, p.y) * 0.5;
    color = behindClock(color, p - float2(wide * 0.04, 0), wide, 0.77, 0.26, hex(0xfff3e6), 0.94);
    for (int i = 0; i < 6; i++) {
        float k = i / 5.0, x = p.x - wide * (0.54 + 0.05 * sin(i * 2.3)), side = x < 0 ? -1 : 1;
        float off = abs(x) + lerp(0.020, 0.050, k) * (ridged(float2(p.y * lerp(5.0, 2.6, k) + i * 3.3, side + i)) - 0.62);
        // Walls that rise steeply on both sides, and come closer layer by layer.
        float inner = lerp(0.10, 0.46, k) * (side < 0 ? 1.0 : 1.14), rise = saturate((off - inner) / lerp(0.30, 0.20, k));
        float top = lerp(0.40, 0.02, pow(k, 0.8)) + lerp(0.20, 0.86, k) * pow(smoothstep(0, 1, rise), 0.62) + 0.06 * off;
        top += lerp(0.07, 0.13, k) * (ridged(float2(p.x * lerp(3.4, 1.7, k) + i * 5.7, i * 2.0)) - 0.62) * (0.25 + 0.75 * rise);
        float d = top - p.y;
        float warm = exp(-length((p - sun) * float2(0.75, 0.8)) * 1.5);

        [branch] if (d > -0.004) {
            float2 q = float2(p.x * lerp(6.0, 3.4, k) + i * 9.1, p.y * lerp(6.2, 4.1, k) + d * 0.25); // cracks that run down
            float here = crag(q), lit = saturate(0.44 + (here - crag(q - float2(side * 0.030, -0.012))) * 8.0);
            lit = lerp(lit, saturate(0.5 + (clouds(q * 6, 3) - clouds(q * 6 - float2(side * 0.14, -0.05), 3)) * 4), 0.30);
            float3 stone = lerp(lerp(hex(0x5a4596), hex(0x160d33), pow(k, 0.7)), lerp(hex(0xffb9a8), hex(0xd0648c), k), smoothstep(0.30, 1.0, lit) * lerp(0.75, 0.42, k) * (0.35 + 0.9 * warm));
            stone = lerp(stone, hex(0xf59ab0), (1 - k) * (0.30 + 0.35 * warm)); // air between
            color = lerp(color, stone, smoothstep(-0.0014, 0.0014, d));
        }
        float roll = clouds(float2(p.x * 1.7 - time * 0.010 * (1 + k) + i * 4.1, p.y * 5 + i), 5);
        float level = lerp(0.44, 0.10, k), mist = smoothstep(0.10, -0.10, p.y - level - 0.14 * (roll - 0.45)) * smoothstep(0.25, 0.60, roll);
        color = lerp(color, lerp(hex(0x7a5cae), hex(0xffd2c4), warm * 1.25), mist * lerp(0.80, 0.34, k));
    }
    float low = 0.050 + 0.075 * pow(abs(p.x / wide - 0.52) * 2, 1.6) + 0.03 * noise(float2(p.x * 2.3, 6));
    // The tops they left are still swaying.
    float stir_ = 0;
    [branch] if (alive > 0 && marks[0].z < 45) {
        color = flocks(color, p, wide, sun);
        [loop] for (int k = 0; k < 16; k++) {
            float age = marks[k].z, off = (p.x - marks[k].x) / 0.12;
            [branch] if (age < 3) stir_ += exp(-off * off - age * 1.8) * sin(age * 14 + p.x * 40) * 0.010;
        }
    }
    float wood = max(pines(float2(p.x + 2 + stir_ * saturate((p.y - low) / 0.1), p.y - low), 0.135, 4.2), step(p.y, low));
    return lerp(color, lerp(hex(0x0d0722), hex(0x3a1f52), smoothstep(0.02, 0.20, p.y) * 0.5), wood);
}

// ---------- Regn ----------

/// The city behind the glass, out of focus: large discs of light, and their mirrors in the wet street.
float3 street(float2 p, float wide, float sharp) {
    float3 color = lerp(hex(0x2a1c48), hex(0x0a1434), smoothstep(0.15, 0.95, p.y));
    color += hex(0xd85a8a) * exp(-pow((p.y - 0.40) * 3.4, 2)) * 0.20 + hex(0x2f8cc8) * exp(-pow((p.y - 0.70) * 3.0, 2)) * 0.16;
    for (int b = 0; b < 44; b++) {
        float seed = hash(float2(b, 17)), other = hash(float2(b, 43)), third = hash(float2(b, 91));
        float2 at = float2(wide * frac(seed * 5.3 + b * 0.618), 0.36 + 0.62 * other * lerp(other, 1, 0.4));
        float size_ = 0.022 + 0.062 * third * third;
        float3 tint = seed < 0.34 ? hex(0xffa63c) : seed < 0.52 ? hex(0xffdca0) : seed < 0.70 ? hex(0x38c8ff) : seed < 0.88 ? hex(0xff3f86) : hex(0x46f0a4);
        if (b < 14) { // cars on the street, white ones towards us and red ones away
            float way = b % 2 ? 1 : -1;
            at = float2(frac(seed * 3 + way * time * (0.008 + 0.010 * other)) * (wide + 0.3) - 0.15, 0.20 + 0.11 * third);
            tint = b % 2 ? hex(0xff3326) : hex(0xfff0d0);
            size_ = 0.038 + 0.026 * other;
        }
        float d = length(p - at) / (size_ * lerp(1.15, 0.70, sharp));
        float disk = smoothstep(1.0, lerp(0.80, 0.90, sharp), d) * (0.42 + 0.58 * smoothstep(0.35, 0.95, d));
        color += tint * disk * (0.16 + 0.34 * hash(float2(b, 7))) * lerp(0.85, 1.6, sharp) + tint * exp(-d * 1.3) * 0.040;
        float2 m = (p - float2(at.x, 0.14 - (at.y - 0.2) * 0.20)) / float2(size_ * 0.8, 0.12); // its mirror
        color += tint * exp(-dot(m, m)) * 0.13;
    }
    return color;
}

float3 rain(float2 p, float wide) {
    const float e = 0.0011;
    float2 here = water(p, wide);
    float2 slope = float2(water(p + float2(e, 0), wide).x - here.x, water(p + float2(0, e), wide).x - here.x) / e;
    float drop = smoothstep(0.0004, 0.0022, here.x);
    // A drop is a small lens that shows the street upside down.
    float2 through = p + clamp(slope, -2.4, 2.4) * float2(0.20, 0.26) * drop;
    float sharp = max(drop, here.y * 0.85);
    float3 color = street(through, wide, sharp);
    float mist = (1 - sharp) * (0.55 + 0.35 * noise(p * 3 + 4));
    color = lerp(color, hex(0x44547e) * (0.35 + 0.5 * p.y) + color * 0.62, mist * 0.42);
    float3 normal = normalize(float3(-slope, 1.4));
    float steep = length(slope);
    color *= 1 - drop * 0.72 * smoothstep(0.5, 2.0, steep) * saturate(0.55 - normal.y * 0.8); // dark towards its top
    color += drop * smoothstep(0.3, 1.8, steep) * saturate(normal.y * -1.2) * hex(0xb8d4ff) * 0.10;
    color += drop * smoothstep(0.35, 1.7, steep) * saturate(-normal.y + 0.1) * hex(0xffd2b0) * 0.34; // and the light of the street in its lower edge
    color += drop * pow(saturate(dot(normal, normalize(float3(-0.45, 0.75, 0.55)))), 26) * hex(0xf4f8ff) * 0.95;
    float flash = alive * exp(-since * 5) * (0.6 + 0.4 * sin(since * 60)); // lightning where you click
    color += flash * float3(0.50, 0.58, 0.85) * (0.20 + 0.45 * exp(-length(p - spot) * 2.2));
    float2 edge = (p - float2(wide / 2, 0.5)) / float2(wide, 1);
    return color * (1.10 - 0.70 * dot(edge, edge));
}

// ---------- Regnvägen ----------

/// The last of the evening above the woods.
float3 dusk(float2 p, float2 far, float wide) {
    float up = p.y - far.y;
    float3 color = lerp(hex(0xffa264), hex(0x9a5a8e), smoothstep(0.0, 0.17, up));
    color = lerp(color, hex(0x2d3a78), smoothstep(0.10, 0.34, up));
    color = lerp(color, hex(0x0b1236), smoothstep(0.26, 0.60, up));
    float c = clouds(float2(p.x * 1.3 + time * 0.006, up * 6.5 + 3), 6);
    float3 lit = lerp(hex(0xff8f70), hex(0x4c4a86), smoothstep(0.04, 0.30, up));
    color = lerp(color, lit, smoothstep(0.44, 0.70, c) * 0.75);
    color += stars(p) * smoothstep(0.30, 0.50, up) * 0.6;
    float hill = far.y + 0.075 * ridged(float2(p.x * 1.7 + 3, 2)) * smoothstep(-0.2, 0.5, abs(p.x - far.x)) - 0.004;
    color = lerp(color, lerp(hex(0x6a4a7c), hex(0xff9a68), exp(-abs(p.x - far.x) * 5) * 0.7), smoothstep(0.0015, -0.0015, p.y - hill));
    float2 low = (p - far) * float2(0.8, 2.4);
    return color + hex(0xffb060) * exp(-dot(low, low) * 24) * 0.55;
}

/// The road with its trees and lamps. `wet` is 1 for what the road mirrors.
float3 roadside(float2 p, float2 far, float wide, float wet) {
    float3 color = dusk(p, far, wide);
    float drive = time * 0.22, off = abs(p.x - far.x);
    // The wood on both sides: a dark mass, with spruces one by one that come towards us.
    float2 wood = float2(log(max(off, 0.002)) + (p.x > far.x ? 3.1 : 9.4), (p.y - far.y) / max(off, 0.002) - 0.13 - 0.10 * noise(float2(log(max(off, 0.002)) * 2.2, p.x > far.x ? 1 : 2)));
    float mass = max(pines(wood, 0.26, 5), pines(wood + float2(0.07, 0.05), 0.20, 8));
    color = lerp(color, lerp(hex(0x8a5674), hex(0x191430), saturate(off * 1.5 + 0.12)), max(mass, step(wood.y, 0)));
    for (int t = 0; t < 34; t++) {
        float row = 16 - t / 2, step_ = floor(drive / 0.42), z = row * 0.42 + 0.55 - 0.42 * frac(drive / 0.42), side = t % 2 ? 1 : -1;
        float id = row + step_, h = hash(float2(id, side + 5)), g = hash(float2(id, side + 11));
        float2 foot = far + float2(side * (1.05 + 0.95 * g), -0.19) / z;
        float high = (0.62 + 0.62 * h) / z;
        float2 q = (p - foot) / high;
        [branch] if (abs(q.x) > 0.24 || q.y > 1.02 || q.y < -0.02) continue;
        float tiers = 10 + 5 * g, x = abs(q.x), a = q.y * tiers + g + x * 2.2, bough = frac(a);
        float half_ = (1 - q.y) * (0.060 + 0.150 * (1 - bough) * (0.75 + 0.5 * noise(float2(floor(a), id + side)))) + 0.0035;
        half_ *= 0.80 + 0.42 * noise(float2(q.x * 64 + id, q.y * 44));
        float3 tone_ = lerp(hex(0x03050b), lerp(hex(0x3a2c54), hex(0xb0627a), exp(-off * 6) * 0.7), 1 - exp(-max(z - 0.8, 0) * 0.13));
        color = lerp(color, tone_, smoothstep(0.0012, -0.0012, (x - half_) * high));
    }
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
        color += fade * float3(1.35, 0.78, 0.34) * (exp(-l * l * z * z * 900) * 2.6 + 0.0038 / (l * l * z + 0.010) / (1 + 0.5 * z) * 0.55);
    }
    return color;
}

/// The car that a press sends: it flashes its high beams far away, comes towards us and is past in a little over three seconds.
/// The light it gives, and in w how much of it falls on the rain.
float4 oncoming(float2 p, float2 far, float age, float lane) {
    float z = 0.30 + 13 * pow(saturate(1 - age / 3.3), 2); // how far off it still is
    float there = smoothstep(0.0, 0.06, age) * smoothstep(3.5, 3.2, age), flash = exp(-age * 3.5);
    float ripple = 0.55 + 0.9 * noise(float2(p.x * 60, p.y * 230 + time * 6));
    float3 tint = float3(1.10, 1.08, 1.0), sum = 0;
    float near = 0;
    for (int side = -1; side <= 1; side += 2) {
        float2 lamp = far + float2(lane + side * 0.075, -0.150) / z, d = p - lamp;
        float l = length(d), size_ = 0.0042 / z + 0.0022;
        // The bulb, its glare, and a thin star through the drops on the lens.
        float glare = 0.00022 / (l * l * (0.6 + z * 0.12) + 0.0005) * (0.35 + 0.65 / (1 + z * 0.25));
        sum += tint * (smoothstep(size_, size_ * 0.5, l) * 3 + exp(-l * l / (size_ * size_ * 5)) * 1.2 + glare);
        sum += tint * exp(-abs(d.y) * 520) * exp(-abs(d.x) * lerp(17, 7, 1 / (1 + z))) * (0.45 + flash);
        // Its long mirror in the wet road, broken by the ripples.
        float2 m = float2(d.x + (ripple - 1) * 0.006, p.y - (far.y - 0.235 / z));
        float under = step(p.y, far.y - 0.004) * smoothstep(0.0, 0.01, lamp.y - p.y);
        sum += tint * under * exp(-m.x * m.x / (size_ * size_ * 1.6)) * exp(-abs(m.y) * (2.2 + z * 2.5)) * ripple * 0.75;
        near += exp(-l * 5);
    }
    // The high beams as it comes over the rise.
    float2 at = p - (far + float2(lane, -0.150) / z);
    sum += tint * flash * (exp(-length(at * float2(0.55, 1.6)) * 14) * 1.3 + exp(-length(at) * 3.5) * 0.16);
    // What it lights of the road before it, and of the night as it goes by.
    float below = far.y - p.y;
    if (below > 0) {
        float road = 0.19 / max(below, 0.0015), across = (p.x - far.x) * road - lane, ahead = z - road;
        sum += tint * 0.16 * exp(-across * across * 14) * smoothstep(-0.05, 0.3, ahead) * exp(-ahead * 0.45) * ripple / (1 + road * 0.2);
    }
    float past = (age - 3.0) * 2.6;
    sum += tint * exp(-past * past) * exp(-length((p - float2(far.x - 0.75, 0.12)) * float2(0.9, 1.5)) * 2.6) * 0.22;
    return float4(sum * there, near * there);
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
        float tail = red ? smoothstep(at, at - 0.2, z) * exp(-max(at - z, 0) * 0.35 / (0.4 + at * 0.12)) : smoothstep(at, at + 0.2, z) * exp(-max(z - at, 0) * 0.35 / (0.4 + at * 0.12));
        tail *= step(p.y, far.y - 0.002);
        float3 tint = red ? float3(1.6, 0.10, 0.06) : float3(1.15, 1.10, 1.0);
        color += tint * tail * (exp(-d * d * z * z * 9000) * 1.5 + exp(-d * z * 16) * 0.16);
        float2 lamp = float2(far.x + lane / at, far.y - 0.155 / at);
        float l = length(p - lamp) * at;
        color += tint * (exp(-l * l * 1500) * 3 + 0.0012 / (l * l + 0.004) * 0.6) * smoothstep(0.35, 0.8, at);
    }
    // A car for each press.
    float shine = 0;
    [branch] if (alive > 0 && marks[0].z < 3.5) {
        [loop] for (int k = 0; k < 5; k++) {
            if (marks[k].z > 3.5) continue;
            float4 car = oncoming(p, far, marks[k].z, -0.24 - 0.14 * hash(marks[k].xy * 37));
            color += car.rgb;
            shine += car.w;
        }
    }
    // Rain in three depths, bright where the headlights catch it.
    for (int r = 0; r < 3; r++) {
        float2 q = turned(p, 0.10 + 0.02 * r) * float2(70 + 45 * r, 3.6 + 1.2 * r) + float2(r * 7.7, time * (7.5 - r * 1.2));
        float seed = hash(floor(q));
        float2 in_ = frac(q) - float2(0.5 + 0.6 * (seed - 0.5), 0.5);
        color += step(0.80, seed) * smoothstep(0.10, 0.0, abs(in_.x)) * smoothstep(0.5, 0.1, abs(in_.y)) * float3(0.55, 0.60, 0.75) * (0.11 - 0.025 * r) * (1 + 7 * min(shine, 1.2));
    }
    // Mist lies where the trees meet the ground, so there is no line there.
    color = lerp(color, float3(0.16, 0.085, 0.075) * (0.35 + 0.65 * exp(-abs(p.x - far.x) * 1.4)), exp(-abs(p.y - far.y) * 22) * 0.55);
    return color;
}

// ---------- stills: mountains, sand, lakes and clouds ----------

/// Mountains behind mountains, with air between them.
float3 mountains(float2 p, float wide, int n) {
    const uint c[40] = { // the top of the sky, its middle, the sky at the ground, the sun, the nearest mountain
        0x2b3a78, 0xd8708c, 0xffb07a, 0xfff0d0, 0x1a1230,  0x050a22, 0x1c3570, 0x5f86c4, 0xf4f2e2, 0x040714,  0x3c0a20, 0xd0343a, 0xff7c4a, 0xffe6a8, 0x1c0410,  0x5aa2d8, 0xb4d6ec, 0xf8ead8, 0xffffff, 0x16384c,
        0x0b3038, 0x2f8c84, 0x9ad8b0, 0xf6ffdc, 0x04161a,  0x33205f, 0xc25a9c, 0xffa8b4, 0xffeee0, 0x170b2c,  0x9fb0bd, 0xcdd7dd, 0xf0f2f2, 0xffffff, 0x27323a,  0x3a220e, 0xb8742c, 0xffc872, 0xfff4d0, 0x180d05 };
    float3 top = hex(c[n * 5]), middle = hex(c[n * 5 + 1]), low = hex(c[n * 5 + 2]), sun = hex(c[n * 5 + 3]), dark = hex(c[n * 5 + 4]);
    float up = saturate((p.y - 0.40) / 0.60);
    float3 color = lerp(lerp(low, middle, smoothstep(0.0, 0.50, up)), top, smoothstep(0.35, 1.0, up));
    float2 at = float2(wide * (0.28 + 0.44 * frac(n * 0.618)), 0.66 + 0.10 * frac(n * 0.37)), d = p - at;
    float big = 0.046 + 0.040 * frac(n * 0.73 + 0.2);
    if (n == 1 || n == 4) color += (stars(p) + 0.6 * stars(p * 1.8 + 2)) * smoothstep(0.55, 0.85, p.y);
    float strip = clouds(float2(p.x * 1.1 + n * 7, p.y * 6.5), 6), wisp = clouds(float2(p.x * 3.3 + n * 3, p.y * 16 + strip * 3), 5);
    float veil = smoothstep(0.43, 0.72, strip * 0.72 + wisp * 0.32) * smoothstep(0.45, 0.70, p.y);
    color = lerp(color, lerp(lerp(low, sun, 0.35), middle, 0.25 * up), veil * 0.60);
    color += sun * (exp(-length(d) * 4) * 0.24 + exp(-length(d) * 16) * 0.22);
    color = lerp(color, n == 1 || n == 4 ? moonFace(d / big, big) : sun * 1.1, crisp(big - length(d)) * (1 - 0.35 * veil));
    for (int l = 0; l < 6; l++) {
        float near = l / 5.0;
        float3 m = alps(p, lerp(0.47, -0.03, pow(near, 0.80)), lerp(0.22, 0.26, near), lerp(1.2, 1.9, near), l * 7.3 + n * 11.7, float2(clamp((p.x - at.x) * 3, -1, 1), 0.8));
        float3 air = lerp(low, middle, 0.35);
        float3 lit = lerp(air, lerp(low, sun, 0.45), 0.55), shade = lerp(lerp(air, top, 0.35), dark, pow(near, 0.55));
        float3 rock = lerp(shade, lerp(lit, lerp(dark, low, 0.30), near), smoothstep(0.25, 1.0, m.y) * lerp(0.70, 0.60, near));
        if (n == 3 || n == 6) rock = lerp(rock, lerp(shade, hex(0xffffff), 0.35 + 0.60 * m.y), (1 - m.z) * smoothstep(0.22, 0.02, m.x) * 0.85); // snow
        rock = lerp(rock, air, (1 - near) * 0.42);
        float roll = clouds(float2(p.x * 1.7 + l * 5, p.y * 6 + l + n), 5);
        rock = lerp(rock, lerp(low, sun, 0.18), smoothstep(0.03, 0.22, m.x) * smoothstep(0.26, 0.62, roll) * (1 - near) * 0.85); // mist in the valleys
        color = lerp(color, rock, crisp(m.x));
    }
    float ground = 0.045 + 0.06 * noise(float2(p.x * 1.6 + n * 3, 2)) + 0.05 * pow(abs(p.x / wide - 0.5) * 2, 2);
    float wood = max(pines(float2(p.x + n * 3 + 1, p.y - ground), 0.135, n + 2.0), step(p.y, ground));
    return lerp(color, dark * 0.55, wood);
}

/// Sand with sharp crests that wind down towards us, one side in the light and the other in the shade.
float3 dunes(float2 p, float wide, int n) {
    const uint c[24] = { // the top of the sky, the sky at the ground, sand in the sun, sand in the shade, deep shade, the sun
        0x2f6fb0, 0xffd9a8, 0xf7a85c, 0x8e4634, 0x3a1622, 0xfff4d8,  0x060d2c, 0x4a74bc, 0x86a6dc, 0x1c2f64, 0x070d26, 0xf0f4ff,
        0x3d1048, 0xff9a6a, 0xff7a4a, 0x8c1f3c, 0x2c0620, 0xffe8b8,  0x9cc4de, 0xfdf3e6, 0xfff6ea, 0xb9b2bc, 0x7d7f92, 0xffffff };
    float3 top = hex(c[n * 6]), low = hex(c[n * 6 + 1]), sand = hex(c[n * 6 + 2]), shade = hex(c[n * 6 + 3]), deep = hex(c[n * 6 + 4]), light_ = hex(c[n * 6 + 5]);
    if (n % 2) p.x = wide - p.x;
    float3 color = lerp(low, top, smoothstep(0.50, 1.0, p.y));
    float2 sun = p - float2(wide * 0.20, 0.80);
    color += light_ * (exp(-length(sun) * 3.2) * 0.30 + exp(-length(sun) * 12) * 0.25);
    if (n == 1) color += (stars(p) + 0.6 * stars(p * 1.8 + 2)) * smoothstep(0.55, 0.8, p.y);
    color = lerp(color, n == 1 ? moonFace(float2(-sun.x, sun.y) / 0.034, 0.034) : light_ * 1.2, crisp(0.034 - length(sun))); // that picture is turned, the moon is not
    float strip = clouds(float2(p.x * 1.0 + n * 5, p.y * 8), 6);
    color = lerp(color, lerp(low, light_, 0.5), smoothstep(0.50, 0.75, strip) * smoothstep(0.58, 0.85, p.y) * 0.40);
    // Each dune: where its top is, how high, how broad to the left and to the right, how its crest bends, how near it is.
    const float form[56] = {
        0.16, 0.545, 0.30, 0.34, 0.10, 0.0, 0.8,  0.84, 0.560, 0.34, 0.26, 0.12, 0.05, 2.1,  0.46, 0.530, 0.26, 0.28, -0.10, 0.12, 3.3,
        1.02, 0.500, 0.42, 0.30, 0.16, 0.28, 4.2,  0.04, 0.470, 0.30, 0.46, 0.18, 0.34, 5.1,  0.62, 0.610, 0.56, 0.44, 0.26, 0.55, 6.4,
        -0.02, 0.330, 0.60, 0.62, 0.30, 0.74, 7.7,  1.06, 0.235, 1.30, 0.50, 0.34, 0.90, 8.2 };
    for (int i = 0; i < 8; i++) {
        float near = form[i * 7 + 5], seed = form[i * 7 + 6], at = form[i * 7] * wide, high = form[i * 7 + 1];
        float x = p.x - at, u = abs(x) / (form[i * 7 + (x < 0 ? 2 : 3)] * wide);
        // The outline falls off fast beside the top, and flattens out.
        float edge = high - lerp(0.10, 0.40, saturate(near * 1.5)) * (1 - exp(-u * 2.0)) * 1.15 * (1 - 0.35 * smoothstep(0.6, 1.0, near)) + 0.010 * near * sin(x * 7 + seed) - 0.05 * near * u;
        float under = edge - p.y, fall = max(high - p.y, 0);
        float bend = form[i * 7 + 4], way = bend * sin(fall * lerp(13, 6.0, near) + 0.2) * (0.30 + 1.5 * fall) - fall * 0.42 * sign(bend) + 0.004 * sin(fall * 60 + seed);
        float off = x - way; // how far to the right of the crest
        float lit = 1 - smoothstep(-0.0012, 0.0012 + 0.05 * fall * fall, off);
        float phase = (off * 0.55 + p.y * 1.25 + 0.045 * sin(x * 7 + fall * 9 + seed) + 0.022 * noise(p * 11 + seed)) * lerp(700, 330, near);
        float ripple = sin(phase) * saturate(1.7 - fwidth(phase) * 0.9);
        float broad = clouds(float2(x * 2.6 + seed, p.y * 5.5), 4);
        float3 bright = sand * (0.74 + 0.34 * exp(-abs(off) * 5) + 0.30 * (broad - 0.45)) * (1 + 0.065 * ripple);
        bright = lerp(bright, light_, 0.20 * exp(-abs(off) * 26) + 0.020 * ripple);
        float3 cool = lerp(shade, deep, smoothstep(0.0, 0.30, fall * 0.7 + abs(off) * 0.45)) * (1 + 0.05 * ripple + 0.25 * (broad - 0.45));
        cool = lerp(cool, shade * 1.15, 0.35 * smoothstep(0.10, 0.40, abs(off))); // light thrown back from the next dune
        float3 face = lerp(cool, bright, lit);
        face *= 0.965 + 0.07 * hash(floor(p * size.y * 0.5));
        face = lerp(face, low, 0.66 * (1 - near) * (1 - near));
        color = lerp(color, face, crisp(under));
    }
    return color;
}

/// The far shore of a lake: snowy mountains, woods below them, and mist over the water.
float3 lakeView(float2 p, float wide, int n, float3 top, float3 low, float3 sunColour, float3 hill, float3 rock_) {
    float2 sun = float2(wide * (n % 2 ? 0.30 : 0.64), 0.66 + 0.08 * hash(float2(n, 2)));
    float3 color = lerp(low, top, smoothstep(0.44, 1.0, p.y));
    float strip = clouds(float2(p.x * 1.2 + n * 4, p.y * 6), 6), wisp = clouds(float2(p.x * 3.4 + n, p.y * 15 + strip * 3), 5);
    color = lerp(color, lerp(low, sunColour, 0.45), smoothstep(0.42, 0.72, strip * 0.72 + wisp * 0.32) * smoothstep(0.50, 0.75, p.y) * 0.70);
    if (n == 3) color += (stars(p) + 0.6 * stars(p * 1.8 + 2)) * smoothstep(0.6, 0.85, p.y);
    float d = length(p - sun);
    color += sunColour * (exp(-d * 3.5) * 0.30 + exp(-d * 14) * 0.30);
    color = lerp(color, n == 3 ? moonFace((p - sun) / 0.026, 0.026) : sunColour * 1.1, crisp(0.026 - d));
    for (int i = 0; i < 3; i++) {
        float aside = abs(p.x / wide - (n % 2 ? 0.40 : 0.56)) * 2;
        float3 m = alps(p, 0.40 - 0.030 * i, (0.36 - 0.10 * i) * (0.52 + 0.62 * aside), 1.15 + 0.4 * i, i * 9.1 + n * 5.3 + 2, float2(clamp((p.x - sun.x) * 3, -1, 1), 0.9));
        float3 snow = lerp(lerp(rock_, top, 0.30), lerp(sunColour, low, 0.25), smoothstep(0.12, 0.95, m.y));
        float3 stone = lerp(hill, rock_, 0.25 + 0.55 * m.y);
        float3 side = lerp(snow, stone, saturate(m.z * 0.90 + smoothstep(0.08, 0.26, m.x) * 0.55 + 0.22 * i));
        side = lerp(side, lerp(low, rock_, 0.35), 0.40 - 0.15 * i);
        float roll = clouds(float2(p.x * 1.8 + i * 5, p.y * 7 + i + n), 5);
        side = lerp(side, lerp(low, sunColour, 0.30), smoothstep(0.50, 0.37, p.y) * smoothstep(0.24, 0.60, roll) * (0.85 - 0.20 * i));
        color = lerp(color, side, crisp(m.x));
    }
    float bank = 0.362 + 0.075 * pow(abs(p.x / wide - 0.5) * 2, 2.2) + 0.018 * noise(float2(p.x * 2.6 + n, 1));
    float back = max(pines(float2(p.x + n * 3 + 7, p.y - bank - 0.004), 0.050, n + 6.0), step(p.y, bank + 0.004));
    color = lerp(color, lerp(hill, low, 0.34), back);
    float fog = clouds(float2(p.x * 1.6 + n * 2, p.y * 12), 5);
    color = lerp(color, lerp(low, sunColour, 0.25), smoothstep(0.425, 0.362, p.y) * smoothstep(0.30, 0.65, fog) * 0.70);
    float side_ = smoothstep(0.30, 1.0, abs(p.x / wide - 0.47) * 2);
    float shore = 0.348 + 0.060 * side_ * side_;
    float front = max(pines(float2(p.x + n * 5, p.y - shore + 0.16 * (1 - smoothstep(0.0, 0.85, side_))), 0.175, n + 1.0), step(p.y, shore));
    return lerp(color, hill * (0.45 + 0.5 * clouds(p * 40, 3)), front);
}

/// A still lake between mountains at different times of day, and all of it again in the water.
float3 lake(float2 p, float wide, int n) {
    const uint c[30] = { // the top of the sky, the sky at the ground, the sun, the woods, the rock
        0x3c6ab0, 0xffc79a, 0xfff0d0, 0x14202c, 0x6f6a98,  0x2f86dc, 0xcfeafa, 0xffffff, 0x123324, 0x5d7f9c,  0x3a1a58, 0xff8e58, 0xffe2a0, 0x1b0c1c, 0x7c3a5c,
        0x070f30, 0x4a74bc, 0xe2ecff, 0x050a18, 0x35508c,  0x93a5b2, 0xe6ecee, 0xffffff, 0x303e46, 0x8496a2,  0x5a4aa0, 0xffb4c4, 0xfff0e0, 0x221a3a, 0x8a6aa4 };
    float3 top = hex(c[n * 5]), low = hex(c[n * 5 + 1]), sunColour = hex(c[n * 5 + 2]), hill = hex(c[n * 5 + 3]), rock_ = hex(c[n * 5 + 4]);
    const float water = 0.345;
    float d = water - p.y;
    if (d <= 0) return lakeView(p, wide, n, top, low, sunColour, hill, rock_);
    float calm = noise(float2(p.x * 1.3 + n, d * 9)); // parts of it are still, and others move in the wind
    float wave = (noise(float2(p.x * 6, d * 190 / (d * 6 + 0.15))) - 0.5) * (0.002 + 0.045 * d) * (0.5 + calm);
    float3 color = lakeView(float2(p.x + wave * 0.5, water + d * 1.25 + wave), wide, n, top, low, sunColour, hill, rock_) * (0.84 - 0.45 * d);
    color = lerp(color, lerp(top, hill, 0.55), 0.10 + 0.95 * d);
    float sunX = wide * (n % 2 ? 0.30 : 0.64);
    float glitter = smoothstep(0.72, 0.95, noise(float2(p.x * 150, d * 1500 / (d * 8 + 0.2)))) * exp(-abs(p.x - sunX) * (13 - 12 * d)); // the sun on the ripples
    color += sunColour * glitter * 0.40 + low * 0.10 * exp(-d * 240); // a thin bright line where the water meets the shore
    // Stones in the shallows close to us.
    for (int i = 0; i < 9; i++) {
        float h = hash(float2(i, n + 3)), g = hash(float2(i, n + 8)), big = 0.014 + 0.050 * h * h;
        float2 q = (p - float2(wide * (i + 0.2 + 0.6 * g) / 9, 0.015 + 0.10 * hash(float2(i, n + 5)) * (1 - h))) / big;
        float outline = 1 - length(q * float2(0.62 + 0.2 * g, 1.25)) + 0.22 * (clouds(q * 1.6 + i * 7, 4) - 0.45);
        float lit = saturate(0.35 + 0.55 * q.y + 0.30 * (clouds(q * 4 + i, 4) - 0.45));
        color *= 1 - 0.45 * smoothstep(1.7, 0.7, length(float2(q.x * 0.62, q.y * 1.6 + 0.6)));
        color = lerp(color, lerp(hill * 0.55, lerp(rock_, low, 0.45), lit * lit), smoothstep(0.0, 0.10, outline) * step(-0.45, q.y));
    }
    return color;
}

/// How high the clouds reach at a place: heaps upon heaps.
float heaps(float2 q) {
    float sum = 0, weight = 0.5;
    q += 0.55 * float2(noise(q * 0.7 + 3), noise(q * 0.7 + 9));
    for (int i = 0; i < 6; i++) {
        sum += weight * abs(noise(q) * 2 - 1);
        q = mul(float2x2(1.6, 1.2, -1.2, 1.6), q) + 7.7;
        weight *= 0.46;
    }
    return sum;
}

/// Above the clouds, as from a plane: a sea of white heaps under a clear sky, lit from the side by a low sun.
float3 aboveClouds(float2 p, float wide, int n) {
    const uint c[36] = { // the top of the sky, the sky at the horizon, the sun, the light on the clouds, their shade, the deep between them
        0x2f5aa8, 0xffc890, 0xfff2d0, 0xffe8cc, 0xb07a94, 0x4c4a80,  0x1257c4, 0xbfe2ff, 0xffffff, 0xffffff, 0x9cbcdc, 0x4c7fb8,  0x3c1c6a, 0xff8f70, 0xffe0b0, 0xffc2a0, 0xa04c80, 0x46245e,
        0x120c3a, 0x9a58b4, 0xffd0ee, 0xf2b8e8, 0x5c3a88, 0x231648,  0x030716, 0x2c4478, 0xeaf0ff, 0xc2d2f4, 0x34487c, 0x0c1430,  0x66727e, 0xcfd6da, 0xffffff, 0xf2f5f6, 0x8f9aa4, 0x57626c };
    float3 top = hex(c[n * 6]), low = hex(c[n * 6 + 1]), sunColour = hex(c[n * 6 + 2]), lit = hex(c[n * 6 + 3]), shade = hex(c[n * 6 + 4]), deep = hex(c[n * 6 + 5]);
    const float horizon = 0.56;
    float2 sun = float2(wide * (0.2 + 0.6 * hash(float2(n, 5))), horizon + 0.07 + 0.08 * hash(float2(n, 6)));
    float3 sky = lerp(low, top, smoothstep(horizon - 0.02, 1.0, p.y));
    if (n == 3 || n == 4) sky += (stars(p) + 0.6 * stars(p * 1.8 + 2)) * smoothstep(0.65, 0.85, p.y);
    float strip = clouds(float2(p.x * 0.9 + n * 5, p.y * 9), 6);
    sky = lerp(sky, lerp(low, lit, 0.5), smoothstep(0.50, 0.76, strip) * smoothstep(0.66, 0.85, p.y) * 0.45);
    float far = length(p - sun);
    sky += sunColour * (exp(-far * 3.2) * 0.34 + exp(-far * 13) * 0.35);
    sky = lerp(sky, n == 4 ? moonFace((p - sun) / 0.030, 0.030) : sunColour * 1.2, crisp(0.030 - far));
    // A ray goes out from the plane, and gathers the cloud that it passes through.
    float3 way = normalize(float3(p.x - wide * 0.5, p.y - horizon, 1.15));
    float2 side = normalize(float2(sun.x - wide * 0.5, 0.9));
    float3 sum = 0;
    float left = 1, t = 1.1;
    for (int i = 0; i < 96 && left > 0.02; i++) {
        float3 at = float3(0, 1.30, 0) + way * t;
        if (at.y > 0.95 && way.y > 0.02) break;
        float2 ground = at.xz * 0.62 + n * 7.3;
        float h = heaps(ground) * 1.25, inside = h - at.y;
        if (inside > 0) {
            float toward = heaps(ground + side * 0.16) * 1.25;
            float bright = saturate(0.62 + (h - toward) * 1.9 - inside * 0.8) * saturate(0.35 + at.y * 1.5);
            float3 cloud = lerp(deep, lerp(shade, lit, smoothstep(0.25, 0.95, bright)), smoothstep(0.0, 0.50, bright + at.y * 0.4));
            cloud = lerp(cloud, lerp(low, sunColour, 0.20), 1 - exp(-t * 0.050)); // the air between
            float much = saturate(inside * 11 / (1 + t * 0.05));
            sum += left * much * cloud;
            left *= 1 - much;
        }
        t *= 1.038;
    }
    float3 color = sum + left * (way.y < 0 ? lerp(low, sunColour, 0.15) : sky);
    color = lerp(color, sky, smoothstep(-0.012, 0.006, p.y - horizon) * left);
    return color + sunColour * exp(-length((p - sun) * float2(0.8, 1.6)) * 4) * 0.22;
}

// ---------- pictures in large dots ----------

/// How many large dots there are from the bottom to the top. Each is a whole number of dots on the screen, so all of them are as large.
float dots() {
    return size.y / max(1, round(size.y / 180));
}

/// An even pattern between 0 and 1. Two colours are mixed with it dot by dot, as in old games.
float mixed(float2 cell) {
    float2 a = fmod(abs(cell), 2), b = fmod(floor(abs(cell) / 2), 2);
    return (4 * fmod(a.x * 2 + a.y * 3, 4) + fmod(b.x * 2 + b.y * 3, 4) + 0.5) / 16;
}

/// The colour at `t` from 0 to 1 along six colours, in steps that are mixed where they meet.
float3 steps(const uint c[6], float t, float m) {
    t = saturate(t) * 4.999;
    return hex(c[(int)(floor(t) + step(m, smoothstep(0.35, 1.0, frac(t))))]);
}

/// Mountains in large dots: one side in the light and the other in the shade, with snow on the highest.
float3 pixelPeaks(float3 color, float2 q, float m, float base, float high, float f, float seed, float3 lit, float3 shade, float3 snow, float3 cool) {
    float d = dots(), x = q.x * f + seed, here = ridged(float2(x, seed));
    float under = floor((base + high * (here - 0.62)) * d) / d - q.y;
    if (under < 0) return color;
    float lean = x - under * f * 0.55; // the edges between light and shade run down to one side
    float beside = ridged(float2(lean, seed)), after = ridged(float2(lean + 0.035, seed));
    bool sunny = after > beside + 0.010 * (m - 0.5) + 0.014 * (noise(q * 34) - 0.5);
    bool white = here > 0.58 && under < (0.020 + 0.050 * noise(float2(q.x * 30, seed))) * smoothstep(0.58, 0.72, here) * 1.4;
    return white ? (sunny ? snow : cool) : sunny ? lit : shade;
}

/// Clouds in large dots, in three tones: nothing, the body and the lit side. x is the body and y the light.
float2 pixelClouds(float2 q, float m, float much) {
    float d = dots();
    float2 at = float2(q.x * 1.7 + floor(time * 1.5) / d, q.y * 7.5);
    float heap = clouds(at, 5) + 0.020 * m, above = clouds(at + float2(0.10, 0.42), 5);
    return float2(step(1 - much, heap), step(1 - much + 0.030, heap) * step(above, heap - 0.010 + 0.02 * (m - 0.5)));
}

// ---------- Pixelträdgård ----------

/// What a press sows: three seeds that drift down from it, and the flowers they become, which stand a while, hang their heads and are gone.
float3 sown(float3 color, float2 cell, float d, int row) {
    [loop] for (int k = 15; k >= 0; k--) {
        if (marks[k].z > 14) continue;
        float2 at = floor(marks[k].xy * d);
        if (abs(cell.x - at.x) > 30) continue;
        float h = hash(at + 5), a = floor(marks[k].z * 12) / 12;
        float ground = at.y < 0.21 * d ? max(at.y, floor(0.02 * d)) : floor((0.035 + 0.11 * h) * d);
        int band = ground > 0.11 * d ? 2 : ground > 0.05 * d ? 1 : 0;
        float big = band == 0 ? 1 : band == 1 ? 0.86 : 0.70, fly = max(at.y - ground, 0) / d * 1.7;
        for (int j = 2; j >= 0; j--) {
            float2 root = float2(at.x + (j == 0 ? 0 : j == 1 ? -13 : 12) * big, ground + (j == 0 ? 0 : j == 1 ? 3 : -2));
            float late = j * 0.22, g = a - fly - late;
            if (g < 0) { // still in the air, a tuft of white with its seed below
                if (row > 0 || fly <= 0) continue;
                float s = a / (fly + late);
                float2 seed = floor(float2(lerp(at.x, root.x, s) + 4 * sin(a * 5 + j * 2) * min(1, a * 3) * (1 - s), lerp(at.y, root.y, s * (0.4 + 0.6 * s))));
                float2 o = cell - seed, u = abs(o - float2(0, 4));
                if (o.x == 0 && o.y >= 0 && o.y < 4) color = hex(o.y < 1 ? 0x8a5a3a : 0xd8c8e8);
                else if (u.x + u.y == 0 || max(u.x, u.y) == 3 && min(u.x, u.y) == 0 || u.x == u.y && u.x == 2 || u.x == 1 && u.y == 0 || u.y == 1 && u.x == 0) color = hex(0xfffaf4) * 1.15;
                continue;
            }
            if (band != row || g > 14) continue;
            float size_ = big * (j == 0 ? 1 : j == 1 ? 0.66 : 0.78), wilt = smoothstep(9.0, 11.0, a - late), gone = smoothstep(11.0, 12.6, a - late);
            float up = smoothstep(0.0, 0.8, g), tall = floor(0.175 * d * size_ * up * (1 - 0.30 * wilt) * (1 - gone));
            float from = root.x - pointer.x * d;
            float lean = 1.2 * sin(time * 1.1 + h * 6 + j) + 8 * exp(-from * from / 600) * sign(from) * alive + 9 * wilt * wilt * (j == 1 ? -1 : 1);
            float t = (cell.y - root.y) / max(tall, 1);
            float stem = floor(root.x + lean * t * t);
            float3 green = lerp(hex(0x58c468), hex(0x8a7a3a), wilt) * (1 - 0.14 * band);
            if (t >= 0 && t <= 1 && tall > 0) {
                float x = cell.x - stem, leaf = cell.y - root.y - floor(tall * (x < 0 ? 0.30 : 0.48));
                if (x == 0 || x == 1 && j == 0 && band < 2 || abs(x) < 6 * size_ * up && leaf == floor(abs(x) * 0.55) && x != 0) color = green;
                if (abs(x) > 1 && abs(x) < 5 * size_ * up && leaf == floor(abs(x) * 0.55) - 1) color = green * 0.7;
            }
            float open = smoothstep(0.55, 1.35, g);
            if (up < 0.3 || gone >= 1) continue;
            float2 head = floor(float2(root.x + lean, root.y + tall));
            float2 o = cell - head;
            float r = max(1.2, 8.4 * size_ * (open + 0.12 * sin(saturate((g - 1.1) * 1.6) * PI))) * (1 - 0.3 * wilt);
            float fallen = max(a - late - 10.4, 0); // its petals let go and drop
            if (fallen > 0) o.y += floor(fallen * fallen * 22 * (0.5 + hash(float2(o.x, j)))), o.x -= round(2 * sin(fallen * 7 + o.x));
            float out_ = length(o), angle = atan2(o.y, o.x + 0.01) * 2.5 + h * 6 + j;
            float edge = r * (0.66 + 0.34 * abs(cos(angle)));
            if (out_ <= edge + 0.4 && (fallen <= 0 || hash(o + j) > gone * 0.6 + 0.25)) {
                float kind = frac(h * 7 + j * 0.37);
                float3 petal = kind < 0.28 ? hex(0xff5fa4) : kind < 0.52 ? hex(0xc486ff) : kind < 0.76 ? hex(0xffc23f) : hex(0xfff2f6);
                petal *= abs(cos(angle)) < 0.30 && out_ > r * 0.4 ? 0.66 : o.y > 0 ? 1.12 : 0.82;
                if (out_ < r * 0.36 && fallen <= 0) petal = hex(o.x - o.y < -1 ? 0xfff0a8 : kind < 0.76 && kind > 0.52 ? 0xb4541c : 0xffc838);
                color = lerp(petal, hex(0x6a4a48), wilt * 0.55) * (1 - 0.1 * band);
            }
        }
    }
    return color;
}

/// A meadow at dusk in large dots: the moon over snowy tops, a wood, and flowers that bend away from the pointer.
float3 pixelGarden(float2 p, float wide) {
    float d = dots();
    float2 cell = floor(p * d), q = (cell + 0.5) / d;
    float m = mixed(cell);
    const uint air[6] = { 0xffb39a, 0xf07fa4, 0xa857b4, 0x5a3fa4, 0x2a2670, 0x0f0f3c };
    float3 color = steps(air, (q.y - 0.36) / 0.62, m);
    color += stars(q) * step(0.58, q.y) * 1.1;
    float2 moon = q - float2(wide * 0.76, 0.79);
    float away = length(moon);
    color += hex(0x8a6ad0) * 0.35 * step(away, 0.135 + 0.02 * m) * step(0.075, away);
    if (away < 0.076) {
        float dark = step(length(moon - float2(0.024, 0.020)), 0.017) + step(length(moon - float2(-0.026, -0.012)), 0.021) + step(length(moon - float2(0.012, -0.038)), 0.012);
        color = hex(dark > 0 ? 0xe6d3b8 : moon.x - moon.y > 0.045 ? 0xf2e2c4 : 0xfff8e2);
    }
    float2 cloud = pixelClouds(q, m, 0.44) * step(0.56, q.y);
    color = lerp(lerp(color, hex(0xc878b8), cloud.x * 0.65), hex(0xffc4c8), cloud.y * 0.80);
    color = pixelPeaks(color, q, m, 0.47, 0.40, 1.5, 1.3, hex(0x8a66bc), hex(0x6a50a8), hex(0xffe4ea), hex(0xb9a0dc));
    color = pixelPeaks(color, q, m, 0.39, 0.30, 2.2, 6.0, hex(0x4d3f96), hex(0x36307c), hex(0xd8c0ec), hex(0x8f7cc4));
    for (int w = 0; w < 2; w++) {
        float ground = 0.275 - 0.040 * w + 0.030 * sin(q.x * (2.7 + w) + 1 + w * 2);
        float wood = max(step(0.5, pines(float2(q.x + w * 3, q.y - ground), 0.115 + 0.075 * w, 3 + w)), step(q.y, ground));
        color = lerp(color, hex(w ? 0x121640 : 0x242461), wood);
    }
    float field = 0.205 + 0.018 * sin(q.x * 3.3 + 2), grass = field + floor(hash(float2(cell.x, 3)) * 3.5) / d;
    const uint ground_[6] = { 0x2f7d68, 0x287064, 0x216058, 0x1b5250, 0x174648, 0x0f3038 };
    color = lerp(color, steps(ground_, (field - q.y) / 0.20, m), step(q.y, grass));
    color = lerp(color, hex(0x4aa070), step(q.y, field) * step(0.955, hash(cell * float2(1, 0.37))) * 0.8);
    for (int r = 2; r >= 0; r--) { // flowers, the nearest row last
        float gap = (r == 0 ? 12.0 : r == 1 ? 9.0 : 6.0) / d, base = 0.005 + 0.055 * r, shade = 1 - 0.17 * r;
        float c = floor(q.x / gap);
        for (int n = -1; n <= 1; n++) {
            float id = c + n, h = hash(float2(id, r * 7.1)), g = hash(float2(id, r + 3.3));
            if (g > 0.86) continue;
            float tall = (0.060 + 0.085 * g) * (1 - 0.22 * r), x0 = (id + 0.25 + 0.5 * h) * gap, from = x0 - pointer.x;
            float lean = 0.010 * sin(time * (0.8 + h) + id * 1.7) + 0.05 * exp(-from * from * 50) * sign(from) * alive, t = saturate((q.y - base) / tall);
            float stem = floor((x0 + lean * t * t) * d);
            if (q.y > base && q.y < base + tall) {
                float leaf = abs(t - 0.40) < 0.09 ? 2 : 0;
                if (abs(cell.x - stem) <= leaf * step(0.5, frac(id * 0.5) + step(stem, cell.x) * 0.5)) color = hex(0x3fa35e) * shade;
            }
            float top = floor((base + tall) * d);
            float2 off = abs(cell - float2(floor((x0 + lean) * d), top));
            float big = r == 0 ? 3 : r == 1 ? 2 : 1;
            if (max(off.x, off.y) <= big && off.x + off.y <= big + (r == 2 ? 0 : 1)) {
                float3 petal = h < 0.30 ? hex(0xff6fae) : h < 0.55 ? hex(0xc98cff) : h < 0.80 ? hex(0xffc94f) : hex(0xfff0f4);
                bool notch = r == 0 && off.x == off.y && off.x == 2, heart = off.x + off.y <= (r == 2 ? 0 : 1);
                color = (heart ? hex(h < 0.80 && h > 0.55 ? 0xb85a20 : 0xffe27a) : petal * (notch ? 0.62 : cell.y > top ? 1.0 : 0.80)) * shade;
            }
        }
        [branch] if (marks[0].z < 14) color = sown(color, cell, d, r);
    }
    for (int f = 0; f < 18; f++) {
        float2 at = float2(frac(hash(float2(f, 1)) + 0.03 * sin(time * 0.3 + f)) * wide, 0.10 + 0.34 * hash(float2(f, 2)) + 0.04 * sin(time * 0.7 + f * 2));
        float2 off = abs(cell - floor(at * d));
        float glow = 0.5 + 0.5 * sin(time * 2 + f * 3), l = off.x + off.y;
        color += hex(0xfff08a) * glow * (step(l, 0) * 1.4 + step(l, 1) * 0.5 + step(l, 3) * 0.10);
    }
    return color;
}

// ---------- Pixelstad ----------

/// A rocket from the quay for each press, climbing to it and bursting into two shells of sparks that sag and flicker out.
float3 fireworks(float3 color, float2 c, float d, float shore, float m) {
    const uint tints[6] = { 0xff4fa8, 0x4ff0ff, 0xffc23c, 0x7dff8a, 0xb878ff, 0xff7a4a };
    [loop] for (int k = 15; k >= 0; k--) {
        if (marks[k].z > 3.4) continue;
        float2 to = floor(marks[k].xy * d);
        if (to.y < shore) to.y = shore + (shore - to.y) * 1.7; // pressed in the river: it shows there, mirrored
        to.y = max(to.y, shore + floor(0.20 * d));
        float h = hash(to + 1), a = floor(marks[k].z * 12) / 12, rise = 0.42 + 0.2 * saturate((to.y - shore) / d);
        float2 from = float2(to.x + floor((h - 0.5) * 30), shore);
        int hue = (int)(frac(h * 7.3) * 6);
        float t = a - rise;
        if (t < 0) { // on its way up, sparks falling from its tail
            float u = saturate((c.y - from.y) / max(to.y - from.y, 1));
            float s = a / rise, head = 1 - (1 - s) * (1 - s), x = floor(lerp(from.x, to.x, u) + sin(u * 9 + h * 6) * (1 - u));
            float behind = (head - u) * (to.y - from.y);
            if (c.y >= from.y && c.y <= to.y + 1 && behind > -2 && behind < 22) {
                if (abs(c.x - x - 0.5) < 1 && behind < 2) color = hex(0xfff6d8) * 1.6;
                else if (c.x == x && hash(float2(c.y, floor(a * 12))) > behind / 24) color = lerp(hex(0xffd860), hex(0xff6a3a), saturate(behind / 16)) * 1.2;
            }
            float2 o = abs(c - float2(from.x, shore + 1));
            if (s < 0.3 && o.x + o.y * 2 < 7) color = hex(0xffe0a0) * (1.3 - s); // the flash where it leaves
            continue;
        }
        float R = d * (0.23 + 0.06 * frac(h * 3.7));
        float2 mid = to - float2(0, floor(0.045 * d * t * t));
        float2 o = c - mid;
        float far = length(o);
        if (far > R * 1.5) continue;
        float3 first = hex(tints[hue]), second = hex(tints[(hue + 2) % 6]);
        // Its light on the sky and the roofs around it.
        float lit = saturate(1 - far / (R * 1.4));
        color = lerp(color, first, 0.5 * step(m, lit * lit * exp(-t * 4)));
        if (t < 0.12 && far < 7 - t * 40) color = 1.6;
        float fade = saturate((t - 1.1) / 1.3);
        for (int shell = 0; shell < 2; shell++) {
            float count = shell ? 14 : 30, step_ = 2 * PI / count, angle = atan2(o.y, o.x + 0.001) - h * 6 - shell * 0.2;
            float nearest_ = floor(angle / step_ + 0.5);
            for (int n = -1; n <= 1; n++) {
                float i = fmod(nearest_ + n + count * 4, count), g = hash(float2(i + shell * 40, h * 90));
                float a_ = i * step_ + h * 6 + shell * 0.2 + (g - 0.5) * step_ * 0.7;
                float2 way = float2(cos(a_), sin(a_)) * R * (shell ? 0.52 : 1) * (0.86 + 0.28 * frac(g * 13));
                if (hash(float2(g * 50, floor(a * 12))) < fade * 1.15) continue; // flickering out
                for (int tail = 5; tail >= 0; tail--) {
                    float then = t - tail * 0.085;
                    if (then < 0) continue;
                    float2 at = floor(way * (1 - exp(-3.0 * then)));
                    float2 q = o - at;
                    float big = tail < 2 && t < 1.5 ? 1 : 0;
                    float3 tint = shell ? second : first;
                    if (q.x >= 0 && q.x <= big && q.y >= 0 && q.y <= big) color = tail > 0 ? tint * (1.6 - 0.22 * tail) : q.x + q.y == 0 || t < 0.35 ? lerp(tint, 2.5, 0.6) : tint * 2.4;
                }
            }
        }
    }
    return color;
}

/// A city at night in large dots, with lit windows and signs, and all of it again in the river.
float3 pixelCity(float2 p, float wide) {
    float d = dots(), shore = floor(0.19 * d);
    float2 cell = floor(p * d), c = cell;
    float down = shore - cell.y;
    if (down > 0) { // the river mirrors the city, and shakes it row by row
        c.y = shore + floor(down * 1.7);
        c.x += round((0.6 + 2.4 * down / shore) * sin(cell.y * 1.9 + time * 1.4 + 2 * hash(float2(cell.y, 1))));
    }
    float2 q = (c + 0.5) / d;
    float m = mixed(c), shift = alive * (pointer.x - wide / 2);
    const uint air[6] = { 0xff9a9e, 0xe0609c, 0x943f9e, 0x4f2d8a, 0x251e60, 0x0d0e34 };
    float3 color = steps(air, (q.y - 0.24) / 0.70, m);
    color += stars(q) * step(0.60, q.y) * 1.2;
    float2 moon = q - float2(wide * 0.36, 0.66);
    float away = length(moon);
    color += hex(0xff9ac0) * 0.22 * step(away, 0.185 + 0.03 * m) * step(0.135, away);
    if (away < 0.135) {
        float spots = step(0.60, noise(moon * 22 + 4)) + step(0.5, away / 0.135 + 0.35 * (moon.x - moon.y) / 0.135 - 0.75 + 0.3 * (m - 0.5));
        color = hex(spots > 1 ? 0xf0b8a0 : spots > 0 ? 0xffd8b4 : 0xfff2d4);
    }
    float2 cloud = pixelClouds(q + float2(3, 0), m, 0.43) * step(0.48, q.y);
    color = lerp(lerp(color, hex(0x8a3f98), cloud.x * 0.75), hex(0xf07fae), cloud.y * 0.80);
    for (int l = 0; l < 3; l++) {
        float broad = l == 0 ? 10 : l == 1 ? 15 : 21, x = c.x + l * 37 + round(shift * (l + 1) * 1.5), id = floor(x / broad), in_ = x - id * broad;
        float h = hash(float2(id, l + 3)), g = hash(float2(id, l + 9)), from = c.y - shore;
        float tall = floor(d * (l == 0 ? 0.26 + 0.34 * h * h : l == 1 ? 0.18 + 0.36 * h * h : 0.10 + 0.27 * h));
        float step_ = floor(g * 3) * (2 + l), roof = tall - (in_ < step_ || in_ >= broad - step_ ? floor(6 + 8 * g) : 0); // some get narrower at the top
        float mast = h > 0.62 && in_ == floor(broad / 2) ? roof + 5 + floor(6 * g) : roof;
        if (from >= mast || in_ >= broad - (l > 0 ? 1 : 0)) continue;
        float3 wall = l == 0 ? hex(0x6b3a90) : l == 1 ? hex(0x35256c) : hex(0x140f36);
        color = from >= roof ? wall : in_ == 0 || in_ == step_ ? wall * 1.5 : wall;
        if (from < roof - 1 && l < 2 || l == 2 && from < roof - 2) {
            float2 grid = l == 0 ? float2(3, 4) : l == 1 ? float2(4, 5) : float2(5, 6), at = float2(in_ - 1, from), w = floor(at / grid), o = at - w * grid;
            float lit = hash(float2(id * 13.1 + w.x, w.y + l * 50 + floor(time * 0.05 + 9 * hash(float2(id + w.x, w.y)))));
            bool glass = o.x >= 1 && o.x < grid.x - (l ? 1 : 0.5) && o.y >= 2 && o.y < grid.y && in_ < broad - 2;
            float3 lamp = h < 0.45 ? hex(0xffd07a) : h < 0.72 ? hex(0x86e4ff) : hex(0xffa0c8);
            if (glass) color = lit > (l == 0 ? 0.62 : 0.50) ? lamp * (l == 0 ? 0.62 : l == 1 ? 0.85 : 1.15) * (0.75 + 0.35 * lit) : wall * (l == 2 ? 2.0 : 0.80);
        }
        if (l == 2) {
            float3 neon_ = g < 0.35 ? hex(0x40f0ff) : g < 0.7 ? hex(0xff4fb0) : hex(0xffc24a);
            if (from == roof - 1 && h > 0.35) color = neon_;
            float sign_ = roof - 5 - from; // a sign that hangs along the wall, with letters nobody can read
            if (hash(float2(id, 77)) > 0.55 && in_ >= 3 && in_ <= 8 && sign_ >= 0 && sign_ < 24 && roof > 34) {
                bool frame = in_ == 3 || in_ == 8 || sign_ == 0 || sign_ == 23;
                float on = step(0.08, hash(float2(id, floor(time * 3))));
                bool ink_ = hash(float2(in_ + id * 7, floor(sign_))) > 0.45 && fmod(sign_, 6) > 0.5;
                color = frame ? neon_ * on : ink_ ? lerp(neon_, 1.2, 0.35) * on : hex(0x1c1040);
            }
        }
        if (mast > roof && from == mast - 1) color = hex(0xff4a50) * (0.5 + 1.2 * step(0.5, frac(time * 0.5 + h)));
    }
    [branch] if (marks[0].z < 3.4) color = fireworks(color, c, d, shore, m);
    if (down > 0) {
        color = lerp(color * 0.62, hex(0x1a1450), 0.28 + 0.25 * down / shore);
        float long_ = 5 + floor(16 * down / shore), seg = floor((cell.x + floor(time * (2 + 5 * hash(float2(cell.y, 3))))) / long_);
        color = lerp(color, hex(0xff9ac8), step(0.90, hash(float2(seg, cell.y))) * 0.32);
    } else if (down > -2) {
        color = hex(fmod(abs(cell.x), 12) < 1 && down > -1 ? 0xffd890 : 0x0d0a28); // the quay with its lamps
    }
    return color;
}

// ---------- Pixelhav ----------

/// The water thrown up where something breaks the sea: a crown, drops that rise and fall again, and foam that drifts apart.
float3 pixelSplash(float3 color, float2 o, float t, float size_, float seed) {
#if SCENE == 47 // by day the spray is blue and white, at sunset it catches the pink
    const uint spray[3] = { 0xd4f2fc, 0xc4eef8, 0x3fa4d4 };
#else
    const uint spray[3] = { 0xffc8b0, 0xffcfae, 0x5c70b8 };
#endif
    if (t < 0 || t > 1.4 || abs(o.x) > 36 * size_ || o.y < -3 || o.y > 40 * size_) return color;
    float spread = (5 + 24 * (1 - exp(-t * 2.5))) * size_;
    if (o.y <= 0 && o.y > -3 && abs(o.x) < spread && hash(float2(floor((o.x + seed * 31) / 3), o.y)) > 0.35 + 0.55 * t / 1.4 + 0.3 * step(o.y, -1))
        color = hex(o.y == 0 ? 0xfff4e8 : spray[0]);
    if (t < 0.34) { // the crown
        float tall = size_ * (t < 0.17 ? 11 : 7) * (1 - abs(o.x) / (13 * size_)) * (0.35 + 0.65 * hash(float2(floor(o.x / 2), seed)));
        if (o.y >= 0 && o.y < tall && abs(o.x) < 12 * size_) color = hex(o.y > tall - 2 ? 0xffffff : o.y > 2 ? 0xbfe4f4 : spray[2]);
    }
    for (int i = 0; i < 18; i++) {
        float2 g = float2(hash(float2(i, seed)), hash(float2(seed, i + 3)));
        float2 at = floor(float2((g.x - 0.5) * 62 * t, (48 + 52 * g.y) * t - 120 * t * t) * size_);
        if (at.y < 0) continue;
        float2 q = o - at;
        if (q.x >= 0 && q.y >= 0 && q.x < (g.y > 0.5 ? 2 : 1) && q.y < (t < 0.4 ? 2 : 1)) color = hex(i % 3 ? 0xffffff : spray[1]);
    }
    return color;
}

/// A fish for each press, leaping out of the sea and falling back. On the sea it leaps where it was pressed, in the sky it leaps as high as that.
float3 leaping(float3 color, float2 cell, float d, float horizon) {
    [loop] for (int k = 15; k >= 0; k--) {
        if (marks[k].z > 4) continue;
        float2 press = floor(marks[k].xy * d);
        float level = press.y < (horizon - 0.02) * d ? max(press.y, floor(0.05 * d)) : floor(0.24 * d);
        float near_ = saturate(1 - level / (horizon * d)), size_ = 0.85 + 0.75 * near_;
        float high = max(press.y - level, 0.16 * d * size_), far = 30 * size_ + 0.12 * high;
        float T = 2 * sqrt(2 * high / (1.5 * d)), h = hash(press + 3);
        float dir = press.x > 0.8 * size.x / size.y * d ? -1 : press.x < 0.25 * size.x / size.y * d ? 1 : h > 0.5 ? 1 : -1;
        float a = floor(marks[k].z * 12) / 12, s = a / T;
        float x0 = floor(press.x - dir * far * 0.5);
        color = pixelSplash(color, cell - float2(x0, level), a, size_, h * 17);
        color = pixelSplash(color, cell - float2(floor(x0 + dir * far), level), a - T, size_ * 1.15, h * 29 + 5);
        if (s > 1.12) continue;
        float2 at = floor(float2(x0 + dir * far * s, level + 4 * high * s * (1 - s)));
        float2 o = cell - at;
        float wet = 0;
        if (cell.y < level) { // its picture in the water, broken into rows
            if (fmod(cell.y, 2) > 0) continue;
            o.y = 2 * level - cell.y - at.y;
            o.x += round(1.6 * sin(cell.y * 1.7 + time * 3));
            wet = 1;
        }
        float half_ = floor(13 * size_);
        if (dot(o, o) > 2.6 * half_ * half_) continue;
        float angle = atan2(4 * high * (1 - 2 * s), far * 1.6);
        angle = floor(angle / (PI / 12) + 0.5) * (PI / 12);
        float2 along = float2(dir * cos(angle), sin(angle));
        float u = dot(o, along) / half_, v = dot(o, float2(-along.y, along.x) * dir) / half_;
        float one = 1 / half_, bend = v - 0.10 * u * u * (s < 0.5 ? -1 : 1);
        float body = u * u + bend * bend / 0.15;
        bool tail = u < -0.82 && u > -1.5 && abs(bend) < (-u - 0.82) * 0.78 + 0.10 && !(u < -1.22 && abs(bend) < (-u - 1.22) * 1.1);
        bool fin = u > -0.45 && u < 0.25 && bend > 0.30 && bend < 0.62 - (0.25 - u) * 0.05 - max(u, 0) * 0.9;
        float3 paint = 0;
        bool here = true;
        if (body < 1) {
            paint = hex(bend > 0.17 ? 0x2c4a86 : bend > 0.02 ? 0x4f86b8 : bend > -0.16 ? 0x9fd0dc : 0xfff2dc);
            if (bend < 0.10 && bend > -0.14 && frac((u + bend) * half_ / 3) < 0.34 && u < 0.3) paint = hex(0xd8f0f0);
            if (abs(u - 0.40 + bend * bend) < one * 0.6 && bend < 0.24) paint = hex(0x3a5a90);
            if (body > 1 - 2.2 * one) paint = hex(bend > 0 ? 0xff9a70 : 0xc87890);
            float2 eye = float2(u - 0.66, bend - 0.08) * half_;
            if (dot(eye, eye) < 3.2 * size_) paint = hex(eye.x > 0 && eye.y > 0 ? 0xffffff : 0x140f30);
            if (u > 0.82 && abs(bend + 0.07) < one * 0.6) paint = hex(0x3a2450);
        } else if (tail || fin) paint = hex(tail && u < -1.25 ? 0xffb060 : 0xf0688c);
        else {
            here = false;
            float grown = (abs(u) + one * 1.3) * (abs(u) + one * 1.3) + (abs(bend) + one * 1.3) * (abs(bend) + one * 1.3) / 0.15;
            if (grown < 1.05 + 2 * one) paint = hex(0x1c1438), here = true;
        }
        if (here) color = wet > 0 ? lerp(color, paint, 0.45) : paint;
    }
    return color;
}

/// The sun going down in the sea in large dots, with a sailing boat that rocks on the waves.
float3 pixelSea(float2 p, float wide) {
    float d = dots(), horizon = floor(0.40 * d) / d;
    float2 cell = floor(p * d), q = (cell + 0.5) / d;
    float m = mixed(cell);
    const uint air[6] = { 0xffd98a, 0xff9f62, 0xf2627c, 0xa6479a, 0x573a92, 0x262664 };
    const uint deep[6] = { 0xffa878, 0xd8608c, 0x8d4a98, 0x4c3d8c, 0x2a2c6c, 0x151b48 };
    float2 sun = float2(wide * 0.62, horizon + 0.105);
    float3 color;
    if (q.y > horizon) {
        color = steps(air, (q.y - horizon) / 0.56, m);
        color += stars(q) * step(0.80, q.y);
        float away = length(q - sun);
        color += hex(0xffd080) * 0.30 * step(away, 0.20 + 0.04 * m) * step(0.145, away);
        if (away < 0.145) color = hex(q.y > sun.y + 0.055 + 0.03 * m ? 0xfff6c8 : q.y > sun.y - 0.035 + 0.03 * m ? 0xffe88c : 0xffc45c);
        float2 cloud = pixelClouds(q + float2(7, 0), m, 0.445) * step(0.56, q.y);
        color = lerp(lerp(color, hex(0x9c4690), cloud.x * 0.75), hex(0xffa88c), cloud.y * 0.85);
        color = pixelPeaks(color, q, m, horizon + 0.005 + 0.060 * smoothstep(0.5, 0.0, q.x / wide), 0.17, 1.9, 4.4, hex(0xc65a88), hex(0x98468c), hex(0xc65a88), hex(0x98468c));
    } else {
        float t = (horizon - q.y) / horizon, row = cell.y;
        float long_ = 3 + floor(22 * t * t + 5 * hash(float2(row, 2))), go = floor(time * (1.5 + 7 * t) * (0.6 + 0.8 * hash(float2(row, 5))) + 90 * hash(float2(row, 8)));
        float seg = floor((cell.x + go) / long_), h = hash(float2(seg, row));
        color = steps(deep, t * 1.04 - 0.02 + 0.22 * step(0.80, h) - 0.22 * step(h, 0.17), m);
        // The way of the sun over the water.
        float spread = 0.030 + 0.23 * t, beat = hash(float2(seg, row + floor(time * 2.5 + h * 7)));
        if (abs(q.x - sun.x) < spread * (0.25 + beat)) color = hex(beat > 0.55 ? 0xfff0b0 : 0xffc070);
    }
    // The boat, and its mirror.
    float2 at = float2(floor(wide * (0.335 + 0.05 * sin(time * 0.04)) * d), floor((horizon - 0.075) * d) + round(0.9 * sin(time * 0.9)));
    float2 b = cell - at;
    bool mirror = b.y < 0;
    if (mirror) b = float2(b.x + round(1.3 * sin(cell.y * 1.7 + time * 2)), -b.y * 1.35);
    float part = 0;
    if (b.y < 4 && abs(b.x - 0.5) < 11 + b.y) part = b.y >= 3 ? 1 : 2; // the hull
    else if (b.y >= 4 && b.y < 36 && b.x == 0) part = 2; // the mast
    else if (b.y >= 6 && b.x > 0 && b.x < (36 - b.y) * 0.46) part = b.x > (36 - b.y) * 0.28 ? 4 : 3; // the sails
    else if (b.y >= 5 && b.x < -1 && -b.x < (32 - b.y) * 0.34) part = 4;
    if (part > 0) {
        float3 paint = part < 2 ? hex(0xf07a5c) : part < 3 ? hex(0x2c1838) : part < 4 ? hex(0xfff4dc) : hex(0xf2b49c);
        if (!mirror) color = paint;
        else if (fmod(abs(cell.y), 2) < 1 && b.y < 30) color = lerp(color, paint, 0.42);
    }
    [branch] if (marks[0].z < 4) color = leaping(color, cell, d, horizon);
    for (int g = 0; g < 5; g++) { // gulls
        float2 to = floor(float2((0.16 + 0.10 * g + 0.02 * time * 0.2) % 1.1 * wide, 0.66 + 0.045 * (g % 3) + 0.01 * sin(time * 0.5 + g)) * d), o = cell - to;
        float flap = step(0.5, frac(time * 0.9 + g * 0.37));
        if (abs(o.x) <= 3 && o.y == (abs(o.x) < 1 ? 0 : abs(o.x) < 3 ? 1 : flap * 2)) color = hex(0x4a2050);
    }
    // The cliff we stand on, with grass and spruces.
    float x = q.x / wide, edge = 0.30 - 0.95 * x - 0.75 * x * x + 0.05 * noise(float2(q.x * 9, 2));
    edge = max(edge, 0.085 - 0.55 * (1 - x) + 0.05 * noise(float2(q.x * 12, 5)));
    edge = floor(edge * d) / d;
    float wood = step(0.5, spruce(q, float2(wide * 0.052, 0.225), 0.50, 3.2).x) + step(0.5, spruce(q, float2(wide * 0.128, 0.135), 0.34, 5.6).x);
    if (wood > 0) color = hex(0x1c1438);
    if (q.y < edge + floor(hash(float2(cell.x, 4)) * 3) / d) {
        float under = (edge - q.y) * d;
        color = under < 2 ? hex(0x5c4a6a) : noise(q * float2(16, 34)) + 0.25 * (m - 0.5) > 0.60 ? hex(0x3a2450) : hex(0x21163c);
    }
    return color;
}

// ---------- Pixelrymd ----------

/// A constellation drawn by hand: a new star with four points for each press, and a dotted line where the hand is dragged, ending in a smaller one.
float3 constellation(float3 color, float2 cell, float d, float m) {
    [loop] for (int k = 0; k < 64; k++) {
        float4 mk = marks[k];
        float2 o = cell - floor(mk.xy * d), u = abs(o);
        if (mk.z > 14) { // newest first: the rest of its kind are older still
            if (k >= 16) break;
            k = 15;
            continue;
        }
        if (max(u.x, u.y) > 22) continue;
        float a = floor(mk.z * 12) / 12, h = hash(floor(mk.xy * d) + 2);
        float big = 1;
        if (k >= 16) { // a point along a drag
            if (mk.w > 2.5) continue; // where it was let go, a little behind the end of the line
            bool end = k == 16 || marks[k - 1].w > 2.5 || distance(marks[k - 1].xy, mk.xy) > 0.05 || mk.z - marks[k - 1].z > 0.5;
            if (!end) {
                float2 half_ = cell - floor((mk.xy + marks[k - 1].xy) * 0.5 * d);
                if (hash(floor(mk.xy * d) + floor(a * 6)) > saturate((a - 10) / 3)) {
                    if (o.x >= 0 && o.x < 2 && o.y >= 0 && o.y < 2) color = hex(a < 0.2 ? 0xffffff : 0xcfe0ff) * (a < 0.2 ? 1.8 : 1.15);
                    if (all(half_ == 0)) color = hex(0x8fa8f0);
                }
                continue;
            }
            big = 0.6;
        }
        float born = exp(-a * 5), dying = smoothstep(10.5, 13.5, a);
        float twinkle = sin(a * (5 + 3 * h) + h * 40);
        float arm = floor((8 + 2 * h + 1.3 * twinkle + 13 * born) * big * (1 - dying) * smoothstep(-0.1, 0.12, a));
        float3 tint = hex(h < 0.34 ? 0x9fd4ff : h < 0.67 ? 0xffd890 : 0xffacd0);
        float out_ = length(o), halo = saturate(1 - out_ / (arm * 0.9 + 1));
        color = lerp(color, tint, 0.55 * step(m, halo * halo * 1.6));
        float along = max(u.x, u.y), across = min(u.x, u.y);
        if (across == 0 && along <= arm || across == 1 && along <= arm * 0.34) color = along < arm * 0.5 ? lerp(tint, 2.2, 0.5) : tint * (along < arm * 0.8 ? 1.3 : 0.9);
        if (u.x == u.y && u.x <= floor(arm * 0.36)) color = tint * 1.4;
        if (u.x + u.y <= (arm > 3 ? 2 : 0) && arm > 0) color = 2.0;
    }
    return color;
}

/// Space in large dots: a planet with rings over a cold moon, and clouds of gas where stars are born.
float3 pixelSpace(float2 p, float wide) {
    float d = dots();
    float2 cell = floor(p * d), q = (cell + 0.5) / d;
    float m = mixed(cell);
    const uint gas[6] = { 0x05060f, 0x0c0e2c, 0x211852, 0x4d2a86, 0xa0479c, 0xff9ab4 };
    float band = exp(-pow(turned(q - float2(wide * 0.36, 0.66), -0.50).y * 2.6, 2));
    float cloud = clouds(q * 2.3 + 1.6 * clouds(q * 2.6 + 4 + time * 0.004, 4), 5);
    float3 color = steps(gas, smoothstep(0.34, 0.86, cloud) * (0.35 + 0.95 * band), m);
    float h = hash(cell);
    if (h > 0.9915) color = lerp(hex(0x8fb0ff), hex(0xfff2d8), hash(cell + 3)) * (0.35 + 0.75 * hash(cell + 9) * (0.6 + 0.4 * sin(time * (0.5 + 2 * hash(cell + 5)) + 60 * h)));
    for (int s = 0; s < 9; s++) { // a few stars have rays
        float2 o = abs(cell - floor(float2(wide * hash(float2(s, 3)), 0.36 + 0.62 * hash(float2(s, 8))) * d));
        float long_ = 2 + floor(2 * hash(float2(s, 5)) + sin(time * 0.8 + s * 2));
        if (min(o.x, o.y) == 0 && max(o.x, o.y) <= long_) color = hex(0xfff4e4) * (max(o.x, o.y) < 1 ? 1.2 : 0.65);
    }
    // The planet. Its rings pass behind it at the top and in front of it at the bottom.
    const uint warm[6] = { 0x150d30, 0x3f1f5c, 0x8c3a74, 0xdc6a5c, 0xffae68, 0xffe9ac };
    float2 to = q - float2(wide * 0.655, 0.60), o = turned(to, -0.34);
    const float r = 0.225;
    float3 sun = normalize(float3(-0.70, 0.45, 0.50));
    float around_ = length(o * float2(1, 4.4)) / r, l = length(to) / r;
    bool ring_ = around_ > 1.38 && around_ < 2.20 && abs(around_ - 1.83) > 0.035;
    float shade = smoothstep(0.80, 1.15, length(to - sun.xy * dot(to, sun.xy) / dot(sun.xy, sun.xy)) / r + step(0, dot(to, sun.xy)) * 2);
    float3 ice = steps(warm, (0.42 + 0.50 * noise(float2(around_ * 15, 3))) * (0.25 + 0.75 * shade), m);
    if (ring_ && o.y > 0) color = ice;
    if (l < 1) {
        float3 n = float3(to / r, sqrt(1 - l * l));
        float belts = noise(float2(o.y / r * 4.5 + 0.5 * clouds(float2(o.x / r * 1.4 + time * 0.02, o.y / r * 5), 4), 7));
        color = steps(warm, saturate(dot(n, sun) * 0.95 + 0.06) * (0.68 + 0.55 * belts) * (around_ < 1.30 && around_ > 1.05 && o.y > -0.1 * r ? 0.8 : 1), m);
    } else if (l < 1.035 && dot(to, sun.xy) > 0) color = hex(0xffb894);
    if (ring_ && o.y <= 0) color = ice;
    // A small moon farther away.
    float2 a = (q - float2(wide * 0.235, 0.76)) / 0.062;
    if (dot(a, a) < 1) {
        const uint cold[6] = { 0x10122c, 0x2c2f5c, 0x555a90, 0x8f94c0, 0xc4c8e4, 0xf2f0fa };
        float pits = step(length(a - float2(-0.28, 0.22)), 0.26) + step(length(a - float2(0.15, -0.35)), 0.20) + step(length(a - float2(-0.45, -0.35)), 0.15);
        color = steps(cold, saturate(dot(float3(a, sqrt(1 - dot(a, a))), sun)) - 0.17 * pits, m);
    }
    float run = frac(time / 9) * 9, along = floor(run * 130); // something falls now and then
    float2 f = cell - floor(float2(wide * (0.20 + 0.5 * hash(float2(floor(time / 9), 2))), 0.98) * d) - float2(along, -floor(along * 0.5));
    if (f.x <= 0 && f.x > -26 && f.y == floor(-f.x * 0.5)) color += hex(0xbfe4ff) * (1 + f.x / 26) * step(run, 2);
    // The ground of the moon that we stand on.
    const uint dust_[6] = { 0x0a0a22, 0x1a173c, 0x322a60, 0x554486, 0x8a66a8, 0xd898b8 };
    for (int i = 0; i < 2; i++) {
        float x = q.x * (i ? 1.6 : 2.6) + i * 5 + alive * (pointer.x - wide / 2) * 0.03 * (i + 1);
        float top = floor((i ? 0.085 + 0.10 * clouds(float2(x, 4), 4) : 0.155 + 0.20 * (ridged(float2(x, 2)) - 0.55)) * d) / d, under = top - q.y;
        if (under < 0) continue;
        float2 hole = float2(q.x * (i ? 7 : 12) + 3, (q.y + 1) * (i ? 22 : 40)), id = floor(hole), in_ = frac(hole) - 0.5;
        float pit = step(0.62, hash(id)) * step(length(in_ * float2(1, 1.1)), 0.38), rim = pit * step(0.16, in_.y + in_.x * 0.4);
        color = steps(dust_, (i ? 0.36 : 0.60) - under * 1.9 + 0.35 * step(under * d, 1) + 0.16 * (noise(q * 30) - 0.5) - 0.20 * pit + 0.42 * rim, m);
    }
    [branch] if (marks[0].z < 14 || marks[PRESSES].z < 14) color = constellation(color, cell, d, m);
    return color;
}

// ---------- Pixelvinter ----------

/// How much of a splat of snow covers a dot: nothing, the packed middle or its thin rim.
float splat(float2 o, float big, float seed) {
    float far = length(o), angle = atan2(o.y, o.x + 0.01);
    float ray = pow(max(noise(float2(angle * 4.5 + seed * 40, seed + 4)) - 0.45, 0) * 2.4, 2);
    float edge = big * (0.68 + 0.5 * noise(float2(angle * 3.2 + seed * 20, seed)) + 0.75 * ray);
    float speck = hash(floor(o / 2) + seed * 60);
    return far < edge * 0.72 ? 2 : far < edge || far < big * 1.9 && speck > 0.80 + 0.17 * far / (big * 1.9) ? 1 : 0;
}

/// A snowball thrown from where we stand for each press. It bursts where it lands, sticks a moment and then crumbles off.
float3 snowballs(float3 color, float2 cell, float d, float m) {
    [loop] for (int k = 15; k >= 0; k--) {
        if (marks[k].z > 4) continue;
        float2 to = floor(marks[k].xy * d);
        if (abs(cell.x - to.x) > 90 || marks[k].z > 0.4 && abs(cell.x - to.x) > 46) continue;
        float h = hash(to + 4), a = marks[k].z, s = a / 0.34;
        if (s < 1) { // in the air, smaller the farther it gets
            float2 from = float2(to.x + (h - 0.5) * 150, min(to.y - 60, 14));
            for (int i = 3; i >= 0; i--) { // and the loose snow that trails it
                float then = s - i * 0.09;
                if (then < 0) continue;
                float2 at = floor(lerp(from, to, then) + float2(0, 26 * then * (1 - then)));
                float r = lerp(11, 5.5, then);
                float2 o = cell - at;
                float far = length(o);
                if (i == 0 && far < r + 1.2) color = far > r ? hex(0x42609c) : hex(o.y - o.x * 0.6 > r * 0.35 ? 0xffffff : o.y - o.x * 0.6 > -r * 0.6 ? 0xd6e8fc : 0x94b6e4);
                else if (i > 0 && far < r * (1 - 0.22 * i) && hash(cell + floor(a * 30) + i) > 0.55 + 0.1 * i) color = hex(0xe6f2ff);
            }
            continue;
        }
        float t = floor((a - 0.34) * 12) / 12;
        float2 o = cell - to;
        // Lumps that are flung out of it and drop.
        for (int i = 0; i < 9 && t < 0.9; i++) {
            float ang = i * 0.7 + h * 6, speed = 34 + 40 * hash(float2(i, h));
            float2 q = o - floor(float2(cos(ang) * speed * (1 - exp(-t * 4)) * 0.55, sin(ang) * speed * (1 - exp(-t * 4)) * 0.45 + 5 - 75 * t * t));
            if (all(q >= 0) && all(q < (i % 3 ? 2 : 3))) color = hex(q.y > 0 ? 0xffffff : 0xbcd6f4);
        }
        float big = 15.5 + 3 * h + (t < 0.01 ? -5 : 0);
        // It comes apart from the bottom up: three lots of dots, each column of them letting go in its own time.
        for (int lot = 2; lot >= 0; lot--) {
            float column = floor(o.x / 2);
            float wait = 0.7 + 0.55 * lot + 0.9 * hash(float2(column, lot + h * 9));
            float fall = max(t - wait, 0), drop = floor(38 * fall * fall);
            float2 was = o + float2(0, drop);
            if (abs(was.x) > 46 || abs(was.y) > 46 || (int)(hash(floor(was / 2) + 11) * 3) != lot) continue;
            float there = splat(was, big, h);
            if (there > 0 && (fall <= 0 || m > (fall - 0.5) * 1.4)) {
                float lit = was.y - was.x * 0.5 + 7 * (noise(was * 0.28 + h * 30) - 0.5);
                color = hex(there < 2 ? (was.y < 0 ? 0x7ea0d8 : 0xbcd6f4) : lit > 1 ? 0xffffff : lit > -6 ? 0xe6f2ff : 0xa4c4ec);
            } else if (fall <= 0 && splat(was + float2(-1, 2), big, h) > 1) color *= 0.55; // its shadow
        }
    }
    return color;
}

/// A winter night in large dots: the northern lights over spruces full of snow, and a cabin with its lamps on.
float3 pixelWinter(float2 p, float wide) {
    float d = dots();
    float2 cell = floor(p * d), q = (cell + 0.5) / d;
    float m = mixed(cell);
    const uint air[6] = { 0x5f93c8, 0x3c6cae, 0x274d90, 0x1a3472, 0x112252, 0x0a1438 };
    float3 color = steps(air, (q.y - 0.34) / 0.60, m);
    color += stars(q) * step(0.50, q.y) * 1.2;
    for (int k = 0; k < 2; k++) {
        float base = 0.60 + 0.12 * k + 0.055 * sin(q.x * (2.3 - k * 0.6) + time * 0.05 + k * 2) + 0.16 * (clouds(float2(q.x * 1.2 + k * 5, time * 0.03), 3) - 0.45);
        float above = q.y - base, rays_ = 0.35 + 0.65 * noise(float2(cell.x * 0.21 + k * 9, time * 0.25));
        float glow = above > 0 ? exp(-above * (6.5 + 5 * rays_)) * rays_ : 0;
        color = lerp(color, hex(above > 0.105 ? 0x5f5ad0 : above > 0.045 ? 0x2fa8b8 : 0x5cf0b0), step(m, glow * 1.15) * 0.62);
    }
    float2 moon = q - float2(wide * 0.20, 0.83);
    if (length(moon) < 0.048) color = hex(length(moon - float2(0.012, 0.010)) < 0.014 ? 0xd0dcf0 : 0xf6faff);
    color = pixelPeaks(color, q, m, 0.46, 0.38, 1.35, 2.7, hex(0xc8dcf4), hex(0x5a7cb8), hex(0xf4faff), hex(0x8fb0dc));
    const uint snow_[6] = { 0xe6f2ff, 0xbcd6f4, 0x94b6e4, 0x7096d0, 0x5278b8, 0x3a5c9c };
    float home = wide * 0.645, slope = 0;
    for (int i = 0; i < 3; i++) {
        float x = q.x + i * 3.1 + alive * (pointer.x - wide / 2) * 0.012 * i;
        float ground = i == 0 ? 0.335 + 0.030 * sin(x * 3.1) : i == 1 ? 0.235 + 0.030 * sin(x * 2.2 + 0.5) : 0.085 + 0.035 * sin(x * 1.9 + 4.2);
        float tall = i == 0 ? 0.115 : i == 1 ? 0.22 : 0.40, aside = i == 0 ? 1 : i == 1 ? smoothstep(0.17, 0.22, abs(q.x - home)) : smoothstep(0.23, 0.36, abs(q.x / wide - 0.50));
        float2 foot = float2(x, q.y - ground + tall * (1 - aside) * 1.1);
        float tree = step(0.5, pines(foot, tall, i + 5.0)), cap = tree - min(tree, step(0.5, pines(foot + float2(-1, 2 + i) / d, tall, i + 5.0)));
        float3 needles = hex(i == 0 ? 0x335a92 : i == 1 ? 0x1c3866 : 0x0e1f40);
        if (tree > 0) color = cap > 0 ? hex(i == 0 ? 0xa4c4ec : i == 1 ? 0xc8def8 : 0xe2f0ff) : needles;
        if (i == 1) { // the cabin stands between the trees
            float2 c = cell - float2(floor(home * d), floor((0.235 + 0.030 * sin((home + 3.1) * 2.2 + 0.5)) * d) - 1);
            float eave = 23 - abs(c.x);
            if (c.x >= 7 && c.x <= 10 && c.y > 12 && c.y < 25) color = hex(c.y > 22 ? 0xf2f8ff : 0x5a3438);
            if (abs(c.x) <= 15 && c.y >= 0 && c.y < eave) {
                color = fmod(c.y, 3) < 1 ? hex(0x5a2f2a) : hex(0x8a4a34);
                bool pane = c.y >= 4 && c.y <= 9 && (c.x >= -11 && c.x <= -6 || c.x >= 5 && c.x <= 10);
                if (pane) color = c.x == -8 || c.x == 7 || c.y == 7 ? hex(0x6a3a28) : hex(0xffd874) * 1.15;
                if (abs(c.x) <= 2 && c.y < 10) color = hex(c.x == 1 && c.y == 5 ? 0xffd874 : 0x3c2020);
            }
            if (abs(c.x) <= 18 && c.y >= eave && c.y < eave + 4) color = hex(c.y < eave + 1 ? 0x9cbce6 : 0xf4faff);
            float up = c.y - 25, drift = c.x - 8 - round(up * 0.22 + 2 * sin(up * 0.16 - time * 0.7));
            if (up >= 0 && up < 46 && abs(drift) < 1.5 + up * 0.10 && m < 0.62 - up * 0.011) color = lerp(color, hex(0xc4d4ec), 0.7);
        }
        float under = ground - q.y;
        if (under >= 0) {
            float warm = i == 1 ? exp(-length((q - float2(home, ground)) * float2(1, 2.2)) * 11) : 0;
            color = steps(snow_, (i == 0 ? 0.55 : i == 1 ? 0.30 : 0.05) + under * (i == 2 ? 4.5 : 3.0) + 0.10 * (noise(q * float2(9, 30)) - 0.5) - 0.2 * step(under * d, 1), m);
            color = lerp(color, hex(0xffc890), step(m, warm * 1.3) * 0.60);
        }
    }
    [branch] if (marks[0].z < 4) color = snowballs(color, cell, d, m);
    for (int s = 0; s < 3; s++) { // snow that falls, the nearest largest
        float big = s == 2 ? 2 : 1, box = 15 + 5 * s;
        float2 fall = floor((cell + float2(round(3 * sin(time * 0.5 + cell.y * 0.05 + s)), floor(time * (9 + 8 * s)))) / big), id = floor(fall / box), in_ = fall - id * box;
        if (all(in_ == floor(float2(hash(id + s), hash(id + 7 + s)) * box))) color = lerp(color, hex(0xffffff), 0.65 + 0.15 * s);
    }
    return color;
}

// ---------- Pixelfall ----------

/// A press away from the waterfall lets go of a few stones there, which drop into the lake one after another.
float3 pebbles(float3 color, float2 cell, float d, float fall) {
    [loop] for (int k = 15; k >= 0; k--) {
        float4 mk = marks[k];
        if (mk.z > 3.5 || abs(mk.x - fall) <= 0.22) continue;
        float2 press = floor(mk.xy * d);
        if (abs(cell.x - press.x) > 46) continue;
        for (int i = 2; i >= 0; i--) {
            float2 from = press + (i == 0 ? 0 : i == 1 ? float2(-12, 3) : float2(10, -2));
            float h = hash(from + 8), level = floor(min(max(mk.y, 0.13), 0.13 + 0.05 * h) * d);
            float drop = max(from.y - level, 0), lands = sqrt(drop / (0.8 * d)), a = floor(mk.z * 24) / 24 - i * 0.13;
            if (a < lands) {
                float2 o = cell - float2(from.x, from.y - floor(0.8 * d * max(a, 0) * max(a, 0)));
                float r = i == 0 ? 4.2 : 3.0, far = length(o - 0.5);
                float rough = r + 1.7 * (hash(floor((o + 8) / 3) + h * 9) - 0.5);
                if (a >= 0 && far < rough) color = hex(far > rough - 1.2 ? 0x26343f : o.y - o.x > 1 ? 0xccc8a0 : o.y - o.x > -2 ? 0x8a8c7c : 0x566c69);
            } else color = pixelSplash(color, cell - float2(from.x, level), a - lands, (i == 0 ? 1.0 : 0.65) + 0.2 * saturate(drop / (0.5 * d)), h * 23);
        }
    }
    return color;
}

/// A hand held into the waterfall, at y0 for `long_` seconds since a press `a` seconds ago. x says that the water is gone at a dot, and y how white
/// the water is that the hand throws aside. The water under the hand falls away, and when the hand is gone the gap falls after it.
float2 parted(float2 q, float side, float broad, float a, float long_, float y0, float d) {
    float t = a + 0.09, after = max(a - long_, 0);
    float ragged = (hash(float2(floor(q.x * d), floor(a * 12))) - 0.5) * 5 / d;
    float bottom = y0 - 1.5 * t * t + ragged, top = y0 - 1.5 * after * after + (after > 0 ? ragged : 0);
    float2 found = 0;
    if (side < broad + 0.5 / d && q.y < top && q.y > bottom) found.x = 1;
    // Where it strikes it heaps up white.
    float dy = (q.y - top) * d;
    if (after <= 0 && side < broad + 3 / d && dy >= 0 && dy < 4 - side / broad * 2) found.y = 1;
    // Two sheets to each side, arching out and down, thinner and more broken the farther they get.
    for (int i = 0; i < 2; i++) {
        float out_ = side - broad * 0.7, speed = i ? 0.17 : 0.30, gone = out_ / speed;
        if (out_ < 0 || gone > 0.55 || gone > a + 0.05 || a - gone > long_) continue;
        float y = y0 + (i ? 0.34 : 0.19) * gone - 0.9 * gone * gone;
        float off = abs(q.y - y) * d, run = hash(float2(floor((out_ * d - time * 22 - i * 7) / 3), i + step(0, q.x - 0.5)));
        if (off < 3.8 - gone * 5 && run > gone * 1.4) found.y = max(found.y, off < 0.9 ? 1 : 0.6);
        // drops that leave it
        float2 cell = floor(float2(out_ * d / 3, (q.y - y) * d / 3 + time * 9));
        if (off < 14 * gone + 3 && hash(cell + i * 9) > 0.89) found.y = max(found.y, 0.6);
    }
    return found;
}

/// A waterfall in large dots on a clear day, with green cliffs, white clouds and a lake below.
float3 pixelFall(float2 p, float wide) {
    float d = dots(), shore = floor(0.205 * d) / d;
    float2 cell = floor(p * d), q = (cell + 0.5) / d;
    float m = mixed(cell), fall = wide * 0.565;
    const uint air[6] = { 0xe4f8ff, 0xb4e6fb, 0x84cdf6, 0x58afee, 0x3a8fdf, 0x2a70c4 };
    float3 color = steps(air, (q.y - 0.36) / 0.62, m);
    float2 at = float2(q.x * 1.5 + floor(time * 1.2) / d, q.y * 3.4);
    float heap = clouds(at, 6) + 0.018 * m, above = clouds(at + float2(-0.07, 0.20), 6);
    if (heap > 0.545 && q.y > 0.44) color = heap - above > 0.015 + 0.03 * (m - 0.5) || heap > 0.69 ? hex(0xffffff) : heap > 0.585 ? hex(0xdcecfa) : hex(0xb8d6f2);
    color = pixelPeaks(color, q, m, 0.50, 0.34, 1.25, 8.1, hex(0xa8cdea), hex(0x83b0da), hex(0xffffff), hex(0xc4dcf2));
    color = pixelPeaks(color, q, m, 0.40, 0.24, 1.9, 3.6, hex(0x74b494), hex(0x549a88), hex(0x74b494), hex(0x549a88));
    // The wall of rock, highest beside the water.
    float off = q.x - fall, side = abs(off);
    float lip = 0.665 + 0.07 * (off < 0 ? 1 : 0.4) * smoothstep(0.035, 0.12, side) - 0.95 * pow(max(side - 0.20, 0), 1.15) * (off < 0 ? 1.0 : 0.62) + 0.085 * (ridged(float2(q.x * 3.4, 5)) - 0.6) * smoothstep(0.04, 0.16, side);
    lip = floor(lip * d) / d;
    float under = lip - q.y;
    const uint rock[6] = { 0x26343f, 0x3b4e55, 0x566c69, 0x788c7c, 0xa2ac8c, 0xccc8a0 };
    if (under >= 0) {
        float2 r = float2(q.x * 6.5, q.y * 3.2 + under);
        float here = crag(r), lit = saturate(0.46 + (here - crag(r + float2(0.06, -0.05))) * 4.2);
        color = steps(rock, lit * 0.95 - 0.25 * smoothstep(0.10, 0.02, side) - 0.12 * smoothstep(0.1, 0.5, under), m);
        float hang = floor((0.018 + 0.050 * noise(float2(q.x * 26, 3)) * noise(float2(q.x * 7, 9)) * 2) * d) / d; // grass hangs over the edge
        if (under < hang) color = hex(under * d < 1 ? 0xb8e070 : m < 0.5 + (under - hang * 0.5) * 20 ? 0x4f9a50 : 0x74c05a);
        float moss = noise(q * float2(13, 30) + 4);
        if (moss > 0.70 && under > hang) color = hex(moss > 0.76 ? 0x5fa854 : 0x3f8050);
    }
    float broad = 0.030 + 0.012 * smoothstep(0.66, 0.25, q.y) + 0.006 * (noise(float2(cell.y * 0.16 + floor(time * 9) * 0.4, 2)) - 0.5);
    float2 hand = 0;
    [branch] if (marks[0].z < 3.5) {
        [loop] for (int k = 0; k < 16; k++) {
            float4 mk = marks[k];
            if (mk.z > 3.5 || abs(mk.x - fall) > 0.22) continue;
            float long_ = 0.45, y0 = mk.y;
            if (k == 0 && held > 0.5) long_ = 99, y0 = pointer.y;
            else if (k == 0 && freed <= mk.z) long_ = max(mk.z - freed, 0.45), y0 = freed_at.y;
            hand = max(hand, parted(q, side, broad, mk.z, long_, clamp(y0, shore + 0.09, 0.60), d));
        }
        if (hand.x > 0 && side < broad && under >= 0) color *= 0.72; // wet where the water was
    }
    if (side < broad && under >= 0 && hand.x <= 0) {
        float lane = hash(float2(cell.x, 1)), run = floor((cell.y + floor(time * (42 + 26 * lane))) / (5 + floor(9 * lane)));
        float white = hash(float2(run, cell.x));
        color = hex(side > broad - 0.005 ? 0x8fd4f0 : white > 0.58 ? 0xffffff : white > 0.25 ? 0xd4f2fc : 0x9cdcf4);
    }
    for (int i = 0; i < 2; i++) { // woods on the banks
        float bank = shore + (i ? -0.012 : 0.030) + (i ? 0.070 : 0.085) * smoothstep(0.16, 0.75, side) + 0.012 * sin(q.x * 7 + i);
        float tall = i ? 0.235 : 0.135, sink = tall * 1.15 * (1 - smoothstep(0.17 + 0.07 * i, 0.30 + 0.12 * i, side));
        float2 foot = float2(q.x + i * 4 + 2, q.y - bank + sink);
        float tree = step(0.5, pines(foot, tall, 9.0 + i)), cap = tree - min(tree, step(0.5, pines(foot + float2(-2, 1) / d, tall, 9.0 + i)));
        if (tree > 0) color = hex(i ? (cap > 0 ? 0x3f8f5c : 0x1a4f48) : (cap > 0 ? 0x74b878 : 0x3a8068));
        if (q.y < bank && side > 0.12) color = hex(i ? (m < 0.35 ? 0x3f8f50 : 0x2f7a4c) : 0x5cab5c);
    }
    if (q.y < shore) {
        const uint lake_[6] = { 0xa6e6f0, 0x68c8e4, 0x3fa4d4, 0x2c82bc, 0x2265a0, 0x1b4c80 };
        float t = (shore - q.y) / shore, row = cell.y;
        float long_ = 4 + floor(20 * t), seg = floor((cell.x + sign(off) * -floor(time * (2 + 5 * hash(float2(row, 4)))) + 60 * hash(float2(row, 6))) / long_), h = hash(float2(seg, row));
        color = steps(lake_, 0.12 + t * 0.85 + 0.17 * step(0.80, h) - 0.17 * step(h, 0.16), m);
        if (side < 0.035 + 0.10 * t && h > 0.42) color = hex(h > 0.75 ? 0xffffff : 0xc4eef8);
        float rings = (side * 0.9 + t * 0.35) * 12 - time * 0.5;
        if (frac(rings) < 0.10 && side < 0.45 - 0.1 * t && h > 0.35) color = lerp(color, hex(0xe8fbff), 0.65);
    }
    float foam = noise(float2(cell.x * 0.28, cell.y * 0.28 - time * 2.2)) + 0.4 * (m - 0.5), mist = exp(-length((q - float2(fall, shore + 0.006)) * float2(0.75, 1.7)) * 13);
    if (foam * 0.55 + mist > 0.98) color = hex(foam > 0.5 ? 0xffffff : 0xd8f2fc);
    else color = lerp(color, hex(0xf0fbff), step(m, mist * 0.85) * 0.50);
    if (hand.y > 0) color = hex(hand.y > 0.9 ? 0xffffff : side > broad + 0.05 ? 0xbfe8fa : 0xd4f2fc);
    [branch] if (marks[0].z < 3.5) color = pebbles(color, cell, d, fall);
    // Grass and flowers close to us.
    float near = floor((0.035 + 0.085 * pow(abs(q.x / wide - 0.52) * 2, 2) + 0.012 * noise(float2(q.x * 12, 8)) + 0.028 * hash(float2(cell.x, 2)) * hash(float2(cell.x, 7))) * d) / d;
    if (q.y < near) {
        float h = hash(float2(floor(cell.x / 2), floor(cell.y / 2) + 3));
        color = h > 0.972 ? hex(h > 0.99 ? 0xfff0a0 : h > 0.981 ? 0xff8fb8 : 0xffffff) : hex((near - q.y) * d < 2 ? 0x57b058 : hash(cell) > 0.80 ? 0x3c9050 : 0x2a7048);
    }
    return color;
}

// ---------- Räfflat ljus ----------

/// Soft light that moves slowly behind ribbed glass. The pointer carries a light of its own behind the glass, and a press leaves a warm lamp there.
float3 flutedLight(float2 p, float wide) {
    const float many = 19;
    float x = p.x * many, cell = floor(x), in_ = frac(x) - 0.5;
    // Each rib is a small lens that shows a narrow strip of what lies behind it, turned around.
    float2 q = float2((cell + 0.5 - in_ * 1.9) / many, p.y + 0.012 * in_);
    float slow = time * 0.03;
    float2 w = q + 0.16 * float2(sin(slow * 1.3 + q.y * 2.1), cos(slow * 1.1 + q.x * 1.7));
    float2 c = w - float2(wide * (0.40 + 0.08 * sin(slow)), 0.52 + 0.06 * cos(slow * 0.8));
    float bend = atan2(c.y, c.x);
    float sweep = exp(-pow((length(c * float2(0.75, 1.1)) - 0.46 - 0.07 * sin(bend * 2 + slow * 2)) / 0.15, 2)) * smoothstep(-0.9, 0.6, sin(bend - 0.6 + slow));
    float haze = clouds(w * 1.2 + float2(slow, -slow * 0.7), 4);
    float light_ = saturate(0.10 + 0.95 * sweep + 0.70 * (haze - 0.42) + 0.30 * exp(-dot(c, c) * 1.6) + 0.35 * smoothstep(0.2, -0.5, q.x - wide * 0.15) * (1 - p.y));
    float2 to = (q - pointer) * float2(1.0, 0.75);
    light_ = saturate(light_ + alive * 0.85 * exp(-dot(to, to) * 16) + saturate(flow.z) * 0.3);
    float3 color = lerp(hex(0x0a0b0e), hex(0x7c7f8c), smoothstep(0.04, 0.55, light_));
    color = lerp(color, hex(0xf3f4f8), smoothstep(0.52, 0.96, light_));
    // The lamps that were left: each drifts away from the glass, so it spreads and weakens, and cools from white to ember as it goes.
    [branch] if (marks[0].z < 7) [loop] for (int k = 0; k < 16 && marks[k].z < 7; k++) {
        float age = marks[k].z;
        float2 d = (q - marks[k].xy + float2(0, 0.012 * age)) * float2(1.0, 0.75);
        float power = smoothstep(0.0, 0.09, age) * (exp(-age / 2.6) + 0.45 * exp(-age * 6)) * smoothstep(7.0, 5.0, age);
        float r = dot(d, d) / (0.0050 + 0.0035 * age);
        float3 warm = lerp(hex(0xff9a2e), hex(0xb83a1c), smoothstep(0.3, 4.5, age));
        color = lerp(color, warm, saturate(1.7 * power * exp(-r * 0.62)));
        color = lerp(color, hex(0xffe9bc), saturate(1.2 * power * exp(-r * 3.6)));
    }
    // The rib is round: lighter in its middle and darker at its sides, with a thin bright edge and a dark groove between it and the next.
    float round_ = sqrt(saturate(1 - 4 * in_ * in_));
    color *= 0.70 + 0.40 * round_ + 0.06 * in_;
    color += hex(0xffffff) * smoothstep(0.035, 0.0, abs(in_ + 0.37)) * (0.05 + 0.14 * light_);
    color *= 1 - 0.40 * smoothstep(0.44, 0.5, abs(in_));
    return color;
}

// ---------- stills: cold light ----------

/// Daylight through blinds on a cool wall: a quiet, cold light, as in an office early in the day.
float3 coldLight(float2 p, float wide, int n) {
    const uint c[18] = { 0xdfe4ea, 0x9aa3ae, 0xffffff,  0x7f93ad, 0x2f3c52, 0xd6e6ff,  0x3a3d44, 0x15171b, 0xc8ccd4,  0xe9ebee, 0xb4bac2, 0xffffff,  0xcfe2dc, 0x7d968f, 0xf4fffb,  0x23324a, 0x0c121c, 0x9fb8e0 };
    float3 wall = hex(c[n * 3]), shade = hex(c[n * 3 + 1]), sun = hex(c[n * 3 + 2]);
    float2 lamp = float2(wide * (0.30 + 0.10 * (n % 3)), 0.95);
    float3 color = lerp(shade, wall, saturate(1.1 - length((p - lamp) * float2(0.5, 0.8)) * 0.9));
    // The window falls on the wall as a slanted patch, cut into slats.
    float lean = 0.42 + 0.08 * (n % 2), x = p.x - wide * (0.22 + 0.06 * n) + (p.y - 0.5) * lean;
    float inside = smoothstep(0.0, 0.025, x) * smoothstep(wide * 0.52, wide * 0.48, x) * smoothstep(0.08, 0.14, p.y) * smoothstep(0.96, 0.88, p.y);
    float slat = frac((p.y + x * 0.10) * 15);
    float light_ = inside * smoothstep(0.30, 0.38, slat) * smoothstep(0.92, 0.84, slat);
    float blur = smoothstep(0.0, 0.6, p.y); // the shadow gets softer far from the window
    light_ = lerp(light_, inside * 0.55, blur * 0.35);
    color = lerp(color, lerp(color, sun, 0.75) * 1.08, light_);
    // A leaf of a plant in the window, as a soft shadow.
    float2 leaf = turned(p - float2(wide * (0.55 + 0.06 * n), 0.42), 0.6 + 0.3 * n);
    float stem = abs(leaf.x - 0.04 * sin(leaf.y * 6)) - 0.004;
    float blade = length(leaf / float2(0.06, 0.20)) - 1;
    color *= 1 - 0.18 * smoothstep(0.04, -0.06, min(blade * 0.1, stem)) * step(n, 4) * inside;
    return color * (0.985 + 0.03 * hash(floor(p * size.y)));
}

// ---------- stills in large dots ----------

/// A lake below mountains in large dots, in eight colours of the sky.
float3 pixelLand(float2 p, float wide, int n) {
    const uint c[64] = { // the sky from the ground to the top, then the sun, and the woods close to us
        0xffd28a, 0xff9a6a, 0xe8607c, 0x9c4792, 0x50378a, 0x23235c, 0xfff0b4, 0x1c1436,  0x8fc0f0, 0x5f90d8, 0x4068b8, 0x2a4690, 0x1a2c68, 0x0d1840, 0xf6f4e4, 0x081028,
        0xe8fae0, 0xb4ecd0, 0x78d4c4, 0x48b0b4, 0x2f86a0, 0x24608a, 0xfffff0, 0x103c44,  0xffe6ec, 0xffc0d4, 0xf494bc, 0xcc70b0, 0x9254a0, 0x5c3c88, 0xfff8f0, 0x3a1c4c,
        0xffe9b0, 0xfcc878, 0xee9a54, 0xd06c48, 0x9a4448, 0x5c2a44, 0xfffbe0, 0x2c1420,  0xf4fbff, 0xd4ecf8, 0xa8d4ee, 0x7cb4de, 0x5490c8, 0x386cac, 0xffffff, 0x1c3a5c,
        0xff8ae0, 0xd858e0, 0x9040d8, 0x5430b8, 0x2c2088, 0x121050, 0x6ff4ff, 0x0c0830,  0xf0f0f0, 0xcccccc, 0xa0a0a4, 0x74747a, 0x48484e, 0x26262a, 0xffffff, 0x0c0c0e };
    uint air[6];
    for (int k = 0; k < 6; k++) air[k] = c[n * 8 + k];
    float3 sun_ = hex(c[n * 8 + 6]), dark = hex(c[n * 8 + 7]);
    float d = dots(), shore = floor(0.27 * d);
    float2 cell = floor(p * d), o = cell;
    if (n % 2) o.x = floor(wide * d) - o.x;
    float2 from = o;
    float down = shore - o.y, t = down / shore;
    if (down > 0) {
        o.y = shore + floor(down * 1.35);
        o.x += round((0.4 + 2 * t) * sin(from.y * 2.3 + 4 * hash(float2(from.y, n))));
    }
    float2 q = (o + 0.5) / d;
    float m = mixed(o);
    float3 color = steps(air, (q.y - 0.34) / 0.62, m);
    if (n == 0 || n == 1 || n == 3 || n == 6) color += stars(q * 1.1 + n) * step(0.66, q.y) * 1.1;
    float2 at = float2(wide * (0.60 + 0.03 * (n % 3)), 0.655 + 0.035 * (n % 4));
    float big = n % 3 == 0 ? 0.115 : 0.075, away = length(q - at);
    color = lerp(color, lerp(sun_, hex(air[1]), 0.4), 0.38 * step(away, big * 1.45 + 0.03 * m));
    if (away < big) color = n == 6 && frac((q.y - at.y) * 34) < saturate((at.y - q.y) / big + 0.15) * 0.7 ? color : sun_;
    float2 cloud = pixelClouds(q + float2(n * 3.1, 0), m, 0.42 + 0.02 * (n % 3)) * step(0.50, q.y);
    color = lerp(lerp(color, hex(air[3]), cloud.x * 0.55), lerp(hex(air[0]), sun_, 0.5), cloud.y * 0.75);
    float3 a = hex(air[1]), b = hex(air[2]), e = hex(air[4]);
    color = pixelPeaks(color, q, m, 0.50, 0.42, 1.25, n * 2.3 + 1.1, lerp(a, b, 0.55), lerp(b, e, 0.45), lerp(hex(air[0]), sun_, 0.65), lerp(a, e, 0.28));
    color = pixelPeaks(color, q, m, 0.40, 0.32, 1.8, n * 3.7 + 5.2, lerp(b, e, 0.55), lerp(e, dark, 0.22), lerp(a, b, 0.3), lerp(b, e, 0.40));
    float mist = step(m, (0.43 - q.y) * 8) * step(0.5, noise(float2(q.x * 3 + n, q.y * 24)) + 0.30);
    color = lerp(color, lerp(a, hex(air[0]), 0.4), mist * 0.55);
    float bank = 0.285 + 0.020 * sin(q.x * 3 + n), back = max(step(0.5, pines(float2(q.x + n, q.y - bank), 0.080, n + 4.0)), step(q.y, bank));
    color = lerp(color, lerp(e, dark, 0.50), back);
    if (down > 0) {
        float long_ = 4 + floor(24 * t), h = hash(float2(floor((from.x + 40 * hash(float2(from.y, 3))) / long_), from.y + n));
        color = lerp(color, e, 0.24 + 0.22 * t);
        color = lerp(color, h > 0.5 ? lerp(a, sun_, 0.5) : e, step(0.86, h) * 0.45 + step(h, 0.10) * 0.45);
        if (abs(q.x - at.x) < 0.03 + 0.16 * t && h > 0.55) color = lerp(color, sun_, 0.70);
    } else if (down > -1) color = lerp(a, sun_, 0.4);
    // The shore on our side, with spruces that frame the picture.
    float2 w = (from + 0.5) / d;
    float aside = smoothstep(0.35, 1.0, abs(w.x / wide - 0.56) * 2), ground = 0.030 + 0.15 * aside * aside + 0.012 * noise(float2(w.x * 9, n));
    float wood = step(0.5, pines(float2(w.x + n * 2 + 1, w.y - ground + 0.42 * (1 - smoothstep(0.10, 0.75, aside))), 0.42, n + 7.0));
    if (wood > 0 || w.y < ground + floor(hash(float2(from.x, n)) * 3) / d) color = wood < 1 && hash(from) > 0.86 ? lerp(dark, e, 0.35) : dark;
    return color;
}

// ---------- Solnedgång ----------

/// Mountains folded out of flat triangles. x is how far under the ridge, y the light on the triangle and z the line around it.
float3 folded(float2 p, float base, float high, float w, float seed) {
    float x = p.x / w, i = floor(x);
    float top = base + high * lerp(hash(float2(i, seed)), hash(float2(i + 1, seed)), x - i);
    float down = (top - p.y) / (w * 0.80);
    float3 ways = float3(x - 0.5 * down, x + 0.5 * down, down), cell = floor(ways), near = 0.5 - abs(frac(ways) - 0.5), line_ = near / max(fwidth(ways), 1e-5);
    return float3(top - p.y, hash(cell.xy + cell.z * 3.7 + seed), 1 - smoothstep(0.4, 1.5, min(line_.x, min(line_.y, line_.z))));
}

/// A sun in stripes going down behind folded mountains, over a mirror with lines of light that come towards you.
float3 retroSun(float2 p, float wide) {
    const float horizon = 0.36, r = 0.255;
    // A press lets the sun sink, heavily, and after a while it floats up again.
    float set = 0;
    [branch] if (marks[0].z < 6) {
        [loop] for (int k = 0; k < 16; k++) {
            float a = marks[k].z;
            set = max(set, (1 - (1 + 5 * a) * exp(-5 * a)) * (1 - smoothstep(1.4, 5.5, a)));
        }
    }
    float2 sun = float2(wide * 0.5, horizon + 0.215 - 0.33 * set);
    float bright = 1 + 0.9 * set; // the neon takes over while it is down
    float2 q = float2(p.x, p.y < horizon ? 2 * horizon - p.y : p.y); // the floor mirrors what is above it
    float up = saturate((q.y - horizon) / (1 - horizon));
    float3 color = lerp(lerp(hex(0xff8a5c), hex(0xd02a86), smoothstep(0.0, 0.40, up)), hex(0x2c0f5e), smoothstep(0.25, 0.75, up));
    color = lerp(color, hex(0x0b0524), smoothstep(0.60, 1.05, up));
    color += (stars(q) + 0.6 * stars(q * 1.8 + 3)) * smoothstep(0.40 - 0.28 * set, 0.75 - 0.35 * set, up) * (0.9 + 0.8 * set);
    float strip = clouds(float2(q.x * 1.3 + time * 0.006, q.y * 13), 5);
    color = lerp(color, hex(0xff7a9c), smoothstep(0.50, 0.70, strip) * smoothstep(0.10, 0.3, up) * smoothstep(0.75, 0.4, up) * 0.45);
    color = lerp(color, color * float3(0.30, 0.22, 0.66), set * smoothstep(-0.08, 0.36, up)); // dusk comes down from above
    float d = length(q - sun), along = (horizon + 0.265 - q.y) / r, band = frac((q.y - horizon) * 23 - time * 0.10);
    float cut = along > 0 ? smoothstep(0.02, -0.02, band - saturate(along * 0.62)) : 0;
    color += hex(0xff4f9a) * exp(-max(d - r, 0) * 6) * 0.34;
    color += hex(0xff7a4a) * exp(-abs(q.x - sun.x) * 2.6 - (q.y - horizon) * 9) * set * 0.75; // the afterglow where it went down
    float3 lit = lerp(hex(0xff2d8a), hex(0xffe45c), smoothstep(-0.85, 0.85, (q.y - sun.y) / r - 1.3 * set)); // redder as it sinks
    color = lerp(color, lit * 1.15, crisp(r - d) * (1 - cut));
    float aside = smoothstep(0.12, 0.62, abs(q.x - sun.x));
    for (int i = 0; i < 2; i++) {
        float3 f = folded(q + float2(i * 3.3, 0), horizon - 0.02, (i ? 0.17 : 0.30) * aside, i ? 0.105 : 0.135, 4 + i * 5);
        float3 side = lerp(hex(i ? 0x14062e : 0x2a0d4c), hex(i ? 0x4a1468 : 0x7a2482), f.y * f.y);
        side += hex(0xff5aa8) * exp(-f.x * 30) * 0.22 * (1 - aside * 0.5);
        side += hex(i ? 0x38d8ff : 0xff5ac8) * f.z * (i ? 0.42 : 0.26) * bright;
        color = lerp(color, side, crisp(f.x));
    }
    if (p.y < horizon) {
        float down = horizon - p.y, depth = 0.08 / (down + 0.0005);
        color = lerp(color * 0.42, hex(0x0a0320), saturate(0.30 + down * 1.4));
        float2 g = float2((p.x - sun.x) * depth * 7, depth * 2.4 + time * 0.8), w = fwidth(g), near = 0.5 - abs(frac(g) - 0.5);
        float grid = max(1 - smoothstep(0, w.x * 1.4, near.x), 1 - smoothstep(0, w.y * 1.4, near.y));
        float halo = exp(-near.x / max(w.x, 1e-4) * 0.16) + exp(-near.y / max(w.y, 1e-4) * 0.16);
        float far = exp(-depth * 0.10);
        color += (hex(0xff4fd0) * grid * 0.95 + hex(0xc03ad8) * halo * 0.13) * far * bright;
    }
    return color + hex(0xff8ab0) * exp(-abs(p.y - horizon) * 42) * 0.42; // haze along the horizon
}

// ---------- Hajen ----------

/// A curved fin with its root at the origin, pointing up and leaning to the right.
float sharkFin(float2 p, float2 r) {
    p /= r;
    p.x -= 0.62 * p.y * abs(p.y);
    float half_ = 0.60 * sqrt(saturate(1 - p.y)) * (1 - 0.35 * saturate(p.y));
    return max(max(abs(p.x) - half_, p.y - 1), -p.y - 0.4) * min(r.x, r.y) * 0.6;
}

/// Light that falls through water and shakes on what it meets.
float caustic(float2 p) {
    float t = time * 0.6;
    float a = sin(p.x + 1.3 * sin(p.y * 1.3 + t)) + sin(p.y * 1.1 + 1.2 * sin(p.x * 0.9 - t * 0.8));
    float b = sin(p.x * 1.7 - 1.1 * sin(p.y * 1.9 - t * 0.7) + 2) + sin(p.y * 1.6 + sin(p.x * 1.4 + t * 0.9) + 1);
    return pow(saturate(1 - abs(a) * 0.8), 6) + pow(saturate(1 - abs(b) * 0.8), 6) * 0.7;
}

/// How thick the shark is, from its nose (0) to where the tail begins (1).
float sharkHeight(float along) {
    float s = saturate(along);
    return 0.50 * sqrt(s) * (1 - s) + 0.035 * s;
}

/// How far the back of the shark swings from side to side as it swims.
float sharkSway(float x) { return 0.08 * sin(x * 2.4 + time * 2.2) * smoothstep(0.25, -1.1, x); }

float sharkMin(float a, float b, float k) {
    float h = saturate(0.5 + 0.5 * (b - a) / k);
    return lerp(b, a, h) - k * h * (1 - h);
}

/// A flat shape given as a distance in its own plane, made thick.
float sharkPlate(float d, float z, float thick) {
    float2 w = float2(d, abs(z) - thick);
    return min(max(w.x, w.y), 0) + length(max(w, 0));
}

/// Where the shark's body is in its own frame: the nose along +x, the back along +y.
void sharkFrame(float3 l, out float along, out float high, out float middle, out float z) {
    along = saturate((0.55 - l.x) / 1.5);
    high = 1.34 * sharkHeight(along) * (0.72 + 0.28 * smoothstep(0, 0.13, along));
    middle = 0.045 * smoothstep(0.18, 0, along) - 0.04 * sin(PI * along);
    z = l.z - sharkSway(l.x);
}

/// How far a point in the shark's own frame is from it. eye is how far it is from an eye.
float sharkMap(float3 l, out float eye) {
    float along, high, middle, z;
    sharkFrame(l, along, high, middle, z);
    float2 yz = float2(l.y - middle, z);
    float2 r = max(float2(high * (yz.x > 0 ? 0.92 : 1.08), high * 0.85), 0.01);
    float d = (length(yz / r) - 1) * min(r.x, r.y);
    // A softened cone keeps the tip continuous even in front of the nose.
    float nose = sqrt(dot(yz, yz) + 0.0016) - 0.04 + 0.83 * (l.x - 0.55);
    d = lerp(nose * 0.74, d, smoothstep(0.055, 0.14, along));
    d = max(d, -0.97 - l.x);

    float2 back = l.xy - float2(-0.12, 0.13);
    float fins = sharkPlate(sharkFin(back * float2(-1, 1), float2(0.23, 0.32)), z, 0.004 + 0.03 * saturate(1 - back.y / 0.3));
    float2 t = l.xy - float2(-0.92, 0.0);
    float upper = max(-t.y, sharkFin(turned(t, -0.40) * float2(-1, 1), float2(0.18, 0.46)));
    float lower = max(t.y, sharkFin(turned(t, 0.40) * float2(-1, -1), float2(0.13, 0.28)));
    fins = min(fins, sharkPlate(sharkMin(upper, lower, 0.045), z, 0.004 + 0.02 * saturate(1 - length(t) / 0.4)));
    // Fold the paired fins onto one side before measuring their span.
    float3 f = float3(l.xy, abs(l.z)) - float3(0.102, -0.165, 0.127);
    f.y -= 0.65 * f.z * (0.38 - f.z);
    float3 span = normalize(float3(-0.06, -0.69 + 0.12 * sin(time * 1.6), 0.82));
    float3 chord = normalize(float3(1, 0, 0) - span * span.x);
    float2 at = float2(dot(f, chord), dot(f, span));
    float blade = sharkFin(at * float2(-1, 1), float2(0.175, 0.51));
    float thick = 0.004 + 0.036 * saturate(1 - at.y / 0.51);
    fins = min(fins, sharkPlate(blade, dot(f, cross(span, chord)), thick * 0.46) - 0.48 * thick);
    float2 pelvic = float2(-l.x - 0.52, -l.y - 0.16);
    fins = min(fins, sharkPlate(sharkFin(pelvic, float2(0.105, 0.115)), abs(z) - 0.064, 0.014));
    d = sharkMin(d, fins, 0.048);
    eye = length(float3(l.xy, abs(l.z)) - float3(0.37, 0.047, 0.144)) - 0.04;
    return min(d, eye);
}

/// The colour of the shark where a ray met it: l in its own frame, n and w in the world.
float3 sharkSkin(float3 l, float3 n, float3 w, bool isEye, float ao, float open) {
    float along, high, middle, z;
    sharkFrame(l, along, high, middle, z);
    float around = atan2(z, l.y - middle); // 0 on the back, ±PI under the belly
    float up = cos(around);
    bool fin = length(float2((l.y - middle) / 1.08, z / 0.85)) > high + 0.012;

    // Dark above and white below, with a ragged line between them and specks along it.
    float2 uv = float2(l.x - abs(z) * 0.6, l.y);
    float grain = noise(uv * 125);
    float line_ = -0.077 - 0.36 * smoothstep(0.1, 0.5, along)
        + (noise(uv * 32) - 0.5) * 0.32 + (grain - 0.5) * 0.20;
    float under = smoothstep(0.11, -0.11, up - line_);
    float2 g = uv * 64, id = floor(g);
    float speck = smoothstep(0.24, 0.08, length(frac(g) - 0.25 - 0.5 * float2(hash(id), hash(id + 5))))
        * step(0.6, hash(id + 8)) * smoothstep(0.4, 0, abs(up - line_));
    const float3 top = float3(0.055, 0.24, 0.45), belly = float3(0.84, 0.93, 0.99);
    float3 albedo = lerp(top * (0.74 + 0.4 * noise(uv * 18) + grain * 0.16), belly, under) * (1 - 0.53 * speck);
    float enamel = 0, gullet = 0;
    float3 inside = 0;
    if (fin) albedo = lerp(top * 0.95, float3(0.42, 0.60, 0.74), saturate(-n.y));
    if (isEye) albedo = float3(0.008, 0.010, 0.016);
    else if (!fin) {
        // Gill slits pressed in on the sides.
        for (int k = 0; k < 4; k++) {
            float slit = smoothstep(0.010, 0.003, abs(l.x - (0.25 - 0.045 * k) - 0.03 * up * up));
            albedo *= 1 - 0.5 * slit * smoothstep(0.75, 0.45, abs(up + 0.05));
        }
        // A smile round the lower front of the head, its corners further back, and two teeth.
        float smile = l.y + 0.079 - 1.32 * z * z;
        float width = smoothstep(0.167, 0.15, abs(z)) * smoothstep(0.31, 0.35, l.x);
        float lips = width * smoothstep(0.009, 0.003, abs(smile));
        float tooth = abs(abs(z) - 0.053) - 0.015 - 0.49 * smile;
        albedo *= 1 - 0.33 * width * smoothstep(0.028, 0, abs(smile));
        albedo = lerp(albedo, float3(0.13, 0.035, 0.07), lips);
        enamel = width * smoothstep(0.003, -0.002, tooth) * smoothstep(0.003, -0.002, smile);
        albedo *= 1 - 0.46 * width * smoothstep(0.011, 0, tooth) * step(smile, 0);
        // Open: the jaw drops from the smile, with a dark throat, a tongue and a row of teeth above and below.
        float drop = 0.125 * open * saturate(1 - z * z / 0.027);
        [branch] if (drop > 0.002) {
            float up_ = smile + drop; // from the lower lip
            gullet = width * smoothstep(0.003, -0.003, smile) * smoothstep(-0.003, 0.003, up_);
            inside = lerp(float3(0.045, 0.002, 0.010), float3(0.50, 0.070, 0.095), smoothstep(0.55, 0.30, up_ / drop + abs(z) * 3));
            float above = smile + min(0.040, drop * 0.55) * (1 - 2 * abs(frac(z * 22 + 0.5) - 0.5));
            float below = min(0.030, drop * 0.40) * (1 - 2 * abs(frac(z * 22) - 0.5)) - up_;
            inside = lerp(inside, float3(0.80, 0.86, 0.88), smoothstep(-0.003, 0.003, max(above, below)));
            albedo = lerp(albedo, float3(0.13, 0.035, 0.07), width * smoothstep(0.011, 0.004, abs(up_))); // the lower lip
        }
    }

    float3 toLight = normalize(float3(-0.45, 0.85, -0.35)), toEye = float3(0, 0, -1);
    float diffuse = saturate(dot(n, toLight) * 0.55 + 0.45);
    float3 color = albedo * (float3(0.28, 0.39, 0.48) + 0.94 * diffuse * diffuse) * ao;
    if (!isEye) {
        color = lerp(color, float3(0.78, 0.88, 0.93) * (0.88 + 0.12 * n.y), enamel);
        float2 water = float2(w.x + w.y * 0.62, w.z - w.y * 0.85) * 45;
        float drift = time * 0.13;
        water += 0.32 * sin(water.yx * 1.8 + drift);
        float2 glints = sin(water + 0.84 * sin(water.yx * 1.2 + drift));
        float c = smoothstep(0.23, 0, min(abs(glints.x), abs(glints.y)));
        float light = smoothstep(0.42, 0.94, diffuse) * ao * (fin ? 0.65 : 1 - under);
        color += float3(0.31, 0.62, 0.82) * (c * light);
    } else {
        color += float3(0.16, 0.09, 0.055) * smoothstep(-0.25, -0.8, n.y);
        color += float3(0.08, 0.19, 0.27) * saturate(n.y);
    }
    color += pow(saturate(dot(n, normalize(toLight + toEye))), isEye ? 62 : 50) * (isEye ? 1.7 : 0.23);
    color += pow(1 - saturate(dot(n, toEye)), 3) * float3(0.20, 0.56, 0.78) * (fin ? 0.8 : 0.56); // water light round the edge
    color = lerp(color, inside, gullet);
    return lerp(color, float3(0.03, 0.17, 0.34), 0.06);
}

/// How light the rim and the glint of one bubble make this dot.
float sharkBubble(float2 off, float r) {
    return smoothstep(1.6 / size.y, 0, abs(length(off) - r)) * 0.75 + smoothstep(r * 0.5, 0, length(off - r * float2(-0.35, 0.4))) * 0.9;
}

/// A round little shark that swims to and fro in deep blue water, under light that falls in from above.
float3 chubbyShark(float2 p, float wide) {
    // The deep sea, lightest up at the left where the light comes in.
    float3 color = lerp(float3(0.004, 0.018, 0.060), float3(0.020, 0.150, 0.330), smoothstep(-0.1, 1.1, p.y + 0.25 * (1 - p.x / wide)));
    float2 from = float2(-0.05 * wide, 1.30), away = p - from;
    float angle = atan2(away.x, -away.y);
    float rays = pow(saturate(noise(float2(angle * 14 + time * 0.05, time * 0.08)) * noise(float2(angle * 33 - time * 0.04, 3 + time * 0.06)) * 2.2), 1.5);
    float fall = exp(-length(away) * 0.95);
    color += rays * fall * float3(0.10, 0.55, 0.75);
    color += float3(0.02, 0.18, 0.28) * exp(-length(away) * 1.6); // the glow where it comes in
    // The time stands in the water, with the light falling over it, and the specks, the bubbles and the shark pass in front.
    color = behindClock(color, p, wide, 0.50, 0.30, float3(0.76, 0.89, 1.0) + rays * fall * float3(0.10, 0.30, 0.35), 0.85);

    // Specks that drift in the water.
    float2 g = p * 46 + float2(time * 0.10, time * 0.05), id = floor(g);
    float speck = smoothstep(0.08, 0.0, length(frac(g) - 0.5 - (float2(hash(id), hash(id + 3)) - 0.5) * 0.6)) * step(0.86, hash(id + 9));
    color += speck * float3(0.08, 0.19, 0.27) * (0.3 + 0.7 * p.y);

    // It swims slowly to one side and back, and turns round at the ends.
    float swim = time * 0.045;
    float facing = clamp(cos(swim) * 3.2, -1, 1);
    float2 body = float2(wide * (0.5 + 0.28 * sin(swim)), 0.40 + 0.045 * sin(time * 0.31));
    // Seen a little from the front, like a real fish, and it lifts its nose toward the pointer.
    float yaw = -0.5 * PI + 0.56 * facing;
    // A press and it opens its mouth wide, lifting its head, and snaps it shut again.
    float open = 0;
    [branch] if (marks[0].z < 1.4) {
        [loop] for (int m = 0; m < 16; m++) {
            float age = marks[m].z;
            open = max(open, smoothstep(0.0, 0.16, age) * (1 - smoothstep(1.0, 1.25, age)));
        }
    }
    float pitch = -0.16 + clamp(alive * (pointer.y - body.y) * 0.6, -0.25, 0.25) + 0.15 * open;
    float3 ax = float3(cos(yaw) * cos(pitch), sin(pitch), sin(yaw) * cos(pitch));
    float3 ay = float3(-cos(yaw) * sin(pitch), cos(pitch), -sin(yaw) * sin(pitch));
    float3x3 toShark = float3x3(ax, ay, cross(ax, ay));
    const float big = 0.40; // how large one unit of the shark is on the screen
    float3 centre = float3(body, 0);

    // Bubbles rise from its mouth.
    float2 mouth = (centre + big * (ax * 0.47 - ay * 0.089)).xy;
    for (int b = 0; b < 7; b++) {
        float seed = hash(float2(b, 17)), up = frac(time * (0.05 + 0.05 * seed) + seed);
        float2 at = mouth + float2(0.05 * sin(up * 9 + seed * 20) + 0.04 * (seed - 0.5), up * 0.9);
        float r = 0.004 + 0.011 * hash(float2(b, 4)) * (0.6 + up);
        color += sharkBubble(p - at, r) * float3(0.55, 0.85, 1.0) * (1 - up * 0.6);
    }

    // The shark itself, found by walking along a ray into the screen. Most of the picture
    // is water outside the ball it fits in, and there it costs nothing.
    float3 ball = centre - ax * 0.40 * big;
    float reach = 1.15 * big, off = length(p - ball.xy);
    [branch] if (off < reach) {
        float depth = sqrt(reach * reach - off * off);
        float3 from = float3(p, ball.z - depth);
        float travel = 0, nearest = 1e9, nearAt = 0, eye;
        bool hit = false;
        for (int i = 0; i < 72; i++) {
            float d = sharkMap(mul(toShark, from + float3(0, 0, travel) - centre) / big, eye) * big;
            if (d < nearest) { nearest = d; nearAt = travel; }
            if (d < 0.0003) { hit = true; break; }
            travel += d * 0.8;
            if (travel > 2 * depth) break;
        }
        float cover = hit ? 1 : saturate(1 - nearest * size.y / 1.5);
        [branch] if (cover > 0) {
            float3 w = from + float3(0, 0, hit ? travel : nearAt);
            float3 l = mul(toShark, w - centre) / big;
            const float2 e = float2(0.002, -0.002);
            float e0, e1, e2, e3, eyeHere;
            float3 n = normalize(e.xyy * sharkMap(mul(toShark, w + e.xyy - centre) / big, e0) + e.yyx * sharkMap(mul(toShark, w + e.yyx - centre) / big, e1)
                + e.yxy * sharkMap(mul(toShark, w + e.yxy - centre) / big, e2) + e.xxx * sharkMap(mul(toShark, w + e.xxx - centre) / big, e3));
            float here = sharkMap(l, eyeHere);
            float ao = saturate(0.45 + 0.55 * sharkMap(l + mul(toShark, n) * 0.08, e0) / 0.08);
            color = lerp(color, sharkSkin(l, n, w, eyeHere <= here + 1e-4, ao, open), cover);
        }
    }
    // And each press has it blow a cloud of them, which wobble upwards.
    [branch] if (marks[0].z < 3.5) {
        [loop] for (int m = 0; m < 6; m++) {
            float age = marks[m].z;
            [branch] if (age < 3.5 && abs(p.x - mouth.x) < 0.22 && p.y > mouth.y - 0.08) {
                for (int b = 0; b < 12; b++) {
                    float seed = hash(float2(b, 41 + m)), other = hash(float2(b, 63 + m));
                    float t = max(age - 0.45 * other, 0), burst = 1 - exp(-t * 3.5);
                    float2 at = mouth + float2((seed - 0.5) * 0.20 * burst + 0.012 * sin(t * 8 + seed * 30) * burst, (0.16 + 0.20 * other) * t + (0.02 + 0.07 * hash(float2(b, 7))) * burst);
                    float r = (0.005 + 0.016 * seed * seed) * (0.5 + 0.5 * burst);
                    float here = smoothstep(0.0, 0.08, t) * (1 - smoothstep(1.7, 3.0, t));
                    color += sharkBubble(p - at, r) * float3(0.60, 0.88, 1.0) * here;
                }
            }
        }
    }
    return color;
}

// ---------- Julgran ----------

static const float3 FIR_FOOT = float3(0.655, 0.115, 0.735); // how far to the right, how far up, and how high it is
static const int TIERS = 9;

/// Where a tier of the tree begins, how high it is and how far it reaches to each side, in heights of the tree.
float3 tier(int i) {
    float up = i / (float)TIERS;
    return float3(0.045 + 0.855 * pow(up, 0.94), 0.225 - 0.105 * up, 0.315 * (1 - 0.90 * up));
}

/// Lamps in the colours of old tree lights.
float3 lampColour(float seed) {
    return seed < 0.34 ? float3(1.90, 1.05, 0.36) : seed < 0.54 ? float3(1.90, 0.20, 0.13) : seed < 0.72 ? float3(0.22, 1.40, 0.40) : seed < 0.88 ? float3(0.24, 0.62, 1.95) : float3(1.75, 0.38, 1.10);
}

/// How much more a lamp shines near the pointer.
float lampWake(float2 at) {
    float near = dot(at - pointer, at - pointer);
    return 1 + alive * 1.1 * exp(-near * 70);
}

/// How far along the string of lamps a place on the tree is (in tiers, from the bottom): it winds to and fro on its way up.
/// `q` is measured from the foot, in heights of the tree. A place beside the tree counts as the nearest one on it.
float alongString(float2 q) {
    float best = 9, found = 0;
    for (int l = 0; l < TIERS; l++) {
        float3 w = tier(l);
        float off = abs(q.y - w.x - w.y * 0.34);
        if (off < best) {
            best = off;
            found = l + 0.5 + (l % 2 ? -0.58 : 0.58) * clamp(q.x / w.z, -0.86, 0.86);
        }
    }
    return found;
}

/// The light that runs both ways along the string from where it was pressed: full at its front, and dying away behind it.
float chase(float along, float2 from_[5]) {
    float sum = 0;
    [loop] for (int k = 0; k < 5; k++) {
        float age = from_[k].y;
        if (age > 6) continue;
        float behind = age * 6.5 - abs(along - from_[k].x); // tiers the front has gone past it
        sum += smoothstep(-0.45, 0, behind) * exp(-max(behind, 0) * 0.55) * smoothstep(6.0, 4.0, age);
    }
    return min(sum, 1.4);
}

float starShape(float2 p, float r) {
    float turn = atan2(p.x, p.y), part = 2 * PI / 5;
    turn = abs(frac(turn / part + 0.5) - 0.5) * part;
    float2 q = length(p) * float2(sin(turn), cos(turn));
    float2 tip = float2(0, r), dent = float2(sin(part / 2), cos(part / 2)) * r * 0.45, way = dent - tip;
    return dot(q - tip, normalize(float2(-way.y, way.x))) * (way.x > 0 ? 1 : -1);
}

float snowLine(float x, int i) {
    return i == 0 ? 0.330 + 0.050 * sin(x * 2.1 + 1.0) + 0.030 * noise(float2(x * 4, 3)) : i == 1 ? 0.240 + 0.035 * sin(x * 1.7 + 4.0) : 0.135 + 0.022 * sin(x * 2.3 + 0.4);
}

float3 christmasTree(float2 p, float wide) {
    float shift = alive * (pointer.x - wide / 2);
    float2 foot = float2(wide * FIR_FOOT.x, FIR_FOOT.y);
    float high = FIR_FOOT.z;
    float2 heart = p - foot - float2(0, high * 0.42);
    float3 color = lerp(float3(0.085, 0.130, 0.290), float3(0.008, 0.016, 0.060), smoothstep(0.25, 0.95, p.y));
    color += stars(p) * float3(0.85, 0.92, 1.1) * smoothstep(0.40, 0.62, p.y);
    color += float3(0.60, 0.26, 0.08) * exp(-dot(heart * float2(1.5, 1.0), heart * float2(1.5, 1.0)) * 7) * 0.55; // the air around the tree is warm

    // Two slopes with a wood on each.
    for (int i = 0; i < 2; i++) {
        float x = p.x + shift * (0.006 + 0.006 * i);
        for (int n = 0; n < 16; n++) {
            float seed = hash(float2(n, i * 17 + 4)), tall = (0.10 + 0.085 * hash(float2(n, i * 17 + 9))) * (1 + 0.65 * i), at = wide * (n + 0.2 + 0.7 * seed) / 16;
            [branch] if (abs(x - at) > tall * 0.31) continue;
            float2 tree = spruce(float2(x, p.y), float2(at, snowLine(at, i) - 0.06 * tall), tall, seed + n);
            float3 needles = lerp(float3(0.050, 0.085, 0.165), float3(0.018, 0.036, 0.075), i);
            color = lerp(color, lerp(needles, float3(0.26, 0.36, 0.62), tree.y * 0.75) + float3(0.8, 0.34, 0.10) * exp(-abs(at - foot.x) * 5) * 0.12, tree.x);
        }
        float below = snowLine(x, i) - p.y;
        color = lerp(color, lerp(float3(0.27, 0.37, 0.66), float3(0.07, 0.115, 0.27), saturate(below * 5)) * (0.82 + 0.28 * clouds(float2(x * 5, p.y * 17 + i * 3), 4)), smoothstep(-0.0012, 0.0012, below));
    }

    // The snow that the tree stands in, with its lamps on it.
    float ground = snowLine(p.x, 2) + 0.030 * exp(-pow((p.x - foot.x) * 4, 2));
    float lies = ground - p.y;
    float3 snow = lerp(float3(0.40, 0.52, 0.86), float3(0.085, 0.14, 0.32), saturate(lies * 4.5)) * (0.80 + 0.30 * clouds(float2(p.x * 5, p.y * 17 + 9), 4));
    float2 spill = (p - foot + float2(0, 0.01)) / float2(0.34, 0.070);
    snow += float3(1.30, 0.62, 0.22) * exp(-dot(spill, spill)) * 0.62;
    snow += step(0.988, hash(floor(p * 420))) * pow(0.5 + 0.5 * sin(time * 1.3 + hash(floor(p * 420) + 5) * 40), 6) * 0.6;
    color = lerp(color, snow, smoothstep(-0.0012, 0.0012, lies));
    float2 shade_ = (p - foot + float2(0, 0.004)) / float2(0.150, 0.016);
    color *= 1 - 0.60 * exp(-dot(shade_, shade_));
    float3 lying = color;

    float2 q = (p - foot) / high;
    float2 from_[5]; // where on the string each press began, and how long ago
    bool chasing = alive > 0 && marks[0].z < 6;
    [branch] if (chasing) for (int k = 0; k < 5; k++) from_[k] = float2(alongString((marks[k].xy - foot) / high), marks[k].z);
    else for (int none = 0; none < 5; none++) from_[none] = float2(0, 99);
    [branch] if (abs(q.x) < 0.50 && q.y > -0.10 && q.y < 1.22) {
        color = lerp(color, float3(0.070, 0.034, 0.018) * (0.6 + 0.8 * noise(q * float2(160, 14))), smoothstep(0.0015, -0.0015, abs(q.x) - 0.024) * step(-0.012, q.y) * step(q.y, 0.14));
        // The lower boughs first, and the ones above over them.
        for (int t = 0; t < TIERS; t++) {
            float3 w = tier(t);
            float side = q.x / w.z, out_ = abs(side);
            float reach = noise(float2(q.x * 46 + t * 7.3, t * 3.1)), fine = noise(float2(q.x * 150 + t * 5.1, q.y * 60));
            float v = (q.y - w.x + w.y * (0.20 * out_ * out_ - 0.16 * (reach - 0.5) - 0.07 * (fine - 0.5))) / w.y; // 0 at the tips and 1 at the top of the tier
            float edge = 1.02 * pow(saturate(1 - v * 0.86), 0.80) + 0.16 * (noise(float2(q.y * 62, t * 5 + sign(side) * 9)) - 0.5);
            float cover = smoothstep(0, 0.035, v) * smoothstep(0.02, -0.02, (out_ - edge) * w.z) * step(v, 1.16);
            // Needles that point outwards and down.
            float fan = side / (1.12 - 0.72 * saturate(v)), rough = noise(float2(fan * (30 - 2 * t) + t * 9, v * 4 + out_ * 5)), thin = noise(float2(fan * (95 - 7 * t), v * 15 + t * 4));
            float lit = saturate(0.16 + 0.46 * rough + 0.42 * thin) * lerp(1.15, 0.30, smoothstep(0.10, 0.75, v)) * (1.10 - 0.36 * out_);
            float3 needles = lerp(float3(0.006, 0.026, 0.022), float3(0.085, 0.300, 0.125), lit * lit * 1.6);
            needles += float3(0.40, 0.19, 0.05) * lit * lit * 0.34;
            float frost = smoothstep(0.20, 0.05, v) * smoothstep(0.50, 0.78, rough * 0.6 + thin * 0.5);
            needles = lerp(needles, float3(0.50, 0.62, 0.92), frost * 0.62);
            color = lerp(color, needles, cover);
            // What hangs at the edge of this tier.
            float many = 8.5, cell = floor(q.x * many + 0.37 * t);
            for (int j = -1; j <= 1; j++) {
                float id = cell + j, seed = hash(float2(id + 31, t * 5 + 2)), x = (id + 0.5 - 0.37 * t + 0.34 * (seed - 0.5)) / many;
                if (abs(x) > w.z * 0.80 || seed < 0.22 || t > 7) continue;
                float r = 0.0195 * (0.80 + 0.4 * frac(seed * 7.7));
                float2 at = q - float2(x, w.x + w.y * (0.10 - 0.16 * pow(x / w.z, 2)) - r * 0.5 + 0.0006 * sin(time * 0.8 + seed * 30));
                float far = length(at) / r;
                float3 skin = seed < 0.48 ? float3(0.82, 0.045, 0.040) : seed < 0.78 ? float3(0.98, 0.56, 0.13) : float3(0.70, 0.76, 0.88);
                float3 n = float3(at / r, sqrt(saturate(1 - far * far)));
                float sun = saturate(dot(n, normalize(float3(-0.45, 0.60, 0.66))));
                float3 ball = skin * (0.10 + 0.85 * sun * sun) + skin * float3(1.3, 0.8, 0.5) * pow(1 - n.z, 2.5) * 0.65 + pow(sun, 42) * 2.4;
                ball += skin * 0.5 * smoothstep(0.10, 0.0, abs(n.y + 0.28 + 0.25 * n.x * n.x)); // the snow below, mirrored
                color = lerp(color, float3(0.95, 0.72, 0.30), smoothstep(0.0012, 0, max(abs(at.x) - 0.0042, abs(at.y - r * 1.06) - 0.0038)));
                color = lerp(color, ball, smoothstep(1.04, 0.96, far));
            }
        }
        // Lamps on a string around it, with their light on the needles.
        for (int l = 0; l < TIERS; l++) {
            float3 w = tier(l);
            float many = 15, cell = floor(q.x * many + 0.5 * l);
            for (int j = -2; j <= 2; j++) {
                float id = cell + j, x = (id + 0.5 - 0.5 * l) / many, seed = hash(float2(id + 11, l * 3 + 1));
                if (abs(x) > w.z * 0.86) continue;
                float y = w.x + w.y * (0.46 - 0.30 * pow(x / w.z, 2)) + 0.012 * (frac(seed * 9.1) - 0.5) - 0.020 * x / w.z;
                float2 at = float2(x, y) - q;
                float far = length(at), beat = 0.72 + 0.28 * sin(time * (0.7 + 0.8 * frac(seed * 5.3)) + seed * 40);
                float run = 0;
                [branch] if (chasing) run = chase(l + 0.5 + (l % 2 ? -0.58 : 0.58) * x / w.z, from_);
                color += lampColour(frac(seed * 3.7)) * lerp(beat, 1.5, saturate(run)) * lampWake(foot + float2(x, y) * high)
                    * ((2.8 + 5 * run) * exp(-far * far * 46000 / (1 + 1.6 * run)) + (0.42 + 1.1 * run) * exp(-far * 80) + (0.065 + 0.17 * run) * exp(-far * 24));
            }
        }
    }
    // The star at the top.
    float2 top = p - foot - float2(0, high * 1.045);
    // It flares when a chase has run all the way up to it.
    float flare = 0, turned_ = 0;
    [branch] if (chasing) {
        [loop] for (int k = 0; k < 5; k++) {
            float late = from_[k].y - (TIERS - from_[k].x) / 6.5;
            float one = bump(late, 0.12, 0.6) * smoothstep(6.0, 4.0, from_[k].y);
            flare = max(flare, one);
            turned_ += one * late;
        }
    }
    float glow = length(top), shine = (0.85 + 0.15 * sin(time * 0.9)) * lampWake(p - top) * (1 + 0.8 * flare);
    float d = starShape(top, 0.047 * (1 + 0.45 * flare));
    float facet = frac(atan2(top.x, top.y) / (2 * PI / 5) + 1.0) < 0.5 ? 1.0 : 0.62;
    color += float3(1.50, 0.90, 0.30) * shine * (0.50 * exp(-glow * 17) + 0.16 * exp(-glow * 5) + 0.35 * exp(-abs(top.x) * 260 - abs(top.y) * 13) + 0.35 * exp(-abs(top.y) * 260 - abs(top.x) * 13));
    color = lerp(color, float3(2.50, 1.60, 0.55) * facet * shine, smoothstep(0.0012, -0.0012, d));
    [branch] if (flare > 0.001) { // long rays that turn, and its light over the night
        float2 r = turned(top, 0.6 * turned_);
        float rays = exp(-abs(r.x) * 340 - abs(r.y) * 7) + exp(-abs(r.y) * 340 - abs(r.x) * 7);
        float2 other = turned(r, PI / 4);
        rays += 0.6 * (exp(-abs(other.x) * 380 - abs(other.y) * 12) + exp(-abs(other.y) * 380 - abs(other.x) * 12));
        color += float3(1.60, 1.10, 0.50) * flare * (rays * 1.3 + exp(-glow * 9) * 0.5 + exp(-glow * 3) * 0.10);
    }

    // Presents in the snow.
    for (int b = 0; b < 5; b++) {
        float seed = hash(float2(b, 71));
        float2 half_ = float2(0.030 + 0.016 * seed, 0.022 + 0.018 * hash(float2(b, 72))), o = p - foot - float2(-0.215 + 0.102 * b + 0.018 * seed, half_.y - 0.010 - 0.012 * (b % 2));
        if (b == 2) o.x -= 0.055;
        float3 paper_ = b == 0 ? float3(0.62, 0.035, 0.045) : b == 1 ? float3(0.80, 0.70, 0.52) : b == 2 ? float3(0.045, 0.25, 0.13) : b == 3 ? float3(0.70, 0.40, 0.08) : float3(0.06, 0.14, 0.42);
        float3 band = b == 1 || b == 3 ? float3(0.70, 0.05, 0.05) : float3(1.15, 0.74, 0.24);
        float box = max(abs(o.x) - half_.x, abs(o.y) - half_.y), lid = max(abs(o.x) - half_.x - 0.003, abs(o.y - half_.y + 0.006) - 0.006);
        float3 side = lerp(paper_, band, smoothstep(0.0008, -0.0008, abs(o.x) - 0.0045)) * (0.62 + 0.45 * saturate(0.5 + o.y / half_.y * 0.5)) * (1 - 0.30 * saturate(o.x / half_.x));
        color = lerp(color, side, smoothstep(0.0008, -0.0008, box));
        color = lerp(color, side * 1.45, smoothstep(0.0008, -0.0008, lid));
        float2 bow = float2(abs(o.x) - 0.0095, o.y - half_.y - 0.0065);
        bow = float2(bow.x * 0.9 + bow.y * 0.45, bow.y * 0.9 - bow.x * 0.45);
        float loop_ = abs(length(bow / float2(1.45, 0.85)) - 0.0058) - 0.0017;
        color = lerp(color, band * 1.2, smoothstep(0.0008, -0.0008, loop_));
        float cap = noise(float2(o.x * 120 + b * 9, 1)) * 0.004 + 0.0016;
        color = lerp(color, float3(0.80, 0.92, 1.25), smoothstep(0.0010, -0.0010, max(abs(o.x) - half_.x - 0.003, abs(o.y - half_.y - cap * 0.4) - cap * 0.6)) * step(0.011, abs(o.x)) * 0.9);
        float drift = o.y + half_.y - 0.006 - 0.004 * noise(float2(p.x * 60, b));
        color = lerp(color, lying, smoothstep(0.0010, -0.0010, max(drift, max(abs(o.x) - half_.x - 0.004, -o.y - half_.y - 0.006))));
    }
    return color + snowfall(p, shift);
}

// ---------- Årstider ----------
// One place through the year: `hour` 0 is midwinter, 6 spring, 12 summer, 18 autumn. A press lets the next season come.

static const float4 BOUGH[186] = { float4(0.318, 0.175, 0.328, 0.255), float4(0.328, 0.255, 0.350, 0.335), float4(0.350, 0.335, 0.362, 0.415), float4(0.320, 0.225, 0.282, 0.181), float4(0.282, 0.181, 0.235, 0.146), float4(0.320, 0.225, 0.303, 0.180), float4(0.303, 0.180, 0.282, 0.136), float4(0.320, 0.225, 0.356, 0.181), float4(0.356, 0.181, 0.400, 0.148), float4(0.320, 0.225, 0.333, 0.180), float4(0.333, 0.180, 0.348, 0.136), float4(0.358, 0.395, 0.285, 0.480), float4(0.285, 0.480, 0.190, 0.515), float4(0.190, 0.515, 0.100, 0.565), float4(0.277, 0.483, 0.224, 0.460), float4(0.224, 0.460, 0.166, 0.464), float4(0.229, 0.463, 0.216, 0.444), float4(0.216, 0.444, 0.197, 0.432), float4(0.198, 0.462, 0.172, 0.493), float4(0.172, 0.493, 0.157, 0.530), float4(0.166, 0.464, 0.145, 0.467), float4(0.145, 0.467, 0.128, 0.479), float4(0.203, 0.510, 0.175, 0.575), float4(0.175, 0.575, 0.147, 0.641), float4(0.177, 0.569, 0.137, 0.585), float4(0.137, 0.585, 0.108, 0.617), float4(0.162, 0.604, 0.163, 0.646), float4(0.163, 0.646, 0.166, 0.688), float4(0.147, 0.641, 0.134, 0.685), float4(0.134, 0.685, 0.129, 0.732), float4(0.146, 0.539, 0.116, 0.520), float4(0.116, 0.520, 0.081, 0.515), float4(0.119, 0.522, 0.115, 0.507), float4(0.115, 0.507, 0.112, 0.492), float4(0.101, 0.518, 0.084, 0.531), float4(0.084, 0.531, 0.068, 0.545), float4(0.081, 0.515, 0.077, 0.515), float4(0.077, 0.515, 0.072, 0.516), float4(0.100, 0.565, 0.070, 0.598), float4(0.070, 0.598, 0.045, 0.636), float4(0.073, 0.595, 0.057, 0.594), float4(0.057, 0.594, 0.042, 0.600), float4(0.059, 0.615, 0.061, 0.641), float4(0.061, 0.641, 0.062, 0.668), float4(0.045, 0.636, 0.038, 0.644), float4(0.038, 0.644, 0.036, 0.655), float4(0.355, 0.405, 0.320, 0.530), float4(0.320, 0.530, 0.240, 0.640), float4(0.240, 0.640, 0.200, 0.760), float4(0.314, 0.539, 0.244, 0.528), float4(0.244, 0.528, 0.174, 0.516), float4(0.251, 0.529, 0.216, 0.503), float4(0.216, 0.503, 0.180, 0.478), float4(0.213, 0.523, 0.177, 0.539), float4(0.177, 0.539, 0.149, 0.567), float4(0.174, 0.516, 0.135, 0.519), float4(0.135, 0.519, 0.101, 0.538), float4(0.251, 0.625, 0.260, 0.686), float4(0.260, 0.686, 0.250, 0.748), float4(0.259, 0.680, 0.241, 0.711), float4(0.241, 0.711, 0.229, 0.745), float4(0.256, 0.713, 0.268, 0.747), float4(0.268, 0.747, 0.266, 0.782), float4(0.251, 0.748, 0.251, 0.787), float4(0.251, 0.787, 0.263, 0.825), float4(0.220, 0.699, 0.166, 0.724), float4(0.166, 0.724, 0.125, 0.768), float4(0.171, 0.721, 0.128, 0.719), float4(0.128, 0.719, 0.088, 0.735), float4(0.148, 0.743, 0.146, 0.777), float4(0.146, 0.777, 0.135, 0.808), float4(0.125, 0.768, 0.111, 0.776), float4(0.111, 0.776, 0.095, 0.782), float4(0.200, 0.760, 0.182, 0.801), float4(0.182, 0.801, 0.182, 0.847), float4(0.184, 0.797, 0.165, 0.808), float4(0.165, 0.808, 0.149, 0.823), float4(0.182, 0.821, 0.204, 0.845), float4(0.204, 0.845, 0.225, 0.870), float4(0.182, 0.847, 0.183, 0.852), float4(0.183, 0.852, 0.183, 0.858), float4(0.362, 0.410, 0.385, 0.540), float4(0.385, 0.540, 0.375, 0.670), float4(0.375, 0.670, 0.420, 0.830), float4(0.384, 0.550, 0.327, 0.592), float4(0.327, 0.592, 0.279, 0.645), float4(0.332, 0.588, 0.282, 0.582), float4(0.282, 0.582, 0.234, 0.597), float4(0.306, 0.615, 0.291, 0.654), float4(0.291, 0.654, 0.271, 0.689), float4(0.279, 0.645, 0.247, 0.682), float4(0.247, 0.682, 0.215, 0.719), float4(0.376, 0.652, 0.422, 0.699), float4(0.422, 0.699, 0.477, 0.736), float4(0.417, 0.695, 0.410, 0.738), float4(0.410, 0.738, 0.391, 0.777), float4(0.446, 0.716, 0.492, 0.718), float4(0.492, 0.718, 0.538, 0.718), float4(0.477, 0.736, 0.514, 0.751), float4(0.514, 0.751, 0.546, 0.773), float4(0.397, 0.748, 0.381, 0.810), float4(0.381, 0.810, 0.350, 0.865), float4(0.382, 0.804, 0.351, 0.828), float4(0.351, 0.828, 0.316, 0.847), float4(0.367, 0.834, 0.373, 0.870), float4(0.373, 0.870, 0.389, 0.902), float4(0.350, 0.865, 0.338, 0.885), float4(0.338, 0.885, 0.327, 0.906), float4(0.420, 0.830, 0.444, 0.876), float4(0.444, 0.876, 0.463, 0.925), float4(0.442, 0.871, 0.439, 0.896), float4(0.439, 0.896, 0.432, 0.920), float4(0.452, 0.897, 0.477, 0.905), float4(0.477, 0.905, 0.499, 0.920), float4(0.463, 0.925, 0.466, 0.931), float4(0.466, 0.931, 0.468, 0.937), float4(0.365, 0.405, 0.455, 0.515), float4(0.455, 0.515, 0.535, 0.650), float4(0.535, 0.650, 0.640, 0.760), float4(0.461, 0.526, 0.444, 0.597), float4(0.444, 0.597, 0.419, 0.665), float4(0.446, 0.590, 0.407, 0.606), float4(0.407, 0.606, 0.367, 0.616), float4(0.433, 0.627, 0.445, 0.677), float4(0.445, 0.677, 0.456, 0.728), float4(0.419, 0.665, 0.396, 0.710), float4(0.396, 0.710, 0.379, 0.757), float4(0.524, 0.631, 0.585, 0.640), float4(0.585, 0.640, 0.646, 0.652), float4(0.579, 0.639, 0.598, 0.667), float4(0.598, 0.667, 0.615, 0.697), float4(0.612, 0.645, 0.648, 0.637), float4(0.648, 0.637, 0.686, 0.636), float4(0.645, 0.652, 0.690, 0.656), float4(0.690, 0.656, 0.726, 0.680), float4(0.586, 0.704, 0.606, 0.761), float4(0.606, 0.761, 0.611, 0.821), float4(0.604, 0.755, 0.596, 0.789), float4(0.596, 0.789, 0.581, 0.820), float4(0.608, 0.787, 0.639, 0.805), float4(0.639, 0.805, 0.660, 0.834), float4(0.611, 0.821, 0.618, 0.861), float4(0.618, 0.861, 0.636, 0.897), float4(0.640, 0.760, 0.687, 0.802), float4(0.687, 0.802, 0.712, 0.861), float4(0.682, 0.798, 0.692, 0.840), float4(0.692, 0.840, 0.689, 0.884), float4(0.698, 0.828, 0.721, 0.844), float4(0.721, 0.844, 0.746, 0.857), float4(0.712, 0.860, 0.714, 0.868), float4(0.714, 0.868, 0.716, 0.876), float4(0.360, 0.375, 0.470, 0.450), float4(0.470, 0.450, 0.600, 0.490), float4(0.600, 0.490, 0.760, 0.560), float4(0.480, 0.453, 0.510, 0.510), float4(0.510, 0.510, 0.550, 0.561), float4(0.507, 0.505, 0.492, 0.542), float4(0.492, 0.542, 0.472, 0.576), float4(0.528, 0.533, 0.567, 0.545), float4(0.567, 0.545, 0.595, 0.576), float4(0.550, 0.561, 0.578, 0.595), float4(0.578, 0.595, 0.598, 0.635), float4(0.582, 0.484, 0.633, 0.450), float4(0.633, 0.450, 0.680, 0.410), float4(0.628, 0.453, 0.669, 0.445), float4(0.669, 0.445, 0.710, 0.434), float4(0.654, 0.432, 0.659, 0.415), float4(0.659, 0.415, 0.670, 0.401), float4(0.680, 0.410, 0.687, 0.405), float4(0.687, 0.405, 0.693, 0.399), float4(0.678, 0.524, 0.704, 0.578), float4(0.704, 0.578, 0.724, 0.634), float4(0.701, 0.573, 0.684, 0.608), float4(0.684, 0.608, 0.660, 0.640), float4(0.713, 0.603, 0.739, 0.628), float4(0.739, 0.628, 0.768, 0.649), float4(0.724, 0.634, 0.739, 0.671), float4(0.739, 0.671, 0.743, 0.710), float4(0.760, 0.560, 0.813, 0.601), float4(0.813, 0.601, 0.849, 0.658), float4(0.808, 0.597, 0.824, 0.637), float4(0.824, 0.637, 0.828, 0.680), float4(0.829, 0.626, 0.865, 0.635), float4(0.865, 0.635, 0.897, 0.654), float4(0.849, 0.658, 0.871, 0.678), float4(0.871, 0.678, 0.884, 0.705) };
static const float2 BOUGH_R[186] = { float2(0.0460, 0.0407), float2(0.0407, 0.0353), float2(0.0353, 0.0300), float2(0.0300, 0.0175), float2(0.0175, 0.0050), float2(0.0240, 0.0145), float2(0.0145, 0.0050), float2(0.0300, 0.0175), float2(0.0175, 0.0050), float2(0.0220, 0.0135), float2(0.0135, 0.0050), float2(0.0220, 0.0180), float2(0.0180, 0.0139), float2(0.0139, 0.0099), float2(0.0115, 0.0092), float2(0.0092, 0.0069), float2(0.0071, 0.0056), float2(0.0056, 0.0042), float2(0.0061, 0.0049), float2(0.0049, 0.0037), float2(0.0052, 0.0041), float2(0.0041, 0.0031), float2(0.0094, 0.0075), float2(0.0075, 0.0057), float2(0.0058, 0.0046), float2(0.0046, 0.0035), float2(0.0050, 0.0040), float2(0.0040, 0.0030), float2(0.0042, 0.0034), float2(0.0034, 0.0025), float2(0.0078, 0.0062), float2(0.0062, 0.0047), float2(0.0048, 0.0038), float2(0.0038, 0.0029), float2(0.0042, 0.0033), float2(0.0033, 0.0025), float2(0.0035, 0.0028), float2(0.0028, 0.0021), float2(0.0064, 0.0052), float2(0.0052, 0.0039), float2(0.0040, 0.0032), float2(0.0032, 0.0024), float2(0.0034, 0.0028), float2(0.0028, 0.0021), float2(0.0029, 0.0023), float2(0.0023, 0.0017), float2(0.0210, 0.0172), float2(0.0172, 0.0133), float2(0.0133, 0.0095), float2(0.0109, 0.0088), float2(0.0088, 0.0066), float2(0.0067, 0.0054), float2(0.0054, 0.0040), float2(0.0058, 0.0047), float2(0.0047, 0.0035), float2(0.0049, 0.0039), float2(0.0039, 0.0030), float2(0.0090, 0.0072), float2(0.0072, 0.0054), float2(0.0055, 0.0044), float2(0.0044, 0.0033), float2(0.0048, 0.0038), float2(0.0038, 0.0029), float2(0.0040, 0.0032), float2(0.0032, 0.0024), float2(0.0074, 0.0059), float2(0.0059, 0.0045), float2(0.0046, 0.0037), float2(0.0037, 0.0027), float2(0.0040, 0.0032), float2(0.0032, 0.0024), float2(0.0033, 0.0027), float2(0.0027, 0.0020), float2(0.0062, 0.0049), float2(0.0049, 0.0037), float2(0.0038, 0.0030), float2(0.0030, 0.0023), float2(0.0033, 0.0026), float2(0.0026, 0.0020), float2(0.0028, 0.0022), float2(0.0022, 0.0017), float2(0.0240, 0.0196), float2(0.0196, 0.0152), float2(0.0152, 0.0108), float2(0.0125, 0.0100), float2(0.0100, 0.0075), float2(0.0077, 0.0062), float2(0.0062, 0.0046), float2(0.0067, 0.0053), float2(0.0053, 0.0040), float2(0.0056, 0.0045), float2(0.0045, 0.0034), float2(0.0103, 0.0082), float2(0.0082, 0.0062), float2(0.0063, 0.0051), float2(0.0051, 0.0038), float2(0.0055, 0.0044), float2(0.0044, 0.0033), float2(0.0046, 0.0037), float2(0.0037, 0.0028), float2(0.0085, 0.0068), float2(0.0068, 0.0051), float2(0.0052, 0.0042), float2(0.0042, 0.0031), float2(0.0045, 0.0036), float2(0.0036, 0.0027), float2(0.0038, 0.0031), float2(0.0031, 0.0023), float2(0.0070, 0.0056), float2(0.0056, 0.0042), float2(0.0043, 0.0035), float2(0.0035, 0.0026), float2(0.0038, 0.0030), float2(0.0030, 0.0023), float2(0.0032, 0.0025), float2(0.0025, 0.0019), float2(0.0220, 0.0180), float2(0.0180, 0.0139), float2(0.0139, 0.0099), float2(0.0115, 0.0092), float2(0.0092, 0.0069), float2(0.0071, 0.0056), float2(0.0056, 0.0042), float2(0.0061, 0.0049), float2(0.0049, 0.0037), float2(0.0052, 0.0041), float2(0.0041, 0.0031), float2(0.0094, 0.0075), float2(0.0075, 0.0057), float2(0.0058, 0.0046), float2(0.0046, 0.0035), float2(0.0050, 0.0040), float2(0.0040, 0.0030), float2(0.0042, 0.0034), float2(0.0034, 0.0025), float2(0.0078, 0.0062), float2(0.0062, 0.0047), float2(0.0048, 0.0038), float2(0.0038, 0.0029), float2(0.0042, 0.0033), float2(0.0033, 0.0025), float2(0.0035, 0.0028), float2(0.0028, 0.0021), float2(0.0064, 0.0052), float2(0.0052, 0.0039), float2(0.0040, 0.0032), float2(0.0032, 0.0024), float2(0.0034, 0.0028), float2(0.0028, 0.0021), float2(0.0029, 0.0023), float2(0.0023, 0.0017), float2(0.0200, 0.0163), float2(0.0163, 0.0127), float2(0.0127, 0.0090), float2(0.0104, 0.0083), float2(0.0083, 0.0063), float2(0.0064, 0.0051), float2(0.0051, 0.0038), float2(0.0056, 0.0045), float2(0.0045, 0.0033), float2(0.0047, 0.0038), float2(0.0038, 0.0028), float2(0.0086, 0.0069), float2(0.0069, 0.0051), float2(0.0053, 0.0042), float2(0.0042, 0.0032), float2(0.0046, 0.0037), float2(0.0037, 0.0027), float2(0.0039, 0.0031), float2(0.0031, 0.0023), float2(0.0071, 0.0057), float2(0.0057, 0.0042), float2(0.0043, 0.0035), float2(0.0035, 0.0026), float2(0.0038, 0.0030), float2(0.0030, 0.0023), float2(0.0032, 0.0025), float2(0.0025, 0.0019), float2(0.0059, 0.0047), float2(0.0047, 0.0035), float2(0.0036, 0.0029), float2(0.0029, 0.0022), float2(0.0031, 0.0025), float2(0.0025, 0.0019), float2(0.0026, 0.0021), float2(0.0021, 0.0016) };
static const float4 LIMB_BOX[26] = { float4(0.210, 0.109, 0.425, 0.465), float4(0.070, 0.353, 0.400, 0.595), float4(0.104, 0.407, 0.309, 0.553), float4(0.084, 0.481, 0.233, 0.754), float4(0.046, 0.470, 0.174, 0.568), float4(0.014, 0.538, 0.127, 0.690), float4(0.171, 0.364, 0.396, 0.789), float4(0.078, 0.454, 0.345, 0.591), float4(0.206, 0.596, 0.292, 0.847), float4(0.066, 0.671, 0.248, 0.830), float4(0.126, 0.733, 0.247, 0.892), float4(0.318, 0.366, 0.451, 0.861), float4(0.192, 0.518, 0.417, 0.742), float4(0.346, 0.622, 0.569, 0.801), float4(0.293, 0.720, 0.426, 0.928), float4(0.393, 0.802, 0.521, 0.959), float4(0.323, 0.363, 0.670, 0.790), float4(0.342, 0.494, 0.493, 0.780), float4(0.494, 0.602, 0.749, 0.720), float4(0.558, 0.676, 0.682, 0.919), float4(0.613, 0.733, 0.768, 0.906), float4(0.320, 0.335, 0.789, 0.589), float4(0.448, 0.423, 0.621, 0.658), float4(0.553, 0.376, 0.733, 0.513), float4(0.637, 0.497, 0.790, 0.732), float4(0.734, 0.534, 0.919, 0.727) };
static const int LIMB_FROM[27] = { 0, 11, 14, 22, 30, 38, 46, 49, 57, 65, 73, 81, 84, 92, 100, 108, 116, 119, 127, 135, 143, 151, 154, 162, 170, 178, 186 };
static const int LIMBS = 26, BACK = 18, CLUSTERS = 34;
static const float4 CLUSTER[34] = { float4(0.327, 0.906, 0.072, 0.361), float4(0.183, 0.858, 0.059, 0.004), float4(0.494, 0.851, 0.082, 0.327), float4(0.263, 0.825, 0.081, 0.211), float4(0.581, 0.820, 0.065, 0.372), float4(0.391, 0.777, 0.075, 0.231), float4(0.088, 0.735, 0.064, 0.210), float4(0.166, 0.688, 0.068, 0.275), float4(0.036, 0.655, 0.072, 0.142), float4(0.897, 0.654, 0.080, 0.018), float4(0.367, 0.616, 0.065, 0.141), float4(0.234, 0.597, 0.066, 0.316), float4(0.472, 0.576, 0.078, 0.002), float4(0.765, 0.525, 0.083, 0.249), float4(0.282, 0.509, 0.065, 0.364), float4(0.636, 0.493, 0.079, 0.154), float4(0.525, 0.492, 0.084, 0.353), float4(0.376, 0.484, 0.084, 0.142), float4(0.432, 0.920, 0.075, 0.902), float4(0.636, 0.897, 0.081, 0.449), float4(0.746, 0.857, 0.070, 0.451), float4(0.690, 0.754, 0.081, 0.712), float4(0.812, 0.736, 0.082, 0.957), float4(0.456, 0.728, 0.063, 0.978), float4(0.538, 0.718, 0.069, 0.466), float4(0.615, 0.697, 0.061, 0.926), float4(0.271, 0.689, 0.069, 0.820), float4(0.768, 0.649, 0.080, 0.486), float4(0.660, 0.640, 0.067, 0.999), float4(0.595, 0.576, 0.061, 0.820), float4(0.149, 0.567, 0.076, 0.839), float4(0.068, 0.545, 0.071, 0.953), float4(0.180, 0.478, 0.061, 0.894), float4(0.693, 0.399, 0.070, 0.887) };

static const float SHORE_Y = 0.335;

/// How far the season that a press brought has come to here: 0 to 1. `past` is how far its edge is beyond.
float coming(float age, float far, out float past) {
    float run = max(age, 0);
    past = 0.48 * (sqrt(run * run + 0.09) - 0.3) - far;
    return smoothstep(0, 0.09, past);
}

/// The season at a place: x counts winter, spring, summer, autumn, winter ...; y is how near an edge is, and z the season that edge brings.
float3 yearAt(float2 at) {
    float h = hour / 6, v = floor(h) + smoothstep(0.34, 0.66, frac(h));
    float band = 0, part = 0, turn = 0; // the nearest edge, what it has added here, and whether it goes on or back
    [branch] if (marks[0].z < 98) {
        float uneven = (clouds(at * 5.3, 3) - 0.44) * 0.24;
        // shortcut: only the 16 latest presses are kept, so a seventeenth within a minute takes the first one's season back at once
        [loop] for (int k = 0; k < 16; k++) {
            float age = marks[k].z;
            if (age > 98) continue;
            float far = max(distance(at, marks[k].xy) + uneven, 0.001), ahead, back;
            float on = coming(age, far, ahead), off = coming(age - 60, far, back);
            v += on - off;
            float near_ = exp(-ahead * ahead * 170) * smoothstep(0, 0.12, age) * smoothstep(5.5, 3.5, age);
            if (near_ > band) { band = near_; part = on; turn = 1; }
            near_ = exp(-back * back * 170) * smoothstep(60, 60.12, age) * smoothstep(65.5, 63.5, age);
            if (near_ > band) { band = near_; part = 1 - off; turn = -1; }
        }
    }
    return float3(v, band, round(turn > 0 ? v - part + 1 : v + 1 - part - 1));
}

/// How much of winter, spring, summer and autumn there is in a season: together one.
float4 parts(float v) {
    return saturate(1 - abs(frac((v - float4(0, 1, 2, 3)) * 0.25 + 0.5) * 4 - 2));
}

float3 blend4(float4 w, uint a, uint b, uint c, uint d) {
    return hex(a) * w.x + hex(b) * w.y + hex(c) * w.z + hex(d) * w.w;
}

/// How much snow lies here: it comes and melts in patches.
float lying(float2 q, float amount) {
    float n = clouds(q, 3) * 1.1;
    return smoothstep(n - 0.05, n + 0.05, amount * 1.2 - 0.1);
}

/// Forest on a slope: tops of spruces and round crowns in rows. x is how much of it is here, y its light, z a number of its own.
float3 woods(float2 p, float ground, float size_, float seed) {
    float3 found = 0;
    float first = max(floor((ground - p.y) / (size_ * 0.95)) - 1, 0); // only the rows that reach this high
    [loop] for (int n = 0; n < 4; n++) {
        float r = first + n;
        float id = floor(p.x / size_ + r * 0.37);
        [loop] for (int i = -1; i <= 1; i++) {
            float h = hash(float2(id + i, seed + r * 9)), g = hash(float2(id + i, seed + r * 9 + 4));
            float2 q = (p - float2((id + i + 0.5 - r * 0.37 + 0.7 * (h - 0.5)) * size_, ground - r * size_ * 0.95)) / size_;
            float high = 1.2 + 1.3 * g, d = frac(h * 7.3) < 0.62 ? min((high - q.y) * 0.30 * (0.7 + 0.45 * frac((high - q.y) * 2.6)) - abs(q.x), q.y + 1.5) : 0.62 - length((q - float2(0, high * 0.5)) * float2(1.15, 0.85)) + 0.2 * (noise(q * 7 + id) - 0.5);
            float cover = saturate(d * size_ * size.y + 0.5);
            found = lerp(found, float3(1, saturate(0.45 + q.x * 1.1 + 0.25 * (q.y - high * 0.5) + 0.6 * (noise(q * 9 + h * 9) - 0.5)), frac(h * 7.3) + g), cover);
        }
    }
    return found;
}

/// The small red cottage on the far shore.
float3 cottage(float3 color, float2 p, float wide, float4 w, float px) {
    float2 h = p - float2(wide * 0.765, SHORE_Y + 0.010);
    [branch] if (abs(h.x) > 0.09 || h.y < -0.01 || h.y > 0.34) return color;
    // Smoke that stands straight up.
    float up = h.y - 0.093;
    [branch] if (up > 0 && w.x > 0.01) {
        float off = h.x - 0.022 - 0.007 * sin(up * 38 - time * 0.9) * saturate(up * 6) - 0.004 * sin(up * 90 - time * 1.7);
        float thick = 0.0034 + up * 0.035;
        color = lerp(color, hex(0x8e90b4), w.x * exp(-off * off / (thick * thick)) * exp(-up * 6) * (0.75 + 0.6 * noise(float2(off * 300, up * 60 - time * 1.2))));
    }
    float chimney = max(abs(h.x - 0.022) - 0.0065, abs(h.y - 0.072) - 0.018);
    color = lerp(color, hex(0x74352c), saturate(0.5 - chimney / px));
    color = lerp(color, hex(0x2c2630), saturate(0.5 - max(abs(h.x - 0.022) - 0.0085, abs(h.y - 0.091) - 0.003) / px));
    float wall = max(abs(h.x) - 0.043, abs(h.y - 0.0195) - 0.0195);
    float3 red = hex(0xb23425) * (0.86 + 0.14 * step(0.5, frac(h.x * 260))) * (h.x > 0.012 ? 1.12 : 0.92);
    color = lerp(color, red, saturate(0.5 - wall / px));
    color = lerp(color, hex(0xf6efe6), saturate(0.5 - max(abs(abs(h.x) - 0.0415) - 0.0025, abs(h.y - 0.0195) - 0.0195) / px)); // the white corners
    [loop] for (int i = 0; i < 2; i++) {
        float2 o = h - float2(i ? 0.022 : -0.022, 0.020);
        color = lerp(color, hex(0xf6efe6), saturate(0.5 - max(abs(o.x) - 0.0095, abs(o.y) - 0.0100) / px));
        float3 glass = lerp(hex(0x35465c), float3(3.0, 1.55, 0.45), saturate(w.x * 1.4 + w.w * 0.3));
        glass = lerp(glass, hex(0xf6efe6), saturate(0.5 - (min(abs(o.x), abs(o.y)) - 0.0008) / px));
        color = lerp(color, glass, saturate(0.5 - max(abs(o.x) - 0.0068, abs(o.y) - 0.0073) / px));
        color += float3(1.2, 0.55, 0.14) * w.x * exp(-length(o) * 110) * 0.5;
    }
    float roof = max(h.y - 0.068 + abs(h.x) * 0.56, 0.037 - h.y);
    roof = max(roof, abs(h.x) - 0.053);
    color = lerp(color, hex(0x39323a) * (h.x > 0 ? 1.25 : 1), saturate(0.5 - roof / px));
    float cap = max(abs(h.y - 0.0685 + abs(h.x) * 0.56) - 0.0055, abs(h.x) - 0.055);
    color = lerp(color, h.x > 0 ? hex(0xf4f4fb) : hex(0xc4d0ea), saturate(0.5 - cap / px) * smoothstep(0.25, 0.6, w.x));
    return color;
}

/// The jetty below the cottage.
float3 jetty(float3 color, float2 p, float wide, float4 w, float px) {
    float2 h = p - float2(wide * 0.765 - 0.095, SHORE_Y - 0.007);
    [branch] if (abs(h.x) > 0.09 || abs(h.y) > 0.045) return color;
    float deck = max(abs(h.y) - 0.0040, abs(h.x) - 0.072);
    float post = max(abs(frac(h.x / 0.033 + 0.5) - 0.5) * 0.033 - 0.0027, abs(h.y + 0.008) - 0.012);
    post = max(post, abs(h.x) - 0.074);
    color = lerp(color, color * 0.45, saturate(0.5 - max(abs(h.y + 0.025) - 0.005, abs(h.x) - 0.072) / px) * 0.5);
    color = lerp(color, hex(0x3c2a24), saturate(0.5 - post / px));
    color = lerp(color, hex(0xb08862) * (0.8 + 0.2 * step(0.15, frac(h.x * 110))) * (h.y > 0 ? 1.15 : 0.7), saturate(0.5 - deck / px));
    return lerp(color, hex(0xf2f2fc), saturate(0.5 - max(abs(h.y - 0.005) - 0.0025, abs(h.x) - 0.073) / px) * smoothstep(0.25, 0.6, w.x));
}

/// Everything behind the lake, and what the lake mirrors.
float3 farAway(float2 p, float wide, float v, float px) {
    float4 w = parts(v);
    float x = p.x / wide;
    float3 top = blend4(w, 0x6f8fc0, 0x3c84d4, 0x4f84b8, 0x7597bc), low = blend4(w, 0xf3c6cc, 0xcfe9f7, 0xffd596, 0xf2ddc8);
    float up = saturate((p.y - 0.42) / 0.55);
    float3 sky = lerp(low, top, pow(up, 0.75));
    sky = lerp(sky, hex(0xc9bde0), w.x * exp(-pow((up - 0.36) * 4, 2)) * 0.6);
    sky += hex(0xffb45c) * exp(-length((p - float2(wide * 1.04, 0.58)) * float2(0.8, 1.3)) * 2.6) * (w.z * 0.75 + w.w * 0.15);
    float3 color = sky;
    // Clouds: small fair ones in spring, thin streaks otherwise.
    [branch] if (p.y > 0.55) {
        float2 c = float2(p.x * 2.6 - time * 0.008, p.y * 7.5);
        float heap = clouds(c, 5), small_ = smoothstep(0.56, 0.72, heap) * smoothstep(0.60, 0.72, p.y) * smoothstep(1.05, 0.80, p.y);
        color = lerp(color, lerp(hex(0xc3d3ea), hex(0xffffff), saturate((heap - clouds(c + float2(0.1, -0.35), 4)) * 4 + 0.6)), small_ * w.y);
        float wisp = smoothstep(0.46, 0.80, clouds(float2(p.x * 1.3 - time * 0.004, p.y * 11 - p.x * 1.2), 5)) * smoothstep(0.55, 0.70, p.y) * smoothstep(1.02, 0.78, p.y);
        color = lerp(color, blend4(w, 0xf6dce0, 0xffffff, 0xffe3b8, 0xfff0e2), wisp * (1 - w.y) * 0.55);
    }
    // Pale mountains.
    float ridge = clouds(float2(x * 7 + 3, 1), 5);
    float peak = 0.455 + 0.135 * exp(-abs(x - 0.80) * 5.5) + 0.095 * exp(-abs(x - 0.53) * 7) + 0.05 * exp(-abs(x - 0.10) * 6) + (ridge - 0.47) * 0.085;
    [branch] if (p.y < peak + 0.01) {
        float face = clouds(float2(p.x * 16 - p.y * 11, p.y * 15), 4) - clouds(float2(p.x * 16 - p.y * 11 + 0.3, p.y * 15), 4);
        float3 rock = blend4(w, 0x8b9cc4, 0x7d9cc4, 0x8b8fb0, 0x8d9dbc) * (1 + 0.55 * face);
        float cover = smoothstep(0.052, 0.020, peak - p.y + 0.11 * (clouds(float2(p.x * 17, p.y * 30), 4) - 0.5) - 0.05 * w.x);
        rock = lerp(rock, blend4(w, 0xf8e4e8, 0xffffff, 0xffe6c8, 0xfaeee8) * (0.93 + 0.7 * face), cover * (1 - 0.35 * w.z));
        rock = lerp(rock, low, 0.16 + 0.55 * smoothstep(peak - 0.02, 0.38, p.y));
        color = lerp(color, rock, saturate(0.5 + (peak - p.y) / px));
    }
    // Two hills with forest, with air between them.
    [loop] for (int i = 0; i < 2; i++) {
        float ground = i ? 0.378 + 0.030 * sin(x * 8 + 2.2) + 0.022 * (clouds(float2(x * 9, 4), 3) - 0.5) - 0.022 * exp(-pow((x - 0.765) * 9, 2))
                         : 0.442 + 0.045 * sin(x * 5.3 + 0.4) + 0.040 * (clouds(float2(x * 6, 9), 3) - 0.5);
        float size_ = i ? 0.0125 : 0.0085;
        [branch] if (p.y > ground + size_ * 3) continue;
        float3 tree = woods(p, ground, size_, 3 + 11 * i);
        float below = saturate(0.5 + (ground - size_ * 0.4 - p.y) / px), here = max(tree.x, below);
        [branch] if (here <= 0) continue;
        float own = frac(tree.z * 2.7), spot = noise(p * float2(75, 100) + i * 5);
        float lit = lerp(0.3, tree.y, tree.x);
        bool dark_ = frac(tree.z) < 0.34;
        float3 summer_ = lerp(hex(0x1d4a46), hex(0x6f9448), lit * lit);
        float3 spring_ = lerp(hex(0x35685e), dark_ ? hex(0x5f9168) : hex(0xaed26a), lit);
        float3 fall_ = (dark_ ? hex(0x2c5448) : own < 0.3 ? hex(0xc4431f) : own < 0.62 ? hex(0xe58a26) : own < 0.88 ? hex(0xf0bb3c) : hex(0x6c7a3a)) * (0.62 + 0.6 * lit);
        float3 white_ = lerp(hex(0x6d7ea8), hex(0xf2eef8), smoothstep(0.25, 0.75, lit));
        white_ = lerp(white_, dark_ ? hex(0x42577c) : hex(0x8c8aa6), dark_ ? 0.45 : 0.15);
        float3 leaf = white_ * w.x + spring_ * w.y + summer_ * w.z + fall_ * w.w;
        // Snow melts off the slopes in patches.
        leaf = lerp(leaf, white_, lying(p * float2(18, 30) + i, w.x) * w.y);
        leaf = lerp(leaf, lerp(low, hex(0x7f93c0), 0.45), (i ? 0.10 : 0.38) * (1 - 0.5 * w.w));
        color = lerp(color, leaf, here);
    }
    // The shore, with stones, and its trees.
    float bank_ = SHORE_Y + 0.010 + 0.006 * noise(float2(p.x * 23, 1));
    float3 earth_ = blend4(w, 0xe4e6f4, 0x7da648, 0x58743a, 0x9a7438) * (0.75 + 0.45 * noise(p * float2(120, 300)));
    color = lerp(color, earth_, saturate(0.5 + (bank_ - p.y) / px) * step(SHORE_Y - 0.004, p.y));
    [branch] if (p.y < 0.47 && p.y > SHORE_Y) {
        float cell = floor(p.x / 0.031);
        [loop] for (int i = -1; i <= 1; i++) {
            float id = cell + i, h = hash(float2(id, 51)), g = hash(float2(id, 57)), at = (id + 0.5 + 0.6 * (g - 0.5)) * 0.031;
            if (abs(at - wide * 0.73) < 0.135 || h > 0.80 || abs(at - wide * 0.60) < 0.03) continue;
            float2 foot = float2(at, SHORE_Y + 0.006);
            float tall = (0.030 + 0.070 * g * g + 0.012 * h) * (0.6 + 0.9 * noise(float2(at * 11, 7)));
            if (h < 0.46) {
                float2 tree = spruce(p, foot, tall, id);
                float3 needles = blend4(w, 0x34506a, 0x2f6152, 0x1f4a3a, 0x2a5040) * (0.85 + 0.35 * step(foot.x, p.x));
                needles = lerp(needles, p.x > at ? hex(0xeeeefa) : hex(0xaebcdc), tree.y * w.x);
                color = lerp(color, needles, tree.x);
            } else {
                // A birch: a white stem, and a crown that the season dresses.
                float2 q = (p - foot) / tall;
                float stem = abs(q.x - 0.05 * sin(q.y * 4 + id)) - 0.028 * (1.1 - q.y);
                stem = min(stem, max(abs(abs(q.x) - (q.y - 0.45) * 0.45) - 0.012, max(0.45 - q.y, q.y - 0.85)));
                stem = max(stem, max(-q.y, q.y - 0.95));
                color = lerp(color, hex(0xd9d4cc) * (0.55 + 0.5 * step(0, q.x)) * (0.55 + 0.6 * step(0.35, noise(q * float2(30, 16) + id))), saturate(0.5 - stem * tall / px));
                float2 o = q - float2(0, 0.66);
                float crown_ = 1 + 0.12 * w.w - length(o * float2(2.9, 2.35)), grain = noise(q * 13 + id * 3), fine = noise(q * 31 + id);
                float thin = w.x * 0.30;
                color = lerp(color, hex(0x8a7480), saturate(crown_ * 2 + fine - 0.6) * thin * step(0.45, fine));
                float cover = smoothstep(0.0, 0.25, crown_ + (grain - 0.55) * 0.9 + (fine - 0.5) * 0.7);
                cover *= w.y * step(0.34, fine) * 0.95 + w.z + w.w * 1.0;
                float3 leaf = w.y * hex(0xb8dc62) + w.z * hex(0x4f8a34) + w.w * (frac(h * 13) < 0.5 ? hex(0xf3b92c) : hex(0xe2661e)) + w.x * hex(0x8a7480);
                color = lerp(color, leaf * (0.62 + 0.75 * saturate(0.45 + o.x * 2 + o.y + (fine - 0.5))), saturate(cover));
            }
        }
    }
    color = cottage(color, p, wide, w, px);
    return color;
}

/// The lake: a mirror, ice in winter. `color` comes in as what it mirrors.
float3 mere(float3 color, float2 p, float wide, float4 w, float px) {
    float deep = SHORE_Y - p.y;
    color = color * blend4(w, 0xd8e0ee, 0xcbdcec, 0xdccfc0, 0xd2dae6) * 0.96;
    color = lerp(color, blend4(w, 0x6c86a8, 0x1f5474, 0x2c5670, 0x2b4a5e), 0.14 + 0.68 * smoothstep(0.01, 0.28, deep));
    // Wind streaks, and the glitter of a low sun.
    float streak = smoothstep(0.56, 0.75, clouds(float2(p.x * 3 - time * 0.02, p.y * 60), 3));
    color = lerp(color, blend4(w, 0xdbe2f2, 0xd2ecfa, 0xffd9a0, 0xe8e4e0), streak * 0.28 * smoothstep(0.02, 0.08, deep));
    float2 g = p * float2(130, 420) / (0.55 + deep * 3), id = floor(g), at = frac(g) - 0.5;
    float blink = pow(saturate(0.5 + 0.5 * sin(time * (1.5 + 2 * hash(id + 2)) + hash(id) * 40)), 6);
    color += float3(3.0, 1.9, 0.75) * w.z * step(0.80, hash(id + 5)) * blink * saturate(1 - length(at * float2(1, 2.4)) * 2) * exp(-pow((p.x - wide * 0.86 - deep * 0.2) / (0.11 + deep * 0.6), 2));
    // The ice, with snow blown over it. It opens in patches.
    float2 flat_ = float2(p.x, deep / (0.25 + deep * 2.2));
    float ice = lying(flat_ * float2(5, 14) + 3, w.x);
    [branch] if (ice > 0) {
        float3 sheet = lerp(hex(0xc2d2ea), hex(0x6f92c0), smoothstep(0.0, 0.33, deep)) * (0.93 + 0.14 * clouds(flat_ * float2(9, 30), 4));
        sheet = lerp(sheet, color, 0.13);
        float blown = smoothstep(0.50, 0.72, clouds(float2(flat_.x * 4 + flat_.y * 6, flat_.y * 45), 5));
        sheet = lerp(sheet, hex(0xf3eef8), blown * 0.85);
        sheet += hex(0xffc9c0) * 0.12 * exp(-deep * 14);
        float crack = abs(clouds(flat_ * float2(7, 22) + 9, 4) - 0.5);
        sheet = lerp(sheet, hex(0x6f8cb4), smoothstep(0.008, 0.001, crack) * (1 - blown) * 0.28);
        color = lerp(color, sheet, ice);
    }
    color = lerp(color, color * 0.62 + 0.02, smoothstep(0.012, 0.0, deep) * 0.55);
    return jetty(color, p, wide, w, px);
}

float knoll(float x) {
    return 0.215 * exp(-pow(abs(x - 0.26) / 0.50, 4)) - 0.012 + (noise(float2(x * 9, 3)) - 0.5) * 0.012;
}

float3 grassTone(float4 w, float lit) {
    return lerp(blend4(w, 0x6a6a58, 0x2f6a2a, 0x2e5a22, 0x6e4c22), blend4(w, 0xc4b088, 0xa9d848, 0xcdbf42, 0xd9a43c), lit);
}

/// Grass on the knoll, tuft by tuft, in rows from the top and forward. The rows `from` to `end`.
float3 grass(float3 color, float2 p, float4 w, int from, int end, float px) {
    float ground = knoll(p.x), tall = dot(w, float4(0.018, 0.022, 0.050, 0.030));
    float bend = flow.x * 1.4 + 0.10 * sin(time * 1.1 + p.x * 14) + 0.05 * sin(time * 2.3 + p.x * 37);
    [branch] if (p.y < ground + tall * 1.3 && p.x < 1.1) {
        [loop] for (int r = from; r < end; r++) {
            float wid = 0.0050 + 0.0007 * r, cell = floor(p.x / wid + r * 0.37);
            float drop = r * r * 0.0050 + r * 0.008;
            [loop] for (int i = -2; i <= 2; i++) {
                float id = cell + i, h = hash(float2(id, r + 61)), g = hash(float2(id, r + 67));
                float x0 = (id + h - r * 0.37) * wid, base = knoll(x0) - drop - 0.022 * frac(h * 9.7) * min(r, 1);
                float high = tall * (0.40 + 0.9 * g * g) * (0.6 + 0.8 * noise(float2(x0 * 19, r))) * (1 + 0.14 * r);
                float t = (p.y - base) / high;
                if (t < 0 || t > 1 || x0 > 1.02 || (w.x > 0.5 && h < 0.82)) continue;
                float lean = (h - 0.5) * 0.9 + bend;
                float off = p.x - x0 - lean * high * t * t;
                float blade_ = saturate(0.5 + (wid * 0.26 * (1 - t * 0.85) - abs(off)) / px);
                float shade_ = exp(-pow((p.x - 0.34) / 0.25, 2)) * step(0.12, base);
                float3 tone_ = grassTone(w, saturate(t * 0.85 + 0.45 * g - 0.15 + 0.35 * (x0 - 0.45))) * (1 - 0.30 * shade_ * (1 - w.x));
                color = lerp(color, tone_, blade_);
                // Seed heads in summer.
                if (g > 0.86) color = lerp(color, hex(0xf5d98a), w.z * saturate(0.5 + (0.0022 - length(float2(p.x - x0 - lean * high, (p.y - base - high) * 0.45))) / px));
            }
        }
    }
    return color;
}

/// The knoll that the tree stands on: earth, snow, leaves and flowers.
float3 hill(float3 color, float2 p, float4 w, float px) {
    float ground = knoll(p.x), lies = ground - p.y;
    float slope = (knoll(p.x + 0.02) - knoll(p.x - 0.02)) / 0.04;
    if (lies > 0) {
        float patch_ = clouds(float2(p.x * 14, p.y * 34), 4), sunny = saturate(0.45 - slope * 1.5 - lies * 2.2 + (patch_ - 0.5) * 1.6 + 0.6 * (p.x - 0.35) * step(p.x, 1));
        float3 turf = grassTone(w, sunny * 0.8) * (0.72 + 0.45 * noise(float2(p.x * 260, p.y * 130)));
        // Shade below the crown, with spots of sun in summer.
        float shade_ = exp(-pow((p.x - 0.34) / 0.25, 2)) * smoothstep(0.10, 0.19, p.y);
        float dapple = smoothstep(0.55, 0.68, noise(float2(p.x * 34 + 0.25 * sin(time * 0.7), p.y * 80)));
        turf *= 1 - shade_ * (0.45 - 0.35 * dapple) * (1 - w.x);
        float3 snow = lerp(hex(0x8fa3d0), hex(0xf7f2fb), saturate(sunny * 1.3 + 0.15)) * (0.95 + 0.1 * patch_);
        snow = lerp(snow, hex(0x93a4cc), shade_ * 0.35);
        float drift = clouds(float2(p.x * 6 - p.y * 9, p.y * 30), 4) - clouds(float2(p.x * 6 - p.y * 9 + 0.12, p.y * 30 + 0.3), 4);
        snow = lerp(snow, drift > 0 ? hex(0xfffaf6) : hex(0x8c9cc8), saturate(abs(drift) * 3.2 - 0.05));
        snow = lerp(snow, hex(0xffd8d4), saturate(-slope) * 0.5);
        snow += step(0.992, hash(floor(p * 500))) * pow(0.5 + 0.5 * sin(time * 1.3 + hash(floor(p * 500) + 5) * 40), 6) * 0.7;
        turf = lerp(turf, snow, lying(p * float2(9, 26) + 5, w.x));
        color = lerp(color, turf, saturate(0.5 + lies / px));
    }
    // Leaves that have fallen, and flowers: both lie on the ground, smaller further back.
    [branch] if (lies > 0.004 && p.x < 1.0 && (w.w > 0.01 || w.y > 0.01)) {
        [loop] for (int k = 0; k < 3; k++) {
            float2 g = (p + k * 0.37) * float2(62 - 9 * k, 125 - 20 * k), id = floor(g), at = frac(g) - 0.5;
            float seed = hash(id + k * 7), thick = exp(-pow((p.x - 0.42) / 0.30, 2)) * 0.95 + 0.10;
            at += (float2(hash(id + 1), hash(id + 2)) - 0.5) * 0.3;
            if (seed < thick * w.w * 1.1) {
                float2 o = turned(at, seed * 40);
                float leaf = smoothstep(0.42, 0.30, length(o * float2(1, 1.5)) + 0.08 * cos(atan2(o.y, o.x) * 5));
                float3 skin = frac(seed * 17) < 0.3 ? hex(0xc8381c) : frac(seed * 17) < 0.65 ? hex(0xe9801f) : frac(seed * 17) < 0.9 ? hex(0xf2bb36) : hex(0x8a4a22);
                color = lerp(color, skin * (0.75 + 0.5 * o.x + 0.2 * frac(seed * 31)), leaf);
            }
            if (seed > 1 - w.y * 0.16 * smoothstep(0.55, 0.75, noise(id * 0.13 + k))) {
                float r = length(at * float2(1, 1.1)), petals_ = 0.30 + 0.09 * cos(atan2(at.y, at.x) * 5 + seed * 9);
                float3 flower = frac(seed * 23) < 0.6 ? hex(0xffffff) : hex(0x6f8ff2);
                flower = lerp(flower, hex(0xffcf3a), smoothstep(0.13, 0.08, r));
                color = lerp(color, flower, smoothstep(petals_, petals_ - 0.14, r));
            }
        }
    }
    return color;
}

/// The trunk and branches: xyz is what shows here, w how much. `snow` covers their upper sides.
float3 boughs(float3 color, float2 p, float px) {
    float4 near_ = float4(9, 0, 0, 0); // how far the nearest branch is, which piece, and how far along it
    float2 round_ = 0; // how far to the lit side of the wood, blended over the joints
    float cap = 9;
    float2 sway = float2(flow.x * 0.10 + 0.0016 * sin(time * 0.8 + p.y * 9), 0) * smoothstep(0.30, 0.75, p.y);
    float2 q = p - sway;
    [loop] for (int g = 0; g < LIMBS; g++) {
        float4 box_ = LIMB_BOX[g];
        if (q.x < box_.x || q.y < box_.y || q.x > box_.z || q.y > box_.w) continue;
        [loop] for (int i = LIMB_FROM[g]; i < LIMB_FROM[g + 1]; i++) {
            float4 s = BOUGH[i];
            float2 a = s.xy, ab = s.zw - s.xy, qa = q - a;
            float t = saturate(dot(qa, ab) / dot(ab, ab));
            float r = lerp(BOUGH_R[i].x, BOUGH_R[i].y, t);
            float2 off = qa - ab * t;
            float d = length(off) - r;
            float flat_ = saturate(abs(ab.x) / length(ab) * 1.5 - 0.25);
            float lid = length(off - float2(0, r * 0.85 + 0.0016)) - (r * 0.55 + 0.0030) * flat_ - 0.0004;
            cap = min(cap, lid);
            float heed = exp(-clamp(d, -0.04, 0.03) * 450) * r;
            round_ += heed * float2(dot(off, float2(0.90, 0.44)) / r, 1);
            near_ = d < near_.x ? float4(d, i, t, 0) : near_;
        }
    }
    int at = (int)(near_.y + 0.5);
    float best = near_.x, wid = lerp(BOUGH_R[at].x, BOUGH_R[at].y, near_.z);
    float side = clamp(round_.x / max(round_.y, 1e-9), -1, 1);
    float4 w = parts(yearAt(p).x);
    [branch] if (best < px) {
        // Furrows run along the wood: they follow its side, and change slowly the other way.
        float across = side * (1.6 + wid * 60) + 3, up_ = (q.x * 0.6 + q.y) * 14;
        float ridges = noise(float2(across * 1.3 + 1.1 * noise(q * 38), up_)) * 0.72 + noise(float2(across * 3, up_ * 3.3)) * 0.28;
        float lit = saturate(0.36 + side * 0.55 + (ridges - 0.5) * 2.2 * saturate(wid * 90));
        float3 bark = lerp(hex(0x241a20), blend4(w, 0x8a7276, 0x9a7658, 0xb5834a, 0x96684a), lit * lit);
        bark = lerp(bark, hex(0x49536a), saturate(-side - 0.3) * 0.5);
        bark = lerp(bark, hex(0x1c1218), smoothstep(0.42, 0.28, ridges) * 0.6 * saturate(wid * 70));
        // Moss at the foot, on the shady side.
        bark = lerp(bark, hex(0x5c6e2a) * (0.6 + lit), smoothstep(0.55, 0.75, noise(q * 55)) * smoothstep(0.30, 0.18, p.y) * saturate(0.4 - side) * (1 - w.x));
        color = lerp(color, bark, saturate(0.5 - best / px));
    }
    float snow_ = saturate(0.5 - (cap + (noise(q * 90) - 0.5) * 0.004) / px) * smoothstep(0.15, 0.75, w.x + (noise(q * 37) - 0.5) * 0.5);
    return lerp(color, lerp(hex(0xa9b8e0), hex(0xfbf6ff), saturate(0.6 + side * 0.6 + (noise(q * 130) - 0.5))), snow_);
}

/// The leaves of the clusters from `first` to `end`, each cluster over the one before.
float3 foliage(float3 color, float2 p, int first, int end, float behind, float px) {
    float2 gust = float2(flow.x * 0.22, flow.y * 0.12);
    const float2 sun = float2(0.72, 0.70);
    [loop] for (int i = first; i < end; i++) {
        float4 c = CLUSTER[i];
        float2 sway = float2(sin(time * 0.9 + c.w * 40), cos(time * 0.7 + c.w * 23)) * 0.0028 + gust * (0.5 + c.w);
        float2 off = p - c.xy - sway;
        float r = c.z * 1.08;
        if (dot(off, off) > r * r * 2.6) continue;
        float3 year = yearAt(c.xy);
        float4 w = parts(year.x + (frac(c.w * 7.7) - 0.5) * 0.24);
        // Leaves come and go cluster by cluster.
        float have = saturate((dot(w, float4(0, 0.95, 1.10, 1.00)) - 0.16 - frac(c.w * 13.3) * 0.46) / 0.34);
        // Fine twigs, which the leaves hide.
        [branch] if (have < 1 && dot(off, off) < r * r * 1.5) {
            [loop] for (int t = 0; t < 7; t++) {
                float h = hash(float2(t, i)), a = t * 0.9 + h * 1.6 - 1.1;
                float2 from = (float2(hash(float2(i, t + 3)), hash(float2(i, t + 9))) - 0.5) * r * 0.7;
                float2 way = float2(cos(a), sin(a) * 0.8 + 0.2) * r * (0.55 + 0.6 * h), rel = off - from;
                float s = saturate(dot(rel, way) / dot(way, way));
                float2 gap = rel - way * s - float2(-way.y, way.x) * 0.16 * sin(s * 5 + h * 9) * (1 - s * 0.5);
                float thick = lerp(0.0020, 0.0005, s);
                color = lerp(color, hex(0x3d2c34) * behind, saturate(0.5 - (length(gap) - thick) / px) * (1 - have));
                color = lerp(color, hex(0xeef0ff), saturate(0.5 - (length(gap - float2(0, thick + 0.0008)) - thick * 0.6) / px) * saturate(parts(year.x).x * 1.4 - 0.3) * step(abs(way.y), abs(way.x) * 1.4));
            }
        }
        if (have <= 0) continue;
        float rr = r * (0.55 + 0.45 * have) * (1 + 0.08 * w.z);
        float own = frac(c.w * 31.7);
        float3 autumn_ = own < 0.30 ? hex(0xcf3d1c) : own < 0.62 ? hex(0xee8a1e) : own < 0.86 ? hex(0xf7c030) : hex(0x9e2620);
        float far_ = length(off * float2(1, 1.12)) / rr, up = dot(off / rr, sun);
        // A dense heart in summer and autumn, with holes that the light comes through.
        float ragged = far_ + (noise((p - sway) * 46) - 0.5) * 0.62 + (noise((p - sway) * 120) - 0.5) * 0.30;
        float heart = smoothstep(0.86, 0.72, ragged) * saturate(w.z + w.w * 0.75) * have;
        float3 deep_ = (w.z * lerp(hex(0x0f3426), hex(0x39681f), saturate(up * 0.8 + 0.45)) + w.w * autumn_ * (0.34 + 0.34 * saturate(up + 0.4))) / max(w.z + w.w, 0.01);
        color = lerp(color, deep_ * behind, heart * 0.97);
        [loop] for (int j = 0; j < 2; j++) {
            float many = 1 / (0.0150 + 0.0026 * j), turn = c.w * 9 + j * 1.7;
            float2 f = turned(p - sway, turn) * many + i * 3.7 + j * 11.3, id = floor(f), at = frac(f) - 0.5;
            float seed = hash(id), kind = hash(id + 19);
            at -= (float2(hash(id + 3), hash(id + 9)) - 0.5) * 0.30;
            float2 middle = off - turned(at, -turn) / many; // where this leaf sits in its cluster
            float out_ = length(middle * float2(1, 1.12)) / rr;
            if (out_ > 1.12 - 0.35 * seed || seed > have * (0.97 - 0.30 * w.y * j)) continue;
            float sunny = saturate(0.46 + dot(middle / rr, sun) * 0.62 + (kind - 0.5) * 0.55 + 0.10 * j - 0.10);
            bool blossom = frac(seed * 17) < 0.62;
            float2 o = turned(at, seed * 30 + 0.25 * sin(time * 2.2 + seed * 50));
            float d = length(o * float2(1, 1.75)) + abs(o.x) * 0.10 - 0.50;
            float3 summer_ = lerp(hex(0x174a2c), hex(0x4f8c26), saturate(sunny * 1.5));
            summer_ = lerp(summer_, hex(0xd2d444), saturate(sunny * 2.2 - 1.15));
            float3 fall_ = autumn_ * (0.48 + 0.75 * sunny);
            fall_ = lerp(fall_, hex(0xffdc5a), saturate(sunny * 2 - 1.3) * 0.6);
            float3 spring_ = blossom ? lerp(kind < 0.45 ? hex(0xf29ab8) : hex(0xfbd6e2), hex(0xfffaf6), saturate(sunny * 1.5 - 0.35)) * (0.72 + 0.36 * sunny)
                                     : lerp(hex(0x5f9a3c), hex(0xd2ea72), sunny);
            if (w.y > 0.5 && blossom) d = length(o) - 0.36 - 0.11 * cos(atan2(o.y, o.x) * 5);
            float3 leaf = spring_ * w.y + summer_ * w.z + fall_ * w.w + summer_ * w.x;
            if (blossom) leaf = lerp(leaf, hex(0xf0b040), smoothstep(0.13, 0.07, length(o)) * w.y);
            leaf *= 1 + 0.12 * sign(o.y) * w.z; // the two halves of a leaf
            color = lerp(color, leaf * behind, saturate(0.5 - d / (many * px)));
        }
    }
    return color;
}

/// What falls and drifts: snow, petals, seeds and leaves, in the season of the place where each is.
float3 adrift(float3 color, float2 p, float wide) {
    float grip = alive * (held + (1 - held) * exp(-freed * 2.5));
    float2 from = freed < 90 && held < 0.5 ? freed_at : pointer, away = p - from;
    float2 blown = normalize(away + 1e-4) * 0.09 * exp(-dot(away, away) * 30) * grip;
    [loop] for (int k = 0; k < 6; k++) {
        // kind: 0-2 snow from far to near, 3 petals, 4 leaves, 5 seeds
        float many = k == 0 ? 24 : k == 1 ? 13 : k == 2 ? 6 : k == 3 ? 9 : k == 4 ? 7.5 : 11;
        float2 speed = k < 3 ? float2(0.006 + 0.004 * k, 0.020 + 0.016 * k) : k == 3 ? float2(-0.030, 0.040) : k == 4 ? float2(-0.022, 0.062) : float2(-0.016, -0.009);
        float2 q = p - (flow.xy * (1.0 + 0.4 * (k % 3)) + blown * (0.5 + 0.2 * (k % 3)));
        float2 f = (q + time * speed) * many + k * 13.7;
        f.x += (k < 3 ? 0.20 : 0.55) * sin(f.y * 1.9 + time * (k < 3 ? 0.35 : 0.9) + k);
        float2 id = floor(f), at = frac(f) - 0.5;
        float seed = hash(id + k * 31);
        float often = k < 3 ? 0.62 - 0.16 * k : k == 3 ? 0.10 : k == 4 ? 0.13 : 0.16, gust = saturate(flow.z * 1.6); // the wind of a drag whirls up more
        if (seed > often + 0.6 * gust) continue;
        at -= (float2(hash(id + 4), hash(id + 8)) - 0.5) * 0.55;
        float2 o = at / many;
        float reach = k == 2 ? 0.020 : 0.015;
        if (dot(o, o) > reach * reach) continue;
        float4 w = parts(yearAt(q - o).x);
        float much = k < 3 ? w.x : k == 3 ? w.y : k == 4 ? w.w : w.z;
        much *= seed > often ? smoothstep(0, 0.25, gust - (seed - often) / 0.6) : 1;
        if (much <= 0.02) continue;
        float other = hash(id + 77);
        if (k < 3) {
            float big = k == 0 ? 0.0022 + 0.0014 * other : k == 1 ? 0.0036 + 0.0022 * other : 0.0085 + 0.0075 * other;
            float soft = smoothstep(big, big * (k == 2 ? 0.05 : 0.4), length(o));
            color = lerp(color, hex(0xfbfaff), soft * much * (k == 2 ? 0.78 : 0.92));
        } else if (k == 5) {
            float2 s = turned(o, sin(time * 0.6 + seed * 90) * 0.5);
            float fluff = exp(-dot(s, s) * 160000) + 0.5 * exp(-dot(s - float2(0, 0.0055), s - float2(0, 0.0055)) * 60000) * (0.6 + 0.4 * cos(atan2(s.y - 0.0055, s.x) * 9));
            color += float3(2.4, 1.8, 0.75) * fluff * much * (0.65 + 0.35 * sin(time * 1.4 + seed * 70));
        } else {
            float2 s = turned(o, time * (seed * 14 - 1) + seed * 40) / (k == 3 ? 0.0075 : 0.0095 + 0.004 * other);
            s.y /= 0.30 + 0.70 * abs(sin(time * (1.2 + other) + seed * 60)); // it tumbles
            float d = length(s * float2(1, 1.6)) - 0.9 + (k == 4 ? 0.18 * cos(atan2(s.y, s.x) * 5) : 0.25 * smoothstep(0.5, 1, s.x) * step(abs(s.y), 0.2));
            float3 skin = k == 3 ? lerp(hex(0xf6a8c4), hex(0xfff4f4), other) : other < 0.35 ? hex(0xd2411c) : other < 0.7 ? hex(0xee8a1e) : hex(0xf6bd30);
            color = lerp(color, skin * (0.85 + 0.3 * s.y), saturate(0.5 - d * 6) * much);
        }
    }
    return color;
}

/// Along an edge, what belongs to the season that comes is stirred up; along a drag, what belongs to this one.
float3 flurry(float3 color, float2 p, float3 year) {
    float gust = saturate(flow.z) * 0.85, band = max(year.y, gust);
    [branch] if (band < 0.03) return color;
    float4 w = parts(year.y > gust ? year.z : year.x);
    color = lerp(color, blend4(w, 0xf4f4ff, 0xffe4ee, 0xffe9a0, 0xffbe58), band * band * 0.10);
    [loop] for (int k = 0; k < 3; k++) {
        float many = 34 - 9 * k;
        float2 q = (p - flow.xy * (0.8 + 0.3 * k)) * many + float2(sin(p.y * 13 + time * 3.1 + k), cos(p.x * 11 - time * 2.6 + k * 2)) * 0.6 + float2(time * 1.3, -time * 0.7) * (1 + 0.3 * k);
        float2 id = floor(q), at = frac(q) - 0.5;
        float seed = hash(id + k * 17);
        at -= 0.24 * float2(cos(time * (4 + 3 * seed) + seed * 40), sin(time * (4 + 3 * seed) + seed * 40));
        if (seed > band * 0.75) continue;
        float2 s = turned(at, time * (seed * 12 - 4) + seed * 30);
        float shape = w.x + w.z > 0.5 ? smoothstep(0.24, 0.08, length(s)) : smoothstep(0.27, 0.19, length(s * float2(1, 1.9)));
        float3 skin = blend4(w, 0xffffff, 0xfbc0d4, 0xffe27a, 0x000000);
        skin += w.w * (frac(seed * 9) < 0.4 ? hex(0xd2411c) : frac(seed * 9) < 0.75 ? hex(0xee8a1e) : hex(0xf6bd30));
        if (w.y > 0.5 && frac(seed * 7) < 0.3) skin = hex(0xffffff);
        color = lerp(color, skin * (1 + 0.5 * w.z), shape * smoothstep(0.03, 0.2, band));
    }
    return color;
}

float3 seasons(float2 p, float wide) {
    float px = 1.2 / size.y;
    float3 year = yearAt(p);
    float4 w = parts(year.x);
    // What the lake shows lies mirrored and rippled.
    float ground = knoll(p.x), deep = SHORE_Y - p.y;
    bool water = deep > 0 && p.y > ground - 0.002;
    float2 q = p;
    float3 there = year;
    float blur = px;
    [branch] if (water) {
        float stirs = saturate(flow.z) * 0.006 * sin(p.y * 210 - time * 3);
        float ripple = noise(float2(p.x * 11 + time * 0.05, p.y * 130 / (1 + deep * 3) - time * 0.25)) - 0.5;
        float wave = ripple * (0.0015 + 0.022 * deep) + stirs;
        q = float2(p.x + wave * 0.5, SHORE_Y + deep * 1.45 + wave);
        there = yearAt(q);
        blur = px * (1 + deep * 8);
    }
    float3 color = 0;
    [branch] if (p.y > ground - 0.002) {
        color = farAway(q, wide, there.x, blur);
        float2 at = water ? float2(q.x, (SHORE_Y - 0.018) * 2 - p.y) : p;
        color = jetty(color, at, wide, parts(there.x), px);
        [branch] if (water) {
            color = mere(color, p, wide, w, px);
            color = jetty(color, p, wide, w, px);
        }
    }
    // Mist that lies on the water on autumn mornings.
    [branch] if (w.w > 0.01) {
        float mist = exp(-pow((p.y - SHORE_Y + 0.012) / (p.y > SHORE_Y ? 0.050 : 0.028), 2)) * smoothstep(0.30, 0.70, clouds(float2(p.x * 2.6 - time * 0.02, p.y * 14 + time * 0.008), 5));
        mist *= 1 - 0.8 * saturate(flow.z);
        color = lerp(color, hex(0xfdeede), mist * w.w * 0.88);
    }
    color = grass(hill(color, p, w, px), p, w, 0, 2, px);
    bool near_ = p.x < 1.08 && p.y > 0.11;
    [branch] if (near_) {
        color = foliage(color, p, 0, BACK, 0.66, px);
        color = boughs(color, p, px);
        color = foliage(color, p, BACK, CLUSTERS, 1.0, px);
    }
    color = grass(color, p, w, 2, 6, px);
    color = adrift(color, p, wide);
    return flurry(color, p, year);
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
    p -= flow.xy * PULLS;
#if SCENE == 0
    float3 color = aurora(p);
#elif SCENE == 1
    float3 color = horizon(p, wide);
#elif SCENE == 2
    float3 color = silk(p, wide);
#elif SCENE == 3
    float3 color = fireflies(p, wide);
#elif SCENE == 4
    float3 color = space(p, wide);
#elif SCENE == 5
    float3 color = hole(p, wide);
#elif SCENE == 6
    float3 color = city(p, wide);
#elif SCENE == 7
    float3 color = rain(p, wide);
#elif SCENE == 8
    float3 color = sakura(p, wide);
#elif SCENE == 9
    float3 color = paradise(p, wide);
#elif SCENE == 10
    float3 color = lava(p, wide);
#elif SCENE == 11
    float3 color = cabin(p, wide);
#elif SCENE == 12
    float3 color = chrome(p, wide);
#elif SCENE == 13
    float3 color = pastel(p, wide);
#elif SCENE == 14
    float3 color = code(p, wide);
#elif SCENE == 15
    float3 color = planet(p, wide);
#elif SCENE == 16
    float3 color = meadow(p, wide);
#elif SCENE == 17
    float3 color = ink(p, wide);
#elif SCENE == 18
    float3 color = forest(p, wide);
#elif SCENE == 19
    float3 color = eye(p, wide);
#elif SCENE == 20
    float3 color = bloom(p, wide);
#elif SCENE == 21
    float3 color = keys(p, wide);
#elif SCENE == 22
    float3 color = rainroad(p, wide);
#elif SCENE == 23
    float3 color = above(p, wide);
#elif SCENE == 24
    float3 color = leaves(p, wide);
#elif SCENE == 25
    float3 color = porthole(p, wide);
#elif SCENE == 26
    float3 color = redforest(p, wide);
#elif SCENE == 27
    float3 color = dreamland(p, wide);
#elif SCENE == 28
    float3 color = ribbons(p, wide, 0.004, 0.16, float3(1.5, 1.5, 1.6), 0.004, 0.6, time);
#elif SCENE == 29
    float3 color = gold(p, wide);
#elif SCENE == 30
    float3 color = shattered(p, wide);
#elif SCENE == 31
    float3 color = blade(p, wide);
#elif SCENE == 32
    float3 color = shadow_(p, wide);
#elif SCENE == 33
    float3 color = folds(p, wide);
#elif SCENE == 34
    float3 color = valley(p, wide);
#elif SCENE == 35
    float3 color = paperWaves(p, wide);
#elif SCENE == 36
    float3 color = pixelGarden(p, wide);
#elif SCENE == 37
    float3 color = jungle(p, wide);
#elif SCENE == 38
    float3 color = impasto(p, wide);
#elif SCENE == 39
    float3 color = autumn(p, wide);
#elif SCENE == 40
    float3 color = retroSun(p, wide);
#elif SCENE == 41
    float3 color = peaks(p, wide);
#elif SCENE == 42
    float3 color = glassOrbs(p, wide);
#elif SCENE == 43
    float3 color = pixelCity(p, wide);
#elif SCENE == 44
    float3 color = pixelSea(p, wide);
#elif SCENE == 45
    float3 color = pixelSpace(p, wide);
#elif SCENE == 46
    float3 color = pixelWinter(p, wide);
#elif SCENE == 47
    float3 color = pixelFall(p, wide);
#elif SCENE == 48
    float3 color = chubbyShark(p, wide);
#elif SCENE == 49
    float3 color = flutedLight(p, wide);
#elif SCENE == 50
    float3 color = christmasTree(p, wide);
#elif SCENE == 51
    float3 color = seasons(p, wide);
#elif SCENE == 52
    float3 color = stillRibbons(p, wide, (int)time);
#elif SCENE == 53
    float3 color = mountains(p, wide, (int)time);
#elif SCENE == 54
    float3 color = dunes(p, wide, (int)time);
#elif SCENE == 55
    float3 color = limb(p, wide, (int)time);
#elif SCENE == 56
    float3 color = fluted(p, wide, (int)time);
#elif SCENE == 57
    float3 color = heights(p, wide, (int)time);
#elif SCENE == 58
    float3 color = cubes(p, wide, (int)time);
#elif SCENE == 59
    float3 color = paper(p, wide, (int)time);
#elif SCENE == 60
    float3 color = balls(p, wide, (int)time);
#elif SCENE == 61
    float3 color = meshGradient(p, wide, (int)time);
#elif SCENE == 62
    float3 color = lake(p, wide, (int)time);
#elif SCENE == 63
    float3 color = aboveClouds(p, wide, (int)time);
#elif SCENE == 64
    float3 color = drapes(p, wide, (int)time);
#elif SCENE == 65
    float3 color = petals(p, wide, (int)time);
#elif SCENE == 66
    float3 color = rays(p, wide, (int)time);
#elif SCENE == 67
    float3 color = rolling(p, wide, (int)time);
#elif SCENE == 68
    float3 color = glassWave(p, wide, (int)time);
#elif SCENE == 69
    float3 color = surge(p, wide, (int)time);
#elif SCENE == 70
    float3 color = pixelLand(p, wide, (int)time);
#elif SCENE == 71
    float3 color = coldLight(p, wide, (int)time);
#endif
#if SCENE == 4
    color += dust(p, float3(1.10, 0.85, 0.65));
#endif
    // Only for the test that looks for holes: white where the colour is no number.
    if (look.x < 0) return any((asuint(color) & 0x7fffffff) > 0x7f800000);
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
