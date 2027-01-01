in vec2 at;
in vec3 world;
out vec4 color;
uniform vec3 u_eye;
uniform vec3 u_x;
uniform vec3 u_y;
uniform sampler2D u_picture;
uniform sampler2D u_days;
uniform vec3 u_ink[3];
uniform float u_spin;
uniform float u_light;
uniform float u_lit;
uniform float u_alpha;
uniform float u_blur;
float hash(float n) { return fract(sin(n * 127.1) * 43758.5453); }
float line(float x) { float i = floor(x), f = fract(x); return mix(hash(i), hash(i + 1.0), f * f * (3.0 - 2.0 * f)); }
void main() {
  float r = length(at);
  float px = fwidth(r);
  float edge = px * 0.75 + u_blur;
  float inside = 1.0 - smoothstep(1.0 - edge, 1.0 + edge, r);
  if (inside <= 0.0) { color = vec4(0.0); return; }
  float size = length(u_x);
  vec3 X = u_x / size, Y = u_y / size, N = normalize(cross(X, Y));
  vec3 V = normalize(u_eye - world);
  if (dot(N, V) < 0.0) N = -N;
  vec2 dir = at / max(r, 0.0001);
  vec3 R = X * dir.x + Y * dir.y, T = Y * dir.x - X * dir.y;
  float s = sin(u_spin), c = cos(u_spin);
  vec2 turned = mat2(c, -s, s, c) * at;
  const float LABEL = 0.345;
  vec3 col;
  // From the rim to the label, as it is played: the first day to the last.
  float day = clamp((0.965 - r) / (0.965 - 0.40), 0.0, 1.0);
  float much = texture(u_days, vec2(day, 0.5)).r;
  float cut = smoothstep(0.970, 0.962, r) * smoothstep(0.392, 0.402, r);
  // Grooves, as fine as can still be told apart.
  float fine = (line(r * 950.0) - 0.5) * (1.0 - smoothstep(0.25, 0.9, px * 950.0));
  float mid = (line(r * 260.0 + 9.0) - 0.5) * (1.0 - smoothstep(0.25, 0.9, px * 260.0));
  float wide = line(r * 70.0 + 3.0) - 0.5;
  float month = abs(fract(day * 12.0 + 0.5) - 0.5) / 12.0 * 0.565;
  float gap = (1.0 - smoothstep(0.0012, 0.0012 + max(0.002, px), month)) * cut * step(0.02, day) * step(day, 0.98);
  float groove = cut * (1.0 - gap);
  vec3 n = normalize(N + R * (fine * 0.34 + mid * 0.16 + wide * 0.05) * groove);
  vec3 light[3] = vec3[3](
    normalize(vec3(-0.75 + 0.35 * sin(u_light), -0.9, -0.55)),
    normalize(vec3(0.95, -0.25 + 0.4 * cos(u_light * 0.8), -0.65)),
    normalize(vec3(0.15 * sin(u_light * 0.6), 0.9, -0.40)));
  col = mix(vec3(0.010, 0.009, 0.013), u_ink[0] * 0.05, 0.5);
  for (int i = 0; i < 3; i++) {
    vec3 H = normalize(light[i] + V);
    float along = dot(T, H), face = max(dot(n, H), 0.0);
    float round_ = sqrt(max(1.0 - along * along, 0.0));
    // Seen from where the light is thrown back, all grooves would shine at once.
    float whole = 1.0 - 0.86 * smoothstep(0.90, 0.995, dot(N, H));
    float fan = (pow(round_, 90.0) * 0.50 + pow(round_, 900.0) * 1.1) * whole;
    float flat_ = pow(max(dot(N, H), 0.0), 240.0);
    float amount = mix(flat_ * 1.2, fan * (0.30 + 0.95 * much + 0.9 * fine + 0.7 * mid + 0.4 * wide) * (0.35 + 0.65 * face), groove);
    col += mix(u_ink[i], vec3(1.0), 0.16) * amount * (i == 0 ? 1.25 : i == 1 ? 0.85 : 0.5);
  }
  float rim = smoothstep(0.970, 0.985, r);
  col += rim * 0.10 * mix(u_ink[1], vec3(1.0), 0.5) * (0.4 + 0.6 * pow(max(dot(normalize(N + R * 1.2), light[0]), 0.0), 3.0) * 4.0);
  col += 0.05 * pow(1.0 - max(dot(N, V), 0.0), 3.0) * u_ink[1];
  // The label.
  float on = 1.0 - smoothstep(LABEL - px, LABEL + px, r);
  if (on > 0.0) {
    vec2 st = turned / LABEL * 0.5 + 0.5;
    vec2 ts = vec2(textureSize(u_picture, 0));
    float l = log2(max(1.0, px / LABEL * 0.5 * ts.x + u_blur * ts.x));
    vec3 label = textureLod(u_picture, st, l).rgb;
    float shine = pow(max(dot(N, normalize(light[0] + V)), 0.0), 12.0);
    label *= 0.80 + 0.35 * shine;
    label *= 1.0 - 0.30 * smoothstep(px, 0.0, abs(r - 0.145) - 0.0015);
    label = mix(label, vec3(0.02), 1.0 - smoothstep(0.022 - px, 0.022 + px, r));
    label += 0.25 * (1.0 - smoothstep(0.0, px * 1.5 + 0.002, abs(r - 0.024)));
    col = mix(col, label, on);
  }
  col *= u_lit;
  float a = inside * u_alpha;
  color = vec4(col * a, a);
}
