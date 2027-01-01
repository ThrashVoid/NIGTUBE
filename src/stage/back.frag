in vec2 at;
in vec3 world;
out vec4 color;
// 0 a dark room with coloured light, 1 leaning sheets, 2 a sky, 3 a cover far out of focus, 4 film grain over everything.
uniform int u_kind;
uniform vec3 u_inks[5];
uniform sampler2D u_picture;
uniform float u_time;
uniform float u_hour;
uniform float u_lit;
uniform vec2 u_pixels;
// How wide it is for its height.
uniform float u_wide;
#define ss smoothstep
float hash(vec2 p) { vec3 q = fract(p.xyx * 0.1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
float noise(vec2 p) { vec2 i = floor(p), f = fract(p); f = f * f * (3.0 - 2.0 * f); return mix(mix(hash(i), hash(i + vec2(1, 0)), f.x), mix(hash(i + vec2(0, 1)), hash(i + vec2(1, 1)), f.x), f.y); }
float cloud(vec2 p) { float v = 0.0, a = 0.5; for (int i = 0; i < 5; i++) { v += a * noise(p); p = mat2(0.8, 0.6, -0.6, 0.8) * p * 2.03 + 7.1; a *= 0.5; } return v; }
vec3 folds(vec2 uv) {
  float t = u_time * 0.35;
  float x = (uv.x - 0.5) * 1.15 + (0.5 - uv.y) * -0.55, y = uv.y;
  vec3 c = u_inks[0] * 0.10;
  for (int i = 0; i < 7; i++) {
    float n = float(i);
    float edge = -0.62 + n * 0.20 + 0.07 * sin(t * (1.0 + n * 0.17) + n * 1.9) + 0.05 * sin(y * (2.4 + 0.3 * n) + t * 1.7 + n * 2.3);
    float d = x - edge;
    float soft = 1.5 / u_pixels.x;
    c *= 1.0 - 0.45 * exp(min(d, 0.0) * (7.0 + n)) * step(d, 0.0);
    float k = n / 6.0 * 4.0;
    vec3 ink = mix(u_inks[int(floor(k))], u_inks[min(int(floor(k)) + 1, 4)], fract(k));
    float light = exp(-max(d, 0.0) * 4.2), rim = exp(-max(d, 0.0) * 110.0);
    vec3 sheet = ink * (0.16 + 0.70 * light) * (1.05 - 0.55 * y) + rim * 0.20 * ink;
    c = mix(c, sheet, ss(-soft, soft, d));
  }
  return c;
}
vec3 keyed(float h, vec3 night, vec3 dawn, vec3 noon, vec3 dusk) {
  h = mod(h, 24.0);
  if (h < 4.5) return night;
  if (h < 6.5) return mix(night, dawn, ss(4.5, 6.5, h));
  if (h < 9.5) return mix(dawn, noon, ss(6.5, 9.5, h));
  if (h < 16.0) return noon;
  if (h < 18.7) return mix(noon, dusk, ss(16.0, 18.7, h));
  return mix(dusk, night, ss(18.7, 21.3, h));
}
vec3 sky(vec2 uv) {
  float y = uv.y / 0.80, h = mod(u_hour, 24.0);
  vec3 top = keyed(h, vec3(0.012, 0.018, 0.060), vec3(0.16, 0.19, 0.42), vec3(0.10, 0.36, 0.78), vec3(0.17, 0.09, 0.34));
  vec3 low = keyed(h, vec3(0.060, 0.090, 0.230), vec3(0.99, 0.62, 0.46), vec3(0.62, 0.84, 0.97), vec3(0.99, 0.42, 0.25));
  vec3 mid = keyed(h, vec3(0.028, 0.042, 0.130), vec3(0.66, 0.40, 0.55), vec3(0.30, 0.60, 0.92), vec3(0.72, 0.20, 0.38));
  vec3 c = mix(mix(top, mid, ss(0.0, 0.58, y)), low, ss(0.45, 1.0, y));
  float night = 1.0 - ss(4.5, 6.3, h) * (1.0 - ss(18.8, 20.8, h));
  vec2 p = vec2(uv.x * u_wide, uv.y);
  vec2 g = p * 70.0, cell = floor(g);
  float star = hash(cell);
  vec2 off = vec2(hash(cell + 3.1), hash(cell + 8.7)) * 0.7 + 0.15;
  float shine = ss(0.13, 0.0, length(fract(g) - off)) * step(0.80, star) * (0.55 + 0.45 * sin(u_time * 3.0 + star * 90.0));
  c += shine * night * (1.0 - y * 0.8) * 0.9;
  // The sun from six to six over the sky, the moon through the night.
  float sun = (h - 6.0) / 12.0, moon = mod(h - 18.5, 24.0) / 11.0;
  vec2 at_sun = vec2(u_wide * (0.10 + 0.80 * sun), 0.78 - 0.24 * sin(clamp(sun, -0.2, 1.2) * 3.14159));
  vec2 at_moon = vec2(u_wide * (0.16 + 0.72 * moon), 0.74 - 0.19 * sin(clamp(moon, -0.1, 1.1) * 3.14159));
  float d = length(p - at_sun), day = ss(5.0, 6.5, h) * (1.0 - ss(18.2, 19.6, h));
  c += day * (vec3(1.0, 0.72, 0.42) * (0.42 * exp(-d * 4.5) + 0.25 * exp(-d * 14.0)));
  c = mix(c, vec3(1.0, 0.95, 0.84), day * ss(0.0585, 0.0575, d));
  float m = length(p - at_moon);
  float up = night;
  c += up * vec3(0.55, 0.66, 1.0) * (0.20 * exp(-m * 6.0) + 0.20 * exp(-m * 22.0));
  float crater = cloud((p - at_moon) * 42.0 + 5.0);
  c = mix(c, vec3(0.93, 0.94, 1.0) * (0.66 + 0.45 * crater), up * ss(0.0505, 0.0490, m));
  // Hills, the near ones darker.
  for (int i = 0; i < 4; i++) {
    float n = float(i);
    float ridge = 0.755 + 0.050 * n - (0.10 - 0.012 * n) * (cloud(vec2(p.x * (3.2 + n) + n * 7.7 + u_time * 0.02 * (n + 1.0), n)) - 0.35);
    vec3 land = mix(low, top * 0.30, 0.42 + 0.19 * n) * (0.62 - 0.14 * n);
    c = mix(c, land, ss(-0.5 / u_pixels.y, 1.2 / u_pixels.y, uv.y - ridge));
  }
  return c;
}
void main() {
  vec2 uv = at * 0.5 + 0.5;
  if (u_kind == 4) {
    float g = hash(floor(gl_FragCoord.xy * (1080.0 / u_pixels.x) * 0.5) + floor(u_time * 24.0) * vec2(17.0, 59.0)) - 0.5;
    vec2 v = (uv - 0.5) * vec2(0.9, 1.0);
    float dark = ss(0.30, 0.78, length(v)) * 0.34;
    float a = clamp(dark + max(-g, 0.0) * 0.085 * u_lit, 0.0, 1.0);
    color = vec4(vec3(max(g, 0.0) * 0.060 * u_lit), a);
    return;
  }
  vec3 c;
  if (u_kind == 1) c = folds(uv);
  else if (u_kind == 2) c = sky(uv);
  else if (u_kind == 3) {
    vec2 q = (uv - 0.5) * vec2(u_wide, 1.0) / max(u_wide, 1.0) * (0.72 + 0.05 * sin(u_time * 0.7)) + 0.5;
    q += 0.06 * vec2(sin(u_time * 0.5 + uv.y * 3.0), cos(u_time * 0.43 + uv.x * 3.0));
    float l = max(log2(float(textureSize(u_picture, 0).x)) - 3.0, 0.0);
    c = vec3(0.0);
    for (int i = 0; i < 8; i++) { float a = float(i) * 0.7854 + 0.4; c += textureLod(u_picture, q + vec2(cos(a), sin(a)) * 0.085, l).rgb; }
    c /= 8.0;
    float grey = dot(c, vec3(0.3, 0.6, 0.1));
    c = max(mix(vec3(grey), c, 1.35), 0.0);
  } else {
    vec2 p = vec2(uv.x * 0.5625, uv.y);
    c = u_inks[0] * 0.035;
    c += u_inks[1] * 0.60 * exp(-2.6 * length(p - vec2(0.02 + 0.10 * sin(u_time * 0.4), 0.10)));
    c += u_inks[2] * 0.40 * exp(-2.9 * length(p - vec2(0.58, 0.62 + 0.10 * cos(u_time * 0.33))));
    c += u_inks[3] * 0.14 * exp(-3.4 * length(p - vec2(0.20, 1.02)));
  }
  c *= u_lit;
  // No steps in what fades softly.
  c += (hash(gl_FragCoord.xy + fract(u_time) * 71.0) - 0.5) / 255.0;
  color = vec4(max(c, 0.0), 1.0);
}
