precision highp float;
in vec2 uv;
out vec4 color;
uniform sampler2D u_picture;
// Hard edges in the picture are smoothed along their own direction.
void main() {
  vec2 px = 1.0 / vec2(textureSize(u_picture, 0));
  vec3 weigh = vec3(0.299, 0.587, 0.114);
  vec4 here = texture(u_picture, uv);
  float m = dot(here.rgb, weigh);
  float nw = dot(texture(u_picture, uv + vec2(-1.0, 1.0) * px).rgb, weigh), ne = dot(texture(u_picture, uv + px).rgb, weigh);
  float sw = dot(texture(u_picture, uv - px).rgb, weigh), se = dot(texture(u_picture, uv + vec2(1.0, -1.0) * px).rgb, weigh);
  float low = min(m, min(min(nw, ne), min(sw, se))), high = max(m, max(max(nw, ne), max(sw, se)));
  if (high - low < max(0.04, high * 0.10)) { color = here; return; }
  vec2 along = vec2((sw + se) - (nw + ne), (nw + sw) - (ne + se));
  float ease = max((nw + ne + sw + se) * 0.03125, 0.0078);
  along = clamp(along / (min(abs(along.x), abs(along.y)) + ease), -6.0, 6.0) * px;
  vec4 a = 0.5 * (texture(u_picture, uv - along / 6.0) + texture(u_picture, uv + along / 6.0));
  vec4 b = a * 0.5 + 0.25 * (texture(u_picture, uv - along * 0.5) + texture(u_picture, uv + along * 0.5));
  float l = dot(b.rgb, weigh);
  color = l < low || l > high ? a : b;
}
