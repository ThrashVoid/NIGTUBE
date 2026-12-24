precision highp float;
in vec2 uv;
out vec4 color;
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

// Contrast caps (relative luminance). Text is drawn on top of this pass, so capping the
// backdrop keeps every text colour at WCAG AA: TEXT_3 (L 0.35) on 0.030 is 5.0:1 and on a
// pane at 0.031 is 4.9:1; TEXT_2 (L 0.50) is 6.4:1 or more everywhere.
const float FIELD_CAP = 0.030;
const float PANE_CAP = 0.031;

float sdRound(vec2 p, vec2 h, float r) { vec2 q = abs(p) - h + r; return min(max(q.x, q.y), 0.0) + length(max(q, 0.0)) - r; }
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
  return art * 0.26 + vec3(0.012, 0.012, 0.016);
}

// The field behind everything: near-black ink with broad, slowly drifting artwork light.
// The brightest bloom sits behind the sidebar, as a glow seen through the glass.
vec3 scene(vec2 q) {
  float t = u_time * 0.08;
  float aspect = u_size.x / u_size.y;
  vec2 a = q * vec2(aspect, 1.0);
  vec3 ink = vec3(0.030, 0.032, 0.040);
  vec2 d1 = vec2(sin(t) * 0.04, cos(t * 0.7) * 0.06);
  float g1 = exp(-length((a - vec2(0.10, 0.52) * vec2(aspect, 1.0) - d1) * vec2(1.6, 1.0)) * 3.2);
  float g2 = exp(-length((a - vec2(0.78, 0.18) * vec2(aspect, 1.0) + d1) * vec2(1.0, 1.4)) * 2.6);
  float g3 = exp(-length((a - vec2(0.50, 1.05) * vec2(aspect, 1.0)) * vec2(0.8, 2.0)) * 2.4);
  vec3 calm = ink + u_accent * g1 * 0.42 + u_secondary * g2 * 0.16 + u_accent * g3 * 0.10;
  // Full screen: broad artwork-coloured light, as in the original immersive player.
  vec2 drift = vec2(sin(t * 0.8) * 0.10, cos(t * 0.65) * 0.09);
  float warm = exp(-length((q - vec2(0.22, 0.42) - drift) * vec2(1.2, 1.0)) * 2.2);
  float cool = exp(-length((q - vec2(0.85, 0.72) + drift) * vec2(1.0, 1.2)) * 2.5);
  vec3 ambient = ink + u_accent * warm * 0.55 + u_secondary * cool * 0.42;
  vec3 field = mix(calm, ambient, u_immersive);
  if (u_art < 0.001) return field;
  return mix(field, cover(q), u_art);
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

void main() {
  vec2 q = vec2(uv.x, 1.0 - uv.y);
  vec2 p = q * u_size;
  vec3 bg = cap(scene(q), FIELD_CAP);
  // Soft vignette, darker toward the bottom.
  bg *= 0.86 + 0.14 * (1.0 - q.y);
  float lq = clamp(u_liquid, 0.0, 1.0);
  for (int i = 0; i < 8; i++) {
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
