precision highp float;
in vec2 uv;
out vec4 color;
uniform vec2 u_size;
// Seconds it has moved. It hurries a little with loud music and rests with the song.
uniform float u_time;
// Every pitch, low to high, over the last seconds: a ring of moments.
uniform sampler2D u_rows;
uniform float u_head;
uniform sampler2D u_now;
uniform sampler2D u_before;
uniform float u_mix;
// 1 with a cover, 0 without.
uniform float u_has;
// The cover's colours.
uniform vec3 u_first;
uniform vec3 u_second;
uniform vec3 u_third;
uniform float u_low;
uniform float u_mid;
uniform float u_high;
uniform float u_full;
uniform float u_beat;
uniform float u_alpha;

const float TAU = 6.2831853;
float hash(vec2 p) { p = fract(p * vec2(123.34, 456.21)); p += dot(p, p + 45.32); return fract(p.x * p.y); }
float noise(vec2 p) {
  vec2 i = floor(p), f = fract(p);
  f = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
  return mix(mix(hash(i), hash(i + vec2(1.0, 0.0)), f.x), mix(hash(i + vec2(0.0, 1.0)), hash(i + vec2(1.0, 1.0)), f.x), f.y);
}
float cloud(vec2 p) { return noise(p) * 0.57 + noise(p * 2.1 + 7.3) * 0.28 + noise(p * 4.3 + 1.7) * 0.15; }
// How loud a pitch was some seconds ago. `x` goes from the lowest, 0, to the highest, 1.
float heard(float x, float ago) { return texture(u_rows, vec2(x, (u_head - ago * 30.0 + 0.5) / 128.0)).r; }
vec3 linear(vec3 c) { return pow(max(c, 0.0), vec3(2.2)); }
// The cover at a place, from sharp (0) to nothing but its colours (9), in linear light.
vec3 cover(vec2 st, float level) {
  vec3 now = textureLod(u_now, st, level).rgb;
  if (u_mix < 0.999) now = mix(textureLod(u_before, st, level).rgb, now, smoothstep(0.0, 1.0, u_mix));
  return linear(now);
}
// A colour with its lightness set, so that dark covers glow and pale ones keep their hue.
vec3 tone(vec3 c, float light) {
  vec3 l = linear(c);
  float y = dot(l, vec3(0.2126, 0.7152, 0.0722));
  float grey = dot(c, vec3(0.333));
  l = mix(vec3(y), l, 0.90);
  return max(l, 0.0) * light / max(y, 0.02 + 0.03 * grey);
}
// One of the cover's own colours, always the same for the same number.
vec3 swatch(float n, float light) {
  if (u_has < 0.5) return tone(mix(mix(u_first, u_second, hash(vec2(n, 1.0))), u_third, hash(vec2(n, 2.0)) * 0.6), light);
  vec3 c = cover(vec2(hash(vec2(n, 3.7)), hash(vec2(n, 9.1))) * 0.8 + 0.1, 5.5);
  return tone(pow(c, vec3(1.0 / 2.2)), light);
}
// From light to the screen: soft in the highlights, darker where small text stands, with a
// little grain against steps in the dark.
void show(vec3 light) {
  vec2 q = vec2(uv.x, 1.0 - uv.y);
  light *= 1.0 - 0.55 * smoothstep(0.80, 1.0, q.y);
  light *= 1.0 - 0.35 * smoothstep(0.12, 0.0, q.y);
  // The song's name stands in this corner.
  light *= 1.0 - 0.72 * smoothstep(1.0, 0.25, length((q - vec2(0.05, 1.0)) * u_size / vec2(360.0, 190.0) * clamp(1100.0 / u_size.x, 0.5, 1.0)));
  light = max(light, 0.0);
  vec3 c = (light * (2.51 * light + 0.03)) / (light * (2.43 * light + 0.59) + 0.14);
  c = pow(clamp(c, 0.0, 1.0), vec3(1.0 / 2.2));
  c += (hash(gl_FragCoord.xy * 0.731 + fract(u_time) * 17.0) - 0.5) * 0.014;
  color = vec4(clamp(c, 0.0, 1.0), 1.0) * u_alpha;
}
