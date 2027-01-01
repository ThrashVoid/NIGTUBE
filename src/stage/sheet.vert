uniform vec3 u_mid;
uniform vec3 u_x;
uniform vec3 u_y;
// How far the drawn part reaches past the edges, for what is soft.
uniform vec2 u_pad;
out vec2 at;
out vec3 world;
void main() {
  vec2 p = vec2(float(gl_VertexID & 1), float(gl_VertexID >> 1)) * 2.0 - 1.0;
  at = p * u_pad;
  world = u_mid + u_x * at.x + u_y * at.y;
  gl_Position = project(world);
}
