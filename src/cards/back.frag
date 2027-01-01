precision highp float;
in vec2 uv;
out vec4 color;
// What a lyric card's words stand on. All places are in parts of the card's shorter side, from
// its upper left corner, so that a card is the same at every size.
uniform vec2 u_size;
uniform float u_kind;
uniform float u_time;
// How round the corners are, for the picture of it in the window.
uniform float u_round;
uniform sampler2D u_cover;
uniform float u_has;
uniform vec3 u_back;
uniform vec3 u_ink;
uniform vec3 u_pop;
// Where the cover is: its middle, half its width and half its height.
uniform vec4 u_place;
// How many stills there are, how far the record is out of its sleeve, or how much of the card's
// own colour the light has.
uniform float u_count;

const float TAU = 6.2831853;
float hash(vec2 p) { p = fract(p * vec2(123.34, 456.21)); p += dot(p, p + 45.32); return fract(p.x * p.y); }
float noise(vec2 p) {
  vec2 i = floor(p), f = fract(p);
  f = f * f * (3.0 - 2.0 * f);
  return mix(mix(hash(i), hash(i + vec2(1.0, 0.0)), f.x), mix(hash(i + vec2(0.0, 1.0)), hash(i + vec2(1.0, 1.0)), f.x), f.y);
}
float cloud(vec2 p) { return noise(p) * 0.55 + noise(p * 2.03 + 7.3) * 0.28 + noise(p * 4.1 + 1.7) * 0.17; }
float light(vec3 c) { return dot(c, vec3(0.299, 0.587, 0.114)); }
mat2 turn(float a) { return mat2(cos(a), -sin(a), sin(a), cos(a)); }
// The cover, or a sun over a sea of the card's colours where a song has none.
vec3 art(vec2 st, float level) {
  if (u_has > 0.5) return textureLod(u_cover, st, level).rgb;
  float soft = 0.004 + 0.02 * level;
  vec3 sky = mix(u_back * 0.55, mix(u_back, u_pop, 0.5), smoothstep(0.0, 0.62, st.y));
  float sun = smoothstep(soft, -soft, length(st - vec2(0.5, 0.52)) - 0.24);
  vec3 c = mix(sky, mix(u_pop, vec3(1.0), 0.45), sun);
  float sea = smoothstep(-soft, soft, st.y - 0.62);
  float wave = 0.5 + 0.5 * sin(st.y * 150.0 / (0.4 + st.y) + 2.0 * sin(st.x * 9.0));
  return mix(c, mix(u_back * 0.30, mix(u_pop, vec3(1.0), 0.3), wave * 0.55 * smoothstep(0.34, 0.0, abs(st.x - 0.5))), sea);
}
// Coarse fibres and fine grain, around 0.
float paper(vec2 q) {
  float fibre = noise(turn(0.6) * q * vec2(210.0, 26.0)) + noise(turn(-0.9) * q * vec2(190.0, 22.0)) - 1.0;
  return fibre * 0.5 + (hash(floor(q * 1080.0)) - 0.5) * 0.7 + (cloud(q * 3.0) - 0.5) * 0.6;
}
// How deep a rounded box's shadow is at `p` from its middle.
float shadow(vec2 p, vec2 half_size, float soft) {
  vec2 d = abs(p) - half_size;
  return 1.0 - smoothstep(-soft * 0.4, soft, length(max(d, 0.0)) + min(max(d.x, d.y), 0.0));
}

vec3 plain(vec2 q) { return u_back * (1.0 + 0.030 * paper(q)); }

