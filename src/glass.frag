precision highp float;
in vec2 uv;
layout(location = 0) out vec4 color;
#if PART == 3
layout(location = 1) out vec4 color_b;
#endif
uniform vec2 u_size;
uniform vec2 u_pointer;
uniform float u_time;
uniform float u_immersive;
// 0 frosted glass (milky, blurred), 1 liquid glass (clear, lens-like rims).
uniform float u_liquid;
uniform vec3 u_accent;
uniform vec3 u_secondary;
uniform vec4 u_panes[8];
uniform float u_radii[8];
// The cover backdrop: the playing song's smudged cover, the one it fades in over,
// the fade between them, and how much of the backdrop shows (0 stopped, 1 playing).
uniform sampler2D u_art_now;
uniform sampler2D u_art_before;
uniform float u_art_mix;
uniform float u_art;
// What this pass draws (PART, given before this text): 0 the whole window; 1 one pane of glass
// (the first of u_panes) over what has been drawn already, which is blurred in u_behind; 2 the
// backdrop once more, only along the window's top and bottom, where what scrolls there melts into
// it; 3 the field, small; 4 what is behind a pane, blurred, small.
// The field, drawn small once per step and read from there: it holds no detail, and its light is
// costly to work out for every pixel, several times over under a pane. The second one is ready to
// be seen, the first is not darkened yet.
uniform sampler2D u_field;
uniform sampler2D u_ready;
uniform float u_field_on;
uniform int u_count;
uniform float u_alpha;
// Darkens the backdrop, 0 to 1.
uniform float u_dim;
uniform sampler2D u_behind;
// How much of the small picture of it is in use.
uniform vec2 u_behind_part;
// Where the picture of what is behind starts, and its size, in pixels of the screen.
uniform vec4 u_behind_at;
uniform float u_scale;
// Solid until x and gone at y (from the top); gone at z and solid from w.
uniform vec4 u_melt;

// Contrast caps (relative luminance). Text is drawn on top of this pass, so capping the
// backdrop keeps every text colour at WCAG AA: TEXT_3 (L 0.35) on 0.014 is 6.2:1 and on a
// pane at 0.022 is 5.5:1; TEXT_2 (L 0.50) is 7.6:1 or more everywhere.
const float FIELD_CAP = 0.014;
const float PANE_CAP = 0.022;

float sdRound(vec2 p, vec2 h, float r) { vec2 q = abs(p) - h + r; return min(max(q.x, q.y), 0.0) + length(max(q, 0.0)) - r; }
vec3 field(vec2 q);
float luma(vec3 c) { return dot(pow(max(c, 0.0), vec3(2.2)), vec3(0.2126, 0.7152, 0.0722)); }
vec3 cap(vec3 c, float most) { float l = luma(c); return l > most ? c * pow(most / l, 1.0 / 2.2) : c; }

// The cover, smudged: scaled to fill the window (cropping its sides or top), zoomed in so
// its edges never show, drifting very slowly, then darkened and a little more saturated so
// it reads as coloured light rather than a picture. The caps in main() keep text readable.
vec3 cover(vec2 q) {
  float t = u_time * 0.05;
  float aspect = u_size.x / u_size.y;
  vec2 c = q - 0.5;
  c *= aspect > 1.0 ? vec2(1.0, 1.0 / aspect) : vec2(aspect, 1.0);
  vec2 st = 0.5 + c / 1.3 + vec2(sin(t) * 0.03, cos(t * 0.8) * 0.03);
  vec3 now = texture(u_art_now, st).rgb;
  vec3 before = texture(u_art_before, st).rgb;
  vec3 art = mix(before, now, u_art_mix);
  float grey = dot(art, vec3(0.299, 0.587, 0.114));
  art = max(mix(vec3(grey), art, 1.35), 0.0);
  return art * 0.40 + vec3(0.012, 0.012, 0.016);
}

// The field behind everything.
vec3 scene(vec2 q) { return u_field_on > 0.5 ? texture(u_field, vec2(q.x, 1.0 - q.y)).rgb : field(q); }

