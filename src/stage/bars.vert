uniform vec3 u_mid;
uniform vec3 u_x;
uniform vec3 u_y;
uniform sampler2D u_days;
uniform int u_count;
uniform float u_shown;
uniform float u_base;
uniform float u_high;
uniform float u_thick;
uniform float u_spin;
uniform int u_mark;
uniform float u_marked;
// Which side of the record they stand on.
uniform float u_way;
uniform float u_grow;
out vec2 at;
out vec3 world;
flat out float much;
flat out float mark;
flat out float fresh;
void main() {
  int i = gl_InstanceID;
  float part = (float(i) + 0.5) / float(u_count);
  much = texelFetch(u_days, ivec2(i, 0), 0).r;
  mark = i == u_mark ? u_marked : 0.0;
  float t = clamp((u_shown * 1.12 - part) / 0.10, 0.0, 1.0);
  fresh = (1.0 - t) * step(0.001, t);
  float up = 1.0 - pow(1.0 - t, 3.0);
  up *= 1.0 + 0.35 * sin(t * 3.14159) ;
  float angle = part * 6.2831853 + u_spin;
  vec3 N = normalize(cross(u_x, u_y)) * u_way;
  vec3 foot = u_mid + (u_x * sin(angle) - u_y * cos(angle)) * u_base;
  float high = (much <= 0.0 ? 0.012 : 0.03 + 0.97 * much) * (1.0 + mark * 0.35) * (1.0 + u_grow * (0.4 + 0.6 * fract(sin(float(i) * 78.233) * 43758.5453)));
  vec3 head = foot + N * high * u_high * up;
  vec2 p = vec2(float(gl_VertexID & 1) * 2.0 - 1.0, float(gl_VertexID >> 1));
  vec3 middle = mix(foot, head, p.y);
  vec3 side = normalize(cross(head - foot + N * 0.001, u_eye - middle));
  float wide = u_thick * (1.0 + mark * 1.2) * 3.0;
  // A little longer than it is, for its round ends.
  world = middle + side * p.x * wide;
  at = vec2(p.x * 3.0, p.y);
  gl_Position = t <= 0.0 ? vec4(0.0, 0.0, 2.0, 1.0) : project(world);
}
