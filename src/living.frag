precision highp float;
in vec2 uv;
layout(location = 0) out vec4 color;
layout(location = 1) out vec4 color_b;
layout(location = 2) out vec4 color_c;
uniform vec2 u_size;
// Seconds the picture has moved; it slows down and stands still with the song.
uniform float u_time;
uniform sampler2D u_now;
uniform sampler2D u_before;
// 0 shows the picture before, 1 the one now.
uniform float u_mix;
// 0 a small cover in the middle, 1 the whole window.
uniform float u_open;
// The beat, 0 to 1.
uniform float u_beat;
uniform float u_cover;
// Light around the window's edge, 0 to 1, and its colours.
uniform float u_edge;
uniform vec3 u_first;
uniform vec3 u_second;
uniform float u_alpha;
// How much of the picture runs into curtains of colour, beyond what always does.
uniform float u_soft;
// How far it steps back behind lines that are read: blurred all over, even and dark.
uniform float u_calm;
// 1 works out everything soft, for pictures a quarter as wide and high: what bends and blurs the
// cover, the smoke and the glow. 0 draws the window, with those pictures if u_rough_on.
uniform int u_rough;
uniform float u_rough_on;
// What to multiply the two pictures' light by.
uniform vec2 u_exposed;
uniform sampler2D u_a;
uniform sampler2D u_b;
uniform sampler2D u_c;

float hash(vec2 p) { p = fract(p * vec2(123.34, 456.21)); p += dot(p, p + 45.32); return fract(p.x * p.y); }
float noise(vec2 p) {
  vec2 i = floor(p), f = fract(p);
  f = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
  return mix(mix(hash(i), hash(i + vec2(1.0, 0.0)), f.x), mix(hash(i + vec2(0.0, 1.0)), hash(i + vec2(1.0, 1.0)), f.x), f.y);
}
float cloud(vec2 p) { return noise(p) * 0.6 + noise(p * 2.1 + 7.3) * 0.27 + noise(p * 4.3 + 1.7) * 0.13; }

// Both pictures at a place; the new one comes in through a cloud.
vec3 look(vec2 st, float level, float turn) {
  vec3 now = textureLod(u_now, st, level).rgb;
  if (turn >= 0.999) return now;
  return mix(textureLod(u_before, st, level).rgb, now, turn);
}

// How the cover is turned and moved as a whole, and where this place falls on it.
vec2 placed(vec2 c) {
  float t = u_time, open = u_open;
  // The view wanders over the picture, leans in and out, and moves a little with the beat.
  float full = mix(0.90, 1.08, 0.5 + 0.5 * sin(t * 0.17)) * max(1.25, max(u_size.x / u_size.y, 1.0));
  float zoom = mix(0.34, full, open) * (1.0 + 0.016 * u_beat);
  float lean = 0.045 * sin(t * 0.083 + 1.0) * open;
  vec2 r = vec2(c.x * cos(lean) - c.y * sin(lean), c.x * sin(lean) + c.y * cos(lean));
  return 0.5 + r / zoom + open * vec2(0.05 * sin(t * 0.21) + 0.02 * sin(t * 0.47), 0.15 * sin(t * 0.29 + 0.8) + 0.02 * cos(t * 0.53));
}
// Exposed like a photograph: a bright cover as a whole is taken down, a dark one is left.
float exposed(float turn) { return turn >= 0.999 ? u_exposed.x : mix(u_exposed.y, u_exposed.x, turn); }
// How far this is from the window's edges, where along them, and how strong the light is there.
vec2 near_edges(vec2 q) { vec2 h = u_size * 0.5; return h - abs(q * u_size - h); }
float along_edge(vec2 c) { return atan(c.y, c.x * u_size.y / u_size.x) / 6.2831853; }
// Two lights run around, one after the other, and the whole edge breathes.
float running(float along) {
  float a = 0.5 + 0.5 * cos(6.2831853 * (along - u_time * 0.115));
  float b = 0.5 + 0.5 * cos(6.2831853 * (along * 2.0 + u_time * 0.085) + 1.3);
  return clamp(pow(a, 3.0) + 0.55 * pow(b, 5.0), 0.0, 1.2);
}
float strong(float run) { return 0.09 + 0.62 * run + 0.55 * u_beat * (0.45 + 0.55 * run); }
vec3 tinted(float along, float white) { return mix(mix(u_first, u_second, 0.5 + 0.5 * sin(6.2831853 * along + u_time * 0.21)), vec3(1.0), white); }

