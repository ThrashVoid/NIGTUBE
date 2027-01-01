// Sheets of coloured paper with a hole cut in each, one under the other, and the cover at the
// bottom. Each hole has the shape of a moment: what sounds now is cut around the cover, and
// older moments move outwards.
const float SHEETS = 11.0;
float hole(float angle, float n) {
  // From the lowest note at the foot up both sides to the highest, so both ends meet.
  float turn = angle / TAU + 0.25;
  float pitch = abs(fract(turn) * 2.0 - 1.0);
  float ago = n * 0.115;
  float loud = heard(0.04 + 0.80 * pitch, ago);
  float wave = 0.5 + 0.5 * cos(angle * 3.0 + n * 1.25 + u_time * 0.16);
  float leaf = 0.5 + 0.5 * cos(angle * 8.0 - n * 0.55 - u_time * 0.10);
  return 0.205 + 0.052 * n + 0.0024 * n * n + (0.018 + 0.006 * n) * wave + (0.010 + 0.0035 * n) * leaf * leaf + loud * (0.075 + 0.010 * n);
}
vec3 sheet(float n, float id) {
  // Two sheets that lie together are never of one colour.
  float k = mod(id, 3.0);
  vec3 dye = k < 1.0 ? tone(u_first, 0.30) : k < 2.0 ? swatch(id, 0.24) : tone(u_second, 0.17);
  dye = mix(dye, swatch(id * 1.7 + 3.0, 0.22), 0.25);
  return dye * mix(1.15, 0.10, pow(n / SHEETS, 0.8));
}
void main() {
  float aspect = u_size.x / u_size.y;
  vec2 p = (uv - 0.5) * vec2(aspect, 1.0);
  p /= 1.0 + 0.022 * u_beat;
  float run = u_time * 0.30, part = fract(run), first = floor(run);
  vec3 light = vec3(0.0);
  float pixel = 1.0 / u_size.y;
  // Light falls from the upper left, so each sheet throws its shadow to the lower right.
  vec2 fall = vec2(-0.55, 0.83);
  float d = length(p), angle = atan(p.y, p.x);
  float shade = 1.0, left = 1.0;
  // From the top sheet down. Sheets move out and are taken away once they are past the edge.
  for (int i = int(SHEETS); i >= 0; i--) {
    float n = float(i) + part;
    float edge = hole(angle, n);
    float id = first - float(i) + 400.0;
    float born = i == 0 ? smoothstep(0.0, 0.55, part) : 1.0;
    float here = smoothstep(-pixel, pixel, d - edge) * born;
    if (here > 0.001) {
      vec3 paper = sheet(n, id);
      float fibre = noise(p * 260.0 + id * 9.0) * 0.5 + noise(p * vec2(90.0, 700.0) + id) * 0.5;
      paper *= 0.90 + 0.20 * fibre;
      // The cut edge is as thick as the paper is, and catches the light on one side.
      float rim = smoothstep(0.0050, 0.0015, d - edge);
      float lit = max(-dot(p / max(d, 0.001), fall), 0.0);
      paper += (paper * 1.1 + 0.05) * lit * rim;
      light += paper * shade * here * left;
      left *= 1.0 - here;
      if (left < 0.004) break;
    }
    // Under this sheet it is darker close to its edge.
    vec2 from = p + fall * 0.022;
    float gap = hole(atan(from.y, from.x), n) - length(from);
    shade *= mix(1.0, mix(0.30, 1.0, smoothstep(-0.010, 0.055, gap)), born);
    shade *= mix(1.0, mix(0.78, 1.0, smoothstep(0.0, 0.10, edge - d)), born);
  }
  if (left > 0.004) {
    vec2 st = vec2(p.x, -p.y) / 0.66 + 0.5;
    vec3 art = u_has > 0.5 ? cover(clamp(st, 0.0, 1.0), 0.0) : mix(tone(u_first, 0.3), tone(u_third, 0.3), st.y);
    light += art * 1.05 * shade * (1.0 + 0.25 * u_beat) * left;
  }
  light *= 1.0 - 0.35 * smoothstep(0.45, 1.05, length(p * vec2(0.75, 1.0)));
  show(light * 1.55);
}
