in vec2 at;
in vec3 world;
flat in float much;
flat in float mark;
flat in float fresh;
out vec4 color;
uniform vec3 u_ink[3];
uniform vec3 u_eye;
uniform vec3 u_mid;
uniform vec3 u_x;
uniform vec3 u_y;
// 1 the beams, -1 what the record shows of them.
uniform float u_side;
uniform float u_alpha;
uniform float u_dim;
void main() {
  float seen = 1.0;
  if (u_side < 0.0) {
    // Only where the record lies between it and the eye.
    vec3 N = normalize(cross(u_x, u_y)), ray = world - u_eye;
    vec3 hit = u_eye + ray * dot(u_mid - u_eye, N) / dot(ray, N) - u_mid;
    float size = dot(u_x, u_x);
    float r = length(vec2(dot(hit, u_x), dot(hit, u_y)) / size);
    seen = (1.0 - smoothstep(0.96, 0.98, r)) * smoothstep(0.34, 0.36, r) * 0.34 * (1.0 - at.y * 0.8);
  }
  float w = fwidth(at.x);
  float core = 1.0 - smoothstep(1.0 - w, 1.0 + w, abs(at.x));
  float glow = exp(-at.x * at.x * 0.75) * 0.30;
  vec3 ink = mix(u_ink[1], u_ink[0], clamp(at.y * 0.9 + much * 0.35, 0.0, 1.0));
  ink = mix(ink, vec3(1.0), clamp(0.18 + fresh * 0.8 + mark, 0.0, 1.0));
  float fall = mix(0.45, 1.0, at.y) * (1.0 - smoothstep(0.985, 1.0, at.y));
  float dim = mix(u_dim, 1.0, mark);
  color = vec4(ink * (core + glow * (1.0 + 2.0 * mark)) * fall * seen * dim * u_alpha, 0.0);
}
