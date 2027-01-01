// A page's units: y runs down and z away from the eye. At z = 0 a unit is a unit.
uniform vec3 u_eye;
uniform float u_roll;
uniform float u_focal;
// Half the size of the page.
uniform vec2 u_page;
vec4 project(vec3 p) {
  vec3 q = p - u_eye;
  float s = sin(u_roll), c = cos(u_roll);
  q.xy = mat2(c, s, -s, c) * q.xy;
  return vec4(q.x * u_focal / u_page.x, -q.y * u_focal / u_page.y, 0.0, q.z);
}
