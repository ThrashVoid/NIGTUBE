// A wall of small lamps that shows the cover. The lamps shine brighter and grow where their
// pitch sounds: low notes at the left, high ones at the right, and each beat runs over the wall
// as a ring.
void main() {
  float aspect = u_size.x / u_size.y;
  vec2 p = (uv - 0.5) * vec2(aspect, 1.0);
  float rows = 54.0;
  // The wall bends away from the eye at its sides.
  float bend = 1.0 + 0.10 * p.x * p.x;
  vec2 wall = vec2(p.x * (1.0 + 0.05 * p.x * p.x), p.y * bend);
  vec2 g = wall * rows;
  // Every other row is shifted by half a lamp.
  g.x += 0.5 * mod(floor(g.y), 2.0);
  vec2 id = floor(g), in_cell = fract(g) - 0.5;
  vec2 at = (id + 0.5 - vec2(0.5 * mod(id.y, 2.0), 0.0)) / rows;
  float across = at.x / aspect + 0.5;
  // The cover fills the wall and wanders over it.
  float zoom = max(aspect, 1.0) * (1.02 + 0.03 * sin(u_time * 0.11));
  vec2 st = vec2(at.x, -at.y) / zoom + 0.5 + vec2(0.0, 0.14 * sin(u_time * 0.07));
  vec3 art = u_has > 0.5 ? cover(st, 3.6) : mix(tone(u_first, 0.25), tone(u_third, 0.25), across);
  float grey = dot(art, vec3(0.2126, 0.7152, 0.0722));
  art = max(mix(vec3(grey), art, 1.35), 0.0);
  // How high the music stands in this column: the lamps below that are lit.
  float loud = heard(0.03 + 0.92 * across, 0.0);
  float trail = heard(0.03 + 0.92 * across, 0.20);
  float high = at.y + 0.5;
  float top = 0.07 + 0.80 * loud;
  float lit = smoothstep(top + 0.018, top - 0.018, high);
  float crest = exp(-abs(high - top) * 26.0) * smoothstep(0.02, 0.2, loud);
  float after = smoothstep(0.10 + 0.80 * trail, 0.0, high);
  // A ring for every beat of the last second and a half.
  float away = length(at - vec2(0.0, -0.12));
  float ring = 0.0;
  for (int i = 0; i < 3; i++) { float ago = away * (0.95 + 0.0 * float(i)); ring += heard(0.13 + 0.03 * float(i), ago) / 3.0; }
  ring = smoothstep(0.52, 1.0, ring) * exp(-away * 1.3);
  float twinkle = 0.82 + 0.18 * sin(u_time * (1.0 + 2.0 * hash(id)) + 40.0 * hash(id + 7.0));
  float power = (0.16 + 0.20 * after + 1.30 * lit * (0.45 + 0.55 * high / max(top, 0.05)) + 1.9 * crest + 1.1 * ring) * twinkle;
  float size = 0.17 + 0.20 * clamp(power * 0.62, 0.0, 1.0) + 0.05 * clamp(grey * 2.0, 0.0, 1.0);
  float d = length(in_cell);
  float soft = rows / u_size.y;
  float bulb = smoothstep(size + soft, size - soft, d);
  vec3 dye = art * 1.5 + tone(u_first, 0.05) + mix(tone(u_first, 0.35), vec3(0.5), 0.35) * (0.55 * crest + 0.3 * ring) + tone(u_first, 0.10) * lit;
  vec3 light = dye * power * bulb * (1.25 - 0.55 * smoothstep(0.0, size, d));
  // A small spot where the glass mirrors the room, and the light between the lamps.
  light += vec3(0.05) * smoothstep(0.07, 0.02, length(in_cell - vec2(-0.09, 0.10))) * bulb;
  vec2 rest = abs(in_cell);
  light += dye * power * 0.20 * exp(-d * 3.2) * smoothstep(0.50, 0.20, max(rest.x, rest.y));
  light += tone(u_second, 0.0035) * (1.0 - bulb);
  light *= 1.0 - 0.45 * smoothstep(0.35, 1.0, length(p * vec2(0.72, 1.0)));
  show(light * 1.9);
}