// The soft parts. a: how the cover is bent, how much it runs into curtains, smoke.
// b: the cover blurred into curtains, and how dark it is there. c: the glow of the edge, and how far the
// next cover has come in.
void rough(vec2 q, vec2 c, out vec4 a, out vec4 b, out vec4 g) {
  float t = u_time, open = u_open;
  a = vec4(0.0); b = vec4(0.0, 0.0, 0.0, 1.0); g = vec4(0.0, 0.0, 0.0, 1.0);
  if (u_cover > 0.001) {
    // Slow currents bend it, as water does.
    vec2 flow = vec2(cloud(c * 1.7 + vec2(t * 0.11, -t * 0.07)), cloud(c * 1.7 + vec2(-t * 0.08, t * 0.10) + 19.7)) - 0.5;
    vec2 ripple = vec2(noise(c * vec2(5.0, 13.0) + flow * 3.0 + vec2(t * 0.55, t * 0.2)), noise(c * vec2(4.0, 11.0) + flow * 3.0 + vec2(-t * 0.35, t * 0.62) + 5.1)) - 0.5;
    a.xy = open * (flow * 0.030 + ripple * vec2(0.014, 0.008) * (1.0 + 0.8 * u_beat));
    vec2 st = placed(c) + a.xy;
    // It is sharp in some places and runs into long curtains of colour in others, which
    // wander too. Past the picture's own edges, where it is mirrored, it always does.
    float curtain = 0.85 * smoothstep(0.40, 0.95, noise(c * vec2(0.9, 0.8) + flow * 0.5 + vec2(t * 0.060, t * 0.085)) * 0.8 + ripple.x * 0.18 + 0.16 * q.y);
    curtain = max(curtain, u_soft);
    vec2 beyond = max(abs(st - 0.5) - 0.5, 0.0);
    a.z = clamp(max(curtain, 0.7 * smoothstep(0.0, 0.45, max(beyond.x, beyond.y))) * open + (1.0 - open) * open * 2.0, 0.0, 1.0);
    g.a = u_mix >= 0.999 ? 1.0 : smoothstep(0.0, 0.35, u_mix * 1.35 - cloud(c * 2.3 + 3.0));
    for (int i = 0; i < 15; i++) {
      float d = (float(i) - 7.0) / 7.0;
      // Long streaks down the window, or a round blur for lines that are read.
      vec2 streak = vec2(d * 0.012 * sin(float(i) * 2.4), d * (0.30 + 0.25 * u_soft));
      float far = sqrt((float(i) + 0.5) / 15.0) * 0.20, turned = float(i) * 2.39996;
      b.rgb += look(st + mix(streak, far * vec2(cos(turned), sin(turned)), u_calm) * a.z, 1.2 + a.z * 3.0 + u_soft * 0.8 + u_calm * 0.9, g.a);
    }
    b.rgb /= 15.0;
    // Smoke that the light falls through drifts over it.
    a.w = smoothstep(0.50, 0.95, cloud(vec2(c.x * 0.9, c.y * 1.9) + flow * 2.4 + vec2(-t * 0.09, t * 0.05)));
    // Darker towards the edges, at the foot where small text is, and behind the words.
    vec2 v = abs(q - 0.5) * 2.0;
    float dark = 1.0 - 0.62 * smoothstep(0.55, 1.05, length(v * vec2(0.86, 0.78)));
    dark *= 1.0 - 0.72 * smoothstep(0.80, 1.0, q.y);
    dark *= 1.0 - 0.45 * smoothstep(0.14, 0.0, q.y);
    dark *= 1.0 - 0.22 * exp(-dot(c * vec2(0.9, 1.9), c * vec2(0.9, 1.9)) * 4.0);
    b.a = mix(1.0, dark, open);
    b.a = mix(b.a, 0.42 * sqrt(dark), u_calm * open);
  }
  if (u_edge > 0.001) {
    vec2 near = near_edges(q);
    float along = along_edge(c), run = running(along);
    float swell = noise(vec2(along * 26.0 + t * 0.5, t * 0.8));
    float wide = mix(9.0, 30.0, run * 0.6 + u_beat * 0.4) * (0.65 + 0.8 * swell);
    vec2 close = exp(-near / wide), far = exp(-near / (wide * 3.4));
    // Two edges that meet shine into the corner together.
    g.rgb = tinted(along, 0.34) * ((close.x + close.y - close.x * close.y) * 0.55 + (far.x + far.y - far.x * far.y) * 0.17) * strong(run);
  }
}