// Near-black ink with broad, slowly drifting artwork light.
// The brightest bloom rises from the window's foot, behind the dock.
vec3 field(vec2 q) {
  float t = u_time * 0.08;
  float aspect = u_size.x / u_size.y;
  vec2 a = q * vec2(aspect, 1.0);
  vec3 ink = vec3(0.030, 0.032, 0.040);
  vec2 d1 = vec2(sin(t) * 0.04, cos(t * 0.7) * 0.06);
  float g1 = exp(-length((a - vec2(0.50, 1.06) * vec2(aspect, 1.0) - d1) * vec2(0.62, 1.25)) * 2.7);
  float g2 = exp(-length((a - vec2(0.78, 0.18) * vec2(aspect, 1.0) + d1) * vec2(1.0, 1.4)) * 2.6);
  float g3 = exp(-length((a - vec2(0.10, 0.05) * vec2(aspect, 1.0)) * vec2(1.0, 1.4)) * 2.8);
  vec3 calm = ink + u_accent * g1 * 0.42 + u_secondary * g2 * 0.16 + u_accent * g3 * 0.10;
  // Full screen: broad artwork-coloured light, as in the original immersive player.
  vec2 drift = vec2(sin(t * 0.8) * 0.10, cos(t * 0.65) * 0.09);
  float warm = exp(-length((q - vec2(0.22, 0.42) - drift) * vec2(1.2, 1.0)) * 2.2);
  float cool = exp(-length((q - vec2(0.85, 0.72) + drift) * vec2(1.0, 1.2)) * 2.5);
  vec3 ambient = ink + u_accent * warm * 0.55 + u_secondary * cool * 0.42;
  vec3 light = mix(calm, ambient, u_immersive);
  if (u_art < 0.001) return light;
  // Behind a page the cover is a dark room with one broad light at its foot; lyrics have all of it.
  float room = mix(0.60, 1.06, clamp(exp(-length((a - vec2(0.50, 1.04) * vec2(aspect, 1.0) - d1) * vec2(0.55, 1.30)) * 1.9) * 1.25, 0.0, 1.0));
  vec3 art = mix(cap(cover(q), FIELD_CAP * 1.15) * room, cover(q), u_immersive);
  return mix(light, art, u_art);
}

// Frosted sample: the field averaged over a small disc (cheap blur), offset by refraction.
vec3 frosted(vec2 q, vec2 offset) {
  vec2 px = 1.0 / u_size;
  vec3 sum = scene(q + offset) * 2.0;
  for (int i = 0; i < 8; i++) {
    float ang = float(i) * 0.785398;
    sum += scene(q + offset + vec2(cos(ang), sin(ang)) * 46.0 * px);
  }
  return sum / 10.0;
}

// Liquid sample: barely blurred, with the colours split slightly where the rim bends
// light (chromatic dispersion), so the glass reads as a clear lens rather than frost.
vec3 liquid(vec2 q, vec2 offset) {
  vec2 px = 1.0 / u_size;
  vec3 c = vec3(scene(q + offset * 1.08).r, scene(q + offset).g, scene(q + offset * 0.92).b);
  vec3 sum = c * 2.0;
  for (int i = 0; i < 6; i++) {
    float ang = float(i) * 1.047198;
    sum += scene(q + offset + vec2(cos(ang), sin(ang)) * 12.0 * px);
  }
  return sum / 8.0;
}

#if PART == 4
// What was drawn there, blurred: its smaller copies, averaged over a disc.
void main() {
  float lq = clamp(u_liquid, 0.0, 1.0);
  float reach = mix(26.0, 8.0, lq), level = mix(3.0, 1.6, lq) + log2(max(u_scale, 1.0));
  vec2 at = gl_FragCoord.xy / u_behind_part * u_behind_at.zw;
  vec3 sum = vec3(0.0);
  for (int i = 0; i < 20; i++) {
    float a = float(i) * 2.399963;
    float r = sqrt((float(i) + 0.5) / 20.0) * reach * u_scale;
    sum += textureLod(u_behind, clamp((at + vec2(cos(a), sin(a)) * r) / u_behind_at.zw, 0.0, 1.0), level).rgb;
  }
  color = vec4(sum / 20.0, 1.0);
}
#endif