// Two inks on pale paper, each in dots of its own angle, as a cheap press prints.
float dots(vec2 q, float angle, float fine, float dark, float px) {
  vec2 g = turn(angle) * q * fine;
  float d = length(fract(g) - 0.5);
  float want = sqrt(clamp(dark, 0.0, 1.0)) * 0.74;
  float edge = 0.9 * fine * px;
  return smoothstep(want + edge, want - edge, d) * step(0.02, dark);
}
vec3 print_(vec2 q, float px) {
  vec3 sheet = u_ink * (1.0 + 0.035 * paper(q));
  vec2 p = q - u_place.xy;
  vec2 d = abs(p) - u_place.zw;
  float inside = smoothstep(px, -px, max(d.x, d.y));
  float zoom = 1.06 + 0.02 * sin(u_time * 0.35);
  // The screen's plates never lie quite on each other.
  float shake = floor(u_time * 6.0);
  vec2 off = (vec2(hash(vec2(shake, 1.0)), hash(vec2(shake, 2.0))) - 0.5) * 0.0022;
  float fit = max(u_place.z, u_place.w) * 2.0;
  float a = light(art(0.5 + p / fit / zoom, 1.5)), b = light(art(0.5 + (p + vec2(0.004, -0.003) + off) / fit / zoom, 1.5));
  float low = light(art(vec2(0.5), 7.0));
  // Bright covers and dark ones both use the whole range.
  float lift = clamp(0.46 - low, -0.22, 0.24);
  a = smoothstep(0.04, 0.92, a + lift); b = smoothstep(0.06, 0.95, b + lift);
  float rough = 0.90 + 0.10 * noise(q * 420.0);
  float one = dots(q + off, 0.26, 92.0, pow(1.0 - a, 0.85) * 1.05, px) * inside * rough;
  float two = dots(q, 0.96, 92.0, smoothstep(0.46, 1.06, 1.0 - b) * 1.05, px) * inside * rough;
  return sheet * mix(vec3(1.0), u_pop, one) * mix(vec3(1.0), u_back, two);
}

// The cover runs into slow light.
vec3 glow(vec2 q, vec2 far) {
  vec2 p = (q - far * 0.5) / max(far.x, far.y);
  float t = u_time * 0.16 + 4.0;
  for (int i = 1; i < 5; i++) {
    float n = float(i);
    p += vec2(sin(p.y * 2.9 * n + t * 1.3 + n * 1.7), cos(p.x * 2.6 * n - t * 1.1 + n * 2.3)) * 0.15 / n;
  }
  vec3 c = vec3(0.0);
  for (int i = 0; i < 5; i++) { float a = float(i) * 1.2566; c += art(0.5 + p * 0.82 + 0.03 * vec2(cos(a), sin(a)), 5.2); }
  c /= 5.0;
  float l = light(c);
  c = mix(vec3(l), c, 1.35);
  // `u_count` is how much of the card's own colour there is, with the cover's light and dark left in it.
  vec3 own = mix(u_back, mix(u_pop, u_back, 0.45), smoothstep(0.10, 0.75, l)) * (0.55 + 1.1 * l);
  c *= 0.40 / max(l, 0.24);
  c = mix(c, own, u_count);
  vec2 v = (q - far * 0.5) / far;
  c *= 0.72 + 0.34 * smoothstep(0.75, 0.0, length(v));
  // Folds catch a little light, like cloth.
  float fold = sin(p.x * 9.0 + p.y * 6.0 + t) * 0.5 + 0.5;
  c += mix(u_pop, vec3(1.0), 0.3) * 0.10 * pow(fold, 5.0);
  return c + (hash(q * 977.0 + fract(u_time)) - 0.5) * 0.030;
}