void main() {
  vec2 q = vec2(uv.x, 1.0 - uv.y);
  float aspect = u_size.x / u_size.y;
  vec2 c = (q - 0.5) * vec2(aspect, 1.0);
  vec4 a, b, g;
  if (u_rough == 1) { rough(q, c, a, b, g); color = a; color_b = b; color_c = g; return; }
  if (u_rough_on > 0.5) { a = texture(u_a, uv); b = texture(u_b, uv); g = texture(u_c, uv); } else { rough(q, c, a, b, g); }
  vec3 out_color = vec3(0.0);
  float shown = 0.0;

  if (u_cover > 0.001) {
    // It starts as large as a cover in a player, and grows past the window's edges.
    float open = u_open;
    vec2 half_size = mix(vec2(0.17), vec2(aspect, 1.0) * 0.5 + 0.30, open);
    vec2 past = abs(c + vec2(0.0, 0.05 * (1.0 - open))) - half_size;
    float soft = mix(0.012, 0.30, smoothstep(0.0, 0.5, open));
    shown = 1.0 - smoothstep(-soft, 0.0, max(past.x, past.y));

    if (shown > 0.0) {
      float blurred = a.z > 0.003 ? smoothstep(0.0, 0.8, a.z) : 0.0;
      vec3 art = b.rgb;
      if (blurred < 0.999) art = mix(look(placed(c) + a.xy, 0.0, g.a), art, blurred);
      // A little richer.
      float grey = dot(art, vec3(0.299, 0.587, 0.114));
      art = max(mix(vec3(grey), art, 1.15), 0.0);
      vec3 lin = pow(art, vec3(mix(2.2, 2.45, open)));
      lin += pow(mix(u_first, vec3(1.0), 0.25), vec3(2.2)) * a.w * 0.16 * open;
      lin *= (1.0 + 0.28 * u_beat * open) * exposed(g.a);
      float l = dot(lin, vec3(0.2126, 0.7152, 0.0722));
      lin /= 1.0 + max(l - 0.22, 0.0) / 0.40 * open;
      // Behind lines no place is brighter than they can be read on.
      // Opposite colours that blur into each other would be mud, so the whole leans to the song's.
      float lit = dot(lin, vec3(0.2126, 0.7152, 0.0722));
      vec3 hue = pow(u_first, vec3(2.6)) + 0.02;
      lin = mix(lin, hue * lit / dot(hue, vec3(0.2126, 0.7152, 0.0722)), 0.62 * u_calm);
      lin /= 1.0 + max(lit - 0.06, 0.0) / 0.13 * u_calm;
      out_color = pow(max(lin * b.a, 0.0), vec3(1.0 / 2.2));
      float grain = hash(gl_FragCoord.xy + fract(u_time) * 61.0) - 0.5;
      out_color += grain * 0.010;
    }
    shown *= u_cover;
  }

  vec3 sum_color = out_color * shown;
  if (u_edge > 0.001) {
    sum_color += g.rgb * u_edge;
    // The bright line at the very edge.
    vec2 e = 12.0 - near_edges(q);
    float d = 12.0 - min(max(e.x, e.y), 0.0) - length(max(e, 0.0));
    if (d < 16.0) {
      float along = along_edge(c);
      sum_color += tinted(along, 0.34 + 0.4 * exp(-d / 3.0)) * exp(-max(d, 0.0) / 2.2) * 0.75 * strong(running(along)) * u_edge;
    }
  }
  color = vec4(sum_color, shown) * u_alpha;
}