#if PART == 1
vec3 behind(vec2 offset) {
  vec2 at = (gl_FragCoord.xy + vec2(offset.x, -offset.y) * u_scale - u_behind_at.xy) / u_behind_at.zw * u_behind_part;
  return texture(u_behind, clamp(at, vec2(0.5), u_behind_part - 0.5) / vec2(textureSize(u_behind, 0))).rgb;
}

// One pane that floats over the page: its blurred view of what passes under it, lifted a little,
// with a lit rim and a soft shadow.
void main() {
  vec2 p = vec2(uv.x, 1.0 - uv.y) * u_size;
  vec4 pane = u_panes[0];
  vec2 h = pane.zw * 0.5;
  vec2 c = pane.xy + h;
  float radius = u_radii[0];
  float lq = clamp(u_liquid, 0.0, 1.0);
  float d = sdRound(p - c, h, radius);
  float under = sdRound(p - c - vec2(0.0, 9.0), h - 5.0, radius - 5.0);
  float shadow = 0.42 * exp(-max(under, 0.0) / 11.0) * step(0.0, d + 1.0);
  float inside = 1.0 - smoothstep(-0.7, 0.7, d);
  vec3 glass = vec3(0.0);
  if (inside > 0.0) {
    vec2 n = normalize(vec2(sdRound(p - c + vec2(0.75, 0.0), h, radius) - d, sdRound(p - c + vec2(0.0, 0.75), h, radius) - d) + vec2(0.00001));
    float rim = mix(16.0, 26.0, lq);
    float bulge = 1.0 - sqrt(max(0.0, 1.0 - pow(1.0 - clamp(-d / rim, 0.0, 1.0), 2.0)));
    vec3 seen = behind(-n * bulge * mix(14.0, 34.0, lq));
    float grey = dot(seen, vec3(0.299, 0.587, 0.114));
    seen = max(mix(vec3(grey), seen, 1.35), 0.0);
    float top = 1.0 - clamp((p.y - pane.y) / pane.w, 0.0, 1.0);
    float lift = mix(0.075, 0.03, u_dim) + 0.045 * top * top;
    glass = cap(seen * mix(0.9, 0.62, u_dim), 0.024) + vec3(lift, lift, lift * 1.06);
    glass = cap(glass, 0.036);
    float edge = exp(-abs(d + 1.0) * mix(1.5, 0.7, lq));
    float key = pow(max(dot(n, normalize(vec2(-0.3, -1.0))), 0.0), 2.0);
    float back = pow(max(dot(n, normalize(vec2(0.3, 1.0))), 0.0), 3.0);
    float spec = pow(max(dot(n, normalize(u_pointer - c + vec2(0.01))), 0.0), 8.0);
    glass += vec3(0.98, 0.99, 1.0) * edge * (0.07 + 0.26 * key + 0.10 * back + 0.12 * spec + 0.16 * lq * key);
  }
  float a = inside + (1.0 - inside) * shadow;
  color = vec4(glass * inside, a) * u_alpha;
}

#endif

// The field as the window shows it.
vec3 ready(vec2 q, vec3 light) {
  vec3 bg = cap(light, FIELD_CAP);
  // Soft vignette, darker toward the bottom.
  bg *= 0.86 + 0.14 * (1.0 - q.y);
  return mix(bg, bg * 0.42 + vec3(0.012, 0.012, 0.014), u_dim);
}
vec3 shown(vec2 q) { return u_field_on > 0.5 ? texture(u_ready, uv).rgb : ready(q, field(q)); }

#if PART == 3
void main() {
  vec2 q = vec2(uv.x, 1.0 - uv.y);
  vec3 light = field(q);
  color = vec4(light, 1.0);
  color_b = vec4(ready(q, light), 1.0);
}
#endif

#if PART == 2
void main() {
  vec2 q = vec2(uv.x, 1.0 - uv.y);
  float y = q.y * u_size.y;
  float veil = max(1.0 - smoothstep(u_melt.x, u_melt.y, y), smoothstep(u_melt.z, u_melt.w, y)) * u_alpha;
  color = vec4(shown(q), 1.0) * veil;
}
#endif