// A page with the cover taped to it.
vec3 page(vec2 q, vec2 far, float px) {
  float sun = 1.03 - 0.10 * smoothstep(0.0, 1.5, length(q - vec2(0.15, 0.1)) / length(far));
  vec3 c = u_ink * sun * (1.0 + 0.045 * paper(q));
  // Light through a window lies across it.
  vec2 w = turn(0.42) * (q - far * vec2(0.62, 0.40));
  float pane = smoothstep(0.05, 0.0, abs(fract(w.x * 1.35 + 0.5) - 0.5) - 0.40) * smoothstep(0.05, 0.0, abs(fract(w.y * 0.85 + 0.5) - 0.5) - 0.43);
  float sway = 0.5 + 0.5 * cloud(w * 2.2 + vec2(u_time * 0.10, 3.0));
  c *= 1.0 + 0.085 * (pane * sway - 0.45);
  vec2 p = turn(-0.055) * (q - u_place.xy);
  float half_w = u_place.z, rim = half_w * 0.085;
  vec2 frame = vec2(half_w + rim, half_w + rim * 1.9);
  vec2 at = p - vec2(0.0, rim * 0.9);
  c *= 1.0 - 0.34 * shadow(at - vec2(0.006, 0.016), frame, 0.075) - 0.20 * shadow(at - vec2(0.001, 0.003), frame, 0.010);
  vec2 d = abs(at) - frame;
  float on = smoothstep(px, -px, max(d.x, d.y));
  c = mix(c, vec3(0.975, 0.97, 0.955) * (1.0 + 0.012 * paper(q + 3.0)) * (1.0 - 0.03 * (at.y / frame.y)), on);
  d = abs(p) - half_w;
  vec3 photo = art(0.5 + p / half_w * 0.5, 0.6);
  photo = mix(photo, vec3(light(photo)), 0.06) * 0.95 + 0.03;
  photo += 0.05 * smoothstep(0.5, 0.0, abs(p.x + p.y * 0.6 - half_w * 0.35) / half_w);
  c = mix(c, photo, smoothstep(px, -px, max(d.x, d.y)));
  // The tape is see-through, with torn ends.
  vec2 k = turn(0.10) * (p - vec2(0.0, -half_w - rim * 0.9));
  float torn = 0.006 * noise(vec2(k.y * 190.0, sign(k.x) * 3.0));
  d = abs(k) - vec2(half_w * 0.30 - torn, half_w * 0.095);
  float tape = smoothstep(px, -px, max(d.x, d.y));
  c = mix(c, c * 0.35 + vec3(0.93, 0.89, 0.76) * 0.60 + 0.02 * noise(k * vec2(20.0, 400.0)), tape * 0.86);
  return c;
}

// The sleeve, with its record on the way out.
vec3 record(vec2 q, vec2 far, float px) {
  vec2 mid = u_place.xy;
  float half_w = u_place.z;
  float lamp = smoothstep(1.25, 0.0, length((q - mid) / vec2(1.0, 1.15)) / max(far.x, far.y) * 1.5);
  vec3 c = u_back * (0.66 + 0.52 * lamp) * (1.0 + 0.02 * paper(q));
  vec2 centre = mid + vec2(half_w * u_count, 0.0);
  float R = half_w * 0.955;
  vec2 p = q - centre;
  float r = length(p) / R;
  c *= 1.0 - 0.50 * smoothstep(1.22, 0.92, length(p - vec2(0.012, 0.030)) / R);
  if (r < 1.02) {
    float a = atan(p.y, p.x);
    float spin = u_time * 3.49;
    // Grooves, with the gaps between the songs.
    float ring = noise(vec2(r * 330.0, 1.0)) * 0.6 + noise(vec2(r * 90.0, 7.0)) * 0.4;
    float gap = 0.0;
    gap += smoothstep(0.004, 0.0, abs(r - 0.555)) + smoothstep(0.004, 0.0, abs(r - 0.69)) + smoothstep(0.004, 0.0, abs(r - 0.83));
    float shine = pow(abs(cos(a + 0.62 + 0.03 * sin(spin + r * 3.0))), 26.0) + 0.55 * pow(abs(cos(a - 0.52)), 46.0);
    vec3 wax = vec3(0.030, 0.029, 0.034) + vec3(0.022) * ring;
    wax += mix(vec3(1.0), u_pop, 0.25) * shine * (0.16 + 0.20 * ring) * smoothstep(0.34, 0.44, r);
    wax += 0.10 * gap * (0.3 + shine);
    wax += 0.16 * smoothstep(0.018, 0.0, abs(r - 0.982)) * (0.35 + shine);
    vec2 s = turn(-spin) * p / R;
    vec3 label = mix(u_pop, art(0.5 + s * 1.30, 2.0), u_has > 0.5 ? 1.0 : 0.0);
    label *= 0.94 + 0.10 * shine;
    label *= 1.0 - 0.30 * smoothstep(0.010, 0.0, abs(r - 0.335)) - 0.18 * smoothstep(0.006, 0.0, abs(r - 0.12));
    wax = mix(wax, label, smoothstep(0.342, 0.342 - px / R * 1.5, r));
    wax = mix(wax, u_back * 0.55, smoothstep(0.030, 0.030 - px / R * 1.5, r));
    c = mix(c, wax, smoothstep(1.0, 1.0 - px / R * 1.5, r));
  }
  p = q - mid;
  c *= 1.0 - 0.55 * shadow(p - vec2(0.010, 0.022), vec2(half_w), 0.085) * (1.0 - 0.0);
  vec2 d = abs(p) - half_w;
  vec3 sleeve = art(0.5 + p / half_w * 0.5, 0.0);
  // Cardboard: a lit edge, a little wear in a ring where the record pressed from inside.
  float worn = smoothstep(0.03, 0.0, abs(length(p) / half_w - 0.93)) * cloud(q * 38.0);
  sleeve += 0.045 * worn;
  sleeve *= 1.03 - 0.10 * smoothstep(-1.0, 1.0, (p.x + p.y) / half_w * 0.5);
  float rim = max(d.x, d.y);
  sleeve += 0.16 * smoothstep(px * 2.5, 0.0, abs(rim + px * 1.5)) * step(p.x + p.y, 0.0);
  sleeve *= 1.0 - 0.35 * smoothstep(half_w * 0.035, 0.0, half_w - p.x);
  return mix(c, sleeve, smoothstep(px, -px, rim));
}

