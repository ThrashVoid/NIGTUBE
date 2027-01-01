in vec2 at;
in vec3 world;
out vec4 color;
// 0 a picture, 1 letters in one colour, 2 a soft patch of colour, 3 a picture seen through letters, 4 letters as outlines.
uniform int u_kind;
uniform sampler2D u_picture;
uniform sampler2D u_letters;
// Half its size in units, and how round its corners are.
uniform vec2 u_half;
uniform float u_round;
// How far out of focus it is, in units.
uniform float u_blur;
uniform vec4 u_tint;
uniform vec4 u_foot;
// Part of the picture: left, top, width, height.
uniform vec4 u_part;
uniform float u_lit;
// Where a band of light crosses it, -2 to 2, and how strong it is.
uniform vec2 u_sheen;
float box(vec2 p, vec2 b, float r) { vec2 q = abs(p) - b + r; return length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - r; }
float level(sampler2D t, vec2 size) {
  vec2 texels = vec2(textureSize(t, 0)) * size / (2.0 * u_half);
  return log2(max(1.0, u_blur * max(texels.x, texels.y) * 0.9));
}
void main() {
  vec2 st = at * 0.5 + 0.5;
  vec2 dx = dFdx(st), dy = dFdy(st);
  float d = box(at * u_half, u_half, u_round);
  float soft = max(fwidth(d), 0.0001) * 0.75 + u_blur;
  float inside = 1.0 - smoothstep(-soft, soft, d);
  if (u_kind == 2) { color = mix(u_tint, u_foot, clamp(st.y, 0.0, 1.0)) * inside; return; }
  float ink = 1.0;
  if (u_kind == 1 || u_kind == 3 || u_kind == 4) {
    float l = level(u_letters, vec2(1.0));
    // Sharp letters stay sharp when they are seen at a slant.
    float own = log2(max(1.0, max(length(dx * vec2(textureSize(u_letters, 0))), length(dy * vec2(textureSize(u_letters, 0))))));
    vec2 in_st = clamp(st, 0.0, 1.0);
    ink = textureLod(u_letters, in_st, max(l, own)).r;
    vec2 over = max(abs(at) - 1.0, 0.0) * u_half;
    ink *= 1.0 - smoothstep(0.0, max(u_blur, 0.5), max(over.x, over.y));
    if (u_kind == 4) ink *= 1.0 - smoothstep(0.80, 0.97, textureLod(u_letters, in_st, 3.2).r);
    if (u_kind != 3) { color = mix(u_tint, u_foot, clamp(st.y, 0.0, 1.0)) * ink; return; }
  }
  vec2 uv = u_part.xy + clamp(st, 0.0, 1.0) * u_part.zw;
  float l = log2(max(1.0, u_blur * max(float(textureSize(u_picture, 0).x) * u_part.z / (2.0 * u_half.x), 0.001) * 0.9));
  vec2 size = vec2(textureSize(u_picture, 0));
  float own = log2(max(1.0, max(length(dx * u_part.zw * size), length(dy * u_part.zw * size))));
  vec3 c = textureLod(u_picture, uv, max(l, own)).rgb * u_lit;
  float band = (at.x + at.y * 0.45) - u_sheen.x;
  c += u_sheen.y * (exp(-band * band * 7.0) * 0.55 + exp(-band * band * 120.0) * 0.35) * (c * 0.7 + 0.3);
  if (u_kind == 0) {
    // The edge of the cardboard catches a little light.
    float rim = (1.0 - smoothstep(0.0, 1.4, -d)) * step(d, 0.0);
    c += rim * 0.16 * u_lit;
  }
  float a = u_tint.a * (u_kind == 3 ? ink : inside);
  color = vec4(c * a, a);
}