#if PART == 0
void main() {
  vec2 q = vec2(uv.x, 1.0 - uv.y);
  vec2 p = q * u_size;
  vec3 bg = shown(q);
  float lq = clamp(u_liquid, 0.0, 1.0);
  for (int i = 0; i < u_count; i++) {
    vec4 pane = u_panes[i];
    if (pane.z < 1.0) continue;
    float radius = u_radii[i];
    vec2 c = pane.xy + pane.zw * 0.5;
    vec2 h = pane.zw * 0.5;
    float d = sdRound(p - c, h, radius);
    // A soft drop shadow lifts each pane off the field.
    if (d > 0.0) { float s = exp(-d / 18.0) * 0.30; bg *= 1.0 - s; }
    if (d > 0.7) continue;
    vec2 n = normalize(vec2(sdRound(p - c + vec2(0.75, 0.0), h, radius) - d, sdRound(p - c + vec2(0.0, 0.75), h, radius) - d) + vec2(0.00001));
    // The glass bends light only near its rim, like a thick, rounded slab; liquid glass has
    // a wider, stronger lens there.
    float rim = mix(22.0, 34.0, lq);
    float bulge = sqrt(max(0.0, 1.0 - pow(clamp(-d / rim, 0.0, 1.0), 2.0)));
    vec3 normal = normalize(vec3(n * bulge * mix(0.8, 1.7, lq), 1.0));
    vec3 ray = refract(vec3(0.0, 0.0, -1.0), normal, 1.0 / 1.46);
    vec2 offset = ray.xy * mix(26.0, 72.0, lq) / u_size;
    float top = 1.0 - clamp((p.y - pane.y) / pane.w, 0.0, 1.0);
    vec3 glass;
    if (lq < 0.5) {
      glass = frosted(q, offset);
      // Milky frost: lift the blurred field toward a cool white, brighter toward the top.
      // Over a cover the frost is thinner, so the cover's colour carries through the pane.
      glass = glass * mix(1.15, 1.3, u_art) + mix(vec3(0.075, 0.078, 0.086), vec3(0.03, 0.031, 0.035), u_art) + vec3(0.014) * top;
    } else {
      glass = liquid(q, offset);
      // Clear glass: the backdrop's own colour, slightly brightened, with a sheen that
      // runs along the inside of the top edge.
      // No frost is added, so the pane stays as dark and clear as what is behind it; the
      // glass shows in its thick rim instead: a meniscus that brightens toward the edge.
      float sheen = exp(d / 14.0) * top * top;
      float meniscus = smoothstep(-12.0, 0.0, d);
      glass = glass * mix(0.98, 1.12, u_art) + vec3(0.004) + vec3(0.045) * sheen + vec3(0.05, 0.052, 0.058) * meniscus * meniscus;
    }
    glass = cap(glass, PANE_CAP);
    // Rim light: a bright hairline on the top-left edge, a dimmer one opposite, and a
    // highlight that follows the pointer. It sits within a few px of the edge, clear of text.
    float edge = exp(-abs(d + mix(1.0, 2.0, lq)) * mix(1.4, 0.55, lq));
    float key = pow(max(dot(n, normalize(vec2(-0.45, -1.0))), 0.0), 3.0);
    float back = pow(max(dot(n, normalize(vec2(0.45, 1.0))), 0.0), 3.0);
    vec2 toward = normalize(u_pointer - c + vec2(0.01));
    float spec = pow(max(dot(n, toward), 0.0), 10.0);
    float light = mix(0.05 + 0.16 * key + 0.06 * spec, 0.10 + 0.42 * key + 0.20 * back + 0.22 * spec, lq);
    glass += vec3(0.96, 0.98, 1.0) * edge * light;
    float inside = 1.0 - smoothstep(-0.7, 0.7, d);
    bg = mix(bg, glass, inside);
  }
  float grain = fract(sin(dot(p, vec2(12.9898, 78.233))) * 43758.5453) - 0.5;
  color = vec4(bg + grain * 0.004, 1.0);
}
#endif