// Stills of a film, one under the other.
vec3 stills(vec2 q, vec2 far, float px) {
  float high = far.y / u_count, n = min(floor(q.y / high), u_count - 1.0);
  vec2 p = vec2(q.x - far.x * 0.5, q.y - (n + 0.5) * high);
  float wide = max(far.x, high);
  // Every still is another part of the cover, and the camera moves slowly in.
  float one = step(1.5, u_count);
  float zoom = mix(1.04, 1.36 + 0.30 * hash(vec2(n, 4.0)), one) + 0.012 * u_time;
  float free = (1.0 - 1.0 / zoom) * 0.5;
  vec2 move = vec2(hash(vec2(n, 1.0)) - 0.5, 0.0) * 2.0 * free * one;
  if (u_count > 1.5) move.y = ((n + 0.5) / u_count - 0.5) * (1.0 - high / wide / zoom) * 0.95;
  vec2 st = 0.5 + p / wide / zoom + move;
  vec3 c = art(st, 0.0);
  // Light spills around what is bright, as through an old lens.
  vec3 halo = vec3(0.0);
  for (int i = 0; i < 6; i++) { float a = float(i) * 1.0472; halo += art(st + 0.016 * vec2(cos(a), sin(a)), 4.0); }
  halo /= 6.0;
  c = mix(c, 1.0 - (1.0 - c) * (1.0 - halo * 0.55), 0.55);
  // The colours of a faded print: warm in the light, blue in the dark.
  float l = light(c);
  c = mix(vec3(l), c, 0.84);
  c = mix(c * vec3(0.86, 0.98, 1.10) + vec3(0.010, 0.022, 0.040), c * vec3(1.07, 1.0, 0.88), smoothstep(0.10, 0.75, l));
  c = c * 0.86 + 0.035;
  vec2 v = p / vec2(far.x, high);
  c *= 1.0 - 0.62 * smoothstep(0.28, 0.85, length(v));
  // The words stand on a shade.
  c *= 1.0 - 0.58 * smoothstep(0.02, 0.50, v.y);
  float frame = floor(u_time * 12.0);
  c += (noise(q * 620.0 + frame * 31.7) - 0.5) * 0.085 * (1.0 - 0.45 * l);
  float line = min(abs(q.y - high * round(q.y / high)), 1.0);
  float between = step(0.5, round(q.y / high)) * step(round(q.y / high), u_count - 0.5);
  return c * (1.0 - between * smoothstep(0.0055 + px, 0.0055, line));
}

void main() {
  float shorter = min(u_size.x, u_size.y), px = 1.0 / shorter;
  vec2 at = vec2(uv.x, 1.0 - uv.y) * u_size, q = at * px, far = u_size * px;
  vec3 c;
  if (u_kind < 0.5) c = plain(q);
  else if (u_kind < 1.5) c = print_(q, px);
  else if (u_kind < 2.5) c = glow(q, far);
  else if (u_kind < 3.5) c = page(q, far, px);
  else if (u_kind < 4.5) c = record(q, far, px);
  else c = stills(q, far, px);
  c += (hash(at) - 0.5) / 255.0;
  vec2 d = abs(at - u_size * 0.5) - u_size * 0.5 + u_round;
  float corner = u_round > 0.0 ? 1.0 - smoothstep(-0.5, 0.5, length(max(d, 0.0)) - u_round) : 1.0;
  color = vec4(clamp(c, 0.0, 1.0), 1.0) * corner;
}
